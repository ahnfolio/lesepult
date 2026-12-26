//! Übergabe an die Hausgeschichte (Bild 5 in `docs/superpowers/bilder/aufbereiten`).
//!
//! Der übliche Weg ist der automatische: Ist er eingeschaltet, schreibt Lesepult nach jeder
//! gespeicherten Änderung die Übergabedatei neben die gewählte Projektdatei, kurz gesammelt und
//! im Hintergrund. Der Dialog richtet das ein und speichert sonst eine Datei zum Weitergeben.
//! Übergeben wird nur eine fertig errechnete Fassung, in der jeder Eintrag seine `id` hat.

use std::path::{Path, PathBuf};
use std::time::Duration;

use iced::widget::{Column, Row, column, container, pick_list, row, toggler};
use iced::{Alignment, Element, Length, Task, Theme};
use lesepult_kern::aufbereiten::EintragOrt;
use lesepult_kern::aufbereiten::besitzer::Besitzerbestand;
use lesepult_kern::aufbereiten::fassung::Fassung;
use lesepult_kern::aufbereiten::kennungen::Kennungen;
use lesepult_kern::aufbereiten::regelwerk::Regelwerk;
use lesepult_kern::aufbereiten::uebergabe::{
    Auftrag as Kernauftrag, ENDUNG, Uebergeben, Zahlen, Ziel, kennungen_laden, nennung_beantworten,
    uebergeben, vorschau,
};
use lesepult_kern::aufbereiten::vergleich::FallArt;
use lesepult_kern::ort::Projekt;
use std::sync::Arc;

use super::aenderung::{Aenderung, abdruck, vorlaeufig};
use super::fragen::PunktArt;
use super::haus::lesezeit;
use super::{Aufbereiten, AufbereitenNachricht as N, Umfang, senden};
use crate::app::{App, Dialog, Message};
use crate::projekt::ProjektTab;
use crate::task::{blockierend, blockierend_ergebnis};
use gestalt::stil;
use gestalt::{halbfett, linie, pfad, symbol, t};

/// So lange wird gesammelt, bevor automatisch übergeben wird.
pub const RUHE: Duration = Duration::from_secs(3);
/// So oft wird versucht, fehlende ids zu vergeben.
const VERSUCHE: usize = 3;

#[derive(Debug, Clone)]
pub enum UebergabeNachricht {
    Oeffnen,
    Abbrechen,
    /// Band; `None` ist das ganze Projekt.
    Umfang(Option<String>),
    Automatisch(bool),
    /// Projektdatei wählen und damit das automatische Übergeben einrichten.
    HausWaehlen,
    HausGewaehlt(u64, Option<PathBuf>),
    Speichern,
    ZielGewaehlt(Option<PathBuf>),
    /// Nach einem gescheiterten automatischen Übergeben.
    Nochmal(u64),
    Gezaehlt {
        tab: u64,
        wofuer: Wofuer,
        ergebnis: Result<Zahlen, String>,
    },
    KennungenDa {
        tab: u64,
        ergebnis: Result<Option<Arc<Kennungen>>, String>,
    },
    Beantwortet {
        tab: u64,
        ergebnis: Result<Arc<Kennungen>, String>,
    },
    /// Lange genug gesammelt.
    Faellig {
        tab: u64,
        lauf: u64,
    },
    Fertig {
        tab: u64,
        lauf: u64,
        ergebnis: Result<Arc<Uebergeben>, String>,
    },
}

impl UebergabeNachricht {
    pub(super) fn hintergrund(&self) -> bool {
        use UebergabeNachricht as U;
        matches!(
            self,
            U::HausGewaehlt(..)
                | U::ZielGewaehlt(_)
                | U::Gezaehlt { .. }
                | U::KennungenDa { .. }
                | U::Beantwortet { .. }
                | U::Faellig { .. }
                | U::Fertig { .. }
        )
    }
}

/// Welche Berechnung und welches Band gezählt ist.
type Wofuer = (u64, Option<String>);

#[derive(Debug, Clone)]
struct Auftrag {
    /// Gewählte Datei und Band; `None` heißt automatisch.
    datei: Option<(PathBuf, Option<String>)>,
    versuche: usize,
}

#[derive(Debug, Default)]
pub(super) struct Uebergabe {
    /// Wie in den Einstellungen.
    automatisch: bool,
    band: Option<String>,
    zahlen: Option<(Wofuer, Result<Zahlen, String>)>,
    zaehlt: Option<Wofuer>,
    kennungen: Option<Arc<Kennungen>>,
    auftrag: Option<Auftrag>,
    laeuft: Option<Auftrag>,
    /// Für diese Berechnung wird gerade gesammelt.
    wartet: Option<u64>,
    /// Diese Berechnung ist automatisch übergeben (oder daran gescheitert).
    erledigt: Option<u64>,
    zuletzt: Option<String>,
    /// „heute, 14:05“
    zeit: String,
    /// Antworten auf ungeklärte Nennungen, die gerade gespeichert werden.
    antworten: usize,
}

impl Uebergabe {
    pub(super) fn kennungen(&self) -> Option<Arc<Kennungen>> {
        self.kennungen.clone()
    }

    pub(super) fn ausstehend(&self) -> Option<&'static str> {
        if self.antworten > 0 {
            Some("1 Antwort wird gespeichert")
        } else if self.laeuft.is_some() || self.auftrag.is_some() {
            Some("wird an die Hausgeschichte übergeben")
        } else {
            None
        }
    }

    pub(super) fn zeit_auffrischen(&mut self, jetzt: &str) {
        let z = self.zuletzt.as_deref().and_then(|g| lesezeit(g, jetzt));
        self.zeit = z.unwrap_or_default();
    }

    /// Für die Fußzeile.
    pub(super) fn stand(&self) -> Option<String> {
        if self.laeuft.is_some() || self.auftrag.is_some() || self.wartet.is_some() {
            Some("wird übergeben …".into())
        } else {
            (self.automatisch && !self.zeit.is_empty())
                .then(|| format!("An die Hausgeschichte übergeben: {}", self.zeit))
        }
    }

    pub(super) fn automatisch(&self) -> bool {
        self.automatisch
    }
}

/// Alles, was im Hintergrund zum Zählen oder Schreiben nötig ist.
struct Stand {
    projekt: Projekt,
    fassung: Fassung,
    regeln: Regelwerk,
    haus: Option<Arc<Besitzerbestand>>,
    umfang: Option<Vec<String>>,
    gelesen: Vec<String>,
    nicht_gelesen: Vec<String>,
    frist: Duration,
}

impl Stand {
    fn neu(t: &ProjektTab, band: Option<&str>) -> Option<Self> {
        let a = &t.aufbereiten;
        let gelesen: Vec<String> = a.bestand.keys().cloned().collect();
        let nicht_gelesen: Vec<String> = t.ladefehler.iter().map(|f| f.0.clone()).collect();
        let umfang = band.map(|b| {
            let mut alle: Vec<String> = gelesen
                .iter()
                .chain(&nicht_gelesen)
                .filter(|rel| ordner(rel) == b)
                .map(|rel| rel.rsplit_once('/').map_or("", |x| x.0).to_owned())
                .collect();
            alle.sort();
            alle.dedup();
            alle
        });
        Some(Stand {
            projekt: t.projekt.clone(),
            fassung: a.fassung.clone()?,
            regeln: a.ablage.as_ref()?.regeln.clone(),
            haus: a.haus.bestand.clone(),
            umfang,
            gelesen,
            nicht_gelesen,
            frist: t.frist,
        })
    }

    fn auftrag(&self) -> Kernauftrag<'_> {
        Kernauftrag {
            fassung: &self.fassung,
            regeln: &self.regeln,
            besitzer: self.haus.as_deref(),
            titel: &self.projekt.titel,
            umfang: self.umfang.as_deref(),
            gelesen: &self.gelesen,
            nicht_gelesen: &self.nicht_gelesen,
        }
    }
}

/// Der oberste Ordner einer Seite, wie in der Seitenleiste.
fn ordner(rel: &str) -> &str {
    rel.split_once('/').map_or("", |x| x.0)
}

/// Mit der vollen Endung; falsch, wenn dafür der Name geändert ist.
fn mit_endung(p: &Path) -> (PathBuf, bool) {
    let name = p.file_name().unwrap_or_default().to_string_lossy();
    if name.ends_with(ENDUNG) {
        return (p.to_owned(), true);
    }
    let kurz = name.strip_suffix(".json").unwrap_or(&name);
    let kurz = kurz.strip_suffix(".aufbereitung").unwrap_or(kurz);
    (p.with_file_name(format!("{kurz}{ENDUNG}")), false)
}

/// „1 Frage“, „5 Fragen“
fn anzahl(n: usize, eins: &str, viele: &str) -> String {
    format!("{n} {}", if n == 1 { eins } else { viele })
}

impl Aufbereiten {
    /// Warum gerade nicht übergeben werden kann; `None`: Die Fassung ist fertig und alles
    /// gespeichert.
    fn haelt_auf(&self, t: &ProjektTab) -> Option<&'static str> {
        let Some(ablage) = &self.ablage else {
            return Some(if self.ladefehler.is_some() {
                "Die Antworten sind nicht geladen."
            } else {
                "Die Abschrift wird noch gelesen …"
            });
        };
        if !ablage.fehler.is_empty() {
            Some("Nicht alle Antworten sind geladen.")
        } else if self.schreibfehler.is_some() {
            Some("Antworten sind nicht gespeichert.")
        } else if t.laedt.is_some()
            || self.laedt
            || self.fassung.is_none()
            || self.rechnet
            || self.veraltet
            || self.bestand_nr != Some(t.bestand_nr())
        {
            Some("Die Abschrift wird noch gelesen …")
        } else if self.ausstehend().is_some() || self.uebergabe.antworten > 0 {
            Some("Antworten werden gespeichert …")
        } else {
            None
        }
    }

    /// Kennt die gewählte Hausgeschichte schon Kennungen? Erst dann liest sie die Datei.
    fn haus_bereit(&self) -> bool {
        self.haus
            .bestand
            .as_ref()
            .is_some_and(|b| b.projekt().is_some())
    }

    /// Was im Band noch offen ist, als Satzteile.
    fn noch_offen(&self, band: Option<&str>) -> Vec<String> {
        let umfang = band.map_or(Umfang::Alles, |b| Umfang::Ordner(b.to_owned()));
        let mut fragen = std::collections::HashSet::new();
        let (mut namen, mut kurzschrift, mut unlesbar) = (0, 0, 0);
        for z in self.tabelle.iter().filter(|z| umfang.dabei(&z.ort.rel)) {
            for p in &z.punkte {
                match (&p.art, p.offen) {
                    (PunktArt::Lesung, true) => kurzschrift += 1,
                    (PunktArt::Lesung, false) => namen += 1,
                    (PunktArt::Unlesbar, _) => unlesbar += 1,
                    (PunktArt::Abkuerzung { .. }, _) => {}
                    _ => drop(fragen.insert(&p.schluessel)),
                }
            }
        }
        let kuerzel = (self.kurz.zeilen.iter())
            .filter(|z| z.offen_in(&umfang))
            .count();
        let vergleiche = (self.personen)
            .karten(FallArt::Vergleichen, &umfang)
            .count();
        [
            (kuerzel, "Abkürzung", "Abkürzungen"),
            (fragen.len(), "fehlende Angabe", "fehlende Angaben"),
            (vergleiche, "Personenvergleich", "Personenvergleiche"),
            (namen, "unsicherer Name", "unsichere Namen"),
            (
                unlesbar,
                "Eintrag mit Unlesbarem",
                "Einträge mit Unlesbarem",
            ),
            (
                kurzschrift,
                "Eintrag mit ungelesener Kurzschrift",
                "Einträge mit ungelesener Kurzschrift",
            ),
        ]
        .into_iter()
        .filter(|x| x.0 > 0)
        .map(|(n, eins, viele)| anzahl(n, eins, viele))
        .collect()
    }
}

impl App {
    pub(super) fn kennungen_holen(&mut self, tab: u64) -> Task<Message> {
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        let (p, frist) = (t.projekt.clone(), t.frist);
        Task::perform(
            blockierend_ergebnis(move || {
                kennungen_laden(&p, frist)
                    .map(|k| k.map(|(k, _)| Arc::new(k)))
                    .map_err(|e| e.to_string())
            }),
            move |ergebnis| {
                senden(N::Uebergabe(UebergabeNachricht::KennungenDa {
                    tab,
                    ergebnis,
                }))
            },
        )
    }

    /// Speichert, wer die ungeklärte Nennung `alt` heute ist.
    pub(super) fn nennung_antworten(
        &mut self,
        ort: EintragOrt,
        alt: String,
        heute: Option<String>,
    ) -> Task<Message> {
        let zeit = self.uhr.stempel();
        let Some(t) = self.projekt_mut() else {
            return Task::none();
        };
        t.aufbereiten.uebergabe.antworten += 1;
        let (tab, p, frist) = (t.id, t.projekt.clone(), t.frist);
        Task::perform(
            blockierend_ergebnis(move || {
                nennung_beantworten(&p, &ort, &alt, heute.as_deref(), frist, &zeit)
                    .map(Arc::new)
                    .map_err(|e| e.to_string())
            }),
            move |ergebnis| {
                senden(N::Uebergabe(UebergabeNachricht::Beantwortet {
                    tab,
                    ergebnis,
                }))
            },
        )
    }

    pub(super) fn uebergabe_nachricht(&mut self, n: UebergabeNachricht) -> Task<Message> {
        use UebergabeNachricht as U;
        match n {
            U::Oeffnen => {
                if let Some(t) = self.projekt_mut() {
                    let a = &mut t.aufbereiten;
                    a.uebergabe.band = match &a.umfang {
                        Umfang::Alles => None,
                        Umfang::Ordner(o) => Some(o.clone()),
                        Umfang::Seite(s) => Some(ordner(s).to_owned()),
                    };
                    self.dialog_zeigen(Dialog::Uebergabe);
                }
            }
            U::Abbrechen => self.dialog = None,
            U::Umfang(band) => {
                if let Some(t) = self.projekt_mut() {
                    t.aufbereiten.uebergabe.band = band;
                }
            }
            U::Automatisch(an) => {
                if let Some(t) = self.projekt_mut() {
                    t.aufbereiten.uebergabe.erledigt = None;
                    let daten = t.projekt.daten.clone();
                    self.einstellungen.uebergabe_automatisch_merken(&daten, an);
                    return self.einstellungen_speichern();
                }
            }
            U::HausWaehlen => {
                return self.haus_waehlen(|tab, p| N::Uebergabe(U::HausGewaehlt(tab, p)));
            }
            U::HausGewaehlt(_, None) => {}
            U::HausGewaehlt(tab, Some(pfad)) => return self.haus_gewaehlt(tab, pfad, true),
            U::Speichern => {
                let Some(t) = self.projekt() else {
                    return Task::none();
                };
                let titel: String = t
                    .anzeigename()
                    .chars()
                    .map(|c| if "/\\:*?\"<>|".contains(c) { '-' } else { c })
                    .collect();
                return Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_title("Übergabedatei speichern")
                            .set_file_name(format!("{titel}{ENDUNG}"))
                            .add_filter("Übergabe an die Hausgeschichte", &["json"])
                            .save_file()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    |p| senden(N::Uebergabe(U::ZielGewaehlt(p))),
                );
            }
            U::ZielGewaehlt(None) => {}
            U::ZielGewaehlt(Some(pfad)) => {
                if self.dialog != Some(Dialog::Uebergabe) {
                    return Task::none();
                }
                self.dialog = None;
                if let Some(t) = self.projekt_mut() {
                    let u = &mut t.aufbereiten.uebergabe;
                    u.auftrag = Some(Auftrag {
                        datei: Some((pfad, u.band.clone())),
                        versuche: 0,
                    });
                }
            }
            U::Nochmal(tab) => {
                self.meldung = None;
                if let Some(t) = self.tab_mit_id(tab) {
                    t.aufbereiten.uebergabe.erledigt = None;
                }
            }
            U::Gezaehlt {
                tab,
                wofuer,
                ergebnis,
            } => {
                if let Some(t) = self.tab_mit_id(tab) {
                    let u = &mut t.aufbereiten.uebergabe;
                    u.zaehlt = None;
                    u.zahlen = Some((wofuer, ergebnis));
                }
            }
            // Ist die Datei nicht lesbar, sagt es das Übergeben.
            U::KennungenDa { tab, ergebnis } => {
                if let (Some(t), Ok(Some(k))) = (self.tab_mit_id(tab), ergebnis) {
                    t.aufbereiten.kennungen_setzen(k);
                }
            }
            U::Beantwortet { tab, ergebnis } => {
                let Some(t) = self.tab_mit_id(tab) else {
                    return Task::none();
                };
                let a = &mut t.aufbereiten;
                a.uebergabe.antworten = a.uebergabe.antworten.saturating_sub(1);
                a.veraltet = true;
                match ergebnis {
                    Ok(k) => a.uebergabe.kennungen = Some(k),
                    Err(e) => self.melden(
                        format!("Deine Antwort ist nicht gespeichert: {e}"),
                        true,
                        None,
                    ),
                }
            }
            U::Faellig { tab, lauf } => {
                if let Some(t) = self.tab_mit_id(tab) {
                    let u = &mut t.aufbereiten.uebergabe;
                    u.wartet = None;
                    if t.aufbereiten.lauf == lauf && u.automatisch && u.auftrag.is_none() {
                        u.auftrag = Some(Auftrag {
                            datei: None,
                            versuche: 0,
                        });
                    }
                }
            }
            U::Fertig {
                tab,
                lauf,
                ergebnis,
            } => self.uebergabe_fertig(tab, lauf, ergebnis),
        }
        Task::none()
    }

    fn uebergabe_fertig(&mut self, tab: u64, lauf: u64, ergebnis: Result<Arc<Uebergeben>, String>) {
        let jetzt = self.uhr.stempel();
        let Some(t) = self.tab_mit_id(tab) else {
            return;
        };
        let a = &mut t.aufbereiten;
        let Some(auftrag) = a.uebergabe.laeuft.take() else {
            return;
        };
        let automatisch = auftrag.datei.is_none();
        if automatisch {
            a.uebergabe.erledigt = Some(lauf);
        }
        match ergebnis {
            Ok(e) => {
                a.kennungen_setzen(Arc::new(e.kennungen.clone()));
                if automatisch {
                    a.uebergabe.zuletzt = Some(jetzt);
                    return;
                }
                let name = e.pfad.file_name().unwrap_or_default().to_string_lossy();
                self.melden(
                    format!("„{name}“ ist gespeichert. Lies die Datei in der Hausgeschichte ein."),
                    false,
                    Some(("Im Ordner zeigen", Message::ImOrdnerZeigen(e.pfad.clone()))),
                );
            }
            Err(e) => {
                let nochmal = senden(N::Uebergabe(UebergabeNachricht::Nochmal(tab)));
                self.melden(
                    format!("Nicht an die Hausgeschichte übergeben: {e}"),
                    true,
                    automatisch.then_some(("Erneut versuchen", nochmal)),
                );
            }
        }
    }

    /// Nach jeder Nachricht: zählen, sammeln, fehlende ids vergeben, übergeben.
    pub(super) fn uebergabe_abgleichen(&mut self, tab: u64) -> Task<Message> {
        use UebergabeNachricht as U;
        let zeit = self.uhr.stempel();
        let ruhe = self.uebergabe_ruhe;
        let dialog =
            self.dialog == Some(Dialog::Uebergabe) && self.projekt().is_some_and(|t| t.id == tab);
        let Some(t) = self.tab_mit_id(tab) else {
            return Task::none();
        };
        if t.aufbereiten.haelt_auf(t).is_some() {
            return Task::none();
        }
        let lauf = t.aufbereiten.lauf;
        let mut alle = Vec::new();

        let wofuer = (lauf, t.aufbereiten.uebergabe.band.clone());
        let u = &t.aufbereiten.uebergabe;
        if dialog
            && u.zaehlt.is_none()
            && u.zahlen.as_ref().is_none_or(|z| z.0 != wofuer)
            && let Some(s) = Stand::neu(t, wofuer.1.as_deref())
        {
            t.aufbereiten.uebergabe.zaehlt = Some(wofuer.clone());
            alle.push(Task::perform(
                blockierend_ergebnis(move || {
                    vorschau(&s.projekt, &s.auftrag(), s.frist).map_err(|e| e.to_string())
                }),
                move |ergebnis| {
                    senden(N::Uebergabe(U::Gezaehlt {
                        tab,
                        wofuer: wofuer.clone(),
                        ergebnis,
                    }))
                },
            ));
        }

        let a = &mut t.aufbereiten;
        let bereit = a.haus_bereit();
        let u = &mut a.uebergabe;
        if u.laeuft.is_some() {
            return Task::batch(alle);
        }
        // Inzwischen ausgeschaltet oder keine Projektdatei mehr.
        if u.auftrag.as_ref().is_some_and(|x| x.datei.is_none()) && !(u.automatisch && bereit) {
            u.auftrag = None;
        }
        let Some(mut auftrag) = u.auftrag.take() else {
            if u.automatisch && bereit && u.wartet.is_none() && u.erledigt != Some(lauf) {
                u.wartet = Some(lauf);
                alle.push(Task::perform(
                    blockierend(move || std::thread::sleep(ruhe)),
                    move |_| senden(N::Uebergabe(U::Faellig { tab, lauf })),
                ));
            }
            return Task::batch(alle);
        };

        let ohne: Vec<EintragOrt> = a
            .fassung
            .iter()
            .flat_map(|f| &f.eintraege)
            .map(|e| &e.geschrieben.ort)
            .filter(|o| vorlaeufig(&o.id).is_some())
            .cloned()
            .collect();
        if !ohne.is_empty() && auftrag.versuche < VERSUCHE {
            let ids: Vec<Aenderung> = ohne
                .into_iter()
                .filter_map(|o| {
                    let abdruck = abdruck(a.bestand.get(&o.rel)?, vorlaeufig(&o.id)?)?;
                    Some(Aenderung::Id {
                        rel: o.rel,
                        eintrag: o.id,
                        abdruck,
                    })
                })
                .collect();
            auftrag.versuche += 1;
            a.uebergabe.auftrag = Some(auftrag);
            a.anwenden(ids);
            alle.push(self.antworten_schreiben(tab));
            return Task::batch(alle);
        }

        let band = auftrag.datei.as_ref().and_then(|d| d.1.clone());
        let ziel = match &auftrag.datei {
            Some((pfad, _)) => Some((pfad.clone(), true)),
            None => a.haus.pfad().map(|p| (p.to_owned(), false)),
        };
        a.uebergabe.laeuft = Some(auftrag);
        let (Some((pfad, von_hand)), Some(s)) = (ziel, Stand::neu(t, band.as_deref())) else {
            t.aufbereiten.uebergabe.laeuft = None;
            return Task::batch(alle);
        };
        alle.push(Task::perform(
            blockierend_ergebnis(move || {
                let ziel = if von_hand {
                    let (neu, gewaehlt) = mit_endung(&pfad);
                    if !gewaehlt && neu.exists() {
                        let name = neu.file_name().unwrap_or_default().to_string_lossy();
                        return Err(format!(
                            "„{name}“ gibt es schon. Wähle diese Datei aus, wenn sie ersetzt werden soll."
                        ));
                    }
                    Ziel::Datei(neu)
                } else {
                    Ziel::Neben(pfad)
                };
                uebergeben(&s.projekt, &s.auftrag(), &ziel, s.frist, &zeit)
                    .map(Arc::new)
                    .map_err(|e| e.to_string())
            }),
            move |ergebnis| {
                senden(N::Uebergabe(U::Fertig {
                    tab,
                    lauf,
                    ergebnis,
                }))
            },
        ));
        Task::batch(alle)
    }

    pub(super) fn uebergabe_einstellung(&mut self, tab: u64) {
        let Some(t) = self.tab_mit_id(tab) else {
            return;
        };
        let daten = t.projekt.daten.clone();
        let an = self.einstellungen.uebergibt_automatisch(&daten);
        if let Some(t) = self.tab_mit_id(tab) {
            t.aufbereiten.uebergabe.automatisch = an;
        }
    }
}

impl Aufbereiten {
    /// Neu gefragt wird nur, wenn sich an den offenen Fragen etwas ändert.
    fn kennungen_setzen(&mut self, neu: Arc<Kennungen>) {
        let offene = |k: &Kennungen| k.offene();
        let alt = self.uebergabe.kennungen.as_deref().map(offene);
        self.veraltet |= alt.unwrap_or_default() != offene(&neu);
        self.uebergabe.kennungen = Some(neu);
    }
}

// ---------- Dialog ----------

fn m(u: UebergabeNachricht) -> Message {
    senden(N::Uebergabe(u))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Auswahl(Option<String>);

impl std::fmt::Display for Auswahl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&match &self.0 {
            None => "Ganzes Projekt".into(),
            Some(o) if o.is_empty() => "Ohne Ordner".into(),
            Some(o) => crate::seiten::gruppen_titel(o),
        })
    }
}

fn zahlzeile<'a>(was: String, zahl: Option<usize>) -> Element<'a, Message> {
    let zahl = zahl.map_or("…".into(), |z| z.to_string());
    row![t(was).width(Length::Fill), halbfett(zahl, 14)]
        .padding([7, 0])
        .into()
}

fn zahlen_ansicht<'a>(z: Option<Zahlen>) -> Element<'a, Message> {
    let mit = |was: &str, n: usize, dazu: &str| {
        if n > 0 {
            format!("{was}, davon {n} {dazu}")
        } else {
            was.to_owned()
        }
    };
    let w = z.unwrap_or_default();
    [
        ("Einträge".to_owned(), w.eintraege),
        (
            mit("Personen", w.mehrfach, "in mehreren Einträgen erkannt"),
            w.personen,
        ),
        (
            "Davon schon in der Hausgeschichte, von dir zugeordnet".into(),
            w.zugeordnet,
        ),
        (mit("Häuser", w.haeuser_vermutet, "nur vermutet"), w.haeuser),
        ("Als „zu prüfen“ gekennzeichnet".into(), w.pruefen),
    ]
    .into_iter()
    .fold(Column::new(), |c, (was, n)| {
        c.push(linie()).push(zahlzeile(was, z.map(|_| n)))
    })
    .into()
}

fn kasten<'a>(inhalt: Element<'a, Message>, grund: iced::Color) -> Element<'a, Message> {
    container(inhalt)
        .padding([11, 14])
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(grund.into()),
            border: stil::rand(grund, 0.0, 8.0),
            ..Default::default()
        })
        .into()
}

fn automatisch_ansicht<'a>(a: &Aufbereiten) -> Element<'a, Message> {
    let u = &a.uebergabe;
    let mut text = match (a.haus.name(), &a.haus.bestand) {
        (None, _) => "Wähle einmal die Projektdatei der Hausgeschichte. Danach übergibt Lesepult jede Änderung von selbst.".to_owned(),
        (Some(n), None) => format!("„{n}“ ist noch nicht gelesen."),
        (Some(n), Some(b)) if b.projekt().is_none() => format!(
            "„{n}“ stammt aus einer älteren Fassung der Hausgeschichte. Öffne die Datei einmal mit der neuen, dann geht es von selbst."
        ),
        (Some(n), _) => format!(
            "Nach jeder Änderung schreibt Lesepult die Übergabedatei neben „{n}“, immer mit dem ganzen Projekt."
        ),
    };
    if u.automatisch && !u.zeit.is_empty() {
        text = format!("{text} Zuletzt übergeben: {}.", u.zeit);
    }
    let rechts: Element<'_, Message> = if a.haus.name().is_some() {
        toggler(u.automatisch)
            .size(18)
            .style(stil::schalter)
            .on_toggle(|an| m(UebergabeNachricht::Automatisch(an)))
            .into()
    } else {
        super::liste::knopf_text(
            "Datei wählen …",
            false,
            Some(N::Uebergabe(UebergabeNachricht::HausWaehlen)),
        )
    };
    let inhalt = row![
        column![halbfett("Automatisch übergeben", 14), t(text)]
            .spacing(3)
            .width(Length::Fill),
        rechts,
    ]
    .spacing(14)
    .align_y(Alignment::Center);
    kasten(inhalt.into(), stil::BLAU_GRUND)
}

/// Dialog „An die Hausgeschichte übergeben“.
pub(crate) fn dialog(tab: &ProjektTab) -> Element<'_, Message> {
    let a = &tab.aufbereiten;
    let u = &a.uebergabe;
    let band = u.band.as_deref();
    let haelt_auf = a.haelt_auf(tab);

    let mut ordner_liste: Vec<Auswahl> = vec![Auswahl(None)];
    for s in &tab.seiten {
        let o = Auswahl(Some(ordner(&s.pfad).to_owned()));
        if !ordner_liste.contains(&o) {
            ordner_liste.push(o);
        }
    }
    let umfang = row![
        t("Umfang").style(stil::text2),
        pick_list(ordner_liste, Some(Auswahl(u.band.clone())), |w| {
            m(UebergabeNachricht::Umfang(w.0))
        })
        .text_size(14)
        .padding([6, 12])
        .style(stil::auswahl),
    ]
    .spacing(24)
    .align_y(Alignment::Center);

    let gezaehlt = (u.zahlen.as_ref())
        .filter(|z| z.0 == (a.lauf, u.band.clone()) && haelt_auf.is_none())
        .map(|z| &z.1);
    let zahlen = gezaehlt.and_then(|z| z.as_ref().ok()).copied();
    let mut inhalt = column![
        t("Lesepult schreibt eine Datei. In der Hausgeschichte liest du sie ein und siehst dort vorher, was dazukommt.")
            .style(stil::text2),
        automatisch_ansicht(a),
        umfang,
        zahlen_ansicht(zahlen),
    ]
    .spacing(14);

    let mut warnungen = Vec::new();
    if let Some(Err(e)) = gezaehlt {
        warnungen.push(format!("So lässt sich nicht übergeben: {e}"));
    }
    if haelt_auf.is_none() {
        let offen = a.noch_offen(band);
        if let Some((letztes, davor)) = offen.split_last() {
            let liste = if davor.is_empty() {
                letztes.clone()
            } else {
                format!("{} und {letztes}", davor.join(", "))
            };
            let ist = if davor.is_empty() && letztes.starts_with("1 ") {
                "ist"
            } else {
                "sind"
            };
            warnungen.push(format!(
                "{liste} {ist} noch offen. Diese Stellen kommen als „zu prüfen“ mit. Du kannst später noch einmal übergeben."
            ));
        }
    }
    let fehlt = (tab.ladefehler.iter())
        .filter(|(rel, _)| band.is_none_or(|b| ordner(rel) == b))
        .count();
    match fehlt {
        0 => {}
        1 => warnungen.push(
            "1 Seite ist nicht lesbar und fehlt. Was die Hausgeschichte von ihr schon hat, bleibt dort."
                .into(),
        ),
        n => warnungen.push(format!(
            "{n} Seiten sind nicht lesbar und fehlen. Was die Hausgeschichte von ihnen schon hat, bleibt dort."
        )),
    }
    if !warnungen.is_empty() {
        let texte = (warnungen.into_iter()).fold(Column::new().spacing(6), |c, w| {
            c.push(t(w).color(stil::BERNSTEIN))
        });
        let zeile = row![
            symbol(pfad::WARN, 16.0, stil::BERNSTEIN),
            texte.width(Length::Fill)
        ]
        .spacing(10);
        inhalt = inhalt.push(kasten(zeile.into(), stil::BERNSTEIN_GRUND));
    }
    inhalt = inhalt.push(
        t("Nicht dabei: der Wortlaut der Abschrift, Fotos, Bemerkungen aus Dickert und ungelesene Kurzschrift.")
            .style(stil::text2),
    );
    if let Some(warum) = haelt_auf {
        inhalt = inhalt.push(t(warum).style(stil::text2));
    }

    let knopf = |text, primaer, u: Option<UebergabeNachricht>| {
        super::liste::knopf_text(text, primaer, u.map(N::Uebergabe))
    };
    gestalt::dialog(
        "An die Hausgeschichte übergeben",
        None,
        inhalt.into(),
        vec![
            knopf(
                if u.automatisch {
                    "Schließen"
                } else {
                    "Abbrechen"
                },
                false,
                Some(UebergabeNachricht::Abbrechen),
            ),
            knopf(
                "Datei speichern …",
                true,
                zahlen.map(|_| UebergabeNachricht::Speichern),
            ),
        ],
        716.0,
        m(UebergabeNachricht::Abbrechen),
    )
}

/// Der Knopf in der Leiste über „Aufbereiten“.
pub(crate) fn knopf<'a>() -> Element<'a, Message> {
    iced::widget::button(
        Row::new()
            .push(symbol(pfad::PFEIL, 15.0, iced::Color::WHITE))
            .push(
                halbfett("An die Hausgeschichte übergeben …", 13)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .spacing(8)
            .align_y(Alignment::Center),
    )
    .padding([7, 12])
    .style(stil::knopf_primaer)
    .on_press(m(UebergabeNachricht::Oeffnen))
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endung_wird_ergaenzt() {
        for (ein, aus, gewaehlt) in [
            ("a.aufbereitung.json", "a.aufbereitung.json", true),
            ("a.json", "a.aufbereitung.json", false),
            ("a.aufbereitung", "a.aufbereitung.json", false),
            ("Dr. Muster", "Dr. Muster.aufbereitung.json", false),
        ] {
            assert_eq!(mit_endung(Path::new(ein)), (aus.into(), gewaehlt), "{ein}");
        }
    }
}
