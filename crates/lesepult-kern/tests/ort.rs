//! Prüft Projekte, Ablageorte, App-Einstellungen und Zusatz-Ids.
//! Alles in `tempfile`-Ordnern mit erfundenen Namen.

use lesepult_kern::einstellungen::{
    AppEinstellungen, EinstellungenFehler, laden, programmordner_suchen,
};
use lesepult_kern::fehler::Fehler;
use lesepult_kern::layout::Doppelseiten;
use lesepult_kern::ort::{
    DICKERT_ZUSAETZE, Muster, ist_konflikt, ist_konflikt_mit, ist_seite, konfliktkopien,
    projekt_aus_ordner, projekt_mit_namen, python_projekte, python_projekte_mit_frist,
    seitendateien,
};
use lesepult_kern::zusatz::ZusatzId;
use serde_json::json;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

fn schreibe(wurzel: &Path, rel: &str, inhalt: &str) {
    let p = wurzel.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, inhalt).unwrap();
}

fn einstellungen(prog: &Path, j: serde_json::Value) {
    fs::create_dir_all(prog).unwrap();
    fs::write(prog.join("einstellungen.json"), j.to_string()).unwrap();
}

fn frei(wurzel: &Path, projekt: serde_json::Value) -> lesepult_kern::ort::Projekt {
    schreibe(wurzel, "projekt.json", &projekt.to_string());
    projekt_aus_ordner(wurzel, None, &wurzel.join("arbeit")).unwrap()
}

fn rels(p: &lesepult_kern::ort::Projekt) -> Vec<String> {
    seitendateien(p)
        .unwrap()
        .into_iter()
        .map(|(r, _)| r)
        .collect()
}

#[test]
fn alte_einstellungen_ergeben_dickert() {
    let t = tempfile::tempdir().unwrap();
    let prog = t.path().join("prog");
    let daten = t.path().join("d");
    let fotos = t.path().join("f");
    einstellungen(&prog, json!({"daten": daten, "fotos": fotos}));
    let l = python_projekte(&prog, t.path());
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].name, "Dickert");
    assert_eq!(l[0].daten, daten);
    assert_eq!(l[0].fotos.as_deref(), Some(fotos.as_path()));
    assert_eq!(l[0].arbeit, prog);
    assert_eq!(l[0].muster, Muster::Dickert);
}

#[test]
fn projektliste_dazu() {
    let t = tempfile::tempdir().unwrap();
    let prog = t.path().join("prog");
    einstellungen(
        &prog,
        json!({"daten": t.path().join("d"),
               "projekte": [
                 {"name": "Leumundsbuch 1846–1858", "daten": t.path().join("l")},
                 {"name": "Tagebuch", "daten": t.path().join("t"), "fotos": t.path().join("tf")}]}),
    );
    let l = python_projekte(&prog, t.path());
    let namen: Vec<_> = l.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(namen, ["Dickert", "Leumundsbuch 1846–1858", "Tagebuch"]);
    assert!(
        l[1].arbeit.ends_with("_projekte/leumundsbuch-1846-1858"),
        "{:?}",
        l[1].arbeit
    );
    assert_eq!(l[2].fotos, Some(t.path().join("tf")));
}

#[test]
fn freies_projekt_ohne_daten_nimmt_platzhalter() {
    let t = tempfile::tempdir().unwrap();
    let prog = t.path().join("prog");
    einstellungen(&prog, json!({"projekte": [{"name": "Tagebuch"}]}));
    let l = python_projekte(&prog, t.path());
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].name, "Tagebuch");
    assert_eq!(l[0].daten, prog.join("_projekte/daten"));
}

#[test]
fn dickert_sucht_in_nextcloud() {
    let t = tempfile::tempdir().unwrap();
    let heim = t.path().join("heim");
    let ziel = heim.join("Library/CloudStorage/Nextcloud-konto/Ahnenforschung/Dickert-Abschrift");
    fs::create_dir_all(&ziel).unwrap();
    let prog = t.path().join("prog");
    einstellungen(&prog, json!({}));
    let l = python_projekte(&prog, &heim);
    assert_eq!(l[0].daten, ziel);
    assert_eq!(l[0].fotos, None);
    // ohne Fund: Programmordner
    let l = python_projekte(&prog, &t.path().join("leer"));
    assert_eq!(l[0].daten, prog);
}

/// Wie `DickertSelbstsuche` in `tests/test_ort.py`: Legt die Python-App ein freies Projekt an,
/// bleibt das selbst gefundene Dickert in der Liste, und zwar vorn.
#[test]
fn dickert_bleibt_neben_freien_projekten() {
    let t = tempfile::tempdir().unwrap();
    let heim = t.path().join("heim");
    let ziel = heim.join("Nextcloud/Ahnenforschung/Dickert-Abschrift");
    fs::create_dir_all(&ziel).unwrap();
    let prog = t.path().join("prog");
    let namen = |heim: &Path| -> Vec<String> {
        python_projekte(&prog, heim)
            .into_iter()
            .map(|p| p.name)
            .collect()
    };
    let frei = json!({"name": "X", "daten": t.path().join("x")});
    einstellungen(&prog, json!({"projekte": [frei], "aktiv": "X"}));
    assert_eq!(namen(&heim), ["Dickert", "X"]);
    assert_eq!(python_projekte(&prog, &heim)[0].daten, ziel);
    assert_eq!(namen(&t.path().join("leer")), ["X"], "ohne Fund nur freie");
    // Ein eigener Eintrag „Dickert“ gilt statt der Selbstsuche und steht vorn.
    let eigener = json!({"name": "Dickert", "daten": t.path().join("d")});
    einstellungen(&prog, json!({"projekte": [frei, eigener]}));
    assert_eq!(namen(&heim), ["Dickert", "X"]);
    assert_eq!(python_projekte(&prog, &heim)[0].daten, t.path().join("d"));
}

/// Ohne `projekt.json` (oder ohne gültiges Muster darin) entscheidet wie in der Python-App
/// der Name: nur „Dickert“ ist Dickert.
#[test]
fn freies_projekt_ohne_projekt_json_ist_frei() {
    let t = tempfile::tempdir().unwrap();
    let prog = t.path().join("prog");
    let (d, x) = (t.path().join("d"), t.path().join("x"));
    schreibe(&d, "VI/SAM_9001.json", "{}");
    schreibe(&x, "Heft 1/Foto 2.json", "{}");
    einstellungen(
        &prog,
        json!({"daten": d, "projekte": [{"name": "Tagebuch", "daten": x}]}),
    );
    for inhalt in [None, Some("{}"), Some(r#"{"muster": "quatsch"}"#)] {
        if let Some(inhalt) = inhalt {
            schreibe(&d, "projekt.json", inhalt);
            schreibe(&x, "projekt.json", inhalt);
        }
        let l = python_projekte(&prog, t.path());
        assert_eq!(l[0].muster, Muster::Dickert, "{inhalt:?}");
        assert_eq!(rels(&l[0]), ["VI/SAM_9001.json"]);
        assert_eq!(l[1].muster, Muster::Frei, "{inhalt:?}");
        assert!(l[1].zusaetze.is_empty() && l[1].warnung.is_none());
        assert_eq!(rels(&l[1]), ["Heft 1/Foto 2.json"]);
        let p = projekt_mit_namen("Tagebuch", &x, None, &l[1].arbeit).unwrap();
        assert_eq!(p, l[1], "beim Öffnen dasselbe");
    }
    // Ausdrücklich genannt gilt das Muster, wie immer das Projekt heißt.
    schreibe(&x, "projekt.json", r#"{"muster": "dickert"}"#);
    assert_eq!(python_projekte(&prog, t.path())[1].muster, Muster::Dickert);
}

#[test]
fn ohne_projekt_json_dickert() {
    let t = tempfile::tempdir().unwrap();
    let p = projekt_aus_ordner(t.path(), None, &t.path().join("a")).unwrap();
    assert_eq!(p.muster, Muster::Dickert);
    assert_eq!(p.zusaetze, DICKERT_ZUSAETZE.map(String::from).to_vec());
    assert!(p.zusatz("personen"));
    assert_eq!(p.bilder(), t.path().join("a/_bilder"));
    assert_eq!(p.sicherung(), t.path().join("a/_sicherung"));
    assert_eq!(p.glossar(), t.path().join("glossar.json"));
}

#[test]
fn freies_projekt_zusaetze() {
    let t = tempfile::tempdir().unwrap();
    let p = frei(
        t.path(),
        json!({"muster": "frei", "zusaetze": [], "titel": "Heft"}),
    );
    assert_eq!(p.muster, Muster::Frei);
    assert_eq!(p.titel, "Heft");
    assert!(!p.zusatz("personen"));
    let t2 = tempfile::tempdir().unwrap();
    let q = frei(t2.path(), json!({"muster": "frei"}));
    assert!(q.zusaetze.is_empty());
    let r = frei(
        tempfile::tempdir().unwrap().path(),
        json!({"muster": "unbekannt"}),
    );
    assert_eq!(r.muster, Muster::Dickert);
}

#[test]
fn seiten_dickert() {
    let t = tempfile::tempdir().unwrap();
    for rel in [
        "VII/SAM_9010.json",
        "VI/SAM_9002.json",
        "VI/SAM_9001.json",
        "VI/SAM_9001 (conflicted copy 2026-12-01).json",
        "notizen/x.json",
        "glossar.json",
    ] {
        schreibe(t.path(), rel, "{}");
    }
    let p = projekt_aus_ordner(t.path(), None, t.path()).unwrap();
    assert_eq!(
        rels(&p),
        ["VI/SAM_9001.json", "VI/SAM_9002.json", "VII/SAM_9010.json"]
    );
    assert!(ist_seite(&p, "VI/SAM_9001.json"));
    assert!(ist_seite(&p, "VI\\SAM_9001.json"));
    assert!(!ist_seite(&p, "notizen/x.json"));
    assert!(!ist_seite(&p, "VI/SAM_9001 (conflicted copy).json"));
}

#[test]
fn seiten_frei_natuerlich() {
    let t = tempfile::tempdir().unwrap();
    let p = frei(t.path(), json!({"muster": "frei"}));
    for rel in [
        "Heft 1/Foto 10.json",
        "Heft 1/Foto 2.json",
        "Heft 2/Foto 1.json",
        "Heft 10/Foto 1.json",
        "lose.json",
        "~x.json",
        "_sicherung/a.json",
        ".versteckt/b.json",
        "glossar.json",
        "zeichen_eigen.json",
        "A/B/C/zu tief.json",
        "A/B/tief genug.json",
    ] {
        schreibe(t.path(), rel, "{}");
    }
    assert_eq!(
        rels(&p),
        [
            "lose.json",
            "A/B/tief genug.json",
            "Heft 1/Foto 2.json",
            "Heft 1/Foto 10.json",
            "Heft 2/Foto 1.json",
            "Heft 10/Foto 1.json"
        ]
    );
    assert!(!ist_seite(&p, "projekt.json"));
    assert!(!ist_seite(&p, "A/B/C/zu tief.json"));
}

#[test]
fn konfliktkopien_ignoriert() {
    let t = tempfile::tempdir().unwrap();
    schreibe(t.path(), "VI/SAM_9001.json", "{}");
    schreibe(
        t.path(),
        "VI/SAM_9001 (conflicted copy 2026-12-01).json",
        "{}",
    );
    let p = projekt_aus_ordner(t.path(), None, t.path()).unwrap();
    assert_eq!(rels(&p), ["VI/SAM_9001.json"]);
    assert_eq!(
        konfliktkopien(&p),
        ["VI/SAM_9001 (conflicted copy 2026-12-01).json"]
    );
    let t2 = tempfile::tempdir().unwrap();
    let q = frei(t2.path(), json!({"muster": "frei"}));
    schreibe(t2.path(), "H/a.json", "{}");
    schreibe(t2.path(), "H/a (Konflikt 2).json", "{}");
    assert_eq!(rels(&q), ["H/a.json"]);
    assert_eq!(konfliktkopien(&q), ["H/a (Konflikt 2).json"]);
}

/// Ältere Nextcloud-Fassungen schreiben Konfliktkopien als `<Name>_conflict-JJJJMMTT-HHMMSS`
/// (Task-20-Review g).
#[test]
fn konfliktkopie_alte_nextcloud_form() {
    let t = tempfile::tempdir().unwrap();
    let q = frei(t.path(), json!({"muster": "frei"}));
    schreibe(t.path(), "H/a.json", "{}");
    schreibe(t.path(), "H/a_conflict-20231105-143012.json", "{}");
    schreibe(t.path(), "H/b_conflict-2023.json", "{}");
    assert_eq!(rels(&q), ["H/a.json", "H/b_conflict-2023.json"]);
    assert_eq!(konfliktkopien(&q), ["H/a_conflict-20231105-143012.json"]);
}

/// R47: Konfliktkopien verschiedener Programme zum Abgleich (Nextcloud, Dropbox,
/// Syncthing, OneDrive). iCloud-Kopien „Name 2.json“ sind nicht eindeutig (eine Seite
/// darf so heißen) und zählen nicht.
#[test]
fn konfliktkopien_mehrerer_sync_programme() {
    let ja = [
        "SAM_9001 (conflicted copy 2026-12-01 101010).json",
        "SAM_9001_conflict-20231105-143012.json",
        "SAM_9001 (Konflikt 2).json",
        "SAM_9001 (Anna Muster's conflicted copy 2026-12-01).json",
        "SAM_9001 (Konfliktkopie von Anna Muster 2026-12-01).json",
        "SAM_9001.sync-conflict-20261201-101010-ABCDEF1.json",
        "SAM_9001-RECHNER-ANNA.json",
        "SAM_9001-rechner-anna.json",
    ];
    let original = |o: &str| o == "SAM_9001.json";
    for n in ja {
        assert!(ist_konflikt_mit(n, Some("RECHNER-ANNA"), original), "{n}");
    }
    // R54: OneDrive nur, wenn das Original im selben Ordner liegt
    assert!(!ist_konflikt_mit(
        "SAM_9001-RECHNER-ANNA.json",
        Some("RECHNER-ANNA"),
        |_| false
    ));
    assert!(!ist_konflikt("SAM_9001-RECHNER-ANNA.json"));
    assert!(ist_konflikt(
        "SAM_9001 (conflicted copy 2026-12-01 101010).json"
    ));
    let nein = [
        "SAM_9001.json",
        "Foto 2.json",
        "SAM_9001 2.json",
        "Heft-1.json",
        "SAM_9001-RECHNER-ANNA-alt.json",
        "conflicted copy.json",
        "SAM_9001 (Kopie).json",
    ];
    for n in nein {
        assert!(!ist_konflikt_mit(n, Some("RECHNER-ANNA"), |_| true), "{n}");
    }
    // ohne bekannten Rechnernamen keine OneDrive-Kopie
    assert!(!ist_konflikt_mit(
        "SAM_9001-RECHNER-ANNA.json",
        None,
        |_| true
    ));
    assert!(!ist_konflikt_mit("SAM_9001-.json", Some(""), |_| true));
}

#[test]
fn zuletzt_hoechstens_12_ohne_doppelte() {
    let mut e = AppEinstellungen::default();
    for i in 0..15 {
        e.zuletzt_merken(Path::new(&format!("/p/{i}")));
    }
    assert_eq!(e.zuletzt.len(), 12);
    assert_eq!(e.zuletzt[0], PathBuf::from("/p/14"));
    e.zuletzt_merken(Path::new("/p/10"));
    assert_eq!(e.zuletzt.len(), 12);
    assert_eq!(e.zuletzt[0], PathBuf::from("/p/10"));
    assert_eq!(
        e.zuletzt
            .iter()
            .filter(|p| **p == Path::new("/p/10"))
            .count(),
        1
    );
}

#[test]
fn einstellungen_speichern_laden_atomar() {
    let t = tempfile::tempdir().unwrap();
    let datei = t.path().join("sub/lesepult.json");
    let mut e = AppEinstellungen::default();
    assert_eq!(e.frist_s, 20);
    e.zuletzt_merken(Path::new("/x"));
    e.schriftgroesse = 17;
    e.ansicht.entry("Tagebuch".into()).or_default().filter = "unsicher".into();
    e.speichern(&datei).unwrap();
    let namen: Vec<_> = fs::read_dir(datei.parent().unwrap())
        .unwrap()
        .map(|d| d.unwrap().file_name())
        .collect();
    assert_eq!(namen.len(), 1, "keine Zwischendatei: {namen:?}");
    let g = laden(&datei).unwrap();
    assert_eq!(g.schriftgroesse, 17);
    assert_eq!(g.zuletzt, vec![PathBuf::from("/x")]);
    assert_eq!(g.ansicht["Tagebuch"].filter, "unsicher");
    // Fehlendes ergibt Standard
    assert_eq!(
        laden(&t.path().join("nix.json")).unwrap().schriftgroesse,
        e_standard()
    );
    // Teilweise Datei: Rest Standard
    fs::write(&datei, r#"{"schriftgroesse": 19}"#).unwrap();
    let h = laden(&datei).unwrap();
    assert_eq!((h.schriftgroesse, h.frist_s), (19, 20));
}

/// Regel R35: Eine vorhandene, aber kaputte Einstellungsdatei ist ein Fehler (nie still
/// Standard, sonst überschreibt das nächste Speichern sie), wie `EinstellungenKaputt`.
#[test]
fn kaputte_einstellungen_sind_fehler() {
    let t = tempfile::tempdir().unwrap();
    let datei = t.path().join("einstellungen.json");
    for inhalt in ["{kaputt", "[1, 2]", r#"{"frist_s": "zwanzig"}"#, ""] {
        fs::write(&datei, inhalt).unwrap();
        match laden(&datei) {
            Err(EinstellungenFehler::Kaputt(m)) => assert!(!m.is_empty()),
            andere => panic!("{inhalt:?}: {andere:?}"),
        }
        assert_eq!(fs::read_to_string(&datei).unwrap(), inhalt, "unverändert");
    }
    // ein Ordner statt einer Datei ist nicht lesbar
    let ordner = t.path().join("ordner.json");
    fs::create_dir(&ordner).unwrap();
    assert!(matches!(
        laden(&ordner),
        Err(EinstellungenFehler::Kaputt(_))
    ));
}

fn e_standard() -> u16 {
    AppEinstellungen::default().schriftgroesse
}

#[test]
fn programmordner_wird_an_pruefen_py_erkannt() {
    let t = tempfile::tempdir().unwrap();
    assert_eq!(programmordner_suchen(t.path()), None);
    fs::create_dir_all(t.path().join("Documents/transcription-desk")).unwrap();
    assert_eq!(
        programmordner_suchen(t.path()),
        None,
        "ohne pruefen.py nicht erkannt"
    );
    schreibe(t.path(), "Documents/transcription-desk/pruefen.py", "");
    assert_eq!(
        programmordner_suchen(t.path()),
        Some(t.path().join("Documents/transcription-desk"))
    );
    schreibe(
        t.path(),
        "Developer/Ahnenforschung/transcription-desk/pruefen.py",
        "",
    );
    assert_eq!(
        programmordner_suchen(t.path()),
        Some(t.path().join("Developer/Ahnenforschung/transcription-desk"))
    );
}

#[test]
fn aliase_ergeben_module() {
    use ZusatzId::*;
    let t = tempfile::tempdir().unwrap();
    let p = projekt_aus_ordner(t.path(), None, t.path()).unwrap();
    let ein = p.zusaetze_ein().ein;
    assert_eq!(
        ein,
        BTreeSet::from([
            KiLesung,
            Bildausschnitte,
            Zeichenkatalog,
            Eintraege,
            Hausgeschichte
        ])
    );
    assert_eq!(ZusatzId::aus_name("transkribus"), [KiLesung]);
    assert_eq!(
        ZusatzId::aus_name("kurzschrift"),
        [Bildausschnitte, Zeichenkatalog]
    );
    assert_eq!(ZusatzId::aus_name("glossar"), [Zeichenkatalog, KiLesung]);
    assert_eq!(ZusatzId::aus_name("personen"), [Eintraege]);
    assert_eq!(ZusatzId::aus_name("gedcom"), [Eintraege]);
    assert_eq!(ZusatzId::aus_name("hausgeschichte"), [Hausgeschichte]);
    assert_eq!(ZusatzId::aus_name("diktat"), [Diktat]);
    assert_eq!(ZusatzId::aus_name("abschrift-import"), [AbschriftImport]);
    assert_eq!(ZusatzId::aus_name("ki-lesung"), [KiLesung]);
    assert_eq!(ZusatzId::aus_name("unbekannt"), Vec::<ZusatzId>::new());
    assert_eq!(Bildausschnitte.id(), "bildausschnitte");
    assert_eq!(AbschriftImport.id(), "abschrift-import");

    let t2 = tempfile::tempdir().unwrap();
    let q = frei(
        t2.path(),
        json!({"muster": "frei", "zusaetze": ["kurzschrift", "irgendwas"]}),
    );
    assert_eq!(
        q.zusaetze_ein().ein,
        BTreeSet::from([Bildausschnitte, Zeichenkatalog])
    );
    // unbekannter Name bleibt in der Liste (nicht entfernt)
    assert_eq!(q.zusaetze, ["kurzschrift", "irgendwas"]);
    let t3 = tempfile::tempdir().unwrap();
    let r = frei(
        t3.path(),
        json!({"muster": "frei", "zusaetze": ["bildausschnitte"]}),
    );
    assert_eq!(r.zusaetze_ein().ein, BTreeSet::from([Bildausschnitte]));
}

#[test]
fn zusatz_konfig_gelesen() {
    let t = tempfile::tempdir().unwrap();
    let p = frei(
        t.path(),
        json!({"muster": "frei", "zusaetze": ["bildausschnitte"],
               "zusatz": {"bildausschnitte": {"arten": ["Wort", "Zeile"]}}}),
    );
    let z = p.zusaetze_ein();
    assert_eq!(
        z.konfig["bildausschnitte"]["arten"],
        json!(["Wort", "Zeile"])
    );
}

/// Ruling R66: `doppelseiten` aus `projekt.json` wie ort.py:170 – nur "aus", "an",
/// "auto"; fehlt es oder ist es etwas anderes, gilt "aus".
#[test]
fn doppelseiten_gelesen() {
    for (wert, soll) in [
        (json!("an"), Doppelseiten::An),
        (json!("auto"), Doppelseiten::Auto),
        (json!("aus"), Doppelseiten::Aus),
        (json!("ja"), Doppelseiten::Aus),
        (json!(true), Doppelseiten::Aus),
    ] {
        let t = tempfile::tempdir().unwrap();
        let p = frei(t.path(), json!({"muster": "frei", "doppelseiten": wert}));
        assert_eq!(p.doppelseiten, soll, "{wert}");
    }
    let t = tempfile::tempdir().unwrap();
    assert_eq!(
        frei(t.path(), json!({"muster": "frei"})).doppelseiten,
        Doppelseiten::Aus
    );
}

#[test]
fn mitgelieferte_testdaten() {
    let wurzel = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/daten/projekte/frei");
    let t = tempfile::tempdir().unwrap();
    let p = projekt_aus_ordner(&wurzel, None, t.path()).unwrap();
    assert_eq!(p.titel, "Beispielheft");
    assert_eq!(rels(&p), ["Heft 1/DSC04588.json", "Heft 1/DSC04594.json"]);
}

#[test]
fn kaputte_projekt_json_ist_fehler_fehlende_nicht() {
    let t = tempfile::tempdir().unwrap();
    for inhalt in ["{kaputt", "[]", "42"] {
        schreibe(t.path(), "projekt.json", inhalt);
        let f = projekt_aus_ordner(t.path(), None, &t.path().join("a")).unwrap_err();
        match f {
            Fehler::Ungueltig(m) => assert!(m.starts_with("projekt.json nicht lesbar: "), "{m}"),
            a => panic!("erwartet Ungueltig, war {a:?}"),
        }
    }
    // Fehlt die Datei, gilt Dickert.
    let leer = tempfile::tempdir().unwrap();
    assert!(projekt_aus_ordner(leer.path(), None, leer.path()).is_ok());
}

#[test]
fn python_projekte_kaputte_projekt_json_wird_gemeldet_nie_still_dickert() {
    let t = tempfile::tempdir().unwrap();
    let prog = t.path().join("prog");
    let heft = t.path().join("heft");
    let dick = t.path().join("dick");
    schreibe(&heft, "projekt.json", "{kaputt");
    schreibe(&dick, "projekt.json", "[]");
    einstellungen(
        &prog,
        json!({"daten": dick.to_str().unwrap(), "projekte": [
            {"name": "Leumundsbuch", "daten": heft.to_str().unwrap()}
        ]}),
    );
    let l = python_projekte(&prog, t.path());
    assert_eq!(l.len(), 2);
    // Nicht „Dickert“: frei, ohne Zusätze, mit Warnung.
    let lb = l.iter().find(|p| p.name == "Leumundsbuch").unwrap();
    assert_eq!(lb.muster, Muster::Frei);
    assert!(lb.zusaetze.is_empty());
    assert!(
        lb.warnung
            .as_deref()
            .unwrap()
            .starts_with("projekt.json nicht lesbar: ")
    );
    // „Dickert“ bleibt Dickert, aber mit Warnung.
    assert_eq!(l[0].name, "Dickert");
    assert_eq!(l[0].muster, Muster::Dickert);
    assert!(l[0].warnung.is_some());
    // Heile Dateien: keine Warnung.
    let ok = tempfile::tempdir().unwrap();
    einstellungen(&prog, json!({"daten": ok.path().to_str().unwrap()}));
    assert!(python_projekte(&prog, t.path())[0].warnung.is_none());
}

#[test]
fn haengende_nextcloud_suche_gilt_als_nicht_gefunden() {
    let t = tempfile::tempdir().unwrap();
    let prog = t.path().join("prog");
    let heim = t.path().join("heim");
    fs::create_dir_all(heim.join("Nextcloud/Ahnenforschung/Dickert-Abschrift")).unwrap();
    einstellungen(&prog, json!({}));
    // Ohne Hänger wird gefunden.
    let l = python_projekte(&prog, &heim);
    assert_eq!(
        l[0].daten,
        heim.join("Nextcloud/Ahnenforschung/Dickert-Abschrift")
    );
    // Mit hängender Prüfung: nach der Frist nicht gefunden, kein Absturz.
    let ende = std::time::Instant::now();
    let l = python_projekte_mit_frist(
        &prog,
        &heim,
        std::time::Duration::from_millis(100),
        std::sync::Arc::new(|p: &Path| {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            p.is_dir()
        }),
    );
    assert!(ende.elapsed() < std::time::Duration::from_millis(1400));
    assert_eq!(l[0].daten, prog);
    assert_eq!(l[0].fotos, None);
}

#[test]
fn speichern_aus_zwei_threads_gleichzeitig() {
    let t = tempfile::tempdir().unwrap();
    let datei = t.path().join("einstellungen.json");
    let barriere = std::sync::Arc::new(std::sync::Barrier::new(2));
    let handles: Vec<_> = (0..2u16)
        .map(|i| {
            let (datei, barriere) = (datei.clone(), barriere.clone());
            std::thread::spawn(move || {
                let e = AppEinstellungen {
                    schriftgroesse: 10 + i,
                    ..AppEinstellungen::default()
                };
                barriere.wait();
                for _ in 0..200 {
                    e.speichern(&datei).unwrap();
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    let g = laden(&datei).unwrap();
    assert!(g.schriftgroesse == 10 || g.schriftgroesse == 11);
    let namen: Vec<String> = fs::read_dir(t.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(namen, ["einstellungen.json"], "keine Zwischendateien übrig");
}
