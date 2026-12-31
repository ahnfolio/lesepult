//! Übergabe an die Hausgeschichte: Dialog, Datei, automatisch, ungeklärte Nennungen. Alle Daten
//! erfunden, alles unter `tempfile`.

mod gemeinsam;
#[path = "../../lesepult-kern/tests/aufbereiten_hilfe/mod.rs"]
mod hilfe;

use std::path::{Path, PathBuf};
use std::time::Duration;

use gemeinsam::{leere_app, senden, ui};
use hilfe::Hp;
use lesepult_app::app::{App, Dialog, Message, Workspace};
use lesepult_app::aufbereiten::abkuerzungen::KurzNachricht as K;
use lesepult_app::aufbereiten::fragen::PunktArt;
use lesepult_app::aufbereiten::uebergeben::UebergabeNachricht as U;
use lesepult_app::aufbereiten::{Ansicht, AufbereitenNachricht as N, Umfang};
use lesepult_kern::aufbereiten::regelwerk::KurzArt;
use serde_json::{Value, json};

fn vater(datum: &str, haus: &str, vorname: &str, name: &str) -> Value {
    json!({"art": "Taufe", "datum": datum, "hausnummer": haus, "zeilen": [1],
        "personen": [{"rolle": "Vater", "vorname": vorname, "name": name}]})
}

fn schreiben(daten: &Path, rel: &str, eintraege: &[Value]) {
    let p = daten.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    let v = json!({"zeilen": [{"n": 1, "id": "z-1", "text": "Wortlaut", "y": 0.1}],
        "eintraege": eintraege});
    std::fs::write(p, v.to_string()).unwrap();
}

struct Probe {
    dir: tempfile::TempDir,
    _app: tempfile::TempDir,
    _haus: Option<tempfile::TempDir>,
    app: App,
    daten: PathBuf,
}

fn oeffnen() -> Probe {
    oeffnen_nach(|_| {})
}

fn oeffnen_nach(vorher: impl FnOnce(&Path)) -> Probe {
    let dir = tempfile::tempdir().unwrap();
    // Der volle Name: Unter Windows kann der Ordner für Temporäres kurz heißen (`RUNNER~1`).
    let daten = dunce::canonicalize(dir.path()).unwrap().join("Musterdorf");
    std::fs::create_dir_all(&daten).unwrap();
    std::fs::write(
        daten.join("projekt.json"),
        json!({"titel": "Musterdorf", "muster": "frei", "zusaetze": ["eintraege"]}).to_string(),
    )
    .unwrap();
    schreiben(
        &daten,
        "V/SAM_9001.json",
        &[
            vater("1808-03-03", "114", "Michael", "Muster"),
            vater("1808-05-12", "31", "Joh.", "Beispiel"),
        ],
    );
    schreiben(
        &daten,
        "VI/SAM_9003.json",
        &[vater("1812-01-01", "5", "Georg", "Ahorner")],
    );
    vorher(&daten);
    let (_app, mut app) = leere_app();
    app.uebergabe_ruhe = Duration::ZERO;
    app.projekt_laden_sofort(&daten, &dir.path().join("arbeit"));
    assert_eq!(app.tabs.len(), 2, "{:?}", app.meldung);
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Aufbereiten));
    Probe {
        dir,
        _app,
        _haus: None,
        app,
        daten,
    }
}

impl Probe {
    fn n(&mut self, n: N) {
        senden(&mut self.app, Message::Aufbereiten(n));
    }

    fn u(&mut self, u: U) {
        self.n(N::Uebergabe(u));
    }

    fn da(&self, text: &str) -> bool {
        ui(&self.app).find(text).is_ok()
    }

    fn klick(&mut self, text: &str) {
        let neu: Vec<Message> = {
            let mut u = ui(&self.app);
            u.click(text).unwrap_or_else(|e| panic!("„{text}“: {e:?}"));
            u.into_messages().collect()
        };
        for m in neu {
            senden(&mut self.app, m);
        }
    }

    /// Wählt eine Projektdatei der Hausgeschichte; ihr Ordner.
    fn haus(&mut self, schema_6: bool) -> PathBuf {
        let (t, pfad) = hilfe::hausgeschichte(&[Hp::default()], &[]);
        if schema_6 {
            drop(hilfe::auf_schema_6(&pfad));
        }
        self._haus = Some(t);
        let tab = self.app.projekt().unwrap().id;
        self.n(N::HausGewaehlt(tab, Some(pfad.clone())));
        senden(&mut self.app, Message::MeldungSchliessen);
        pfad.parent().unwrap().to_owned()
    }

    fn ids(&self) -> usize {
        let text = std::fs::read_to_string(self.daten.join("V/SAM_9001.json")).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        let e = v["eintraege"].as_array().unwrap();
        e.iter().filter(|e| e["id"].is_string()).count()
    }

    fn meldung(&self) -> String {
        let m = self.app.meldung.as_ref();
        m.map_or(String::new(), |m| m.text.clone())
    }

    /// Ändert die Seite, wie wenn sie in „Prüfen“ gespeichert wird.
    fn seite_aendern(&mut self, rel: &str, f: impl FnOnce(&mut Value)) {
        let datei = self.daten.join(rel);
        let mut v: Value = serde_json::from_slice(&std::fs::read(&datei).unwrap()).unwrap();
        f(&mut v);
        std::fs::write(&datei, v.to_string()).unwrap();
        let seite = lesepult_kern::seite::Seite::aus_bytes(v.to_string().as_bytes()).unwrap();
        self.app
            .projekt_mut()
            .unwrap()
            .uebersicht_auffrischen(rel, &seite);
        senden(&mut self.app, Message::MeldungSchliessen);
    }
}

/// Die Übergabedateien in einem Ordner.
fn dateien(ordner: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(ordner)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".aufbereitung.json"))
        .collect();
    v.sort();
    v
}

fn lesen(p: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
}

#[test]
fn dialog_nennt_offene_und_unlesbare() {
    let mut p = oeffnen_nach(|d| std::fs::write(d.join("V/SAM_9002.json"), "{kaputt").unwrap());
    assert!(
        !p.da("An die Hausgeschichte übergeben …"),
        "steht in „Eintragen“"
    );
    senden(&mut p.app, Message::WorkspaceWaehlen(Workspace::Eintragen));
    p.klick("An die Hausgeschichte übergeben …");
    assert!(p.da("An die Hausgeschichte übergeben"));
    assert!(p.da("Einträge"));
    assert!(p.da("3"));
    assert!(p.da(
        "1 Abkürzung ist noch offen. Diese Stellen kommen als „zu prüfen“ mit. Du kannst später noch einmal übergeben."
    ));
    assert!(p.da(
        "1 Seite ist nicht lesbar und fehlt. Was die Hausgeschichte von ihr schon hat, bleibt dort."
    ));
    p.u(U::Umfang(Some("VI".into())));
    assert!(!p.da(
        "1 Abkürzung ist noch offen. Diese Stellen kommen als „zu prüfen“ mit. Du kannst später noch einmal übergeben."
    ));
    assert!(!p.da(
        "1 Seite ist nicht lesbar und fehlt. Was die Hausgeschichte von ihr schon hat, bleibt dort."
    ));
}

#[test]
fn dialog_beginnt_mit_dem_gewaehlten_band() {
    let mut p = oeffnen();
    p.n(N::Umfang(Umfang::Seite("VI/SAM_9003.json".into())));
    p.u(U::Oeffnen);
    let ziel = p.dir.path().join("Band.aufbereitung.json");
    p.u(U::ZielGewaehlt(Some(ziel.clone())));
    let v = lesen(&ziel);
    assert_eq!(v["inhalt"]["eintraege"].as_array().unwrap().len(), 1);
    assert_eq!(v["inhalt"]["umfang"], json!(["VI"]));
}

#[test]
fn abbrechen_schreibt_nichts() {
    let mut p = oeffnen();
    p.u(U::Oeffnen);
    p.klick("Abbrechen");
    assert_eq!(p.app.dialog, None);
    p.u(U::Oeffnen);
    p.u(U::ZielGewaehlt(None));
    assert!(p.app.dialog.is_some());
    assert_eq!(p.ids(), 0);
    assert!(!p.daten.join("_aufbereitung").exists());
}

#[test]
fn laedt_noch_ist_gesperrt() {
    let mut p = oeffnen();
    p.app.projekt_mut().unwrap().laedt = Some((1, 2));
    p.u(U::Oeffnen);
    assert!(p.da("Die Abschrift wird noch gelesen …"));
    let mut u = ui(&p.app);
    u.click("Datei speichern …").unwrap();
    assert_eq!(u.into_messages().count(), 0);
}

#[test]
fn datei_speichern() {
    let mut p = oeffnen();
    p.u(U::Oeffnen);
    let ziel = p.dir.path().join("Für Anna.json");
    p.u(U::ZielGewaehlt(Some(ziel)));
    assert_eq!(p.app.dialog, None);
    let da = dateien(p.dir.path());
    assert_eq!(da, [p.dir.path().join("Für Anna.aufbereitung.json")]);
    let v = lesen(&da[0]);
    assert_eq!(v["inhalt"]["eintraege"].as_array().unwrap().len(), 3);
    assert_eq!(p.ids(), 2);
    assert!(
        p.meldung().contains("Für Anna.aufbereitung.json"),
        "{}",
        p.meldung()
    );
    let aktion = p.app.meldung.as_ref().unwrap().aktion.as_ref().unwrap();
    assert_eq!(aktion.0, "Im Ordner zeigen");
}

/// Die ergänzte Endung darf nichts ersetzen, wonach das System nicht gefragt hat.
#[test]
fn ergaenzter_name_ersetzt_nichts() {
    let mut p = oeffnen();
    let schon = p.dir.path().join("Alt.aufbereitung.json");
    std::fs::write(&schon, "alt").unwrap();
    p.u(U::Oeffnen);
    p.u(U::ZielGewaehlt(Some(p.dir.path().join("Alt"))));
    assert_eq!(std::fs::read_to_string(&schon).unwrap(), "alt");
    assert!(p.meldung().contains("gibt es schon"), "{}", p.meldung());
}

#[test]
fn automatisch_nach_jeder_aenderung() {
    let mut p = oeffnen();
    let ordner = p.haus(true);
    assert!(dateien(&ordner).is_empty());
    p.u(U::Automatisch(true));
    let da = dateien(&ordner);
    assert_eq!(da.len(), 1);
    let v = lesen(&da[0]);
    assert_eq!(v["nummer"], 1);
    assert_eq!(v["inhalt"]["umfang"], Value::Null);
    assert_eq!(p.meldung(), "");

    p.n(N::Ansicht(Ansicht::Fehlt));
    assert_eq!(lesen(&da[0]), v, "ohne Änderung bleibt die Datei");

    let joh = (KurzArt::Vorname, "Joh.".to_owned());
    p.n(N::Kurz(K::Festlegen(joh, "Johann".into())));
    let v = lesen(&da[0]);
    assert_eq!(v["nummer"], 2);
    assert!(v.to_string().contains("Johann"));

    p.u(U::Automatisch(false));
    p.seite_aendern("VI/SAM_9003.json", |v| {
        v["eintraege"][0]["personen"][0]["vorname"] = json!("Franz");
    });
    assert_eq!(lesen(&da[0])["nummer"], 2);
}

#[test]
fn automatisch_auch_beim_naechsten_oeffnen() {
    let mut p = oeffnen();
    let ordner = p.haus(true);
    p.u(U::Automatisch(true));
    let da = dateien(&ordner);
    let mut v = lesen(&p.daten.join("VI/SAM_9003.json"));
    v["eintraege"][0]["personen"][0]["vorname"] = json!("Franz");
    std::fs::write(p.daten.join("VI/SAM_9003.json"), v.to_string()).unwrap();

    let mut app = App::mit_einstellungen(Some(p._app.path().join("einstellungen.json")));
    app.uebergabe_ruhe = Duration::ZERO;
    senden(&mut app, Message::OeffnenGewaehlt(Some(p.daten.clone())));
    assert!(lesen(&da[0]).to_string().contains("Franz"));
}

#[test]
fn automatisch_nur_mit_neuer_hausgeschichte() {
    let mut p = oeffnen();
    let ordner = p.haus(false);
    p.u(U::Automatisch(true));
    assert!(dateien(&ordner).is_empty());
    assert_eq!(p.ids(), 0);
}

/// Wer die Projektdatei hier wählt, richtet damit das automatische Übergeben ein.
#[test]
fn datei_waehlen_im_dialog_schaltet_ein() {
    let mut p = oeffnen();
    p.u(U::Oeffnen);
    assert!(p.da("Datei wählen …"));
    let (t, pfad) = hilfe::hausgeschichte(&[Hp::default()], &[]);
    drop(hilfe::auf_schema_6(&pfad));
    let tab = p.app.projekt().unwrap().id;
    p.u(U::HausGewaehlt(tab, Some(pfad)));
    assert!(p.app.einstellungen.uebergibt_automatisch(&p.daten));
    assert_eq!(dateien(t.path()).len(), 1);
    assert!(matches!(p.app.dialog, Some(Dialog::Uebergabe)));
}

/// Ist die gewählte Datei nicht lesbar, gilt weiter die bisherige, und an sie geht nichts von
/// selbst.
#[test]
fn unlesbare_datei_im_dialog_schaltet_nichts_ein() {
    let mut p = oeffnen();
    let ordner = p.haus(true);
    let kaputt = p.dir.path().join("Kaputt.hausgeschichte");
    std::fs::write(&kaputt, "keine Datenbank").unwrap();
    let tab = p.app.projekt().unwrap().id;
    p.u(U::HausGewaehlt(tab, Some(kaputt)));
    assert!(
        p.meldung()
            .starts_with("Die Hausgeschichte ist nicht geladen")
    );
    assert!(!p.app.einstellungen.uebergibt_automatisch(&p.daten));
    assert!(dateien(&ordner).is_empty());
}

#[test]
fn gescheitert_wird_gemeldet() {
    let mut p = oeffnen();
    let ordner = p.haus(true);
    std::fs::create_dir_all(p.daten.join("_aufbereitung")).unwrap();
    let k = p.daten.join("_aufbereitung/kennungen.json");
    std::fs::write(&k, "{kaputt").unwrap();
    p.u(U::Automatisch(true));
    assert!(dateien(&ordner).is_empty());
    let m = p.app.meldung.as_ref().unwrap();
    assert!(m.fehler && m.text.starts_with("Nicht an die Hausgeschichte übergeben:"));
    std::fs::remove_file(&k).unwrap();
    p.klick("Erneut versuchen");
    assert_eq!(dateien(&ordner).len(), 1);
}

#[test]
fn ungeklaerte_nennung_wird_gefragt() {
    let mut p = oeffnen();
    let ordner = p.haus(true);
    p.u(U::Automatisch(true));
    let datei = dateien(&ordner).remove(0);
    let kennung = |v: &Value| {
        let e = v["inhalt"]["eintraege"].as_array().unwrap();
        let e = e.iter().find(|e| e["band"] == "VI").unwrap();
        (e["personen"][0]["kennung"].clone(), e["ungeklaert"].clone())
    };
    let vorher = kennung(&lesen(&datei)).0;
    p.seite_aendern("VI/SAM_9003.json", |v| {
        v["eintraege"][0]["personen"][0] =
            json!({"rolle": "Vater", "vorname": "Hans", "name": "Probe"});
    });
    assert_eq!(kennung(&lesen(&datei)).1, json!([vorher]));
    let a = &p.app.projekt().unwrap().aufbereiten;
    let z = (a.zeilen().into_iter())
        .find(|z| z.ort.rel.starts_with("VI/"))
        .unwrap();
    let q = &z.punkte[0];
    assert!(matches!(q.art, PunktArt::Nennung { .. }));
    assert_eq!(
        q.text,
        "Früher stand hier „Georg Ahorner“ (Vater). Wer ist das jetzt?"
    );
    let k: Vec<&str> = q.knoepfe.iter().map(|k| k.text.as_str()).collect();
    assert_eq!(k, ["Hans Probe", "steht nicht mehr da"]);
    let (ort, punkt, wahl) = (
        z.ort.clone(),
        q.schluessel.clone(),
        q.knoepfe[0].wahl.clone(),
    );
    p.n(N::Antworten { ort, punkt, wahl });
    let (jetzt, offen) = kennung(&lesen(&datei));
    assert_eq!(jetzt, vorher);
    assert!(offen.as_array().is_none_or(Vec::is_empty));
    let a = &p.app.projekt().unwrap().aufbereiten;
    assert!(a.zeilen().iter().all(|z| !z.ort.rel.starts_with("VI/")));
}

/// Probelauf mit einem großen Projekt: Auf den Seiten kommen nur ids dazu, der Wortlaut bleibt
/// im Lesepult, und eine Änderung lässt alle übrigen Kennungen, wie sie sind.
#[test]
fn probelauf_grosses_projekt() {
    const SEITEN: usize = 150;
    let rel = |s: usize| format!("{}/P_{s:04}.json", ["V", "VI"][s % 2]);
    let mut p = oeffnen_nach(|d| {
        for s in 0..SEITEN {
            let e: Vec<Value> = (0..8)
                .map(|i| {
                    let k = s * 8 + i;
                    let name = format!("Name{}", ["a", "b", "c", "d"][k % 4].repeat(1 + k % 13));
                    let haus = if k % 5 == 0 {
                        String::new()
                    } else {
                        (k % 170).to_string()
                    };
                    let vor = ["Mich.", "Gg.", "Michael"][k % 3];
                    let mut e = vater(&(1800 + k % 60).to_string(), &haus, vor, &name);
                    e["bemerkung"] = json!("GEHEIMBEMERKUNG");
                    e
                })
                .collect();
            schreiben(d, &rel(s), &e);
        }
    });
    let ohne_ids = |daten: &Path| -> Vec<Value> {
        (0..SEITEN)
            .map(|s| {
                let mut v = lesen(&daten.join(rel(s)));
                for e in v["eintraege"].as_array_mut().unwrap() {
                    e.as_object_mut().unwrap().remove("id");
                }
                v
            })
            .collect()
    };
    let vorher = ohne_ids(&p.daten);
    let ordner = p.haus(true);
    let t = std::time::Instant::now();
    p.u(U::Automatisch(true));
    println!("erste Übergabe: {:?}", t.elapsed());
    assert_eq!(p.meldung(), "");
    assert_eq!(ohne_ids(&p.daten), vorher);

    let datei = dateien(&ordner).remove(0);
    let text = std::fs::read_to_string(&datei).unwrap();
    println!("{} KB", text.len() / 1024);
    assert!(!text.contains("Wortlaut") && !text.contains("GEHEIM"));
    let kennungen = |v: &Value| -> Vec<(Value, Vec<Value>)> {
        let e = v["inhalt"]["eintraege"].as_array().unwrap().iter();
        e.map(|e| {
            let p = e["personen"].as_array().unwrap().iter();
            (
                e["kennung"].clone(),
                p.map(|p| p["kennung"].clone()).collect(),
            )
        })
        .collect()
    };
    let eins = lesen(&datei);
    assert_eq!(kennungen(&eins).len(), SEITEN * 8 + 3);

    let t = std::time::Instant::now();
    p.seite_aendern(&rel(7), |v| {
        let e = v["eintraege"].as_array_mut().unwrap();
        e.remove(3);
        e.swap(0, 1);
    });
    println!("nach einer Änderung: {:?}", t.elapsed());
    let zwei = lesen(&datei);
    assert_eq!(zwei["nummer"], 2);
    let (eins, zwei) = (kennungen(&eins), kennungen(&zwei));
    assert_eq!(zwei.len(), eins.len() - 1);
    assert!(zwei.iter().all(|k| eins.contains(k)));
}

/// Wer laut Hausgeschichte in dem Haus wohnte, steht neben der Frage nach dem Haus.
#[test]
fn wer_im_haus_genannt_ist() {
    let z = "Zählung 1796";
    let mut p = oeffnen_nach(|daten| {
        let familie = |datum: &str, haus: &str, kind: &str| {
            json!({"art": "Taufe", "datum": datum, "hausnummer": haus, "zeilen": [1], "personen": [
                {"rolle": "Vater", "vorname": "Michael", "name": "Güntter", "beruf": "Müller"},
                {"rolle": "Mutter", "vorname": "Eva"},
                {"rolle": "Täufling", "vorname": kind}]})
        };
        // Eine Taufe derselben Familie ohne Hausnummer.
        let e = [
            familie("1808-03-03", "114", "Kaspar"),
            familie("1811-07-09", "", "Joseph"),
        ];
        schreiben(daten, "V/SAM_9004.json", &e);
    });
    let (t, pfad) = hilfe::hausgeschichte(
        &[Hp {
            vorname: "Michael",
            name: "Günter",
            beruf: Some("Müller"),
            genannt: &[(z, "114", "Brandkataster", (1801, 1817))],
            ..Hp::default()
        }],
        &[],
    );
    p._haus = Some(t);
    let tab = p.app.projekt().unwrap().id;
    p.n(N::HausGewaehlt(tab, Some(pfad)));
    p.n(N::Ansicht(Ansicht::Fehlt));
    p.n(N::Umfang(Umfang::Seite("V/SAM_9004.json".into())));
    assert!(p.da("Haus 114 in der Hausgeschichte"), "{}", p.meldung());
    assert!(p.da("Michael Günter, Müller, 1801–1817"));
}

/// Wer dieselbe Person ist, klärt die Hausgeschichte. Antworten von früher bleiben in der Datei
/// und gehen weiter mit.
#[test]
fn fruehere_antworten_zu_personen_gehen_mit() {
    let mut p = oeffnen_nach(|daten| {
        let mut a = vater("1808-03-03", "114", "Michael", "Muster");
        a["id"] = json!("e-00000001");
        let mut b = vater("1812-01-01", "5", "Michael", "Muster");
        b["id"] = json!("e-00000002");
        schreiben(
            daten,
            "V/SAM_9001.json",
            &[a, b, vater("1813", "5", "Mich.", "Beispiel")],
        );
        let wer = |id: &str| {
            json!({"eintrag": {"rel": "V/SAM_9001.json", "id": id}, "platz": 0, "rolle": "Vater",
                "geschrieben": "Michael Muster"})
        };
        let ordner = daten.join("_aufbereitung");
        std::fs::create_dir_all(&ordner).unwrap();
        let regeln = json!({
            "gruppen": [{"zusammen": {"wer": [wer("e-00000001"), wer("e-00000002")]}}],
            "vorauswahl": {"abschrift": {"zutreffen": 2}}
        });
        std::fs::write(ordner.join("regeln.json"), regeln.to_string()).unwrap();
    });
    assert!(!p.da("Personen"));
    p.u(U::Oeffnen);
    assert!(p.da("Genannte Personen"));
    assert!(p.da("Wer dieselbe Person ist, klärst du nach dem Einlesen in der Hausgeschichte."));
    let ziel = p.dir.path().join("x.aufbereitung.json");
    p.u(U::ZielGewaehlt(Some(ziel.clone())));
    let v: Value = serde_json::from_slice(&std::fs::read(ziel).unwrap()).unwrap();
    let m = &v["inhalt"]["menschen"];
    assert_eq!(m[0]["bestaetigt"], true, "{v}");
    assert_eq!(m[0]["nennungen"].as_array().unwrap().len(), 2);

    // Eine neue Antwort schreibt die Regeln neu; das Alte bleibt stehen.
    let datei = p.daten.join("_aufbereitung/regeln.json");
    let regeln = || -> Value { serde_json::from_slice(&std::fs::read(&datei).unwrap()).unwrap() };
    let vorher = regeln();
    let mich = (KurzArt::Vorname, "Mich.".to_owned());
    p.n(N::Kurz(K::Festlegen(mich, "Michel".into())));
    let nachher = regeln();
    assert_ne!(vorher, nachher);
    for feld in ["gruppen", "vorauswahl"] {
        assert_eq!(vorher[feld], nachher[feld]);
    }
}

/// Die Projektdatei lässt sich im Fenster „Übergeben“ wechseln.
#[test]
fn projektdatei_steht_im_fenster() {
    let mut p = oeffnen();
    p.u(U::Oeffnen);
    assert!(p.da("Datei wählen …") && !p.da("Andere wählen …"));
    p.haus(true);
    assert!(p.da("Projektdatei") && p.da("Andere wählen …"));
}
