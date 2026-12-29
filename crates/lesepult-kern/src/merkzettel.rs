//! Merkzettel: was beim Abschreiben auffällt, zu einem Wort, einer Zeile, einer Seite oder dem
//! ganzen Projekt. Nie Teil der Abschrift.
//!
//! Jeder Zettel ist eine Datei `<daten>/_merkzettel/eintraege/<id>.json`
//! ([`crate::einzeldateien`]). Dazu kommen die Notizen der Zeilen (`notiz`) und die Fragen einer
//! Seite (`fragen`) als Zettel mit fester id ([`aus_seite`]); eine Datei mit derselben id verdeckt
//! sie, die Seite selbst bleibt unverändert.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha1::{Digest, Sha1};

use crate::datei::Lesefehler;
use crate::einzeldateien;
use crate::ids::{neue_id, zeile_nach_id};
use crate::seite::Seite;
use crate::speichern::SpeicherFehler;

/// `von` eines Zettels der KI.
pub const KI: &str = "KI";

fn falsch(b: &bool) -> bool {
    !*b
}

/// Wozu ein Zettel gehört. Ohne `seite` gilt er für das ganze Projekt.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ort {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seite: Option<String>,
    /// id der Zeile; sie bleibt beim Neunummerieren.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zeile: Option<String>,
    /// Nummer der Zeile beim Schreiben, für Zeilen ohne id und für die Anzeige.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub n: Option<i64>,
    /// Das Wort, wie es dasteht (ohne Auszeichnung).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wort: Option<String>,
    /// Stelle des Worts in der Zeile (Zeichen), falls es dort mehrmals steht.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ab: Option<usize>,
}

impl Ort {
    pub fn seite(rel: &str) -> Ort {
        Ort {
            seite: Some(rel.to_owned()),
            ..Ort::default()
        }
    }

    /// Die Zeile `i` der Seite `rel`.
    pub fn zeile(rel: &str, s: &Seite, i: usize) -> Ort {
        let z = s.zeile(i);
        let text = |k: &str| z.and_then(|z| z.get(k)?.as_str()).map(str::to_owned);
        Ort {
            zeile: text("id").filter(|id| !id.is_empty()),
            n: z.and_then(|z| z.get("n")?.as_i64()).or(Some(i as i64 + 1)),
            ..Ort::seite(rel)
        }
    }

    pub fn hat_zeile(&self) -> bool {
        self.zeile.is_some() || self.n.is_some()
    }

    /// Index der Zeile auf ihrer Seite `s`; `None`, wenn es sie nicht mehr gibt.
    pub fn index(&self, s: &Seite) -> Option<usize> {
        let nach_n = || s.index_von_n(self.n?);
        let Some(id) = &self.zeile else {
            return nach_n();
        };
        // In einer noch nie von Lesepult gespeicherten Datei haben die Zeilen keine id.
        let ohne_id = |i: &usize| s.zeile(*i).is_some_and(|z| !z.contains_key("id"));
        zeile_nach_id(s, id).or_else(|| nach_n().filter(ohne_id))
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Zettel {
    /// `"m-"` und Hex-Zeichen, gleich dem Dateinamen.
    pub id: String,
    pub text: String,
    pub ort: Ort,
    /// [`KI`] oder leer (ein Mensch).
    pub von: String,
    /// Text des Menschen, bevor die KI ihn ergänzt hat; bis der Mensch entscheidet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vorher: Option<String>,
    #[serde(skip_serializing_if = "falsch")]
    pub erledigt: bool,
    /// Löschmarkierung; die Datei bleibt.
    #[serde(skip_serializing_if = "falsch")]
    pub geloescht: bool,
    pub angelegt: String,
    pub geaendert: String,
    /// Unbekannte Felder bleiben erhalten.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Zettel {
    pub fn neu(text: &str, ort: Ort, von: &str, heute: &str) -> Zettel {
        Zettel {
            id: neue_id("m-"),
            text: text.trim().to_owned(),
            ort,
            von: von.to_owned(),
            angelegt: heute.to_owned(),
            geaendert: heute.to_owned(),
            ..Zettel::default()
        }
    }

    pub fn von_ki(&self) -> bool {
        self.von == KI
    }

    pub fn offen(&self) -> bool {
        !self.erledigt && !self.geloescht
    }

    /// Der Mensch schreibt den Text neu; damit ist es sein Zettel.
    pub fn schreiben(&mut self, text: &str) {
        self.text = text.trim().to_owned();
        self.von.clear();
        self.vorher = None;
    }

    /// Die KI ändert den Text. Was ein Mensch geschrieben hat, muss im neuen Text stehen und
    /// bleibt in `vorher`.
    pub fn ki_schreibt(&mut self, text: &str) -> Result<(), String> {
        let text = text.trim();
        let mensch = match (&self.vorher, self.von_ki()) {
            (Some(v), _) => Some(v.clone()),
            (None, false) => Some(self.text.clone()),
            (None, true) => None,
        };
        if let Some(m) = &mensch
            && !text.contains(m.trim())
        {
            return Err(format!(
                "Diesen Zettel hat ein Mensch geschrieben. Sein Text muss unverändert im neuen stehen: „{m}“"
            ));
        }
        if text == self.text {
            return Ok(());
        }
        self.vorher = mensch;
        self.text = text.to_owned();
        Ok(())
    }

    /// „Behalten“ (`true`) oder „Alten Text zurück“.
    pub fn entscheiden(&mut self, behalten: bool) {
        if let Some(alt) = self.vorher.take()
            && !behalten
        {
            self.text = alt;
        }
    }
}

pub fn wurzel(daten: &Path) -> PathBuf {
    daten.join("_merkzettel")
}

pub type Geladen = einzeldateien::Geladen<Zettel>;

/// Alle Zetteldateien, auch gelöschte. Blockiert.
pub fn laden(daten: &Path, frist: Duration) -> Result<Geladen, Lesefehler> {
    einzeldateien::laden_mit(
        &wurzel(daten),
        frist,
        |p| std::fs::read(p),
        |w| {
            let z = Zettel::deserialize(w).map_err(|e| e.to_string())?;
            Ok((z.id.clone(), z))
        },
    )
}

/// Die Dateien, für den Blick auf Änderungen.
pub fn dateien(daten: &Path) -> std::io::Result<Vec<PathBuf>> {
    let ordner = einzeldateien::eintragsordner(&wurzel(daten));
    let l = match std::fs::read_dir(ordner) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        l => l?,
    };
    let mut aus = Vec::new();
    for e in l {
        let p = e?.path();
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        if name.ends_with(".json") && !name.starts_with(['~', '.']) {
            aus.push(p);
        }
    }
    Ok(aus)
}

/// Speichert einen Zettel; `erwartet` ist sein `stand` beim Laden, `None` für eine neue Datei.
pub fn speichern(
    daten: &Path,
    z: &Zettel,
    erwartet: Option<&str>,
    zeit: &str,
) -> Result<String, SpeicherFehler> {
    let wert = serde_json::to_value(z).map_err(|e| SpeicherFehler::Io(e.to_string()))?;
    einzeldateien::speichern_mit(
        &wurzel(daten),
        &z.id,
        &wert,
        erwartet,
        zeit,
        &mut |von, nach| std::fs::rename(von, nach),
        &mut |d| std::thread::sleep(d),
    )
}

/// Notizen der Zeilen und Fragen der Seite als Zettel. Die id hängt an Seite und Text (gleiche
/// Texte werden gezählt), damit sie bei jedem Aufruf dieselbe ist.
pub fn aus_seite(rel: &str, s: &Seite) -> Vec<Zettel> {
    let mut gezaehlt: HashMap<(&str, String), usize> = HashMap::new();
    let mut neu = |art: &'static str, text: &str, ort: Ort| {
        let nr = gezaehlt.entry((art, text.to_owned())).or_default();
        *nr += 1;
        let h = Sha1::digest(format!("{art}\0{rel}\0{text}\0{nr}").as_bytes());
        let hex: String = h.iter().take(6).map(|b| format!("{b:02x}")).collect();
        Zettel {
            id: format!("m-s{hex}"),
            text: text.trim().to_owned(),
            ort,
            von: if art == "frage" { KI } else { "" }.to_owned(),
            ..Zettel::default()
        }
    };
    let mut aus = Vec::new();
    let fragen = s.doc().get("fragen").and_then(Value::as_array);
    for f in fragen.into_iter().flatten().filter_map(Value::as_str) {
        if !f.trim().is_empty() {
            aus.push(neu("frage", f, Ort::seite(rel)));
        }
    }
    for i in 0..s.zeilen_anzahl() {
        let notiz = s.zeile(i).and_then(|z| z.get("notiz")?.as_str());
        if let Some(n) = notiz.filter(|n| !n.trim().is_empty()) {
            aus.push(neu("notiz", n, Ort::zeile(rel, s, i)));
        }
    }
    aus
}

/// Alle Zettel, die gelten: die aus Dateien und die aus Seiten, soweit keine Datei sie
/// verdeckt. Gelöschte fehlen. Neueste zuerst, die aus Seiten dahinter.
pub fn zusammen<'a>(
    dateien: &'a BTreeMap<String, Zettel>,
    aus_seiten: impl IntoIterator<Item = &'a Zettel>,
) -> Vec<&'a Zettel> {
    let mut aus: Vec<&Zettel> = dateien.values().filter(|z| !z.geloescht).collect();
    aus.sort_by(|a, b| b.angelegt.cmp(&a.angelegt));
    aus.extend(
        aus_seiten
            .into_iter()
            .filter(|z| !dateien.contains_key(&z.id)),
    );
    aus
}

/// Wo `wort` im `text` steht (Zeichen), am nächsten bei `ab`. Nur ganze Wörter.
pub fn wortstelle(text: &str, wort: &str, ab: usize) -> Option<std::ops::Range<usize>> {
    let (t, w): (Vec<char>, Vec<char>) = (text.chars().collect(), wort.chars().collect());
    if w.is_empty() || w.len() > t.len() {
        return None;
    }
    let frei = |i: Option<usize>| {
        i.and_then(|i| t.get(i))
            .is_none_or(|c| !c.is_alphanumeric())
    };
    (0..=t.len() - w.len())
        .filter(|&i| t[i..i + w.len()] == w[..])
        .filter(|&i| frei(i.checked_sub(1)) && frei(Some(i + w.len())))
        .min_by_key(|i| i.abs_diff(ab))
        .map(|i| i..i + w.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const FRIST: Duration = Duration::from_secs(5);

    fn seite(w: Value) -> Seite {
        Seite::aus_bytes(w.to_string().as_bytes()).unwrap()
    }

    #[test]
    fn speichern_laden_konflikt() {
        let d = tempfile::tempdir().unwrap();
        assert!(laden(d.path(), FRIST).unwrap().eintraege.is_empty());
        let mut z = Zettel::neu("  Umgezogen? ", Ort::seite("A.json"), "", "2026-12-29");
        z.rest.insert("neues".into(), json!(1));
        let stand = speichern(d.path(), &z, None, "20261229-120000").unwrap();
        let g = laden(d.path(), FRIST).unwrap();
        assert_eq!(g.eintraege, std::slice::from_ref(&z));
        assert_eq!((z.text.as_str(), &g.staende[&z.id]), ("Umgezogen?", &stand));
        assert_eq!(dateien(d.path()).unwrap().len(), 1);
        z.erledigt = true;
        speichern(d.path(), &z, Some(&stand), "20261229-120001").unwrap();
        for alt in [None, Some(stand.as_str())] {
            assert!(speichern(d.path(), &z, alt, "20261229-120002").is_err());
        }
    }

    #[test]
    fn notizen_und_fragen_werden_zettel() {
        let mut s = seite(json!({"fragen": ["Welches Jahr?"], "zeilen": [
            {"n": 1, "id": "z-1", "text": "a", "notiz": "Fleck"},
            {"n": 2, "id": "z-2", "text": "b", "notiz": "Fleck"},
            {"n": 3, "text": "c", "notiz": " "}]}));
        let l = aus_seite("A.json", &s);
        assert_eq!(l.len(), 3);
        assert!(l[0].von_ki() && !l[0].ort.hat_zeile() && !l[1].von_ki());
        assert_ne!(l[1].id, l[2].id);
        assert_ne!(aus_seite("B.json", &s)[0].id, l[0].id);
        assert_eq!(l[2].ort.index(&s), Some(1));
        // Eine Datei mit derselben id verdeckt sie, auch gelöscht.
        let mut weg = l[1].clone();
        weg.geloescht = true;
        let d = BTreeMap::from([(weg.id.clone(), weg)]);
        assert_eq!(zusammen(&d, &l), [&l[0], &l[2]]);
        // Die Zeile gibt es nicht mehr.
        s.doc_mut().insert("zeilen".into(), json!([]));
        assert_eq!(l[2].ort.index(&s), None);
    }

    #[test]
    fn ki_verliert_nie_den_text_des_menschen() {
        let mut z = Zettel::neu("Haus 114?", Ort::default(), "", "2026-12-29");
        assert!(z.ki_schreibt("Haus 115").is_err());
        z.ki_schreibt("Haus 114? Ja, Seite 9.").unwrap();
        z.ki_schreibt("Haus 114? Nein.").unwrap();
        assert_eq!(z.vorher.as_deref(), Some("Haus 114?"));
        let mut b = z.clone();
        z.entscheiden(false);
        assert_eq!((z.text.as_str(), &z.vorher), ("Haus 114?", &None));
        b.entscheiden(true);
        assert_eq!((b.text.as_str(), &b.vorher), ("Haus 114? Nein.", &None));
        let mut k = Zettel::neu("ff", Ort::default(), KI, "2026-12-29");
        k.ki_schreibt("ss").unwrap();
        assert!(k.von_ki() && k.vorher.is_none());
        k.schreiben("ß");
        assert!(!k.von_ki());
    }

    #[test]
    fn wort_in_der_zeile() {
        let t = "Eva und Evas Eva,";
        assert_eq!(wortstelle(t, "Eva", 0), Some(0..3));
        assert_eq!(wortstelle(t, "Eva", 12), Some(13..16));
        assert_eq!(wortstelle(t, "Ev", 0), None);
    }
}
