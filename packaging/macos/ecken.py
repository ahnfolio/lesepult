"""Macht die Ecken außerhalb des abgerundeten Quadrats im Symbol durchsichtig.

Aufruf: python3 ecken.py ein.png aus.png
Quick Look rendert SVG auf weißem Grund; die Form des Symbols ist bekannt
(Quadrat 100–924 mit Radius 185 bei 1024 px), also wird sie hier ausgestanzt.
Nur Standardbibliothek.
"""
import struct
import sys
import zlib


def lesen(pfad):
    daten = open(pfad, "rb").read()
    assert daten[:8] == b"\x89PNG\r\n\x1a\n", "keine PNG-Datei"
    pos, idat, kopf = 8, b"", None
    while pos < len(daten):
        laenge, art = struct.unpack(">I4s", daten[pos:pos + 8])
        inhalt = daten[pos + 8:pos + 8 + laenge]
        if art == b"IHDR":
            kopf = struct.unpack(">IIBBBBB", inhalt)
        elif art == b"IDAT":
            idat += inhalt
        pos += 12 + laenge
    breite, hoehe, tiefe, farbtyp = kopf[0], kopf[1], kopf[2], kopf[3]
    assert tiefe == 8 and farbtyp in (2, 6), f"nicht unterstützt: Tiefe {tiefe}, Farbtyp {farbtyp}"
    bpp = 4 if farbtyp == 6 else 3
    roh = zlib.decompress(idat)
    zeile = breite * bpp
    bild, vorher = [], bytearray(zeile)
    for y in range(hoehe):
        f = roh[y * (zeile + 1)]
        z = bytearray(roh[y * (zeile + 1) + 1:(y + 1) * (zeile + 1)])
        for i in range(zeile):
            a = z[i - bpp] if i >= bpp else 0
            b = vorher[i]
            c = vorher[i - bpp] if i >= bpp else 0
            if f == 1:
                z[i] = (z[i] + a) & 255
            elif f == 2:
                z[i] = (z[i] + b) & 255
            elif f == 3:
                z[i] = (z[i] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                z[i] = (z[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        bild.append(z)
        vorher = z
    return breite, hoehe, bpp, bild


def innen(x, y, s):
    lo, hi, r = 100 * s, 924 * s, 185 * s
    x, y = x + 0.5, y + 0.5
    if x < lo or x > hi or y < lo or y > hi:
        return 0.0
    cx = lo + r if x < lo + r else hi - r if x > hi - r else x
    cy = lo + r if y < lo + r else hi - r if y > hi - r else y
    d = ((x - cx) ** 2 + (y - cy) ** 2) ** 0.5
    return max(0.0, min(1.0, r - d + 0.5))


def schreiben(pfad, breite, hoehe, bpp, bild):
    s = breite / 1024
    roh = bytearray()
    for y, z in enumerate(bild):
        roh.append(0)
        for x in range(breite):
            p = z[x * bpp:(x + 1) * bpp]
            alpha = p[3] if bpp == 4 else 255
            roh += bytes(p[:3]) + bytes([int(alpha * innen(x, y, s))])

    def chunk(art, inhalt):
        return struct.pack(">I", len(inhalt)) + art + inhalt + struct.pack(">I", zlib.crc32(art + inhalt) & 0xFFFFFFFF)

    with open(pfad, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n")
        f.write(chunk(b"IHDR", struct.pack(">IIBBBBB", breite, hoehe, 8, 6, 0, 0, 0)))
        f.write(chunk(b"IDAT", zlib.compress(bytes(roh), 9)))
        f.write(chunk(b"IEND", b""))


if __name__ == "__main__":
    schreiben(sys.argv[2], *lesen(sys.argv[1]))
