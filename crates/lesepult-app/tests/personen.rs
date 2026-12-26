//! Bereich „Aufbereiten“, Ansicht „Personen“. Alle Daten erfunden, alles unter `tempfile`.

mod gemeinsam;
#[path = "../../lesepult-kern/tests/aufbereiten_hilfe/mod.rs"]
mod hilfe;

use std::path::{Path, PathBuf};

use gemeinsam::{ausfuehren, leere_app, senden, ui};
use hilfe::Hp;
use lesepult_app::app::{App, Message, Workspace};
use lesepult_app::aufbereiten::personen::{PersonenNachricht as P, Vergleich, Wer};
use lesepult_app::aufbereiten::regeln::{Merkmal, RegelNachricht as R, Seite};
use lesepult_app::aufbereiten::{Ansicht, AufbereitenNachricht as N, Taste, Umfang};
use lesepult_kern::aufbereiten::regelwerk::Bedingung;
use lesepult_kern::aufbereiten::vergleich::FallArt;
use serde_json::{Value, json};

const Z: &str = "Zählung 1796";

/// Taufe: Zeile, Datum, Haus, Vater (Vorname, Name, Beruf), Mutter, Kind.
fn taufe(n: i64, datum: &str, haus: &str, v: [&str; 3], mutter: &str, kind: &str) -> Value {
    json!({"art": "Taufe", "datum": datum, "hausnummer": haus, "zeilen": [n], "personen": [
        {"rolle": "Vater", "vorname": v[0], "name": v[1], "beruf": v[2]},
        {"rolle": "Mutter", "vorname": mutter},
        {"rolle": "Täufling", "vorname": kind}]})
}

fn schreiben(daten: &Path, rel: &str, eintraege: Vec<Value>) {
    let zeilen: Vec<Value> = eintraege
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let v = &e["personen"][0];
            let teil = |f: &str| v[f].as_str().unwrap().to_owned();
            let text = format!("{} {} {}", teil("vorname"), teil("name"), teil("beruf"));
            json!({"n": i + 1, "id": format!("z-{i}"), "text": text, "y": 0.1 + 0.05 * i as f64})
        })
        .collect();
    let p = daten.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(
        p,
        json!({"zeilen": zeilen, "eintraege": eintraege}).to_string(),
    )
    .unwrap();
}

fn projekt(wurzel: &Path) -> PathBuf {
    let daten = wurzel.join("Musterdorf");
    std::fs::create_dir_all(&daten).unwrap();
    std::fs::write(
        daten.join("projekt.json"),
        json!({"titel": "Musterdorf", "muster": "frei", "zusaetze": ["eintraege"]}).to_string(),
    )
    .unwrap();
    let guenter = |v: &'static str, n: &'static str| [v, n, "Müller"];
    schreiben(
        &daten,
        "V/SAM_9001.json",
        vec![taufe(
            1,
            "1808-03-03",
            "114",
            guenter("Mich.", "Güntter"),
            "Eva",
            "Kaspar",
        )],
    );
    schreiben(
        &daten,
        "V/SAM_9002.json",
        vec![
            taufe(
                1,
                "1806-02-01",
                "87",
                ["Johann", "Muster", "Müller"],
                "Barbara",
                "Anna",
            ),
            taufe(
                2,
                "1807-02-01",
                "23",
                ["Johann", "Muster", "Schmied"],
                "Margaretha",
                "Georg",
            ),
        ],
    );
    schreiben(
        &daten,
        "V/SAM_9004.json",
        vec![taufe(
            1,
            "1811-07-09",
            "114",
            guenter("Michael", "Günter"),
            "Eva",
            "Joseph",
        )],
    );
    schreiben(
        &daten,
        "VI/SAM_9005.json",
        vec![
            taufe(
                1,
                "1812-01-01",
                "5",
                ["Georg", "Ahorner", "Bauer"],
                "Anna",
                "Franz",
            ),
            taufe(
                2,
                "1813-01-01",
                "5",
                ["Georg", "Ahorner", "Bauer"],
                "Anna",
                "Paul",
            ),
        ],
    );
    daten
}

struct Probe {
    _dir: tempfile::TempDir,
    _app: tempfile::TempDir,
    _haus: Option<tempfile::TempDir>,
    app: App,
    daten: PathBuf,
}

fn oeffnen() -> Probe {
    let dir = tempfile::tempdir().unwrap();
    let daten = projekt(dir.path());
    oeffnen_in(dir, daten)
}

fn oeffnen_in(dir: tempfile::TempDir, daten: PathBuf) -> Probe {
    let (_app, mut app) = leere_app();
    app.projekt_laden_sofort(&daten, &dir.path().join("arbeit"));
    assert_eq!(app.tabs.len(), 2, "{:?}", app.meldung);
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Aufbereiten));
    let mut p = Probe {
        _dir: dir,
        _app,
        _haus: None,
        app,
        daten,
    };
    p.n(N::Ansicht(Ansicht::Personen));
    p
}

fn mit_hausgeschichte() -> Probe {
    hausgeschichte_waehlen(oeffnen())
}

fn hausgeschichte_waehlen(p: Probe) -> Probe {
    let hp = |vorname, name, beruf, genannt| Hp {
        vorname,
        name,
        beruf,
        genannt,
        ..Hp::default()
    };
    hauspersonen_waehlen(
        p,
        &[
            hp(
                "Michael",
                "Günter",
                Some("Müller"),
                &[
                    (Z, "114", "Brandkataster", (1801, 1817)),
                    (Z, "114", "Steuerliste", (1810, 1810)),
                ],
            ),
            Hp {
                vater: Some(1),
                ..hp("Kaspar", "Günter", None, &[])
            },
            hp(
                "Johann",
                "Muster",
                Some("Müller"),
                &[(Z, "87", "Brandkataster", (1801, 1817))],
            ),
            hp(
                "Johann",
                "Muster",
                Some("Schmied"),
                &[(Z, "23", "Steuerliste", (1810, 1810))],
            ),
        ],
    )
}

fn hauspersonen_waehlen(mut p: Probe, personen: &[Hp]) -> Probe {
    let (t, pfad) = hilfe::hausgeschichte(personen, &[]);
    p._haus = Some(t);
    let tab = p.app.projekt().unwrap().id;
    p.n(N::HausGewaehlt(tab, Some(pfad)));
    senden(&mut p.app, Message::MeldungSchliessen);
    p
}

impl Probe {
    fn n(&mut self, n: N) {
        senden(&mut self.app, Message::Aufbereiten(n));
    }

    fn p(&mut self, p: P) {
        self.n(N::Person(p));
    }

    fn karten(&self, art: FallArt) -> Vec<(String, String)> {
        self.app
            .projekt()
            .unwrap()
            .aufbereiten
            .karten(art)
            .iter()
            .map(|k| (k.titel.clone(), k.unter.clone()))
            .collect()
    }

    fn titel(&self, art: FallArt) -> Vec<String> {
        self.karten(art).into_iter().map(|k| k.0).collect()
    }

    /// Wählt den Fall mit diesem Titel.
    fn waehlen(&mut self, art: FallArt, titel: &str) {
        let k = self.app.projekt().unwrap().aufbereiten.karten(art);
        let k = k.iter().find(|k| k.titel == titel);
        let s = k.unwrap_or_else(|| panic!("„{titel}“ fehlt: {:?}", self.karten(art)));
        let s = s.schluessel.clone();
        self.p(P::Waehlen(s));
    }

    fn vergleich(&self) -> &Vergleich {
        let a = &self.app.projekt().unwrap().aufbereiten;
        a.vergleich().expect("Es ist etwas zu vergleichen")
    }

    fn haken(&self) -> Vec<bool> {
        self.vergleich().spalten.iter().map(|s| s.an).collect()
    }

    fn datei(&self, rel: &str) -> Value {
        serde_json::from_slice(&std::fs::read(self.daten.join(rel)).unwrap()).unwrap()
    }

    fn gruppen(&self) -> Vec<Value> {
        let r = self.daten.join("_aufbereitung/regeln.json");
        if !r.exists() {
            return Vec::new();
        }
        let v = self.datei("_aufbereitung/regeln.json");
        v["gruppen"].as_array().cloned().unwrap_or_default()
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
}

/// „9001 Mich. Güntter“ je Nennung einer Liste.
fn wer(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|g| {
            let rel = g["eintrag"]["rel"].as_str().unwrap();
            let id = g["eintrag"]["id"].as_str().unwrap();
            assert!(id.starts_with("e-"), "noch keine id: {g}");
            let n = rel.len() - 9;
            format!("{} {}", &rel[n..n + 4], g["geschrieben"].as_str().unwrap())
        })
        .collect()
}

#[test]
fn pille_zeigt_offene() {
    let mut p = oeffnen();
    assert_eq!(p.titel(FallArt::Vergleichen), ["Michael Güntter"]);
    assert_eq!(p.titel(FallArt::Verschieden), ["Johann Muster, 2 Personen"]);
    assert_eq!(p.titel(FallArt::Erledigt), ["Georg Ahorner"]);
    assert!(p.da("Personen") && p.da("1 offen"));
    assert!(p.da("Zu vergleichen") && p.da("Erledigt"));
    assert!(p.da("Gleicher Name, verschiedene Personen"));
    p.klick("Einträge");
    assert!(p.da("nur offene zeigen"), "Tabelle der Einträge");
    p.klick("Personen");
    assert!(p.da("Zu vergleichen"));
}

#[test]
fn karten_sagen_worum_es_geht() {
    let p = mit_hausgeschichte();
    assert_eq!(
        p.karten(FallArt::Vergleichen)[0].1,
        "Vater in 2 Taufen, 1 Person der Hausgeschichte"
    );
    assert_eq!(
        p.karten(FallArt::Verschieden)[0].1,
        "Müller in Haus 87, Schmied in Haus 23"
    );
    assert_eq!(
        p.karten(FallArt::Erledigt)[0].1,
        "Vater in 2 Taufen, 1812–1813"
    );
    let p = oeffnen();
    assert_eq!(
        p.karten(FallArt::Vergleichen)[0].1,
        "Vater in 2 Taufen, andere Schreibweise"
    );
}

#[test]
fn dieselbe_person_wird_gespeichert() {
    let mut p = oeffnen();
    assert_eq!(p.haken(), [true, true]);
    assert!(p.da("Ist der Vater beide Male dieselbe Person?"));
    assert!(p.da("Vater von Kaspar") && p.da("Vater von Joseph"));
    p.klick("Angehakte sind dieselbe Person");
    let g = p.gruppen();
    assert_eq!(g.len(), 1, "{g:?}");
    assert_eq!(
        wer(&g[0]["zusammen"]["wer"]),
        ["9001 Mich. Güntter", "9004 Michael Günter"]
    );
    assert!(p.titel(FallArt::Vergleichen).is_empty());
    assert_eq!(p.titel(FallArt::Erledigt).len(), 2);
}

#[test]
fn vergleich_nennt_was_passt() {
    let p = mit_hausgeschichte();
    let v = p.vergleich();
    let zeile = |was: &str| -> Vec<(String, bool, bool)> {
        let i = v.felder.iter().position(|f| *f == was).unwrap();
        v.spalten
            .iter()
            .map(|s| {
                let f = &s.felder[i];
                use lesepult_app::aufbereiten::personen::Zeichen::*;
                (f.wert.clone(), f.zeichen == Passt, f.zeichen == Warnung)
            })
            .collect()
    };
    let x = |w: &str, passt, warnt| (w.to_owned(), passt, warnt);
    assert_eq!(
        zeile("Name"),
        [
            x("Mich. Güntter", false, true),
            x("Michael Günter", true, false),
            x("Michael Günter", true, false)
        ]
    );
    assert_eq!(zeile("Haus"), vec![x("114", true, false); 3]);
    assert_eq!(zeile("Beruf"), vec![x("Müller", true, false); 3]);
    assert_eq!(
        zeile("Ehefrau"),
        [
            x("Eva", true, false),
            x("Eva", true, false),
            x("dort nicht erfasst", false, false)
        ]
    );
    assert_eq!(
        zeile("Genannt"),
        [
            x("1808", true, false),
            x("1811", true, false),
            x("1801–1817", true, false)
        ]
    );
    let familie = zeile("Familie");
    assert_eq!(familie[0], x("Kind Kaspar", true, false));
    assert_eq!(familie[2], x("Kind Kaspar", true, false));
    assert_eq!(v.spalten[2].titel, "Besitzer von Haus 114");
    assert_eq!(
        v.spalten[2].quellen,
        ["Brandkataster, 1801–1817", "Steuerliste, 1810"]
    );
}

#[test]
fn hausgeschichte_vorausgewaehlt_wenn_sie_passt() {
    let p = mit_hausgeschichte();
    assert_eq!(p.haken(), [true, true, true]);
    let s = &p.vergleich().spalten[2];
    assert!(matches!(s.wer, Wer::Haus(_)) && s.vorschlag.is_some());
    assert!(p.da("nach der Regel „Gleiches Haus“"));
    // Gespeichert ist damit noch nichts.
    assert!(p.gruppen().is_empty());
}

/// Ob Müller Michael Günter aus der Hausgeschichte vorab angehakt ist.
fn vorgeschlagen(personen: &[Hp]) -> Vec<bool> {
    let p = hauspersonen_waehlen(oeffnen(), personen);
    let v = p.vergleich();
    let haus = v.spalten.iter().filter(|s| matches!(s.wer, Wer::Haus(_)));
    haus.map(|s| s.an).collect()
}

#[test]
fn hausgeschichte_nicht_vorausgewaehlt_wenn_unklar() {
    let hp = |beruf, genannt| Hp {
        vorname: "Michael",
        name: "Günter",
        beruf,
        genannt,
        ..Hp::default()
    };
    let hier = &[(Z, "114", "Brandkataster", (1801, 1817))][..];
    let dort = &[(Z, "20", "Brandkataster", (1801, 1817))][..];
    let mueller = Some("Müller");
    assert_eq!(vorgeschlagen(&[hp(mueller, hier)]), [true]);
    // Nur das Haus: Es kann auch der Vater oder der Bruder sein.
    assert_eq!(vorgeschlagen(&[hp(None, hier)]), [false]);
    // Ein anderer Beruf widerspricht.
    assert!(!vorgeschlagen(&[hp(Some("Schmied"), hier)]).contains(&true));
    // Ein anderes Haus auch.
    assert!(!vorgeschlagen(&[hp(mueller, dort)]).contains(&true));
    // Zwei passen gleich gut.
    let zwei = vorgeschlagen(&[hp(mueller, hier), hp(mueller, hier)]);
    assert!(zwei.len() == 2 && !zwei.contains(&true), "{zwei:?}");
}

#[test]
fn abgewaehlter_vorschlag_bleibt_abgewaehlt() {
    let mut p = mit_hausgeschichte();
    p.p(P::Haken { nr: 2, an: false });
    p.p(P::Dieselbe);
    let g = p.gruppen();
    assert!(
        g.iter().any(|g| g.get("nicht_zugeordnet").is_some()),
        "{g:?}"
    );
    assert!(g.iter().all(|g| g.get("zugeordnet").is_none()), "{g:?}");
    // Auch in „Erledigt“ schlägt die App die Person nicht wieder vor.
    p.waehlen(FallArt::Erledigt, "Michael Güntter");
    assert_eq!(p.haken(), [true, true, false]);
}

#[test]
fn hausgeschichte_zuordnen() {
    let mut p = mit_hausgeschichte();
    p.p(P::Haken { nr: 2, an: true });
    p.p(P::Dieselbe);
    let g = p.gruppen();
    assert_eq!(g.len(), 2, "{g:?}");
    let z = &g[1]["zugeordnet"];
    assert_eq!(wer(&z["wer"]).len(), 2);
    assert_eq!(z["person"], json!({"id": 1, "name": "Michael Günter"}));
    let a = &p.app.projekt().unwrap().aufbereiten;
    let k = a.karten(FallArt::Erledigt);
    assert!(k.iter().any(|k| k.titel == "Michael Günter" && k.haus));
}

#[test]
fn nicht_angehakt_gilt_als_andere() {
    let mut p = mit_hausgeschichte();
    p.p(P::Haken { nr: 2, an: false });
    p.p(P::Dieselbe);
    let g = p.gruppen();
    assert_eq!(g.len(), 2, "{g:?}");
    assert_eq!(g[1]["nicht_zugeordnet"]["person"]["id"], 1);
    assert!(p.titel(FallArt::Vergleichen).is_empty());
}

#[test]
fn nur_eine_hausperson() {
    let mut p = mit_hausgeschichte();
    p.waehlen(FallArt::Verschieden, "Johann Muster, 2 Personen");
    // Beide zusammen vergleichen: Die Hausgeschichte kennt zwei, höchstens eine ist es.
    p.p(P::AndersVerteilen);
    let haus: Vec<usize> = (p.vergleich().spalten.iter().enumerate())
        .filter(|(_, s)| matches!(s.wer, Wer::Haus(_)))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(haus.len(), 2);
    p.p(P::Haken {
        nr: haus[0],
        an: true,
    });
    p.p(P::Haken {
        nr: haus[1],
        an: true,
    });
    assert!(!p.haken()[haus[0]] && p.haken()[haus[1]]);
}

#[test]
fn ohne_zwei_haken_kein_knopf() {
    let mut p = oeffnen();
    p.p(P::Haken { nr: 1, an: false });
    p.klick("Angehakte sind dieselbe Person");
    p.p(P::Dieselbe);
    assert!(p.gruppen().is_empty());
}

#[test]
fn alles_verschieden() {
    let mut p = mit_hausgeschichte();
    p.klick("Alles verschiedene Personen");
    let g = p.gruppen();
    assert_eq!(g.len(), 2, "{g:?}");
    let l = g[0]["getrennt"].as_array().unwrap();
    assert_eq!(l.len(), 2);
    assert_eq!(wer(&l[0]), ["9001 Mich. Güntter"]);
    assert_eq!(wer(&g[1]["nicht_zugeordnet"]["wer"]).len(), 2);
    assert!(p.titel(FallArt::Vergleichen).is_empty());
}

#[test]
fn weiss_nicht_geht_nur_weiter() {
    let mut p = oeffnen();
    p.klick("Weiß nicht");
    assert!(p.gruppen().is_empty());
    assert_eq!(p.titel(FallArt::Vergleichen).len(), 1);
}

#[test]
fn rueckgaengig() {
    let mut p = mit_hausgeschichte();
    p.p(P::Haken { nr: 2, an: true });
    p.p(P::Dieselbe);
    assert_eq!(p.gruppen().len(), 2);
    senden(&mut p.app, Message::Rueckgaengig);
    assert!(p.gruppen().is_empty());
    assert_eq!(p.titel(FallArt::Vergleichen).len(), 1);
    senden(&mut p.app, Message::Wiederholen);
    assert_eq!(p.gruppen().len(), 2);
}

#[test]
fn gemeinsamer_name() {
    let mut p = oeffnen();
    assert!(p.da("Gemeinsamer Name zum Suchen"));
    p.p(P::Name("Michael".into(), "Günter".into()));
    p.p(P::Dieselbe);
    let z = p.gruppen()[0]["zusammen"].clone();
    assert_eq!(
        (&z["vorname"], &z["name"]),
        (&json!("Michael"), &json!("Günter"))
    );
    assert!(
        p.titel(FallArt::Erledigt)
            .contains(&"Michael Günter".into())
    );
    // Ein eigener Name.
    p.waehlen(FallArt::Erledigt, "Michael Günter");
    p.p(P::NameAnders);
    p.p(P::NameEingabe("Michael".into(), "Günther".into()));
    p.p(P::Dieselbe);
    let g = p.gruppen();
    assert_eq!(g.len(), 1, "ersetzt die alte Antwort: {g:?}");
    assert_eq!(g[0]["zusammen"]["name"], "Günther");
}

#[test]
fn gleicher_name_bestaetigen() {
    let mut p = mit_hausgeschichte();
    p.waehlen(FallArt::Verschieden, "Johann Muster, 2 Personen");
    assert!(p.da("Gleicher Name, zwei verschiedene Personen"));
    assert_eq!(
        p.vergleich().hinweis,
        [
            "anderer Beruf, anderes Haus, andere Ehefrau.",
            "Auch die Hausgeschichte kennt zwei."
        ]
    );
    p.klick("Stimmt, zwei Personen");
    let g = p.gruppen();
    assert_eq!(g.len(), 1, "Über die Hausgeschichte sagt das nichts: {g:?}");
    assert_eq!(g[0]["getrennt"].as_array().unwrap().len(), 2);
    assert!(p.titel(FallArt::Verschieden).is_empty());
}

#[test]
fn doch_dieselbe() {
    let mut p = oeffnen();
    p.waehlen(FallArt::Verschieden, "Johann Muster, 2 Personen");
    p.klick("Doch dieselbe Person");
    let g = p.gruppen();
    assert_eq!(wer(&g[0]["zusammen"]["wer"]).len(), 2);
    assert!(
        g[0]["zusammen"].get("name").is_none(),
        "Beide heißen gleich"
    );
}

#[test]
fn ist_das_dieser_mann() {
    let mut p = mit_hausgeschichte();
    p.waehlen(FallArt::Verschieden, "Johann Muster, 2 Personen");
    assert!(p.da("Ist das dieser Mann?"));
    p.p(P::Haus {
        nr: 0,
        id: 3,
        ja: true,
    });
    let g = p.gruppen();
    assert_eq!(g[0]["zugeordnet"]["person"]["id"], 3);
    assert_eq!(wer(&g[0]["zugeordnet"]["wer"]), ["9002 Johann Muster"]);
    p.waehlen(FallArt::Verschieden, "Johann Muster, 2 Personen");
    p.p(P::Haus {
        nr: 1,
        id: 4,
        ja: false,
    });
    assert_eq!(p.gruppen()[1]["nicht_zugeordnet"]["person"]["id"], 4);
}

#[test]
fn erledigtes_trennen() {
    let mut p = oeffnen();
    p.waehlen(FallArt::Erledigt, "Georg Ahorner");
    assert_eq!(p.haken(), [true, true]);
    p.p(P::AlleVerschieden);
    assert_eq!(p.gruppen()[0]["getrennt"].as_array().unwrap().len(), 2);
    assert_eq!(p.titel(FallArt::Erledigt), ["Georg Ahorner, 2 Personen"]);
    // Und wieder zusammen: Die frühere Antwort ist weg.
    p.waehlen(FallArt::Erledigt, "Georg Ahorner, 2 Personen");
    p.p(P::DochDieselbe);
    let g = p.gruppen();
    assert_eq!(g.len(), 1, "{g:?}");
    assert!(g[0].get("zusammen").is_some());
}

#[test]
fn einen_aus_drei_loesen() {
    let dir = tempfile::tempdir().unwrap();
    let daten = projekt(dir.path());
    let e = |n, jahr, kind| taufe(n, jahr, "5", ["Georg", "Ahorner", "Bauer"], "Anna", kind);
    schreiben(
        &daten,
        "VI/SAM_9005.json",
        vec![
            e(1, "1812", "Franz"),
            e(2, "1813", "Paul"),
            e(3, "1814", "Eva"),
        ],
    );
    let mut p = oeffnen_in(dir, daten);
    p.waehlen(FallArt::Erledigt, "Georg Ahorner");
    p.p(P::Haken { nr: 1, an: false });
    p.p(P::Dieselbe);
    let g = p.gruppen();
    assert_eq!(g.len(), 2, "{g:?}");
    assert_eq!(wer(&g[0]["zusammen"]["wer"]).len(), 2);
    let l = g[1]["getrennt"].as_array().unwrap();
    assert_eq!((wer(&l[0]).len(), wer(&l[1]).len()), (2, 1));
}

#[test]
fn selbst_zusammenfuehren() {
    let mut p = oeffnen();
    p.klick("Selbst zusammenführen");
    p.p(P::Suchen("muster".into()));
    let a = &p.app.projekt().unwrap().aufbereiten;
    let treffer: Vec<_> = a.treffer().iter().map(|t| t.wer.clone()).collect();
    assert_eq!(treffer.len(), 2);
    p.p(P::SelbstHaken {
        wer: treffer[0].clone(),
        an: true,
    });
    // Die Suche nach dem Zweiten behält den Ersten.
    p.p(P::Suchen("ahorner".into()));
    let a = &p.app.projekt().unwrap().aufbereiten;
    let zweiter = a.treffer().iter().find(|t| !t.an).unwrap().wer.clone();
    p.p(P::SelbstHaken {
        wer: zweiter,
        an: true,
    });
    p.klick("Vergleichen");
    assert_eq!(p.haken(), [true, true]);
    p.p(P::Dieselbe);
    assert_eq!(wer(&p.gruppen()[0]["zusammen"]["wer"]).len(), 3);
}

#[test]
fn anderer_rechner_bleibt() {
    let mut p = oeffnen();
    // Erst ids holen, damit der andere dieselben Einträge meint.
    p.p(P::AlleVerschieden);
    senden(&mut p.app, Message::Rueckgaengig);
    let id = |s: &str| p.datei(s)["eintraege"][0]["id"].clone();
    let n = |rel: &str, name: &str| {
        json!({"eintrag": {"rel": rel, "id": id(rel)}, "platz": 0, "rolle": "Vater",
            "geschrieben": name})
    };
    let fremd = json!({"getrennt": [
        [n("V/SAM_9001.json", "Mich. Güntter")], [n("V/SAM_9004.json", "Michael Günter")]]});
    let pfad = p.daten.join("_aufbereitung/regeln.json");
    let mut r = p.datei("_aufbereitung/regeln.json");
    r["gruppen"] = json!([fremd]);
    std::fs::write(&pfad, r.to_string()).unwrap();
    p.waehlen(FallArt::Vergleichen, "Michael Güntter");
    p.p(P::Dieselbe);
    assert_eq!(p.gruppen(), [fremd]);
    let m = p.app.meldung.as_ref().unwrap().text.clone();
    assert!(m.contains("anderen Rechner"), "{m}");
}

#[test]
fn schnell_hintereinander() {
    let mut p = oeffnen();
    let erste = p.app.update(Message::Aufbereiten(N::Person(P::Dieselbe)));
    p.waehlen(FallArt::Verschieden, "Johann Muster, 2 Personen");
    let zweite = p
        .app
        .update(Message::Aufbereiten(N::Person(P::AlleVerschieden)));
    ausfuehren(&mut p.app, zweite);
    ausfuehren(&mut p.app, erste);
    let g = p.gruppen();
    assert_eq!(g.len(), 2, "{g:?}");
    wer(&g[0]["zusammen"]["wer"]);
    wer(&g[1]["getrennt"][1]);
    assert!(
        !p.daten.join("_aufbereitung/seiten").exists(),
        "Nur ids geholt"
    );
}

#[test]
fn eintrag_weg_antwort_verworfen() {
    let mut p = oeffnen();
    schreiben(&p.daten.clone(), "V/SAM_9004.json", vec![]);
    p.p(P::Dieselbe);
    assert!(p.gruppen().is_empty());
    let m = p.app.meldung.as_ref().unwrap().text.clone();
    assert!(m.contains("inzwischen geändert"), "{m}");
    assert!(
        p.app
            .projekt()
            .unwrap()
            .aufbereiten
            .rueckgaengig_text()
            .is_none()
    );
}

#[test]
fn seite_unveraendert_bis_auf_id() {
    let mut p = oeffnen();
    let vorher = p.datei("V/SAM_9001.json");
    p.p(P::Dieselbe);
    let mut nachher = p.datei("V/SAM_9001.json");
    let e = nachher["eintraege"][0].as_object_mut().unwrap();
    assert!(e.remove("id").is_some());
    assert_eq!(vorher, nachher);
}

#[test]
fn ohne_hausgeschichte_nutzbar() {
    let p = oeffnen();
    assert!(p.da("Datei wählen …"));
    assert!(
        p.vergleich()
            .spalten
            .iter()
            .all(|s| matches!(s.wer, Wer::Nennungen(_)))
    );
    assert!(!p.da("Hausgeschichte gelesen: heute"));
}

#[test]
fn datei_steht_oben_und_wann_gelesen() {
    let jetzt = std::time::Instant::now();
    let dir = tempfile::tempdir().unwrap();
    let daten = projekt(dir.path());
    let mut p = oeffnen_in(dir, daten);
    p.app.uhr.stellen(jetzt, "2026-12-04T14:05:00");
    let (_t, pfad) = hilfe::hausgeschichte(&[], &[]);
    let tab = p.app.projekt().unwrap().id;
    p.n(N::HausGewaehlt(tab, Some(pfad)));
    assert!(p.da("Hausgeschichte gelesen: heute, 14:05"));
    p.app.uhr.stellen(jetzt, "2026-12-05T09:00:00");
    p.n(N::Ansicht(Ansicht::Personen));
    assert!(p.da("Hausgeschichte gelesen: 4. Dezember 2026, 14:05"));
    p.n(N::HausEntfernen);
    assert!(p.da("Datei wählen …"));
}

#[test]
fn umfang_gilt() {
    let mut p = oeffnen();
    p.n(N::Umfang(Umfang::Ordner("VI".into())));
    assert!(p.titel(FallArt::Vergleichen).is_empty());
    assert_eq!(p.titel(FallArt::Erledigt), ["Georg Ahorner"]);
    p.n(N::Umfang(Umfang::Seite("V/SAM_9004.json".into())));
    assert_eq!(p.titel(FallArt::Vergleichen), ["Michael Güntter"]);
    assert!(p.titel(FallArt::Erledigt).is_empty());
}

#[test]
fn tasten_wechseln_den_fall_und_antworten_nicht() {
    let mut p = oeffnen();
    let vorher = p.vergleich().clone();
    p.n(N::Taste(Taste::Ja));
    p.n(N::Taste(Taste::Nein));
    assert!(p.gruppen().is_empty());
    p.n(N::Taste(Taste::Runter));
    assert_ne!(*p.vergleich(), vorher);
    p.n(N::Taste(Taste::Hoch));
    assert_eq!(*p.vergleich(), vorher);
}

#[test]
fn wer_im_haus_genannt_ist() {
    let dir = tempfile::tempdir().unwrap();
    let daten = projekt(dir.path());
    // Eine Taufe derselben Familie ohne Hausnummer: In „Einträge“ fragt die App nach dem Haus.
    let v = ["Michael", "Güntter", "Müller"];
    let e = taufe(1, "1811-07-09", "", v, "Eva", "Joseph");
    schreiben(&daten, "V/SAM_9004.json", vec![e]);
    let mut p = hausgeschichte_waehlen(oeffnen_in(dir, daten));
    p.n(N::Ansicht(Ansicht::Eintraege));
    p.n(N::Umfang(Umfang::Seite("V/SAM_9004.json".into())));
    assert!(
        p.da("Haus 114 in der Hausgeschichte"),
        "{:?}",
        p.app.meldung
    );
    assert!(p.da("Michael Günter, Müller, 1801–1817"));
}

#[test]
fn kurzschrift_nie_sichtbar() {
    let dir = tempfile::tempdir().unwrap();
    let daten = projekt(dir.path());
    let erste = taufe(
        1,
        "1811-07-09",
        "114",
        ["Michael", "Günter", "Müller"],
        "Eva",
        "Joseph",
    );
    let zweite = taufe(
        2,
        "1812",
        "114",
        ["Michael", "Günter", "Zwilling"],
        "Eva",
        "Zwilling",
    );
    schreiben(&daten, "V/SAM_9004.json", vec![erste, zweite]);
    let datei = daten.join("V/SAM_9004.json");
    let mut s: Value = serde_json::from_slice(&std::fs::read(&datei).unwrap()).unwrap();
    s["zeilen"][1]["text"] = json!("Michael Günter ⟨Zwilling⟩ 114");
    std::fs::write(&datei, s.to_string()).unwrap();
    let mut p = oeffnen_in(dir, daten);
    let mut gesehen = 0;
    for art in [FallArt::Vergleichen, FallArt::Erledigt] {
        for (titel, unter) in p.karten(art) {
            p.waehlen(art, &titel);
            let v = p.vergleich();
            gesehen += usize::from(format!("{v:?}").contains("SAM_9004.json\", id: \"#2\""));
            let alles = format!("{titel} {unter} {v:?}");
            assert!(!alles.contains("Zwilling"), "{alles}");
        }
    }
    assert!(gesehen > 0, "Der Eintrag kommt vor");
}

#[test]
fn viele_karten_zeichnen_nur_das_fenster() {
    let dir = tempfile::tempdir().unwrap();
    let daten = projekt(dir.path());
    let e = |n: usize, jahr: &str| {
        // Je Familie ein eigener Name aus Buchstaben.
        let name = format!("Muster{}", char::from(b'a' + (n / 26) as u8))
            + &char::from(b'a' + (n % 26) as u8).to_string();
        let haus = (n + 1).to_string();
        taufe(
            1,
            jahr,
            &haus,
            ["Georg", &name, "Bauer"],
            &format!("Eva{name}"),
            "Franz",
        )
    };
    let alle = (0..300)
        .flat_map(|n| [e(n, "1812"), e(n, "1813")])
        .collect();
    schreiben(&daten, "VI/SAM_9005.json", alle);
    let mut p = oeffnen_in(dir, daten);
    assert_eq!(p.titel(FallArt::Erledigt).len(), 300);
    let gezeichnet = |p: &Probe| -> Vec<String> {
        let a = &p.app.projekt().unwrap().aufbereiten;
        let k = a.karten_im_fenster().into_iter();
        k.map(|k| k.titel.clone()).collect()
    };
    let hat = |p: &Probe, t: &str| gezeichnet(p).iter().any(|x| x == t);
    assert!(gezeichnet(&p).len() < 30);
    assert!(hat(&p, "Georg Musteraa") && !hat(&p, "Georg Musterln"));
    // Weiter unten als das Ende: das Ende.
    p.p(P::ListeGescrollt {
        ab: 1e6,
        hoehe: 800.0,
    });
    assert!(gezeichnet(&p).len() < 30);
    assert!(hat(&p, "Georg Musterln") && !hat(&p, "Georg Musteraa"));
}

#[test]
fn vorauswahl_folgt_den_regeln_des_projekts() {
    let mit_regel = |vorauswahl: Value| {
        let dir = tempfile::tempdir().unwrap();
        let daten = projekt(dir.path());
        let ordner = daten.join("_aufbereitung");
        std::fs::create_dir_all(&ordner).unwrap();
        let r = json!({ "vorauswahl": vorauswahl });
        std::fs::write(ordner.join("regeln.json"), r.to_string()).unwrap();
        hausgeschichte_waehlen(oeffnen_in(dir, daten)).haken()
    };
    assert_eq!(mit_regel(json!({})), [true, true, true]);
    let haus = |r: Value| mit_regel(json!({ "hausgeschichte": r }));
    let an = [true, true, true];
    let aus = [true, true, false];
    assert_eq!(haus(json!({"regeln": []})), aus);
    assert_eq!(haus(json!({"regeln": [{"an": false}]})), aus);
    // Haus, Beruf und Kind passen, den Ehepartner kennt die Hausgeschichte nicht.
    assert_eq!(haus(json!({"regeln": [{"mindestens": 3}]})), an);
    assert_eq!(haus(json!({"regeln": [{"mindestens": 4}]})), aus);
    // Es genügt eine Regel, wenn nichts anderes festgelegt ist.
    let zwei = json!([{"mindestens": 4}, {"mindestens": 1}]);
    assert_eq!(haus(json!({"regeln": zwei})), an);
    assert_eq!(haus(json!({"zutreffen": 2, "regeln": zwei})), aus);
    // Mehr verlangt, als eingeschaltet sind: alle.
    assert_eq!(haus(json!({"zutreffen": 5, "regeln": [{}]})), an);
    let r = json!({"abschrift": {"regeln": [{"jahre": 2}]}});
    assert_eq!(mit_regel(r), [true, false, true]);
}

/// Müller Michael Günter, in der Hausgeschichte in Haus 20.
fn in_haus_20(beruf: &'static str, kind: bool) -> Probe {
    let mut hp = vec![Hp {
        vorname: "Michael",
        name: "Günter",
        beruf: Some(beruf),
        genannt: &[(Z, "20", "Brandkataster", (1801, 1817))],
        ..Hp::default()
    }];
    if kind {
        hp.push(Hp {
            vorname: "Kaspar",
            name: "Günter",
            vater: Some(1),
            ..Hp::default()
        });
    }
    hauspersonen_waehlen(oeffnen(), &hp)
}

#[test]
fn umgezogen_wird_vorgeschlagen() {
    let p = in_haus_20("Müller", true);
    assert_eq!(p.haken(), [true, true, true]);
    let v = p.vergleich();
    assert_eq!(v.spalten[2].vorschlag.as_deref(), Some("Umgezogen"));
    assert!(p.da("nach der Regel „Umgezogen“"));
    let haus = &v.spalten[2].felder[1];
    assert_eq!(
        (haus.wert.as_str(), haus.dazu.as_str()),
        ("20", "umgezogen?")
    );
    // Nur der Beruf ist zu wenig.
    let p = in_haus_20("Müller", false);
    assert!(!p.haken()[2..].contains(&true));
    // Umgezogen und Beruf gewechselt: zu sehen, aber nicht angehakt.
    let p = in_haus_20("Schmied", true);
    assert_eq!(p.haken(), [true, true, false]);
}

fn regeln_datei(p: &Probe) -> Value {
    let datei = p.daten.join("_aufbereitung/regeln.json");
    serde_json::from_slice(&std::fs::read(datei).unwrap()).unwrap()
}

#[test]
fn regel_aendern_waehlt_neu_aus() {
    let mut p = in_haus_20("Müller", false);
    assert_eq!(p.haken(), [true, true, false]);
    p.p(P::Regeln(R::Oeffnen));
    assert!(p.da("Regeln für die Vorauswahl") && p.da("Gleiches Haus"));
    p.p(P::Regeln(R::Waehlen(Seite::Hausgeschichte, 1)));
    p.p(P::Regeln(R::Mindestens(1)));
    assert!(p.da("Trifft bei 1 von 1 offenen Vergleichen zu."));
    // Bis zum Speichern ändert sich nichts.
    assert_eq!(p.haken(), [true, true, false]);
    p.klick("Speichern");
    assert_eq!(p.haken(), [true, true, true]);
    let r = regeln_datei(&p);
    assert_eq!(
        r["vorauswahl"]["hausgeschichte"]["regeln"][1]["mindestens"],
        1
    );
    senden(&mut p.app, Message::Rueckgaengig);
    assert_eq!(p.haken(), [true, true, false]);
}

#[test]
fn von_hand_angehaktes_bleibt_bei_neuen_regeln() {
    let mut p = in_haus_20("Müller", false);
    p.p(P::Haken { nr: 2, an: true });
    p.p(P::Haken { nr: 1, an: false });
    p.p(P::Regeln(R::Oeffnen));
    p.p(P::Regeln(R::An(Seite::Hausgeschichte, 1, false)));
    p.p(P::Regeln(R::Speichern));
    assert_eq!(p.haken(), [true, false, true]);
}

#[test]
fn beantwortetes_bleibt_bei_neuen_regeln() {
    let mut p = mit_hausgeschichte();
    p.p(P::Dieselbe);
    let vorher = p.gruppen();
    assert_eq!(vorher.len(), 2);
    p.p(P::Regeln(R::Oeffnen));
    p.p(P::Regeln(R::An(Seite::Hausgeschichte, 0, false)));
    p.p(P::Regeln(R::An(Seite::Hausgeschichte, 1, false)));
    p.p(P::Regeln(R::Speichern));
    assert_eq!(p.gruppen(), vorher);
    p.waehlen(FallArt::Erledigt, "Michael Günter");
    assert_eq!(p.haken(), [true, true, true]);
}

#[test]
fn eigene_regel() {
    let mut p = in_haus_20("Schmied", true);
    assert_eq!(p.haken(), [true, true, false]);
    p.p(P::Regeln(R::Oeffnen));
    p.p(P::Regeln(R::Neu(Seite::Hausgeschichte)));
    p.p(P::Regeln(R::Name("Nur das Kind".into())));
    for m in [Merkmal::Haus, Merkmal::Beruf] {
        p.p(P::Regeln(R::Bedingung(m, Bedingung::Egal)));
    }
    p.p(P::Regeln(R::Bedingung(Merkmal::Kind, Bedingung::Passt)));
    p.p(P::Regeln(R::Jahre("30 Jahre".into())));
    p.p(P::Regeln(R::Speichern));
    assert_eq!(p.haken(), [true, true, true]);
    assert!(p.da("nach der Regel „Nur das Kind“"));
    let r = &regeln_datei(&p)["vorauswahl"]["hausgeschichte"]["regeln"][2];
    assert_eq!((&r["kind"], &r["jahre"]), (&json!("passt"), &json!(30)));
    // Löschen und zurücksetzen.
    p.p(P::Regeln(R::Oeffnen));
    p.p(P::Regeln(R::Waehlen(Seite::Hausgeschichte, 2)));
    p.p(P::Regeln(R::Loeschen));
    assert!(!p.da("Nur das Kind"));
    p.p(P::Regeln(R::Vorgabe));
    p.p(P::Regeln(R::Speichern));
    assert_eq!(p.haken(), [true, true, false]);
}

#[test]
fn regeln_abbrechen_aendert_nichts() {
    let mut p = mit_hausgeschichte();
    p.p(P::Regeln(R::Oeffnen));
    p.p(P::Regeln(R::Loeschen));
    p.klick("Abbrechen");
    assert!(!p.da("Regeln für die Vorauswahl"));
    assert_eq!(p.haken(), [true, true, true]);
    assert!(!p.daten.join("_aufbereitung/regeln.json").exists());
    p.p(P::Regeln(R::Oeffnen));
    assert!(p.da("Gleiches Haus"), "wieder der gespeicherte Stand");
}

#[test]
fn kennung_der_hausgeschichte_wird_gemerkt() {
    let mut p = mit_hausgeschichte();
    let pfad = p
        ._haus
        .as_ref()
        .unwrap()
        .path()
        .join("Probe.hausgeschichte");
    let c = hilfe::auf_schema_6(&pfad);
    let tab = p.app.projekt().unwrap().id;
    let neu_lesen = |p: &mut Probe| p.n(N::HausGewaehlt(tab, Some(pfad.clone())));
    neu_lesen(&mut p);
    p.p(P::Dieselbe);
    let person = |p: &Probe, art: &str| -> Vec<Value> {
        let g = p.gruppen();
        g.iter()
            .filter_map(|g| g.get(art))
            .map(|g| g["person"].clone())
            .collect()
    };
    let soll = json!({"id": 1, "name": "Michael Günter", "kennung": "k1", "projekt": "projekt"});
    assert_eq!(person(&p, "zugeordnet"), [soll]);
    // Dort bekommt die Person eine andere Nummer: Die Antwort bleibt …
    c.execute_batch("UPDATE persons SET id = 50 WHERE id = 1; UPDATE persons SET vater_id = 50 WHERE vater_id = 1; UPDATE events SET person_id = 50 WHERE person_id = 1").unwrap();
    neu_lesen(&mut p);
    p.waehlen(FallArt::Erledigt, "Michael Günter");
    assert_eq!(p.haken(), [true, true, true]);
    // … und lässt sich noch zurücknehmen.
    p.p(P::AlleVerschieden);
    assert!(person(&p, "zugeordnet").is_empty(), "{:?}", p.gruppen());
    assert_eq!(person(&p, "nicht_zugeordnet")[0]["id"], 50);
}
