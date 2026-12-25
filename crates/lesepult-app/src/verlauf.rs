//! Rückgängig und Wiederholen je offener Seite: Schnappschüsse der ganzen Seite.
//!
//! `pruefen.html` hat kein eigenes Rückgängig (nur das des Browsers im Eingabefeld,
//! Spezifikation Zeile 501); also gibt es kein Vorbild für das Bündeln. Gewählt:
//! **Änderungen mit derselben Beschreibung, zwischen denen weniger als [`BUENDEL`]
//! liegt, sind ein Schritt** (die Pause zählt ab der letzten Änderung des Schritts).
//! So wird Tippen (Task 25) ein Schritt je Absatz zwischen zwei Pausen, zwei Klicks auf
//! verschiedene Werkzeuge aber zwei Schritte.
//!
//! Der Verlauf gilt nur für die offene Seite: Eine andere Seite öffnen (und eine neue
//! Fassung nach einem Konflikt laden) beginnt mit leerem Verlauf. Rückgängig und
//! Wiederholen gehen über den zentralen Änderungsweg (`OffeneSeite::verlauf_anwenden`),
//! also mit Speichern und Notablage.

use std::time::{Duration, Instant};

use lesepult_kern::seite::Seite;

/// Höchstens so viele Schritte je Seite (Spezifikation: 100 Schritte).
pub const GRENZE: usize = 100;
/// Änderungen gleicher Beschreibung mit weniger Abstand sind ein Schritt.
pub const BUENDEL: Duration = Duration::from_secs(1);

/// Ein Schritt: die Seite vor (bzw. bei `vor`: nach) der Änderung und ihre Beschreibung
/// für „Rückgängig: …“.
#[derive(Debug, Clone, PartialEq)]
pub struct Schritt {
    pub seite: Seite,
    pub text: String,
}

/// Rückgängig- und Wiederholen-Stapel einer Seite (das Neueste zuletzt).
#[derive(Debug, Clone, Default)]
pub struct Verlauf {
    pub zurueck: Vec<Schritt>,
    pub vor: Vec<Schritt>,
    /// Beschreibung und Zeit der letzten Änderung (zum Bündeln).
    letzte: Option<(String, Instant)>,
    /// So viele Schritte wurden je gemerkt.
    gemerkt: u64,
}

impl Verlauf {
    /// Merkt `vorher` (die Seite vor einer Änderung mit der Beschreibung `text` zur Zeit
    /// `jetzt`). Gehört die Änderung zum laufenden Schritt ([`BUENDEL`]), bleibt der
    /// ältere Schnappschuss. Jede neue Änderung leert „Wiederholen“; über [`GRENZE`]
    /// fällt der älteste Schritt weg.
    pub fn merken(&mut self, vorher: Seite, text: &str, jetzt: Instant) {
        self.vor.clear();
        let gebuendelt = self.letzte.as_ref().is_some_and(|(t, zeit)| {
            t == text
                && !self.zurueck.is_empty()
                && jetzt.saturating_duration_since(*zeit) < BUENDEL
        });
        self.letzte = Some((text.to_string(), jetzt));
        if gebuendelt {
            return;
        }
        self.gemerkt += 1;
        self.zurueck.push(Schritt {
            seite: vorher,
            text: text.to_string(),
        });
        if self.zurueck.len() > GRENZE {
            self.zurueck.remove(0);
        }
    }

    /// Die nächste Änderung beginnt einen eigenen Schritt, auch mit gleicher Beschreibung
    /// innerhalb von [`BUENDEL`] (Task 25a: Zeilen einfügen, löschen, Lage ziehen – jedes
    /// Mal ein Schritt).
    pub fn schritt_beenden(&mut self) {
        self.letzte = None;
    }

    /// So viele Schritte wurden je gemerkt (für [`Verlauf::zusammenfassen`]).
    pub fn gemerkt(&self) -> u64 {
        self.gemerkt
    }

    /// Macht aus allen Schritten nach dem Stand `seit` ([`Verlauf::gemerkt`]) einen mit der
    /// Beschreibung `text`. `false`, wenn es keinen gab. Dazwischen darf nichts
    /// zurückgenommen worden sein.
    pub fn zusammenfassen(&mut self, seit: u64, text: &str) -> bool {
        let neue = usize::try_from(self.gemerkt.saturating_sub(seit)).unwrap_or(usize::MAX);
        if neue == 0 {
            return false;
        }
        let erster = self.zurueck.len().saturating_sub(neue);
        self.zurueck.truncate(erster + 1);
        if let Some(s) = self.zurueck.last_mut() {
            s.text = text.to_string();
        }
        self.letzte = None;
        true
    }

    /// Nimmt den letzten Schritt zurück: liefert die Seite davor und legt `jetzt` (die
    /// aktuelle Seite) auf „Wiederholen“. `None`, wenn nichts zurückzunehmen ist.
    pub fn rueckgaengig(&mut self, jetzt: Seite) -> Option<Seite> {
        let s = self.zurueck.pop()?;
        self.vor.push(Schritt {
            seite: jetzt,
            text: s.text.clone(),
        });
        self.letzte = None;
        Some(s.seite)
    }

    /// Gegenstück zu [`Verlauf::rueckgaengig`].
    pub fn wiederholen(&mut self, jetzt: Seite) -> Option<Seite> {
        let s = self.vor.pop()?;
        self.zurueck.push(Schritt {
            seite: jetzt,
            text: s.text.clone(),
        });
        self.letzte = None;
        Some(s.seite)
    }

    /// Die Seite wurde durch eine Fassung von der Platte ersetzt; `jetzt` ist die Seite davor.
    /// Das ist ein eigener Schritt. Was unter „Wiederholen“ stand, wandert darunter und
    /// bleibt so über „Rückgängig“ erreichbar.
    pub fn nachgeladen(&mut self, jetzt: Seite, text: &str) {
        let zurueckgenommen = std::mem::take(&mut self.vor);
        self.zurueck.extend(zurueckgenommen);
        self.zurueck.push(Schritt {
            seite: jetzt,
            text: text.to_string(),
        });
        self.gemerkt += 1;
        let zu_viel = self.zurueck.len().saturating_sub(GRENZE);
        self.zurueck.drain(..zu_viel);
        self.letzte = None;
    }

    /// Beschreibung für „Rückgängig: …“; `None` = nichts zurückzunehmen.
    pub fn rueckgaengig_text(&self) -> Option<&str> {
        self.zurueck.last().map(|s| s.text.as_str())
    }

    /// Beschreibung für „Wiederholen: …“.
    pub fn wiederholen_text(&self) -> Option<&str> {
        self.vor.last().map(|s| s.text.as_str())
    }
}
