//! Task 33: Dialog „Exportieren“ (Umfang, Format, Optionen, Ziel, Schreiben im Hintergrund).
//!
//! Nur erfundene Seiten (`gemeinsam::dickert()`: Band VI mit SAM_9001 und SAM_9002, Band
//! VII mit SAM_9010) unter `tempfile`. **Nie ein echter Dialog des Systems:** `ExportZiel`
//! liefert die Aufgabe des Speichern-Dialogs, die hier nie ausgeführt wird (`app.update`
//! statt `senden`); das Ziel kommt stattdessen als `ExportZielGewaehlt`.

mod gemeinsam;

use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use gemeinsam::{app_mit_dickert, dickert, leere_app, senden, testfoto, ui};
use iced::keyboard::{self, Key, Modifiers};
use iced::{Event, event, window};
use lesepult_app::app::{App, Dialog, Message};
use lesepult_app::export::{
    ExportDialog, ExportOption, ExportUmfang, FORMAT_ODT, FORMAT_TEXT, FORMAT_WORD,
};
use lesepult_app::seiten::SeitenFilter;
use lesepult_kern::export::{AuszeichnungAls, OdtJe};
use serde_json::json;

const SAM_9001: &str = "VI/SAM_9001.json";
const SAM_9002: &str = "VI/SAM_9002.json";
const SAM_9010: &str = "VII/SAM_9010.json";

fn dialog(app: &App) -> &ExportDialog {
    match &app.dialog {
        Some(Dialog::Export(d)) => d,
        anders => panic!("kein Exportdialog: {anders:?} {:?}", app.meldung),
    }
}

fn meldung(app: &App) -> String {
    app.meldung
        .as_ref()
        .map(|m| m.text.clone())
        .unwrap_or_default()
}

fn oeffnen(app: &mut App, rel: &str) {
    senden(app, Message::SeiteOeffnen(rel.into()));
    assert_eq!(
        app.projekt().unwrap().offen.as_ref().unwrap().rel,
        rel,
        "{:?}",
        app.meldung
    );
}

/// Bytes aller Seitendateien (`rel` → Bytes).
fn seiten_bytes(daten: &Path) -> Vec<(String, Vec<u8>)> {
    [SAM_9001, SAM_9002, SAM_9010]
        .iter()
        .map(|r| (r.to_string(), std::fs::read(daten.join(r)).unwrap()))
        .collect()
}

/// Exportiert mit dem offenen Dialog nach `ziel` (ohne Dialog des Systems).
fn exportieren(app: &mut App, ziel: &Path) {
    senden(app, Message::ExportZielGewaehlt(Some(ziel.to_path_buf())));
}

fn text(ziel: &Path) -> String {
    std::fs::read_to_string(ziel).unwrap_or_else(|e| panic!("{}: {e}", ziel.display()))
}

#[test]
fn strg_e_oeffnet() {
    let (_d, _a, mut app, _, _) = app_mit_dickert();
    let ereignis = Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Character("e".into()),
        modified_key: Key::Character("e".into()),
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers: Modifiers::COMMAND,
        text: None,
        repeat: false,
    });
    let m = lesepult_app::app::taste(ereignis, event::Status::Ignored, window::Id::unique())
        .expect("Strg/Cmd+E");
    assert!(matches!(m, Message::ExportZeigen), "{m:?}");
    assert!(matches!(
        lesepult_app::menueleiste::nachricht("exportieren"),
        Some(Message::ExportZeigen)
    ));
    senden(&mut app, m);
    let d = dialog(&app);
    assert_eq!(d.umfang, ExportUmfang::Projekt);
    assert_eq!(d.format, FORMAT_TEXT);
    // Esc schließt ihn wieder, „Abbrechen“ ebenso.
    senden(&mut app, Message::MenueSchliessen);
    assert!(app.dialog.is_none());
    senden(&mut app, Message::ExportZeigen);
    senden(&mut app, Message::ExportSchliessen);
    assert!(app.dialog.is_none());

    // Datei-Ansicht › „Exportieren …“.
    senden(&mut app, Message::DateiAnsicht);
    let mut s = ui(&app);
    s.click("Exportieren …")
        .expect("Eintrag in der Datei-Ansicht");
    let n: Vec<_> = s.into_messages().collect();
    assert!(matches!(n.as_slice(), [Message::ExportZeigen]), "{n:?}");

    // Ohne Projekt kein Dialog.
    let (_a, mut leer) = leere_app();
    senden(&mut leer, Message::ExportZeigen);
    assert!(leer.dialog.is_none());

    // Der Dialog zeigt Umfang, Formate (PDF, TEI, PAGE-XML nur deaktiviert) und Optionen.
    senden(&mut app, Message::ExportZeigen);
    let mut s = ui(&app);
    for t in [
        "Ganzes Projekt",
        "Diese Seite",
        "Text",
        "Word",
        "ODT mit Textfeldern",
        "PDF",
        "TEI",
        "PAGE-XML",
        "Zeilengetreu",
        "Fließend",
        "Nur geprüfte Seiten",
    ] {
        assert!(s.find(t).is_ok(), "„{t}“ fehlt");
    }
    s.click("PDF").expect("PDF steht da");
    assert_eq!(s.into_messages().count(), 0, "PDF ist deaktiviert");
}

#[test]
fn umfang_diese_seite() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    let ziel = daten.parent().unwrap().join("export").join("seite.txt");
    oeffnen(&mut app, SAM_9002);
    senden(&mut app, Message::ExportZeigen);
    senden(&mut app, Message::ExportUmfang(ExportUmfang::Seite));
    assert_eq!(dialog(&app).umfang, ExportUmfang::Seite);
    assert_eq!(dialog(&app).seiten(app.projekt().unwrap()), vec![SAM_9002]);
    exportieren(&mut app, &ziel);
    let t = text(&ziel);
    assert!(t.contains("Taufen Februar 1878"), "{t}");
    assert!(
        !t.contains("Taufen Januar 1878") && !t.contains("Sterbefälle"),
        "{t}"
    );
    assert_eq!(meldung(&app), "1 Seite exportiert");
    assert!(app.dialog.is_none(), "nach der Wahl des Ziels zu");
}

#[test]
fn umfang_band() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    let ziel = daten.parent().unwrap().join("band.txt");
    senden(&mut app, Message::ExportZeigen);
    senden(
        &mut app,
        Message::ExportUmfang(ExportUmfang::Gruppe("VI".into())),
    );
    assert_eq!(
        dialog(&app).seiten(app.projekt().unwrap()),
        vec![SAM_9001, SAM_9002]
    );
    exportieren(&mut app, &ziel);
    let t = text(&ziel);
    assert!(t.contains("Taufen Januar 1878") && t.contains("Taufen Februar 1878"));
    assert!(!t.contains("Sterbefälle 1879"), "nur Seiten aus VI: {t}");
    assert_eq!(meldung(&app), "2 Seiten exportiert");

    // Aktueller Filter der Seitenübersicht: nur geprüfte.
    senden(&mut app, Message::SeitenFilter(SeitenFilter::Geprueft));
    senden(&mut app, Message::ExportZeigen);
    senden(&mut app, Message::ExportUmfang(ExportUmfang::Filter));
    assert_eq!(dialog(&app).seiten(app.projekt().unwrap()), vec![SAM_9002]);
}

#[test]
fn vorher_gespeichert() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    let ziel = daten.parent().unwrap().join("gespeichert.txt");
    oeffnen(&mut app, SAM_9001);
    app.projekt_mut()
        .unwrap()
        .offen
        .as_mut()
        .unwrap()
        .aendern(|s| {
            s.doc_mut()
                .insert("seite_kopf".into(), json!("Taufen Januar 1878 (neu)"));
        });
    senden(&mut app, Message::ZeileRunter);
    assert!(app.projekt().unwrap().offen.as_ref().unwrap().geaendert);

    senden(&mut app, Message::ExportZeigen);
    senden(&mut app, Message::ExportUmfang(ExportUmfang::Seite));
    exportieren(&mut app, &ziel);
    // Erst gespeichert, dann die gespeicherte Fassung exportiert.
    let offen = app.projekt().unwrap().offen.as_ref().unwrap();
    assert!(!offen.geaendert, "{:?}", offen.speicher);
    let platte: serde_json::Value =
        serde_json::from_slice(&std::fs::read(daten.join(SAM_9001)).unwrap()).unwrap();
    assert_eq!(platte["seite_kopf"], "Taufen Januar 1878 (neu)");
    assert!(text(&ziel).contains("Taufen Januar 1878 (neu)"));
    assert_eq!(meldung(&app), "1 Seite exportiert");

    // Lässt sich nicht speichern, wird nicht exportiert (Meldung mit Aktion).
    app.schreiber = std::sync::Arc::new(|_, _, _, _, _| {
        Err(lesepult_kern::speichern::SpeicherFehler::Io(
            "Platte voll".into(),
        ))
    });
    app.projekt_mut()
        .unwrap()
        .offen
        .as_mut()
        .unwrap()
        .aendern(|s| {
            s.doc_mut().insert(
                "seite_kopf".into(),
                json!("Taufen Januar 1878 (noch neuer)"),
            );
        });
    senden(&mut app, Message::ZeileRunter);
    let ziel2 = daten.parent().unwrap().join("nie.txt");
    senden(&mut app, Message::ExportZeigen);
    exportieren(&mut app, &ziel2);
    assert!(!ziel2.exists());
    let m = app.meldung.as_ref().unwrap();
    assert!(m.fehler && m.text.contains("Platte voll"), "{m:?}");
    assert!(matches!(m.aktion, Some((_, Message::ExportZeigen))));
    assert!(!app.export.beschaeftigt());
}

#[test]
fn ziel_abgebrochen_nichts_geschrieben() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    let ordner = daten.parent().unwrap().join("leer");
    std::fs::create_dir_all(&ordner).unwrap();
    let vorher = seiten_bytes(&daten);
    senden(&mut app, Message::ExportZeigen);
    // Die Aufgabe öffnete den Speichern-Dialog des Systems: nie ausführen.
    let aufgabe = app.update(Message::ExportZiel);
    assert!(aufgabe.units() > 0, "Speichern-Dialog angefragt");
    drop(aufgabe);
    senden(&mut app, Message::ExportZielGewaehlt(None));
    // Nichts geschrieben, der Dialog bleibt offen, keine Meldung.
    assert!(std::fs::read_dir(&ordner).unwrap().next().is_none());
    assert_eq!(seiten_bytes(&daten), vorher);
    let _ = dialog(&app);
    assert!(app.meldung.is_none(), "{:?}", app.meldung);
}

#[test]
fn export_meldet_anzahl() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    let ordner = daten.parent().unwrap().join("Abgabe");
    let ziel = ordner.join("Dickert.docx");
    let vorher = seiten_bytes(&daten);
    senden(&mut app, Message::ExportZeigen);
    senden(&mut app, Message::ExportFormat(FORMAT_WORD));
    exportieren(&mut app, &ziel);
    assert_eq!(meldung(&app), "3 Seiten exportiert");
    let m = app.meldung.as_ref().unwrap();
    assert!(!m.fehler);
    match &m.aktion {
        Some((titel, Message::ImOrdnerZeigen(o))) => {
            assert_eq!(titel, "Im Ordner zeigen");
            assert_eq!(o, &ordner);
        }
        anders => panic!("Aktion fehlt: {anders:?}"),
    }
    assert!(
        std::fs::read(&ziel).unwrap().starts_with(b"PK"),
        "Word-Datei"
    );
    // Der Export ändert nie eine Seite.
    assert_eq!(seiten_bytes(&daten), vorher, "Seiten bytegleich");
    // Keine Zwischendatei bleibt liegen.
    let rest: Vec<PathBuf> = std::fs::read_dir(&ordner)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(rest, vec![ziel.clone()]);

    // Nur geprüfte Seiten: eine.
    senden(&mut app, Message::ExportZeigen);
    senden(&mut app, Message::ExportFormat(FORMAT_TEXT));
    senden(
        &mut app,
        Message::ExportOption(ExportOption::NurGeprueft, true),
    );
    let ziel2 = ordner.join("geprueft.txt");
    exportieren(&mut app, &ziel2);
    assert_eq!(meldung(&app), "1 Seite exportiert");
    assert!(text(&ziel2).contains("Taufen Februar 1878"));
    assert_eq!(seiten_bytes(&daten), vorher);

    // Ein Fehler beim Schreiben ist sichtbar, mit Aktion.
    let blockiert = ordner.join("datei");
    std::fs::write(&blockiert, b"x").unwrap();
    senden(&mut app, Message::ExportZeigen);
    exportieren(&mut app, &blockiert.join("unmoeglich.txt"));
    let m = app.meldung.as_ref().unwrap();
    assert!(m.fehler && m.text.starts_with("Nicht exportiert"), "{m:?}");
    assert!(m.aktion.is_some());
}

#[test]
fn unlesbare_seiten_rueckfrage() {
    let (_d, daten, arbeit) = dickert();
    std::fs::write(daten.join("VII/SAM_9011.json"), b"{kaputt").unwrap();
    let (_a, mut app) = leere_app();
    app.projekt_laden_sofort(&daten, &arbeit);
    let ziel = daten.parent().unwrap().join("ohne.txt");
    senden(&mut app, Message::ExportZeigen);
    let t = app.update(Message::ExportZiel);
    assert_eq!(t.units(), 0, "erst die Rückfrage, kein Dialog des Systems");
    assert_eq!(
        dialog(&app).rueckfrage.as_deref(),
        Some("1 Seite nicht lesbar – ohne sie exportieren?")
    );
    // „Ohne sie exportieren …“ fragt das Ziel an.
    let t = app.update(Message::ExportZiel);
    assert!(t.units() > 0);
    drop(t);
    exportieren(&mut app, &ziel);
    assert_eq!(meldung(&app), "3 Seiten exportiert");
    // Band VI hat keine unlesbare Seite: keine Rückfrage.
    senden(&mut app, Message::ExportZeigen);
    senden(
        &mut app,
        Message::ExportUmfang(ExportUmfang::Gruppe("VI".into())),
    );
    let t = app.update(Message::ExportZiel);
    assert!(t.units() > 0);
    assert!(dialog(&app).rueckfrage.is_none());
}

#[test]
fn optionen_gemerkt() {
    let (_d, a, mut app, daten, arbeit) = app_mit_dickert();
    senden(&mut app, Message::ExportZeigen);
    senden(&mut app, Message::ExportFormat(FORMAT_ODT));
    for (o, an) in [
        (ExportOption::Zeilengetreu, false),
        (ExportOption::Auszeichnung(AuszeichnungAls::Apparat), true),
        (ExportOption::Unsicher, false),
        (ExportOption::Platzhalter, false),
        (ExportOption::NurGeprueft, true),
        (ExportOption::Seitenkoepfe, false),
        (ExportOption::Quelle, false),
        (ExportOption::OdtJe(OdtJe::Zeile), true),
        (ExportOption::FotoHintergrund, true),
    ] {
        senden(&mut app, Message::ExportOption(o, an));
    }
    let gewaehlt = dialog(&app).wahl.clone();
    assert!(!gewaehlt.zeilengetreu && gewaehlt.nur_geprueft && gewaehlt.foto_hintergrund);
    assert_eq!(gewaehlt.auszeichnung, AuszeichnungAls::Apparat);
    assert_eq!(gewaehlt.odt_je, OdtJe::Zeile);
    senden(&mut app, Message::ExportSchliessen);
    senden(&mut app, Message::ExportZeigen);
    assert_eq!(dialog(&app).wahl, gewaehlt);
    assert_eq!(dialog(&app).format, FORMAT_ODT);

    // Auch nach dem Neustart (aus der Einstellungsdatei).
    drop(app);
    let mut neu = App::mit_einstellungen(Some(a.path().join("einstellungen.json")));
    neu.projekt_laden_sofort(&daten, &arbeit);
    senden(&mut neu, Message::ExportZeigen);
    assert_eq!(dialog(&neu).wahl, gewaehlt);
    assert_eq!(dialog(&neu).format, FORMAT_ODT);
}

/// Die Textrahmen im `content.xml` einer ODT-Datei (ohne das Foto im Hintergrund).
fn rahmen(odt: &Path) -> Vec<String> {
    let mut z = zip::ZipArchive::new(Cursor::new(std::fs::read(odt).unwrap())).unwrap();
    let mut c = String::new();
    z.by_name("content.xml")
        .unwrap()
        .read_to_string(&mut c)
        .unwrap();
    c.match_indices("<draw:frame ")
        .map(|(i, _)| c[i..].split('>').next().unwrap().to_string())
        .filter(|r| !r.contains("Hintergrund"))
        .collect()
}

#[test]
fn odt_je_zeile_gewaehlt() {
    let (_d, _a, mut app, daten, arbeit) = app_mit_dickert();
    let block = daten.parent().unwrap().join("block.odt");
    let zeile = daten.parent().unwrap().join("zeile.odt");
    let vorher = seiten_bytes(&daten);
    oeffnen(&mut app, SAM_9002);
    let zeilen = app
        .projekt()
        .unwrap()
        .offen
        .as_ref()
        .unwrap()
        .seite
        .zeilen_anzahl();
    senden(&mut app, Message::ExportZeigen);
    senden(&mut app, Message::ExportUmfang(ExportUmfang::Seite));
    senden(&mut app, Message::ExportFormat(FORMAT_ODT));
    assert_eq!(dialog(&app).wahl.odt_je, OdtJe::Block, "Standard je Block");
    exportieren(&mut app, &block);
    assert_eq!(meldung(&app), "1 Seite exportiert");

    senden(&mut app, Message::ExportZeigen);
    senden(
        &mut app,
        Message::ExportOption(ExportOption::OdtJe(OdtJe::Zeile), true),
    );
    assert_eq!(dialog(&app).wahl.odt_je, OdtJe::Zeile);
    exportieren(&mut app, &zeile);
    assert_eq!(meldung(&app), "1 Seite exportiert");
    let je_zeile = rahmen(&zeile);
    assert_eq!(je_zeile.len(), zeilen, "ein Rahmen je Zeile: {je_zeile:?}");
    assert_ne!(rahmen(&block).len(), zeilen, "je Block anders");

    // „Foto als Hintergrund“: die Arbeitskopie (im Test gezeichnet) liegt im Paket.
    let foto = arbeit.join("_bilder/VI/SAM_9002.jpg");
    testfoto(&foto, 600, 900, [236, 230, 214]);
    let mit_foto = daten.parent().unwrap().join("foto.odt");
    senden(&mut app, Message::ExportZeigen);
    senden(
        &mut app,
        Message::ExportOption(ExportOption::FotoHintergrund, true),
    );
    exportieren(&mut app, &mit_foto);
    assert_eq!(meldung(&app), "1 Seite exportiert");
    let mut z = zip::ZipArchive::new(Cursor::new(std::fs::read(&mit_foto).unwrap())).unwrap();
    let mut bild = Vec::new();
    z.by_name("Pictures/VI/SAM_9002.jpg")
        .expect("Foto im Paket")
        .read_to_end(&mut bild)
        .unwrap();
    assert_eq!(bild, std::fs::read(&foto).unwrap());
    assert_eq!(seiten_bytes(&daten), vorher);
}

/// Ein erfundenes Format eines Zusatzes: je Seite ihre `rel`.
struct Liste;

impl lesepult_kern::export::Exportformat for Liste {
    fn name(&self) -> &'static str {
        "Seitenliste"
    }
    fn endung(&self) -> &'static str {
        "csv"
    }
    fn schreiben(
        &self,
        seiten: &[(String, &lesepult_kern::seite::Seite)],
        o: &lesepult_kern::export::ExportOptionen,
        ziel: &mut dyn std::io::Write,
    ) -> std::io::Result<()> {
        for rel in &o.umfang {
            assert!(seiten.iter().any(|(r, _)| r == rel));
            writeln!(ziel, "{rel}")?;
        }
        Ok(())
    }
}

#[derive(Debug)]
struct MitFormat;

impl lesepult_app::zusaetze::Zusatz for MitFormat {
    fn id(&self) -> lesepult_kern::zusatz::ZusatzId {
        lesepult_kern::zusatz::ZusatzId::Eintraege
    }
    fn name(&self) -> &'static str {
        "Mit Format"
    }
    fn update(
        &mut self,
        _n: lesepult_app::zusaetze::ZusatzNachricht,
        _k: &mut lesepult_app::zusaetze::kontext::KontextMut<'_>,
    ) -> iced::Task<Message> {
        iced::Task::none()
    }
    fn exportformate(&self) -> Vec<Box<dyn lesepult_kern::export::Exportformat>> {
        vec![Box::new(Liste)]
    }
}

#[test]
fn formate_der_zusaetze() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    app.projekt_mut().unwrap().zusaetze = vec![Box::new(MitFormat)];
    assert_eq!(
        lesepult_app::export::formate(app.projekt().unwrap()),
        ["Text", "Word", "ODT mit Textfeldern", "Seitenliste"]
    );
    senden(&mut app, Message::ExportZeigen);
    senden(&mut app, Message::ExportFormat(3));
    assert_eq!(dialog(&app).format, 3);
    // Eine Nummer, die es nicht gibt, ändert nichts.
    senden(&mut app, Message::ExportFormat(9));
    assert_eq!(dialog(&app).format, 3);
    let ziel = daten.parent().unwrap().join("liste");
    exportieren(&mut app, &ziel);
    assert_eq!(meldung(&app), "3 Seiten exportiert");
    // Die Endung des Formats kommt dazu.
    assert_eq!(
        text(&ziel.with_extension("csv")),
        format!("{SAM_9001}\n{SAM_9002}\n{SAM_9010}\n")
    );
}

/// Review Runde 1: Ein Export wartet auf ausstehende Änderungen anderer Seiten aus
/// „Ersetzen“ (Feld „Fundstellen“) und exportiert danach ihren neuen Text.
#[test]
fn wartet_auf_ersetzen_in_anderen_seiten() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    let ziel = daten.parent().unwrap().join("ersetzt.txt");
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::Suche("Johann".into()));
    senden(&mut app, Message::SucheAbschicken);
    let liste = app
        .projekt()
        .unwrap()
        .suche
        .liste
        .as_ref()
        .expect("Treffer");
    let i = liste
        .reihen
        .iter()
        .position(|r| r.treffer.pfad == SAM_9010)
        .expect("Treffer in SAM_9010");
    senden(&mut app, Message::TrefferAlle(false));
    senden(&mut app, Message::TrefferAuswahl(i, true));
    senden(&mut app, Message::Ersatz("Hans".into()));
    senden(&mut app, Message::ErsetzenAusgewaehlt);
    assert!(
        matches!(app.dialog, Some(Dialog::Ersetzen { .. })),
        "{:?}",
        app.dialog
    );
    // Die Änderung von SAM_9010 wartet im Hintergrund (Aufgabe noch nicht ausgeführt).
    let schreiben = app.update(Message::ErsetzenBestaetigt);
    assert!(app.fundstellen.is_some());

    senden(&mut app, Message::ExportZeigen);
    senden(
        &mut app,
        Message::ExportUmfang(ExportUmfang::Gruppe("VII".into())),
    );
    senden(&mut app, Message::MeldungSchliessen);
    exportieren(&mut app, &ziel);
    assert!(!ziel.exists(), "wartet auf die Änderung der anderen Seite");
    assert!(app.export.beschaeftigt());
    assert_eq!(meldung(&app), lesepult_app::export::VOR_DEM_EXPORT.t());

    // Die Änderung ist geschrieben: jetzt wird exportiert, mit dem neuen Wort.
    gemeinsam::ausfuehren(&mut app, schreiben);
    let t = text(&ziel);
    assert!(t.contains("Hans Beispiel"), "{t}");
    assert!(!t.contains("Johann"), "{t}");
    // (Die Meldung kann danach „Alle Fundstellen erledigt“ sein: das Feld schließt sich
    // 0,7 s nach der letzten Änderung.)
    assert!(!app.export.beschaeftigt());
}

/// Review Runde 1 (R89): Lässt sich die offene Zeile nicht übernehmen, wird nicht
/// exportiert, und die Ablehnung steht sichtbar da; mit den gemerkten Wahlen geht es danach.
#[test]
fn zeile_nicht_uebernommen_meldet() {
    let (_d, _a, mut app, daten, _) = app_mit_dickert();
    let ziel = daten.parent().unwrap().join("nicht.docx");
    oeffnen(&mut app, SAM_9001);
    senden(&mut app, Message::Bearbeiten(1));
    assert!(
        app.projekt()
            .unwrap()
            .offen
            .as_ref()
            .unwrap()
            .editor
            .is_some(),
        "Zeile im Feld"
    );
    // Eine andere Seite lädt gerade: die Zeile wird nicht übernommen (SEITE_LAEDT).
    app.projekt_mut().unwrap().oeffnet = Some(SAM_9002.into());
    senden(&mut app, Message::ExportZeigen);
    senden(&mut app, Message::ExportFormat(FORMAT_WORD));
    exportieren(&mut app, &ziel);
    assert!(!ziel.exists());
    assert!(!app.export.beschaeftigt());
    let m = app.meldung.as_ref().expect("Meldung");
    assert!(m.fehler);
    assert_eq!(
        m.text,
        format!("Nicht exportiert: {}", lesepult_app::app::SEITE_LAEDT.t())
    );
    assert!(
        matches!(&m.aktion, Some((t, Message::ExportZeigen)) if t == "Erneut exportieren …"),
        "{m:?}"
    );
    // Die Zeile ist nicht verloren; die Wahlen sind gemerkt.
    assert!(
        app.projekt()
            .unwrap()
            .offen
            .as_ref()
            .unwrap()
            .editor
            .is_some()
    );
    app.projekt_mut().unwrap().oeffnet = None;
    senden(&mut app, Message::ExportZeigen);
    assert_eq!(dialog(&app).format, FORMAT_WORD);
    exportieren(&mut app, &ziel);
    assert_eq!(meldung(&app), "3 Seiten exportiert");
    assert!(ziel.exists());
}
