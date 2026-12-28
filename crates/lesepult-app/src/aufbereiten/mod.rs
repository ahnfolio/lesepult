//! Bereich „Aufbereiten“: die Einträge der Abschrift bereinigen, ohne die Abschrift zu ändern.
//!
//! Der Ablauf: Antworten und Regeln laden, die Fassung im Hintergrund errechnen, Fragen
//! beantworten. Jede Antwort wirkt sofort, wird gleich gespeichert (ein Schreiber je Projekt)
//! und stößt eine neue Berechnung an. Hat ein anderer Rechner inzwischen geantwortet, kommen
//! die eigenen Antworten zu seinen dazu; wo beide etwas anderes sagen, bleibt seine.

pub mod abkuerzungen;
mod abkuerzungen_ansicht;
pub mod aenderung;
pub mod anzeige;
pub mod fragen;
pub mod haus;
pub mod liste;
pub mod personen;
mod personen_ansicht;
pub mod regeln;
pub mod uebergeben;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use iced::Task;
use iced::widget::image::Handle;
use lesepult_kern::aufbereiten::EintragOrt;
use lesepult_kern::aufbereiten::antworten::{
    Ablage, SeitenAntworten, laden, regeln_lesen, regeln_speichern, seite_lesen as antworten_lesen,
    seite_speichern,
};
use lesepult_kern::aufbereiten::besitzer::Besitzerbestand;
use lesepult_kern::aufbereiten::fassung::{Fassung, berechnen};
use lesepult_kern::aufbereiten::regelwerk::Regelwerk;
use lesepult_kern::aufbereiten::vergleich::FallArt;
use lesepult_kern::bilder::{self, Ausschnitt, ausschnitt};
use lesepult_kern::ort::{Muster, Projekt};
use lesepult_kern::sammeln::eintrag_ids_sichern;
use lesepult_kern::seite::Seite;
use lesepult_kern::speichern::SpeicherFehler;
use lesepult_kern::zusatz::ZusatzId;

use crate::app::{App, Dialog, Message, Tab, Workspace};
use crate::fundstellen::ausschnitte_der_seite;
use crate::projekt::{Leser, ProjektTab, seite_lesen};
use crate::pruefen::OffeneSeite;
use crate::speicherdienst::SpeicherStatus;
use crate::task::{blockierend, blockierend_ergebnis};
use abkuerzungen::{Abkuerzungen, KurzNachricht, KurzZeile};
use aenderung::{
    Aenderung, Datei, Wirkung, abdruck, aus_antwort, gruppen_umbenennen, ki_uebernehmen, vorlaeufig,
};
use fragen::{Punkt, PunktArt, Stelle, Tabelle, Wahl, Zeile, tabelle};
use personen::{Karte, Personen, PersonenNachricht, Quelle, Treffer, Vergleich, Wer};
use regeln::{RegelNachricht, Regelfenster};
use uebergeben::{Uebergabe, UebergabeNachricht};

const VOM_ANDEREN: sprache::Wort = sprache::Wort::neu(
    "Auf einem anderen Rechner wurde inzwischen auch geantwortet. Eure Antworten sind jetzt zusammengeführt.",
    "Someone has meanwhile answered on another computer too. Your answers have now been merged.",
);
const WIDERSPRUCH: sprache::Wort = sprache::Wort::neu(
    "Auf einem anderen Rechner wurde inzwischen etwas anderes geantwortet. Diese Antwort gilt, deine wurde nicht übernommen.",
    "Someone has meanwhile answered differently on another computer. That answer counts; yours was not taken over.",
);
const EINTRAG_ANDERS: sprache::Wort = sprache::Wort::neu(
    "Der Eintrag wurde inzwischen geändert. Bitte beantworte die Frage noch einmal.",
    "The entry has been changed in the meantime. Please answer the question again.",
);
const NOCH_NICHT_GELADEN: sprache::Wort = sprache::Wort::neu(
    "Die Antworten sind noch nicht geladen.",
    "The answers are not loaded yet.",
);
/// Beim Schließen: Eine Antwort ließ sich nicht speichern.
pub const ANTWORT_NICHT_GESPEICHERT: sprache::Wort = sprache::Wort::neu(
    "Nicht geschlossen: Antworten aus „Aufbereiten“ sind nicht gespeichert.",
    "Not closed: answers from “Prepare entries” are not saved.",
);
/// So viele Schritte lassen sich zurücknehmen.
const GRENZE: usize = 200;
/// Höhe der Tabelle, solange sie ihre nicht gemeldet hat.
const FENSTER_HOEHE: f32 = 900.0;
/// So weit über und unter dem Sichtbaren wird schon gezeichnet.
const FENSTER_RAND: f32 = 400.0;
/// So viele Ausschnitte bleiben im Speicher.
const BILDER_MAX: usize = 300;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Ansicht {
    #[default]
    Abkuerzungen,
    /// „Fehlende Angaben“
    Fehlt,
    Personen,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Umfang {
    #[default]
    Alles,
    Ordner(String),
    Seite(String),
}

impl Umfang {
    fn dabei(&self, rel: &str) -> bool {
        match self {
            Umfang::Alles => true,
            Umfang::Ordner(o) => rel.split_once('/').map_or("", |(v, _)| v) == o,
            Umfang::Seite(s) => rel == s,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taste {
    Hoch,
    Runter,
    Ja,
    Nein,
    /// Überspringen.
    Weiter,
}

/// Die gewählte Zeile und ihre Frage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gewaehlt {
    pub ort: EintragOrt,
    pub punkt: Option<String>,
}

#[derive(Debug, Clone)]
pub enum AufbereitenNachricht {
    Ansicht(Ansicht),
    Kurz(KurzNachricht),
    Person(PersonenNachricht),
    Uebergabe(UebergabeNachricht),
    Umfang(Umfang),
    TabelleGescrollt {
        ab: f32,
        hoehe: f32,
        breite: f32,
    },
    StellenGescrollt {
        ab: f32,
        hoehe: f32,
    },
    /// Ausschnitte einer Seite sind da.
    Bilder {
        tab: u64,
        bilder: Vec<(BildOrt, Result<Handle, String>)>,
    },
    Waehlen {
        ort: EintragOrt,
        punkt: Option<String>,
    },
    /// Häkchen an der Stelle `nr` rechts.
    Stelle {
        nr: usize,
        an: bool,
    },
    Antworten {
        ort: EintragOrt,
        punkt: String,
        wahl: Wahl,
    },
    Eingabe(String),
    EingabeFertig,
    Taste(Taste),
    SeiteOeffnen(EintragOrt),
    /// Nach einem gescheiterten Speichern.
    NochmalSpeichern,
    Verwerfen,
    /// Nach einem gescheiterten Laden.
    NochmalLaden,
    /// Projektdatei der Hausgeschichte wählen.
    HausWaehlen,
    HausGewaehlt(u64, Option<PathBuf>),
    HausEntfernen,
    /// Die KI darf in der Hausgeschichte nachsehen (oder nicht mehr).
    KiNachschlagen(bool),
    HausGelesen {
        tab: u64,
        pfad: PathBuf,
        /// Gerade gewählt (sonst: die gemerkte).
        gewaehlt: bool,
        /// Damit das automatische Übergeben einschalten.
        automatisch: bool,
        ergebnis: Result<Arc<Besitzerbestand>, String>,
    },
    Geladen {
        tab: u64,
        ergebnis: Result<Arc<Ablage>, String>,
    },
    Berechnet {
        tab: u64,
        lauf: u64,
        ergebnis: Result<Arc<Tabelle>, String>,
    },
    Geschrieben {
        tab: u64,
        ergebnis: Result<Arc<Geschrieben>, String>,
    },
}

impl AufbereitenNachricht {
    pub(crate) fn hintergrund(&self) -> bool {
        if let AufbereitenNachricht::Uebergabe(u) = self {
            return u.hintergrund();
        }
        matches!(
            self,
            AufbereitenNachricht::Geladen { .. }
                | AufbereitenNachricht::Berechnet { .. }
                | AufbereitenNachricht::Geschrieben { .. }
                | AufbereitenNachricht::Bilder { .. }
                | AufbereitenNachricht::HausGewaehlt(..)
                | AufbereitenNachricht::HausGelesen { .. }
        )
    }
}

fn senden(n: AufbereitenNachricht) -> Message {
    Message::Aufbereiten(n)
}

/// Ein Schritt für Rückgängig.
#[derive(Debug, Clone)]
struct Schritt {
    text: String,
    aenderungen: Vec<Aenderung>,
}

#[derive(Debug, Clone)]
struct Schreiblauf {
    aenderungen: Vec<Aenderung>,
    /// Nummer als Schreiber der Seite selbst, wenn sie ids bekommt.
    fremd: Option<u64>,
}

/// Welcher Ausschnitt: Seite, linker Rand und Höhe der Zeile (als Bits), groß oder klein.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BildOrt {
    rel: String,
    lage: Option<[u64; 2]>,
    gross: bool,
}

/// Zustand des Bereichs in einem Projekt.
#[derive(Debug, Default)]
pub struct Aufbereiten {
    pub umfang: Umfang,
    pub gewaehlt: Option<Gewaehlt>,
    pub eingabe: String,
    abgewaehlt: HashSet<usize>,

    /// Abstand der Tabelle von oben, ihre Höhe und Breite (0: noch nicht gemeldet).
    tabelle_ab: f32,
    tabelle_hoehe: f32,
    tabelle_breite: f32,
    /// Die Wahl hat gewechselt und soll zu sehen sein.
    zur_wahl: bool,
    stellen_ab: f32,
    stellen_hoehe: f32,
    bilder: HashMap<BildOrt, Result<Handle, String>>,
    bilder_laden: bool,

    /// Wurde der Bereich in dieser Sitzung geöffnet?
    aktiv: bool,
    haus: haus::Hausdatei,
    uebergabe: Uebergabe,
    pub kurz: Abkuerzungen,
    personen: Personen,
    ablage: Option<Ablage>,
    laedt: bool,
    /// Zählt Antworten; ein Laden, das davor begann, ist überholt.
    antworten_nr: u64,
    geladen_ab: u64,
    pub ladefehler: Option<String>,

    bestand: Arc<BTreeMap<String, Seite>>,
    bestand_nr: Option<u64>,
    fassung: Option<Fassung>,
    tabelle: Vec<Zeile>,
    stellen: BTreeMap<String, Vec<Stelle>>,
    lauf: u64,
    rechnet: bool,
    veraltet: bool,

    ausstehend: Vec<Aenderung>,
    schreibt: Option<Schreiblauf>,
    pub schreibfehler: Option<String>,
    rueck: Vec<Schritt>,
    vor: Vec<Schritt>,
}

impl Aufbereiten {
    /// Die Zeilen der Tabelle im gewählten Umfang.
    pub fn zeilen(&self) -> Vec<&Zeile> {
        self.gezeigt().collect()
    }

    fn gezeigt(&self) -> impl Iterator<Item = &Zeile> {
        self.im_umfang().filter(|z| z.offen())
    }

    fn im_umfang(&self) -> impl Iterator<Item = &Zeile> {
        self.tabelle
            .iter()
            .filter(|z| self.umfang.dabei(&z.ort.rel))
    }

    /// (Einträge mit fehlenden Angaben, alle Einträge) im gewählten Umfang.
    pub fn zahlen(&self) -> (usize, usize) {
        self.im_umfang()
            .fold((0, 0), |(o, a), z| (o + usize::from(z.offen()), a + 1))
    }

    /// Fehlende Angaben der Seite; `None`, solange nichts errechnet ist.
    pub fn fragen_der_seite(&self, rel: &str) -> Option<usize> {
        self.fassung.as_ref()?;
        Some(
            self.tabelle
                .iter()
                .filter(|z| z.ort.rel == rel)
                .flat_map(|z| &z.punkte)
                .filter(|p| p.fehlt())
                .count(),
        )
    }

    /// Alle Abkürzungen, offene zuerst.
    pub fn abkuerzungen(&self) -> &[KurzZeile] {
        &self.kurz.zeilen
    }

    pub fn ansicht(&self) -> Ansicht {
        self.personen.ansicht
    }

    /// Karten eines Abschnitts von „Personen“ im gewählten Umfang.
    pub fn karten(&self, art: FallArt) -> Vec<&Karte> {
        self.personen.karten(art, &self.umfang).collect()
    }

    /// Karten, die links gezeichnet werden.
    pub fn karten_im_fenster(&self) -> Vec<&Karte> {
        personen_ansicht::abschnitte(self)
            .into_iter()
            .flat_map(|(_, k)| k)
            .filter(|k| k.2)
            .map(|k| k.0)
            .collect()
    }

    /// Was in „Personen“ rechts gegenübersteht.
    pub fn vergleich(&self) -> Option<&Vergleich> {
        self.personen.vergleich.as_ref()
    }

    /// Treffer bei „Selbst zusammenführen“, die gewählten zuerst.
    pub fn treffer(&self) -> &[Treffer] {
        self.personen.selbst.as_ref().map_or(&[], |s| &s.treffer)
    }

    fn personen_auffrischen(&mut self) {
        if let (Some(fassung), Some(ablage)) = (&self.fassung, &self.ablage) {
            let q = Quelle {
                fassung,
                regeln: &ablage.regeln,
                haus: self.haus.bestand.as_deref(),
            };
            self.personen.auffrischen(&q, &self.umfang);
        }
    }

    pub fn fassung(&self) -> Option<&Fassung> {
        self.fassung.as_ref()
    }

    /// Wird zum ersten Mal geladen oder errechnet?
    pub fn wartet(&self) -> bool {
        self.fassung.is_none() && self.ladefehler.is_none()
    }

    fn zeile(&self, ort: &EintragOrt) -> Option<&Zeile> {
        self.tabelle.iter().find(|z| z.ort == *ort)
    }

    /// Die gewählte Zeile und ihre Frage.
    pub fn auswahl(&self) -> Option<(&Zeile, Option<&Punkt>)> {
        let g = self.gewaehlt.as_ref()?;
        let z = self.zeile(&g.ort)?;
        let p = g
            .punkt
            .as_ref()
            .and_then(|s| z.punkte.iter().find(|p| p.schluessel == *s));
        Some((z, p))
    }

    /// Alle Stellen der gewählten Frage, je mit Häkchen; die des gewählten Eintrags zuerst.
    pub fn stellen(&self) -> Vec<(usize, &Stelle, bool)> {
        let Some((z, Some(p))) = self.auswahl() else {
            return Vec::new();
        };
        let mut v: Vec<_> = self
            .stellen_von(&p.schluessel)
            .iter()
            .enumerate()
            .map(|(i, s)| (i, s, !self.abgewaehlt.contains(&i)))
            .collect();
        v.sort_by_key(|(_, s, _)| s.eintrag != z.ort);
        v
    }

    fn stellen_von(&self, schluessel: &str) -> &[Stelle] {
        self.stellen.get(schluessel).map_or(&[], Vec::as_slice)
    }

    /// Was beim Schließen noch zu schreiben ist.
    pub(crate) fn ausstehend(&self) -> Option<String> {
        let geschrieben = self.schreibt.iter().flat_map(|s| &s.aenderungen);
        let alle = || self.ausstehend.iter().chain(geschrieben.clone());
        let ids = |a: &&Aenderung| matches!(a, Aenderung::Id { .. });
        let n = alle().filter(|a| !ids(a)).count();
        // Läuft nur noch das Vergeben von ids, ist trotzdem etwas zu tun.
        let n = n.max(usize::from(alle().next().is_some()));
        match n {
            0 => None,
            1 => Some(tr!("1 Antwort wird gespeichert", "1 answer is being saved").into()),
            n => Some(trf!(
                "{n} Antworten werden gespeichert",
                "{n} answers are being saved"
            )),
        }
    }

    /// Was beim Schließen noch zu übergeben ist.
    pub(crate) fn uebergibt(&self) -> Option<&'static str> {
        self.uebergabe.ausstehend()
    }

    pub(crate) fn gescheitert(&self) -> bool {
        self.schreibfehler.is_some()
    }

    pub fn rueckgaengig_text(&self) -> Option<&str> {
        self.rueck.last().map(|s| s.text.as_str())
    }

    pub fn wiederholen_text(&self) -> Option<&str> {
        self.vor.last().map(|s| s.text.as_str())
    }

    fn waehlen(&mut self, g: Option<Gewaehlt>) {
        let punkt = |g: &Option<Gewaehlt>| g.as_ref().and_then(|g| g.punkt.clone());
        if punkt(&self.gewaehlt) != punkt(&g) {
            self.abgewaehlt.clear();
            self.stellen_ab = 0.0;
        }
        let neu = self.gewaehlt != g;
        self.gewaehlt = g;
        if neu {
            // Ein Ausschnitt, der fehlte, bekommt eine neue Gelegenheit.
            self.bilder.retain(|_, b| b.is_ok());
            self.eingabe = self
                .auswahl()
                .and_then(|(_, p)| p)
                .filter(|p| self.stellen_von(&p.schluessel).len() < 2)
                .and_then(vorschlag)
                .map_or(String::new(), |v| v.0);
        }
    }

    /// Wählt die nächste Zeile mit offener Frage nach (`schritt` 1) oder vor (-1) der Zeile
    /// `ab` der ganzen Tabelle, am Ende von vorn.
    fn springen(&mut self, ab: Option<usize>, schritt: isize) {
        let n = self.tabelle.len() as isize;
        let start = match ab {
            Some(i) => i as isize,
            None if schritt > 0 => -1,
            None => n,
        };
        let ziel = (1..=n)
            .map(|k| (start + schritt * k).rem_euclid(n) as usize)
            .find(|&i| {
                let z = &self.tabelle[i];
                self.umfang.dabei(&z.ort.rel) && z.offen()
            })
            .map(|i| {
                let z = &self.tabelle[i];
                Gewaehlt {
                    ort: z.ort.clone(),
                    punkt: z
                        .punkte
                        .iter()
                        .find(|p| p.fehlt())
                        .map(|p| p.schluessel.clone()),
                }
            });
        self.waehlen(ziel);
        self.zur_wahl = true;
    }

    /// Von welcher bis zu welcher der gezeigten Zeilen gezeichnet wird.
    pub fn im_fenster(&self) -> (usize, usize) {
        let hoehe = if self.tabelle_hoehe > 0.0 {
            self.tabelle_hoehe
        } else {
            FENSTER_HOEHE
        };
        let (oben, unten) = (
            self.tabelle_ab - FENSTER_RAND,
            self.tabelle_ab + hoehe + FENSTER_RAND,
        );
        let (mut von, mut bis, mut y, mut n) = (None, 0, 0.0, 0);
        for z in self.gezeigt() {
            let h = liste::zeilen_hoehe(z, self.tabelle_breite);
            if y + h >= oben && y <= unten {
                von.get_or_insert(n);
                bis = n + 1;
            }
            y += h;
            n += 1;
        }
        // Weiter unten als das Ende (die Liste ist kürzer geworden): das Ende.
        match von {
            Some(v) => (v, bis),
            None => (n.saturating_sub(20), n),
        }
    }

    /// Wohin die Tabelle rollen muss, damit die gewählte Zeile zu sehen ist.
    fn ziel_der_wahl(&self) -> Option<f32> {
        let g = self.gewaehlt.as_ref()?;
        let mut y = 0.0;
        for z in self.gezeigt() {
            let h = liste::zeilen_hoehe(z, self.tabelle_breite);
            if z.ort == g.ort {
                let hoehe = if self.tabelle_hoehe > 0.0 {
                    self.tabelle_hoehe
                } else {
                    FENSTER_HOEHE
                };
                let sichtbar = y >= self.tabelle_ab && y + h <= self.tabelle_ab + hoehe;
                return (!sichtbar).then(|| (y - (hoehe - h) / 2.0).max(0.0));
            }
            y += h;
        }
        None
    }

    /// Von welcher bis zu welcher der `n` Stellen rechts gezeichnet wird.
    fn stellen_fenster(&self, n: usize) -> (usize, usize) {
        let von = (self.stellen_ab / liste::STELLE_HOEHE) as usize;
        let anzahl = (self.stellen_hoehe.max(FENSTER_HOEHE) / liste::STELLE_HOEHE) as usize + 2;
        let von = von.min(n.saturating_sub(1));
        (von, (von + anzahl).min(n))
    }

    /// Stellen unter dem sichtbaren Teil der Liste rechts.
    fn weitere_stellen(&self, n: usize) -> usize {
        if self.stellen_hoehe <= 0.0 {
            return 0;
        }
        let bis = (self.stellen_ab + self.stellen_hoehe + 8.0) / liste::STELLE_HOEHE;
        n.saturating_sub(bis as usize)
    }

    /// Ausschnitte im Speicher: (geladen, gescheitert).
    pub fn ausschnitte(&self) -> (usize, usize) {
        let gut = self.bilder.values().filter(|b| b.is_ok()).count();
        (gut, self.bilder.len() - gut)
    }

    fn bild(
        &self,
        rel: &str,
        lage: Option<[f64; 2]>,
        gross: bool,
    ) -> Option<&Result<Handle, String>> {
        self.bilder.get(&bild_ort(rel, lage, gross))
    }

    fn stelle_der_wahl(&self) -> Option<usize> {
        let g = self.gewaehlt.as_ref()?;
        self.tabelle.iter().position(|z| z.ort == g.ort)
    }

    /// Hat die Wahl keine Zeile oder Frage mehr, die sichtbar ist, kommt die nächste.
    fn wahl_pruefen(&mut self) {
        let gut = match (&self.gewaehlt, self.auswahl()) {
            (Some(g), Some((z, p))) => {
                self.umfang.dabei(&z.ort.rel) && (g.punkt.is_none() || p.is_some()) && z.offen()
            }
            _ => false,
        };
        if !gut {
            let ab = self.stelle_der_wahl().and_then(|i| i.checked_sub(1));
            self.springen(ab, 1);
        }
    }

    /// Nimmt eine beantwortete Frage sofort aus der Tabelle.
    fn punkt_erledigt(&mut self, schluessel: &str, orte: &HashSet<EintragOrt>) {
        for z in &mut self.tabelle {
            if orte.contains(&z.ort) {
                z.punkte.retain(|p| p.schluessel != schluessel);
            }
        }
    }

    /// Wendet einen neuen Schritt an, der sich rückgängig machen lässt.
    fn schritt(&mut self, text: String, aenderungen: Vec<Aenderung>) {
        self.rueck.push(Schritt {
            text,
            aenderungen: aenderungen.clone(),
        });
        if self.rueck.len() > GRENZE {
            self.rueck.remove(0);
        }
        self.vor.clear();
        self.anwenden(aenderungen);
    }

    /// Wendet Schritte im Speicher an und stellt sie zum Schreiben an; wahr, wenn einer dem
    /// widerspricht, was inzwischen gilt.
    fn anwenden(&mut self, aenderungen: Vec<Aenderung>) -> bool {
        let Some(ablage) = self.ablage.as_mut() else {
            return false;
        };
        let mut widerspruch = false;
        for a in aenderungen {
            match a.auf_ablage(ablage) {
                Wirkung::Getan => self.ausstehend.push(a),
                Wirkung::SchonSo => {}
                Wirkung::Widerspruch => widerspruch = true,
            }
        }
        self.antworten_nr += 1;
        self.veraltet = true;
        widerspruch
    }

    /// Einträge ließen sich nicht wiederfinden: Antworten über ihre Personen gelten nicht.
    fn gruppen_verwerfen(&mut self, rel: &str, ids: &[String]) {
        let (weg, bleibt) = std::mem::take(&mut self.ausstehend)
            .into_iter()
            .partition::<Vec<_>, _>(|a| a.nennt(rel, ids));
        self.ausstehend = bleibt;
        if let Some(ablage) = &mut self.ablage {
            for a in weg.iter().rev() {
                a.umgekehrt().auf_regeln(&mut ablage.regeln);
            }
        }
        let gilt = |s: &Schritt| !s.aenderungen.iter().any(|a| a.nennt(rel, ids));
        self.rueck.retain(gilt);
        self.vor.retain(gilt);
        self.veraltet = true;
    }

    fn umbenennen(&mut self, rel: &str, ids: &[(String, String)]) {
        let schritte = self.rueck.iter_mut().chain(&mut self.vor);
        for a in schritte
            .flat_map(|s| &mut s.aenderungen)
            .chain(&mut self.ausstehend)
        {
            a.umbenennen(rel, ids);
        }
        if let Some(a) = &mut self.ablage {
            gruppen_umbenennen(&mut a.regeln.gruppen, rel, ids);
        }
        self.personen.umbenennen(rel, ids);
        self.kurz.umbenennen(rel, ids);
        if let Some(f) = &mut self.fassung {
            f.umbenennen(rel, ids);
        }
        let orte = self
            .tabelle
            .iter_mut()
            .map(|z| &mut z.ort)
            .chain(self.stellen.values_mut().flatten().map(|s| &mut s.eintrag))
            .chain(self.gewaehlt.as_mut().map(|g| &mut g.ort));
        for o in orte.filter(|o| o.rel == rel) {
            if let Some((_, neu)) = ids.iter().find(|(alt, _)| *alt == o.id) {
                o.id = neu.clone();
            }
        }
    }
}

fn bild_ort(rel: &str, lage: Option<[f64; 2]>, gross: bool) -> BildOrt {
    BildOrt {
        rel: rel.to_owned(),
        lage: lage.map(|l| l.map(f64::to_bits)),
        gross,
    }
}

/// Der eine Wert, den eine Frage nahelegt, und die Antwort, die ihn bestätigt.
fn vorschlag(p: &Punkt) -> Option<(String, Wahl)> {
    if let Some(ki) = &p.ki {
        let wert = match p.art {
            PunktArt::Datum => fragen::datum_lang(&ki.vorschlag.wert),
            _ => ki.vorschlag.wert.clone(),
        };
        return Some((wert, Wahl::Ja));
    }
    if let PunktArt::Haus { moeglich } = &p.art
        && p.knoepfe.iter().any(|k| k.wahl == Wahl::Ja)
    {
        return Some((moeglich.first()?.clone(), Wahl::Ja));
    }
    let mut werte = p.knoepfe.iter().filter_map(|k| match &k.wahl {
        Wahl::Wert(w) => Some(w),
        _ => None,
    });
    let eins = werte.next()?;
    werte
        .next()
        .is_none()
        .then(|| (eins.clone(), Wahl::Wert(eins.clone())))
}

/// Schneidet die Zeile bei `lage` (links, Höhe) aus: klein nur sie, groß mit den Nachbarn.
fn zeile_ausschneiden(
    bild: &::image::RgbaImage,
    (lage, gross): (Option<[f64; 2]>, bool),
    abstand: f64,
) -> Result<Handle, String> {
    let [x, y] = lage.ok_or(tr!(
        "Die Zeile hat keine Lage im Foto.",
        "The line has no position in the photo."
    ))?;
    let halb = abstand * if gross { 2.2 } else { 0.95 };
    let verhaeltnis = liste::SEITENVERHAELTNIS[usize::from(gross)];
    // `ausschnitt` gibt an jeder Seite noch 0,004 dazu.
    let breite = (2.0 * halb + 0.008) * verhaeltnis * f64::from(bild.height())
        / f64::from(bild.width())
        - 0.008;
    let links = (x - 0.015).min(1.0 - breite).max(0.0);
    let rechts = (links + breite).min(1.0);
    let kasten = [links, (y - halb).max(0.0), rechts, (y + halb).min(1.0)];
    let a = Ausschnitt::Kasten {
        kasten,
        umriss: None,
    };
    let mut c = ausschnitt(bild, &a, if gross { 400 } else { 144 });
    if c.width() == 0 || c.height() == 0 {
        return Err(tr!("Der Ausschnitt ist leer.", "The detail is empty.").into());
    }
    // Die Zeile gelb wie mit dem Textmarker, das Übrige etwas dunkler.
    let (w, h) = c.dimensions();
    let hoehe = kasten[3] - kasten[1];
    for (_, py, p) in c.enumerate_pixels_mut() {
        let hier = kasten[1] + hoehe * (f64::from(py) + 0.5) / f64::from(h);
        let farbe = if (hier - y).abs() <= 0.55 * abstand {
            [1.0, 0.95, 0.76]
        } else {
            [0.92, 0.91, 0.88]
        };
        for (k, f) in farbe.into_iter().enumerate() {
            p.0[k] = (f32::from(p.0[k]) * f) as u8;
        }
    }
    Ok(Handle::from_rgba(w, h, c.into_raw()))
}

/// Inhalt einer Datei unter `_aufbereitung`.
#[derive(Debug, Clone)]
enum Inhalt {
    Seite(SeitenAntworten),
    Regeln(Box<Regelwerk>),
}

impl Inhalt {
    fn anwenden(&mut self, a: &Aenderung) -> Wirkung {
        match self {
            Inhalt::Seite(s) => a.auf_seite(s),
            Inhalt::Regeln(r) => a.auf_regeln(r),
        }
    }
}

/// Ergebnis des Schreibens.
#[derive(Debug, Clone)]
pub struct Geschrieben {
    datei: Datei,
    inhalt: Inhalt,
    stand: Option<String>,
    /// Ein anderer hatte die Datei inzwischen geändert.
    fremd: bool,
    widerspruch: bool,
    /// Einträge, die nicht mehr so dastehen wie beim Antworten.
    verworfen: Vec<String>,
    ids: Option<NeueIds>,
}

/// Die Seite, nachdem ihre Einträge ids bekommen haben.
#[derive(Debug, Clone)]
struct NeueIds {
    seite: Seite,
    vorher: String,
    nachher: String,
    ids: Vec<(String, String)>,
}

struct Auftrag {
    projekt: Projekt,
    datei: Datei,
    inhalt: Inhalt,
    stand: Option<String>,
    aenderungen: Vec<Aenderung>,
    /// Pfad der Seite, wenn Einträge erst eine id brauchen.
    seite: Option<PathBuf>,
    frist: Duration,
    zeit: String,
    leser: Leser,
    vorgabe: Regelwerk,
}

/// Gibt den Einträgen ids und findet die gemeinten darunter wieder.
fn ids_holen(
    a: &mut Auftrag,
    rel: &str,
    pfad: &std::path::Path,
) -> Result<(NeueIds, Vec<String>), String> {
    let lesen = || seite_lesen(pfad, a.frist, a.leser.clone());
    let (_, vorher) = lesen()?;
    eintrag_ids_sichern(&a.projekt, rel, a.frist, &a.zeit).map_err(|e| e.to_string())?;
    let (seite, nachher) = lesen()?;
    let mut ids = Vec::new();
    let mut fehlt = Vec::new();
    for x in &a.aenderungen {
        let Some((eintrag, wie)) = x.ohne_id() else {
            continue;
        };
        let i = vorlaeufig(eintrag).filter(|&i| abdruck(&seite, i).as_ref() == Some(wie));
        let id = i.and_then(|i| {
            seite
                .doc()
                .get("eintraege")?
                .get(i)?
                .get("id")?
                .as_str()
                .map(str::to_owned)
        });
        match id {
            Some(id) => ids.push((eintrag.to_owned(), id)),
            None => fehlt.push(eintrag.to_owned()),
        }
    }
    // Was nicht wiederzufinden ist, kommt auch nicht in die Datei.
    if let Inhalt::Seite(s) = &mut a.inhalt {
        s.antworten.retain(|x| !fehlt.contains(&x.eintrag));
        for x in &mut s.antworten {
            if let Some((_, neu)) = ids.iter().find(|(alt, _)| *alt == x.eintrag) {
                x.eintrag = neu.clone();
            }
        }
    }
    a.aenderungen.retain(|x| match x {
        Aenderung::Antwort { eintrag, .. } => !fehlt.contains(eintrag),
        Aenderung::Id { .. } => false,
        _ => true,
    });
    for x in &mut a.aenderungen {
        x.umbenennen(rel, &ids);
    }
    let neu = NeueIds {
        seite,
        vorher,
        nachher,
        ids,
    };
    Ok((neu, fehlt))
}

/// Schreibt eine Datei; hat ein anderer sie geändert, werden die eigenen Schritte auf seinen
/// Stand angewandt.
fn schreiben(mut a: Auftrag) -> Result<Geschrieben, String> {
    let mut ids = None;
    let mut verworfen = Vec::new();
    if let (Datei::Seite(rel), Some(pfad)) = (a.datei.clone(), a.seite.take()) {
        let (neu, fehlt) = ids_holen(&mut a, &rel, &pfad)?;
        ids = Some(neu);
        verworfen = fehlt;
    }
    let mut aus = Geschrieben {
        datei: a.datei,
        inhalt: a.inhalt,
        stand: a.stand,
        fremd: false,
        widerspruch: false,
        verworfen,
        ids,
    };
    let mut zu_tun = !a.aenderungen.is_empty();
    for _ in 0..4 {
        if !zu_tun {
            return Ok(aus);
        }
        let erwartet = aus.stand.as_deref();
        let r = match (&aus.datei, &aus.inhalt) {
            (Datei::Seite(rel), Inhalt::Seite(s)) => {
                seite_speichern(&a.projekt, rel, s, erwartet, &a.zeit)
            }
            (_, Inhalt::Regeln(r)) => regeln_speichern(&a.projekt, r, erwartet, &a.zeit),
            (Datei::Regeln, Inhalt::Seite(_)) => {
                return Err(tr!("Interner Fehler", "Internal error").into());
            }
        };
        match r {
            Ok(stand) => {
                aus.stand = Some(stand);
                return Ok(aus);
            }
            Err(SpeicherFehler::Konflikt { .. }) => {}
            Err(e) => return Err(e.to_string()),
        }
        let text = |e: lesepult_kern::datei::Lesefehler| e.to_string();
        (aus.inhalt, aus.stand) = match &aus.datei {
            Datei::Seite(rel) => match antworten_lesen(&a.projekt, rel, a.frist).map_err(text)? {
                Some((s, st)) => (Inhalt::Seite(s), Some(st)),
                None => (Inhalt::Seite(SeitenAntworten::default()), None),
            },
            Datei::Regeln => match regeln_lesen(&a.projekt, a.frist).map_err(text)? {
                Some((r, st)) => (Inhalt::Regeln(Box::new(r)), Some(st)),
                None => (Inhalt::Regeln(Box::new(a.vorgabe.clone())), None),
            },
        };
        aus.fremd = true;
        aus.widerspruch = false;
        zu_tun = false;
        for x in &a.aenderungen {
            match aus.inhalt.anwenden(x) {
                Wirkung::Getan => zu_tun = true,
                Wirkung::SchonSo => {}
                Wirkung::Widerspruch => aus.widerspruch = true,
            }
        }
    }
    Err(tr!(
        "Die Datei wird gerade ständig von anderswo geändert.",
        "The file is constantly being changed from elsewhere."
    )
    .into())
}

pub(crate) fn vorgabe(p: &Projekt) -> Regelwerk {
    match p.muster {
        Muster::Dickert => Regelwerk::vorgabe_zellingen(),
        Muster::Frei => Regelwerk::vorgabe(),
    }
}

/// Übernimmt die neuen ids der Einträge in die offene Seite und ihren Verlauf, ohne dass sie
/// als geändert gilt.
fn ids_uebernehmen(o: &mut OffeneSeite, neu: &NeueIds) {
    let liste = |s: &Seite| {
        s.doc()
            .get("eintraege")
            .and_then(|e| e.as_array())
            .map_or(0, Vec::len)
    };
    let id = |s: &Seite, i: usize| {
        let e = s.doc().get("eintraege")?.get(i)?;
        Some(e.get("id")?.as_str()?.to_owned())
    };
    let (hier, dort) = (liste(&o.seite), liste(&neu.seite));
    let mut paare = Vec::new();
    for i in 0..hier {
        let wie = abdruck(&o.seite, i);
        let j = if abdruck(&neu.seite, i) == wie || hier == dort {
            Some(i)
        } else {
            (0..dort).find(|&j| abdruck(&neu.seite, j) == wie)
        };
        if let (Some(alt), Some(neu)) = (id(&o.seite, i), j.and_then(|j| id(&neu.seite, j))) {
            paare.push((alt, neu));
        }
    }
    let seiten = std::iter::once(&mut o.seite).chain(
        o.verlauf
            .zurueck
            .iter_mut()
            .chain(&mut o.verlauf.vor)
            .map(|s| &mut s.seite),
    );
    for s in seiten {
        let eintraege = s
            .doc_mut()
            .get_mut("eintraege")
            .and_then(|e| e.as_array_mut());
        for e in eintraege.into_iter().flatten() {
            let Some(neu) = e
                .get("id")
                .and_then(|i| i.as_str())
                .and_then(|i| paare.iter().find(|(alt, _)| alt == i))
                .map(|(_, neu)| neu.clone())
            else {
                continue;
            };
            e["id"] = neu.into();
        }
    }
    if o.stand.as_deref() == Some(neu.vorher.as_str()) {
        o.stand = Some(neu.nachher.clone());
    }
}

impl Workspace {
    /// Die Bereiche, die es in diesem Projekt gibt.
    pub fn fuer(p: &ProjektTab) -> Vec<Workspace> {
        let eintraege = p.projekt.zusaetze_ein().ein.contains(&ZusatzId::Eintraege);
        Workspace::ALLE
            .into_iter()
            .filter(|w| *w != Workspace::Aufbereiten || eintraege)
            .collect()
    }

    /// Zeigt der Bereich die offene Seite?
    pub fn mit_seite(self) -> bool {
        matches!(self, Workspace::Abschreiben | Workspace::Pruefen)
    }
}

impl App {
    fn aufbereiten_mut(&mut self, tab: u64) -> Option<&mut Aufbereiten> {
        self.tab_mit_id(tab).map(|t| &mut t.aufbereiten)
    }

    /// Der Bereich wird geöffnet: Antworten laden, auch solche von anderen Rechnern.
    pub(crate) fn aufbereiten_oeffnen(&mut self, tab: u64) -> Task<Message> {
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        t.aufbereiten.aktiv = true;
        if t.aufbereiten.laedt || t.aufbereiten.ausstehend().is_some() {
            return Task::none();
        }
        let antworten = self.antworten_laden(tab);
        let kennungen = self.kennungen_holen(tab);
        Task::batch([antworten, kennungen, self.haus_neu_lesen(tab)])
    }

    /// Können geänderte Antworten jetzt geladen werden? Sonst später noch einmal.
    pub(crate) fn antworten_ladbar(tab: &ProjektTab) -> bool {
        let a = &tab.aufbereiten;
        !a.laedt && a.ausstehend().is_none() && a.schreibfehler.is_none()
    }

    /// Lädt Antworten, Regeln und Vorschläge neu, falls der Bereich schon offen war.
    pub(crate) fn antworten_nachladen(&mut self, tab: u64) -> Task<Message> {
        match self.tab_mit_id(tab) {
            Some(t) if t.aufbereiten.aktiv => self.antworten_laden(tab),
            _ => Task::none(),
        }
    }

    fn antworten_laden(&mut self, tab: u64) -> Task<Message> {
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let a = &mut t.aufbereiten;
        a.laedt = true;
        a.geladen_ab = a.antworten_nr;
        a.ladefehler = None;
        let (p, frist) = (t.projekt.clone(), t.frist);
        Task::perform(
            blockierend_ergebnis(move || {
                laden(&p, vorgabe(&p), frist)
                    .map(Arc::new)
                    .map_err(|e| e.to_string())
            }),
            move |ergebnis| senden(AufbereitenNachricht::Geladen { tab, ergebnis }),
        )
    }

    /// Nach jeder Nachricht: was als Nächstes im Hintergrund zu tun ist.
    pub(crate) fn aufbereiten_abgleichen(&mut self) -> Task<Message> {
        let projekte: Vec<u64> = self
            .tabs
            .iter()
            .filter_map(|t| match t {
                Tab::Projekt(p) => Some(p.id),
                _ => None,
            })
            .collect();
        let mut alle: Vec<Task<Message>> = projekte
            .into_iter()
            .map(|tab| {
                self.uebergabe_einstellung(tab);
                self.haus_abgleichen(tab)
            })
            .collect();
        let ids: Vec<u64> = self
            .tabs
            .iter()
            .filter_map(|t| match t {
                Tab::Projekt(p) if p.aufbereiten.aktiv => Some(p.id),
                _ => None,
            })
            .collect();
        let jetzt = self.uhr.stempel();
        for tab in ids {
            if let Some(a) = self.aufbereiten_mut(tab) {
                a.haus.zeit_auffrischen(&jetzt);
                a.uebergabe.zeit_auffrischen(&jetzt);
            }
            alle.push(self.antworten_schreiben(tab));
            alle.push(self.neu_berechnen(tab));
            alle.push(self.uebergabe_abgleichen(tab));
        }
        let sichtbar = (!self.datei_offen)
            .then(|| self.projekt())
            .flatten()
            .filter(|t| t.workspace == Workspace::Aufbereiten)
            .map(|t| t.id);
        let gewechselt = std::mem::replace(&mut self.aufbereiten_sichtbar, sichtbar) != sichtbar;
        if let Some(tab) = sichtbar {
            alle.push(self.tabelle_rollen(tab, gewechselt));
            alle.push(self.ausschnitte_laden(tab));
        }
        Task::batch(alle)
    }

    /// Die gewählte Zeile ins Bild; `immer`: die Tabelle ist gerade erst zu sehen und steht
    /// noch nicht, wo sie stand.
    fn tabelle_rollen(&mut self, tab: u64, immer: bool) -> Task<Message> {
        let Some(a) = self.aufbereiten_mut(tab) else {
            return Task::none();
        };
        let ziel = std::mem::take(&mut a.zur_wahl)
            .then(|| a.ziel_der_wahl())
            .flatten();
        if ziel.is_none() && !immer {
            return Task::none();
        }
        a.tabelle_ab = ziel.unwrap_or(a.tabelle_ab);
        iced::widget::operation::scroll_to(
            liste::TABELLE,
            iced::widget::operation::AbsoluteOffset {
                x: None,
                y: Some(a.tabelle_ab),
            },
        )
    }

    /// Lädt die Ausschnitte, die rechts zu sehen sind und noch fehlen, Seite für Seite.
    fn ausschnitte_laden(&mut self, tab: u64) -> Task<Message> {
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let a = &t.aufbereiten;
        if a.bilder_laden {
            return Task::none();
        }
        let stellen = a.stellen();
        let orte: Vec<(String, Option<[f64; 2]>, bool)> = if a.ansicht() == Ansicht::Personen {
            let spalten = a.vergleich().into_iter().flat_map(|v| &v.spalten);
            spalten
                .filter_map(|s| s.stelle.as_ref())
                .map(|s| {
                    let rel = &s.eintrag.rel;
                    let (_, lage) = liste::zeile_im_foto(t, rel, &s.zeilen, Some(s));
                    (rel.clone(), lage, false)
                })
                .collect()
        } else if a.ansicht() == Ansicht::Abkuerzungen {
            let orte = a.kurz.auswahl().map_or(&[][..], |z| &z.stellen);
            let (von, bis) = a.stellen_fenster(orte.len());
            orte[von..bis]
                .iter()
                .map(|o| {
                    let rel = &o.stelle.eintrag.rel;
                    let (_, lage) = liste::zeile_im_foto(t, rel, &o.stelle.zeilen, Some(&o.stelle));
                    (rel.clone(), lage, false)
                })
                .collect()
        } else if stellen.len() > 1 {
            let (von, bis) = a.stellen_fenster(stellen.len());
            stellen[von..bis]
                .iter()
                .map(|(_, s, _)| {
                    let rel = &s.eintrag.rel;
                    let (_, lage) = liste::zeile_im_foto(t, rel, &s.zeilen, Some(s));
                    (rel.clone(), lage, false)
                })
                .collect()
        } else {
            let Some((z, p)) = a.auswahl() else {
                return Task::none();
            };
            let s = stellen.first().map(|s| s.1);
            let (_, lage) = liste::zeile_im_foto(t, &z.ort.rel, &z.zeilen, s);
            let belege = p.map_or(&[][..], |p| &p.belege);
            let mut orte = vec![(z.ort.rel.clone(), lage, belege.is_empty())];
            orte.extend(belege.iter().take(liste::BELEGE_MAX).map(|(_, s)| {
                let rel = &s.eintrag.rel;
                let (_, lage) = liste::zeile_im_foto(t, rel, &s.zeilen, Some(s));
                (rel.clone(), lage, false)
            }));
            orte
        };
        let fehlt: Vec<_> = orte
            .into_iter()
            .filter(|(rel, lage, gross)| a.bild(rel, *lage, *gross).is_none())
            .filter(|(rel, ..)| !t.bestand.get(rel).is_some_and(bilder::ohne_foto))
            .collect();
        let Some(rel) = fehlt.first().map(|f| f.0.clone()) else {
            return Task::none();
        };
        let Some(seite) = t.bestand.get(&rel).cloned() else {
            return Task::none();
        };
        let mut reihen: Vec<_> = Vec::new();
        for (r, lage, gross) in fehlt {
            let ort = bild_ort(&r, lage, gross);
            if r == rel && !reihen.iter().any(|(o, _)| *o == ort) {
                reihen.push((ort, (lage, gross)));
            }
        }
        let (projekt, frist) = (t.projekt.clone(), t.frist);
        if t.aufbereiten.bilder.len() > BILDER_MAX {
            t.aufbereiten.bilder.clear();
        }
        t.aufbereiten.bilder_laden = true;
        let namen: Vec<BildOrt> = reihen.iter().map(|r| r.0.clone()).collect();
        Task::perform(
            blockierend(move || {
                ausschnitte_der_seite(projekt, seite, reihen, frist, zeile_ausschneiden)
            }),
            move |ergebnis| {
                let bilder = ergebnis.unwrap_or_else(|e| {
                    namen.iter().map(|n| (n.clone(), Err(e.clone()))).collect()
                });
                senden(AufbereitenNachricht::Bilder { tab, bilder })
            },
        )
    }

    /// Fragen und Karten der Tabelle sind fertige Texte: Bei anderer Sprache neu errechnen.
    pub(crate) fn aufbereiten_neu_uebersetzen(&mut self) {
        for t in &mut self.tabs {
            if let Tab::Projekt(p) = t {
                p.aufbereiten.veraltet = true;
            }
        }
    }

    fn neu_berechnen(&mut self, tab: u64) -> Task<Message> {
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let nr = t.bestand_nr();
        let a = &mut t.aufbereiten;
        // Andere Eintragsarten: Rollen und Felder bedeuten vielleicht etwas anderes.
        if let Some(ablage) = &mut a.ablage
            && !Arc::ptr_eq(&ablage.arten, &t.projekt.arten)
        {
            ablage.arten = t.projekt.arten.clone();
            a.veraltet = true;
        }
        if a.bestand_nr != Some(nr) && t.laedt.is_none() {
            a.bestand = Arc::new(t.bestand.clone());
            a.bestand_nr = Some(nr);
            a.veraltet = true;
        }
        let Some(ablage) = a
            .ablage
            .as_ref()
            .filter(|_| a.veraltet && !a.rechnet && a.bestand_nr.is_some())
            // Viele Einträge bekommen gerade ids: erst danach rechnen.
            .filter(|_| !(a.ausstehend.iter()).any(|x| matches!(x, Aenderung::Id { .. })))
        else {
            return Task::none();
        };
        let (bestand, ablage) = (a.bestand.clone(), ablage.clone());
        let haus = a.haus.bestand.clone();
        let kennungen = a.uebergabe.kennungen();
        a.rechnet = true;
        a.veraltet = false;
        a.lauf += 1;
        let lauf = a.lauf;
        Task::perform(
            blockierend(move || {
                let f = berechnen(&bestand, &ablage, haus.as_deref(), None);
                let offene = kennungen.map_or_else(Vec::new, |k| k.offene());
                Arc::new(tabelle(f, &ablage, &offene))
            }),
            move |ergebnis| {
                senden(AufbereitenNachricht::Berechnet {
                    tab,
                    lauf,
                    ergebnis,
                })
            },
        )
    }

    fn antworten_schreiben(&mut self, tab: u64) -> Task<Message> {
        let zeit = self.uhr.stempel();
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let a = &mut t.aufbereiten;
        if a.schreibt.is_some() || a.schreibfehler.is_some() {
            return Task::none();
        }
        // Antworten über Personen erst, wenn alle ihre Einträge ids haben.
        let warten = a.ausstehend.iter().any(|x| !x.ohne_ids().is_empty());
        let datei = a
            .ausstehend
            .iter()
            .map(Aenderung::datei)
            .find(|d| !warten || *d != Datei::Regeln);
        let (Some(datei), Some(ablage)) = (datei, &a.ablage) else {
            return Task::none();
        };
        let braucht_id = a
            .ausstehend
            .iter()
            .any(|x| x.datei() == datei && x.ohne_id().is_some());
        let (inhalt, stand) = match &datei {
            Datei::Seite(rel) => (
                Inhalt::Seite(ablage.seiten.get(rel).cloned().unwrap_or_default()),
                ablage.staende.get(rel).cloned(),
            ),
            Datei::Regeln => (
                Inhalt::Regeln(Box::new(ablage.regeln.clone())),
                ablage.regeln_stand.clone(),
            ),
        };
        let mut seite = None;
        if let (Datei::Seite(rel), true) = (&datei, braucht_id) {
            // Eine geänderte offene Seite wird erst gespeichert; dabei bekommt sie ids.
            if let Some(o) = t.offen.as_ref().filter(|o| o.rel == *rel) {
                if o.unterwegs.is_some() || o.speicher == SpeicherStatus::FrueherLaeuft {
                    return Task::none();
                }
                if o.geaendert {
                    return match o.speicher {
                        SpeicherStatus::Konflikt => Task::none(),
                        _ => self.speichern_starten(tab),
                    };
                }
            }
            seite = t.pfad(rel);
        }
        let (aenderungen, rest) = std::mem::take(&mut t.aufbereiten.ausstehend)
            .into_iter()
            .partition(|x| x.datei() == datei);
        t.aufbereiten.ausstehend = rest;
        let auftrag = Auftrag {
            vorgabe: vorgabe(&t.projekt),
            projekt: t.projekt.clone(),
            datei: datei.clone(),
            inhalt,
            stand,
            aenderungen,
            frist: t.frist,
            zeit,
            leser: t.leser.clone(),
            seite,
        };
        let name = t.notablage_name();
        let mut lauf = Schreiblauf {
            aenderungen: auftrag.aenderungen.clone(),
            fremd: None,
        };
        if let (Datei::Seite(rel), true) = (datei, auftrag.seite.is_some()) {
            lauf.fremd = Some(self.fremd_beginnt(tab, (name, rel)));
        }
        if let Some(a) = self.aufbereiten_mut(tab) {
            a.schreibt = Some(lauf);
        }
        Task::perform(
            blockierend_ergebnis(move || schreiben(auftrag).map(Arc::new)),
            move |ergebnis| senden(AufbereitenNachricht::Geschrieben { tab, ergebnis }),
        )
    }

    fn antworten_geschrieben(&mut self, tab: u64, ergebnis: Result<Arc<Geschrieben>, String>) {
        let Some(lauf) = self.aufbereiten_mut(tab).and_then(|a| a.schreibt.take()) else {
            return;
        };
        if let Some(nr) = lauf.fremd {
            self.fremd_fertig(nr);
        }
        let Some(t) = self.tab_mit_id(tab) else {
            return;
        };
        let a = &mut t.aufbereiten;
        let g = match ergebnis {
            Ok(g) => Arc::unwrap_or_clone(g),
            Err(e) => {
                let mut alle = lauf.aenderungen;
                alle.append(&mut a.ausstehend);
                a.ausstehend = alle;
                a.schreibfehler = Some(e.clone());
                self.melden(
                    trf!(
                        "Deine Antwort ist nicht gespeichert: {e}",
                        "Your answer is not saved: {e}"
                    ),
                    true,
                    Some((
                        tr!("Erneut versuchen", "Try again"),
                        senden(AufbereitenNachricht::NochmalSpeichern),
                    )),
                );
                return;
            }
        };
        let Some(ablage) = a.ablage.as_mut() else {
            return;
        };
        let mut rel_ids = None;
        let datei = g.datei.clone();
        match (g.datei, g.inhalt) {
            (Datei::Seite(rel), Inhalt::Seite(s)) => {
                match g.stand {
                    Some(st) => drop(ablage.staende.insert(rel.clone(), st)),
                    None => drop(ablage.staende.remove(&rel)),
                }
                ablage.seiten.insert(rel.clone(), s);
                rel_ids = g.ids.map(|i| (rel, i));
            }
            (_, Inhalt::Regeln(r)) => {
                ablage.regeln = *r;
                ablage.regeln_stand = g.stand;
            }
            _ => {}
        }
        if let Some((rel, neu)) = &rel_ids {
            a.umbenennen(rel, &neu.ids);
            if !g.verworfen.is_empty() {
                a.gruppen_verwerfen(rel, &g.verworfen);
            }
        }
        // Was seitdem zu dieser Datei beantwortet wurde, kommt wieder dazu; anderes steht schon
        // im Stand und wartet weiter aufs Schreiben.
        let (seitdem, rest) = std::mem::take(&mut a.ausstehend)
            .into_iter()
            .partition(|x| x.datei() == datei);
        a.ausstehend = rest;
        let widerspruch = a.anwenden(seitdem) || g.widerspruch;
        if let Some((rel, neu)) = rel_ids {
            if let Some(o) = t.offen.as_mut().filter(|o| o.rel == rel) {
                ids_uebernehmen(o, &neu);
            }
            t.uebersicht_auffrischen(&rel, &neu.seite);
        }
        if !g.verworfen.is_empty() {
            self.melden(EINTRAG_ANDERS.t(), true, None);
        } else if widerspruch {
            self.melden(WIDERSPRUCH.t(), true, None);
        } else if g.fremd {
            self.melden(VOM_ANDEREN.t(), false, None);
        }
    }

    fn antworten(&mut self, ort: EintragOrt, schluessel: String, wahl: Wahl) -> Task<Message> {
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        let bestand = t.aufbereiten.bestand.clone();
        let a = &mut t.aufbereiten;
        let Some(z) = a.tabelle.iter().position(|z| z.ort == ort) else {
            return Task::none();
        };
        let Some(punkt) = a.tabelle[z]
            .punkte
            .iter()
            .find(|p| p.schluessel == schluessel)
            .cloned()
        else {
            return Task::none();
        };
        let neu = Gewaehlt {
            ort,
            punkt: Some(schluessel.clone()),
        };
        if wahl == Wahl::Eigenes {
            a.waehlen(Some(neu));
            return Task::none();
        }
        if let (PunktArt::Nennung { alt }, Wahl::Nennung(heute)) = (&punkt.art, &wahl) {
            a.punkt_erledigt(&schluessel, &HashSet::from([neu.ort.clone()]));
            a.gewaehlt = None;
            a.springen(z.checked_sub(1), 1);
            return self.nennung_antworten(neu.ort, alt.clone(), heute.clone());
        }
        // Häkchen gelten nur für die Frage, bei der sie rechts stehen.
        if a.gewaehlt.as_ref().and_then(|g| g.punkt.as_ref()) != Some(&schluessel) {
            a.abgewaehlt.clear();
        }
        let Some(ablage) = &a.ablage else {
            self.melden(NOCH_NICHT_GELADEN.t(), false, None);
            return Task::none();
        };
        let alle = a.stellen_von(&schluessel);
        let gemeint: Vec<&Stelle> = alle
            .iter()
            .enumerate()
            .filter(|(i, _)| !a.abgewaehlt.contains(i))
            .map(|(_, s)| s)
            .collect();
        if gemeint.is_empty() {
            self.melden(
                tr!(
                    "Bitte erst mindestens eine Stelle anhaken.",
                    "Please tick at least one place first."
                ),
                false,
                None,
            );
            return Task::none();
        }
        let ganz = gemeint.len() == alle.len();
        let inhalt = |o: &EintragOrt| abdruck(bestand.get(&o.rel)?, vorlaeufig(&o.id)?);
        let ergebnis = match (&punkt.ki, &wahl) {
            (Some(ki), Wahl::Ja) => ki_uebernehmen(ki, &punkt.art, gemeint[0], ablage),
            (Some(ki), Wahl::Nein) => Ok(vec![Aenderung::KiNein {
                rel: gemeint[0].eintrag.rel.clone(),
                vorschlag: ki.vorschlag.clone(),
                nein: true,
            }]),
            _ => aus_antwort(&punkt.art, &gemeint, ganz, &wahl, ablage, &inhalt),
        };
        let aenderungen = match ergebnis {
            Ok(v) if v.is_empty() => return Task::none(),
            Ok(v) => v,
            Err(text) => {
                self.melden(text, false, None);
                return Task::none();
            }
        };
        let orte: HashSet<EintragOrt> = gemeint.iter().map(|s| s.eintrag.clone()).collect();
        a.schritt(trf!("Antwort: {}", "Answer: {}", punkt.text), aenderungen);
        // Nein zur KI beantwortet nichts: Jetzt gilt die Frage der Regeln.
        if let (Some(ki), Wahl::Nein) = (punkt.ki, wahl) {
            let sonst = *ki.sonst;
            let punkte = &mut a.tabelle[z].punkte;
            punkte.retain(|p| p.schluessel != schluessel && p.schluessel != sonst.schluessel);
            punkte.insert(0, sonst.clone());
            a.waehlen(Some(Gewaehlt {
                ort: a.tabelle[z].ort.clone(),
                punkt: Some(sonst.schluessel),
            }));
            return Task::none();
        }
        a.punkt_erledigt(&schluessel, &orte);
        a.abgewaehlt.clear();
        // Erst weitere Fragen derselben Zeile, dann die nächste Zeile.
        a.gewaehlt = None;
        a.springen(z.checked_sub(1), 1);
        Task::none()
    }

    pub(crate) fn aufbereiten_verlauf(&mut self, zurueck: bool) {
        let Some(t) = self.projekt_mut() else {
            return;
        };
        let a = &mut t.aufbereiten;
        let schritt = if zurueck { a.rueck.pop() } else { a.vor.pop() };
        let Some(s) = schritt else {
            return;
        };
        let aenderungen = if zurueck {
            s.aenderungen
                .iter()
                .rev()
                .map(Aenderung::umgekehrt)
                .collect()
        } else {
            s.aenderungen.clone()
        };
        let widerspruch = a.anwenden(aenderungen);
        if zurueck {
            a.vor.push(s);
        } else {
            a.rueck.push(s);
        }
        if widerspruch {
            self.melden(WIDERSPRUCH.t(), true, None);
        }
    }

    /// Eine Antwort in „Personen“.
    fn person_beantworten(&mut self, n: PersonenNachricht) {
        use PersonenNachricht as P;
        let Some(t) = self.projekt_mut() else {
            return;
        };
        let a = &mut t.aufbereiten;
        let (Some(v), Some(ablage)) = (&a.personen.vergleich, &a.ablage) else {
            self.melden(NOCH_NICHT_GELADEN.t(), false, None);
            return;
        };
        let alt = &ablage.regeln.gruppen;
        let titel = v.spalten.first().map_or("", |s| s.person.as_str());
        let mut fertig = true;
        let (was, (weg, dazu)) = match n {
            P::Dieselbe | P::DochDieselbe => {
                let mut v = v.clone();
                if matches!(n, P::DochDieselbe) {
                    for s in &mut v.spalten {
                        s.an = matches!(s.wer, Wer::Nennungen(_));
                    }
                }
                if !v.genug() {
                    return;
                }
                let gewaehlt = a.personen.name.clone().or_else(|| v.vorschlag());
                let name = gewaehlt
                    .map(|(v, n)| (v.trim().to_owned(), n.trim().to_owned()))
                    .filter(|n| !n.0.is_empty() || !n.1.is_empty());
                // Heißen alle so, braucht es keinen gemeinsamen Namen.
                let name = name.filter(|n| v.namen().iter().any(|x| x.0 != n));
                (
                    tr!("dieselbe Person", "same person"),
                    personen::beantworten(&v, true, name, alt, a.haus.bestand.as_deref()),
                )
            }
            P::AlleVerschieden => (
                tr!("verschiedene Personen", "different persons"),
                personen::beantworten(v, false, None, alt, a.haus.bestand.as_deref()),
            ),
            P::Haus { nr, id, ja } => {
                let bestand = a.haus.bestand.as_ref();
                let Some(person) = bestand.and_then(|b| Some(b.verweis(b.person(id)?))) else {
                    return;
                };
                let Some(Wer::Nennungen(wer)) = v.spalten.get(nr).map(|s| &s.wer) else {
                    return;
                };
                fertig = false;
                (
                    tr!("Person der Hausgeschichte", "Person in Hausgeschichte"),
                    personen::haus_beantworten(wer, person, ja, alt, a.haus.bestand.as_deref()),
                )
            }
            _ => return,
        };
        if weg.is_empty() && dazu.is_empty() {
            a.personen.erledigt(&a.umfang);
            a.personen_auffrischen();
            return;
        }
        let text = format!("{titel}: {was}");
        // Einträge ohne id bekommen erst eine.
        let gruppen = Aenderung::Gruppen { weg, dazu };
        let mut aenderungen = Vec::new();
        for o in gruppen.ohne_ids() {
            let inhalt = vorlaeufig(&o.id).and_then(|i| abdruck(a.bestand.get(&o.rel)?, i));
            let Some(abdruck) = inhalt else {
                self.melden(EINTRAG_ANDERS.t(), true, None);
                return;
            };
            aenderungen.push(Aenderung::Id {
                rel: o.rel,
                eintrag: o.id,
                abdruck,
            });
        }
        aenderungen.push(gruppen);
        a.schritt(text, aenderungen);
        if fertig {
            a.personen.erledigt(&a.umfang);
        }
        a.personen_auffrischen();
    }

    fn regel_nachricht(&mut self, n: RegelNachricht) {
        use RegelNachricht as R;
        let Some(t) = self.projekt_mut() else {
            return;
        };
        let a = &mut t.aufbereiten;
        match n {
            R::Oeffnen => {
                let (Some(fassung), Some(ablage)) = (&a.fassung, &a.ablage) else {
                    self.melden(NOCH_NICHT_GELADEN.t(), false, None);
                    return;
                };
                let proben = personen::proben(&Quelle {
                    fassung,
                    regeln: &ablage.regeln,
                    haus: a.haus.bestand.as_deref(),
                });
                a.personen.regeln =
                    Some(Regelfenster::neu(ablage.regeln.vorauswahl.clone(), proben));
                self.dialog = Some(Dialog::Vorauswahl);
            }
            R::Abbrechen => {
                a.personen.regeln = None;
                self.dialog = None;
            }
            R::Speichern => {
                let fenster = a.personen.regeln.take();
                if let (Some(f), Some(ablage)) = (fenster, &a.ablage) {
                    let nachher = f.fertig();
                    if nachher != ablage.regeln.vorauswahl {
                        let neu = vec![Aenderung::Vorauswahl {
                            vorher: Box::new(ablage.regeln.vorauswahl.clone()),
                            nachher: Box::new(nachher),
                        }];
                        a.schritt(
                            tr!("Regeln für die Vorauswahl", "Rules for the preselection").into(),
                            neu,
                        );
                        a.personen_auffrischen();
                    }
                }
                self.dialog = None;
            }
            n => {
                if let Some(f) = &mut a.personen.regeln {
                    f.bedienen(n);
                }
            }
        }
    }

    fn person_nachricht(&mut self, n: PersonenNachricht) {
        use PersonenNachricht as P;
        let n = match n {
            P::Regeln(n) => return self.regel_nachricht(n),
            n => n,
        };
        if matches!(
            n,
            P::Dieselbe | P::DochDieselbe | P::AlleVerschieden | P::Haus { .. }
        ) {
            return self.person_beantworten(n);
        }
        if let Some(t) = self.projekt_mut() {
            let a = &mut t.aufbereiten;
            if a.personen.bedienen(n, &a.umfang) {
                a.personen_auffrischen();
            }
        }
    }

    pub(crate) fn aufbereiten_nachricht(&mut self, n: AufbereitenNachricht) -> Task<Message> {
        use AufbereitenNachricht as N;
        match n {
            N::Geladen { tab, ergebnis } => {
                let Some(a) = self.aufbereiten_mut(tab) else {
                    return Task::none();
                };
                a.laedt = false;
                match ergebnis {
                    // Wer inzwischen geantwortet hat, behält seinen Stand; das Schreiben
                    // bemerkt einen fremden selbst.
                    Ok(_) if a.ablage.is_some() && a.geladen_ab != a.antworten_nr => {}
                    Ok(neu) => {
                        let neu = Arc::unwrap_or_clone(neu);
                        let fehler = neu.fehler.clone();
                        if a.ablage.as_ref() != Some(&neu) {
                            a.ablage = Some(neu);
                            a.veraltet = true;
                        }
                        if let Some(e) = fehler.first() {
                            let mehr = match fehler.len() - 1 {
                                0 => String::new(),
                                n => trf!(" (und {n} weitere)", " (and {n} more)"),
                            };
                            self.melden(
                                trf!(
                                    "Nicht alle Antworten sind geladen: {e}{mehr}",
                                    "Not all answers are loaded: {e}{mehr}"
                                ),
                                true,
                                Some((
                                    tr!("Erneut versuchen", "Try again"),
                                    senden(N::NochmalLaden),
                                )),
                            );
                        }
                    }
                    Err(e) => {
                        if a.ablage.is_none() {
                            a.ladefehler = Some(e.clone());
                        }
                        self.melden(
                            trf!(
                                "Die Antworten sind nicht geladen: {e}",
                                "The answers are not loaded: {e}"
                            ),
                            true,
                            Some((
                                tr!("Erneut versuchen", "Try again"),
                                senden(N::NochmalLaden),
                            )),
                        );
                    }
                }
            }
            N::Berechnet {
                tab,
                lauf,
                ergebnis,
            } => {
                let Some(a) = self
                    .aufbereiten_mut(tab)
                    .filter(|a| a.lauf == lauf && a.rechnet)
                else {
                    return Task::none();
                };
                a.rechnet = false;
                match ergebnis {
                    // Inzwischen kam eine Antwort dazu: gleich noch einmal rechnen.
                    Ok(_) if a.veraltet => {}
                    Ok(neu) => {
                        let neu = Arc::unwrap_or_clone(neu);
                        a.fassung = Some(neu.fassung);
                        a.tabelle = neu.zeilen;
                        if a.stellen != neu.stellen {
                            a.abgewaehlt.clear();
                        }
                        a.stellen = neu.stellen;
                        a.personen.karten = neu.karten;
                        a.kurz.zeilen = neu.abkuerzungen;
                        a.kurz.wahl_pruefen();
                        a.wahl_pruefen();
                        a.personen_auffrischen();
                    }
                    Err(e) => self.melden(e, true, None),
                }
            }
            N::Bilder { tab, bilder } => {
                if let Some(a) = self.aufbereiten_mut(tab) {
                    a.bilder_laden = false;
                    a.bilder.extend(bilder);
                }
            }
            N::HausWaehlen
            | N::HausGewaehlt(..)
            | N::HausEntfernen
            | N::KiNachschlagen(_)
            | N::HausGelesen { .. } => {
                return self.haus_nachricht(n);
            }
            N::Geschrieben { tab, ergebnis } => self.antworten_geschrieben(tab, ergebnis),
            N::NochmalLaden => {
                if let Some(tab) = self.projekt().map(|t| t.id) {
                    return self.aufbereiten_oeffnen(tab);
                }
            }
            N::NochmalSpeichern => {
                if let Some(t) = self.projekt_mut() {
                    t.aufbereiten.schreibfehler = None;
                    self.meldung = None;
                }
            }
            N::Verwerfen => {
                let Some(t) = self.projekt_mut() else {
                    return Task::none();
                };
                let a = &mut t.aufbereiten;
                a.ausstehend.clear();
                a.schreibfehler = None;
                a.rueck.clear();
                a.vor.clear();
                let tab = t.id;
                self.meldung = None;
                return self.aufbereiten_oeffnen(tab);
            }
            N::Uebergabe(u) => return self.uebergabe_nachricht(u),
            N::Antworten { ort, punkt, wahl } => return self.antworten(ort, punkt, wahl),
            N::Kurz(n) => return self.kurz_nachricht(n),
            N::Person(n) => self.person_nachricht(n),
            N::SeiteOeffnen(ort) => {
                let zeile = self
                    .projekt()
                    .and_then(|t| t.aufbereiten.bestand.get(&ort.rel))
                    .and_then(|s| {
                        let e = s.eintraege();
                        let i = vorlaeufig(&ort.id)
                            .or_else(|| e.iter().position(|e| e.id.as_deref() == Some(&ort.id)))?;
                        e.get(i)?.zeilen.first().copied()
                    });
                if let Some(t) = self.projekt_mut() {
                    t.waehlen(&ort.rel);
                }
                return self.zeile_oeffnen(ort.rel, zeile.unwrap_or(-1));
            }
            n => {
                let Some(t) = self.projekt_mut() else {
                    return Task::none();
                };
                let a = &mut t.aufbereiten;
                match n {
                    N::Ansicht(neu) => {
                        a.personen.ansicht = neu;
                        a.stellen_ab = 0.0;
                        a.zur_wahl = true;
                    }
                    N::Umfang(u) => {
                        a.umfang = u;
                        a.personen.liste_ab = 0.0;
                        a.personen_auffrischen();
                        a.tabelle_ab = 0.0;
                        a.wahl_pruefen();
                        a.zur_wahl = true;
                    }
                    N::TabelleGescrollt { ab, hoehe, breite } => {
                        a.tabelle_ab = ab;
                        a.tabelle_hoehe = hoehe;
                        a.tabelle_breite = breite;
                    }
                    N::StellenGescrollt { ab, hoehe } => {
                        a.stellen_ab = ab;
                        a.stellen_hoehe = hoehe;
                    }
                    N::Waehlen { ort, punkt } => a.waehlen(Some(Gewaehlt { ort, punkt })),
                    N::Stelle { nr, an } => {
                        if an {
                            a.abgewaehlt.remove(&nr);
                        } else {
                            a.abgewaehlt.insert(nr);
                        }
                    }
                    N::Eingabe(text) => a.eingabe = text,
                    N::EingabeFertig => {
                        let wahl = Wahl::Wert(a.eingabe.clone());
                        if let Some(Gewaehlt {
                            ort,
                            punkt: Some(punkt),
                        }) = a.gewaehlt.clone()
                        {
                            return self.antworten(ort, punkt, wahl);
                        }
                    }
                    N::Taste(taste) if a.ansicht() == Ansicht::Abkuerzungen => {
                        return self.kurz_taste(taste);
                    }
                    // Über Personen entscheidet nur ein Klick: „ja“ wäre zu schnell gedrückt.
                    N::Taste(taste) if a.ansicht() == Ansicht::Personen => {
                        match taste {
                            Taste::Runter => a.personen.springen(1, None, &a.umfang),
                            Taste::Hoch => a.personen.springen(-1, None, &a.umfang),
                            Taste::Weiter => {
                                a.personen
                                    .bedienen(PersonenNachricht::WeissNicht, &a.umfang);
                            }
                            Taste::Ja | Taste::Nein => return Task::none(),
                        }
                        a.personen_auffrischen();
                    }
                    N::Taste(taste) => match taste {
                        Taste::Runter | Taste::Weiter => a.springen(a.stelle_der_wahl(), 1),
                        Taste::Hoch => a.springen(a.stelle_der_wahl(), -1),
                        Taste::Ja | Taste::Nein => {
                            let wahl = if taste == Taste::Ja {
                                Wahl::Ja
                            } else {
                                Wahl::Nein
                            };
                            let ziel = a.auswahl().and_then(|(z, p)| {
                                let p = p?;
                                p.knoepfe
                                    .iter()
                                    .any(|k| k.wahl == wahl)
                                    .then(|| (z.ort.clone(), p.schluessel.clone()))
                            });
                            if let Some((ort, punkt)) = ziel {
                                return self.antworten(ort, punkt, wahl);
                            }
                        }
                    },
                    _ => {}
                }
            }
        }
        Task::none()
    }
}
