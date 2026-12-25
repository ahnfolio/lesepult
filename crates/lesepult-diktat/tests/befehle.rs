//! Testfälle aus dem Bauplan „Projekte und Diktat“, Task 6, und Ergänzungen.

use std::collections::HashSet;

use lesepult_diktat::befehle::{Aktion, Befehle, Zustand, auswerten, klein_woerter};

use Aktion::{Rueckgaengig, Tab, Unsicher, ZeileWeiter};

fn t(text: &str) -> Aktion {
    Aktion::Text {
        text: text.into(),
        anhaengen: false,
    }
}

fn an(text: &str) -> Aktion {
    Aktion::Text {
        text: text.into(),
        anhaengen: true,
    }
}

fn weiter(text: &str, z: &mut Zustand) -> Vec<Aktion> {
    auswerten(text, z, &Befehle::default(), &HashSet::new())
}

fn aus(text: &str) -> Vec<Aktion> {
    weiter(text, &mut Zustand::default())
}

fn mit_klein(text: &str, z: &mut Zustand) -> Vec<Aktion> {
    auswerten(text, z, &Befehle::default(), &klein_woerter())
}

#[test]
fn satzzeichen_der_erkennung_fallen_weg() {
    assert_eq!(
        aus("Heute war schönes Wetter."),
        [t("Heute war schönes Wetter")]
    );
    assert_eq!(aus("Ja, „gut“ – so!"), [t("Ja gut so")]);
    assert_eq!(aus(" … "), []);
    assert_eq!(aus(""), []);
    // im Wort bleiben sie
    assert_eq!(aus("Müller-Huber, 1.500 fl."), [t("Müller-Huber 1.500 fl")]);
}

#[test]
fn ordnungszahl_behaelt_punkt() {
    assert_eq!(
        aus("Montag, den 3. März 1846."),
        [t("Montag den 3. März 1846")]
    );
    assert_eq!(aus("Haus 12."), [t("Haus 12")]);
    assert_eq!(aus("am 3. Punkt"), [t("am 3"), an(".")]);
}

#[test]
fn neue_zeile() {
    assert_eq!(
        aus("Kaspar Müller neue Zeile geboren den"),
        [t("Kaspar Müller"), ZeileWeiter, t("geboren den")]
    );
    for s in [
        "Neue Zeile.",
        "NEUE ZEILE!",
        "Nächste Zeile",
        "Neuezeile",
        "Neuzeile.",
    ] {
        assert_eq!(aus(s), [ZeileWeiter], "{s}");
    }
    // nur ganze Wörter
    assert_eq!(aus("neue Zeilen"), [t("neue Zeilen")]);
}

#[test]
fn angesagte_satzzeichen() {
    assert_eq!(
        aus("Montag Komma den dritten Punkt"),
        [t("Montag"), an(","), t("den dritten"), an(".")]
    );
    // die Erkennung setzt zusätzlich selbst eines
    assert_eq!(aus("Montag, Komma, den"), [t("Montag"), an(","), t("den")]);
    assert_eq!(
        aus("Müller Klammer auf Häcker Klammer zu ledig"),
        [t("Müller"), t("("), an("Häcker"), an(")"), t("ledig")]
    );
    assert_eq!(
        aus("Müller Bindestrich Huber"),
        [t("Müller"), an("-"), an("Huber")]
    );
    assert_eq!(
        aus("sagte Anführungszeichen ja Anführungszeichen und"),
        [t("sagte"), t("„"), an("ja"), an("“"), t("und")]
    );
    assert_eq!(aus("so Doppelpunkt"), [t("so"), an(":")]);
}

#[test]
fn abstand_gilt_ueber_das_stueck_hinaus() {
    let mut z = Zustand::default();
    assert_eq!(weiter("Klammer auf", &mut z), [t("(")]);
    assert_eq!(weiter("ledig", &mut z), [an("ledig")]);
    // Trennstrich am Zeilenende: die nächste Zeile beginnt neu
    assert_eq!(
        weiter("Kauf Bindestrich neue Zeile", &mut z),
        [t("Kauf"), an("-"), ZeileWeiter]
    );
    assert_eq!(weiter("mann", &mut z), [t("mann")]);
}

#[test]
fn buchstabieren() {
    for (sagen, wort) in [
        ("buchstabieren H Ö S S L fertig", "Hössl"),
        ("buchstabieren ha ö es es el fertig", "Hössl"),
        ("Buchstabieren: H-Ö-S-S-L, fertig.", "Hössl"),
        ("buchstabieren HÖSSL fertig", "Hössl"),
        ("buchstabieren klein a be fertig", "ab"),
        ("buchstabieren eszett fertig", "ß"),
        ("buchstabieren H Ö ß L fertig", "Hößl"),
        ("buchstabieren ypsilon vau ix fertig", "Yvx"),
    ] {
        assert_eq!(aus(sagen), [t(wort)], "{sagen}");
    }
    assert_eq!(aus("buchstabieren fertig"), []);
    assert_eq!(
        aus("Kaspar buchstabieren H U fertig Bauer"),
        [t("Kaspar"), t("Hu"), t("Bauer")]
    );
}

#[test]
fn buchstabieren_ueber_zwei_stuecke() {
    let mut z = Zustand::default();
    assert_eq!(weiter("buchstabieren ha ö", &mut z), []);
    assert!(z.buchstabiert());
    assert_eq!(weiter("Es es el fertig", &mut z), [t("Hössl")]);
    assert!(!z.buchstabiert());
}

#[test]
fn buchstabieren_ohne_fertig_verliert_nichts() {
    assert_eq!(
        aus("buchstabieren H U neue Zeile da"),
        [t("Hu"), ZeileWeiter, t("da")]
    );
    let mut z = Zustand::default();
    weiter("buchstabieren H U", &mut z);
    assert_eq!(z.abschliessen(), [t("Hu")]);
    assert_eq!(z.abschliessen(), []);
    // „rückgängig“ verwirft nur das angefangene Wort
    weiter("buchstabieren H U", &mut z);
    assert_eq!(weiter("rückgängig", &mut z), []);
    assert!(!z.buchstabiert());
}

#[test]
fn fertig_ist_sonst_ein_wort() {
    assert_eq!(aus("Er war fertig."), [t("Er war fertig")]);
}

#[test]
fn woertlich() {
    assert_eq!(aus("wörtlich neue Zeile"), [t("neue Zeile")]);
    assert_eq!(
        aus("auf den wörtlich Punkt genau"),
        [t("auf den Punkt genau")]
    );
    assert_eq!(aus("er sagte wörtlich nein"), [t("er sagte wörtlich nein")]);
    assert_eq!(aus("wörtlich wörtlich"), [t("wörtlich")]);
    assert_eq!(aus("wörtlich"), [t("wörtlich")]);
}

#[test]
fn einrueckung_unsicher_rueckgaengig() {
    assert_eq!(aus("Einrückung Am Sonntag"), [Tab, t("Am Sonntag")]);
    assert_eq!(aus("unsicher"), [Unsicher]);
    assert_eq!(aus("rückgängig"), [Rueckgaengig]);
    assert_eq!(aus("Rückgängig."), [Rueckgaengig]);
}

/// Nach „rückgängig“ gilt wieder, was vor dem zurückgenommenen Stück galt.
#[test]
fn rueckgaengig_stellt_abstand_wieder_her() {
    let mut z = Zustand::default();
    weiter("Müller", &mut z);
    weiter("Anführungszeichen", &mut z);
    weiter("rückgängig", &mut z);
    assert_eq!(weiter("Huber", &mut z), [t("Huber")]);
    assert_eq!(weiter("Anführungszeichen", &mut z), [t("„")]);
}

#[test]
fn kleinschreibung_am_stueckanfang() {
    let z = &mut Zustand::default();
    assert_eq!(mit_klein("Und dann", z), [t("und dann")]);
    assert_eq!(mit_klein("Wetter war", z), [t("Wetter war")]);
    // der Punkt der Erkennung fiel weg, also geht der Satz weiter
    assert_eq!(mit_klein("Regen. Und Wind", z), [t("Regen und Wind")]);
    // nach angesagtem Punkt bleibt es groß, auch im nächsten Stück
    assert_eq!(mit_klein("Ende Punkt", z), [t("Ende"), an(".")]);
    assert_eq!(mit_klein("Und dann", z), [t("Und dann")]);
    assert_eq!(aus("Und dann"), [t("Und dann")], "ohne Wortliste");
}

#[test]
fn befehle_des_projekts_gehen_vor() {
    let b = Befehle::mit_projekt(
        r#"[{"sagen": ["Gulden"], "tun": "satzzeichen", "zeichen": "fl."},
            {"sagen": ["Punkt"], "tun": "tab"}]"#,
    )
    .unwrap();
    let mut z = Zustand::default();
    let leer = HashSet::new();
    assert_eq!(auswerten("Punkt", &mut z, &b, &leer), [Tab]);
    assert_eq!(auswerten("neue Zeile", &mut z, &b, &leer), [ZeileWeiter]);
    assert!(Befehle::mit_projekt(r#"[{"sagen": ["x"], "tun": "satzzeichen"}]"#).is_err());
    assert!(Befehle::mit_projekt(r#"[{"sagen": ["!"], "tun": "tab"}]"#).is_err());
    assert!(Befehle::mit_projekt("{").is_err());
}

/// Die Erkennung klebt „Punkt“ und „Komma“ manchmal an das Wort davor.
#[test]
fn angeklebte_ansagen() {
    let mut z = Zustand::default();
    let a = auswerten(
        "den 3. Märzpunkt. Bauerkomma, Zeitpunkt Treffpunkt",
        &mut z,
        &Befehle::default(),
        &klein_woerter(),
    );
    let texte: Vec<&str> = a
        .iter()
        .map(|a| match a {
            Aktion::Text { text, .. } => text.as_str(),
            _ => "?",
        })
        .collect();
    assert_eq!(
        texte,
        ["den 3. März", ".", "Bauer", ",", "Zeitpunkt Treffpunkt"]
    );
}
