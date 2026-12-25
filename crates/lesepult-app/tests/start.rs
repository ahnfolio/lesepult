//! Aufruf des fertigen Programms von der Befehlszeile.

use std::process::Command;

/// `--version` nennt die Fassung und beendet sich, ohne ein Fenster zu öffnen oder die
/// Einstellungen anzufassen (damit prüft die CI die gebauten Installationsdateien).
#[test]
fn version_ohne_fenster() {
    let heim = tempfile::tempdir().unwrap();
    let aus = Command::new(env!("CARGO_BIN_EXE_lesepult"))
        .arg("--version")
        .env("HOME", heim.path())
        .output()
        .unwrap();
    assert!(aus.status.success(), "{aus:?}");
    assert_eq!(
        String::from_utf8(aus.stdout).unwrap().trim_end(),
        format!("Lesepult {}", env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(std::fs::read_dir(heim.path()).unwrap().count(), 0);
}
