//! „Beispiel öffnen“: Kopie anlegen, wiederfinden, durchspielen. Alles erfunden.

#[path = "gemeinsam/mod.rs"]
mod gemeinsam;

use std::path::Path;

use gemeinsam::{leere_app, senden};
use lesepult_app::app::{App, Message};
use lesepult_app::beispiel;
use lesepult_app::mcp::{Quellen, antwort};
use lesepult_kern::merkzettel;
use serde_json::{Value, json};

const FRIST: std::time::Duration = std::time::Duration::from_secs(20);

fn geoeffnet() -> (tempfile::TempDir, App) {
    let (dir, mut app) = leere_app();
    app.heim = Some(dir.path().to_path_buf());
    app.arbeit_wurzel = dir.path().join("arbeit");
    senden(&mut app, Message::BeispielOeffnen);
    assert!(app.projekt().is_some(), "{:?}", app.meldung);
    (dir, app)
}

fn json_lesen(p: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
}

#[test]
fn oeffnet_eine_kopie_mit_allem() {
    let (dir, app) = geoeffnet();
    let ziel = dir.path().join("Lesepult/Beispiel Haselbronn");
    let p = app.projekt().unwrap();
    assert_eq!(p.anzeigename(), "Beispiel Haselbronn");
    assert_eq!(p.seiten.len(), 9);
    assert!(app.dialog.is_none() && app.meldung.is_none());
    let daten = p.projekt.daten.clone();
    assert_eq!(
        app.einstellungen.fotoordner(&daten).unwrap(),
        &daten.with_file_name("Fotos")
    );
    let haus = app.einstellungen.hausgeschichte(&daten).unwrap();
    assert!(haus.starts_with(dunce::canonicalize(&ziel).unwrap()) && haus.is_file());
    // Jede Seite mit Foto hat ihr Foto, die Lösungen liegen dabei, nichts Halbes bleibt.
    for s in [
        "Taufbuch/Seite 1",
        "Sterbebuch/Seite 1",
        "Briefe/Bittschrift",
    ] {
        assert!(ziel.join(format!("Fotos/{s}.jpg")).is_file(), "{s}");
    }
    assert!(daten.join("Lösungen/Sterbebuch Seite 1.txt").is_file());
    assert_eq!(
        std::fs::read_dir(dir.path().join("Lesepult"))
            .unwrap()
            .count(),
        1
    );
    // Merkzettel und Nachschlagewerk sind lesbar, Fundstellen stimmen.
    let zettel = merkzettel::laden(&daten, FRIST).unwrap();
    assert_eq!(zettel.fehler.len(), 0);
    assert_eq!(zettel.eintraege.len(), 10);
}

/// Zum Üben: einige Seiten fertig, einige ohne Text oder ohne Einträge.
#[test]
fn seiten_haben_verschiedene_staende() {
    let (_dir, app) = geoeffnet();
    let daten = &app.projekt().unwrap().projekt.daten;
    let s = |r: &str| json_lesen(&daten.join(format!("{r}.json")));
    let leer = |s: &Value| {
        s["zeilen"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|z| z["text"] == "")
            .count()
    };
    assert_eq!(s("Taufbuch/Seite 1")["status"], "geprueft");
    assert_eq!(leer(&s("Sterbebuch/Seite 1")), 17);
    assert_eq!(leer(&s("Gemeinderechnung/Seite 1")), 18);
    assert_eq!(leer(&s("Briefe/Bittschrift")), 7);
    assert!(s("Häuserverzeichnis/Seite 2").get("eintraege").is_none());
    assert!(s("Bürgerbuch/Seite 1").get("foto").is_none());
}

/// Ein zweites Öffnen, auch nach einem Neustart, nimmt dieselbe Kopie mit den Änderungen.
#[test]
fn nie_ueberschrieben() {
    let (dir, app) = geoeffnet();
    let daten = app.projekt().unwrap().projekt.daten.clone();
    let seite = daten.join("Sterbebuch/Seite 1.json");
    let mut v = json_lesen(&seite);
    v["zeilen"][0]["text"] = json!("Gestorbene");
    std::fs::write(&seite, v.to_string()).unwrap();
    // Wer das Beispiel der Hausgeschichte geöffnet hat, arbeitet mit dieser Datei.
    let deren = dir
        .path()
        .join("Hausgeschichte/Beispiel Haselbronn.hausgeschichte");
    std::fs::create_dir_all(deren.parent().unwrap()).unwrap();
    std::fs::copy(daten.with_file_name("Haselbronn.hausgeschichte"), &deren).unwrap();

    let mut app = App::mit_einstellungen(Some(dir.path().join("einstellungen.json")));
    app.heim = Some(dir.path().to_path_buf());
    app.arbeit_wurzel = dir.path().join("arbeit");
    senden(&mut app, Message::BeispielOeffnen);
    senden(&mut app, Message::BeispielOeffnen);
    assert_eq!(app.tabs.len(), 2, "Start und das Beispiel");
    assert_eq!(app.projekt().unwrap().projekt.daten, daten);
    assert_eq!(json_lesen(&seite)["zeilen"][0]["text"], "Gestorbene");
    let haus = app.einstellungen.hausgeschichte(&daten).unwrap();
    assert_eq!(haus, &dunce::canonicalize(&deren).unwrap());
}

/// Ein eigenes Projekt oder ein eigener Ordner gleichen Namens bleibt unberührt.
#[test]
fn eigener_ordner_gleichen_namens() {
    let dir = tempfile::tempdir().unwrap();
    let eigen = dir.path().join("Lesepult/Beispiel Haselbronn");
    std::fs::create_dir_all(&eigen).unwrap();
    std::fs::write(eigen.join("Notiz.txt"), "meins").unwrap();
    let heim = Some(dir.path());
    let k = beispiel::kopie(heim, &|d| d.ends_with("Haselbronn")).unwrap();
    assert!(
        k.daten.ends_with("Beispiel Haselbronn 2/Haselbronn 2"),
        "{k:?}"
    );
    assert_eq!(beispiel::finden(heim), Some(k.clone()));
    assert_eq!(beispiel::kopie(heim, &|_| false).unwrap(), k);
    assert_eq!(std::fs::read_dir(&eigen).unwrap().count(), 1);
}

#[test]
fn ohne_platz_kommt_eine_meldung() {
    let (dir, mut app) = leere_app();
    app.heim = Some(dir.path().to_path_buf());
    std::fs::write(dir.path().join("Lesepult"), "kein Ordner").unwrap();
    senden(&mut app, Message::BeispielOeffnen);
    assert!(app.projekt().is_none() && app.dialog.is_none());
    assert!(app.meldung.is_some());
}

fn rufen(q: &Quellen, name: &str, a: Value) -> String {
    let m = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name, "arguments": a}});
    let r = antwort(q, m.to_string().as_bytes()).unwrap();
    assert_eq!(r["result"]["isError"], false, "{r}");
    r["result"]["content"].to_string()
}

/// Die KI legt das Beispiel selbst an und liest Text, Foto und Merkzettel daraus.
#[test]
fn ki_oeffnet_das_beispiel() {
    let dir = tempfile::tempdir().unwrap();
    let q = Quellen {
        einstellungen: Some(dir.path().join("einstellungen.json")),
        heim: Some(dir.path().to_path_buf()),
        arbeit_wurzel: dir.path().join("arbeit"),
        programm: Default::default(),
    };
    assert!(rufen(&q, "beispiel_oeffnen", json!({})).contains("„Haselbronn“"));
    assert!(rufen(&q, "beispiel_oeffnen", json!({})).contains("„Haselbronn“"));
    assert!(rufen(&q, "projekte_auflisten", json!({})).contains("Haselbronn"));
    let a = json!({"projekt": "Haselbronn", "seite": "Taufbuch/Seite 2.json"});
    let text = rufen(&q, "seite_lesen", a.clone());
    assert!(
        text.contains("[?Lindacker]") && text.contains("fehlt die Hausnummer"),
        "{text}"
    );
    assert!(rufen(&q, "foto_ansehen", a).contains("image/jpeg"));
    assert!(!dir.path().join("einstellungen.json").exists());
}

/// Die Übergabe an die Hausgeschichte: fertige Einträge samt Häuserverzeichnis.
#[test]
fn uebergabe_an_die_hausgeschichte() {
    use lesepult_app::app::Workspace;
    use lesepult_app::aufbereiten::AufbereitenNachricht as N;
    use lesepult_app::aufbereiten::abkuerzungen::KurzNachricht as K;
    use lesepult_app::aufbereiten::uebergeben::UebergabeNachricht as U;
    use lesepult_kern::aufbereiten::regelwerk::KurzArt;
    let (dir, mut app) = geoeffnet();
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Aufbereiten));
    // „Joh.“ ist Johann: Damit kommt die fehlende Hausnummer vom 19. April 1825 zur Sprache.
    let fehlt = |app: &App| {
        let z = app.projekt().unwrap().aufbereiten.zeilen();
        let p = z.iter().flat_map(|z| &z.punkte);
        p.filter(|p| p.schluessel.starts_with("haus:")).count()
    };
    assert_eq!(fehlt(&app), 0);
    let k = |app: &mut App, n| senden(app, Message::Aufbereiten(N::Kurz(n)));
    k(
        &mut app,
        K::Festlegen((KurzArt::Vorname, "Joh.".into()), "Johann".into()),
    );
    assert_eq!(fehlt(&app), 1);
    let ziel = dir.path().join("Haselbronn.json");
    let u = |app: &mut App, u| senden(app, Message::Aufbereiten(N::Uebergabe(u)));
    u(&mut app, U::Oeffnen);
    u(&mut app, U::ZielGewaehlt(Some(ziel.clone())));
    let v = json_lesen(&ziel.with_file_name("Haselbronn.aufbereitung.json"));
    // Mit dem Häuserverzeichnis als eigener Eintragsart ist es Format 2.
    assert_eq!(v["format"], "lesepult-aufbereitung/2");
    let e = v["inhalt"]["eintraege"].as_array().unwrap();
    assert_eq!(e.len(), 28);
    let art = |a: &str| e.iter().filter(|e| e["art"] == a).count();
    assert_eq!((art("Taufe"), art("Trauung")), (14, 5));
    assert!(v["inhalt"]["ziel"].is_string(), "kennt die Hausgeschichte");
    // Eine Übergabe ändert die Abschrift nicht.
    let p = app
        .projekt()
        .unwrap()
        .projekt
        .daten
        .join("Taufbuch/Seite 1.json");
    assert_eq!(
        json_lesen(&p)["zeilen"][15]["text"],
        "3. Okt.\tMagd., T. d. Heinr. Birkenstock, dto.,\t28"
    );
}
