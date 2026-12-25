"""Packt PNG-Bilder (quadratisch, RGBA) in eine ICO-Datei.

Aufruf: python3 ico.py aus.ico 16.png 32.png …
Bis 128 px als Bitmap (so lesen es alle Windows-Programme), 256 px als PNG.
Nur Standardbibliothek; PNG lesen kann packaging/macos/ecken.py.
"""
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "macos"))
from ecken import lesen  # noqa: E402


def bitmap(pfad):
    breite, hoehe, bpp, bild = lesen(pfad)
    assert breite == hoehe and bpp == 4, f"{pfad}: quadratisch mit Alpha erwartet"
    farben, maske = bytearray(), bytearray()
    for z in reversed(bild):  # von unten nach oben, BGRA
        for x in range(breite):
            r, g, b, a = z[x * 4:x * 4 + 4]
            farben += bytes((b, g, r, a))
        bits = bytearray(((breite + 31) // 32) * 4)
        for x in range(breite):
            if z[x * 4 + 3] == 0:
                bits[x // 8] |= 0x80 >> (x % 8)
        maske += bits
    kopf = struct.pack("<IiiHHIIiiII", 40, breite, hoehe * 2, 1, 32, 0, len(farben) + len(maske), 0, 0, 0, 0)
    return breite, kopf + bytes(farben) + bytes(maske)


def eintrag(pfad):
    daten = Path(pfad).read_bytes()
    breite = struct.unpack(">I", daten[16:20])[0]
    return (breite, daten) if breite >= 256 else bitmap(pfad)


if __name__ == "__main__":
    bilder = [eintrag(p) for p in sys.argv[2:]]
    versatz = 6 + 16 * len(bilder)
    aus = bytearray(struct.pack("<HHH", 0, 1, len(bilder)))
    for breite, daten in bilder:
        g = breite % 256
        aus += struct.pack("<BBBBHHII", g, g, 0, 0, 1, 32, len(daten), versatz)
        versatz += len(daten)
    for _, daten in bilder:
        aus += daten
    Path(sys.argv[1]).write_bytes(aus)
