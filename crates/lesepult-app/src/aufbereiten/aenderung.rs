//! Was eine Antwort in den Dateien ändert, als umkehrbare Schritte: für Rückgängig und dafür,
//! eigene Antworten auf einen inzwischen geänderten Stand noch einmal anzuwenden.

use lesepult_kern::aufbereiten::EintragOrt;
use lesepult_kern::aufbereiten::antworten::{
    Ablage, Antwort, AntwortArt, GemeintFeld, SeitenAntworten,
};
use lesepult_kern::aufbereiten::hausnummer::normalisieren;
use lesepult_kern::aufbereiten::regelwerk::{
    Genannt, Gruppenantwort, KurzArt, Regelwerk, Vorauswahl,
};
use lesepult_kern::aufbereiten::vorschlaege::Abgelehnt;
use lesepult_kern::seite::Seite;
use serde_json::Value;

use super::fragen::{Ki, PunktArt, Stelle, Wahl, datum_lesen};
use super::personen::ort_umbenennen;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wirkung {
    Getan,
    SchonSo,
    /// Dort steht inzwischen eine andere Antwort; sie bleibt.
    Widerspruch,
}

/// Eine Datei unter `_aufbereitung`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Datei {
    Seite(String),
    Regeln,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Aenderung {
    Antwort {
        rel: String,
        eintrag: String,
        person: Option<(usize, String)>,
        feld: GemeintFeld,
        vorher: Option<Box<Antwort>>,
        nachher: Option<Box<Antwort>>,
        /// Hat der Eintrag noch keine id: sein Inhalt, um ihn sicher wiederzufinden.
        abdruck: Option<Value>,
    },
    Abkuerzung {
        art: KurzArt,
        kurz: String,
        vorher: Option<Vec<String>>,
        nachher: Option<Vec<String>>,
    },
    Zaehlung {
        gruppe: String,
        vorher: Option<String>,
        nachher: Option<String>,
    },
    /// Wer dieselbe Person ist.
    Gruppen {
        weg: Vec<Gruppenantwort>,
        dazu: Vec<Gruppenantwort>,
    },
    /// Regeln für die Vorauswahl in „Personen“.
    Vorauswahl {
        vorher: Box<Vorauswahl>,
        nachher: Box<Vorauswahl>,
    },
    /// Nein zu einem Vorschlag der KI (oder zurückgenommen).
    KiNein {
        rel: String,
        vorschlag: Abgelehnt,
        nein: bool,
    },
    /// Ein Eintrag braucht eine id, bevor ihn [`Aenderung::Gruppen`] nennen kann.
    Id {
        rel: String,
        eintrag: String,
        abdruck: Value,
    },
}

/// Die Nennungen einer Antwort.
fn genannte(g: &Gruppenantwort) -> Vec<&Genannt> {
    match g {
        Gruppenantwort::Zusammen { wer, .. }
        | Gruppenantwort::Zugeordnet { wer, .. }
        | Gruppenantwort::NichtZugeordnet { wer, .. } => wer.iter().collect(),
        Gruppenantwort::Getrennt(l) => l.iter().flatten().collect(),
    }
}

fn genannte_mut(g: &mut Gruppenantwort) -> Vec<&mut Genannt> {
    match g {
        Gruppenantwort::Zusammen { wer, .. }
        | Gruppenantwort::Zugeordnet { wer, .. }
        | Gruppenantwort::NichtZugeordnet { wer, .. } => wer.iter_mut().collect(),
        Gruppenantwort::Getrennt(l) => l.iter_mut().flatten().collect(),
    }
}

/// Können beide Antworten nicht zugleich gelten?
fn widersprechen(a: &Gruppenantwort, b: &Gruppenantwort) -> bool {
    use Gruppenantwort::{Getrennt, NichtZugeordnet, Zugeordnet, Zusammen};
    let gemeinsam =
        |a: &[Genannt], b: &[Genannt]| a.iter().any(|x| b.iter().any(|y| x.ort == y.ort));
    match (a, b) {
        (Zusammen { wer, .. }, Getrennt(l)) | (Getrennt(l), Zusammen { wer, .. }) => {
            l.iter().filter(|l| gemeinsam(l, wer)).count() > 1
        }
        (Zugeordnet { wer: a, person: p }, Zugeordnet { wer: b, person: q }) => {
            !p.gleich(q) && gemeinsam(a, b)
        }
        (Zugeordnet { wer: a, person: p }, NichtZugeordnet { wer: b, person: q })
        | (NichtZugeordnet { wer: a, person: p }, Zugeordnet { wer: b, person: q }) => {
            p.gleich(q) && gemeinsam(a, b)
        }
        _ => false,
    }
}

/// Setzt neue ids in Antworten über Personen ein.
pub fn gruppen_umbenennen(gruppen: &mut [Gruppenantwort], rel: &str, ids: &[(String, String)]) {
    for g in gruppen.iter_mut().flat_map(genannte_mut) {
        ort_umbenennen(&mut g.ort, rel, ids);
    }
}

fn tauschen<T: PartialEq + Clone>(
    jetzt: Option<&T>,
    vorher: &Option<T>,
    nachher: &Option<T>,
    setzen: impl FnOnce(Option<T>),
) -> Wirkung {
    if jetzt == nachher.as_ref() {
        Wirkung::SchonSo
    } else if jetzt == vorher.as_ref() {
        setzen(nachher.clone());
        Wirkung::Getan
    } else {
        Wirkung::Widerspruch
    }
}

impl Aenderung {
    pub fn datei(&self) -> Datei {
        match self {
            Aenderung::Antwort { rel, .. }
            | Aenderung::Id { rel, .. }
            | Aenderung::KiNein { rel, .. } => Datei::Seite(rel.clone()),
            _ => Datei::Regeln,
        }
    }

    pub fn umgekehrt(&self) -> Aenderung {
        let mut neu = self.clone();
        match &mut neu {
            Aenderung::Antwort {
                vorher, nachher, ..
            } => std::mem::swap(vorher, nachher),
            Aenderung::Abkuerzung {
                vorher, nachher, ..
            } => std::mem::swap(vorher, nachher),
            Aenderung::Zaehlung {
                vorher, nachher, ..
            } => std::mem::swap(vorher, nachher),
            Aenderung::Gruppen { weg, dazu } => std::mem::swap(weg, dazu),
            Aenderung::Vorauswahl { vorher, nachher } => std::mem::swap(vorher, nachher),
            Aenderung::KiNein { nein, .. } => *nein = !*nein,
            Aenderung::Id { .. } => {}
        }
        neu
    }

    /// Eintrag ohne id, den diese Änderung meint, mit seinem Inhalt.
    pub fn ohne_id(&self) -> Option<(&str, &Value)> {
        match self {
            Aenderung::Antwort {
                eintrag,
                abdruck: Some(a),
                ..
            } => Some((eintrag, a)),
            Aenderung::Id {
                eintrag, abdruck, ..
            } => Some((eintrag, abdruck)),
            _ => None,
        }
    }

    /// Nennt die Antwort über Personen Einträge der Seite `rel` mit einer der `ids`?
    pub fn nennt(&self, rel: &str, ids: &[String]) -> bool {
        let Aenderung::Gruppen { weg, dazu } = self else {
            return false;
        };
        weg.iter()
            .chain(dazu)
            .flat_map(genannte)
            .any(|g| g.ort.eintrag.rel == rel && ids.contains(&g.ort.eintrag.id))
    }

    /// Einträge ohne id, die eine Antwort über Personen nennt.
    pub fn ohne_ids(&self) -> Vec<EintragOrt> {
        let Aenderung::Gruppen { weg, dazu } = self else {
            return Vec::new();
        };
        let mut aus = Vec::new();
        for g in weg.iter().chain(dazu).flat_map(genannte) {
            let o = &g.ort.eintrag;
            if vorlaeufig(&o.id).is_some() && !aus.contains(o) {
                aus.push(o.clone());
            }
        }
        aus
    }

    /// Wendet einen Schritt an, der die Antworten einer Seite betrifft.
    pub fn auf_seite(&self, s: &mut SeitenAntworten) -> Wirkung {
        if let Aenderung::KiNein {
            vorschlag, nein, ..
        } = self
        {
            let liste = &mut s.vorschlaege_abgelehnt;
            if liste.contains(vorschlag) == *nein {
                return Wirkung::SchonSo;
            }
            liste.retain(|v| v != vorschlag);
            if *nein {
                liste.push(vorschlag.clone());
            }
            return Wirkung::Getan;
        }
        let Aenderung::Antwort {
            eintrag,
            person,
            feld,
            vorher,
            nachher,
            ..
        } = self
        else {
            return Wirkung::SchonSo;
        };
        let gemeint = |a: &Antwort| a.eintrag == *eintrag && a.person == *person && a.feld == *feld;
        let jetzt = s
            .antworten
            .iter()
            .rfind(|a| gemeint(a))
            .cloned()
            .map(Box::new);
        tauschen(jetzt.as_ref(), vorher, nachher, |neu| {
            s.antworten.retain(|a| !gemeint(a));
            s.antworten.extend(neu.map(|a| *a));
        })
    }

    /// Wendet einen Schritt an, der das Regelwerk betrifft.
    pub fn auf_regeln(&self, r: &mut Regelwerk) -> Wirkung {
        match self {
            Aenderung::Antwort { .. } | Aenderung::Id { .. } | Aenderung::KiNein { .. } => {
                Wirkung::SchonSo
            }
            Aenderung::Gruppen { weg, dazu } => {
                let da = |g: &Gruppenantwort| r.gruppen.contains(g);
                if dazu.iter().all(da) && !weg.iter().any(da) {
                    return Wirkung::SchonSo;
                }
                let bleibt = || r.gruppen.iter().filter(|g| !weg.contains(g));
                let fremd = |g: &Gruppenantwort| bleibt().any(|b| widersprechen(g, b));
                if !weg.iter().all(da) || dazu.iter().any(fremd) {
                    return Wirkung::Widerspruch;
                }
                r.gruppen.retain(|g| !weg.contains(g));
                for g in dazu {
                    if !r.gruppen.contains(g) {
                        r.gruppen.push(g.clone());
                    }
                }
                Wirkung::Getan
            }
            Aenderung::Vorauswahl { vorher, nachher } => {
                if r.vorauswahl == **nachher {
                    Wirkung::SchonSo
                } else if r.vorauswahl == **vorher {
                    r.vorauswahl = (**nachher).clone();
                    Wirkung::Getan
                } else {
                    Wirkung::Widerspruch
                }
            }
            Aenderung::Abkuerzung {
                art,
                kurz,
                vorher,
                nachher,
            } => {
                let liste = r.kurz_mut(*art);
                let jetzt = liste.get(kurz).cloned();
                tauschen(jetzt.as_ref(), vorher, nachher, |neu| match neu {
                    Some(n) => drop(liste.insert(kurz.clone(), n)),
                    None => drop(liste.remove(kurz)),
                })
            }
            Aenderung::Zaehlung {
                gruppe,
                vorher,
                nachher,
            } => {
                let jetzt = r.zaehlung_je_gruppe.get(gruppe).cloned();
                tauschen(jetzt.as_ref(), vorher, nachher, |neu| match neu {
                    Some(n) => drop(r.zaehlung_je_gruppe.insert(gruppe.clone(), n)),
                    None => drop(r.zaehlung_je_gruppe.remove(gruppe)),
                })
            }
        }
    }

    pub fn auf_ablage(&self, a: &mut Ablage) -> Wirkung {
        match self {
            Aenderung::Antwort { rel, .. } | Aenderung::KiNein { rel, .. } => {
                self.auf_seite(a.seiten.entry(rel.clone()).or_default())
            }
            // Zu tun gibt es nur auf der Platte.
            Aenderung::Id { eintrag, .. } => match vorlaeufig(eintrag) {
                Some(_) => Wirkung::Getan,
                None => Wirkung::SchonSo,
            },
            _ => self.auf_regeln(&mut a.regeln),
        }
    }

    /// Setzt die inzwischen vergebene id ein.
    pub fn umbenennen(&mut self, seite: &str, ids: &[(String, String)]) {
        match self {
            Aenderung::Gruppen { weg, dazu } => {
                gruppen_umbenennen(weg, seite, ids);
                gruppen_umbenennen(dazu, seite, ids);
            }
            Aenderung::Id { rel, eintrag, .. } if rel == seite => {
                if let Some((_, neu)) = ids.iter().find(|(alt, _)| alt == eintrag) {
                    *eintrag = neu.clone();
                }
            }
            _ => {}
        }
        if let Aenderung::Antwort {
            rel,
            eintrag,
            vorher,
            nachher,
            abdruck,
            ..
        } = self
            && rel == seite
            && let Some((_, neu)) = ids.iter().find(|(alt, _)| alt == eintrag)
        {
            *eintrag = neu.clone();
            *abdruck = None;
            for a in [vorher, nachher].into_iter().flatten() {
                a.eintrag = neu.clone();
            }
        }
    }
}

/// Stelle (ab 0) eines Eintrags, der noch keine eigene id hat.
pub fn vorlaeufig(id: &str) -> Option<usize> {
    id.strip_prefix('#')?.parse::<usize>().ok()?.checked_sub(1)
}

/// Inhalt eines Eintrags ohne seine id und die seiner Personen und Listenzeilen.
pub fn abdruck(s: &Seite, stelle: usize) -> Option<Value> {
    let mut e = s.doc().get("eintraege")?.get(stelle)?.clone();
    e.as_object_mut()?.remove("id");
    let mut teile: Vec<&mut Value> = Vec::new();
    for (k, v) in e.as_object_mut()? {
        match (k.as_str(), v) {
            ("personen", Value::Array(l)) => teile.extend(l),
            ("listen", Value::Object(l)) => {
                teile.extend(l.values_mut().filter_map(Value::as_array_mut).flatten());
            }
            _ => {}
        }
    }
    for t in teile.into_iter().filter_map(Value::as_object_mut) {
        t.shift_remove("id");
    }
    Some(e)
}

/// Ja zum Vorschlag der KI, als Antwort auf die Frage `art` an der Stelle `s`.
pub fn ki_uebernehmen(
    ki: &Ki,
    art: &PunktArt,
    s: &Stelle,
    ablage: &Ablage,
) -> Result<Vec<Aenderung>, String> {
    let wahl = match (art, ki.vorschlag.wert.as_str()) {
        (PunktArt::Rolle(_), "nein") => Wahl::Nein,
        (PunktArt::Rolle(_), _) => Wahl::Ja,
        (_, w) => Wahl::Wert(w.to_owned()),
    };
    let mut v = aus_antwort(art, &[s], false, &wahl, ablage, &|_| None)?;
    for a in &mut v {
        if let Aenderung::Antwort {
            nachher: Some(n), ..
        } = a
        {
            n.art = AntwortArt::Bestaetigt;
        }
    }
    Ok(v)
}

/// Setzt die Antwort an einer Stelle; `None` nimmt sie zurück.
pub fn stelle_antworten(
    s: &Stelle,
    feld: GemeintFeld,
    antwort: Option<(String, AntwortArt)>,
    ablage: &Ablage,
    seite: &dyn Fn(&EintragOrt) -> Option<Value>,
) -> Aenderung {
    let person = s.person.as_ref().map(|p| (p.platz, p.rolle.clone()));
    let o = &s.eintrag;
    let vorher = ablage.seiten.get(&o.rel).and_then(|a| {
        a.antworten
            .iter()
            .rfind(|a| a.eintrag == o.id && a.person == person && a.feld == feld)
            .cloned()
            .map(Box::new)
    });
    let nachher = antwort.map(|(wert, art)| {
        Box::new(Antwort {
            eintrag: o.id.clone(),
            person: person.clone(),
            feld,
            wert,
            art,
            geschrieben: s.geschrieben.clone(),
            namenshilfe: false,
            rest: Default::default(),
        })
    });
    Aenderung::Antwort {
        rel: o.rel.clone(),
        eintrag: o.id.clone(),
        person,
        feld,
        vorher,
        nachher,
        abdruck: vorlaeufig(&o.id).and_then(|_| seite(o)),
    }
}

/// Was `wahl` an den `stellen` ändert. `alle`: Es sind alle Stellen im Projekt, dann wird daraus
/// eine Regel. `Err` ist ein Satz für die Meldung.
pub fn aus_antwort(
    art: &PunktArt,
    stellen: &[&Stelle],
    alle: bool,
    wahl: &Wahl,
    ablage: &Ablage,
    seite: &dyn Fn(&EintragOrt) -> Option<Value>,
) -> Result<Vec<Aenderung>, String> {
    let antwort =
        |s: &Stelle, feld, wert, art| stelle_antworten(s, feld, Some((wert, art)), ablage, seite);
    let jede = |feld, wert: &str, art| {
        stellen
            .iter()
            .map(|s| antwort(s, feld, wert.to_owned(), art))
            .collect()
    };
    let wert = match wahl {
        Wahl::Wert(w) | Wahl::Haus { haus: w, .. } => {
            let w = w.trim();
            if w.is_empty() {
                return Err(tr!(
                    "Bitte erst etwas eintragen.",
                    "Please enter something first."
                )
                .into());
            }
            Some(w)
        }
        _ => None,
    };
    let nein = *wahl == Wahl::Nein;
    let abgelehnt = |feld| Ok(jede(feld, "", AntwortArt::Abgelehnt));
    match (art, wert) {
        (PunktArt::Angabe(_, feld), Some(w)) => Ok(jede(*feld, w, AntwortArt::Ueberschrieben)),
        (PunktArt::Angabe(_, feld), None) if nein => abgelehnt(*feld),
        (PunktArt::Haus { moeglich }, None) if *wahl == Wahl::Ja => match moeglich.first() {
            Some(h) => Ok(jede(GemeintFeld::Hausnummer, h, AntwortArt::Bestaetigt)),
            None => Ok(Vec::new()),
        },
        (PunktArt::Haus { .. }, None) if nein => abgelehnt(GemeintFeld::Hausnummer),
        (PunktArt::Haus { moeglich }, Some(w)) => {
            let nr = normalisieren(w).ok_or_else(|| {
                trf!(
                    "„{w}“ ist keine Hausnummer. Richtig wäre zum Beispiel „114“ oder „101 ½“.",
                    "“{w}” is not a house number. Correct would be, for example, “114” or “101 ½”."
                )
            })?;
            let art = if moeglich.contains(&nr) {
                AntwortArt::Bestaetigt
            } else {
                AntwortArt::Ueberschrieben
            };
            let mut v: Vec<Aenderung> = jede(GemeintFeld::Hausnummer, &nr, art);
            if let Wahl::Haus { zaehlung, .. } = wahl {
                v.extend(
                    stellen
                        .iter()
                        .map(|s| antwort(s, GemeintFeld::Zaehlung, zaehlung.clone(), art)),
                );
            }
            Ok(v)
        }
        (PunktArt::Zaehlung { gruppe, vorschlag }, w) => {
            let z = match (wahl, w, vorschlag) {
                (Wahl::Ja, _, Some(v)) => v.as_str(),
                (_, Some(w), _) => w,
                _ => return Ok(Vec::new()),
            };
            if alle {
                Ok(vec![Aenderung::Zaehlung {
                    gruppe: gruppe.clone(),
                    vorher: ablage.regeln.zaehlung_je_gruppe.get(gruppe).cloned(),
                    nachher: Some(z.to_owned()),
                }])
            } else {
                Ok(jede(GemeintFeld::Zaehlung, z, AntwortArt::Bestaetigt))
            }
        }
        (PunktArt::Datum, Some(w)) => {
            let d = datum_lesen(w).ok_or_else(|| {
                trf!(
                    "„{w}“ ist kein Datum. Richtig wäre zum Beispiel „30.5.1809“ oder „1809“.",
                    "“{w}” is not a date. Correct would be, for example, “30 May 1809” or “1809”."
                )
            })?;
            Ok(jede(GemeintFeld::Datum, &d, AntwortArt::Ueberschrieben))
        }
        (PunktArt::Datum, None) if nein => abgelehnt(GemeintFeld::Datum),
        (PunktArt::Rolle(_), None) if nein || *wahl == Wahl::Ja => Ok(jede(
            GemeintFeld::Wohnt,
            if nein { "nein" } else { "ja" },
            AntwortArt::Bestaetigt,
        )),
        _ => Ok(Vec::new()),
    }
}
