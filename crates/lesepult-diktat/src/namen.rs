//! Wortliste für die Erkennung: Namen und Orte, die sie bevorzugen soll.

use std::collections::HashSet;
use std::sync::LazyLock;

use lesepult_kern::kurzschrift::text_verdeckt;
use lesepult_kern::seite::Seite;
use regex::Regex;

/// Höchstens so viele Wörter; mehr macht die Erkennung langsamer und ungenauer.
pub const HOECHSTENS: usize = 200;

static LEER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\?\]|⟨\?⟩").expect("Muster"));
/// Großgeschriebene ganze Wörter ab drei Buchstaben, ohne Abkürzungen („Gg.“).
static WORT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b[A-ZÄÖÜ][A-Za-zÄÖÜäöüß]{2,}\b\.?").expect("Muster"));

/// Wörter mit großem Anfang aus der Wortliste des Projekts (`woerter.txt`) und der Seite,
/// jedes einmal. Die Wortliste geht vor; von der Seite zählen die letzten Zeilen zuerst,
/// weil dort gerade diktiert wird. Lesungen von Kurzschrift gehören nicht dazu.
pub fn namen(seite: &Seite, woerter_txt: &str) -> Vec<String> {
    let mut gesehen = HashSet::new();
    let zeilen = (0..seite.zeilen_anzahl())
        .rev()
        .filter_map(|i| seite.zeile(i))
        .map(text_verdeckt);
    woerter_txt
        .lines()
        .map(str::to_owned)
        .chain(zeilen)
        .flat_map(|z| {
            let z = LEER.replace_all(&z, " ");
            WORT.find_iter(&z)
                .map(|m| m.as_str().to_owned())
                .collect::<Vec<_>>()
        })
        .filter(|w| !w.ends_with('.') || w.len() > 5)
        .map(|w| w.trim_end_matches('.').to_owned())
        .filter(|w| gesehen.insert(w.clone()))
        .take(HOECHSTENS)
        .collect()
}
