//! „Einträge aufbereiten“ auf Englisch: gezeigte Wörter und Datumseingabe. In einer eigenen
//! Datei und in einem Test, weil die Sprache für das ganze Programm gilt.

use lesepult_app::aufbereiten::anzeige::{art, feld, grund_text, person, regel, rolle};
use lesepult_app::aufbereiten::fragen::{datum_lang, datum_lesen};
use sprache::Sprache;

#[test]
fn gezeigt_wird_englisch_gespeichert_deutsch() {
    assert_eq!(rolle("Vater"), "Vater");
    assert_eq!(grund_text("anderer Beruf"), "anderer Beruf");
    assert_eq!(datum_lang("1809-05-30"), "30. Mai 1809");
    assert_eq!(datum_lesen("30 May 1809").as_deref(), Some("1809-05-30"));

    sprache::setzen(Sprache::Englisch);
    assert_eq!(art("Taufe"), "Baptism");
    assert_eq!(rolle("Vater"), "Father");
    assert_eq!(rolle("Kirchenpfleger"), "Kirchenpfleger");
    assert_eq!(feld("Beruf"), "Occupation");
    assert_eq!(regel("Umgezogen"), "Moved");
    assert_eq!(regel("Meine Regel"), "Meine Regel");
    assert_eq!(
        person("Kind Muster (ohne Vornamen)"),
        "Child Muster (no first name)"
    );
    assert_eq!(person("Anna Muster"), "Anna Muster");
    for (de, en) in [
        ("anderer Beruf", "different occupation"),
        ("über 25 Jahre auseinander", "more than 25 years apart"),
        ("12 Jahre auseinander", "12 years apart"),
        (
            "„〃“, im Eintrag davor steht „Häcker“",
            "“〃”, the entry before says “Häcker”",
        ),
        (
            "„Chr.“ kann Christian oder Christoph sein",
            "“Chr.” can be Christian or Christoph",
        ),
        (
            "Namen passen bei 3 von 4 Häusern",
            "names match for 3 of 4 houses",
        ),
        ("3× „Müller“", "3× “Müller”"),
        ("eigener Text", "eigener Text"),
    ] {
        assert_eq!(grund_text(de), en);
    }

    assert_eq!(datum_lang("1809-05-30"), "30 May 1809");
    assert_eq!(datum_lang("1809-05"), "May 1809");
    for (text, iso) in [
        ("30 May 1809", "1809-05-30"),
        ("30. Mai 1809", "1809-05-30"),
        ("Oct 1809", "1809-10"),
        ("Dezember 1809", "1809-12"),
        ("12.1809", "1809-12"),
        ("30.5.1809", "1809-05-30"),
    ] {
        assert_eq!(datum_lesen(text).as_deref(), Some(iso), "{text}");
    }
    sprache::setzen(Sprache::Deutsch);
}
