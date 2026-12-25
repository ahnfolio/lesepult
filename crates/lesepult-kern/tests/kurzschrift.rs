//! Ruling R94: ein Helfer im Kern entscheidet, welche Stelle `[?…]` Kurzschrift ist,
//! gezählt wie `zerlegen`, im Zweifel Kurzschrift. Jeder Verbraucher im Kern fragt ihn.
//! Seiten sind erfunden.

use lesepult_kern::export::{
    Docx, ExportOptionen, Exportformat, FotoFuerExport, OdtFelder, OdtJe, Text,
};
use lesepult_kern::kurzschrift::{
    anderer_text_verdeckt, klammern, kurz_eintraege, kurz_stellen, text_verdeckt,
};
use lesepult_kern::nachschlagen::wortbilder_als_nachschlag;
use lesepult_kern::sammeln::suche_ohne_kurzschrift;
use lesepult_kern::satz::kurzschrift_bereiche;
use lesepult_kern::seite::Seite;
use serde_json::{Map, Value, json};
use std::io::{Cursor, Read};

fn zeile(j: Value) -> Map<String, Value> {
    j.as_object().unwrap().clone()
}

fn seite(zeilen: Value) -> Seite {
    Seite::aus_bytes(json!({ "zeilen": zeilen }).to_string().as_bytes()).unwrap()
}

/// Null-Eintrag vor dem Kurzschrift-Eintrag.
fn mit_null() -> Value {
    json!({"n": 1, "text": "Johann [?Bauer] [?Musterfrau]",
           "unsicher": [null, {"stelle": "[?Musterfrau]", "kurzschrift": true,
                               "lesarten": ["Musterfrau", "Mosterfrau"]}]})
}

/// Offenes `⟨` vor der Kurzschrift-Stelle (TEIL verschluckt sie).
fn offen() -> Value {
    json!({"n": 2, "text": "7. ⟨ Pate [?Geheim] ⟨?⟩",
           "unsicher": [{"stelle": "[?Geheim]", "kurzschrift": true, "lesarten": ["Zweit"]}]})
}

/// Gelesenes `⟨…⟩` mit einer gewöhnlichen Stelle darin, danach Kurzschrift.
fn in_lesung() -> Value {
    json!({"n": 3, "text": "⟨Taufpate [?Joh.]⟩ und [?Geheim]",
           "unsicher": [{"stelle": "[?Joh.]", "lesarten": ["Joh."]},
                        {"stelle": "[?Geheim]", "kurzschrift": true, "lesarten": ["Zweit"]}]})
}

/// Fehlender Eintrag: nur die zweite Stelle hat einen (Kurzschrift).
fn fehlend() -> Value {
    json!({"n": 4, "text": "Anna [?Mustr] [?Gbls]",
           "unsicher": [{"stelle": "[?Gbls]", "kurzschrift": true, "lesarten": ["Gbls"]}]})
}

fn kurz(z: &Value) -> Vec<bool> {
    klammern(&zeile(z.clone())).iter().map(|k| k.kurz).collect()
}

#[test]
fn null_vor_kurzschrift_bleibt_ausgerichtet() {
    assert_eq!(kurz(&mit_null()), [false, true]);
    assert_eq!(text_verdeckt(&zeile(mit_null())), "Johann [?Bauer] ⟨?⟩");
    assert_eq!(kurz_eintraege(&zeile(mit_null())), [false, true]);
}

#[test]
fn offene_spitzklammer_verschluckt_keine_kurzschrift() {
    assert_eq!(kurz(&offen()), [true]);
    assert_eq!(text_verdeckt(&zeile(offen())), "7. ⟨ Pate ⟨?⟩ ⟨?⟩");
    assert_eq!(kurz(&in_lesung()), [false, true]);
    assert_eq!(
        text_verdeckt(&zeile(in_lesung())),
        "⟨Taufpate [?Joh.]⟩ und ⟨?⟩"
    );
    // kurz_stellen zählt die Klammer jetzt wie `zerlegen`.
    let ks = kurz_stellen(&zeile(in_lesung()));
    assert!(
        ks.iter().any(|s| s.k == Some(1) && s.stelle == "[?Geheim]"),
        "{ks:?}"
    );
}

#[test]
fn fehlender_eintrag_im_zweifel_kurzschrift() {
    // Die zweite Stelle hat den Kurzschrift-Eintrag über den Text, die erste über den
    // Platz (Python): beide verdeckt.
    assert_eq!(kurz(&fehlend()), [true, true]);
    let t = text_verdeckt(&zeile(fehlend()));
    assert!(!t.contains("Gbls") && !t.contains("Mustr"), "{t}");
    // Ein Kurzschrift-Eintrag ohne passende Stelle: jede Stelle ohne Eintrag gilt als
    // Kurzschrift.
    let waise = json!({"text": "a [?x] b [?y]",
        "unsicher": [{"stelle": "[?x]"}, {"stelle": "[?y]"}, {"stelle": "[?alt]", "kurzschrift": true}]});
    assert_eq!(
        kurz(&waise),
        [false, false],
        "jede Stelle hat ihren Eintrag"
    );
    let waise = json!({"text": "a [?x] b [?y]",
        "unsicher": [{"stelle": "[?x]"}, {"stelle": "[?z]"}, {"stelle": "[?alt]", "kurzschrift": true}]});
    assert_eq!(kurz(&waise), [false, true]);
}

#[test]
fn anderer_text_mit_derselben_liste() {
    let z = zeile(mit_null());
    assert_eq!(
        anderer_text_verdeckt("x [?Bauer] y [?Musterfrau] z", &z),
        "x [?Bauer] y ⟨?⟩ z"
    );
}

#[test]
fn ansicht_ausgerichtet_auf_klammern() {
    let s = seite(json!([mit_null(), offen(), in_lesung(), fehlend()]));
    let a = s.ansicht(0).unwrap();
    assert_eq!(a.unsicher.len(), 2);
    assert!(!a.unsicher[0].kurzschrift && a.unsicher[1].kurzschrift);
    assert!(s.ansicht(1).unwrap().unsicher[0].kurzschrift);
    let c = s.ansicht(2).unwrap();
    assert!(!c.unsicher[0].kurzschrift && c.unsicher[1].kurzschrift);
    let d = s.ansicht(3).unwrap();
    assert!(d.unsicher.iter().all(|u| u.kurzschrift));
}

#[test]
fn spiegelseite_bereiche_mit_null_und_offen() {
    // Bereiche im Modell: die zweite Stelle von `mit_null` ist Kurzschrift.
    let b = kurzschrift_bereiche(&zeile(mit_null()));
    assert_eq!(b.len(), 1);
    let b = kurzschrift_bereiche(&zeile(in_lesung()));
    assert_eq!(b.len(), 1, "{b:?}");
    // Fehlender Eintrag: beide Stellen verdeckt (vorher nur die erste über den Platz).
    let b = kurzschrift_bereiche(&zeile(fehlend()));
    assert_eq!(b.len(), 2, "{b:?}");
}

fn alle_formate(s: &Seite) -> Vec<(&'static str, String)> {
    let o = ExportOptionen {
        seitenkoepfe: false,
        ..ExportOptionen::default()
    };
    let seiten = [("A.json".to_string(), s)];
    let mut t = Vec::new();
    Text.schreiben(&seiten, &o, &mut t).unwrap();
    let mut d = Vec::new();
    Docx.schreiben(&seiten, &o, &mut d).unwrap();
    let odt = OdtFelder {
        je: OdtJe::Block,
        foto: Box::new(|_| {
            Some(FotoFuerExport {
                breite: 1000,
                hoehe: 1400,
                jpeg: None,
            })
        }),
    };
    let mut od = Vec::new();
    odt.schreiben(&seiten, &o, &mut od).unwrap();
    let zip_text = |b: &[u8]| {
        let mut z = zip::ZipArchive::new(Cursor::new(b.to_vec())).unwrap();
        let mut alles = String::new();
        for i in 0..z.len() {
            let mut f = z.by_index(i).unwrap();
            let mut s = String::new();
            let _ = f.read_to_string(&mut s);
            alles.push_str(&s);
        }
        alles
    };
    vec![
        ("Text", String::from_utf8(t).unwrap()),
        ("Word", zip_text(&d)),
        ("ODT", zip_text(&od)),
    ]
}

#[test]
fn export_zeigt_nie_kurzschrift() {
    let s = seite(json!([mit_null(), offen(), in_lesung(), fehlend()]));
    for (wo, x) in alle_formate(&s) {
        for verboten in [
            "Musterfrau",
            "Mosterfrau",
            "Geheim",
            "Zweit",
            "Gbls",
            "Mustr",
        ] {
            assert!(!x.contains(verboten), "{wo}: {verboten}");
        }
        assert!(x.contains("Bauer") && x.contains("Joh."), "{wo}");
    }
}

#[test]
fn suche_findet_keine_kurzschrift() {
    let s = seite(json!([mit_null(), offen(), in_lesung(), fehlend()]));
    let bestand = vec![("A.json".to_string(), s)];
    for q in ["Musterfrau", "Geheim", "Gbls", "Mustr"] {
        assert!(suche_ohne_kurzschrift(&bestand, q, 100).is_empty(), "{q}");
    }
    let t = suche_ohne_kurzschrift(&bestand, "Bauer", 100);
    assert_eq!(t.len(), 1);
    assert!(!t[0].text.contains("Musterfrau"));
    let t = suche_ohne_kurzschrift(&bestand, "Anna", 100);
    for (_, stelle, lesarten) in &t[0].unsicher {
        assert!(!stelle.contains("Gbls") && lesarten.is_empty(), "{stelle}");
    }
}

#[test]
fn nachschlagen_nimmt_keine_lesung_mit_kurzschrift_darin() {
    let s = seite(json!([{"n": 1, "text": "⟨Pate [?Geheim]⟩",
        "unsicher": [{"stelle": "[?Geheim]", "kurzschrift": true}],
        "kurzschrift_rahmen": [{"nr": 0, "stelle": "⟨Pate [?Geheim]⟩", "quelle": "pruefer",
                                "kasten": [0.1, 0.1, 0.2, 0.2]}]}]));
    let n = wortbilder_als_nachschlag(&[("A.json".to_string(), s)]);
    assert!(n.iter().all(|e| !e.stichwort.contains("Geheim")), "{n:?}");
}
