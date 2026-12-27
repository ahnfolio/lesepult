//! Wer laut Ortsgeschichte in welchem Haus genannt ist, aus ihrer Projektdatei (nur gelesen).
//! Dient der Frage, zu welcher Zählung eine Hausnummer gehört, und der Namenshilfe; nie ändert
//! sich dadurch eine Lesung.

use super::hausnummer::normalisieren;
use super::hauspersonen::{self, Hausperson, Hauspersonen, nur_belegtes};
use super::namen::{aehnlich, vereinfachen};
use super::regelwerk::Hausverweis;
use rusqlite::{Connection, OpenFlags};
use std::collections::BTreeMap;
use std::path::Path;

/// Ein in einem Haus bekannter Familienname.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hausname {
    pub name: String,
    pub quelle: String,
    pub von: Option<i32>,
    pub bis: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Besitzerbestand {
    /// Zählung und Hausnummer → Namen, je Name und Quelle einmal.
    haeuser: BTreeMap<(String, String), Vec<Hausname>>,
    personen: Hauspersonen,
}

impl Besitzerbestand {
    pub fn namen(&self, zaehlung: &str, nummer: &str) -> &[Hausname] {
        self.haeuser
            .get(&(zaehlung.to_owned(), nummer.to_owned()))
            .map_or(&[], Vec::as_slice)
    }

    /// Ist im Haus jemand mit diesem oder einem ähnlich geschriebenen Namen genannt?
    pub fn passt(&self, zaehlung: &str, nummer: &str, name: &str) -> bool {
        let name = vereinfachen(name);
        self.namen(zaehlung, nummer)
            .iter()
            .any(|n| aehnlich(&vereinfachen(&n.name), &name))
    }

    pub fn person(&self, id: i64) -> Option<&Hausperson> {
        self.personen.personen.get(&id)
    }

    /// Der Verweis auf eine Person, wie ihn eine Antwort festhält.
    pub fn verweis(&self, p: &Hausperson) -> Hausverweis {
        Hausverweis {
            id: p.id,
            name: p.name(),
            kennung: p.kennung.clone(),
            projekt: p.kennung.as_ref().and(self.personen.projekt.clone()),
        }
    }

    /// Wen meint der Verweis heute? `None`, wenn das nicht eindeutig ist; dann wird neu gefragt.
    pub fn zu_verweis(&self, v: &Hausverweis) -> Option<&Hausperson> {
        let h = &self.personen;
        let (Some(k), Some(projekt)) = (&v.kennung, &h.projekt) else {
            // Ohne Kennung kann die Nummer inzwischen jemand anderem gehören.
            return self.person(v.id).filter(|p| p.name() == v.name);
        };
        if v.projekt.as_ref().is_some_and(|p| p != projekt) {
            return None;
        }
        let ids = h.kennungen.get(k).filter(|ids| ids.len() == 1)?;
        self.person(*ids.first()?)
            .filter(|p| aehnlich(&vereinfachen(&p.name()), &vereinfachen(&v.name)))
    }

    /// Kennung der Projektdatei; ab Schema 6 der Hausgeschichte.
    pub fn projekt(&self) -> Option<&str> {
        self.personen.projekt.as_deref()
    }

    pub fn personen(&self) -> impl Iterator<Item = &Hausperson> {
        self.personen.personen.values()
    }

    /// Sind es dort zwei Personen: als verschieden bestätigt oder Elternteil und Kind?
    pub fn verschieden(&self, a: i64, b: i64) -> bool {
        self.personen.verschieden.contains(&(a, b))
    }
}

/// Schemas der Projektdatei, die hier bekannt sind. Ein neueres sagt mit `lesbar_ab`, welchen
/// Stand man dafür kennen muss.
const SCHEMA: std::ops::RangeInclusive<i64> = 5..=8;

/// Liest die Projektdatei der Ortsgeschichte (`*.hausgeschichte`), ohne sie zu ändern. Blockiert:
/// nie im Oberflächen-Thread aufrufen.
pub fn aus_projektdatei(pfad: &Path) -> Result<Besitzerbestand, String> {
    let unlesbar = |e: rusqlite::Error| {
        trf!(
            "{} ist keine lesbare Projektdatei der Hausgeschichte: {e}",
            "{} is not a readable Hausgeschichte project file: {e}",
            pfad.display()
        )
    };
    let c =
        Connection::open_with_flags(pfad, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(unlesbar)?;
    let stand: i64 = c
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(unlesbar)?;
    let lesbar = || {
        let ab = c.query_row("SELECT lesbar_ab FROM projekt_angaben", [], |r| r.get(0));
        ab.is_ok_and(|ab: i64| ab <= *SCHEMA.end())
    };
    if stand > *SCHEMA.end() && !lesbar() {
        return Err(trf!(
            "{} stammt aus einer neueren Hausgeschichte. Bitte Lesepult aktualisieren.",
            "{} comes from a newer Hausgeschichte. Please update Lesepult.",
            pfad.display()
        ));
    }
    if (1..*SCHEMA.start()).contains(&stand) {
        return Err(trf!(
            "{} hat einen älteren Stand. Bitte einmal öffnen, und zwar mit der aktuellen Hausgeschichte.",
            "{} is an older version. Please open it once with the current Hausgeschichte.",
            pfad.display()
        ));
    }
    let lesen = || -> rusqlite::Result<Besitzerbestand> {
        let belegt = nur_belegtes(stand);
        let mut s = c.prepare(&format!(
            "SELECT z.name, h.hausnummer, p.nachname, coalesce(o.titel, s.titel, '') AS quelle,
                    min(coalesce(e.jahr, o.von, s.von)), max(coalesce(e.jahr, o.bis, s.bis))
             FROM events e
             JOIN persons p ON p.id = e.person_id
             JOIN houses h ON h.id = e.haus_id
             JOIN zaehlungen z ON z.id = h.zaehlung_id
             LEFT JOIN event_citations ec ON ec.event_id = e.id
             LEFT JOIN citations c ON c.id = ec.citation_id
             LEFT JOIN sources s ON s.id = c.source_id
             -- Eine Zweitschrift zählt als ihr Original, nicht als weiterer Beleg.
             LEFT JOIN sources o ON o.id = s.abschrift_von
             WHERE p.nachname != '' AND {belegt}
             GROUP BY z.name, h.hausnummer, p.nachname, quelle
             ORDER BY z.name, h.hausnummer, 5, p.nachname, quelle"
        ))?;
        let mut aus = Besitzerbestand::default();
        let mut zeilen = s.query([])?;
        while let Some(z) = zeilen.next()? {
            let nummer: String = z.get(1)?;
            let nummer = normalisieren(&nummer).unwrap_or(nummer);
            aus.haeuser
                .entry((z.get(0)?, nummer))
                .or_default()
                .push(Hausname {
                    name: z.get(2)?,
                    quelle: z.get(3)?,
                    von: z.get(4)?,
                    bis: z.get(5)?,
                });
        }
        aus.personen = hauspersonen::lesen(&c, stand)?;
        Ok(aus)
    };
    lesen().map_err(unlesbar)
}
