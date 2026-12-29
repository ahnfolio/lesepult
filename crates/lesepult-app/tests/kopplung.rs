//! Task 23: Foto und Abschrift gekoppelt (Zoom, Ausschnitt, Sprung), abschaltbar.
//!
//! Zahlen wie in `pruefen.html` (`zuZeile`, Zeile 828–833: außerhalb 15–85 % der Höhe →
//! Zeile bei 40 %). Testdaten erfunden (Dickert-Kopie unter `tempfile`, Seiten im Test
//! geschrieben); Einstellungen nur unter `tempfile`.

mod gemeinsam;

use gemeinsam::{app_mit_dickert, leere_app, senden, ui};
use iced::mouse;
use iced::widget::canvas::{Event, Program};
use iced::{Point, Rectangle, Size, Vector, keyboard};
use lesepult_app::abschrift::{KOPF_HOEHE, LISTE_RAND, ZEILE_HOEHE};
use lesepult_app::anordnung::AnordnungNachricht;
use lesepult_app::app::{App, Message, UNGESPEICHERT, Workspace};
use lesepult_app::foto::{FotoAnsicht, rad_delta};
use lesepult_app::kopplung::{
    ERWARTET_MAX, FOTO_OBEN, ListenAusschnitt, ListenRad, Quelle, foto_aus_liste, foto_zu_zeile,
    liste_inhalt, liste_oben_fuer, liste_quelle, liste_ziel, sichtbare_zeilen, sichtbarer_bereich,
    zeilen_im_feld,
};
use lesepult_app::pruefen::OffeneSeite;
use lesepult_kern::seite::Seite;

const SAM_9001: &str = "VI/SAM_9001.json";
const SAM_9002: &str = "VI/SAM_9002.json";

/// Bild der Arbeitskopie und Foto-Feld in allen Abläufen.
const BILD: Size = Size::new(1000.0, 2000.0);
const FELD: Size = Size::new(600.0, 280.0);

fn nah(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

fn seite(json: &str) -> Seite {
    Seite::aus_bytes(json.as_bytes()).unwrap()
}

fn dickert_seite(rel: &str) -> Seite {
    let pfad = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../lesepult-kern/tests/daten/projekte/dickert")
        .join(rel);
    Seite::aus_bytes(&std::fs::read(pfad).unwrap()).unwrap()
}

fn oeffnen(app: &mut App, rel: &str) {
    senden(app, Message::SeiteOeffnen(rel.into()));
    assert_eq!(offen(app).rel, rel, "{:?}", app.meldung);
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

/// Ob ein Task etwas tut (etwa die Liste scrollt).
fn tut_etwas(t: iced::Task<Message>) -> bool {
    iced_runtime::task::into_stream(t).is_some()
}

/// Dickert-App mit SAM_9001 offen in Prüfen, Bild [`BILD`], Feld [`FELD`], Liste 6 Zeilen
/// hoch, Ansicht auf Zeilen 4–7 (Bild-Bruchteile 0,30 bis 0,58 der Höhe).
fn app_mit_ansicht() -> (tempfile::TempDir, tempfile::TempDir, App) {
    let (d, a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
    let o = offen_mut(&mut app);
    o.bild = Some((
        iced::widget::image::Handle::from_rgba(1, 1, vec![0; 4]),
        BILD.width as u32,
        BILD.height as u32,
    ));
    o.feld = Some(FELD);
    o.einpassen_offen = false;
    o.liste_hoehe = Some(6.0 * ZEILE_HOEHE);
    o.liste_oben = 0.0;
    // Das Echo von „nach oben“ beim Öffnen ist schon da.
    o.liste_erwartet.clear();
    o.ansicht = zeilen_4_bis_7();
    (d, a, app)
}

/// Ansicht, auf Zeilen 4–7 gezoomt: aus s = 0,25 um die linke obere Ecke verdoppelt,
/// dann 300 Punkte nach oben verschoben → s = 0,5, Bild 0,30 bis 0,58 der Höhe.
fn zeilen_4_bis_7() -> FotoAnsicht {
    let mut a = FotoAnsicht {
        s: 0.25,
        tx: 0.0,
        ty: 0.0,
    };
    a.zoomen(2.0, Point::ORIGIN);
    a.verschieben(Vector::new(0.0, -300.0));
    a
}

/// Was die Liste nach einem `scroll_to` melden würde (Inhalt: alle Zeilen der Seite).
fn ausschnitt(o: &OffeneSeite, oben: f32) -> ListenAusschnitt {
    ListenAusschnitt {
        oben,
        hoehe: o.liste_hoehe.unwrap(),
        inhalt: 2.0 * LISTE_RAND + o.seite.zeilen_anzahl() as f32 * ZEILE_HOEHE,
    }
}

// ---------- reine Rechnungen ----------

/// Zoom auf die Zeilen 4–7 von SAM_9001 (n = 4 … 7, Index 3 … 6): genau diese sind
/// sichtbar, die Liste stellt Zeile 4 (Index 3) nach oben.
#[test]
fn zoom_zeigt_dieselben_zeilen() {
    let s = dickert_seite(SAM_9001);
    let a = zeilen_4_bis_7();
    let b = sichtbarer_bereich(&a, FELD, BILD);
    assert!(
        (b[0] - 0.0).abs() < 1e-9 && (b[1] - 0.30).abs() < 1e-9,
        "{b:?}"
    );
    assert!(
        (b[2] - 1.2).abs() < 1e-9 && (b[3] - 0.58).abs() < 1e-9,
        "{b:?}"
    );
    let sichtbar = sichtbare_zeilen(&s, b);
    assert_eq!(sichtbar, vec![3, 4, 5, 6]);
    assert_eq!(liste_ziel(&sichtbar, None, 6), Some(3));
    // Die gewählte Zeile bleibt sichtbar: darüber → sie steht oben; darunter → unten.
    assert_eq!(liste_ziel(&sichtbar, Some(1), 6), Some(1));
    assert_eq!(liste_ziel(&sichtbar, Some(10), 6), Some(5));
    assert_eq!(liste_ziel(&sichtbar, Some(5), 6), Some(3), "schon sichtbar");
    // Nichts sichtbar: die Liste bleibt.
    assert_eq!(liste_ziel(&[], Some(5), 6), None);
    // Ohne Bild- oder Feldgröße nichts.
    assert_eq!(
        sichtbare_zeilen(&s, sichtbarer_bereich(&a, FELD, Size::ZERO)),
        Vec::<usize>::new()
    );
}

/// Mit `grundlinie` zählt deren Mitte, nicht `y`.
#[test]
fn grundlinie_statt_y() {
    let s = seite(
        r#"{"zeilen": [
            {"n": 1, "y": 0.9, "grundlinie": [[0.1, 0.42], [0.5, 0.43], [0.9, 0.44]]},
            {"n": 2, "y": 0.45, "grundlinie": [[0.1, 0.9], [0.9, 0.9]]},
            {"n": 3, "y": 0.46},
            {"n": 4}
        ]}"#,
    );
    assert_eq!(sichtbare_zeilen(&s, [0.0, 0.4, 1.0, 0.5]), vec![0, 2]);
    assert_eq!(sichtbare_zeilen(&s, [0.0, 0.85, 1.0, 0.95]), vec![1]);
}

/// Doppelseite: Zeilen mit `seite_teil` nur, wenn ihre Hälfte (bis bzw. ab `bund`)
/// waagerecht im Bereich liegt.
#[test]
fn doppelseite_nur_sichtbare_haelfte() {
    let s = seite(
        r#"{"bund": 0.55, "zeilen": [
            {"n": 1, "y": 0.3, "seite_teil": "links"},
            {"n": 2, "y": 0.3, "seite_teil": "rechts"},
            {"n": 3, "y": 0.32}
        ]}"#,
    );
    assert_eq!(sichtbare_zeilen(&s, [0.0, 0.2, 0.5, 0.4]), vec![0, 2]);
    assert_eq!(sichtbare_zeilen(&s, [0.6, 0.2, 1.0, 0.4]), vec![1, 2]);
    assert_eq!(sichtbare_zeilen(&s, [0.5, 0.2, 0.6, 0.4]), vec![0, 1, 2]);
    // Bereich endet genau am Bund: rechts nicht sichtbar.
    assert_eq!(sichtbare_zeilen(&s, [0.0, 0.2, 0.55, 0.4]), vec![0, 2]);
    // Ohne `bund` gilt 0,5.
    let ohne = seite(
        r#"{"zeilen": [{"n": 1, "y": 0.3, "seite_teil": "links"},
            {"n": 2, "y": 0.3, "seite_teil": "rechts"}]}"#,
    );
    assert_eq!(sichtbare_zeilen(&ohne, [0.52, 0.2, 1.0, 0.4]), vec![1]);
}

/// `zuZeile` (pruefen.html:828-833): außerhalb 15–85 % der Feldhöhe → Zeile bei 40 %.
#[test]
fn auswahl_springt_im_foto() {
    let feld = Size::new(600.0, 400.0);
    let a = FotoAnsicht {
        s: 0.5,
        tx: 7.0,
        ty: 0.0,
    };
    // y = 0,36 → 360 Punkte = 90 % der Höhe → verschoben bis 160 (40 %).
    let neu = foto_zu_zeile(&a, feld, BILD, 0.36).expect("springt");
    assert!(nah(neu.ty, -200.0), "{neu:?}");
    assert!(nah(0.36 * 2000.0 * neu.s + neu.ty, 160.0));
    assert_eq!(
        (neu.s, neu.tx),
        (a.s, a.tx),
        "Maßstab und waagerecht bleiben"
    );
    // y = 0,2 → 200 = 50 %: kein Sprung; ebenso knapp innerhalb 15 % und 85 %.
    assert_eq!(foto_zu_zeile(&a, feld, BILD, 0.2), None);
    assert_eq!(foto_zu_zeile(&a, feld, BILD, 0.061), None);
    assert_eq!(foto_zu_zeile(&a, feld, BILD, 0.339), None);
    assert!(foto_zu_zeile(&a, feld, BILD, 0.059).is_some());
    assert!(foto_zu_zeile(&a, feld, BILD, 0.341).is_some());
    // Darüber: ebenso auf 40 %.
    let oben = FotoAnsicht { ty: -500.0, ..a };
    let neu = foto_zu_zeile(&oben, feld, BILD, 0.1).expect("springt");
    assert!(nah(0.1 * 2000.0 * neu.s + neu.ty, 160.0));

    // In der App: Zeile 12 (y 0,88) liegt weit unter dem Feld → springt auf 40 %.
    let (_d, _a, mut app) = app_mit_ansicht();
    senden(&mut app, Message::ZeileWaehlen(Some(11)));
    let a = offen(&app).ansicht;
    assert!(nah(0.88 * 2000.0 * a.s + a.ty, 0.4 * FELD.height), "{a:?}");
    // Zeile 5 (y 0,39) steht danach weit oben außerhalb → wieder 40 %.
    senden(&mut app, Message::ZeileWaehlen(Some(4)));
    let a = offen(&app).ansicht;
    assert!(nah(0.39 * 2000.0 * a.s + a.ty, 0.4 * FELD.height), "{a:?}");
    // ↑ springt ebenso: Zeile 4 (y 0,325) steht noch im Feld (47 Punkte ≥ 15 %), Zeile 3
    // (y 0,26) darüber → 40 %.
    senden(&mut app, Message::ZeileHoch);
    assert_eq!(offen(&app).ansicht, a, "noch im Feld");
    senden(&mut app, Message::ZeileHoch);
    let a = offen(&app).ansicht;
    assert!(nah(0.26 * 2000.0 * a.s + a.ty, 0.4 * FELD.height), "{a:?}");
}

/// Scrollen der Liste: Foto senkrecht so, dass die oberste Listenzeile oben steht.
#[test]
fn liste_scrollt_foto() {
    let a = FotoAnsicht {
        s: 0.5,
        tx: 10.0,
        ty: -50.0,
    };
    let neu = foto_aus_liste(&a, FELD, BILD, 0.39);
    assert!(nah(neu.ty, FOTO_OBEN - 0.39 * 2000.0 * 0.5), "{neu:?}");
    assert_eq!((neu.s, neu.tx), (a.s, a.tx), "Maßstab bleibt");

    // In der App: Liste von Hand auf Zeile 6 (Index 5) gescrollt.
    let (_d, _a, mut app) = app_mit_ansicht();
    let oben = liste_oben_fuer(5);
    let m = ausschnitt(offen(&app), oben);
    let t = app.update(Message::ListeGescrollt(m));
    assert!(!tut_etwas(t), "das Foto scrollt die Liste nicht zurück");
    let a = offen(&app).ansicht;
    assert!(nah(0.49 * 2000.0 * a.s + a.ty, FOTO_OBEN), "{a:?}");
    assert!(nah(a.s, 0.5));
    assert_eq!(offen(&app).liste_oben, oben);
}

// ---------- Abläufe in der App ----------

/// `FotoZoom` scrollt die Liste genau einmal; das `ListeGescrollt`, das daraus folgt,
/// ist das Echo der Kopplung und bewegt das Foto nicht. Ein Echo, das nie kommt, hängt
/// nichts fest.
#[test]
fn keine_rueckkopplung() {
    let (_d, _a, mut app) = app_mit_ansicht();
    let vorher = offen(&app).ansicht;
    // Zoom um die linke obere Ecke: Zeilen 4–7 bleiben oben → Liste auf Zeile 4.
    let t = app.update(Message::FotoZoom {
        faktor: 1.0,
        um: Point::ORIGIN,
    });
    assert!(tut_etwas(t), "Liste scrollt");
    assert_eq!(offen(&app).liste_oben, liste_oben_fuer(3));
    assert_eq!(offen(&app).ansicht, vorher);

    // Das Echo: Quelle Kopplung, keine Gegenkopplung.
    let echo = ausschnitt(offen(&app), liste_oben_fuer(3));
    assert_eq!(
        liste_quelle(
            &offen(&app).liste_erwartet,
            offen(&app).liste_oben,
            offen(&app).liste_hoehe,
            echo
        ),
        Some(Quelle::Kopplung)
    );
    let t = app.update(Message::ListeGescrollt(echo));
    assert!(!tut_etwas(t));
    assert_eq!(offen(&app).ansicht, vorher, "Echo bewegt das Foto nicht");
    assert!(offen(&app).liste_erwartet.is_empty(), "einmalig");

    // Derselbe Zoom noch einmal: die Liste steht schon richtig, kein neues Scrollen.
    let t = app.update(Message::FotoZoom {
        faktor: 1.0,
        um: Point::ORIGIN,
    });
    assert!(!tut_etwas(t), "kein zweites Scrollen");

    // Verschieben nach unten (Zeilen 8–11 sichtbar) scrollt wieder; das Echo kommt nie,
    // dann scrollt der Nutzer selbst: das Foto folgt trotzdem (nichts hängt fest).
    let t = app.update(Message::FotoVerschieben(Vector::new(0.0, -320.0)));
    assert!(tut_etwas(t));
    let ziel = offen(&app).liste_oben;
    assert!(ziel > liste_oben_fuer(3), "{ziel}");
    let vorher = offen(&app).ansicht;
    let nutzer = ausschnitt(offen(&app), liste_oben_fuer(1));
    let t = app.update(Message::ListeGescrollt(nutzer));
    assert!(!tut_etwas(t), "das Foto scrollt die Liste nicht zurück");
    assert_ne!(offen(&app).ansicht, vorher, "das Foto folgt der Liste");
    assert!(
        offen(&app).liste_erwartet.is_empty(),
        "nicht passend: Warteschlange leer"
    );

    // Ziel hinter dem Ende der Liste: iced meldet den begrenzten Wert; auch das ist Echo.
    let n = offen(&app).seite.zeilen_anzahl();
    let echo_begrenzt = ListenAusschnitt {
        oben: 2.0 * LISTE_RAND + n as f32 * ZEILE_HOEHE - 6.0 * ZEILE_HOEHE,
        ..ausschnitt(offen(&app), 0.0)
    };
    assert_eq!(
        liste_quelle(&[9999.0], 9999.0, Some(6.0 * ZEILE_HOEHE), echo_begrenzt),
        Some(Quelle::Kopplung)
    );
    // Nur eine neue Größe (Fenster, Trenner), Abstand gleich: nichts bewegt sich.
    assert_eq!(
        liste_quelle(
            &[],
            64.0,
            Some(100.0),
            ListenAusschnitt {
                oben: 64.0,
                hoehe: 120.0,
                inhalt: 500.0
            }
        ),
        None
    );
    assert_eq!(
        liste_quelle(
            &[],
            64.0,
            Some(100.0),
            ListenAusschnitt {
                oben: 96.0,
                hoehe: 100.0,
                inhalt: 500.0
            }
        ),
        Some(Quelle::Liste)
    );

    // ↓ scrollt die Liste (gewählte Zeile sichtbar halten) und springt im Foto; das
    // Echo dieses Scrollens bewegt das Foto nicht noch einmal.
    {
        let o = offen_mut(&mut app);
        o.liste_oben = 0.0;
        o.liste_erwartet.clear();
        o.auswahl = Some(6);
    }
    let t = app.update(Message::ZeileRunter);
    assert!(tut_etwas(t));
    let nach_sprung = offen(&app).ansicht;
    let echo = ausschnitt(offen(&app), offen(&app).liste_oben);
    let t = app.update(Message::ListeGescrollt(echo));
    assert!(!tut_etwas(t));
    assert_eq!(offen(&app).ansicht, nach_sprung);
}

/// R42: Überlappende Echos. Zoom (Ziel T1), dann Verschieben (Ziel T2), bevor ein Echo
/// da ist; dann kommen Echo T1 und Echo T2 nacheinander: Beide sind Kopplung, das Foto
/// bleibt. Ein echtes Scrollen danach bewegt das Foto weiterhin.
#[test]
fn ueberlappende_echos() {
    let (_d, _a, mut app) = app_mit_ansicht();
    let t = app.update(Message::FotoZoom {
        faktor: 1.0,
        um: Point::ORIGIN,
    });
    assert!(tut_etwas(t));
    let t1 = offen(&app).liste_oben;
    let t = app.update(Message::FotoVerschieben(Vector::new(0.0, -320.0)));
    assert!(tut_etwas(t));
    let t2 = offen(&app).liste_oben;
    assert_ne!(t1, t2);
    assert_eq!(offen(&app).liste_erwartet, vec![t1, t2]);
    let foto = offen(&app).ansicht;

    let t = app.update(Message::ListeGescrollt(ausschnitt(offen(&app), t1)));
    assert!(!tut_etwas(t));
    assert_eq!(offen(&app).ansicht, foto, "Echo T1 bewegt das Foto nicht");
    assert_eq!(offen(&app).liste_erwartet, vec![t2]);
    assert_eq!(
        offen(&app).liste_oben,
        t2,
        "die Liste ist auf dem Weg zu T2"
    );
    let t = app.update(Message::ListeGescrollt(ausschnitt(offen(&app), t2)));
    assert!(!tut_etwas(t));
    assert_eq!(offen(&app).ansicht, foto, "Echo T2 bewegt das Foto nicht");
    assert!(offen(&app).liste_erwartet.is_empty());

    // Echtes Scrollen danach: das Foto folgt.
    let t = app.update(Message::ListeGescrollt(ausschnitt(
        offen(&app),
        liste_oben_fuer(1),
    )));
    assert!(!tut_etwas(t));
    assert_ne!(offen(&app).ansicht, foto);

    // Ein Echo zu einem jüngeren Ziel entfernt auch alle älteren; eines, das zu keinem
    // passt, leert die Warteschlange. Mehr als ERWARTET_MAX Ziele: die ältesten fallen weg.
    let o = offen_mut(&mut app);
    o.liste_erwartet = vec![32.0, 64.0, 96.0];
    o.liste_oben = 96.0;
    assert_eq!(
        o.liste_gescrollt(ausschnitt(o, 64.0)),
        Some(Quelle::Kopplung)
    );
    assert_eq!(o.liste_erwartet, vec![96.0]);
    assert_eq!(o.liste_oben, 96.0);
    o.liste_erwartet = vec![32.0, 64.0];
    assert_eq!(o.liste_gescrollt(ausschnitt(o, 160.0)), Some(Quelle::Liste));
    assert!(o.liste_erwartet.is_empty());
    for i in 0..(ERWARTET_MAX + 3) {
        o.erwarten(i as f32 * 10.0);
    }
    assert_eq!(o.liste_erwartet.len(), ERWARTET_MAX);
    assert_eq!(o.liste_erwartet[0], 30.0, "die ältesten fallen weg");
}

/// R42: Auch „nach oben“ beim Öffnen einer Seite trägt sein Ziel ein.
#[test]
fn neue_seite_erwartet_nach_oben() {
    let (_d, _a, mut app) = app_mit_ansicht();
    offen_mut(&mut app).liste_oben = liste_oben_fuer(4);
    oeffnen(&mut app, SAM_9002);
    assert_eq!(offen(&app).liste_erwartet, vec![0.0]);
    let a = offen(&app).ansicht;
    let echo = ListenAusschnitt {
        oben: 0.0,
        hoehe: 6.0 * ZEILE_HOEHE,
        inhalt: liste_inhalt(offen(&app).seite.zeilen_anzahl()),
    };
    senden(&mut app, Message::ListeGescrollt(echo));
    assert_eq!(offen(&app).ansicht, a);
    assert!(offen(&app).liste_erwartet.is_empty());
}

/// R43: Gekoppelt folgt die Liste dem Sprung der Auswahl im Foto (die Auswahl bleibt
/// sichtbar); das Echo bewegt das Foto nicht. Springt das Foto nicht, bleibt die Liste.
#[test]
fn auswahl_sprung_liste_folgt() {
    let (_d, _a, mut app) = app_mit_ansicht();
    offen_mut(&mut app).auswahl = Some(6);
    // ↓ → Zeile 8 (y 0,62) springt auf 40 %: sichtbar sind dann Index 6–9.
    let t = app.update(Message::ZeileRunter);
    assert!(tut_etwas(t));
    let o = offen(&app);
    assert_eq!(o.auswahl, Some(7));
    assert!(nah(
        0.62 * 2000.0 * o.ansicht.s + o.ansicht.ty,
        0.4 * FELD.height
    ));
    assert_eq!(
        sichtbare_zeilen(&o.seite, o.sichtbarer_bereich().unwrap()),
        vec![6, 7, 8, 9]
    );
    assert_eq!(
        o.liste_oben,
        liste_oben_fuer(6),
        "dieselben Zeilen wie im Foto"
    );
    let unten = LISTE_RAND + 8.0 * ZEILE_HOEHE - o.liste_oben;
    assert!(unten <= o.liste_hoehe.unwrap(), "Auswahl ganz sichtbar");
    let foto = o.ansicht;
    let echo = ausschnitt(o, o.liste_oben);
    let t = app.update(Message::ListeGescrollt(echo));
    assert!(!tut_etwas(t));
    assert_eq!(offen(&app).ansicht, foto, "Echo bewegt das Foto nicht");
    assert!(offen(&app).liste_erwartet.is_empty());

    // Klick auf Zeile 9 (y 0,685, im Feld bei 177 von 280): kein Sprung, Liste bleibt.
    let t = app.update(Message::ZeileWaehlen(Some(8)));
    assert!(!tut_etwas(t));
    assert_eq!(offen(&app).liste_oben, liste_oben_fuer(6));
    assert_eq!(offen(&app).ansicht, foto);

    // Entkoppelt: springt im Foto, die Liste folgt nicht.
    senden(&mut app, Message::KopplungUmschalten);
    let t = app.update(Message::ZeileWaehlen(Some(0)));
    assert!(!tut_etwas(t));
    assert_eq!(offen(&app).liste_oben, liste_oben_fuer(6));
    assert_ne!(offen(&app).ansicht, foto);
}

/// Kleinpunkte der Durchsicht: Versatz des Listenkopfs, Rand unten, leerer Bereich.
#[test]
fn kopf_rand_und_leerer_bereich() {
    // a) Die oberste Zeile steht im Foto auf derselben Höhe wie in der Liste unter dem
    //    Kopf (Kopf + Linie + Rand + halbe Zeile).
    assert_eq!(FOTO_OBEN, KOPF_HOEHE + 1.0 + LISTE_RAND + ZEILE_HOEHE / 2.0);
    // b) Zeilen im Feld rechnen den Rand oben mit: in 6 Zeilenhöhen passen 5 ganz.
    assert_eq!(zeilen_im_feld(6.0 * ZEILE_HOEHE), 5);
    assert_eq!(zeilen_im_feld(6.0 * ZEILE_HOEHE + LISTE_RAND), 6);
    assert_eq!(zeilen_im_feld(0.0), 1);
    // c) Ohne Bild oder Feld ist der Bereich wirklich leer: auch eine Zeile bei y = 0
    //    (und links bei x = 0) passt nicht.
    let s = seite(r#"{"zeilen": [{"n": 1, "y": 0.0}, {"n": 2, "y": 0.0, "seite_teil": "links"}]}"#);
    let a = FotoAnsicht::default();
    for (feld, bild) in [
        (FELD, Size::ZERO),
        (Size::ZERO, BILD),
        (Size::new(0.0, 100.0), BILD),
    ] {
        let b = sichtbarer_bereich(&a, feld, bild);
        assert!(b[0] > b[2] && b[1] > b[3], "{b:?}");
        assert_eq!(sichtbare_zeilen(&s, b), Vec::<usize>::new());
    }
}

/// Ausgeschaltet: Foto und Liste bewegen sich unabhängig; Zeile wählen springt im Foto
/// weiterhin.
#[test]
fn entkoppelt_unabhaengig() {
    let (_d, _a, mut app) = app_mit_ansicht();
    assert!(app.projekt().unwrap().gekoppelt, "Standard an");
    senden(&mut app, Message::KopplungUmschalten);
    assert!(!app.projekt().unwrap().gekoppelt);
    let t = app.update(Message::FotoZoom {
        faktor: 1.0,
        um: Point::ORIGIN,
    });
    assert!(!tut_etwas(t));
    assert_eq!(offen(&app).liste_oben, 0.0, "Listenziel unverändert");
    let vorher = offen(&app).ansicht;
    let m = ausschnitt(offen(&app), liste_oben_fuer(4));
    senden(&mut app, Message::ListeGescrollt(m));
    assert_eq!(offen(&app).ansicht, vorher, "Liste bewegt das Foto nicht");
    senden(&mut app, Message::ZeileWaehlen(Some(11)));
    let a = offen(&app).ansicht;
    assert!(nah(0.88 * 2000.0 * a.s + a.ty, 0.4 * FELD.height), "{a:?}");
    // Wieder an.
    senden(&mut app, Message::KopplungUmschalten);
    assert!(app.projekt().unwrap().gekoppelt);
}

/// „Gekoppelt“ wird je Projekt in den Einstellungen gemerkt und beim nächsten Öffnen
/// übernommen; eine kaputte Einstellungsdatei wird nie überschrieben (R35).
#[test]
fn gekoppelt_je_projekt_gemerkt() {
    let (_d, a, mut app, daten, arbeit) = app_mit_dickert();
    senden(&mut app, Message::KopplungUmschalten);
    let name = app.projekt().unwrap().projekt.name.clone();
    assert_eq!(app.einstellungen.ansicht[&name].gekoppelt, Some(false));
    let datei = a.path().join("einstellungen.json");
    let gelesen = lesepult_kern::einstellungen::laden(&datei).unwrap();
    assert_eq!(gelesen.ansicht[&name].gekoppelt, Some(false));
    assert!(
        gelesen.gekoppelt,
        "die Vorgabe für andere Projekte bleibt an"
    );

    // Neue App mit derselben Datei: das Projekt öffnet entkoppelt.
    let mut neu = App::mit_einstellungen(Some(datei.clone()));
    neu.projekt_laden_sofort(&daten, &arbeit);
    assert!(!neu.projekt().unwrap().gekoppelt);

    // R35: kaputte Datei bleibt, wie sie ist.
    let (b, _) = leere_app();
    let kaputt = b.path().join("einstellungen.json");
    std::fs::write(&kaputt, "{kaputt").unwrap();
    let mut app = App::mit_einstellungen(Some(kaputt.clone()));
    app.projekt_laden_sofort(&daten, &arbeit);
    senden(&mut app, Message::KopplungUmschalten);
    assert!(!app.projekt().unwrap().gekoppelt, "wirkt trotzdem");
    assert_eq!(std::fs::read_to_string(&kaputt).unwrap(), "{kaputt");
}

/// Der Trenner ändert die Größe des Foto-Feldes: Der sichtbare Bereich rechnet mit der
/// neuen Größe, aber weder die Liste noch die Foto-Ansicht bewegen sich.
#[test]
fn teiler_bewegt_nichts() {
    let (_d, _a, mut app) = app_mit_ansicht();
    senden(&mut app, Message::FensterGroesse(Size::new(1440.0, 900.0)));
    {
        let o = offen_mut(&mut app);
        o.liste_oben = liste_oben_fuer(2);
    }
    let (ansicht, oben) = (offen(&app).ansicht, offen(&app).liste_oben);
    let bereich_vorher = offen(&app).sichtbarer_bereich().unwrap();
    let mut m = lesepult_app::anordnung::masse(app.projekt().unwrap());
    m.anteil = 0.7;
    let t = app.update(Message::Anordnung(AnordnungNachricht::Masse(m)));
    assert!(!tut_etwas(t));
    let t = app.update(Message::FotoFeld(Size::new(800.0, FELD.height)));
    assert!(!tut_etwas(t), "die Liste scrollt nicht");
    senden(&mut app, Message::Anordnung(AnordnungNachricht::Merken));
    assert_eq!(offen(&app).ansicht, ansicht, "Foto-Ansicht bleibt");
    assert_eq!(offen(&app).liste_oben, oben, "Liste bleibt");
    let bereich = offen(&app).sichtbarer_bereich().unwrap();
    assert_eq!(bereich[1], bereich_vorher[1]);
    assert!(
        bereich[2] > bereich_vorher[2],
        "breiteres Feld: {bereich:?} statt {bereich_vorher:?}"
    );
    // Die Liste meldet nur die neue Größe (gleicher Abstand): das Foto bleibt.
    let m = ListenAusschnitt {
        hoehe: 5.0 * ZEILE_HOEHE,
        ..ausschnitt(offen(&app), oben)
    };
    let t = app.update(Message::ListeGescrollt(m));
    assert!(!tut_etwas(t));
    assert_eq!(offen(&app).ansicht, ansicht);
    assert_eq!(offen(&app).liste_hoehe, Some(5.0 * ZEILE_HOEHE));
}

/// Randbalken: Die Liste markiert die Zeilen, die im Foto zu sehen sind, mit derselben
/// Regel wie die Kopplung (Doppelseite: nur die sichtbare Hälfte).
#[test]
fn randbalken_wie_kopplung() {
    let mut o = OffeneSeite::neu(
        "a.json".into(),
        seite(
            r#"{"bund": 0.5, "zeilen": [{"n": 1, "y": 0.3, "seite_teil": "links"},
            {"n": 2, "y": 0.3, "seite_teil": "rechts"}, {"n": 3, "y": 0.9}]}"#,
        ),
        None,
    );
    o.bild = Some((
        iced::widget::image::Handle::from_rgba(1, 1, vec![0; 4]),
        1000,
        1000,
    ));
    o.feld = Some(Size::new(400.0, 400.0));
    // s = 1: Feld zeigt x 0–0,4 und y 0–0,4.
    o.ansicht = FotoAnsicht {
        s: 1.0,
        tx: 0.0,
        ty: 0.0,
    };
    assert_eq!(o.im_foto(), vec![true, false, false]);
    o.feld = None;
    assert_eq!(o.im_foto(), vec![false; 3], "ohne Feld keine");
}

/// Strg/Cmd+Mausrad über der Abschrift zoomt das Foto um die Mitte seines Feldes; die
/// Pixel des Rads werden wie im Foto durch den Skalierungsfaktor geteilt.
#[test]
fn strg_rad_ueber_abschrift_zoomt_foto() {
    let rad = ListenRad {
        feld: Some(FELD),
        skalierung: 2.0,
    };
    let bounds = Rectangle::new(Point::new(800.0, 100.0), Size::new(500.0, 600.0));
    let drin = mouse::Cursor::Available(Point::new(900.0, 300.0));
    let mut z = <ListenRad as Program<Message>>::State::default();
    let rad_ereignis = Event::Mouse(mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -100.0 },
    });
    let senden_an = |z: &mut keyboard::Modifiers, e: &Event, c: mouse::Cursor| {
        rad.update(z, e, bounds, c).map(|a| a.into_inner())
    };
    // Ohne Strg/Cmd: nichts (die Liste scrollt selbst).
    assert!(senden_an(&mut z, &rad_ereignis, drin).is_none());
    let tasten = Event::Keyboard(keyboard::Event::ModifiersChanged(
        keyboard::Modifiers::COMMAND,
    ));
    assert!(senden_an(&mut z, &tasten, drin).is_none());
    let (m, _, status) = senden_an(&mut z, &rad_ereignis, drin).expect("zoomt");
    let (_, dy) = rad_delta(mouse::ScrollDelta::Pixels { x: 0.0, y: -100.0 }, 2.0);
    match m {
        Some(Message::FotoZoom { faktor, um }) => {
            assert!(nah(faktor, FotoAnsicht::rad_faktor(dy)), "{faktor}");
            assert_eq!(um, Point::new(FELD.width / 2.0, FELD.height / 2.0));
        }
        n => panic!("{n:?}"),
    }
    assert_eq!(status, iced::event::Status::Captured, "Liste scrollt nicht");
    // Außerhalb der Liste: nichts.
    let draussen = mouse::Cursor::Available(Point::new(10.0, 10.0));
    assert!(senden_an(&mut z, &rad_ereignis, draussen).is_none());
    // Ohne Feld (noch kein Foto): nichts.
    let ohne = ListenRad {
        feld: None,
        skalierung: 1.0,
    };
    assert!(ohne.update(&mut z, &rad_ereignis, bounds, drin).is_none());
    // Die Ebene nimmt der Liste den Zeiger nicht (Tooltips, Klick).
    assert_eq!(
        rad.mouse_interaction(&z, bounds, drin),
        mouse::Interaction::None
    );
}

/// „Foto und Text gekoppelt“ in der Auswahl „Ansicht“ (Fußleiste, Task 25o) von Prüfen und
/// Abschreiben.
#[test]
fn werkzeug_gekoppelt() {
    let (_d, _a, mut app) = app_mit_ansicht();
    app.menue = Some(lesepult_app::app::Menue::AnsichtFuss);
    let mut sim = ui(&app);
    sim.click("Foto und Text gekoppelt").expect("in Prüfen");
    let n: Vec<_> = sim.into_messages().collect();
    assert!(
        n.iter().any(|m| matches!(m, Message::KopplungUmschalten)),
        "{n:?}"
    );
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Abschreiben));
    let mut sim = ui(&app);
    assert!(
        sim.find("Ansicht: Spiegelseite · gekoppelt").is_ok(),
        "der Zustand steht auf dem Knopf"
    );
    drop(sim);
    app.menue = Some(lesepult_app::app::Menue::AnsichtFuss);
    let mut sim = ui(&app);
    assert!(
        sim.find("Foto und Text gekoppelt").is_ok(),
        "auch in Abschreiben"
    );
    drop(sim);
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Seiten));
    let mut sim = ui(&app);
    assert!(
        sim.find(lesepult_app::fussleiste::ANSICHT).is_err(),
        "nicht in Seiten"
    );
}

/// Aus Task 22: Wird die Ankunft einer Seite für einen Tab verworfen, der nicht aktiv
/// ist, nennt die Meldung (R38) den Tab und beide Seiten.
#[test]
fn verworfene_ankunft_nennt_tab() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    oeffnen(&mut app, SAM_9001);
    let titel = app.projekt().unwrap().anzeigename().to_string();
    let laden = app.update(Message::SeiteOeffnen(SAM_9002.into()));
    offen_mut(&mut app).aendern(|s| {
        s.doc_mut()
            .insert("tabstopps".into(), serde_json::json!([0.5]));
    });
    senden(&mut app, Message::TabWaehlen(0));
    gemeinsam::ausfuehren(&mut app, laden);
    let text = meldung(&app);
    assert!(text.starts_with(UNGESPEICHERT.t()), "{text}");
    assert!(text.contains(&format!("„{titel}“")), "{text}");
    assert!(
        text.contains("SAM_9001") && text.contains("SAM_9002"),
        "{text}"
    );
    senden(&mut app, Message::TabWaehlen(1));
    assert_eq!(offen(&app).rel, SAM_9001);
    assert!(offen(&app).geaendert);
}

/// Task 34 (R90): Mit der Schriftgröße der Abschrift (13 und 20) ändert sich die
/// Zeilenhöhe der Liste; die Kopplung rechnet mit ihr: Foto → Liste stellt dieselbe
/// Zeile nach oben, Liste → Foto zeigt die oberste Listenzeile auf derselben Höhe, die
/// Auswahl bleibt ganz sichtbar.
#[test]
fn kopplung_bei_schriftgroesse() {
    use lesepult_app::abschrift::zeile_hoehe;
    use lesepult_app::kopplung::{
        foto_oben, liste_inhalt_bei, liste_oben_fuer_bei, oberste_zeile_bei, zeilen_im_feld_bei,
    };
    for (groesse, zh) in [(13u16, 31.0f32), (20, 42.0)] {
        assert_eq!(zeile_hoehe(f32::from(groesse)), zh);
        let (_d, _a, mut app) = app_mit_ansicht();
        senden(&mut app, Message::SchriftgroesseGeaendert(groesse));
        let o = offen(&app);
        assert_eq!(o.schrift, f32::from(groesse));
        assert_eq!(o.zeile_hoehe(), zh);
        // Foto (Zeilen 4–7) → Liste: Zeile 4 (Index 3) oben, in der neuen Zeilenhöhe.
        assert_eq!(o.liste_oben, liste_oben_fuer_bei(3, zh), "Größe {groesse}");
        assert_eq!(oberste_zeile_bei(o.liste_oben, zh), 3);
        offen_mut(&mut app).liste_erwartet.clear();

        // Liste → Foto: von Hand auf Zeile 6 (Index 5, y 0,49) gescrollt.
        let n = offen(&app).seite.zeilen_anzahl();
        let m = ListenAusschnitt {
            oben: liste_oben_fuer_bei(5, zh),
            hoehe: offen(&app).liste_hoehe.unwrap(),
            inhalt: liste_inhalt_bei(n, zh),
        };
        let t = app.update(Message::ListeGescrollt(m));
        assert!(!tut_etwas(t));
        let a = offen(&app).ansicht;
        assert!(nah(0.49 * 2000.0 * a.s + a.ty, foto_oben(zh)), "{a:?}");

        // Auswahl → Foto → Liste: Zeile 8 (Index 7) springt, die Liste hält sie ganz
        // sichtbar.
        offen_mut(&mut app).auswahl = Some(6);
        senden(&mut app, Message::ZeileRunter);
        let o = offen(&app);
        assert_eq!(o.auswahl, Some(7));
        let unten = LISTE_RAND + 8.0 * zh - o.liste_oben;
        assert!(
            unten <= o.liste_hoehe.unwrap() + 0.5,
            "Auswahl ganz sichtbar ({groesse})"
        );
        assert!(
            LISTE_RAND + 7.0 * zh >= o.liste_oben,
            "nicht oben angeschnitten"
        );
        let rows = zeilen_im_feld_bei(o.liste_hoehe.unwrap(), zh);
        assert!(rows >= 1);
    }
}
