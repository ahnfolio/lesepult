//! Gespeicherte und errechnete deutsche Wörter in der Sprache der Oberfläche zeigen.
//!
//! Arten, Rollen, Regelnamen und Gründe stehen deutsch in den Dateien und gehen so auch in die
//! Übergabe; das Programm erkennt sie am Wortlaut. Übersetzt werden sie deshalb erst hier, beim
//! Anzeigen. Was nicht bekannt ist (eigene Wörter, Text der Quelle), bleibt, wie es ist.

use lesepult_kern::aufbereiten::gemeint::Grund;
use sprache::Wort;

const ARTEN: [Wort; 8] = [
    Wort::neu("Taufe", "Baptism"),
    Wort::neu("Tod", "Death"),
    Wort::neu("Trauung", "Marriage"),
    Wort::neu("Konfirmation", "Confirmation"),
    Wort::neu("Jahrtag", "Anniversary mass"),
    Wort::neu("Statistik", "Statistics"),
    Wort::neu("Notiz", "Note"),
    Wort::neu("Buchbeschreibung", "Book description"),
];

/// Rollen der Abschrift, danach die der Hausgeschichte.
const ROLLEN: [Wort; 30] = [
    Wort::neu("verstorben", "Deceased"),
    Wort::neu("Täufling", "Baptized child"),
    Wort::neu("Kind", "Child"),
    Wort::neu("Vater", "Father"),
    Wort::neu("Mutter", "Mother"),
    Wort::neu("Ehemann", "Husband"),
    Wort::neu("Ehefrau", "Wife"),
    Wort::neu("Witwer", "Widower"),
    Wort::neu("Witwe", "Widow"),
    Wort::neu("Bräutigam", "Groom"),
    Wort::neu("Braut", "Bride"),
    Wort::neu("Vater des Bräutigams", "Father of the groom"),
    Wort::neu("Mutter des Bräutigams", "Mother of the groom"),
    Wort::neu("Vater der Braut", "Father of the bride"),
    Wort::neu("Mutter der Braut", "Mother of the bride"),
    Wort::neu("Zeuge", "Witness"),
    Wort::neu("Zeugin", "Witness"),
    Wort::neu("Pate", "Godfather"),
    Wort::neu("Patin", "Godmother"),
    Wort::neu("Taufender", "Baptizer"),
    Wort::neu("Besitzer", "Owner"),
    Wort::neu("Eintritt", "Entry"),
    Wort::neu("Austritt", "Departure"),
    Wort::neu("Bewohner", "Resident"),
    Wort::neu("Heirat", "Marriage"),
    Wort::neu("Genannt", "Named"),
    Wort::neu("Bürger", "Citizen"),
    Wort::neu("Ehepartner", "Spouse"),
    Wort::neu("Urkunde", "Deed"),
    Wort::neu("Attest", "Certificate"),
];

/// Zeilen im Vergleich zweier Personen (`Vergleich::felder`), danach die übrigen Felder und Listen
/// der mitgelieferten Eintragsarten.
const FELDER: [Wort; 25] = [
    Wort::neu("Name", "Name"),
    Wort::neu("Haus", "House"),
    Wort::neu("Beruf", "Occupation"),
    Wort::neu("Ehefrau", "Wife"),
    Wort::neu("Ehemann", "Husband"),
    Wort::neu("Genannt", "Named"),
    Wort::neu("Familie", "Family"),
    Wort::neu("Vorname", "First name"),
    Wort::neu("Rolle", "Role"),
    Wort::neu("Zeilen", "Lines"),
    Wort::neu("Bemerkung", "Remark"),
    Wort::neu("Zur Person davor", "To the person before"),
    Wort::neu("Datum", "Date"),
    Wort::neu("Alter", "Age"),
    Wort::neu("Ursache", "Cause"),
    Wort::neu("Bezeichnung", "Description"),
    Wort::neu("Stand", "Status"),
    Wort::neu("Herkunft", "Origin"),
    Wort::neu("Geboren", "Born"),
    Wort::neu("Hausnummer", "House number"),
    Wort::neu("Jahr", "Year"),
    Wort::neu("Zusatz", "Suffix"),
    Wort::neu("Gebäude", "Building"),
    Wort::neu("Anschlag", "Value"),
    Wort::neu("Abgang", "Removed"),
];

/// Regeln, die Lesepult mitbringt.
const REGELN: [Wort; 3] = [
    Wort::neu("Nichts widerspricht", "Nothing contradicts"),
    Wort::neu("Umgezogen", "Moved"),
    Wort::neu("Gleiches Haus", "Same house"),
];

const GRUENDE: [Wort; 27] = [
    Wort::neu("wie geschrieben", "as written"),
    Wort::neu("Abkürzung", "abbreviation"),
    Wort::neu("aus der Zeile darüber", "from the line above"),
    Wort::neu("weibliche Form", "female form"),
    Wort::neu("Nachname des Vaters", "father’s last name"),
    Wort::neu("von euch entschieden", "decided by you"),
    Wort::neu("Kurzschrift, noch nicht gelesen", "shorthand, not read yet"),
    Wort::neu("kein Datum", "not a date"),
    Wort::neu("keine Hausnummer", "not a house number"),
    Wort::neu("nicht lesbar", "not legible"),
    Wort::neu("Zählung offen", "numbering open"),
    Wort::neu(
        "„〃“, im Eintrag davor steht nichts",
        "“〃”, the entry before says nothing",
    ),
    Wort::neu(
        "„〃“ passt nicht zum Eintrag davor",
        "“〃” does not fit the entry before",
    ),
    Wort::neu("„alt“ und „jung“", "“old” and “young”"),
    Wort::neu("alt und jung", "old and young"),
    Wort::neu("anderer Beruf", "different occupation"),
    Wort::neu("anderes Haus", "different house"),
    Wort::neu("anderer Ehemann", "different husband"),
    Wort::neu("andere Ehefrau", "different wife"),
    Wort::neu("anderer Ehepartner", "different spouse"),
    Wort::neu("zweimal gestorben", "died twice"),
    Wort::neu("schon gestorben", "already dead"),
    Wort::neu("andere Schreibweise", "different spelling"),
    Wort::neu("Haus fehlt", "house missing"),
    Wort::neu("Beruf fehlt", "occupation missing"),
    Wort::neu("Datum fehlt", "date missing"),
    Wort::neu("mehrere kommen in Frage", "several are possible"),
];

fn finden<'a>(liste: &[Wort], w: &'a str) -> &'a str {
    liste.iter().find(|x| x.de == w).map_or(w, |x| x.t())
}

/// Die Art eines Eintrags, zum Lesen.
pub fn art(w: &str) -> &str {
    finden(&ARTEN, w)
}

/// Die Rolle einer Person, zum Lesen (nicht für Eingabefelder).
pub fn rolle(w: &str) -> &str {
    finden(&ROLLEN, w)
}

/// Die Rolle mitten im Satz: „der Vater“, englisch “the father”.
pub fn rolle_im_satz(w: &str) -> String {
    let r = rolle(w);
    if r == w {
        w.to_owned()
    } else {
        r.to_lowercase()
    }
}

pub fn feld(w: &str) -> &str {
    finden(&FELDER, w)
}

pub fn regel(w: &str) -> &str {
    finden(&REGELN, w)
}

/// „Kind Muster (ohne Vornamen)“, wenn ein Kind nur nach dem Vater heißt.
pub fn person(name: &str) -> String {
    if !sprache::englisch() {
        return name.to_owned();
    }
    if name == "Kind (ohne Namen)" {
        return "Child (no name)".into();
    }
    name.strip_prefix("Kind ")
        .and_then(|n| n.strip_suffix(" (ohne Vornamen)"))
        .map_or_else(|| name.to_owned(), |n| format!("Child {n} (no first name)"))
}

pub fn grund(g: &Grund) -> String {
    grund_text(&g.als_text())
}

/// Ein Grund, wie ihn der Kern schreibt.
pub fn grund_text(g: &str) -> String {
    let bekannt = finden(&GRUENDE, g);
    if !sprache::englisch() || bekannt != g {
        return bekannt.to_owned();
    }
    let zwischen = |vor: &str, nach: &str| g.strip_prefix(vor)?.strip_suffix(nach);
    if let Some(v) = zwischen("„〃“, im Eintrag davor steht „", "“") {
        return format!("“〃”, the entry before says “{v}”");
    }
    if let Some(v) = zwischen("„〃“ passt nicht, im Eintrag davor steht „", "“") {
        return format!("“〃” does not fit, the entry before says “{v}”");
    }
    if let Some(j) = zwischen("über ", " Jahre auseinander") {
        return format!("more than {j} years apart");
    }
    if let Some(j) = zwischen("", " Jahre auseinander") {
        return format!("{j} years apart");
    }
    if let Some(n) = zwischen("", " weitere Einträge der Familie") {
        return format!("{n} more entries of the family");
    }
    if let Some(k) = zwischen("Abkürzung „", "“ unbekannt") {
        return format!("abbreviation “{k}” unknown");
    }
    if let Some((k, w)) = zwischen("„", " sein").and_then(|m| m.split_once("“ kann ")) {
        return format!("“{k}” can be {}", w.replace(" oder ", " or "));
    }
    if let Some((x, y)) =
        zwischen("Namen passen bei ", " Häusern").and_then(|m| m.split_once(" von "))
    {
        return format!("names match for {x} of {y} houses");
    }
    if let Some((n, s)) = zwischen("", "“").and_then(|m| m.split_once("× „")) {
        return format!("{n}× “{s}”");
    }
    g.to_owned()
}
