//! Prüft die Regeln für Vornamen, Familiennamen und Hausnummern und was Antworten daraus
//! machen. Nur erfundene Daten.

use lesepult_kern::aufbereiten::abkuerzungen::{
    ausgeschrieben, bedeutung_aus, beruf, ist_wort, mehrdeutig, vorname,
};
use lesepult_kern::aufbereiten::antworten::{Antwort, AntwortArt, GemeintFeld};
use lesepult_kern::aufbereiten::gemeint::{Gemeint, Grund, Sicherheit, antwort_anwenden};
use lesepult_kern::aufbereiten::geschrieben::{
    Angabe, GeschriebenerEintrag, Herkunft, eintraege_lesen,
};
use lesepult_kern::aufbereiten::hausnummer::hausnummer;
use lesepult_kern::aufbereiten::namen::{familienname, familiennamen};
use lesepult_kern::aufbereiten::regelwerk::{KurzArt, Regelwerk};
use lesepult_kern::seite::Seite;
use serde_json::json;
use std::collections::BTreeMap;

fn angabe(text: &str) -> Angabe {
    Angabe {
        text: text.into(),
        ..Angabe::default()
    }
}

fn unsicher(text: &str) -> Angabe {
    Angabe {
        unsicher: true,
        ..angabe(text)
    }
}

/// Je Name ein Eintrag mit diesem Vater.
fn mit_namen(namen: &[(&str, usize)]) -> Vec<GeschriebenerEintrag> {
    let eintraege: Vec<_> = namen
        .iter()
        .flat_map(|(n, zahl)| std::iter::repeat_n(*n, *zahl))
        .map(|n| json!({"art": "Taufe", "zeilen": [], "personen": [{"rolle": "Vater", "name": n}]}))
        .collect();
    let v = json!({"zeilen": [], "eintraege": eintraege});
    let s = Seite::aus_bytes(v.to_string().as_bytes()).unwrap();
    eintraege_lesen(&BTreeMap::from([("V/SAM_9001.json".into(), s)]), &|_| None)
}

fn antwort(wert: &str, art: AntwortArt, geschrieben: &str) -> Antwort {
    Antwort {
        eintrag: "e-1".into(),
        person: None,
        feld: GemeintFeld::Name,
        wert: wert.into(),
        art,
        geschrieben: geschrieben.into(),
        namenshilfe: false,
        rest: Default::default(),
    }
}

fn wert(g: &Gemeint) -> Option<&str> {
    g.wert.as_deref()
}

#[test]
fn gg_ist_georg() {
    let r = Regelwerk::vorgabe();
    let g = vorname(&angabe("Gg."), &r);
    assert_eq!(
        (wert(&g), &g.grund, g.sicherheit),
        (Some("Georg"), &Grund::Abkuerzung, Sicherheit::Klar)
    );
    assert_eq!(
        wert(&vorname(&angabe("Mich. Gg."), &r)),
        Some("Michael Georg")
    );
    let g = vorname(&angabe("Eva"), &r);
    assert_eq!(
        (wert(&g), &g.grund, g.sicherheit),
        (Some("Eva"), &Grund::WieGeschrieben, Sicherheit::Klar)
    );
    // Nichts geschrieben, nichts zu fragen.
    let g = vorname(&angabe(""), &r);
    assert_eq!((wert(&g), g.sicherheit), (None, Sicherheit::Klar));
}

#[test]
fn joh_fragt() {
    let mut r = Regelwerk::vorgabe();
    let a = angabe("Joh. Gg.");
    assert_eq!(vorname(&a, &r).sicherheit, Sicherheit::Fragen);
    assert_eq!(
        mehrdeutig(&a.text, KurzArt::Vorname, &r),
        [(
            "Joh.".to_owned(),
            vec!["Johann".to_owned(), "Johannes".to_owned()]
        )]
    );
    // Einmal je Projekt beantwortet.
    r.abkuerzungen.insert("Joh.".into(), vec!["Johann".into()]);
    let g = vorname(&a, &r);
    assert_eq!(
        (wert(&g), g.sicherheit),
        (Some("Johann Georg"), Sicherheit::Klar)
    );
}

#[test]
fn unbekannte_abkuerzung_fragt() {
    let r = Regelwerk::vorgabe();
    let g = vorname(&angabe("Xyl."), &r);
    // Nichts erfinden: vorläufig wie geschrieben.
    assert_eq!((wert(&g), g.sicherheit), (Some("Xyl."), Sicherheit::Fragen));
    assert_eq!(
        mehrdeutig("Xyl.", KurzArt::Vorname, &r),
        [("Xyl.".to_owned(), vec![])]
    );
}

#[test]
fn haeufigste_schreibweise_vorgeschlagen() {
    let r = Regelwerk::vorgabe();
    let g = familiennamen(
        &mit_namen(&[("Mustter", 1), ("Muster", 12), ("Anders", 3)]),
        &r,
    );
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].vorschlag, "Muster");
    assert_eq!(
        g[0].schreibweisen,
        [("Muster".to_owned(), 12), ("Mustter".to_owned(), 1)]
    );
    let n = familienname(&angabe("Mustter"), &r, &g);
    assert_eq!(
        (wert(&n), n.sicherheit),
        (Some("Muster"), Sicherheit::Fragen)
    );
    assert_eq!(
        n.grund,
        Grund::Haeufiger {
            schreibweise: "Muster".into(),
            anzahl: 12
        }
    );
    // Die häufigste selbst ist klar.
    assert_eq!(
        familienname(&angabe("Muster"), &r, &g).sicherheit,
        Sicherheit::Klar
    );
}

#[test]
fn unsichere_namen_zaehlen_nicht() {
    let g = familiennamen(
        &mit_namen(&[("[?Mustter]", 9), ("Muster", 1)]),
        &Regelwerk::vorgabe(),
    );
    assert!(g.is_empty(), "{g:?}");
}

#[test]
fn kurze_namen_nicht_zusammen() {
    let g = familiennamen(
        &mit_namen(&[("Beck", 4), ("Bock", 2)]),
        &Regelwerk::vorgabe(),
    );
    assert!(g.is_empty(), "{g:?}");
}

#[test]
fn keine_ketten() {
    // Jeder ähnelt dem nächsten, der erste aber nicht dem letzten.
    let g = familiennamen(
        &mit_namen(&[("Hermano", 9), ("Hermana", 5), ("Hermasa", 3)]),
        &Regelwerk::vorgabe(),
    );
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].schreibweisen.len(), 2);
}

#[test]
fn weibliche_form_nur_mit_stamm() {
    let r = Regelwerk::vorgabe();
    let g = familiennamen(
        &mit_namen(&[("Müllerin", 5), ("Müller", 2), ("Schmiedin", 1)]),
        &r,
    );
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].vorschlag, "Müller");
    let n = familienname(&angabe("Müllerin"), &r, &g);
    assert_eq!(
        (wert(&n), &n.grund, n.sicherheit),
        (Some("Müller"), &Grund::WeiblicheForm, Sicherheit::Fragen)
    );
}

#[test]
fn familienname_antwort_gilt_fuer_alle() {
    let e = mit_namen(&[("Muster", 2), ("Mustter", 3)]);
    let mut r = Regelwerk::vorgabe();
    // Die Antwort gilt, auch wenn die andere Schreibweise häufiger ist, und es wird nicht
    // wieder gefragt.
    r.familiennamen.insert("Mustter".into(), "Muster".into());
    let g = familiennamen(&e, &r);
    assert!(g.is_empty(), "{g:?}");
    let n = familienname(&angabe("Mustter"), &r, &g);
    assert_eq!(
        (wert(&n), &n.grund, n.sicherheit),
        (Some("Muster"), &Grund::Nutzer, Sicherheit::Klar)
    );
    // „Nein, eigener Name“.
    let mut r = Regelwerk::vorgabe();
    r.familiennamen.insert("Muster".into(), "Muster".into());
    assert!(familiennamen(&e, &r).is_empty());
}

#[test]
fn ausnahme_je_eintrag_geht_vor() {
    let mut r = Regelwerk::vorgabe();
    r.familiennamen.insert("Mustter".into(), "Muster".into());
    let a = angabe("Mustter");
    let g = antwort_anwenden(
        familienname(&a, &r, &[]),
        &a,
        Some(&antwort("Mustert", AntwortArt::Ueberschrieben, "Mustter")),
    );
    assert_eq!(
        (wert(&g), &g.grund, g.sicherheit),
        (Some("Mustert"), &Grund::Nutzer, Sicherheit::Klar)
    );
}

#[test]
fn hausnummer_schreibweisen() {
    for (roh, soll) in [
        ("12", "12"),
        ("12½", "12 ½"),
        ("386⅓", "386 ⅓"),
        ("N° 9", "9"),
        ("Nr. 9", "9"),
        ("No 9", "9"),
        ("9a", "9 a"),
        ("186/7", "186/187"),
        ("4 u. 5", "4/5"),
        ("147/", "147"),
    ] {
        let g = hausnummer(&angabe(roh));
        assert_eq!(
            (wert(&g), g.sicherheit),
            (Some(soll), Sicherheit::Klar),
            "{roh}"
        );
    }
    for roh in ["330 1/9", "1/246", "bei der Kirche"] {
        let g = hausnummer(&angabe(roh));
        assert_eq!(
            (wert(&g), g.sicherheit),
            (Some(roh), Sicherheit::Fragen),
            "{roh}"
        );
    }
    // Keine Nummer: Ob sich eine erschließen lässt, entscheidet eine andere Regel.
    assert_eq!(hausnummer(&angabe("")).wert, None);
}

#[test]
fn geaenderte_abschrift_macht_antwort_ungueltig() {
    let r = Regelwerk::vorgabe();
    let jetzt = angabe("Jos.");
    let g = antwort_anwenden(
        vorname(&jetzt, &r),
        &jetzt,
        Some(&antwort("Johann", AntwortArt::Bestaetigt, "Joh.")),
    );
    assert_eq!(
        (wert(&g), g.sicherheit),
        (Some("Joseph"), Sicherheit::Fragen)
    );
    assert_eq!(g.alte_antwort.as_deref(), Some("Johann"));
}

#[test]
fn abgelehnt_ist_wie_geschrieben() {
    let r = Regelwerk::vorgabe();
    let a = angabe("Gg.");
    let g = antwort_anwenden(
        vorname(&a, &r),
        &a,
        Some(&antwort("Georg", AntwortArt::Abgelehnt, "Gg.")),
    );
    assert_eq!((wert(&g), g.sicherheit), (Some("Gg."), Sicherheit::Klar));
}

#[test]
fn unsicher_bleibt_nach_bestaetigung() {
    let r = Regelwerk::vorgabe();
    let a = unsicher("Gg.");
    let mut ant = antwort("Georg", AntwortArt::Bestaetigt, "Gg.");
    ant.namenshilfe = true;
    let g = antwort_anwenden(vorname(&a, &r), &a, Some(&ant));
    assert!(g.unsicher && g.namenshilfe);
    assert_eq!(g.sicherheit, Sicherheit::Klar);
}

#[test]
fn ungelesenes_und_unlesbares_fragt() {
    let r = Regelwerk::vorgabe();
    let kurz = Angabe {
        herkunft: Herkunft::Ungelesen,
        ..angabe("")
    };
    let ab = Angabe {
        herkunft: Herkunft::Abweichend,
        ..angabe("Gg.")
    };
    for a in [kurz, ab, unsicher("")] {
        assert_eq!(vorname(&a, &r).sicherheit, Sicherheit::Fragen, "{a:?}");
        assert_eq!(
            familienname(&a, &r, &[]).sicherheit,
            Sicherheit::Fragen,
            "{a:?}"
        );
        assert_eq!(hausnummer(&a).sicherheit, Sicherheit::Fragen, "{a:?}");
    }
}

#[test]
fn berufe_werden_ausgeschrieben() {
    let mut r = Regelwerk::vorgabe();
    let lesen = |t: &str, r: &Regelwerk| beruf(&angabe(t), r).wert.unwrap();
    // Unbekannt: bleibt stehen und gilt trotzdem.
    let g = beruf(&angabe("Häck."), &r);
    assert_eq!((wert(&g), g.sicherheit), (Some("Häck."), Sicherheit::Klar));
    for (kurz, voll) in [("Häck.", "Häcker"), ("u.", "und"), ("Wgn", "Wagner")] {
        r.abkuerzungen_beruf.insert(kurz.into(), vec![voll.into()]);
    }
    assert_eq!(lesen("Häck.", &r), "Häcker");
    assert_eq!(lesen("Häck. u. Wgn, alt", &r), "Häcker und Wagner, alt");
    assert_eq!(lesen("Häckermeister", &r), "Häckermeister");
    // Als Vorname heißt dasselbe nichts, und Vornamen gelten nicht im Beruf.
    assert_eq!(vorname(&angabe("Häck."), &r).sicherheit, Sicherheit::Fragen);
    assert_eq!(lesen("Gg.", &r), "Gg.");
}

#[test]
fn abkuerzung_im_ganzen_namen() {
    let r = Regelwerk::vorgabe();
    let v = KurzArt::Vorname;
    assert_eq!(
        ausgeschrieben("Joh.Gg.", v, "Joh.", "Johann", &r),
        "Johann Georg"
    );
    let heisst = |text, voll| bedeutung_aus(text, v, "Hsgg.", voll, &r);
    assert_eq!(heisst("Hsgg.", "Hans Georg").as_deref(), Some("Hans Georg"));
    assert_eq!(
        heisst("Mich. Hsgg.", "Michael Hans Georg").as_deref(),
        Some("Hans Georg")
    );
    assert_eq!(heisst("Mich. Hsgg.", "Hans Georg"), None);
    assert_eq!(heisst("Hsgg.", ""), None);
    for (t, gut) in [
        ("Häck.", true),
        ("Wgn", true),
        ("Joh. Gg.", false),
        (".", false),
        ("12.", false),
        ("", false),
    ] {
        assert_eq!(ist_wort(t), gut, "{t}");
    }
}

/// Die Regeln der früheren Ansicht „Personen“ bleiben beim Speichern stehen: Ältere Fassungen auf
/// einem anderen Rechner lesen sie noch.
#[test]
fn fruehere_vorauswahl_bleibt_in_der_datei() {
    let alt =
        json!({"vorauswahl": {"abschrift": {"zutreffen": 2, "regeln": [{"name": "Eigene"}]}}});
    let r: Regelwerk = serde_json::from_value(alt.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(&r).unwrap()["vorauswahl"],
        alt["vorauswahl"]
    );
}
