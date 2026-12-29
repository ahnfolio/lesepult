//! Tests zum Export als Text und Word. Seiten sind erfunden; Dateien entstehen nur
//! unter `tempfile`.

use lesepult_kern::auszeichnung::ohne_auszeichnung;
use lesepult_kern::export::{
    AuszeichnungAls, Docx, ExportOptionen, Exportformat, Text, UnsicherAls, export_schreiben,
    export_schreiben_mit,
};
use lesepult_kern::seite::Seite;
use serde_json::{Value, json};
use std::io::{Cursor, Read};
use std::path::Path;

fn seite(j: Value) -> Seite {
    Seite::aus_bytes(serde_json::to_string(&j).unwrap().as_bytes()).unwrap()
}

fn zeilen(texte: &[&str]) -> Seite {
    let z: Vec<Value> = texte
        .iter()
        .enumerate()
        .map(|(i, t)| json!({"n": i + 1, "text": t}))
        .collect();
    seite(json!({"zeilen": z}))
}

fn opt() -> ExportOptionen {
    ExportOptionen {
        seitenkoepfe: false,
        ..ExportOptionen::default()
    }
}

fn als_text(texte: &[&str], o: &ExportOptionen) -> String {
    let s = zeilen(texte);
    let mut aus = Vec::new();
    Text.schreiben(&[("A.json".to_string(), &s)], o, &mut aus)
        .unwrap();
    String::from_utf8(aus).unwrap()
}

fn fliessend(texte: &[&str]) -> String {
    let o = ExportOptionen {
        zeilengetreu: false,
        ..opt()
    };
    als_text(texte, &o).trim_end().to_owned()
}

fn docx_bytes(seiten: &[(String, &Seite)], o: &ExportOptionen) -> Vec<u8> {
    let mut aus = Vec::new();
    Docx.schreiben(seiten, o, &mut aus).unwrap();
    aus
}

fn teil(zip: &mut zip::ZipArchive<Cursor<Vec<u8>>>, name: &str) -> String {
    let mut s = String::new();
    zip.by_name(name)
        .unwrap_or_else(|_| panic!("{name} fehlt"))
        .read_to_string(&mut s)
        .unwrap();
    s
}

fn docx_teile(seiten: &[(String, &Seite)], o: &ExportOptionen) -> (String, String) {
    let mut zip = zip::ZipArchive::new(Cursor::new(docx_bytes(seiten, o))).unwrap();
    (
        teil(&mut zip, "word/document.xml"),
        teil(&mut zip, "word/footnotes.xml"),
    )
}

#[test]
fn text_zeilengetreu() {
    let t = als_text(&["Anna\tMuster", "", "Georg  Probe"], &opt());
    assert_eq!(t, "Anna\tMuster\n\nGeorg  Probe\n");
}

#[test]
fn text_fliessend_trennung() {
    assert_eq!(fliessend(&["Der Kauf-", "mann kam"]), "Der Kaufmann kam");
    assert_eq!(fliessend(&["Kauf¬", "mann"]), "Kaufmann");
    assert_eq!(fliessend(&["Kauf=", "mann"]), "Kaufmann");
    // ohne Trennung: ein Leerzeichen
    assert_eq!(fliessend(&["Anna", "Muster"]), "Anna Muster");
}

#[test]
fn fliessend_trennstrich_nur_im_wort() {
    // Strich vor Zahl, nach Zahl oder allein: ein echter Strich, nicht verbinden.
    assert_eq!(fliessend(&["im Jahr 1800-", "1810"]), "im Jahr 1800- 1810");
    assert_eq!(fliessend(&["Anna -", "Maria"]), "Anna - Maria");
    assert_eq!(fliessend(&["Anna-", "123"]), "Anna- 123");
    // Großbuchstabe nach Strich: Doppelname, Strich bleibt
    assert_eq!(fliessend(&["Anna-", "Maria"]), "Anna-Maria");
    // `=` hinter Nichtbuchstabe bleibt stehen
    assert_eq!(fliessend(&["1=", "mann"]), "1= mann");
}

#[test]
fn fliessend_trennung_in_auszeichnung_bleibt() {
    // `=` am Ende innerhalb von Auszeichnung wird nicht verbunden (Word, echte Läufe).
    let s = zeilen(&["[-Kauf=-]", "mann", "Kauf=", "mann"]);
    let o = ExportOptionen {
        zeilengetreu: false,
        ..opt()
    };
    let (doc, _) = docx_teile(&[("A.json".into(), &s)], &o);
    assert!(doc.contains("Kauf="), "{doc}");
    assert!(doc.contains("Kaufmann"), "{doc}");
    // Text, Formatierung: Rohform `[-Kauf=-]` endet auf `]`, nichts wird verbunden
    let t = als_text(&["[-Kauf=-]", "mann"], &o);
    assert_eq!(t.trim_end(), "[-Kauf=-] mann");
}

#[test]
fn fliessend_trennung_in_schrift_auszeichnung_bleibt() {
    // Wie im Text (`{rot:Kauf=}` endet auf `}`): rot, Bleistift, unterstrichen und doppelt
    // unterstrichen nehmen das `=` am Zeilenende aus dem Verbinden heraus.
    let o = ExportOptionen {
        zeilengetreu: false,
        ..opt()
    };
    for roh in ["{rot:Kauf=}", "{blei:Kauf=}", "_Kauf=_", "__Kauf=__"] {
        let s = zeilen(&[roh, "mann"]);
        let (doc, _) = docx_teile(&[("A.json".into(), &s)], &o);
        assert!(doc.contains("Kauf="), "{roh}: {doc}");
        assert!(doc.contains("mann"), "{roh}: {doc}");
    }
}

#[test]
fn fliessend_tab_wird_leerzeichen() {
    assert_eq!(fliessend(&["a\tb", "", "c"]), "a b c");
}

#[test]
fn unsicher_klammer_und_lesarten() {
    let s = seite(json!({"zeilen": [{
        "n": 1, "text": "Anna [?Muster] Probe",
        "unsicher": [{"stelle": "[?Muster]", "lesarten": ["Muster", "Mustor"]}]
    }]}));
    let mut o = opt();
    o.unsicher = UnsicherAls::KlammerUndLesarten;
    let mut aus = Vec::new();
    Text.schreiben(&[("A.json".into(), &s)], &o, &mut aus)
        .unwrap();
    let t = String::from_utf8(aus).unwrap();
    assert!(t.contains("Anna Muster[?]¹ Probe"), "{t}");
    assert!(t.contains("1 Lesarten: Muster | Mustor"), "{t}");
    o.unsicher = UnsicherAls::Klammer;
    let mut aus = Vec::new();
    Text.schreiben(&[("A.json".into(), &s)], &o, &mut aus)
        .unwrap();
    let t = String::from_utf8(aus).unwrap();
    assert_eq!(t, "Anna Muster[?] Probe\n");
    o.unsicher = UnsicherAls::Unmarkiert;
    let mut aus = Vec::new();
    Text.schreiben(&[("A.json".into(), &s)], &o, &mut aus)
        .unwrap();
    assert_eq!(String::from_utf8(aus).unwrap(), "Anna Muster Probe\n");
}

#[test]
fn unsicher_leer_ist_nur_klammer() {
    let o = ExportOptionen {
        unsicher: UnsicherAls::Klammer,
        ..opt()
    };
    assert_eq!(als_text(&["a [?] b"], &o), "a [?] b\n");
}

#[test]
fn unsicher_lesarten_in_docx_als_fussnote() {
    let s = seite(json!({"zeilen": [{
        "n": 1, "text": "Anna [?Muster]",
        "unsicher": [{"stelle": "[?Muster]", "lesarten": ["Muster", "Mustor"]}]
    }]}));
    let (doc, fn_) = docx_teile(&[("A.json".into(), &s)], &opt());
    assert!(doc.contains("<w:footnoteReference w:id=\"1\"/>"), "{doc}");
    assert!(fn_.contains("Lesarten: Muster | Mustor"), "{fn_}");
    roxmltree::Document::parse(&fn_).unwrap();
    // Trennnotizen -1 und 0, erste echte Fußnote 1
    assert!(fn_.contains("w:id=\"-1\"") && fn_.contains("w:id=\"0\""));
    assert!(fn_.contains("w:id=\"1\""));
}

#[test]
fn auszeichnung_weglassen() {
    let o = ExportOptionen {
        auszeichnung: AuszeichnungAls::Weglassen,
        ..opt()
    };
    let roh = "[-streich-] _unter_ {rot:rot} [alt→neu] [^drüber^]";
    let t = als_text(&[roh], &o);
    assert_eq!(t.trim_end(), ohne_auszeichnung(roh));
    assert_eq!(t.trim_end(), "streich unter rot neu drüber");
}

#[test]
fn auszeichnung_apparat() {
    let o = ExportOptionen {
        auszeichnung: AuszeichnungAls::Apparat,
        ..opt()
    };
    let t = als_text(&["a [-x-] b [alt→neu] _u_"], &o);
    assert!(t.starts_with("a ¹ b neu² u\n"), "{t}");
    assert!(t.contains("1 gestrichen: x"), "{t}");
    assert!(t.contains("2 überschrieben, vorher: alt"), "{t}");
}

#[test]
fn auszeichnung_formatierung_im_text_bleibt_klammerschrift() {
    let roh = "a [-x-] _u_ {rot:r} [alt→neu] ⟨Lesung⟩";
    assert_eq!(als_text(&[roh], &opt()), format!("{roh}\n"));
}

#[test]
fn platzhalter_bleibt() {
    for a in [
        AuszeichnungAls::Formatierung,
        AuszeichnungAls::Apparat,
        AuszeichnungAls::Weglassen,
    ] {
        let o = ExportOptionen {
            auszeichnung: a,
            ..opt()
        };
        let t = als_text(&["Anna ⟨?⟩ Muster"], &o);
        assert_eq!(t, "Anna ⟨?⟩ Muster\n", "{a:?}");
    }
    // Eine getippte Lesung bleibt sichtbar als Lesung, nie als Text ohne Zeichen.
    let t = als_text(&["⟨Kind⟩ ⟨?⟩"], &opt());
    assert_eq!(t, "⟨Kind⟩ ⟨?⟩\n");
    // ausgeschaltet (Regel R33): ein neutrales festes Zeichen „…“, nie eine Lesung, die
    // Stelle verschwindet nicht und es entstehen keine doppelten Leerzeichen
    let o = ExportOptionen {
        platzhalter: false,
        ..opt()
    };
    assert_eq!(als_text(&["Anna ⟨?⟩ Muster"], &o), "Anna … Muster\n");
    assert_eq!(als_text(&["⟨Kind⟩ ⟨?⟩"], &o), "⟨Kind⟩ …\n");
    let s = zeilen(&["Anna ⟨?⟩ Muster"]);
    let (doc, _) = docx_teile(&[("A.json".into(), &s)], &o);
    assert!(doc.contains("…") && !doc.contains("⟨?⟩"), "{doc}");
    // Word: auch dort steht der Platzhalter
    let s = zeilen(&["Anna ⟨?⟩ Muster"]);
    let (doc, _) = docx_teile(&[("A.json".into(), &s)], &opt());
    assert!(doc.contains("⟨?⟩"));
}

#[test]
fn nur_geprueft() {
    let a = seite(json!({"geprueft": true, "zeilen": [{"n": 1, "text": "Alpha"}]}));
    let b = seite(json!({"zeilen": [{"n": 1, "text": "Beta"}]}));
    let c = seite(json!({"status": "bearbeitung", "zeilen": [{"n": 1, "text": "Gamma"}]}));
    let alle = [
        ("A.json".to_string(), &a),
        ("B.json".to_string(), &b),
        ("C.json".to_string(), &c),
    ];
    let mut o = opt();
    let mut aus = Vec::new();
    Text.schreiben(&alle, &o, &mut aus).unwrap();
    let t = String::from_utf8(aus).unwrap();
    assert!(t.contains("Alpha") && t.contains("Beta") && t.contains("Gamma"));
    o.nur_geprueft = true;
    let mut aus = Vec::new();
    Text.schreiben(&alle, &o, &mut aus).unwrap();
    let t = String::from_utf8(aus).unwrap();
    assert!(t.contains("Alpha") && !t.contains("Beta") && !t.contains("Gamma"));
}

#[test]
fn umfang_bestimmt_auswahl_und_reihenfolge() {
    let a = zeilen(&["Alpha"]);
    let b = zeilen(&["Beta"]);
    let alle = [("A.json".to_string(), &a), ("B.json".to_string(), &b)];
    let mut o = opt();
    o.umfang = vec!["B.json".into(), "A.json".into()];
    let mut aus = Vec::new();
    Text.schreiben(&alle, &o, &mut aus).unwrap();
    let t = String::from_utf8(aus).unwrap();
    assert!(t.find("Beta").unwrap() < t.find("Alpha").unwrap());
    o.umfang = vec!["X.json".into()];
    let e = Text.schreiben(&alle, &o, &mut Vec::new()).unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::InvalidInput);
    assert!(e.to_string().contains("X.json"));
}

#[test]
fn seitenkopf_mit_foto() {
    let s = seite(json!({
        "bild": "SAM_9001.JPG", "seite_kopf": "Geburten 1850",
        "zeilen": [{"n": 1, "text": "Anna"}]
    }));
    let mut o = opt();
    o.seitenkoepfe = true;
    let mut aus = Vec::new();
    Text.schreiben(&[("VI/A.json".into(), &s)], &o, &mut aus)
        .unwrap();
    let t = String::from_utf8(aus).unwrap();
    assert_eq!(t, "Geburten 1850\nBand VI · SAM_9001\n\nAnna\n");
    // ohne Ordner: nur das Foto
    let mut aus = Vec::new();
    Text.schreiben(&[("A.json".into(), &s)], &o, &mut aus)
        .unwrap();
    assert!(String::from_utf8(aus).unwrap().contains("\nSAM_9001\n"));
    // Word: Kopf steht im Dokument
    let (doc, _) = docx_teile(&[("VI/A.json".into(), &s)], &o);
    assert!(doc.contains("Band VI · SAM_9001"));
    assert!(doc.contains("Geburten 1850"));
}

#[test]
fn docx_ist_gueltiges_zip() {
    let s = seite(json!({"zeilen": [
        {"n": 1, "text": "_Anna_ & <Muster> \"x\"\tProbe"},
        {"n": 2, "text": "__doppelt__ [-weg-] [^hoch^] [vtiefv] {rot:rot} {blei:blei} [□rahmen] (○kreis) ⟨Lesung⟩ [alt→neu]"}
    ]}));
    let seiten = [("A.json".to_string(), &s)];
    let mut zip = zip::ZipArchive::new(Cursor::new(docx_bytes(&seiten, &opt()))).unwrap();
    let namen: Vec<String> = (0..zip.len())
        .map(|i| zip.by_index(i).unwrap().name().unwrap().into_owned())
        .collect();
    assert_eq!(namen[0], "[Content_Types].xml");
    for n in [
        "[Content_Types].xml",
        "_rels/.rels",
        "word/document.xml",
        "word/_rels/document.xml.rels",
        "word/footnotes.xml",
        "word/styles.xml",
    ] {
        assert!(namen.iter().any(|x| x == n), "{n} fehlt in {namen:?}");
        let xml = teil(&mut zip, n);
        roxmltree::Document::parse(&xml).unwrap_or_else(|e| panic!("{n}: {e}"));
    }
    let doc = teil(&mut zip, "word/document.xml");
    assert!(doc.contains("<w:u w:val=\"single\"/>"), "{doc}");
    assert!(doc.contains("<w:u w:val=\"double\"/>"));
    assert!(doc.contains("<w:strike/>"));
    assert!(doc.contains("<w:vertAlign w:val=\"superscript\"/>"));
    assert!(doc.contains("<w:vertAlign w:val=\"subscript\"/>"));
    assert!(doc.contains("<w:color w:val=\"A54A3E\"/>"));
    assert!(doc.contains("<w:i/>"));
    assert!(doc.contains("<w:tab/>"));
    // Schrift als Name, nicht eingebettet
    assert!(doc.contains("IBM Plex Sans"));
    assert!(!namen.iter().any(|n| n.contains("font")));
    // Maskierung
    assert!(
        doc.contains("&amp;") && doc.contains("&lt;Muster&gt;") && doc.contains("&quot;x&quot;")
    );
    // Inhaltstypen nennen jeden Teil
    let ct = teil(&mut zip, "[Content_Types].xml");
    for p in [
        "/word/document.xml",
        "/word/footnotes.xml",
        "/word/styles.xml",
    ] {
        assert!(ct.contains(p), "{p}");
    }
    let rels = teil(&mut zip, "word/_rels/document.xml.rels");
    assert!(rels.contains("footnotes.xml") && rels.contains("styles.xml"));
    // Fußnotenstil mit Hochstellung
    let st = teil(&mut zip, "word/styles.xml");
    assert!(st.contains("FootnoteReference") && st.contains("superscript"));
}

#[test]
fn docx_steuerzeichen_und_leerraum() {
    let s = seite(json!({"zeilen": [
        {"n": 1, "text": " vorn und hinten \u{1}\u{8}x\u{b}\u{c}y\u{fffe}z"}
    ]}));
    let (doc, _) = docx_teile(&[("A.json".into(), &s)], &opt());
    roxmltree::Document::parse(&doc).unwrap();
    assert!(doc.contains("xml:space=\"preserve\""));
    assert!(doc.contains("> vorn und hinten xyz<"), "{doc}");
}

#[test]
fn docx_seitenumbruch_je_seite_und_fliessend() {
    let a = zeilen(&["Alpha", "eins"]);
    let b = zeilen(&["Beta"]);
    let c = zeilen(&[]);
    let seiten = [
        ("A.json".to_string(), &a),
        ("B.json".to_string(), &b),
        ("C.json".to_string(), &c),
    ];
    let (doc, _) = docx_teile(&seiten, &opt());
    assert_eq!(doc.matches("<w:pageBreakBefore/>").count(), 2);
    roxmltree::Document::parse(&doc).unwrap();
    let o = ExportOptionen {
        zeilengetreu: false,
        ..opt()
    };
    let (doc, _) = docx_teile(&seiten, &o);
    assert!(doc.contains("Alpha eins"), "{doc}");
    assert_eq!(doc.matches("<w:pageBreakBefore/>").count(), 2);
}

#[test]
fn docx_apparat_hat_fussnoten_je_seite_durchnummeriert() {
    let a = zeilen(&["a [-x-]"]);
    let b = zeilen(&["b [-y-]"]);
    let o = ExportOptionen {
        auszeichnung: AuszeichnungAls::Apparat,
        ..opt()
    };
    let (doc, f) = docx_teile(&[("A.json".into(), &a), ("B.json".into(), &b)], &o);
    assert!(
        doc.contains("w:footnoteReference w:id=\"1\"")
            && doc.contains("w:footnoteReference w:id=\"2\"")
    );
    assert!(f.contains("gestrichen: x") && f.contains("gestrichen: y"));
}

#[test]
fn seite_unveraendert() {
    let t = tempfile::tempdir().unwrap();
    let datei = t.path().join("A.json");
    let roh = "{\n  \"zeilen\": [\n    {\"n\": 1, \"text\": \"[?Muster] ⟨?⟩\", \"unsicher\": [{\"stelle\": \"[?Muster]\", \"lesarten\": [\"a\"]}]}\n  ]\n}\n";
    std::fs::write(&datei, roh).unwrap();
    let s = Seite::aus_bytes(&std::fs::read(&datei).unwrap()).unwrap();
    let vorher = std::fs::read(&datei).unwrap();
    let doc_vorher = s.clone();
    let ziel = t.path().join("aus").join("Export.docx");
    export_schreiben(&Docx, &[("A.json".into(), &s)], &opt(), &ziel).unwrap();
    export_schreiben(
        &Text,
        &[("A.json".into(), &s)],
        &opt(),
        &t.path().join("aus/Export.txt"),
    )
    .unwrap();
    assert_eq!(std::fs::read(&datei).unwrap(), vorher);
    assert_eq!(s, doc_vorher);
}

#[test]
fn export_schreiben_ueber_zwischendatei() {
    let t = tempfile::tempdir().unwrap();
    let s = zeilen(&["Anna"]);
    let ziel = t.path().join("Export.txt");
    std::fs::write(&ziel, "alt").unwrap();
    export_schreiben(&Text, &[("A.json".into(), &s)], &opt(), &ziel).unwrap();
    assert_eq!(std::fs::read_to_string(&ziel).unwrap(), "Anna\n");
    let rest: Vec<_> = std::fs::read_dir(t.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(rest, vec!["Export.txt".to_string()]);
    // Namen und Endungen
    assert_eq!((Text.name(), Text.endung()), ("Text", "txt"));
    assert_eq!((Docx.name(), Docx.endung()), ("Word", "docx"));
}

#[test]
fn export_wiederholt_bei_sperre_und_raeumt_auf() {
    let t = tempfile::tempdir().unwrap();
    let s = zeilen(&["Anna"]);
    let ziel = t.path().join("Export.txt");
    let mut n = 0;
    let mut pausen = 0;
    export_schreiben_mit(
        &Text,
        &[("A.json".into(), &s)],
        &opt(),
        &ziel,
        &mut |von, nach| {
            n += 1;
            if n < 3 {
                Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
            } else {
                std::fs::rename(von, nach)
            }
        },
        &mut |_| pausen += 1,
    )
    .unwrap();
    assert_eq!((n, pausen), (3, 2));
    assert!(ziel.exists());

    // dauerhaft gesperrt: Fehler, keine Zwischendatei, Ziel nicht angelegt
    let ziel2 = t.path().join("Zwei.txt");
    let e = export_schreiben_mit(
        &Text,
        &[("A.json".into(), &s)],
        &opt(),
        &ziel2,
        &mut |_, _| Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied)),
        &mut |_| {},
    )
    .unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::PermissionDenied);
    assert!(!ziel2.exists());
    let tmp: Vec<_> = std::fs::read_dir(t.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with('~'))
        .collect();
    assert!(tmp.is_empty(), "{tmp:?}");
}

#[test]
fn export_fehler_im_format_raeumt_auf() {
    let t = tempfile::tempdir().unwrap();
    let s = zeilen(&["Anna"]);
    let mut o = opt();
    o.umfang = vec!["gibt-es-nicht.json".into()];
    let ziel = t.path().join("Export.txt");
    assert!(export_schreiben(&Text, &[("A.json".into(), &s)], &o, &ziel).is_err());
    assert!(!ziel.exists());
    assert_eq!(std::fs::read_dir(t.path()).unwrap().count(), 0);
    let _: &Path = &ziel;
}

#[test]
fn export_fehler_legt_keinen_ordner_an() {
    // Der Zielordner entsteht erst, wenn das Dokument gebaut ist.
    let t = tempfile::tempdir().unwrap();
    let s = zeilen(&["Anna"]);
    let mut o = opt();
    o.umfang = vec!["gibt-es-nicht.json".into()];
    let ordner = t.path().join("neu").join("tiefer");
    for format in [&Text as &dyn Exportformat, &Docx] {
        let ziel = ordner.join(format!("Export.{}", format.endung()));
        assert!(export_schreiben(format, &[("A.json".into(), &s)], &o, &ziel).is_err());
        assert!(!t.path().join("neu").exists());
    }
    // gelingt das Bauen, wird der Ordner angelegt
    let ziel = ordner.join("Export.txt");
    export_schreiben(&Text, &[("A.json".into(), &s)], &opt(), &ziel).unwrap();
    assert_eq!(std::fs::read_to_string(&ziel).unwrap(), "Anna\n");
}

#[test]
fn kurzschrift_lesung_nie_im_export() {
    let s = seite(json!({"zeilen": [
        {"n": 1, "text": "Anna [?Geheim] da [?Nachbar]",
         "unsicher": [{"stelle": "[?Geheim]", "kurzschrift": true, "lesarten": ["Zweit"]},
                      {"stelle": "[?Nachbar]", "lesarten": ["Nachbarin"]}]},
        {"n": 2, "text": "[?x] [?Geheim2]",
         "unsicher": [null, {"stelle": "[?Geheim2]", "kurzschrift": true, "lesarten": ["Zweit2"]}]}]}));
    let o = opt();
    let mut t = Vec::new();
    Text.schreiben(&[("A.json".to_string(), &s)], &o, &mut t)
        .unwrap();
    let t = String::from_utf8(t).unwrap();
    let (d, f) = docx_teile(&[("A.json".to_string(), &s)], &o);
    for (wo, x) in [("Text", t), ("Word", d.clone() + &f)] {
        for verboten in ["Geheim", "Zweit"] {
            assert!(!x.contains(verboten), "{wo}: {verboten} in {x}");
        }
        assert!(x.contains("⟨?⟩"), "{wo}");
        assert!(
            x.contains("Nachbar") && x.contains("Nachbarin"),
            "{wo}: nicht-kurze Lesarten bleiben"
        );
    }
    let o2 = ExportOptionen {
        platzhalter: false,
        ..opt()
    };
    let mut t = Vec::new();
    Text.schreiben(&[("A.json".to_string(), &s)], &o2, &mut t)
        .unwrap();
    let t = String::from_utf8(t).unwrap();
    assert!(!t.contains("Geheim") && t.contains('…'), "{t}");
}

/// Die Quelle steht im Seitenkopf, abschaltbar; Seiten ohne Quelle bleiben wie bisher.
#[test]
fn quelle_im_seitenkopf() {
    let s = seite(json!({
        "seite_kopf": "Taufen", "zeilen": [{"n": 1, "text": "Anna"}],
        "fundort": {"archiv": "Archiv Musterdorf", "signatur": "KB <4>", "link": "https://example.org/?a=1&b=2"}
    }));
    let seiten = [("013.json".to_string(), &s)];
    let quelle = "Quelle: Archiv Musterdorf, KB <4>, https://example.org/?a=1&b=2";
    let text = |o: &ExportOptionen| {
        let mut aus = Vec::new();
        Text.schreiben(&seiten, o, &mut aus).unwrap();
        String::from_utf8(aus).unwrap()
    };
    let mut o = ExportOptionen::default();
    assert_eq!(text(&o), format!("Taufen\n013\n{quelle}\n\nAnna\n"));
    let (doc, _) = docx_teile(&seiten, &o);
    assert!(doc.contains("Quelle: Archiv Musterdorf, KB &lt;4&gt;"));
    o.quelle = false;
    assert_eq!(text(&o), "Taufen\n013\n\nAnna\n");
    o = opt();
    assert_eq!(text(&o), "Anna\n");
}
