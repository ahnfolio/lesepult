//! Seiten ohne Foto: Quelle, Anlegen und ein Foto später ergänzen.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use image::{Rgb, RgbImage};
use lesepult_kern::anlegen::{
    Auftrag, NeueSeite, anlegen, einlesen, foto_eintragen, foto_ergaenzen, fotos_finden,
    naechste_nummer, seite_ohne_foto, vorpruefen,
};
use lesepult_kern::bilder;
use lesepult_kern::fundort::{Fundort, link_pruefen};
use lesepult_kern::layout::{Doppelseiten, anwenden, layout, zuordnen};
use lesepult_kern::ort::{Projekt, projekt_aus_ordner};
use lesepult_kern::seite::Seite;

const FRIST: Duration = Duration::from_secs(20);

fn neu(buch: &str, seite: &str) -> NeueSeite {
    NeueSeite {
        buch: buch.into(),
        seite: seite.into(),
        fundort: Fundort::default(),
    }
}

fn projekt() -> (tempfile::TempDir, Projekt) {
    let d = tempfile::tempdir().unwrap();
    let w = dunce::canonicalize(d.path()).unwrap();
    let daten = w.join("Abschrift");
    std::fs::create_dir_all(&daten).unwrap();
    std::fs::create_dir_all(w.join("Fotos")).unwrap();
    std::fs::write(
        daten.join("projekt.json"),
        r#"{"titel": "Übung", "muster": "frei"}"#,
    )
    .unwrap();
    let p = projekt_aus_ordner(&daten, Some(&w.join("Fotos")), &w.join("arbeit")).unwrap();
    (d, p)
}

fn lesen(p: &Projekt, rel: &str) -> Seite {
    Seite::aus_bytes(&std::fs::read(p.daten.join(rel)).unwrap()).unwrap()
}

/// Foto mit fünf Schriftzeilen aus Strichen.
fn foto(pfad: &Path) -> PathBuf {
    let mut b = RgbImage::from_pixel(900, 1200, Rgb([236, 230, 214]));
    for z in 0..5 {
        for wort in 0..8 {
            for i in 0..56u32 {
                for dy in 0..6 + (i * 7 + wort * 5) % 16 {
                    if i % 6 < 3 {
                        b.put_pixel(120 + wort * 82 + i, 150 + z * 70 + dy, Rgb([40, 34, 30]));
                    }
                }
            }
        }
    }
    std::fs::create_dir_all(pfad.parent().unwrap()).unwrap();
    b.save(pfad).unwrap();
    pfad.to_path_buf()
}

#[test]
fn seite_anlegen() {
    let (_d, p) = projekt();
    let mut n = neu(" Taufbuch 1790–1812 ", "013");
    n.fundort = Fundort {
        archiv: " Pfarrarchiv Musterdorf".into(),
        signatur: "KB 004".into(),
        link: " https://example.org/buch/?pg=13 ".into(),
    };
    let rel = "Taufbuch 1790–1812/013.json";
    assert_eq!(seite_ohne_foto(&p, &n), Ok((rel.into(), true)));
    let s = lesen(&p, rel);
    assert!(bilder::ohne_foto(&s));
    assert_eq!(s.zeilen_anzahl(), 0);
    assert_eq!(s.text_feld("status"), Some("offen"));
    let f = Fundort::von(&s);
    assert_eq!(f.archiv, "Pfarrarchiv Musterdorf");
    assert_eq!(f.link, "https://example.org/buch/?pg=13");
    assert_eq!(f.kurz().as_deref(), Some("Pfarrarchiv Musterdorf, KB 004"));

    // Ohne Buch und ohne Quelle: kein leeres Feld in der Datei.
    assert_eq!(
        seite_ohne_foto(&p, &neu("", "1")),
        Ok(("1.json".into(), true))
    );
    assert!(lesen(&p, "1.json").doc().get("fundort").is_none());
}

#[test]
fn vorhandene_seite_bleibt() {
    let (_d, p) = projekt();
    std::fs::create_dir_all(p.daten.join("Buch")).unwrap();
    let inhalt = r#"{"zeilen": [{"n": 1, "text": "Anna"}]}"#;
    std::fs::write(p.daten.join("Buch/Blatt 1.json"), inhalt).unwrap();
    // Auf Mac und Windows wäre es dieselbe Datei.
    for n in [neu("Buch", "Blatt 1"), neu("buch", "BLATT 1")] {
        assert_eq!(
            seite_ohne_foto(&p, &n),
            Ok(("Buch/Blatt 1.json".into(), false))
        );
    }
    assert_eq!(
        std::fs::read_to_string(p.daten.join("Buch/Blatt 1.json")).unwrap(),
        inhalt
    );
}

#[test]
fn namen_die_nicht_gehen() {
    let (_d, p) = projekt();
    for (buch, seite) in [
        ("", ""),
        ("Buch", " "),
        ("a:b", "1"),
        ("KB 12/3", "1"),
        ("", "../1"),
        ("..", "1"),
        ("", "_x"),
        ("", "Projekt"),
        ("", "CON"),
        ("", &"x".repeat(81)),
    ] {
        assert!(
            seite_ohne_foto(&p, &neu(buch, seite)).is_err(),
            "{buch}/{seite}"
        );
    }
    assert_eq!(std::fs::read_dir(&p.daten).unwrap().count(), 1);
    // Ein vorhandener Unterordner darf es sein.
    std::fs::create_dir_all(p.daten.join("A/B")).unwrap();
    assert_eq!(
        seite_ohne_foto(&p, &neu("A/B", "1")),
        Ok(("A/B/1.json".into(), true))
    );
}

#[test]
fn naechste() {
    for (a, b) in [
        ("013", "014"),
        ("99", "100"),
        ("Blatt 9r", "Blatt 10r"),
        ("1801 S. 7", "1801 S. 8"),
        ("Deckel", ""),
        ("Ä1", "Ä2"),
        ("", ""),
    ] {
        assert_eq!(naechste_nummer(a), b, "{a}");
    }
}

#[test]
fn links() {
    for gut in [
        "https://example.org/a?b=1&c=2",
        "HTTP://example.org",
        " https://a.de ",
    ] {
        assert_eq!(link_pruefen(gut), Ok(gut.trim().into()));
    }
    for schlecht in [
        "",
        "example.org",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "https://",
        "https:// a",
        "https://a.de/ --x",
        "https://a.de/\"x",
        "--help",
        "ä",
    ] {
        assert!(link_pruefen(schlecht).is_err(), "{schlecht}");
    }
}

#[test]
fn fundort_erhaelt_unbekanntes() {
    let mut s =
        Seite::aus_bytes(br#"{"zeilen": [], "fundort": {"archiv": "A", "film": "7"}}"#).unwrap();
    Fundort::default().setzen(&mut s);
    assert_eq!(s.doc()["fundort"], serde_json::json!({"film": "7"}));
}

#[test]
fn projekt_ohne_fotos() {
    let d = tempfile::tempdir().unwrap();
    let mut a = Auftrag {
        name: "Übung".into(),
        fotos: PathBuf::new(),
        daten: d.path().join("Übung – Abschrift"),
        doppelseiten: Doppelseiten::Auto,
        erste_seite: Some(neu("Buch", "a:b")),
    };
    assert!(vorpruefen(&a, &[]).is_err());
    a.erste_seite = Some(neu("Buch", "001"));
    let liste = vorpruefen(&a, &[]).unwrap();
    let halt = AtomicBool::new(false);
    let b = anlegen(
        &a,
        &liste,
        &d.path().join("arbeit"),
        FRIST,
        &halt,
        &mut |_, _| {},
    )
    .unwrap();
    assert_eq!(
        (b.angelegt, b.seiten),
        (1, vec!["Buch/001.json".to_string()])
    );
    assert!(a.daten.join("projekt.json").is_file());
    assert!(a.daten.join("Buch/001.json").is_file());
}

#[test]
fn foto_spaeter() {
    let (d, p) = projekt();
    let (rel, _) = seite_ohne_foto(&p, &neu("Buch", "001")).unwrap();
    let mut s = lesen(&p, &rel);
    let text = ["Anna", "Georg", "Maria"];
    s.doc_mut()["zeilen"] = text
        .iter()
        .zip(1..)
        .map(|(t, n)| serde_json::json!({"n": n, "text": t}))
        .collect();
    let q = foto(&d.path().join("Downloads/bild.PNG"));
    let vorher = std::fs::read(&q).unwrap();
    assert_eq!(foto_ergaenzen(&p, &rel, &q), Ok("Buch/001.png".into()));
    foto_eintragen(&mut s, &rel, "Buch/001.png");
    assert_eq!(std::fs::read(&q).unwrap(), vorher);
    let wurzel = p.fotos.clone().unwrap();
    assert_eq!(
        bilder::foto_finden(&p, &s).unwrap(),
        wurzel.join("Buch/001.png")
    );

    // Die Erkennung gibt den Zeilen ohne Lage eine, der Text bleibt in der Reihenfolge.
    let kopie = bilder::arbeitskopie_pfad(&p, &s).unwrap();
    let grau = image::open(&kopie).unwrap().into_luma8();
    let l = layout(&grau, Doppelseiten::Aus);
    let (_, paare) = zuordnen(&s, &l);
    let mut mit = s.clone();
    anwenden(&mut mit, &l, &paare);
    let danach: Vec<&str> = (0..mit.zeilen_anzahl())
        .filter_map(|i| mit.zeile(i)?.get("text")?.as_str())
        .filter(|t| !t.is_empty())
        .collect();
    assert_eq!(danach, text);
    assert!(mit.zeile(0).unwrap().get("y").is_some());

    // „Neue Fotos einlesen“ legt keine zweite Seite an, auch wenn das Foto noch nicht drinsteht.
    let liste = fotos_finden(&wurzel).unwrap();
    let b = einlesen(&p, &liste, FRIST, &AtomicBool::new(false), &mut |_, _| {});
    assert_eq!((b.angelegt, b.vorhanden, b.fehler), (0, 1, vec![]));

    // Dasselbe Foto noch einmal geht, ein anderes nicht (auch nicht mit anderer Endung).
    assert!(foto_ergaenzen(&p, &rel, &q).is_ok());
    let anderes = d.path().join("anderes.jpg");
    RgbImage::from_pixel(50, 50, Rgb([9, 9, 9]))
        .save(&anderes)
        .unwrap();
    assert!(foto_ergaenzen(&p, &rel, &anderes).is_err());
    assert_eq!(std::fs::read(wurzel.join("Buch/001.png")).unwrap(), vorher);
    assert!(!wurzel.join("Buch/001.jpg").exists());
}

#[test]
fn foto_das_nicht_geht() {
    let (d, mut p) = projekt();
    let kaputt = d.path().join("kaputt.jpg");
    std::fs::write(&kaputt, b"kein Bild").unwrap();
    assert!(foto_ergaenzen(&p, "1.json", &kaputt).is_err());
    assert!(foto_ergaenzen(&p, "1.json", &d.path().join("x.pdf")).is_err());
    assert_eq!(
        std::fs::read_dir(p.fotos.as_ref().unwrap())
            .unwrap()
            .count(),
        0
    );
    p.fotos = None;
    assert!(foto_ergaenzen(&p, "1.json", &kaputt).is_err());
}
