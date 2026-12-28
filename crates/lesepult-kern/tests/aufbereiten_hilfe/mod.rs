//! Erfundene Einträge für die Tests zu „Aufbereiten“.
#![allow(dead_code)]

use lesepult_kern::aufbereiten::antworten::{Ablage, Antwort};
use lesepult_kern::aufbereiten::regelwerk::Regelwerk;
use lesepult_kern::seite::Seite;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub const SEITE: &str = "V/SAM_9001.json";

/// Eine Taufe mit Vater. `zeilentext` ist ihre Zeile, ohne Angabe alles nebeneinander.
pub fn taufe(datum: &str, haus: &str, vorname: &str, name: &str, beruf: &str) -> Value {
    json!({"art": "Taufe", "datum": datum, "hausnummer": haus,
        "personen": [{"rolle": "Vater", "vorname": vorname, "name": name, "beruf": beruf}]})
}

pub fn eintrag(art: &str, datum: &str, haus: &str, personen: Value) -> Value {
    json!({"art": art, "datum": datum, "hausnummer": haus, "personen": personen})
}

pub fn mutter(e: &mut Value, vorname: &str) {
    e["personen"]
        .as_array_mut()
        .unwrap()
        .push(json!({"rolle": "Mutter", "vorname": vorname}));
}

/// Eine Seite; je Eintrag eine Zeile und die id `e-1`, `e-2` …
pub fn seite(eintraege: Vec<Value>) -> Seite {
    let mut zeilen = Vec::new();
    let mut liste = Vec::new();
    for (i, mut e) in eintraege.into_iter().enumerate() {
        let n = i + 1;
        let o = e.as_object_mut().unwrap();
        let text = o.shift_remove("zeilentext").unwrap_or_else(|| {
            let mut t = Vec::new();
            for p in o["personen"].as_array().unwrap() {
                t.extend(
                    p.as_object()
                        .unwrap()
                        .iter()
                        .filter(|(k, _)| *k != "rolle")
                        .filter_map(|(_, v)| v.as_str()),
                );
            }
            t.extend(o["hausnummer"].as_str());
            json!(t.join(" "))
        });
        if o["datum"] == "" {
            o.insert("datum".into(), Value::Null);
        }
        o.insert("id".into(), json!(format!("e-{n}")));
        o.insert("zeilen".into(), json!([n]));
        zeilen.push(json!({"n": n, "text": text}));
        liste.push(e);
    }
    let v = json!({"zeilen": zeilen, "eintraege": liste});
    Seite::aus_bytes(v.to_string().as_bytes()).unwrap()
}

pub fn bestand(eintraege: Vec<Value>) -> BTreeMap<String, Seite> {
    BTreeMap::from([(SEITE.to_owned(), seite(eintraege))])
}

pub fn ablage() -> Ablage {
    Ablage {
        seiten: BTreeMap::new(),
        staende: BTreeMap::new(),
        vorschlaege: BTreeMap::new(),
        regeln: Regelwerk::vorgabe_zellingen(),
        arten: Default::default(),
        regeln_stand: None,
        fehler: Vec::new(),
    }
}

pub fn antworten(
    a: &mut Ablage,
    eintrag: &str,
    person: Option<(usize, &str)>,
    feld: &str,
    wert: &str,
    geschrieben: &str,
) {
    let mut v = json!({"eintrag": eintrag, "feld": feld, "wert": wert, "art": "bestaetigt", "geschrieben": geschrieben});
    if let Some(p) = person {
        v["person"] = json!(p);
    }
    let v: Antwort = serde_json::from_value(v).unwrap();
    a.seiten.entry(SEITE.into()).or_default().antworten.push(v);
}

/// Die gelesenen Tabellen der Hausgeschichte (Schema 5).
const SCHEMA: &str = "PRAGMA user_version = 5;
    CREATE TABLE zaehlungen (id INTEGER PRIMARY KEY, name TEXT UNIQUE);
    CREATE TABLE houses (id INTEGER PRIMARY KEY, zaehlung_id INTEGER, hausnummer TEXT,
        UNIQUE (zaehlung_id, hausnummer));
    CREATE TABLE persons (id INTEGER PRIMARY KEY, vorname TEXT NOT NULL DEFAULT '',
        nachname TEXT NOT NULL, zusatz TEXT, stand TEXT, beruf TEXT, geburtsjahr INTEGER,
        sterbejahr INTEGER, vater_id INTEGER, mutter_id INTEGER);
    CREATE TABLE sources (id INTEGER PRIMARY KEY, titel TEXT UNIQUE, von INTEGER, bis INTEGER,
        abschrift_von INTEGER);
    CREATE TABLE citations (id INTEGER PRIMARY KEY, source_id INTEGER);
    CREATE TABLE events (id INTEGER PRIMARY KEY, person_id INTEGER, haus_id INTEGER,
        typ TEXT NOT NULL DEFAULT 'Besitzer', jahr INTEGER, zusatz TEXT);
    CREATE TABLE event_citations (event_id INTEGER, citation_id INTEGER);
    CREATE TABLE personen_verschieden (a INTEGER, b INTEGER);";

fn nennen(
    c: &rusqlite::Connection,
    person: i64,
    (z, nr): (&str, &str),
    quelle: &str,
    (jahr, zeit): (Option<i32>, Option<(i32, i32)>),
) {
    let tun = |sql: &str, p: &[&dyn rusqlite::ToSql]| c.execute(sql, p).unwrap();
    tun("INSERT OR IGNORE INTO zaehlungen (name) VALUES (?1)", &[&z]);
    tun(
        "INSERT OR IGNORE INTO houses (zaehlung_id, hausnummer)
         SELECT id, ?2 FROM zaehlungen WHERE name = ?1",
        &[&z, &nr],
    );
    tun(
        "INSERT OR IGNORE INTO sources (titel, von, bis) VALUES (?1, ?2, ?3)",
        &[&quelle, &zeit.map(|z| z.0), &zeit.map(|z| z.1)],
    );
    tun(
        "INSERT INTO citations (source_id) SELECT id FROM sources WHERE titel = ?1",
        &[&quelle],
    );
    let b = c.last_insert_rowid();
    tun(
        "INSERT INTO events (person_id, haus_id, jahr) SELECT ?1, h.id, ?2 FROM houses h
         JOIN zaehlungen z ON z.id = h.zaehlung_id WHERE z.name = ?3 AND h.hausnummer = ?4",
        &[&person, &jahr, &z, &nr],
    );
    tun(
        "INSERT INTO event_citations VALUES (?1, ?2)",
        &[&c.last_insert_rowid(), &b],
    );
}

fn datei() -> (tempfile::TempDir, PathBuf, rusqlite::Connection) {
    let t = tempfile::tempdir().unwrap();
    let pfad = t.path().join("Probe.hausgeschichte");
    let c = rusqlite::Connection::open(&pfad).unwrap();
    c.execute_batch(SCHEMA).unwrap();
    (t, pfad, c)
}

/// Projektdatei der Ortsgeschichte: Zählung, Hausnummer, Familienname, Quelle, Jahr.
pub fn projektdatei(
    zeilen: &[(&str, String, &str, &str, Option<i32>)],
) -> (tempfile::TempDir, PathBuf) {
    let (t, pfad, c) = datei();
    for (z, nr, name, quelle, jahr) in zeilen {
        c.execute("INSERT INTO persons (nachname) VALUES (?1)", [name])
            .unwrap();
        nennen(&c, c.last_insert_rowid(), (z, nr), quelle, (*jahr, None));
    }
    (t, pfad)
}

/// Eine Person der Hausgeschichte; ihre Nummer ist ihre Stelle ab 1.
#[derive(Default, Clone)]
pub struct Hp<'a> {
    pub vorname: &'a str,
    pub name: &'a str,
    pub beruf: Option<&'a str>,
    pub zusatz: Option<&'a str>,
    pub sterbejahr: Option<i32>,
    pub vater: Option<i64>,
    /// Zählung, Hausnummer, Quelle, deren Zeitraum.
    pub genannt: &'a [(&'a str, &'a str, &'a str, (i32, i32))],
}

pub fn hausgeschichte(personen: &[Hp], verschieden: &[(i64, i64)]) -> (tempfile::TempDir, PathBuf) {
    let (t, pfad, c) = datei();
    for p in personen {
        c.execute(
            "INSERT INTO persons (vorname, nachname, beruf, zusatz, sterbejahr, vater_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![p.vorname, p.name, p.beruf, p.zusatz, p.sterbejahr, p.vater],
        )
        .unwrap();
        let id = c.last_insert_rowid();
        for (z, nr, quelle, zeit) in p.genannt {
            nennen(&c, id, (z, nr), quelle, (None, Some(*zeit)));
        }
    }
    for (a, b) in verschieden {
        c.execute("INSERT INTO personen_verschieden VALUES (?1, ?2)", [a, b])
            .unwrap();
    }
    (t, pfad)
}

/// Stellt auf Schema 6 um: Person `n` bekommt die Kennung `k<n>`, die Datei `projekt`.
pub fn auf_schema_6(pfad: &std::path::Path) -> rusqlite::Connection {
    let c = rusqlite::Connection::open(pfad).unwrap();
    c.execute_batch(
        "PRAGMA user_version = 6;
         ALTER TABLE persons ADD COLUMN kennung TEXT;
         UPDATE persons SET kennung = 'k' || id;
         CREATE TABLE projekt_angaben (id INTEGER PRIMARY KEY CHECK (id = 1),
             kennung TEXT NOT NULL, lesbar_ab INTEGER NOT NULL DEFAULT 5);
         INSERT INTO projekt_angaben (id, kennung) VALUES (1, 'projekt');
         CREATE TABLE personen_verlauf (kennung TEXT NOT NULL, person_id INTEGER NOT NULL,
             art TEXT NOT NULL, PRIMARY KEY (kennung, person_id));",
    )
    .unwrap();
    c
}

/// Was Schema 7 den Fundstellen hinzufügt; `status` gibt es dort schon immer.
pub const DURCHGANG: &str = "ALTER TABLE citations ADD COLUMN durchgang_id INTEGER;
    ALTER TABLE citations ADD COLUMN status TEXT NOT NULL DEFAULT 'ok';";

/// Stellt eine Datei mit Schema 5 auf Schema 7 um, in der eine KI eingetragen hat.
pub fn auf_schema_7(pfad: &std::path::Path) -> rusqlite::Connection {
    let c = auf_schema_6(pfad);
    c.execute_batch(DURCHGANG).unwrap();
    c.execute_batch("PRAGMA user_version = 7; UPDATE projekt_angaben SET lesbar_ab = 7;")
        .unwrap();
    c
}

/// Die KI hat die Fundstellen dieser Quelle eingetragen; `status`: `pruefen` oder `ok`.
pub fn von_ki(c: &rusqlite::Connection, quelle: &str, status: &str) {
    let n = c
        .execute(
            "UPDATE citations SET durchgang_id = 1, status = ?2
             WHERE source_id = (SELECT id FROM sources WHERE titel = ?1)",
            [quelle, status],
        )
        .unwrap();
    assert!(n > 0, "{quelle}");
}

/// Stellt eine Datei mit Schema 5 auf Schema 8 um, in die Einträge aus dem Lesepult übernommen
/// sind. Nur die Tabellen und Spalten, die hier gelesen werden.
pub fn auf_schema_8(pfad: &std::path::Path) -> rusqlite::Connection {
    let c = auf_schema_7(pfad);
    c.execute_batch(
        "PRAGMA user_version = 8;
         UPDATE projekt_angaben SET lesbar_ab = 8;
         CREATE TABLE lesepult_eintraege (kennung TEXT PRIMARY KEY, citation_id INTEGER UNIQUE);
         CREATE TABLE lesepult_nennungen (kennung TEXT PRIMARY KEY, event_id INTEGER UNIQUE,
             vater_gesetzt INTEGER NOT NULL DEFAULT 0, mutter_gesetzt INTEGER NOT NULL DEFAULT 0);
         CREATE VIEW lesepult_fundstellen AS
             SELECT citation_id AS id FROM lesepult_eintraege WHERE citation_id IS NOT NULL;",
    )
    .unwrap();
    c
}

/// Die Fundstellen dieser Quelle und ihre Nennungen kommen aus dem Lesepult.
pub fn aus_lesepult(c: &rusqlite::Connection, quelle: &str) {
    let n = c
        .execute(
            "INSERT INTO lesepult_eintraege SELECT 'e' || c.id, c.id FROM citations c
             JOIN sources s ON s.id = c.source_id WHERE s.titel = ?1",
            [quelle],
        )
        .unwrap();
    assert!(n > 0, "{quelle}");
    c.execute(
        "INSERT INTO lesepult_nennungen (kennung, event_id)
         SELECT 'n' || ec.event_id, ec.event_id FROM event_citations ec
         JOIN lesepult_eintraege l ON l.citation_id = ec.citation_id",
        [],
    )
    .unwrap();
}
