//! Gesprochene Befehle, Satzzeichen und Buchstabieren als reine Funktion:
//! erkannter Text eines Stücks → [`Aktion`]en ([`auswerten`]).
//!
//! * Satzzeichen werden angesagt; die der Erkennung fallen weg. Ausnahme: der Punkt
//!   einer Ordnungszahl vor dem nächsten Wort („den 3. März“).
//! * „wörtlich“ vor einem Befehl schreibt ihn als Text.
//! * Was über ein Stück hinaus gilt (Buchstabieren, offene Klammer …), steht im [`Zustand`].

use std::collections::HashSet;

use serde::Deserialize;

/// Was mit dem Gesprochenen geschieht, in dieser Reihenfolge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Aktion {
    /// Text einsetzen. Davor kommt ein Leerzeichen, außer bei `anhaengen` und am
    /// Zeilenanfang (darum kümmert sich, wer einsetzt).
    Text { text: String, anhaengen: bool },
    /// „neue Zeile“
    ZeileWeiter,
    /// „Einrückung“: Spaltenabstand `\t`
    Tab,
    /// Das zuletzt diktierte Wort als unsicher markieren.
    Unsicher,
    /// Das zuletzt Diktierte zurücknehmen.
    Rueckgaengig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Tun {
    ZeileWeiter,
    Tab,
    BuchstabierenAn,
    BuchstabierenAus,
    Rueckgaengig,
    Unsicher,
    Satzzeichen,
}

#[derive(Debug, Clone, Deserialize)]
struct Eintrag {
    sagen: Vec<String>,
    tun: Tun,
    zeichen: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum BefehlsFehler {
    #[error("{}", trf!("Sprachbefehle nicht lesbar: {0}", "Voice commands not readable: {0}", .0))]
    Json(#[from] serde_json::Error),
    #[error("{}", tr!("Sprachbefehl ohne Wortlaut", "Voice command without wording"))]
    OhneWortlaut,
    #[error("{}", trf!("Sprachbefehl „{0}“ ohne Satzzeichen", "Voice command “{0}” without punctuation mark", .0))]
    OhneZeichen(String),
}

/// Die Befehlsliste (`daten/befehle.json`), auf Wunsch mit Befehlen des Projekts davor.
#[derive(Debug, Clone)]
pub struct Befehle {
    /// Wortlaut ohne Leer- und Satzzeichen, klein → Befehl. Frühere gehen vor.
    liste: Vec<(String, Tun, String)>,
}

const VORGABE: &str = include_str!("../daten/befehle.json");
/// So viele Wörter hat ein Befehl höchstens (die Erkennung trennt manchmal Zusammengesetztes).
const MAX_WOERTER: usize = 4;
const WOERTLICH: &str = "wörtlich";

impl Default for Befehle {
    fn default() -> Self {
        Self::lesen(VORGABE).expect("mitgelieferte Befehlsliste")
    }
}

impl Befehle {
    fn lesen(json: &str) -> Result<Self, BefehlsFehler> {
        let mut liste = Vec::new();
        for e in serde_json::from_str::<Vec<Eintrag>>(json)? {
            for s in &e.sagen {
                let k = schluessel(s);
                if k.is_empty() {
                    return Err(BefehlsFehler::OhneWortlaut);
                }
                let zeichen = e.zeichen.clone().unwrap_or_default();
                if e.tun == Tun::Satzzeichen && zeichen.is_empty() {
                    return Err(BefehlsFehler::OhneZeichen(s.clone()));
                }
                liste.push((k, e.tun, zeichen));
            }
        }
        Ok(Self { liste })
    }

    /// Befehle des Projekts (`"befehle"` in `projekt.json`, gleiche Form) gehen vor.
    pub fn mit_projekt(json: &str) -> Result<Self, BefehlsFehler> {
        let mut b = Self::lesen(json)?;
        b.liste.extend(Self::default().liste);
        Ok(b)
    }

    /// Längster Befehl am Anfang von `w`: Anzahl Wörter, Befehl, Zeichen.
    fn am_anfang(&self, w: &[Wort]) -> Option<(usize, Tun, &str)> {
        (1..=w.len().min(MAX_WOERTER)).rev().find_map(|n| {
            let k: String = w[..n].iter().map(|w| w.schluessel.as_str()).collect();
            self.liste
                .iter()
                .find(|(s, ..)| *s == k)
                .map(|(_, tun, z)| (n, *tun, z.as_str()))
        })
    }
}

/// Was von einem Stück zum nächsten gilt.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Zustand {
    /// Läuft gerade ein „buchstabieren … fertig“?
    wort: Option<Buchstabiert>,
    satz: Satz,
    /// Stand vor dem zuletzt Eingesetzten, für „rückgängig“.
    vorher: Satz,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Buchstabiert {
    text: String,
    klein: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Satz {
    /// Das nächste Wort schließt ohne Leerzeichen an (nach „(“, „-“, öffnendem „„“).
    ohne_abstand: bool,
    anfuehrung_offen: bool,
    /// Nach angesagtem Punkt, Frage- oder Ausrufezeichen.
    satzanfang: bool,
}

impl Zustand {
    pub fn buchstabiert(&self) -> bool {
        self.wort.is_some()
    }

    /// Mikrofon aus: Ein angefangenes buchstabiertes Wort geht nicht verloren.
    pub fn abschliessen(&mut self) -> Vec<Aktion> {
        let mut a = Vec::new();
        self.wort_fertig(&mut a);
        a
    }

    fn wort_fertig(&mut self, aktionen: &mut Vec<Aktion>) {
        let Some(b) = self.wort.take() else { return };
        if b.text.is_empty() {
            return;
        }
        let text = if b.klein { b.text } else { gross(&b.text) };
        aktionen.push(self.text(text));
    }

    fn text(&mut self, text: String) -> Aktion {
        let anhaengen = self.satz.ohne_abstand;
        self.satz.ohne_abstand = false;
        self.satz.satzanfang = false;
        Aktion::Text { text, anhaengen }
    }

    fn satzzeichen(&mut self, zeichen: &str) -> Aktion {
        let s = &mut self.satz;
        let (text, davor_abstand, danach_abstand) = match zeichen {
            "(" | "[" => (zeichen, true, false),
            "-" => (zeichen, false, false),
            "\"" => {
                s.anfuehrung_offen = !s.anfuehrung_offen;
                if s.anfuehrung_offen {
                    ("„", true, false)
                } else {
                    ("“", false, true)
                }
            }
            _ => (zeichen, false, true),
        };
        let anhaengen = !davor_abstand || s.ohne_abstand;
        s.ohne_abstand = !danach_abstand;
        s.satzanfang = matches!(zeichen, "." | "!" | "?");
        Aktion::Text {
            text: text.to_owned(),
            anhaengen,
        }
    }
}

#[derive(Debug)]
struct Wort {
    /// ohne die Satzzeichen der Erkennung am Rand
    text: String,
    schluessel: String,
    /// Die Erkennung hat davor einen Satz beendet (sein Punkt fiel weg).
    nach_punkt: bool,
}

/// Klein, ohne Leer- und Satzzeichen, `ß` wie `ss`.
fn schluessel(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect::<String>()
        .replace('ß', "ss")
}

fn gross(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        // „ß“ hätte als Großbuchstaben „SS“
        Some('ß') | None => s.to_owned(),
        Some(a) => a.to_uppercase().chain(c).collect(),
    }
}

fn klein(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(a) => a.to_lowercase().chain(c).collect(),
        None => String::new(),
    }
}

/// Echte Wörter auf „-punkt“ (`schluessel`-Form, ohne „punkt“).
const PUNKT_WOERTER: &[&str] = &[
    "anhalts",
    "anknüpfungs",
    "ansatz",
    "anzieh",
    "ausgangs",
    "berührungs",
    "brenn",
    "doppel",
    "dreh",
    "eck",
    "end",
    "gefrier",
    "gesichts",
    "glanz",
    "grenz",
    "haupt",
    "höhe",
    "kern",
    "knoten",
    "kreuzungs",
    "kritik",
    "minus",
    "mittel",
    "null",
    "plus",
    "scheitel",
    "schluss",
    "schmelz",
    "schnitt",
    "schwach",
    "schwer",
    "siede",
    "stand",
    "strich",
    "stütz",
    "tief",
    "treff",
    "unter",
    "wende",
    "zeit",
    "ziel",
];

/// Trennt eine angeklebte Ansage ab („Märzpunkt“, „Bauerkomma“): Wort und Ansage.
fn angeklebt(w: &str) -> Option<(&str, &str)> {
    let kern = w.trim_end_matches(|c: char| !c.is_alphanumeric());
    ["punkt", "komma"].into_iter().find_map(|a| {
        let wort = kern.strip_suffix(a)?;
        let echt = a == "punkt" && PUNKT_WOERTER.contains(&schluessel(wort).as_str());
        (wort.chars().count() >= 2 && !echt).then_some((wort, a))
    })
}

fn woerter(text: &str) -> Vec<Wort> {
    let roh: Vec<&str> = text
        .split_whitespace()
        .flat_map(|w| match angeklebt(w) {
            Some((wort, ansage)) => vec![wort, ansage],
            None => vec![w],
        })
        .collect();
    let mut aus = Vec::new();
    let mut nach_punkt = false;
    for (i, r) in roh.iter().enumerate() {
        let kern = r.trim_matches(|c: char| !c.is_alphanumeric() && !"%&§€".contains(c));
        let ende = r.trim_end_matches(['"', '“', '”', ')', '\'']);
        let satzende = ende.ends_with(['.', '!', '?', '…']);
        if kern.is_empty() {
            nach_punkt |= satzende;
            continue;
        }
        let zahl = kern.len() <= 2 && kern.bytes().all(|b| b.is_ascii_digit());
        // „3. März“: nur vor einem weiteren Wort, das keine Zahl und kein „Punkt“ ist
        let ordnungszahl = zahl
            && r.ends_with('.')
            && roh.get(i + 1).is_some_and(|n| {
                n.chars().next().is_some_and(char::is_alphabetic) && schluessel(n) != "punkt"
            });
        aus.push(Wort {
            schluessel: schluessel(kern),
            text: if ordnungszahl {
                format!("{kern}.")
            } else {
                kern.to_owned()
            },
            nach_punkt,
        });
        nach_punkt = satzende && !ordnungszahl;
    }
    aus
}

/// Buchstabe zu einem Buchstabennamen (`schluessel`-Form).
fn buchstabe(name: &str) -> Option<char> {
    let mut c = name.chars();
    if let (Some(b), None) = (c.next(), c.next()) {
        return Some(b);
    }
    Some(match name {
        "be" | "beh" => 'b',
        "ce" | "ceh" | "zeh" | "ze" => 'c',
        "de" | "deh" => 'd',
        "ef" | "eff" => 'f',
        "ge" | "geh" => 'g',
        "ha" | "hah" => 'h',
        "jot" | "jott" => 'j',
        "ka" | "kah" => 'k',
        "el" | "ell" => 'l',
        "em" | "emm" => 'm',
        "en" | "enn" => 'n',
        "pe" | "peh" => 'p',
        "ku" | "kuh" => 'q',
        "er" | "err" => 'r',
        "es" | "ess" => 's',
        "te" | "teh" | "tee" => 't',
        "vau" | "fau" => 'v',
        "we" | "weh" => 'w',
        "ix" | "iks" => 'x',
        "ypsilon" | "üpsilon" => 'y',
        "zett" | "zet" => 'z',
        "eszett" | "esszett" | "eszet" | "scharfess" => 'ß',
        // `ß` allein wird im Schlüssel zu „ss“
        "ss" => 'ß',
        _ => return None,
    })
}

/// Ein Wort beim Buchstabieren: Buchstabenname, einzelne Buchstaben („H-Ö-S“, „HÖS“), sonst
/// der Wortlaut (nichts geht still verloren).
fn buchstaben(w: &str) -> String {
    w.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| {
            let mehrere_grosse = t.chars().count() > 1 && t.chars().all(char::is_uppercase);
            if mehrere_grosse {
                return t.to_lowercase();
            }
            buchstabe(&schluessel(t)).map_or_else(|| t.to_lowercase(), String::from)
        })
        .collect()
}

/// Wertet den erkannten Text eines Stücks aus.
///
/// `klein_woerter`: Die Erkennung schreibt den Anfang eines Stücks oft groß. Steht das erste Wort
/// darin (klein geschrieben), wird es klein, außer nach einem angesagten Satzende.
pub fn auswerten(
    text: &str,
    zustand: &mut Zustand,
    befehle: &Befehle,
    klein_woerter: &HashSet<String>,
) -> Vec<Aktion> {
    let w = woerter(text);
    let mut aktionen = Vec::new();
    let mut lauf: Vec<String> = Vec::new();
    let mut i = 0;
    // Erstes Wort des Stücks, das eingesetzt oder ausgeführt wird?
    let mut neu = true;
    let vor_dem_stueck = zustand.satz;
    let mut gemerkt = false;

    while i < w.len() {
        let befehl = befehle.am_anfang(&w[i..]);

        if let Some(b) = &mut zustand.wort {
            match befehl {
                None => {
                    if b.text.is_empty() && w[i].schluessel == "klein" {
                        b.klein = true;
                    } else {
                        b.text.push_str(&buchstaben(&w[i].text));
                    }
                    i += 1;
                    continue;
                }
                Some((n, Tun::Satzzeichen, z)) => {
                    b.text.push_str(z);
                    i += n;
                    continue;
                }
                // Verworfen wird nur das angefangene Wort.
                Some((n, Tun::Rueckgaengig, _)) => {
                    zustand.wort = None;
                    i += n;
                    neu = false;
                    continue;
                }
                Some((n, Tun::BuchstabierenAus | Tun::BuchstabierenAn, _)) => {
                    zustand.wort_fertig(&mut aktionen);
                    gemerkt = true;
                    i += n;
                    neu = false;
                    continue;
                }
                // „fertig“ vergessen: Wort übernehmen, Befehl unten ausführen
                Some(_) => {
                    zustand.wort_fertig(&mut aktionen);
                    gemerkt = true;
                }
            }
        }

        if w[i].schluessel == WOERTLICH {
            let rest = &w[i + 1..];
            let n = befehle.am_anfang(rest).map(|(n, ..)| n).or_else(|| {
                rest.first()
                    .is_some_and(|r| r.schluessel == WOERTLICH)
                    .then_some(1)
            });
            if let Some(n) = n {
                lauf.extend(rest[..n].iter().map(|w| w.text.clone()));
                i += 1 + n;
                neu = false;
                continue;
            }
        }

        match befehl.filter(|(_, tun, _)| *tun != Tun::BuchstabierenAus) {
            None => {
                let anfang = neu || w[i].nach_punkt;
                let k = klein(&w[i].text);
                let satzanfang = lauf.is_empty() && zustand.satz.satzanfang;
                if anfang && !satzanfang && klein_woerter.contains(&k) {
                    lauf.push(k);
                } else {
                    lauf.push(w[i].text.clone());
                }
                i += 1;
            }
            Some((n, tun, zeichen)) => {
                if !lauf.is_empty() {
                    gemerkt = true;
                    aktionen.push(zustand.text(std::mem::take(&mut lauf).join(" ")));
                }
                match tun {
                    Tun::Satzzeichen => {
                        gemerkt = true;
                        aktionen.push(zustand.satzzeichen(zeichen));
                    }
                    Tun::ZeileWeiter | Tun::Tab => {
                        gemerkt = true;
                        // Anführung und Satzanfang gelten über die Zeile hinaus.
                        zustand.satz.ohne_abstand = false;
                        aktionen.push(if tun == Tun::Tab {
                            Aktion::Tab
                        } else {
                            Aktion::ZeileWeiter
                        });
                    }
                    Tun::Unsicher => aktionen.push(Aktion::Unsicher),
                    Tun::Rueckgaengig => {
                        zustand.satz = if gemerkt {
                            vor_dem_stueck
                        } else {
                            zustand.vorher
                        };
                        gemerkt = false;
                        aktionen.push(Aktion::Rueckgaengig);
                    }
                    Tun::BuchstabierenAn => zustand.wort = Some(Buchstabiert::default()),
                    Tun::BuchstabierenAus => {}
                }
                i += n;
            }
        }
        neu = false;
    }
    if !lauf.is_empty() {
        gemerkt = true;
        aktionen.push(zustand.text(lauf.join(" ")));
    }
    if gemerkt {
        zustand.vorher = vor_dem_stueck;
    }
    aktionen
}

/// Häufige Wörter, die nur am Satzanfang groß stehen. Ohne „Sie“, „Ihr“ und Ähnliches, die
/// als Anrede auch sonst groß sind.
pub fn klein_woerter() -> HashSet<String> {
    "aber als also am an auch auf aus bei beim bis da dabei daher damit dann darauf das dass \
     dem den denn der des dessen die dies diese dieser dieses doch dort durch ein eine einem \
     einen einer eines er es für gegen geboren gestorben getauft hat hatte heute hier hinter \
     im in ins ist jedoch kein keine man mit nach nachdem neben nicht noch nun nur ob oder \
     ohne seit sein seine seiner sich sind so sondern über um und uns unter vom von vor war \
     waren was weil wenn wer wie wieder wir wird wo wurde wurden zu zum zur zwischen"
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}
