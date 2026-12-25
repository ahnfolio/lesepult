//! Regel R54 (Fix-Runde 1 zu Task 25): Eine OneDrive-Konfliktkopie `<Name>-<RECHNER>.json`
//! gilt nur, wenn das Original `<Name>.json` im selben Ordner liegt; sonst bleibt die
//! Datei eine Seite („Taufe-Anna.json“ heißt vielleicht einfach so).
//!
//! Eigene Testdatei, damit der Rechnername (`HOSTNAME`) in einem eigenen Prozess gesetzt
//! wird, bevor ihn `rechnername()` liest. Alle Daten erfunden, nur im Temp-Ordner.

use lesepult_kern::ort::{konfliktkopien, projekt_aus_ordner, rechnername, seitendateien};
use std::fs;

#[test]
fn onedrive_kopie_nur_neben_dem_original() {
    // SAFETY: einziger Test dieses Prozesses, vor jedem Lesen der Umgebung.
    unsafe {
        std::env::remove_var("COMPUTERNAME");
        std::env::set_var("HOSTNAME", "anna");
    }
    assert_eq!(rechnername(), Some("anna"));
    let t = tempfile::tempdir().unwrap();
    let w = t.path();
    fs::write(
        w.join("projekt.json"),
        r#"{"name": "Leumundsbuch", "muster": "frei"}"#,
    )
    .unwrap();
    fs::write(w.join("Taufe-Anna.json"), "{}").unwrap();
    let p = projekt_aus_ordner(w, None, &w.join("arbeit")).unwrap();
    let rels = |p| -> Vec<String> {
        seitendateien(p)
            .unwrap()
            .into_iter()
            .map(|(r, _)| r)
            .collect()
    };
    // ohne „Taufe.json“: eine Seite, keine Konfliktkopie
    assert_eq!(rels(&p), vec!["Taufe-Anna.json".to_string()]);
    assert!(konfliktkopien(&p).is_empty());
    // mit dem Original daneben: Konfliktkopie
    fs::write(w.join("Taufe.json"), "{}").unwrap();
    assert_eq!(rels(&p), vec!["Taufe.json".to_string()]);
    assert_eq!(konfliktkopien(&p), vec!["Taufe-Anna.json".to_string()]);
}
