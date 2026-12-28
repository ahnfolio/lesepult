//! Woher das Bild einer Seite ist (`fundort`): Archiv, Signatur und ein Link, der es im Browser
//! zeigt. Alles freiwillig, auf Seiten mit und ohne Foto.
//!
//! **Lesepult ruft den Link nie selbst ab:** Archive verbieten automatisches Abrufen. Er geht nur
//! auf Klick an den Browser, vorher durch [`link_pruefen`] – eine Seite kann von einem anderen
//! Rechner kommen.

use serde_json::{Map, Value};

use crate::seite::Seite;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fundort {
    pub archiv: String,
    pub signatur: String,
    pub link: String,
}

impl Fundort {
    pub fn von(s: &Seite) -> Fundort {
        let f = |k: &str| {
            s.doc()
                .get("fundort")
                .and_then(|f| f.get(k)?.as_str())
                .unwrap_or_default()
                .to_owned()
        };
        Fundort {
            archiv: f("archiv"),
            signatur: f("signatur"),
            link: f("link"),
        }
    }

    /// Schreibt die Angaben in die Seite. Leeres fehlt dort, unbekannte Schlüssel bleiben.
    pub fn setzen(&self, s: &mut Seite) {
        let mut m = match s.doc().get("fundort") {
            Some(Value::Object(m)) => m.clone(),
            _ => Map::new(),
        };
        for (k, v) in [
            ("archiv", &self.archiv),
            ("signatur", &self.signatur),
            ("link", &self.link),
        ] {
            if v.trim().is_empty() {
                m.shift_remove(k);
            } else {
                m.insert(k.into(), Value::String(v.clone()));
            }
        }
        if m.is_empty() {
            s.doc_mut().shift_remove("fundort");
        } else {
            s.doc_mut().insert("fundort".into(), Value::Object(m));
        }
    }

    pub fn ist_leer(&self) -> bool {
        [&self.archiv, &self.signatur, &self.link]
            .iter()
            .all(|t| t.trim().is_empty())
    }

    /// „Archiv, Signatur“; ohne beides der Link.
    pub fn kurz(&self) -> Option<String> {
        let teile: Vec<&str> = [self.archiv.trim(), self.signatur.trim()]
            .into_iter()
            .filter(|t| !t.is_empty())
            .collect();
        let link = self.link.trim();
        match (teile.is_empty(), link.is_empty()) {
            (false, _) => Some(teile.join(", ")),
            (true, false) => Some(link.to_owned()),
            (true, true) => None,
        }
    }
}

/// Taugt `link` für den Browser? Nur vollständige Webadressen (`http`, `https`); gibt ihn ohne
/// Leerraum am Rand zurück.
pub fn link_pruefen(link: &str) -> Result<String, String> {
    let link = link.trim();
    let rest = ["https://", "http://"].iter().find_map(|v| {
        link.get(..v.len())
            .filter(|a| a.eq_ignore_ascii_case(v))
            .map(|_| &link[v.len()..])
    });
    let gut = rest.is_some_and(|r| {
        r.starts_with(|c: char| c.is_alphanumeric() || c == '[')
            && !link
                .chars()
                .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '<' | '>'))
    });
    if gut {
        Ok(link.to_owned())
    } else {
        Err(tr!(
            "Der Link muss mit https:// oder http:// anfangen und darf keine Leerzeichen enthalten.",
            "The link must start with https:// or http:// and must not contain spaces."
        )
        .into())
    }
}
