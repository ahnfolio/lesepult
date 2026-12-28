//! Export als reiner Text (UTF-8, Zeilenende `\n`).

use super::{ExportOptionen, Exportformat, Stueck, dokument_bauen};
use crate::seite::Seite;
use std::io::{self, Write};

/// Reiner Text. Aufbau je Seite: Seitenkopf (wenn gewünscht), Leerzeile, Zeilen oder
/// ein Absatz, bei Fußnoten eine Leerzeile und `n Text`; zwischen den Seiten eine
/// Leerzeile. Fußnotenmarken stehen als hochgestellte Ziffern. Die Nummern beginnen
/// auf jeder Seite bei 1.
pub struct Text;

fn hoch(n: usize) -> String {
    n.to_string()
        .chars()
        .map(|c| match c {
            '0' => '⁰',
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '4' => '⁴',
            '5' => '⁵',
            '6' => '⁶',
            '7' => '⁷',
            '8' => '⁸',
            _ => '⁹',
        })
        .collect()
}

impl Exportformat for Text {
    fn name(&self) -> &'static str {
        tr!("Text", "Text")
    }

    fn endung(&self) -> &'static str {
        "txt"
    }

    fn schreiben(
        &self,
        seiten: &[(String, &Seite)],
        o: &ExportOptionen,
        ziel: &mut dyn Write,
    ) -> io::Result<()> {
        let bloecke = dokument_bauen(seiten, o, false)?;
        let mut aus = String::new();
        for (i, b) in bloecke.iter().enumerate() {
            if i > 0 {
                aus.push('\n');
            }
            let kopf = [&b.ueberschrift, &b.foto, &b.quelle];
            for k in kopf.iter().filter_map(|k| k.as_ref()) {
                aus.push_str(k);
                aus.push('\n');
            }
            if kopf.iter().any(|k| k.is_some()) {
                aus.push('\n');
            }
            for a in &b.absaetze {
                for s in a {
                    match s {
                        Stueck::Text(t, _) => aus.push_str(t),
                        Stueck::Tab => aus.push('\t'),
                        Stueck::Fussnote(n) => aus.push_str(&hoch(*n)),
                    }
                }
                aus.push('\n');
            }
            if !b.fussnoten.is_empty() {
                aus.push('\n');
                for (n, f) in b.fussnoten.iter().enumerate() {
                    aus.push_str(&format!("{} {f}\n", n + 1));
                }
            }
        }
        ziel.write_all(aus.as_bytes())
    }
}
