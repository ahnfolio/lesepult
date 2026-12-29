//! Export von Abschriften als Text und Word.
//!
//! Ein Export liest Seiten und schreibt eine Datei; er ändert nie eine Seite. Aus den
//! Seiten wird zuerst ein einfaches Zwischenmodell gebaut ([`SeitenBlock`]), das
//! [`Text`] und [`Docx`] nur noch ausgeben. Weitere Formate (zum Beispiel ODT) kommen
//! als weiterer [`Exportformat`] dazu, ohne dass sich die Schnittstelle ändert.
//!
//! # Regeln
//!
//! * **Kurzschrift liest nur ein Mensch.** `⟨?⟩` steht im Export als Platzhalter `⟨?⟩`
//!   (mit [`ExportOptionen::platzhalter`] = `false` steht dort das neutrale feste Zeichen
//!   `…`, nie eine Lesung; die Stelle verschwindet nie, Regel R33). Eine vom Menschen getippte `⟨Lesung⟩` erscheint nur in der Darstellung
//!   [`AuszeichnungAls::Formatierung`] als Lesung (Text: `⟨Lesung⟩`, Word: kursiv); in
//!   den anderen Darstellungen steht ihr Wortlaut. Der Export setzt nie selbst eine
//!   Lesung ein.
//! * **Unsichere Stellen** (`[?…]`): [`UnsicherAls::Klammer`] hängt `[?]` an das Wort,
//!   [`UnsicherAls::KlammerUndLesarten`] zusätzlich eine Fußnote „Lesarten: a | b“ mit
//!   genau den gespeicherten Lesarten, [`UnsicherAls::Unmarkiert`] zeigt nur den Text.
//! * **Auszeichnung:** [`AuszeichnungAls::Formatierung`] ist in Word echte Formatierung
//!   (unterstrichen, doppelt, gestrichen, hoch-/tiefgestellt, rot, grau, kursiv, mit
//!   Rahmen), im Text die getippte Klammerschrift (`[-x-]`, `_x_`, `{rot:x}` …).
//!   [`AuszeichnungAls::Apparat`] zeigt den Lesetext und erklärt Streichungen,
//!   Einfügungen und Überschreibungen in Fußnoten. [`AuszeichnungAls::Weglassen`] gibt
//!   nur den Wortlaut aus (wie `ohne_auszeichnung`, aber Tabulatoren und
//!   Leerzeichen bleiben).
//! * **Fließender Text** ([`ExportOptionen::zeilengetreu`] = `false`): eine Seite wird
//!   ein Absatz, Tabulatoren werden Leerzeichen. Eine Trennung am Zeilenende wird
//!   zusammengeführt, wenn das letzte Zeichen `-`, `¬` oder `=` ist, direkt davor ein
//!   Buchstabe steht, die nächste Zeile mit einem Buchstaben beginnt und das Zeilenende
//!   nicht in Auszeichnung liegt (gestrichen, eingefügt, umrahmt, Kreis, unsicher, und
//!   wie im Text, wo die Klammerschrift das Zeilenende abschließt, auch rot, Bleistift,
//!   unterstrichen und doppelt unterstrichen).
//!   `¬` und `=` fallen weg; bei `-` fällt der Strich weg, wenn die nächste Zeile
//!   klein beginnt (`Kauf-` + `mann`), bleibt aber stehen, wenn sie groß beginnt
//!   (`Anna-` + `Maria`). Ein Strich nach einer Zahl, allein oder vor einer Zahl
//!   (`1800-` + `1810`) verbindet nie; dann folgt ein Leerzeichen.

mod docx;
mod odt;
mod text;

pub use docx::Docx;
pub use odt::{FotoFuerExport, NAME as ODT_NAME, OdtFelder, OdtJe};
pub use text::Text;

use crate::auszeichnung::{Format, Teil, zerlegen};
use crate::fundort::Fundort;
use crate::seite::{Seite, SeitenStand};
use crate::speichern::umbenennen_wiederholt;
use crate::uebersicht::{SeiteKurz, seite_kurz};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Wie Auszeichnung im Export erscheint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuszeichnungAls {
    Formatierung,
    Apparat,
    Weglassen,
}

/// Wie unsichere Stellen im Export erscheinen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnsicherAls {
    /// Text, dahinter `[?]`.
    Klammer,
    /// Wie `Klammer`, dazu eine Fußnote „Lesarten: a | b“.
    KlammerUndLesarten,
    /// Nur der Text.
    Unmarkiert,
}

/// Einstellungen eines Exports.
#[derive(Debug, Clone)]
pub struct ExportOptionen {
    /// `rel` der Seiten in der gewünschten Reihenfolge. **Leer heißt: alle**
    /// übergebenen Seiten in der übergebenen Reihenfolge. Die Oberfläche übergibt
    /// deshalb immer eine ausdrückliche Liste (auch für „ganzes Projekt“), damit ein
    /// leerer Filter nie versehentlich alles exportiert. Eine unbekannte `rel` ist ein
    /// Fehler (`InvalidInput`), damit keine Seite stillschweigend fehlt.
    pub umfang: Vec<String>,
    /// `true`: Zeilen 1:1; `false`: fließend, Trennung am Zeilenende zusammengeführt.
    pub zeilengetreu: bool,
    pub auszeichnung: AuszeichnungAls,
    pub unsicher: UnsicherAls,
    /// `⟨?⟩` als Platzhalter ausgeben (eingebettete Bildausschnitte kommen später);
    /// `false`: das neutrale Zeichen `…` an der Stelle.
    pub platzhalter: bool,
    /// Nur Seiten mit dem Stand „geprüft“.
    pub nur_geprueft: bool,
    /// Überschrift (`seite_kopf`) und „Band · Foto“ über jeder Seite.
    pub seitenkoepfe: bool,
    /// Zum Seitenkopf auch die Quelle der Seite (Archiv, Signatur, Link), falls sie eine hat.
    pub quelle: bool,
    /// Nur ODT mit Textfeldern: das Foto blass hinter dem Text (gesperrt). Standard aus.
    pub foto_hintergrund: bool,
}

impl Default for ExportOptionen {
    fn default() -> Self {
        ExportOptionen {
            umfang: Vec::new(),
            zeilengetreu: true,
            auszeichnung: AuszeichnungAls::Formatierung,
            unsicher: UnsicherAls::KlammerUndLesarten,
            platzhalter: true,
            nur_geprueft: false,
            seitenkoepfe: true,
            quelle: true,
            foto_hintergrund: false,
        }
    }
}

/// Ein Ausgabeformat. `Send`, damit die Oberfläche den Export im Hintergrund schreiben
/// kann (auch Formate der Zusätze).
pub trait Exportformat: Send {
    /// Anzeigename („Text“, „Word“).
    fn name(&self) -> &'static str;
    /// Dateiendung ohne Punkt.
    fn endung(&self) -> &'static str;
    /// Schreibt die Seiten (`rel`, Seite) nach `ziel`.
    fn schreiben(
        &self,
        seiten: &[(String, &Seite)],
        o: &ExportOptionen,
        ziel: &mut dyn Write,
    ) -> io::Result<()>;
}

/// Auszeichnung eines Textstücks im Wordexport.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) struct Stil {
    pub unterstrichen: bool,
    pub doppelt: bool,
    pub gestrichen: bool,
    pub darueber: bool,
    pub darunter: bool,
    pub umrahmt: bool,
    pub kreis: bool,
    pub rot: bool,
    pub blei: bool,
    pub kursiv: bool,
}

impl Stil {
    /// Liegt der Text in einer Auszeichnung, deren Ende ein `=`/`-`/`¬` am Zeilenende
    /// vom Verbinden ausnimmt? Wie im Text, wo die Klammerschrift (`[-…-]`, `{rot:…}`,
    /// `_…_`) das Zeilenende abschließt.
    fn abgesetzt(self) -> bool {
        self.gestrichen
            || self.darueber
            || self.darunter
            || self.umrahmt
            || self.kreis
            || self.rot
            || self.blei
            || self.unterstrichen
            || self.doppelt
    }
}

/// Ein Stück eines Absatzes im Zwischenmodell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Stueck {
    Text(String, Stil),
    Tab,
    /// Verweis auf die Fußnote Nummer `n` (ab 1) der Seite.
    Fussnote(usize),
}

/// Eine Seite im Zwischenmodell.
#[derive(Debug, Default)]
pub(crate) struct SeitenBlock {
    /// Überschrift (`seite_kopf`); nur mit Seitenkopf.
    pub ueberschrift: Option<String>,
    /// „Band · Foto“; nur mit Seitenkopf.
    pub foto: Option<String>,
    /// „Quelle: …“ ([`ExportOptionen::quelle`]).
    pub quelle: Option<String>,
    /// Absätze (zeilengetreu: je Zeile einer, fließend: einer je Seite).
    pub absaetze: Vec<Vec<Stueck>>,
    /// Fußnotentexte, Nummer = Index + 1.
    pub fussnoten: Vec<String>,
}

/// Dateiname eines Fotos ohne Bildendung.
fn bildname(b: &str) -> &str {
    let klein = b.to_lowercase();
    for e in [".jpg", ".jpeg", ".png", ".tif", ".tiff"] {
        if klein.ends_with(e) {
            return &b[..b.len() - e.len()];
        }
    }
    b
}

/// Überschrift und „Band · Foto“ einer Seite.
fn kopf_von(k: &SeiteKurz) -> (Option<String>, Option<String>) {
    let ueberschrift = Some(k.kopf.trim().to_owned()).filter(|t| !t.is_empty());
    let bild = bildname(&k.bild);
    let foto = match (k.gruppe.is_empty(), bild.is_empty()) {
        (false, false) => Some(trf!("Band {} · {bild}", "Volume {} · {bild}", k.gruppe)),
        (false, true) => Some(trf!("Band {}", "Volume {}", k.gruppe)),
        (true, false) => Some(bild.to_owned()),
        (true, true) => None,
    };
    (ueberschrift, foto)
}

/// „Quelle: Archiv, Signatur, Link“ einer Seite.
fn quelle_von(s: &Seite) -> Option<String> {
    let f = Fundort::von(s);
    let teile: Vec<&str> = [&f.archiv, &f.signatur, &f.link]
        .into_iter()
        .map(|t| t.trim())
        .filter(|t| !t.is_empty())
        .collect();
    (!teile.is_empty()).then(|| trf!("Quelle: {}", "Source: {}", teile.join(", ")))
}

/// Wählt die Seiten nach `umfang` und `nur_geprueft`.
fn auswaehlen<'a>(
    seiten: &'a [(String, &'a Seite)],
    o: &ExportOptionen,
) -> io::Result<Vec<(SeiteKurz, &'a Seite)>> {
    let mut gewaehlt: Vec<(&str, &Seite)> = Vec::new();
    if o.umfang.is_empty() {
        gewaehlt.extend(seiten.iter().map(|(r, s)| (r.as_str(), *s)));
    } else {
        for rel in &o.umfang {
            let s = seiten.iter().find(|(r, _)| r == rel).ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    trf!("Seite fehlt: {rel}", "Page missing: {rel}"),
                )
            })?;
            gewaehlt.push((rel.as_str(), s.1));
        }
    }
    Ok(gewaehlt
        .into_iter()
        .map(|(rel, s)| (seite_kurz(rel, s), s))
        .filter(|(k, _)| !o.nur_geprueft || k.stand == SeitenStand::Geprueft)
        .collect())
}

/// `[? …]`-Marke und Fußnote für Stellen; Text und Fußnote werden angehängt.
fn fussnote(fussnoten: &mut Vec<String>, text: String, aus: &mut Vec<Stueck>) {
    fussnoten.push(text);
    aus.push(Stueck::Fussnote(fussnoten.len()));
}

/// Umschließende Zeichen einer Auszeichnung in der Klammerschrift des Textexports.
fn klammern(f: &Format) -> Option<(String, &'static str)> {
    Some(match f {
        Format::Gestrichen => ("[-".into(), "-]"),
        Format::Darueber => ("[^".into(), "^]"),
        Format::Darunter => ("[v".into(), "v]"),
        Format::Umrahmt => ("[□".into(), "]"),
        Format::Kreis => ("(○".into(), ")"),
        Format::Unterstrichen => ("_".into(), "_"),
        Format::Doppelt => ("__".into(), "__"),
        Format::Rot => ("{rot:".into(), "}"),
        Format::Blei => ("{blei:".into(), "}"),
        Format::AusKurzschrift => ("⟨".into(), "⟩"),
        Format::Ueberschrieben { vorher } => (format!("[{vorher}→"), "]"),
        _ => return None,
    })
}

/// Baut eine Zeile des Zwischenmodells. `echt`: Formatierung als [`Stil`] (Word),
/// sonst als Klammerschrift im Text.
fn zeile_bauen(
    roh: &str,
    o: &ExportOptionen,
    echt: bool,
    fussnoten: &mut Vec<String>,
    lesarten: &[Vec<String>],
) -> Vec<Stueck> {
    let teile = zerlegen(roh);
    // Das letzte Teil je unsicherer Stelle bekommt die Marke.
    let mut letztes: Vec<(usize, usize)> = Vec::new();
    for (i, t) in teile.iter().enumerate() {
        if let Teil::Text { formate, .. } = t {
            for f in formate {
                if let Format::Unsicher { k, .. } = f {
                    match letztes.iter_mut().find(|(kk, _)| kk == k) {
                        Some(e) => e.1 = i,
                        None => letztes.push((*k, i)),
                    }
                }
            }
        }
    }
    let mit_klammer = o.unsicher != UnsicherAls::Unmarkiert;
    let mut aus = Vec::new();
    for (i, t) in teile.iter().enumerate() {
        let (text, formate) = match t {
            Teil::Tab => {
                aus.push(Stueck::Tab);
                continue;
            }
            Teil::Text { text, formate } => (text, formate),
        };
        if formate.contains(&Format::KurzOffen) {
            // Wortbild absichtlich nicht gelesen: nie eine Lesung einsetzen. Ohne
            // Platzhalter steht ein neutrales festes Zeichen, damit die Stelle sichtbar
            // bleibt (Regel R33).
            let zeichen = if o.platzhalter { "⟨?⟩" } else { "…" };
            aus.push(Stueck::Text(zeichen.into(), Stil::default()));
        } else {
            let mut inhalt = text.clone();
            if formate.contains(&Format::Kreismarke) {
                inhalt = if echt && o.auszeichnung == AuszeichnungAls::Formatierung {
                    "○".into()
                } else {
                    String::new()
                };
            }
            if mit_klammer
                && formate
                    .iter()
                    .any(|f| matches!(f, Format::Unsicher { leer: true, .. }))
            {
                inhalt.clear(); // `[?]` allein: gezeigt wird nur die Marke
            }
            let mut stil = Stil::default();
            let (mut vor, mut nach) = (String::new(), Vec::new());
            let mut notizen = Vec::new();
            for f in formate {
                match o.auszeichnung {
                    AuszeichnungAls::Formatierung if echt => match f {
                        Format::Unterstrichen => stil.unterstrichen = true,
                        Format::Doppelt => stil.doppelt = true,
                        Format::Gestrichen => stil.gestrichen = true,
                        Format::Darueber => stil.darueber = true,
                        Format::Darunter => stil.darunter = true,
                        Format::Umrahmt => stil.umrahmt = true,
                        Format::Kreis => stil.kreis = true,
                        Format::Rot => stil.rot = true,
                        Format::Blei => stil.blei = true,
                        Format::AusKurzschrift => stil.kursiv = true,
                        Format::Ueberschrieben { vorher } => aus.push(Stueck::Text(
                            vorher.clone(),
                            Stil {
                                gestrichen: true,
                                ..Stil::default()
                            },
                        )),
                        _ => {}
                    },
                    AuszeichnungAls::Formatierung => {
                        if let Some((v, n)) = klammern(f) {
                            vor.push_str(&v);
                            nach.push(n);
                        }
                    }
                    AuszeichnungAls::Apparat => match f {
                        Format::Gestrichen => {
                            notizen.push(trf!("gestrichen: {inhalt}", "struck out: {inhalt}"));
                            inhalt.clear();
                        }
                        Format::Darueber => {
                            notizen.push(trf!(
                                "über der Zeile eingefügt: {inhalt}",
                                "inserted above the line: {inhalt}"
                            ));
                        }
                        Format::Darunter => {
                            notizen.push(trf!(
                                "unter der Zeile eingefügt: {inhalt}",
                                "inserted below the line: {inhalt}"
                            ));
                        }
                        Format::Ueberschrieben { vorher } => {
                            notizen.push(trf!(
                                "überschrieben, vorher: {vorher}",
                                "overwritten, before: {vorher}"
                            ));
                        }
                        _ => {}
                    },
                    AuszeichnungAls::Weglassen => {}
                }
            }
            let nach: String = nach.iter().rev().copied().collect();
            let ganz = format!("{vor}{inhalt}{nach}");
            if !ganz.is_empty() {
                aus.push(Stueck::Text(ganz, stil));
            }
            for n in notizen {
                fussnote(fussnoten, n, &mut aus);
            }
        }
        // Marke hinter dem letzten Teil einer unsicheren Stelle.
        for f in formate {
            if let Format::Unsicher { k, .. } = f
                && mit_klammer
                && letztes.iter().any(|&(kk, ii)| kk == *k && ii == i)
            {
                aus.push(Stueck::Text("[?]".into(), Stil::default()));
                if o.unsicher == UnsicherAls::KlammerUndLesarten
                    && let Some(l) = lesarten.get(*k).filter(|l| !l.is_empty())
                {
                    fussnote(
                        fussnoten,
                        trf!("Lesarten: {}", "Readings: {}", l.join(" | ")),
                        &mut aus,
                    );
                }
            }
        }
    }
    zusammenfassen(aus)
}

/// Verschmilzt benachbarte Texte gleichen Stils.
fn zusammenfassen(v: Vec<Stueck>) -> Vec<Stueck> {
    let mut aus: Vec<Stueck> = Vec::new();
    for s in v {
        if let (Stueck::Text(neu, st), Some(Stueck::Text(alt, stalt))) = (&s, aus.last_mut())
            && st == stalt
        {
            alt.push_str(neu);
            continue;
        }
        aus.push(s);
    }
    aus
}

fn ist_leer(z: &[Stueck]) -> bool {
    z.iter().all(|s| match s {
        Stueck::Text(t, _) => t.trim().is_empty(),
        Stueck::Tab => true,
        Stueck::Fussnote(_) => false,
    })
}

/// Führt die Zeilen einer Seite zu einem Absatz zusammen (siehe Modulbeschreibung).
fn fliessen(zeilen: Vec<Vec<Stueck>>) -> Vec<Stueck> {
    let mut aus: Vec<Stueck> = Vec::new();
    for zeile in zeilen {
        if ist_leer(&zeile) {
            continue;
        }
        let zeile: Vec<Stueck> = zeile
            .into_iter()
            .map(|s| match s {
                Stueck::Tab => Stueck::Text(" ".into(), Stil::default()),
                s => s,
            })
            .collect();
        if aus.is_empty() {
            aus = zeile;
            continue;
        }
        let anfang = match zeile.first() {
            Some(Stueck::Text(t, _)) => t.chars().next(),
            _ => None,
        };
        let verbinden = match (aus.last_mut(), anfang) {
            (Some(Stueck::Text(t, stil)), Some(a)) if !stil.abgesetzt() && a.is_alphabetic() => {
                let mut zeichen = t.chars().rev();
                match (zeichen.next(), zeichen.next()) {
                    (Some('¬' | '='), Some(v)) if v.is_alphabetic() => {
                        t.pop();
                        true
                    }
                    (Some('-'), Some(v)) if v.is_alphabetic() => {
                        if a.is_lowercase() {
                            t.pop();
                        }
                        true
                    }
                    _ => false,
                }
            }
            _ => false,
        };
        if !verbinden {
            aus.push(Stueck::Text(" ".into(), Stil::default()));
        }
        aus.extend(zeile);
        aus = zusammenfassen(aus);
    }
    aus
}

/// Baut eine Zeile aus ihrem Eintrag. **Kurzschrift liest nur ein Mensch:** unsichere Stellen
/// `[?…]`, die Kurzschrift sind (nach [`crate::kurzschrift::klammern`], R94: gezählt wie
/// `zerlegen`, im Zweifel Kurzschrift), werden durch den Platzhalter `⟨?⟩` ersetzt; ihr Text
/// und ihre Lesarten gelangen nie in den Export. Die übrigen Stellen bekommen die Lesarten
/// ihres Eintrags (zugeordnet wie `abgleichen`).
pub(crate) fn zeile_aus_map(
    z: &serde_json::Map<String, serde_json::Value>,
    o: &ExportOptionen,
    echt: bool,
    fussnoten: &mut Vec<String>,
) -> Vec<Stueck> {
    let roh = z.get("text").and_then(|t| t.as_str()).unwrap_or("");
    let klammern = crate::kurzschrift::klammern(z);
    let text = crate::kurzschrift::verdecken(roh, &klammern, "⟨?⟩");
    let eintraege = z.get("unsicher").and_then(|u| u.as_array());
    let lesarten: Vec<Vec<String>> = klammern
        .iter()
        .filter(|kl| !kl.kurz)
        .map(|kl| {
            kl.eintrag
                .and_then(|i| eintraege?.get(i)?.get("lesarten")?.as_array())
                .map(|l| {
                    l.iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default()
        })
        .collect();
    zeile_bauen(&text, o, echt, fussnoten, &lesarten)
}

/// Baut das Zwischenmodell für alle gewählten Seiten.
pub(crate) fn dokument_bauen(
    seiten: &[(String, &Seite)],
    o: &ExportOptionen,
    echt: bool,
) -> io::Result<Vec<SeitenBlock>> {
    let mut aus = Vec::new();
    for (kurz, s) in auswaehlen(seiten, o)? {
        let mut b = SeitenBlock::default();
        if o.seitenkoepfe {
            (b.ueberschrift, b.foto) = kopf_von(&kurz);
            b.quelle = o.quelle.then(|| quelle_von(s)).flatten();
        }
        let mut zeilen = Vec::new();
        for i in 0..s.zeilen_anzahl() {
            let Some(z) = s.zeile(i) else { continue };
            zeilen.push(zeile_aus_map(z, o, echt, &mut b.fussnoten));
        }
        b.absaetze = if o.zeilengetreu {
            zeilen
        } else {
            let a = fliessen(zeilen);
            if a.is_empty() { Vec::new() } else { vec![a] }
        };
        aus.push(b);
    }
    Ok(aus)
}

/// Schreibt den Export über eine Zwischendatei `~lesepult-*.tmp` im Zielordner und
/// benennt sie dann um. Eine gesperrte Zieldatei (Nextcloud, Virenscanner) wird bis zu
/// 25 Mal mit Pausen von `0,2 s + n·0,05 s` wiederholt; bei jedem Fehler wird die
/// Zwischendatei entfernt. Das Dokument wird vorher im Speicher gebaut; erst danach
/// entsteht der Zielordner. Eine Seite wird nie verändert.
pub fn export_schreiben(
    format: &dyn Exportformat,
    seiten: &[(String, &Seite)],
    o: &ExportOptionen,
    ziel: &Path,
) -> io::Result<()> {
    export_schreiben_mit(
        format,
        seiten,
        o,
        ziel,
        &mut |von, nach| std::fs::rename(von, nach),
        &mut |d| std::thread::sleep(d),
    )
}

/// Wie [`export_schreiben`], aber mit austauschbarem Umbenennen und Warten (für Tests).
pub fn export_schreiben_mit(
    format: &dyn Exportformat,
    seiten: &[(String, &Seite)],
    o: &ExportOptionen,
    ziel: &Path,
    umbenennen: &mut dyn FnMut(&Path, &Path) -> io::Result<()>,
    warten: &mut dyn FnMut(Duration),
) -> io::Result<()> {
    // Erst das Dokument im Speicher bauen: Scheitert das (etwa eine unbekannte Seite im
    // Umfang), entsteht weder ein Ordner noch eine Zwischendatei.
    let mut inhalt = Vec::new();
    format.schreiben(seiten, o, &mut inhalt)?;
    let ordner = ziel
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(ordner)?;
    let tmp: PathBuf = ordner.join(format!("~lesepult-{}.tmp", uuid::Uuid::new_v4().simple()));
    let ergebnis = (|| {
        let mut datei = std::fs::File::options()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        datei.write_all(&inhalt)?;
        datei.sync_all()?;
        umbenennen_wiederholt(&tmp, ziel, umbenennen, warten)
    })();
    if ergebnis.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    ergebnis
}
