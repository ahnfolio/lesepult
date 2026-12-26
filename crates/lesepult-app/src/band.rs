//! Das Band (Task 25o, Entwurf „Variante A“): die Werkzeugleiste von Prüfen und Abschreiben mit
//! Symbolen in Gruppen, wie in Word. Es ist immer da und immer gleich hoch ([`HOEHE`]) – auch
//! beim Tippen, im Feld der Liste und mit aktivem Werkzeug.
//!
//! * **Modus** (Auswahl der Bereiche), dann [`gruppen`]: Lesung, Schrift, Lage
//!   im Text, Zusätze (nur, was die eingeschalteten Zusätze mitbringen), Felder und Zeilen.
//! * Jeder Knopf ([`BandKnopf`]) hat Symbol und kurzes Wort; Erklärung und Taste (aus
//!   [`crate::hilfe::KUERZEL`]) stehen im Tooltip. Nicht anwendbar ist er aus, und der Tooltip
//!   nennt den Grund – bei Lagen aus einem ungeprüften Foto den von Ruling R102.
//! * **Schmale Fenster:** Reicht die Breite nicht, rücken die Gruppen in fester Reihenfolge
//!   zusammen ([`stufen`]): erst ohne Wort, dann als Auswahl je Gruppe. Die Breiten sind
//!   gemessen, nicht geschätzt ([`wortbreite`]).
//! * Das Band nimmt jeden Klick auf seiner Fläche: Fokus und Auswahl der Spiegelseite
//!   bleiben, die Formatknöpfe wirken auf die Auswahl dort.

use std::cell::RefCell;
use std::collections::HashMap;

use iced::widget::{
    Column, Id, Row, button, column, container, opaque, responsive, row, space, text,
};
use iced::{Alignment, Color, Element, Length, Padding};
use lesepult_kern::zeilenmodell::FormatArt;

use crate::abschreiben::{AbschreibenNachricht, spiegel_aktiv};
use crate::app::{Menue, Message, Workspace};
use crate::editor::{IM_QUELLTEXT, zusatz_knoepfe};
use crate::felder_werkzeug::{self, FeldNachricht, lage_sperrgrund, sperrgrund};
use crate::hilfe;
use crate::kontextleiste::{LAGE, LESUNG, SCHRIFT, kuerzel};
use crate::layout_vorschau::VorschauNachricht;
use crate::projekt::ProjektTab;
use crate::spiegelseite::SpiegelNachricht;
use crate::zusaetze::kontext::Kontext;
use gestalt::{halbfett, hinweis, hinweis_mit_titel, linie, pfad, stil, symbol, symbole};

/// Höhe des Bands (ohne die Linie darunter).
pub const HOEHE: f32 = 104.0;
/// Höhe der Leiste in „Seiten“ (nur der Modus).
pub const HOEHE_SEITEN: f32 = 56.0;

/// Das Band (für Tests).
pub const BAND: Id = Id::new("band");
/// Der Knopf „Prüfen ▾“.
pub const MODUS: Id = Id::new("band-modus");

/// Höhe eines Knopfs; drei stehen übereinander.
const ZEILE: f32 = 23.0;
const REIHEN: usize = 3;
/// Schriftgröße der Knöpfe und der Gruppennamen (Entwurf).
const SCHRIFT_KNOPF: f32 = 12.5;
const SCHRIFT_GRUPPE: f32 = 11.5;
const SYMBOL: f32 = 16.0;
/// Innenabstand eines Knopfs, Abstand Symbol–Wort.
const KNOPF_RAND: f32 = 7.0;
const KNOPF_ABSTAND: f32 = 6.0;
/// Rand einer Gruppe links und rechts, Abstand ihrer Spalten, Rand des Bands.
const GRUPPE_RAND: f32 = 4.0;
/// Rand einer Gruppe oben.
const GRUPPE_OBEN: f32 = 7.0;
const SPALTEN_ABSTAND: f32 = 2.0;
const BAND_RAND: f32 = 6.0;
/// Breite des Knopfs „Modus“ (für das längste Wort, damit nichts springt).
const MODUS_BREITE: f32 = 142.0;
/// Höhe von „Seiten“ und „Modus“, in jedem Bereich gleich.
pub const MODUS_HOEHE: f32 = 34.0;
/// Abstand zwischen „Seiten“ und „Modus“.
const MODUS_ABSTAND: f32 = 6.0;
/// Breite der Gruppe „Modus“ (ohne Rand).
const MODUS_GRUPPE: f32 = crate::seitenleiste::KNOPF_BREITE + MODUS_ABSTAND + MODUS_BREITE;
/// Breite der aufgeklappten Auswahl einer Gruppe.
const MENUE_BREITE: f32 = 230.0;

/// Gründe ausgeschalteter Knöpfe.
pub const ERST_SEITE: &str = "Erst eine Seite öffnen (Modus „Seiten“).";
pub const ERST_ZEILE: &str = "Erst in der Abschrift in eine Zeile klicken.";
pub const ERST_BEARBEITEN: &str = "Erst eine Zeile der Liste bearbeiten (Doppelklick oder Enter).";

/// Die Gruppen des Bands (ohne „Modus“).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum GruppeArt {
    Lesung,
    Schrift,
    Lage,
    Zusaetze,
    Felder,
}

impl GruppeArt {
    pub fn name(self) -> &'static str {
        match self {
            GruppeArt::Lesung => "Lesung",
            GruppeArt::Schrift => "Schrift",
            GruppeArt::Lage => "Lage im Text",
            GruppeArt::Zusaetze => "Zusätze",
            GruppeArt::Felder => "Felder und Zeilen",
        }
    }

    /// In dieser Reihenfolge rücken die Gruppen zusammen (kleinste zuerst): zuletzt die, deren
    /// Symbole ohne Wort am schwersten zu deuten sind.
    fn rang(self) -> u8 {
        match self {
            GruppeArt::Lage => 0,
            GruppeArt::Schrift => 1,
            GruppeArt::Zusaetze => 2,
            GruppeArt::Felder => 3,
            GruppeArt::Lesung => 4,
        }
    }
}

/// Wie viel eine Gruppe zeigt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stufe {
    /// Symbol und Wort.
    Voll,
    /// Nur Symbole.
    Symbole,
    /// Ein Knopf, der die Gruppe aufklappt.
    Auswahl,
}

/// Ein Knopf des Bands.
#[derive(Debug, Clone)]
pub struct BandKnopf {
    /// Pfad aus [`gestalt::symbole`].
    pub symbol: &'static str,
    /// Eigene Farbe des Symbols (nur mit Bedeutung: rote Tinte).
    pub farbe: Option<Color>,
    pub wort: &'static str,
    pub erklaerung: String,
    /// Taste aus [`hilfe::KUERZEL`] (leer: keine).
    pub taste: &'static str,
    /// Warum er gerade aus ist; `None`: er wirkt.
    pub grund: Option<String>,
    /// Gilt schon (Format der Auswahl, aktives Werkzeug).
    pub gedrueckt: bool,
    pub nachricht: Message,
}

impl BandKnopf {
    fn neu(
        symbol: &'static str,
        wort: &'static str,
        erklaerung: impl Into<String>,
        nachricht: Message,
    ) -> BandKnopf {
        BandKnopf {
            symbol,
            farbe: None,
            wort,
            erklaerung: erklaerung.into(),
            taste: "",
            grund: None,
            gedrueckt: false,
            nachricht,
        }
    }

    fn taste(mut self, taste: &'static str) -> BandKnopf {
        self.taste = taste;
        self
    }

    fn grund(mut self, grund: Option<&str>) -> BandKnopf {
        self.grund = grund.map(str::to_owned);
        self
    }

    fn gedrueckt(mut self, an: bool) -> BandKnopf {
        self.gedrueckt = an;
        self
    }

    /// Ein aktives Werkzeug lässt sich immer ausschalten, auch gesperrt.
    fn werkzeug(self, an: bool, grund: Option<&str>) -> BandKnopf {
        self.gedrueckt(an).grund(grund.filter(|_| !an))
    }

    /// Text des Tooltips unter dem Wort: der Grund, sonst Erklärung und Taste.
    pub fn tipp(&self) -> String {
        match &self.grund {
            Some(g) => g.clone(),
            None if self.taste.is_empty() => self.erklaerung.clone(),
            None => format!("{} Taste: {}", self.erklaerung, self.taste),
        }
    }

    fn symbolfarbe(&self) -> Color {
        match self.farbe {
            Some(f) if self.grund.is_none() => f,
            _ => symbole::farbe(self.grund.is_none(), self.gedrueckt),
        }
    }

    fn druck(&self) -> Option<Message> {
        self.grund.is_none().then(|| self.nachricht.clone())
    }
}

/// Eine Gruppe mit ihren Knöpfen (je drei übereinander).
#[derive(Debug, Clone)]
pub struct Gruppe {
    pub art: GruppeArt,
    pub knoepfe: Vec<BandKnopf>,
}

/// Id eines Knopfs (sein Wort).
pub fn knopf_id(wort: &'static str) -> Id {
    Id::new(wort)
}

/// Id des Knopfs, der eine Gruppe aufklappt.
pub fn gruppe_id(art: GruppeArt) -> Id {
    Id::from(format!("band-gruppe-{}", art.name()))
}

// ---------- Inhalt ----------

/// Warum die Formatknöpfe gerade nicht wirken.
fn format_grund(tab: &ProjektTab) -> Option<&'static str> {
    let Some(o) = tab.offen.as_ref() else {
        return Some(ERST_SEITE);
    };
    if let Some(g) = sperrgrund(tab) {
        return Some(g);
    }
    if let Some(e) = &o.editor {
        return e.quelltext.then_some(IM_QUELLTEXT);
    }
    if !spiegel_aktiv(tab) {
        return Some(ERST_BEARBEITEN);
    }
    let marke = o
        .schreibmarke
        .as_ref()
        .is_some_and(|s| s.schwebend.is_none());
    (!marke).then_some(ERST_ZEILE)
}

/// Die Formate, die auf der Auswahl schon liegen.
fn gedrueckte(tab: &ProjektTab) -> Vec<FormatArt> {
    match tab.offen.as_ref() {
        Some(o) => match &o.editor {
            Some(e) => e.gedrueckt(),
            None if spiegel_aktiv(tab) => crate::spiegelseite::bearbeiten::gedrueckt(o),
            None => Vec::new(),
        },
        None => Vec::new(),
    }
}

/// „Quelltext“: in der Liste Feld ↔ Klammern, auf der Spiegelseite die Zeile der
/// Schreibmarke mit Klammern und beim zweiten Klick (übernommen) zurück zur Spiegelseite.
fn quelltext(tab: &ProjektTab) -> BandKnopf {
    let editor = tab.offen.as_ref().and_then(|o| o.editor.as_ref());
    let (an, nachricht) = match editor {
        Some(e) if e.quelltext && spiegel_aktiv(tab) => (true, Message::EditorFertig),
        Some(e) => (e.quelltext, Message::QuelltextUmschalten),
        None => (false, Message::Spiegel(SpiegelNachricht::ImQuelltext)),
    };
    let erklaerung = match editor.and_then(|e| e.nicht_darstellbar()) {
        Some(grund) => format!(
            "Diese Zeile lässt sich nicht ohne Klammern zeigen ({grund}); sie wird mit Klammern bearbeitet."
        ),
        None if an => "Zurück zur Ansicht ohne Klammern.".into(),
        None => "Ausnahme: die Zeile mit Klammern bearbeiten.".into(),
    };
    let grund = match editor {
        Some(_) => sperrgrund(tab),
        None => format_grund(tab),
    };
    BandKnopf::neu(symbole::QUELLTEXT, "Quelltext", erklaerung, nachricht).werkzeug(an, grund)
}

/// Die Gruppen des Bands für den Zustand des Tabs (reine Rechnung).
pub fn gruppen(tab: &ProjektTab) -> Vec<Gruppe> {
    let grund = format_grund(tab);
    let gilt = gedrueckte(tab);
    let kern = |liste: &[crate::kontextleiste::Knopf]| -> Vec<BandKnopf> {
        liste
            .iter()
            .map(|k| {
                let mut b = BandKnopf::neu(k.symbol, k.wort, k.tipp, Message::Formatieren(k.art))
                    .taste(kuerzel(k.art))
                    .grund(grund)
                    .gedrueckt(gilt.contains(&k.art));
                b.farbe = (k.art == FormatArt::Rot).then_some(stil::ROT);
                b
            })
            .collect()
    };
    let mut lesung = kern(&LESUNG);
    // „ich unsicher“ nimmt ohne Auswahl am Zeilenende das letzte Wort (Task 26).
    lesung[0].nachricht = Message::Abschreiben(AbschreibenNachricht::Unsicher);
    lesung.push(quelltext(tab));
    let mut schrift = kern(&SCHRIFT);
    schrift.push(
        BandKnopf::neu(
            symbole::FORMAT_ENTFERNEN,
            "Format entfernen",
            "Formatierung an der markierten Stelle entfernen.",
            Message::FormatEntfernen,
        )
        .grund(grund),
    );
    let mut lage = kern(&LAGE);
    lage.insert(
        2,
        BandKnopf::neu(
            symbole::SPALTE,
            "Spalte",
            "Abstand zur nächsten Spalte einfügen.",
            Message::TabEinfuegen,
        )
        .taste(hilfe::taste(hilfe::SPALTE))
        .grund(grund),
    );

    let k = Kontext {
        projekt: &tab.projekt,
        seite: tab.offen.as_ref(),
        workspace: tab.workspace,
    };
    let mut zusaetze: Vec<BandKnopf> = zusatz_knoepfe(&tab.zusaetze, &k)
        .into_iter()
        .map(|b| {
            BandKnopf::neu(b.symbol, b.wort, b.hinweis, Message::Formatieren(b.art))
                .grund(grund)
                .gedrueckt(gilt.contains(&b.art))
        })
        .collect();
    zusaetze.extend(
        crate::zusaetze::werkzeuge_fuer(&tab.zusaetze, &k)
            .into_iter()
            .map(|w| {
                let warum = if tab.offen.is_none() {
                    Some(ERST_SEITE)
                } else {
                    w.nachricht.is_none().then_some(w.hinweis)
                };
                BandKnopf::neu(
                    w.pfad,
                    w.name,
                    w.hinweis,
                    w.nachricht.unwrap_or(Message::MenueSchliessen),
                )
                .grund(warum)
            }),
    );

    if tab.workspace == Workspace::Abschreiben && crate::diktat::eingeschaltet(tab) {
        zusaetze.push(diktat(tab));
    }

    let mut aus = vec![
        Gruppe {
            art: GruppeArt::Lesung,
            knoepfe: lesung,
        },
        Gruppe {
            art: GruppeArt::Schrift,
            knoepfe: schrift,
        },
        Gruppe {
            art: GruppeArt::Lage,
            knoepfe: lage,
        },
    ];
    if !zusaetze.is_empty() {
        aus.push(Gruppe {
            art: GruppeArt::Zusaetze,
            knoepfe: zusaetze,
        });
    }
    aus.push(Gruppe {
        art: GruppeArt::Felder,
        knoepfe: felder(tab),
    });
    aus
}

/// Mikrofon: rot, solange es an ist; das Symbol füllt sich, wenn es eine Stimme hört.
fn diktat(tab: &ProjektTab) -> BandKnopf {
    use crate::diktat::{Anzeige, DiktatNachricht, REST, grund};
    let an = matches!(tab.diktat, Anzeige::An { .. });
    let stimme = tab.diktat == Anzeige::An { stimme: true };
    let mut k = BandKnopf::neu(
        if stimme { pfad::MIKRO_STIMME } else { pfad::MIKRO },
        "Diktat",
        if an {
            "Das Mikrofon ist an. Nach einer kurzen Pause erscheint das Gesprochene an der Schreibmarke; Satzzeichen ansagen („Komma“, „Punkt“, „neue Zeile“). Klick: aus."
        } else {
            "Sprechen statt tippen: Mikrofon einschalten. Der Ton bleibt auf diesem Rechner. Die Befehle stehen in den Einstellungen unter „Diktat“."
        },
        Message::Diktat(DiktatNachricht::Umschalten),
    )
    .taste(hilfe::taste(hilfe::DIKTAT))
    .werkzeug(an, (tab.diktat == Anzeige::Rest).then_some(REST).or_else(|| grund(tab)));
    k.farbe = an.then_some(stil::ROT);
    k
}

/// Gruppe „Felder und Zeilen“: Umschalter; ein Werkzeug blendet Felder und Zeilen im Foto
/// selbst ein (siehe [`crate::felder_werkzeug`]).
fn felder(tab: &ProjektTab) -> Vec<BandKnopf> {
    use felder_werkzeug as fw;
    let o = tab.offen.as_ref();
    let ohne_seite = o.is_none().then_some(ERST_SEITE);
    // „Löschen“ braucht das Foto nicht; alles andere schreibt Lagen daraus (R102).
    let loeschen_grund = ohne_seite.or_else(|| sperrgrund(tab));
    let grund = ohne_seite.or_else(|| lage_sperrgrund(tab));
    let an = |f: fn(&crate::pruefen::OffeneSeite) -> bool| o.is_some_and(f);
    let zuschnitt = an(|o| o.zuschnitt_entwurf.is_some());
    let erkennt = an(|o| o.erkennung.is_some() || o.felder_vorschau.is_some());
    let mit_zuschnitt = an(|o| lesepult_kern::felder::zuschnitt(&o.seite).is_some());
    vec![
        BandKnopf::neu(
            symbole::RAHMEN_ZIEHEN,
            fw::RAHMEN_TEXT,
            "Im Foto einen Rahmen ziehen legt ein Feld an; Felder, die zur Hälfte darin liegen, werden ersetzt (ihre Zeilen wandern mit, kein Text geht verloren).",
            Message::Feld(FeldNachricht::RahmenModus),
        )
        .taste(hilfe::taste(hilfe::RAHMEN))
        .werkzeug(an(|o| o.rahmen_modus), grund),
        BandKnopf::neu(
            symbole::ZUSCHNITT,
            fw::ZUSCHNITT_TEXT,
            "Das Foto zuschneiden: erkannt wird nur innerhalb, der Rest bleibt weg.",
            Message::Feld(if zuschnitt {
                FeldNachricht::ZuschnittAbbrechen
            } else {
                FeldNachricht::ZuschnittBeginnen
            }),
        )
        .werkzeug(zuschnitt, grund),
        BandKnopf::neu(
            symbole::ERKENNEN,
            fw::ERKENNEN_KURZ,
            if mit_zuschnitt {
                "Felder und Zeilen im Zuschnitt erkennen – erst eine Vorschau, die Seite ändert sich erst mit „Übernehmen“."
            } else {
                "Felder und Zeilen im Foto erkennen – erst eine Vorschau, die Seite ändert sich erst mit „Übernehmen“."
            },
            Message::Vorschau(if erkennt {
                VorschauNachricht::Abbrechen
            } else {
                VorschauNachricht::Erkennen
            }),
        )
        .werkzeug(erkennt, grund),
        BandKnopf::neu(
            symbole::NACHZEICHNEN,
            fw::NACHZEICHNEN_TEXT,
            "Mit gedrückter Maustaste die Schrift einer Zeile entlangfahren: das legt eine Zeile an (gerade von Anfang bis Ende), im Feld, in dem der Zug beginnt.",
            Message::Feld(FeldNachricht::NachzeichnenModus),
        )
        .werkzeug(an(|o| o.nachzeichnen), grund),
        BandKnopf::neu(
            symbole::LOESCHEN,
            fw::LOESCHEN_TEXT,
            "Löscht das im Foto gewählte Feld; ist keins gewählt, danach im Foto die Zeile oder das Feld anklicken. Die Taste nimmt ohne gewähltes Feld die gewählte Zeile. Kein Text geht verloren: Zeilen mit Text bleiben, ohne Lage oder im Feld davor.",
            Message::Feld(FeldNachricht::LoeschenKnopf),
        )
        .taste(hilfe::taste(hilfe::ZEILE_LOESCHEN))
        .werkzeug(an(|o| o.loeschen_modus), loeschen_grund),
        BandKnopf::neu(
            symbole::DREHEN,
            fw::DREHEN_TEXT,
            "Steht das Foto auf dem Kopf oder quer? Hier drehen – Felder und Zeilen drehen mit.",
            Message::Feld(FeldNachricht::DrehenZeigen),
        )
        .werkzeug(an(|o| o.drehen_offen), grund),
    ]
}

// ---------- Breiten ----------

/// Breite von `wort` in der Schrift der App bei `groesse` (gemessen und gemerkt).
pub fn wortbreite(wort: &str, groesse: f32) -> f32 {
    thread_local! {
        static MASS: RefCell<HashMap<String, f32>> = RefCell::default();
    }
    const GROB: f32 = 100.0;
    let je = MASS.with(|m| {
        if let Some(b) = m.borrow().get(wort) {
            return *b;
        }
        crate::spiegelseite::schriften_laden();
        let b = crate::spiegelseite::textbreite(wort, GROB);
        m.borrow_mut().insert(wort.to_owned(), b);
        b
    });
    je / GROB * groesse
}

/// `s` in Größe `groesse` auf höchstens `breite` Punkte gekürzt, dann mit „…“ am Ende.
pub fn kuerzen(s: &str, groesse: f32, breite: f32) -> String {
    let passt = |s: &str| crate::spiegelseite::textbreite(s, groesse) <= breite;
    if passt(s) {
        return s.to_owned();
    }
    let zeichen: Vec<char> = s.chars().collect();
    // so viele Zeichen, wie gerade noch passen (Halbierung)
    let (mut von, mut bis) = (0, zeichen.len());
    while von + 1 < bis {
        let m = (von + bis) / 2;
        let probe: String = zeichen[..m].iter().chain(['…'].iter()).collect();
        if passt(&probe) {
            von = m;
        } else {
            bis = m;
        }
    }
    let kurz: String = zeichen[..von].iter().collect();
    format!("{}…", kurz.trim_end())
}

/// Breite der Spalte `spalte` (Knöpfe übereinander) in der Stufe.
fn spaltenbreite(spalte: &[BandKnopf], stufe: Stufe) -> f32 {
    let wort = match stufe {
        Stufe::Voll => spalte
            .iter()
            .map(|k| KNOPF_ABSTAND + wortbreite(k.wort, SCHRIFT_KNOPF).ceil() + 1.0)
            .fold(0.0, f32::max),
        _ => 0.0,
    };
    2.0 * KNOPF_RAND + SYMBOL + wort
}

/// Innere Breite einer Gruppe (ohne Rand und Trennstrich).
fn innenbreite(g: &Gruppe, stufe: Stufe) -> f32 {
    let name = wortbreite(g.art.name(), SCHRIFT_GRUPPE).ceil() + 2.0;
    let inhalt = match stufe {
        Stufe::Auswahl => 2.0 * KNOPF_RAND + SYMBOL + 4.0 + 12.0,
        s => {
            let spalten = g.knoepfe.chunks(REIHEN);
            let n = spalten.len() as f32;
            spalten.map(|c| spaltenbreite(c, s)).sum::<f32>() + (n - 1.0) * SPALTEN_ABSTAND
        }
    };
    inhalt.max(name)
}

/// Breite einer Gruppe samt Rand und Trennstrich.
fn gruppenbreite(g: &Gruppe, stufe: Stufe) -> f32 {
    innenbreite(g, stufe) + 2.0 * GRUPPE_RAND + 1.0
}

/// Wo die erste Gruppe beginnt (nach „Modus“).
const GRUPPEN_AB: f32 = BAND_RAND + MODUS_GRUPPE + 2.0 * GRUPPE_RAND + 1.0;

fn summe(gruppen: &[Gruppe], stufen: &[Stufe]) -> f32 {
    GRUPPEN_AB
        + BAND_RAND
        + gruppen
            .iter()
            .zip(stufen)
            .map(|(g, s)| gruppenbreite(g, *s))
            .sum::<f32>()
}

/// Die Stufe jeder Gruppe bei der Breite `breite`: erst fällt der Reihe nach das Wort weg, dann
/// wird die Gruppe zur Auswahl; was danach doch noch passt, bekommt sein Wort zurück.
pub fn stufen(gruppen: &[Gruppe], breite: f32) -> Vec<Stufe> {
    let mut aus = vec![Stufe::Voll; gruppen.len()];
    let mut reihe: Vec<usize> = (0..gruppen.len()).collect();
    reihe.sort_by_key(|&i| gruppen[i].art.rang());
    for ziel in [Stufe::Symbole, Stufe::Auswahl] {
        for &i in &reihe {
            if summe(gruppen, &aus) <= breite {
                break;
            }
            aus[i] = ziel;
        }
    }
    for &i in reihe.iter().rev() {
        for besser in [Stufe::Voll, Stufe::Symbole] {
            if besser < aus[i] {
                let alt = std::mem::replace(&mut aus[i], besser);
                if summe(gruppen, &aus) <= breite {
                    break;
                }
                aus[i] = alt;
            }
        }
    }
    aus
}

/// [`stufen`] für den Tab (für Tests).
pub fn stufen_bei(tab: &ProjektTab, breite: f32) -> Vec<(GruppeArt, Stufe)> {
    let g = gruppen(tab);
    let s = stufen(&g, breite);
    g.iter().map(|g| g.art).zip(s).collect()
}

/// Breite des Bands des Tabs, wenn `breite` Platz ist (für Tests).
pub fn breite_bei(tab: &ProjektTab, breite: f32) -> f32 {
    let g = gruppen(tab);
    summe(&g, &stufen(&g, breite))
}

// ---------- Ansicht ----------

fn knopf_ansicht<'a>(k: BandKnopf, mit_wort: bool, breite: f32) -> Element<'a, Message> {
    let mut inhalt = Row::new()
        .spacing(KNOPF_ABSTAND)
        .align_y(Alignment::Center)
        .push(symbol(k.symbol, SYMBOL, k.symbolfarbe()));
    if mit_wort {
        inhalt = inhalt.push(
            text(k.wort)
                .size(SCHRIFT_KNOPF)
                .font(stil::SANS)
                .wrapping(text::Wrapping::None),
        );
    }
    let tipp = k.tipp();
    let knopf = button(container(inhalt).center_y(Length::Fill))
        .padding([0.0, KNOPF_RAND])
        .height(ZEILE)
        .style(if k.gedrueckt {
            stil::flach_aktiv
        } else {
            stil::flach
        })
        .on_press_maybe(k.druck());
    // Der Knopf ist so breit wie sein Inhalt, die Spalte so breit wie ihr längster.
    container(hinweis_mit_titel(
        container(knopf).id(knopf_id(k.wort)),
        k.wort,
        tipp,
    ))
    .width(breite)
    .into()
}

/// Rahmen einer Gruppe: Inhalt oben, Name unten, Trennstrich rechts.
fn gruppe_rahmen<'a>(
    name: &'static str,
    breite: f32,
    inhalt: Element<'a, Message>,
) -> Element<'a, Message> {
    let spalte = column![
        container(inhalt)
            .height(Length::Fill)
            .width(Length::Fill)
            .align_x(Alignment::Center),
        container(
            text(name)
                .size(SCHRIFT_GRUPPE)
                .font(stil::SANS)
                .color(stil::GEDAEMPFT)
                .wrapping(text::Wrapping::None)
        )
        .width(Length::Fill)
        .align_x(Alignment::Center),
    ];
    row![
        container(spalte)
            .padding(Padding {
                top: GRUPPE_OBEN,
                right: GRUPPE_RAND,
                bottom: 4.0,
                left: GRUPPE_RAND,
            })
            .width(breite + 2.0 * GRUPPE_RAND)
            .height(Length::Fill),
        container(space().width(1).height(Length::Fill)).style(stil::trenner),
    ]
    .into()
}

fn gruppe_ansicht<'a>(g: Gruppe, stufe: Stufe) -> Element<'a, Message> {
    let breite = innenbreite(&g, stufe);
    let name = g.art.name();
    let inhalt: Element<'a, Message> = if stufe == Stufe::Auswahl {
        let erstes = g.knoepfe.first().map_or(pfad::PLUS, |k| k.symbol);
        let knopf = button(
            row![
                symbol(erstes, SYMBOL, stil::TEXT2),
                symbol(pfad::UNTEN, 12.0, stil::TEXT2),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .padding([8.0, KNOPF_RAND])
        .style(stil::flach)
        .on_press(Message::MenueUmschalten(Menue::Gruppe(g.art)));
        container(hinweis_mit_titel(
            container(knopf).id(gruppe_id(g.art)),
            name,
            "Zeigt die Knöpfe dieser Gruppe.",
        ))
        .center_y(ZEILE * REIHEN as f32)
        .into()
    } else {
        let mut spalten = Row::new().spacing(SPALTEN_ABSTAND);
        let mut knoepfe = g.knoepfe.into_iter().peekable();
        while knoepfe.peek().is_some() {
            let spalte: Vec<BandKnopf> = knoepfe.by_ref().take(REIHEN).collect();
            let b = spaltenbreite(&spalte, stufe);
            spalten = spalten.push(Column::with_children(
                spalte
                    .into_iter()
                    .map(|k| knopf_ansicht(k, stufe == Stufe::Voll, b)),
            ));
        }
        spalten.into()
    };
    gruppe_rahmen(name, breite, inhalt)
}

/// Der Knopf „Prüfen ▾“ (Auswahl Seiten, Abschreiben, Prüfen).
fn modus<'a>(ws: Workspace) -> Element<'a, Message> {
    let knopf = button(
        row![
            symbol(ws.pfad(), 18.0, stil::TINTE),
            halbfett(ws.name(), 15)
                .wrapping(text::Wrapping::None)
                .width(Length::Fill),
            symbol(pfad::UNTEN, 12.0, stil::TINTE),
        ]
        .spacing(7)
        .height(Length::Fill)
        .align_y(Alignment::Center),
    )
    .padding([0, 9])
    .width(MODUS_BREITE)
    .height(MODUS_HOEHE)
    .style(stil::knopf)
    .on_press(Message::MenueUmschalten(Menue::Workspace));
    hinweis(container(knopf).id(MODUS), ws.beschreibung())
}

/// Linke obere Ecke der Auswahl unter dem Modus, von der Titelzeile aus.
pub fn auswahl_ort(ws: Workspace) -> (f32, f32) {
    let rand = BAND_RAND + GRUPPE_RAND;
    let x = if ws == Workspace::Seiten {
        rand
    } else {
        rand + crate::seitenleiste::KNOPF_BREITE + MODUS_ABSTAND
    };
    let mitte = if ws.mit_seite() {
        GRUPPE_OBEN + ZEILE * REIHEN as f32 / 2.0
    } else {
        HOEHE_SEITEN / 2.0
    };
    (x, mitte + MODUS_HOEHE / 2.0 + 3.0)
}

/// Rückgängig oder Wiederholen in „Aufbereiten“; der Tooltip nennt den Schritt.
fn schritt<'a>(
    zeichen: &'static str,
    name: &'static str,
    was: Option<&'a str>,
    m: Message,
) -> Element<'a, Message> {
    let farbe = if was.is_some() {
        stil::TINTE
    } else {
        stil::RAND
    };
    let knopf = button(symbol(zeichen, 18.0, farbe))
        .padding([7, 9])
        .style(stil::flach)
        .on_press_maybe(was.map(|_| m));
    hinweis_mit_titel(
        knopf,
        crate::hilfe::mit_taste(name, name),
        was.unwrap_or("Noch keine Antwort"),
    )
}

/// Das Band des Tabs; in „Seiten“ eine schmale Leiste nur mit dem Modus.
pub fn ansicht(tab: &ProjektTab, leiste: bool) -> Element<'_, Message> {
    let ws = tab.workspace;
    let innen: Element<'_, Message> = if !ws.mit_seite() {
        let mut reihe = Row::new().spacing(MODUS_ABSTAND).align_y(Alignment::Center);
        if ws != Workspace::Seiten {
            reihe = reihe.push(crate::seitenleiste::knopf(leiste));
        }
        reihe = reihe.push(modus(ws));
        if ws == Workspace::Aufbereiten {
            reihe = reihe
                .push(space().width(Length::Fill))
                .push(schritt(
                    pfad::RUECKGAENGIG,
                    crate::hilfe::RUECKGAENGIG,
                    tab.rueckgaengig_text(),
                    Message::Rueckgaengig,
                ))
                .push(schritt(
                    pfad::WIEDERHOLEN,
                    crate::hilfe::WIEDERHOLEN,
                    tab.wiederholen_text(),
                    Message::Wiederholen,
                ))
                .push(crate::aufbereiten::uebergeben::knopf());
        }
        container(reihe)
            .padding([0.0, BAND_RAND + GRUPPE_RAND])
            .height(HOEHE_SEITEN)
            .width(Length::Fill)
            .align_y(Alignment::Center)
            .style(stil::grund_hell)
            .into()
    } else {
        let inhalt = responsive(move |platz| {
            let gruppen = gruppen(tab);
            let stufen = stufen(&gruppen, platz.width);
            let mut reihe = Row::new().height(Length::Fill).push(gruppe_rahmen(
                "Modus",
                MODUS_GRUPPE,
                container(
                    row![crate::seitenleiste::knopf(leiste), modus(ws)].spacing(MODUS_ABSTAND),
                )
                .center_y(ZEILE * REIHEN as f32)
                .into(),
            ));
            for (g, s) in gruppen.into_iter().zip(stufen) {
                reihe = reihe.push(gruppe_ansicht(g, s));
            }
            container(reihe).padding([0.0, BAND_RAND]).into()
        });
        container(inhalt)
            .id(BAND)
            .height(HOEHE)
            .width(Length::Fill)
            .style(stil::grund_hell)
            .into()
    };
    // `opaque`: auch ein Klick daneben oder auf einen ausgeschalteten Knopf nimmt der
    // Spiegelseite den Fokus nicht.
    column![opaque(innen), linie()].into()
}

/// Die aufgeklappte Auswahl der Gruppe `art` (alle Knöpfe mit Wort) unter ihrem Knopf; `oben`:
/// Unterkante der Leiste darüber.
pub fn gruppe_menue(tab: &ProjektTab, art: GruppeArt, oben: f32) -> Element<'_, Message> {
    responsive(move |platz| {
        let gruppen = gruppen(tab);
        let stufen = stufen(&gruppen, platz.width);
        let mut links = GRUPPEN_AB;
        let mut knoepfe = Vec::new();
        for (g, s) in gruppen.into_iter().zip(stufen) {
            if g.art == art {
                knoepfe = g.knoepfe;
                break;
            }
            links += gruppenbreite(&g, s);
        }
        let liste = Column::with_children(
            knoepfe
                .into_iter()
                .map(|k| knopf_ansicht(k, true, MENUE_BREITE - 12.0)),
        )
        .spacing(3);
        let karte = container(liste)
            .style(stil::menue)
            .padding(6)
            .width(MENUE_BREITE);
        container(opaque(karte))
            .padding(Padding {
                top: oben + ZEILE * REIHEN as f32,
                left: links.min(platz.width - MENUE_BREITE - 8.0).max(0.0),
                right: 0.0,
                bottom: 0.0,
            })
            .into()
    })
    .into()
}
