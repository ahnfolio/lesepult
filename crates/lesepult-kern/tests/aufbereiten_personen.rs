//! Prüft den Vergleich der Personen, auch mit der Hausgeschichte. Erfundene Daten.

mod aufbereiten_hilfe;

use aufbereiten_hilfe::*;
use lesepult_kern::aufbereiten::antworten::Ablage;
use lesepult_kern::aufbereiten::besitzer::{Besitzerbestand, aus_projektdatei};
use lesepult_kern::aufbereiten::fassung::{Fassung, berechnen};
use lesepult_kern::aufbereiten::namen::{Namensvergleich, personen_vergleichen};
use lesepult_kern::aufbereiten::regelwerk::{Genannt, Gruppenantwort, Hausverweis};
use lesepult_kern::aufbereiten::vergleich::FallArt;
use lesepult_kern::aufbereiten::{EintragOrt, PersonOrt};
use serde_json::{Value, json};

const Z: &str = "Zählung 1796";

#[test]
fn namenspaare() {
    let mut n = 0;
    for z in include_str!("daten/namenspaare.tsv").lines() {
        if z.starts_with('#') {
            continue;
        }
        let t: Vec<&str> = z.split('\t').collect();
        let soll = match t[4] {
            "gleich" => Namensvergleich::Gleich,
            "aehnlich" => Namensvergleich::Aehnlich,
            "anders" => Namensvergleich::Anders,
            x => panic!("{x}"),
        };
        assert_eq!(
            personen_vergleichen((t[0], t[1]), (t[2], t[3])),
            soll,
            "{z}"
        );
        assert_eq!(
            personen_vergleichen((t[2], t[3]), (t[0], t[1])),
            soll,
            "umgekehrt: {z}"
        );
        n += 1;
    }
    assert!(n > 15);
}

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
    assert!(b.verschieden(3, 2) && b.verschieden(1, 2) && !b.verschieden(1, 3));
}

fn rechnen(e: Vec<Value>, a: &Ablage, b: Option<&Besitzerbestand>) -> Fassung {
    berechnen(&bestand(e), a, b, None)
}

/// Fälle einer Art: je Mensch die ids seiner Einträge.
fn faelle(f: &Fassung, art: FallArt) -> Vec<Vec<Vec<&str>>> {
    f.faelle
        .iter()
        .filter(|x| x.art == art)
        .map(|x| {
            x.menschen
                .iter()
                .map(|&m| {
                    f.menschen[m]
                        .nennungen
                        .iter()
                        .map(|n| n.eintrag.id.as_str())
                        .collect()
                })
                .collect()
        })
        .collect()
}

fn offen(f: &Fassung) -> Vec<Vec<Vec<&str>>> {
    faelle(f, FallArt::Vergleichen)
}

fn verschieden(f: &Fassung) -> Vec<Vec<Vec<&str>>> {
    faelle(f, FallArt::Verschieden)
}

fn erledigt(f: &Fassung) -> Vec<Vec<Vec<&str>>> {
    faelle(f, FallArt::Erledigt)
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

fn mit_frau(mut e: Value, vorname: &str) -> Value {
    mutter(&mut e, vorname);
    e
}

fn johann(datum: &str, haus: &str, beruf: &str) -> Value {
    taufe(datum, haus, "Johann", "Muster", beruf)
}

#[test]
fn anderes_haus_gleiche_frau_fragt() {
    let f = rechnen(
        vec![
            mit_frau(johann("1806", "87", "Müller"), "Eva"),
            mit_frau(johann("1808", "23", "Schmied"), "Eva"),
        ],
        &ablage(),
        None,
    );
    assert_eq!(offen(&f), [[["e-1"], ["e-2"]]]);
    assert!(verschieden(&f).is_empty());
    let g = &f.faelle[0].gruende;
    assert_eq!(g, &["anderer Beruf", "anderes Haus"]);
}

#[test]
fn gleicher_name_anderer_beruf_verschieden() {
    let f = rechnen(
        vec![
            mit_frau(johann("1806", "87", "Müller"), "Barbara"),
            mit_frau(johann("1807", "23", "Schmied"), "Margaretha"),
            mit_frau(johann("1808", "87", "Müller"), "Barbara"),
        ],
        &ablage(),
        None,
    );
    assert!(offen(&f).is_empty());
    assert_eq!(verschieden(&f), [vec![vec!["e-1", "e-3"], vec!["e-2"]]]);
    let fall = f.faelle.iter().find(|x| x.art == FallArt::Verschieden);
    assert_eq!(
        fall.unwrap().gruende,
        ["anderer Beruf", "anderes Haus", "andere Ehefrau"]
    );
}

#[test]
fn alt_und_jung_verschieden() {
    let mut a = johann("1806", "87", "Müller");
    a["personen"][0]["stand"] = json!("alt");
    let mut b = johann("1808", "87", "Müller");
    b["personen"][0]["stand"] = json!("jung");
    let f = rechnen(vec![a, b], &ablage(), None);
    assert!(offen(&f).is_empty());
    assert_eq!(verschieden(&f), [[["e-1"], ["e-2"]]]);
}

#[test]
fn grosser_abstand_ist_andere_generation() {
    let f = |b: &str| {
        rechnen(
            vec![johann("1800", "87", "Müller"), johann(b, "87", "Müller")],
            &ablage(),
            None,
        )
    };
    assert_eq!(offen(&f("1815")).len(), 1);
    let weit = f("1826");
    assert!(offen(&weit).is_empty());
    assert_eq!(verschieden(&weit).len(), 1);
}

#[test]
fn aehnlicher_name_nur_mit_haus_und_beruf() {
    let f = |haus: &str, beruf: &str| {
        let e = vec![
            taufe("1806", "114", "Mich.", "Günter", "Müller"),
            taufe("1808", haus, "Michael", "Güntter", beruf),
        ];
        offen(&rechnen(e, &ablage(), None)).len()
    };
    assert_eq!(f("114", "Müller"), 1);
    assert_eq!(f("114", ""), 0);
    assert_eq!(f("90", "Müller"), 0);
    // Oder mit derselben Frau.
    let e = vec![
        mit_frau(taufe("1806", "114", "Mich.", "Günter", ""), "Eva"),
        mit_frau(taufe("1808", "90", "Michael", "Güntter", ""), "Eva"),
    ];
    assert_eq!(offen(&rechnen(e, &ablage(), None)).len(), 1);
}

#[test]
fn mutter_ohne_beruf_von_selbst() {
    let e = |datum: &str| {
        let mut e = johann(datum, "87", "Müller");
        let m = json!({"rolle": "Mutter", "vorname": "Anna", "name": "Ahorner"});
        e["personen"].as_array_mut().unwrap().push(m);
        e
    };
    let f = rechnen(vec![e("1806"), e("1808")], &ablage(), None);
    assert!(offen(&f).is_empty(), "{:?}", f.faelle);
    assert_eq!(erledigt(&f).len(), 2);
}

#[test]
fn verstorbenes_kind_nicht() {
    let kind = eintrag(
        "Tod",
        "1808",
        "87",
        json!([{"rolle": "verstorben", "bezeichnung": "Kind", "vorname": "Johann", "name": "Muster"}]),
    );
    let f = rechnen(vec![johann("1806", "87", "Müller"), kind], &ablage(), None);
    assert!(f.faelle.is_empty(), "{:?}", f.faelle);
}

#[test]
fn haeufiger_name_braucht_beleg() {
    let e = |n: usize| -> Vec<Value> {
        (0..n)
            .map(|i| johann(&format!("18{:02}", i), "", ""))
            .collect()
    };
    let offene = |n| offen(&rechnen(e(n), &ablage(), None)).len();
    assert_eq!(offene(5), 1);
    assert_eq!(offene(6), 0);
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
fn hausgeschichte_nie_zugeordnet() {
    let b = besitzer(&[
        hp(Some("Müller"), &[(Z, "87", "Brandkataster", (1801, 1817))]),
        // Zu lange her, anderes Haus und anderer Beruf: nicht gemeint.
        hp(Some("Müller"), &[(Z, "87", "Urbar", (1700, 1750))]),
        hp(Some("Schmied"), &[(Z, "23", "Brandkataster", (1801, 1817))]),
    ]);
    let f = rechnen(vec![johann("1806", "87", "Müller")], &ablage(), Some(&b));
    assert_eq!(offen(&f), [[["e-1"]]]);
    let m = &f.menschen[0];
    assert_eq!(
        (m.moeglich.as_slice(), m.hausperson),
        ([1].as_slice(), None)
    );
    // Sie ändert nichts an dem, was ohne sie gilt.
    let ohne = rechnen(vec![johann("1806", "87", "Müller")], &ablage(), None);
    assert_eq!(ohne.eintraege, f.eintraege);
    assert!(ohne.faelle.is_empty());
}

#[test]
fn hausgeschichte_andere_zaehlung() {
    // Ähnlich geschrieben zählt nur bei demselben Haus, und das nur in derselben Zählung.
    let da = |z: &'static str| {
        let (_t, pfad) = hausgeschichte(
            &[Hp {
                vorname: "Michael",
                name: "Goldstein",
                genannt: &[(z, "87", "Liste", (1801, 1830))],
                ..Hp::default()
            }],
            &[],
        );
        let b = aus_projektdatei(&pfad).unwrap();
        let e = taufe("1806", "87", "Michael", "Goldstain", "Müller");
        offen(&rechnen(vec![e], &ablage(), Some(&b))).len()
    };
    assert_eq!(da("Zählung 1796"), 1);
    assert_eq!(da("Zählung 1817"), 0);
}

#[test]
fn haeufiger_name_der_hausgeschichte_braucht_haus_oder_kind() {
    let nr: Vec<String> = (20..27).map(|n| n.to_string()).collect();
    let orte: Vec<_> = nr
        .iter()
        .map(|n| [(Z, n.as_str(), "Kataster", (1801, 1817))])
        .collect();
    let mut p: Vec<Hp> = orte.iter().map(|o| hp(Some("Müller"), o)).collect();
    p.push(Hp {
        vorname: "Kaspar",
        name: "Muster",
        vater: Some(3),
        ..Hp::default()
    });
    let b = besitzer(&p);
    let mut e = johann("1806", "22", "Müller");
    let f = rechnen(vec![e.clone()], &ablage(), Some(&b));
    assert_eq!(f.menschen[0].moeglich, [3]);
    e["hausnummer"] = json!("");
    let f = rechnen(vec![e.clone()], &ablage(), Some(&b));
    assert!(f.menschen[0].moeglich.is_empty());
    e["personen"]
        .as_array_mut()
        .unwrap()
        .push(json!({"rolle": "Täufling", "vorname": "Kaspar"}));
    let f = rechnen(vec![e], &ablage(), Some(&b));
    assert_eq!(f.menschen[0].moeglich, [3]);
}

#[test]
fn zugeordnet_fragt_nicht_mehr() {
    let b = besitzer(&[
        hp(Some("Müller"), &[(Z, "87", "Kataster", (1801, 1817))]),
        hp(Some("Müller"), &[(Z, "90", "Kataster", (1801, 1817))]),
    ]);
    let e = vec![johann("1806", "87", "Müller")];
    assert_eq!(
        rechnen(e.clone(), &ablage(), Some(&b)).menschen[0].moeglich,
        [1, 2]
    );
    let mut a = ablage();
    a.regeln.gruppen.push(Gruppenantwort::Zugeordnet {
        wer: vec![nennung("e-1", "Johann Muster")],
        person: verweis(1, "Johann Muster"),
    });
    let f = rechnen(e.clone(), &a, Some(&b));
    assert_eq!(f.menschen[0].hausperson, Some(1));
    assert!(offen(&f).is_empty() && f.menschen[0].moeglich.is_empty());
    assert_eq!(erledigt(&f), [[["e-1"]]]);
    // Heißt sie dort inzwischen anders, wird neu gefragt.
    let mut anders = a.clone();
    anders.regeln.gruppen = vec![Gruppenantwort::Zugeordnet {
        wer: vec![nennung("e-1", "Johann Muster")],
        person: verweis(1, "Peter Muster"),
    }];
    let f = rechnen(e.clone(), &anders, Some(&b));
    assert_eq!((f.menschen[0].hausperson, offen(&f).len()), (None, 1));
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
fn abgelehnt_kommt_nicht_wieder() {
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
    assert!(offen(&f).is_empty());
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
    assert_eq!(erledigt(&f), [[["e-1", "e-2"]]]);
    assert_eq!(
        f.menschen[0].suchname,
        Some(("Johann".into(), "Muster".into()))
    );
    let f = zusammen("Joh. Muster");
    assert_eq!(f.menschen.len(), 2);
}

#[test]
fn getrennt_und_bestaetigt_erledigt() {
    let e = vec![
        johann("1806", "87", "Müller"),
        johann("1807", "23", "Schmied"),
        johann("1808", "87", "Müller"),
    ];
    let mut a = ablage();
    a.regeln.gruppen.push(Gruppenantwort::Getrennt(vec![
        vec![
            nennung("e-1", "Johann Muster"),
            nennung("e-3", "Johann Muster"),
        ],
        vec![nennung("e-2", "Johann Muster")],
    ]));
    let f = rechnen(e, &a, None);
    assert!(verschieden(&f).is_empty() && offen(&f).is_empty());
    assert_eq!(erledigt(&f), [vec![vec!["e-1", "e-3"], vec!["e-2"]]]);
}

#[test]
fn erst_vergleichen_dann_bestaetigen() {
    // Solange zu einem Namen noch gefragt wird, steht nicht fest, wie viele Personen es sind.
    let f = rechnen(
        vec![
            johann("1806", "87", "Müller"),
            johann("1807", "23", "Schmied"),
            johann("1808", "", "Müller"),
        ],
        &ablage(),
        None,
    );
    assert_eq!(offen(&f), [[["e-1"], ["e-3"]]]);
    assert!(verschieden(&f).is_empty());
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

/// Wen die Hausgeschichte zu zwei Verschiedenen kennt, fragt die App dort und nicht noch einmal
/// für sich; erst nach der Bestätigung.
#[test]
fn verschiedene_nicht_noch_einmal_einzeln() {
    let hp = |nr: &'static [(&str, &str, &str, (i32, i32))], beruf| Hp {
        vorname: "Johann",
        name: "Muster",
        beruf: Some(beruf),
        genannt: nr,
        ..Hp::default()
    };
    let (_t, pfad) = hausgeschichte(
        &[
            hp(&[(Z, "87", "Brandkataster", (1801, 1817))], "Müller"),
            hp(&[(Z, "23", "Brandkataster", (1801, 1817))], "Schmied"),
        ],
        &[],
    );
    let b = aus_projektdatei(&pfad).unwrap();
    let e = || {
        vec![
            johann("1806", "87", "Müller"),
            johann("1807", "23", "Schmied"),
        ]
    };
    let mut a = ablage();
    let f = rechnen(e(), &a, Some(&b));
    assert!(offen(&f).is_empty(), "{:?}", f.faelle);
    assert_eq!(verschieden(&f), [[["e-1"], ["e-2"]]]);
    assert_eq!(f.menschen[0].moeglich, [1]);
    assert_eq!(f.menschen[1].moeglich, [2]);
    a.regeln.gruppen.push(Gruppenantwort::Getrennt(vec![
        vec![nennung("e-1", "Johann Muster")],
        vec![nennung("e-2", "Johann Muster")],
    ]));
    let f = rechnen(e(), &a, Some(&b));
    assert_eq!(offen(&f), [[["e-1"]], [["e-2"]]]);
    assert!(verschieden(&f).is_empty());
}

/// Nur ähnlich geschrieben, anderes Haus und anderer Beruf: Dass beide Frauen Anna heißen, ist
/// zu wenig.
#[test]
fn aehnlicher_name_gleiche_frau_sonst_alles_anders() {
    let e = vec![
        mit_frau(taufe("1806", "114", "Michael", "Günter", "Müller"), "Anna"),
        mit_frau(taufe("1808", "90", "Michael", "Güntter", "Bauer"), "Anna"),
    ];
    assert!(rechnen(e, &ablage(), None).faelle.is_empty());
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
fn unklare_kennung_wird_neu_gefragt() {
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

/// Was eine KI in der Hausgeschichte eingetragen hat, zählt erst, wenn es dort jemand bestätigt.
#[test]
fn unbestaetigtes_der_ki_ist_kein_beleg() {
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

    // Bestätigt: wie jede andere.
    von_ki(&c, "Steuerliste", "ok");
    assert_eq!(lesen(), alles);

    // Unsicher gedeutet beim Einlesen gab es schon immer, das ist nichts von der KI.
    c.execute_batch("UPDATE citations SET durchgang_id = NULL, status = 'pruefen'")
        .unwrap();
    assert_eq!(lesen(), alles);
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
    assert!(!b.verschieden(1, 3));

    // Ungeprüftes der KI zählt weiterhin nicht.
    von_ki(&c, "Kataster", "pruefen");
    assert_eq!(lesen().personen().count(), 0);
}
