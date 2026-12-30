//! `eintraege_lesen` und `eintraege_schreiben`: Einträge einer Seite (Zusatz „Einträge“) lesen,
//! anlegen und ergänzen. Regeln wie in [`super::schreiben`]: Vorhandenes nur auf Wunsch,
//! Kurzschrift nie, alles oder nichts. Auch auf geprüften Seiten; ihr Text und ihr Stand bleiben. Gelöscht wird nichts.
//!
//! Hat das Projekt eigene Eintragsarten, nennt `eintraege_lesen` sie; ihre Felder und Listen stehen
//! unter ihrem Namen in `werte` und `listen`. Was die KI einträgt, ist gekennzeichnet (`von_ki`), bis
//! ein Mensch es bestätigt oder ändert. Die Arten selbst ändert sie nie.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use lesepult_kern::aufbereiten::geschrieben::ist_kurzschrift;
use lesepult_kern::eintragsarten::{
    Art, Arten, Form, Wo, eigenen_wert_setzen, ist_fest, ki_vermerken, listenzeilen, von_ki_merken,
    wert,
};
use lesepult_kern::seite::Seite;
use regex::Regex;
use serde_json::{Map, Value, json};

use super::aufbereiten::satz;
use super::{Geprueft, Inhalt, Quellen, als_text, oeffnen, seite_schreiben, ueberschreiben};
use crate::aufbereiten::fragen::datum_lesen;
use crate::zusaetze::eintraege::{Vorgabe, eintrag_neu, liste_neu};

pub const FELDER: [&str; 5] = ["datum", "hausnummer", "alter", "ursache", "bemerkung"];
pub const PERSON_FELDER: [&str; 8] = [
    "rolle",
    "bezeichnung",
    "vorname",
    "name",
    "beruf",
    "stand",
    "herkunft",
    "geboren",
];
const TEXT_HOECHSTENS: usize = 1000;

/// Schlüssel und Text.
type Texte = Vec<(String, String)>;

struct NeuePerson {
    /// Platz einer vorhandenen Person, ab 0; sonst kommt sie dazu.
    platz: Option<usize>,
    felder: Texte,
}

struct NeueZeile {
    /// Platz einer vorhandenen Zeile der Liste, ab 0; sonst kommt sie dazu.
    platz: Option<usize>,
    felder: Texte,
}

struct Neu {
    /// Platz eines vorhandenen Eintrags, ab 0; sonst wird er angelegt.
    platz: Option<usize>,
    art: Option<String>,
    zeilen: Vec<i64>,
    felder: Texte,
    personen: Vec<NeuePerson>,
    /// Schlüssel der Liste und ihre Zeilen.
    listen: Vec<(String, Vec<NeueZeile>)>,
}

impl Neu {
    fn texte(&self) -> impl Iterator<Item = &str> {
        let personen = self.personen.iter().flat_map(|p| &p.felder);
        let listen = self.listen.iter().flat_map(|(_, l)| l);
        (self.felder.iter())
            .chain(personen)
            .chain(listen.flat_map(|z| &z.felder))
            .map(|(_, w)| w.as_str())
    }
}

/// Steht das Feld direkt im Objekt, nicht unter `werte`?
fn direkt(feld: &str) -> bool {
    FELDER.contains(&feld)
        || PERSON_FELDER.contains(&feld)
        || ["art", "zeilen", "folge"].contains(&feld)
}

fn holen<'a>(m: &'a Map<String, Value>, feld: &str) -> Option<&'a Value> {
    if direkt(feld) {
        m.get(feld)
    } else {
        wert(m, feld)
    }
}

/// Alle Angaben eines Eintrags samt Personen und Listen.
fn alle_werte(e: &Map<String, Value>) -> Vec<&Value> {
    let mut aus = Vec::new();
    for (k, v) in e {
        match (k.as_str(), v) {
            ("werte", Value::Object(w)) => aus.extend(w.values()),
            ("personen", Value::Array(l)) => {
                aus.extend(l.iter().filter_map(Value::as_object).flat_map(alle_werte));
            }
            ("listen", Value::Object(l)) => {
                let zeilen = l.values().filter_map(Value::as_array).flatten();
                aus.extend(zeilen.filter_map(Value::as_object).flat_map(alle_werte));
            }
            (k, v) if direkt(k) && !["art", "zeilen", "folge"].contains(&k) => aus.push(v),
            _ => {}
        }
    }
    aus
}

fn nummern(e: &Map<String, Value>) -> Vec<i64> {
    let l = e.get("zeilen").and_then(Value::as_array);
    l.into_iter().flatten().filter_map(Value::as_i64).collect()
}

/// Steht in dem Feld eine Lesung von Kurzschrift, für die kein Mensch steht?
fn verdeckt(s: &Seite, zeilen: &[i64], wert: &Value) -> bool {
    wert.as_str().is_some_and(|w| ist_kurzschrift(s, zeilen, w))
}

fn leer(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => true,
        Some(Value::String(t)) => t.trim().is_empty(),
        Some(Value::Array(l)) => l.is_empty(),
        _ => false,
    }
}

fn eintraege(s: &Seite) -> &[Value] {
    let l = s.doc().get("eintraege").and_then(Value::as_array);
    l.map_or(&[], Vec::as_slice)
}

pub fn lesen(q: &Quellen, a: &Value) -> Inhalt {
    let o = oeffnen(q, a)?;
    let arten = &o.projekt.arten;
    let (s, stand) = o.seite(a)?;
    let mut aus = format!(
        "Stand {}, Fassung {stand}\n\n",
        s.stand_der_seite().status()
    );
    if arten.eigene() {
        aus += "Arten in diesem Projekt (nur ein Mensch ändert sie):\n";
        for a in arten.sichtbare() {
            aus += &format!("{}\n", art_zeigen(a));
        }
        aus += "\n";
    }
    for (i, e) in eintraege(&s).iter().enumerate() {
        let Some(e) = e.as_object() else { continue };
        let zeilen = nummern(e);
        let zeigen = |von: &Map<String, Value>, nach: &mut Map<String, Value>, felder: &[&str]| {
            for f in felder {
                match von.get(*f) {
                    v if leer(v) => {}
                    Some(v) if verdeckt(&s, &zeilen, v) => {
                        drop(nach.insert((*f).into(), json!("⟨?⟩")))
                    }
                    Some(v) => drop(nach.insert((*f).into(), v.clone())),
                    None => {}
                }
            }
        };
        let werte = |von: &Map<String, Value>, nach: &mut Map<String, Value>| {
            let mut m = Map::new();
            for (k, v) in von
                .get("werte")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
            {
                let v = if verdeckt(&s, &zeilen, v) {
                    json!("⟨?⟩")
                } else {
                    v.clone()
                };
                m.insert(arten.feldname(k).into(), v);
            }
            if !m.is_empty() {
                nach.insert("werte".into(), Value::Object(m));
            }
            let ki = von.get("von_ki").and_then(Value::as_array);
            let ki: Vec<&str> = (ki.into_iter().flatten().filter_map(Value::as_str))
                .map(|k| if direkt(k) { k } else { arten.feldname(k) })
                .collect();
            if !ki.is_empty() {
                nach.insert("von_ki".into(), json!(ki));
            }
        };
        let mut z = Map::new();
        if let Some(art) = e.get("art").and_then(Value::as_str) {
            z.insert("art".into(), json!(arten.name(art)));
        }
        zeigen(e, &mut z, &["zeilen"]);
        zeigen(e, &mut z, &FELDER);
        werte(e, &mut z);
        let personen = e.get("personen").and_then(Value::as_array);
        let personen: Vec<Value> = personen
            .into_iter()
            .flatten()
            .zip(1..)
            .filter_map(|(p, n)| {
                let mut m = Map::new();
                m.insert("person".into(), json!(n));
                let p = p.as_object()?;
                zeigen(p, &mut m, &PERSON_FELDER);
                zeigen(p, &mut m, &["folge"]);
                werte(p, &mut m);
                Some(Value::Object(m))
            })
            .collect();
        z.insert("personen".into(), Value::Array(personen));
        let mut listen = Map::new();
        for (k, _) in (e.get("listen").and_then(Value::as_object).into_iter()).flatten() {
            let zeilen: Vec<Value> = (listenzeilen(e, k).zip(1..))
                .map(|(x, n)| {
                    let mut m = Map::new();
                    m.insert("zeile".into(), json!(n));
                    werte(x, &mut m);
                    Value::Object(m)
                })
                .collect();
            listen.insert(arten.feldname(k).into(), Value::Array(zeilen));
        }
        if !listen.is_empty() {
            z.insert("listen".into(), Value::Object(listen));
        }
        aus += &format!("{}: {}\n", i + 1, Value::Object(z));
    }
    if eintraege(&s).is_empty() {
        aus += "Die Seite hat noch keine Einträge.\n";
    }
    Ok(als_text(aus))
}

/// Eine Art mit ihren Rollen, Feldern und Listen, wie `eintraege_schreiben` sie nennt.
fn art_zeigen(a: &Art) -> Value {
    let mut m = Map::new();
    m.insert("art".into(), json!(a.name));
    let rollen = a.rollen.iter().filter(|r| !r.ausgeblendet);
    m.insert("rollen".into(), rollen.map(|r| json!(r.name)).collect());
    // Die üblichen Felder heißen in den Werkzeugen immer gleich.
    let felder = |wo: &Wo, fest: bool| -> Vec<Value> {
        let l = a.felder_an(wo).filter(|f| ist_fest(&f.schluessel) == fest);
        l.map(|f| match (fest, f.form) {
            (true, _) => json!(format!("{} = {}", f.schluessel, f.name)),
            (false, Form::Text) => json!(f.name),
            (false, Form::Zahl) => json!(format!("{} (Zahl)", f.name)),
            (false, Form::Betrag) => json!(format!("{} (Betrag)", f.name)),
            (false, Form::Datum) => json!(format!("{} (Datum)", f.name)),
        })
        .collect()
    };
    for (name, wo, fest) in [
        ("felder", Wo::Eintrag, true),
        ("werte", Wo::Eintrag, false),
        ("felder_der_person", Wo::Person, true),
        ("werte_der_person", Wo::Person, false),
    ] {
        let l = felder(&wo, fest);
        if !l.is_empty() {
            m.insert(name.into(), l.into());
        }
    }
    let listen: Map<String, Value> = (a.listen.iter())
        .filter(|l| !l.ausgeblendet)
        .map(|l| {
            let wo = Wo::Liste(l.schluessel.clone());
            (l.name.clone(), felder(&wo, false).into())
        })
        .collect();
    if !listen.is_empty() {
        m.insert("listen".into(), Value::Object(listen));
    }
    Value::Object(m)
}

/// Prüft den Text für ein Feld.
fn text_lesen<'a>(v: &'a Value, feld: &str, form: Form, unsicher: bool) -> Result<&'a str, String> {
    static UNSICHER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\?[^\[\]]*\]").unwrap());
    let t = satz(v, feld, TEXT_HOECHSTENS)?;
    let rest = if unsicher {
        UNSICHER.replace_all(t, "")
    } else {
        t.into()
    };
    if rest.contains(['[', ']', '{', '}']) {
        return Err(if unsicher {
            format!("„{feld}“: Unsicheres bitte als [?Wort] schreiben, anderes ohne Klammern.")
        } else {
            format!("„{feld}“ steht ohne Klammern; Unsicheres hier weglassen.")
        });
    }
    if form == Form::Datum && datum_lesen(t).as_deref() != Some(t) {
        return Err(format!(
            "„{t}“ ist kein Datum; richtig wäre „1809-05-30“, „1809-05“ oder „1809“."
        ));
    }
    Ok(t)
}

/// Liest `werte`: Felder der Art, nach ihrem Namen.
fn werte_lesen(v: &Value, art: &Art, wo: &Wo, aus: &mut Texte) -> Result<(), String> {
    let w = match v.get("werte") {
        None | Some(Value::Null) => return Ok(()),
        Some(w) => w.as_object().ok_or("„werte“ ist ein Objekt.")?,
    };
    for (name, t) in w {
        let f = (art.felder_an(wo))
            .find(|f| f.name == *name || f.schluessel == *name)
            .ok_or_else(|| {
                let namen: Vec<&str> = art.felder_an(wo).map(|f| f.name.as_str()).collect();
                let (art, namen) = (&art.name, namen.join(", "));
                format!("„{name}“ gibt es bei „{art}“ hier nicht. Es gibt: {namen}.")
            })?;
        if t.is_null() {
            continue;
        }
        if aus.iter().any(|(k, _)| *k == f.schluessel) {
            return Err(format!("„{name}“ steht doppelt da."));
        }
        let t = text_lesen(
            t,
            name,
            f.form,
            *wo != Wo::Eintrag || !ist_fest(&f.schluessel),
        )?;
        aus.push((f.schluessel.clone(), t.to_owned()));
    }
    Ok(())
}

/// Liest die Textfelder `namen` aus `v`; `ausser` sind die übrigen erlaubten Angaben.
fn texte(v: &Value, namen: &[&'static str], ausser: &[&str]) -> Result<Texte, String> {
    let v = v.as_object().ok_or("Hier gehört ein Objekt hin.")?;
    if let Some(k) = v
        .keys()
        .find(|k| !namen.contains(&k.as_str()) && !ausser.contains(&k.as_str()))
    {
        return Err(format!("„{k}“ gibt es hier nicht."));
    }
    let mut aus = Vec::new();
    for f in namen {
        if v.get(*f).is_none_or(Value::is_null) {
            continue;
        }
        let form = if *f == "datum" {
            Form::Datum
        } else {
            Form::Text
        };
        let t = text_lesen(&v[*f], f, form, PERSON_FELDER.contains(f))?;
        aus.push(((*f).to_owned(), t.to_owned()));
    }
    Ok(aus)
}

/// Eine Nummer ab 1 als Platz ab 0.
fn platz(v: &Value, name: &str) -> Result<Option<usize>, String> {
    match v.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(n) => match n.as_u64() {
            Some(n) if n > 0 => Ok(Some(n as usize - 1)),
            _ => Err(format!("„{name}“ ist eine Nummer ab 1.")),
        },
    }
}

fn neuer_eintrag(v: &Value, arten: &Arten, s: &Seite) -> Result<Neu, String> {
    let ausser = ["eintrag", "art", "zeilen", "personen", "werte", "listen"];
    let mut felder = texte(v, &FELDER, &ausser)?;
    let platz_e = platz(v, "eintrag")?;
    let art = match v.get("art").filter(|a| !a.is_null()) {
        None if platz_e.is_none() => return Err("„art“ fehlt.".into()),
        None => None,
        Some(a) => {
            let art = |x: &&Art| [Some(x.name.as_str()), Some(&x.schluessel)].contains(&a.as_str());
            let art = arten.sichtbare().find(art).ok_or_else(|| {
                let namen: Vec<&str> = arten.sichtbare().map(|a| a.name.as_str()).collect();
                format!("„art“ ist eine von: {}.", namen.join(", "))
            })?;
            Some(art.schluessel.clone())
        }
    };
    let alt = platz_e.and_then(|k| eintraege(s).get(k));
    let alt = alt.and_then(|e| e.get("art")?.as_str());
    let feldart = arten.zum_ausfuellen(art.as_deref().or(alt).unwrap_or_default());
    werte_lesen(v, &feldart, &Wo::Eintrag, &mut felder)?;
    let zeilen = match v.get("zeilen").filter(|z| !z.is_null()) {
        None if platz_e.is_none() => return Err("„zeilen“ fehlt.".into()),
        None => Vec::new(),
        Some(z) => {
            let l: Option<BTreeSet<i64>> = z
                .as_array()
                .and_then(|l| l.iter().map(Value::as_i64).collect());
            l.filter(|l| !l.is_empty())
                .ok_or("„zeilen“ nennt die Nummern der Zeilen.")?
                .into_iter()
                .collect()
        }
    };
    let mut personen = Vec::new();
    for (p, n) in v["personen"].as_array().into_iter().flatten().zip(1..) {
        let fehler = |e: String| format!("{n}. Person: {e}");
        let mut felder = texte(p, &PERSON_FELDER, &["person", "folge", "werte"]).map_err(fehler)?;
        for (_, r) in felder.iter_mut().filter(|(f, _)| f == "rolle") {
            if let Some(rolle) = feldart.rollen.iter().find(|x| x.name == *r) {
                *r = rolle.schluessel.clone();
            }
        }
        werte_lesen(p, &feldart, &Wo::Person, &mut felder).map_err(fehler)?;
        match p.get("folge").filter(|f| !f.is_null()).map(Value::as_str) {
            None => {}
            Some(Some(f @ ("gemeinsam" | "danach"))) => felder.push(("folge".into(), f.into())),
            Some(_) => {
                let e = "„folge“ ist „gemeinsam“ oder „danach“.";
                return Err(fehler(e.into()));
            }
        }
        let platz_p = platz(p, "person").map_err(fehler)?;
        if platz_p.is_some() && platz_e.is_none() {
            return Err(fehler(
                "„person“ gibt es nur bei vorhandenen Einträgen.".into(),
            ));
        }
        if platz_p.is_none() && !felder.iter().any(|(f, _)| f == "rolle") {
            return Err(fehler("„rolle“ fehlt.".into()));
        }
        personen.push(NeuePerson {
            platz: platz_p,
            felder,
        });
    }
    if !v["personen"].is_array() && !v["personen"].is_null() {
        return Err("„personen“ ist eine Liste.".into());
    }
    let mut listen = Vec::new();
    if !v["listen"].is_object() && !v["listen"].is_null() {
        return Err("„listen“ ist ein Objekt.".into());
    }
    for (name, l) in v["listen"].as_object().into_iter().flatten() {
        let liste = (feldart.listen.iter())
            .find(|x| !x.ausgeblendet && (x.name == *name || x.schluessel == *name))
            .ok_or_else(|| format!("Die Liste „{name}“ gibt es bei „{}“ nicht.", feldart.name))?;
        let l = l.as_array().filter(|l| !l.is_empty());
        let l = l.ok_or_else(|| format!("„{name}“ ist eine Liste."))?;
        let wo = Wo::Liste(liste.schluessel.clone());
        let mut zeilen = Vec::new();
        for (z, n) in l.iter().zip(1..) {
            let fehler = |e: String| format!("{name}, {n}. Zeile: {e}");
            let mut felder = texte(z, &[], &["zeile", "werte"]).map_err(fehler)?;
            werte_lesen(z, &feldart, &wo, &mut felder).map_err(fehler)?;
            let platz_z = platz(z, "zeile").map_err(fehler)?;
            if platz_z.is_some() && platz_e.is_none() {
                return Err(fehler(
                    "„zeile“ gibt es nur bei vorhandenen Einträgen.".into(),
                ));
            }
            if felder.is_empty() {
                return Err(fehler("Es steht nichts zum Eintragen da.".into()));
            }
            zeilen.push(NeueZeile {
                platz: platz_z,
                felder,
            });
        }
        listen.push((liste.schluessel.clone(), zeilen));
    }
    if art.is_none()
        && zeilen.is_empty()
        && felder.is_empty()
        && personen.is_empty()
        && listen.is_empty()
    {
        return Err("Es steht nichts zum Eintragen da.".into());
    }
    Ok(Neu {
        platz: platz_e,
        art,
        zeilen,
        felder,
        personen,
        listen,
    })
}

#[derive(Default)]
struct Bericht {
    geaendert: BTreeSet<usize>,
    neu: Vec<usize>,
    belegt: Vec<String>,
    kurzschrift: Vec<String>,
}

impl Bericht {
    fn text(&self) -> String {
        let l = |l: &mut dyn Iterator<Item = &usize>| {
            l.map(|i| (i + 1).to_string())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut aus = String::new();
        if !self.neu.is_empty() {
            aus += &format!("Neu: {}\n", l(&mut self.neu.iter()));
        }
        if !self.geaendert.is_empty() {
            aus += &format!("Ergänzt: {}\n", l(&mut self.geaendert.iter()));
        }
        if aus.is_empty() {
            aus += "Nichts eingetragen.\n";
        }
        if !self.belegt.is_empty() {
            aus += &format!(
                "Schon ausgefüllt: {} (nicht geändert)\n",
                self.belegt.join(", ")
            );
        }
        if !self.kurzschrift.is_empty() {
            aus += &format!(
                "Kurzschrift: {} (ändert nur ein Mensch)\n",
                self.kurzschrift.join(", ")
            );
        }
        aus
    }
}

/// Schreibt das Feld und merkt, dass es von der KI ist.
fn eintragen_als_ki(m: &mut Map<String, Value>, feld: &str, wert: Value) {
    match (&wert, direkt(feld)) {
        (Value::String(t), false) => eigenen_wert_setzen(m, feld, t),
        _ => drop(m.insert(feld.into(), wert)),
    }
    if feld != "zeilen" {
        von_ki_merken(m, feld);
    }
}

/// Setzt ein Feld, wenn es leer ist oder ersetzt werden darf.
fn setzen(
    m: &mut Map<String, Value>,
    feld: &str,
    wert: Value,
    ueberschreiben: bool,
    gesperrt: bool,
    wo: String,
    b: &mut Bericht,
) -> bool {
    if holen(m, feld) == Some(&wert) {
        return false;
    }
    if gesperrt {
        b.kurzschrift.push(wo);
        return false;
    }
    if !leer(holen(m, feld)) && !ueberschreiben {
        b.belegt.push(wo);
        return false;
    }
    eintragen_als_ki(m, feld, wert);
    true
}

/// Trägt ein. Bei `Err` ist `s` womöglich halb geändert und nicht zu speichern.
fn eintragen(s: &mut Seite, neu: &[Neu], ueberschreiben: bool) -> Result<Bericht, String> {
    let nicht = |i: usize, e: String| format!("{}. Angabe: {e} Nichts geschrieben.", i + 1);
    let mut b = Bericht::default();
    for (i, x) in neu.iter().enumerate() {
        if let Some(n) = x.zeilen.iter().find(|n| s.index_von_n(**n).is_none()) {
            return Err(nicht(i, format!("Zeile {n} gibt es nicht.")));
        }
        let alt = x.platz.and_then(|k| eintraege(s).get(k)?.as_object());
        // Auch die bisherigen Zeilen zählen: Womöglich bleiben sie, oder das Wort stammt von dort.
        let mut zeilen: Vec<Vec<i64>> = alt.map(nummern).into_iter().collect();
        if alt.is_none() || !x.zeilen.is_empty() {
            zeilen.push(x.zeilen.clone());
        }
        if (x.texte()).any(|w| zeilen.iter().any(|z| ist_kurzschrift(s, z, w))) {
            return Err(nicht(i, "Kurzschrift liest nur ein Mensch.".into()));
        }
    }
    // Erst die vorhandenen: Neue verschieben die Nummern.
    for (i, x) in neu.iter().enumerate() {
        let Some(platz) = x.platz else { continue };
        let vorher = s.clone();
        let alt = eintraege(&vorher)
            .get(platz)
            .and_then(Value::as_object)
            .ok_or_else(|| nicht(i, format!("Eintrag {} gibt es nicht.", platz + 1)))?;
        let zeilen = nummern(alt);
        let kurz = |v: Option<&Value>| v.is_some_and(|v| verdeckt(&vorher, &zeilen, v));
        let person_alt = |k: usize| alt.get("personen")?.as_array()?.get(k)?.as_object();
        // An den Zeilen hängt, was als Kurzschrift gilt: Ist etwas verdeckt, bleiben sie.
        let etwas_kurz = alle_werte(alt).into_iter().any(|v| kurz(Some(v)));
        let nr = platz + 1;
        let liste = s.doc_mut().get_mut("eintraege");
        let e = liste
            .and_then(|l| l.get_mut(platz)?.as_object_mut())
            .ok_or_else(|| nicht(i, format!("Eintrag {nr} gibt es nicht.")))?;
        let mut ja = false;
        if let Some(art) = &x.art {
            let wo = format!("{nr} art");
            ja |= setzen(e, "art", json!(art), ueberschreiben, false, wo, &mut b);
        }
        if !x.zeilen.is_empty() {
            let (wert, wo) = (json!(x.zeilen), format!("{nr} zeilen"));
            ja |= setzen(e, "zeilen", wert, ueberschreiben, etwas_kurz, wo, &mut b);
        }
        for (f, w) in &x.felder {
            let (wo, zu) = (format!("{nr} {f}"), kurz(holen(alt, f)));
            ja |= setzen(e, f, json!(w), ueberschreiben, zu, wo, &mut b);
        }
        for p in &x.personen {
            if p.platz.is_none() {
                let l = e.entry("personen").or_insert_with(|| json!([]));
                if l.is_null() {
                    *l = json!([]);
                }
                l.as_array_mut()
                    .ok_or_else(|| nicht(i, "Die Personen dort sind keine Liste.".into()))?
                    .push(person(p));
                ja = true;
                continue;
            }
            let k = p.platz.unwrap_or_default();
            let m = e
                .get_mut("personen")
                .and_then(|l| l.get_mut(k)?.as_object_mut())
                .filter(|_| person_alt(k).is_some())
                .ok_or_else(|| nicht(i, format!("Person {} gibt es dort nicht.", k + 1)))?;
            for (f, w) in &p.felder {
                let zu = kurz(person_alt(k).and_then(|m| holen(m, f)));
                let wo = format!("{nr} Person {} {f}", k + 1);
                ja |= setzen(m, f, json!(w), ueberschreiben, zu, wo, &mut b);
            }
        }
        for (liste, neue) in &x.listen {
            for z in neue {
                let Some(k) = z.platz else {
                    if !zeile_neu(s, platz, liste, &z.felder) {
                        return Err(nicht(i, "Die Liste dort ist keine.".into()));
                    }
                    ja = true;
                    continue;
                };
                let zeile_alt = listenzeilen(alt, liste).nth(k);
                let zeile = zeile_mut(s, platz, liste, k)
                    .filter(|_| zeile_alt.is_some())
                    .ok_or_else(|| nicht(i, format!("Zeile {} der Liste gibt es nicht.", k + 1)))?;
                for (f, w) in &z.felder {
                    let zu = kurz(zeile_alt.and_then(|m| holen(m, f)));
                    let wo = format!("{nr} Zeile {} {f}", k + 1);
                    ja |= setzen(zeile, f, json!(w), ueberschreiben, zu, wo, &mut b);
                }
            }
        }
        if ja {
            b.geaendert.insert(platz);
        }
    }
    for (i, x) in neu.iter().enumerate().filter(|(_, x)| x.platz.is_none()) {
        let platz = x
            .zeilen
            .first()
            .and_then(|n| s.index_von_n(*n))
            .and_then(|zi| eintrag_neu(s, zi, Vorgabe::default()))
            .ok_or_else(|| nicht(i, "Der Eintrag ließ sich nicht anlegen.".into()))?;
        let liste = s.doc_mut().get_mut("eintraege");
        let Some(e) = liste.and_then(|l| l.get_mut(platz)?.as_object_mut()) else {
            continue;
        };
        e.insert("art".into(), json!(x.art));
        von_ki_merken(e, "art");
        e.insert("zeilen".into(), json!(x.zeilen));
        for (f, w) in &x.felder {
            eintragen_als_ki(e, f, json!(w));
        }
        e.insert("personen".into(), x.personen.iter().map(person).collect());
        for (liste, neue) in &x.listen {
            for z in neue {
                zeile_neu(s, platz, liste, &z.felder);
            }
        }
        for n in b.neu.iter_mut().filter(|n| **n >= platz) {
            *n += 1;
        }
        b.geaendert = b
            .geaendert
            .iter()
            .map(|n| n + usize::from(*n >= platz))
            .collect();
        b.neu.push(platz);
    }
    b.neu.sort_unstable();
    Ok(b)
}

fn person(p: &NeuePerson) -> Value {
    let mut m = Map::new();
    for (f, w) in &p.felder {
        eintragen_als_ki(&mut m, f, json!(w));
    }
    Value::Object(m)
}

fn zeile_mut<'a>(
    s: &'a mut Seite,
    e: usize,
    liste: &str,
    k: usize,
) -> Option<&'a mut Map<String, Value>> {
    let e = s.doc_mut().get_mut("eintraege")?.get_mut(e)?;
    e.get_mut("listen")?
        .get_mut(liste)?
        .get_mut(k)?
        .as_object_mut()
}

fn zeile_neu(s: &mut Seite, e: usize, liste: &str, felder: &Texte) -> bool {
    let Some(k) = liste_neu(s, e, liste) else {
        return false;
    };
    let Some(m) = zeile_mut(s, e, liste, k) else {
        return false;
    };
    for (f, w) in felder {
        eintragen_als_ki(m, f, json!(w));
    }
    true
}

pub fn schreiben(q: &Quellen, a: &Value) -> Inhalt {
    let liste = a["eintraege"]
        .as_array()
        .filter(|l| !l.is_empty())
        .ok_or("Die Angabe „eintraege“ fehlt.")?;
    let ueberschreiben = ueberschreiben(a);
    let o = oeffnen(q, a)?;
    let arten = o.projekt.arten.clone();
    seite_schreiben(&o, a, Geprueft::NurEintraege, &mut |s| {
        let mut schon = BTreeSet::new();
        let mut neu = Vec::new();
        for (v, n) in liste.iter().zip(1..) {
            let nicht = |e: String| format!("{n}. Angabe: {e} Nichts geschrieben.");
            let e = neuer_eintrag(v, &arten, s).map_err(nicht)?;
            if e.platz.is_some_and(|p| !schon.insert(p)) {
                return Err(nicht("Der Eintrag steht doppelt da.".into()));
            }
            neu.push(e);
        }
        let b = eintragen(s, &neu, ueberschreiben)?;
        let mut l = s.doc_mut().get_mut("eintraege");
        for platz in b.neu.iter().chain(&b.geaendert) {
            let e = l.as_mut().and_then(|l| l.get_mut(*platz)?.as_object_mut());
            if let Some(e) = e {
                ki_vermerken(e, q.programm.get().map(String::as_str));
            }
        }
        Ok((!b.neu.is_empty() || !b.geaendert.is_empty(), b.text()))
    })
}
