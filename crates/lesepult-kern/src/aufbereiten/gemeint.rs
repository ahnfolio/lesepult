//! Was mit einer geschriebenen Angabe gemeint ist, warum, und ob jemand gefragt werden muss.

use super::EintragOrt;
use super::antworten::{Antwort, AntwortArt};
use super::geschrieben::{Angabe, Herkunft, ist_wiederholung};
use super::vorschlaege::Vorschlag;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sicherheit {
    /// Gilt ohne Rückfrage, bleibt änderbar.
    Klar,
    Fragen,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Grund {
    WieGeschrieben,
    Abkuerzung,
    AusZeileDarueber,
    Haeufiger {
        schreibweise: String,
        anzahl: usize,
    },
    WeiblicheForm,
    VomVater,
    Vermutung {
        text: String,
        orte: Vec<EintragOrt>,
    },
    /// Ein Mensch hat entschieden.
    Nutzer,
    /// Die KI war sicher; es gilt, bis ein Mensch es prüft. `statt`: was die Regeln sagten.
    Ki {
        text: String,
        statt: Box<Grund>,
    },
    /// Noch offen, mit dem, was fehlt.
    Offen(String),
    /// Kurzschrift, die noch kein Mensch gelesen hat.
    Ungelesen,
}

impl Grund {
    pub fn von_ki(&self) -> bool {
        matches!(self, Grund::Ki { .. })
    }

    /// Was ohne die KI gälte.
    pub fn der_regeln(&self) -> &Grund {
        match self {
            Grund::Ki { statt, .. } => statt,
            g => g,
        }
    }

    pub fn als_text(&self) -> String {
        match self {
            Grund::WieGeschrieben => "wie geschrieben".into(),
            Grund::Abkuerzung => "Abkürzung".into(),
            Grund::AusZeileDarueber => "aus der Zeile darüber".into(),
            Grund::Haeufiger {
                schreibweise,
                anzahl,
            } => format!("{anzahl}× „{schreibweise}“"),
            Grund::WeiblicheForm => "weibliche Form".into(),
            Grund::VomVater => "Nachname des Vaters".into(),
            Grund::Vermutung { text, .. } | Grund::Offen(text) => text.clone(),
            Grund::Ki { text, .. } => format!("KI, ungeprüft: {text}"),
            Grund::Nutzer => "von euch entschieden".into(),
            Grund::Ungelesen => "Kurzschrift, noch nicht gelesen".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gemeint {
    pub wert: Option<String>,
    pub grund: Grund,
    pub sicherheit: Sicherheit,
    /// In der Abschrift unsicher gelesen; bleibt auch nach einer Antwort.
    pub unsicher: bool,
    /// Erschlossen, steht nicht da; bleibt auch nach einer Antwort.
    pub vermutet: bool,
    /// Mit Hilfe der Hausgeschichte gelesen.
    pub namenshilfe: bool,
    /// Frühere Antwort, die nicht mehr gilt, weil heute anderes dasteht.
    pub alte_antwort: Option<String>,
}

impl Gemeint {
    /// Leerer `wert` heißt: nichts angegeben.
    pub fn klar(wert: &str, grund: Grund) -> Gemeint {
        Gemeint {
            wert: (!wert.is_empty()).then(|| wert.to_owned()),
            grund,
            sicherheit: Sicherheit::Klar,
            unsicher: false,
            vermutet: false,
            namenshilfe: false,
            alte_antwort: None,
        }
    }

    pub fn fragen(wert: &str, grund: Grund) -> Gemeint {
        Gemeint {
            sicherheit: Sicherheit::Fragen,
            ..Gemeint::klar(wert, grund)
        }
    }
}

/// Die Angabe, wie sie dasteht. Was nicht lesbar ist oder nicht stimmen kann, wird gefragt.
pub fn wie_geschrieben(a: &Angabe) -> Gemeint {
    let g = match a.herkunft {
        Herkunft::Ungelesen => Gemeint::fragen("", Grund::Ungelesen),
        Herkunft::Abweichend => Gemeint::fragen(
            &a.text,
            Grund::Offen(match &a.vorschlag {
                Some(v) if a.text.is_empty() => format!("„〃“, im Eintrag davor steht „{v}“"),
                Some(v) => format!("„〃“ passt nicht, im Eintrag davor steht „{v}“"),
                None if a.text.is_empty() => "„〃“, im Eintrag davor steht nichts".into(),
                None => "„〃“ passt nicht zum Eintrag davor".into(),
            }),
        ),
        _ if a.text.is_empty() && a.unsicher => {
            Gemeint::fragen("", Grund::Offen("nicht lesbar".into()))
        }
        Herkunft::AusZeileDarueber => Gemeint::klar(&a.text, Grund::AusZeileDarueber),
        Herkunft::Geschrieben => Gemeint::klar(&a.text, Grund::WieGeschrieben),
    };
    Gemeint {
        unsicher: a.unsicher,
        namenshilfe: a.namenshilfe,
        ..g
    }
}

/// Gilt die Antwort für das, was heute dasteht? Ein Wiederholungszeichen bleibt dasselbe, auch
/// wenn erst später feststand, was darüber gemeint ist.
fn gilt_noch(a: &Antwort, heute: &Angabe) -> bool {
    a.geschrieben == heute.text
        || heute.herkunft == Herkunft::AusZeileDarueber
            && (a.geschrieben.is_empty()
                || a.art != AntwortArt::Abgelehnt && ist_wiederholung(&a.geschrieben))
}

/// Wendet die Antwort `a` auf das Ergebnis der Regeln an. Steht heute anderes da als beim
/// Antworten, gilt sie nicht mehr und wird nur noch als `alte_antwort` genannt.
pub fn antwort_anwenden(g: Gemeint, geschrieben: &Angabe, a: Option<&Antwort>) -> Gemeint {
    let Some(a) = a else { return g };
    if !gilt_noch(a, geschrieben) {
        return Gemeint {
            sicherheit: Sicherheit::Fragen,
            alte_antwort: Some(a.wert.clone()),
            ..g
        };
    }
    let (wert, vermutet) = match a.art {
        AntwortArt::Bestaetigt | AntwortArt::Ueberschrieben => (&a.wert, g.vermutet),
        AntwortArt::Abgelehnt => (&a.geschrieben, false),
    };
    Gemeint {
        unsicher: g.unsicher,
        vermutet,
        namenshilfe: a.namenshilfe || g.namenshilfe,
        ..Gemeint::klar(wert, Grund::Nutzer)
    }
}

/// Lässt gelten, was die KI sicher eingetragen hat, wo sonst jemand gefragt würde. Was ein Mensch
/// gesagt hat, bleibt, auch wenn sich die Abschrift seither geändert hat; Kurzschrift liest nur er.
pub fn ki_anwenden(g: Gemeint, v: Option<&Vorschlag>) -> Gemeint {
    let Some(v) = v.filter(|v| v.sicher) else {
        return g;
    };
    let offen = g.sicherheit == Sicherheit::Fragen || g.wert.is_none();
    if !offen || g.alte_antwort.is_some() || matches!(g.grund, Grund::Nutzer | Grund::Ungelesen) {
        return g;
    }
    Gemeint {
        unsicher: g.unsicher,
        vermutet: g.vermutet,
        namenshilfe: g.namenshilfe,
        ..Gemeint::klar(
            &v.wert,
            Grund::Ki {
                text: v.grund.clone(),
                statt: Box::new(g.grund),
            },
        )
    }
}
