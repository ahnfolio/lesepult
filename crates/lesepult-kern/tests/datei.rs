//! Tests zum Lesen mit Frist. Alle Daten sind erfunden und liegen unter `tempfile`.

use lesepult_kern::datei::{
    FristFehler, Lesefehler, SeitenFehler, haengende, lesen, lesen_mit, mit_frist,
    mit_frist_ergebnis, seite_lesen,
};
use lesepult_kern::fehler::Fehler;
use lesepult_kern::format::stand;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Tests, die eine Frist überschreiten, laufen nacheinander: Der Zähler `haengende()`
/// gilt für den ganzen Prozess, und die Tests laufen sonst gleichzeitig.
static SERIE: Mutex<()> = Mutex::new(());

fn serie() -> std::sync::MutexGuard<'static, ()> {
    SERIE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Wartet (höchstens 10 s), bis `haengende()` den Wert erreicht hat.
fn warte_auf(soll: usize) -> bool {
    let ende = Instant::now() + Duration::from_secs(10);
    while Instant::now() < ende {
        if haengende() == soll {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    haengende() == soll
}

#[test]
fn frist_ueberschritten() {
    let _s = serie();
    assert!(warte_auf(0));
    let r = mit_frist(Duration::from_millis(100), || {
        std::thread::sleep(Duration::from_millis(1500));
        7
    });
    assert_eq!(r, None);
    assert!(haengende() >= 1, "Zähler direkt nach der Frist");
    assert!(warte_auf(0), "nach dem Ende der Arbeit wieder 0");
}

#[test]
fn rechtzeitig_liefert_wert_und_zaehlt_nichts() {
    let _s = serie();
    assert!(warte_auf(0));
    let r = mit_frist(Duration::from_secs(10), || 41 + 1);
    assert_eq!(r, Some(42));
    assert_eq!(haengende(), 0);
}

#[test]
fn fehlende_datei() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join("nix.json");
    match lesen(&p, Duration::from_secs(10)) {
        Err(Lesefehler::Fehlt(q)) => assert_eq!(q, p),
        a => panic!("erwartet Fehlt, war {a:?}"),
    }
}

#[test]
fn lesen_liefert_bytes() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join("a.json");
    std::fs::write(&p, b"abc").unwrap();
    assert_eq!(lesen(&p, Duration::from_secs(10)).unwrap(), b"abc");
}

#[test]
fn ordner_statt_datei_ist_io_fehler() {
    let t = tempfile::tempdir().unwrap();
    assert!(matches!(
        lesen(t.path(), Duration::from_secs(10)),
        Err(Lesefehler::Io(_, _))
    ));
}

#[test]
fn haengendes_lesen_meldet_frist_mit_pfad_und_sekunden() {
    let _s = serie();
    assert!(warte_auf(0));
    let p = Path::new("/erfunden/Band/SAM_1.json");
    let f = lesen_mit(p, Duration::from_millis(100), |_| {
        std::thread::sleep(Duration::from_millis(1500));
        Ok(Vec::new())
    })
    .unwrap_err();
    assert!(matches!(&f, Lesefehler::Frist(q, _) if q == p));
    let text = f.to_string();
    assert!(text.starts_with("Der Speicherort liefert "), "{text}");
    assert!(text.contains("SAM_1.json"), "{text}");
    assert!(text.contains("(nach 0,1 s)"), "{text}");
    assert!(warte_auf(0));
}

#[test]
fn frist_text_ganze_sekunden() {
    let f = Lesefehler::Frist("/x/y.json".into(), Duration::from_secs(20));
    assert_eq!(
        f.to_string(),
        "Der Speicherort liefert /x/y.json nicht (nach 20 s)"
    );
}

#[test]
fn seite_lesen_liefert_stand() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join("SAM_1.json");
    let bytes = br#"{"zeilen": [], "titel": "Anna Muster"}"#;
    std::fs::write(&p, bytes).unwrap();
    let (seite, s) = seite_lesen(&p, Duration::from_secs(10)).unwrap();
    assert_eq!(s, stand(bytes));
    assert_eq!(s.len(), 16);
    drop(seite);
}

#[test]
fn kaputte_seite_format_fehler() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join("SAM_2.json");
    std::fs::write(&p, b"{kaputt").unwrap();
    assert!(matches!(
        seite_lesen(&p, Duration::from_secs(10)),
        Err(SeitenFehler::Format(Fehler::Json(_)))
    ));
    std::fs::write(&p, b"[]").unwrap();
    assert!(matches!(
        seite_lesen(&p, Duration::from_secs(10)),
        Err(SeitenFehler::Format(Fehler::Ungueltig(_)))
    ));
}

#[test]
fn seite_lesen_fehlende_datei() {
    let t = tempfile::tempdir().unwrap();
    assert!(matches!(
        seite_lesen(&t.path().join("nix.json"), Duration::from_secs(10)),
        Err(SeitenFehler::Lesen(Lesefehler::Fehlt(_)))
    ));
}

#[test]
fn absturz_nach_der_frist_stellt_zaehler_zurueck() {
    let _s = serie();
    assert!(warte_auf(0));
    let r = mit_frist_ergebnis(Duration::from_millis(100), || -> u8 {
        std::thread::sleep(Duration::from_millis(1000));
        panic!("Absicht im Test");
    });
    assert_eq!(r, Err(FristFehler::Abgelaufen));
    assert!(haengende() >= 1);
    assert!(warte_auf(0), "Zähler muss nach dem Absturz wieder 0 sein");
}

#[test]
fn absturz_vor_der_frist_ist_abgestuerzt_und_sofort() {
    let _s = serie();
    assert!(warte_auf(0));
    let t0 = Instant::now();
    let r = mit_frist_ergebnis(Duration::from_secs(10), || -> u8 {
        panic!("Absicht im Test")
    });
    assert_eq!(r, Err(FristFehler::Abgestuerzt));
    assert!(t0.elapsed() < Duration::from_secs(5));
    assert_eq!(haengende(), 0);
    let p = Path::new("/erfunden/x.json");
    let f = lesen_mit(p, Duration::from_secs(10), |_| panic!("Absicht im Test")).unwrap_err();
    assert!(matches!(&f, Lesefehler::Abgestuerzt(q) if q == p), "{f:?}");
    assert_eq!(f.to_string(), "Lesen von /erfunden/x.json ist abgestürzt");
    assert_eq!(
        mit_frist(Duration::from_secs(10), || -> u8 {
            panic!("Absicht im Test")
        }),
        None
    );
}
