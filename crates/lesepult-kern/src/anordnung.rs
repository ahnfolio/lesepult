//! Wie Foto, Text und Reiter im Fenster stehen und welche ein eigenes Fenster haben.
//!
//! Die Anordnung gilt für alle Projekte auf diesem Rechner. Jeder Bereich kommt genau einmal vor,
//! und mindestens einer steht im Hauptfenster; [`Anordnung::gueltig`] stellt das her.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Bereich {
    Foto,
    Text,
    Reiter,
}

impl Bereich {
    pub const ALLE: [Bereich; 3] = [Bereich::Foto, Bereich::Text, Bereich::Reiter];
}

/// Wohin ein Bereich kommt, vom Nachbarn aus gesehen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seite {
    Links,
    Rechts,
    Unten,
}

/// Ein eigenes Fenster: Größe und, wenn bekannt, Lage auf dem Bildschirm.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Fensterlage {
    pub breite: f32,
    pub hoehe: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ort: Option<(f32, f32)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Anordnung {
    /// Spalten im Hauptfenster von links, darin die Bereiche von oben.
    pub spalten: Vec<Vec<Bereich>>,
    /// Bereiche mit eigenem Fenster.
    pub fenster: BTreeMap<Bereich, Fensterlage>,
    /// Anteile an der Höhe, wenn mehrere untereinander stehen; ohne Eintrag 1.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub hoehen: BTreeMap<Bereich, f32>,
}

impl Default for Anordnung {
    fn default() -> Self {
        Anordnung {
            spalten: Bereich::ALLE.map(|b| vec![b]).to_vec(),
            fenster: BTreeMap::new(),
            hoehen: BTreeMap::new(),
        }
    }
}

impl Anordnung {
    /// Bringt eine gelesene Anordnung in Ordnung: nichts doppelt, nichts vergessen.
    pub fn gueltig(mut self) -> Anordnung {
        let gut = |f: f32| f.is_finite() && f > 0.0;
        self.fenster.retain(|_, l| gut(l.breite) && gut(l.hoehe));
        for l in self.fenster.values_mut() {
            l.ort = l.ort.filter(|(x, y)| x.is_finite() && y.is_finite());
        }
        self.hoehen.retain(|_, h| gut(*h));
        let mut da: Vec<Bereich> = self.fenster.keys().copied().collect();
        for s in &mut self.spalten {
            s.retain(|b| {
                let neu = !da.contains(b);
                da.push(*b);
                neu
            });
        }
        self.spalten.retain(|s| !s.is_empty());
        for b in Bereich::ALLE {
            if !da.contains(&b) {
                self.zurueckholen(b);
            }
        }
        if self.spalten.is_empty() {
            self.zurueckholen(Bereich::Text);
        }
        self
    }

    pub fn im_hauptfenster(&self, b: Bereich) -> bool {
        self.spalten.iter().flatten().any(|x| *x == b)
    }

    fn herausnehmen(&mut self, b: Bereich) {
        self.fenster.remove(&b);
        for s in &mut self.spalten {
            s.retain(|x| *x != b);
        }
        self.spalten.retain(|s| !s.is_empty());
    }

    /// Gibt `b` ein eigenes Fenster. Der letzte Bereich bleibt im Hauptfenster (`false`).
    pub fn auskoppeln(&mut self, b: Bereich, lage: Fensterlage) -> bool {
        if self.im_hauptfenster(b) && self.spalten.iter().flatten().count() < 2 {
            return false;
        }
        self.herausnehmen(b);
        self.fenster.insert(b, lage);
        true
    }

    /// Holt `b` ins Hauptfenster, an die übliche Stelle neben die anderen.
    pub fn zurueckholen(&mut self, b: Bereich) {
        self.herausnehmen(b);
        let i = self.spalten.iter().position(|s| s[0] > b);
        self.spalten
            .insert(i.unwrap_or(self.spalten.len()), vec![b]);
    }

    /// Stellt `b` neben oder unter `an`; `false`, wenn das nicht geht.
    pub fn stellen(&mut self, b: Bereich, an: Bereich, seite: Seite) -> bool {
        if b == an || !self.im_hauptfenster(an) {
            return false;
        }
        self.herausnehmen(b);
        let Some(s) = self.spalten.iter().position(|s| s.contains(&an)) else {
            return false;
        };
        match seite {
            Seite::Links => self.spalten.insert(s, vec![b]),
            Seite::Rechts => self.spalten.insert(s + 1, vec![b]),
            Seite::Unten => {
                let i = self.spalten[s].iter().position(|x| *x == an).unwrap_or(0);
                self.spalten[s].insert(i + 1, b);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::Bereich::{Foto, Reiter, Text};
    use super::*;

    const LAGE: Fensterlage = Fensterlage {
        breite: 600.0,
        hoehe: 700.0,
        ort: None,
    };

    #[test]
    fn umstellen_auskoppeln_zurueck() {
        let mut a = Anordnung::default();
        assert!(a.stellen(Reiter, Text, Seite::Unten));
        assert_eq!(a.spalten, [vec![Foto], vec![Text, Reiter]]);
        assert!(a.stellen(Foto, Reiter, Seite::Rechts));
        assert_eq!(a.spalten, [vec![Text, Reiter], vec![Foto]]);
        assert!(!a.stellen(Foto, Foto, Seite::Links));
        assert!(a.auskoppeln(Foto, LAGE));
        assert!(!a.stellen(Text, Foto, Seite::Links), "Foto steht draußen");
        assert!(a.auskoppeln(Reiter, LAGE));
        assert!(!a.auskoppeln(Text, LAGE), "einer bleibt");
        assert!(a.im_hauptfenster(Text));
        a.zurueckholen(Reiter);
        a.zurueckholen(Foto);
        assert_eq!(a, Anordnung::default());
    }

    #[test]
    fn unsinniges_wird_geradegezogen() {
        let lesen = |t: &str| serde_json::from_str::<Anordnung>(t).unwrap().gueltig();
        assert_eq!(lesen("{}"), Anordnung::default());
        let a = lesen(r#"{"spalten": [["text", "text"], [], ["foto", "text"]]}"#);
        assert_eq!(a.spalten, [vec![Text], vec![Foto], vec![Reiter]]);
        let alle = r#"{"spalten": [], "fenster": {"foto": {"breite": 1, "hoehe": 1},
            "text": {"breite": 1, "hoehe": 1}, "reiter": {"breite": -1, "hoehe": 1}}}"#;
        let a = lesen(alle);
        assert_eq!(a.spalten, [vec![Reiter]]);
        assert_eq!(a.fenster.len(), 2);
    }
}
