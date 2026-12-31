//! Bearbeiten auf der Spiegelseite (Task 25h; Entwurf „Bearbeiten wie in einem
//! Textprogramm“, „Zeilen per Tastatur“, „Verrutschten Text reparieren“, „Diktat“,
//! „Festlegungen nach der Gegenlesung“).
//!
//! **Offene Zeile:** Getippt wird in ein [`Zeilenmodell`] der Zeile der Schreibmarke
//! ([`OffeneZeile`]); die Seite ändert sich dabei nicht. Die Spiegelseite zeigt die Seite
//! mit dieser Zeile ([`anzeige`]). Übernommen wird (`unsicher::feld_uebernehmen` über den
//! zentralen Änderungsweg, ein Rückgängig-Schritt, danach `nach_wortaenderung` der
//! Zusätze) wenn die Marke die Zeile verlässt, nach [`PAUSE`] ohne Tippen, vor jeder
//! Zeilen-, Feld- oder Formataktion und vor Seitenwechsel oder Schließen
//! ([`App::spiegel_uebernehmen_in`] hängt am Übernehmen des Zeileneditors). Nie geht
//! Getipptes still verloren: Geht Übernehmen nicht (Sperre, Zeile anders geändert oder
//! weg), bleibt der Text im Modell und eine Meldung sagt es (mit „Verwerfen“, wenn es
//! nicht mehr gehen kann).
//!
//! **Schwebende Marke:** Das erste Zeichen legt die Zeile an der Klickstelle im Feld des
//! Klicks an; bis zum Übernehmen steht sie nur in der Anzeige ([`OffeneZeile::neu`]), das
//! Übernehmen legt Zeile und Text in einem Schritt an. Ohne Tippen entsteht keine Zeile.
//!
//! **Zeilenaktionen** (Enter, ⌫ am Anfang, Entf am Ende, Einfügen, Ausschneiden, Text
//! tiefer/höher, Lesart) übernehmen erst und gehen dann über die Funktionen des Kerns
//! (`schreibmarke`, `felder`, `unsicher`) auf einer Kopie, die nur ganz übernommen wird
//! (ein Schritt je Aktion). Formate ebenso (auch über mehrere Zeilen).
//!
//! **Kurzschrift-Platzhalter** `∿` (Stellen, die die Spiegelseite nur als Kästchen zeigt,
//! `satz::kurzschrift_bereiche`) wirken wie ein Zeichen: die Marke rastet davor oder
//! dahinter ein, Löschen nimmt sie ganz, Getipptes gerät nie hinein
//! (`Zeilenmodell::einfuegen_aussen`). Eine Lesung setzt nur ein Mensch; die Lesarten
//! einer Kurzschrift-Stelle zeigt die Spiegelseite nie.

use std::borrow::Cow;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use iced::widget::{Column, button, container, mouse_area, opaque, row, space, stack};
use iced::{Element, Length, Padding, Point, Task};
use lesepult_kern::felder::{felder, text_hoeher, text_tiefer, zuordnung};
use lesepult_kern::kurzschrift::woerter_ohne_kurzschrift;
use lesepult_kern::satz::kurzschrift_bereiche;
use lesepult_kern::schreibmarke::{
    self as kern, Auswahl, Marke, auswahl_loeschen, auswahl_text, einfuegen, enter, entf_am_ende,
    naechste, ruecktaste_am_anfang, vorige, zeilen_laenge,
};
use lesepult_kern::seite::Seite;
use lesepult_kern::unsicher::{
    Getippt, Uebernahme, Vorher, feld_uebernehmen, getippte_uebernehmen, markiert,
    nach_bearbeitung, stellen_mitnehmen, stellen_vorher, zeilenmodell_lesen,
};
use lesepult_kern::zeilen_bearbeiten::zeile_einfuegen;
use lesepult_kern::zeilenmodell::{FormatArt, Zeilenmodell};
use serde_json::Value;

use super::treffer::{Schwebend, in_zeile, punkt_von, zeilen_lage};
use super::{Bau, Schreibmarke, SpiegelNachricht, durchscheinen_an, ohne_text};
use crate::app::{App, Message, SEITE_LAEDT};
use crate::editor::{ABGELEHNT, knopf_name, zeilen_nummer};
use crate::felder_werkzeug::sperrgrund;
use crate::foto::Abbildung;
use crate::hilfe;
use crate::projekt::ProjektTab;
use crate::pruefen::OffeneSeite;
use crate::zusaetze::kontext::Kontext;
use crate::zusaetze::uebernehmen::{Ziel, feldtext};
use gestalt::{hinweis, linie, stil, t};

/// Nach so langer Pause ohne Tippen wird die offene Zeile übernommen.
pub const PAUSE: Duration = Duration::from_secs(1);
/// Takt, in dem die Pause geprüft wird.
pub const TAKT: Duration = Duration::from_millis(250);

/// Grund, warum „Text ab hier eine Zeile höher“ aus ist (Tooltip und Meldung).
pub const HOEHER_GESPERRT: sprache::Wort = sprache::Wort::neu(
    "Geht nur, wenn die Zeile darüber leer ist.",
    "Only possible if the line above is empty.",
);
/// Meldung, wenn in einer Zeile getippt wird, die nur mit Klammern geht.
pub const NUR_QUELLTEXT: sprache::Wort = sprache::Wort::neu(
    "Diese Zeile lässt sich nicht ohne Klammern zeigen – Rechtsklick › „Zeile im Quelltext bearbeiten“.",
    "This line cannot be shown without brackets – right-click › “Edit line in source text”.",
);
/// Meldung, wenn die offene Zeile nach dem Neuladen fehlt (R55).
pub const ZEILE_WEG: sprache::Wort = sprache::Wort::neu(
    "Diese Zeile gibt es in der geladenen Fassung nicht mehr – nichts übernommen.",
    "This line no longer exists in the loaded version – nothing applied.",
);
/// Meldung, wenn eine Lesart nicht übernommen werden kann.
pub const LESART_NICHT: sprache::Wort = sprache::Wort::neu(
    "Diese Stelle hat sich geändert – Lesart nicht übernommen.",
    "This passage has changed – reading not applied.",
);
/// Breite des Kontextmenüs und der Lesarten.
const MENUE_BREITE: f32 = 260.0;

/// Die offene Zeile der Spiegelseite: Getipptes steht in ihrem Modell, bis es übernommen
/// wird.
#[derive(Debug, Clone, PartialEq)]
pub struct OffeneZeile {
    /// Index der Zeile in der Anzeige (bei [`OffeneZeile::neu`] der Index, an dem sie
    /// angelegt wird; sonst derselbe wie in der Seite).
    pub zeile: usize,
    pub modell: Zeilenmodell,
    /// Text der Zeile beim Öffnen (zum Erkennen, ob sie inzwischen anders geändert wurde).
    pub alt_text: String,
    /// id der Zeile (R55: nach „Neu laden“ findet sie ihre Zeile darüber).
    pub id: Option<String>,
    /// Die Zeile entsteht erst beim Übernehmen (schwebende Marke).
    pub neu: Option<Schwebend>,
    /// Zeit des letzten Tippens.
    pub zuletzt: Instant,
    /// Zählt jede Änderung (die Spiegelseite baut dann nur diese Zeile neu).
    pub stand: u64,
    /// Die Zeile gibt es nach „Neu laden“ nicht mehr: Übernehmen lehnt ab.
    pub verwaist: bool,
    /// `unsicher` der Zeile beim Öffnen: damit eine Meldung mit dem getippten Text jede
    /// Kurzschrift-Stelle verdeckt, auch wenn die Zeile inzwischen fehlt (R94).
    pub unsicher_alt: Option<Value>,
}

impl OffeneZeile {
    /// Der getippte Text für eine Meldung: Auszeichnung, jede Kurzschrift-Stelle als `⟨?⟩`
    /// (die Einträge ordnet die Herkunft zu wie beim Übernehmen).
    pub fn text_fuer_meldung(&self) -> String {
        let mut z = serde_json::Map::new();
        z.insert("text".into(), Value::String(self.alt_text.clone()));
        if let Some(u) = &self.unsicher_alt {
            z.insert("unsicher".into(), u.clone());
        }
        nach_bearbeitung(&mut z, &self.modell);
        lesepult_kern::kurzschrift::text_verdeckt(&z)
    }
}

/// Bearbeitungszustand der Spiegelseite einer offenen Seite.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpiegelBearbeitung {
    pub zeile: Option<OffeneZeile>,
    /// Kontextmenü bei diesem Punkt der Spiegelseite.
    pub menue: Option<Point>,
    /// „Übernehmen als“ im Kontextmenü: das gewählte Ziel.
    pub uebernehmen: Option<Zielwahl>,
    /// Die Spiegelseite hat den Tastaturfokus (Klick hinein; ein Klick daneben nimmt ihn).
    /// Steht hier statt im Widget, damit er bleibt, wenn sich die Ansicht ringsum ändert.
    pub fokus: bool,
    /// R81: die Sitzung in der Zeile der Schreibmarke (über Tipp-Pausen hinweg).
    pub sitzung: Option<Sitzung>,
}

impl OffeneSeite {
    /// Setzt ein, was in den unsicheren Stellen der Zeile `zi` getippt wurde; ein eigener
    /// Rückgängig-Schritt.
    pub(crate) fn getippte_lesungen(
        &mut self,
        zi: usize,
        vorher: &[Option<Vorher>],
    ) -> Vec<Getippt> {
        let mut probe = self.seite.clone();
        let gelesen = getippte_uebernehmen(&mut probe, zi, vorher);
        if !gelesen.is_empty() {
            self.schritt_abschliessen();
            self.aendern_als(tr!("Lesart übernommen", "Reading applied"), |s| *s = probe);
            self.schritt_abschliessen();
        }
        gelesen
    }
}

/// R81: Eine Sitzung in einer Zeile: vom Betreten bis zum ausdrücklichen Übernehmen
/// (Zeile verlassen, Enter, Esc, eine andere Aktion). Eine Tipp-Pause übernimmt die Zeile,
/// beendet aber die Sitzung nicht. Das Wortpaar für die Zusätze (Einträge) und das Angebot
/// „Fundstellen“ kommt erst am Ende, aus dem Text beim Betreten gegen den Text dann.
#[derive(Debug, Clone, PartialEq)]
pub struct Sitzung {
    /// Index der Zeile in der Seite; `None`, solange eine neue Zeile noch nicht angelegt ist.
    pub zeile: Option<usize>,
    /// id der Zeile (findet sie, wenn sich Indizes verschieben).
    pub id: Option<String>,
    /// Text der Zeile beim Betreten.
    pub text: String,
    /// In der Sitzung wurden Vermerke geändert (falsch, ich unsicher …): kein Wortpaar.
    pub vermerkt: bool,
    /// `unsicher` der Zeile beim Betreten: das Wortpaar fällt weg, wenn es eine
    /// Kurzschrift-Stelle berührt (A-C3, R94).
    pub unsicher: Option<Value>,
    /// Die unsicheren Stellen beim Betreten, je Eintrag in `unsicher`, wie er jetzt ist: Was
    /// darin getippt wurde, gilt am Ende als Lesung.
    pub stellen: Vec<Option<Vorher>>,
}

/// Richtung einer Bewegung der Schreibmarke.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wohin {
    Links,
    Rechts,
    WortLinks,
    WortRechts,
    Pos1,
    Ende,
}

/// Ein Eintrag des Kontextmenüs: `nachricht` `None` = aus (Grund im Tooltip `tipp`).
#[derive(Debug, Clone, PartialEq)]
pub struct MenueEintrag {
    pub titel: &'static str,
    pub nachricht: Option<SpiegelNachricht>,
    pub tipp: &'static str,
}

/// Offene Auswahl „Übernehmen als“.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Zielwahl {
    /// `None`: das wahrscheinlichste.
    pub ziel: Option<Ziel>,
}

fn naechster_stand() -> u64 {
    static STAND: AtomicU64 = AtomicU64::new(1);
    STAND.fetch_add(1, Ordering::Relaxed)
}

// ---------- Anzeige und Hilfen ohne App ----------

/// Legt die Zeile einer schwebenden Marke an (Lage der Klickstelle, `feld` des Klicks,
/// hinter die Lage geschrieben wie beim Kern); gibt ihren Index zurück.
pub fn neue_zeile(s: &mut Seite, sw: &Schwebend) -> usize {
    let j = zeile_einfuegen(s, sw.marke.zeile.checked_sub(1), Some(sw.lage));
    let liste = s
        .doc()
        .get("felder")
        .and_then(Value::as_array)
        .is_some_and(|l| !l.is_empty());
    if liste
        && let Some(id) = felder(s).get(sw.feld).and_then(|f| f.id.clone())
        && let Some(z) = s.zeile_mut(j)
    {
        let stelle = z
            .keys()
            .position(|k| !matches!(k.as_str(), "n" | "y" | "x0" | "x1"))
            .unwrap_or(z.len());
        z.shift_insert(stelle, "feld".into(), Value::String(id));
    }
    j
}

/// Die Seite, wie die Spiegelseite sie zeigt: mit dem Text der offenen Zeile (und einer
/// schwebend angelegten Zeile). Ohne offene Zeile die Seite selbst.
pub fn anzeige(o: &OffeneSeite) -> Cow<'_, Seite> {
    match &o.spiegel.zeile {
        Some(oz) if !oz.verwaist => {
            let mut s = o.seite.clone();
            let zi = match &oz.neu {
                Some(sw) => neue_zeile(&mut s, sw),
                None => oz.zeile,
            };
            if let Some(z) = s.zeile_mut(zi) {
                nach_bearbeitung(z, &oz.modell);
            }
            Cow::Owned(s)
        }
        _ => Cow::Borrowed(&o.seite),
    }
}

/// Bereiche der Kurzschrift-Platzhalter der Zeile `i` (Modellzeichen), die wie ein
/// Zeichen wirken – alle, auch solche aus nur einem Modellzeichen (`[?x]` als Kurzschrift,
/// `[?⟨?⟩]`): auch hinter ihnen darf Getipptes nie in die Stelle geraten, und ⌫ nimmt sie
/// ganz. [`einrasten`] ändert an einem Bereich aus einem Zeichen nichts (die Marke kann
/// nicht darin stehen).
pub fn platzhalter(s: &Seite, i: usize) -> Vec<Range<usize>> {
    s.zeile(i).map(kurzschrift_bereiche).unwrap_or_default()
}

/// `pos` aus einem Platzhalter heraus: nach `hin` (`Some(true)` dahinter, `Some(false)`
/// davor), ohne Richtung zur näheren Grenze.
pub fn einrasten(bereiche: &[Range<usize>], pos: usize, hin: Option<bool>) -> usize {
    match bereiche.iter().find(|r| r.start < pos && pos < r.end) {
        None => pos,
        Some(r) => match hin {
            Some(true) => r.end,
            Some(false) => r.start,
            None if pos - r.start <= r.end - pos => r.start,
            None => r.end,
        },
    }
}

/// Die Marke auf der Anzeige `s` eingerastet (Platzhalter), `hin` wie [`einrasten`].
fn eingerastet(s: &Seite, m: Marke, hin: Option<bool>) -> Marke {
    Marke {
        zeile: m.zeile,
        pos: einrasten(&platzhalter(s, m.zeile), m.pos, hin),
    }
}

/// Klartext der Zeile `i` (Quelltext-Zeile: roh).
pub(crate) fn klartext(s: &Seite, i: usize) -> Vec<char> {
    let Some(z) = s.zeile(i) else {
        return Vec::new();
    };
    match zeilenmodell_lesen(z) {
        Ok(m) => m.klartext().chars().collect(),
        Err(_) => z
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .chars()
            .collect(),
    }
}

/// Die Schreibmarke nach einer Bewegung `wohin` auf der Anzeige `s`.
pub fn bewegt(s: &Seite, m: Marke, wohin: Wohin) -> Marke {
    let laenge = zeilen_laenge(s, m.zeile);
    let ph = platzhalter(s, m.zeile);
    let k = klartext(s, m.zeile);
    let wort = |i: usize| k.get(i).is_some_and(|c| !c.is_whitespace());
    let in_zeile = |pos: usize| Marke {
        zeile: m.zeile,
        pos,
    };
    match wohin {
        Wohin::Pos1 => in_zeile(0),
        Wohin::Ende => in_zeile(laenge),
        Wohin::Links if m.pos > 0 => {
            let p = m.pos - 1;
            in_zeile(ph.iter().find(|r| r.contains(&p)).map_or(p, |r| r.start))
        }
        Wohin::Rechts if m.pos < laenge => {
            let p = m.pos + 1;
            in_zeile(
                ph.iter()
                    .find(|r| r.start < p && p <= r.end)
                    .map_or(p, |r| r.end),
            )
        }
        Wohin::WortLinks if m.pos > 0 => {
            let mut p = m.pos.min(k.len());
            while p > 0 && !wort(p - 1) {
                p -= 1;
            }
            while p > 0 && wort(p - 1) {
                p -= 1;
            }
            in_zeile(einrasten(&ph, p, Some(false)))
        }
        Wohin::WortRechts if m.pos < laenge => {
            let mut p = m.pos;
            while p < k.len() && wort(p) {
                p += 1;
            }
            while p < k.len() && !wort(p) {
                p += 1;
            }
            in_zeile(einrasten(&ph, p, Some(true)))
        }
        Wohin::Links | Wohin::WortLinks => vorige(s, m),
        Wohin::Rechts | Wohin::WortRechts => naechste(s, m),
    }
}

/// ↑/↓: die Marke in der Zeile darüber bzw. darunter (Lesereihenfolge, am Feldende ins
/// nächste Feld) an derselben waagerechten Stelle `x` (Feldpunkte; ohne `x` die der
/// Marke), über die Geometrie des Satzes. In der ersten Zeile geht ↑ an ihren Anfang, in
/// der letzten ↓ an ihr Ende. Gibt auch `x` zurück (für weitere ↑/↓).
pub fn senkrecht(
    bau: &Bau,
    a: &Abbildung,
    m: Marke,
    runter: bool,
    x: Option<f32>,
) -> Option<(Marke, f32)> {
    let hier = bau.zeilen.iter().find(|z| z.satz.zeile == m.zeile)?;
    let x = x.unwrap_or_else(|| punkt_von(bau, a, m).map_or(0.0, |r| r.center_x()));
    let ziel = if runter {
        bau.zeilen.iter().find(|z| z.satz.zeile == m.zeile + 1)
    } else {
        m.zeile
            .checked_sub(1)
            .and_then(|i| bau.zeilen.iter().find(|z| z.satz.zeile == i))
    };
    let Some(zb) = ziel else {
        let pos = if runter {
            hier.teile.last().map_or(0, |t| t.teil.bis)
        } else {
            0
        };
        return Some((
            Marke {
                zeile: m.zeile,
                pos,
            },
            x,
        ));
    };
    let zl = zeilen_lage(zb, a);
    // Punkt auf der Achse der Zeile mit der waagerechten Lage `x`.
    let u = if zl.cos.abs() > 0.2 {
        (x - zl.mitte.x) / zl.cos
    } else {
        0.0
    };
    Some((in_zeile(zb, a, zl.feld(u, 0.0)).marke, x))
}

/// Der markierte Text (mit Auszeichnung, Zeilen mit `\n`), wie ihn die Spiegelseite zeigt;
/// `None` ohne Markierung.
pub fn kopiertext(o: &OffeneSeite) -> Option<String> {
    let sm = o.schreibmarke.as_ref().filter(|s| s.schwebend.is_none())?;
    let text = auswahl_text(&anzeige(o), &sm.auswahl);
    (!text.is_empty()).then_some(text)
}

/// Welche Formate an der Markierung bzw. Marke liegen (für das Band).
pub fn gedrueckt(o: &OffeneSeite) -> Vec<FormatArt> {
    let Some(sm) = o.schreibmarke.as_ref().filter(|s| s.schwebend.is_none()) else {
        return Vec::new();
    };
    let a = sm.auswahl;
    if a.anker.zeile != a.marke.zeile {
        return Vec::new();
    }
    let s = anzeige(o);
    let Some(m) = s
        .zeile(a.marke.zeile)
        .and_then(|z| zeilenmodell_lesen(z).ok())
    else {
        return Vec::new();
    };
    m.formate_bei(a.anker.pos.min(a.marke.pos), a.anker.pos.max(a.marke.pos))
}

/// Geht „Text ab hier eine Zeile höher“ an der Marke?
fn hoeher_moeglich(o: &OffeneSeite) -> bool {
    let Some(sm) = o.schreibmarke.as_ref().filter(|s| s.schwebend.is_none()) else {
        return false;
    };
    let mut probe = anzeige(o).into_owned();
    text_hoeher(&mut probe, sm.auswahl.marke.zeile)
}

/// „Übernehmen als …“ über den Einträgen des Kontextmenüs, wenn das Projekt Einträge führt.
pub fn menue_uebernehmen(tab: &ProjektTab, o: &OffeneSeite) -> Option<MenueEintrag> {
    if tab.workspace != crate::app::Workspace::Eintragen {
        return None;
    }
    let (nachricht, tipp) = match (kopiertext(o).map(|t| feldtext(&t)), sperrgrund(tab)) {
        (None, _) => (None, tr!("Erst Text markieren", "Select text first")),
        (_, Some(grund)) | (Some(Err(grund)), _) => (None, grund),
        (Some(Ok(_)), None) => (
            Some(SpiegelNachricht::UebernehmenAls(None)),
            tr!(
                "Den markierten Text in ein Feld eines Eintrags kopieren; die Abschrift bleibt, wie sie ist",
                "Copy the selected text into a field of an entry; the transcription stays as it is"
            ),
        ),
    };
    Some(MenueEintrag {
        titel: tr!("Übernehmen als …", "Use as …"),
        nachricht,
        tipp,
    })
}

/// Die Einträge des Kontextmenüs.
pub fn menue_eintraege(tab: &ProjektTab, o: &OffeneSeite) -> Vec<MenueEintrag> {
    let grund = sperrgrund(tab);
    let markiert = kopiertext(o).is_some();
    let aendert = |n: SpiegelNachricht, tipp: &'static str| match grund {
        Some(g) => (None, g),
        None => (Some(n), tipp),
    };
    let eintrag =
        |titel, (nachricht, tipp): (Option<SpiegelNachricht>, &'static str)| MenueEintrag {
            titel,
            nachricht,
            tipp,
        };
    let mit_markierung = |n: SpiegelNachricht, tipp: &'static str| {
        if markiert {
            aendert(n, tipp)
        } else {
            (None, tr!("Erst Text markieren", "Select text first"))
        }
    };
    let kopieren = eintrag(
        tr!("Kopieren", "Copy"),
        if markiert {
            (
                Some(SpiegelNachricht::Kopieren),
                hilfe::mit_taste(tr!("Kopieren", "Copy"), hilfe::KOPIEREN.t()),
            )
        } else {
            (None, tr!("Erst Text markieren", "Select text first"))
        },
    );
    // Dort steht der Text fest.
    if tab.workspace == crate::app::Workspace::Eintragen {
        return vec![kopieren];
    }
    let hoeher = if hoeher_moeglich(o) {
        aendert(
            SpiegelNachricht::TextHoeher,
            tr!(
                "Der Text ab dieser Zeile rückt eine Zeile nach oben; die Zeilen bleiben, wo sie im Foto sind",
                "The text from this line on moves up one line; the lines stay where they are in the photo"
            ),
        )
    } else {
        (None, HOEHER_GESPERRT.t())
    };
    vec![
        eintrag(
            tr!("Ausschneiden", "Cut"),
            mit_markierung(
                SpiegelNachricht::Ausschneiden,
                hilfe::mit_taste(tr!("Ausschneiden", "Cut"), hilfe::AUSSCHNEIDEN.t()),
            ),
        ),
        kopieren,
        eintrag(
            tr!("Einfügen", "Paste"),
            aendert(
                SpiegelNachricht::Einfuegen(None),
                hilfe::mit_taste(tr!("Einfügen", "Paste"), hilfe::EINFUEGEN.t()),
            ),
        ),
        eintrag(
            tr!("Unterstrichen", "Underlined"),
            aendert(
                SpiegelNachricht::Format(FormatArt::Unterstrichen),
                hilfe::mit_taste(tr!("Unterstrichen", "Underlined"), hilfe::UNTERSTRICHEN.t()),
            ),
        ),
        eintrag(
            tr!("Hochgestellt", "Superscript"),
            aendert(
                SpiegelNachricht::Format(FormatArt::Darueber),
                hilfe::mit_taste(
                    tr!("Über der Zeile eingefügt", "Inserted above the line"),
                    hilfe::DARUEBER.t(),
                ),
            ),
        ),
        eintrag(
            tr!("Ich unsicher", "I’m unsure"),
            aendert(
                SpiegelNachricht::Format(FormatArt::IchUnsicher),
                tr!(
                    "Markierung bzw. das Wort an der Schreibmarke: ich bin mir hier unsicher",
                    "Selection or the word at the cursor: I’m unsure here"
                ),
            ),
        ),
        eintrag(
            tr!(
                "Text ab hier eine Zeile tiefer",
                "Text from here one line down"
            ),
            aendert(
                SpiegelNachricht::TextTiefer,
                tr!(
                    "Der Text ab dieser Zeile rückt eine Zeile nach unten; die Zeilen bleiben, wo sie im Foto sind",
                    "The text from this line on moves down one line; the lines stay where they are in the photo"
                ),
            ),
        ),
        eintrag(
            tr!(
                "Text ab hier eine Zeile höher",
                "Text from here one line up"
            ),
            hoeher,
        ),
        eintrag(
            tr!("Zeile im Quelltext bearbeiten", "Edit line in source text"),
            aendert(
                SpiegelNachricht::ImQuelltext,
                tr!(
                    "Die Zeile mit Klammern bearbeiten (Bearbeitungsleiste)",
                    "Edit the line with brackets (editing bar)"
                ),
            ),
        ),
    ]
}

// ---------- Ansicht: Kontextmenü ----------

/// Eine Karte an `ort` in der Spiegelseite (innerhalb ihres Feldes), darunter eine
/// Fläche, die beim Klick `zu` schickt.
fn karte_bei<'a>(
    o: &OffeneSeite,
    ort: Point,
    (breite, hoehe): (f32, f32),
    inhalt: Element<'a, Message>,
    zu: SpiegelNachricht,
) -> Element<'a, Message> {
    let karte = opaque(
        container(inhalt)
            .style(stil::menue)
            .padding(6)
            .width(breite),
    );
    let schliessen = mouse_area(space().width(Length::Fill).height(Length::Fill))
        .on_press(Message::Spiegel(zu.clone()))
        .on_right_press(Message::Spiegel(zu));
    let (links, oben) = match o.spiegel_feld {
        Some(g) => (
            ort.x.min(g.width - breite - 8.0).max(0.0),
            ort.y.min(g.height - hoehe - 8.0).max(0.0),
        ),
        None => (ort.x, ort.y),
    };
    stack![
        schliessen,
        container(karte).padding(Padding {
            top: oben,
            left: links,
            right: 0.0,
            bottom: 0.0,
        }),
    ]
    .into()
}

/// Das Kontextmenü der Spiegelseite (Rechtsklick), sonst `None`.
pub fn kontextmenue<'a>(tab: &'a ProjektTab, o: &'a OffeneSeite) -> Option<Element<'a, Message>> {
    let ort = o.spiegel.menue?;
    if let Some(u) = &o.spiegel.uebernehmen {
        let k = Kontext {
            projekt: &tab.projekt,
            seite: Some(o),
            workspace: tab.workspace,
        };
        let inhalt = (tab.zusaetze.iter()).find_map(|z| z.uebernehmen(&k, u.ziel.as_ref()))?;
        let hoehe = o
            .spiegel_feld
            .map_or(460.0, |g| 460.0_f32.min(g.height - 16.0));
        let groesse = (340.0, hoehe);
        let inhalt = container(inhalt).max_height(hoehe - 12.0).into();
        return Some(karte_bei(
            o,
            ort,
            groesse,
            inhalt,
            SpiegelNachricht::MenueZu,
        ));
    }
    let mut spalte = Column::new().spacing(2);
    let oben = menue_uebernehmen(tab, o);
    let hoehe = if oben.is_some() { 84.0 } else { 340.0 };
    let trennung = usize::from(oben.is_some());
    let eintraege = oben.into_iter().chain(menue_eintraege(tab, o));
    for (i, e) in eintraege.enumerate() {
        if (trennung == 1 && i == 1) || matches!(i.wrapping_sub(trennung), 3 | 6 | 8) {
            spalte = spalte.push(linie());
        }
        let taste = if i < trennung {
            hilfe::taste(hilfe::UEBERNEHMEN.t())
        } else {
            ""
        };
        let k = button(row![
            t(e.titel).size(13),
            space::horizontal(),
            t(taste).size(12).style(stil::gedaempft),
        ])
        .padding([6, 12])
        .width(Length::Fill)
        .style(stil::flach)
        .on_press_maybe(e.nachricht.map(Message::Spiegel));
        spalte = spalte.push(hinweis(k, e.tipp));
    }
    Some(karte_bei(
        o,
        ort,
        (MENUE_BREITE, hoehe),
        spalte.into(),
        SpiegelNachricht::MenueZu,
    ))
}

// ---------- App ----------

/// Nachrichten, vor denen die offene Zeile **nicht** übernommen wird: die der
/// Spiegelseite selbst (sie übernimmt, wenn die Marke die Zeile verlässt), reine Ansicht
/// (Zoom, Verschieben, Fenster, Menü öffnen) und die Formatknöpfe (sie übernehmen selbst).
/// Alles andere übernimmt vorher (siehe [`App::spiegel_uebernehmen`]).
pub fn bleibt_offen(m: &Message) -> bool {
    matches!(
        m,
        Message::Spiegel(_)
            | Message::MenueUmschalten(_)
            | Message::MenueSchliessen
            | Message::MeldungSchliessen
            | Message::FotoZoom { .. }
            | Message::FotoVerschieben(_)
            | Message::FotoFeld(_)
            | Message::Lupe(_)
            | Message::FotoEinpassen
            | Message::MarkenUmschalten
            | Message::KontrastUmschalten
            | Message::KopplungUmschalten
            | Message::Anordnung(_)
            | Message::Fenster(..)
            | Message::FensterGroesse(_)
            | Message::Skalierung(_)
            | Message::TabWaehlen(_)
            // Task 25o: Modus Abschreiben ↔ Prüfen und reine Anzeige im Foto
            | Message::WorkspaceWaehlen(
                crate::app::Workspace::Abschreiben | crate::app::Workspace::Pruefen,
            )
            | Message::LageUmschalten
            | Message::Feld(
                crate::felder_werkzeug::FeldNachricht::Umschalten
                    | crate::felder_werkzeug::FeldNachricht::ZeigenUmschalten,
            )
            | Message::Inspektor(crate::inspektor::InspektorNachricht::Umschalten)
            | Message::Abschreiben(_)
            | Message::Diktat(_)
            | Message::PlattePruefen
            | Message::ProjektPruefen
            | Message::ProjektGeprueft { .. }
            | Message::PlatteGelesen { .. }
            | Message::Formatieren(_)
            | Message::FormatEntfernen
            | Message::KreismarkeEinfuegen
            | Message::TabEinfuegen
            | Message::EinstellungenZeigen
            | Message::TastenkuerzelZeigen
    ) || crate::fundstellen::im_feld(m)
}

/// Kommt die Nachricht von der Maus (Klick, Ziehen, Hover, Zoom …)? Nach ihr folgt das
/// Foto der Zeile der Schreibmarke nicht (Task 26): die Zeile steht schon dort.
pub fn maus(n: &SpiegelNachricht) -> bool {
    matches!(
        n,
        SpiegelNachricht::Klick { .. }
            | SpiegelNachricht::Ziehen(_)
            | SpiegelNachricht::Doppelklick(_)
            | SpiegelNachricht::Hover(_)
            | SpiegelNachricht::Zoom { .. }
            | SpiegelNachricht::Verschieben(_)
            | SpiegelNachricht::Feld(_)
            | SpiegelNachricht::Kontextmenue { .. }
    )
}

/// Was eine Änderung der Seite an der Marke liefert: die Auswahl danach und die
/// Wortpaare `(zeile, alt, neu)` für die Zusätze.
type Ergebnis = (Auswahl, Vec<(usize, String, String)>);

pub(crate) fn auswahl_an(m: Marke) -> Auswahl {
    Auswahl { anker: m, marke: m }
}

impl App {
    /// Die offene Seite des Tabs `tab`.
    pub(crate) fn seite_von(&mut self, tab: u64) -> Option<&mut OffeneSeite> {
        self.tab_mit_id(tab)?.offen.as_mut()
    }

    /// Der aktive Tab, wenn die Spiegelseite dort eine Schreibmarke hat und die Abschrift
    /// zu sehen ist.
    pub(crate) fn spiegel_tab(&mut self) -> Option<u64> {
        // E-I2: In der Liste (Spiegelseite nicht zu sehen) wirkt nichts an einer
        // verborgenen Schreibmarke (etwa ⌘F/⌘U auf dem ersten Wort der gewählten Zeile).
        if !self
            .projekt()
            .is_some_and(crate::abschreiben::spiegel_aktiv)
        {
            return None;
        }
        self.navigierbar()?.schreibmarke.as_ref()?;
        self.projekt().map(|t| t.id)
    }

    /// Hat irgendein Tab eine offene Zeile auf der Spiegelseite (dann läuft der Takt der
    /// Tipp-Pause)?
    pub fn spiegel_tippt(&self) -> bool {
        self.tabs.iter().any(|t| match t {
            crate::app::Tab::Projekt(p) => p
                .offen
                .as_ref()
                .is_some_and(|o| o.spiegel.zeile.as_ref().is_some_and(|z| !z.verwaist)),
            crate::app::Tab::Start => false,
        })
    }

    /// Eine Quelle der Wahrheit für „wo wird getippt“: Wählt etwas anderes als die
    /// Spiegelseite eine andere Zeile (Klick ins Foto, Liste, ↑/↓, „Nächste Stelle“,
    /// Alt+↑/↓ …), springt die Schreibmarke an den Anfang dieser Zeile bzw. an die gewählte
    /// Stelle; keine gewählte Zeile, keine Schreibmarke. Ist eine Zeile offen (das
    /// Übernehmen ging nicht), bleibt sie gewählt, wo die Marke steht.
    pub(crate) fn spiegel_abgleichen(&mut self) {
        for t in &mut self.tabs {
            let crate::app::Tab::Projekt(p) = t else {
                continue;
            };
            let Some(o) = p.offen.as_mut() else {
                continue;
            };
            let Some(sm) = o.schreibmarke.as_ref() else {
                continue;
            };
            if sm.schwebend.is_some() {
                continue;
            }
            match &o.spiegel.zeile {
                Some(oz) if oz.neu.is_some() => {
                    o.auswahl = None;
                    continue;
                }
                Some(oz) if !oz.verwaist => {
                    if o.auswahl != Some(oz.zeile) {
                        o.auswahl = Some(oz.zeile);
                        o.stelle = None;
                    }
                    continue;
                }
                _ => {}
            }
            match o.auswahl {
                // Task 26: In Abschreiben bleibt die Schreibmarke immer; wählt nichts eine
                // Zeile (Klick ins Leere), gilt weiter die Zeile der Marke.
                None if p.workspace.mit_marke() => {
                    let i = sm.auswahl.marke.zeile;
                    if i < o.seite.zeilen_anzahl() {
                        o.auswahl = Some(i);
                    } else {
                        o.schreibmarke = None;
                    }
                }
                None => o.schreibmarke = None,
                Some(i) if i != sm.auswahl.marke.zeile => {
                    let pos = o
                        .stelle
                        .and_then(|k| {
                            let m = zeilenmodell_lesen(o.seite.zeile(i)?).ok()?;
                            m.stellen()
                                .into_iter()
                                .find(|st| st.herkunft == Some(k))
                                .map(|st| st.bereich.start)
                        })
                        .unwrap_or(0);
                    o.schreibmarke = Some(Schreibmarke {
                        auswahl: auswahl_an(Marke { zeile: i, pos }),
                        schwebend: None,
                    });
                    o.spiegel.menue = None;
                }
                Some(_) => {}
            }
        }
    }

    /// Esc auf der Spiegelseite: schließt Kontextmenü bzw. Lesarten, sonst übernimmt es die
    /// offene Zeile und nimmt die Schreibmarke weg. `true`, wenn etwas geschah.
    pub(crate) fn spiegel_esc(&mut self) -> bool {
        let Some(tab) = self.projekt().map(|t| t.id) else {
            return false;
        };
        let Some(o) = self.navigierbar() else {
            return false;
        };
        if o.spiegel.menue.take().is_some() {
            return true;
        }
        if o.schreibmarke.is_none() {
            return false;
        }
        // In Abschreiben bleibt die Schreibmarke (Task 26).
        let bleibt = self
            .tab_mit_id(tab)
            .is_some_and(|t| t.workspace.mit_marke());
        if self.spiegel_uebernehmen_in(tab)
            && !bleibt
            && let Some(o) = self.seite_von(tab)
        {
            o.schreibmarke = None;
        }
        true
    }

    /// Übernimmt die offene Zeile im aktiven Tab (siehe [`App::spiegel_uebernehmen_in`]).
    pub(crate) fn spiegel_uebernehmen(&mut self) -> bool {
        match self.projekt().map(|t| t.id) {
            Some(id) => self.spiegel_uebernehmen_in(id),
            None => true,
        }
    }

    /// Übernimmt die offene Zeile der Spiegelseite im Tab `tab` ausdrücklich (ein
    /// Rückgängig-Schritt) und beendet ihre Sitzung (R81: danach das Wortpaar an die
    /// Zusätze und das Angebot „Fundstellen“). `true`, wenn danach keine Zeile mehr offen
    /// ist. Gesperrt (eine andere Seite lädt, Notfassung offen, Notablage wird gelesen), die
    /// Zeile anders geändert oder weg: Meldung, der Text bleibt im Modell, `false`.
    pub(crate) fn spiegel_uebernehmen_in(&mut self, tab: u64) -> bool {
        self.spiegel_uebernehmen_mit(tab, false)
    }

    /// Wie [`App::spiegel_uebernehmen_in`] in einer Tipp-Pause (oder vor einer Änderung aus
    /// dem Feld „Fundstellen“): übernimmt, die Sitzung läuft weiter, kein Wortpaar (R81).
    pub(crate) fn spiegel_pause_uebernehmen_in(&mut self, tab: u64) -> bool {
        self.spiegel_uebernehmen_mit(tab, true)
    }

    fn spiegel_uebernehmen_mit(&mut self, tab: u64, pause: bool) -> bool {
        let Some(t) = self.tab_mit_id(tab) else {
            return true;
        };
        let laedt = t.oeffnet.is_some();
        let Some(o) = t.offen.as_mut() else {
            return true;
        };
        let Some(oz) = o.spiegel.zeile.clone() else {
            // Nach einer Pause ist keine Zeile offen, die Sitzung aber noch.
            if !pause {
                self.sitzung_beenden(tab);
            }
            return true;
        };
        if laedt {
            self.melden(SEITE_LAEDT.t(), false, None);
            return false;
        }
        if o.gesperrt() {
            self.notfassung_melden();
            return false;
        }
        // R74: „Verwerfen“ nennt Tab und Seite; es wirkt nur dort und nur auf eine Zeile,
        // die wirklich nicht mehr übernommen werden kann.
        let verwerfen = Some((
            tr!("Verwerfen", "Discard"),
            Message::Spiegel(SpiegelNachricht::Verwerfen {
                tab,
                rel: o.rel.clone(),
            }),
        ));
        if oz.verwaist {
            let text = oz.text_fuer_meldung();
            self.melden(
                trf!(
                    "{ZEILE_WEG} Dein Text: „{text}“",
                    "{ZEILE_WEG} Your text: “{text}”"
                ),
                true,
                verwerfen,
            );
            return false;
        }
        let mut probe = o.seite.clone();
        let zi = match &oz.neu {
            Some(sw) => {
                if oz.modell.is_empty() {
                    // keine leere Zeile durch bloßes Klicken
                    o.spiegel.zeile = None;
                    if !pause
                        && o.spiegel
                            .sitzung
                            .as_ref()
                            .is_some_and(|s| s.zeile.is_none())
                    {
                        o.spiegel.sitzung = None;
                    }
                    return true;
                }
                neue_zeile(&mut probe, sw)
            }
            None => oz.zeile,
        };
        match feld_uebernehmen(&mut probe, zi, &oz.alt_text, &oz.modell) {
            Err(text) => {
                // Kann nicht mehr gehen (Zeile anders geändert): kein Weitertippen hinein,
                // kein erneuter Versuch im Takt; der Text steht in der Meldung, bis
                // „Verwerfen“.
                if let Some(z) = o.spiegel.zeile.as_mut() {
                    z.verwaist = true;
                }
                let text = trf!(
                    "{text} Dein Text: „{}“",
                    "{text} Your text: “{}”",
                    oz.text_fuer_meldung()
                );
                self.melden(text, true, verwerfen);
                false
            }
            Ok(Uebernahme {
                geaendert: false, ..
            }) if oz.neu.is_none() => {
                o.spiegel.zeile = None;
                if !pause {
                    self.sitzung_beenden(tab);
                }
                true
            }
            Ok(Uebernahme { .. }) => {
                let n = zeilen_nummer(&probe, zi);
                o.spiegel.zeile = None;
                if o.schreibmarke
                    .as_ref()
                    .is_some_and(|s| s.auswahl.marke.zeile == zi)
                {
                    o.auswahl = Some(zi);
                }
                o.aendern_als(&trf!("Zeile {n} bearbeitet", "Line {n} edited"), |s| {
                    *s = probe
                });
                // R81: die Sitzung folgt der Zeile (eine neue ist jetzt angelegt).
                let id = o
                    .seite
                    .zeile(zi)
                    .and_then(|z| z.get("id"))
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                let vermerkt = markiert(&oz.modell);
                let beim_betreten = || stellen_vorher(&oz.alt_text, oz.unsicher_alt.as_ref());
                match o.spiegel.sitzung.as_mut() {
                    Some(s) => {
                        s.zeile = Some(zi);
                        s.id = id;
                        s.vermerkt |= vermerkt;
                        s.stellen = stellen_mitnehmen(&s.stellen, &oz.modell);
                    }
                    None => {
                        o.spiegel.sitzung = Some(Sitzung {
                            zeile: Some(zi),
                            id,
                            text: oz.alt_text.clone(),
                            vermerkt,
                            unsicher: oz.unsicher_alt.clone(),
                            stellen: stellen_mitnehmen(&beim_betreten(), &oz.modell),
                        })
                    }
                }
                if !pause {
                    self.sitzung_beenden(tab);
                }
                if let Some(o) = self.seite_von(tab) {
                    o.schritt_abschliessen();
                }
                true
            }
        }
    }

    /// Setzt die Auswahl der Spiegelseite (Anzeige-Indizes). Verlässt sie die offene
    /// Zeile, wird diese erst übernommen; geht das nicht, bleibt alles (`false`).
    pub(crate) fn spiegel_waehlen(&mut self, tab: u64, a: Auswahl) -> bool {
        let Some(o) = self.seite_von(tab) else {
            return false;
        };
        // R81: auch nach einer Pause (keine Zeile offen) gilt die Zeile der Sitzung.
        let offen = o
            .spiegel
            .zeile
            .as_ref()
            .map(|z| z.zeile)
            .or_else(|| o.spiegel.sitzung.as_ref().and_then(|s| s.zeile));
        if offen.is_some_and(|z| z != a.marke.zeile || z != a.anker.zeile)
            && !self.spiegel_uebernehmen_in(tab)
        {
            return false;
        }
        let Some(o) = self.seite_von(tab) else {
            return false;
        };
        let neu_offen = o.spiegel.zeile.as_ref().is_some_and(|z| z.neu.is_some());
        o.schreibmarke = Some(Schreibmarke {
            auswahl: a,
            schwebend: None,
        });
        if o.auswahl != Some(a.marke.zeile) {
            o.stelle = None;
        }
        o.auswahl = (!neu_offen).then_some(a.marke.zeile);
        if let Some(oz) = o.spiegel.zeile.as_mut() {
            oz.modell.anhaengig_vergessen();
        }
        true
    }

    /// Öffnet die Zeile der Schreibmarke zum Tippen (schwebend: eine neue Zeile in der
    /// Anzeige). Ist eine andere offen, wird sie erst übernommen. `false` (mit Meldung),
    /// wenn es nicht geht.
    fn spiegel_zeile_oeffnen(&mut self, tab: u64) -> bool {
        let jetzt = self.uhr.jetzt();
        let Some(t) = self.tab_mit_id(tab) else {
            return false;
        };
        let Some(o) = t.offen.as_ref() else {
            return false;
        };
        let Some(sm) = o.schreibmarke.clone() else {
            return false;
        };
        // Die erste Zeile einer Seite ohne Text: „Foto durchscheinen“ bleibt, wie es ist.
        let durch =
            (o.durchscheinen.is_none() && ohne_text(&o.seite)).then(|| durchscheinen_an(t, o));
        let ziel = match &sm.schwebend {
            Some(sw) => sw.marke.zeile,
            None => sm.auswahl.marke.zeile,
        };
        if o.spiegel
            .zeile
            .as_ref()
            .is_some_and(|z| z.zeile == ziel && !z.verwaist && sm.schwebend.is_none())
        {
            return true;
        }
        // R81: Nach einer Tipp-Pause geht es in derselben Zeile mit ihrer Sitzung weiter;
        // sonst endet die vorige Sitzung hier.
        let weiter = sm.schwebend.is_none()
            && o.spiegel.zeile.is_none()
            && o.spiegel
                .sitzung
                .as_ref()
                .is_some_and(|s| s.zeile == Some(ziel));
        if !weiter && !self.spiegel_uebernehmen_in(tab) {
            return false;
        }
        let Some(o) = self.seite_von(tab) else {
            return false;
        };
        let oz = match sm.schwebend {
            Some(sw) => {
                let m = Marke {
                    zeile: sw.marke.zeile,
                    pos: 0,
                };
                o.schreibmarke = Some(Schreibmarke {
                    auswahl: auswahl_an(m),
                    schwebend: None,
                });
                o.auswahl = None;
                OffeneZeile {
                    zeile: sw.marke.zeile,
                    modell: Zeilenmodell::default(),
                    alt_text: String::new(),
                    id: None,
                    neu: Some(sw),
                    zuletzt: jetzt,
                    stand: naechster_stand(),
                    verwaist: false,
                    unsicher_alt: None,
                }
            }
            None => {
                let Some(z) = o.seite.zeile(ziel) else {
                    return false;
                };
                let Ok(modell) = zeilenmodell_lesen(z) else {
                    self.melden(NUR_QUELLTEXT.t(), false, None);
                    return false;
                };
                OffeneZeile {
                    zeile: ziel,
                    alt_text: z
                        .get("text")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                    id: z.get("id").and_then(Value::as_str).map(str::to_owned),
                    unsicher_alt: z.get("unsicher").cloned(),
                    modell,
                    neu: None,
                    zuletzt: jetzt,
                    stand: naechster_stand(),
                    verwaist: false,
                }
            }
        };
        if let Some(d) = durch {
            o.durchscheinen = Some(d);
        }
        if o.spiegel.sitzung.is_none() {
            o.spiegel.sitzung = Some(Sitzung {
                zeile: oz.neu.is_none().then_some(oz.zeile),
                id: oz.id.clone(),
                text: oz.alt_text.clone(),
                vermerkt: false,
                unsicher: oz.unsicher_alt.clone(),
                stellen: stellen_vorher(&oz.alt_text, oz.unsicher_alt.as_ref()),
            });
        }
        o.spiegel.zeile = Some(oz);
        true
    }

    /// R81: Beendet die Sitzung der Spiegelseite im Tab `tab`: Wortpaar aus dem Text beim
    /// Betreten gegen den Text jetzt an die Zusätze, das Angebot „Fundstellen“ (über
    /// [`App::wort_geaendert`]). Nicht bei geänderten Vermerken.
    pub(crate) fn sitzung_beenden(&mut self, tab: u64) {
        let Some(o) = self.seite_von(tab) else {
            return;
        };
        let Some(s) = o.spiegel.sitzung.take() else {
            return;
        };
        let Some(zi) = s.zeile else {
            return;
        };
        let seite = &o.seite;
        let zi =
            s.id.as_deref()
                .and_then(|id| {
                    (0..seite.zeilen_anzahl()).find(|&i| {
                        seite
                            .zeile(i)
                            .and_then(|z| z.get("id"))
                            .and_then(Value::as_str)
                            == Some(id)
                    })
                })
                .unwrap_or(zi);
        let gelesen = o.getippte_lesungen(zi, &s.stellen);
        if s.vermerkt {
            return;
        }
        let Some(jetzt) = o
            .seite
            .zeile(zi)
            .and_then(|z| z.get("text"))
            .and_then(Value::as_str)
            .map(str::to_owned)
        else {
            return;
        };
        if jetzt == s.text {
            return;
        }
        let mut vorher = serde_json::Map::new();
        vorher.insert("text".into(), Value::String(s.text.clone()));
        if let Some(u) = s.unsicher {
            vorher.insert("unsicher".into(), u);
        }
        if let Some((alt, neu)) = woerter_ohne_kurzschrift(&vorher, &jetzt) {
            self.wort_in_zeile(tab, zi, &alt, &neu);
        }
        self.gelesene_anbieten(tab, &gelesen);
    }

    /// Nach getippten Lesungen: Stehen dieselben unsicheren Stellen anderswo, bietet der Dialog
    /// „Fundstellen“ sie an, falls er nicht schon offen ist.
    pub(crate) fn gelesene_anbieten(&mut self, tab: u64, gelesen: &[Getippt]) {
        if let (None, [eine]) = (&self.fundstellen, gelesen) {
            self.gleiche_stelle_anbieten(tab, &eine.stelle, eine.zeichen.as_deref(), &eine.lesung);
        }
    }

    /// Eine Bearbeitung in der offenen Zeile: `f` bekommt das Modell, die Markierung
    /// `von..bis` (in der Zeile, aus Platzhaltern heraus erweitert) und die Platzhalter;
    /// es gibt die Marke danach zurück (`None`: abgelehnt, Meldung `nein`, nichts ändert
    /// sich). Gesperrt: Meldung, nichts.
    fn spiegel_in_zeile(
        &mut self,
        nein: &str,
        f: impl FnOnce(&mut Zeilenmodell, usize, usize, &[Range<usize>]) -> Option<usize>,
    ) {
        let Some(tab) = self.spiegel_tab() else {
            return;
        };
        if let Some(o) = self.seite_von(tab) {
            o.spiegel.menue = None;
        }
        if self.laedt_sperrt() {
            return;
        }
        let war_offen = self
            .seite_von(tab)
            .is_some_and(|o| o.spiegel.zeile.is_some());
        if !self.spiegel_zeile_oeffnen(tab) {
            return;
        }
        let jetzt = self.uhr.jetzt();
        let Some(o) = self.seite_von(tab) else {
            return;
        };
        let ph = platzhalter(&anzeige(o), o.spiegel.zeile.as_ref().map_or(0, |z| z.zeile));
        let (Some(sm), Some(oz)) = (o.schreibmarke.as_mut(), o.spiegel.zeile.as_mut()) else {
            return;
        };
        let a = sm.auswahl;
        let (von, bis) = (a.anker.pos.min(a.marke.pos), a.anker.pos.max(a.marke.pos));
        let (von, bis) = (
            einrasten(&ph, von, Some(false)),
            einrasten(&ph, bis, Some(true)),
        );
        let mut m = oz.modell.clone();
        match f(&mut m, von, bis, &ph) {
            Some(pos) => {
                oz.modell = m;
                oz.zuletzt = jetzt;
                oz.stand = naechster_stand();
                let marke = Marke {
                    zeile: oz.zeile,
                    pos,
                };
                sm.auswahl = auswahl_an(marke);
                // Eine neue Zeile, die wieder leer ist, gibt es nicht: zurück zur
                // schwebenden Marke.
                if oz.modell.is_empty()
                    && let Some(sw) = oz.neu.clone()
                {
                    o.spiegel.zeile = None;
                    o.schreibmarke = Some(Schreibmarke {
                        auswahl: auswahl_an(sw.marke),
                        schwebend: Some(sw),
                    });
                }
            }
            None => {
                if !war_offen && oz.neu.is_some() {
                    let sw = oz.neu.clone();
                    o.spiegel.zeile = None;
                    if let Some(sw) = sw {
                        o.schreibmarke = Some(Schreibmarke {
                            auswahl: auswahl_an(sw.marke),
                            schwebend: Some(sw),
                        });
                    }
                }
                self.melden(nein, false, None);
            }
        }
    }

    /// Text an der Schreibmarke (Tippen, Eingabemethode): ersetzt die Markierung.
    pub(crate) fn spiegel_tippen(&mut self, text: &str) {
        self.spiegel_text(text, false);
    }

    /// Wie [`App::spiegel_tippen`]; mit `aussen` (Diktat) kommt der Text hinter eine Stelle
    /// `[?…]`, die an der Schreibmarke endet, nie hinein.
    pub(crate) fn spiegel_text(&mut self, text: &str, aussen: bool) {
        if text.is_empty() {
            return;
        }
        let ueber_zeilen = self
            .navigierbar()
            .and_then(|o| o.schreibmarke.as_ref())
            .is_some_and(|s| {
                s.schwebend.is_none() && s.auswahl.anker.zeile != s.auswahl.marke.zeile
            });
        // Über Zeilen markiert: erst löschen (ein Schritt), dann in der Zeile tippen – als
        // Text, nie als Auszeichnung gelesen.
        if ueber_zeilen
            && !self.spiegel_seite(
                tr!("Text gelöscht", "Text deleted"),
                ABGELEHNT.t(),
                |s, a| {
                    let b = auswahl_loeschen(s, &a)?;
                    Some((auswahl_an(b.marke), b.woerter))
                },
            )
        {
            return;
        }
        self.spiegel_in_zeile(ABGELEHNT.t(), |m, von, bis, ph| {
            let vorher = m.len();
            let ok = if ph.iter().any(|r| r.start < bis && von < r.end) {
                // Die Markierung nimmt einen Platzhalter: erst löschen, dann draußen tippen.
                m.loeschen(von, bis) && {
                    m.anhaengig_vergessen();
                    m.einfuegen_aussen(von, text)
                }
            } else if von == bis && (aussen || ph.iter().any(|r| r.end == von)) {
                m.einfuegen_aussen(von, text)
            } else {
                m.ersetzen(von, bis, text)
            };
            ok.then(|| (bis + m.len()).saturating_sub(vorher))
        });
    }

    /// ⌫ (`rueck`) bzw. Entf an der Schreibmarke.
    fn spiegel_loeschen(&mut self, rueck: bool) {
        let Some(tab) = self.spiegel_tab() else {
            return;
        };
        let Some(o) = self.seite_von(tab) else {
            return;
        };
        let Some(sm) = o.schreibmarke.clone().filter(|s| s.schwebend.is_none()) else {
            return;
        };
        let a = sm.auswahl;
        if a.anker.zeile != a.marke.zeile {
            self.spiegel_seite(
                tr!("Text gelöscht", "Text deleted"),
                ABGELEHNT.t(),
                |s, a| {
                    let b = auswahl_loeschen(s, &a)?;
                    Some((auswahl_an(b.marke), b.woerter))
                },
            );
            return;
        }
        let laenge = zeilen_laenge(&anzeige(o), a.marke.zeile);
        if a.anker == a.marke {
            if rueck && a.marke.pos == 0 {
                self.spiegel_seite(
                    tr!("Zeilen zusammengeführt", "Lines merged"),
                    "",
                    |s, a| Some((auswahl_an(ruecktaste_am_anfang(s, a.marke)?), Vec::new())),
                );
                return;
            }
            if !rueck && a.marke.pos >= laenge {
                self.spiegel_seite(
                    tr!("Zeilen zusammengeführt", "Lines merged"),
                    "",
                    |s, a| Some((auswahl_an(entf_am_ende(s, a.marke)?), Vec::new())),
                );
                return;
            }
        }
        self.spiegel_in_zeile(ABGELEHNT.t(), |m, von, bis, ph| {
            let (a, b) = if von < bis {
                (von, bis)
            } else if rueck {
                let p = von - 1;
                ph.iter()
                    .find(|r| r.contains(&p))
                    .map_or((p, von), |r| (r.start, r.end))
            } else {
                ph.iter()
                    .find(|r| r.contains(&von))
                    .map_or((von, von + 1), |r| (r.start, r.end))
            };
            let platz = ph.iter().any(|r| r.start < b && a < r.end);
            m.loeschen(a, b).then(|| {
                if platz {
                    m.anhaengig_vergessen();
                }
                a
            })
        });
    }

    /// Eine Änderung der Seite an der Schreibmarke (Zeilenaktion, Einfügen, Format …):
    /// erst die offene Zeile übernehmen, dann `f` auf einer Kopie; nur ganz übernommen
    /// (ein Rückgängig-Schritt `titel`), danach die Wortpaare an die Zusätze. `None` aus `f`:
    /// nichts ändert sich, Meldung `nein` (leer: keine). Bleibt die Seite gleich (etwa
    /// Enter springt nur), bewegt sich nur die Marke. `true`, wenn `f` gelang.
    fn spiegel_seite(
        &mut self,
        titel: &str,
        nein: &str,
        f: impl FnOnce(&mut Seite, Auswahl) -> Option<Ergebnis>,
    ) -> bool {
        let Some(tab) = self.spiegel_tab() else {
            return false;
        };
        if let Some(o) = self.seite_von(tab) {
            o.spiegel.menue = None;
        }
        if self.laedt_sperrt() || !self.spiegel_uebernehmen_in(tab) {
            return false;
        }
        let Some(o) = self.seite_von(tab) else {
            return false;
        };
        let Some(sm) = o.schreibmarke.clone() else {
            return false;
        };
        let nummern = crate::zeilenlage::zeilen_nummern(&o.seite);
        let rel = o.rel.clone();
        let mut probe = o.seite.clone();
        let a = match &sm.schwebend {
            Some(sw) => auswahl_an(Marke {
                zeile: neue_zeile(&mut probe, sw),
                pos: 0,
            }),
            None => sm.auswahl,
        };
        let Some((neu, woerter)) = f(&mut probe, a) else {
            if !nein.is_empty() {
                self.melden(nein, false, None);
            }
            return false;
        };
        let geaendert = probe != o.seite;
        if geaendert {
            o.aendern_als(titel, |s| *s = probe);
        }
        o.schreibmarke = Some(Schreibmarke {
            auswahl: neu,
            schwebend: None,
        });
        o.auswahl = Some(neu.marke.zeile);
        o.stelle = None;
        for (zi, alt, neu) in woerter {
            self.wort_geaendert(tab, zi, &alt, &neu);
        }
        // Task 27: Enter, Zusammenführen … nummerieren neu.
        if geaendert {
            self.neunummerierung_melden(&rel, &nummern);
        }
        if geaendert && let Some(o) = self.seite_von(tab) {
            o.schritt_abschliessen();
        }
        true
    }

    /// Ein Format aus dem Band, eines Kürzels oder des Kontextmenüs auf die
    /// Markierung (ohne Markierung: das Wort an der Marke), auch über mehrere Zeilen. Ein
    /// eigener Rückgängig-Schritt; die offene Zeile wird vorher übernommen.
    pub(crate) fn spiegel_formatieren(&mut self, art: Option<FormatArt>) {
        let titel = match art {
            Some(a) => trf!("Format: {}", "Format: {}", knopf_name(a)),
            None => tr!("Format entfernt", "Formatting cleared").to_owned(),
        };
        let nein = match art {
            Some(a) => trf!(
                "„{}“ geht hier nicht, ohne Auszeichnung zu verlieren.",
                "“{}” is not possible here without losing markup.",
                knopf_name(a)
            ),
            None => tr!(
                "Hier ist keine Formatierung.",
                "There is no formatting here."
            )
            .to_owned(),
        };
        self.spiegel_seite(&titel, &nein, |s, a| {
            let (v, b) = (a.anker.min(a.marke), a.anker.max(a.marke));
            let ph_v = platzhalter(s, v.zeile);
            let ph_b = platzhalter(s, b.zeile);
            let v = Marke {
                zeile: v.zeile,
                pos: einrasten(&ph_v, v.pos, Some(false)),
            };
            let b = Marke {
                zeile: b.zeile,
                pos: einrasten(&ph_b, b.pos, Some(true)),
            };
            let mut ende = b;
            for i in v.zeile..=b.zeile {
                let z = s.zeile(i)?;
                let alt = z
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let mut m = zeilenmodell_lesen(z).ok()?;
                let n = m.len();
                let von = if i == v.zeile { v.pos } else { 0 };
                let bis = if i == b.zeile { b.pos } else { n };
                if v.zeile != b.zeile && von >= bis {
                    continue;
                }
                let ok = match art {
                    Some(art) => m.umschalten(von, bis, art),
                    None => m.formatierung_entfernen(von, bis),
                };
                if !ok {
                    return None;
                }
                if i == b.zeile {
                    ende.pos = (b.pos + m.len()).saturating_sub(n);
                }
                feld_uebernehmen(s, i, &alt, &m).ok()?;
            }
            // Gleicher Text: dieselbe Markierung; sonst die Marke dahinter.
            let neu = if ende == b {
                Auswahl {
                    anker: a.anker,
                    marke: a.marke,
                }
            } else {
                auswahl_an(ende)
            };
            Some((neu, Vec::new()))
        });
    }

    /// Kreismarke bzw. Spaltentrenner an der Marke (wie Tippen).
    pub(crate) fn spiegel_zeichen(&mut self, kreis: bool) {
        self.spiegel_in_zeile(ABGELEHNT.t(), |m, von, _bis, ph| {
            let ok = if kreis && ph.iter().any(|r| r.end == von) {
                // Hinter `∿` nie in die Kurzschrift-Stelle hinein (E-I1).
                m.kreismarke_einfuegen_aussen(von)
            } else if kreis {
                m.kreismarke_einfuegen(von)
            } else {
                m.tab_einfuegen(von)
            };
            ok.then_some(von + 1)
        });
    }

    /// Enter an der Marke (Zeilen per Tastatur, über `schreibmarke::enter`).
    fn spiegel_enter(&mut self) {
        self.spiegel_seite(tr!("Neue Zeile", "New line"), ABGELEHNT.t(), |s, a| {
            let mut w = Vec::new();
            let mut m = a.marke;
            if a.anker != a.marke {
                let b = auswahl_loeschen(s, &a)?;
                w = b.woerter;
                m = b.marke;
            }
            Some((auswahl_an(enter(s, m)), w))
        });
    }

    /// Diktat (Etappe B): `text` an der Schreibmarke, wie getippt (ohne Marke: am Ende der
    /// gewählten Zeile). Ein `\n` wirkt wie [`App::zeilenende`].
    pub fn text_an_marke(&mut self, text: &str) {
        if let Some(o) = self.navigierbar()
            && o.schreibmarke.is_none()
            && let Some(i) = o.auswahl
        {
            let m = Marke {
                zeile: i,
                pos: zeilen_laenge(&o.seite, i),
            };
            o.schreibmarke = Some(Schreibmarke {
                auswahl: auswahl_an(m),
                schwebend: None,
            });
        }
        for (k, stueck) in text.split('\n').enumerate() {
            if k > 0 {
                self.zeilenende();
            }
            self.spiegel_tippen(stueck.strip_suffix('\r').unwrap_or(stueck));
        }
    }

    /// Diktat-Befehl „neue Zeile“ (Etappe B): wie Enter am Zeilenende. Am Ende eines
    /// Feldes geht es im nächsten Feld der Lesereihenfolge weiter, wenn dessen erste Zeile
    /// leer ist (erkannte, noch leere Zeilen werden so nacheinander gefüllt).
    /// `false`, wenn es nicht ging (mit Meldung).
    pub fn zeilenende(&mut self) -> bool {
        self.spiegel_seite(tr!("Neue Zeile", "New line"), ABGELEHNT.t(), |s, a| {
            let i = a.marke.zeile;
            let zuo = zuordnung(s);
            let letzte = zuo.get(i + 1).is_none_or(|f| Some(f) != zuo.get(i));
            if letzte
                && let Some(&f) = zuo.get(i)
                && let Some(j) = zuo.iter().position(|&g| g == f + 1)
                && klartext(s, j)
                    .iter()
                    .all(|c| c.is_whitespace() && *c != '\t')
            {
                return Some((auswahl_an(Marke { zeile: j, pos: 0 }), Vec::new()));
            }
            Some((auswahl_an(kern::zeilenende(s, a.marke)), Vec::new()))
        })
    }

    /// Nachrichten des Bearbeitens (Task 25h) der Spiegelseite.
    pub(crate) fn spiegel_bearbeiten(&mut self, n: SpiegelNachricht) -> Task<Message> {
        match n {
            SpiegelNachricht::Tippen(text) => self.spiegel_tippen(&text),
            SpiegelNachricht::Ruecktaste => self.spiegel_loeschen(true),
            SpiegelNachricht::Entf => self.spiegel_loeschen(false),
            SpiegelNachricht::Enter => self.spiegel_enter(),
            SpiegelNachricht::Bewegen { wohin, erweitern } => {
                self.spiegel_bewegen_zu(wohin, erweitern)
            }
            SpiegelNachricht::Gehe { marke, erweitern } => {
                if let Some(tab) = self.spiegel_tab()
                    && let Some(o) = self.seite_von(tab)
                    && let Some(sm) = o.schreibmarke.clone()
                {
                    let s = anzeige(o);
                    let anker = if erweitern && sm.schwebend.is_none() {
                        sm.auswahl.anker
                    } else {
                        marke
                    };
                    let hin = erweitern.then_some(marke > anker);
                    let marke = eingerastet(&s, marke, hin);
                    drop(s);
                    self.spiegel_waehlen(tab, Auswahl { anker, marke });
                }
            }
            SpiegelNachricht::AllesWaehlen => {
                if let Some(tab) = self.spiegel_tab()
                    && let Some(o) = self.seite_von(tab)
                    && let Some(sm) = o.schreibmarke.clone().filter(|s| s.schwebend.is_none())
                {
                    let s = anzeige(o);
                    let zuo = zuordnung(&s);
                    let i = sm.auswahl.marke.zeile;
                    if let Some(&f) = zuo.get(i) {
                        let erste = zuo.iter().position(|&g| g == f).unwrap_or(i);
                        let letzte = zuo.iter().rposition(|&g| g == f).unwrap_or(i);
                        let a = Auswahl {
                            anker: Marke {
                                zeile: erste,
                                pos: 0,
                            },
                            marke: Marke {
                                zeile: letzte,
                                pos: zeilen_laenge(&s, letzte),
                            },
                        };
                        drop(s);
                        self.spiegel_waehlen(tab, a);
                    }
                }
            }
            SpiegelNachricht::Kopieren => {
                if let Some(text) = self.navigierbar().and_then(|o| kopiertext(o)) {
                    return iced::clipboard::write(text);
                }
            }
            SpiegelNachricht::Ausschneiden => {
                let Some(text) = self.navigierbar().and_then(|o| kopiertext(o)) else {
                    return Task::none();
                };
                let geschnitten =
                    self.spiegel_seite(tr!("Ausgeschnitten", "Cut"), ABGELEHNT.t(), |s, a| {
                        let b = auswahl_loeschen(s, &a)?;
                        Some((auswahl_an(b.marke), b.woerter))
                    });
                if geschnitten {
                    return iced::clipboard::write(text);
                }
            }
            SpiegelNachricht::Einfuegen(None) => {
                if self.spiegel_tab().is_some() {
                    return iced::clipboard::read().map(|t| {
                        Message::Spiegel(SpiegelNachricht::Einfuegen(Some(t.unwrap_or_default())))
                    });
                }
            }
            SpiegelNachricht::Einfuegen(Some(text)) => {
                if text.is_empty() {
                    return Task::none();
                }
                self.spiegel_seite(tr!("Eingefügt", "Pasted"), ABGELEHNT.t(), |s, a| {
                    let mut w = Vec::new();
                    let mut m = a.marke;
                    if a.anker != a.marke {
                        let b = auswahl_loeschen(s, &a)?;
                        w = b.woerter;
                        m = b.marke;
                    }
                    let c = einfuegen(s, m, &text)?;
                    w.extend(c.woerter);
                    Some((auswahl_an(c.marke), w))
                });
            }
            SpiegelNachricht::Format(art) => return self.formatieren_knopf(art),
            SpiegelNachricht::Pause(jetzt) => {
                for tab in self.tab_ids() {
                    let bereit = self.tab_mit_id(tab).is_some_and(|t| {
                        t.oeffnet.is_none()
                            && t.offen.as_ref().is_some_and(|o| {
                                !o.gesperrt()
                                    && o.spiegel.zeile.as_ref().is_some_and(|z| {
                                        !z.verwaist
                                            && jetzt.saturating_duration_since(z.zuletzt) >= PAUSE
                                    })
                            })
                    });
                    if bereit {
                        // R81: übernehmen ohne Wortpaar, die Sitzung läuft weiter.
                        self.spiegel_pause_uebernehmen_in(tab);
                    }
                }
            }
            SpiegelNachricht::Kontextmenue { ort, marke } => {
                let Some(tab) = self
                    .navigierbar()
                    .map(|_| ())
                    .and(self.projekt().map(|t| t.id))
                else {
                    return Task::none();
                };
                if let Some(m) = marke {
                    let drin = self
                        .seite_von(tab)
                        .and_then(|o| o.schreibmarke.as_ref())
                        .is_some_and(|s| {
                            let a = s.auswahl;
                            s.schwebend.is_none()
                                && a.anker.min(a.marke) <= m
                                && m <= a.anker.max(a.marke)
                        });
                    if !drin {
                        let m = match self.seite_von(tab) {
                            Some(o) => eingerastet(&anzeige(o), m, None),
                            None => m,
                        };
                        if !self.spiegel_waehlen(tab, auswahl_an(m)) {
                            return Task::none();
                        }
                    }
                }
                if let Some(o) = self.seite_von(tab)
                    && o.schreibmarke
                        .as_ref()
                        .is_some_and(|s| s.schwebend.is_none())
                {
                    o.spiegel.menue = Some(ort);
                    o.spiegel.uebernehmen = None;
                }
            }
            SpiegelNachricht::UebernehmenAls(ziel) => {
                if let Some(o) = self.projekt_mut().and_then(|t| t.offen.as_mut()) {
                    o.spiegel.uebernehmen = Some(Zielwahl { ziel });
                }
            }
            SpiegelNachricht::UebernehmenBei(_)
                if self.projekt().is_some_and(|t| {
                    t.workspace != crate::app::Workspace::Eintragen
                        && crate::app::Workspace::gibt_es(t, crate::app::Workspace::Eintragen)
                }) =>
            {
                self.melden(
                    tr!(
                        "Einträge machst du in „Eintragen“.",
                        "You make entries in “Add entries”."
                    ),
                    false,
                    Some((
                        tr!("Dorthin", "Go there"),
                        Message::WorkspaceWaehlen(crate::app::Workspace::Eintragen),
                    )),
                );
            }
            SpiegelNachricht::UebernehmenBei(ort) => {
                let Some(tab) = self.spiegel_tab() else {
                    return Task::none();
                };
                // Ohne Markierung gilt das Wort an der Schreibmarke.
                if let Some(o) = self.seite_von(tab)
                    && kopiertext(o).is_none()
                    && let Some(m) = (o.schreibmarke.as_ref())
                        .filter(|s| s.schwebend.is_none())
                        .map(|s| s.auswahl.marke)
                {
                    let wort = super::wort_um(&anzeige(o), m);
                    if !self.spiegel_waehlen(tab, wort) {
                        return Task::none();
                    }
                }
                let geht = self
                    .tab_mit_id(tab)
                    .and_then(|t| menue_uebernehmen(t, t.offen.as_ref()?))
                    .is_some_and(|m| m.nachricht.is_some());
                if geht && let Some(o) = self.seite_von(tab) {
                    o.spiegel.menue = Some(ort);
                    o.spiegel.uebernehmen = Some(Zielwahl { ziel: None });
                }
            }
            SpiegelNachricht::UebernehmenTaste(griff) => {
                let m = self.projekt().and_then(|tab| {
                    let o = tab.offen.as_ref()?;
                    o.spiegel.menue?;
                    let ziel = o.spiegel.uebernehmen.as_ref()?.ziel.as_ref();
                    let k = Kontext {
                        projekt: &tab.projekt,
                        seite: Some(o),
                        workspace: tab.workspace,
                    };
                    (tab.zusaetze.iter()).find_map(|z| z.uebernehmen_taste(&k, ziel, griff))
                });
                if let Some(m) = m {
                    return self.update(m);
                }
            }
            SpiegelNachricht::MenueZu => {
                if let Some(o) = self.projekt_mut().and_then(|t| t.offen.as_mut()) {
                    o.spiegel.menue = None;
                }
            }
            SpiegelNachricht::TextTiefer => {
                self.spiegel_seite(
                    tr!("Text eine Zeile tiefer", "Text one line down"),
                    "",
                    |s, a| {
                        let i = a.marke.zeile;
                        text_tiefer(s, i).then_some(())?;
                        let runter = |m: Marke| {
                            if m.zeile >= i {
                                Marke {
                                    zeile: m.zeile + 1,
                                    ..m
                                }
                            } else {
                                m
                            }
                        };
                        Some((
                            Auswahl {
                                anker: runter(a.anker),
                                marke: runter(a.marke),
                            },
                            Vec::new(),
                        ))
                    },
                );
            }
            SpiegelNachricht::TextHoeher => {
                let moeglich = self.navigierbar().is_some_and(|o| hoeher_moeglich(o));
                if !moeglich {
                    if let Some(o) = self.projekt_mut().and_then(|t| t.offen.as_mut()) {
                        o.spiegel.menue = None;
                    }
                    self.melden(HOEHER_GESPERRT.t(), false, None);
                    return Task::none();
                }
                self.spiegel_seite(
                    tr!("Text eine Zeile höher", "Text one line up"),
                    HOEHER_GESPERRT.t(),
                    |s, a| {
                        let i = a.marke.zeile;
                        text_hoeher(s, i).then_some(())?;
                        Some((
                            auswahl_an(Marke {
                                zeile: i - 1,
                                pos: a.marke.pos,
                            }),
                            Vec::new(),
                        ))
                    },
                );
            }
            SpiegelNachricht::ImQuelltext => {
                let Some(tab) = self.spiegel_tab() else {
                    return Task::none();
                };
                if let Some(o) = self.seite_von(tab) {
                    o.spiegel.menue = None;
                }
                if !self.spiegel_uebernehmen_in(tab) {
                    return Task::none();
                }
                let Some(i) = self
                    .seite_von(tab)
                    .and_then(|o| o.schreibmarke.as_ref())
                    .map(|s| s.auswahl.marke.zeile)
                else {
                    return Task::none();
                };
                let task = self.editor_nachricht(Message::Bearbeiten(i));
                if self.editor().is_some_and(|e| !e.quelltext) {
                    let umschalten = self.editor_nachricht(Message::QuelltextUmschalten);
                    return Task::batch([task, umschalten]);
                }
                return task;
            }
            SpiegelNachricht::FokusWeg => {
                if let Some(o) = self.projekt_mut().and_then(|t| t.offen.as_mut()) {
                    o.spiegel.fokus = false;
                }
            }
            SpiegelNachricht::Verwerfen { tab, rel } => {
                let Some(o) = self
                    .tab_mit_id(tab)
                    .and_then(|t| t.offen.as_mut())
                    .filter(|o| o.rel == rel)
                else {
                    return Task::none();
                };
                if o.spiegel.zeile.as_ref().is_some_and(|z| z.verwaist) {
                    o.spiegel.zeile = None;
                    o.spiegel.sitzung = None;
                    o.spiel_klemmen_nach_verwerfen();
                    self.meldung = None;
                }
            }
            _ => {}
        }
        Task::none()
    }

    /// ←/→/Pos1/Ende (mit ⇧ markierend). Ohne ⇧ fällt eine Markierung zuerst auf ihren
    /// Anfang bzw. ihr Ende.
    fn spiegel_bewegen_zu(&mut self, wohin: Wohin, erweitern: bool) {
        let Some(tab) = self.spiegel_tab() else {
            return;
        };
        let Some(o) = self.seite_von(tab) else {
            return;
        };
        let Some(sm) = o.schreibmarke.clone().filter(|s| s.schwebend.is_none()) else {
            return;
        };
        let a = sm.auswahl;
        let neu =
            if !erweitern && a.anker != a.marke && matches!(wohin, Wohin::Links | Wohin::Rechts) {
                let ziel = if wohin == Wohin::Links {
                    a.anker.min(a.marke)
                } else {
                    a.anker.max(a.marke)
                };
                auswahl_an(ziel)
            } else {
                let m = bewegt(&anzeige(o), a.marke, wohin);
                Auswahl {
                    anker: if erweitern { a.anker } else { m },
                    marke: m,
                }
            };
        self.spiegel_waehlen(tab, neu);
    }
}

impl OffeneSeite {
    /// Nach „Verwerfen“ einer offenen Zeile: eine Schreibmarke in einer Zeile, die es nur
    /// in der Anzeige gab, fällt weg.
    fn spiel_klemmen_nach_verwerfen(&mut self) {
        let n = self.seite.zeilen_anzahl();
        if self
            .schreibmarke
            .as_ref()
            .is_some_and(|s| s.schwebend.is_none() && s.auswahl.marke.zeile >= n)
        {
            self.schreibmarke = None;
        }
    }
}
