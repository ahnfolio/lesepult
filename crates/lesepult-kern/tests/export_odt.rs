//! Task 25i: Export ODT mit Textfeldern. Seiten sind erfunden; Dateien entstehen nur
//! unter `tempfile`.

use lesepult_kern::export::{
    AuszeichnungAls, ExportOptionen, Exportformat, FotoFuerExport, OdtFelder, OdtJe,
    export_schreiben,
};
use lesepult_kern::seite::Seite;
use serde_json::{Value, json};
use std::io::{Cursor, Read};

fn seite(j: &Value) -> Seite {
    Seite::aus_bytes(j.to_string().as_bytes()).unwrap()
}

fn odt(je: OdtJe, foto: Option<(u32, u32, bool)>) -> OdtFelder {
    OdtFelder {
        je,
        foto: Box::new(move |_| {
            foto.map(|(b, h, mit)| FotoFuerExport {
                breite: b,
                hoehe: h,
                jpeg: mit.then(|| vec![0xff, 0xd8, 0xff, 0xd9]),
            })
        }),
    }
}

fn opt() -> ExportOptionen {
    ExportOptionen {
        seitenkoepfe: false,
        ..ExportOptionen::default()
    }
}

fn bytes(f: &OdtFelder, seiten: &[(String, &Seite)], o: &ExportOptionen) -> Vec<u8> {
    let mut aus = Vec::new();
    f.schreiben(seiten, o, &mut aus).unwrap();
    aus
}

fn teil(b: &[u8], name: &str) -> String {
    let mut z = zip::ZipArchive::new(Cursor::new(b.to_vec())).unwrap();
    let mut s = String::new();
    z.by_name(name)
        .unwrap_or_else(|_| panic!("{name} fehlt"))
        .read_to_string(&mut s)
        .unwrap();
    s
}

fn content(f: &OdtFelder, s: &Seite, o: &ExportOptionen) -> String {
    teil(&bytes(f, &[("A.json".into(), s)], o), "content.xml")
}

fn feldseite() -> Seite {
    seite(&json!({
        "felder": [
            {"id": "f-aaaa0001", "kasten": [0.1, 0.1, 0.9, 0.3]},
            {"id": "f-aaaa0002", "kasten": [0.1, 0.5, 0.9, 0.7]}],
        "zeilen": [
            {"n": 1, "id": "z-0001", "feld": "f-aaaa0001", "y": 0.15, "x0": 0.1, "x1": 0.9, "text": "Anna Muster"},
            {"n": 2, "id": "z-0002", "feld": "f-aaaa0001", "y": 0.20, "x0": 0.1, "x1": 0.9, "text": "Georg Probe",
             "grundlinie": [[0.1, 0.20], [0.9, 0.24]]},
            {"n": 3, "id": "z-0003", "feld": "f-aaaa0002", "y": 0.55, "x0": 0.1, "x1": 0.9, "text": "Maria Beispiel"}]
    }))
}

fn frames(c: &str) -> Vec<String> {
    let d = roxmltree::Document::parse(c).unwrap();
    d.descendants()
        .filter(|n| {
            n.tag_name().name() == "frame"
                && n.children().any(|k| k.tag_name().name() == "text-box")
        })
        .map(|n| {
            n.attribute(("urn:oasis:names:tc:opendocument:xmlns:drawing:1.0", "name"))
                .unwrap_or("")
                .to_owned()
        })
        .collect()
}

#[test]
fn mimetype_zuerst_unkomprimiert() {
    let s = feldseite();
    let b = bytes(&odt(OdtJe::Block, None), &[("A.json".into(), &s)], &opt());
    let mut z = zip::ZipArchive::new(Cursor::new(b)).unwrap();
    let e = z.by_index(0).unwrap();
    assert_eq!(e.name_raw(), b"mimetype");
    assert!(e.compression() == zip::CompressionMethod::Stored);
    drop(e);
    assert_eq!(
        teil(
            &bytes(&odt(OdtJe::Block, None), &[("A.json".into(), &s)], &opt()),
            "mimetype"
        ),
        "application/vnd.oasis.opendocument.text"
    );
    for n in ["META-INF/manifest.xml", "content.xml", "styles.xml"] {
        roxmltree::Document::parse(&teil(
            &bytes(&odt(OdtJe::Block, None), &[("A.json".into(), &s)], &opt()),
            n,
        ))
        .unwrap();
    }
}

#[test]
fn ein_rahmen_je_feld() {
    let s = feldseite();
    let c = content(&odt(OdtJe::Block, None), &s, &opt());
    assert_eq!(frames(&c), ["A.json#f-aaaa0001", "A.json#f-aaaa0002"]);
    assert!(c.contains("Anna Muster") && c.contains("Georg Probe") && c.contains("Maria Beispiel"));
    assert!(c.contains("text:anchor-type=\"page\"") && c.contains("text:anchor-page-number=\"1\""));
    assert!(c.contains("svg:x=\"2.100cm\""), "{c}");
}

#[test]
fn ein_rahmen_je_zeile_gedreht() {
    let s = feldseite();
    let c = content(&odt(OdtJe::Zeile, None), &s, &opt());
    assert_eq!(
        frames(&c),
        ["A.json#z-0001", "A.json#z-0002", "A.json#z-0003"]
    );
    // nur die schräge Zeile ist gedreht, und ohne svg:x/svg:y
    assert_eq!(c.matches("draw:transform=\"rotate(").count(), 1, "{c}");
    assert!(c.contains("translate("));
}

#[test]
fn seitenverhaeltnis_vom_foto() {
    let s = feldseite();
    let b = bytes(
        &odt(OdtJe::Block, Some((3000, 4000, false))),
        &[("A.json".into(), &s)],
        &opt(),
    );
    let st = teil(&b, "styles.xml");
    assert!(
        st.contains("fo:page-width=\"21.000cm\"") && st.contains("fo:page-height=\"28.000cm\""),
        "{st}"
    );
    // sehr hoch: Höhe 29,7 cm, Breite verkleinert
    let b = bytes(
        &odt(OdtJe::Block, Some((1000, 2000, false))),
        &[("A.json".into(), &s)],
        &opt(),
    );
    let st = teil(&b, "styles.xml");
    assert!(
        st.contains("fo:page-width=\"14.850cm\"") && st.contains("fo:page-height=\"29.700cm\""),
        "{st}"
    );
    // ohne Maße: A4
    let b = bytes(&odt(OdtJe::Block, None), &[("A.json".into(), &s)], &opt());
    let st = teil(&b, "styles.xml");
    assert!(
        st.contains("fo:page-width=\"21.000cm\"") && st.contains("fo:page-height=\"29.700cm\"")
    );
    assert!(st.contains("fo:margin=\"0cm\""));
}

#[test]
fn text_scale_je_zeile() {
    // Schriftgröße 0,062 (Zeilenabstand 0,1): zehn gleich breite Zeichen sind auf A4 (0,707) etwa 0,41 Fotobreiten breit.
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.2, "x0": 0.1, "x1": 0.59, "text": "abcdefghnn"},
        {"n": 2, "y": 0.3, "x0": 0.1, "x1": 0.9, "text": "abcdefghnn"}]}));
    let c = content(&odt(OdtJe::Block, None), &s, &opt());
    let skalen: Vec<u32> = c
        .match_indices("style:text-scale=\"")
        .map(|(i, _)| {
            let r = &c[i + 18..];
            r[..r.find('%').unwrap()].parse().unwrap()
        })
        .collect();
    // erste Zeile gedehnt (rund 117 %), zweite außerhalb 70-140 %: natürliche Breite, kein Stil
    assert_eq!(skalen.len(), 1, "{c}");
    assert!((110..=125).contains(&skalen[0]), "{skalen:?}");
    assert_eq!(c.matches("<text:span").count(), 1);
}

#[test]
fn kennungen_mitgeschrieben() {
    let s = feldseite();
    let c = content(&odt(OdtJe::Block, None), &s, &opt());
    for id in ["z-0001", "z-0002", "z-0003"] {
        assert!(c.contains(&format!("xml:id=\"{id}\"")), "{id}");
    }
    assert!(c.contains("draw:name=\"A.json#f-aaaa0002\""));
    // ids sind je Seite eindeutig: zweite Seite desselben Inhalts darf nichts doppeln
    let b = bytes(
        &odt(OdtJe::Block, None),
        &[("A.json".into(), &s), ("B.json".into(), &s)],
        &opt(),
    );
    let c = teil(&b, "content.xml");
    let d = roxmltree::Document::parse(&c).unwrap();
    let mut ids: Vec<&str> = d
        .descendants()
        .filter_map(|n| n.attribute(("http://www.w3.org/XML/1998/namespace", "id")))
        .collect();
    let n = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(n, 6);
    assert_eq!(ids.len(), n, "xml:id doppelt");
    let mut namen = frames(&c);
    namen.sort();
    namen.dedup();
    assert_eq!(namen.len(), 4);
    assert!(c.contains("text:anchor-page-number=\"2\""));
}

#[test]
fn unterstrichen_als_stil() {
    let s =
        seite(&json!({"zeilen": [{"n": 1, "y": 0.2, "text": "Anna _Muster_ [-weg-] {rot:rot}"}]}));
    let c = content(&odt(OdtJe::Block, None), &s, &opt());
    assert!(c.contains("style:text-underline-style=\"solid\""), "{c}");
    assert!(c.contains("style:text-line-through-style=\"solid\""));
    assert!(c.contains("fo:color=\"#A54A3E\""));
    assert!(!c.contains("_Muster_") && !c.contains("[-"));
    assert!(c.contains("Times New Roman"));
}

#[test]
fn lesarten_als_fussnote() {
    let s = seite(
        &json!({"zeilen": [{"n": 1, "y": 0.2, "text": "[?Muster] kam",
        "unsicher": [{"stelle": "[?Muster]", "lesarten": ["Mustar", "Mäster"]}]}]}),
    );
    let c = content(&odt(OdtJe::Block, None), &s, &opt());
    assert!(c.contains("Muster[?]"), "{c}");
    assert!(
        !c.contains("text:note"),
        "Fußnoten in Textrahmen laden in LibreOffice nicht"
    );
    assert!(c.contains("A.json#fussnoten"));
    assert!(c.contains("Lesarten: Mustar | Mäster"));
    let o = ExportOptionen {
        unsicher: lesepult_kern::export::UnsicherAls::Unmarkiert,
        ..opt()
    };
    let c = content(&odt(OdtJe::Block, None), &s, &o);
    assert!(!c.contains("fussnoten") && !c.contains("[?]"));
}

#[test]
fn foto_hintergrund_gesperrt() {
    let s = feldseite();
    let o = ExportOptionen {
        foto_hintergrund: true,
        ..opt()
    };
    let b = bytes(
        &odt(OdtJe::Block, Some((3000, 4000, true))),
        &[("A.json".into(), &s)],
        &o,
    );
    let c = teil(&b, "content.xml");
    assert!(
        c.contains("<draw:image xlink:href=\"Pictures/A.jpg\""),
        "{c}"
    );
    assert!(
        c.contains("style:protect=\"position size\"")
            && c.contains("style:run-through=\"background\"")
    );
    assert!(c.contains("style:wrap=\"run-through\""));
    assert!(c.contains("draw:luminance="));
    // Bild liegt unterhalb der Textrahmen (steht zuerst)
    assert!(c.find("Pictures/A.jpg").unwrap() < c.find("Anna Muster").unwrap());
    assert!(teil(&b, "META-INF/manifest.xml").contains("Pictures/A.jpg"));
    let mut z = zip::ZipArchive::new(Cursor::new(b)).unwrap();
    assert!(z.by_name("Pictures/A.jpg").is_ok());
    // ohne Option kein Bild
    let b = bytes(
        &odt(OdtJe::Block, Some((3000, 4000, true))),
        &[("A.json".into(), &s)],
        &opt(),
    );
    assert!(!teil(&b, "content.xml").contains("draw:image"));
}

#[test]
fn ohne_felder_alles_da() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "text": "Erste Zeile"}, {"n": 2, "text": ""}, {"n": 3, "text": "Dritte\tZeile"}]}));
    for je in [OdtJe::Block, OdtJe::Zeile] {
        let c = content(&odt(je, None), &s, &opt());
        assert!(
            c.contains("Erste Zeile") && c.contains("Dritte") && c.contains("<text:tab/>"),
            "{c}"
        );
        assert_eq!(frames(&c).len(), 1);
        assert!(c.contains("svg:x=\"1.050cm\""), "{c}");
    }
}

#[test]
fn kurzschrift_platzhalter_bleibt() {
    let s = seite(
        &json!({"zeilen": [{"n": 1, "y": 0.2, "text": "Anna [?Musterfrau] ⟨?⟩ da",
        "unsicher": [{"stelle": "[?Musterfrau]", "kurzschrift": true, "lesarten": ["Geheim"]}]}]}),
    );
    let c = content(&odt(OdtJe::Block, None), &s, &opt());
    assert!(!c.contains("Musterfrau") && !c.contains("Geheim"), "{c}");
    assert_eq!(c.matches("⟨?⟩").count(), 2);
    let o = ExportOptionen {
        platzhalter: false,
        auszeichnung: AuszeichnungAls::Weglassen,
        ..opt()
    };
    let c = content(&odt(OdtJe::Zeile, None), &s, &o);
    assert!(!c.contains("Musterfrau") && c.contains('…'));
}

#[test]
fn seite_unveraendert() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("A.json");
    let roh =
        serde_json::to_string_pretty(&json!({"zeilen": [{"n": 1, "text": "x", "id": "z-1"}]}))
            .unwrap();
    std::fs::write(&p, &roh).unwrap();
    let vorher = std::fs::read(&p).unwrap();
    let s = Seite::aus_bytes(&vorher).unwrap();
    let ziel = d.path().join("aus.odt");
    export_schreiben(
        &odt(OdtJe::Block, None),
        &[("A.json".into(), &s)],
        &opt(),
        &ziel,
    )
    .unwrap();
    assert_eq!(std::fs::read(&p).unwrap(), vorher);
    assert!(ziel.exists());
    assert_eq!(odt(OdtJe::Block, None).endung(), "odt");
    assert_eq!(odt(OdtJe::Block, None).name(), "ODT mit Textfeldern");
}

const ODF_DRAW: &str = "urn:oasis:names:tc:opendocument:xmlns:drawing:1.0";
const ODF_SVG: &str = "urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0";

/// (name, draw:transform, hat svg:x/svg:y, enthält text:tab) je Textrahmen.
fn rahmen_daten(c: &str) -> Vec<(String, Option<String>, bool, bool)> {
    let d = roxmltree::Document::parse(c).unwrap();
    d.descendants()
        .filter(|n| {
            n.tag_name().name() == "frame"
                && n.children().any(|k| k.tag_name().name() == "text-box")
        })
        .map(|n| {
            (
                n.attribute((ODF_DRAW, "name")).unwrap_or("").to_owned(),
                n.attribute((ODF_DRAW, "transform")).map(str::to_owned),
                n.attribute((ODF_SVG, "x")).is_some() || n.attribute((ODF_SVG, "y")).is_some(),
                n.descendants().any(|k| k.tag_name().name() == "tab"),
            )
        })
        .collect()
}

fn zahlen_translate(t: &str) -> (f64, f64) {
    let i = t.find("translate(").unwrap() + "translate(".len();
    let r = &t[i..t.len() - 1];
    let mut p = r
        .split(' ')
        .map(|v| v.trim_end_matches("cm").parse::<f64>().unwrap());
    (p.next().unwrap(), p.next().unwrap())
}

#[test]
fn schraege_zeile_mit_tabs_ein_rahmen_je_teil() {
    let s = seite(
        &json!({"zeilen": [{"n": 1, "id": "z-1", "y": 0.2, "x0": 0.1, "x1": 0.9,
        "text": "aa\tbb\tcc", "spalten": [null, 0.4, 0.7],
        "grundlinie": [[0.1, 0.20], [0.9, 0.24]]}]}),
    );
    let c = content(&odt(OdtJe::Zeile, None), &s, &opt());
    let r = rahmen_daten(&c);
    assert_eq!(r.len(), 3, "{c}");
    for (_, t, xy, tab) in &r {
        let t = t.as_ref().expect("gedreht");
        assert!(
            t.starts_with("rotate(-0.0"),
            "Uhrzeigersinn -> negativ: {t}"
        );
        assert!(!xy, "gedrehter Rahmen ohne svg:x/svg:y");
        assert!(!tab, "kein text:tab im gedrehten Rahmen");
    }
    assert_eq!(r[0].0, "A.json#z-1");
    let ursprung: Vec<(f64, f64)> = r
        .iter()
        .map(|x| zahlen_translate(x.1.as_ref().unwrap()))
        .collect();
    // Anfänge entlang der Grundlinie: x wächst, y wächst (Linie fällt nach rechts)
    assert!(
        ursprung[0].0 < ursprung[1].0 && ursprung[1].0 < ursprung[2].0,
        "{ursprung:?}"
    );
    assert!(
        ursprung[0].1 < ursprung[1].1 && ursprung[1].1 < ursprung[2].1,
        "{ursprung:?}"
    );
    // Abstand zwischen Teil 1 und 2 passt zu 0,3 Fotobreiten (6,3 cm) bei 4/80 Neigung
    let dx = ursprung[2].0 - ursprung[1].0;
    assert!((dx - 6.3).abs() < 0.3, "{dx}");
    for n in ["aa", "bb", "cc"] {
        assert_eq!(c.matches(n).count(), 1);
    }
}

#[test]
fn fast_gerade_zeile_ungedreht() {
    // 0,1 Grad: unter der Schwelle von 0,2 Grad
    let s = seite(&json!({"zeilen": [{"n": 1, "y": 0.2, "x0": 0.1, "x1": 0.9,
        "text": "aa\tbb", "spalten": [null, 0.5],
        "grundlinie": [[0.1, 0.2], [0.9, 0.200987]]}]}));
    let c = content(&odt(OdtJe::Zeile, None), &s, &opt());
    assert!(!c.contains("draw:transform"), "{c}");
    let r = rahmen_daten(&c);
    assert_eq!(r.len(), 1);
    assert!(r[0].2 && r[0].3, "ungedreht: svg:x und Tab im Rahmen");
}

#[test]
fn schraege_einteilige_zeile_gedreht() {
    let s = seite(&json!({"zeilen": [{"n": 1, "y": 0.2, "x0": 0.1, "x1": 0.9,
        "text": "nur ein Teil", "grundlinie": [[0.1, 0.20], [0.9, 0.24]]}]}));
    let r = rahmen_daten(&content(&odt(OdtJe::Zeile, None), &s, &opt()));
    assert_eq!(r.len(), 1);
    assert!(r[0].1.is_some() && !r[0].2);
}

#[test]
fn kurzschrift_mit_null_eintrag_ausgerichtet() {
    let s = seite(&json!({"zeilen": [{"n": 1, "y": 0.2, "text": "[?a] [?b]",
        "unsicher": [null, {"stelle": "[?b]", "kurzschrift": true, "lesarten": ["Geheim"]}]}]}));
    for je in [OdtJe::Block, OdtJe::Zeile] {
        let c = content(&odt(je, None), &s, &opt());
        assert!(!c.contains("Geheim") && !c.contains("Lesarten"), "{c}");
        assert!(c.contains("a[?]") && c.contains("⟨?⟩"), "{c}");
    }
}

// ---------- Schluss-Review C-I1/C-I2 (R96): nichts läuft über die Seite ----------

const ODF_STYLE: &str = "urn:oasis:names:tc:opendocument:xmlns:style:1.0";
const ODF_FO: &str = "urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0";
const ODF_TEXT: &str = "urn:oasis:names:tc:opendocument:xmlns:text:1.0";

fn cm_wert(v: &str) -> f64 {
    v.trim_end_matches("cm").parse().unwrap()
}

/// Je Textrahmen: (Name, y, Unterkante des Textes in cm), aus Absatzabständen und
/// Zeilenhöhen geschätzt (ohne Zeilenhöhe: 1,25 × Schrift).
fn textunterkanten(c: &str) -> Vec<(String, f64, f64)> {
    let d = roxmltree::Document::parse(c).unwrap();
    let mut stile = std::collections::HashMap::new();
    for st in d.descendants().filter(|n| n.tag_name().name() == "style") {
        let Some(name) = st.attribute((ODF_STYLE, "name")) else {
            continue;
        };
        let pp = st
            .children()
            .find(|k| k.tag_name().name() == "paragraph-properties");
        let tp = st
            .children()
            .find(|k| k.tag_name().name() == "text-properties");
        let oben = pp
            .and_then(|p| p.attribute((ODF_FO, "margin-top")))
            .map_or(0.0, cm_wert);
        let schrift = tp
            .and_then(|p| p.attribute((ODF_FO, "font-size")))
            .map_or(12.0, |v| v.trim_end_matches("pt").parse().unwrap());
        let zeile = pp
            .and_then(|p| p.attribute((ODF_FO, "line-height")))
            .map_or(schrift * 1.25 / 72.0 * 2.54, cm_wert);
        stile.insert(name.to_owned(), (oben, zeile));
    }
    d.descendants()
        .filter(|n| n.tag_name().name() == "frame" && n.attribute((ODF_SVG, "y")).is_some())
        .map(|n| {
            let y = cm_wert(n.attribute((ODF_SVG, "y")).unwrap());
            let hoehe: f64 = n
                .descendants()
                .filter(|p| p.tag_name().name() == "p")
                .map(|p| {
                    let st = p.attribute((ODF_TEXT, "style-name")).unwrap_or("");
                    let (o, z) = stile.get(st).copied().unwrap_or((0.0, 0.5));
                    o + z
                })
                .sum();
            (
                n.attribute((ODF_DRAW, "name")).unwrap_or("").to_owned(),
                y,
                y + hoehe,
            )
        })
        .collect()
}

/// Ein dichtes Feld: 40 Zeilen mit schwankendem Abstand, zwei nebeneinander, eine außer
/// der Reihe, viele Lesarten. Jeder Rahmen bleibt auf der Seite (A4, 29,7 cm), die Lesarten
/// stehen unter dem Text oder im Anhang, nie über ihm.
#[test]
fn dichte_seite_bleibt_auf_dem_blatt() {
    let mut zeilen = Vec::new();
    for i in 0..40 {
        let y = 0.05 + 0.022 * f64::from(i) + if i % 3 == 0 { 0.004 } else { -0.003 };
        zeilen.push(
            json!({"n": i + 1, "id": format!("z-{i:04}"), "y": y, "x0": 0.1, "x1": 0.6,
            "text": format!("{i}. Johann [?Muster] Bauer"), "feld": "f-aaaa0001",
            "unsicher": [{"stelle": "[?Muster]", "lesarten": ["Muster", "Mustre", "Mister"]}]}),
        );
    }
    // nebeneinander und außer der Reihe
    zeilen.push(
        json!({"n": 41, "id": "z-0041", "y": 0.072, "x0": 0.65, "x1": 0.9,
        "text": "daneben", "feld": "f-aaaa0001"}),
    );
    zeilen.push(
        json!({"n": 42, "id": "z-0042", "y": 0.3, "x0": 0.1, "x1": 0.6,
        "text": "außer der Reihe", "feld": "f-aaaa0001"}),
    );
    let s = seite(
        &json!({"felder": [{"id": "f-aaaa0001", "kasten": [0.05, 0.03, 0.95, 0.95]}],
        "zeilen": zeilen}),
    );
    let c = content(&odt(OdtJe::Block, None), &s, &opt());
    for (name, y, unten) in textunterkanten(&c) {
        assert!(unten <= 29.7 + 1e-6, "{name}: {y} → {unten}");
    }
    // Alle Zeilen stehen im Dokument (nichts verschwunden).
    for i in 0..40 {
        assert!(c.contains(&format!("{i}. Johann")), "{i}");
    }
    assert!(c.contains("daneben") && c.contains("außer der Reihe"));
    // Lesarten: im freien Band unter dem Text oder im Anhang.
    let rahmen = textunterkanten(&c);
    let text_unten = rahmen
        .iter()
        .filter(|(n, ..)| !n.ends_with("#fussnoten"))
        .map(|r| r.2)
        .fold(0.0, f64::max);
    match rahmen.iter().find(|(n, ..)| n.ends_with("#fussnoten")) {
        Some((_, y, _)) => assert!(*y >= text_unten, "{y} < {text_unten}"),
        None => assert!(
            c.contains(">Lesarten</text:p>") && c.contains("Mustre"),
            "Anhang fehlt"
        ),
    }
}

/// Wenige Lesarten passen in das freie Band unter dem Text (fortlaufend, klein).
#[test]
fn wenige_lesarten_im_freien_band() {
    let s = seite(&json!({"zeilen": [{"n": 1, "y": 0.2, "x0": 0.1, "x1": 0.9,
        "text": "[?Muster] kam", "unsicher": [{"stelle": "[?Muster]", "lesarten": ["Mustar"]}]}]}));
    let c = content(&odt(OdtJe::Block, None), &s, &opt());
    let r = textunterkanten(&c);
    let (_, y, _) = r
        .iter()
        .find(|(n, ..)| n.ends_with("#fussnoten"))
        .expect("Lesarten auf der Seite");
    let text = r
        .iter()
        .filter(|(n, ..)| !n.ends_with("#fussnoten"))
        .map(|r| r.2)
        .fold(0.0, f64::max);
    assert!(*y >= text, "{y} < {text}");
    assert!(!c.contains(">Lesarten</text:p>"), "kein Anhang nötig");
}

/// Schluss-Review N3 (R92 im ODT „je Block“): Eine Zeile, die bei 0,7 nicht in ihren Platz
/// passt, steht in der kleineren Schrift des Satzes (sie bricht nicht um); die übrigen
/// behalten die Schrift des Feldes, und alles bleibt auf der Seite.
#[test]
fn sehr_lange_zeile_eigene_kleinere_schrift() {
    let lang = "Johann Georg Muster, Bauer und Häcker zu Zellingen, ledig, Sohn des Kaspar Muster";
    let s = seite(
        &json!({"felder": [{"id": "f-aaaa0001", "kasten": [0.1, 0.1, 0.5, 0.4]}],
        "zeilen": [
            {"n": 1, "id": "z-0001", "feld": "f-aaaa0001", "y": 0.15, "x0": 0.1, "x1": 0.5, "text": "kurz"},
            {"n": 2, "id": "z-0002", "feld": "f-aaaa0001", "y": 0.20, "x0": 0.1, "x1": 0.5, "text": lang},
            {"n": 3, "id": "z-0003", "feld": "f-aaaa0001", "y": 0.25, "x0": 0.1, "x1": 0.5, "text": "auch kurz"}]}),
    );
    let c = content(&odt(OdtJe::Block, None), &s, &opt());
    let d = roxmltree::Document::parse(&c).unwrap();
    let schrift_von = |id: &str| -> f64 {
        let p = d
            .descendants()
            .find(|n| n.attribute(("http://www.w3.org/XML/1998/namespace", "id")) == Some(id))
            .unwrap_or_else(|| panic!("{id}"));
        let st = p.attribute((ODF_TEXT, "style-name")).unwrap();
        let stil = d
            .descendants()
            .find(|n| {
                n.tag_name().name() == "style" && n.attribute((ODF_STYLE, "name")) == Some(st)
            })
            .unwrap();
        stil.children()
            .find(|k| k.tag_name().name() == "text-properties")
            .and_then(|t| t.attribute((ODF_FO, "font-size")))
            .unwrap()
            .trim_end_matches("pt")
            .parse()
            .unwrap()
    };
    let (kurz, lang_pt) = (schrift_von("z-0001"), schrift_von("z-0002"));
    assert!(lang_pt < kurz, "lange Zeile {lang_pt} pt, Feld {kurz} pt");
    assert_eq!(schrift_von("z-0003"), kurz);
    assert!(c.contains("Kaspar Muster"));
    for (name, y, unten) in textunterkanten(&c) {
        assert!(unten <= 29.7 + 1e-6, "{name}: {y} → {unten}");
    }
}

/// R104 im ODT: Drei Spalten, die erste viel zu schmal. Nur ihr Text steht in kleinerer
/// Schrift, die anderen in der des Feldes; die Tabstopps bleiben, und die Reihe passt in
/// ihren Rahmen auf der Seite (nichts abgeschnitten).
#[test]
fn schmale_spalte_eigene_schrift_im_odt() {
    let s = seite(
        &json!({"felder": [{"id": "f-aaaa0001", "kasten": [0.1, 0.1, 0.6, 0.4]}],
        "zeilen": [
            {"n": 1, "id": "z-0001", "feld": "f-aaaa0001", "y": 0.15, "x0": 0.1, "x1": 0.6,
             "spalten": [0.1, 0.16, 0.5], "text": "abcdeabcde\tAnna\tzwoelf Haeuser am Main"},
            {"n": 2, "id": "z-0002", "feld": "f-aaaa0001", "y": 0.18, "x0": 0.1, "x1": 0.6, "text": "kurz"},
            {"n": 3, "id": "z-0003", "feld": "f-aaaa0001", "y": 0.21, "x0": 0.1, "x1": 0.6, "text": "kurz"}]}),
    );
    for je in [OdtJe::Block, OdtJe::Zeile] {
        let c = content(&odt(je, None), &s, &opt());
        let d = roxmltree::Document::parse(&c).unwrap();
        let eigenschaft = |name: &str, was: &str| -> Option<String> {
            d.descendants()
                .find(|n| {
                    n.tag_name().name() == "style" && n.attribute((ODF_STYLE, "name")) == Some(name)
                })?
                .children()
                .find(|k| k.tag_name().name() == "text-properties")?
                .attribute((ODF_FO, was))
                .map(str::to_owned)
        };
        let p = d
            .descendants()
            .find(|n| n.attribute(("http://www.w3.org/XML/1998/namespace", "id")) == Some("z-0001"))
            .unwrap();
        let feld =
            eigenschaft(p.attribute((ODF_TEXT, "style-name")).unwrap(), "font-size").unwrap();
        let groesse_von = |text: &str| -> f64 {
            let n = p
                .descendants()
                .find(|n| n.is_text() && n.text().is_some_and(|t| t.contains(text)))
                .unwrap()
                .parent()
                .unwrap();
            let eigen = n
                .attribute((ODF_TEXT, "style-name"))
                .and_then(|s| eigenschaft(s, "font-size"))
                .unwrap_or_else(|| feld.clone());
            eigen.trim_end_matches("pt").parse().unwrap()
        };
        let voll = groesse_von("Anna");
        let klein = groesse_von("abcde");
        assert!(klein < voll && klein >= 0.6 * voll - 0.5, "{klein} {voll}");
        // die letzte Spalte ist auch zu schmal, aber nie kleiner als 0,6
        assert!(groesse_von("Main") >= 0.6 * voll - 0.5);
        // Der Rahmen reicht bis hinter den letzten Text (das Feld endet bei 0,6 × 21 cm).
        let rahmen = p
            .ancestors()
            .find(|n| n.tag_name().name() == "frame")
            .unwrap();
        let svg = "urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0";
        let cm = |k: &str| -> f64 {
            rahmen
                .attribute((svg, k))
                .unwrap()
                .trim_end_matches("cm")
                .parse()
                .unwrap()
        };
        let satz = lesepult_kern::satz::setzen(
            &s,
            21.0 / 29.7,
            &lesepult_kern::satz::Schaetzbreite {
                verhaeltnis: 21.0 / 29.7,
            },
        );
        let ende = satz.zeilen[0].teile[2].x1 * 21.0;
        assert!(ende > 0.6 * 21.0, "die Probe ragt über das Feld: {ende}");
        assert!(cm("x") + cm("width") >= ende - 1e-3, "{je:?}");
        assert!(cm("x") + cm("width") <= 21.0 + 1e-3, "{je:?}");
    }
}

/// Tabstopps (cm) des Absatzes mit dem Text `text` und sein linker Rand.
fn stopps_von(c: &str, text: &str) -> (f64, Vec<f64>) {
    let d = roxmltree::Document::parse(c).unwrap();
    let p = d
        .descendants()
        .filter(|n| n.tag_name().name() == "p" && n.tag_name().namespace() == Some(ODF_TEXT))
        .filter(|n| !n.descendants().any(|k| k.tag_name().name() == "frame"))
        .find(|n| {
            let t: String = n.descendants().filter_map(|k| k.text()).collect();
            t.contains(text)
        })
        .unwrap_or_else(|| panic!("{text} fehlt"));
    let name = p.attribute((ODF_TEXT, "style-name")).unwrap();
    let pp = d
        .descendants()
        .filter(|n| n.attribute((ODF_STYLE, "name")) == Some(name))
        .flat_map(|n| n.children())
        .find(|k| k.tag_name().name() == "paragraph-properties")
        .unwrap();
    let tabs = pp
        .descendants()
        .filter(|n| n.tag_name().name() == "tab-stop")
        .map(|n| cm_wert(n.attribute((ODF_STYLE, "position")).unwrap()))
        .collect();
    let links = pp.attribute((ODF_FO, "margin-left")).map_or(0.0, cm_wert);
    (links, tabs)
}

/// Task 25p (R106): Das ODT folgt dem Satz – Winkel aus den Nachbarzeilen, Drehpunkt, enge
/// Zeilen kleiner, Text am Anfang der Schrift – je Block und je Zeile; eine Seite je Foto,
/// nichts abgeschnitten, kein Tabulator verloren.
#[test]
fn odt_folgt_dem_satz() {
    use lesepult_kern::satz::{Schaetzbreite, setzen};
    let verh = 21.0 / 29.7;
    let zeile = |n: i32, y: f64, grad: f64, text: &str| {
        let d = 0.35 * verh * grad.to_radians().tan();
        json!({"n": n, "id": format!("z-{n}"), "y": y, "x0": 0.12, "x1": 0.82, "text": text,
            "grundlinie": [[0.12, y - d], [0.82, y + d]]})
    };
    let s = seite(&json!({
        "felder": [{"id": "f-aaaa0001", "kasten": [0.11, 0.05, 0.9, 0.95]}],
        "zeilen": [
            zeile(1, 0.10, 1.0, "\t\t\tErste Zeile"),
            zeile(2, 0.15, 1.0, "Zweite\t\tZeile"),
            zeile(3, 0.20, 7.0, "Dritte Zeile"),
            zeile(4, 0.25, 1.0, "\tVierte Zeile"),
            zeile(5, 0.27, 1.0, "Enge Zeile"),
            zeile(6, 0.32, 1.0, "Letzte Zeile")]}));
    let satz = setzen(&s, verh, &Schaetzbreite { verhaeltnis: verh });
    let texte = [
        "Erste Zeile",
        "Zweite",
        "Dritte Zeile",
        "Vierte Zeile",
        "Enge Zeile",
        "Letzte Zeile",
    ];

    // je Zeile: gedreht nach dem Satz, der Anfang des Textes steht am selben Punkt
    let c = content(&odt(OdtJe::Zeile, None), &s, &opt());
    let r = rahmen_daten(&c);
    for (i, zs) in satz.zeilen.iter().enumerate() {
        let k = zs.teile.iter().position(|t| t.bis > t.von).unwrap();
        let name = match k {
            0 => format!("A.json#z-{}", i + 1),
            k => format!("A.json#z-{}-{k}", i + 1),
        };
        let t = r.iter().find(|r| r.0 == name).unwrap().1.clone().unwrap();
        assert!(
            t.starts_with(&format!("rotate({:.6})", -zs.winkel)),
            "Zeile {i}: {t}"
        );
        assert!((zs.winkel.to_degrees() - 1.0).abs() < 1e-3, "Zeile {i}");
        let (sin, cos) = zs.winkel.sin_cos();
        let u = (zs.teile[k].x0 - zs.drehpunkt) * 21.0;
        // LibreOffice beachtet im gedrehten Rahmen kein margin-top: Seine Oberkante liegt
        // darum um die Oberlänge (Times mit Durchschuss 0,933 em der Schrift des Teils) über der Grundlinie,
        // die 0,316 em der Feldschrift unter der Mitte der Zeile liegt.
        let pt = ((zs.teile[k].groesse * 29.7 / 2.54 * 144.0).round() / 2.0).max(6.0);
        let halb = 0.933 * pt / 72.0 * 2.54 - 0.316 * zs.groesse * 29.7;
        let (x, y) = zahlen_translate(&t);
        assert!(
            (x - (zs.drehpunkt * 21.0 + u * cos + halb * sin)).abs() < 0.002,
            "Zeile {i}: {t}"
        );
        assert!(
            (y - (zs.y * 29.7 + u * sin - halb * cos)).abs() < 0.002,
            "Zeile {i}: {t}"
        );
    }
    for t in texte {
        assert_eq!(c.matches(t).count(), 1, "{t}");
    }

    // je Block: ein Rahmen, jeder Tabulator hat seinen Stopp, der Text beginnt bei x0
    let c = content(&odt(OdtJe::Block, None), &s, &opt());
    assert_eq!(frames(&c).len(), 1);
    assert_eq!(c.matches("<text:tab/>").count(), 3 + 2 + 1);
    for (text, tabs) in [("Erste Zeile", 3), ("Vierte Zeile", 1)] {
        let (links, st) = stopps_von(&c, text);
        assert_eq!(st.len(), tabs, "{text}: {st:?}");
        assert!(st.windows(2).all(|w| w[0] < w[1]) && st[0] > 0.0, "{st:?}");
        let x = 0.11 * 21.0 + links + st[tabs - 1];
        assert!((x - 0.12 * 21.0).abs() < 0.03, "{text} beginnt bei {x}");
    }
    for (name, _, unten) in textunterkanten(&c) {
        assert!(unten <= 29.7, "{name}: {unten}");
    }
    for t in texte {
        assert_eq!(c.matches(t).count(), 1, "{t}");
    }
    // die engen Zeilen kleiner als die anderen
    assert!(satz.zeilen[4].teile[0].groesse < 0.9 * satz.zeilen[4].groesse);

    // eine Seite je Foto
    for je in [OdtJe::Block, OdtJe::Zeile] {
        let b = bytes(
            &odt(je, None),
            &[("A.json".into(), &s), ("B.json".into(), &s)],
            &opt(),
        );
        let c = teil(&b, "content.xml");
        assert_eq!(c.matches("<text:p text:style-name=\"S0").count(), 2);
        assert!(!c.contains("text:anchor-page-number=\"3\""));
    }
}

/// Je Rahmen: Name und Grundlinie der ersten Zeile unter dem Punkt, an dem sie beginnt
/// (cm quer zur Zeile, vom oberen Rand des Rahmens), aus `margin-top` und Schrift; im
/// gedrehten Rahmen ohne `margin-top` und mit Durchschuss, wie LibreOffice ihn setzt.
fn grundlinien(c: &str) -> std::collections::HashMap<String, (f64, f64)> {
    let d = roxmltree::Document::parse(c).unwrap();
    let stil = |name: &str| {
        d.descendants()
            .find(|n| n.attribute((ODF_STYLE, "name")) == Some(name))
            .unwrap()
    };
    let schrift = |name: &str| -> Option<f64> {
        stil(name)
            .children()
            .find_map(|k| k.attribute((ODF_FO, "font-size")))
            .map(|v| v.trim_end_matches("pt").parse().unwrap())
    };
    d.descendants()
        .filter(|n| n.tag_name().name() == "frame")
        .map(|n| {
            let p = n
                .descendants()
                .find(|k| k.tag_name().name() == "p")
                .unwrap();
            let ps = p.attribute((ODF_TEXT, "style-name")).unwrap();
            let gross = p
                .children()
                .filter_map(|k| schrift(k.attribute((ODF_TEXT, "style-name"))?))
                .fold(0.0, f64::max);
            let pt = if gross > 0.0 {
                gross
            } else {
                schrift(ps).unwrap()
            };
            let rand = stil(ps)
                .children()
                .find_map(|k| k.attribute((ODF_FO, "margin-top")))
                .map_or(0.0, cm_wert);
            let em = pt / 72.0 * 2.54;
            let name = n.attribute((ODF_DRAW, "name")).unwrap().to_owned();
            match n.attribute((ODF_SVG, "y")) {
                Some(y) => (name, (cm_wert(y) + rand + 0.891 * em, 0.0)),
                None => {
                    let (_, y) = zahlen_translate(n.attribute((ODF_DRAW, "transform")).unwrap());
                    (name, (y + 0.933 * em, rand))
                }
            }
        })
        .collect()
}

/// Review I1: Gerade und (kaum) schräge Zeilen stehen je Zeile auf derselben Grundlinie, auch
/// mit kleinerer Schrift; der gedrehte Rahmen verlässt sich nicht auf `margin-top`.
#[test]
fn gedrehte_zeilen_so_hoch_wie_gerade() {
    let zeile = |n: i32, y: f64, x0: f64, dy: f64, text: &str| {
        json!({"n": n, "id": format!("z-{n}"), "y": y, "x0": x0, "x1": x0 + 0.3, "text": text,
            "feld": if x0 < 0.5 { "f-aaaa0001" } else { "f-aaaa0002" },
            "grundlinie": [[x0, y - dy], [x0 + 0.3, y + dy]]})
    };
    let lang = "Anna Muster und Georg Probe und Maria Beispiel";
    // rechts 0,25° geneigt: gedrehter Rahmen, Höhe fast wie ungedreht
    let dy = 0.15 * (21.0 / 29.7) * 0.25f64.to_radians().tan();
    let s = seite(&json!({
        "felder": [{"id": "f-aaaa0001", "kasten": [0.05, 0.05, 0.48, 0.95]},
                   {"id": "f-aaaa0002", "kasten": [0.52, 0.05, 0.95, 0.95]}],
        "zeilen": [
            zeile(1, 0.2, 0.1, 0.0, "Anna"), zeile(2, 0.25, 0.1, 0.0, lang),
            zeile(3, 0.2, 0.6, dy, "Anna"), zeile(4, 0.25, 0.6, dy, lang)]}));
    let c = content(&odt(OdtJe::Zeile, None), &s, &opt());
    let g = grundlinien(&c);
    let von = |n: i32| g[&format!("A.json#z-{n}")];
    assert_eq!(
        c.matches("draw:transform").count(),
        2,
        "zwei gedrehte Rahmen"
    );
    for (gerade, schraeg) in [(1, 3), (2, 4)] {
        assert_eq!(von(schraeg).1, 0.0, "kein margin-top im gedrehten Rahmen");
        let versatz = 0.15 * 21.0 * 0.25f64.to_radians().sin();
        let d = von(schraeg).0 + versatz - von(gerade).0;
        assert!(d.abs() < 0.01, "Zeile {schraeg}: {d} cm");
    }
    // kleinere und volle Schrift: gleicher Abstand der Grundlinie zur Mitte der Zeile
    let d = (von(2).0 - 0.25 * 29.7) - (von(1).0 - 0.2 * 29.7);
    assert!(d.abs() < 0.01, "{d} cm");
}

/// Die Quelle steht klein am unteren Rand der Seite.
#[test]
fn quelle_unten_auf_der_seite() {
    let mut s = feldseite();
    let f = odt(OdtJe::Block, None);
    let o = ExportOptionen::default();
    assert_eq!(content(&f, &s, &o), {
        let ohne = ExportOptionen {
            quelle: false,
            ..ExportOptionen::default()
        };
        content(&f, &s, &ohne)
    });
    s.doc_mut().insert(
        "fundort".into(),
        json!({"archiv": "Archiv A & B", "link": "https://example.org/13"}),
    );
    let c = content(&f, &s, &o);
    assert!(frames(&c).contains(&"A.json#quelle".to_owned()), "{c}");
    assert!(c.contains("Quelle: Archiv A &amp; B, https://example.org/13"));
}
