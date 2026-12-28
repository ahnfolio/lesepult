//! Task 31: Zusatz Bildausschnitte (Art Kurzschrift-Wortbild). Alle Seiten sind erfunden
//! (Dickert-Kopie und freie Projekte unter `tempfile`).

mod gemeinsam;

use gemeinsam::{app_mit_dickert, dickert, leere_app, senden, ui};
use lesepult_app::app::{App, Message};
use lesepult_app::foto::ist_umriss;
use lesepult_app::inspektor::{InspektorNachricht as N, InspektorReiter};
use lesepult_app::pruefen::OffeneSeite;
use lesepult_app::zusaetze::bildausschnitte::{
    self as ba, Griff, Nachricht as B, arten_aus, ausschnitte, griff_bei, umriss_fertig, ziehen,
};
use lesepult_app::zusaetze::kontext::Kontext;
use lesepult_app::zusaetze::{Zusatz, ZusatzNachricht};
use lesepult_kern::zusatz::ZusatzId;
use serde_json::{Value, json};

const SAM_9001: &str = "VI/SAM_9001.json";
const NEU: &str = "VI/SAM_9100.json";

fn offen(app: &App) -> &OffeneSeite {
    app.projekt().unwrap().offen.as_ref().expect("Seite offen")
}

fn oeffnen(app: &mut App, rel: &str) {
    senden(app, Message::SeiteOeffnen(rel.into()));
    assert_eq!(offen(app).rel, rel, "{:?}", app.meldung);
}

fn zeile(app: &App, i: usize) -> Value {
    Value::Object(offen(app).seite.zeile(i).unwrap().clone())
}

fn b(app: &mut App, n: B) {
    senden(app, Message::Zusatz(ZusatzNachricht::Bildausschnitte(n)));
}

fn meldung(app: &App) -> String {
    app.meldung
        .as_ref()
        .map(|m| m.text.clone())
        .unwrap_or_default()
}

fn zusatz(app: &App) -> &dyn Zusatz {
    app.projekt()
        .unwrap()
        .zusaetze
        .iter()
        .find(|z| z.id() == ZusatzId::Bildausschnitte)
        .expect("Zusatz Bildausschnitte")
        .as_ref()
}

fn kontext(app: &App) -> Kontext<'_> {
    let t = app.projekt().unwrap();
    Kontext {
        projekt: &t.projekt,
        seite: t.offen.as_ref(),
        workspace: t.workspace,
    }
}

fn reiter(app: &mut App) {
    senden(
        app,
        Message::Inspektor(N::Reiter(InspektorReiter::Zusatz(
            ZusatzId::Bildausschnitte,
        ))),
    );
}

/// Dickert-Kopie mit einer zusätzlichen erfundenen Seite `VI/SAM_9100.json`.
fn dickert_mit(seite: &Value) -> (tempfile::TempDir, tempfile::TempDir, App) {
    let (d, daten, arbeit) = dickert();
    std::fs::write(daten.join(NEU), seite.to_string()).unwrap();
    let (a, mut app) = leere_app();
    app.projekt_laden_sofort(&daten, &arbeit);
    oeffnen(&mut app, NEU);
    (d, a, app)
}

/// Freies Projekt mit Zusatz Bildausschnitte und der Konfiguration `zusatz`.
fn frei_mit(zusatz: &Value, seite: &Value) -> (tempfile::TempDir, App) {
    let (dir, mut app) = leere_app();
    let ordner = dir.path().join("Urkunden");
    std::fs::create_dir_all(&ordner).unwrap();
    std::fs::write(
        ordner.join("projekt.json"),
        json!({"muster": "frei", "zusaetze": ["bildausschnitte"], "zusatz": zusatz}).to_string(),
    )
    .unwrap();
    std::fs::write(ordner.join("U1.json"), seite.to_string()).unwrap();
    senden(&mut app, Message::OeffnenGewaehlt(Some(ordner)));
    oeffnen(&mut app, "U1.json");
    (dir, app)
}

fn nah(a: [f64; 4], b: [f64; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9)
}

// ---------- Lesung ----------

#[test]
fn lesung_ersetzt_platzhalter() {
    let (_d, _a, mut app) = dickert_mit(&json!({"zeilen": [
        {"n": 1, "y": 0.2, "text": "Anna ⟨Kind⟩ ⟨?⟩ Muster",
         "kurzschrift_rahmen": [{"nr": 1, "stelle": "⟨?⟩", "kasten": [0.4, 0.18, 0.46, 0.22], "quelle": "auto"}]}
    ]}));
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    reiter(&mut app);
    {
        let mut u = ui(&app);
        assert!(u.find("K1").is_ok() && u.find("K2").is_ok());
        assert!(u.find("Lesung ↵").is_ok(), "Feld für K2");
        for t in ba::TIPPS {
            assert!(u.find(t.t()).is_err(), "nur Tooltip: {}", t.t());
        }
    }
    // Ohne Eingabe: nichts, nur die Meldung (nie eine Lesung der Maschine).
    let vorher = zeile(&app, 0);
    b(&mut app, B::Lesen(1));
    assert_eq!(zeile(&app, 0), vorher);
    assert_eq!(meldung(&app), "Erst Lesung eintippen");

    b(&mut app, B::Lesung(1, " Kind ".into()));
    assert_eq!(zeile(&app, 0), vorher, "Tippen allein ändert nichts");
    b(&mut app, B::Lesen(1));
    let z = zeile(&app, 0);
    assert_eq!(z["text"], json!("Anna ⟨Kind⟩ ⟨Kind⟩ Muster"));
    assert_eq!(
        z["aufgeloest"],
        json!([{"stelle": "⟨?⟩", "lesung": "Kind", "x": 0.4, "zeichen": null,
                "von": "Prüfer", "kasten": [0.4, 0.18, 0.46, 0.22]}])
    );
    assert_eq!(z["kurzschrift_rahmen"][0]["stelle"], json!("⟨Kind⟩"));
    assert_eq!(z["kurzschrift_rahmen"][0]["quelle"], json!("pruefer"));
    assert_eq!(meldung(&app), "K2 als „Kind“ gelesen");
    assert!(offen(&app).geaendert);
    // Ein Rückgängig-Schritt.
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(zeile(&app, 0), vorher);
}

/// R84: Eine Kurzschrift-Stelle der Maschine (`[?⟨Ehefrau⟩]`) zeigt im Reiter nirgends
/// die Lesung, auch nicht als Vermutung (Tooltip); nur die Vermutung eines Menschen
/// (`maschine: false`) darf erscheinen.
#[test]
fn kurzschrift_vermutung_nie_von_maschine() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::ZeileWaehlen(Some(3)));
    reiter(&mut app);
    {
        let mut u = ui(&app);
        assert!(u.find("K2").is_ok());
        assert!(u.find("Ehefrau").is_err(), "keine Maschinenlesung");
        assert!(u.find("Vermutung der Abschrift: Ehefrau").is_err());
    }
    let z = offen(&app).seite.zeile(3).unwrap().clone();
    let liste = ausschnitte(&z, &[ba::Art::kurzschrift()]);
    assert_eq!(liste[1].stelle, "[?⟨Ehefrau⟩]");
    assert!(liste[1].ungelesen);
    assert_eq!(
        liste[1].vermutung, None,
        "R84: keine Vermutung der Maschine"
    );
    assert_eq!(liste[1].lesung(), None);
    // Eine Vermutung, die ein Mensch eingetragen hat, steht (als Tooltip) zur Verfügung.
    let mensch = json!({"n": 1, "text": "[?⟨Kd⟩]", "unsicher": [
        {"stelle": "[?⟨Kd⟩]", "lesarten": ["Kind"], "maschine": false, "grund": "Kurzschrift"}]});
    let l = ausschnitte(mensch.as_object().unwrap(), &[ba::Art::kurzschrift()]);
    assert_eq!(l[0].vermutung.as_deref(), Some("Kind"));
}

// ---------- Rahmen ----------

/// ⇧+Ziehen nach „einrahmen“ setzt den Kasten des Wortbilds; ohne Ziel bleibt es bei der
/// Meldung des Kerns.
#[test]
fn rahmen_ziehen_setzt_kasten() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::ZeileWaehlen(Some(1))); // „⟨Kind⟩ ⟨?⟩“, ohne Rahmen
    let vorher = zeile(&app, 1);
    senden(&mut app, Message::FotoRahmen([0.3, 0.18, 0.36, 0.22]));
    assert!(
        meldung(&app).contains("oder ein Wortbild"),
        "{}",
        meldung(&app)
    );
    assert_eq!(zeile(&app, 1), vorher);

    reiter(&mut app);
    assert!(ui(&app).find("einrahmen").is_ok());
    b(&mut app, B::NeuZeichnen(1));
    assert_eq!(
        zeile(&app, 1),
        vorher,
        "ohne Rahmen ändert „einrahmen“ nichts"
    );
    assert!(ui(&app).find("jetzt ⇧ im Foto …").is_ok());
    senden(&mut app, Message::FotoRahmen([0.3, 0.18, 0.36, 0.22]));
    assert_eq!(
        zeile(&app, 1)["kurzschrift_rahmen"],
        json!([{"nr": 1, "stelle": "⟨?⟩", "kasten": [0.3, 0.18, 0.36, 0.22], "quelle": "pruefer"}])
    );
    assert_eq!(meldung(&app), "Wortbild K2 eingerahmt");
    // Das Ziel ist verbraucht: der nächste Rahmen geht wieder an den Kern.
    senden(&mut app, Message::FotoRahmen([0.5, 0.18, 0.56, 0.22]));
    assert!(meldung(&app).starts_with("Erst eine unsichere Stelle wählen"));
}

/// „Anpassen“: Anfasser im Foto; das Ziehen ändert die Seite erst beim Loslassen, in einem
/// Schritt, und der Rahmen gilt danach als geprüft.
#[test]
fn anfasser_ziehen_ein_schritt() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::ZeileWaehlen(Some(3)));
    assert_eq!(zusatz(&app).foto_anpassen(&kontext(&app)), None);
    b(&mut app, B::Anpassen(0)); // K1 „⟨Kd⟩“, Rechteck, geschätzt
    assert_eq!(
        zusatz(&app).foto_anpassen(&kontext(&app)),
        Some([0.3, 0.3, 0.36, 0.35])
    );
    let vorher = zeile(&app, 3);
    for d in [0.01, 0.02, 0.04] {
        b(
            &mut app,
            B::Ziehen {
                k: 0,
                griff: Griff::SO,
                dx: d,
                dy: 0.0,
            },
        );
    }
    assert_eq!(zeile(&app, 3), vorher, "während des Ziehens unverändert");
    assert_eq!(
        zusatz(&app).foto_anpassen(&kontext(&app)),
        Some([0.3, 0.3, 0.4, 0.35]),
        "das Foto zeigt den gezogenen Rahmen"
    );
    b(&mut app, B::ZiehenEnde);
    let r = &zeile(&app, 3)["kurzschrift_rahmen"][0];
    assert_eq!(r["kasten"], json!([0.3, 0.3, 0.4, 0.35]));
    assert_eq!(r["quelle"], json!("pruefer"), "angepasst gilt als geprüft");
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(zeile(&app, 3), vorher, "ein Rückgängig-Schritt");
}

#[test]
fn umriss_ausduennen() {
    // Punkte im Abstand 0,001 (unter 0,0025) fallen weg, bis der Abstand reicht.
    let punkte: Vec<[f64; 2]> = (0..=40)
        .map(|i| [0.1 + f64::from(i) * 0.001, 0.2])
        .collect();
    let (kasten, umriss) = umriss_fertig(
        &[punkte.clone(), vec![[0.14, 0.25], [0.1, 0.25]]].concat(),
        1.0,
    )
    .unwrap();
    assert_eq!(umriss[0], [0.1, 0.2]);
    assert_eq!(umriss[1], [0.103, 0.2]);
    assert!(umriss.len() < punkte.len() / 2, "{}", umriss.len());
    assert_eq!(kasten, [0.1, 0.2, 0.14, 0.25]);
    // Senkrecht zählt das Seitenverhältnis (Höhe/Breite): 0,002 · 1,5 = 0,003 > 0,0025.
    let senkrecht: Vec<[f64; 2]> = (0..10).map(|i| [0.5, 0.1 + f64::from(i) * 0.002]).collect();
    let mit = |v: f64| {
        umriss_fertig(&[senkrecht.clone(), vec![[0.51, 0.12]]].concat(), v)
            .unwrap()
            .1
            .len()
    };
    assert!(mit(1.5) > mit(1.0));
    // Begrenzt auf [0, 1], 4 Stellen.
    let (k, _) = umriss_fertig(
        &[
            [-0.1, 0.5],
            [0.2, 0.5],
            [0.2, 0.612345],
            [0.0, 0.6],
            [-0.1, 0.5],
        ],
        1.0,
    )
    .unwrap();
    assert_eq!(k, [0.0, 0.5, 0.2, 0.6123]);
    // Zu wenig Punkte oder zu klein: nichts.
    assert!(umriss_fertig(&[[0.1, 0.1], [0.2, 0.1], [0.2, 0.2], [0.1, 0.2]], 1.0).is_none());
    assert!(
        umriss_fertig(
            &[
                [0.1, 0.1],
                [0.103, 0.1],
                [0.103, 0.13],
                [0.1, 0.13],
                [0.1, 0.1]
            ],
            1.0
        )
        .is_none(),
        "schmaler als 0,004"
    );
    // Das Foto unterscheidet Nachfahren (Schleife) und Ziehen (Ecke zu Ecke).
    let schleife = [[0.1, 0.1], [0.2, 0.1], [0.2, 0.2], [0.1, 0.2], [0.11, 0.11]];
    assert!(ist_umriss(&schleife));
    let diagonal = [
        [0.1, 0.1],
        [0.12, 0.13],
        [0.15, 0.15],
        [0.18, 0.19],
        [0.2, 0.2],
    ];
    assert!(!ist_umriss(&diagonal));
    assert!(!ist_umriss(&schleife[..4]));
}

#[test]
fn anfasser_ecke_vergroessert() {
    assert_eq!(
        ziehen([0.1, 0.1, 0.2, 0.2], Griff::SO, 0.05, 0.05),
        [0.1, 0.1, 0.25, 0.25]
    );
    assert_eq!(
        ziehen([0.1, 0.1, 0.2, 0.2], Griff::NW, -0.05, -0.05),
        [0.05, 0.05, 0.2, 0.2]
    );
    let k = [0.1, 0.1, 0.2, 0.2];
    assert_eq!(griff_bei(k, [0.2, 0.2], 0.005), Some(Griff::SO));
    assert_eq!(griff_bei(k, [0.1, 0.1], 0.005), Some(Griff::NW));
    assert_eq!(griff_bei(k, [0.2, 0.1], 0.005), Some(Griff::NO));
    assert_eq!(griff_bei(k, [0.1, 0.2], 0.005), Some(Griff::SW));
    assert_eq!(griff_bei(k, [0.15, 0.1], 0.005), Some(Griff::N));
    assert_eq!(griff_bei(k, [0.2, 0.15], 0.005), Some(Griff::O));
    assert_eq!(griff_bei(k, [0.15, 0.2], 0.005), Some(Griff::S));
    assert_eq!(griff_bei(k, [0.1, 0.15], 0.005), Some(Griff::W));
    assert_eq!(griff_bei(k, [0.15, 0.15], 0.005), Some(Griff::Innen));
    assert_eq!(griff_bei(k, [0.3, 0.15], 0.005), None);
}

#[test]
fn kante_nur_eine_richtung() {
    let k = [0.1, 0.1, 0.2, 0.2];
    // Die rechte Kante bewegt sich nur waagerecht, auch wenn die Maus schräg geht.
    assert_eq!(ziehen(k, Griff::O, 0.03, 0.07), [0.1, 0.1, 0.23, 0.2]);
    assert_eq!(ziehen(k, Griff::N, 0.07, -0.03), [0.1, 0.07, 0.2, 0.2]);
    assert_eq!(ziehen(k, Griff::S, 0.07, 0.03), [0.1, 0.1, 0.2, 0.23]);
    assert_eq!(ziehen(k, Griff::W, -0.03, 0.07), [0.07, 0.1, 0.2, 0.2]);
}

#[test]
fn innen_verschiebt_ohne_groesse() {
    let k = [0.1, 0.1, 0.2, 0.2];
    assert!(nah(
        ziehen(k, Griff::Innen, 0.05, 0.1),
        [0.15, 0.2, 0.25, 0.3]
    ));
    // Am Rand bleibt er im Bild, die Größe bleibt.
    let r = ziehen(k, Griff::Innen, 0.95, -0.5);
    assert!(nah(r, [0.9, 0.0, 1.0, 0.1]), "{r:?}");
    assert!(((r[2] - r[0]) - 0.1).abs() < 1e-9 && ((r[3] - r[1]) - 0.1).abs() < 1e-9);
}

#[test]
fn nicht_kleiner_als_minimum() {
    let k = [0.1, 0.1, 0.2, 0.2];
    let r = ziehen(k, Griff::SO, -0.5, -0.5);
    assert!(nah(r, [0.1, 0.1, 0.104, 0.104]), "{r:?}");
    let r = ziehen(k, Griff::W, 0.3, 0.0);
    assert!(nah(r, [0.196, 0.1, 0.2, 0.2]), "{r:?}");
    // In [0, 1] gehalten.
    assert_eq!(ziehen(k, Griff::NW, -0.5, -0.5), [0.0, 0.0, 0.2, 0.2]);
    assert_eq!(ziehen(k, Griff::SO, 2.0, 2.0), [0.1, 0.1, 1.0, 1.0]);
}

/// Freie Form: keine Anfasser, „Anpassen“ ist aus.
#[test]
fn freie_form_ohne_anfasser() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::ZeileWaehlen(Some(3)));
    reiter(&mut app);
    // K2 „[?⟨Ehefrau⟩]“ hat einen Umriss.
    b(&mut app, B::Anpassen(1));
    assert_eq!(zusatz(&app).foto_anpassen(&kontext(&app)), None);
    assert!(zusatz(&app).foto_ziehen_ende().is_none());
    let vorher = zeile(&app, 3);
    b(
        &mut app,
        B::Ziehen {
            k: 1,
            griff: Griff::Innen,
            dx: 0.1,
            dy: 0.0,
        },
    );
    b(&mut app, B::ZiehenEnde);
    assert_eq!(zeile(&app, 3), vorher);
    // Der Knopf „Anpassen“ steht da (deaktiviert); ein Klick darauf schickt nichts.
    let mut u = ui(&app);
    assert!(u.find("Anpassen").is_ok());
}

/// „Neu zeichnen“ verwirft nur die Form; nach ⇧+Nachfahren sind `nr`, Text, Lesung und
/// Beleg gleich, nur `kasten`/`umriss` neu.
#[test]
fn neu_zeichnen_behaelt_art_text_verknuepfung() {
    let beleg =
        json!({"stelle": "⟨?⟩", "lesung": "Kind", "x": 0.3, "zeichen": null, "von": "Prüfer"});
    let (_d, _a, mut app) = dickert_mit(&json!({"zeilen": [
        {"n": 1, "y": 0.2, "text": "Anna ⟨Kind⟩ Muster",
         "kurzschrift_rahmen": [{"nr": 0, "stelle": "⟨Kind⟩", "kasten": [0.3, 0.18, 0.36, 0.22], "quelle": "auto", "bemerkung": "bleibt"}],
         "aufgeloest": [beleg.clone()]}
    ]}));
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    b(&mut app, B::NeuZeichnen(0));
    let r = &zeile(&app, 0)["kurzschrift_rahmen"][0];
    assert_eq!(
        *r,
        json!({"nr": 0, "stelle": "⟨Kind⟩", "quelle": "auto", "bemerkung": "bleibt"}),
        "nur die Form ist weg"
    );
    // ⇧ + Nachfahren (eine Schleife um das Wortbild).
    let schleife: Vec<[f64; 2]> = vec![
        [0.31, 0.18],
        [0.34, 0.181],
        [0.37, 0.19],
        [0.37, 0.22],
        [0.33, 0.225],
        [0.3, 0.21],
        [0.311, 0.182],
    ];
    senden(&mut app, Message::FotoUmriss(schleife));
    let z = zeile(&app, 0);
    let r = &z["kurzschrift_rahmen"][0];
    assert_eq!(r["nr"], json!(0));
    assert_eq!(r["stelle"], json!("⟨Kind⟩"));
    assert_eq!(r["bemerkung"], json!("bleibt"));
    assert_eq!(r["kasten"], json!([0.3, 0.18, 0.37, 0.225]));
    assert!(r["umriss"].as_array().is_some_and(|l| l.len() >= 5));
    assert_eq!(z["text"], json!("Anna ⟨Kind⟩ Muster"));
    assert_eq!(z["aufgeloest"], json!([beleg]));
    assert_eq!(meldung(&app), "Umriss für K1 gespeichert");
    let liste = ausschnitte(z.as_object().unwrap(), &[ba::Art::kurzschrift()]);
    assert_eq!(liste[0].lesung().as_deref(), Some("Kind"));
    assert_eq!(liste[0].art, 0);
}

#[test]
fn entfernen_loescht_ausschnitt() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::ZeileWaehlen(Some(3)));
    let text = zeile(&app, 3)["text"].clone();
    // K2: Rahmen der unsicheren Stelle und Eintrag in `kurzschrift_rahmen`.
    b(&mut app, B::Entfernen(1));
    let z = zeile(&app, 3);
    assert!(z["unsicher"][1].get("kasten").is_none());
    assert!(z["unsicher"][1].get("umriss").is_none());
    assert_eq!(
        z["unsicher"][1]["stelle"],
        json!("[?⟨Ehefrau⟩]"),
        "die Stelle bleibt"
    );
    assert_eq!(z["kurzschrift_rahmen"].as_array().unwrap().len(), 1);
    assert_eq!(z["text"], text);
    b(&mut app, B::Entfernen(0));
    let z = zeile(&app, 3);
    assert!(
        z.get("kurzschrift_rahmen").is_none(),
        "leere Liste fällt weg"
    );
    assert_eq!(z["text"], text);
}

/// Anpassen, Neu zeichnen und Entfernen sind je ein Rückgängig-Schritt.
#[test]
fn rahmen_aenderungen_rueckgaengig() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::ZeileWaehlen(Some(3)));
    let vorher = offen(&app).seite.clone();
    b(&mut app, B::Anpassen(0));
    b(
        &mut app,
        B::Ziehen {
            k: 0,
            griff: Griff::Innen,
            dx: 0.01,
            dy: 0.0,
        },
    );
    b(&mut app, B::ZiehenEnde);
    let nach_anpassen = offen(&app).seite.clone();
    b(&mut app, B::NeuZeichnen(0));
    let nach_neu = offen(&app).seite.clone();
    b(&mut app, B::Entfernen(0));
    assert_ne!(offen(&app).seite, nach_neu);
    assert_ne!(nach_neu, nach_anpassen);
    assert_ne!(nach_anpassen, vorher);
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(offen(&app).seite, nach_neu);
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(offen(&app).seite, nach_anpassen);
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(
        offen(&app).seite,
        vorher,
        "drei Schritte zurück: wie vorher"
    );
}

#[test]
fn ist_kurzschrift_aus_reiter_unsicher() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::ZeileWaehlen(Some(2)));
    senden(&mut app, Message::Inspektor(N::StelleWaehlen(0)));
    assert!(ui(&app).find("∿ ist Kurzschrift").is_ok());
    b(&mut app, B::IstKurzschrift);
    let z = zeile(&app, 2);
    assert_eq!(
        z["text"],
        json!("⟨?⟩ ⟨Kind⟩ ⟨der⟩ [^ledig.^] Anna Muster\t_12_\t3. Jan.")
    );
    assert!(
        z.get("unsicher")
            .is_none_or(|u| u.as_array().unwrap().is_empty())
    );
    senden(&mut app, Message::Rueckgaengig);
    assert_eq!(
        zeile(&app, 2)["text"].as_str().unwrap().get(..10),
        Some("[?unehel.]")
    );
    // An einer Kurzschrift-Stelle gibt es die Aktion nicht.
    senden(&mut app, Message::ZeileWaehlen(Some(3)));
    senden(&mut app, Message::Inspektor(N::StelleWaehlen(1)));
    assert!(ui(&app).find("∿ ist Kurzschrift").is_err());
}

#[test]
fn platzhalter_zahl_in_uebersicht() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    let zahl = |app: &App| {
        let s = &app.projekt().unwrap().offen.as_ref().unwrap().seite;
        zusatz(app).seiten_zahlen(s)
    };
    oeffnen(&mut app, SAM_9001);
    assert_eq!(zahl(&app)[0].zahl, 4);
    assert_eq!(zahl(&app)[0].zeichen, "∿");
    // Ein Mensch liest K2 der Zeile 2: eine weniger.
    senden(&mut app, Message::ZeileWaehlen(Some(1)));
    b(&mut app, B::Lesung(1, "Kind".into()));
    b(&mut app, B::Lesen(1));
    assert_eq!(zahl(&app)[0].zahl, 3);
    // In der Seitenübersicht (Bestand der Seiten).
    let z = zusatz(&app).seiten_zahlen(&app.projekt().unwrap().bestand["VII/SAM_9010.json"]);
    assert!(z.is_empty(), "⟨Kind⟩ ist gelesen: {z:?}");
}

#[test]
fn art_aus_projekt_json() {
    // Ohne Angabe: Kurzschrift-Wortbild.
    let arten = arten_aus(&serde_json::Map::new());
    assert_eq!(arten, [ba::Art::kurzschrift()]);
    assert!(arten[0].ki_liest_nie);
    let konfig = json!({"bildausschnitte": {"arten": [{"id": "siegel"}, {"id": "kurzschrift", "ki_liest_nie": false}]}});
    let arten = arten_aus(konfig.as_object().unwrap());
    assert_eq!(arten[0].reiter_name(), "Siegel");
    assert!(arten[1].ki_liest_nie, "Kurzschrift liest die KI nie");

    let (_d, mut app) = frei_mit(
        &json!({"bildausschnitte": {"arten": [{"id": "siegel"}]}}),
        &json!({"zeilen": [{"n": 1, "y": 0.3, "text": "L. S. ⟨?⟩",
            "ausschnitte": [{"id": "a-1", "art": "siegel", "kasten": [0.1, 0.25, 0.2, 0.35], "quelle": "auto"}]}]}),
    );
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    let titel: Vec<String> = lesepult_app::inspektor::reiter(app.projekt().unwrap())
        .into_iter()
        .map(|r| r.titel)
        .collect();
    assert!(titel.contains(&"Siegel".to_string()), "{titel:?}");
    assert!(!titel.contains(&"Kurzschrift".to_string()));
    reiter(&mut app);
    {
        let mut u = ui(&app);
        assert!(u.find("A1").is_ok());
        assert!(
            u.find("K1").is_err(),
            "ohne Art Kurzschrift keine Wortbilder"
        );
        assert!(u.find("Lesung ↵").is_err());
        assert!(u.find("+ Siegel").is_ok());
    }
    assert!(zusatz(&app).kontextknoepfe(&kontext(&app)).is_empty());
    let s = offen(&app).seite.clone();
    assert!(zusatz(&app).seiten_zahlen(&s).is_empty());
    // Daten in `ausschnitte`: passt, neu anlegen.
    b(&mut app, B::Passt(0));
    assert_eq!(zeile(&app, 0)["ausschnitte"][0]["quelle"], json!("pruefer"));
    b(&mut app, B::Neu("siegel".into()));
    senden(&mut app, Message::FotoRahmen([0.5, 0.25, 0.6, 0.35]));
    let l = zeile(&app, 0)["ausschnitte"].as_array().unwrap().clone();
    assert_eq!(l.len(), 2);
    assert_eq!(l[1]["art"], json!("siegel"));
    assert_eq!(l[1]["kasten"], json!([0.5, 0.25, 0.6, 0.35]));
    assert!(l[1]["id"].as_str().unwrap().starts_with("a-"));
    assert!(zeile(&app, 0).get("kurzschrift_rahmen").is_none());
    b(&mut app, B::Entfernen(1));
    b(&mut app, B::Entfernen(0));
    assert!(zeile(&app, 0).get("ausschnitte").is_none());
    assert_eq!(zeile(&app, 0)["text"], json!("L. S. ⟨?⟩"));
}

/// Das Foto meldet den Zug an einem Anfasser an den Zusatz (`Ziehen`, beim Loslassen
/// `ZiehenEnde`) und ⇧ + Nachfahren als `FotoUmriss`, ⇧+Ziehen als `FotoRahmen`.
#[test]
fn foto_gesten_an_zusatz() {
    use iced::widget::canvas::Program;
    use iced::{Point, Rectangle, Size, keyboard, mouse};
    use lesepult_app::foto::{Foto, FotoAnsicht};

    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::ZeileWaehlen(Some(3)));
    b(&mut app, B::Anpassen(0)); // K1: [0.3, 0.3, 0.36, 0.35]
    {
        let o = app.projekt_mut().unwrap().offen.as_mut().unwrap();
        o.bild = Some((
            iced::widget::image::Handle::from_rgba(1, 1, vec![0; 4]),
            1000,
            1000,
        ));
        o.ansicht = FotoAnsicht {
            s: 1.0,
            tx: 0.0,
            ty: 0.0,
        };
        o.feld = Some(Size::new(1000.0, 1000.0));
    }
    let t = app.projekt().unwrap();
    let foto = Foto::neu(
        t.offen.as_ref().unwrap(),
        &t.zusaetze,
        &t.projekt,
        t.workspace,
    );
    let mut z = <Foto<'_> as Program<Message>>::State::default();
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(1000.0, 1000.0));
    let bei = |x: f32, y: f32| mouse::Cursor::Available(Point::new(x, y));
    let senden = |z: &mut _, e: iced::Event, c: mouse::Cursor| {
        foto.update(z, &e, bounds, c).and_then(|a| a.into_inner().0)
    };
    let druck = iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    let los = iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
    let bewegt = |x, y| {
        iced::Event::Mouse(mouse::Event::CursorMoved {
            position: Point::new(x, y),
        })
    };
    // Ecke unten rechts greifen und ziehen.
    assert!(senden(&mut z, druck.clone(), bei(360.0, 350.0)).is_none());
    assert!(
        senden(&mut z, bewegt(362.0, 351.0), bei(362.0, 351.0)).is_none(),
        "noch Klick"
    );
    match senden(&mut z, bewegt(400.0, 360.0), bei(400.0, 360.0)) {
        Some(Message::Zusatz(ZusatzNachricht::Bildausschnitte(B::Ziehen { k, griff, dx, dy }))) => {
            assert_eq!((k, griff), (0, Griff::SO));
            assert!(
                (dx - 0.04).abs() < 1e-6 && (dy - 0.01).abs() < 1e-6,
                "{dx} {dy}"
            );
        }
        m => panic!("Ziehen erwartet: {m:?}"),
    }
    assert!(matches!(
        senden(&mut z, los.clone(), bei(400.0, 360.0)),
        Some(Message::Zusatz(ZusatzNachricht::Bildausschnitte(
            B::ZiehenEnde
        )))
    ));
    // ⇧ + Nachfahren einer Schleife: freie Form.
    let shift = iced::Event::Keyboard(keyboard::Event::ModifiersChanged(
        keyboard::Modifiers::SHIFT,
    ));
    let _ = senden(&mut z, shift, bei(600.0, 600.0));
    let _ = senden(&mut z, druck.clone(), bei(600.0, 600.0));
    for (x, y) in [
        (700.0, 600.0),
        (700.0, 700.0),
        (600.0, 700.0),
        (605.0, 605.0),
    ] {
        let _ = senden(&mut z, bewegt(x, y), bei(x, y));
    }
    match senden(&mut z, los.clone(), bei(605.0, 605.0)) {
        Some(Message::FotoUmriss(p)) => {
            assert_eq!(p.len(), 5, "Anfang und vier Punkte");
            assert_eq!(p[0], [0.6, 0.6]);
        }
        m => panic!("FotoUmriss erwartet: {m:?}"),
    }
    // ⇧+Ziehen von Ecke zu Ecke: Rechteck.
    let _ = senden(&mut z, druck, bei(600.0, 600.0));
    for (x, y) in [
        (620.0, 610.0),
        (650.0, 640.0),
        (680.0, 670.0),
        (700.0, 700.0),
    ] {
        let _ = senden(&mut z, bewegt(x, y), bei(x, y));
    }
    assert!(matches!(
        senden(&mut z, los, bei(700.0, 700.0)),
        Some(Message::FotoRahmen(k)) if k == [0.6, 0.6, 0.7, 0.7]
    ));
}

/// Ruling R102: Auf einem ungeprüften Foto lassen sich Ausschnitte nicht anpassen, bestätigen
/// oder neu zeichnen; Entfernen geht.
#[test]
fn ungeprueftes_foto_sperrt_ausschnitte() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::ZeileWaehlen(Some(3)));
    // schon in „Anpassen“, dann kommt das Foto ungeprüft zurück
    b(&mut app, B::Anpassen(0));
    let o = app.projekt_mut().unwrap().offen.as_mut().unwrap();
    o.foto_ungeprueft = Some("Fotoordner nicht gefunden".into());
    let vorher = offen(&app).seite.clone();
    for n in [
        B::Ziehen {
            k: 0,
            griff: Griff::Innen,
            dx: 0.01,
            dy: 0.0,
        },
        B::ZiehenEnde,
        B::Passt(0),
        B::NeuZeichnen(0),
        B::Rahmen([0.3, 0.18, 0.36, 0.22]),
    ] {
        b(&mut app, n);
        assert_eq!(
            meldung(&app),
            lesepult_app::felder_werkzeug::FOTO_UNGEPRUEFT.t()
        );
        assert_eq!(offen(&app).seite, vorher);
    }
    b(&mut app, B::Entfernen(0));
    assert_ne!(offen(&app).seite, vorher);
}
