//! Schluss-Review (R94): kein Weg zeigt, kopiert oder meldet die Lesung der Maschine an
//! einer Kurzschrift-Stelle. Je Weg eine Seite mit `null` vor dem Kurzschrift-Eintrag
//! und eine Zeile mit offenem `⟨`. Seiten erfunden, alles unter `tempfile`.

mod gemeinsam;

use std::time::{Duration, Instant};

use gemeinsam::{app_mit_dickert, senden};
use iced::Size;
use lesepult_app::abschrift::{Stueck, stuecke};
use lesepult_app::app::{App, Message, Workspace};
use lesepult_app::pruefen::OffeneSeite;
use lesepult_app::spiegelseite::bearbeiten;
use lesepult_app::spiegelseite::treffer::Klick;
use lesepult_app::spiegelseite::{SpiegelNachricht, bauen, schriften_laden};
use lesepult_kern::auszeichnung::zerlegen;
use lesepult_kern::schreibmarke::Marke;
use lesepult_kern::seite::Seite;
use serde_json::{Value, json};

const SAM_9001: &str = "VI/SAM_9001.json";
const VERBOTEN: [&str; 4] = ["Musterfrau", "Geheim", "Zweit", "Mosterfrau"];

fn seite(v: &Value) -> Seite {
    Seite::aus_bytes(v.to_string().as_bytes()).unwrap()
}

/// Zeile 0: `null` vor dem Kurzschrift-Eintrag; Zeile 1: offenes `⟨` davor; Zeile 2: eine
/// andere Zeile mit derselben Lesung (für das Angebot „Ersetzen“).
fn lecks() -> Seite {
    seite(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.9, "text": "Johann [?Bauer] [?Musterfrau] da",
         "unsicher": [null, {"stelle": "[?Musterfrau]", "kurzschrift": true,
                             "lesarten": ["Musterfrau", "Mosterfrau"]}]},
        {"n": 2, "y": 0.2, "x0": 0.1, "x1": 0.9, "text": "7. ⟨ Pate [?Geheim] ⟨?⟩",
         "unsicher": [{"stelle": "[?Geheim]", "kurzschrift": true, "lesarten": ["Zweit"]}]},
        {"n": 3, "y": 0.3, "x0": 0.1, "x1": 0.9, "text": "Eva [?Musterfrau] und [?Geheim]",
         "unsicher": [{"stelle": "[?Musterfrau]"}, {"stelle": "[?Geheim]"}]}
    ]}))
}

fn offen(app: &App) -> &OffeneSeite {
    app.projekt().unwrap().offen.as_ref().unwrap()
}

fn offen_mut(app: &mut App) -> &mut OffeneSeite {
    app.projekt_mut().unwrap().offen.as_mut().unwrap()
}

fn mit_seite(s: Seite) -> (tempfile::TempDir, tempfile::TempDir, App) {
    let (d, a, mut app, _, _) = app_mit_dickert();
    senden(&mut app, Message::WorkspaceWaehlen(Workspace::Pruefen));
    senden(&mut app, Message::SeiteOeffnen(SAM_9001.into()));
    offen_mut(&mut app).seite = s;
    offen_mut(&mut app).revision += 1;
    let pixel = vec![255u8; 4 * 4 * 4];
    let o = offen_mut(&mut app);
    o.bild = Some((
        iced::widget::image::Handle::from_rgba(4, 4, pixel),
        1000,
        1500,
    ));
    o.feld = Some(Size::new(700.0, 900.0));
    o.spiegel_feld = Some(Size::new(700.0, 900.0));
    (d, a, app)
}

fn spiegel(app: &mut App, n: SpiegelNachricht) {
    senden(app, Message::Spiegel(n));
}

fn klick(app: &mut App, zeile: usize, pos: usize, erweitern: bool) {
    spiegel(
        app,
        SpiegelNachricht::Klick {
            klick: Klick::Marke {
                marke: Marke { zeile, pos },
                stelle: None,
            },
            erweitern,
        },
    );
}

fn pause(app: &mut App) {
    spiegel(
        app,
        SpiegelNachricht::Pause(Instant::now() + Duration::from_millis(1100)),
    );
}

fn ohne_lesung(wo: &str, t: &str) {
    for v in VERBOTEN {
        assert!(!t.contains(v), "{wo}: „{v}“ in „{t}“");
    }
}

fn gezeigt(segmente: &[Vec<Stueck>]) -> String {
    segmente
        .iter()
        .flat_map(|s| s.iter().map(|t| t.text.as_str()))
        .collect()
}

/// Liste und Spiegelseite zeigen nur `∿`.
#[test]
fn liste_und_spiegelseite() {
    let s = lecks();
    for i in 0..2 {
        let z = s.ansicht(i).unwrap();
        let t = gezeigt(&stuecke(&z, &zerlegen(&z.text), &[]));
        ohne_lesung("Liste", &t);
        assert!(t.contains('∿'), "{t}");
    }
    schriften_laden();
    let b = bauen(&s, 1000.0 / 1500.0, &[]);
    for z in &b.zeilen[..2] {
        let t: String = z.teile.iter().map(|t| t.text.as_str()).collect();
        ohne_lesung("Spiegelseite", &t);
    }
}

/// Das Feld und der Quelltext der Liste öffnen eine Zeile mit Kurzschrift nicht (auch
/// nicht über „Zeile im Quelltext bearbeiten“ der Spiegelseite).
#[test]
fn editor_feld_und_quelltext() {
    let (_d, _a, mut app) = mit_seite(lecks());
    for i in 0..2 {
        senden(&mut app, Message::Bearbeiten(i));
        if let Some(e) = app.editor() {
            ohne_lesung("Feld", &e.inhalt.text());
            senden(&mut app, Message::QuelltextUmschalten);
            if let Some(e) = app.editor() {
                ohne_lesung("Quelltext", &e.inhalt.text());
            }
        }
        assert!(app.editor().is_none(), "Zeile {i}: kein Feld");
    }
    klick(&mut app, 0, 0, false);
    spiegel(&mut app, SpiegelNachricht::ImQuelltext);
    if let Some(e) = app.editor() {
        ohne_lesung("Quelltext der Spiegelseite", &e.inhalt.text());
    }
    assert!(app.editor().is_none());
}

/// Kopieren und Ausschneiden schreiben `⟨?⟩`, nie die Lesung.
#[test]
fn zwischenablage() {
    let (_d, _a, mut app) = mit_seite(lecks());
    for i in 0..2 {
        klick(&mut app, i, 0, false);
        let n = lesepult_kern::schreibmarke::zeilen_laenge(&offen(&app).seite, i);
        klick(&mut app, i, n, true);
        let t = bearbeiten::kopiertext(offen(&app)).expect("markiert");
        ohne_lesung("Zwischenablage", &t);
        assert!(t.contains("⟨?⟩"), "{t}");
    }
}

/// „Dein Text: …“ verdeckt die Stelle.
#[test]
fn meldung_dein_text() {
    let (_d, _a, mut app) = mit_seite(lecks());
    klick(&mut app, 0, 0, false);
    senden(
        &mut app,
        Message::Spiegel(SpiegelNachricht::Tippen("X".into())),
    );
    // Die Zeile wird von außen geändert: das Übernehmen scheitert und meldet den Text.
    let z = offen_mut(&mut app).seite.zeile_mut(0).unwrap();
    z.insert("text".into(), json!("Johann [?Bauer] [?Musterfrau] dort"));
    offen_mut(&mut app).revision += 1;
    pause(&mut app);
    let m = app
        .meldung
        .as_ref()
        .map(|m| m.text.clone())
        .unwrap_or_default();
    assert!(m.contains("Dein Text"), "{m}");
    ohne_lesung("Meldung", &m);
}

/// ⌫ nimmt `∿`; das Angebot „Ersetzen“ nennt die Lesung nie.
#[test]
fn kein_ersetzen_nach_loeschen_des_platzhalters() {
    let (_d, _a, mut app) = mit_seite(lecks());
    // „Johann [?Bauer] “ = 7 + 5 + 1 → Platzhalter 13..23
    klick(&mut app, 0, 23, false);
    spiegel(&mut app, SpiegelNachricht::Ruecktaste);
    pause(&mut app);
    klick(&mut app, 2, 0, false);
    assert!(app.fundstellen.is_none(), "kein Angebot mit der Lesung");
}

/// Eingefügtes und die Kreismarke direkt hinter `∿` bleiben außerhalb der Stelle.
#[test]
fn einfuegen_hinter_platzhalter() {
    let (_d, _a, mut app) = mit_seite(lecks());
    klick(&mut app, 0, 23, false);
    spiegel(&mut app, SpiegelNachricht::Einfuegen(Some("Muster".into())));
    pause(&mut app);
    let t = offen(&app).seite.zeile(0).unwrap()["text"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(t.contains("[?Musterfrau]Muster"), "{t}");
    klick(&mut app, 0, 23, false);
    senden(&mut app, Message::KreismarkeEinfuegen);
    pause(&mut app);
    let t = offen(&app).seite.zeile(0).unwrap()["text"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(t.contains("[?Musterfrau](○)"), "{t}");
}

/// F-C1: die Lesart wird erst nach dem Übernehmen der offenen Zeile gelesen und geht nur an
/// die Stelle, die der Reiter beim Klick zeigte.
#[test]
fn lesart_nach_uebernehmen_neu_gelesen() {
    use lesepult_app::inspektor::InspektorNachricht as N;
    use lesepult_kern::zeilenmodell::FormatArt;
    let (_d, _a, mut app) = mit_seite(seite(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.9, "text": "[?Anna] [?Mus] Bauer",
         "unsicher": [{"stelle": "[?Anna]", "lesarten": ["Hanna"]},
                      {"stelle": "[?Mus]", "lesarten": ["Muster"]}]}
    ]})));
    senden(&mut app, Message::Bearbeiten(0));
    offen_mut(&mut app).stelle = Some(0);
    // Im Feld wird „Anna“ zu `∿`: die gezeigte Stelle gibt es nach dem Übernehmen nicht mehr.
    offen_mut(&mut app).editor.as_mut().unwrap().waehlen(0, 4);
    senden(&mut app, Message::Formatieren(FormatArt::Kurzschrift));
    senden(&mut app, Message::Inspektor(N::LesartUebernehmen(0)));
    let t = offen(&app).seite.zeile(0).unwrap()["text"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        t, "⟨?⟩ [?Mus] Bauer",
        "die Lesart ging an eine andere Stelle"
    );
}

/// R93: keine Fremdlesung auf einer Zeile mit Kurzschrift; ohne Kurzschrift bleibt sie.
#[test]
fn keine_fremdlesung_bei_kurzschrift() {
    use lesepult_app::inspektor::{InspektorNachricht as N, InspektorReiter};
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.9, "text": "Anna ⟨?⟩ Bauer",
         "fremdlesungen": [{"quelle": "Modell", "text": "Anna Musterfrau Bauer"}]},
        {"n": 2, "y": 0.2, "x0": 0.1, "x1": 0.9, "text": "Eva [?Geheim]",
         "unsicher": [null, {"stelle": "[?Geheim]", "kurzschrift": true}],
         "fremdlesungen": [{"quelle": "Modell", "text": "Eva Geheimrat"}]},
        {"n": 3, "y": 0.3, "x0": 0.1, "x1": 0.9, "text": "Eva Muster",
         "fremdlesungen": [{"quelle": "Modell", "text": "Eva Mustermann"}]}
    ]}));
    let (_d, _a, mut app) = mit_seite(s);
    senden(
        &mut app,
        Message::Inspektor(N::Reiter(InspektorReiter::Notiz)),
    );
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    assert!(gemeinsam::ui(&app).find("Anna Musterfrau Bauer").is_err());
    senden(&mut app, Message::ZeileWaehlen(Some(1)));
    assert!(gemeinsam::ui(&app).find("Eva Geheimrat").is_err());
    senden(&mut app, Message::ZeileWaehlen(Some(2)));
    assert!(gemeinsam::ui(&app).find("Eva Mustermann").is_ok());
}

/// Schluss-Review (R94, letzter Verbraucher): „Ersetzen in Zeilen …“ legt bei einer
/// unstimmigen Liste nie die Lesung einer (im Zweifel) Kurzschrift-Stelle ins Suchfeld.
#[test]
fn ersetzen_in_zeilen_ohne_kurzschrift() {
    use lesepult_app::inspektor::InspektorNachricht as N;
    let (_d, _a, mut app) = mit_seite(seite(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.9, "text": "Anna [?Mustr] [?Gbls]",
         "unsicher": [{"stelle": "[?Gbls]", "kurzschrift": true},
                      {"stelle": "[?Mustr]", "lesarten": ["Mustr"]}]}
    ]})));
    senden(&mut app, Message::ZeileWaehlen(Some(0)));
    offen_mut(&mut app).stelle = Some(1);
    senden(&mut app, Message::Inspektor(N::ErsetzenInZeilen));
    let eingabe = app.projekt().unwrap().suche.eingabe.clone();
    ohne_lesung("Suchfeld", &eingabe);
    assert!(
        !eingabe.contains("Mustr") && !eingabe.contains("Gbls"),
        "{eingabe}"
    );
}
