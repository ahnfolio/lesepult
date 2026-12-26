//! Wer im genannten Haus wohnt, nach Art des Eintrags und Rolle der Person.

use super::geschrieben::GeschriebenerEintrag;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wohnt {
    Ja,
    ZurTrauungGenannt,
    Nein,
    /// Die Rolle sagt es nicht.
    Fragen,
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
                ist_verstorben(&p.ort.rolle)
                    && ["kind", "sohn", "söhn", "tochter", "töchter"]
                        .iter()
                        .any(|k| b.contains(k))
            });
            let verheiratet = e
                .personen
                .iter()
                .any(|p| ist_ehepartner(&p.ort.rolle.to_lowercase()));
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
