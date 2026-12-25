//! Tests zu Arbeitskopien, Vorschauen und Ausschnitten. Alle Bilder werden im Test
//! gezeichnet und liegen unter `tempfile`; echte Fotos werden nie gelesen.

use image::codecs::jpeg::JpegEncoder;
use image::{Rgb, RgbImage, Rgba, RgbaImage};
use lesepult_kern::bilder::{
    Ausschnitt, arbeitskopie_anlegen, arbeitskopie_ausrichten, arbeitskopie_lesen,
    arbeitskopie_pfad, arbeitskopie_zeigen, ausschnitt, bild_laden, bild_laden_hoechstens,
    datei_stand, foto_finden, kontrast, originale_erneut_versuchen, vorschau, zeilenabstand,
};
use lesepult_kern::ort::{Muster, Projekt, projekt_aus_ordner};
use lesepult_kern::seite::Seite;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

#[path = "gemeinsam/system.rs"]
mod system;
use system::HaengendeDatei;

fn seite(j: Value) -> Seite {
    Seite::aus_bytes(serde_json::to_string(&j).unwrap().as_bytes()).unwrap()
}

struct Versuch {
    _t: tempfile::TempDir,
    p: Projekt,
}

impl Versuch {
    fn neu() -> Versuch {
        let t = tempfile::tempdir().unwrap();
        let daten = t.path().join("daten");
        let fotos = t.path().join("fotos");
        fs::create_dir_all(&daten).unwrap();
        fs::create_dir_all(&fotos).unwrap();
        let p = projekt_aus_ordner(&daten, Some(&fotos), &t.path().join("arbeit")).unwrap();
        assert_eq!(p.muster, Muster::Dickert);
        Versuch { _t: t, p }
    }
    fn frei(mut self) -> Versuch {
        self.p.muster = Muster::Frei;
        self
    }
    fn foto(&self, rel: &str) -> PathBuf {
        self.p.fotos.as_ref().unwrap().join(rel)
    }
}

/// Links rot, rechts blau.
fn zweifarbig(b: u32, h: u32) -> RgbImage {
    RgbImage::from_fn(b, h, |x, _| {
        if x < b / 2 {
            Rgb([255, 0, 0])
        } else {
            Rgb([0, 0, 255])
        }
    })
}

fn jpeg_bytes(bild: &RgbImage) -> Vec<u8> {
    let mut v = Vec::new();
    JpegEncoder::new_with_quality(&mut v, 95)
        .encode_image(bild)
        .unwrap();
    v
}

/// Fügt direkt nach SOI einen EXIF-Block (APP1) mit nur der Ausrichtung ein.
fn mit_exif_ausrichtung(jpeg: &[u8], ausrichtung: u16) -> Vec<u8> {
    let mut tiff = b"MM\0\x2a\0\0\0\x08".to_vec();
    tiff.extend_from_slice(&[0, 1]); // ein Eintrag
    tiff.extend_from_slice(&[0x01, 0x12, 0, 3, 0, 0, 0, 1]); // Tag 0x0112, SHORT, Anzahl 1
    tiff.extend_from_slice(&ausrichtung.to_be_bytes());
    tiff.extend_from_slice(&[0, 0]); // Wert aufgefüllt
    tiff.extend_from_slice(&[0, 0, 0, 0]); // kein weiteres IFD
    let mut app1 = b"Exif\0\0".to_vec();
    app1.extend(tiff);
    let laenge = (app1.len() + 2) as u16;
    let mut aus = vec![0xFF, 0xD8, 0xFF, 0xE1];
    aus.extend_from_slice(&laenge.to_be_bytes());
    aus.extend(app1);
    aus.extend_from_slice(&jpeg[2..]);
    aus
}

fn schreiben(pfad: &Path, bytes: &[u8]) {
    fs::create_dir_all(pfad.parent().unwrap()).unwrap();
    fs::write(pfad, bytes).unwrap();
}

fn dickert_seite(drehung: i64) -> Seite {
    seite(json!({
        "bild": "SAM_9001.JPG",
        "arbeitskopie": "_bilder/VI/SAM_9001.jpg",
        "drehung": drehung,
        "zeilen": []
    }))
}

fn zwischendateien(ordner: &Path) -> usize {
    fs::read_dir(ordner)
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with('~')
        })
        .count()
}

#[test]
fn arbeitskopie_dreht_und_verkleinert() {
    let v = Versuch::neu();
    let gross = RgbImage::from_pixel(4000, 3000, Rgb([200, 180, 150]));
    let foto = v.foto("VI_Matrikel/Unter/SAM_9001.JPG");
    schreiben(&foto, &jpeg_bytes(&gross));
    let vorher = fs::read(&foto).unwrap();
    let s = dickert_seite(90);
    let ziel = arbeitskopie_anlegen(&v.p, &s).unwrap();
    assert_eq!(ziel, v.p.bilder().join("VI/SAM_9001.jpg"));
    assert_eq!(
        image::open(&ziel).unwrap().to_rgb8().dimensions(),
        (1350, 1800)
    );
    assert_eq!(zwischendateien(ziel.parent().unwrap()), 0);
    assert_eq!(
        fs::read(&foto).unwrap(),
        vorher,
        "Original bleibt unberührt"
    );
}

#[test]
fn drehung_im_uhrzeigersinn() {
    let v = Versuch::neu();
    schreiben(
        &v.foto("VI_M/SAM_9001.JPG"),
        &jpeg_bytes(&zweifarbig(40, 20)),
    );
    for (grad, oben_rot, erwartet) in [
        (90, true, (20, 40)),
        (180, false, (40, 20)),
        (270, false, (20, 40)),
        (-90, false, (20, 40)),
        (0, true, (40, 20)),
    ] {
        let ziel = arbeitskopie_anlegen(&v.p, &dickert_seite(grad)).unwrap();
        let b = image::open(&ziel).unwrap().to_rgb8();
        assert_eq!(b.dimensions(), erwartet, "{grad}");
        let p = if grad % 180 == 0 {
            b.get_pixel(2, 10)
        } else {
            b.get_pixel(10, 2)
        };
        let rot = p[0] > 200 && p[2] < 60;
        // 0: links rot; 90: oben rot; 180: rechts rot; 270: unten rot
        assert_eq!(rot, grad == 0 || grad == 90, "{grad}");
        let _ = oben_rot;
    }
}

#[test]
fn exif_ausrichtung_beachtet() {
    let v = Versuch::neu();
    let roh = jpeg_bytes(&zweifarbig(40, 20));
    schreiben(&v.foto("VI_M/SAM_9001.JPG"), &mit_exif_ausrichtung(&roh, 6));
    let ziel = arbeitskopie_anlegen(&v.p, &dickert_seite(0)).unwrap();
    let b = image::open(&ziel).unwrap().to_rgb8();
    // Ausrichtung 6 = 90 Grad im Uhrzeigersinn anzeigen: aus 40x20 wird 20x40, links rot kommt nach oben
    assert_eq!(b.dimensions(), (20, 40));
    let oben = b.get_pixel(10, 3);
    let unten = b.get_pixel(10, 36);
    assert!(oben[0] > 200 && oben[2] < 60, "{oben:?}");
    assert!(unten[2] > 200 && unten[0] < 60, "{unten:?}");
    // EXIF-Drehung und `drehung` addieren sich (erst EXIF, dann drehung im Uhrzeigersinn)
    let ziel = arbeitskopie_anlegen(&v.p, &dickert_seite(90)).unwrap();
    let b = image::open(&ziel).unwrap().to_rgb8();
    assert_eq!(b.dimensions(), (40, 20));
    let rechts = b.get_pixel(37, 10);
    assert!(rechts[0] > 200 && rechts[2] < 60, "{rechts:?}");
}

#[test]
fn kleines_bild_wird_nicht_vergroessert() {
    let v = Versuch::neu();
    schreiben(
        &v.foto("VI_M/SAM_9001.JPG"),
        &jpeg_bytes(&zweifarbig(300, 200)),
    );
    let ziel = arbeitskopie_anlegen(&v.p, &dickert_seite(0)).unwrap();
    assert_eq!(image::image_dimensions(&ziel).unwrap(), (300, 200));
}

#[test]
fn foto_mehrdeutig_ist_fehler() {
    let v = Versuch::neu();
    let s = dickert_seite(0);
    let e = foto_finden(&v.p, &s).unwrap_err();
    assert!(e.contains("0 Treffer"), "{e}");
    schreiben(&v.foto("VI_A/SAM_9001.JPG"), b"x");
    assert_eq!(foto_finden(&v.p, &s).unwrap(), v.foto("VI_A/SAM_9001.JPG"));
    schreiben(&v.foto("VI_B/Unter/SAM_9001.JPG"), b"y");
    let e = foto_finden(&v.p, &s).unwrap_err();
    assert!(e.contains("2 Treffer"), "{e}");
    assert!(arbeitskopie_anlegen(&v.p, &s).is_err());
}

#[test]
fn foto_dickert_kleinschreibung_nur_ohne_grossschreibung() {
    let v = Versuch::neu();
    let s = dickert_seite(0);
    schreiben(&v.foto("VI_A/SAM_9001.jpg"), b"x");
    assert_eq!(foto_finden(&v.p, &s).unwrap(), v.foto("VI_A/SAM_9001.jpg"));
    // .JPG hat Vorrang (Python: `rglob(.JPG) or rglob(.jpg)`)
    schreiben(&v.foto("VI_B/SAM_9001.JPG"), b"y");
    assert_eq!(foto_finden(&v.p, &s).unwrap(), v.foto("VI_B/SAM_9001.JPG"));
}

#[test]
fn foto_frei_aus_feld_foto() {
    let v = Versuch::neu().frei();
    schreiben(
        &v.foto("Leumund/DSC1.JPG"),
        &jpeg_bytes(&zweifarbig(60, 40)),
    );
    let s = seite(json!({"foto": "Leumund/DSC1.JPG",
        "arbeitskopie": "_bilder/Leumund/DSC1.jpg", "zeilen": []}));
    assert_eq!(foto_finden(&v.p, &s).unwrap(), v.foto("Leumund/DSC1.JPG"));
    let ziel = arbeitskopie_anlegen(&v.p, &s).unwrap();
    assert_eq!(ziel, v.p.bilder().join("Leumund/DSC1.jpg"));
    assert_eq!(image::image_dimensions(&ziel).unwrap(), (60, 40));
    // fehlendes Foto, fehlendes Feld, Pfad nach außen
    let fehlt = seite(json!({"foto": "Leumund/nix.JPG", "zeilen": []}));
    assert!(foto_finden(&v.p, &fehlt).unwrap_err().contains("fehlt"));
    let ohne = seite(json!({"zeilen": []}));
    assert!(foto_finden(&v.p, &ohne).is_err());
    let aussen = seite(json!({"foto": "../daten", "zeilen": []}));
    assert!(foto_finden(&v.p, &aussen).is_err());
}

#[test]
fn arbeitskopie_pfad_ohne_bilderordner() {
    let v = Versuch::neu();
    let s = dickert_seite(0);
    assert_eq!(
        arbeitskopie_pfad(&v.p, &s),
        Some(v.p.bilder().join("VI").join("SAM_9001.jpg"))
    );
    assert_eq!(arbeitskopie_pfad(&v.p, &seite(json!({"zeilen": []}))), None);
    let aussen = seite(json!({"arbeitskopie": "_bilder/../../x.jpg", "zeilen": []}));
    assert_eq!(arbeitskopie_pfad(&v.p, &aussen), None);
}

fn grau(b: u32, h: u32) -> RgbaImage {
    RgbaImage::from_pixel(b, h, Rgba([100, 100, 100, 255]))
}

#[test]
fn ausschnitt_kasten_groesse() {
    let b = grau(1000, 500);
    // Kasten + Rand 0,004: x 96..304, y 98..202 -> 208x104, auf Höhe 90 skaliert
    let a = Ausschnitt::Kasten {
        kasten: [0.1, 0.2, 0.3, 0.4],
        umriss: None,
    };
    assert_eq!(ausschnitt(&b, &a, 90).dimensions(), (180, 90));
    assert_eq!(ausschnitt(&b, &a, 104).dimensions(), (208, 104));
    // am Rand abgeschnitten: 0..4 x 0..2 (+ Rand)
    let rand = Ausschnitt::Kasten {
        kasten: [0.0, 0.0, 0.1, 0.1],
        umriss: None,
    };
    assert_eq!(ausschnitt(&b, &rand, 52).dimensions(), (104, 52));
    // um (x, y): Breite 0,16, Höhe 1,5 Zeilenabstände
    let um = Ausschnitt::Um {
        x: Some(0.5),
        y: 0.5,
        abstand: 0.035,
        breite: 0.16,
    };
    assert_eq!(ausschnitt(&b, &um, 26).dimensions(), (154, 26));
}

#[test]
fn umgebung_fuellt_weiss_und_bleibt_voll_aufgeloest() {
    let b = grau(200, 1000);
    let a = Ausschnitt::Umgebung {
        y: 0.01,
        zeilen: 3.0,
        abstand: 0.035,
    };
    // h = int(3 * 0,035 * 1000) = 105, mitte = 10: Höhe 210, oben 95 Zeilen weiß
    let u = ausschnitt(&b, &a, 90);
    assert_eq!(u.dimensions(), (200, 210));
    assert_eq!(*u.get_pixel(5, 0), Rgba([255, 255, 255, 255]));
    assert_eq!(*u.get_pixel(5, 94), Rgba([255, 255, 255, 255]));
    assert_eq!(*u.get_pixel(5, 95), Rgba([100, 100, 100, 255]));
}

#[test]
fn umriss_blasst_aussen() {
    let b = grau(400, 400);
    let a = Ausschnitt::Kasten {
        kasten: [0.1, 0.1, 0.9, 0.9],
        umriss: Some(vec![[0.3, 0.3], [0.7, 0.3], [0.7, 0.7], [0.3, 0.7]]),
    };
    let u = ausschnitt(&b, &a, 0);
    let (w, h) = u.dimensions();
    let innen = u.get_pixel(w / 2, h / 2);
    let aussen = u.get_pixel(3, 3);
    assert_eq!(*innen, Rgba([100, 100, 100, 255]));
    assert!(aussen[0] > innen[0] + 100, "{aussen:?}");
    // 72 % zu Weiß: 100 + 0,72 * 155 = 211,6
    assert!((i32::from(aussen[0]) - 212).abs() <= 1, "{aussen:?}");
    // Linie blau #2F7FD8 auf der Umrisskante (x = 0,3 -> 0,3*400 - 0,096*400 = 81,6)
    let kante = (0..w).any(|x| *u.get_pixel(x, h / 2) == Rgba([47, 127, 216, 255]));
    assert!(kante);
    // weniger als drei Punkte: kein Umriss
    let zwei = Ausschnitt::Kasten {
        kasten: [0.1, 0.1, 0.9, 0.9],
        umriss: Some(vec![[0.3, 0.3], [0.7, 0.3]]),
    };
    assert_eq!(
        *ausschnitt(&b, &zwei, 0).get_pixel(3, 3),
        Rgba([100, 100, 100, 255])
    );
}

#[test]
fn vorschau_groesse() {
    let b = grau(4000, 3000);
    assert_eq!(vorschau(&b, (400, 400)).dimensions(), (400, 300));
    assert_eq!(vorschau(&b, (1000, 200)).dimensions(), (267, 200));
    assert_eq!(vorschau(&b, (9999, 9999)).dimensions(), (4000, 3000));
}

#[test]
fn bild_laden_liest_jpeg() {
    let t = tempfile::tempdir().unwrap();
    let f = t.path().join("a.jpg");
    fs::write(&f, jpeg_bytes(&zweifarbig(30, 20))).unwrap();
    assert_eq!(bild_laden(&f).unwrap().dimensions(), (30, 20));
    assert!(bild_laden(&t.path().join("fehlt.jpg")).is_err());
}

#[test]
fn zeilenabstand_median() {
    // Abstände 0,1; 0,002 (zu klein, zählt nicht); 0,03; 0,05 -> sortiert 0,03 0,05 0,1 -> Mitte 0,05
    let s = seite(json!({"zeilen": [
        {"n": 1, "y": 0.1}, {"n": 2, "y": 0.2}, {"n": 3, "y": 0.202},
        {"n": 4, "y": 0.232}, {"n": 5}, {"n": 6, "y": "x"}, {"n": 7, "y": 0.282}
    ]}));
    // Paare nur zwischen aufeinanderfolgenden y (ohne y/mit Text übersprungen)
    let d = zeilenabstand(&s);
    assert!((d - 0.05).abs() < 1e-9, "{d}");
    assert_eq!(zeilenabstand(&seite(json!({"zeilen": [{"n": 1}]}))), 0.035);
    assert_eq!(
        zeilenabstand(&seite(json!({"zeilen": [{"y": 0.1}, {"y": 0.102}]}))),
        0.035
    );
    // gerade Anzahl: Element bei len/2 (das obere)
    let g = seite(json!({"zeilen": [{"y": 0.0}, {"y": 0.01}, {"y": 0.05}]}));
    assert!((zeilenabstand(&g) - 0.04).abs() < 1e-9);
}

/// Werte aus Pillow 13 (`Image.thumbnail`, `sammel.ausschnitt`, `sammel.umgebung`), mit
/// `_venv/bin/python` auf gleich großen Bildern gemessen.
#[test]
fn groessen_wie_pillow() {
    for (bild, max, soll) in [
        ((4000, 3000), (1800, 1800), (1800, 1350)),
        ((3000, 4000), (1800, 1800), (1350, 1800)),
        ((4001, 2999), (1800, 1800), (1800, 1349)),
        ((1801, 1800), (1800, 1800), (1800, 1799)),
        ((5472, 3648), (1800, 1800), (1800, 1200)),
        ((1999, 1111), (300, 150), (270, 150)),
    ] {
        assert_eq!(
            vorschau(&grau(bild.0, bild.1), max).dimensions(),
            soll,
            "{bild:?}"
        );
    }
    let um = |x, y, h, b: &RgbaImage| {
        let a = Ausschnitt::Um {
            x: Some(x),
            y,
            abstand: 0.035,
            breite: 0.16,
        };
        ausschnitt(b, &a, h).dimensions()
    };
    assert_eq!(um(0.07, 0.31, 90, &grau(1777, 1333)), (366, 90));
    let a = Ausschnitt::Umgebung {
        y: 0.97,
        zeilen: 2.5,
        abstand: 0.031,
    };
    assert_eq!(
        ausschnitt(&grau(1777, 1333), &a, 90).dimensions(),
        (1777, 206)
    );
}

#[test]
fn foto_ein_gang_grossschreibung_gewinnt_und_zwei_sind_mehrdeutig() {
    let v = Versuch::neu();
    let s = dickert_seite(0);
    // Ein `.JPG` neben mehreren `.jpg`: das eine `.JPG` gilt.
    schreiben(&v.foto("VI_A/SAM_9001.JPG"), b"x");
    schreiben(&v.foto("VI_B/SAM_9001.jpg"), b"y");
    schreiben(&v.foto("VI_C/SAM_9001.jpg"), b"z");
    assert_eq!(foto_finden(&v.p, &s).unwrap(), v.foto("VI_A/SAM_9001.JPG"));
    // Zwei `.JPG`: mehrdeutig, auch wenn die Suche früh abbricht.
    schreiben(&v.foto("VI_D/SAM_9001.JPG"), b"w");
    let e = foto_finden(&v.p, &s).unwrap_err();
    assert!(e.contains("2 Treffer"), "{e}");
    // Nur kleingeschriebene: zwei sind mehrdeutig, genau gezählt.
    let v = Versuch::neu();
    schreiben(&v.foto("VI_B/SAM_9001.jpg"), b"y");
    schreiben(&v.foto("VI_C/SAM_9001.jpg"), b"z");
    let e = foto_finden(&v.p, &s).unwrap_err();
    assert!(e.contains("2 Treffer") && !e.contains("mindestens"), "{e}");
}

/// Kontrast für das Foto (Knopf „Kontrast“ im Entwurf „Prüfen“): Helligkeit wird so
/// gestreckt, dass 1 % der Pixel ganz dunkel und 1 % ganz hell werden; Farbton und
/// Größe bleiben, Alpha bleibt.
#[test]
fn kontrast_streckt_helligkeit() {
    // Flaues Bild: nur Grauwerte 100 bis 150.
    let flau = RgbaImage::from_fn(100, 10, |x, _| {
        let g = 100 + (x / 2) as u8;
        Rgba([g, g, g, 200])
    });
    let k = kontrast(&flau);
    assert_eq!(k.dimensions(), flau.dimensions());
    let grau: Vec<u8> = k.pixels().map(|p| p[0]).collect();
    assert_eq!(*grau.iter().min().unwrap(), 0);
    assert_eq!(*grau.iter().max().unwrap(), 255);
    assert!(
        k.pixels()
            .all(|p| p[0] == p[1] && p[1] == p[2] && p[3] == 200)
    );
    // Einfarbig: nichts zu strecken, das Bild bleibt.
    let eben = RgbaImage::from_pixel(4, 4, Rgba([90, 80, 70, 255]));
    assert_eq!(kontrast(&eben), eben);
}

/// Die Foto-Ansicht decodiert höchstens 1800 px (übergroße Arbeitskopie wird verkleinert).
#[test]
fn bild_laden_hoechstens_begrenzt() {
    let t = tempfile::tempdir().unwrap();
    let gross = t.path().join("gross.png");
    RgbImage::from_pixel(400, 100, Rgb([1, 2, 3]))
        .save(&gross)
        .unwrap();
    assert_eq!(
        bild_laden_hoechstens(&gross, 200).unwrap().dimensions(),
        (200, 50)
    );
    assert_eq!(
        bild_laden_hoechstens(&gross, 1800).unwrap().dimensions(),
        (400, 100)
    );
}

// ---------- Task 25n, Fix-Runde 1: Arbeitskopie passend zur Drehung der Seite ----------

/// Oben rot, unten blau (4000 × 3000).
fn oben_rot() -> RgbImage {
    RgbImage::from_fn(4000, 3000, |_, y| {
        if y < 1500 {
            Rgb([255, 0, 0])
        } else {
            Rgb([0, 0, 255])
        }
    })
}

/// Ist die Kopie oben rot (ungedreht) – oder oben blau (180°)?
fn oben_ist_rot(pfad: &Path) -> bool {
    let b = image::open(pfad).unwrap().to_rgb8();
    let p = b.get_pixel(b.width() / 2, 20).0;
    assert!(p[0].abs_diff(p[2]) > 100, "{p:?}");
    p[0] > p[2]
}

fn eintrag(v: &Versuch) -> Value {
    serde_json::from_slice::<Value>(&fs::read(v.p.bilder().join("drehung.json")).unwrap()).unwrap()
        ["VI/SAM_9001.jpg"]
        .clone()
}

/// Eine Kopie ohne Eintrag in `drehung.json` (vor Task 25n angelegt, oder auf dem anderen
/// Rechner) bei einer Seite mit `drehung` 180 (z. B. über „Für folgende Seiten übernehmen“
/// gedreht): sie wird aus dem Original mit 180° neu gebaut – nie als passend angenommen.
/// Bei `drehung` 0 ohne Eintrag bleibt sie (wird nur gemerkt).
#[test]
fn kopie_ohne_eintrag_wird_zur_drehung_neu_gebaut() {
    let v = Versuch::neu();
    schreiben(&v.foto("VI_M/SAM_9001.JPG"), &jpeg_bytes(&oben_rot()));
    let ziel = arbeitskopie_anlegen(&v.p, &dickert_seite(0)).unwrap();
    fs::remove_file(v.p.bilder().join("drehung.json")).unwrap();
    // drehung 0 ohne Eintrag: bleibt, wird gemerkt
    let stand = datei_stand(&ziel).unwrap();
    assert!(!arbeitskopie_ausrichten(&v.p, &dickert_seite(0)).unwrap());
    assert_eq!(datei_stand(&ziel).unwrap(), stand);
    assert_eq!(eintrag(&v), json!({"drehung": 0, "stand": stand}));
    // zweiter Rechner: Kopie ohne Eintrag, Seite schon auf 180 gedreht
    fs::remove_file(v.p.bilder().join("drehung.json")).unwrap();
    assert!(arbeitskopie_ausrichten(&v.p, &dickert_seite(180)).unwrap());
    assert!(!oben_ist_rot(&ziel), "Kopie muss gedreht sein");
    assert_eq!(eintrag(&v)["drehung"], json!(180));
    assert_eq!(eintrag(&v)["stand"], json!(datei_stand(&ziel).unwrap()));
    // passt jetzt: kein weiterer Neubau
    let stand = datei_stand(&ziel).unwrap();
    assert!(!arbeitskopie_ausrichten(&v.p, &dickert_seite(180)).unwrap());
    assert_eq!(datei_stand(&ziel).unwrap(), stand);
    // zurück auf 0 (Rückgängig): wieder aus dem Original
    assert!(arbeitskopie_ausrichten(&v.p, &dickert_seite(0)).unwrap());
    assert!(oben_ist_rot(&ziel));
}

/// Eine Kopie, die jemand anderes (die Python-App, `seite.py`) inzwischen neu gebaut hat:
/// mit Eintrag im gleichen Format gilt der Eintrag (kein Neubau, keine doppelte Drehung);
/// ohne neuen Eintrag passt der Stand nicht mehr → Neubau aus dem Original (nie die Kopie
/// selbst drehen).
#[test]
fn fremd_neu_gebaute_kopie_nicht_doppelt_gedreht() {
    let v = Versuch::neu();
    schreiben(&v.foto("VI_M/SAM_9001.JPG"), &jpeg_bytes(&oben_rot()));
    let ziel = arbeitskopie_anlegen(&v.p, &dickert_seite(0)).unwrap();
    assert_eq!(eintrag(&v)["drehung"], json!(0));
    // die Python-App baut die Kopie mit drehung 180 neu (ohne Eintrag, alte Fassung)
    let gedreht = image::imageops::rotate180(&image::open(&ziel).unwrap().to_rgb8());
    std::thread::sleep(std::time::Duration::from_millis(20));
    gedreht.save(&ziel).unwrap();
    assert!(!oben_ist_rot(&ziel));
    arbeitskopie_ausrichten(&v.p, &dickert_seite(180)).unwrap();
    assert!(!oben_ist_rot(&ziel), "nicht noch einmal gedreht");
    assert_eq!(eintrag(&v)["drehung"], json!(180));
    // neue Python-App: schreibt den Eintrag im selben Format → gilt, kein Neubau
    let gedreht = image::imageops::rotate180(&image::open(&ziel).unwrap().to_rgb8());
    gedreht.save(&ziel).unwrap(); // jetzt oben rot, mit drehung 0 gebaut
    let stand = datei_stand(&ziel).unwrap();
    fs::write(
        v.p.bilder().join("drehung.json"),
        json!({"VI/SAM_9001.jpg": {"drehung": 0, "stand": stand}}).to_string(),
    )
    .unwrap();
    assert!(!arbeitskopie_ausrichten(&v.p, &dickert_seite(0)).unwrap());
    assert_eq!(datei_stand(&ziel).unwrap(), stand);
    assert!(oben_ist_rot(&ziel));
}

/// Passt die Kopie nicht und ist das Original nicht erreichbar: Fehler, die Kopie bleibt
/// (nie raten, nie die Kopie selbst drehen).
#[test]
fn ohne_original_fehler_statt_raten() {
    let v = Versuch::neu();
    let foto = v.foto("VI_M/SAM_9001.JPG");
    schreiben(&foto, &jpeg_bytes(&oben_rot()));
    let ziel = arbeitskopie_anlegen(&v.p, &dickert_seite(0)).unwrap();
    fs::remove_file(&foto).unwrap();
    let vorher = fs::read(&ziel).unwrap();
    let e = arbeitskopie_ausrichten(&v.p, &dickert_seite(180)).unwrap_err();
    assert!(e.contains("Drehung"), "{e}");
    assert_eq!(fs::read(&ziel).unwrap(), vorher);
    assert_eq!(eintrag(&v)["drehung"], json!(0));
}

const KURZ: std::time::Duration = std::time::Duration::from_millis(300);

/// Zeigt die Kopie: ihr Pfad und, wenn sie ungeprüft ist, der Grund.
fn zeigen(v: &Versuch, drehung: i64) -> Result<(PathBuf, Option<String>), String> {
    arbeitskopie_zeigen(&v.p, &dickert_seite(drehung), KURZ, |p, u| {
        Ok((p.to_path_buf(), u.map(str::to_owned)))
    })
}

/// Ruling R102: Kopie ohne Eintrag, Seite mit Drehung 90, Original nicht erreichbar → zum
/// Zeigen kommt die vorhandene Kopie mit Grund, nichts wird gemerkt; wer Lagen daraus gewinnt,
/// bekommt einen Fehler. Ist das Original wieder da, wird gebaut und gemerkt. Eine Kopie, für
/// die eine andere Drehung gemerkt ist, bleibt auch beim Zeigen ein Fehler.
#[test]
fn ungepruefte_kopie_nur_zeigen() {
    let v = Versuch::neu();
    let foto = v.foto("VI_M/SAM_9001.JPG");
    schreiben(&foto, &jpeg_bytes(&oben_rot()));
    let ziel = arbeitskopie_anlegen(&v.p, &dickert_seite(90)).unwrap();
    let merk = v.p.bilder().join("drehung.json");
    fs::remove_file(&merk).unwrap();
    fs::remove_file(&foto).unwrap();
    let vorher = fs::read(&ziel).unwrap();
    let (pfad, grund) = zeigen(&v, 90).unwrap();
    assert_eq!(pfad, ziel);
    assert!(grund.is_some());
    assert!(!merk.exists(), "ungeprüft wird nichts gemerkt");
    assert_eq!(fs::read(&ziel).unwrap(), vorher);
    assert!(arbeitskopie_lesen(&v.p, &dickert_seite(90), |_| Ok(())).is_err());
    assert!(!merk.exists());
    schreiben(&foto, &jpeg_bytes(&oben_rot()));
    assert_eq!(zeigen(&v, 90).unwrap().1, None);
    assert_eq!(eintrag(&v)["drehung"], json!(90));
    fs::remove_file(&foto).unwrap();
    assert_eq!(zeigen(&v, 90).unwrap().1, None, "geprüft bleibt geprüft");
    assert!(zeigen(&v, 180).unwrap_err().contains("Drehung"));
}

/// Hängt der Speicherort der Originale (statt eines Fehlers), kommt die Kopie nach der Frist
/// trotzdem, und die nächste Seite wartet nicht wieder.
#[test]
fn haengendes_original_haelt_das_zeigen_nicht_auf() {
    let v = Versuch::neu();
    let foto = v.foto("VI_M/SAM_9001.JPG");
    schreiben(&foto, &jpeg_bytes(&oben_rot()));
    arbeitskopie_anlegen(&v.p, &dickert_seite(90)).unwrap();
    fs::remove_file(v.p.bilder().join("drehung.json")).unwrap();
    fs::remove_file(&foto).unwrap();
    let haengt = HaengendeDatei::neu(&foto, &jpeg_bytes(&oben_rot()));
    let start = std::time::Instant::now();
    assert!(zeigen(&v, 90).unwrap().1.is_some());
    assert!(start.elapsed() >= KURZ && start.elapsed() < 10 * KURZ);
    let start = std::time::Instant::now();
    assert!(zeigen(&v, 90).unwrap().1.is_some());
    assert!(start.elapsed() < KURZ, "nicht noch einmal gewartet");
    // „Erneut versuchen“ fragt wieder
    haengt.entfernen(&foto);
    schreiben(&foto, &jpeg_bytes(&oben_rot()));
    originale_erneut_versuchen();
    assert_eq!(
        arbeitskopie_zeigen(
            &v.p,
            &dickert_seite(90),
            std::time::Duration::from_secs(20),
            |_, u| Ok(u.map(str::to_owned))
        )
        .unwrap(),
        None
    );
}

/// Ruling R103: Kommt ein Original erst nach der Frist, ist der Fotoordner nur langsam: Die
/// nächste Seite fragt wieder und wird geprüft, ohne „Erneut versuchen“ und ohne Pause.
#[test]
fn spaetes_original_hebt_die_pause_auf() {
    let v = Versuch::neu();
    let foto = v.foto("VI_M/SAM_9001.JPG");
    let bytes = jpeg_bytes(&oben_rot());
    schreiben(&foto, &bytes);
    arbeitskopie_anlegen(&v.p, &dickert_seite(90)).unwrap();
    fs::remove_file(v.p.bilder().join("drehung.json")).unwrap();
    fs::remove_file(&foto).unwrap();
    let haengt = HaengendeDatei::neu(&foto, &bytes);
    assert!(zeigen(&v, 90).unwrap().1.is_some(), "Frist abgelaufen");
    // der Speicherort liefert doch noch (der wartende Leser bekommt alles)
    haengt.freigeben_und_liegenlassen();
    let ende = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let grund = arbeitskopie_zeigen(
            &v.p,
            &dickert_seite(90),
            std::time::Duration::from_secs(20),
            |_, u| Ok(u.map(str::to_owned)),
        )
        .unwrap();
        if grund.is_none() {
            break;
        }
        assert!(std::time::Instant::now() < ende, "{grund:?}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}
