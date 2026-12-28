//! Neues Projekt, neue Fotos, Fotoordner, Weitergeben und Einlesen in der App.
//!
//! Alles erfunden und unter `tempfile`. Nie ein echter Dialog des Systems: Die Wahl kommt als
//! Nachricht (`…Gewaehlt`), die Aufgaben der Dialoge werden nicht ausgeführt.

mod gemeinsam;

use std::path::{Path, PathBuf};

use gemeinsam::{app_mit_dickert, leere_app, nachrichten, senden, testfoto, ui};
use lesepult_app::app::{App, Dialog, Message, Tab};
use lesepult_app::menueleiste;
use lesepult_app::neu::{KEIN_FOTO_PASST, NeuDialog, NeuNachricht as N};
use lesepult_app::weitergabe::WeitergabeNachricht as W;
use lesepult_kern::layout::Doppelseiten;

fn neu(app: &mut App, n: N) {
    senden(app, Message::Neu(n));
}

fn weiter(app: &mut App, n: W) {
    senden(app, Message::Weitergabe(n));
}

fn dialog(app: &App) -> &NeuDialog {
    match &app.dialog {
        Some(Dialog::NeuesProjekt(d)) => d,
        d => panic!("{d:?} {:?}", app.meldung),
    }
}

/// Titel und ganzer Text des Berichts; schließt ihn.
fn bericht(app: &mut App) -> (String, String) {
    let Some(Dialog::Bericht(b)) = app.dialog.clone() else {
        panic!("{:?} {:?}", app.dialog, app.meldung);
    };
    assert!(ui(app).find(b.titel.as_str()).is_ok());
    neu(app, N::BerichtSchliessen);
    assert!(app.dialog.is_none());
    (
        b.titel,
        format!("{}\n{}", b.saetze.join("\n"), b.einzeln.join("\n")),
    )
}

fn fotos(wurzel: &Path, namen: &[&str]) -> PathBuf {
    let o = wurzel.join("Fotos Tagebuch");
    for n in namen {
        testfoto(&o.join(n), 600, 800, [235, 230, 215]);
    }
    o
}

fn anlegen(app: &mut App, name: &str, fotos: &Path) {
    neu(app, N::Zeigen);
    neu(app, N::FotosGewaehlt(Some(fotos.to_path_buf())));
    neu(app, N::Name(name.into()));
    neu(app, N::Anlegen);
}

fn rels(app: &App) -> Vec<String> {
    let t = app.projekt().expect("Projekt offen");
    assert!(t.laedt.is_none());
    t.seiten.iter().map(|k| k.pfad.clone()).collect()
}

#[test]
fn anlegen_und_oeffnen() {
    let (d, mut app) = leere_app();
    let f = fotos(d.path(), &["S 10.jpg", "S 2.jpg"]);
    std::fs::write(f.join("kaputt.jpg"), b"x").unwrap();
    std::fs::write(f.join("IMG.HEIC"), b"x").unwrap();

    let mut s = ui(&app);
    s.click("Neues Projekt …").expect("Knopf");
    let n: Vec<_> = s.into_messages().collect();
    assert!(matches!(n.as_slice(), [Message::Neu(N::Zeigen)]), "{n:?}");
    neu(&mut app, N::Zeigen);
    // Ohne Angaben ist „Projekt anlegen“ aus.
    let mut s = ui(&app);
    s.click("Projekt anlegen").expect("Knopf");
    assert_eq!(s.into_messages().count(), 0);

    neu(&mut app, N::FotosGewaehlt(Some(f.clone())));
    assert_eq!(dialog(&app).name, "Fotos Tagebuch");
    neu(&mut app, N::Name("Tagebuch".into()));
    neu(&mut app, N::Doppelseiten(Doppelseiten::Aus));
    let ziel = d.path().join("Tagebuch – Abschrift");
    assert_eq!(dialog(&app).daten(), Some(ziel.clone()));
    neu(&mut app, N::Anlegen);

    let (titel, text) = bericht(&mut app);
    assert_eq!(titel, "Projekt angelegt");
    assert!(text.contains("2 Seiten angelegt."), "{text}");
    assert!(text.contains("IMG.HEIC"), "{text}");
    assert!(text.contains("kaputt.jpg:"), "{text}");
    assert_eq!(rels(&app), ["S 2.json", "S 10.json"]);
    let t = app.projekt().unwrap();
    assert_eq!(t.anzeigename(), "Tagebuch");
    assert_eq!(t.projekt.doppelseiten, Doppelseiten::Aus);
    assert_eq!(t.projekt.zusaetze, ["diktat", "eintraege"]);
    let f = dunce::canonicalize(&f).unwrap();
    assert_eq!(t.projekt.fotos.as_deref(), Some(f.as_path()));

    // Nach einem Neustart ist der Fotoordner noch bekannt.
    let mut app = App::mit_einstellungen(Some(d.path().join("einstellungen.json")));
    senden(&mut app, Message::OeffnenGewaehlt(Some(ziel)));
    let t = app.projekt().unwrap();
    assert_eq!(t.projekt.fotos.as_deref(), Some(f.as_path()));
}

#[test]
fn fehler_steht_im_dialog() {
    let (d, mut app) = leere_app();
    let leer = d.path().join("leer");
    std::fs::create_dir_all(&leer).unwrap();
    anlegen(&mut app, "Tagebuch", &leer);
    let f = dialog(&app).fehler.clone().unwrap();
    assert!(f.contains("keine Fotos"), "{f}");
    neu(&mut app, N::Name("a/b".into()));
    assert_eq!(dialog(&app).fehler, None);
    neu(&mut app, N::Anlegen);
    assert!(dialog(&app).fehler.is_some());
    assert!(dialog(&app).prueft.is_none());
    assert!(!d.path().join("Tagebuch – Abschrift").exists());

    // Während der Prüfung geschlossen: Es wird nichts angelegt.
    let f = fotos(d.path(), &["S1.jpg"]);
    neu(&mut app, N::FotosGewaehlt(Some(f)));
    neu(&mut app, N::Name("Tagebuch".into()));
    let t = app.update(Message::Neu(N::Anlegen));
    let _ = app.update(Message::MenueSchliessen);
    for m in nachrichten(t) {
        senden(&mut app, m);
    }
    assert!(app.lauf.is_none() && app.dialog.is_none());
    assert!(!d.path().join("Tagebuch – Abschrift").exists());
}

#[test]
fn abbrechen_laesst_dialog_stehen() {
    let (d, mut app) = leere_app();
    let namen: Vec<String> = (0..40).map(|i| format!("S{i}.jpg")).collect();
    let f = fotos(
        d.path(),
        &namen.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    neu(&mut app, N::Zeigen);
    neu(&mut app, N::FotosGewaehlt(Some(f)));
    let geprueft = nachrichten(app.update(Message::Neu(N::Anlegen)));
    let [m] = geprueft.as_slice() else {
        panic!("{geprueft:?}")
    };
    let lauf = app.update(m.clone());
    // Esc bricht ab (die Arbeit hat schon begonnen); ein zweites Vorhaben startet nicht.
    let _ = app.update(Message::MenueSchliessen);
    assert_eq!(app.dialog, Some(Dialog::Lauf));
    assert!(ui(&app).find("Ausblenden").is_ok());
    neu(&mut app, N::Zeigen);
    assert_eq!(app.dialog, Some(Dialog::Lauf));
    gemeinsam::ausfuehren(&mut app, lauf);
    assert!(app.lauf.is_none());
    let (titel, text) = bericht(&mut app);
    assert!(text.contains("Abgebrochen"), "{text}");
    // Je nachdem, ob schon eine Seite fertig war.
    let offen = titel == "Projekt angelegt";
    assert_eq!(app.tabs.len(), if offen { 2 } else { 1 }, "{titel}");
    if offen {
        assert!(rels(&app).len() < 40);
    }
}

#[test]
fn neue_fotos_einlesen() {
    let (d, mut app) = leere_app();
    let f = fotos(d.path(), &["S1.jpg", "S3.jpg"]);
    anlegen(&mut app, "Tagebuch", &f);
    bericht(&mut app);
    senden(&mut app, Message::SeiteOeffnen("S3.json".into()));
    let vorher = std::fs::read(d.path().join("Tagebuch – Abschrift/S3.json")).unwrap();
    fotos(d.path(), &["S2.jpg"]);
    neu(&mut app, N::Einlesen);
    let (_, text) = bericht(&mut app);
    assert!(text.contains("1 Seite angelegt."), "{text}");
    assert_eq!(rels(&app), ["S1.json", "S2.json", "S3.json"]);
    let t = app.projekt().unwrap();
    assert_eq!(t.offen.as_ref().unwrap().rel, "S3.json");
    assert_eq!(
        std::fs::read(d.path().join("Tagebuch – Abschrift/S3.json")).unwrap(),
        vorher
    );
    neu(&mut app, N::Einlesen);
    let (_, text) = bericht(&mut app);
    assert!(text.contains("Keine neuen Fotos"), "{text}");

    // Der Knopf steht in der Seitenübersicht.
    senden(
        &mut app,
        Message::WorkspaceWaehlen(lesepult_app::app::Workspace::Seiten),
    );
    let mut s = ui(&app);
    s.click("Neue Fotos einlesen").expect("Knopf");
    assert!(
        s.into_messages()
            .any(|m| matches!(m, Message::Neu(N::Einlesen)))
    );
}

#[test]
fn fotoordner_waehlen() {
    let (d, mut app) = leere_app();
    let f = fotos(d.path(), &["Heft/S1.jpg"]);
    anlegen(&mut app, "Tagebuch", &f);
    bericht(&mut app);
    let neu_ort = d.path().join("umgezogen");
    std::fs::rename(&f, &neu_ort).unwrap();
    let id = app.projekt().unwrap().id;
    let alt = app.projekt().unwrap().projekt.fotos.clone();

    let falsch = d.path().join("falsch");
    std::fs::create_dir_all(&falsch).unwrap();
    neu(&mut app, N::OrdnerGewaehlt(id, Some(falsch)));
    assert_eq!(app.meldung.as_ref().unwrap().text, KEIN_FOTO_PASST.t());
    assert_eq!(app.projekt().unwrap().projekt.fotos, alt);

    // Einen Ordner zu tief gewählt: Lesepult nimmt den richtigen.
    neu(&mut app, N::OrdnerGewaehlt(id, Some(neu_ort.join("Heft"))));
    let soll = dunce::canonicalize(&neu_ort).unwrap();
    assert_eq!(
        app.projekt().unwrap().projekt.fotos.as_deref(),
        Some(soll.as_path())
    );
    let daten = app.projekt().unwrap().projekt.daten.clone();
    assert_eq!(app.einstellungen.fotoordner(&daten), Some(&soll));
}

#[test]
fn weitergeben_und_einlesen() {
    let (d, mut app) = leere_app();
    let f = fotos(d.path(), &["S1.jpg", "S2.jpg"]);
    anlegen(&mut app, "Tagebuch", &f);
    bericht(&mut app);
    let daten = app.projekt().unwrap().projekt.daten.clone();

    weiter(&mut app, W::Zeigen);
    assert!(ui(&app).find("Fotos beilegen").is_ok());
    let ziel = d.path().join("Tagebuch");
    weiter(&mut app, W::ZielGewaehlt(Some(ziel)));
    let (titel, text) = bericht(&mut app);
    assert_eq!(titel, "Projekt gepackt");
    assert!(text.contains("2 Seiten und 2 Fotos"), "{text}");
    let datei = d.path().join("Tagebuch.lesepult");
    assert!(datei.is_file());

    weiter(&mut app, W::DateiGewaehlt(Some(datei)));
    assert!(ui(&app).find("„Tagebuch“: 2 Seiten, 2 Fotos").is_ok());
    let ablage = d.path().join("Ablage");
    weiter(&mut app, W::AblageGewaehlt(Some(ablage.clone())));
    weiter(&mut app, W::Einlesen);
    let (titel, _) = bericht(&mut app);
    assert_eq!(titel, "Projekt eingelesen");
    // Zweites Projekt mit eigenem Ordnernamen und eigenen Fotos
    assert_eq!(app.tabs.len(), 3);
    let p = &app.projekt().unwrap().projekt;
    let ablage = dunce::canonicalize(&ablage).unwrap();
    assert_eq!(p.daten, ablage.join("Tagebuch/Tagebuch – Abschrift 2"));
    assert_eq!(p.fotos, Some(ablage.join("Tagebuch/Fotos")));
    assert_ne!(p.daten, daten);
    assert_eq!(rels(&app), ["S1.json", "S2.json"]);
}

/// Vor dem Packen wird die offene Seite gespeichert.
#[test]
fn weitergeben_speichert_vorher() {
    let (_d, a, mut app, daten, _) = app_mit_dickert();
    let rel = "VI/SAM_9002.json";
    senden(&mut app, Message::SeiteOeffnen(rel.into()));
    let vorher = std::fs::read(daten.join(rel)).unwrap();
    {
        let Tab::Projekt(t) = &mut app.tabs[1] else {
            panic!()
        };
        t.offen.as_mut().unwrap().aendern(|s| {
            s.doc_mut()
                .insert("bemerkung".into(), "frisch geändert".into());
        });
    }
    weiter(&mut app, W::Zeigen);
    weiter(&mut app, W::ZielGewaehlt(Some(a.path().join("D.lesepult"))));
    bericht(&mut app);
    let jetzt = std::fs::read(daten.join(rel)).unwrap();
    assert_ne!(jetzt, vorher);
    let aus = lesepult_kern::paket::auspacken(
        &a.path().join("D.lesepult"),
        &a.path().join("n"),
        &|_| false,
        &Default::default(),
        &mut |_, _| {},
    )
    .unwrap();
    assert_eq!(std::fs::read(aus.daten.join(rel)).unwrap(), jetzt);
}

#[test]
fn fremde_datei_und_menue() {
    let (d, mut app) = leere_app();
    let x = d.path().join("x.lesepult");
    std::fs::write(&x, b"nichts").unwrap();
    weiter(&mut app, W::DateiGewaehlt(Some(x)));
    assert!(app.dialog.is_none());
    let m = app.meldung.as_ref().unwrap();
    assert!(m.fehler && m.text.contains("keine Projektdatei"), "{m:?}");
    // Ohne Projekt gibt es nichts weiterzugeben.
    weiter(&mut app, W::Zeigen);
    assert!(app.dialog.is_none());
    for id in ["neues-projekt", "paket-einlesen", "weitergeben"] {
        assert!(menueleiste::nachricht(id).is_some(), "{id}");
    }
}

fn projekt(d: &Path, app: &mut App) -> PathBuf {
    let f = fotos(d, &["S1.jpg"]);
    anlegen(app, "Tagebuch", &f);
    bericht(app);
    app.projekt().unwrap().projekt.daten.clone()
}

/// Das Ergebnis einer früheren Prüfung legt nichts an.
#[test]
fn alte_pruefung_gilt_nicht() {
    let (d, mut app) = leere_app();
    let f = fotos(d.path(), &["S1.jpg"]);
    neu(&mut app, N::Zeigen);
    neu(&mut app, N::FotosGewaehlt(Some(f.clone())));
    neu(&mut app, N::Name("Alt".into()));
    let alt = nachrichten(app.update(Message::Neu(N::Anlegen)));
    senden(&mut app, Message::MenueSchliessen);
    neu(&mut app, N::Zeigen);
    neu(&mut app, N::FotosGewaehlt(Some(f)));
    neu(&mut app, N::Name("Neu".into()));
    let frisch = nachrichten(app.update(Message::Neu(N::Anlegen)));
    for m in alt {
        senden(&mut app, m);
    }
    assert_eq!(dialog(&app).name, "Neu");
    for m in frisch {
        senden(&mut app, m);
    }
    bericht(&mut app);
    assert!(!d.path().join("Alt – Abschrift").exists());
    assert!(d.path().join("Neu – Abschrift").exists());
}

/// Ein anderer offener Dialog (etwa der Diktatrest) bleibt; der Fortschritt kommt danach und
/// lässt sich nach „Abbrechen“ ausblenden.
#[test]
fn lauf_verdraengt_keinen_dialog() {
    let (d, mut app) = leere_app();
    projekt(d.path(), &mut app);
    weiter(&mut app, W::Zeigen);
    let t = app.update(Message::Weitergabe(W::ZielGewaehlt(Some(
        d.path().join("a.lesepult"),
    ))));
    assert_eq!(app.dialog, Some(Dialog::Lauf));
    gemeinsam::ausfuehren(&mut app, t);
    bericht(&mut app);

    app.dialog = Some(Dialog::DiktatRest);
    let t = app.update(Message::Neu(N::Einlesen));
    assert_eq!(app.dialog, Some(Dialog::DiktatRest));
    let _ = app.update(Message::MenueSchliessen);
    assert_eq!(app.dialog, Some(Dialog::Lauf));
    neu(&mut app, N::Ausblenden);
    assert_eq!(app.dialog, Some(Dialog::Lauf), "erst abbrechen");
    let _ = app.update(Message::MenueSchliessen);
    let _ = app.update(Message::MenueSchliessen);
    assert_eq!(app.dialog, None);
    assert!(app.lauf.is_some());
    gemeinsam::ausfuehren(&mut app, t);
    assert!(app.lauf.is_none());
}

/// Beendet `t` die App?
fn beendet(t: iced::Task<Message>) -> bool {
    use iced::futures::StreamExt;
    iced_runtime::task::into_stream(t).is_some_and(|s| {
        iced::futures::executor::block_on(s.collect::<Vec<_>>())
            .iter()
            .any(|a| matches!(a, iced_runtime::Action::Exit))
    })
}

/// Fenster schließen bricht den Lauf ab und wartet, bis er aufgeräumt hat.
#[test]
fn fenster_schliessen_wartet() {
    let (d, mut app) = leere_app();
    projekt(d.path(), &mut app);
    weiter(&mut app, W::Zeigen);
    let t = app.update(Message::Weitergabe(W::ZielGewaehlt(Some(
        d.path().join("a.lesepult"),
    ))));
    let zu = app.update(Message::Beenden);
    let l = app.lauf.as_ref().expect("läuft noch");
    assert!(l.abbrechen.load(std::sync::atomic::Ordering::Relaxed));
    assert!(!beendet(zu));
    let mut ende = false;
    for m in nachrichten(t) {
        ende |= beendet(app.update(m));
    }
    assert!(app.lauf.is_none());
    assert!(ende, "danach schließt das Fenster");
    let reste = std::fs::read_dir(d.path())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with('~'))
        .count();
    assert_eq!(reste, 0);
}

/// Die Datei enthält auch einen Eintrag, der gerade noch bearbeitet wird; ohne Stichwort
/// entsteht keine.
#[test]
fn weitergeben_mit_offenem_eintrag() {
    use lesepult_app::nachschlagen::NachschlagFeld;
    let (d, mut app) = leere_app();
    projekt(d.path(), &mut app);
    senden(&mut app, Message::SeiteOeffnen("S1.json".into()));
    senden(&mut app, Message::NachschlagenZeigen);
    senden(&mut app, Message::NachschlagNeu);
    let id = app
        .projekt()
        .unwrap()
        .nachschlagen
        .karte
        .as_ref()
        .unwrap()
        .entwurf
        .id
        .clone();
    let feld = |s: &str| Message::NachschlagFeld(id.clone(), NachschlagFeld::Stichwort, s.into());
    senden(&mut app, feld(" "));
    let ziel = d.path().join("a.lesepult");
    weiter(&mut app, W::Zeigen);
    weiter(&mut app, W::ZielGewaehlt(Some(ziel.clone())));
    let m = app.meldung.clone().unwrap().text;
    assert!(m.starts_with("Nicht weitergegeben"), "{m}");
    assert!(!ziel.exists());

    senden(&mut app, feld("Pfarrhaus"));
    weiter(&mut app, W::Zeigen);
    weiter(&mut app, W::ZielGewaehlt(Some(ziel.clone())));
    bericht(&mut app);
    let a = lesepult_kern::paket::auspacken(
        &ziel,
        &d.path().join("n"),
        &|_| false,
        &Default::default(),
        &mut |_, _| {},
    )
    .unwrap();
    let mut gefunden = false;
    let mut offen = vec![a.daten.join("_nachschlagen")];
    while let Some(o) = offen.pop() {
        for e in std::fs::read_dir(o).unwrap().flatten() {
            if e.path().is_dir() {
                offen.push(e.path());
            } else {
                gefunden |= std::fs::read_to_string(e.path())
                    .unwrap()
                    .contains("Pfarrhaus");
            }
        }
    }
    assert!(gefunden);
}

/// Ohne Endung gewählt und die Datei mit Endung gibt es schon: nicht ungefragt ersetzen.
#[test]
fn ergaenzte_endung_ersetzt_nichts() {
    let (d, mut app) = leere_app();
    projekt(d.path(), &mut app);
    let da = d.path().join("a.lesepult");
    std::fs::write(&da, b"alt").unwrap();
    weiter(&mut app, W::Zeigen);
    weiter(&mut app, W::ZielGewaehlt(Some(d.path().join("a"))));
    assert!(app.meldung.as_ref().unwrap().text.contains("gibt es schon"));
    assert_eq!(std::fs::read(&da).unwrap(), b"alt");
}
