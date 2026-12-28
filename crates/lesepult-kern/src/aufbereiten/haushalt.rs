//! Wer im genannten Haus wohnt, nach Art des Eintrags und Rolle der Person.

use super::geschrieben::{GeschriebenePerson, GeschriebenerEintrag};
use crate::eintragsarten::{Arten, Rollenbedeutung, Wohntregel, mitgeliefert};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wohnt {
    Ja,
    ZurTrauungGenannt,
    Nein,
    /// Die Rolle sagt es nicht.
    Fragen,
    /// Die Quelle sagt es nicht, und es wird auch nicht gefragt.
    Offen,
}

impl Wohnt {
    /// Gehört die Person zum genannten Haus, als Bewohner oder jedenfalls so, dass die Quelle sie
    /// dort führt?
    pub fn im_haus(self) -> bool {
        matches!(self, Wohnt::Ja | Wohnt::Offen)
    }
}

pub(super) fn ist_ehepartner(rolle: &str) -> bool {
    ["ehemann", "ehefrau", "witwe", "witwer"].contains(&rolle)
}

pub(super) fn ist_verstorben(rolle: &str) -> bool {
    rolle.to_lowercase().starts_with("verstorben")
}

pub(super) fn ist_taeufling(rolle: &str) -> bool {
    ["täufling", "kind"].contains(&rolle.to_lowercase().as_str())
}

/// Wie es für die Rolle festgelegt ist, sonst wie üblich.
pub fn wohnt_nach(arten: &Arten, e: &GeschriebenerEintrag, p: &GeschriebenePerson) -> Wohnt {
    let rolle = arten.art(&e.art).and_then(|a| a.rolle(&p.ort.rolle));
    match rolle.map_or(Wohntregel::Ueblich, |r| r.wohnt) {
        Wohntregel::Ja => Wohnt::Ja,
        Wohntregel::Nein => Wohnt::Nein,
        Wohntregel::Fragen => Wohnt::Fragen,
        Wohntregel::Offen => Wohnt::Offen,
        // Wem ein Haus gehört, der muss nicht darin wohnen. Und was eine Rolle ohne Bedeutung in
        // einer eigenen Art heißt, weiß hier niemand.
        Wohntregel::Ueblich
            if rolle.is_some_and(|r| {
                r.bedeutet == Some(Rollenbedeutung::Besitzer)
                    || r.bedeutet.is_none() && !mitgeliefert(&e.art)
            }) =>
        {
            Wohnt::Offen
        }
        Wohntregel::Ueblich => wohnt(&e.art, &p.rolle, e),
    }
}

/// Nach Art und üblichem Wort der Rolle ([`GeschriebenePerson::rolle`]).
pub fn wohnt(art: &str, rolle: &str, e: &GeschriebenerEintrag) -> Wohnt {
    let r = rolle.to_lowercase();
    let r = r.as_str();
    if art == "Jahrtag"
        || [
            "pate",
            "patin",
            "zeuge",
            "zeugin",
            "trauzeuge",
            "taufender",
            "pfarrer",
        ]
        .contains(&r)
        || r.starts_with("vater de")
        || r.starts_with("mutter de")
    {
        return Wohnt::Nein;
    }
    let eltern = ["vater", "mutter"].contains(&r);
    match art {
        "Taufe" if eltern || ist_taeufling(r) => Wohnt::Ja,
        "Konfirmation" if eltern || r.starts_with("konfirm") || r == "kind" => Wohnt::Ja,
        "Tod" if ist_verstorben(r) || ist_ehepartner(r) => Wohnt::Ja,
        // Die Eltern wohnen nur beim Tod eines Kindes sicher auch hier.
        "Tod" if eltern => {
            let kind = e.personen.iter().any(|p| {
                let b = p.bezeichnung.text.to_lowercase();
                ist_verstorben(&p.rolle)
                    && ["kind", "sohn", "söhn", "tochter", "töchter"]
                        .iter()
                        .any(|k| b.contains(k))
            });
            let verheiratet = e
                .personen
                .iter()
                .any(|p| ist_ehepartner(&p.rolle.to_lowercase()));
            match (kind, verheiratet) {
                (true, _) => Wohnt::Ja,
                (_, true) => Wohnt::Nein,
                _ => Wohnt::Fragen,
            }
        }
        "Trauung" if ["bräutigam", "braut", "ehemann", "ehefrau"].contains(&r) => {
            Wohnt::ZurTrauungGenannt
        }
        "Taufe" | "Konfirmation" | "Tod" | "Trauung" => Wohnt::Fragen,
        // Berufslisten nennen, wer dort wohnt.
        _ => Wohnt::Ja,
    }
}
