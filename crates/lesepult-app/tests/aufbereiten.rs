//! Bereich „Aufbereiten“: Einträge, Antworten, Speichern, Rückgängig. Alle Daten erfunden,
//! alles unter `tempfile`.

mod gemeinsam;

use std::path::{Path, PathBuf};

use gemeinsam::{ausfuehren, leere_app, nachrichten, senden, ui};
use lesepult_app::app::{App, Message, Workspace};
use lesepult_app::aufbereiten::abkuerzungen::{Eigenes, Filter, KurzNachricht as K, KurzZeile};
use lesepult_app::aufbereiten::fragen::{Wahl, Zeile};
use lesepult_app::aufbereiten::{Ansicht, AufbereitenNachricht as N, Taste, Umfang};
use lesepult_app::ki_liste::KiNachricht;
use lesepult_kern::aufbereiten::EintragOrt;
use lesepult_kern::aufbereiten::abkuerzungen::Festgelegt;
use lesepult_kern::aufbereiten::regelwerk::KurzArt;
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

    fn k(&mut self, k: K) {
        self.n(N::Kurz(k));
    }

    fn fehlt(&mut self) {
        self.n(N::Ansicht(Ansicht::Fehlt));
    }

    fn vorname(&mut self, kurz: &str, heisst: &str) {
        self.k(K::Festlegen((KurzArt::Vorname, kurz.into()), heisst.into()));
    }

    fn kurz(&self, kurz: &str) -> &KurzZeile {
        let a = self.app.projekt().unwrap().aufbereiten.abkuerzungen();
        a.iter()
            .find(|z| z.kurz == kurz)
            .unwrap_or_else(|| panic!("„{kurz}“ fehlt in {a:?}"))
    }

    /// Öffnet das Projekt noch einmal, wie nach einem Neustart.
    fn neu_oeffnen(&mut self) {
        let (a, mut app) = leere_app();
        app.projekt_laden_sofort(&self.daten, &self.daten.join("../arbeit"));
        senden(&mut app, Message::WorkspaceWaehlen(Workspace::Aufbereiten));
        (self._app, self.app) = (a, app);
    }

    fn regeln(&self) -> Value {
        self.datei("_aufbereitung/regeln.json")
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
fn eintragen_nur_mit_zusatz_eintraege() {
    let p = oeffnen_mit(&[]);
    // Abkürzungen gibt es auch ohne Einträge.
    let fuer = |p: &Probe| Workspace::fuer(p.app.projekt().unwrap());
    assert!(fuer(&p).contains(&Workspace::Aufbereiten));
    assert!(!fuer(&p).contains(&Workspace::Eintragen));
    let p = oeffnen();
    assert_eq!(p.app.projekt().unwrap().workspace, Workspace::Aufbereiten);
    assert!(fuer(&p).contains(&Workspace::Eintragen));
}

#[test]
fn fehlende_angaben_ohne_abkuerzungen() {
    let mut p = oeffnen();
    p.n(N::Umfang(Umfang::Alles));
    assert_eq!(p.liste(), ["9002: Mich. Muster, Müller"]);
    assert_eq!(p.app.projekt().unwrap().aufbereiten.zahlen(), (1, 5));
    p.n(N::Umfang(Umfang::Ordner("VI".into())));
    assert!(p.liste().is_empty());
    p.n(N::Umfang(Umfang::Seite("V/SAM_9002.json".into())));
    assert_eq!(p.zeilen().len(), 1);
}

#[test]
fn antwort_verschwindet_aus_liste_und_ist_gespeichert() {
    let mut p = oeffnen();
    let z = p.zeilen()[0].clone();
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
    assert!(app.projekt().unwrap().aufbereiten.zeilen().is_empty());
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
    let joh = (KurzArt::Vorname, "Joh.".to_owned());
    let n = N::Kurz(K::Festlegen(joh, "Johann".into()));
    let zweite = p.app.update(Message::Aufbereiten(n));
    ausfuehren(&mut p.app, zweite);
    ausfuehren(&mut p.app, erste);
    assert!(p.antwortdatei("V/SAM_9002.json").exists());
    assert_eq!(p.regeln()["abkuerzungen"]["Joh."], json!(["Johann"]));
}

#[test]
fn rueckgaengig_bringt_frage_zurueck() {
    let mut p = oeffnen();
    let vorher = p.liste();
    p.vorname("Joh.", "Johann");
    p.antworten("Mich.", Wahl::Nein);
    assert!(p.liste().is_empty());
    senden(&mut p.app, Message::Rueckgaengig);
    senden(&mut p.app, Message::Rueckgaengig);
    assert_eq!(p.liste(), vorher);
    assert_eq!(p.kurz("Joh.").festgelegt, Festgelegt::Offen);
    assert_eq!(
        p.datei("_aufbereitung/seiten/V/SAM_9002.json")["antworten"],
        json!([])
    );
    assert_eq!(
        p.regeln()["abkuerzungen"]["Joh."],
        json!(["Johann", "Johannes"])
    );
    senden(&mut p.app, Message::Wiederholen);
    assert_eq!(p.kurz("Joh.").bedeutung(), Some("Johann"));
    assert_eq!(p.liste(), vorher);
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
    // Personen bekommen ihre ids wie Zeilen erst mit dem nächsten Speichern auf die Platte.
    let mut hier = o.seite.doc()["eintraege"].clone();
    for e in hier.as_array_mut().unwrap() {
        for p in e["personen"].as_array_mut().unwrap() {
            assert!(p.as_object_mut().unwrap().remove("id").is_some());
        }
    }
    assert_eq!(hier, platte["eintraege"]);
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
    p.k(K::Waehlen((KurzArt::Vorname, "Joh.".into())));
    let ort = p.kurz("Joh.").stellen[0].person.clone();
    p.k(K::Stelle(ort, Some("Johannes".into())));
    let mut v = p.datei("V/SAM_9001.json");
    v["eintraege"][1]["personen"][0]["vorname"] = json!("Jos.");
    schreiben(&p.daten, "V/SAM_9001.json", &v);
    p.neu_oeffnen();
    let z = p.zeilen();
    let z = (z.iter())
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
    assert_eq!(p.liste(), ["9002: Mich. Muster, Müller"]);
    assert_eq!(p.kurz("Joh.").abweichend(), 1);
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
    let (ort, punkt) = p.punkt("Mich.");
    let t = p.app.update(Message::Aufbereiten(N::Antworten {
        ort,
        punkt,
        wahl: Wahl::Ja,
    }));
    // Sofort weg, noch bevor gerechnet und geschrieben ist.
    assert!(p.liste().is_empty());
    let n = nachrichten(t);
    assert!(!n.is_empty());
    let _ = p.app.update(Message::TabWaehlen(0));
    for m in n {
        senden(&mut p.app, m);
    }
    senden(&mut p.app, Message::TabWaehlen(1));
    assert!(p.liste().is_empty());
    assert!(p.antwortdatei("V/SAM_9002.json").exists());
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
    assert_eq!(p.zeilen().len(), 1);
    assert_eq!(p.kurz("Joh.").stellen.len(), 2);
}

#[test]
fn schliessen_wartet_auf_antwort() {
    let mut p = oeffnen();
    let (ort, punkt) = p.punkt("Mich.");
    let t = p.app.update(Message::Aufbereiten(N::Antworten {
        ort,
        punkt,
        wahl: Wahl::Ja,
    }));
    let zu = p.app.update(Message::TabSchliessen(1));
    assert_eq!(p.app.tabs.len(), 2, "wartet auf die Antwort");
    ausfuehren(&mut p.app, t);
    ausfuehren(&mut p.app, zu);
    assert_eq!(p.app.tabs.len(), 1);
    assert!(p.antwortdatei("V/SAM_9002.json").exists());
}

#[test]
fn seite_oeffnen_springt_zur_zeile() {
    let mut p = oeffnen();
    let ort = p.kurz("Joh.").stellen[1].person.eintrag.clone();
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
    let a = &p.app.projekt().unwrap().aufbereiten;
    let alles = format!("{:?} {:?}", a.zeilen(), a.abkuerzungen());
    assert!(!alles.contains("Zwilling"), "{alles}");
    assert_eq!(p.zeilen().len(), 0, "gelesen wird in „Prüfen“");
}

/// Auch in Band VI fehlt eine Hausnummer.
fn zwei_ohne_haus() -> Probe {
    let mut p = oeffnen_nach(&["eintraege"], |daten| {
        let e = vater(1, "1812-01-01", "", "Mich.", "Muster", "Müller");
        schreiben(
            daten,
            "VI/SAM_9003.json",
            &seite(&["Mich. Muster Müller"], vec![e]),
        );
    });
    p.fehlt();
    p
}

#[test]
fn tasten_beantworten_und_springen() {
    let mut p = zwei_ohne_haus();
    let gewaehlt = |p: &Probe| {
        let a = &p.app.projekt().unwrap().aufbereiten;
        a.gewaehlt.clone().map(|g| g.ort.rel)
    };
    assert_eq!(gewaehlt(&p).as_deref(), Some("V/SAM_9002.json"));
    p.n(N::Taste(Taste::Weiter));
    assert_eq!(gewaehlt(&p).as_deref(), Some("VI/SAM_9003.json"));
    p.n(N::Taste(Taste::Ja));
    assert_eq!(p.liste(), ["9002: Mich. Muster, Müller"]);
    // Die nächste Frage ist gewählt.
    assert_eq!(gewaehlt(&p).as_deref(), Some("V/SAM_9002.json"));
    p.n(N::Taste(Taste::Nein));
    assert!(p.liste().is_empty());
}

#[test]
fn eigene_angabe_statt_vorschlag() {
    let mut p = oeffnen();
    p.fehlt();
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
    p.antworten("Mich.", Wahl::Ja);
    p.fehlt();
    assert!(ui(&p.app).find("Alles geklärt").is_ok());
}

// ---------- Ansicht „Fehlende Angaben“ ----------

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
    p.fehlt();
    for text in [
        "Ganzes Projekt, 1 von 5 Einträgen",
        "30. Mai 1809",
        "Taufe · 9002",
        "Mich. Muster, Müller",
        "Haus 114?",
        "Eine Taufe der Familie nennt 114",
        "Was die Hausgeschichte braucht, aber nicht in der Quelle steht.",
        "Unsicher Gelesenes klärst du in „Prüfen“, wer dieselbe Person ist, in der Hausgeschichte.",
    ] {
        assert!(sichtbar(&p.app, text), "„{text}“ fehlt");
    }
    klick(&mut p.app, "nein");
    assert!(p.liste().is_empty());
    assert!(sichtbar(&p.app, "Alle Antworten gespeichert"));
}

/// Rechts steht, worauf sich der Vorschlag stützt.
#[test]
fn rechts_steht_warum() {
    let mut p = oeffnen();
    p.fehlt();
    for text in [
        "Warum Haus 114?",
        "Dieser Eintrag",
        "SAM_9002, Zeile 1 · 30. Mai 1809",
        "Andere Einträge dazu",
        "SAM_9001, Zeile 1 · Taufe 1808",
        "Seite öffnen",
    ] {
        assert!(sichtbar(&p.app, text), "„{text}“ fehlt");
    }
    klick(&mut p.app, "Seite öffnen");
    assert_eq!(p.app.projekt().unwrap().workspace, Workspace::Eintragen);
}

#[test]
fn einzelne_stelle_zeigt_feld_mit_vorschlag() {
    let mut p = oeffnen();
    p.fehlt();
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
                "",
                &(i + 1).to_string(),
                "Franz",
                &format!("Name{i}"),
                "",
            )
        })
        .collect();
    schreiben(&p.daten, "VI/SAM_9003.json", &seite(&["Franz"], eintraege));
    let (_a, mut app) = leere_app();
    app.projekt_laden_sofort(&p.daten, &p.daten.join("../arbeit"));
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Aufbereiten));
    p.app = app;
    p.fehlt();
    p.n(N::Umfang(Umfang::Ordner("VI".into())));
    assert!(sichtbar(&p.app, "Franz Name0, 1"));
    assert!(!sichtbar(&p.app, "Franz Name900, 901"));
    // Mit den Tasten ans Ende: die gewählte Zeile kommt ins Bild.
    p.n(N::Taste(Taste::Hoch));
    let a = &p.app.projekt().unwrap().aufbereiten;
    assert_eq!(a.auswahl().unwrap().0.geschrieben, ["Franz Name1499, 1500"]);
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

/// Ohne Foto steht statt des Ausschnitts die Zeile der Abschrift da.
#[test]
fn ohne_foto_steht_die_zeile_da() {
    let p = oeffnen();
    assert_eq!(p.app.projekt().unwrap().aufbereiten.ausschnitte(), (0, 0));
    assert!(sichtbar(&p.app, "Joh. Beispiel Weber 31"));
    assert!(!sichtbar(&p.app, "Foto nicht da"));
}

#[test]
fn unsicheres_steht_nur_in_pruefen() {
    let mut p = oeffnen_nach(&["eintraege"], |daten| {
        let mut ohne = vater(2, "1812-01-02", "[?]", "Franz", "Ahorner", "[?]");
        ohne["personen"][0]["vorname"] = json!("[?]");
        let zeilen = ["Gg. [?Anderer] 5", "[?] Ahorner [?] [?]"];
        let e = vater(1, "1812-01-01", "5", "Gg.", "[?Anderer]", "");
        schreiben(daten, "VI/SAM_9003.json", &seite(&zeilen, vec![e, ohne]));
    });
    p.n(N::Umfang(Umfang::Ordner("VI".into())));
    p.fehlt();
    assert!(p.liste().is_empty(), "{:?}", p.liste());
    assert!(sichtbar(&p.app, "Alles geklärt"));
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
    let z = p.kurz("Joh.").clone();
    assert_eq!(z.ki, None, "eine Stelle sagt nichts über alle");
    let da: Vec<_> = z.stellen.iter().filter(|s| s.ki.is_some()).collect();
    assert_eq!(da.len(), 1);
    assert_eq!(da[0].ki.as_ref().unwrap().wert, "Johannes");
    assert!(sichtbar(&p.app, "KI schlägt an 1 Stelle etwas vor"));
    p.k(K::Waehlen(z.schluessel()));
    p.k(K::Stelle(da[0].person.clone(), Some("Johannes".into())));
    let a = &p.datei("_aufbereitung/seiten/V/SAM_9002.json")["antworten"];
    assert_eq!(
        *a,
        json!([{"eintrag": "e-2", "person": [0, "Vater"], "feld": "vorname", "wert": "Johannes",
            "art": "bestaetigt", "geschrieben": "Joh."}])
    );
    assert!(!p.daten.join("_aufbereitung/regeln.json").exists());
}

/// Für eine unbekannte Abkürzung gilt der Vorschlag überall.
#[test]
fn ki_zu_unbekannter_abkuerzung() {
    let mut p = mit_ki(
        json!([{"eintrag": "e-2", "person": [0, "Vater"], "feld": "vorname",
        "wert": "Hans Georg", "grund": "„Hs.“ steht für Hans.", "geschrieben": "Hsgg."}]),
    );
    let mut v = p.datei("V/SAM_9002.json");
    v["eintraege"][1]["personen"][0]["vorname"] = json!("Hsgg.");
    schreiben(&p.daten, "V/SAM_9002.json", &v);
    p.neu_oeffnen();
    p.k(K::Waehlen((KurzArt::Vorname, "Hsgg.".into())));
    for t in [
        "Hans Georg?",
        "KI schlägt vor",
        "KI schlägt vor: Hans Georg",
    ] {
        assert!(sichtbar(&p.app, t), "„{t}“ fehlt");
    }
    p.n(N::Taste(Taste::Ja));
    assert_eq!(p.kurz("Hsgg.").bedeutung(), Some("Hans Georg"));
    assert_eq!(p.regeln()["abkuerzungen"]["Hsgg."], json!(["Hans Georg"]));
}

#[test]
fn nein_zur_ki_bringt_die_frage_der_regeln() {
    let haus = json!({"eintrag": "e-1", "feld": "hausnummer", "wert": "115",
        "grund": "Nachbar von 114.", "geschrieben": ""});
    let mut p = mit_ki(json!([haus]));
    p.fehlt();
    let vorher = p.datei("_aufbereitung/vorschlaege/V/SAM_9002.json");
    p.antworten("Mich.", Wahl::Nein);
    assert_eq!(
        p.zeilen()[0].punkte[0].text,
        "Eine Taufe der Familie nennt 114"
    );
    let g = p.app.projekt().unwrap().aufbereiten.gewaehlt.clone();
    let g = g.expect("die Frage bleibt gewählt");
    assert_eq!(g.ort.id, "e-1");
    let a = p.datei("_aufbereitung/seiten/V/SAM_9002.json");
    assert_eq!(a["antworten"], json!([]));
    assert_eq!(
        a["vorschlaege_abgelehnt"],
        json!([{"eintrag": "e-1", "feld": "hausnummer", "wert": "115"}])
    );
    assert_eq!(p.datei("_aufbereitung/vorschlaege/V/SAM_9002.json"), vorher);
    senden(&mut p.app, Message::Rueckgaengig);
    assert!(p.zeilen()[0].punkte[0].ki.is_some());
}

#[test]
fn ki_zu_haus_und_ueberholtes() {
    let haus = json!({"eintrag": "e-1", "feld": "hausnummer", "wert": "115", "grund": "Nachbar von 114.",
        "geschrieben": ""});
    let mut p = mit_ki(json!([haus, ki_johannes("Jos.")]));
    let joh = p.kurz("Joh.");
    assert!(
        joh.stellen.iter().all(|s| s.ki.is_none()),
        "dort steht Joh."
    );
    let z = p.zeilen()[0].clone();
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
    let fragen = |p: &Probe| {
        let z = p.zeilen();
        let k = p.kurz("Joh.");
        let kurz = (k.heisst.clone(), k.moeglich.clone(), k.festgelegt);
        (z.len(), z[0].punkte[0].text.clone(), kurz)
    };
    assert_eq!(fragen(&ohne), fragen(&mit));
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

    // Regeln von einem anderen Rechner.
    assert_eq!(p.kurz("Joh.").bedeutung(), None);
    schreiben(
        &p.daten,
        "_aufbereitung/regeln.json",
        &json!({"abkuerzungen": {"Joh.": ["Johann"]}}),
    );
    senden(&mut p.app, Message::ProjektPruefen);
    assert_eq!(p.kurz("Joh.").bedeutung(), Some("Johann"));
}

// ---------- Ansicht „Abkürzungen“ ----------

/// Dazu zwei Berufe: „Häck.“ ist unbekannt.
fn mit_beruf() -> Probe {
    oeffnen_nach(&["eintraege"], |daten| {
        let e = vec![
            vater(1, "1812-01-01", "5", "Gg.", "Ahorner", "Häck."),
            vater(2, "1812-01-02", "6", "Franz", "Neumann", "Häck."),
        ];
        let zeilen = ["Gg. Ahorner Häck. 5", "Franz Neumann Häck. 6"];
        schreiben(daten, "VI/SAM_9003.json", &seite(&zeilen, e));
    })
}

fn beruf(kurz: &str) -> (KurzArt, String) {
    (KurzArt::Beruf, kurz.into())
}

#[test]
fn abkuerzungen_stehen_zuerst() {
    let p = mit_beruf();
    let a = &p.app.projekt().unwrap().aufbereiten;
    assert_eq!(a.ansicht(), Ansicht::Abkuerzungen);
    let liste: Vec<(&str, usize, Festgelegt)> = (a.abkuerzungen().iter())
        .map(|z| (z.kurz.as_str(), z.stellen.len(), z.festgelegt))
        .collect();
    assert_eq!(
        liste,
        [
            ("Joh.", 2, Festgelegt::Offen),
            ("Häck.", 2, Festgelegt::Offen),
            ("Gg.", 1, Festgelegt::Mitgeliefert),
            ("Mich.", 2, Festgelegt::Mitgeliefert),
        ]
    );
    for text in [
        "Alle 4",
        "Offen 2",
        "Mitgeliefert 2",
        "Johann oder Johannes?",
        "unbekannt",
        "Was heißt „Joh.“?",
        "Gilt für alle 2 Stellen und für alles, was später dazukommt.",
        "SAM_9001, Zeile 2 · Taufe 1808",
        "Die Abschrift bleibt, wie sie ist: Dort steht weiter „Joh.“",
    ] {
        assert!(sichtbar(&p.app, text), "„{text}“ fehlt");
    }
}

#[test]
fn einmal_festgelegt_gilt_ueberall_und_spaeter() {
    let mut p = oeffnen();
    klick(&mut p.app, "Johann");
    assert!(sichtbar(&p.app, "„Joh.“ heißt Johann"));
    assert_eq!(p.kurz("Joh.").festgelegt, Festgelegt::Projekt);
    assert_eq!(p.regeln()["abkuerzungen"]["Joh."], json!(["Johann"]));
    assert!(!p.antwortdatei("V/SAM_9001.json").exists());
    let e = vater(1, "1812-01-01", "5", "Joh.", "Ahorner", "");
    schreiben(
        &p.daten,
        "VI/SAM_9004.json",
        &seite(&["Joh. Ahorner 5"], vec![e]),
    );
    p.neu_oeffnen();
    let z = p.kurz("Joh.");
    assert_eq!((z.bedeutung(), z.stellen.len()), (Some("Johann"), 3));
}

#[test]
fn einzelne_stelle_weicht_ab() {
    let mut p = oeffnen();
    p.vorname("Joh.", "Johann");
    let ort = p.kurz("Joh.").stellen[1].person.clone();
    p.k(K::Stelle(ort.clone(), Some("Johannes".into())));
    let z = p.kurz("Joh.");
    assert_eq!((z.bedeutung(), z.abweichend()), (Some("Johann"), 1));
    assert_eq!(z.stellen[0].person.eintrag.rel, ort.eintrag.rel);
    for text in [
        "1 Stelle anders: Johannes",
        "Gilt an 1 von 2 Stellen und für alles, was später dazukommt.",
    ] {
        assert!(sichtbar(&p.app, text), "„{text}“ fehlt");
    }
    let a = p.datei("_aufbereitung/seiten/V/SAM_9002.json");
    assert_eq!(a["antworten"][0]["wert"], "Johannes");
    // Eine andere Bedeutung lässt die einzelne Stelle stehen.
    p.vorname("Joh.", "Johann Georg");
    assert_eq!(p.kurz("Joh.").abweichend(), 1);
    // „wie oben“ nimmt sie zurück.
    let ort = p.kurz("Joh.").stellen[0].person.clone();
    p.k(K::Stelle(ort, None));
    assert_eq!(p.kurz("Joh.").abweichend(), 0);
    let a = p.datei("_aufbereitung/seiten/V/SAM_9002.json");
    assert_eq!(a["antworten"], json!([]));
    senden(&mut p.app, Message::Rueckgaengig);
    assert_eq!(p.kurz("Joh.").abweichend(), 1);
}

#[test]
fn eigene_bedeutung_ueberall_oder_nur_hier() {
    let mut p = oeffnen();
    assert!(!sichtbar(&p.app, "An allen Stellen heißt es:"));
    klick(&mut p.app, "anderes …");
    assert!(sichtbar(&p.app, "An allen Stellen heißt es:"));
    p.k(K::Eingabe(" Johann Georg ".into()));
    klick(&mut p.app, "Übernehmen");
    assert_eq!(p.kurz("Joh.").bedeutung(), Some("Johann Georg"));
    assert!(!sichtbar(&p.app, "Übernehmen"));
    let z = p.kurz("Joh.");
    let (s, ort) = (z.schluessel(), z.stellen[0].person.clone());
    p.k(K::Eigenes(s, Eigenes::Stelle(ort)));
    assert!(sichtbar(
        &p.app,
        "Nur hier, SAM_9001 · Taufe 1808 („Joh.“):"
    ));
    p.k(K::Eingabe("Jonathan".into()));
    klick(&mut p.app, "Nur hier übernehmen");
    let z = p.kurz("Joh.");
    assert_eq!(z.stellen[0].hier.as_deref(), Some("Jonathan"));
    assert_eq!(z.bedeutung(), Some("Johann Georg"));
}

#[test]
fn loeschen_bringt_die_vorgabe_zurueck() {
    let mut p = mit_beruf();
    assert!(!sichtbar(&p.app, "Löschen"));
    p.vorname("Mich.", "Micha");
    klick(&mut p.app, "Löschen");
    let z = p.kurz("Mich.");
    assert_eq!(
        (z.bedeutung(), z.festgelegt),
        (Some("Michael"), Festgelegt::Mitgeliefert)
    );
    p.k(K::Festlegen(beruf("Häck."), "Häcker".into()));
    klick(&mut p.app, "Löschen");
    p.neu_oeffnen();
    assert_eq!(p.kurz("Häck.").festgelegt, Festgelegt::Offen);
}

#[test]
fn neue_abkuerzung_fuer_beruf() {
    let mut p = mit_beruf();
    klick(&mut p.app, "+ Abkürzung");
    p.k(K::NeuArt(KurzArt::Beruf));
    p.k(K::NeuKurz("Häck".into()));
    assert!(sichtbar(
        &p.app,
        "Meinst du „Häck.“? Das steht an 2 Stellen."
    ));
    p.k(K::NeuKurz("Häck.".into()));
    assert!(sichtbar(&p.app, "„Häck.“ steht an 2 Stellen."));
    p.k(K::NeuHeisst("Häcker".into()));
    klick(&mut p.app, "Festlegen");
    assert!(sichtbar(&p.app, "„Häck.“ heißt Häcker"));
    assert_eq!(p.regeln()["abkuerzungen_beruf"]["Häck."], json!(["Häcker"]));
    assert_eq!(p.kurz("Häck.").festgelegt, Festgelegt::Projekt);
    // Zwei Wörter sind keine Abkürzung.
    p.k(K::Neu);
    p.k(K::NeuKurz("b. d. T.".into()));
    p.k(K::NeuHeisst("bei der Taufe".into()));
    p.k(K::NeuFertig);
    assert!(meldung(&p.app).contains("einzelnes Wort"));
}

#[test]
fn filter_und_tasten_der_abkuerzungen() {
    let mut p = mit_beruf();
    let gewaehlt = |p: &Probe| {
        let a = &p.app.projekt().unwrap().aufbereiten;
        a.kurz.auswahl().unwrap().kurz.clone()
    };
    p.n(N::Taste(Taste::Runter));
    assert_eq!(gewaehlt(&p), "Häck.");
    p.n(N::Taste(Taste::Weiter));
    assert_eq!(gewaehlt(&p), "Joh.");
    p.n(N::Taste(Taste::Hoch));
    assert_eq!(gewaehlt(&p), "Mich.");
    p.k(K::Filter(Filter::Offen));
    assert!(!sichtbar(&p.app, "mitgeliefert"));
    p.k(K::Filter(Filter::VonDir));
    assert!(sichtbar(&p.app, "Keine"));
}

// ---------- Gänsefüßchen ----------

/// Seite 9002 beginnt mit Gänsefüßchen; darüber, auf 9001, steht „Joh. Beispiel Weber 31“.
#[test]
fn gaensefuesschen_am_seitenanfang() {
    let mut p = oeffnen_nach(&["eintraege"], |daten| {
        let e = vec![
            vater(1, "\"", "\"", "Franz", "\"", ""),
            vater(2, "\"", "13", "Adam", "\"", ""),
        ];
        let zeilen = ["\" Franz \" \"", "\" Adam \" 13"];
        schreiben(daten, "V/SAM_9002.json", &seite(&zeilen, e));
    });
    p.fehlt();
    p.n(N::Umfang(Umfang::Seite("V/SAM_9002.json".into())));
    let z = p.zeilen()[0].clone();
    assert_eq!(z.geschrieben, ["Franz 〃, 〃"]);
    let fragen: Vec<(&str, &str)> = (z.punkte.iter())
        .map(|p| (p.text.as_str(), p.knoepfe[0].text.as_str()))
        .collect();
    assert_eq!(
        fragen,
        [
            ("„〃“, im Eintrag davor steht „Beispiel“", "Beispiel"),
            ("Haus: „〃“, im Eintrag davor steht „31“", "31"),
            ("„〃“, im Eintrag davor steht 12. Mai 1808", "12. Mai 1808"),
        ]
    );
    assert_eq!(p.zeilen()[1].punkte.len(), 2);
    // Erst unten antworten, dann oben: Beides gilt, nichts wird neu gefragt.
    let beantworten = |p: &mut Probe, zeile: usize| {
        let z = p.zeilen()[zeile].clone();
        for x in &z.punkte {
            p.n(N::Antworten {
                ort: z.ort.clone(),
                punkt: x.schluessel.clone(),
                wahl: x.knoepfe[0].wahl.clone(),
            });
        }
    };
    let (ort, punkt) = (
        p.zeilen()[1].ort.clone(),
        p.zeilen()[1].punkte[0].schluessel.clone(),
    );
    p.n(N::Antworten {
        ort,
        punkt,
        wahl: Wahl::Wert("Beispiel".into()),
    });
    assert_eq!(p.zeilen()[1].punkte.len(), 1);
    beantworten(&mut p, 0);
    // Das Datum darunter folgt der Antwort darüber von selbst.
    assert!(p.liste().is_empty(), "{:?}", p.zeilen());
    let a = &p.app.projekt().unwrap().aufbereiten;
    let adam = (a.fassung().unwrap().eintraege.iter())
        .find(|e| e.personen[0].vorname.wert.as_deref() == Some("Adam"))
        .unwrap();
    assert_eq!(adam.datum.wert.as_deref(), Some("1808-05-12"));
    assert_eq!(adam.personen[0].name.wert.as_deref(), Some("Beispiel"));
}

/// Eigene Eintragsarten: Gebäude haben ihre Abkürzungen, und eine geänderte Art gilt sofort.
#[test]
fn eigene_art_mit_gebaeuden() {
    use lesepult_app::eintragsarten::ArtenNachricht;
    use lesepult_kern::eintragsarten::{Arten, Aufbereiten, vorlagen};
    let mut p = oeffnen_nach(&["eintraege"], |daten| {
        let mut arten = Arten::laden(daten);
        let kataster = vorlagen().into_iter();
        arten
            .arten
            .extend(kataster.filter(|a| a.schluessel == "Brandkataster"));
        arten.speichern(daten, "20260101-120000").unwrap();
        let eintrag = json!({"id": "e-1", "art": "Brandkataster", "datum": "1805", "hausnummer": "7",
            "zeilen": [1], "personen": [{"rolle": "Besitzer", "vorname": "Adam", "name": "Probe"}],
            "listen": {"l-gebaeude": [
                {"id": "g-1", "werte": {"f-gebaeude": "Scheune"}},
                {"id": "g-2", "werte": {"f-gebaeude": "Nebengeb."}}]}});
        let s = seite(&["7 Adam Probe Scheune Nebengeb."], vec![eintrag]);
        schreiben(daten, "VII/SAM_9004.json", &s);
    });
    let zahl = |p: &Probe| {
        let t = &p.app.projekt().unwrap().aufbereiten;
        t.zahlen().1
    };
    assert_eq!(zahl(&p), 6);
    let z = p.kurz("Nebengeb.").clone();
    assert_eq!(
        (z.art, z.festgelegt),
        (KurzArt::Gebaeude, Festgelegt::Offen)
    );
    assert_eq!(z.stellen[0].stelle.titel, "Brandkataster 1805");

    // Nur an dieser Stelle.
    p.k(K::Waehlen(z.schluessel()));
    p.k(K::Stelle(
        z.stellen[0].person.clone(),
        Some("Nebenbau".into()),
    ));
    assert_eq!(p.kurz("Nebengeb.").festgelegt, Festgelegt::Einzeln);
    let v = p.datei("_aufbereitung/seiten/VII/SAM_9004.json");
    assert_eq!(v["antworten"][0]["feld"], "gebaeude");
    assert_eq!(v["antworten"][0]["person"][1], "f-gebaeude@g-2");
    // Überall.
    p.k(K::Stelle(z.stellen[0].person.clone(), None));
    p.k(K::Festlegen(z.schluessel(), "Nebengebäude".into()));
    assert_eq!(
        p.regeln()["abkuerzungen_gebaeude"]["Nebengeb."],
        json!(["Nebengebäude"])
    );
    p.neu_oeffnen();
    assert_eq!(p.kurz("Nebengeb.").bedeutung(), Some("Nebengebäude"));

    let mut arten = Arten::laden(&p.daten);
    let art = arten
        .arten
        .iter_mut()
        .find(|a| a.schluessel == "Brandkataster");
    art.unwrap().aufbereiten = Aufbereiten::Nie;
    let tab = p.app.projekt().unwrap().id;
    let n = ArtenNachricht::Gespeichert(tab, Ok(Box::new(arten)));
    senden(&mut p.app, Message::Eintragsarten(n));
    assert_eq!(zahl(&p), 5);
}

// ---------- Fenster „Von der KI“ ----------

fn ki_posten(p: &Probe) -> Vec<(bool, String)> {
    lesepult_app::ki_liste::posten(p.app.projekt().unwrap())
        .into_iter()
        .map(|x| (x.unsicher, x.text))
        .collect()
}

fn ki_waehlen(p: &mut Probe, teil: &str, n: fn(String) -> KiNachricht) {
    let alle = lesepult_app::ki_liste::posten(p.app.projekt().unwrap());
    let x = alle.into_iter().find(|x| x.text.contains(teil));
    let s = x.unwrap_or_else(|| panic!("„{teil}“ fehlt")).schluessel;
    senden(&mut p.app, Message::KiListe(n(s)));
}

/// Eine sichere und eine unsichere Antwort und zwei Einträge der KI auf verschiedenen Seiten.
fn mit_ki_liste() -> Probe {
    let mut sicher = ki_johannes("Joh.");
    sicher["sicher"] = json!(true);
    let haus = json!({"eintrag": "e-1", "feld": "hausnummer", "wert": "115",
        "grund": "Nachbar von 114.", "geschrieben": ""});
    let mut p = mit_ki(json!([haus, sicher]));
    let rel = "VI/SAM_9003.json";
    let mut s = p.datei(rel);
    s["eintraege"][0]["ki"] = json!({"programm": "Claude"});
    s["eintraege"][0]["personen"][0]["von_ki"] = json!(["vorname", "name"]);
    schreiben(&p.daten, rel, &s);
    p.neu_oeffnen();
    p
}

#[test]
fn liste_der_ki_unsicheres_zuerst() {
    let mut p = mit_ki_liste();
    let soll = [
        (true, "Hausnummer: 115"),
        (false, "Vorname: Joh. → Johannes"),
        (false, "Vater: Gg. Ahorner"),
    ];
    assert_eq!(ki_posten(&p), soll.map(|(u, t)| (u, t.to_owned())));
    // Was gilt, fehlt nicht mehr; das Unsichere schon.
    p.fehlt();
    assert_eq!(p.zeilen()[0].punkte[0].text, "Haus 115?");
    senden(&mut p.app, Message::KiListe(KiNachricht::Zeigen(true)));
    for t in [
        "KI, unsicher",
        "KI, ungeprüft",
        "Nachbar von 114.",
        "Stimmt nicht",
    ] {
        assert!(sichtbar(&p.app, t), "„{t}“ fehlt");
    }
}

#[test]
fn liste_der_ki_bestaetigen_und_ablehnen() {
    let mut p = mit_ki_liste();
    ki_waehlen(&mut p, "Johannes", KiNachricht::Ja);
    let a = p.datei("_aufbereitung/seiten/V/SAM_9002.json");
    assert_eq!(a["antworten"][0]["art"], "bestaetigt");
    assert_eq!(a["antworten"][0]["wert"], "Johannes");

    ki_waehlen(&mut p, "115", KiNachricht::Nein);
    let a = p.datei("_aufbereitung/seiten/V/SAM_9002.json");
    assert_eq!(a["vorschlaege_abgelehnt"][0]["wert"], "115");

    // Ein Eintrag auf einer Seite, die nicht offen ist.
    ki_waehlen(&mut p, "Ahorner", KiNachricht::Ja);
    let e = p.datei("VI/SAM_9003.json")["eintraege"][0].clone();
    assert!(e["personen"][0].get("von_ki").is_none(), "{e}");
    assert_eq!(
        e["ki"],
        json!({"programm": "Claude"}),
        "die Herkunft bleibt"
    );
    assert_eq!(ki_posten(&p), []);
}

/// Ändern in der Liste gilt nur an dieser Stelle, auch bei einer Abkürzung.
#[test]
fn liste_der_ki_aendern() {
    let mut p = mit_ki_liste();
    ki_waehlen(&mut p, "Johannes", KiNachricht::Aendern);
    senden(
        &mut p.app,
        Message::KiListe(KiNachricht::Tippen("Johann".into())),
    );
    senden(&mut p.app, Message::KiListe(KiNachricht::Uebernehmen));
    let a = p.datei("_aufbereitung/seiten/V/SAM_9002.json");
    assert_eq!(a["antworten"][0]["art"], "ueberschrieben");
    assert_eq!(a["antworten"][0]["wert"], "Johann");
    assert!(!p.daten.join("_aufbereitung/regeln.json").exists());
    assert_eq!(ki_posten(&p).len(), 2);
}
