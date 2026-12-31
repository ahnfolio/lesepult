//! Was `tools/list` nennt: Name, Beschreibung und Angaben jedes Werkzeugs. Die Beschreibungen
//! sind die einzige Hilfe, die eine KI bekommt.

use serde_json::{Value, json};

use super::{TREFFER_HOECHSTENS, abkuerzungen, aufbereiten, eintraege, merkzettel, seiten};

/// Die ganze Auszeichnung (`FORMAT.md`), soweit eine KI sie schreiben darf.
const TEXT_HILFE: &str = "Eine Zeile, buchstabengetreu. Tabulator zwischen Spalten. \
[?Wort] unsicher, [?] unlesbar, ⟨?⟩ für jedes Wort in Kurzschrift. \
_Wort_ unterstrichen, __Wort__ doppelt unterstrichen, [-Wort-] durchgestrichen, [alt→neu] überschrieben, \
[^Wort^] über der Zeile eingefügt, [vWortv] darunter eingefügt, (○Wort) eingekreist, [□Wort] umrahmt, \
{rot:Wort} rote Tinte, {blei:Wort} Bleistift. Eine gezeichnete Sammelklammer steht als } allein in ihrer Spalte.";

/// Die Namen der Werkzeuge zeigt das KI-Programm dem Menschen, daher auch auf Englisch.
pub fn liste(englisch: bool) -> Value {
    let projekt =
        json!({"type": "string", "description": "Name des Projekts aus projekte_auflisten"});
    let seite = json!({"type": "string", "description": "Seite, wie seiten_auflisten sie nennt, z. B. „Heft/S01.json“"});
    let fassung = json!({"type": "string", "description": "Fassung aus seite_lesen oder aus der letzten Antwort beim Schreiben"});
    let wunsch = json!({"type": "boolean", "description": "Vorhandenes ersetzen; nur auf ausdrücklichen Wunsch des Menschen"});
    let archiv =
        json!({"type": "string", "description": "Archiv oder Bibliothek, wo die Quelle liegt"});
    let signatur =
        json!({"type": "string", "description": "Signatur, Band oder Seitenangabe der Quelle"});
    let link = json!({"type": "string", "description": "Webadresse der Quelle, mit http:// oder https://"});
    let w = |name: &str, titel: (&str, &str), text: &str, felder: Value, noetig: Value| {
        let ersetzt = [
            "zeilen_schreiben",
            "eintraege_schreiben",
            "seite_einrichten",
            "felder_erkennen",
            "felder_schreiben",
            "zeilen_ordnen",
            "ersetzen",
        ]
        .contains(&name);
        let schreibt = ersetzt
            || name.ends_with("_vorschlagen")
            || [
                "beispiel_oeffnen",
                "seite_anlegen",
                "seite_ohne_foto_anlegen",
                "merkzettel_schreiben",
                "nachschlagewerk_schreiben",
                "abkuerzungen_festlegen",
            ]
            .contains(&name);
        json!({
            "name": name,
            "title": if englisch { titel.1 } else { titel.0 },
            "description": text,
            "inputSchema": {"type": "object", "properties": felder, "required": noetig, "additionalProperties": false},
            "annotations": {"readOnlyHint": !schreibt, "destructiveHint": ersetzt, "openWorldHint": false},
        })
    };
    json!([
        w(
            "projekte_auflisten",
            ("Projekte auflisten", "List projects"),
            "Nennt die Projekte, die Lesepult auf diesem Rechner kennt.",
            json!({}),
            json!([])
        ),
        w(
            "beispiel_oeffnen",
            ("Beispiel öffnen", "Open example"),
            "Legt ein erfundenes Projekt (das Dorf Haselbronn) zum Ausprobieren an und nennt seinen Namen. Gibt es die Kopie schon, bleibt sie, wie sie ist.",
            json!({}),
            json!([])
        ),
        w(
            "seiten_auflisten",
            ("Seiten auflisten", "List pages"),
            "Nennt alle Seiten eines Projekts mit Kopf, Stand (offen, bearbeitung, geprueft), Zeilenzahl und Zahl der unsicheren Stellen.",
            json!({"projekt": projekt}),
            json!(["projekt"])
        ),
        w(
            "seite_lesen",
            ("Seite lesen", "Read a page"),
            "Gibt die Abschrift einer Seite: je Zeile Nummer, Lage im Foto (Bruchteile: y von oben, x von links), Text; dazu Seitentyp, Drehung, Spaltenanfänge, Felder, offene Merkzettel und die Fassung, die jedes Schreiben braucht.",
            json!({"projekt": projekt, "seite": seite}),
            json!(["projekt", "seite"])
        ),
        w(
            "suchen",
            ("Suchen", "Search"),
            "Sucht einen Text in allen Abschriften eines Projekts, ohne Groß- und Kleinschreibung und ohne Auszeichnung. Alte Schreibweisen einzeln probieren.",
            json!({
                "projekt": projekt,
                "text": {"type": "string", "description": "Gesuchter Text"},
                "hoechstens": {"type": "integer", "minimum": 1, "maximum": TREFFER_HOECHSTENS, "description": "Höchstens so viele Treffer (sonst 50)"},
            }),
            json!(["projekt", "text"])
        ),
        w(
            "foto_ansehen",
            ("Foto ansehen", "View the photo"),
            "Zeigt das Foto einer Seite oder einen vergrößerten Ausschnitt und nennt die Fassung der Seite.",
            json!({
                "projekt": projekt,
                "seite": seite,
                "ausschnitt": {
                    "type": "array", "items": {"type": "number", "minimum": 0, "maximum": 1}, "minItems": 4, "maxItems": 4,
                    "description": "[links, oben, rechts, unten] als Bruchteile von Breite und Höhe; ohne Angabe die ganze Seite",
                },
            }),
            json!(["projekt", "seite"])
        ),
        w(
            "zeilen_schreiben",
            ("Zeilen eintragen", "Enter lines"),
            "Trägt entzifferten Text in leere Zeilen einer Seite ein. Zeilen mit Text bleiben, außer der Mensch verlangt im Gespräch ausdrücklich, sie zu ersetzen. Ist eine Angabe falsch, wird nichts geschrieben. Hat die Seite noch keine Zeilen, werden sie angelegt.",
            json!({
                "projekt": projekt,
                "seite": seite,
                "zeilen": {
                    "type": "array", "minItems": 1,
                    "items": {
                        "type": "object", "required": ["n"], "additionalProperties": false,
                        "properties": {
                            "n": {"type": "integer", "description": "Nummer der Zeile; auf einer Seite ohne Zeilen 1, 2, 3 …"},
                            "text": {"type": "string", "description": TEXT_HILFE},
                            "y": {"type": "number", "minimum": 0, "maximum": 1, "description": "Nur auf einer Seite ohne Zeilen: Mitte der Zeile, Bruchteil der Höhe"},
                            "x0": {"type": "number", "minimum": 0, "maximum": 1, "description": "Nur auf einer Seite ohne Zeilen: linker Rand der Schrift"},
                            "x1": {"type": "number", "minimum": 0, "maximum": 1, "description": "Nur auf einer Seite ohne Zeilen: rechter Rand der Schrift"},
                            "feld": {"type": "integer", "minimum": 1, "description": "Nur auf einer Seite ohne Zeilen: Nummer des Feldes; die Zeilen stehen Feld für Feld nacheinander"},
                            "unsicher": {
                                "type": "array",
                                "description": "Zu jeder Stelle [?…] der Zeile eine Angabe, in der Reihenfolge im Text",
                                "items": {"type": "object", "additionalProperties": false, "properties": {
                                    "lesarten": {"type": "array", "items": {"type": "string"}, "description": "Mögliche Lesungen, die wahrscheinlichste zuerst"},
                                    "grund": {"type": "string", "description": "Warum unsicher, höchstens 12 Wörter"},
                                }},
                            },
                        },
                    },
                },
                "ueberschreiben": {"type": "boolean", "description": "Vorhandenen Text ersetzen; nur auf ausdrücklichen Wunsch des Menschen"},
                "fassung": {"type": "string", "description": "Fassung aus seite_lesen oder aus der letzten Antwort von zeilen_schreiben"},
            }),
            json!(["projekt", "seite", "fassung", "zeilen"])
        ),
        w(
            "eintraege_lesen",
            ("Einträge lesen", "Read entries"),
            "Nennt die Einträge einer Seite (Taufen, Todesfälle, Trauungen …) mit Zeilen, Datum, Hausnummer und Personen; dazu die Fassung für eintraege_schreiben und, wenn das Projekt eigene Arten hat, deren Rollen, Felder und Listen. von_ki nennt, was noch kein Mensch bestätigt hat. ⟨?⟩ ist ungelesene Kurzschrift.",
            json!({"projekt": projekt, "seite": seite}),
            json!(["projekt", "seite"])
        ),
        w(
            "eintraege_schreiben",
            ("Einträge eintragen", "Enter entries"),
            "Legt Einträge an oder ergänzt leere Felder vorhandener, auch auf geprüften Seiten; der Text der Seite ändert sich nie. Erst wenn abgeschrieben ist. Ausgefülltes bleibt, außer der Mensch verlangt im Gespräch ausdrücklich, es zu ersetzen. Ist eine Angabe falsch, wird nichts geschrieben.",
            json!({
                "projekt": projekt,
                "seite": seite,
                "eintraege": {
                    "type": "array", "minItems": 1,
                    "items": {"type": "object", "properties": eintrag_felder(), "additionalProperties": false},
                },
                "ueberschreiben": {"type": "boolean", "description": "Ausgefüllte Felder ersetzen; nur auf ausdrücklichen Wunsch des Menschen"},
                "fassung": {"type": "string", "description": "Fassung aus eintraege_lesen, seite_lesen oder der letzten Antwort beim Schreiben"},
            }),
            json!(["projekt", "seite", "fassung", "eintraege"])
        ),
        w(
            "namen_nachschlagen",
            ("Namen nachschlagen", "Look up names"),
            "Nennt zu einem unsicher gelesenen und schon gespeicherten Familiennamen, wer in diesem Haus bekannt ist. Geht nur, wenn ein Mensch es für das Projekt eingeschaltet hat.",
            json!({"projekt": projekt, "seite": seite, "zeile": {"type": "integer", "description": "Nummer der Zeile"}}),
            json!(["projekt", "seite", "zeile"])
        ),
        w(
            "name_vorschlagen",
            ("Namen vorschlagen", "Suggest a name"),
            "Schlägt an einer unsicheren Stelle einen Namen aus namen_nachschlagen vor. Die Stelle bleibt unsicher, bis ein Mensch in „Prüfen“ entscheidet.",
            json!({
                "projekt": projekt,
                "seite": seite,
                "zeile": {"type": "integer", "description": "Nummer der Zeile"},
                "stelle": {"type": "integer", "minimum": 1, "description": "Nummer der Stelle aus namen_nachschlagen"},
                "name": {"type": "string", "description": "Einer der genannten Namen"},
                "grund": {"type": "string", "description": "Ein kurzer Satz: was auf dem Foto für diesen Namen spricht"},
                "fassung": {"type": "string", "description": "Fassung aus namen_nachschlagen"},
            }),
            json!([
                "projekt", "seite", "zeile", "stelle", "name", "grund", "fassung"
            ])
        ),
        w(
            "abkuerzungen_lesen",
            ("Abkürzungen lesen", "Read abbreviations"),
            "Nennt die offenen Abkürzungen aller Abschriften eines Projekts, die häufigsten zuerst: mögliche Bedeutungen, was ein Mensch abgelehnt hat und Beispiele mit Seite und Zeile. Geht auch ohne Einträge.",
            json!({
                "projekt": projekt,
                "alle": {"type": "boolean", "description": "Auch die nennen, deren Bedeutung feststeht"},
                "hoechstens": {"type": "integer", "minimum": 1, "maximum": abkuerzungen::HOECHSTENS, "description": "Höchstens so viele Abkürzungen (sonst 50)"},
            }),
            json!(["projekt"])
        ),
        w(
            "abkuerzungen_festlegen",
            ("Abkürzungen auflösen", "Resolve abbreviations"),
            "Sagt, was Abkürzungen im ganzen Projekt heißen. Die Abschrift bleibt, wie sie ist. Was sicher ist, gilt gleich und trägt „KI, ungeprüft“, bis ein Mensch es prüft; mit „unsicher“ zählt es erst nach der Prüfung. Was ein Mensch festgelegt oder abgelehnt hat, bleibt. Heißt eine Abkürzung nicht überall dasselbe, offen lassen. Ist eine Angabe falsch, wird nichts geschrieben.",
            json!({
                "projekt": projekt,
                "abkuerzungen": {
                    "type": "array", "minItems": 1,
                    "items": {
                        "type": "object", "required": ["kurz", "wert", "grund"], "additionalProperties": false,
                        "properties": {
                            "kurz": {"type": "string", "description": "Abkürzung, genau wie abkuerzungen_lesen sie nennt, mit Punkt"},
                            "wert": {"type": "string", "description": "Was sie heißt, ausgeschrieben"},
                            "grund": {"type": "string", "description": "Ein kurzer Satz für den Menschen, mit Seite und Zeile als Beleg"},
                            "unsicher": {"type": "boolean", "description": "true, wenn die Belege nicht reichen oder mehreres möglich ist"},
                        },
                    },
                },
            }),
            json!(["projekt", "abkuerzungen"])
        ),
        w(
            "aufbereiten_fragen",
            ("Offene Fragen zu Einträgen", "Open questions about entries"),
            "Nennt offene Fragen zu den Einträgen (in Lesepult „Eintragen“, „Fehlende Angaben“): fehlende Häuser und Daten, mehrdeutige Vornamen. Was eine Abkürzung überall heißt, besser mit abkuerzungen_festlegen. Je Frage die Stelle, was geschrieben steht und was nach den Regeln möglich ist.",
            json!({
                "projekt": projekt,
                "band": {"type": "string", "description": "Nur dieser Ordner, z. B. „V“"},
                "seite": seite,
                "hoechstens": {"type": "integer", "minimum": 1, "maximum": aufbereiten::FRAGEN_HOECHSTENS, "description": "Höchstens so viele Fragen (sonst 50)"},
            }),
            json!(["projekt"])
        ),
        w(
            "aufbereiten_vorschlagen",
            ("Offene Fragen beantworten", "Answer open questions"),
            "Beantwortet offene Fragen. Was sicher ist, gilt gleich und trägt „KI, ungeprüft“, bis ein Mensch es prüft. Bist du unsicher, „unsicher“ auf true setzen: Dann zählt es erst nach der Prüfung. Was ein Mensch entschieden hat, bleibt. Eine neue Antwort ersetzt deine alte zur selben Stelle. Ist eine Angabe falsch, wird nichts geschrieben.",
            json!({
                "projekt": projekt,
                "vorschlaege": {
                    "type": "array", "minItems": 1,
                    "items": {
                        "type": "object", "required": ["stelle", "geschrieben", "wert", "grund"], "additionalProperties": false,
                        "properties": {
                            "stelle": {"type": "string", "description": "Stelle, wie aufbereiten_fragen sie nennt"},
                            "geschrieben": {"type": "string", "description": "Was dort geschrieben steht, wie aufbereiten_fragen es nennt; leer, wenn nichts dasteht"},
                            "wert": {"type": "string", "description": "Was gemeint ist: der ganze Vorname, die Hausnummer, das Datum (1809-05-30, 1809-05 oder 1809) oder ja/nein"},
                            "grund": {"type": "string", "description": "Ein kurzer Satz für den Menschen, mit Seite und Zeile als Beleg"},
                            "unsicher": {"type": "boolean", "description": "true, wenn die Belege nicht reichen oder mehreres möglich ist"},
                        },
                    },
                },
            }),
            json!(["projekt", "vorschlaege"])
        ),
        w(
            "fotos_ohne_seite",
            ("Fotos ohne Seite", "Photos without a page"),
            "Nennt die Fotos im Fotoordner, zu denen es noch keine Seite gibt.",
            json!({"projekt": projekt}),
            json!(["projekt"])
        ),
        w(
            "seite_anlegen",
            ("Seite anlegen", "Create a page"),
            "Legt zu Fotos je eine neue Seite an, mit erkannten Feldern und leeren Zeilen. Vorhandene Seiten bleiben unverändert. Danach das Foto ansehen: Liegt es schief oder auf dem Kopf, erst seite_einrichten.",
            json!({
                "projekt": projekt,
                "fotos": {"type": "array", "minItems": 1, "maxItems": seiten::FOTOS_HOECHSTENS, "items": {"type": "string"}, "description": "Fotos, wie fotos_ohne_seite sie nennt"},
            }),
            json!(["projekt", "fotos"])
        ),
        w(
            "seite_ohne_foto_anlegen",
            ("Seite ohne Foto anlegen", "Create a page without a photo"),
            "Legt eine leere Seite ohne Foto an, etwa für eine Quelle, die nur online steht, und hält fest, woher sie stammt. Eine vorhandene Seite bleibt unverändert. Den Link ruft Lesepult nie selbst ab.",
            json!({
                "projekt": projekt,
                "name": {"type": "string", "description": "Name der Seite, etwa „Seite 12“ oder „Blatt 9r“"},
                "buch": {"type": "string", "description": "Buch oder Ordner im Projekt, in das die Seite gehört; ohne Angabe keines"},
                "archiv": archiv, "signatur": signatur, "link": link,
            }),
            json!(["projekt", "name"])
        ),
        w(
            "seite_einrichten",
            ("Seite einrichten", "Set up a page"),
            "Setzt Angaben der Seite. Nur was genannt ist, ändert sich; Ausgefülltes bleibt, außer der Mensch verlangt im Gespräch ausdrücklich, es zu ersetzen.",
            json!({
                "projekt": projekt,
                "seite": seite,
                "kopf": {"type": "string", "description": "Überschrift der Seite"},
                "seitentyp": {"type": "string", "description": "Kurze Bezeichnung für den Aufbau der Seite, wie auf den anderen Seiten des Projekts"},
                "archiv": archiv, "signatur": signatur, "link": link,
                "spalten": {"type": "array", "items": {"type": "number", "minimum": 0, "maximum": 1}, "description": "Spaltenanfänge als Bruchteile der Breite; der n-te Tabulator einer Zeile springt an den n-ten Anfang"},
                "drehung": {"type": "integer", "enum": [0, 90, 180, 270], "description": "Drehung des Originalfotos im Uhrzeigersinn, damit die Schrift aufrecht steht; alle Lagen drehen mit"},
                "zuschnitt": {"type": "array", "items": {"type": "number", "minimum": 0, "maximum": 1}, "minItems": 4, "maxItems": 4, "description": "[links, oben, rechts, unten] der eigentlichen Seite im Foto; nur darin wird erkannt"},
                "ueberschreiben": wunsch,
                "fassung": fassung,
            }),
            json!(["projekt", "seite", "fassung"])
        ),
        w(
            "felder_erkennen",
            ("Felder und Zeilen erkennen", "Detect fields and lines"),
            "Erkennt Felder (Blöcke, Spalten, Zellen) und Schriftzeilen im Foto. Ohne „uebernehmen“ nur eine Vorschau: das Foto mit eingezeichneten Feldern und Zeilen. Mit „uebernehmen“ gelten sie; vorhandener Text bleibt dabei immer erhalten.",
            json!({
                "projekt": projekt,
                "seite": seite,
                "uebernehmen": {"type": "boolean", "description": "Das Erkannte auf die Seite anwenden; vorher die Vorschau ansehen"},
                "ueberschreiben": wunsch,
                "fassung": {"type": "string", "description": "Nur mit „uebernehmen“ nötig: Fassung aus der Vorschau"},
            }),
            json!(["projekt", "seite"])
        ),
        w(
            "felder_schreiben",
            ("Felder festlegen", "Set the fields"),
            "Legt die Felder einer Seite und ihre Lesereihenfolge fest. Die Liste nennt alle Felder, die bleiben oder neu sind; die Zeilen folgen ihrem Feld.",
            json!({
                "projekt": projekt,
                "seite": seite,
                "felder": {
                    "type": "array", "minItems": 1,
                    "items": {"type": "object", "additionalProperties": false, "properties": {
                        "feld": {"type": "integer", "minimum": 1, "description": "Nummer eines vorhandenen Feldes aus seite_lesen; ohne sie ist es neu"},
                        "kasten": {"type": "array", "items": {"type": "number", "minimum": 0, "maximum": 1}, "minItems": 4, "maxItems": 4, "description": "[links, oben, rechts, unten]; bei vorhandenen nur, wenn sich die Lage ändert"},
                    }},
                    "description": "Felder in Lesereihenfolge",
                },
                "loeschen": {"type": "array", "items": {"type": "integer", "minimum": 1}, "description": "Nummern vorhandener Felder, die wegfallen; ihre Zeilen mit Text gehen ins Feld davor"},
                "ueberschreiben": wunsch,
                "fassung": fassung,
            }),
            json!(["projekt", "seite", "fassung", "felder"])
        ),
        w(
            "zeilen_ordnen",
            ("Zeilen ordnen", "Arrange lines"),
            "Fügt leere Zeilen ein, teilt, verbindet, verschiebt oder löscht Zeilen und setzt ihre Lage. Die Schritte gelten der Reihe nach, und jeder zählt mit den Nummern nach dem vorigen Schritt. Alles an Zeilen mit Text geht nur, wenn der Mensch es ausdrücklich verlangt.",
            json!({
                "projekt": projekt,
                "seite": seite,
                "schritte": {
                    "type": "array", "minItems": 1, "maxItems": 100,
                    "items": {"type": "object", "required": ["tun", "zeile"], "additionalProperties": false, "properties": {
                        "tun": {"type": "string", "enum": ["einfuegen", "teilen", "verbinden", "verschieben", "lage", "loeschen"], "description": "einfuegen: leere Zeile hinter „zeile“; verbinden: „zeile“ mit der nächsten; verschieben: „zeile“ hinter „hinter“"},
                        "zeile": {"type": "integer", "minimum": 0, "description": "Nummer der Zeile; beim Einfügen 0 für ganz oben"},
                        "ab": {"type": "string", "description": "Nur teilen: Text, mit dem die zweite Zeile beginnt; kommt in der Zeile genau einmal vor"},
                        "hinter": {"type": "integer", "minimum": 0, "description": "Nur verschieben: Nummer der Zeile, hinter die sie kommt; 0 für ganz oben"},
                        "y": {"type": "number", "minimum": 0, "maximum": 1, "description": "Mitte der Zeile (einfuegen, lage)"},
                        "x0": {"type": "number", "minimum": 0, "maximum": 1, "description": "Linker Rand (einfuegen, lage); beim Teilen der Anfang der zweiten Zeile"},
                        "x1": {"type": "number", "minimum": 0, "maximum": 1, "description": "Rechter Rand (einfuegen, lage)"},
                    }},
                },
                "ueberschreiben": wunsch,
                "fassung": fassung,
            }),
            json!(["projekt", "seite", "fassung", "schritte"])
        ),
        w(
            "ersetzen",
            ("Suchen und ersetzen", "Find and replace"),
            "Ersetzt ganze Wörter in den Abschriften. Erst ohne „fassung“ aufrufen: Dann kommt nur eine Vorschau mit allen Fundstellen und ihrer Fassung. Ersetzt wird erst mit dieser Fassung und „ueberschreiben“. Geprüfte Seiten und Zeilen mit Kurzschrift bleiben.",
            json!({
                "projekt": projekt,
                "alt": {"type": "string", "description": "Gesuchtes Wort, genau so geschrieben"},
                "neu": {"type": "string", "description": "Was stattdessen dastehen soll"},
                "seiten": {"type": "array", "items": {"type": "string"}, "description": "Nur diese Seiten; sonst das ganze Projekt"},
                "ueberschreiben": wunsch,
                "fassung": {"type": "string", "description": "Fassung aus der Vorschau"},
            }),
            json!(["projekt", "alt", "neu"])
        ),
        w(
            "merkzettel_lesen",
            ("Merkzettel lesen", "Read notes"),
            "Nennt die offenen Merkzettel: was dem Menschen oder der KI beim Abschreiben aufgefallen ist. Mit „seite“ nur die dieser Seite und die für das ganze Projekt. Vor der Arbeit lesen und beachten.",
            json!({
                "projekt": projekt,
                "seite": seite,
                "erledigte": {"type": "boolean", "description": "Auch erledigte nennen"},
            }),
            json!(["projekt"])
        ),
        w(
            "merkzettel_schreiben",
            ("Merkzettel schreiben", "Write notes"),
            "Hält eine Beobachtung oder eine Frage an den Menschen fest, oder ergänzt mit „zettel“ einen vorhandenen. Die Abschrift ändert sich nie, auch geprüfte Seiten dürfen Zettel haben. Hat ein Mensch den Zettel geschrieben, muss sein Text unverändert im neuen stehen; er entscheidet, ob die Ergänzung bleibt. Abhaken und löschen kann nur ein Mensch.",
            json!({
                "projekt": projekt,
                "text": {"type": "string", "maxLength": merkzettel::TEXT_HOECHSTENS, "description": "Kurz und verständlich, mit Seite und Zeile als Beleg. Beim Ergänzen der ganze neue Text"},
                "zettel": {"type": "string", "description": "Kennung aus merkzettel_lesen, um diesen zu ergänzen; dann ohne „seite“, „zeile“ und „wort“"},
                "seite": {"type": "string", "description": "Seite, zu der er gehört; ohne sie gilt er für das ganze Projekt"},
                "zeile": {"type": "integer", "description": "Nummer der Zeile, wenn er nur dazu gehört"},
                "wort": {"type": "string", "description": "Wort in dieser Zeile, genau so geschrieben, wenn er nur dazu gehört"},
            }),
            json!(["projekt", "text"])
        ),
        w(
            "nachschlagewerk_suchen",
            ("Im Nachschlagewerk suchen", "Search the reference work"),
            "Sucht Ausdrücke und Abkürzungen im Nachschlagewerk des Projekts und seiner Schreiber.",
            json!({"projekt": projekt, "wort": {"type": "string", "description": "Gesuchtes Wort; auch ein Teil davon"}}),
            json!(["projekt", "wort"])
        ),
        w(
            "nachschlagewerk_schreiben",
            ("Ins Nachschlagewerk eintragen", "Add to the reference work"),
            "Legt einen neuen Eintrag an, mit einer Fundstelle als Beleg. Vorhandene Einträge ändert nur ein Mensch.",
            json!({
                "projekt": projekt,
                "stichwort": {"type": "string", "description": "So wie es in der Zeile steht"},
                "bedeutung": {"type": "string", "description": "Was es heißt, kurz"},
                "art": {"type": "string", "enum": ["ausdruck", "abkuerzung"]},
                "schreibweisen": {"type": "array", "items": {"type": "string"}, "description": "Andere Schreibweisen aus den Abschriften"},
                "notiz": {"type": "string"},
                "schreiber": {"type": "string", "description": "Nur wenn es für einen Schreiber gilt: sein Name aus nachschlagewerk_suchen"},
                "seite": seite,
                "zeile": {"type": "integer", "description": "Nummer der Zeile, in der das Stichwort steht"},
            }),
            json!(["projekt", "stichwort", "bedeutung", "art", "seite", "zeile"])
        ),
    ])
}

/// Ein Eintrag für `eintraege_schreiben`.
fn eintrag_felder() -> Value {
    let text = |t: &str| json!({"type": "string", "description": t});
    let mut person = json!({"person": {"type": "integer", "minimum": 1, "description": "Nummer der vorhandenen Person; ohne sie kommt eine neue dazu"}});
    for f in eintraege::PERSON_FELDER {
        person[f] = text(match f {
            "rolle" => "z. B. verstorben, Täufling, Vater, Mutter, Bräutigam, Braut, Zeuge, Pate",
            "bezeichnung" => "z. B. Kind, Witwe",
            "vorname" | "name" => "So wie geschrieben, auch abgekürzt; [?Wort] unsicher",
            _ => "So wie geschrieben; [?Wort] unsicher",
        });
    }
    let werte = json!({"type": "object", "additionalProperties": {"type": "string"}, "description": "Eigene Felder der Art unter ihrem Namen aus eintraege_lesen, so wie geschrieben; Daten als 1809-05-30, 1809-05 oder 1809"});
    person["werte"] = werte.clone();
    person["folge"] = json!({"type": "string", "enum": ["gemeinsam", "danach"], "description": "Verhältnis zur Person davor, etwa bei zwei Besitzern"});
    let mut e = json!({
        "eintrag": {"type": "integer", "minimum": 1, "description": "Nummer des vorhandenen Eintrags aus eintraege_lesen; ohne sie wird ein neuer angelegt"},
        "art": {"type": "string", "description": "Taufe, Tod, Trauung, Konfirmation, Jahrtag, Statistik, Notiz oder Buchbeschreibung; hat das Projekt eigene Arten, eine aus eintraege_lesen"},
        "zeilen": {"type": "array", "items": {"type": "integer"}, "minItems": 1, "description": "Nummern der Zeilen, in denen der Eintrag steht"},
        "personen": {"type": "array", "items": {"type": "object", "properties": person, "additionalProperties": false}},
        "werte": werte,
        "listen": {"type": "object", "description": "Listen der Art, etwa Gebäude, unter ihrem Namen aus eintraege_lesen", "additionalProperties": {
            "type": "array", "items": {"type": "object", "additionalProperties": false, "required": ["werte"], "properties": {
                "zeile": {"type": "integer", "minimum": 1, "description": "Nummer der vorhandenen Zeile; ohne sie kommt eine neue dazu"},
                "werte": werte,
            }},
        }},
    });
    for f in eintraege::FELDER {
        e[f] = text(match f {
            "datum" => "So weit bekannt: 1809-05-30, 1809-05 oder 1809",
            "hausnummer" => "So wie geschrieben, ohne Klammern; Unsicheres weglassen",
            _ => "Ohne Klammern",
        });
    }
    e
}
