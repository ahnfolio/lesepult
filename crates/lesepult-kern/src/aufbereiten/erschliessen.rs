//! Fehlende Hausnummern aus anderen Einträgen derselben Familie erschließen. Immer nur eine
//! Vermutung, und nie die Grundlage einer weiteren.

use super::EintragOrt;
use super::fassung::{Aufbereitet, AufbereitetePerson};
use super::gemeint::{Gemeint, Sicherheit};
use super::haushalt::{Wohnt, ist_taeufling, ist_verstorben};
use super::namen::{Namensgruppe, gleicher_name};
use super::regelwerk::Regelwerk;
use super::zaehlung::jahr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hausfund {
    pub haus: String,
    pub zaehlung: String,
    pub orte: Vec<EintragOrt>,
    /// Nur Name und Vorname stimmen überein.
    pub schwach: bool,
}

/// Wert, auf den sich eine andere Regel stützen darf: entschieden, sicher gelesen, nicht
/// erschlossen und nicht mit der Namenshilfe gelesen.
pub(super) fn belegt(g: &Gemeint) -> Option<&str> {
    (g.sicherheit == Sicherheit::Klar && !g.unsicher && !g.vermutet && !g.namenshilfe)
        .then_some(g.wert.as_deref())
        .flatten()
}

/// Familienname und Vorname, wenn beide feststehen.
pub(super) fn voller_name(p: &AufbereitetePerson) -> Option<(&str, &str)> {
    Some((belegt(&p.name)?, belegt(&p.vorname)?))
}

pub fn beruf_gleich(a: &str, b: &str, regeln: &Regelwerk) -> bool {
    a == b
        || regeln
            .berufe_gleich
            .iter()
            .any(|g| g.iter().any(|x| x == a) && g.iter().any(|x| x == b))
}

/// Mutter zum Vater, Ehepartner zum Verstorbenen und umgekehrt.
pub(super) fn partner<'a>(
    e: &'a Aufbereitet,
    p: &AufbereitetePerson,
) -> Option<&'a AufbereitetePerson> {
    let gesucht: &[&str] = match p.geschrieben.rolle.to_lowercase().as_str() {
        "vater" => &["mutter"],
        "mutter" => &["vater"],
        r if ist_verstorben(r) => &["ehefrau", "ehemann", "witwe", "witwer"],
        "ehefrau" | "ehemann" | "witwe" | "witwer" => {
            return e
                .personen
                .iter()
                .find(|q| ist_verstorben(&q.geschrieben.rolle));
        }
        _ => return None,
    };
    e.personen
        .iter()
        .find(|q| gesucht.contains(&q.geschrieben.rolle.to_lowercase().as_str()))
}

/// `Some(true)`: derselbe Partner, `Some(false)`: ein anderer, `None`: nicht zu sagen.
pub(super) fn partner_gleich(
    a: Option<&AufbereitetePerson>,
    b: Option<&AufbereitetePerson>,
) -> Option<bool> {
    let (a, b) = (a?, b?);
    let vor = belegt(&a.vorname)? == belegt(&b.vorname)?;
    let nach = match (belegt(&a.name), belegt(&b.name)) {
        (Some(x), Some(y)) => x == y,
        _ => true,
    };
    Some(vor && nach)
}

pub(super) fn alt_jung(stand: &str) -> Option<bool> {
    let s = stand.to_lowercase();
    let hat = |l: &[&str]| {
        s.split(|c: char| !c.is_alphabetic())
            .any(|w| l.contains(&w))
    };
    if hat(&["alt", "alte", "älter", "ältere", "senior", "sen"]) {
        Some(true)
    } else if hat(&["jung", "junge", "jünger", "jüngere", "junior", "jun"]) {
        Some(false)
    } else {
        None
    }
}

/// Spricht etwas dagegen, dass `p` in `a` und `q` in `b` derselbe Mensch sind? Beruf und Haus
/// vergleicht der Aufrufer.
pub(super) fn widerspruch(
    (a, p): (&Aufbereitet, &AufbereitetePerson),
    (b, q): (&Aufbereitet, &AufbereitetePerson),
) -> Option<&'static str> {
    if partner_gleich(partner(a, p), partner(b, q)) == Some(false) {
        return Some("anderer Ehepartner");
    }
    let stand = |p: &AufbereitetePerson| alt_jung(&p.geschrieben.stand.text);
    if stand(p).zip(stand(q)).is_some_and(|(x, y)| x != y) {
        return Some("alt und jung");
    }
    let tot = |e: &Aufbereitet, p: &AufbereitetePerson| {
        e.geschrieben.art == "Tod" && ist_verstorben(&p.geschrieben.rolle)
    };
    let (da, db) = (a.datum.wert.as_deref(), b.datum.wert.as_deref());
    match (tot(a, p), tot(b, q)) {
        (true, true) => Some("zweimal gestorben"),
        (true, false) if da < db => Some("schon gestorben"),
        (false, true) if db < da => Some("schon gestorben"),
        _ => None,
    }
}

/// Die Person, an der die Familie zu erkennen ist: der Vater, sonst der einzige Erwachsene im
/// Haus.
pub(super) fn hauptperson(e: &Aufbereitet) -> Option<&AufbereitetePerson> {
    let mut im_haus = e
        .personen
        .iter()
        .filter(|p| p.wohnt == Wohnt::Ja && !ist_taeufling(&p.geschrieben.rolle));
    if let Some(v) = im_haus
        .clone()
        .find(|p| p.geschrieben.rolle.eq_ignore_ascii_case("vater"))
    {
        return Some(v);
    }
    let eine = im_haus.next()?;
    im_haus.next().is_none().then_some(eine)
}

/// Sucht das Haus zu `e` in `alle`; Namen einer Gruppe in `gruppen` gelten als gleich. Stimmt neben dem Namen auch Mutter oder Beruf überein, ist
/// der Fund stark; schwache kommen nur zurück, wenn es keine starken gibt. Mehrere Funde heißt:
/// nicht zu entscheiden.
pub fn haus_erschliessen(
    e: &Aufbereitet,
    alle: &[&Aufbereitet],
    regeln: &Regelwerk,
    gruppen: &[Namensgruppe],
) -> Vec<Hausfund> {
    let voll = |p| voller_name(p).map(|(n, v)| (gleicher_name(n, gruppen), v));
    let datum = e.datum.wert.as_deref();
    let (Some(p), Some(j)) = (hauptperson(e), jahr(datum)) else {
        return Vec::new();
    };
    let Some(name) = voll(p) else {
        return Vec::new();
    };
    let gilt = |zaehlung: &str| {
        regeln
            .zaehlungen
            .iter()
            .find(|z| z.name == zaehlung)
            .is_none_or(|z| z.von.is_none_or(|v| v <= j) && z.bis.is_none_or(|b| j <= b))
    };
    // (Datum, Haus, Zählung, Ort, stark)
    let mut funde: Vec<(&str, &str, &str, &EintragOrt, bool)> = Vec::new();
    for a in alle
        .iter()
        .filter(|a| a.geschrieben.ort != e.geschrieben.ort)
    {
        let Some(q) = hauptperson(a).filter(|q| voll(q) == Some(name)) else {
            continue;
        };
        let (Some(haus), Some(da)) = (belegt(&a.hausnummer), a.datum.wert.as_deref()) else {
            continue;
        };
        if a.zaehlung.sicherheit != Sicherheit::Klar
            || jahr(Some(da)).is_none_or(|x| x.abs_diff(j) > regeln.abstand_jahre)
            || widerspruch((e, p), (a, q)).is_some()
        {
            continue;
        }
        let beruf = belegt(&p.beruf)
            .zip(belegt(&q.beruf))
            .map(|(x, y)| beruf_gleich(x, y, regeln));
        let zaehlung = a.zaehlung.wert.as_deref().unwrap_or("");
        if beruf == Some(false) || !gilt(zaehlung) {
            continue;
        }
        let stark =
            beruf == Some(true) || partner_gleich(partner(e, p), partner(a, q)) == Some(true);
        funde.push((da, haus, zaehlung, &a.geschrieben.ort, stark));
    }
    if funde.iter().any(|f| f.4) {
        funde.retain(|f| f.4);
    }
    funde.sort_unstable();
    let haus = |f: &(&str, &str, &str, &EintragOrt, bool)| (f.1.to_owned(), f.2.to_owned());
    let d = datum.unwrap_or("");
    let davor = funde.iter().rfind(|f| f.0 < d).map(haus);
    let danach = funde.iter().find(|f| f.0 > d).map(haus);
    if let Some(h) = davor.filter(|h| Some(h) == danach.as_ref()) {
        funde.retain(|f| haus(f) == h);
    }
    let mut aus: Vec<Hausfund> = Vec::new();
    for (_, haus, zaehlung, ort, stark) in funde {
        match aus
            .iter_mut()
            .find(|h| h.haus == haus && h.zaehlung == zaehlung)
        {
            Some(h) => h.orte.push(ort.clone()),
            None => aus.push(Hausfund {
                haus: haus.into(),
                zaehlung: zaehlung.into(),
                orte: vec![ort.clone()],
                schwach: !stark,
            }),
        }
    }
    aus
}
