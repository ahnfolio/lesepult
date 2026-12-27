//! Personen der Hausgeschichte zum Vergleichen, wie sie in ihrer Projektdatei stehen.

use super::hausnummer::normalisieren;
use rusqlite::Connection;
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// Wo eine Person genannt ist, je Haus, Rolle und Quelle einmal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hausnennung {
    pub zaehlung: String,
    pub nummer: String,
    /// „Besitzer“, „Bürger“ …
    pub rolle: String,
    pub quelle: String,
    pub von: Option<i32>,
    pub bis: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hausperson {
    pub id: i64,
    /// Bleibt dort immer dieselbe; ab Schema 6.
    pub kennung: Option<String>,
    pub vorname: String,
    pub nachname: String,
    pub beruf: Option<String>,
    /// Zusatz oder Stand, etwa „alt“.
    pub zusatz: Option<String>,
    pub geburtsjahr: Option<i32>,
    pub sterbejahr: Option<i32>,
    pub vater: Option<i64>,
    pub mutter: Option<i64>,
    pub kinder: Vec<i64>,
    pub nennungen: Vec<Hausnennung>,
}

impl Hausperson {
    pub fn name(&self) -> String {
        format!("{} {}", self.vorname, self.nachname)
            .trim()
            .to_owned()
    }

    /// Erstes und letztes Jahr, aus dem es eine Angabe gibt.
    pub fn zeit(&self) -> Option<(i32, i32)> {
        let jahre = || self.nennungen.iter().flat_map(|n| [n.von, n.bis]).flatten();
        Some((jahre().min()?, jahre().max()?))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct Hauspersonen {
    pub personen: BTreeMap<i64, Hausperson>,
    /// Als verschieden bestätigt, beide Richtungen.
    pub verschieden: HashSet<(i64, i64)>,
    /// Kennung der Projektdatei; ab Schema 6.
    pub projekt: Option<String>,
    /// Kennung → wer sie heute trägt; nach dem Teilen mehrere, nach dem Zusammenführen auch die
    /// Kennung der aufgegangenen Person.
    pub kennungen: BTreeMap<String, BTreeSet<i64>>,
}

/// Leerer Text ist keine Angabe.
fn angabe(t: Option<String>) -> Option<String> {
    t.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

/// Ab hier haben Personen und Projektdatei eine Kennung.
const MIT_KENNUNG: i64 = 6;
/// Ab hier kann eine KI Fundstellen eingetragen haben.
const MIT_DURCHGANG: i64 = 7;

/// Ab hier kann die Hausgeschichte Einträge aus dem Lesepult übernommen haben.
const MIT_LESEPULT: i64 = 8;

/// Bedingung für eine Fundstelle `c` oder keine. Kein Beleg ist, was eine KI eingetragen und noch
/// kein Mensch bestätigt hat, und was aus dem Lesepult selbst kommt: Sonst bestätigte eine Lesung
/// sich selbst. Eine Nennung ganz ohne Fundstelle gilt.
pub(super) fn nur_belegtes(schema: i64) -> &'static str {
    if schema >= MIT_LESEPULT {
        "((c.durchgang_id IS NULL OR c.status = 'ok')
          AND (c.id IS NULL OR c.id NOT IN (SELECT id FROM lesepult_fundstellen)))"
    } else if schema >= MIT_DURCHGANG {
        "(c.durchgang_id IS NULL OR c.status = 'ok')"
    } else {
        "1"
    }
}

/// Vater oder Mutter einer Person `p`, außer das Einlesen aus dem Lesepult hat sie eingetragen.
fn elternteil(schema: i64, wer: &str) -> String {
    if schema < MIT_LESEPULT {
        return format!("p.{wer}_id");
    }
    format!(
        "CASE WHEN EXISTS (SELECT 1 FROM lesepult_nennungen n JOIN events e ON e.id = n.event_id
                           WHERE e.person_id = p.id AND n.{wer}_gesetzt = 1)
              THEN NULL ELSE p.{wer}_id END"
    )
}

pub(super) fn lesen(c: &Connection, schema: i64) -> rusqlite::Result<Hauspersonen> {
    let mit_kennung = schema >= MIT_KENNUNG;
    let belegt = nur_belegtes(schema);
    let mut aus = Hauspersonen::default();
    let kennung = if mit_kennung { "kennung" } else { "NULL" };
    let (vater, mutter) = (elternteil(schema, "vater"), elternteil(schema, "mutter"));
    let mut s = c.prepare(&format!(
        "SELECT id, vorname, nachname, beruf, zusatz, stand, geburtsjahr, sterbejahr, {vater},
                {mutter}, {kennung} FROM persons p
         -- Nicht, wer nur in etwas genannt ist, das kein Beleg ist.
         WHERE NOT EXISTS (SELECT 1 FROM events e WHERE e.person_id = p.id)
            OR EXISTS (SELECT 1 FROM events e
                       LEFT JOIN event_citations ec ON ec.event_id = e.id
                       LEFT JOIN citations c ON c.id = ec.citation_id
                       WHERE e.person_id = p.id AND {belegt})"
    ))?;
    let mut zeilen = s.query([])?;
    while let Some(z) = zeilen.next()? {
        let id = z.get(0)?;
        let zusatz: Vec<String> = [angabe(z.get(4)?), angabe(z.get(5)?)]
            .into_iter()
            .flatten()
            .collect();
        aus.personen.insert(
            id,
            Hausperson {
                id,
                kennung: angabe(z.get(10)?),
                vorname: z.get(1)?,
                nachname: z.get(2)?,
                beruf: angabe(z.get(3)?),
                zusatz: (!zusatz.is_empty()).then(|| zusatz.join(", ")),
                geburtsjahr: z.get(6)?,
                sterbejahr: z.get(7)?,
                vater: z.get(8)?,
                mutter: z.get(9)?,
                kinder: Vec::new(),
                nennungen: Vec::new(),
            },
        );
    }
    let eltern: Vec<(i64, i64)> = aus
        .personen
        .values()
        .flat_map(|p| [p.vater, p.mutter].into_iter().flatten().map(|e| (e, p.id)))
        .collect();
    for (e, kind) in eltern {
        if let Some(p) = aus.personen.get_mut(&e) {
            p.kinder.push(kind);
        }
        aus.verschieden.extend([(e, kind), (kind, e)]);
    }
    let mut s = c.prepare(&format!(
        "SELECT e.person_id, z.name, h.hausnummer, e.typ, coalesce(o.titel, s.titel, '') AS quelle,
                min(coalesce(e.jahr, o.von, s.von)), max(coalesce(e.jahr, o.bis, s.bis))
         FROM events e
         JOIN houses h ON h.id = e.haus_id
         JOIN zaehlungen z ON z.id = h.zaehlung_id
         LEFT JOIN event_citations ec ON ec.event_id = e.id
         LEFT JOIN citations c ON c.id = ec.citation_id
         LEFT JOIN sources s ON s.id = c.source_id
         LEFT JOIN sources o ON o.id = s.abschrift_von
         WHERE {belegt}
         GROUP BY e.person_id, z.name, h.hausnummer, e.typ, quelle
         ORDER BY e.person_id, 6, z.name, h.hausnummer, quelle, e.typ"
    ))?;
    let mut zeilen = s.query([])?;
    while let Some(z) = zeilen.next()? {
        let nummer: String = z.get(2)?;
        if let Some(p) = aus.personen.get_mut(&z.get(0)?) {
            p.nennungen.push(Hausnennung {
                zaehlung: z.get(1)?,
                nummer: normalisieren(&nummer).unwrap_or(nummer),
                rolle: z.get(3)?,
                quelle: z.get(4)?,
                von: z.get(5)?,
                bis: z.get(6)?,
            });
        }
    }
    let mut s = c.prepare("SELECT a, b FROM personen_verschieden")?;
    let mut zeilen = s.query([])?;
    while let Some(z) = zeilen.next()? {
        let (a, b) = (z.get(0)?, z.get(1)?);
        aus.verschieden.extend([(a, b), (b, a)]);
    }
    if mit_kennung {
        aus.projekt = c.query_row("SELECT kennung FROM projekt_angaben", [], |z| z.get(0))?;
        for p in aus.personen.values() {
            if let Some(k) = &p.kennung {
                aus.kennungen.entry(k.clone()).or_default().insert(p.id);
            }
        }
        let mut s = c.prepare("SELECT kennung, person_id FROM personen_verlauf")?;
        let mut zeilen = s.query([])?;
        while let Some(z) = zeilen.next()? {
            let id = z.get(1)?;
            if aus.personen.contains_key(&id) {
                aus.kennungen.entry(z.get(0)?).or_default().insert(id);
            }
        }
    }
    Ok(aus)
}
