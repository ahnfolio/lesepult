//! Task 25g: Spiegelseite – Anzeige, Treffer, Kopplung. Seiten erfunden, keine echten
//! Fotos; alles unter `tempfile`.

mod gemeinsam;

use gemeinsam::{app_mit_dickert, leere_app, senden};
use iced::advanced::text::Paragraph as _;
use iced::{Point, Rectangle, Size};
use lesepult_app::app::{App, Message, Workspace};
use lesepult_app::foto::{Abbildung, FotoAnsicht};
use lesepult_app::pruefen::OffeneSeite;
use lesepult_app::spiegelseite::treffer::{Klick, klick, marke_bei, punkt_von};
use lesepult_app::spiegelseite::zeichnen::{OHNE_LAGE, Strich, grundliste, tooltip_bei};
use lesepult_app::spiegelseite::{
    self, Absatz, BEZUG, Bau, SpiegelNachricht, ZEILENHOEHE, bauen, durchscheinen_an,
    schriften_laden,
};
use lesepult_kern::schreibmarke::Marke;
use lesepult_kern::seite::Seite;
use serde_json::{Value, json};

const SAM_9001: &str = "VI/SAM_9001.json";
/// Größe des gezeichneten Fotos (Bildpunkte).
const BILD: Size = Size {
    width: 1000.0,
    height: 1500.0,
};

fn seite(v: &Value) -> Seite {
    Seite::aus_bytes(v.to_string().as_bytes()).unwrap()
}

/// Abbildung wie im Foto-Feld: Maßstab 1, Ursprung oben links.
fn abbildung() -> Abbildung {
    FotoAnsicht {
        s: 1.0,
        tx: 0.0,
        ty: 0.0,
    }
    .abbildung(Size::new(1100.0, 1600.0), BILD)
}

fn bau(s: &Seite) -> Bau {
    schriften_laden();
    bauen(s, f64::from(BILD.width / BILD.height), &[])
}

/// Erfundene Seite: ein Feld mit zwei Zeilen Text und einer leeren Zeile.
fn feldseite() -> Seite {
    seite(&json!({
        "felder": [{"id": "f-1", "kasten": [0.1, 0.1, 0.9, 0.5]}],
        "zeilen": [
            {"n": 1, "y": 0.15, "x0": 0.12, "x1": 0.6, "text": "Johann Bauer", "feld": "f-1"},
            {"n": 2, "y": 0.20, "x0": 0.12, "x1": 0.8, "text": "", "feld": "f-1"},
            {"n": 3, "y": 0.25, "x0": 0.12, "x1": 0.7, "text": "Anna Muster", "feld": "f-1"}
        ]
    }))
}

/// Bruchteile → Feldpunkt.
fn pt(a: &Abbildung, x: f64, y: f64) -> Point {
    let (fx, fy) = a.bruch_zu_feld(x, y);
    Point::new(fx, fy)
}

/// Breite eines Textes in der Schrift der Spiegelseite bei der Bezugsgröße.
fn breite(text: &str) -> f32 {
    schriften_laden();
    Absatz::with_text(iced::advanced::Text {
        content: text,
        bounds: Size::INFINITE,
        size: BEZUG.into(),
        line_height: iced::widget::text::LineHeight::Relative(ZEILENHOEHE),
        font: gestalt::stil::SANS,
        align_x: iced::advanced::text::Alignment::Left,
        align_y: iced::alignment::Vertical::Top,
        shaping: iced::advanced::text::Shaping::Advanced,
        wrapping: iced::advanced::text::Wrapping::None,
    })
    .min_width()
}

/// Feldpunkt rechts im `n`-ten Zeichen von „Johann Bauer“ (Zeile 0 der Seite), gerechnet
/// unabhängig vom Treffer: Die Zeile steht um ihre Mitte gedreht, ihr Text reicht von
/// `x0` bis `x1` des Teils.
fn auf_zeichen(b: &Bau, a: &Abbildung, n: usize) -> Point {
    nach_zeichen(b, a, n, 0.25)
}

/// Feldpunkt hinter dem `n`-ten Zeichen, um `zurueck` Zeichenbreiten zurück.
fn nach_zeichen(b: &Bau, a: &Abbildung, n: usize, zurueck: f32) -> Point {
    let zs = &b.zeilen[0].satz;
    let teil = &zs.teile[0];
    let (w, h) = (a.bild_breite * a.s, a.bild_hoehe * a.s);
    let mitte = ((zs.x0 + zs.x1) / 2.0) as f32;
    let k = zs.groesse as f32 * h / BEZUG;
    let voll = breite("Johann Bauer");
    let dehnung = (teil.x1 - teil.x0) as f32 * w / (voll * k);
    let davor = breite(&"Johann Bauer"[..n]);
    let zeichen = breite(&"Johann Bauer"[n - 1..n]);
    let u = (teil.x0 as f32 - mitte) * w + (davor - zeichen * zurueck) * k * dehnung;
    let p = pt(a, f64::from(mitte), zs.y);
    let (sin, cos) = (zs.winkel as f32).sin_cos();
    Point::new(p.x + u * cos, p.y + u * sin)
}

fn offen(app: &App) -> &OffeneSeite {
    app.projekt().unwrap().offen.as_ref().unwrap()
}

fn offen_mut(app: &mut App) -> &mut OffeneSeite {
    app.projekt_mut().unwrap().offen.as_mut().unwrap()
}

fn oeffnen(app: &mut App, rel: &str) {
    senden(app, Message::WorkspaceWaehlen(Workspace::Pruefen));
    senden(app, Message::SeiteOeffnen(rel.into()));
    assert_eq!(offen(app).rel, rel);
}

/// Ein Foto der Seite, ohne Datei (nur die Größe zählt).
fn foto_setzen(o: &mut OffeneSeite, feld: Size) {
    let pixel = vec![255u8; 4 * 4 * 4];
    o.bild = Some((
        iced::widget::image::Handle::from_rgba(4, 4, pixel),
        BILD.width as u32,
        BILD.height as u32,
    ));
    o.feld = Some(feld);
    o.spiegel_feld = Some(feld);
}

// ---------- Anzeige ----------

#[test]
fn leere_zeile_als_schreiblinie() {
    let s = feldseite();
    let b = bau(&s);
    assert!(!b.zeilen[0].leer && b.zeilen[1].leer && !b.zeilen[2].leer);
    let a = abbildung();
    let liste = grundliste(&b, &a);
    let linien: Vec<(Point, Point)> = liste
        .iter()
        .filter_map(|s| match s {
            Strich::Linie {
                von,
                bis,
                gepunktet: true,
                ..
            } => Some((*von, *bis)),
            _ => None,
        })
        .collect();
    assert_eq!(linien.len(), 1, "nur die leere Zeile: {linien:?}");
    let (von, bis) = linien[0];
    assert!(
        (von.x - 120.0).abs() < 1.0 && (bis.x - 800.0).abs() < 1.0,
        "{von:?} {bis:?}"
    );
    let abstand = 0.05 * 1500.0;
    assert!(
        (von.y - 300.0).abs() < abstand / 2.0,
        "auf der Höhe der Zeile: {von:?}"
    );
    // Kleine Zeilennummer am Rand, links vor der Linie.
    let nummer = liste.iter().find_map(|s| match s {
        Strich::Schrift { text, ort, .. } if text == "2" => Some(*ort),
        _ => None,
    });
    let nummer = nummer.expect("Zeilennummer 2");
    assert!(nummer.x < 120.0 && (nummer.y - 300.0).abs() < abstand / 2.0);
    // Felder blass umrandet.
    assert!(
        liste.iter().any(|s| matches!(s, Strich::Umriss { .. })),
        "Feld umrandet"
    );
}

#[test]
fn durchscheinen_standard_bei_leerer_seite() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    let an = |app: &App| durchscheinen_an(app.projekt().unwrap(), offen(app));
    assert!(!an(&app), "Seite mit Text: aus, solange nichts gewählt ist");
    offen_mut(&mut app).seite = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "text": ""}, {"n": 2, "y": 0.2, "text": "  "}]}));
    assert!(an(&app), "Seite ohne Text: an");
    offen_mut(&mut app).seite = seite(&json!({"zeilen": []}));
    assert!(an(&app), "Seite ganz ohne Zeilen: an");
    // Ausschalten auf der leeren Seite wirkt und wird gemerkt.
    senden(&mut app, Message::Spiegel(SpiegelNachricht::Durchscheinen));
    assert!(!an(&app));
    let name = app.projekt().unwrap().projekt.name.clone();
    assert_eq!(app.einstellungen.ansicht[&name].durchscheinen, Some(false));
    senden(&mut app, Message::Spiegel(SpiegelNachricht::Durchscheinen));
    assert!(an(&app));
    assert_eq!(app.einstellungen.ansicht[&name].durchscheinen, Some(true));
    // Zuletzt gewählt „an“: gilt nun auch für Seiten mit Text.
    offen_mut(&mut app).seite = seite(&json!({"zeilen": [{"n": 1, "y": 0.1, "text": "Text"}]}));
    assert!(an(&app));
}

#[test]
fn ohne_lage_markiert() {
    let s = seite(&json!({
        "bild": "a.jpg",
        "felder": [{"id": "f-1", "kasten": [0.1, 0.1, 0.9, 0.5]}],
        "zeilen": [
            {"n": 1, "y": 0.15, "x0": 0.12, "x1": 0.6, "text": "mit Lage", "feld": "f-1"},
            {"n": 2, "text": "ohne Lage", "feld": "f-1"}
        ]
    }));
    let b = bau(&s);
    assert!(b.zeilen[1].satz.ohne_lage);
    let a = abbildung();
    let liste = grundliste(&b, &a);
    let bernstein = liste
        .iter()
        .filter(|s| {
            matches!(s, Strich::Flaeche { farbe, .. } if *farbe == gestalt::stil::BERNSTEIN_GRUND)
        })
        .count();
    assert_eq!(bernstein, 1, "nur die Zeile ohne Lage ist unterlegt");
    let y = b.zeilen[1].satz.y;
    assert_eq!(tooltip_bei(&b, &a, pt(&a, 0.3, y)), Some(OHNE_LAGE.t()));
    assert_eq!(OHNE_LAGE.t(), "ohne Lage im Foto");
    assert_eq!(tooltip_bei(&b, &a, pt(&a, 0.3, 0.15)), None);
}

#[test]
fn quelltext_zeile_mit_klammern() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.9, "text": "[?a [-b]"},
        {"n": 2, "y": 0.2, "x0": 0.1, "x1": 0.9, "text": "_gut_"}]}));
    let b = bau(&s);
    let q = &b.zeilen[0];
    assert!(q.satz.quelltext);
    let text: String = q.teile.iter().map(|t| t.text.as_str()).collect();
    assert_eq!(text, "[?a [-b]", "mit Klammern");
    assert!(
        q.teile
            .iter()
            .flat_map(|t| &t.laeufe)
            .all(|l| l.font == gestalt::stil::MONO),
        "Quelltext in Mono"
    );
    let g = &b.zeilen[1];
    let text: String = g.teile.iter().map(|t| t.text.as_str()).collect();
    assert_eq!(text, "gut", "darstellbare Zeile ohne Klammern");
    assert!(
        g.teile[0]
            .laeufe
            .iter()
            .all(|l| l.font != gestalt::stil::MONO)
    );
    assert!(
        g.teile[0].laeufe[0].stil.unterstrichen,
        "Auszeichnung als Format"
    );
}

#[test]
fn kurzschrift_nur_platzhalter() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.9, "text": "Anna [?Musterfrau] Bauer",
         "unsicher": [{"stelle": "[?Musterfrau]", "kurzschrift": true}]},
        {"n": 2, "y": 0.2, "x0": 0.1, "x1": 0.9, "text": "geb. ⟨?⟩ Bauer"},
        // Fix-Runde 1: Quelltext-Zeile (Modell lehnt ab) mit Kurzschrift-Stelle.
        {"n": 3, "y": 0.3, "x0": 0.1, "x1": 0.9, "text": "Anna [?Musterfrau] [?a ⟨Musterb⟩",
         "unsicher": [{"stelle": "[?Musterfrau]", "kurzschrift": true}]}]}));
    let b = bau(&s);
    assert!(b.zeilen[2].satz.quelltext);
    let gezeigt: Vec<String> = b
        .zeilen
        .iter()
        .map(|z| z.teile.iter().map(|t| t.text.as_str()).collect())
        .collect();
    assert_eq!(
        gezeigt,
        vec!["Anna ∿ Bauer", "geb. ∿ Bauer", "Anna [?∿] [?a ⟨∿⟩"]
    );
    for l in b.zeilen[2].teile.iter().flat_map(|t| &t.laeufe) {
        assert!(!l.text.contains("Muster"), "{l:?}");
        assert_eq!(l.font, gestalt::stil::MONO);
    }
    let a = abbildung();
    for s in grundliste(&b, &a) {
        if let Strich::Schrift { text, .. } = s {
            assert!(!text.contains("Muster"), "{text}");
        }
    }
    // Ein Klick ins Kästchen setzt die Marke davor oder dahinter, nie hinein.
    let z = &b.zeilen[0];
    for dx in [-3.0, 0.0, 3.0] {
        let r = punkt_von(&b, &a, Marke { zeile: 0, pos: 5 }).unwrap();
        let p = Point::new(r.center_x() + 6.0 + dx, r.center_y());
        let m = marke_bei(&b, &a, p).expect("Treffer").marke;
        assert!(m.pos == 5 || m.pos == 15, "{m:?}");
    }
    assert_eq!(z.teile[0].teil.bis, 21);
}

// ---------- Treffer ----------

#[test]
fn treffer_gerade_zeile() {
    let s = feldseite();
    let b = bau(&s);
    let a = abbildung();
    let p = auf_zeichen(&b, &a, 3);
    assert_eq!(
        marke_bei(&b, &a, p).unwrap().marke,
        Marke { zeile: 0, pos: 3 }
    );
    // Die Schreibmarke steht zwischen dem 3. und 4. Zeichen, auf der Höhe der Zeile.
    let r: Rectangle = punkt_von(&b, &a, Marke { zeile: 0, pos: 3 }).unwrap();
    let grenze = nach_zeichen(&b, &a, 3, 0.0);
    assert!((r.center_x() - grenze.x).abs() < 2.0, "{r:?} {grenze:?}");
    assert!((r.center_y() - 0.15 * 1500.0).abs() < 2.0, "{r:?}");
    assert!(r.height > 10.0);
    // Anfang und Ende der Zeile.
    assert_eq!(marke_bei(&b, &a, pt(&a, 0.115, 0.15)).unwrap().marke.pos, 0);
    assert_eq!(marke_bei(&b, &a, pt(&a, 0.59, 0.15)).unwrap().marke.pos, 12);
}

#[test]
fn treffer_gedrehte_zeile() {
    let w = 3f64.to_radians();
    let dx = 0.48;
    let dy = w.tan() * dx * f64::from(BILD.width / BILD.height);
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.15, "x0": 0.12, "x1": 0.6, "text": "Johann Bauer",
         "grundlinie": [[0.12, 0.17], [0.36, 0.17 + dy / 2.0], [0.6, 0.17 + dy]]},
        {"n": 2, "y": 0.25, "x0": 0.12, "x1": 0.6, "text": "zweite Zeile"}]}));
    let b = bau(&s);
    assert!((b.zeilen[0].satz.winkel - w).abs() < 1e-6);
    let a = abbildung();
    let p = auf_zeichen(&b, &a, 3);
    assert_eq!(
        marke_bei(&b, &a, p).unwrap().marke,
        Marke { zeile: 0, pos: 3 }
    );
    // Ohne Drehung gerechnet läge der Punkt woanders: der Treffer dreht wirklich zurück.
    let p9 = auf_zeichen(&b, &a, 9);
    assert_eq!(
        marke_bei(&b, &a, p9).unwrap().marke,
        Marke { zeile: 0, pos: 9 }
    );
    // Die Schreibmarke ist mitgedreht: ihre Mitte liegt auf der gedrehten Zeile.
    let r = punkt_von(&b, &a, Marke { zeile: 0, pos: 9 }).unwrap();
    let grenze = nach_zeichen(&b, &a, 9, 0.0);
    assert!(
        (r.center_x() - grenze.x).abs() < 2.0 && (r.center_y() - grenze.y).abs() < 2.0,
        "{r:?} {grenze:?}"
    );
}

#[test]
fn treffer_gestauchte_zeile() {
    // Die Zeile ist schmaler als ihr Text: gestaucht (70–100 %).
    let natuerlich = {
        let b = bau(&feldseite());
        b.zeilen[0].satz.teile[0].x1 - b.zeilen[0].satz.teile[0].x0
    };
    let x1 = 0.12 + natuerlich * 0.8;
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.15, "x0": 0.12, "x1": x1, "text": "Johann Bauer"},
        {"n": 2, "y": 0.20, "x0": 0.12, "x1": 0.6, "text": "zweite"}]}));
    let b = bau(&s);
    let teil = &b.zeilen[0].satz.teile[0];
    assert!(teil.skala < 0.85 && teil.skala >= 0.7, "{teil:?}");
    let a = abbildung();
    for n in [3, 7, 11] {
        let p = auf_zeichen(&b, &a, n);
        assert_eq!(
            marke_bei(&b, &a, p).unwrap().marke,
            Marke { zeile: 0, pos: n }
        );
    }
}

// ---------- Klick ----------

#[test]
fn klick_auf_schreiblinie() {
    let s = feldseite();
    let b = bau(&s);
    let a = abbildung();
    for x in [0.15, 0.5, 0.78] {
        assert_eq!(
            klick(&b, &a, pt(&a, x, 0.2)),
            Some(Klick::Marke {
                marke: Marke { zeile: 1, pos: 0 },
                stelle: None
            }),
            "x = {x}"
        );
    }
    // Über das Widget: ein Klick auf die Schreiblinie meldet die Marke an ihrem Anfang.
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    offen_mut(&mut app).seite = feldseite();
    foto_setzen(offen_mut(&mut app), Size::new(700.0, 900.0));
    offen_mut(&mut app).ansicht = FotoAnsicht {
        s: 0.6,
        tx: 10.0,
        ty: 5.0,
    };
    let tab = app.projekt().unwrap();
    let o = offen(&app);
    let mut ui = iced_test::simulator::Simulator::with_size(
        iced::Settings::default(),
        (700.0, 900.0),
        spiegelseite::ansicht(tab, o),
    );
    let ziel = Point::new(10.0 + 0.5 * 1000.0 * 0.6, 5.0 + 0.2 * 1500.0 * 0.6);
    ui.point_at(ziel);
    let _ = ui.simulate([
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position: ziel }),
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)),
        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
            iced::mouse::Button::Left,
        )),
    ]);
    let n: Vec<Message> = ui.into_messages().collect();
    assert!(
        n.iter().any(|m| matches!(
            m,
            Message::Spiegel(SpiegelNachricht::Klick {
                klick: Klick::Marke {
                    marke: Marke { zeile: 1, pos: 0 },
                    ..
                },
                ..
            })
        )),
        "{n:?}"
    );
}

#[test]
fn klick_freie_flaeche_schwebende_marke() {
    let s = feldseite();
    let b = bau(&s);
    let a = abbildung();
    // Nahe einer Zeile (unter ½ Zeilenabstand): in diese Zeile.
    assert!(matches!(
        klick(&b, &a, pt(&a, 0.4, 0.27)),
        Some(Klick::Marke {
            marke: Marke { zeile: 2, .. },
            ..
        })
    ));
    // Weiter weg, aber im Feld: schwebende Marke an dieser Stelle.
    let Some(Klick::Schwebend(sw)) = klick(&b, &a, pt(&a, 0.4, 0.4)) else {
        panic!("schwebende Marke erwartet");
    };
    assert_eq!(sw.feld, 0);
    assert!((sw.lage.y - 0.4).abs() < 1e-3, "{sw:?}");
    assert!((sw.lage.x0.unwrap() - 0.4).abs() < 1e-3, "{sw:?}");
    assert_eq!(sw.lage.x1, Some(0.9), "bis zum Rand des Feldes");
    assert_eq!(
        sw.marke,
        Marke { zeile: 3, pos: 0 },
        "nach der letzten Zeile des Feldes"
    );

    // In der App: die Seite bleibt unverändert (die Zeile entsteht erst mit dem ersten
    // Zeichen, Task 25h).
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    offen_mut(&mut app).seite = feldseite();
    let vorher = offen(&app).seite.clone();
    let revision = offen(&app).revision;
    senden(
        &mut app,
        Message::Spiegel(SpiegelNachricht::Klick {
            klick: Klick::Schwebend(sw.clone()),
            erweitern: false,
        }),
    );
    let o = offen(&app);
    assert_eq!(o.seite, vorher);
    assert_eq!(o.revision, revision);
    assert!(!o.geaendert);
    let marke = o.schreibmarke.as_ref().expect("Schreibmarke");
    assert_eq!(marke.schwebend.as_ref(), Some(&sw));
    assert_eq!(o.auswahl, None, "keine Zeile gewählt");
}

#[test]
fn klick_ausserhalb_naechste_zeile() {
    let s = feldseite();
    let b = bau(&s);
    let a = abbildung();
    // Rechts neben dem Feld auf der Höhe von Zeile 1: deren Ende.
    assert_eq!(
        klick(&b, &a, pt(&a, 0.95, 0.16)),
        Some(Klick::Marke {
            marke: Marke { zeile: 0, pos: 12 },
            stelle: None
        })
    );
    // Weit unter allen Feldern: die nächstgelegene Zeile (die letzte), nie schwebend.
    assert!(matches!(
        klick(&b, &a, pt(&a, 0.3, 0.9)),
        Some(Klick::Marke {
            marke: Marke { zeile: 2, .. },
            ..
        })
    ));
    // Seite ganz ohne Zeilen und Felder: nichts.
    let leer = bau(&seite(&json!({"zeilen": []})));
    assert!(matches!(
        klick(&leer, &a, pt(&a, 0.3, 0.3)),
        None | Some(Klick::Schwebend(_))
    ));
}

#[test]
fn klick_waehlt_zeile_und_foto_folgt() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    {
        let o = offen_mut(&mut app);
        foto_setzen(o, Size::new(700.0, 800.0));
        o.ansicht = FotoAnsicht {
            s: 1.0,
            tx: 0.0,
            ty: -1200.0,
        };
    }
    let y = offen(&app).seite.ansicht(1).unwrap().y.unwrap();
    senden(
        &mut app,
        Message::Spiegel(SpiegelNachricht::Klick {
            klick: Klick::Marke {
                marke: Marke { zeile: 1, pos: 4 },
                stelle: None,
            },
            erweitern: false,
        }),
    );
    let o = offen(&app);
    assert_eq!(o.auswahl, Some(1), "die Zeile der Schreibmarke ist gewählt");
    // Gekoppelt (Standard) ist die Spiegelseite das Foto: die Zeile steht schon da, wo
    // geklickt wurde; nichts verschiebt sich (Fix-Runde 1).
    assert_eq!(o.ansicht.ty, -1200.0, "gekoppelt bleibt die Ansicht");
    // Entkoppelt folgt das Foto der Zeile, die Spiegelseite bleibt.
    senden(&mut app, Message::KopplungUmschalten);
    let spiegel = offen(&app).spiegel_ansicht;
    senden(
        &mut app,
        Message::Spiegel(SpiegelNachricht::Klick {
            klick: Klick::Marke {
                marke: Marke { zeile: 1, pos: 4 },
                stelle: None,
            },
            erweitern: false,
        }),
    );
    let o = offen(&app);
    let ym = (y * 1500.0) as f32 * o.ansicht.s + o.ansicht.ty;
    assert!((ym - 0.4 * 800.0).abs() < 1.0, "Foto folgt: {ym}");
    assert_eq!(o.spiegel_ansicht, spiegel, "die Spiegelseite bleibt");
    assert_eq!(
        o.schreibmarke.as_ref().unwrap().auswahl.marke,
        Marke { zeile: 1, pos: 4 }
    );
    // Klick auf eine Unsicher-Stelle wählt sie (Inspektor wie bisher).
    senden(
        &mut app,
        Message::Spiegel(SpiegelNachricht::Klick {
            klick: Klick::Marke {
                marke: Marke { zeile: 2, pos: 3 },
                stelle: Some(0),
            },
            erweitern: false,
        }),
    );
    assert_eq!(
        (offen(&app).auswahl, offen(&app).stelle),
        (Some(2), Some(0))
    );
    // Ziehen markiert; die Auswahl reicht vom Anker bis zur Marke.
    senden(
        &mut app,
        Message::Spiegel(SpiegelNachricht::Ziehen(Marke { zeile: 3, pos: 2 })),
    );
    let sm = offen(&app).schreibmarke.clone().unwrap();
    assert_eq!(sm.auswahl.anker, Marke { zeile: 2, pos: 3 });
    assert_eq!(sm.auswahl.marke, Marke { zeile: 3, pos: 2 });
    // Hover über einer Zeile hebt ihren Kasten im Foto hervor.
    senden(&mut app, Message::Spiegel(SpiegelNachricht::Hover(Some(1))));
    assert_eq!(offen(&app).spiegel_hover, Some(1));
}

#[test]
fn doppelklick_waehlt_wort() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    offen_mut(&mut app).seite = feldseite();
    senden(
        &mut app,
        Message::Spiegel(SpiegelNachricht::Doppelklick(Marke { zeile: 0, pos: 8 })),
    );
    let a = offen(&app).schreibmarke.clone().unwrap().auswahl;
    assert_eq!(
        (a.anker, a.marke),
        (Marke { zeile: 0, pos: 7 }, Marke { zeile: 0, pos: 12 })
    );
}

/// Fix-Runde 1: Ein Klick nahe dem oberen Rand der Spiegelseite verschiebt die gekoppelte
/// Ansicht nicht; ein Doppelklick dort trifft dasselbe Wort.
#[test]
fn klick_am_rand_verschiebt_nichts() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    offen_mut(&mut app).seite = feldseite();
    {
        let o = offen_mut(&mut app);
        foto_setzen(o, Size::new(700.0, 800.0));
        // Zeile 0 (y = 0,15) steht bei 5 % der Höhe.
        o.ansicht = FotoAnsicht {
            s: 1.0,
            tx: 0.0,
            ty: 0.05 * 800.0 - 0.15 * 1500.0,
        };
    }
    let a_von = |app: &App| {
        let o = offen(app);
        o.spiegel_sicht(app.projekt().unwrap().gekoppelt)
            .abbildung(Size::new(700.0, 800.0), BILD)
    };
    let b = bau(&feldseite());
    let a = a_von(&app);
    let p = pt(&a, 0.42, 0.15);
    let Some(Klick::Marke { marke, .. }) = klick(&b, &a, p) else {
        panic!("Treffer erwartet");
    };
    assert_eq!(marke.zeile, 0);
    let vorher = offen(&app).ansicht;
    senden(
        &mut app,
        Message::Spiegel(SpiegelNachricht::Klick {
            klick: Klick::Marke {
                marke,
                stelle: None,
            },
            erweitern: false,
        }),
    );
    assert_eq!(offen(&app).ansicht, vorher, "die Ansicht bleibt");
    // Der zweite Klick des Doppelklicks trifft an derselben Stelle dieselbe Marke.
    let Some(Klick::Marke { marke: zweite, .. }) = klick(&b, &a_von(&app), p) else {
        panic!("Treffer erwartet");
    };
    assert_eq!(zweite, marke);
    senden(
        &mut app,
        Message::Spiegel(SpiegelNachricht::Doppelklick(zweite)),
    );
    let au = offen(&app).schreibmarke.clone().unwrap().auswahl;
    assert_eq!((au.anker.pos, au.marke.pos), (7, 12), "das Wort „Bauer“");
    assert_eq!(offen(&app).ansicht, vorher);
}

/// R73: Die gezeichnete Stauchung bleibt in 70–140 % der natürlichen Breite; hat der Satz
/// 1,0 gewählt, steht der Teil in natürlicher Breite (auch mit kleinem Hochgestelltem).
#[test]
fn stauchung_in_grenzen() {
    use lesepult_app::spiegelseite::treffer::{teil_lage, zeilen_lage};
    let s = seite(&json!({"zeilen": [
        // Viel Platz: der Satz wählt 1,0 (über 140 %).
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.95, "text": "Anna [^ledig^] Muster"},
        // Knapp über natürlich: der Satz wählt bis 1,4.
        {"n": 2, "y": 0.15, "x0": 0.1, "x1": 0.4, "text": "Anna [^ledig^] Muster"},
        {"n": 3, "y": 0.2, "x0": 0.1, "x1": 0.5, "text": "[?a [-b] Quelltext"}]}));
    let b = bau(&s);
    let a = abbildung();
    let faktor = |z: usize| {
        let zb = &b.zeilen[z];
        let zl = zeilen_lage(zb, &a);
        teil_lage(&zl, &zb.teile[0]).sx / zl.k
    };
    assert_eq!(b.zeilen[0].satz.teile[0].skala, 1.0);
    assert!(
        (faktor(0) - 1.0).abs() <= 0.01,
        "natürliche Breite: {}",
        faktor(0)
    );
    for z in 0..3 {
        let f = faktor(z);
        assert!((0.7 - 1e-4..=1.4 + 1e-4).contains(&f), "Zeile {z}: {f}");
    }
}

/// Fix-Runde 1: Die Erklärung auf der leeren Seite steht nur im Tooltip.
#[test]
fn leere_seite_erklaerung_nur_tooltip() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    offen_mut(&mut app).seite = seite(&json!({"bild": "a.jpg", "zeilen": []}));
    let tab = app.projekt().unwrap();
    let mut ui = iced_test::simulator::Simulator::with_size(
        iced::Settings::default(),
        (700.0, 900.0),
        spiegelseite::ansicht(tab, offen(&app)),
    );
    ui.find("Felder und Zeilen aus dem Foto …").expect("Knopf");
    ui.find("Die Erkennung findet sie im Foto; danach in eine Zeile klicken und schreiben.")
        .expect_err("Erklärung nur als Tooltip");
}

// ---------- Umschalter ----------

#[test]
fn umschalter_gemerkt_je_projekt() {
    let (_d, a, mut app, daten, arbeit) = app_mit_dickert();
    assert!(app.projekt().unwrap().spiegel, "Standard: Spiegelseite");
    senden(&mut app, Message::Spiegel(SpiegelNachricht::Umschalten));
    assert!(!app.projekt().unwrap().spiegel);
    let name = app.projekt().unwrap().projekt.name.clone();
    assert_eq!(app.einstellungen.ansicht[&name].spiegelseite, Some(false));
    let datei = a.path().join("einstellungen.json");
    let gelesen = lesepult_kern::einstellungen::laden(&datei).unwrap();
    assert_eq!(gelesen.ansicht[&name].spiegelseite, Some(false));
    // Neue App mit derselben Datei: das Projekt zeigt die Liste.
    let mut neu = App::mit_einstellungen(Some(datei));
    neu.projekt_laden_sofort(&daten, &arbeit);
    assert!(!neu.projekt().unwrap().spiegel);
    // Ein anderes Projekt beginnt mit der Spiegelseite.
    let (_e, mut andere) = leere_app();
    andere.projekt_laden_sofort(&daten, &arbeit);
    assert!(andere.projekt().unwrap().spiegel);
}

// ---------- Bildschirmfoto ----------

/// Bildschirmfoto der Spiegelseite an einer erfundenen Seite (nicht im normalen Lauf):
/// `cargo test -p lesepult-app --test spiegelseite -- --ignored`; Ausgabe im Ordner aus
/// `SPIEGEL_BILD` (sonst `target/bildschirmfotos/spiegelseite.png`).
#[test]
#[ignore]
fn bildschirmfoto_spiegelseite() {
    use std::borrow::Cow;
    let (_d, _a, mut app, _, arbeit) = app_mit_dickert();
    gemeinsam::testfoto(
        &arbeit.join("_bilder/VI/SAM_9001.jpg"),
        1000,
        1500,
        [236, 230, 214],
    );
    oeffnen(&mut app, SAM_9001);
    let dy = 3f64.to_radians().tan() * 0.5 * (1000.0 / 1500.0);
    offen_mut(&mut app).seite = seite(&json!({
        "felder": [{"id": "f-1", "kasten": [0.06, 0.08, 0.62, 0.42]},
                   {"id": "f-2", "kasten": [0.66, 0.08, 0.95, 0.42]}],
        "zeilen": [
            {"n": 1, "y": 0.11, "x0": 0.08, "x1": 0.55, "text": "__1878.__ Januar", "feld": "f-1"},
            {"n": 2, "y": 0.16, "x0": 0.08, "x1": 0.6, "feld": "f-1",
             "text": "Johann [?Bauer] _Häcker_\t12", "spalten": [0.08, 0.5],
             "unsicher": [{"stelle": "[?Bauer]", "lesarten": ["Bauer", "Baur"]}]},
            {"n": 3, "y": 0.21, "x0": 0.08, "x1": 0.58, "feld": "f-1",
             "text": "Anna [?Musterfrau] [^ledig^] Muster",
             "unsicher": [{"stelle": "[?Musterfrau]", "kurzschrift": true}]},
            {"n": 4, "y": 0.26, "x0": 0.08, "x1": 0.58, "text": "", "feld": "f-1"},
            {"n": 5, "y": 0.31, "x0": 0.08, "x1": 0.58, "feld": "f-1",
             "text": "schräg geschriebene [-Zeile-] Zeile",
             "grundlinie": [[0.08, 0.32], [0.58, 0.32 + dy]]},
            {"n": 6, "text": "Zeile ohne Lage", "feld": "f-1"},
            {"n": 7, "y": 0.11, "x0": 0.68, "x1": 0.93, "text": "Zellingen", "feld": "f-2"},
            {"n": 8, "y": 0.16, "x0": 0.68, "x1": 0.93, "text": "", "feld": "f-2"},
            {"n": 9, "y": 0.21, "x0": 0.68, "x1": 0.93, "text": "[?a [-b]", "feld": "f-2"}
        ]
    }));
    offen_mut(&mut app).revision += 1;
    senden(&mut app, Message::FensterGroesse(Size::new(1440.0, 900.0)));
    senden(&mut app, Message::FotoFeld(Size::new(640.0, 760.0)));
    senden(
        &mut app,
        Message::Spiegel(SpiegelNachricht::Feld(Size::new(690.0, 760.0))),
    );
    senden(&mut app, Message::FotoEinpassen);
    senden(
        &mut app,
        Message::Spiegel(SpiegelNachricht::Klick {
            klick: Klick::Marke {
                marke: Marke { zeile: 1, pos: 2 },
                stelle: None,
            },
            erweitern: false,
        }),
    );
    senden(
        &mut app,
        Message::Spiegel(SpiegelNachricht::Ziehen(Marke { zeile: 1, pos: 6 })),
    );
    let settings = iced::Settings {
        fonts: gestalt::stil::SCHRIFTEN
            .iter()
            .map(|f| Cow::Borrowed(*f))
            .collect(),
        default_font: gestalt::stil::SANS,
        antialiasing: true,
        ..Default::default()
    };
    let ziel = std::env::var("SPIEGEL_BILD").map_or_else(
        |_| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/bildschirmfotos/spiegelseite.png")
        },
        std::path::PathBuf::from,
    );
    std::fs::create_dir_all(ziel.parent().unwrap()).unwrap();
    let mut ui =
        iced_test::simulator::Simulator::with_size(settings, gemeinsam::FENSTER, app.view());
    let _ = ui.snapshot(&iced::Theme::Light).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(500));
    let bild = ui.snapshot(&iced::Theme::Light).unwrap();
    let _ = std::fs::remove_file(&ziel);
    let _ = bild.matches_image(ziel.with_extension(""));
}

/// R92/B-I2: Eine Zeile, die auch bei 0,7 nicht in ihren Platz passt, läuft auf der
/// Spiegelseite nie über ihr Ende hinaus (der Kern macht ihre Schrift kleiner, die App
/// klemmt nicht noch einmal auf 0,7).
#[test]
fn zu_lange_zeile_bleibt_im_platz() {
    use lesepult_app::spiegelseite::treffer::{teil_lage, zeilen_lage};
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.7,
         "text": "Johann Georg Muster, Bauer und Häcker zu Zellingen, ledig"},
        {"n": 2, "y": 0.15, "x0": 0.1, "x1": 0.9, "text": "kurz"}]}));
    let b = bau(&s);
    let a = abbildung();
    let zb = &b.zeilen[0];
    assert!(
        zb.teile[0].teil.groesse < 0.99 * zb.satz.groesse
            && zb.teile[0].teil.groesse > 0.61 * zb.satz.groesse,
        "kleinere Schrift: {:?}",
        zb.teile[0].teil
    );
    let zl = zeilen_lage(zb, &a);
    let t = &zb.teile[0];
    let lage = teil_lage(&zl, t);
    let ende = lage.u1(t.breite);
    assert!(
        ende <= zl.u_von(zb.satz.x1) + 1.0,
        "{ende} > {}",
        zl.u_von(zb.satz.x1)
    );
}

/// R104: Eine viel zu schmale erste Spalte wird für sich kleiner; gezeichnet, getroffen und
/// mit der Schreibmarke bezeichnet wird jede Spalte in ihrer eigenen Größe.
#[test]
fn schmale_spalte_treffer_in_jeder_spalte() {
    use lesepult_app::spiegelseite::treffer::{marke_bei, marke_strecke, teil_lage, zeilen_lage};
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.9, "spalten": [0.1, 0.17, 0.6],
         "text": "Johann Georg\tAnna Muster\tHaus 12"},
        {"n": 2, "y": 0.15, "x0": 0.1, "x1": 0.9, "text": "kurz"}]}));
    let b = bau(&s);
    let a = abbildung();
    let zb = &b.zeilen[0];
    let voll = zb.satz.groesse;
    assert!(zb.teile[0].teil.groesse < 0.95 * voll && zb.teile[0].teil.groesse >= 0.599 * voll);
    assert_eq!(zb.teile[1].teil.groesse, voll);
    assert_eq!(zb.teile[2].teil.groesse, voll);
    let zl = zeilen_lage(zb, &a);
    let hoehe = |m: usize| {
        let (o, u) = marke_strecke(&b, &a, Marke { zeile: 0, pos: m }).unwrap();
        (u.y - o.y, o.x)
    };
    // „Haus 12“ beginnt beim Zeichen 25; Klick mitten auf das „u“ → vor oder hinter ihm
    for (teil, text, zeichen) in [
        (0, "Johann Georg", 3),
        (1, "Anna Muster", 6),
        (2, "Haus 12", 2),
    ] {
        let tb = &zb.teile[teil];
        let tl = teil_lage(&zl, tb);
        // unabhängig vom Treffer: Anteil der Textbreite vor dem Zeichen, etwas hinein
        let davor: String = text.chars().take(zeichen).collect();
        let mit: String = text.chars().take(zeichen + 1).collect();
        let anteil = (breite(&davor) * 0.75 + breite(&mit) * 0.25) / breite(text);
        let x = tb.teil.x0 + (tb.teil.x1 - tb.teil.x0) * f64::from(anteil);
        let q = pt(&a, x, zb.satz.y);
        let t = marke_bei(&b, &a, q).expect("Zeile getroffen");
        assert_eq!(t.marke.pos, tb.teil.von + zeichen, "Teil {teil}");
        // die Schreibmarke steht dort und ist so hoch wie die Schrift des Teils
        let (h, mx) = hoehe(t.marke.pos);
        assert!(
            (mx - q.x).abs() < 0.5 * breite("n") * tl.sx + 1.0,
            "Teil {teil}"
        );
        let soll = tb.teil.groesse as f32 * a.bild_hoehe * a.s;
        assert!((h - soll).abs() < 0.01, "Teil {teil}: {h} {soll}");
    }
}

/// Task 25p (R106 D): Leere Teile vor dem Text nehmen keinen Platz ein, bleiben aber
/// erreichbar: Ein Klick dicht vor dem Text trifft jeden von ihnen, die Schreibmarke steht
/// dort sichtbar an je eigener Stelle, und Tippen schreibt in diese Spalte. Ein Klick auf
/// den Text trifft den Text. Auch auf der schrägen Zeile ohne `x0`/`x1` (Drehpunkt).
#[test]
fn klick_und_marke_im_leeren_teil() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.4, "x1": 0.9, "text": "\t\t\t\t\t\tAnna Muster",
         "grundlinie": [[0.4, 0.1], [0.9, 0.12]]},
        {"n": 2, "y": 0.2, "text": "Georg Probe",
         "grundlinie": [[0.1, 0.2], [0.4, 0.21]]}]}));
    let b = bau(&s);
    let a = abbildung();
    let zb = &b.zeilen[0];
    assert!((zb.satz.teile[6].x0 - 0.4).abs() < 1e-9);
    let mut vorher = f32::NEG_INFINITY;
    for k in 0..6 {
        let m = Marke { zeile: 0, pos: k };
        let r = punkt_von(&b, &a, m).expect("Schreibmarke");
        assert!(r.center_x() > vorher + 0.5, "Marke {k} an eigener Stelle");
        vorher = r.center_x();
        assert_eq!(marke_bei(&b, &a, r.center()).unwrap().marke, m, "Klick {k}");
    }
    let anfang = punkt_von(&b, &a, Marke { zeile: 0, pos: 6 }).unwrap();
    assert!(anfang.center_x() > vorher + 1.0);
    // knapp vor und auf dem ersten Buchstaben: der Text, nicht der leere Teil davor
    for dx in [-1.0, 0.0, 2.0] {
        let q = Point::new(anfang.center_x() + dx, anfang.center_y());
        assert_eq!(marke_bei(&b, &a, q).unwrap().marke.pos, 6, "{dx}");
    }
    // Die Zeile ohne x0/x1 geht durch die Mitte ihrer Grundlinie.
    let zl = lesepult_app::spiegelseite::treffer::zeilen_lage(&b.zeilen[1], &a);
    let soll = pt(&a, 0.25, 0.2);
    assert!((zl.mitte.x - soll.x).abs() < 0.01 && (zl.mitte.y - soll.y).abs() < 0.01);

    // Tippen in einen leeren Teil: der Buchstabe steht in seiner Spalte.
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    offen_mut(&mut app).seite = s;
    let marke = Marke { zeile: 0, pos: 2 };
    senden(
        &mut app,
        Message::Spiegel(SpiegelNachricht::Klick {
            klick: Klick::Marke {
                marke,
                stelle: None,
            },
            erweitern: false,
        }),
    );
    senden(
        &mut app,
        Message::Spiegel(SpiegelNachricht::Tippen("7".into())),
    );
    let anzeige = spiegelseite::bearbeiten::anzeige(offen(&app));
    assert_eq!(
        anzeige.zeile(0).unwrap()["text"].as_str(),
        Some("\t\t7\t\t\t\tAnna Muster")
    );
    let b = bau(&anzeige);
    assert!((b.zeilen[0].satz.teile[2].x0 - 0.4).abs() < 1e-9);
}

/// R107: Ein leerer Teil mit bekannter Spalte weit links vom Text ist dort anklickbar.
#[test]
fn klick_in_leere_spalte_links_vom_text() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.6, "x1": 0.9, "text": "\t\tAnna", "spalten": [0.1, 0.3, 0.6]}]}));
    let b = bau(&s);
    let a = abbildung();
    for (k, x) in [(0, 0.1), (1, 0.3), (2, 0.6)] {
        let m = Marke { zeile: 0, pos: k };
        assert_eq!(marke_bei(&b, &a, pt(&a, x, 0.1)).map(|t| t.marke), Some(m));
        let r = punkt_von(&b, &a, m).unwrap();
        assert!((r.center_x() - pt(&a, x, 0.1).x).abs() < 1.0, "Teil {k}");
    }
    assert_eq!(
        marke_bei(&b, &a, pt(&a, 0.45, 0.1)),
        None,
        "dazwischen frei"
    );
}

/// R108 (M5): Die Klickzone eines leeren Teils weit links vom Text gilt nur, wo keine Zeile
/// selbst steht: Ein Klick auf den Text der linken Zeile trifft sie, auch wenn die rechte
/// auf fast gleicher Höhe dort eine leere Spalte hat.
#[test]
fn klick_auf_nachbartext_geht_vor_leerer_spalte() {
    let zeilen = |links: bool| {
        let mut z = vec![
            json!({"n": 1, "y": 0.1, "x0": 0.6, "x1": 0.9, "text": "\t\tAnna", "spalten": [null, 0.2, null]}),
        ];
        if links {
            z.push(
                json!({"n": 2, "y": 0.103, "x0": 0.1, "x1": 0.4, "text": "Georg Probe und Maria"}),
            );
        }
        z.push(json!({"n": 3, "y": 0.15, "x0": 0.1, "x1": 0.9, "text": "Johann Muster"}));
        seite(&json!({"zeilen": z}))
    };
    let a = abbildung();
    let q = pt(&a, 0.2, 0.1);
    let t = marke_bei(&bau(&zeilen(true)), &a, q).unwrap();
    assert_eq!(t.marke.zeile, 1, "der Text der linken Zeile");
    let t = marke_bei(&bau(&zeilen(false)), &a, q).unwrap();
    assert_eq!(
        t.marke,
        Marke { zeile: 0, pos: 1 },
        "sonst die leere Spalte"
    );
}
