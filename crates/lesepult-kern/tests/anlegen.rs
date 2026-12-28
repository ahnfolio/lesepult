//! Neues Projekt aus einem Fotoordner und Weitergeben als eine Datei.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use image::{Rgb, RgbImage};
use lesepult_kern::anlegen::{
    Auftrag, Bericht, ablage_vorschlag, anlegen, einlesen, fotos_finden, name_pruefen, vorpruefen,
};
use lesepult_kern::layout::Doppelseiten;
use lesepult_kern::ort::{Muster, projekt_aus_ordner, seitendateien};
use lesepult_kern::paket::{ABGEBROCHEN, ansehen, auspacken, packen};
use lesepult_kern::seite::Seite;
use serde_json::Value;

const FRIST: Duration = Duration::from_secs(20);

/// Seite mit `zeilen` Schriftzeilen aus kurzen Strichen.
fn blatt(zeilen: u32) -> RgbImage {
    let mut b = RgbImage::from_pixel(900, 1200, Rgb([236, 230, 214]));
    for z in 0..zeilen {
        let y = 150 + z * 70;
        for wort in 0..8 {
            let x = 120 + wort * 82;
            for i in 0..56 {
                let h = 6 + (i * 7 + wort * 5) % 16;
                for dy in 0..h {
                    if i % 6 < 3 {
                        b.put_pixel(x + i, y + dy, Rgb([40, 34, 30]));
                    }
                }
            }
        }
    }
    b
}

fn foto(pfad: &Path, zeilen: u32) {
    std::fs::create_dir_all(pfad.parent().unwrap()).unwrap();
    blatt(zeilen).save(pfad).unwrap();
}

struct Ort {
    _tmp: tempfile::TempDir,
    fotos: PathBuf,
    arbeit: PathBuf,
    wurzel: PathBuf,
}

fn ort() -> Ort {
    let tmp = tempfile::tempdir().unwrap();
    let wurzel = dunce::canonicalize(tmp.path()).unwrap();
    let fotos = wurzel.join("Fotos Übung");
    std::fs::create_dir_all(&fotos).unwrap();
    Ort {
        fotos,
        arbeit: wurzel.join("arbeit"),
        wurzel,
        _tmp: tmp,
    }
}

impl Ort {
    fn auftrag(&self) -> Auftrag {
        Auftrag {
            name: "Tagebuch".into(),
            fotos: self.fotos.clone(),
            daten: ablage_vorschlag("Tagebuch", &self.fotos),
            doppelseiten: Doppelseiten::Auto,
            erste_seite: None,
        }
    }

    fn anlegen(&self) -> Bericht {
        let a = self.auftrag();
        let l = vorpruefen(&a, &[]).unwrap();
        anlegen(&a, &l, &self.arbeit, FRIST, &nie(), &mut |_, _| {}).unwrap()
    }
}

fn nie() -> AtomicBool {
    AtomicBool::new(false)
}

fn json(p: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
}

#[test]
fn namen() {
    assert_eq!(name_pruefen("  Tagebuch 1899 ").unwrap(), "Tagebuch 1899");
    for falsch in [
        "", "  ", "dickert", "a/b", "a:b", "a?", "CON", "com1.txt", "nul", "Ende.", ".x", "_x",
        "a\nb",
    ] {
        assert!(name_pruefen(falsch).is_err(), "{falsch:?}");
    }
    assert!(name_pruefen("Con\u{ad}rad").is_ok());
    assert!(name_pruefen(&"x".repeat(81)).is_err());
}

#[test]
fn projekt_aus_fotos() {
    let o = ort();
    foto(&o.fotos.join("Heft 1/Seite 10.JPG"), 8);
    foto(&o.fotos.join("Heft 1/Seite 2.jpeg"), 8);
    foto(&o.fotos.join("übrig.png"), 5);
    std::fs::write(o.fotos.join("IMG_1.HEIC"), b"x").unwrap();
    std::fs::write(o.fotos.join("Notiz.txt"), b"x").unwrap();
    std::fs::write(o.fotos.join(".DS_Store"), b"x").unwrap();
    let vorher = std::fs::read(o.fotos.join("übrig.png")).unwrap();

    let mut stufen = Vec::new();
    let a = o.auftrag();
    let l = vorpruefen(&a, &[]).unwrap();
    assert_eq!(
        l.fotos,
        ["übrig.png", "Heft 1/Seite 2.jpeg", "Heft 1/Seite 10.JPG"]
    );
    let b = anlegen(&a, &l, &o.arbeit, FRIST, &nie(), &mut |n, g| {
        stufen.push((n, g))
    })
    .unwrap();
    assert_eq!((b.angelegt, b.vorhanden), (3, 0), "{b:?}");
    assert!(b.fehler.is_empty() && !b.abgebrochen, "{b:?}");
    assert_eq!(b.fremd, ["IMG_1.HEIC"]);
    assert_eq!(stufen, [(0, 3), (1, 3), (2, 3), (3, 3)]);

    let p = projekt_aus_ordner(&a.daten, Some(&o.fotos), &o.arbeit).unwrap();
    assert_eq!(p.titel, "Tagebuch");
    assert_eq!(p.muster, Muster::Frei);
    assert_eq!(p.zusaetze, ["diktat", "eintraege"]);
    assert_eq!(p.doppelseiten, Doppelseiten::Auto);
    let seiten: Vec<String> = seitendateien(&p)
        .unwrap()
        .into_iter()
        .map(|(r, _)| r)
        .collect();
    assert_eq!(
        seiten,
        ["übrig.json", "Heft 1/Seite 2.json", "Heft 1/Seite 10.json"]
    );
    let s = json(&a.daten.join("Heft 1/Seite 10.json"));
    assert_eq!(s["foto"], "Heft 1/Seite 10.JPG");
    assert_eq!(s["bild"], "Seite 10.JPG");
    assert_eq!(s["arbeitskopie"], "_bilder/Heft 1/Seite 10.jpg");
    assert_eq!(s["status"], "offen");
    let zeilen = s["zeilen"].as_array().unwrap();
    assert!((7..=9).contains(&zeilen.len()), "{} Zeilen", zeilen.len());
    assert!(zeilen.iter().all(|z| z["text"] == ""));
    assert!(o.arbeit.join("_bilder/Heft 1/Seite 10.jpg").is_file());
    assert_eq!(std::fs::read(o.fotos.join("übrig.png")).unwrap(), vorher);
    // Keine Zwischendateien
    assert!(
        std::fs::read_dir(&a.daten)
            .unwrap()
            .flatten()
            .all(|e| !e.file_name().to_string_lossy().starts_with('~'))
    );
}

#[test]
fn zweiter_lauf_ergaenzt_nur() {
    let o = ort();
    foto(&o.fotos.join("S1.jpg"), 4);
    o.anlegen();
    let s1 = o.auftrag().daten.join("S1.json");
    let text = std::fs::read_to_string(&s1).unwrap().replacen(
        "\"text\": \"\"",
        "\"text\": \"Mein Text\"",
        1,
    );
    std::fs::write(&s1, &text).unwrap();
    foto(&o.fotos.join("S2.jpg"), 4);
    let b = o.anlegen();
    assert_eq!((b.angelegt, b.vorhanden), (1, 1), "{b:?}");
    assert_eq!(std::fs::read_to_string(&s1).unwrap(), text);
}

#[test]
fn ein_schlechtes_foto_haelt_nichts_auf() {
    let o = ort();
    foto(&o.fotos.join("gut.jpg"), 4);
    foto(&o.fotos.join("gleich.jpg"), 4);
    foto(&o.fotos.join("gleich.png"), 4);
    // hieße `projekt.json`
    foto(&o.fotos.join("projekt.jpg"), 4);
    foto(&o.fotos.join("a/b/c/tief.jpg"), 4);
    foto(&o.fotos.join("leer.jpg"), 0);
    std::fs::write(o.fotos.join("kaputt.jpg"), b"kein Bild").unwrap();
    let b = o.anlegen();
    assert_eq!(b.angelegt, 3, "{b:?}");
    assert_eq!(b.ohne_zeilen, ["leer.jpg"]);
    for name in ["gleich.png", "projekt.jpg", "a/b/c/tief.jpg", "kaputt.jpg"] {
        assert!(
            b.fehler.iter().any(|f| f.starts_with(name)),
            "{name}: {b:?}"
        );
    }
    assert_eq!(b.fehler.len(), 4, "{b:?}");
    let kaputt = b.fehler.iter().find(|f| f.starts_with("kaputt")).unwrap();
    assert!(kaputt.ends_with("kein JPG- oder PNG-Bild"), "{kaputt}");
    let daten = o.auftrag().daten;
    assert_eq!(json(&daten.join("projekt.json"))["muster"], "frei");
    assert!(!daten.join("kaputt.json").exists());
    // Beim zweiten Lauf gehört die Seite weiter zum ersten der gleichnamigen Fotos.
    let b = o.anlegen();
    assert_eq!((b.angelegt, b.vorhanden, b.fehler.len()), (0, 3, 4));
}

#[test]
fn ohne_seite_bleibt_nichts() {
    let o = ort();
    std::fs::write(o.fotos.join("kaputt.jpg"), b"kein Bild").unwrap();
    let b = o.anlegen();
    assert_eq!(b.angelegt, 0);
    assert!(!o.auftrag().daten.exists());
}

#[test]
fn vorpruefen_lehnt_ab() {
    let o = ort();
    let a = o.auftrag();
    assert!(vorpruefen(&a, &[]).unwrap_err().contains("keine Fotos"));
    std::fs::write(o.fotos.join("a.heic"), b"x").unwrap();
    assert!(vorpruefen(&a, &[]).unwrap_err().contains("a.heic"));
    foto(&o.fotos.join("S1.jpg"), 2);
    assert!(vorpruefen(&a, &[]).is_ok());
    // Gleicher Ordnername an anderer Stelle: teilte sich den Arbeitsordner.
    let anderswo = o.wurzel.join("x/tagebuch – abschrift");
    assert!(vorpruefen(&a, &[anderswo]).is_err());
    assert!(vorpruefen(&a, std::slice::from_ref(&a.daten)).is_ok());
    // Fremder Inhalt
    std::fs::create_dir_all(&a.daten).unwrap();
    std::fs::write(a.daten.join(".DS_Store"), b"x").unwrap();
    assert!(vorpruefen(&a, &[]).is_ok());
    std::fs::write(a.daten.join("Brief.docx"), b"x").unwrap();
    assert!(vorpruefen(&a, &[]).unwrap_err().contains("nicht leer"));
    // Ein anderes Projekt
    std::fs::write(
        a.daten.join("projekt.json"),
        r#"{"titel": "Leumund", "muster": "frei"}"#,
    )
    .unwrap();
    assert!(vorpruefen(&a, &[]).unwrap_err().contains("Leumund"));
    assert!(!o.arbeit.exists());
}

#[test]
fn abbrechen_und_weitermachen() {
    let o = ort();
    for i in 0..12 {
        foto(&o.fotos.join(format!("S{i}.jpg")), 3);
    }
    let a = o.auftrag();
    let l = vorpruefen(&a, &[]).unwrap();
    let halt = nie();
    let b = anlegen(&a, &l, &o.arbeit, FRIST, &halt, &mut |n, _| {
        if n == 1 {
            halt.store(true, Ordering::Relaxed);
        }
    })
    .unwrap();
    assert!(b.abgebrochen && b.angelegt >= 1 && b.angelegt < 12, "{b:?}");
    let rest = o.anlegen();
    assert_eq!(rest.angelegt + rest.vorhanden, 12, "{rest:?}");
}

#[test]
fn doppelseite_bekommt_haelften() {
    let o = ort();
    let mut b = RgbImage::from_pixel(1800, 1200, Rgb([236, 230, 214]));
    let blatt = blatt(8);
    for (x, y, p) in blatt.enumerate_pixels() {
        b.put_pixel(x, y, *p);
        b.put_pixel(x + 900, y, *p);
    }
    b.save(o.fotos.join("D1.png")).unwrap();
    let mut a = o.auftrag();
    a.doppelseiten = Doppelseiten::An;
    let l = vorpruefen(&a, &[]).unwrap();
    anlegen(&a, &l, &o.arbeit, FRIST, &nie(), &mut |_, _| {}).unwrap();
    let s = json(&a.daten.join("D1.json"));
    assert_eq!(s["doppelseite"], true);
    assert!((s["bund"].as_f64().unwrap() - 0.5).abs() < 0.1, "{s}");
    let teile: Vec<&str> = s["zeilen"]
        .as_array()
        .unwrap()
        .iter()
        .map(|z| z["seite_teil"].as_str().unwrap())
        .collect();
    assert_eq!(teile.first(), Some(&"links"));
    assert_eq!(teile.last(), Some(&"rechts"));
}

/// Zerlegte Umlaute (Mac) im Dateinamen: Die Seite nennt sie zusammengesetzt, das Foto wird
/// trotzdem gefunden.
#[test]
fn zerlegte_umlaute() {
    let o = ort();
    foto(&o.fotos.join("Bu\u{308}ch.jpg"), 3);
    let b = o.anlegen();
    assert_eq!(b.angelegt, 1, "{b:?}");
    let daten = o.auftrag().daten;
    assert_eq!(json(&daten.join("B\u{fc}ch.json"))["foto"], "B\u{fc}ch.jpg");
    let b = o.anlegen();
    assert_eq!((b.angelegt, b.vorhanden), (0, 1), "{b:?}");
}

// ---------- Weitergeben ----------

fn alle_dateien(o: &Path) -> Vec<(String, Vec<u8>)> {
    fn gehen(w: &Path, o: &Path, aus: &mut Vec<(String, Vec<u8>)>) {
        for e in std::fs::read_dir(o).unwrap().flatten() {
            if e.path().is_dir() {
                gehen(w, &e.path(), aus);
            } else {
                let rel = e.path().strip_prefix(w).unwrap().to_string_lossy().into();
                aus.push((rel, std::fs::read(e.path()).unwrap()));
            }
        }
    }
    let mut aus = Vec::new();
    gehen(o, o, &mut aus);
    aus.sort();
    aus
}

fn mit_projekt() -> (Ort, lesepult_kern::ort::Projekt) {
    let o = ort();
    foto(&o.fotos.join("Heft/S1.jpg"), 3);
    foto(&o.fotos.join("S2.jpg"), 3);
    o.anlegen();
    let daten = o.auftrag().daten;
    std::fs::create_dir_all(daten.join("_nachschlagen/eintraege")).unwrap();
    std::fs::write(daten.join("_nachschlagen/eintraege/e1.json"), b"{}").unwrap();
    let p = projekt_aus_ordner(&daten, Some(&o.fotos), &o.arbeit).unwrap();
    (o, p)
}

#[test]
fn hin_und_zurueck() {
    let (o, p) = mit_projekt();
    foto(&o.fotos.join("unbenutzt.jpg"), 1);
    std::fs::write(p.daten.join("~lesepult-x.tmp"), b"x").unwrap();
    let datei = o.wurzel.join("Tagebuch.lesepult");
    let mut letzter = (0, 0);
    let g = packen(&p, &datei, true, FRIST, &nie(), &mut |n, v| {
        letzter = (n, v)
    })
    .unwrap();
    assert_eq!((g.seiten, g.fotos), (2, 2), "{g:?}");
    assert!(g.fotos_fehlen.is_empty());
    assert_eq!(letzter.0, letzter.1);
    std::fs::remove_file(p.daten.join("~lesepult-x.tmp")).unwrap();

    let i = ansehen(&datei).unwrap();
    assert_eq!(i.titel, "Tagebuch");
    assert_eq!((i.seiten, i.fotos), (2, 2));

    let ablage = o.wurzel.join("Neu/Lesepult");
    let a = auspacken(&datei, &ablage, &|_| false, &nie(), &mut |_, _| {}).unwrap();
    assert_eq!(a.daten, ablage.join("Tagebuch/Tagebuch – Abschrift"));
    assert_eq!(alle_dateien(&a.daten), alle_dateien(&p.daten));
    let fotos = a.fotos.unwrap();
    assert_eq!(
        std::fs::read(fotos.join("Heft/S1.jpg")).unwrap(),
        std::fs::read(o.fotos.join("Heft/S1.jpg")).unwrap()
    );
    assert!(!fotos.join("unbenutzt.jpg").exists());

    // Noch einmal: eigener Ordner, eigener Name
    let b = auspacken(
        &datei,
        &ablage,
        &|n| n == "Tagebuch – Abschrift",
        &nie(),
        &mut |_, _| {},
    )
    .unwrap();
    assert_eq!(b.daten, ablage.join("Tagebuch 2/Tagebuch – Abschrift 2"));
    assert_eq!(std::fs::read_dir(&ablage).unwrap().count(), 2);
}

#[test]
fn ohne_fotos_und_mit_fehlenden() {
    let (o, p) = mit_projekt();
    let datei = o.wurzel.join("T.lesepult");
    let g = packen(&p, &datei, false, FRIST, &nie(), &mut |_, _| {}).unwrap();
    assert_eq!((g.seiten, g.fotos), (2, 0));
    let a = auspacken(
        &datei,
        &o.wurzel.join("n"),
        &|_| false,
        &nie(),
        &mut |_, _| {},
    )
    .unwrap();
    assert_eq!(a.fotos, None);

    std::fs::remove_file(o.fotos.join("S2.jpg")).unwrap();
    let g = packen(&p, &datei, true, FRIST, &nie(), &mut |_, _| {}).unwrap();
    assert_eq!(g.fotos, 1);
    assert!(g.fotos_fehlen[0].starts_with("S2.json"), "{g:?}");

    // Eine Abschrift, die gar kein Foto nennt, vermisst keins.
    std::fs::write(p.daten.join("S2.json"), br#"{"zeilen": []}"#).unwrap();
    let g = packen(&p, &datei, true, FRIST, &nie(), &mut |_, _| {}).unwrap();
    assert!(g.fotos_fehlen.is_empty(), "{g:?}");
}

/// Dickert ohne `projekt.json`: Das Muster kommt mit, Fotos werden über den Namen gefunden.
#[test]
fn dickert_ohne_projektdatei() {
    let o = ort();
    let daten = o.wurzel.join("Dickert");
    std::fs::create_dir_all(daten.join("VI")).unwrap();
    std::fs::write(
        daten.join("VI/SAM_9001.json"),
        r#"{"bild": "SAM_9001.JPG", "arbeitskopie": "_bilder/VI/SAM_9001.jpg", "zeilen": []}"#,
    )
    .unwrap();
    foto(&o.fotos.join("x/SAM_9001.JPG"), 2);
    let p = projekt_aus_ordner(&daten, Some(&o.fotos), &o.arbeit).unwrap();
    let datei = o.wurzel.join("D.lesepult");
    let g = packen(&p, &datei, true, FRIST, &nie(), &mut |_, _| {}).unwrap();
    assert_eq!((g.seiten, g.fotos), (1, 1), "{g:?}");
    let a = auspacken(
        &datei,
        &o.wurzel.join("n"),
        &|n| n == "Dickert",
        &nie(),
        &mut |_, _| {},
    )
    .unwrap();
    let q = projekt_aus_ordner(&a.daten, a.fotos.as_deref(), &o.arbeit).unwrap();
    assert_eq!(q.muster, Muster::Dickert);
    assert_eq!(q.zusaetze, p.zusaetze);
    let s = Seite::aus_bytes(&std::fs::read(a.daten.join("VI/SAM_9001.json")).unwrap()).unwrap();
    assert!(lesepult_kern::bilder::foto_finden(&q, &s).is_ok());
}

#[test]
fn abbruch_und_fehler_lassen_nichts_zurueck() {
    let (o, p) = mit_projekt();
    let datei = o.wurzel.join("T.lesepult");
    std::fs::write(&datei, b"alt").unwrap();
    let ja = AtomicBool::new(true);
    let e = packen(&p, &datei, true, FRIST, &ja, &mut |_, _| {}).unwrap_err();
    assert_eq!(e, ABGEBROCHEN);
    assert_eq!(std::fs::read(&datei).unwrap(), b"alt");
    assert!(ansehen(&datei).unwrap_err().contains("keine Projektdatei"));

    packen(&p, &datei, true, FRIST, &nie(), &mut |_, _| {}).unwrap();
    let ablage = o.wurzel.join("n");
    assert!(auspacken(&datei, &ablage, &|_| false, &ja, &mut |_, _| {}).is_err());
    assert_eq!(std::fs::read_dir(&ablage).unwrap().count(), 0);

    // Abgeschnitten
    let bytes = std::fs::read(&datei).unwrap();
    std::fs::write(&datei, &bytes[..bytes.len() / 2]).unwrap();
    assert!(ansehen(&datei).is_err());
    let da: Vec<_> = std::fs::read_dir(&o.wurzel)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with('~'))
        .collect();
    assert!(da.is_empty(), "{da:?}");
}

#[test]
fn boesartige_projektdatei() {
    use std::io::Write;
    let o = ort();
    let bauen = |verzeichnis: &str, name: &str| {
        let datei = o.wurzel.join("b.lesepult");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&datei).unwrap());
        let opt = zip::write::SimpleFileOptions::default();
        z.start_file("lesepult.json", opt).unwrap();
        z.write_all(verzeichnis.as_bytes()).unwrap();
        z.start_file(name, opt).unwrap();
        z.write_all(b"{}").unwrap();
        z.finish().unwrap();
        datei
    };
    let gut =
        r#"{"format": 1, "titel": "../../weg", "ordner": "..\\x/y", "seiten": 1, "fotos": 0}"#;
    let ablage = o.wurzel.join("innen/ablage");
    for name in [
        "Abschrift/../../../boese.json",
        "Abschrift/..\\..\\boese.json",
        "Abschrift//boese.json",
        "Abschrift/C:boese.json",
        "Fotos/../boese.json",
        "../boese.json",
        "/boese.json",
        "Anderes/x.json",
    ] {
        let datei = bauen(gut, name);
        assert!(
            auspacken(&datei, &ablage, &|_| false, &nie(), &mut |_, _| {}).is_err(),
            "{name}"
        );
    }
    let a = auspacken(
        &bauen(gut, "Abschrift/S1.json"),
        &ablage,
        &|_| false,
        &nie(),
        &mut |_, _| {},
    )
    .unwrap();
    assert!(a.daten.starts_with(&ablage), "{a:?}");
    assert_eq!(a.daten.strip_prefix(&ablage).unwrap().iter().count(), 2);
    assert!(
        alle_dateien(&o.wurzel)
            .iter()
            .all(|(n, _)| !n.contains("boese"))
    );
    let neuer = bauen(r#"{"format": 2}"#, "Abschrift/S1.json");
    assert!(ansehen(&neuer).unwrap_err().contains("aktualisieren"));
}

#[test]
fn neue_fotos_in_vorhandenem_projekt() {
    let (o, p) = mit_projekt();
    foto(&o.fotos.join("S3.jpg"), 3);
    let l = fotos_finden(&o.fotos).unwrap();
    let b = einlesen(&p, &l, FRIST, &nie(), &mut |_, _| {});
    assert_eq!((b.angelegt, b.vorhanden), (1, 2), "{b:?}");
}

/// Eine beschädigte Seite oder ein Name, der nicht überall geht: keine Datei.
#[test]
fn packen_lehnt_ab() {
    let (o, p) = mit_projekt();
    let datei = o.wurzel.join("T.lesepult");
    std::fs::write(p.daten.join("S7.json"), b"").unwrap();
    let e = packen(&p, &datei, false, FRIST, &nie(), &mut |_, _| {}).unwrap_err();
    assert!(e.contains("S7.json"), "{e}");
    std::fs::remove_file(p.daten.join("S7.json")).unwrap();
    assert!(!datei.exists());
    #[cfg(unix)]
    {
        let schlecht = p.daten.join("Seite 12:13.json");
        std::fs::copy(p.daten.join("S2.json"), &schlecht).unwrap();
        let e = packen(&p, &datei, false, FRIST, &nie(), &mut |_, _| {}).unwrap_err();
        assert!(e.contains("umbenennen"), "{e}");
        std::fs::remove_file(schlecht).unwrap();
    }
    #[cfg(target_os = "linux")]
    {
        std::fs::copy(p.daten.join("S2.json"), p.daten.join("s2.json")).unwrap();
        let e = packen(&p, &datei, false, FRIST, &nie(), &mut |_, _| {}).unwrap_err();
        assert!(e.contains("zweimal"), "{e}");
        std::fs::remove_file(p.daten.join("s2.json")).unwrap();
    }
    packen(&p, &datei, false, FRIST, &nie(), &mut |_, _| {}).unwrap();
}

#[test]
fn schwierige_fotonamen() {
    let o = ort();
    foto(&o.fotos.join("S1.jpg"), 2);
    // hieße auf Mac und Windows wie `projekt.json`
    foto(&o.fotos.join("Projekt.jpg"), 2);
    #[cfg(unix)]
    foto(&o.fotos.join("Seite 12:13.jpg"), 2);
    let b = o.anlegen();
    assert_eq!(b.angelegt, 1, "{b:?}");
    assert_eq!(b.fehler.len(), if cfg!(unix) { 2 } else { 1 }, "{b:?}");
}

#[test]
fn geloeschtes_projekt_gibt_den_namen_frei() {
    let o = ort();
    foto(&o.fotos.join("S1.jpg"), 2);
    let weg = o.wurzel.join("alt/Tagebuch – Abschrift");
    std::fs::create_dir_all(&weg).unwrap();
    assert!(vorpruefen(&o.auftrag(), std::slice::from_ref(&weg)).is_err());
    std::fs::remove_dir(&weg).unwrap();
    assert!(vorpruefen(&o.auftrag(), &[weg]).is_ok());
}
