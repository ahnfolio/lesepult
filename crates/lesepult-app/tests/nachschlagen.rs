//! Task 32: Reiter „Nachschlagen“ mit drei Ebenen, „Zum Wort“, „+ Eintrag“ (Strg+L).
//! Alle Seiten und Einträge sind erfunden; alles liegt unter `tempfile` (auch der Ordner
//! „Alle Projekte“), die echte Nextcloud wird nie berührt.

mod gemeinsam;

use std::path::{Path, PathBuf};

use gemeinsam::system::HaengendeDatei;
use gemeinsam::{ausfuehren, dickert, leere_app, senden, ui};
use iced::keyboard::{self, Key, Modifiers};
use iced::{Event, event, window};
use lesepult_app::app::{self, App, Message};
use lesepult_app::inspektor::InspektorReiter;
use lesepult_app::nachschlagen::{
    self as ns, NachschlagFeld, OHNE_ORDNER, ORDNER_WAEHLEN, anfrage, eintraege_der_ebene, zum_wort,
};
use lesepult_app::spiegelseite::Schreibmarke;
use lesepult_kern::nachschlagen::{Ebene, Nachschlag, speichern};
use lesepult_kern::schreibmarke::{Auswahl, Marke};
use lesepult_kern::zusatz::ZusatzId;
use serde_json::{Value, json};

const SEITE: &str = "VI/SAM_9003.json";
const ZEIT: &str = "20261218-101500";

/// Erfundene Seite: Zeile 1 mit „dto“ und „Pfarrhof“, Zeile 2 mit einem von Menschen
/// gelesenen Wortbild ⟨Kind⟩ (Rahmen vom Prüfer) und einer Kurzschrift-Stelle der Maschine
/// `[?⟨Ehefrau⟩]`.
fn seite(zeichen: Value) -> Value {
    json!({
        "bild": "SAM_9003.JPG",
        "seite_kopf": "Taufen Februar 1878",
        "zeilen": [
            {"n": 1, "y": 0.2, "text": "Anna Muster dto Pfarrhof"},
            {
                "n": 2,
                "y": 0.3,
                "text": "⟨Kind⟩ [?⟨Ehefrau⟩] Maria Probe",
                "unsicher": [{
                    "stelle": "[?⟨Ehefrau⟩]",
                    "lesarten": ["Ehefrau"],
                    "grund": "Kurzschrift, Hochstellung",
                    "kurzschrift": true,
                    "zeichen": zeichen
                }],
                "kurzschrift_rahmen": [
                    {"nr": 0, "stelle": "⟨Kind⟩", "kasten": [0.1, 0.28, 0.16, 0.32], "quelle": "pruefer"},
                    {"nr": 1, "stelle": "[?⟨Ehefrau⟩]", "kasten": [0.2, 0.28, 0.3, 0.32], "quelle": "pruefer"}
                ]
            }
        ]
    })
}

fn eintrag(id: &str, stichwort: &str) -> Nachschlag {
    Nachschlag {
        id: id.into(),
        stichwort: stichwort.into(),
        geaendert: "2026-12-01".into(),
        ..Nachschlag::default()
    }
}

/// Speichert Einträge in eine Wurzel (wie ein anderer Rechner es täte).
fn ablegen(wurzel: &Path, liste: &[Nachschlag]) {
    for n in liste {
        speichern(wurzel, n, None, ZEIT).unwrap();
    }
}

struct Aufbau {
    _d: tempfile::TempDir,
    _a: tempfile::TempDir,
    app: App,
    daten: PathBuf,
    alle: PathBuf,
}

/// Dickert-Kopie mit der Seite [`SEITE`]; `vorher` legt Dateien an, bevor das Projekt
/// geöffnet wird. Der Ordner „Alle Projekte“ liegt unter `tempfile` und wird nur mit
/// `alle_an` eingestellt.
fn aufbau(zeichen: Value, alle_an: bool, vorher: impl FnOnce(&Path, &Path)) -> Aufbau {
    let (d, daten, arbeit) = dickert();
    std::fs::write(daten.join(SEITE), seite(zeichen).to_string()).unwrap();
    let alle = d.path().join("Nachschlagewerk");
    std::fs::create_dir_all(&alle).unwrap();
    vorher(&daten, &alle);
    let (a, mut app) = leere_app();
    if alle_an {
        app.einstellungen.nachschlagewerk = Some(alle.clone());
    }
    app.projekt_laden_sofort(&daten, &arbeit);
    assert_eq!(app.tabs.len(), 2, "{:?}", app.meldung);
    let t = app.projekt_mut().unwrap().zusaetze_starten();
    ausfuehren(&mut app, t);
    Aufbau {
        _d: d,
        _a: a,
        app,
        daten,
        alle,
    }
}

fn oeffnen(app: &mut App, rel: &str) {
    senden(app, Message::SeiteOeffnen(rel.into()));
    assert_eq!(
        app.projekt().unwrap().offen.as_ref().unwrap().rel,
        rel,
        "{:?}",
        app.meldung
    );
}

/// Modellzeichen-Stelle von `wort` im Klartext der Zeile `i`.
fn stelle_von(app: &App, i: usize, wort: &str) -> usize {
    let o = app.projekt().unwrap().offen.as_ref().unwrap();
    let text = o.seite.zeile(i).unwrap()["text"]
        .as_str()
        .unwrap()
        .to_owned();
    let k = lesepult_kern::zeilenmodell::aus_auszeichnung(&text)
        .unwrap()
        .klartext();
    let b = k.find(wort).expect("Wort in der Zeile");
    k[..b].chars().count()
}

/// Schreibmarke (Spiegelseite) in Zeile `i` von `von` bis `bis` (gleich: keine Auswahl).
fn marke(app: &mut App, i: usize, von: usize, bis: usize) {
    let o = app.projekt_mut().unwrap().offen.as_mut().unwrap();
    o.auswahl = Some(i);
    o.stelle = None;
    o.schreibmarke = Some(Schreibmarke {
        auswahl: Auswahl {
            anker: Marke { zeile: i, pos: von },
            marke: Marke { zeile: i, pos: bis },
        },
        schwebend: None,
    });
}

fn wort_waehlen(app: &mut App, i: usize, wort: &str) {
    let p = stelle_von(app, i, wort);
    marke(app, i, p, p + wort.chars().count());
}

fn stichwoerter(l: &[(Ebene, Nachschlag)]) -> Vec<String> {
    l.iter().map(|(_, n)| n.stichwort.clone()).collect()
}

fn karte(app: &App) -> Option<&ns::Karte> {
    app.projekt().unwrap().nachschlagen.karte.as_ref()
}

fn dateien(ordner: &Path) -> Vec<PathBuf> {
    match std::fs::read_dir(ordner) {
        Ok(l) => {
            let mut v: Vec<PathBuf> = l.map(|e| e.unwrap().path()).collect();
            v.sort();
            v
        }
        Err(_) => Vec::new(),
    }
}

#[test]
fn wort_an_schreibmarke_oben() {
    let mut a = aufbau(Value::Null, true, |daten, alle| {
        let mut gleich = eintrag("n-00000001", "〃");
        gleich.schreibweisen = vec!["dto".into(), "dito".into()];
        gleich.art = "zeichen".into();
        gleich.bedeutung = "wie oben, Wiederholungszeichen".into();
        ablegen(
            &daten.join("_nachschlagen"),
            &[gleich, eintrag("n-00000002", "Pfarrhof")],
        );
        let mut lat = eintrag("n-00000003", "dto");
        lat.bedeutung = "dito (lat. dictum)".into();
        ablegen(alle, &[lat]);
    });
    oeffnen(&mut a.app, SEITE);
    let p = stelle_von(&a.app, 0, "dto") + 1;
    marke(&mut a.app, 0, p, p);
    senden(&mut a.app, Message::NachschlagenZeigen);
    let t = a.app.projekt().unwrap();
    assert_eq!(
        t.offen.as_ref().unwrap().inspektor,
        InspektorReiter::Nachschlagen
    );
    assert_eq!(anfrage(t).and_then(|f| f.wort), Some("dto".into()));
    // Projekt vor „Alle Projekte“: „〃“ zuerst.
    assert_eq!(stichwoerter(&zum_wort(t)), ["〃", "dto"]);
    let mut v = ui(&a.app);
    assert!(v.find("Zum Wort „dto“").is_ok());
    assert!(v.find("wie oben, Wiederholungszeichen").is_ok());
    drop(v);
    // Kein fester Reiter: „Schließen“ bringt den davor zurück.
    let mut da = |n| {
        senden(&mut a.app, n);
        let t = a.app.projekt().unwrap();
        let da = (lesepult_app::inspektor::reiter(t).iter())
            .any(|r| r.art == InspektorReiter::Nachschlagen);
        (da, t.offen.as_ref().unwrap().inspektor)
    };
    assert_eq!(
        da(Message::NachschlagenZu),
        (false, InspektorReiter::Unsicher)
    );
    assert_eq!(
        da(Message::NachschlagenZeigen),
        (true, InspektorReiter::Nachschlagen)
    );
    // Werkzeug „Nachschlagen“ in Abschreiben blendet den Inspektor ein.
    senden(
        &mut a.app,
        Message::WorkspaceWaehlen(app::Workspace::Abschreiben),
    );
    a.app.projekt_mut().unwrap().inspektor_an = false;
    senden(&mut a.app, Message::NachschlagenZeigen);
    assert!(a.app.projekt().unwrap().inspektor_an);
}

#[test]
fn leere_suchzeile_zeigt_das_wort_an_der_schreibmarke() {
    let mut a = aufbau(Value::Null, true, |daten, _| {
        let mut dto = eintrag("n-00000001", "dto");
        dto.bedeutung = "ebenso".into();
        ablegen(&daten.join("_nachschlagen"), &[dto]);
    });
    oeffnen(&mut a.app, SEITE);
    let p = stelle_von(&a.app, 0, "dto") + 1;
    marke(&mut a.app, 0, p, p);
    senden(&mut a.app, Message::SucheWort);
    {
        let mut u = ui(&a.app);
        for t in ["Zum Wort „dto“", "dto – ebenso", "Alle Einträge zeigen"] {
            assert!(u.find(t).is_ok(), "{t}");
        }
    }
    // Tippen: Es gilt, was im Feld steht. Esc schließt.
    senden(&mut a.app, Message::Suche("d".into()));
    assert!(ui(&a.app).find("Alle Einträge zeigen").is_err());
    senden(&mut a.app, Message::Suche(String::new()));
    senden(&mut a.app, Message::SucheSchliessen);
    assert!(ui(&a.app).find("Alle Einträge zeigen").is_err());

    // Ein Klick auf den Eintrag öffnet ihn neben dem Text.
    senden(&mut a.app, Message::SucheWort);
    senden(&mut a.app, Message::SucheWortEintrag(0));
    let t = a.app.projekt().unwrap();
    assert!(!t.suche.wort);
    assert_eq!(
        t.nachschlagen.karte.as_ref().unwrap().entwurf.stichwort,
        "dto"
    );
    assert_eq!(
        t.offen.as_ref().unwrap().inspektor,
        InspektorReiter::Nachschlagen
    );
}

#[test]
fn strg_l_uebernimmt_auswahl() {
    // Strg/Cmd+L ist „+ Eintrag“.
    let druck = Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Character("l".into()),
        modified_key: Key::Character("l".into()),
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers: Modifiers::COMMAND,
        text: None,
        repeat: false,
    });
    assert!(matches!(
        app::taste(druck, event::Status::Ignored, window::Id::unique()),
        Some(Message::NachschlagNeu)
    ));

    let mut a = aufbau(Value::Null, true, |_, _| {});
    oeffnen(&mut a.app, SEITE);
    wort_waehlen(&mut a.app, 0, "Pfarrhof");
    senden(&mut a.app, Message::NachschlagNeu);
    let k = karte(&a.app).expect("Karte offen").clone();
    assert_eq!(k.entwurf.stichwort, "Pfarrhof");
    assert_eq!(k.ebene, Ebene::Projekt, "Standard Projekt");
    assert_eq!(k.entwurf.belege, [json!({"seite": SEITE, "zeile": 1})]);
    let id = k.entwurf.id.clone();
    senden(
        &mut a.app,
        Message::NachschlagFeld(
            id.clone(),
            NachschlagFeld::Bedeutung,
            "Haus des Pfarrers".into(),
        ),
    );
    // Geschrieben wird im Hintergrund: Auch wenn der Speicherort hängt (hier: eine fremde
    // Datei gleichen Namens, die nicht kommt), kehrt `update` zurück.
    let ordner = a.daten.join("_nachschlagen").join("eintraege");
    let datei = ordner.join(format!("{id}.json"));
    std::fs::create_dir_all(&ordner).unwrap();
    let haengt = HaengendeDatei::neu(&datei, b"fremd");
    let task = a.app.update(Message::NachschlagFertig);
    assert!(karte(&a.app).expect("Karte offen").speichert);
    haengt.freigeben();
    ausfuehren(&mut a.app, task);
    let k = karte(&a.app).expect("nie überschrieben: Karte bleibt offen");
    assert!(!k.speichert && k.fehler.is_some(), "{:?}", k.fehler);
    std::fs::remove_file(&datei).unwrap();
    senden(&mut a.app, Message::NachschlagFertig);
    let w: Value = serde_json::from_slice(&std::fs::read(&datei).unwrap()).unwrap();
    assert_eq!(w["stichwort"], json!("Pfarrhof"));
    assert_eq!(w["bedeutung"], json!("Haus des Pfarrers"));
    assert_eq!(w["belege"], json!([{"seite": SEITE, "zeile": 1}]));
    assert!(karte(&a.app).is_none(), "Karte nach dem Speichern zu");
    let t = a.app.projekt().unwrap();
    assert!(
        eintraege_der_ebene(t, &Ebene::Projekt)
            .iter()
            .any(|n| n.id == id)
    );
    // Der Beleg springt zur Zeile.
    senden(&mut a.app, Message::ZeileWaehlen(None));
    senden(&mut a.app, Message::NachschlagBelegOeffnen(id, 0));
    assert_eq!(
        a.app.projekt().unwrap().offen.as_ref().unwrap().auswahl,
        Some(0)
    );
    // Ohne Stichwort wird nichts geschrieben.
    marke(&mut a.app, 0, 0, 0);
    let p = stelle_von(&a.app, 0, " dto");
    marke(&mut a.app, 0, p + 1, p + 1);
    senden(&mut a.app, Message::NachschlagNeu);
    let id2 = karte(&a.app).unwrap().entwurf.id.clone();
    senden(
        &mut a.app,
        Message::NachschlagFeld(id2, NachschlagFeld::Stichwort, "  ".into()),
    );
    senden(&mut a.app, Message::NachschlagFertig);
    assert_eq!(dateien(&ordner).len(), 1);
    assert_eq!(
        a.app.meldung.as_ref().map(|m| m.text.as_str()),
        Some(ns::STICHWORT_FEHLT.t())
    );
}

#[test]
fn drei_ebenen_sichtbar() {
    let mut a = aufbau(Value::Null, true, |daten, alle| {
        std::fs::create_dir_all(daten.join("_nachschlagen")).unwrap();
        std::fs::write(
            daten.join("_nachschlagen/schreiber.json"),
            r#"[{"id": "anna", "name": "Anna Muster", "seiten": [{"ordner": "VI"}]}]"#,
        )
        .unwrap();
        ablegen(
            &daten.join("_nachschlagen/schreiber/anna"),
            &[eintrag("n-0000000a", "Grundbirn")],
        );
        ablegen(
            &daten.join("_nachschlagen"),
            &[eintrag("n-0000000b", "Pfarrhof")],
        );
        // R29: eine kaputte Datei fehlt nur selbst und wird gezeigt.
        std::fs::write(
            daten.join("_nachschlagen/eintraege/n-0000000c.json"),
            "{ kaputt",
        )
        .unwrap();
        ablegen(alle, &[eintrag("n-0000000d", "obiit")]);
    });
    oeffnen(&mut a.app, "VI/SAM_9001.json");
    senden(&mut a.app, Message::NachschlagenZeigen);
    let t = a.app.projekt().unwrap();
    let titel: Vec<String> = ns::ebenen_sichtbar(t).into_iter().map(|(_, t)| t).collect();
    assert_eq!(
        titel,
        ["Schreiber: Anna Muster", "Projekt", "Alle Projekte"]
    );
    let mut v = ui(&a.app);
    for s in [
        "Schreiber: Anna Muster",
        "Projekt",
        "Alle Projekte",
        "Grundbirn",
        "Pfarrhof",
        "obiit",
    ] {
        assert!(v.find(s).is_ok(), "{s} sichtbar");
    }
    let fehler = &t
        .nachschlagen
        .ebene(&Ebene::Projekt)
        .expect("Projekt")
        .fehler;
    assert_eq!(fehler.len(), 1);
    assert!(fehler[0].contains("n-0000000c.json"), "{fehler:?}");
    assert!(
        v.find(fehler[0].as_str()).is_ok(),
        "Fehler je Datei sichtbar"
    );
    // Suche über alle Ebenen.
    drop(v);
    senden(&mut a.app, Message::NachschlagenSuche("pfarr".into()));
    let mut v = ui(&a.app);
    assert!(v.find("Pfarrhof").is_ok());
    assert!(v.find("obiit").is_err());
}

#[test]
fn ohne_gemeinsamen_ordner_hinweis() {
    let mut a = aufbau(Value::Null, false, |daten, _| {
        ablegen(
            &daten.join("_nachschlagen"),
            &[eintrag("n-0000000b", "Pfarrhof")],
        );
    });
    oeffnen(&mut a.app, SEITE);
    senden(&mut a.app, Message::NachschlagenZeigen);
    {
        let mut v = ui(&a.app);
        assert!(v.find(OHNE_ORDNER.t()).is_ok());
        assert!(v.find(ORDNER_WAEHLEN.t()).is_ok());
        assert!(v.find("Pfarrhof").is_ok(), "Projekt bleibt nutzbar");
    }
    // Ein Ordner, den es nicht lesen kann (eintraege ist eine Datei): Fehler nur dort.
    std::fs::write(a.alle.join("eintraege"), "keine Liste").unwrap();
    a.app.einstellungen.nachschlagewerk = Some(a.alle.clone());
    senden(&mut a.app, Message::NachschlagenNeuLaden(Ebene::Alle));
    let t = a.app.projekt().unwrap();
    assert!(matches!(
        t.nachschlagen.ebene(&Ebene::Alle).unwrap().zustand,
        ns::Ladezustand::Fehler(_)
    ));
    let mut v = ui(&a.app);
    assert!(v.find("Erneut versuchen").is_ok());
    assert!(v.find("Pfarrhof").is_ok());
}

#[test]
fn konflikt_im_eintrag_meldet() {
    let mut a = aufbau(Value::Null, true, |daten, _| {
        ablegen(
            &daten.join("_nachschlagen"),
            &[eintrag("n-0000000b", "Pfarrhof")],
        );
    });
    oeffnen(&mut a.app, SEITE);
    senden(&mut a.app, Message::NachschlagenZeigen);
    senden(&mut a.app, Message::NachschlagOeffnen("n-0000000b".into()));
    // Ein anderer Rechner ändert den Eintrag inzwischen.
    let wurzel = a.daten.join("_nachschlagen");
    let datei = wurzel.join("eintraege/n-0000000b.json");
    let stand = lesepult_kern::format::stand_datei(&datei).unwrap();
    let mut fremd = eintrag("n-0000000b", "Pfarrhof");
    fremd.bedeutung = "vom anderen Rechner".into();
    speichern(&wurzel, &fremd, Some(&stand), ZEIT).unwrap();
    let vorher = std::fs::read(&datei).unwrap();

    senden(
        &mut a.app,
        Message::NachschlagFeld(
            "n-0000000b".into(),
            NachschlagFeld::Bedeutung,
            "meins".into(),
        ),
    );
    senden(&mut a.app, Message::NachschlagFertig);
    assert_eq!(
        std::fs::read(&datei).unwrap(),
        vorher,
        "nichts überschrieben"
    );
    let m = a.app.meldung.clone().expect("Meldung");
    assert!(m.fehler);
    assert!(m.text.contains("neu laden"), "{}", m.text);
    assert!(matches!(
        m.aktion,
        Some((ref t, Message::NachschlagenNeuLaden(Ebene::Projekt))) if t == "Neu laden"
    ));
    // Meine Fassung bleibt in der Karte, nichts geht verloren.
    assert_eq!(karte(&a.app).unwrap().entwurf.bedeutung, "meins");
    // „Neu laden“ zeigt die Fassung des anderen Rechners.
    senden(&mut a.app, Message::NachschlagenNeuLaden(Ebene::Projekt));
    let t = a.app.projekt().unwrap();
    let n = eintraege_der_ebene(t, &Ebene::Projekt);
    assert_eq!(n[0].bedeutung, "vom anderen Rechner");
}

#[test]
fn wortbilder_auf_schreiber_ebene() {
    let schreiber = |daten: &Path, _: &Path| {
        std::fs::create_dir_all(daten.join("_nachschlagen")).unwrap();
        std::fs::write(
            daten.join("_nachschlagen/schreiber.json"),
            r#"[{"id": "anna", "name": "Anna Muster", "seiten": [{"ordner": "VI"}]}]"#,
        )
        .unwrap();
    };
    let mut a = aufbau(Value::Null, true, schreiber);
    oeffnen(&mut a.app, SEITE);
    senden(&mut a.app, Message::NachschlagenZeigen);
    let t = a.app.projekt().unwrap();
    let anna = eintraege_der_ebene(t, &Ebene::Schreiber("anna".into()));
    let kind: Vec<&Nachschlag> = anna.iter().filter(|n| n.art == "wortbild").collect();
    assert_eq!(kind.len(), 1, "{anna:?}");
    assert_eq!(kind[0].stichwort, "Kind");
    assert_eq!(
        kind[0].belege,
        [json!({"seite": SEITE, "zeile": 2, "nr": 0})]
    );
    // Die Kurzschrift der Maschine ist nie ein Wortbild.
    assert!(anna.iter().all(|n| n.stichwort != "Ehefrau"));
    assert!(ui(&a.app).find("Kind").is_ok());

    // Ohne den Zusatz Bildausschnitte gibt es keine Wortbilder.
    let mut b = aufbau(Value::Null, true, schreiber);
    b.app
        .projekt_mut()
        .unwrap()
        .zusaetze
        .retain(|z| z.id() != ZusatzId::Bildausschnitte);
    oeffnen(&mut b.app, SEITE);
    senden(&mut b.app, Message::NachschlagenZeigen);
    let t = b.app.projekt().unwrap();
    assert!(
        eintraege_der_ebene(t, &Ebene::Schreiber("anna".into()))
            .iter()
            .all(|n| n.art != "wortbild")
    );
}

#[test]
fn freies_projekt_ohne_zusaetze_hat_nachschlagen() {
    let (_d, mut app, ordner) = gemeinsam::app_mit_projekt();
    oeffnen(&mut app, "Foto 1.json");
    assert!(
        app.projekt()
            .unwrap()
            .zusaetze
            .iter()
            .all(|z| z.id() == ZusatzId::Diktat),
        "freies Projekt ohne Zusätze"
    );
    senden(&mut app, Message::NachschlagenZeigen);
    {
        let mut v = ui(&app);
        assert!(v.find("Projekt").is_ok());
        assert!(v.find("Alle Projekte").is_ok());
        assert!(
            v.find("Gruppen verwalten").is_err(),
            "nur mit Zeichenkatalog"
        );
    }
    wort_waehlen(&mut app, 0, "Muster");
    senden(&mut app, Message::NachschlagNeu);
    assert_eq!(karte(&app).unwrap().entwurf.stichwort, "Muster");
    senden(&mut app, Message::NachschlagFertig);
    assert_eq!(
        dateien(&ordner.join("_nachschlagen").join("eintraege")).len(),
        1
    );
    let t = app.projekt().unwrap();
    assert_eq!(
        stichwoerter(&zum_wort(t)),
        ["Muster"],
        "neuer Eintrag zum Wort an der Schreibmarke"
    );
}

/// R85: An einer Kurzschrift-Stelle zeigt und sucht „Zum Wort“ nie die Lesung der
/// Maschine, und „+ Eintrag“ übernimmt nichts davon; nachgeschlagen wird nur über eine
/// menschliche Lesung oder ein gewähltes Glossarzeichen.
#[test]
fn kurzschrift_nie_maschinenlesung() {
    let projekt_eintrag = |daten: &Path, _: &Path| {
        ablegen(
            &daten.join("_nachschlagen"),
            &[
                eintrag("n-0000000e", "Ehefrau"),
                eintrag("n-0000000f", "Kind"),
            ],
        );
    };
    let mut a = aufbau(Value::Null, true, projekt_eintrag);
    oeffnen(&mut a.app, SEITE);
    senden(&mut a.app, Message::NachschlagenZeigen);
    // Schreibmarke in der Stelle der Maschine.
    let p = stelle_von(&a.app, 1, "Ehefrau") + 2;
    marke(&mut a.app, 1, p, p);
    {
        let t = a.app.projekt().unwrap();
        let f = anfrage(t).expect("Anfrage");
        assert!(f.kurzschrift);
        assert_eq!(f.wort, None);
        assert!(zum_wort(t).is_empty(), "{:?}", stichwoerter(&zum_wort(t)));
        let mut v = ui(&a.app);
        assert!(v.find("Zum Wort „Ehefrau“").is_err());
    }
    // Auswahl darüber: „+ Eintrag“ übernimmt nichts Gelesenes der Maschine.
    wort_waehlen(&mut a.app, 1, "Ehefrau");
    senden(&mut a.app, Message::NachschlagNeu);
    let k = karte(&a.app).unwrap();
    assert_eq!(k.entwurf.stichwort, "");
    assert!(!format!("{:?}", k.entwurf).contains("Ehefrau"));
    senden(&mut a.app, Message::NachschlagAbbrechen);
    // Gewählte Stelle (Prüfen): ebenso.
    {
        let o = a.app.projekt_mut().unwrap().offen.as_mut().unwrap();
        o.schreibmarke = None;
        o.auswahl = Some(1);
        o.stelle = Some(0);
    }
    let t = a.app.projekt().unwrap();
    assert_eq!(anfrage(t).unwrap().wort, None);
    assert!(zum_wort(t).is_empty());
    senden(&mut a.app, Message::NachschlagNeu);
    assert_eq!(karte(&a.app).unwrap().entwurf.stichwort, "");
    senden(&mut a.app, Message::NachschlagAbbrechen);
    // Die Lesung eines Menschen (⟨Kind⟩ mit Rahmen vom Prüfer) wird nachgeschlagen.
    let p = stelle_von(&a.app, 1, "Kind") + 1;
    marke(&mut a.app, 1, p, p);
    let t = a.app.projekt().unwrap();
    assert_eq!(anfrage(t).unwrap().wort, Some("Kind".into()));
    let treffer = zum_wort(t);
    assert!(treffer.iter().all(|(_, n)| n.stichwort == "Kind"));
    assert!(treffer.iter().any(|(_, n)| n.id == "n-0000000f"));

    // Ein vom Menschen gewähltes Glossarzeichen an der Stelle (R80) schlägt nach.
    let mut b = aufbau(json!("s-kind"), true, projekt_eintrag);
    oeffnen(&mut b.app, SEITE);
    senden(&mut b.app, Message::NachschlagenZeigen);
    let p = stelle_von(&b.app, 1, "Ehefrau") + 2;
    marke(&mut b.app, 1, p, p);
    let t = b.app.projekt().unwrap();
    let f = anfrage(t).unwrap();
    assert_eq!((f.wort, f.zeichen.as_deref()), (None, Some("s-kind")));
    let treffer = zum_wort(t);
    assert_eq!(stichwoerter(&treffer), ["Kind"]);
    assert_eq!(
        treffer[0].1.art, "zeichen",
        "das Glossarzeichen, nicht der Eintrag"
    );
}

#[test]
fn bilddatei_ausserhalb_wird_nicht_gelesen() {
    let mut a = aufbau(Value::Null, true, |daten, _| {
        let wurzel = daten.join("_nachschlagen");
        std::fs::write(daten.join("geheim.png"), b"nicht lesen").unwrap();
        let mut boese = eintrag("n-00000010", "Siegel");
        boese.bild = Some(json!({"datei": "../geheim.png"}));
        let mut gut = eintrag("n-00000011", "Wappen");
        gut.bild = Some(json!({"datei": "bilder/n-00000011.png"}));
        std::fs::create_dir_all(wurzel.join("bilder")).unwrap();
        image::RgbImage::from_pixel(4, 4, image::Rgb([200, 10, 10]))
            .save_with_format(
                wurzel.join("bilder/n-00000011.png"),
                image::ImageFormat::Png,
            )
            .unwrap();
        ablegen(&wurzel, &[boese, gut]);
    });
    oeffnen(&mut a.app, SEITE);
    senden(&mut a.app, Message::NachschlagenZeigen);
    let t = a.app.projekt().unwrap();
    let boese = t.nachschlagen.bilder.get("n-00000010").expect("geprüft");
    let fehler = boese.as_ref().expect_err("abgelehnt");
    assert!(fehler.contains("nicht im Nachschlagewerk"), "{fehler}");
    assert!(t.nachschlagen.bilder.get("n-00000011").unwrap().is_ok());
    assert!(ui(&a.app).find(fehler.as_str()).is_ok());
}

/// R85 auch in einer Quelltext-Zeile (das Zeilenmodell lehnt sie ab): eine Stelle `[?X]`,
/// die über `"kurzschrift": true` bzw. ihren `grund` Kurzschrift ist, gibt X nie her.
#[test]
fn kurzschrift_in_quelltext_zeile_nie_maschinenlesung() {
    const ROH: &str = "VI/SAM_9004.json";
    let text = "Georg [?Ehefrau] Probe ]";
    let mut a = aufbau(Value::Null, true, |daten, _| {
        let seite = json!({
            "bild": "SAM_9004.JPG",
            "zeilen": [{
                "n": 1,
                "y": 0.2,
                "text": text,
                "unsicher": [{
                    "stelle": "[?Ehefrau]",
                    "lesarten": ["Ehefrau"],
                    "grund": "Gabelsberger Kürzel",
                    "kurzschrift": true
                }]
            }]
        });
        std::fs::write(daten.join(ROH), seite.to_string()).unwrap();
        ablegen(
            &daten.join("_nachschlagen"),
            &[
                eintrag("n-00000012", "Ehefrau"),
                eintrag("n-00000013", "Georg"),
            ],
        );
    });
    oeffnen(&mut a.app, ROH);
    {
        let o = a.app.projekt().unwrap().offen.as_ref().unwrap();
        assert!(
            lesepult_kern::unsicher::zeilenmodell_lesen(o.seite.zeile(0).unwrap()).is_err(),
            "Quelltext-Zeile"
        );
    }
    senden(&mut a.app, Message::NachschlagenZeigen);
    let roh = |w: &str| text[..text.find(w).unwrap()].chars().count();
    // Schreibmarke in der Stelle, Auswahl des Wortes, Auswahl der ganzen Stelle.
    let p = roh("Ehefrau");
    for (von, bis) in [(p + 2, p + 2), (p, p + 7), (p - 2, p + 8)] {
        marke(&mut a.app, 0, von, bis);
        let t = a.app.projekt().unwrap();
        let f = anfrage(t).expect("Anfrage");
        assert!(f.kurzschrift, "{von}..{bis}");
        assert_eq!(f.wort, None, "{von}..{bis}");
        assert!(zum_wort(t).is_empty(), "{:?}", stichwoerter(&zum_wort(t)));
        assert!(ui(&a.app).find("Zum Wort „Ehefrau“").is_err());
        senden(&mut a.app, Message::NachschlagNeu);
        let k = karte(&a.app).unwrap();
        assert_eq!(k.entwurf.stichwort, "");
        assert!(!format!("{:?}", k.entwurf).contains("Ehefrau"));
        senden(&mut a.app, Message::NachschlagAbbrechen);
    }
    // Text außerhalb der Stelle wird weiter nachgeschlagen.
    let p = roh("Georg") + 1;
    marke(&mut a.app, 0, p, p);
    let t = a.app.projekt().unwrap();
    assert_eq!(anfrage(t).unwrap().wort, Some("Georg".into()));
    assert_eq!(stichwoerter(&zum_wort(t)), ["Georg"]);
}

/// Speichern auf eine Schreiber-Ebene, die noch nie geladen war: danach ist die ganze
/// Ebene geladen, nicht nur der neue Eintrag.
#[test]
fn speichern_auf_ungeladene_schreiber_ebene_laedt_sie_ganz() {
    let mut a = aufbau(Value::Null, true, |daten, _| {
        std::fs::create_dir_all(daten.join("_nachschlagen")).unwrap();
        std::fs::write(
            daten.join("_nachschlagen/schreiber.json"),
            r#"[{"id": "anna", "name": "Anna Muster", "seiten": [{"ordner": "VI"}]},
                {"id": "bert", "name": "Bert Beispiel", "seiten": [{"ordner": "VII"}]}]"#,
        )
        .unwrap();
        ablegen(
            &daten.join("_nachschlagen/schreiber/bert"),
            &[
                eintrag("n-00000020", "obiit"),
                eintrag("n-00000021", "natus"),
            ],
        );
    });
    oeffnen(&mut a.app, SEITE);
    senden(&mut a.app, Message::NachschlagenZeigen);
    let bert = Ebene::Schreiber("bert".into());
    assert!(
        a.app.projekt().unwrap().nachschlagen.ebene(&bert).is_none(),
        "Bert ist auf dieser Seite nicht geladen"
    );
    wort_waehlen(&mut a.app, 0, "Pfarrhof");
    senden(&mut a.app, Message::NachschlagNeu);
    let id = karte(&a.app).unwrap().entwurf.id.clone();
    senden(
        &mut a.app,
        Message::NachschlagEbene(id.clone(), bert.clone()),
    );
    senden(&mut a.app, Message::NachschlagFertig);
    assert!(
        a.daten
            .join(format!("_nachschlagen/schreiber/bert/eintraege/{id}.json"))
            .exists()
    );
    let t = a.app.projekt().unwrap();
    assert_eq!(
        t.nachschlagen.ebene(&bert).unwrap().zustand,
        ns::Ladezustand::Fertig
    );
    let mut w: Vec<String> = eintraege_der_ebene(t, &bert)
        .into_iter()
        .map(|n| n.stichwort)
        .collect();
    w.sort();
    assert_eq!(w, ["Pfarrhof", "natus", "obiit"]);
}

/// Schluss-Review D-C2: Ein getippter, noch nicht gespeicherter Eintrag geht beim
/// Schließen nicht verloren: mit Stichwort wird er vorher geschrieben, ohne Stichwort hält
/// er das Schließen mit Meldung auf.
#[test]
fn eintrag_vor_dem_schliessen_gespeichert() {
    let mut a = aufbau(Value::Null, true, |_, _| {});
    oeffnen(&mut a.app, SEITE);
    wort_waehlen(&mut a.app, 0, "Pfarrhof");
    senden(&mut a.app, Message::NachschlagNeu);
    let id = karte(&a.app).unwrap().entwurf.id.clone();
    senden(
        &mut a.app,
        Message::NachschlagFeld(id.clone(), NachschlagFeld::Bedeutung, "Haus".into()),
    );
    // Ohne Stichwort: das Schließen bleibt stehen.
    senden(
        &mut a.app,
        Message::NachschlagFeld(id.clone(), NachschlagFeld::Stichwort, " ".into()),
    );
    senden(&mut a.app, Message::AktivenTabSchliessen);
    assert_eq!(a.app.tabs.len(), 2, "Tab bleibt offen");
    assert_eq!(
        a.app.meldung.as_ref().map(|m| m.text.as_str()),
        Some(lesepult_app::speicherdienst::NACHSCHLAG_OHNE_STICHWORT.t())
    );
    // Mit Stichwort: erst geschrieben, dann geschlossen.
    senden(
        &mut a.app,
        Message::NachschlagFeld(id.clone(), NachschlagFeld::Stichwort, "Pfarrhof".into()),
    );
    senden(&mut a.app, Message::AktivenTabSchliessen);
    let datei = a
        .daten
        .join("_nachschlagen")
        .join("eintraege")
        .join(format!("{id}.json"));
    let w: Value = serde_json::from_slice(&std::fs::read(&datei).unwrap()).unwrap();
    assert_eq!(w["bedeutung"], json!("Haus"));
    assert_eq!(a.app.tabs.len(), 1, "Tab danach zu");
}
