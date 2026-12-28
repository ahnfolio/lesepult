//! Eintragsarten je Projekt (`_eintraege/arten.json`). Alle Daten sind erfunden.

use lesepult_kern::eintragsarten::{
    Arten, Aufbereiten, Benutzt, Feld, Feldbedeutung, Rolle, Rollenbedeutung, Wo, Wohntregel,
    eigenen_wert_setzen, vorlagen, wert,
};
use lesepult_kern::ort::projekt_aus_ordner;
use lesepult_kern::seite::Seite;
use lesepult_kern::speichern::SpeicherFehler;
use serde_json::{Map, json};

const ZEIT: &str = "20261227-120000";

fn vorlage(name: &str) -> lesepult_kern::eintragsarten::Art {
    vorlagen().into_iter().find(|a| a.name == name).unwrap()
}

#[test]
fn ohne_datei_die_mitgelieferten() {
    let d = tempfile::tempdir().unwrap();
    let a = Arten::laden(d.path());
    assert!(!a.eigene() && a.fehler.is_none());
    let namen: Vec<&str> = a.sichtbare().map(|a| a.name.as_str()).collect();
    assert_eq!(
        namen,
        [
            "Taufe",
            "Tod",
            "Trauung",
            "Konfirmation",
            "Jahrtag",
            "Statistik",
            "Notiz",
            "Buchbeschreibung"
        ]
    );
    assert_eq!(
        a.art("Notiz").unwrap().aufbereiten,
        Aufbereiten::MitPersonUndHaus
    );
    // Übliche Rollen bleiben beim Wort, auch eine, die nirgends steht.
    for r in ["Vater", "Taufender", "Knecht"] {
        assert_eq!(a.uebliche_rolle("Taufe", r), r);
    }
}

#[test]
fn vorlagen_haben_eindeutige_schluessel() {
    let doppelt = |mut v: Vec<&str>| {
        let n = v.len();
        v.sort_unstable();
        v.dedup();
        v.len() != n
    };
    let alle = vorlagen();
    assert!(!doppelt(
        alle.iter().map(|a| a.schluessel.as_str()).collect()
    ));
    for a in &alle {
        assert!(!doppelt(
            a.felder.iter().map(|f| f.schluessel.as_str()).collect()
        ));
        for f in &a.felder {
            if let Wo::Liste(l) = &f.wo {
                assert!(a.listen.iter().any(|x| x.schluessel == *l), "{l}");
            }
        }
    }
}

#[test]
fn hin_und_zurueck_im_projekt() {
    let d = tempfile::tempdir().unwrap();
    let mut a = Arten::laden(d.path());
    let mut b = vorlage("Brandkataster");
    b.rest.insert("spaeter".into(), json!(1));
    b.rollen.push(Rolle {
        name: "Pächter".into(),
        ..Rolle::default()
    });
    a.arten = vec![b];
    let a = a.speichern(d.path(), ZEIT).unwrap();
    assert!(a.eigene());
    // Eine neue Rolle bekommt beim Speichern ihren Namen als Schlüssel.
    assert_eq!(a.arten[0].rollen[1].schluessel, "Pächter");
    assert_eq!(Arten::laden(d.path()), a);
    let p = projekt_aus_ordner(d.path(), None, d.path()).unwrap();
    assert_eq!(*p.arten, a);
    assert_eq!(
        p.arten.art("Brandkataster").unwrap().rest["spaeter"],
        json!(1)
    );

    // Umbenennen lässt den Schlüssel, ein vergebener Name bekommt eine Nummer.
    let mut c = a.clone();
    c.arten[0].name = "Feuerkataster".into();
    c.arten.push(lesepult_kern::eintragsarten::Art {
        name: "Brandkataster".into(),
        ..Default::default()
    });
    let c = c.speichern(d.path(), ZEIT).unwrap();
    assert_eq!(c.name("Brandkataster"), "Feuerkataster");
    assert_eq!(c.arten[1].schluessel, "Brandkataster 2");
}

#[test]
fn fremde_aenderung_und_kaputte_datei_werden_nie_ueberschrieben() {
    let d = tempfile::tempdir().unwrap();
    let a = Arten::laden(d.path()).speichern(d.path(), ZEIT).unwrap();
    let mut b = a.clone();
    b.arten.truncate(1);
    b.speichern(d.path(), ZEIT).unwrap();
    let f = a.speichern(d.path(), ZEIT);
    assert!(matches!(f, Err(SpeicherFehler::Konflikt { .. })), "{f:?}");

    let datei = d.path().join("_eintraege/arten.json");
    for inhalt in ["{", r#"{"schema": 2, "arten": []}"#] {
        std::fs::write(&datei, inhalt).unwrap();
        let a = Arten::laden(d.path());
        assert!(a.fehler.is_some() && a.arten.len() == 8);
        assert!(a.speichern(d.path(), ZEIT).is_err());
        assert_eq!(std::fs::read_to_string(&datei).unwrap(), inhalt);
    }
}

#[test]
fn bedeutung_statt_name() {
    let mut a = Arten::mitgeliefert();
    a.arten.push(vorlage("Brandkataster"));
    let b = a.arten.last_mut().unwrap();
    b.rollen.push(Rolle {
        schluessel: "Alter Müller".into(),
        name: "Alter Müller".into(),
        bedeutet: Some(Rollenbedeutung::Vater),
        ..Rolle::default()
    });
    b.felder.push(Feld {
        schluessel: "f-1".into(),
        bedeutet: Some(Feldbedeutung::Datum),
        wo: Wo::Person,
        ..Feld::default()
    });
    assert_eq!(a.uebliche_rolle("Brandkataster", "Alter Müller"), "Vater");
    assert_eq!(a.uebliche_rolle("Brandkataster", "Besitzer"), "Besitzer");
    assert_eq!(a.wohntregel("Brandkataster", "Besitzer"), Wohntregel::Offen);
    let mit = |art, wo, b| a.feld_mit(art, &wo, b);
    assert_eq!(
        mit("Brandkataster", Wo::Person, Feldbedeutung::Datum),
        Some("f-1")
    );
    assert_eq!(
        mit("Brandkataster", Wo::Person, Feldbedeutung::Zusatz),
        Some("stand")
    );
    assert_eq!(
        mit("Unbekannt", Wo::Eintrag, Feldbedeutung::Haus),
        Some("hausnummer")
    );
    assert_eq!(mit("Unbekannt", Wo::Eintrag, Feldbedeutung::Wert), None);
}

#[test]
fn werte_und_was_benutzt_ist() {
    let mut o = Map::new();
    eigenen_wert_setzen(&mut o, "f-1", "400 fl.");
    assert_eq!(wert(&o, "f-1"), Some(&json!("400 fl.")));
    eigenen_wert_setzen(&mut o, "f-1", "");
    assert!(o.is_empty());

    let s = json!({"zeilen": [], "eintraege": [{"art": "Brandkataster", "hausnummer": "12", "datum": null,
        "personen": [{"rolle": "Besitzer", "beruf": " "}],
        "listen": {"l-gebaeude": [{"werte": {"f-gebaeude": "Scheune", "f-anschlag": ""}}]}}]});
    let mut b = Benutzt::default();
    b.dazu(&Seite::aus_bytes(s.to_string().as_bytes()).unwrap());
    let art = || "Brandkataster".to_owned();
    assert_eq!(b.arten[&art()], 1);
    assert!(b.rollen.contains(&(art(), "Besitzer".into())));
    let felder: Vec<&str> = b.felder.iter().map(|f| f.1.as_str()).collect();
    assert_eq!(felder, ["f-gebaeude", "hausnummer", "l-gebaeude"]);
}
