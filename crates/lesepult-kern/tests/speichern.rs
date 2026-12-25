//! Tests zum Speichern, zur Sicherung, Zwischendatei-Aufräumung und Notablage.
//! Alle Daten stammen aus Kopien der mitgelieferten Testdaten unter `tempfile`.

use lesepult_kern::einstellungen::{self, AppEinstellungen};
use lesepult_kern::format::{formatieren, stand, stand_datei};
use lesepult_kern::notablage::Notablage;
use lesepult_kern::ort::{Projekt, projekt_aus_ordner};
use lesepult_kern::seite::Seite;
use lesepult_kern::speichern::{
    SpeicherFehler, als_kopie_sichern, ist_sperre, ist_windows_sperrcode, speichern, speichern_mit,
    zwischendateien_aufraeumen,
};
use serde_json::Value;
use std::fs;
use std::io::{Error, ErrorKind};
use std::path::Path;
use std::time::{Duration, SystemTime};

#[path = "gemeinsam/system.rs"]
mod system;

fn kopieren(von: &Path, nach: &Path) {
    fs::create_dir_all(nach).unwrap();
    for e in fs::read_dir(von).unwrap() {
        let e = e.unwrap();
        let ziel = nach.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            kopieren(&e.path(), &ziel);
        } else {
            fs::copy(e.path(), ziel).unwrap();
        }
    }
}

struct Versuch {
    _t: tempfile::TempDir,
    p: Projekt,
}

impl Versuch {
    fn neu() -> Versuch {
        let t = tempfile::tempdir().unwrap();
        let daten = t.path().join("daten");
        let quelle = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/daten/projekte/dickert");
        kopieren(&quelle, &daten);
        let p = projekt_aus_ordner(&daten, None, &t.path().join("arbeit")).unwrap();
        Versuch { _t: t, p }
    }
    fn datei(&self, rel: &str) -> std::path::PathBuf {
        self.p.daten.join(rel)
    }
    fn seite(&self, rel: &str) -> Seite {
        Seite::aus_bytes(&fs::read(self.datei(rel)).unwrap()).unwrap()
    }
    fn tmp_dateien(&self, ordner: &str) -> Vec<String> {
        fs::read_dir(self.datei(ordner))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("~lesepult-"))
            .collect()
    }
}

const REL: &str = "VI/SAM_9001.json";
const ZEIT: &str = "20261202-101500";

fn geaendert(mut s: Seite, text: &str) -> Seite {
    s.doc_mut()
        .insert("seite_kopf".into(), Value::String(text.into()));
    s
}

#[test]
fn speichern_schreibt_wie_python() {
    let v = Versuch::neu();
    let s = geaendert(v.seite(REL), "Taufen Februar 1878");
    let neu = speichern(&v.p, REL, &s, None, ZEIT).unwrap();
    let bytes = fs::read(v.datei(REL)).unwrap();
    assert_eq!(
        bytes,
        formatieren(&Value::Object(s.doc().clone())).into_bytes()
    );
    assert_eq!(neu, stand_datei(&v.datei(REL)).unwrap());
    assert_eq!(neu, stand(&bytes));
    assert!(v.tmp_dateien("VI").is_empty());
}

#[test]
fn neue_seite_ohne_sicherung() {
    let v = Versuch::neu();
    let s = v.seite(REL);
    speichern(&v.p, "VI/SAM_9005.json", &s, Some(""), ZEIT).unwrap();
    assert!(v.datei("VI/SAM_9005.json").is_file());
    assert!(!v.p.sicherung().exists());
}

#[test]
fn sicherung_beim_zweiten_speichern() {
    let v = Versuch::neu();
    let alt = fs::read(v.datei(REL)).unwrap();
    let s = geaendert(v.seite(REL), "neu");
    speichern(&v.p, REL, &s, None, ZEIT).unwrap();
    let sich = v.p.sicherung().join("VI/SAM_9001.20261202-101500.json");
    assert_eq!(fs::read(sich).unwrap(), alt);
}

#[test]
fn konflikt_schreibt_nicht() {
    let v = Versuch::neu();
    let erwartet = stand_datei(&v.datei(REL)).unwrap();
    let s = geaendert(v.seite(REL), "meine Fassung");
    fs::write(v.datei(REL), b"{\"zeilen\": [], \"fremd\": 1}\n").unwrap();
    let fremd = fs::read(v.datei(REL)).unwrap();
    let e = speichern(&v.p, REL, &s, Some(&erwartet), ZEIT).unwrap_err();
    assert_eq!(
        e,
        SpeicherFehler::Konflikt {
            jetzt: stand(&fremd)
        }
    );
    assert_eq!(
        e.to_string(),
        "Die Seite wurde inzwischen anderswo geändert (andere App, anderer Rechner oder Werkzeug). Bitte neu laden."
    );
    assert_eq!(fs::read(v.datei(REL)).unwrap(), fremd);
    assert!(v.tmp_dateien("VI").is_empty());
    assert!(!v.p.sicherung().exists());
}

#[test]
fn gesperrt_nach_25_versuchen() {
    let v = Versuch::neu();
    let vorher = fs::read(v.datei(REL)).unwrap();
    let s = geaendert(v.seite(REL), "neu");
    let mut aufrufe = 0;
    let mut pausen = Vec::new();
    let e = speichern_mit(
        &v.p,
        REL,
        &s,
        None,
        ZEIT,
        &mut |_, _| {
            aufrufe += 1;
            Err(Error::from(ErrorKind::PermissionDenied))
        },
        &mut |d| pausen.push(d),
    )
    .unwrap_err();
    assert_eq!(e, SpeicherFehler::Gesperrt);
    assert_eq!(
        e.to_string(),
        "Die Datei ist gerade gesperrt (eine andere App synchronisiert vermutlich gerade). Die App versucht es gleich noch einmal."
    );
    assert_eq!(aufrufe, 25);
    let soll: Vec<Duration> = (0..24)
        .map(|n| Duration::from_secs_f64(0.2 + n as f64 * 0.05))
        .collect();
    assert_eq!(pausen, soll);
    assert_eq!(fs::read(v.datei(REL)).unwrap(), vorher);
    assert!(v.tmp_dateien("VI").is_empty());
}

#[test]
fn gesperrt_dann_frei() {
    let v = Versuch::neu();
    let s = geaendert(v.seite(REL), "neu");
    let mut n = 0;
    let mut pausen = 0;
    let neu = speichern_mit(
        &v.p,
        REL,
        &s,
        None,
        ZEIT,
        &mut |von, nach| {
            n += 1;
            if n <= 3 {
                Err(Error::from(ErrorKind::PermissionDenied))
            } else {
                fs::rename(von, nach)
            }
        },
        &mut |_| pausen += 1,
    )
    .unwrap();
    assert_eq!((n, pausen), (4, 3));
    assert_eq!(neu, stand_datei(&v.datei(REL)).unwrap());
    assert!(v.tmp_dateien("VI").is_empty());
}

#[test]
fn anderer_fehler_wird_nicht_wiederholt() {
    let v = Versuch::neu();
    let s = geaendert(v.seite(REL), "neu");
    let mut n = 0;
    let e = speichern_mit(
        &v.p,
        REL,
        &s,
        None,
        ZEIT,
        &mut |_, _| {
            n += 1;
            Err(Error::other("Platte voll"))
        },
        &mut |_| panic!("keine Pause"),
    )
    .unwrap_err();
    assert!(matches!(e, SpeicherFehler::Io(m) if m.contains("Platte voll")));
    assert_eq!(n, 1);
    assert!(v.tmp_dateien("VI").is_empty());
}

#[test]
fn fremde_pfade_abgelehnt() {
    let v = Versuch::neu();
    let s = v.seite(REL);
    for rel in ["../x.json", "glossar.json", "VI/notiz.json", "/etc/x.json"] {
        let e = speichern(&v.p, rel, &s, None, ZEIT).unwrap_err();
        assert!(matches!(e, SpeicherFehler::KeinSeitenpfad(_)), "{rel}");
    }
    assert!(!v.p.daten.parent().unwrap().join("x.json").exists());
    let a = speichern(&v.p, "../x.json", &s, None, ZEIT).unwrap_err();
    assert_eq!(a.to_string(), "Pfad außerhalb");
    let b = speichern(&v.p, "glossar.json", &s, None, ZEIT).unwrap_err();
    assert_eq!(b.to_string(), "kein Abschriftpfad");
}

#[test]
fn verlinkter_datenordner_geht() {
    let v = Versuch::neu();
    let link = v._t.path().join("link");
    system::ordner_verknuepfen(&v.p.daten, &link);
    let mut p = v.p.clone();
    p.daten = link;
    let s = geaendert(v.seite(REL), "ueber Link");
    speichern(&p, REL, &s, None, ZEIT).unwrap();
    assert!(
        fs::read_to_string(v.datei(REL))
            .unwrap()
            .contains("ueber Link")
    );
    assert!(
        v.p.sicherung()
            .join("VI/SAM_9001.20261202-101500.json")
            .is_file()
    );
}

#[test]
fn seite_ohne_zeilen_wird_nie_geschrieben() {
    let v = Versuch::neu();
    let vorher = fs::read(v.datei(REL)).unwrap();
    let mut s = v.seite(REL);
    s.doc_mut().shift_remove("zeilen");
    let e = speichern(&v.p, REL, &s, None, ZEIT).unwrap_err();
    assert!(matches!(e, SpeicherFehler::Io(_)));
    assert_eq!(fs::read(v.datei(REL)).unwrap(), vorher);
}

#[test]
fn kopie_sichern() {
    let v = Versuch::neu();
    let s = geaendert(v.seite(REL), "Kopie");
    let pfad = als_kopie_sichern(&v.p, REL, &s, "vor-import", ZEIT).unwrap();
    assert_eq!(
        pfad,
        v.p.sicherung()
            .join("VI/SAM_9001.20261202-101500.vor-import.json")
    );
    assert_eq!(fs::read(pfad).unwrap(), s.zu_bytes());
    assert!(als_kopie_sichern(&v.p, "../x.json", &s, "z", ZEIT).is_err());
    let pfad = als_kopie_sichern(&v.p, REL, &s, "a/b", ZEIT).unwrap();
    assert_eq!(pfad.parent().unwrap(), v.p.sicherung().join("VI"));
}

fn alt(pfad: &Path, minuten: u64, jetzt: SystemTime) {
    fs::write(pfad, b"x").unwrap();
    let f = fs::File::options().write(true).open(pfad).unwrap();
    f.set_modified(jetzt - Duration::from_secs(minuten * 60))
        .unwrap();
}

#[test]
fn aufraeumen_nur_alte() {
    let v = Versuch::neu();
    let jetzt = SystemTime::now();
    alt(&v.datei("VI/~lesepult-alt.tmp"), 11, jetzt);
    alt(&v.datei("VI/~lesepult-neu.tmp"), 2, jetzt);
    assert_eq!(zwischendateien_aufraeumen(&v.p, jetzt), 1);
    assert!(!v.datei("VI/~lesepult-alt.tmp").exists());
    assert!(v.datei("VI/~lesepult-neu.tmp").exists());
}

#[test]
fn aufraeumen_auch_dickert_und_nur_in_seitenordnern() {
    let v = Versuch::neu();
    let jetzt = SystemTime::now();
    alt(&v.datei("VII/~dickert-1.tmp"), 30, jetzt);
    alt(&v.datei("VI/~anderes-1.tmp"), 30, jetzt);
    fs::create_dir_all(v.datei("leer")).unwrap();
    alt(&v.datei("leer/~lesepult-x.tmp"), 30, jetzt);
    assert_eq!(zwischendateien_aufraeumen(&v.p, jetzt), 1);
    assert!(v.datei("VI/~anderes-1.tmp").exists());
    assert!(v.datei("leer/~lesepult-x.tmp").exists());
}

#[test]
fn notablage_ablegen_liste_entfernen() {
    let v = Versuch::neu();
    let t = tempfile::tempdir().unwrap();
    let n = Notablage::neu(t.path().join("not"));
    assert!(n.liste().is_empty());
    let s = geaendert(v.seite(REL), "Not");
    n.ablegen("Dickert/Test: 1", REL, &s, Some("abc")).unwrap();
    n.ablegen("frei", "Heft 1/a.json", &s, None).unwrap();
    let mut l = n.liste();
    l.sort_by(|a, b| a.projekt.cmp(&b.projekt));
    assert_eq!(l.len(), 2);
    assert_eq!(l[0].projekt, "Dickert/Test: 1");
    assert_eq!(l[0].rel, REL);
    assert_eq!(l[0].erwartet.as_deref(), Some("abc"));
    assert_eq!(l[0].seite.zu_bytes(), s.zu_bytes());
    assert_eq!(l[1].erwartet, None);
    // Nochmal ablegen überschreibt statt zu verdoppeln.
    n.ablegen("frei", "Heft 1/a.json", &s, Some("x")).unwrap();
    assert_eq!(n.liste().len(), 2);
    n.entfernen("Dickert/Test: 1", REL);
    n.entfernen("gibt/es/nicht", "x.json");
    let l = n.liste();
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].erwartet.as_deref(), Some("x"));
}

#[test]
fn notablage_liste_ueberspringt_unlesbares() {
    let v = Versuch::neu();
    let t = tempfile::tempdir().unwrap();
    let n = Notablage::neu(t.path().to_path_buf());
    n.ablegen("p", REL, &v.seite(REL), None).unwrap();
    fs::write(t.path().join("kaputt.json"), b"{nicht json").unwrap();
    fs::write(t.path().join("fremd.json"), b"{\"a\": 1}").unwrap();
    fs::create_dir(t.path().join("ordner.json")).unwrap();
    fs::write(t.path().join("text.txt"), b"x").unwrap();
    assert_eq!(n.liste().len(), 1);
    // Die unlesbaren Dateien (nicht Ordner, nicht andere Endungen) nennt `unlesbare`.
    assert_eq!(
        n.unlesbare(),
        vec![t.path().join("fremd.json"), t.path().join("kaputt.json")]
    );
    // Ordner fehlt ganz: leere Liste, kein Absturz.
    assert!(Notablage::neu(t.path().join("nix")).liste().is_empty());
    assert!(Notablage::neu(t.path().join("nix")).unlesbare().is_empty());
    // Löschen nur, solange unlesbar, und nur im Ordner der Notablage.
    let gut = n.liste()[0].clone();
    let gut_pfad = fs::read_dir(t.path())
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.extension().is_some_and(|x| x == "json") && p.is_file() && !n.unlesbare().contains(p)
        })
        .unwrap();
    assert!(n.unlesbar_entfernen(&gut_pfad).is_err());
    assert_eq!(n.liste()[0].rel, gut.rel);
    assert!(n.unlesbar_entfernen(&t.path().join("ordner.json")).is_err());
    assert!(n.unlesbar_entfernen(&t.path().join("kaputt.json")).is_ok());
    assert!(!t.path().join("kaputt.json").exists());
}

/// R52: Beiseitelegen behält Inhalt, Kennung und Änderungszeit, ersetzt nie eine Datei;
/// die Liste nennt alle Notfassungen einer Seite; entfernt wird nur genau die gemeinte.
#[test]
fn notablage_beiseitelegen_mehrere_je_seite() {
    let v = Versuch::neu();
    let t = tempfile::tempdir().unwrap();
    let n = Notablage::neu(t.path().join("not"));
    let s = geaendert(v.seite(REL), "Vorige");
    n.ablegen("p", REL, &s, Some("abc")).unwrap();
    let haupt = n.datei("p", REL);
    let vorher = n.liste().remove(0);
    assert_eq!(vorher.datei, haupt);
    let id = vorher.id.clone().expect("Kennung");
    let zeit = fs::metadata(&haupt).unwrap().modified().unwrap();

    // Ein Name, den es schon gibt, wird nie ersetzt.
    let besetzt = n.nebendatei("p", REL, "20261204-140205");
    fs::write(&besetzt, b"fremd").unwrap();
    let neben = n.beiseitelegen(&haupt, "20261204-140205").unwrap();
    assert_eq!(neben, n.nebendatei("p", REL, "20261204-140205-2"));
    assert_eq!(fs::read(&besetzt).unwrap(), b"fremd");
    assert!(!haupt.exists());
    assert_eq!(fs::metadata(&neben).unwrap().modified().unwrap(), zeit);

    // Eine neue Hauptdatei daneben: beide werden gelistet.
    let s2 = geaendert(v.seite(REL), "Jetzt");
    n.schreiben(&haupt, "eigen-1", "p", REL, &s2, Some("abc"))
        .unwrap();
    let l = n.liste();
    assert_eq!(l.len(), 2);
    assert!(
        l.iter()
            .any(|e| e.ist(Some(&id), &haupt) && e.datei == neben)
    );
    assert!(
        l.iter()
            .any(|e| e.id.as_deref() == Some("eigen-1") && e.datei == haupt)
    );

    // Entfernen nur, wenn dort genau diese Notfassung liegt.
    assert!(!n.notfassung_entfernen(&haupt, Some(&id), "p", REL).unwrap());
    assert!(!n.notfassung_entfernen(&neben, Some(&id), "q", REL).unwrap());
    assert!(!n.notfassung_entfernen(&besetzt, None, "p", REL).unwrap());
    assert!(n.notfassung_entfernen(&neben, Some(&id), "p", REL).unwrap());
    assert!(!neben.exists());
    assert!(haupt.exists());
    assert!(besetzt.exists(), "unlesbar: bleibt");
    assert!(!n.notfassung_entfernen(&neben, Some(&id), "p", REL).unwrap());
}

/// Klein a (Runde 5): Eine Datei, die sich gerade nicht lesen lässt (Plattenfehler, etwa
/// eine Sperre), wird nie gelöscht, nur eine mit ungültigem Inhalt.
#[test]
fn notablage_unlesbar_nur_bei_ungueltigem_inhalt_loeschen() {
    let t = tempfile::tempdir().unwrap();
    let n = Notablage::neu(t.path().to_path_buf());
    let gesperrt = t.path().join("gesperrt.json");
    fs::write(&gesperrt, b"{\"projekt\": 1}").unwrap();
    let Some(sperre) = system::UnlesbareDatei::neu(&gesperrt) else {
        return; // läuft mit Rechten, die jede Sperre übergehen
    };
    assert_eq!(n.unlesbare(), vec![gesperrt.clone()], "gelistet");
    let fehler = n.unlesbar_entfernen(&gesperrt).unwrap_err();
    assert!(
        fehler.to_string().contains("gerade nicht lesbar"),
        "{fehler}"
    );
    drop(sperre);
    assert!(gesperrt.exists(), "nicht gelöscht");
    assert!(n.unlesbar_entfernen(&gesperrt).is_ok());
    assert!(!gesperrt.exists());
}

#[test]
fn windows_sperrcodes() {
    // CPython: Win32-Fehler 19..=36 sind PermissionError (u. a. 32 Sharing, 33 Lock).
    for c in [5, 19, 32, 33, 36] {
        assert!(ist_windows_sperrcode(c), "{c}");
    }
    for c in [2, 18, 37, 0] {
        assert!(!ist_windows_sperrcode(c), "{c}");
    }
    assert!(ist_sperre(&Error::from(ErrorKind::PermissionDenied)));
    assert!(!ist_sperre(&Error::other("x")));
}

#[cfg(windows)]
#[test]
fn sharing_violation_wird_wiederholt() {
    let v = Versuch::neu();
    let s = geaendert(v.seite(REL), "neu");
    let mut n = 0;
    speichern_mit(
        &v.p,
        REL,
        &s,
        None,
        ZEIT,
        &mut |von, nach| {
            n += 1;
            if n == 1 {
                Err(Error::from_raw_os_error(32))
            } else {
                fs::rename(von, nach)
            }
        },
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(n, 2);
}

#[test]
fn stand_stammt_aus_geschriebenen_bytes() {
    let v = Versuch::neu();
    let s = geaendert(v.seite(REL), "neu");
    let ziel = v.datei(REL);
    let neu = speichern_mit(
        &v.p,
        REL,
        &s,
        None,
        ZEIT,
        &mut |von, nach| {
            fs::rename(von, nach)?;
            fs::write(nach, b"fremd")
        },
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(neu, stand(&s.zu_bytes()));
    assert_ne!(neu, stand_datei(&ziel).unwrap());
}

#[test]
fn sicherung_wird_nie_ueberschrieben() {
    let v = Versuch::neu();
    let erste = fs::read(v.datei(REL)).unwrap();
    let s1 = geaendert(v.seite(REL), "eins");
    speichern(&v.p, REL, &s1, None, ZEIT).unwrap();
    let zweite = fs::read(v.datei(REL)).unwrap();
    let s2 = geaendert(v.seite(REL), "zwei");
    speichern(&v.p, REL, &s2, None, ZEIT).unwrap();
    let dritte = fs::read(v.datei(REL)).unwrap();
    let s3 = geaendert(v.seite(REL), "drei");
    speichern(&v.p, REL, &s3, None, ZEIT).unwrap();
    let d = v.p.sicherung().join("VI");
    assert_eq!(
        fs::read(d.join("SAM_9001.20261202-101500.json")).unwrap(),
        erste
    );
    assert_eq!(
        fs::read(d.join("SAM_9001.20261202-101500.2.json")).unwrap(),
        zweite
    );
    assert_eq!(
        fs::read(d.join("SAM_9001.20261202-101500.3.json")).unwrap(),
        dritte
    );
}

#[test]
fn zusatz_ohne_windows_sonderzeichen() {
    let v = Versuch::neu();
    let s = v.seite(REL);
    let pfad = als_kopie_sichern(&v.p, REL, &s, "a/b\\c:d*e?f\"g<h>i|j\u{1}k. ", ZEIT).unwrap();
    let n = pfad.file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(n, "SAM_9001.20261202-101500.a_b_c_d_e_f_g_h_i_j_k__.json");
}

#[test]
fn erwartet_bei_fehlender_datei_ist_konflikt() {
    let v = Versuch::neu();
    let s = v.seite(REL);
    let e = speichern(&v.p, "VI/SAM_9007.json", &s, Some("abc"), ZEIT).unwrap_err();
    assert_eq!(
        e,
        SpeicherFehler::Konflikt {
            jetzt: String::new()
        }
    );
    assert!(!v.datei("VI/SAM_9007.json").exists());
}

#[test]
fn erwartet_leer_bei_vorhandener_datei_ist_konflikt() {
    // Python: stand(ziel) != "" -> Konflikt.
    let v = Versuch::neu();
    let vorher = fs::read(v.datei(REL)).unwrap();
    let s = geaendert(v.seite(REL), "neu");
    let e = speichern(&v.p, REL, &s, Some(""), ZEIT).unwrap_err();
    assert_eq!(
        e,
        SpeicherFehler::Konflikt {
            jetzt: stand(&vorher)
        }
    );
    assert_eq!(fs::read(v.datei(REL)).unwrap(), vorher);
}

#[test]
fn kopie_ueberschreibt_keine_sicherung() {
    let v = Versuch::neu();
    let erste = fs::read(v.datei(REL)).unwrap();
    // Zwei Speichervorgänge in einer Sekunde: .json und .2.json gehören `speichern`.
    let s1 = geaendert(v.seite(REL), "eins");
    speichern(&v.p, REL, &s1, None, ZEIT).unwrap();
    let zweite = fs::read(v.datei(REL)).unwrap();
    let s2 = geaendert(v.seite(REL), "zwei");
    speichern(&v.p, REL, &s2, None, ZEIT).unwrap();
    let d = v.p.sicherung().join("VI");
    // `zusatz` "2" träfe genau `<Name>.<zeit>.2.json`: es darf nichts überschrieben werden.
    let kopie = geaendert(v.seite(REL), "Kopie");
    let pfad = als_kopie_sichern(&v.p, REL, &kopie, "2", ZEIT).unwrap();
    assert_eq!(
        fs::read(d.join("SAM_9001.20261202-101500.json")).unwrap(),
        erste
    );
    assert_eq!(
        fs::read(d.join("SAM_9001.20261202-101500.2.json")).unwrap(),
        zweite
    );
    assert_eq!(pfad, d.join("SAM_9001.20261202-101500.2.2.json"));
    assert_eq!(fs::read(&pfad).unwrap(), kopie.zu_bytes());
    // Zweite Kopie mit gleichem Zusatz: ebenfalls neu, nie überschrieben.
    let kopie2 = geaendert(v.seite(REL), "Kopie zwei");
    let pfad2 = als_kopie_sichern(&v.p, REL, &kopie2, "2", ZEIT).unwrap();
    assert_eq!(pfad2, d.join("SAM_9001.20261202-101500.2.3.json"));
    assert_eq!(fs::read(&pfad).unwrap(), kopie.zu_bytes());
}

// ---------- Ruling R110: Notablage und Einstellungen bei gesperrter Datei ----------

/// Fehler eines Umbenennens, dessen Ziel jemand offen hält (Windows: 32).
fn gesperrt() -> Error {
    if cfg!(windows) {
        Error::from_raw_os_error(32)
    } else {
        Error::from(ErrorKind::PermissionDenied)
    }
}

type Umbenennen<'a> = dyn FnMut(&Path, &Path) -> std::io::Result<()> + 'a;
type Schreiben<'a> = dyn Fn(&mut Umbenennen, &mut dyn FnMut(Duration)) -> std::io::Result<()> + 'a;

/// Schreibt mit `schreiben` einmal bei anfangs (3 Mal) und einmal bei dauernd gesperrtem Ziel
/// `datei`, das schon einen alten Inhalt hat: erst klappt es nach drei Pausen; dann kommt nach
/// 25 Versuchen ein Fehler, und die Datei ist unverändert. Nie bleibt eine Zwischendatei.
fn bei_sperre(datei: &Path, schreiben: &Schreiben) {
    let nur_die_datei = || {
        let namen: Vec<_> = fs::read_dir(datei.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(namen, [datei], "keine Zwischendatei bleibt");
    };
    let alt = fs::read(datei).unwrap();
    let (mut aufrufe, mut pausen) = (0, Vec::new());
    schreiben(
        &mut |von, nach| {
            aufrufe += 1;
            assert_eq!(fs::read(nach).unwrap(), alt, "bis dahin die alte Datei");
            if aufrufe <= 3 {
                Err(gesperrt())
            } else {
                fs::rename(von, nach)
            }
        },
        &mut |d| pausen.push(d),
    )
    .unwrap();
    assert_eq!(aufrufe, 4);
    assert_eq!(pausen, [200, 250, 300].map(Duration::from_millis));
    let neu = fs::read(datei).unwrap();
    assert_ne!(neu, alt);
    nur_die_datei();

    let mut aufrufe = 0;
    let fehler = schreiben(
        &mut |_, _| {
            aufrufe += 1;
            Err(gesperrt())
        },
        &mut |_| {},
    )
    .unwrap_err();
    assert_eq!(aufrufe, 25);
    assert!(fehler.to_string().contains("gerade gesperrt"), "{fehler}");
    assert_eq!(fs::read(datei).unwrap(), neu, "die alte Datei bleibt");
    nur_die_datei();
}

#[test]
fn notablage_bei_sperre() {
    let v = Versuch::neu();
    let t = tempfile::tempdir().unwrap();
    let n = Notablage::neu(t.path().join("notablage"));
    n.ablegen("p", REL, &v.seite(REL), None).unwrap();
    let ziel = n.datei("p", REL);
    let neu = geaendert(v.seite(REL), "Notfassung");
    bei_sperre(&ziel, &|umbenennen, warten| {
        n.schreiben_mit(&ziel, "id", ("p", REL), &neu, None, umbenennen, warten)
    });
    let l = n.liste();
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].seite.zu_bytes(), neu.zu_bytes());
}

#[test]
fn einstellungen_bei_sperre() {
    let t = tempfile::tempdir().unwrap();
    let datei = t.path().join("einstellungen.json");
    AppEinstellungen::default().speichern(&datei).unwrap();
    let neu = AppEinstellungen {
        schriftgroesse: 17,
        ..AppEinstellungen::default()
    };
    bei_sperre(&datei, &|umbenennen, warten| {
        neu.speichern_mit(&datei, umbenennen, warten)
    });
    assert_eq!(einstellungen::laden(&datei).unwrap(), neu);
}

/// Dieselbe Lage echt: Windows verweigert das Ersetzen einer Datei, die jemand exklusiv
/// offen hält; sobald sie zugeht, klappt es.
#[cfg(windows)]
#[test]
fn einstellungen_echte_sperre() {
    let t = tempfile::tempdir().unwrap();
    let datei = t.path().join("einstellungen.json");
    let e = AppEinstellungen::default();
    e.speichern(&datei).unwrap();
    let mut sperre = system::UnlesbareDatei::neu(&datei);
    assert!(sperre.is_some());
    let mut pausen = 0;
    e.speichern_mit(&datei, &mut |von, nach| fs::rename(von, nach), &mut |_| {
        pausen += 1;
        if pausen == 2 {
            sperre = None;
        }
    })
    .unwrap();
    assert_eq!(pausen, 2);
}

// ---------- Ruling R111: Vor jedem Versuch neu vergleichen ----------

/// Während auf die Sperre gewartet wird, legt Nextcloud eine fremde Fassung hin: Konflikt
/// mit deren `stand`, die fremde Datei bleibt, keine Zwischendatei.
#[test]
fn fremde_fassung_beim_warten_ist_konflikt() {
    let v = Versuch::neu();
    let vorher = fs::read(v.datei(REL)).unwrap();
    let fremd = geaendert(v.seite(REL), "vom anderen Rechner").zu_bytes();
    let mut aufrufe = 0;
    let e = speichern_mit(
        &v.p,
        REL,
        &geaendert(v.seite(REL), "eigene"),
        Some(&stand(&vorher)),
        ZEIT,
        &mut |_, _| {
            aufrufe += 1;
            Err(gesperrt())
        },
        &mut |_| fs::write(v.datei(REL), &fremd).unwrap(),
    )
    .unwrap_err();
    assert_eq!(
        e,
        SpeicherFehler::Konflikt {
            jetzt: stand(&fremd)
        }
    );
    assert_eq!(aufrufe, 1, "danach kein Umbenennen mehr");
    assert_eq!(fs::read(v.datei(REL)).unwrap(), fremd);
    assert!(v.tmp_dateien("VI").is_empty());
}

/// Dasselbe für eine Seite, die es beim ersten Vergleich noch nicht gab.
#[test]
fn neue_fremde_seite_beim_warten_ist_konflikt() {
    let v = Versuch::neu();
    let rel = "VI/SAM_9007.json";
    let e = speichern_mit(
        &v.p,
        rel,
        &v.seite(REL),
        Some(""),
        ZEIT,
        &mut |_, _| Err(gesperrt()),
        &mut |_| fs::write(v.datei(rel), b"fremd").unwrap(),
    )
    .unwrap_err();
    assert_eq!(
        e,
        SpeicherFehler::Konflikt {
            jetzt: stand(b"fremd")
        }
    );
    assert_eq!(fs::read(v.datei(rel)).unwrap(), b"fremd");
    assert!(v.tmp_dateien("VI").is_empty());
}

/// Nachschlag-Einträge gehen durch denselben Weg (mit ihrer eigenen Konfliktmeldung).
#[test]
fn fremder_eintrag_beim_warten_ist_konflikt() {
    use lesepult_kern::nachschlagen::{self, Nachschlag};
    let t = tempfile::tempdir().unwrap();
    let n = Nachschlag {
        id: "probe".into(),
        stichwort: "Probe".into(),
        ..Nachschlag::default()
    };
    let erwartet = nachschlagen::speichern(t.path(), &n, None, ZEIT).unwrap();
    let datei = t.path().join("eintraege").join("probe.json");
    let e = nachschlagen::speichern_mit(
        t.path(),
        &n,
        Some(&erwartet),
        ZEIT,
        &mut |_, _| Err(gesperrt()),
        &mut |_| fs::write(&datei, b"fremd").unwrap(),
    )
    .unwrap_err();
    assert_eq!(
        e,
        SpeicherFehler::EintragKonflikt {
            jetzt: stand(b"fremd")
        }
    );
    assert_eq!(fs::read(&datei).unwrap(), b"fremd");
    let namen = fs::read_dir(datei.parent().unwrap()).unwrap().count();
    assert_eq!(namen, 1, "keine Zwischendatei bleibt");
}
