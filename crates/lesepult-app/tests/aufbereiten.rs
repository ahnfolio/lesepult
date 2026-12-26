//! Bereich „Aufbereiten“: Einträge, Antworten, Speichern, Rückgängig. Alle Daten erfunden,
//! alles unter `tempfile`.

mod gemeinsam;

use std::path::{Path, PathBuf};

use gemeinsam::{ausfuehren, leere_app, nachrichten, senden, ui};
use lesepult_app::app::{App, Message, Workspace};
use lesepult_app::aufbereiten::fragen::{Wahl, Zeile};
use lesepult_app::aufbereiten::{AufbereitenNachricht as N, Taste, Umfang};
use lesepult_kern::aufbereiten::EintragOrt;
use serde_json::{Value, json};

fn vater(n: i64, datum: &str, haus: &str, vorname: &str, name: &str, beruf: &str) -> Value {
    json!({"art": "Taufe", "datum": datum, "hausnummer": haus, "zeilen": [n],
        "personen": [{"rolle": "Vater", "vorname": vorname, "name": name, "beruf": beruf}]})
}

fn seite(zeilen: &[&str], eintraege: Vec<Value>) -> Value {
    let z: Vec<Value> = zeilen
        .iter()
        .enumerate()
        .map(|(i, t)| json!({"n": i + 1, "id": format!("z-{i}"), "text": t, "y": 0.1 + 0.05 * i as f64}))
        .collect();
    json!({"zeilen": z, "eintraege": eintraege})
}

fn schreiben(daten: &Path, rel: &str, v: &Value) {
    let p = daten.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, v.to_string()).unwrap();
}

fn projekt(wurzel: &Path, zusaetze: &[&str]) -> PathBuf {
    let daten = wurzel.join("Musterdorf");
    schreiben(
        &daten,
        "projekt.json",
        &json!({"titel": "Musterdorf", "muster": "frei", "zusaetze": zusaetze}),
    );
    schreiben(
        &daten,
        "V/SAM_9001.json",
        &seite(
            &["Mich. Muster Müller 114", "Joh. Beispiel Weber 31"],
            vec![
                vater(1, "1808-03-03", "114", "Mich.", "Muster", "Müller"),
                vater(2, "1808-05-12", "31", "Joh.", "Beispiel", "Weber"),
            ],
        ),
    );
    schreiben(
        &daten,
        "V/SAM_9002.json",
        &seite(
            &["Mich. Muster Müller", "Joh. Anders Bauer 12"],
            vec![
                vater(1, "1809-05-30", "", "Mich.", "Muster", "Müller"),
                vater(2, "1809-06-08", "12", "Joh.", "Anders", "Bauer"),
            ],
        ),
    );
    schreiben(
        &daten,
        "VI/SAM_9003.json",
        &seite(
            &["Gg. Ahorner 5"],
            vec![vater(1, "1812-01-01", "5", "Gg.", "Ahorner", "")],
        ),
    );
    daten
}

struct Probe {
    _dir: tempfile::TempDir,
    _app: tempfile::TempDir,
    app: App,
    daten: PathBuf,
}

fn oeffnen() -> Probe {
    oeffnen_mit(&["eintraege"])
}

fn oeffnen_mit(zusaetze: &[&str]) -> Probe {
    oeffnen_nach(zusaetze, |_| {})
}

/// `vorher` ändert das Projekt, bevor es geöffnet wird.
fn oeffnen_nach(zusaetze: &[&str], vorher: impl FnOnce(&Path)) -> Probe {
    let dir = tempfile::tempdir().unwrap();
    let daten = projekt(dir.path(), zusaetze);
    vorher(&daten);
    let (a, mut app) = leere_app();
    app.projekt_laden_sofort(&daten, &dir.path().join("arbeit"));
    assert_eq!(app.tabs.len(), 2, "{:?}", app.meldung);
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Aufbereiten));
    Probe {
        _dir: dir,
        _app: a,
        app,
        daten,
    }
}

impl Probe {
    fn n(&mut self, n: N) {
        senden(&mut self.app, Message::Aufbereiten(n));
    }

    fn zeilen(&self) -> Vec<&Zeile> {
        self.app.projekt().unwrap().aufbereiten.zeilen()
    }

    /// „9001: Joh. Beispiel, Weber, 31“ je gezeigter Zeile.
    fn liste(&self) -> Vec<String> {
        self.zeilen()
            .iter()
            .map(|z| {
                format!(
                    "{}: {}",
                    &z.ort.rel[z.ort.rel.len() - 9..][..4],
                    z.geschrieben.join("; ")
                )
            })
            .collect()
    }

    /// Antwortet auf die erste Frage der Zeile, deren geschriebener Text `teil` enthält.
    fn antworten(&mut self, teil: &str, wahl: Wahl) {
        let (ort, punkt) = self.punkt(teil);
        self.n(N::Antworten { ort, punkt, wahl });
    }

    fn punkt(&self, teil: &str) -> (EintragOrt, String) {
        let z = self
            .zeilen()
            .into_iter()
            .find(|z| z.geschrieben.join(" ").contains(teil))
            .unwrap_or_else(|| panic!("„{teil}“ fehlt in {:?}", self.liste()));
        (z.ort.clone(), z.punkte[0].schluessel.clone())
    }

    fn datei(&self, rel: &str) -> Value {
        serde_json::from_slice(&std::fs::read(self.daten.join(rel)).unwrap()).unwrap()
    }

    fn antwortdatei(&self, rel: &str) -> PathBuf {
        self.daten.join("_aufbereitung/seiten").join(rel)
    }
}

fn meldung(app: &App) -> String {
    app.meldung
        .as_ref()
        .map_or(String::new(), |m| m.text.clone())
}

#[test]
fn bereich_nur_mit_zusatz_eintraege() {
    let p = oeffnen_mit(&[]);
    assert_eq!(p.app.projekt().unwrap().workspace, Workspace::Seiten);
    assert!(!Workspace::fuer(p.app.projekt().unwrap()).contains(&Workspace::Aufbereiten));
    let p = oeffnen();
    assert_eq!(p.app.projekt().unwrap().workspace, Workspace::Aufbereiten);
    assert!(Workspace::fuer(p.app.projekt().unwrap()).contains(&Workspace::Aufbereiten));
}

#[test]
fn zu_klaeren_zeigt_nur_fragen() {
    let mut p = oeffnen();
    p.n(N::Umfang(Umfang::Alles));
    assert_eq!(
        p.liste(),
        [
            "9001: Joh. Beispiel, Weber, 31",
            "9002: Mich. Muster, Müller",
            "9002: Joh. Anders, Bauer, 12"
        ]
    );
    p.n(N::NurOffene(false));
    assert_eq!(p.zeilen().len(), 5);
    p.n(N::Umfang(Umfang::Ordner("VI".into())));
    assert_eq!(p.liste(), ["9003: Gg. Ahorner, 5"]);
    p.n(N::Umfang(Umfang::Seite("V/SAM_9002.json".into())));
    assert_eq!(p.zeilen().len(), 2);
}

#[test]
fn antwort_verschwindet_aus_liste_und_ist_gespeichert() {
    let mut p = oeffnen();
    let z = p.zeilen()[1].clone();
    assert_eq!(z.punkte[0].text, "Eine Taufe der Familie nennt 114");
    p.antworten("Mich.", Wahl::Ja);
    assert!(!p.liste().iter().any(|z| z.contains("Mich.")));
    let id = p.datei("V/SAM_9002.json")["eintraege"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let v = p.datei("_aufbereitung/seiten/V/SAM_9002.json");
    assert_eq!(
        v["antworten"],
        json!([{"eintrag": id, "feld": "hausnummer", "wert": "114", "art": "bestaetigt", "geschrieben": ""}])
    );
    // Neu geöffnet: noch immer beantwortet.
    let (_a, mut app) = leere_app();
    app.projekt_laden_sofort(&p.daten, &p.daten.join("../arbeit"));
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Aufbereiten));
    assert_eq!(app.projekt().unwrap().aufbereiten.zeilen().len(), 2);
}

#[test]
fn fuer_alle_gleichen() {
    let mut p = oeffnen();
    p.antworten("Beispiel", Wahl::Wert("Johann".into()));
    assert_eq!(p.liste(), ["9002: Mich. Muster, Müller"]);
    assert_eq!(
        p.datei("_aufbereitung/regeln.json")["abkuerzungen"]["Joh."],
        json!(["Johann"])
    );
    assert!(!p.antwortdatei("V/SAM_9001.json").exists());
}

#[test]
fn abgewaehlte_stelle_bleibt_offen() {
    let mut p = oeffnen();
    let (ort, punkt) = p.punkt("Beispiel");
    p.n(N::Waehlen {
        ort,
        punkt: Some(punkt),
    });
    let stellen = p.app.projekt().unwrap().aufbereiten.stellen();
    assert_eq!(stellen.len(), 2);
    p.n(N::Stelle { nr: 1, an: false });
    p.antworten("Beispiel", Wahl::Wert("Johannes".into()));
    assert_eq!(
        p.liste(),
        ["9002: Mich. Muster, Müller", "9002: Joh. Anders, Bauer, 12"]
    );
    assert!(!p.daten.join("_aufbereitung/regeln.json").exists());
    assert_eq!(
        p.datei("_aufbereitung/seiten/V/SAM_9001.json")["antworten"][0]["wert"],
        "Johannes"
    );
}

/// Die zweite Antwort kommt, während die erste noch geschrieben wird, und gehört in eine andere
/// Datei.
#[test]
fn schnelle_antworten_kommen_beide_an() {
    let mut p = oeffnen();
    let (ort, punkt) = p.punkt("Mich.");
    let erste = p.app.update(Message::Aufbereiten(N::Antworten {
        ort,
        punkt,
        wahl: Wahl::Ja,
    }));
    let (ort, punkt) = p.punkt("Beispiel");
    let zweite = p.app.update(Message::Aufbereiten(N::Antworten {
        ort,
        punkt,
        wahl: Wahl::Wert("Johann".into()),
    }));
    ausfuehren(&mut p.app, zweite);
    ausfuehren(&mut p.app, erste);
    assert!(p.antwortdatei("V/SAM_9002.json").exists());
    assert_eq!(
        p.datei("_aufbereitung/regeln.json")["abkuerzungen"]["Joh."],
        json!(["Johann"])
    );
}

#[test]
fn rueckgaengig_bringt_frage_zurueck() {
    let mut p = oeffnen();
    let vorher = p.liste();
    p.antworten("Beispiel", Wahl::Wert("Johann".into()));
    p.antworten("Mich.", Wahl::Nein);
    assert!(p.liste().is_empty());
    senden(&mut p.app, Message::Rueckgaengig);
    senden(&mut p.app, Message::Rueckgaengig);
    assert_eq!(p.liste(), vorher);
    assert_eq!(
        p.datei("_aufbereitung/seiten/V/SAM_9002.json")["antworten"],
        json!([])
    );
    assert_eq!(
        p.datei("_aufbereitung/regeln.json")["abkuerzungen"]["Joh."],
        json!(["Johann", "Johannes"])
    );
    senden(&mut p.app, Message::Wiederholen);
    assert_eq!(p.liste(), ["9002: Mich. Muster, Müller"]);
}

#[test]
fn seite_text_unveraendert_nach_antworten() {
    let mut p = oeffnen();
    let mut vorher = p.datei("V/SAM_9002.json");
    p.antworten("Mich.", Wahl::Ja);
    let mut nachher = p.datei("V/SAM_9002.json");
    for (alt, neu) in vorher["eintraege"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .zip(nachher["eintraege"].as_array_mut().unwrap())
    {
        assert!(alt.get("id").is_none());
        assert!(neu.as_object_mut().unwrap().remove("id").is_some());
    }
    assert_eq!(vorher, nachher);
}

#[test]
fn offene_seite_bleibt_benutzbar_nach_neuen_ids() {
    let mut p = oeffnen();
    senden(&mut p.app, Message::SeiteOeffnen("V/SAM_9002.json".into()));
    senden(
        &mut p.app,
        Message::WorkspaceWaehlen(Workspace::Aufbereiten),
    );
    p.antworten("Mich.", Wahl::Ja);
    let platte = p.datei("V/SAM_9002.json");
    let o = p.app.projekt().unwrap().offen.as_ref().unwrap();
    assert!(!o.geaendert);
    assert_eq!(o.seite.doc()["eintraege"], platte["eintraege"]);
    // Danach lässt sich die Seite ohne Konflikt ändern und speichern.
    let o = p.app.projekt_mut().unwrap().offen.as_mut().unwrap();
    o.aendern_als("Probe", |s| {
        s.zeile_mut(0)
            .unwrap()
            .insert("text".into(), json!("Mich. Muster Müller 114"));
    });
    senden(&mut p.app, Message::MeldungSchliessen);
    let t = p.app.speichern_sofort();
    ausfuehren(&mut p.app, t);
    assert!(p.app.dialog.is_none(), "{:?}", p.app.dialog);
    assert_eq!(
        p.datei("V/SAM_9002.json")["zeilen"][0]["text"],
        "Mich. Muster Müller 114"
    );
}

#[test]
fn geaenderte_offene_seite_wird_erst_gespeichert() {
    let mut p = oeffnen();
    senden(&mut p.app, Message::SeiteOeffnen("V/SAM_9002.json".into()));
    senden(
        &mut p.app,
        Message::WorkspaceWaehlen(Workspace::Aufbereiten),
    );
    let o = p.app.projekt_mut().unwrap().offen.as_mut().unwrap();
    o.aendern_als("Probe", |s| {
        s.zeile_mut(1)
            .unwrap()
            .insert("text".into(), json!("Joh. Anders Bauer 13"));
    });
    p.antworten("Mich.", Wahl::Ja);
    assert_eq!(
        p.datei("V/SAM_9002.json")["zeilen"][1]["text"],
        "Joh. Anders Bauer 13"
    );
    let id = p.datei("V/SAM_9002.json")["eintraege"][0]["id"].clone();
    assert_eq!(
        p.datei("_aufbereitung/seiten/V/SAM_9002.json")["antworten"][0]["eintrag"],
        id
    );
    assert!(p.app.dialog.is_none());
}

#[test]
fn abschrift_geaendert_fragt_neu() {
    let mut p = oeffnen();
    let (ort, punkt) = p.punkt("Beispiel");
    p.n(N::Waehlen {
        ort,
        punkt: Some(punkt),
    });
    p.n(N::Stelle { nr: 1, an: false });
    p.antworten("Beispiel", Wahl::Wert("Johannes".into()));
    let mut v = p.datei("V/SAM_9001.json");
    v["eintraege"][1]["personen"][0]["vorname"] = json!("Jos.");
    schreiben(&p.daten, "V/SAM_9001.json", &v);
    let (_a, mut app) = leere_app();
    app.projekt_laden_sofort(&p.daten, &p.daten.join("../arbeit"));
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Aufbereiten));
    let t = &app.projekt().unwrap().aufbereiten;
    let z = t
        .zeilen()
        .into_iter()
        .find(|z| z.geschrieben[0].contains("Jos."))
        .unwrap();
    assert!(
        z.punkte[0].text.contains("Johannes"),
        "{}",
        z.punkte[0].text
    );
}

#[test]
fn konflikt_behaelt_eigene_antworten() {
    let mut p = oeffnen();
    p.antworten("Mich.", Wahl::Ja);
    // Der andere Rechner antwortet zum zweiten Eintrag derselben Seite.
    let pfad = p.antwortdatei("V/SAM_9002.json");
    let mut v = p.datei("_aufbereitung/seiten/V/SAM_9002.json");
    let zweiter = p.datei("V/SAM_9002.json")["eintraege"][1]["id"].clone();
    v["antworten"]
        .as_array_mut()
        .unwrap()
        .push(json!({"eintrag": zweiter, "person": [0, "Vater"],
        "feld": "vorname", "wert": "Johannes", "art": "bestaetigt", "geschrieben": "Joh."}));
    std::fs::write(&pfad, v.to_string()).unwrap();
    senden(&mut p.app, Message::Rueckgaengig);
    let nun = p.datei("_aufbereitung/seiten/V/SAM_9002.json");
    assert_eq!(nun["antworten"].as_array().unwrap().len(), 1, "{nun}");
    assert_eq!(nun["antworten"][0]["wert"], "Johannes");
    assert_eq!(
        p.liste(),
        [
            "9001: Joh. Beispiel, Weber, 31",
            "9002: Mich. Muster, Müller"
        ]
    );
    assert!(
        meldung(&p.app).contains("anderen Rechner"),
        "{}",
        meldung(&p.app)
    );
}

#[test]
fn widerspruch_vom_anderen_rechner_bleibt() {
    let mut p = oeffnen();
    p.antworten("Mich.", Wahl::Ja);
    let mut v = p.datei("_aufbereitung/seiten/V/SAM_9002.json");
    v["antworten"][0]["wert"] = json!("12");
    std::fs::write(p.antwortdatei("V/SAM_9002.json"), v.to_string()).unwrap();
    senden(&mut p.app, Message::Rueckgaengig);
    assert_eq!(
        p.datei("_aufbereitung/seiten/V/SAM_9002.json")["antworten"][0]["wert"],
        "12"
    );
    assert!(
        meldung(&p.app).contains("anderen Rechner"),
        "{}",
        meldung(&p.app)
    );
}

#[test]
fn tabwechsel_waehrend_berechnung() {
    let mut p = oeffnen();
    let (ort, punkt) = p.punkt("Beispiel");
    let t = p.app.update(Message::Aufbereiten(N::Antworten {
        ort,
        punkt,
        wahl: Wahl::Wert("Johann".into()),
    }));
    // Sofort weg, noch bevor gerechnet und geschrieben ist.
    assert_eq!(p.liste(), ["9002: Mich. Muster, Müller"]);
    let n = nachrichten(t);
    assert!(!n.is_empty());
    let _ = p.app.update(Message::TabWaehlen(0));
    for m in n {
        senden(&mut p.app, m);
    }
    senden(&mut p.app, Message::TabWaehlen(1));
    assert_eq!(p.liste(), ["9002: Mich. Muster, Müller"]);
    assert!(p.daten.join("_aufbereitung/regeln.json").exists());
}

#[test]
fn aeltere_berechnung_wird_verworfen() {
    let mut p = oeffnen();
    let tab = p.app.projekt().unwrap().id;
    p.n(N::Berechnet {
        tab,
        lauf: 0,
        ergebnis: Ok(Default::default()),
    });
    assert_eq!(p.zeilen().len(), 3);
}

#[test]
fn schliessen_wartet_auf_antwort() {
    let mut p = oeffnen();
    let (ort, punkt) = p.punkt("Beispiel");
    let t = p.app.update(Message::Aufbereiten(N::Antworten {
        ort,
        punkt,
        wahl: Wahl::Wert("Johann".into()),
    }));
    let zu = p.app.update(Message::TabSchliessen(1));
    assert_eq!(p.app.tabs.len(), 2, "wartet auf die Antwort");
    ausfuehren(&mut p.app, t);
    ausfuehren(&mut p.app, zu);
    assert_eq!(p.app.tabs.len(), 1);
    assert!(p.daten.join("_aufbereitung/regeln.json").exists());
}

#[test]
fn seite_oeffnen_springt_zur_zeile() {
    let mut p = oeffnen();
    let (ort, _) = p.punkt("Anders");
    p.n(N::SeiteOeffnen(ort));
    let t = p.app.projekt().unwrap();
    assert_eq!(t.workspace, Workspace::Pruefen);
    let o = t.offen.as_ref().unwrap();
    assert_eq!((o.rel.as_str(), o.auswahl), ("V/SAM_9002.json", Some(1)));
}

#[test]
fn kurzschrift_nie_sichtbar() {
    let mut p = oeffnen();
    let mut e = vater(1, "1808", "7", "Zwilling", "Muster", "");
    e["personen"][0]["beruf"] = json!("Zwilling");
    schreiben(
        &p.daten,
        "V/SAM_9001.json",
        &seite(&["⟨Zwilling⟩ Muster 7"], vec![e]),
    );
    let (_a, mut app) = leere_app();
    app.projekt_laden_sofort(&p.daten, &p.daten.join("../arbeit"));
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Aufbereiten));
    p.app = app;
    p.n(N::NurOffene(false));
    let alles = format!("{:?}", p.zeilen());
    assert!(alles.contains("⟨?⟩"), "{alles}");
    assert!(!alles.contains("Zwilling"), "{alles}");
}

#[test]
fn tasten_beantworten_und_springen() {
    let mut p = oeffnen();
    p.n(N::Taste(Taste::Weiter));
    let g = p
        .app
        .projekt()
        .unwrap()
        .aufbereiten
        .gewaehlt
        .clone()
        .unwrap();
    assert_eq!(g.ort.rel, "V/SAM_9002.json");
    p.n(N::Taste(Taste::Ja));
    assert!(!p.liste().iter().any(|z| z.contains("Mich.")));
    // Die nächste Frage ist gewählt.
    let g = p
        .app
        .projekt()
        .unwrap()
        .aufbereiten
        .gewaehlt
        .clone()
        .unwrap();
    assert!(p.zeilen().iter().any(|z| z.ort == g.ort));
    // Ohne Ja und Nein tun die Tasten nichts.
    let vorher = p.liste();
    p.n(N::Taste(Taste::Ja));
    assert_eq!(p.liste(), vorher);
}

#[test]
fn eigene_angabe_statt_vorschlag() {
    let mut p = oeffnen();
    let (ort, punkt) = p.punkt("Mich.");
    p.n(N::Waehlen {
        ort,
        punkt: Some(punkt),
    });
    p.n(N::Eingabe("Unsinn".into()));
    p.n(N::EingabeFertig);
    assert!(
        meldung(&p.app).contains("Hausnummer"),
        "{}",
        meldung(&p.app)
    );
    p.n(N::Eingabe("N° 110".into()));
    p.n(N::EingabeFertig);
    let v = p.datei("_aufbereitung/seiten/V/SAM_9002.json");
    assert_eq!(v["antworten"][0]["wert"], "110");
    assert_eq!(v["antworten"][0]["art"], "ueberschrieben");
}

#[test]
fn nicht_lesbare_antwortdatei_wird_gemeldet_und_bleibt() {
    let dir = tempfile::tempdir().unwrap();
    let daten = projekt(dir.path(), &["eintraege"]);
    let pfad = daten.join("_aufbereitung/seiten/V/SAM_9002.json");
    std::fs::create_dir_all(pfad.parent().unwrap()).unwrap();
    std::fs::write(&pfad, "kaputt").unwrap();
    let (_a, mut app) = leere_app();
    app.projekt_laden_sofort(&daten, &dir.path().join("arbeit"));
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Aufbereiten));
    assert!(meldung(&app).contains("SAM_9002"), "{}", meldung(&app));
    let mut p = Probe {
        _dir: dir,
        _app: tempfile::tempdir().unwrap(),
        app,
        daten,
    };
    p.antworten("Mich.", Wahl::Ja);
    assert_eq!(std::fs::read_to_string(&pfad).unwrap(), "kaputt");
    assert!(
        meldung(&p.app).contains("nicht gespeichert"),
        "{}",
        meldung(&p.app)
    );
}

#[test]
fn leer_alles_geklaert_text() {
    let mut p = oeffnen();
    p.antworten("Beispiel", Wahl::Wert("Johann".into()));
    p.antworten("Mich.", Wahl::Ja);
    assert!(ui(&p.app).find("Alles geklärt").is_ok());
}

// ---------- Ansicht „Einträge“ ----------

fn sichtbar(app: &App, text: &str) -> bool {
    ui(app).find(text).is_ok()
}

fn klick(app: &mut App, text: &str) {
    let neu: Vec<Message> = {
        let mut ui = ui(app);
        ui.click(text).unwrap_or_else(|e| panic!("„{text}“: {e:?}"));
        ui.into_messages().collect()
    };
    assert!(!neu.is_empty(), "„{text}“ tut nichts");
    for m in neu {
        senden(app, m);
    }
}

#[test]
fn tabelle_beantwortet_per_klick() {
    let mut p = oeffnen();
    for text in [
        "3 offen",
        "Ganzes Projekt, 3 von 5 Einträgen",
        "12. Mai 1808",
        "Taufe · 9001",
        "Joh. Beispiel, Weber, 31",
        "Johann oder Johannes?",
        "„Joh.“ steht an 2 Stellen",
    ] {
        assert!(sichtbar(&p.app, text), "„{text}“ fehlt");
    }
    // Die gewählte Frage steht auch rechts; „nein“ gehört zur zweiten Zeile.
    klick(&mut p.app, "nein");
    assert!(!p.liste().iter().any(|z| z.contains("Mich.")));
    assert!(sichtbar(&p.app, "2 offen"));
    assert!(sichtbar(&p.app, "Alle Antworten gespeichert"));
}

#[test]
fn schalter_nur_offene_zeigen() {
    let mut p = oeffnen();
    assert!(!sichtbar(&p.app, "Gg. Ahorner, 5"));
    klick(&mut p.app, "nur offene zeigen");
    assert!(sichtbar(&p.app, "Gg. Ahorner, 5"));
    assert!(sichtbar(&p.app, "selbst ausgefüllt"));
    assert!(sichtbar(&p.app, "Ganzes Projekt, 5 Einträge"));
}

#[test]
fn rechts_stehen_die_stellen_der_frage() {
    let mut p = oeffnen();
    for text in [
        "SAM_9001, Zeile 2 · Taufe 1808",
        "SAM_9002, Zeile 2 · Taufe 1809",
        "Was heißt „Joh.“ an den angehakten Stellen?",
        "Die Abschrift bleibt, wie sie ist.",
        "Seite öffnen",
    ] {
        assert!(sichtbar(&p.app, text), "„{text}“ fehlt");
    }
    klick(&mut p.app, "SAM_9002, Zeile 2 · Taufe 1809");
    let an: Vec<bool> = p
        .app
        .projekt()
        .unwrap()
        .aufbereiten
        .stellen()
        .iter()
        .map(|s| s.2)
        .collect();
    assert_eq!(an, [true, false]);
    klick(&mut p.app, "Seite öffnen");
    assert_eq!(p.app.projekt().unwrap().workspace, Workspace::Pruefen);
}

#[test]
fn anderes_oeffnet_ein_feld() {
    let mut p = oeffnen();
    assert!(!sichtbar(&p.app, "Übernehmen"));
    klick(&mut p.app, "anderes …");
    assert!(sichtbar(&p.app, "Übernehmen"));
    p.n(N::Eingabe("Johannes Georg".into()));
    klick(&mut p.app, "Übernehmen");
    assert_eq!(p.liste(), ["9002: Mich. Muster, Müller"]);
}

#[test]
fn einzelne_stelle_zeigt_feld_mit_vorschlag() {
    let mut p = oeffnen();
    p.n(N::Taste(Taste::Weiter));
    assert!(sichtbar(&p.app, "SAM_9002, Zeile 1 · Taufe, 30. Mai 1809"));
    assert!(sichtbar(&p.app, "ja, 114"));
    klick(&mut p.app, "ja, 114");
    assert!(!p.liste().iter().any(|z| z.contains("Mich.")));
}

/// Viele Einträge: Gezeichnet wird nur, was zu sehen ist.
#[test]
fn grosse_tabelle_zeichnet_nur_das_fenster() {
    let mut p = oeffnen();
    let eintraege = (0..1500)
        .map(|i| {
            vater(
                1,
                "1812-01-01",
                &(i + 1).to_string(),
                "Joh.",
                &format!("Name{i}"),
                "",
            )
        })
        .collect();
    schreiben(&p.daten, "VI/SAM_9003.json", &seite(&["Joh."], eintraege));
    let (_a, mut app) = leere_app();
    app.projekt_laden_sofort(&p.daten, &p.daten.join("../arbeit"));
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Aufbereiten));
    p.app = app;
    p.n(N::Umfang(Umfang::Ordner("VI".into())));
    assert!(sichtbar(&p.app, "Joh. Name0, 1"));
    assert!(!sichtbar(&p.app, "Joh. Name900, 901"));
    // Mit den Tasten ans Ende: die gewählte Zeile kommt ins Bild.
    p.n(N::Taste(Taste::Hoch));
    let a = &p.app.projekt().unwrap().aufbereiten;
    assert_eq!(a.auswahl().unwrap().0.geschrieben, ["Joh. Name1499, 1500"]);
    let (von, bis) = a.im_fenster();
    assert!(bis == 1500 && von > 1400, "{von}..{bis}");
}

#[test]
fn ausschnitte_kommen_aus_dem_foto() {
    let p = oeffnen();
    for rel in ["V/SAM_9001", "V/SAM_9002"] {
        let mut v = p.datei(&format!("{rel}.json"));
        v["arbeitskopie"] = json!(format!("_bilder/{rel}.jpg"));
        schreiben(&p.daten, &format!("{rel}.json"), &v);
    }
    gemeinsam::testfoto(
        &p.daten.join("../arbeit/_bilder/V/SAM_9001.jpg"),
        900,
        1200,
        [40, 40, 40],
    );
    let (_a, mut app) = leere_app();
    app.projekt_laden_sofort(&p.daten, &p.daten.join("../arbeit"));
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Aufbereiten));
    let a = &app.projekt().unwrap().aufbereiten;
    assert_eq!(a.ausschnitte(), (1, 1), "geladen, gescheitert");
    assert!(sichtbar(&app, "Foto nicht da"));
}

#[test]
fn unsicherer_name_verweist_auf_pruefen() {
    let mut p = oeffnen();
    schreiben(
        &p.daten,
        "VI/SAM_9003.json",
        &seite(
            &["Gg. [?Anderer] 5"],
            vec![vater(1, "1812-01-01", "5", "Gg.", "[?Anderer]", "")],
        ),
    );
    let (_a, mut app) = leere_app();
    app.projekt_laden_sofort(&p.daten, &p.daten.join("../arbeit"));
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Aufbereiten));
    p.app = app;
    p.n(N::Umfang(Umfang::Ordner("VI".into())));
    // Zählt nicht als offen: Gelesen wird in „Prüfen“.
    assert!(p.liste().is_empty());
    p.n(N::NurOffene(false));
    for text in ["Anderer?", "Name unsicher gelesen"] {
        assert!(sichtbar(&p.app, text), "„{text}“ fehlt");
    }
    klick(&mut p.app, "In Prüfen öffnen");
    assert_eq!(p.app.projekt().unwrap().workspace, Workspace::Pruefen);
}

/// Die Einträge von 9002 haben die ids `e-1` und `e-2`, dazu diese Vorschläge der KI.
fn mit_ki(vorschlaege: Value) -> Probe {
    oeffnen_nach(&["eintraege"], |daten| {
        let rel = "V/SAM_9002.json";
        let mut s: Value =
            serde_json::from_slice(&std::fs::read(daten.join(rel)).unwrap()).unwrap();
        s["eintraege"][0]["id"] = json!("e-1");
        s["eintraege"][1]["id"] = json!("e-2");
        schreiben(daten, rel, &s);
        schreiben(
            daten,
            &format!("_aufbereitung/vorschlaege/{rel}"),
            &json!({"vorschlaege": vorschlaege}),
        );
    })
}

fn ki_johannes(geschrieben: &str) -> Value {
    json!({"eintrag": "e-2", "person": [0, "Vater"], "feld": "vorname", "wert": "Johannes",
        "grund": "Steht in Band VI ausgeschrieben.", "geschrieben": geschrieben})
}

#[test]
fn ki_schlaegt_an_ihrer_stelle_vor() {
    let mut p = mit_ki(json!([ki_johannes("Joh.")]));
    let z = p.zeilen()[2].clone();
    assert_eq!(z.punkte.len(), 1);
    assert_eq!(z.punkte[0].text, "Johannes?");
    assert_eq!(
        z.punkte[0].ki.as_ref().unwrap().grund,
        "Steht in Band VI ausgeschrieben."
    );
    assert_eq!(z.gemeint[0][0].text, "Johannes?");
    // Die übrigen Stellen fragen wie immer.
    assert_eq!(p.zeilen()[0].punkte[0].text, "„Joh.“ steht an 2 Stellen");
    let (ort, punkt) = p.punkt("Anders");
    p.n(N::Waehlen {
        ort,
        punkt: Some(punkt),
    });
    {
        let mut u = ui(&p.app);
        for t in ["KI schlägt vor", "KI schlägt vor: Johannes", "ja, Johannes"] {
            assert!(u.find(t).is_ok(), "„{t}“ fehlt");
        }
    }
    p.n(N::Taste(Taste::Ja));
    assert_eq!(p.liste().len(), 2);
    let a = &p.datei("_aufbereitung/seiten/V/SAM_9002.json")["antworten"];
    assert_eq!(
        *a,
        json!([{"eintrag": "e-2", "person": [0, "Vater"], "feld": "vorname", "wert": "Johannes",
            "art": "bestaetigt", "geschrieben": "Joh."}])
    );
    assert!(!p.daten.join("_aufbereitung/regeln.json").exists());
}

#[test]
fn nein_zur_ki_bringt_die_frage_der_regeln() {
    let mut p = mit_ki(json!([ki_johannes("Joh.")]));
    let vorher = p.datei("_aufbereitung/vorschlaege/V/SAM_9002.json");
    p.antworten("Anders", Wahl::Nein);
    assert_eq!(p.zeilen()[2].punkte[0].text, "„Joh.“ steht an 2 Stellen");
    let g = p.app.projekt().unwrap().aufbereiten.gewaehlt.clone();
    assert_eq!(
        g.map(|g| (g.ort.id, g.punkt.unwrap())),
        Some(("e-2".into(), "vorname:Joh.".into())),
        "die Frage bleibt gewählt"
    );
    let a = p.datei("_aufbereitung/seiten/V/SAM_9002.json");
    assert_eq!(a["antworten"], json!([]));
    assert_eq!(
        a["vorschlaege_abgelehnt"],
        json!([{"eintrag": "e-2", "person": [0, "Vater"], "feld": "vorname", "wert": "Johannes"}])
    );
    assert_eq!(p.datei("_aufbereitung/vorschlaege/V/SAM_9002.json"), vorher);
    senden(&mut p.app, Message::Rueckgaengig);
    assert!(p.zeilen()[2].punkte[0].ki.is_some());
}

#[test]
fn ki_zu_haus_und_ueberholtes() {
    let haus = json!({"eintrag": "e-1", "feld": "hausnummer", "wert": "115", "grund": "Nachbar von 114.",
        "geschrieben": ""});
    let mut p = mit_ki(json!([haus, ki_johannes("Jos.")]));
    assert!(p.zeilen()[2].punkte[0].ki.is_none(), "dort steht Joh.");
    let z = p.zeilen()[1].clone();
    assert_eq!(z.punkte[0].text, "Haus 115?");
    p.antworten("Mich.", Wahl::Ja);
    let a = &p.datei("_aufbereitung/seiten/V/SAM_9002.json")["antworten"][0];
    assert_eq!(
        (&a["feld"], &a["wert"]),
        (&json!("hausnummer"), &json!("115"))
    );
}

/// Was die KI vorschlägt, zählt nirgends mit, bis jemand ja sagt.
#[test]
fn vorschlag_aendert_keine_andere_frage() {
    let ohne = oeffnen();
    let mit = mit_ki(json!([ki_johannes("Joh.")]));
    let andere = |p: &Probe| {
        let z = p.zeilen();
        [z[0].punkte.clone(), z[1].punkte.clone()]
            .concat()
            .into_iter()
            .map(|p| (p.text, p.knoepfe))
            .collect::<Vec<_>>()
    };
    assert_eq!(andere(&ohne), andere(&mit));
}

#[test]
fn fremde_eintraege_und_antworten_erscheinen_von_selbst() {
    let mut p = oeffnen();
    senden(&mut p.app, Message::ProjektPruefen);
    let vorher = p.app.projekt().unwrap().aufbereiten.zahlen().1;
    schreiben(
        &p.daten,
        "VI/SAM_9003.json",
        &seite(
            &["Gg. Ahorner 5", "Joh. Neumann 6"],
            vec![
                vater(1, "1812-01-01", "5", "Gg.", "Ahorner", ""),
                vater(2, "1812-01-02", "6", "Joh.", "Neumann", ""),
            ],
        ),
    );
    senden(&mut p.app, Message::ProjektPruefen);
    assert_eq!(p.app.projekt().unwrap().aufbereiten.zahlen().1, vorher + 1);

    // Regeln von einem anderen Rechner: „Gg.“ heißt jetzt Georg.
    let offen = |p: &Probe| {
        p.app
            .projekt()
            .unwrap()
            .aufbereiten
            .fragen_der_seite("VI/SAM_9003.json")
    };
    let vorher = offen(&p);
    schreiben(
        &p.daten,
        "_aufbereitung/regeln.json",
        &json!({"abkuerzungen": {"Gg.": ["Georg"], "Joh.": ["Johann"]}}),
    );
    senden(&mut p.app, Message::ProjektPruefen);
    assert_ne!(offen(&p), vorher);
}
