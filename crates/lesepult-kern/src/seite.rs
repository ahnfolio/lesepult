//! Eine Seite (eine JSON-Datei je Foto) als ordnungserhaltendes Dokument.
//!
//! Das Dokument ist ein `serde_json::Value` mit `preserve_order`: Unbekannte
//! Felder und die Schlüsselreihenfolge bleiben erhalten. Die Ansichten
//! (`ZeileAnsicht` usw.) sind nur Lesehilfen und kopieren, was sie brauchen.
//! Felder: siehe `FORMAT.md`.

use crate::fehler::{Ergebnis, Fehler};
use crate::format::formatieren;
use serde_json::{Map, Value};

/// Stand einer Seite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeitenStand {
    Offen,
    Bearbeitung,
    Geprueft,
}

impl SeitenStand {
    /// Anzeigename wie `STAENDE` in `pruefen.html:836`.
    pub fn name(self) -> &'static str {
        match self {
            SeitenStand::Offen => tr!("nicht begonnen", "not started"),
            SeitenStand::Bearbeitung => tr!("in Bearbeitung", "in progress"),
            SeitenStand::Geprueft => tr!("geprüft", "reviewed"),
        }
    }

    /// Wert des Felds `status`.
    pub fn status(self) -> &'static str {
        match self {
            SeitenStand::Offen => "offen",
            SeitenStand::Bearbeitung => "bearbeitung",
            SeitenStand::Geprueft => "geprueft",
        }
    }
}

/// Entfernt einen Schlüssel und behält die Reihenfolge der übrigen
/// (`shift_remove`, nie `remove`/`swap_remove`).
pub fn entfernen(m: &mut Map<String, Value>, schluessel: &str) -> Option<Value> {
    m.shift_remove(schluessel)
}

/// Eine unsichere Stelle einer Zeile.
#[derive(Debug, Clone, PartialEq)]
pub struct UnsicherAnsicht {
    pub stelle: String,
    pub x: Option<f64>,
    pub lesarten: Vec<String>,
    pub zeichen: Option<String>,
    pub grund: Option<String>,
    /// Ohne `maschine: false` ist die Maschine unsicher (`FORMAT.md`, „Zeilen“).
    pub maschine: bool,
    pub pruefer: bool,
    pub falsch: bool,
    pub bisher: Option<String>,
    pub kasten: Option<[f64; 4]>,
    pub umriss: Option<Vec<[f64; 2]>>,
    /// Kurzschrift-Stelle (`kurzschrift::ist_kurz_u`): zeigt nie die Lesung der Maschine.
    pub kurzschrift: bool,
}

/// Rahmen um ein Kurzschrift-Wortbild (`kurzschrift_rahmen`).
#[derive(Debug, Clone, PartialEq)]
pub struct RahmenAnsicht {
    pub nr: usize,
    pub stelle: String,
    pub kasten: [f64; 4],
    pub umriss: Option<Vec<[f64; 2]>>,
    /// `quelle == "pruefer"` (sonst `auto`).
    pub geprueft: bool,
}

/// Lesesicht auf eine Zeile.
#[derive(Debug, Clone, PartialEq)]
pub struct ZeileAnsicht {
    pub id: Option<String>,
    pub n: i64,
    pub y: Option<f64>,
    pub text: String,
    /// Je Stelle `[?…]` des Texts (gezählt wie `auszeichnung::zerlegen`, Eintrag `k` zur
    /// `k`-ten Stelle) ihr Eintrag, zugeordnet wie `abgleichen` auf einer Kopie (R94);
    /// eine Stelle ohne Eintrag bekommt einen leeren der Maschine. `kurzschrift` kommt
    /// aus `kurzschrift::klammern` (im Zweifel Kurzschrift).
    pub unsicher: Vec<UnsicherAnsicht>,
    /// Einträge in `unsicher` ohne Kurzschrift, roh gezählt wie `kurzschrift::stellen_zahl`
    /// (auch `null`).
    pub eintraege_ohne_kurz: usize,
    pub rahmen: Vec<RahmenAnsicht>,
    /// (Quelle, Text)
    pub fremdlesungen: Vec<(String, String)>,
    pub spalten: Option<Vec<Option<f64>>>,
    pub grundlinie: Option<Vec<[f64; 2]>>,
    pub notiz: Option<String>,
    pub seite_teil: Option<String>,
}

/// Lesesicht auf einen Eintrag.
#[derive(Debug, Clone, PartialEq)]
pub struct EintragAnsicht {
    pub index: usize,
    pub id: Option<String>,
    /// `nr` als Text (Zahl oder Text in der Datei).
    pub nr: String,
    pub art: String,
    pub zeilen: Vec<i64>,
    pub datum: Option<String>,
    pub hausnummer: Option<String>,
    pub alter: Option<String>,
    pub ursache: Option<String>,
    pub bemerkung: Option<String>,
    pub personen: Vec<Map<String, Value>>,
}

/// Eine Seite als Dokument. Wurzel ist immer ein Objekt mit `zeilen`-Liste.
#[derive(Debug, Clone, PartialEq)]
pub struct Seite {
    doc: Value,
}

fn text(m: &Map<String, Value>, k: &str) -> Option<String> {
    m.get(k).and_then(Value::as_str).map(str::to_owned)
}

fn punkt(v: &Value) -> Option<[f64; 2]> {
    let a = v.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?])
}

fn punkte(v: Option<&Value>) -> Option<Vec<[f64; 2]>> {
    v?.as_array()?.iter().map(punkt).collect()
}

fn kasten(v: Option<&Value>) -> Option<[f64; 4]> {
    let a = v?.as_array()?;
    Some([
        a.first()?.as_f64()?,
        a.get(1)?.as_f64()?,
        a.get(2)?.as_f64()?,
        a.get(3)?.as_f64()?,
    ])
}

fn flag(m: &Map<String, Value>, k: &str) -> bool {
    m.get(k).and_then(Value::as_bool).unwrap_or(false)
}

fn unsicher_ansicht(m: &Map<String, Value>) -> UnsicherAnsicht {
    UnsicherAnsicht {
        stelle: text(m, "stelle").unwrap_or_default(),
        x: m.get("x").and_then(Value::as_f64),
        lesarten: m
            .get("lesarten")
            .and_then(Value::as_array)
            .map(|l| {
                l.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default(),
        zeichen: text(m, "zeichen"),
        grund: text(m, "grund"),
        maschine: m.get("maschine").and_then(Value::as_bool) != Some(false),
        pruefer: flag(m, "pruefer"),
        falsch: flag(m, "falsch"),
        bisher: text(m, "bisher"),
        kasten: kasten(m.get("kasten")),
        umriss: punkte(m.get("umriss")),
        kurzschrift: crate::kurzschrift::ist_kurz_u(m),
    }
}

/// `unsicher` der Zeile, ausgerichtet auf die Stellen `[?…]` (siehe
/// [`ZeileAnsicht::unsicher`]).
fn unsicher_ausgerichtet(z: &Map<String, Value>) -> Vec<UnsicherAnsicht> {
    let roh = z.get("unsicher").and_then(Value::as_array);
    crate::kurzschrift::klammern(z)
        .into_iter()
        .map(|kl| {
            let mut u = match kl.eintrag.and_then(|i| roh?.get(i)?.as_object()) {
                Some(m) => unsicher_ansicht(m),
                None => UnsicherAnsicht {
                    stelle: kl.stelle.clone(),
                    x: None,
                    lesarten: Vec::new(),
                    zeichen: None,
                    grund: None,
                    maschine: true,
                    pruefer: false,
                    falsch: false,
                    bisher: None,
                    kasten: None,
                    umriss: None,
                    kurzschrift: false,
                },
            };
            u.kurzschrift = kl.kurz;
            u
        })
        .collect()
}

fn rahmen_ansicht(m: &Map<String, Value>) -> Option<RahmenAnsicht> {
    Some(RahmenAnsicht {
        nr: m.get("nr").and_then(Value::as_u64)? as usize,
        stelle: text(m, "stelle").unwrap_or_default(),
        kasten: kasten(m.get("kasten"))?,
        umriss: punkte(m.get("umriss")),
        geprueft: m.get("quelle").and_then(Value::as_str) == Some("pruefer"),
    })
}

fn objekte(m: &Map<String, Value>, k: &str) -> Vec<Map<String, Value>> {
    m.get(k)
        .and_then(Value::as_array)
        .map(|l| l.iter().filter_map(|v| v.as_object().cloned()).collect())
        .unwrap_or_default()
}

impl Seite {
    /// Liest eine Seite. Wurzel muss ein Objekt mit `zeilen`-Liste sein;
    /// JSON-Fehler werden `Fehler::Json`, falscher Aufbau `Fehler::Ungueltig`.
    ///
    /// Nicht alles lässt sich bytegleich zurückschreiben: ganze Zahlen `-0`
    /// und Ganzzahlen jenseits von i64/u64 ändern sich, `NaN`/`Infinity`
    /// scheitern schon hier. **Eine Seite, die nicht gelesen werden konnte,
    /// darf nie gespeichert werden.**
    pub fn aus_bytes(b: &[u8]) -> Ergebnis<Seite> {
        let doc: Value = serde_json::from_slice(b)?;
        match doc.as_object() {
            None => Err(Fehler::Ungueltig(
                tr!("Seite ist kein JSON-Objekt", "Page is not a JSON object").into(),
            )),
            Some(m) if !m.get("zeilen").is_some_and(Value::is_array) => Err(Fehler::Ungueltig(
                tr!(
                    "Seite hat keine Liste `zeilen`",
                    "Page has no list `zeilen`"
                )
                .into(),
            )),
            Some(_) => Ok(Seite { doc }),
        }
    }

    /// Schreibweise wie `pruefen.formatieren` (mit Schluss-`\n`).
    pub fn zu_bytes(&self) -> Vec<u8> {
        formatieren(&self.doc).into_bytes()
    }

    pub fn doc(&self) -> &Map<String, Value> {
        self.doc.as_object().expect("Wurzel ist ein Objekt")
    }

    pub fn doc_mut(&mut self) -> &mut Map<String, Value> {
        self.doc.as_object_mut().expect("Wurzel ist ein Objekt")
    }

    fn zeilen(&self) -> &[Value] {
        self.doc()["zeilen"].as_array().map_or(&[], Vec::as_slice)
    }

    pub fn zeilen_anzahl(&self) -> usize {
        self.zeilen().len()
    }

    pub fn zeile(&self, i: usize) -> Option<&Map<String, Value>> {
        self.zeilen().get(i)?.as_object()
    }

    pub fn zeile_mut(&mut self, i: usize) -> Option<&mut Map<String, Value>> {
        self.doc_mut()
            .get_mut("zeilen")?
            .as_array_mut()?
            .get_mut(i)?
            .as_object_mut()
    }

    /// Index der Zeile mit der Zeilennummer `n` (die Reihenfolge ist nicht `n - 1`).
    pub fn index_von_n(&self, n: i64) -> Option<usize> {
        (0..self.zeilen_anzahl()).find(|&i| {
            self.zeile(i)
                .and_then(|z| z.get("n"))
                .and_then(Value::as_i64)
                == Some(n)
        })
    }

    pub fn ansicht(&self, i: usize) -> Option<ZeileAnsicht> {
        let z = self.zeile(i)?;
        Some(ZeileAnsicht {
            id: text(z, "id"),
            n: z.get("n").and_then(Value::as_i64).unwrap_or(0),
            y: z.get("y").and_then(Value::as_f64),
            text: text(z, "text").unwrap_or_default(),
            unsicher: unsicher_ausgerichtet(z),
            eintraege_ohne_kurz: z.get("unsicher").and_then(Value::as_array).map_or(0, |l| {
                l.iter()
                    .filter(|u| !crate::kurzschrift::ist_kurz_wert(Some(u)))
                    .count()
            }),
            rahmen: objekte(z, "kurzschrift_rahmen")
                .iter()
                .filter_map(rahmen_ansicht)
                .collect(),
            fremdlesungen: objekte(z, "fremdlesungen")
                .iter()
                .map(|f| {
                    (
                        text(f, "quelle").unwrap_or_default(),
                        text(f, "text").unwrap_or_default(),
                    )
                })
                .collect(),
            spalten: z
                .get("spalten")
                .and_then(Value::as_array)
                .map(|l| l.iter().map(Value::as_f64).collect()),
            grundlinie: punkte(z.get("grundlinie")),
            notiz: text(z, "notiz"),
            seite_teil: text(z, "seite_teil"),
        })
    }

    pub fn eintraege(&self) -> Vec<EintragAnsicht> {
        let Some(liste) = self.doc().get("eintraege").and_then(Value::as_array) else {
            return Vec::new();
        };
        liste
            .iter()
            .enumerate()
            .filter_map(|(index, v)| Some((index, v.as_object()?)))
            .map(|(index, e)| EintragAnsicht {
                index,
                id: text(e, "id"),
                nr: match e.get("nr") {
                    Some(Value::String(s)) => s.clone(),
                    Some(Value::Number(z)) => z.to_string(),
                    _ => String::new(),
                },
                art: text(e, "art").unwrap_or_default(),
                zeilen: e
                    .get("zeilen")
                    .and_then(Value::as_array)
                    .map(|l| l.iter().filter_map(Value::as_i64).collect())
                    .unwrap_or_default(),
                datum: text(e, "datum"),
                hausnummer: text(e, "hausnummer"),
                alter: text(e, "alter"),
                ursache: text(e, "ursache"),
                bemerkung: text(e, "bemerkung"),
                personen: objekte(e, "personen"),
            })
            .collect()
    }

    /// Textfeld der Wurzel (z. B. `seite_kopf`); `None` bei fehlendem oder
    /// nicht-textlichem Feld.
    pub fn text_feld(&self, name: &str) -> Option<&str> {
        self.doc().get(name)?.as_str()
    }

    /// Wie `seitenstand(j)` in `pruefen.py:89` (und `seitenStand` in
    /// `pruefen.html:837`): `geprueft` (wahr) gewinnt; sonst zählt `status`
    /// nur als `bearbeitung`; alles andere, auch `status: "geprueft"` ohne
    /// `geprueft: true`, ist offen.
    pub fn stand_der_seite(&self) -> SeitenStand {
        let d = self.doc();
        // Python `if j.get("geprueft")`: wahr, wenn „truthy“.
        let geprueft = match d.get("geprueft") {
            Some(Value::Bool(b)) => *b,
            Some(Value::Number(z)) => z.as_f64() != Some(0.0),
            Some(Value::String(s)) => !s.is_empty(),
            Some(Value::Array(l)) => !l.is_empty(),
            Some(Value::Object(o)) => !o.is_empty(),
            Some(Value::Null) | None => false,
        };
        if geprueft {
            SeitenStand::Geprueft
        } else if d.get("status").and_then(Value::as_str) == Some("bearbeitung") {
            SeitenStand::Bearbeitung
        } else {
            SeitenStand::Offen
        }
    }

    /// Wie `standSetzen` (`pruefen.html:840-843`): `status = st`,
    /// `geprueft = (st == geprueft)`.
    pub fn stand_setzen(&mut self, st: SeitenStand) {
        let d = self.doc_mut();
        d.insert("status".into(), Value::String(st.status().into()));
        d.insert("geprueft".into(), Value::Bool(st == SeitenStand::Geprueft));
    }

    /// Wie `geaendert` (`pruefen.html:845-849`): Eine noch nicht begonnene Seite
    /// wird „in Bearbeitung“; `bearbeitet` wird immer auf `heute` (JJJJ-MM-TT)
    /// gesetzt. Wahr, wenn der Stand wechselte.
    pub fn als_bearbeitet(&mut self, heute: &str) -> bool {
        let wechsel = self.stand_der_seite() == SeitenStand::Offen;
        if wechsel {
            self.stand_setzen(SeitenStand::Bearbeitung);
        }
        self.doc_mut()
            .insert("bearbeitet".into(), Value::String(heute.into()));
        wechsel
    }
}
