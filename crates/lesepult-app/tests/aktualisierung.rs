//! Automatische Aktualisierung: Knopf, Dialog, Einstellung und der Einbau beim Schließen.
//! Nichts hier geht ins Netz.

mod gemeinsam;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use gemeinsam::{app_mit_dickert, ausfuehren, fassung, leere_app, nachrichten, senden, ui};
use iced::Task;
use lesepult_app::aktualisierung::einbau::{Art, Einbau, Sperre};
use lesepult_app::aktualisierung::{
    AktualisierungNachricht as N, EIGENE, Phase, angebot, faellig, quelle,
};
use lesepult_app::app::{App, Dialog, Message};
use lesepult_kern::einstellungen::{Fassung, laden};
use lesepult_kern::speichern::SpeicherFehler;

const NEU: &str = "99.1.0";

fn an(app: &mut App, n: N) {
    senden(app, Message::Aktualisierung(n));
}

fn gefunden(app: &mut App, wunsch: bool, ergebnis: Result<Option<Fassung>, String>) {
    an(app, N::Gefunden { wunsch, ergebnis });
}

fn meldung(app: &App) -> &str {
    app.meldung.as_ref().map_or("", |m| &m.text)
}

fn tag(app: &App, tag: &str) {
    app.uhr.stellen(Instant::now(), &format!("{tag}T09:00:00"));
}

fn laedt(app: &mut App) -> Arc<AtomicBool> {
    let abbrechen = Arc::new(AtomicBool::new(false));
    app.aktualisierung.phase = Phase::Laedt {
        bytes: 0,
        abbrechen: abbrechen.clone(),
    };
    abbrechen
}

/// Führt `task` aus; `true`, wenn sich Lesepult dabei beenden will.
fn beendet(app: &mut App, task: Task<Message>) -> bool {
    use iced::futures::{StreamExt, executor::block_on};
    let mut exit = false;
    let mut offen = vec![task];
    while let Some(t) = offen.pop() {
        let Some(strom) = iced_runtime::task::into_stream(t) else {
            continue;
        };
        for a in block_on(strom.collect::<Vec<_>>()) {
            match a {
                iced_runtime::Action::Output(m) => offen.push(app.update(m)),
                iced_runtime::Action::Exit => exit = true,
                _ => {}
            }
        }
    }
    exit
}

#[test]
fn fund_zeigt_nur_den_knopf() {
    let (dir, mut app) = leere_app();
    tag(&app, "2026-12-25");
    assert!(faellig(&app));
    assert!(ui(&app).find("Neue Fassung").is_err());
    gefunden(&mut app, false, Ok(Some(fassung(NEU))));
    assert!(app.dialog.is_none() && app.meldung.is_none());

    let mut u = ui(&app);
    u.click("Neue Fassung").unwrap();
    let n: Vec<_> = u.into_messages().collect();
    assert!(
        matches!(n.as_slice(), [Message::Aktualisierung(N::Zeigen)]),
        "{n:?}"
    );
    an(&mut app, N::Zeigen);
    let mut u = ui(&app);
    for t in [
        format!("Lesepult {NEU} ist da"),
        format!("Du hast {EIGENE}."),
        "Lesepult speichert, schließt sich kurz und startet neu. Dafür werden 47 MB geladen."
            .into(),
        "Was ist neu?".into(),
        "Später".into(),
        "Jetzt aktualisieren".into(),
    ] {
        assert!(u.find(t.as_str()).is_ok(), "{t}");
    }
    drop(u);

    // Am selben Tag nicht noch einmal nachsehen; der Fund bleibt auch nach einem Neustart.
    assert!(!faellig(&app));
    let datei = dir.path().join("einstellungen.json");
    let neu = App::mit_einstellungen(Some(datei));
    tag(&neu, "2026-12-25");
    assert!(!faellig(&neu));
    assert_eq!(angebot(&neu).unwrap().version, NEU);
    tag(&neu, "2026-12-26");
    assert!(faellig(&neu));
}

#[test]
fn spaeter_bis_morgen() {
    let (_d, mut app) = leere_app();
    tag(&app, "2026-12-25");
    gefunden(&mut app, false, Ok(Some(fassung(NEU))));
    an(&mut app, N::Zeigen);
    an(&mut app, N::Spaeter);
    assert!(app.dialog.is_none());
    assert!(angebot(&app).is_none());
    tag(&app, "2026-12-26");
    assert!(angebot(&app).is_some());
}

#[test]
fn abschalten() {
    let (dir, mut app) = leere_app();
    an(&mut app, N::SuchenBeimStart(false));
    assert!(!faellig(&app));
    let e = laden(&dir.path().join("einstellungen.json")).unwrap();
    assert!(!e.aktualisierung.suchen);
    // Der Schalter steht unter „Allgemein“.
    senden(&mut app, Message::EinstellungenZeigen);
    assert!(ui(&app).find("Nach neuen Fassungen suchen").is_ok());
}

/// Eine Einstellungsdatei von 0.2 kennt das Feld nicht.
#[test]
fn alte_einstellungen_suchen() {
    let dir = tempfile::tempdir().unwrap();
    let datei = dir.path().join("einstellungen.json");
    std::fs::write(&datei, r#"{"frist_s": 30}"#).unwrap();
    assert!(faellig(&App::mit_einstellungen(Some(datei.clone()))));
    std::fs::write(&datei, "{kaputt").unwrap();
    assert!(!faellig(&App::mit_einstellungen(Some(datei))));
}

#[test]
fn nur_neuere_und_eigene_quelle() {
    let (_d, mut app) = leere_app();
    let fremd = Fassung {
        url: "https://example.org/Lesepult-Setup.exe".into(),
        ..fassung(NEU)
    };
    for f in [fassung(EIGENE), fassung("0.0.1"), fremd] {
        // auch von der Platte (inzwischen eingebaut, oder verändert)
        app.einstellungen.aktualisierung.gefunden = Some(f.clone());
        assert!(angebot(&app).is_none(), "{f:?}");
    }
}

#[test]
fn auf_wunsch_gibt_es_eine_antwort() {
    let (_d, mut app) = leere_app();
    gefunden(&mut app, false, Err("kein Netz".into()));
    assert!(app.meldung.is_none(), "beim Start still");
    assert!(faellig(&app), "beim nächsten Start wieder");
    gefunden(&mut app, true, Err("kein Netz".into()));
    assert!(app.meldung.as_ref().unwrap().fehler);
    gefunden(&mut app, true, Ok(None));
    assert_eq!(meldung(&app), format!("Lesepult ist aktuell ({EIGENE})."));
    gefunden(&mut app, true, Ok(Some(fassung(EIGENE))));
    assert_eq!(meldung(&app), format!("Lesepult ist aktuell ({EIGENE})."));
    // Auch wenn heute schon „Später“ kam.
    an(&mut app, N::Spaeter);
    gefunden(&mut app, true, Ok(Some(fassung(NEU))));
    assert_eq!(app.dialog, Some(Dialog::Aktualisierung));
    assert!(angebot(&app).is_some());
}

#[test]
fn hilfe_menue() {
    use lesepult_app::app::Menue;
    use lesepult_app::menueleiste;
    let (_d, mut app) = leere_app();
    app.menue = Some(Menue::Hilfe);
    let mut u = ui(&app);
    u.click("Nach neuer Fassung suchen").unwrap();
    assert!(
        u.into_messages()
            .any(|m| matches!(m, Message::Aktualisierung(N::Suchen)))
    );
    assert!(matches!(
        menueleiste::nachricht(menueleiste::ID_NEUE_FASSUNG),
        Some(Message::Aktualisierung(N::Suchen))
    ));
}

#[test]
fn laden_abbrechen_und_fehler() {
    let (_d, mut app) = leere_app();
    app.einstellungen.aktualisierung.gefunden = Some(fassung(NEU));
    an(&mut app, N::Zeigen);
    let abbrechen = laedt(&mut app);
    an(&mut app, N::Fortschritt(12_000_000));
    assert!(ui(&app).find("12 von 47 MB geladen").is_ok());
    an(&mut app, N::Abbrechen);
    assert!(abbrechen.load(Ordering::Relaxed));
    assert!(app.dialog.is_none());
    an(&mut app, N::Bereit(Err("abgebrochen".into())));
    assert!(matches!(app.aktualisierung.phase, Phase::Ruhe));

    an(&mut app, N::Zeigen);
    laedt(&mut app);
    an(&mut app, N::Bereit(Err("Kein Platz.".into())));
    let mut u = ui(&app);
    for t in [
        "Das hat nicht geklappt: Kein Platz.",
        "Zur Download-Seite",
        "Noch einmal versuchen",
    ] {
        assert!(u.find(t).is_ok(), "{t}");
    }
}

/// Aus der Entwicklung gestartet gibt es nichts zu tauschen; das sagt der Dialog.
#[test]
fn ohne_installation_mit_grund() {
    if std::env::var_os("APPIMAGE").is_some() {
        return;
    }
    let (_d, mut app) = leere_app();
    app.einstellungen.aktualisierung.gefunden = Some(fassung(NEU));
    an(&mut app, N::Zeigen);
    an(&mut app, N::Jetzt);
    assert!(
        matches!(&app.aktualisierung.phase, Phase::Fehler(g) if g.contains("Installation")),
        "{:?}",
        app.aktualisierung.phase
    );
}

#[test]
fn nach_dem_neustart() {
    let (_d, mut app) = leere_app();
    an(&mut app, N::Neugestartet(None));
    assert!(app.meldung.is_none());
    an(&mut app, N::Neugestartet(Some(EIGENE.into())));
    assert!(meldung(&app).contains("neuesten Stand"));
    an(&mut app, N::Neugestartet(Some(NEU.into())));
    assert!(app.meldung.as_ref().unwrap().fehler);
}

/// Einbau einer Datei `neu` über `ziel` in `ordner`.
fn einbau(ordner: &std::path::Path) -> Einbau {
    let (neu, ziel) = (ordner.join("neu"), ordner.join("ziel"));
    std::fs::write(&ziel, "alt").unwrap();
    std::fs::write(&neu, "#!/bin/sh\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&neu, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    Einbau {
        version: NEU.into(),
        art: Art::Tausch { neu, ziel },
        ablage: ordner.to_path_buf(),
        sperre: Sperre::nehmen(ordner).unwrap().unwrap(),
    }
}

/// Fertig geladen, der Dialog offen: speichern, einbauen, beenden. Ist er zu, wartet es.
#[cfg(unix)]
#[test]
fn fertig_baut_ein_und_beendet() {
    let d = tempfile::tempdir().unwrap();
    let (_d, mut app) = leere_app();
    app.einstellungen.aktualisierung.gefunden = Some(fassung(NEU));
    laedt(&mut app);
    let e = einbau(d.path());
    let ziel = || std::fs::read_to_string(d.path().join("ziel")).unwrap();
    let t = app.update(Message::Aktualisierung(N::Bereit(Ok(e))));
    assert!(!beendet(&mut app, t));
    assert_eq!(ziel(), "alt");
    an(&mut app, N::Zeigen);
    assert!(ui(&app).find("Jetzt neu starten").is_ok());
    let t = app.update(Message::Aktualisierung(N::Jetzt));
    assert!(beendet(&mut app, t));
    assert_eq!(ziel(), "#!/bin/sh\n");
}

/// Aus dem Abbild gestartet: gleich der Weg zur Download-Seite, kein vergeblicher Versuch.
#[test]
fn wo_es_nicht_geht_steht_es_sofort_da() {
    let (_d, mut app) = leere_app();
    app.einstellungen.aktualisierung.gefunden = Some(fassung(NEU));
    app.aktualisierung.ort = Some(|| Err("Zieh es erst nach „Programme“.".into()));
    an(&mut app, N::Zeigen);
    assert!(ui(&app).find("Zieh es erst nach „Programme“.").is_ok());
    assert!(ui(&app).find("Zur Download-Seite").is_ok());
    assert!(ui(&app).find("Jetzt aktualisieren").is_err());
    an(&mut app, N::Jetzt);
    assert!(matches!(app.aktualisierung.phase, Phase::Unmoeglich(_)));
}

/// Beenden beim Laden bricht den Download ab und wartet kurz auf ihn.
#[test]
fn beenden_beim_laden_bricht_ab() {
    let (_d, mut app) = leere_app();
    let abbrechen = laedt(&mut app);
    let t = app.update(Message::Beenden);
    assert!(beendet(&mut app, t));
    assert!(abbrechen.load(Ordering::Relaxed));
}

/// „Später“, wenn schon alles geladen ist: Neben der alten Fassung bleibt nichts liegen.
#[test]
fn spaeter_raeumt_die_kopie_weg() {
    let d = tempfile::tempdir().unwrap();
    let (_d, mut app) = leere_app();
    app.einstellungen.aktualisierung.gefunden = Some(fassung(NEU));
    app.aktualisierung.phase = Phase::Bereit(einbau(d.path()));
    an(&mut app, N::Spaeter);
    assert!(!d.path().join("neu").exists());
    assert!(d.path().join("ziel").exists());
}

/// Der Tausch geht nicht: Lesepult bleibt offen und sagt es.
#[test]
fn einbau_scheitert() {
    let d = tempfile::tempdir().unwrap();
    let (_d, mut app) = leere_app();
    app.einstellungen.aktualisierung.gefunden = Some(fassung(NEU));
    an(&mut app, N::Zeigen);
    laedt(&mut app);
    let e = einbau(d.path());
    std::fs::remove_file(d.path().join("neu")).unwrap();
    let t = app.update(Message::Aktualisierung(N::Bereit(Ok(e))));
    assert!(!beendet(&mut app, t));
    assert!(matches!(app.aktualisierung.phase, Phase::Fehler(_)));
    assert_eq!(app.dialog, Some(Dialog::Aktualisierung));
    assert_eq!(
        std::fs::read_to_string(d.path().join("ziel")).unwrap(),
        "alt"
    );
}

/// Die Seite lässt sich nicht speichern, der Nutzer bricht das Schließen ab. Später beendet er
/// Lesepult wie sonst: Dann wird nichts eingebaut.
#[test]
fn abgebrochenes_schliessen_sagt_den_einbau_ab() {
    let d = tempfile::tempdir().unwrap();
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    let rel = "VI/SAM_9001.json";
    senden(&mut app, Message::SeiteOeffnen(rel.into()));
    assert!(app.projekt().unwrap().offen.is_some());
    let gut = app.schreiber.clone();
    app.schreiber = Arc::new(|_, _, _, _, _| Err(SpeicherFehler::Io("voll".into())));
    senden(&mut app, Message::FotoSpalte(0.3));
    app.einstellungen.aktualisierung.gefunden = Some(fassung(NEU));
    app.dialog = None;
    an(&mut app, N::Zeigen);
    laedt(&mut app);
    let t = app.update(Message::Aktualisierung(N::Bereit(Ok(einbau(d.path())))));
    assert!(!beendet(&mut app, t));
    assert!(
        matches!(app.dialog, Some(Dialog::NichtGespeichert { .. })),
        "{:?}",
        app.dialog
    );
    senden(&mut app, Message::MenueSchliessen);

    app.schreiber = gut;
    let t = app.update(Message::Beenden);
    assert!(beendet(&mut app, t));
    assert_eq!(
        std::fs::read_to_string(d.path().join("ziel")).unwrap(),
        "alt"
    );
}

/// Ein Test sieht nie von selbst nach.
#[test]
fn tests_ohne_netz() {
    let (_d, mut app) = leere_app();
    let e = Box::new(app.einstellungen.clone());
    let t = app.update(Message::EinstellungenGeladen(Ok(e), false, None));
    assert!(
        nachrichten(t)
            .iter()
            .all(|m| !matches!(m, Message::Aktualisierung(_)))
    );
    ausfuehren(&mut app, Task::none());
    assert!(quelle::ADRESSE.starts_with("https://api.github.com/repos/ahnfolio/lesepult/"));
}
