//! Zeilen einfügen, löschen, teilen, zusammenführen, verschieben und ihre Lage im Foto
//! (Task 25a, Ruling R48): **Eine Zeile geht nicht immer von ganz links nach ganz
//! rechts.**
//!
//! * Zeilenkasten im Foto: `[x0, y − h/2, x1, y + h/2]` mit `h = 0,8 × zeilenhoehe`
//!   ([`zeilenkasten`]); ohne `x0`/`x1` die Hälfte bei `seite_teil`, sonst `[0,03; 0,97]`.
//! * Zeilen anfassen (Taste l, Task 25o: Teil der Anzeige „Felder und Zeilen im Foto“): alle Kästen blass, der gewählte mit Anfassern
//!   ([`crate::rahmen`]); Ziehen setzt die Lage (oben/unten nur `y`, links/rechts
//!   `x0`/`x1`), Alt+Ziehen auf freier Fläche legt eine Zeile an, Cmd/Strg+Klick teilt.
//!   Das Canvas steht in [`crate::foto`]; hier die Rechnung und die Nachrichten.
//! * Befehle (`ZeileDarueber` … `ZeileLoeschen`): Menü Bearbeiten › „Zeile“, Tasten
//!   Alt+↑/↓, Entf, im Feld Cmd/Strg+⇧+Enter.
//!
//! Jede Änderung geht über den zentralen Weg ([`OffeneSeite::aendern_als`]: ein
//! Rückgängig-Schritt, Notablage, Speichern). Ein offenes Feld wird vorher übernommen
//! (lehnt es ab, geschieht nichts); ist die Seite gesperrt (eine andere lädt, Notfassung
//! offen, Notablage wird gelesen), geschieht nichts, und die Meldung der Sperre steht.

use iced::widget::{column, operation};
use iced::{Element, Task};
use lesepult_kern::auszeichnung::lage_in_zeile;
use lesepult_kern::ids;
use lesepult_kern::seite::Seite;
use lesepult_kern::zeilen_bearbeiten::{
    self, Lage, lage, lage_setzen, zeile_einfuegen, zeile_loeschen, zeile_teilen,
    zeile_verschieben, zeilen_zusammenfuehren, zeilenhoehe,
};
use serde_json::{Map, Value};

use crate::app::{App, Dialog, Message};
use crate::editor::{EDITOR, Editor, zeilen_nummer};
use crate::kopplung::Quelle;
use crate::pruefen::OffeneSeite;
use gestalt::{stil, t};

/// Höhe des Kastens als Anteil der Zeilenhöhe.
pub const KASTEN_HOEHE: f64 = 0.8;
/// Rand des Kastens einer Zeile ohne `x0`/`x1` und ohne `seite_teil`.
pub const KASTEN_RAND: f64 = 0.03;
/// Kleinster neuer Kasten (Alt+Ziehen), Breite und Höhe.
pub const NEU_MIN: [f64; 2] = [0.01, 0.003];

/// Meldung, wenn sich die Zeile zwischen Frage und „Löschen“ geändert hat.
pub const LOESCHEN_GEAENDERT: sprache::Wort = sprache::Wort::neu(
    "Die Zeile hat sich seit der Frage geändert – nicht gelöscht.",
    "The line has changed since the question – not deleted.",
);

/// Meldung, wenn „Zeile teilen“ ohne Feld keine Stelle hat.
/// Die Taste kommt aus [`crate::hilfe::KUERZEL`].
pub static TEILEN_WIE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    trf!(
        "Wo teilen? Im Feld an der Schreibmarke ({}) oder im Foto mit Cmd/Strg+Klick in den Kasten (Lage der Zeilen: Taste {}).",
        "Split where? In the field at the cursor ({}) or in the photo with Cmd/Ctrl+click into the box (position of the lines: key {}).",
        crate::hilfe::taste(crate::hilfe::ZEILE_TEILEN.t()),
        crate::hilfe::taste(crate::hilfe::LAGE.t())
    )
});

/// Unterzeile der Rückfrage „Zeile löschen“ (Taste aus [`crate::hilfe::KUERZEL`]).
pub static LOESCHEN_TIPP: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    trf!(
        "Die Zeile und ihr Text werden entfernt. Rückgängig ({}) holt sie zurück.",
        "The line and its text are removed. Undo ({}) brings them back.",
        crate::hilfe::taste(crate::hilfe::RUECKGAENGIG.t())
    )
});

/// Waagerechter Bereich des Kastens einer Zeile: `x0`/`x1`, sonst die Hälfte bei
/// `seite_teil` (bis bzw. ab `bund`, Standard 0,5), sonst `[0,03; 0,97]`.
pub fn kasten_x(s: &Seite, z: &Map<String, Value>) -> (f64, f64) {
    let (h0, h1) = match z.get("seite_teil").and_then(Value::as_str) {
        None => (KASTEN_RAND, 1.0 - KASTEN_RAND),
        Some(teil) => crate::foto::zeilen_bereich(s, Some(teil)),
    };
    (
        z.get("x0").and_then(Value::as_f64).unwrap_or(h0),
        z.get("x1").and_then(Value::as_f64).unwrap_or(h1),
    )
}

/// Kasten der Zeile `i` bei der Zeilenhöhe `h`; ohne `y` und ohne Grundlinie `None`.
pub fn zeilenkasten_von(s: &Seite, i: usize, h: f64) -> Option<[f64; 4]> {
    let z = s.zeile(i)?;
    let hat_lage = z.get("y").and_then(Value::as_f64).is_some()
        || z.get("grundlinie")
            .and_then(Value::as_array)
            .is_some_and(|g| g.len() >= 2);
    if !hat_lage {
        return None;
    }
    let y = lage(s, i).y;
    let (x0, x1) = kasten_x(s, z);
    let halb = KASTEN_HOEHE * h / 2.0;
    Some([x0, y - halb, x1, y + halb])
}

/// Kasten der Zeile `i` ([`zeilenkasten_von`] mit der Zeilenhöhe der Seite).
pub fn zeilenkasten(s: &Seite, i: usize) -> Option<[f64; 4]> {
    zeilenkasten_von(s, i, zeilenhoehe(s))
}

/// Alle Kästen der Seite (Index, Kasten).
pub fn zeilenkaesten(s: &Seite) -> Vec<(usize, [f64; 4])> {
    let h = zeilenhoehe(s);
    (0..s.zeilen_anzahl())
        .filter_map(|i| Some((i, zeilenkasten_von(s, i, h)?)))
        .collect()
}

/// Der Kasten, in dem `p` liegt (bei mehreren der mit der nächsten Mitte).
pub fn kasten_bei(s: &Seite, p: [f64; 2]) -> Option<usize> {
    zeilenkaesten(s)
        .into_iter()
        .filter(|(_, k)| p[0] >= k[0] && p[0] <= k[2] && p[1] >= k[1] && p[1] <= k[3])
        .min_by(|(_, a), (_, b)| {
            let d = |k: &[f64; 4]| ((k[1] + k[3]) / 2.0 - p[1]).abs();
            d(a).total_cmp(&d(b))
        })
        .map(|(i, _)| i)
}

/// Neue Lage aus dem gezogenen Kasten: `y` wandert um die Verschiebung der Kante, die
/// sich mehr bewegt hat (oben oder unten; die Höhe des Kastens folgt der Zeilenhöhe, nicht
/// dem Ziehen); `x0`/`x1` nur, wenn sich die linke bzw. rechte Kante bewegt hat – sonst
/// bleibt die bisherige Angabe (auch keine), so ändern die Anfasser oben und unten nur `y`.
pub fn lage_aus_kasten(bisher: Lage, alt: [f64; 4], neu: [f64; 4]) -> Lage {
    let (d0, d1) = (neu[1] - alt[1], neu[3] - alt[3]);
    let dy = if d0.abs() >= d1.abs() { d0 } else { d1 };
    let kante = |a: f64, n: f64, b: Option<f64>| if (n - a).abs() < 1e-9 { b } else { Some(n) };
    Lage {
        y: bisher.y + dy,
        x0: kante(alt[0], neu[0], bisher.x0),
        x1: kante(alt[2], neu[2], bisher.x1),
    }
}

/// Textstelle (Byte) zum Teilen bei `x`: die Wortgrenze (vor einem Leerzeichen oder
/// Tabulator), deren x-Lage am nächsten liegt – mit `spalten` über
/// [`lage_in_zeile`], sonst anteilig im Kasten. Ohne Wortgrenze die anteilige Stelle.
pub fn teil_stelle(z: &Map<String, Value>, kasten: [f64; 4], x: f64) -> usize {
    let text = z.get("text").and_then(Value::as_str).unwrap_or("");
    let zeichen = text.chars().count().max(1) as f64;
    let breite = (kasten[2] - kasten[0]).max(1e-6);
    let mit_spalten = z.get("spalten").is_some_and(Value::is_array);
    let lage_von = |b: usize| -> f64 {
        let anteilig = kasten[0] + text[..b].chars().count() as f64 / zeichen * breite;
        if mit_spalten {
            lage_in_zeile(z, b).unwrap_or(anteilig)
        } else {
            anteilig
        }
    };
    let beste = text
        .char_indices()
        .filter(|(_, c)| *c == ' ' || *c == '\t')
        .map(|(b, _)| b)
        .min_by(|&a, &b| (lage_von(a) - x).abs().total_cmp(&(lage_von(b) - x).abs()));
    beste.unwrap_or_else(|| {
        let n = (((x - kasten[0]) / breite).clamp(0.0, 1.0) * zeichen).round() as usize;
        text.char_indices().nth(n).map_or(text.len(), |(b, _)| b)
    })
}

/// Hinter welcher Zeile ein neuer Kasten mit der Mitte `y` steht: hinter der, deren `y`
/// am nächsten darüber liegt (bei gleichem `y` die letzte); keine darüber: vorn.
pub fn einfuege_nach(s: &Seite, y: f64) -> Option<usize> {
    (0..s.zeilen_anzahl())
        .filter_map(|i| Some((i, s.zeile(i)?.get("y")?.as_f64()?)))
        .filter(|&(_, zy)| zy < y)
        .max_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
        .map(|(i, _)| i)
}

/// Lage einer neuen Zeile über bzw. unter Zeile `i` (derselbe Block): `x0`/`x1` von
/// `i`; `y` in der Mitte zur Nachbarzeile, wenn sie in dieser Richtung liegt, sonst eine
/// Zeilenhöhe weiter.
pub fn lage_neben(s: &Seite, i: usize, darunter: bool) -> Lage {
    let l = lage(s, i);
    let h = zeilenhoehe(s);
    let nachbar = if darunter {
        i.checked_add(1)
    } else {
        i.checked_sub(1)
    }
    .and_then(|j| s.zeile(j)?.get("y")?.as_f64());
    let y = match nachbar {
        Some(ny) if darunter && ny > l.y => (l.y + ny) / 2.0,
        Some(ny) if !darunter && ny < l.y => (l.y + ny) / 2.0,
        _ if darunter => l.y + h,
        _ => l.y - h,
    };
    Lage {
        y,
        x0: l.x0,
        x1: l.x1,
    }
}

/// id und Nummer `n` jeder Zeile (Zeilen ohne id oder ohne ganze Nummer fehlen).
pub(crate) fn zeilen_nummern(s: &Seite) -> Vec<(String, i64)> {
    (0..s.zeilen_anzahl())
        .filter_map(|i| {
            let z = s.zeile(i)?;
            let id = z.get("id")?.as_str()?.to_owned();
            let n = z.get("n")?.as_f64().filter(|n| n.fract() == 0.0)? as i64;
            Some((id, n))
        })
        .collect()
}

/// [`id_geben`] für eine neue Zeile in derselben Änderung; gibt `i` zurück.
pub(crate) fn mit_id(s: &mut Seite, i: usize) -> usize {
    id_geben(s, i);
    i
}

/// Gibt der Zeile `i` eine id, wenn sie keine hat (damit ein Feld ihr folgen kann).
fn id_geben(s: &mut Seite, i: usize) {
    if s.zeile(i).is_some_and(|z| z.contains_key("id")) {
        return;
    }
    let id = loop {
        let k = ids::neue_id("z-");
        if ids::zeile_nach_id(s, &k).is_none() {
            break k;
        }
    };
    if let Some(z) = s.zeile_mut(i) {
        z.shift_insert(0, "id".into(), Value::String(id));
    }
}

/// Kurzer Text einer Zeile für Meldungen (höchstens 60 Zeichen).
fn kurz(z: &Value) -> String {
    let t = z.get("text").and_then(Value::as_str).unwrap_or("");
    let mut k: String = t.replace('\t', " ").chars().take(60).collect();
    if t.chars().count() > 60 {
        k.push('…');
    }
    k
}

/// Frage vor dem Löschen einer Zeile mit Text.
pub fn loesch_dialog(frage: &str) -> Element<'_, Message> {
    let knopf = |text: &'static str, m: Message, haupt: bool| {
        iced::widget::button(t(text))
            .padding([7, 14])
            .style(if haupt {
                stil::knopf_primaer
            } else {
                stil::knopf
            })
            .on_press(m)
    };
    // Sichtbar bleiben Frage und Knöpfe; die Erklärung steht im ⓘ-Tooltip.
    gestalt::dialog(
        frage,
        Some(LOESCHEN_TIPP.as_str()),
        column![].into(),
        vec![
            knopf(tr!("Abbrechen", "Cancel"), Message::MenueSchliessen, false).into(),
            knopf(
                tr!("Löschen", "Delete"),
                Message::ZeileLoeschenBestaetigt,
                true,
            )
            .into(),
        ],
        440.0,
        Message::MenueSchliessen,
    )
}

impl App {
    /// Nachrichten dieses Moduls (siehe Moduldoku).
    pub(crate) fn zeilen_nachricht(&mut self, m: Message) -> Task<Message> {
        // Task 27: Nummern vorher, für `nach_neunummerierung` der Zusätze.
        let vorher = self
            .navigierbar()
            .map(|o| (o.rel.clone(), zeilen_nummern(&o.seite)));
        let task = self.zeilen_nachricht_ohne_hook(m);
        if let Some((rel, vorher)) = vorher {
            self.neunummerierung_melden(&rel, &vorher);
        }
        task
    }

    /// Task 27: Haben sich die Nummern der Zeilen der offenen Seite `rel` gegenüber
    /// `vorher` ([`zeilen_nummern`]) geändert (eingefügt, gelöscht, verschoben, geteilt …),
    /// bekommen die Zusätze die Zuordnung alt → neu (`Zusatz::nach_neunummerierung`, im
    /// selben Rückgängig-Schritt). Die Verweise in `eintraege[].zeilen` und
    /// `summen[].zeile` hat der Kern dabei schon mitgezogen. Weggefallene Zeilen fehlen in
    /// der Zuordnung.
    pub(crate) fn neunummerierung_melden(&mut self, rel: &str, vorher: &[(String, i64)]) {
        let Some(t) = self.projekt_mut() else {
            return;
        };
        let workspace = t.workspace;
        let crate::projekt::ProjektTab {
            projekt,
            zusaetze,
            offen,
            ..
        } = t;
        let Some(o) = offen.as_mut().filter(|o| o.rel == rel) else {
            return;
        };
        let nachher: std::collections::HashMap<String, i64> =
            zeilen_nummern(&o.seite).into_iter().collect();
        let zuordnung: std::collections::BTreeMap<i64, i64> = vorher
            .iter()
            .filter_map(|(id, alt)| Some((*alt, *nachher.get(id)?)))
            .collect();
        let geaendert = vorher.len() != nachher.len() || zuordnung.iter().any(|(a, b)| a != b);
        if !geaendert {
            return;
        }
        for z in zusaetze.iter_mut() {
            let mut k =
                crate::zusaetze::kontext::KontextMut::neu(projekt, Some(&mut *o), workspace);
            z.nach_neunummerierung(&mut k, &zuordnung);
        }
    }

    fn zeilen_nachricht_ohne_hook(&mut self, m: Message) -> Task<Message> {
        // R102: nie Lagen aus einem ungeprüften Foto
        if matches!(
            m,
            Message::LageGeaendert { .. } | Message::LageNeu(_) | Message::LageTeilen { .. }
        ) && !self.lage_frei()
        {
            return Task::none();
        }
        match m {
            Message::LageUmschalten => {
                self.felder_anzeige(true);
                Task::none()
            }
            Message::ZeileTeilen if self.editor().is_some() => self.im_feld_teilen(),
            Message::ZeileLoeschenBestaetigt => self.loeschen_bestaetigt(),
            m => self.zeilen_befehl(m),
        }
    }

    /// Bereit für eine Änderung der Zeilen (auch der Felder, Task 25d): offene Seite in
    /// Prüfen/Abschreiben, Feld übernommen, nicht gesperrt (sonst steht die Meldung). Der
    /// laufende Rückgängig-Schritt wird abgeschlossen.
    pub(crate) fn zeilen_bereit(&mut self) -> bool {
        let bereit =
            self.navigierbar().is_some() && self.editor_uebernehmen() && !self.laedt_sperrt();
        if bereit && let Some(o) = self.navigierbar() {
            o.schritt_abschliessen();
        }
        bereit
    }

    /// Nach der Änderung: Zeile `i` wählen, sichtbar halten, im Foto zeigen.
    pub(crate) fn zeile_zeigen(&mut self, i: Option<usize>) -> Task<Message> {
        let Some(o) = self.navigierbar() else {
            return Task::none();
        };
        o.zeile_waehlen(i);
        let liste = o.sichtbar_halten();
        Task::batch([liste, self.ansicht_geaendert(Quelle::Auswahl)])
    }

    fn zeilen_befehl(&mut self, m: Message) -> Task<Message> {
        if !self.zeilen_bereit() {
            return Task::none();
        }
        let Some(o) = self.navigierbar() else {
            return Task::none();
        };
        let auswahl = o.auswahl.filter(|&i| i < o.seite.zeilen_anzahl());
        let ziel: Option<usize> = match m {
            Message::ZeileDarueber | Message::ZeileDarunter => {
                let unten = matches!(m, Message::ZeileDarunter);
                let (nach, l) = match auswahl {
                    Some(i) => (
                        if unten { Some(i) } else { i.checked_sub(1) },
                        Some(lage_neben(&o.seite, i, unten)),
                    ),
                    None if unten => (o.seite.zeilen_anzahl().checked_sub(1), None),
                    None => (None, None),
                };
                Some(o.aendern_als(tr!("Zeile eingefügt", "Line inserted"), |s| {
                    let j = zeile_einfuegen(s, nach, l);
                    mit_id(s, j)
                }))
            }
            Message::ZeileNachOben | Message::ZeileNachUnten => {
                let Some(i) = auswahl else {
                    return Task::none();
                };
                let hoch = matches!(m, Message::ZeileNachOben);
                if (hoch && i == 0) || (!hoch && i + 1 >= o.seite.zeilen_anzahl()) {
                    return Task::none();
                }
                o.aendern_als(tr!("Zeile verschoben", "Line moved"), |s| {
                    zeile_verschieben(s, i, hoch)
                })
            }
            Message::ZeilenZusammenfuehren => {
                let Some(i) = auswahl else {
                    return Task::none();
                };
                let mut probe = o.seite.clone();
                if let Err(f) = zeilen_zusammenfuehren(&mut probe, i) {
                    self.melden(f.to_string(), false, None);
                    return Task::none();
                }
                o.aendern_als(tr!("Zeilen zusammengeführt", "Lines merged"), |s| {
                    *s = probe
                });
                Some(i)
            }
            Message::ZeileTeilen => {
                let Some(i) = auswahl else {
                    return Task::none();
                };
                let text = o
                    .seite
                    .zeile(i)
                    .map(|z| {
                        z.get("text")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned()
                    })
                    .unwrap_or_default();
                let Some(pos) = text.find('\t') else {
                    self.melden(TEILEN_WIE.as_str(), false, None);
                    return Task::none();
                };
                Some(o.aendern_als(tr!("Zeile geteilt", "Line split"), |s| {
                    let j = zeile_teilen(s, i, pos, None);
                    mit_id(s, j)
                }))
            }
            Message::ZeileLoeschen => {
                let Some(i) = auswahl else {
                    return Task::none();
                };
                let Some(z) = o.seite.zeile(i) else {
                    return Task::none();
                };
                let leer = z
                    .get("text")
                    .and_then(Value::as_str)
                    .is_none_or(|t| t.trim().is_empty());
                if !leer {
                    let frage = trf!(
                        "Zeile {} mit Text löschen?",
                        "Delete line {} with its text?",
                        zeilen_nummer(&o.seite, i)
                    );
                    let id = z.get("id").and_then(Value::as_str).map(str::to_owned);
                    let text = z
                        .get("text")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let rel = o.rel.clone();
                    let tab = self.projekt().map_or(0, |t| t.id);
                    self.dialog = Some(Dialog::ZeileLoeschen {
                        tab,
                        rel,
                        zeile: i,
                        frage,
                        id,
                        text,
                    });
                    return Task::none();
                }
                return self.loeschen(i);
            }
            Message::LageGeaendert { zeile, kasten } => {
                let Some(alt) = zeilenkasten(&o.seite, zeile) else {
                    return Task::none();
                };
                let neu = lage_aus_kasten(lage(&o.seite, zeile), alt, kasten);
                let mut probe = o.seite.clone();
                lage_setzen(&mut probe, zeile, neu);
                if probe != o.seite {
                    let n = zeilen_nummer(&o.seite, zeile);
                    o.aendern_als(&trf!("Lage der Zeile {n}", "Position of line {n}"), |s| {
                        *s = probe
                    });
                }
                return Task::none();
            }
            Message::LageNeu(k) => {
                if k[2] - k[0] < NEU_MIN[0] || k[3] - k[1] < NEU_MIN[1] {
                    return Task::none();
                }
                let y = (k[1] + k[3]) / 2.0;
                let nach = einfuege_nach(&o.seite, y);
                let l = Lage {
                    y,
                    x0: Some(k[0]),
                    x1: Some(k[2]),
                };
                Some(o.aendern_als(tr!("Zeile eingefügt", "Line inserted"), |s| {
                    let j = zeile_einfuegen(s, nach, Some(l));
                    mit_id(s, j)
                }))
            }
            Message::LageTeilen { zeile, x } => {
                let (Some(kasten), Some(z)) = (zeilenkasten(&o.seite, zeile), o.seite.zeile(zeile))
                else {
                    return Task::none();
                };
                let pos = teil_stelle(z, kasten, x);
                Some(o.aendern_als(tr!("Zeile geteilt", "Line split"), |s| {
                    let j = zeile_teilen(s, zeile, pos, Some(x));
                    mit_id(s, j)
                }))
            }
            _ => None,
        };
        match ziel {
            Some(i) => self.zeile_zeigen(Some(i)),
            None => Task::none(),
        }
    }

    /// Zeile `i` löschen (schon geprüft: bereit, gefragt), Meldung mit ihrem Text.
    fn loeschen(&mut self, i: usize) -> Task<Message> {
        let Some(o) = self.navigierbar() else {
            return Task::none();
        };
        let n = zeilen_nummer(&o.seite, i);
        let weg = o.aendern_als(tr!("Zeile gelöscht", "Line deleted"), |s| {
            zeile_loeschen(s, i)
        });
        let rest = o.seite.zeilen_anzahl();
        let text = kurz(&weg);
        let meldung = if text.trim().is_empty() {
            trf!("Zeile {n} gelöscht", "Line {n} deleted")
        } else {
            trf!("Zeile {n} gelöscht: „{text}“", "Line {n} deleted: “{text}”")
        };
        self.melden(meldung, false, None);
        let neu = (rest > 0).then(|| i.min(rest - 1));
        self.zeile_zeigen(neu)
    }

    /// „Löschen“ in der Frage: nur dieselbe Zeile (über id bzw. Stelle) im selben Tab, auf
    /// derselben Seite und mit demselben Text wie bei der Frage; sonst nichts und eine
    /// Meldung.
    fn loeschen_bestaetigt(&mut self) -> Task<Message> {
        let Some(Dialog::ZeileLoeschen {
            tab,
            rel,
            zeile,
            id,
            text,
            ..
        }) = self.dialog.clone()
        else {
            return Task::none();
        };
        self.dialog = None;
        if self.projekt().map(|t| t.id) != Some(tab) || !self.zeilen_bereit() {
            return Task::none();
        }
        let Some(o) = self.navigierbar() else {
            return Task::none();
        };
        let i = match &id {
            Some(id) => ids::zeile_nach_id(&o.seite, id),
            None => (zeile < o.seite.zeilen_anzahl()).then_some(zeile),
        };
        let gleich = |i: usize| {
            o.rel == rel
                && o.seite
                    .zeile(i)
                    .and_then(|z| z.get("text"))
                    .and_then(Value::as_str)
                    == Some(text.as_str())
        };
        match i.filter(|&i| gleich(i)) {
            Some(i) => self.loeschen(i),
            None => {
                self.melden(LOESCHEN_GEAENDERT.t(), false, None);
                Task::none()
            }
        }
    }

    /// Cmd/Strg+⇧+Enter im Feld: übernehmen, an der Schreibmarke teilen, das Feld steht
    /// danach am Anfang der neuen Zeile (die dafür eine id bekommt, im selben Schritt).
    fn im_feld_teilen(&mut self) -> Task<Message> {
        let Some(o) = self.navigierbar() else {
            return Task::none();
        };
        let Some(e) = o.editor.as_ref() else {
            return Task::none();
        };
        let pos = e.schreibmarke_im_text();
        let zi = match &e.id {
            Some(id) => ids::zeile_nach_id(&o.seite, id),
            None => Some(e.zeile),
        };
        if !self.zeilen_bereit() {
            return Task::none();
        }
        let (Some(zi), Some(o)) = (zi, self.navigierbar()) else {
            return Task::none();
        };
        if zi >= o.seite.zeilen_anzahl() {
            return Task::none();
        }
        let j = o.aendern_als(tr!("Zeile geteilt", "Line split"), |s| {
            let j = zeile_teilen(s, zi, pos, None);
            id_geben(s, j);
            j
        });
        let Some(z) = o.seite.zeile(j) else {
            return Task::none();
        };
        if crate::editor::mit_kurzschrift(z) {
            // R94: die neue Zeile hat Kurzschrift; das Feld der Liste zeigte ihren Text.
            o.zeile_waehlen(Some(j));
            return self.ansicht_geaendert(Quelle::Auswahl);
        }
        let mut e = Editor::oeffnen(j, z);
        if !e.quelltext {
            e.waehlen(0, 0);
        }
        o.zeile_waehlen(Some(j));
        o.editor = Some(e);
        let liste = o.sichtbar_halten();
        Task::batch([
            operation::focus(EDITOR),
            liste,
            self.ansicht_geaendert(Quelle::Auswahl),
        ])
    }
}

impl OffeneSeite {
    /// Zeilenhöhe der offenen Seite (Kern [`zeilen_bearbeiten::zeilenhoehe`]).
    pub fn zeilenhoehe(&self) -> f64 {
        zeilen_bearbeiten::zeilenhoehe(&self.seite)
    }
}
