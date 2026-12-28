//! Task 22: Abschrift als Zeilenliste mit Auszeichnung, Navigation (↑/↓, n/N,
//! Bild↑/Bild↓ im Filter), Regel R40 (keine Änderung während eine Seite lädt) und die
//! Nachträge aus der Durchsicht von Task 21. Regel R38 (erst speichern, dann wechseln
//! oder schließen) und R41 prüft seit Task 24 `tests/speichern.rs`.
//!
//! Verhalten wie `pruefen.html` (`setzen`, `aufbauen`, `naechsteUnsichere`, `blaettern`,
//! Tasten 2363–2384). Testdaten erfunden (Dickert-Kopie unter `tempfile`).

mod gemeinsam;

use gemeinsam::{app_mit_dickert, leere_app, leumundsbuch, senden, ui};
use gestalt::stil;
use iced::keyboard::{self, Key, Modifiers};
use iced::mouse::ScrollDelta;
use iced::{Event, Size, event, window};
use lesepult_app::abschrift::{
    LISTE_RAND, SCHRIFT, Stueck, ZEILE_HOEHE, blaettern_ziel, darstellung, hat_offene_stelle,
    im_foto, scroll_ziel, spalten_anfaenge, stuecke, zeilen_layout,
};
use lesepult_app::app::{self, App, Message, UNGESPEICHERT, Workspace};
use lesepult_app::foto::{FotoAnsicht, rad_delta};
use lesepult_app::pruefen::{OffeneSeite, teiler_anteil};
use lesepult_app::seiten::SeitenFilter;
use lesepult_app::zusaetze::{self, ZeilenStil};
use lesepult_kern::auszeichnung::{Format, Teil, zerlegen};
use lesepult_kern::seite::Seite;
use lesepult_kern::zusatz::ZusatzId;

const SAM_9001: &str = "VI/SAM_9001.json";
const SAM_9002: &str = "VI/SAM_9002.json";
const SAM_9010: &str = "VII/SAM_9010.json";

/// Öffnet die Seite; die Tests hier gelten der Liste (seit Task 25g steht standardmäßig
/// die Spiegelseite neben dem Foto).
fn oeffnen(app: &mut App, rel: &str) {
    senden(app, Message::SeiteOeffnen(rel.into()));
    assert_eq!(offen(app).rel, rel, "{:?}", app.meldung);
    app.projekt_mut().unwrap().spiegel = false;
}

fn offen(app: &App) -> &OffeneSeite {
    app.projekt().unwrap().offen.as_ref().expect("Seite offen")
}

fn offen_mut(app: &mut App) -> &mut OffeneSeite {
    app.projekt_mut().unwrap().offen.as_mut().unwrap()
}

fn meldung(app: &App) -> String {
    app.meldung
        .as_ref()
        .map(|m| m.text.clone())
        .unwrap_or_default()
}

fn druck(key: Key, modifiers: Modifiers, status: event::Status) -> Option<Message> {
    let ereignis = Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    });
    app::taste(ereignis, status, window::Id::unique())
}

fn zeichen(c: &str) -> Option<Message> {
    druck(
        Key::Character(c.into()),
        Modifiers::empty(),
        event::Status::Ignored,
    )
}

fn benannt(n: keyboard::key::Named) -> Option<Message> {
    druck(Key::Named(n), Modifiers::empty(), event::Status::Ignored)
}

/// Text der Zeile, wie die Liste ihn zeigt (Spalten mit „|“ getrennt).
fn gezeigt(segmente: &[Vec<Stueck>]) -> String {
    segmente
        .iter()
        .map(|s| s.iter().map(|t| t.text.as_str()).collect::<String>())
        .collect::<Vec<_>>()
        .join("|")
}

fn stuecke_der_zeile(app: &App, i: usize, mit_zusaetzen: bool) -> Vec<Vec<Stueck>> {
    let tab = app.projekt().unwrap();
    let z = offen(app).seite.ansicht(i).unwrap();
    let keine: Vec<Box<dyn zusaetze::Zusatz>> = Vec::new();
    let zus = if mit_zusaetzen { &tab.zusaetze } else { &keine };
    stuecke(&z, &zerlegen(&z.text), zus)
}

fn stueck<'a>(segmente: &'a [Vec<Stueck>], text: &str) -> &'a Stueck {
    segmente
        .iter()
        .flatten()
        .find(|s| s.text == text)
        .unwrap_or_else(|| panic!("„{text}“ fehlt in {segmente:#?}"))
}

// ---------- Darstellung ----------

/// Die Zeilen erscheinen ohne Auszeichnungsklammern; Kurzschrift bleibt Platzhalter.
#[test]
fn zeilen_sichtbar_ohne_klammern() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);

    // Zeile 1 „__1878.__“: doppelt = unterstrichen und halbfett.
    let z1 = stuecke_der_zeile(&app, 0, true);
    assert_eq!(gezeigt(&z1), "1878.");
    let s = stueck(&z1, "1878.");
    assert!(s.unterstrichen && s.gewicht == iced::font::Weight::Semibold);

    // Zeile 3: Stelle der Maschine (Bernstein), darüber mit ˄, Spalten an den Tabs.
    let z3 = stuecke_der_zeile(&app, 2, true);
    let text = gezeigt(&z3);
    assert_eq!(text, "unehel. Kind der ˄ledig. Anna Muster|12|3. Jan.");
    for klammer in ['[', ']', '⟨', '⟩', '_', '^', '?'] {
        assert!(!text.contains(klammer), "{klammer} in {text}");
    }
    let unsicher = stueck(&z3, "unehel.");
    assert_eq!(unsicher.grund, Some(stil::BERNSTEIN_GRUND));
    assert_eq!(unsicher.rand, Some(stil::BERNSTEIN_PUNKT));
    assert!(stueck(&z3, "ledig.").klein);
    assert!(!stueck(&z3, "˄").zaehlt, "˄ ist kein Zeichen der Zeile");
    // ⟨Kind⟩ aus Kurzschrift gelesen: kursiv blau über den Zusatz Bildausschnitte.
    let kind = stueck(&z3, "Kind");
    assert!(kind.kursiv);
    assert_eq!(kind.farbe, Some(stil::BLAU));

    // Zeile 4: Stelle des Prüfers violett; die Kurzschrift-Stelle zeigt nie die Lesung
    // der Maschine („Ehefrau“), nur den Platzhalter ∿ (violett über den Zusatz).
    let z4 = stuecke_der_zeile(&app, 3, true);
    let text = gezeigt(&z4);
    assert!(!text.contains("Ehefrau"), "{text}");
    assert!(text.contains("Kd ∿"), "{text}");
    let pruefer = stueck(&z4, "Beispiel");
    assert_eq!(pruefer.grund, Some(stil::VIOLETT_GRUND));
    assert_eq!(pruefer.rand, Some(stil::VIOLETT));
    assert_eq!(stueck(&z4, "∿").farbe, Some(stil::VIOLETT));

    // Zeile 5: ⟨?⟩ bleibt ∿, nie eine Lesung.
    assert_eq!(
        gezeigt(&stuecke_der_zeile(&app, 4, true)),
        "Josef ˄Erfunden ∿ ∿|9"
    );
    // Zeile 6: [?] als „?“ fett.
    let z6 = stuecke_der_zeile(&app, 5, true);
    assert_eq!(gezeigt(&z6), "6. Probezeile ? Maria Probe");
    assert_eq!(stueck(&z6, "?").gewicht, iced::font::Weight::Bold);

    // Ohne Zusätze: kein Kursiv-Blau, die Klammern bleiben trotzdem weg.
    let ohne = stuecke_der_zeile(&app, 2, false);
    assert_eq!(
        gezeigt(&ohne),
        "unehel. Kind der ˄ledig. Anna Muster|12|3. Jan."
    );
    assert!(!stueck(&ohne, "Kind").kursiv);

    // Kopf „<Gruppe> · <Bild>“, „n Zeilen“, nach der Wahl „Zeile i von n“.
    {
        let mut ui = ui(&app);
        ui.find("Band VI · SAM_9001.JPG").expect("Kopf");
        ui.find("12 Zeilen").expect("Zeilenzahl");
        ui.find("Treutlein").expect_err("nichts Erfundenes");
    }
    senden(&mut app, Message::ZeileWaehlen(Some(3)));
    let mut ui = ui(&app);
    ui.find("Zeile 4 von 12").expect("gewählte Zeile");
}

/// Beide unsicher (Maschine und Prüfer): Bernstein-Grund mit violettem Rand;
/// Auszeichnungen rot, Bleistift, gestrichen, umrahmt, überschrieben.
#[test]
fn formate_der_zeile() {
    let seite = Seite::aus_bytes(
        r#"{"zeilen": [{"n": 1, "text": "[?Anna] {rot:Muster} {blei:x} [-weg-] [□Box] [alt→neu] [vunten v]",
            "unsicher": [{"stelle": "[?Anna]", "pruefer": true}]}]}"#
            .as_bytes(),
    )
    .unwrap();
    let z = seite.ansicht(0).unwrap();
    let s = stuecke(&z, &zerlegen(&z.text), &[]);
    assert_eq!(gezeigt(&s), "Anna Muster x weg Box neu ˅unten ");
    let anna = stueck(&s, "Anna");
    assert_eq!(
        (anna.grund, anna.rand),
        (Some(stil::BERNSTEIN_GRUND), Some(stil::VIOLETT))
    );
    assert_eq!(stueck(&s, "Muster").farbe, Some(stil::ROT));
    assert_eq!(stueck(&s, "x").farbe, Some(stil::GEDAEMPFT));
    assert!(stueck(&s, "weg").gestrichen);
    assert_eq!(stueck(&s, "Box").rand, Some(stil::TINTE));
    assert_eq!(stueck(&s, "neu").vorher.as_deref(), Some("alt"));
    assert!(stueck(&s, "unten ").klein);
    // Zeichen zählen wie das Zeilenmodell (für den Doppelklick auf ein Wort).
    assert_eq!(stueck(&s, "Anna").zeichen, 0);
    assert_eq!(stueck(&s, "Muster").zeichen, 5);
}

/// Der Zusatz Bildausschnitte liefert die Formate der Kurzschrift.
#[test]
fn zusatz_formate_kurzschrift() {
    let b = zusaetze::alle()
        .into_iter()
        .find(|z| z.id() == ZusatzId::Bildausschnitte)
        .unwrap();
    let offen = Teil::Text {
        text: "∿".into(),
        formate: vec![Format::AusKurzschrift, Format::KurzOffen],
    };
    let gelesen = Teil::Text {
        text: "Kind".into(),
        formate: vec![Format::AusKurzschrift],
    };
    assert_eq!(
        b.zeilen_format(&offen),
        Some(ZeilenStil {
            farbe: Some(stil::VIOLETT),
            ..ZeilenStil::default()
        })
    );
    assert_eq!(
        b.zeilen_format(&gelesen),
        Some(ZeilenStil {
            farbe: Some(stil::BLAU),
            kursiv: true,
            ..ZeilenStil::default()
        })
    );
    assert_eq!(b.zeilen_format(&Teil::Tab), None);
    // Andere Zusätze liefern nichts.
    for z in zusaetze::alle()
        .iter()
        .filter(|z| z.id() != ZusatzId::Bildausschnitte)
    {
        assert_eq!(z.zeilen_format(&gelesen), None);
    }
}

/// Spaltenanfänge wie pruefen.html:722-725: gemessene `spalten[j]` (auch `spalten[0]`),
/// sonst der n-te Spaltenanfang der Seite, mit `spalten` ohne Wert und ohne
/// `tabstopps` 0,05 + j·0,2; ohne beides fließt die Zeile (Tab 1,4 em). Ein Bruchteil f
/// liegt bei (f − 0,05) / 0,95 · Breite (die Liste beginnt bei 5 % der Seite).
#[test]
fn tab_abstand_nach_spalten() {
    let b = 950.0;
    let nah = |a: &[f32], e: &[f32]| {
        a.len() == e.len() && a.iter().zip(e).all(|(x, y)| (x - y).abs() < 0.01)
    };
    let sp = [Some(0.1), Some(0.525), Some(0.81)];
    let a = spalten_anfaenge(Some(&sp), &[0.3], 3, b).unwrap();
    assert!(nah(&a, &[50.0, 475.0, 760.0]), "{a:?}");
    // Spalte ohne Messung: Spaltenanfang der Seite; ohne den 0,05 + j·0,2.
    let a = spalten_anfaenge(Some(&[Some(0.1), None]), &[0.3], 2, b).unwrap();
    assert!(nah(&a, &[50.0, 250.0]), "{a:?}");
    let a = spalten_anfaenge(Some(&[None, None, None]), &[], 3, b).unwrap();
    assert!(nah(&a, &[0.0, 200.0, 400.0]), "{a:?}");
    // Nur tabstopps: n-ter Tab → n-ter Anfang, danach der letzte.
    let a = spalten_anfaenge(None, &[0.3, 0.525], 4, b).unwrap();
    assert!(nah(&a, &[0.0, 250.0, 475.0, 475.0]), "{a:?}");
    // Fließend: keine Spalten, oder nur ein Teil.
    assert_eq!(spalten_anfaenge(None, &[], 3, b), None);
    assert_eq!(spalten_anfaenge(None, &[0.3], 1, b), None);

    // Platz je Spalte bis zum nächsten Anfang; eine Spalte, die schon passt, bleibt,
    // wo sie ist (kein zusätzliches Zeichen Abstand).
    let l = zeilen_layout(&[0.0, 475.0], &[100.0, 50.0], b);
    assert_eq!((l[0].x, l[1].x), (0.0, 475.0));
    assert!(l.iter().all(|a| a.passt && a.faktor == 1.0));
}

/// R39: Eine Handschriftzeile bleibt eine Zeile. Zu breite Abschnitte werden kleiner
/// gesetzt (bis 55 %); reicht das nicht, endet die inaktive Zeile mit „…“ und zeigt den
/// ganzen Text im Tooltip, die aktive bleibt einzeilig, zeigt alles und scrollt waagerecht.
#[test]
fn lange_zeile_nie_ohne_hinweis_versteckt() {
    let b = 600.0;
    // Etwas zu breit: kleiner gesetzt, passt.
    let l = zeilen_layout(&[0.0], &[700.0], b);
    assert!(
        l[0].passt && (l[0].faktor - 600.0 / 700.0).abs() < 1e-3,
        "{l:?}"
    );
    // Viel zu breit: 55 %, passt nicht.
    let l = zeilen_layout(&[0.0], &[2000.0], b);
    assert!(!l[0].passt && l[0].faktor == 0.55, "{l:?}");

    let lang: String = (0..200)
        .map(|i| char::from(b'a' + (i % 26) as u8))
        .collect();
    let seite = Seite::aus_bytes(
        format!(
            r#"{{"tabstopps": [0.81], "zeilen": [{{"n": 1, "text": "{lang}"}},
                {{"n": 2, "text": "Anna\t{lang}"}}, {{"n": 3, "text": "Kurz\t12"}}]}}"#
        )
        .as_bytes(),
    )
    .unwrap();
    let stopps = [0.81];
    for i in 0..3 {
        let z = seite.ansicht(i).unwrap();
        let t = zerlegen(&z.text);
        let aktiv = darstellung(&z, &t, true, &stopps, b, &[]);
        let inaktiv = darstellung(&z, &t, false, &stopps, b, &[]);
        // Beide: die Höhe einer Zeile, der ganze Text in den Stücken.
        for d in [&aktiv, &inaktiv] {
            assert_eq!(d.hoehe, ZEILE_HOEHE, "eine Handschriftzeile = eine Zeile");
            assert!(gezeigt(&d.segmente).contains(&z.text.replace('\t', "")[..4]));
        }
        assert!(gezeigt(&aktiv.segmente).contains(&lang) || i == 2);
        // Aktiv: nie gekürzt; was nicht passt, scrollt waagerecht.
        assert!(!aktiv.gekuerzt);
        let passt_alles = inaktiv.abschnitte.iter().all(|a| a.passt);
        assert_eq!(aktiv.scrollt, !passt_alles, "Zeile {i}");
        // Inaktiv: kein Abschnitt passt nicht, ohne dass die Zeile es zeigt.
        assert_eq!(inaktiv.gekuerzt, !passt_alles, "Zeile {i}");
        assert!(!inaktiv.scrollt);
        if i < 2 {
            assert!(inaktiv.gekuerzt, "Zeile {i}");
            assert!(inaktiv.voll.contains(&lang), "Tooltip mit dem ganzen Text");
        } else {
            assert!(!inaktiv.gekuerzt && !aktiv.scrollt);
        }
    }
    // Die letzte Spalte bei 0,81 beginnt dort, auch wenn sie lang ist; aktiv ist sie
    // in voller (verkleinerter) Breite gesetzt.
    let z = seite.ansicht(1).unwrap();
    let d = darstellung(&z, &zerlegen(&z.text), true, &stopps, b, &[]);
    let a = &d.abschnitte[1];
    assert!((a.x - (0.81 - 0.05) / 0.95 * b).abs() < 0.01);
    assert!(a.faktor == 0.55 && !a.passt);
    let _ = SCHRIFT;
}

/// Simulator: die inaktive lange Zeile trägt die „…“-Marke, die aktive nicht.
#[test]
fn marke_fuer_gekuerzte_zeile_im_bild() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    let lang: String = "Sehr lange Zeile ".repeat(20);
    offen_mut(&mut app)
        .seite
        .zeile_mut(6)
        .unwrap()
        .insert("text".into(), lang.into());
    {
        let mut ui = ui(&app);
        ui.find("…").expect("Marke an der gekürzten Zeile");
    }
    senden(&mut app, Message::ZeileWaehlen(Some(6)));
    let mut ui = ui(&app);
    ui.find("…").expect_err("aktive Zeile ganz zu sehen");
    drop(ui);
    // Per Tastatur gewechselt: die neue aktive Zeile beginnt links.
    // (Ohne Scrollen der Liste bleibt die Aufgabe: die Zeile nach links.)
    let t = app.update(Message::ZeileRunter);
    assert!(iced_runtime::task::into_stream(t).is_some());
    assert_eq!(offen(&app).auswahl, Some(7));
}

/// Kleinpunkt c: Die Zeilennummer zählt Stellen wie `stellenZahl` (pruefen.html:461):
/// höchstens so viele wie `[?…]` im Text.
#[test]
fn zeilennummer_zaehlt_wie_stellenzahl() {
    let s = Seite::aus_bytes(
        r#"{"zeilen": [{"n": 1, "text": "ohne Stelle", "unsicher": [{"stelle": "[?x]"}]},
            {"n": 2, "text": "[?mit] Stelle", "unsicher": [{"stelle": "[?mit]"}]},
            {"n": 3, "text": "[?⟨Ehe⟩]", "unsicher": [{"stelle": "[?⟨Ehe⟩]", "kurzschrift": true}]}]}"#
            .as_bytes(),
    )
    .unwrap();
    let offen = |i| {
        let z = s.ansicht(i).unwrap();
        hat_offene_stelle(&z)
    };
    assert!(!offen(0), "kein [? im Text");
    assert!(offen(1));
    assert!(!offen(2), "Kurzschrift zählt nicht");
}

// ---------- Trenner zwischen Foto und Abschrift ----------

#[test]
fn teiler_grenzen() {
    // Fenster 1440: Rand 12, Trenner 8, Abstände 2 + 2 → nutzbar 1440 − 24 − 12 = 1404.
    assert!((teiler_anteil(12.0 + 702.0, 1440.0) - 0.5).abs() < 1e-3);
    assert_eq!(teiler_anteil(0.0, 1440.0), 0.25);
    assert_eq!(teiler_anteil(5000.0, 1440.0), 0.75);
    assert_eq!(teiler_anteil(f32::NAN, 1440.0), 0.48, "unsinnig: Standard");
}

/// Ziehen ändert den Anteil des Tabs, Loslassen merkt ihn je Projekt in den
/// Einstellungen; das Foto behält seine Ansicht.
#[test]
fn teiler_ziehen_und_merken() {
    let (_d, a, mut app, daten, arbeit) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    {
        let o = offen_mut(&mut app);
        o.feld = Some(Size::new(600.0, 700.0));
        o.einpassen_offen = false;
        o.ansicht = FotoAnsicht {
            s: 0.4,
            tx: 7.0,
            ty: -30.0,
        };
    }
    senden(&mut app, Message::FensterGroesse(Size::new(1440.0, 900.0)));
    senden(&mut app, Message::TeilerGreifen);
    assert!(app.teiler_zieht);
    // Task 27: rechts steht in Prüfen der Inspektor; er gehört nicht zu Foto und Abschrift.
    let rechts = lesepult_app::inspektor::BREITE + lesepult_app::pruefen::INSPEKTOR_ABSTAND;
    senden(
        &mut app,
        Message::TeilerZiehen(12.0 + 0.6 * (1404.0 - rechts)),
    );
    assert!((app.projekt().unwrap().foto_anteil - 0.6).abs() < 1e-3);
    // Das Feld wird breiter: die Ansicht bleibt (eingepasst wird nur auf Wunsch).
    senden(&mut app, Message::FotoFeld(Size::new(840.0, 700.0)));
    assert_eq!(
        offen(&app).ansicht,
        FotoAnsicht {
            s: 0.4,
            tx: 7.0,
            ty: -30.0,
        }
    );
    senden(&mut app, Message::TeilerLos);
    assert!(!app.teiler_zieht);
    let name = app.projekt().unwrap().projekt.name.clone();
    assert_eq!(app.einstellungen.ansicht[&name].foto_promille, Some(600));
    let gespeichert =
        lesepult_kern::einstellungen::laden(&a.path().join("einstellungen.json")).unwrap();
    assert_eq!(gespeichert.ansicht[&name].foto_promille, Some(600));

    // Wieder geöffnet: der Anteil kommt aus den Einstellungen.
    let mut neu = App::mit_einstellungen(Some(a.path().join("einstellungen.json")));
    neu.projekt_laden_sofort(&daten, &arbeit);
    assert!((neu.projekt().unwrap().foto_anteil - 0.6).abs() < 1e-3);
}

/// Die rechte Spalte lässt sich am linken Rand ziehen; die Breite gilt für alle Projekte.
#[test]
fn rechte_spalte_ziehen() {
    let (_d, a, mut app, daten, arbeit) = app_mit_dickert();
    oeffnen(&mut app, "VI/SAM_9001.json");
    senden(&mut app, Message::FensterGroesse(Size::new(1440.0, 900.0)));
    let anteil = app.projekt().unwrap().foto_anteil;
    let rand = lesepult_app::pruefen::INSPEKTOR_ABSTAND;
    senden(&mut app, Message::SpalteGreifen);
    senden(&mut app, Message::TeilerZiehen(1440.0 - rand - 500.0));
    assert_eq!(app.projekt().unwrap().rechte_spalte, 500.0);
    assert_eq!(app.projekt().unwrap().foto_anteil, anteil);
    senden(&mut app, Message::TeilerLos);
    assert_eq!(app.einstellungen.rechte_spalte, Some(500));
    // Nicht mehr gegriffen; zu weit gezogen bleibt Platz für Foto und Text.
    senden(&mut app, Message::TeilerZiehen(100.0));
    assert_eq!(app.projekt().unwrap().rechte_spalte, 500.0);
    use lesepult_app::inspektor::gezogen;
    assert_eq!(gezogen(100.0, 1440.0), 720.0);
    assert_eq!(gezogen(1400.0, 1440.0), 280.0);

    let mut neu = App::mit_einstellungen(Some(a.path().join("einstellungen.json")));
    neu.projekt_laden_sofort(&daten, &arbeit);
    assert_eq!(neu.projekt().unwrap().rechte_spalte, 500.0);
}

/// R35: Bei kaputten Einstellungen wird auch der Anteil nie gespeichert.
#[test]
fn teiler_speichert_nicht_bei_kaputten_einstellungen() {
    let (_d, daten, arbeit) = gemeinsam::dickert();
    let dir = tempfile::tempdir().unwrap();
    let datei = dir.path().join("einstellungen.json");
    std::fs::write(&datei, "{kaputt").unwrap();
    let mut app = App::mit_einstellungen(Some(datei.clone()));
    app.projekt_laden_sofort(&daten, &arbeit);
    senden(&mut app, Message::FensterGroesse(Size::new(1440.0, 900.0)));
    senden(&mut app, Message::TeilerGreifen);
    senden(&mut app, Message::TeilerZiehen(400.0));
    senden(&mut app, Message::TeilerLos);
    assert_eq!(std::fs::read_to_string(&datei).unwrap(), "{kaputt");
}

// ---------- Navigation ----------

/// n/N wie `naechsteUnsichere` (pruefen.html:1918): rundum, Kurzschrift zählt nicht.
#[test]
fn n_springt_zur_naechsten_stelle() {
    assert!(matches!(zeichen("n"), Some(Message::NaechsteStelle)));
    // ⇧N: `key` ist „n“ mit Umschalt (die Feststelltaste allein gilt nicht, Task 34).
    assert!(matches!(
        druck(
            Key::Character("n".into()),
            Modifiers::SHIFT,
            event::Status::Ignored
        ),
        Some(Message::VorigeStelle)
    ));
    assert!(
        druck(
            Key::Character("n".into()),
            Modifiers::empty(),
            event::Status::Captured
        )
        .is_none(),
        "nicht, wenn ein Feld den Tastendruck hat"
    );

    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    let wo = |app: &App| (offen(app).auswahl, offen(app).stelle);
    senden(&mut app, Message::NaechsteStelle);
    assert_eq!(wo(&app), (Some(2), Some(0)));
    senden(&mut app, Message::NaechsteStelle);
    assert_eq!(wo(&app), (Some(3), Some(0)));
    // Zeile 4, Stelle 2 ist Kurzschrift: übersprungen.
    senden(&mut app, Message::NaechsteStelle);
    assert_eq!(wo(&app), (Some(5), Some(0)));
    senden(&mut app, Message::NaechsteStelle);
    assert_eq!(wo(&app), (Some(2), Some(0)), "rundum");
    senden(&mut app, Message::VorigeStelle);
    assert_eq!(wo(&app), (Some(5), Some(0)));
    // Von einer gewählten Zeile ohne Stelle: die erste Stelle danach.
    senden(&mut app, Message::ZeileWaehlen(Some(3)));
    senden(&mut app, Message::NaechsteStelle);
    assert_eq!(wo(&app), (Some(5), Some(0)));
}

/// ↑/↓ wie pruefen.html:2372-2373: ohne Wahl ↓ die erste, ↑ die letzte Zeile.
#[test]
fn pfeiltasten_waehlen() {
    use keyboard::key::Named;
    assert!(matches!(
        benannt(Named::ArrowDown),
        Some(Message::ZeileRunter)
    ));
    assert!(matches!(benannt(Named::ArrowUp), Some(Message::ZeileHoch)));
    assert!(
        druck(
            Key::Named(Named::ArrowDown),
            Modifiers::COMMAND,
            event::Status::Ignored
        )
        .is_none()
    );

    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::ZeileRunter);
    assert_eq!(offen(&app).auswahl, Some(0));
    senden(&mut app, Message::ZeileRunter);
    assert_eq!(offen(&app).auswahl, Some(1));
    senden(&mut app, Message::ZeileHoch);
    senden(&mut app, Message::ZeileHoch);
    assert_eq!(offen(&app).auswahl, Some(0), "bleibt oben");
    senden(&mut app, Message::ZeileWaehlen(None));
    senden(&mut app, Message::ZeileHoch);
    assert_eq!(offen(&app).auswahl, Some(11), "ohne Wahl: die letzte");
    senden(&mut app, Message::ZeileRunter);
    assert_eq!(offen(&app).auswahl, Some(11), "bleibt unten");
    // Esc hebt die Wahl auf (ohne Menü und Dialog).
    senden(&mut app, Message::MenueSchliessen);
    assert_eq!(offen(&app).auswahl, None);

    // Die gewählte Zeile bleibt sichtbar: liegt sie unter dem Ausschnitt, wird gescrollt.
    {
        let o = offen_mut(&mut app);
        o.liste_oben = 0.0;
        o.liste_hoehe = Some(5.0 * ZEILE_HOEHE);
        o.auswahl = Some(2);
    }
    senden(&mut app, Message::ZeileRunter);
    assert_eq!(offen(&app).liste_oben, 0.0, "noch sichtbar");
    let t = app.update(Message::ZeileRunter);
    assert!(iced_runtime::task::into_stream(t).is_some(), "scrollt");
    assert!(offen(&app).liste_oben > 0.0);

    // Im Workspace Seiten wirken die Tasten nicht.
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Seiten));
    senden(&mut app, Message::ZeileRunter);
    assert_eq!(offen(&app).auswahl, Some(4));
}

/// Bild↑/Bild↓: vorige/nächste Seite im aktuellen Filter der Seitenübersicht.
#[test]
fn blaettern_im_filter() {
    use keyboard::key::Named;
    assert!(matches!(
        benannt(Named::PageDown),
        Some(Message::Blaettern(1))
    ));
    assert!(matches!(
        benannt(Named::PageUp),
        Some(Message::Blaettern(-1))
    ));
    assert_eq!(
        blaettern_ziel(&["a", "b", "c"], "b", 1).as_deref(),
        Some("c")
    );
    assert_eq!(blaettern_ziel(&["a", "b", "c"], "c", 1), None);
    assert_eq!(
        blaettern_ziel(&["a", "b"], "x", 1).as_deref(),
        Some("a"),
        "nicht im Filter: die erste (wie findIndex −1 + 1)"
    );

    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    // „Alle“: 9001 → 9002.
    senden(&mut app, Message::Blaettern(1));
    assert_eq!(offen(&app).rel, SAM_9002);
    senden(&mut app, Message::Blaettern(-1));
    assert_eq!(offen(&app).rel, SAM_9001);
    // „Mit Hinweis“: 9002 hat keine Stelle und keine Frage → übersprungen.
    senden(&mut app, Message::SeitenFilter(SeitenFilter::MitHinweis));
    senden(&mut app, Message::Blaettern(1));
    assert_eq!(offen(&app).rel, SAM_9010);
    senden(&mut app, Message::Blaettern(1));
    assert_eq!(offen(&app).rel, SAM_9010, "am Ende bleibt die Seite");
    senden(&mut app, Message::Blaettern(-1));
    assert_eq!(offen(&app).rel, SAM_9001);
    senden(&mut app, Message::Blaettern(-1));
    assert_eq!(offen(&app).rel, SAM_9001, "am Anfang bleibt die Seite");
}

// ---------- Tasten späterer Tasks, Lupe ----------

#[test]
fn tasten_ohne_fokus() {
    use keyboard::key::Named;
    assert!(matches!(
        benannt(Named::Enter),
        Some(Message::ZeileBearbeiten)
    ));
    assert!(matches!(zeichen("g"), Some(Message::StandUmschalten)));
    assert!(matches!(
        zeichen("s"),
        Some(Message::WorkspaceWaehlen(Workspace::Seiten))
    ));
    assert!(matches!(zeichen("m"), Some(Message::MarkenUmschalten)));
    assert!(matches!(zeichen("0"), Some(Message::FotoEinpassen)));
    assert!(matches!(zeichen("+"), Some(Message::Lupe(f)) if f > 1.0));
    assert!(matches!(zeichen("="), Some(Message::Lupe(f)) if f > 1.0));
    assert!(matches!(zeichen("-"), Some(Message::Lupe(f)) if f < 1.0));
    assert!(matches!(zeichen("/"), Some(Message::SucheFokus)));
    assert!(matches!(
        benannt(Named::Escape),
        Some(Message::MenueSchliessen)
    ));
    // Mit Alt oder Strg gehören die Zeichen nicht der Liste.
    assert!(
        druck(
            Key::Character("n".into()),
            Modifiers::ALT,
            event::Status::Ignored
        )
        .is_none()
    );

    // Lupe: um die Mitte des Foto-Feldes, wie die Knöpfe.
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    {
        let o = offen_mut(&mut app);
        o.bild = Some((
            iced::widget::image::Handle::from_rgba(1, 1, vec![0; 4]),
            1000,
            2000,
        ));
        o.feld = Some(Size::new(600.0, 400.0));
        o.ansicht = FotoAnsicht {
            s: 0.5,
            tx: 0.0,
            ty: 0.0,
        };
    }
    senden(&mut app, Message::Lupe(1.25));
    let a = offen(&app).ansicht;
    assert!((a.s - 0.625).abs() < 1e-4);
    assert!((a.tx - (300.0 - 300.0 * 1.25)).abs() < 1e-3);
    // Enter ohne Wirkung bis Task 25 (g schaltet seit Task 24 den Stand,
    // `tests/speichern.rs`).
    senden(&mut app, Message::ZeileBearbeiten);
    assert!(!offen(&app).geaendert);
}

// ---------- reine Rechnungen: im Foto, Scrollen ----------

/// Zeilen im sichtbaren Ausschnitt des Fotos bekommen den Randbalken.
#[test]
fn im_foto_sichtbare_zeilen() {
    let seite = Seite::aus_bytes(
        r#"{"zeilen": [{"n": 1, "y": 0.1}, {"n": 2, "y": 0.3}, {"n": 3, "y": 0.5},
            {"n": 4}, {"n": 5, "y": 0.9}]}"#
            .as_bytes(),
    )
    .unwrap();
    let bild = Size::new(1000.0, 2000.0);
    let feld = Size::new(500.0, 400.0);
    // s = 0,5: das Feld zeigt 800 Bildpunkte Höhe; ty = −400 → Bild 800 bis 1600.
    let a = FotoAnsicht {
        s: 0.5,
        tx: 0.0,
        ty: -400.0,
    };
    assert_eq!(
        im_foto(&seite, &a, feld, bild),
        vec![false, false, true, false, false]
    );
    let ganz = FotoAnsicht {
        s: 0.2,
        tx: 0.0,
        ty: 0.0,
    };
    assert_eq!(
        im_foto(&seite, &ganz, feld, bild),
        vec![true, true, true, false, true]
    );
    assert_eq!(
        im_foto(&seite, &a, Size::ZERO, bild),
        vec![false; 5],
        "ohne Feld keine"
    );
}

#[test]
fn scroll_haelt_zeile_sichtbar() {
    let h = ZEILE_HOEHE;
    let oben = |i: usize| LISTE_RAND + i as f32 * h;
    // Sichtbar: nichts zu tun.
    assert_eq!(scroll_ziel(2, 0.0, 10.0 * h), None);
    // Darunter: so weit, dass die Zeile und eine weitere zu sehen sind.
    assert_eq!(scroll_ziel(12, 0.0, 10.0 * h), Some(oben(14) - 10.0 * h));
    // Darüber: eine Zeile Luft oben.
    assert_eq!(scroll_ziel(3, 20.0 * h, 10.0 * h), Some(oben(2)));
    assert_eq!(scroll_ziel(0, 5.0 * h, 10.0 * h), Some(0.0));
    // Unbekannte Höhe: nichts.
    assert_eq!(scroll_ziel(30, 0.0, 0.0), None);
}

// ---------- Nachträge aus der Durchsicht von Task 21 ----------

/// b) Pixel-Deltas des Mausrads durch den Skalierungsfaktor (Retina wie die Web-App).
#[test]
fn rad_delta_durch_skalierung() {
    assert_eq!(
        rad_delta(ScrollDelta::Pixels { x: 4.0, y: -60.0 }, 2.0),
        (-2.0, 30.0)
    );
    assert_eq!(
        rad_delta(ScrollDelta::Lines { x: 0.0, y: 1.0 }, 2.0),
        (0.0, -100.0),
        "Zeilen unabhängig von der Skalierung"
    );
    assert_eq!(
        rad_delta(ScrollDelta::Pixels { x: 0.0, y: 10.0 }, 0.0),
        (0.0, -10.0),
        "unsinniger Faktor gilt als 1"
    );
    let (_d, mut app) = leere_app();
    senden(&mut app, Message::Skalierung(2.0));
    assert_eq!(app.skalierung, 2.0);
}

/// a) Karten: Vorschauen für den sichtbaren Bereich schon beim ersten Zeigen und nach
/// einer Größenänderung des Fensters (nicht nur die ersten 24).
#[test]
fn karten_vorschauen_nach_fenstergroesse() {
    let (dir, mut app) = leere_app();
    let daten = leumundsbuch(dir.path(), false);
    app.projekt_laden_sofort(&daten, &dir.path().join("arbeit"));
    // Hohes Fenster: alle 25 Karten sind zu sehen.
    let _ = app.update(Message::FensterGroesse(Size::new(1440.0, 3000.0)));
    let _ = app.update(Message::SeitenKarten(true));
    let tab = app.projekt().unwrap();
    assert_eq!(
        tab.vorschauen_unterwegs() + tab.vorschauen_wartend(),
        25,
        "erstes Zeigen"
    );

    // Nach dem Scrollen nach unten: Fenster wird größer → die neu sichtbaren dazu.
    let (dir2, mut app) = leere_app();
    let daten = leumundsbuch(dir2.path(), false);
    app.projekt_laden_sofort(&daten, &dir2.path().join("arbeit"));
    let _ = app.update(Message::FensterGroesse(Size::new(1440.0, 500.0)));
    let _ = app.update(Message::SeitenKarten(true));
    let vorher = {
        let t = app.projekt().unwrap();
        t.vorschauen_unterwegs() + t.vorschauen_wartend()
    };
    assert!(vorher < 25, "{vorher}");
    let _ = app.update(Message::FensterGroesse(Size::new(1440.0, 3000.0)));
    let t = app.projekt().unwrap();
    assert_eq!(t.vorschauen_unterwegs() + t.vorschauen_wartend(), 25);
}

/// d) Foto kommt nicht: Meldung mit „Erneut versuchen“, das nur das Foto neu lädt
/// (nie die Seite, die ungespeicherte Änderungen haben kann).
#[test]
fn foto_fehler_mit_erneut_versuchen() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    let tab = app.projekt().unwrap().id;
    let t = app.update(Message::BildGeladen {
        tab,
        rel: SAM_9001.into(),
        drehung: 0,
        ungeprueft: None,
        ergebnis: Err("Das Foto kommt nicht (nach 20 s) – der Speicherort antwortet nicht.".into()),
    });
    drop(t);
    let m = app.meldung.clone().expect("Meldung");
    let (titel, aktion) = m.aktion.expect("Aktion");
    assert_eq!(titel, "Erneut versuchen");
    assert!(
        matches!(aktion, Message::FotoErneutLaden(t) if t == tab),
        "{aktion:?}"
    );
    // Auch mit ungespeicherten Änderungen: „Erneut versuchen“ lädt nur das Foto.
    offen_mut(&mut app).geaendert = true;
    senden(&mut app, Message::FotoErneutLaden(tab));
    assert!(offen(&app).geaendert);
    assert_ne!(meldung(&app), UNGESPEICHERT.t());
}

/// e) Kontrast: Absturz und Frist haben verschiedene Texte.
#[test]
fn kontrast_fehlertexte_verschieden() {
    let frist = app::kontrast_fehler(lesepult_kern::datei::FristFehler::Abgelaufen, 20);
    let absturz = app::kontrast_fehler(lesepult_kern::datei::FristFehler::Abgestuerzt, 20);
    assert!(frist.contains("20 s"), "{frist}");
    assert!(absturz.contains("abgestürzt"), "{absturz}");
    assert_ne!(frist, absturz);
}

/// Simulator: die Liste zeichnet sich (Zeilennummern als Text), Klick auf eine Nummer
/// wählt die Zeile.
#[test]
fn liste_klick_waehlt_zeile() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    let mut ui = ui(&app);
    ui.click("11").expect("Zeilennummer");
    let n: Vec<_> = ui.into_messages().collect();
    assert!(
        n.iter()
            .any(|m| matches!(m, Message::ZeileWaehlen(Some(10)))),
        "{n:?}"
    );
}

// ---------- R40: Änderungen und Seitenladen ----------

/// Während eine andere Seite lädt, werden Änderungen abgelehnt (sichtbar); kommt die
/// Seite an, während die alte geändert ist, wird die Ankunft verworfen.
#[test]
fn aenderung_waehrend_seitenladen() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    let stopps_vorher = offen(&app).tabstopps();
    // B öffnen (die Ankunft hängt noch), dann Alt+Klick auf A.
    let laden = app.update(Message::SeiteOeffnen(SAM_9002.into()));
    senden(&mut app, Message::FotoSpalte(0.3));
    assert_eq!(meldung(&app), app::SEITE_LAEDT.t());
    assert_eq!(
        offen(&app).tabstopps(),
        stopps_vorher,
        "nicht still übernommen"
    );
    assert!(!offen(&app).geaendert);
    senden(&mut app, Message::FotoRahmen([0.1, 0.1, 0.3, 0.3]));
    assert_eq!(meldung(&app), app::SEITE_LAEDT.t());
    // B kommt an: A war nicht geändert, also wird B geöffnet.
    gemeinsam::ausfuehren(&mut app, laden);
    assert_eq!(offen(&app).rel, SAM_9002);

    // Ist A doch geändert (etwa über einen Weg ohne Sperre), wird die Ankunft verworfen
    // und die Änderung an A bleibt.
    oeffnen(&mut app, SAM_9001);
    let laden = app.update(Message::SeiteOeffnen(SAM_9010.into()));
    offen_mut(&mut app).aendern(|s| {
        s.doc_mut()
            .insert("tabstopps".into(), serde_json::json!([0.5]));
    });
    gemeinsam::ausfuehren(&mut app, laden);
    assert_eq!(offen(&app).rel, SAM_9001);
    assert!(offen(&app).geaendert);
    assert_eq!(offen(&app).tabstopps(), vec![0.5]);
    assert_eq!(meldung(&app), UNGESPEICHERT.t());
    assert!(app.projekt().unwrap().oeffnet.is_none());
}

/// R40: Auch Zusätze ändern die Seite nicht, solange eine andere lädt.
#[test]
fn zusatz_aendert_nicht_waehrend_seitenladen() {
    use lesepult_app::zusaetze::kontext::KontextMut;
    let mut o = OffeneSeite::neu(
        "a.json".into(),
        Seite::aus_bytes(b"{\"zeilen\": []}").unwrap(),
        None,
    );
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("projekt.json"), r#"{"muster": "frei"}"#).unwrap();
    let p =
        lesepult_kern::ort::projekt_aus_ordner(dir.path(), None, &dir.path().join("a")).unwrap();
    let mut k = KontextMut::neu(&p, Some(&mut o), Workspace::Pruefen);
    k.sperren();
    assert!(!k.seite_aendern(|s| {
        s.doc_mut().insert("x".into(), 1.into());
    }));
    assert!(!o.geaendert);
}
