//! Prüft, wer dieselbe Person ist: von selbst, nach früheren Antworten und in der Hausgeschichte. Erfundene Daten.

mod aufbereiten_hilfe;

use aufbereiten_hilfe::*;
use lesepult_kern::aufbereiten::antworten::Ablage;
use lesepult_kern::aufbereiten::besitzer::{Besitzerbestand, aus_projektdatei};
use lesepult_kern::aufbereiten::fassung::{Fassung, berechnen};
use lesepult_kern::aufbereiten::regelwerk::{Genannt, Gruppenantwort, Hausverweis};
use lesepult_kern::aufbereiten::{EintragOrt, PersonOrt};
use serde_json::{Value, json};

const Z: &str = "Zählung 1796";

#[test]
fn personen_der_hausgeschichte() {
    let (_t, pfad) = hausgeschichte(
        &[
            Hp {
                vorname: "Peter",
                name: "Muster",
                ..Hp::default()
            },
            Hp {
                vorname: "Johann",
                name: "Muster",
                beruf: Some("Müller"),
                sterbejahr: Some(1830),
                vater: Some(1),
                genannt: &[
                    (Z, "87", "Brandkataster", (1801, 1817)),
                    (Z, "87", "Steuerliste", (1810, 1810)),
                ],
                ..Hp::default()
            },
            Hp {
                vorname: "Johann",
                name: "Muster",
                genannt: &[(Z, "23", "Steuerliste", (1810, 1810))],
                ..Hp::default()
            },
        ],
        &[(2, 3)],
    );
    let vorher = std::fs::read(&pfad).unwrap();
    let b = aus_projektdatei(&pfad).unwrap();
    assert_eq!(vorher, std::fs::read(&pfad).unwrap());
    let p = b.person(2).unwrap();
    assert_eq!(
        (p.vorname.as_str(), p.nachname.as_str(), p.beruf.as_deref()),
        ("Johann", "Muster", Some("Müller"))
    );
    assert_eq!((p.sterbejahr, p.vater), (Some(1830), Some(1)));
    let n: Vec<_> = p
        .nennungen
        .iter()
        .map(|n| {
            (
                n.zaehlung.as_str(),
                n.nummer.as_str(),
                n.quelle.as_str(),
                n.von,
                n.bis,
            )
        })
        .collect();
    assert_eq!(
        n,
        [
            (Z, "87", "Brandkataster", Some(1801), Some(1817)),
            (Z, "87", "Steuerliste", Some(1810), Some(1810)),
        ]
    );
    assert_eq!(p.nennungen[0].rolle, "Besitzer");
    // Auch wer in keinem Haus genannt ist, und die Kinder.
    assert_eq!(b.person(1).unwrap().kinder, [2]);
    assert_eq!(b.personen().count(), 3);
}

fn rechnen(e: Vec<Value>, a: &Ablage, b: Option<&Besitzerbestand>) -> Fassung {
    berechnen(&bestand(e), a, b, None)
}

fn nennung(eintrag: &str, geschrieben: &str) -> Genannt {
    Genannt {
        ort: PersonOrt {
            eintrag: EintragOrt {
                rel: SEITE.into(),
                id: eintrag.into(),
            },
            platz: 0,
            rolle: "Vater".into(),
        },
        geschrieben: geschrieben.into(),
    }
}

fn johann(datum: &str, haus: &str, beruf: &str) -> Value {
    taufe(datum, haus, "Johann", "Muster", beruf)
}

fn hp<'a>(
    beruf: Option<&'a str>,
    genannt: &'a [(&'a str, &'a str, &'a str, (i32, i32))],
) -> Hp<'a> {
    Hp {
        vorname: "Johann",
        name: "Muster",
        beruf,
        genannt,
        ..Hp::default()
    }
}

fn besitzer(p: &[Hp]) -> Besitzerbestand {
    let (_t, pfad) = hausgeschichte(p, &[]);
    aus_projektdatei(&pfad).unwrap()
}

fn verweis(id: i64, name: &str) -> Hausverweis {
    Hausverweis {
        id,
        name: name.into(),
        kennung: None,
        projekt: None,
    }
}

#[test]
fn fruehere_zuordnung_gilt() {
    let b = besitzer(&[
        hp(Some("Müller"), &[(Z, "87", "Kataster", (1801, 1817))]),
        hp(Some("Müller"), &[(Z, "90", "Kataster", (1801, 1817))]),
    ]);
    let e = vec![johann("1806", "87", "Müller")];
    // Von selbst wird niemand zugeordnet.
    let f = rechnen(e.clone(), &ablage(), Some(&b));
    assert_eq!(f.menschen[0].hausperson, None);
    let mut a = ablage();
    a.regeln.gruppen.push(Gruppenantwort::Zugeordnet {
        wer: vec![nennung("e-1", "Johann Muster")],
        person: verweis(1, "Johann Muster"),
    });
    let f = rechnen(e.clone(), &a, Some(&b));
    assert_eq!(f.menschen[0].hausperson, Some(1));
    // Heißt sie dort inzwischen anders, gilt die Antwort nicht mehr.
    let mut anders = a.clone();
    anders.regeln.gruppen = vec![Gruppenantwort::Zugeordnet {
        wer: vec![nennung("e-1", "Johann Muster")],
        person: verweis(1, "Peter Muster"),
    }];
    let f = rechnen(e.clone(), &anders, Some(&b));
    assert_eq!(f.menschen[0].hausperson, None);
    // Ohne die Datei bleibt die Zuordnung stehen.
    assert_eq!(rechnen(e, &a, None).menschen[0].hausperson, Some(1));
}

#[test]
fn derselben_person_zugeordnet_ist_einer() {
    let mut a = ablage();
    for e in ["e-1", "e-2"] {
        a.regeln.gruppen.push(Gruppenantwort::Zugeordnet {
            wer: vec![nennung(e, "Johann Muster")],
            person: verweis(1, "Johann Muster"),
        });
    }
    let e = vec![johann("1806", "87", "Müller"), johann("1808", "23", "")];
    let f = rechnen(e, &a, None);
    assert_eq!(f.menschen.len(), 1);
    assert!(!f.menschen[0].automatisch);
}

#[test]
fn abgelehnt_bleibt_gemerkt() {
    let b = besitzer(&[hp(None, &[(Z, "87", "Kataster", (1801, 1817))])]);
    let mut a = ablage();
    a.regeln.gruppen.push(Gruppenantwort::NichtZugeordnet {
        wer: vec![nennung("e-1", "Johann Muster")],
        person: verweis(1, "Johann Muster"),
    });
    let e = vec![
        johann("1806", "87", "Müller"),
        johann("1808", "87", "Müller"),
    ];
    let f = rechnen(e, &a, Some(&b));
    assert_eq!(f.menschen[0].nicht, [1]);
}

#[test]
fn antwort_gilt_nur_fuer_geschriebenes() {
    let zusammen = |zweiter: &str| {
        let mut a = ablage();
        a.regeln.gruppen.push(Gruppenantwort::Zusammen {
            wer: vec![nennung("e-1", "Johann Muster"), nennung("e-2", zweiter)],
            vorname: Some("Johann".into()),
            name: Some("Muster".into()),
        });
        let e = vec![
            johann("1806", "87", "Müller"),
            johann("1808", "23", "Schmied"),
        ];
        rechnen(e, &a, None)
    };
    let f = zusammen("Johann Muster");
    assert_eq!((f.menschen.len(), f.menschen[0].nennungen.len()), (1, 2));
    let f = zusammen("Joh. Muster");
    assert_eq!(f.menschen.len(), 2);
}

#[test]
fn gruppen_hin_und_zurueck() {
    let g = vec![
        Gruppenantwort::Zusammen {
            wer: vec![nennung("e-1", "Joh. Muster")],
            vorname: Some("Johann".into()),
            name: Some("Muster".into()),
        },
        Gruppenantwort::Getrennt(vec![vec![nennung("e-1", "a")], vec![nennung("e-2", "b")]]),
        Gruppenantwort::NichtZugeordnet {
            wer: vec![nennung("e-1", "a")],
            person: verweis(3, "Johann Muster"),
        },
    ];
    let v = serde_json::to_value(&g).unwrap();
    assert_eq!(
        v[0]["zusammen"]["wer"][0],
        json!({"eintrag": {"rel": SEITE, "id": "e-1"}, "platz": 0, "rolle": "Vater",
            "geschrieben": "Joh. Muster"})
    );
    assert_eq!(serde_json::from_value::<Vec<Gruppenantwort>>(v).unwrap(), g);
}

/// Zu wem führt eine Antwort „ist Person 1, Johann Muster“ mit Kennung `k1`, nachdem `sql` die
/// Hausgeschichte geändert hat?
fn wiedergefunden(verweis: Value, sql: &str) -> (Option<i64>, Vec<i64>) {
    let da: &[_] = &[(Z, "87", "Brandkataster", (1801, 1817))];
    let (_t, pfad) = hausgeschichte(&[hp(Some("Müller"), da), hp(Some("Müller"), da)], &[]);
    auf_schema_6(&pfad).execute_batch(sql).unwrap();
    let b = aus_projektdatei(&pfad).unwrap();
    let wer = json!([{"eintrag": {"rel": SEITE, "id": "e-1"}, "platz": 0, "rolle": "Vater",
        "geschrieben": "Johann Muster"}]);
    let fuer = |art: &str| {
        let mut a = ablage();
        let g = json!({ art: {"wer": wer, "person": verweis} });
        a.regeln.gruppen.push(serde_json::from_value(g).unwrap());
        let m = rechnen(vec![johann("1806", "87", "Müller")], &a, Some(&b)).menschen;
        m[0].clone()
    };
    (
        fuer("zugeordnet").hausperson,
        fuer("nicht_zugeordnet").nicht,
    )
}

fn mit_kennung() -> Value {
    json!({"id": 1, "name": "Johann Muster", "kennung": "k1", "projekt": "projekt"})
}

#[test]
fn kennung_findet_die_person_wieder() {
    let eins = |sql: &str| wiedergefunden(mit_kennung(), sql);
    assert_eq!(eins(""), (Some(1), vec![1]));
    // Die Nummer gehört jetzt jemand anderem.
    let umnummeriert =
        "UPDATE persons SET id = 9 WHERE id = 1; UPDATE persons SET id = 1 WHERE id = 2;";
    assert_eq!(eins(umnummeriert), (Some(9), vec![9]));
    // In Person 2 aufgegangen.
    let zusammen = "DELETE FROM persons WHERE id = 1;
        INSERT INTO personen_verlauf VALUES ('k1', 2, 'zusammen');";
    assert_eq!(eins(zusammen), (Some(2), vec![2]));
    // Etwas anders geschrieben ist noch derselbe.
    assert_eq!(
        eins("UPDATE persons SET nachname = 'Musster' WHERE id = 1").0,
        Some(1)
    );
}

#[test]
fn unklare_kennung_gilt_nicht() {
    let nichts = (None, vec![]);
    for sql in [
        // geteilt
        "INSERT INTO personen_verlauf VALUES ('k1', 2, 'abgeteilt')",
        // gelöscht, und die Nummer ist neu vergeben
        "DELETE FROM persons WHERE id = 1; UPDATE persons SET id = 1 WHERE id = 2",
        // heißt ganz anders
        "UPDATE persons SET nachname = 'Beispiel' WHERE id = 1",
        // andere Projektdatei
        "UPDATE projekt_angaben SET kennung = 'andere'",
    ] {
        assert_eq!(wiedergefunden(mit_kennung(), sql), nichts, "{sql}");
    }
    // Antworten aus der Zeit vor den Kennungen gelten nach Nummer und Name.
    let alt = json!({"id": 1, "name": "Johann Muster"});
    assert_eq!(wiedergefunden(alt, ""), (Some(1), vec![1]));
}

/// Wobei die KI oder ein Mensch in der Hausgeschichte unsicher war, zählt erst nach der Prüfung.
#[test]
fn unsicheres_ist_kein_beleg() {
    let (_t, pfad) = hausgeschichte(
        &[
            Hp {
                vorname: "Peter",
                name: "Muster",
                genannt: &[
                    (Z, "12", "Kataster", (1801, 1801)),
                    (Z, "13", "Steuerliste", (1820, 1820)),
                ],
                ..Hp::default()
            },
            // Nur durch die KI bekannt.
            Hp {
                vorname: "Johann",
                name: "Beispiel",
                vater: Some(1),
                genannt: &[(Z, "12", "Steuerliste", (1820, 1820))],
                ..Hp::default()
            },
            // Nirgends in einem Haus genannt.
            Hp {
                vorname: "Eva",
                name: "Ahorner",
                ..Hp::default()
            },
        ],
        &[],
    );
    let c = auf_schema_7(&pfad);
    let lesen = || aus_projektdatei(&pfad).unwrap();
    let alles = lesen();
    assert_eq!(alles.personen().count(), 3);

    von_ki(&c, "Steuerliste", "pruefen");
    let b = lesen();
    let ids: Vec<i64> = b.personen().map(|p| p.id).collect();
    assert_eq!(ids, [1, 3]);
    let peter = b.person(1).unwrap();
    assert_eq!(peter.zeit(), Some((1801, 1801)));
    assert_eq!(peter.nennungen.len(), 1);
    assert!(peter.kinder.is_empty());
    assert_eq!(b.namen(Z, "12").len(), 1);
    assert!(b.namen(Z, "13").is_empty());

    // Sicher eingetragen gilt sofort, mit einem weiteren Grund noch nicht.
    let grund = |g: &str| {
        c.execute("UPDATE citations SET pruefgrund = ?1", [g])
            .unwrap();
        lesen()
    };
    assert_eq!(grund("von KI eingetragen"), alles);
    assert_eq!(grund("von KI eingetragen; Datum unsicher"), b);

    // Bestätigt: wie jede andere.
    von_ki(&c, "Steuerliste", "ok");
    assert_eq!(lesen(), alles);

    // War ein Mensch unsicher, ist es ebenso wenig ein Beleg.
    von_ki(&c, "Steuerliste", "pruefen");
    c.execute_batch("UPDATE citations SET durchgang_id = NULL")
        .unwrap();
    assert_eq!(lesen(), b);
    assert_eq!(grund("von KI eingetragen"), b);
}

/// Dieselbe Nennung aus einer geprüften und einer unbestätigten Quelle, dazu eine ganz ohne.
#[test]
fn nennung_mit_beiden_belegen_bleibt() {
    let genannt = [
        (Z, "12", "Kataster", (1801, 1801)),
        (Z, "13", "Steuerliste", (1820, 1820)),
    ];
    let (_t, pfad) = hausgeschichte(
        &[Hp {
            vorname: "Peter",
            name: "Muster",
            genannt: &genannt,
            ..Hp::default()
        }],
        &[],
    );
    let c = auf_schema_7(&pfad);
    von_ki(&c, "Steuerliste", "pruefen");
    // Beide Fundstellen an der ersten Nennung, keine an der zweiten.
    c.execute_batch("UPDATE event_citations SET event_id = 1")
        .unwrap();
    let b = aus_projektdatei(&pfad).unwrap();
    let quellen: Vec<(&str, &str)> = (b.person(1).unwrap().nennungen.iter())
        .map(|n| (n.nummer.as_str(), n.quelle.as_str()))
        .collect();
    assert_eq!(quellen.len(), 2);
    assert!(quellen.contains(&("12", "Kataster")) && quellen.contains(&("13", "")));
    assert_eq!(b.namen(Z, "12").len(), 1);
}

/// Was die Hausgeschichte aus dem Lesepult übernommen hat, bestätigt hier nichts: Eine Lesung
/// stützte sich sonst auf sich selbst.
#[test]
fn uebernommenes_aus_dem_lesepult_ist_kein_beleg() {
    let (_t, pfad) = hausgeschichte(
        &[
            // In beidem genannt: gilt mit dem Kataster weiter.
            Hp {
                vorname: "Peter",
                name: "Muster",
                vater: Some(3),
                genannt: &[
                    (Z, "12", "Kataster", (1801, 1801)),
                    (Z, "13", "Band V", (1820, 1820)),
                ],
                ..Hp::default()
            },
            // Nur aus dem Lesepult bekannt.
            Hp {
                vorname: "Johann",
                name: "Beispiel",
                vater: Some(1),
                genannt: &[(Z, "12", "Band V", (1820, 1820))],
                ..Hp::default()
            },
            Hp {
                vorname: "Georg",
                name: "Muster",
                genannt: &[(Z, "12", "Kataster", (1780, 1780))],
                ..Hp::default()
            },
        ],
        &[],
    );
    let c = auf_schema_8(&pfad);
    let lesen = || aus_projektdatei(&pfad).unwrap();
    assert_eq!(lesen().personen().count(), 3);

    aus_lesepult(&c, "Band V");
    let b = lesen();
    let ids: Vec<i64> = b.personen().map(|p| p.id).collect();
    assert_eq!(ids, [1, 3]);
    let peter = b.person(1).unwrap();
    assert_eq!(peter.zeit(), Some((1801, 1801)));
    assert!(peter.kinder.is_empty());
    assert!(b.namen(Z, "13").is_empty());
    // Den Vater kannte die Hausgeschichte schon.
    assert_eq!(peter.vater, Some(3));
    assert_eq!(b.person(3).unwrap().kinder, [1]);

    // Den Vater hat erst das Einlesen eingetragen.
    c.execute_batch(
        "UPDATE lesepult_nennungen SET vater_gesetzt = 1
         WHERE event_id IN (SELECT id FROM events WHERE person_id = 1)",
    )
    .unwrap();
    let b = lesen();
    assert_eq!(b.person(1).unwrap().vater, None);
    assert!(b.person(3).unwrap().kinder.is_empty());

    // Ungeprüftes der KI zählt weiterhin nicht.
    von_ki(&c, "Kataster", "pruefen");
    assert_eq!(lesen().personen().count(), 0);
}
