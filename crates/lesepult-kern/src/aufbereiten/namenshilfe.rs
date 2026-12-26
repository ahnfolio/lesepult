//! Namenshilfe: welche Familiennamen in einem Haus bekannt sind, wenn der geschriebene Name
//! unsicher ist. Nur ein Hinweis; entscheiden muss, wer das Foto ansieht.

use super::besitzer::{Besitzerbestand, Hausname};
use super::fassung::Aufbereitet;
use super::gemeint::Sicherheit;
use super::geschrieben::{Angabe, Herkunft};
use super::haushalt::Wohnt;
use crate::auszeichnung::ohne_auszeichnung;
use crate::kurzschrift::klammern;
use crate::seite::Seite;

/// Namen zur Person an Stelle `person`; leer, wenn die Hilfe hier nicht gilt.
pub fn namenshilfe(e: &Aufbereitet, person: usize, b: &Besitzerbestand) -> Vec<Hausname> {
    let Some(p) = e.personen.get(person) else {
        return Vec::new();
    };
    let name = &p.geschrieben.name;
    let klar = |g: &super::gemeint::Gemeint| g.sicherheit == Sicherheit::Klar && !g.unsicher;
    if !name.unsicher
        || name.herkunft == Herkunft::Ungelesen
        || p.wohnt != Wohnt::Ja
        || !klar(&e.hausnummer)
        || e.hausnummer.vermutet
        || !klar(&e.zaehlung)
    {
        return Vec::new();
    }
    match (&e.zaehlung.wert, &e.hausnummer.wert) {
        (Some(z), Some(h)) => b.namen(z, h).to_vec(),
        _ => Vec::new(),
    }
}

/// Was die Hausgeschichte zu einem unsicheren Namen in der Abschrift kennt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Haushilfe {
    pub haus: String,
    pub namen: Vec<Hausname>,
}

/// Hilfe zur `k`-ten unsicheren Stelle der Zeile `zi` von `s`. Nur wenn die Stelle der ganze
/// Familienname einer Person ist und feststeht, welcher: ein Name aus der Hausgeschichte ersetzt
/// sie als Ganzes.
pub fn fuer_stelle(
    eintraege: &[Aufbereitet],
    rel: &str,
    s: &Seite,
    zi: usize,
    k: usize,
    b: &Besitzerbestand,
) -> Option<Haushilfe> {
    let z = s.zeile(zi)?;
    let n = z.get("n")?.as_i64()?;
    let st = klammern(z).into_iter().find(|x| x.eintrag == Some(k))?;
    let text = z.get("text")?.as_str()?;
    let vor = text[..st.start].chars().next_back();
    let nach = text[st.ende..].chars().next();
    if st.kurz
        || z.get("unsicher")?.get(k)?.get("stelle")?.as_str()? != st.stelle
        || [vor, nach].into_iter().flatten().any(char::is_alphanumeric)
    {
        return None;
    }
    let gleich = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    let innen = lesung(&st.stelle);
    for e in eintraege {
        let g = &e.geschrieben;
        if g.ort.rel != rel || !g.zeilen.contains(&n) {
            continue;
        }
        let stellen = g
            .zeilen
            .iter()
            .filter_map(|n| s.zeile(s.index_von_n(*n)?))
            .flat_map(klammern)
            .filter(|x| gleich(&lesung(&x.stelle), &innen))
            .count();
        let hier = |a: &Angabe| a.unsicher && gleich(&a.text, &innen);
        let anders = hier(&g.hausnummer)
            || g.personen.iter().any(|p| {
                [&p.bezeichnung, &p.vorname, &p.beruf, &p.stand, &p.herkunft]
                    .into_iter()
                    .any(hier)
            });
        if stellen != 1 || anders {
            continue;
        }
        for i in (0..g.personen.len()).filter(|&i| hier(&g.personen[i].name)) {
            let namen = namenshilfe(e, i, b);
            if let (false, Some(haus)) = (namen.is_empty(), &e.hausnummer.wert) {
                return Some(Haushilfe {
                    haus: haus.clone(),
                    namen,
                });
            }
        }
    }
    None
}

/// Das Gelesene einer Stelle `[?…]` ohne Klammern und Auszeichnung.
fn lesung(stelle: &str) -> String {
    let innen = stelle.strip_prefix("[?").unwrap_or(stelle);
    ohne_auszeichnung(innen.strip_suffix(']').unwrap_or(innen))
}
