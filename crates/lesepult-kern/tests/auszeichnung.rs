//! Auszeichnung zerlegen (`setzen()` in `pruefen.html`) und die schlichten
//! Textfassungen (`sammel.schlicht`, `kurzschrift.schlicht`). Sollwerte der
//! Textfassungen und der Lage stammen aus echten Python-Läufen
//! (`werkzeuge/sammel.py`, `werkzeuge/kurzschrift.py`); Texte sind erfunden.

use lesepult_kern::auszeichnung::{
    Format, Format::*, Teil, lage_in_zeile, ohne_auszeichnung, schlicht, zerlegen,
};
use lesepult_kern::kurzschrift::kurz_stellen;
use serde_json::{Map, Value, json};

fn t(text: &str, formate: Vec<Format>) -> Teil {
    Teil::Text {
        text: text.into(),
        formate,
    }
}

fn obj(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

/// Alle Textteile hintereinander (Tab als `\t`), ohne Formate.
fn nur_text(teile: &[Teil]) -> String {
    teile
        .iter()
        .map(|p| match p {
            Teil::Text { text, .. } => text.as_str(),
            Teil::Tab => "\t",
        })
        .collect()
}

#[test]
fn zerlege_klartext() {
    assert_eq!(zerlegen("Anna Muster"), vec![t("Anna Muster", vec![])]);
    assert_eq!(zerlegen(""), Vec::<Teil>::new());
}

#[test]
fn zerlege_unsicher_mit_k() {
    assert_eq!(
        zerlegen("[?Kasp.] und [?] und [?Anna]"),
        vec![
            t("Kasp.", vec![Unsicher { k: 0, leer: false }]),
            t(" und ", vec![]),
            t("?", vec![Unsicher { k: 1, leer: true }]),
            t(" und ", vec![]),
            t("Anna", vec![Unsicher { k: 2, leer: false }]),
        ]
    );
}

#[test]
fn zerlege_unsicher_zaehlt_ab_null() {
    // `zerlegen` kennt kein k0: die erste Stelle ist 0
    let teile = zerlegen("[?a]");
    assert_eq!(teile, vec![t("a", vec![Unsicher { k: 0, leer: false }])]);
}

#[test]
fn zerlege_kurz_aufgeloest() {
    assert_eq!(
        zerlegen("das ⟨Kind⟩ der"),
        vec![
            t("das ", vec![]),
            t("Kind", vec![AusKurzschrift]),
            t(" der", vec![]),
        ]
    );
}

#[test]
fn zerlege_kurz_offen() {
    assert_eq!(
        zerlegen("a ⟨?⟩ b"),
        vec![
            t("a ", vec![]),
            t("∿", vec![AusKurzschrift, KurzOffen]),
            t(" b", vec![]),
        ]
    );
}

#[test]
fn zerlege_unsicher_mit_kurzschrift_darin() {
    assert_eq!(
        zerlegen("[?⟨Ehefrau⟩]"),
        vec![t(
            "Ehefrau",
            vec![Unsicher { k: 0, leer: false }, AusKurzschrift]
        )]
    );
}

#[test]
fn zerlege_unterstrichen_einfach_und_doppelt() {
    assert_eq!(
        zerlegen("Nr _49_ im __1878.__"),
        vec![
            t("Nr ", vec![]),
            t("49", vec![Unterstrichen]),
            t(" im ", vec![]),
            t("1878.", vec![Doppelt]),
        ]
    );
}

#[test]
fn zerlege_kreis_und_kreismarke() {
    assert_eq!(
        zerlegen("(○325) (○)"),
        vec![
            t("325", vec![Kreis]),
            t(" ", vec![]),
            t("", vec![Kreis, Kreismarke]),
        ]
    );
}

#[test]
fn zerlege_gestrichen() {
    assert_eq!(
        zerlegen("a [-Kasp.-] b"),
        vec![
            t("a ", vec![]),
            t("Kasp.", vec![Gestrichen]),
            t(" b", vec![]),
        ]
    );
}

#[test]
fn zerlege_ueberschrieben() {
    assert_eq!(
        zerlegen("Nr [4→5]"),
        vec![
            t("Nr ", vec![]),
            t("5", vec![Ueberschrieben { vorher: "4".into() }]),
        ]
    );
}

#[test]
fn zerlege_getilgt_darueber() {
    assert_eq!(
        zerlegen("[-Kasp.-][^J.^]"),
        vec![t("Kasp.", vec![Gestrichen]), t("J.", vec![Darueber])]
    );
}

#[test]
fn zerlege_darunter() {
    assert_eq!(
        zerlegen("x [vZusatzv] y"),
        vec![
            t("x ", vec![]),
            t("Zusatz", vec![Darunter]),
            t(" y", vec![]),
        ]
    );
}

#[test]
fn zerlege_verschachtelt_rahmen_unsicher() {
    // `[□[?Meine Großmutter]` : Rahmen ohne Schluss, darin die unsichere Stelle
    // (`[□(.*?)\]` frisst das `]` der unsicheren Stelle nicht, es ist schon ersetzt)
    assert_eq!(
        zerlegen("[□[?Meine Großmutter]]"),
        vec![t(
            "Meine Großmutter",
            vec![Umrahmt, Unsicher { k: 0, leer: false }]
        )]
    );
}

#[test]
fn zerlege_rahmen_ohne_schluss_bleibt_klartext() {
    // `[□[?Meine Großmutter]` : nach dem Ersetzen der unsicheren Stelle fehlt das
    // schließende `]`, der Rahmen bleibt wörtlich stehen (wie in `setzen()`)
    assert_eq!(
        zerlegen("[□[?Meine Großmutter]"),
        vec![
            t("[□", vec![]),
            t("Meine Großmutter", vec![Unsicher { k: 0, leer: false }]),
        ]
    );
}

#[test]
fn zerlege_rahmen_mit_kurzschrift() {
    assert_eq!(
        zerlegen("[□8. ⟨Kd⟩]"),
        vec![
            t("8. ", vec![Umrahmt]),
            t("Kd", vec![Umrahmt, AusKurzschrift]),
        ]
    );
}

#[test]
fn zerlege_ueberschrieben_verschachtelt() {
    // der alte Wert darf selbst Auszeichnung tragen; `vorher` ist schlicht
    assert_eq!(
        zerlegen("[⟨a⟩→_b_]"),
        vec![t(
            "b",
            vec![Ueberschrieben { vorher: "a".into() }, Unterstrichen]
        )]
    );
}

#[test]
fn zerlege_rot_und_blei() {
    assert_eq!(
        zerlegen("{rot:Anna} {blei:Muster}"),
        vec![
            t("Anna", vec![Rot]),
            t(" ", vec![]),
            t("Muster", vec![Blei]),
        ]
    );
}

#[test]
fn zerlege_tab() {
    assert_eq!(
        zerlegen("a\t_12_\tb"),
        vec![
            t("a", vec![]),
            Teil::Tab,
            t("12", vec![Unterstrichen]),
            Teil::Tab,
            t("b", vec![]),
        ]
    );
}

#[test]
fn zerlege_k_stimmt_mit_kurz_stellen_ueberein() {
    let text = "[?unehel.] ⟨Kind⟩ [-x-] [?⟨Ehefrau⟩] und [?] Anna\t[?Muster]";
    let ks: Vec<usize> = zerlegen(text)
        .iter()
        .filter_map(|p| match p {
            Teil::Text { formate, .. } => formate.iter().find_map(|f| match f {
                Unsicher { k, .. } => Some(*k),
                _ => None,
            }),
            Teil::Tab => None,
        })
        .collect();
    assert_eq!(ks, vec![0, 1, 2, 3]);
    // Task 9: je `[?`-Treffer ein k; dort nur die Kurzschrift-Stellen, hier alle
    let z = obj(json!({"text": text, "unsicher": [
        {"stelle": "[?unehel.]"}, {"stelle": "[?⟨Ehefrau⟩]"}, {"stelle": "[?]"}, {"stelle": "[?Muster]"}
    ]}));
    let zu_k: Vec<usize> = kurz_stellen(&z).iter().filter_map(|s| s.k).collect();
    assert_eq!(zu_k, vec![1]);
    assert_eq!(ks[zu_k[0]], 1);
}

#[test]
fn zerlege_aufteilung_bei_ueberkreuzung_bleibt_ganz() {
    // `_a [-b_ c-]` : die Auszeichnungen überkreuzen sich; wie im Browser wird
    // geschlossen und neu geöffnet, der Text geht nicht verloren
    let teile = zerlegen("_a [-b_ c-]");
    assert_eq!(nur_text(&teile), "a b c");
    assert_eq!(
        teile,
        vec![
            t("a ", vec![Unterstrichen]),
            t("b", vec![Unterstrichen, Gestrichen]),
            t(" c", vec![Gestrichen]),
        ]
    );
}

#[test]
fn zerlege_kaputtes_stuerzt_nie_ab() {
    let faelle = [
        "",
        " ",
        "[",
        "]",
        "[?",
        "[?]",
        "[?[?a]",
        "[?a",
        "⟨",
        "⟩",
        "⟨⟩",
        "⟨?",
        "⟨a",
        "a⟩",
        "[-",
        "-]",
        "[-a",
        "[^a",
        "[va",
        "[□",
        "[□a",
        "(○",
        "(○a",
        "(○)",
        "(○)(○)",
        "__",
        "_",
        "___",
        "____",
        "_a",
        "a_",
        "{rot:",
        "{rot:a",
        "{blei:}",
        "{rot:{blei:x}}",
        "[→]",
        "[a→]",
        "[→b]",
        "[a→b",
        "[[a→b]]",
        "→",
        "[a→b→c]",
        "\t",
        "\t\t",
        "[-\t-]",
        "ÄÖÜ ß ✓ ○ □ ∿",
        "[?äöü]",
        "⟨ß⟩ [-ö-]",
        "[□[□a]]",
        "[-[-a-]-]",
        "_[?_]_",
        "\u{E000}",
        "\u{E001}7\u{E003}",
        "\u{E000}0\u{E003}[?a]",
        "a\nb [?c\nd]",
        "😀 [?😀] ⟨😀⟩",
        "\r\n",
        "[?]]",
        "[[?]",
        "}{",
        "{rot:a}}",
        "[v",
        "v]",
        "[vv]",
    ];
    for f in faelle {
        let teile = zerlegen(f);
        let aus = nur_text(&teile);
        // nie länger als Eingabe plus die ersetzten Zeichen `?`/`∿`
        assert!(
            aus.chars().count() <= f.chars().count() + 4,
            "{f:?} -> {aus:?}"
        );
    }
    // unverändert, wenn nichts zu erkennen ist
    for f in ["", "[", "⟨", "a⟩", "(○", "{rot:a", "ÄÖÜ ß", "a]b"] {
        assert_eq!(nur_text(&zerlegen(f)), f);
    }
    assert_eq!(nur_text(&zerlegen("[-a")), "[-a");
    assert_eq!(nur_text(&zerlegen("⟨a")), "⟨a");
}

#[test]
fn schlicht_wie_python() {
    // erwartet: echte Ausgabe von `sammel.schlicht`
    let faelle = [
        (
            "[?Kasp.]\t⟨Kind⟩ der [^ledig.^] _12_",
            "kasp. kind der ledig. 12",
        ),
        (
            "{rot:Anna Muster} [-Kasp.-][^J.^]  (○325)",
            "anna muster kasp.j. (325)",
        ),
        ("[4→5] [□8. ⟨Kd⟩] Ökonom", "4→5 8. kd ökonom"),
        ("__1878.__ [v Zusatz v] ⟨?⟩ [?]", "1878. zusatz ?"),
        ("  Der  [?Vater]\tÄNNA  ", "der vater änna"),
        // Eigenheit: `[v` und `v]` fallen auch im Klartext weg
        ("[vorne] Sieg v] {blei:x} a→b (○)", "orne sieg x a→b ()"),
        ("", ""),
    ];
    for (ein, soll) in faelle {
        assert_eq!(schlicht(ein), soll, "{ein:?}");
    }
}

#[test]
fn ohne_auszeichnung_wie_python() {
    // erwartet: echte Ausgabe von `kurzschrift.schlicht` (Groß/klein bleibt)
    let faelle = [
        (
            "[?Kasp.]\t⟨Kind⟩ der [^ledig.^] _12_",
            "Kasp. Kind der ledig. 12",
        ),
        (
            "{rot:Anna Muster} [-Kasp.-][^J.^]  (○325)",
            "Anna Muster Kasp.J. 325",
        ),
        ("[4→5] [□8. ⟨Kd⟩] Ökonom", "5 8. Kd Ökonom"),
        ("__1878.__ [v Zusatz v] ⟨?⟩ [?]", "1878. Zusatz ? ?"),
        ("  Der  [?Vater]\tÄNNA  ", "Der Vater ÄNNA"),
        ("[vorne] Sieg v] {blei:x} a→b (○)", "orne] Sieg x a→b"),
    ];
    for (ein, soll) in faelle {
        assert_eq!(ohne_auszeichnung(ein), soll, "{ein:?}");
    }
}

#[test]
fn lage_mit_spalten() {
    // erwartet: echte Ausgabe von `sammel._lage_in_zeile`
    let z = obj(json!({"text": "abcd\tefgh ijkl"}));
    for (pos, soll) in [
        (0, 0.05),
        (2, 0.5),
        (4, 0.95),
        (5, 0.354),
        (7, 0.475),
        (13, 0.839),
        (14, 0.9),
        (99, 6.061),
    ] {
        assert_eq!(lage_in_zeile(&z, pos), Some(soll), "ohne Spalten pos {pos}");
    }
    let z = obj(json!({"text": "abcd\tefgh ijkl", "spalten": [null, 0.4]}));
    for (pos, soll) in [
        (0, 0.05),
        (2, 0.225),
        (4, 0.4),
        (5, 0.4),
        (7, 0.522),
        (13, 0.889),
        (14, 0.95),
        (99, 6.061),
    ] {
        assert_eq!(lage_in_zeile(&z, pos), Some(soll), "mit Spalten pos {pos}");
    }
    let z = obj(json!({"text": "a\tb\tc", "spalten": [0.1, null, 0.7]}));
    for (pos, soll) in [
        (0, 0.1),
        (1, 0.7),
        (2, 0.39),
        (3, 0.56),
        (4, 0.7),
        (5, 0.95),
        (9, 1.58),
    ] {
        assert_eq!(lage_in_zeile(&z, pos), Some(soll), "drei Spalten pos {pos}");
    }
    assert_eq!(lage_in_zeile(&obj(json!({"text": ""})), 0), Some(0.05));
    assert_eq!(lage_in_zeile(&obj(json!({})), 3), Some(2.6));
    let z = obj(json!({"text": "abc\tdef", "spalten": [0.2]}));
    assert_eq!(lage_in_zeile(&z, 5), Some(0.657));
}

/// Erwartung aus dem echten DOM: `setzen()` aus `pruefen.html` in Chrome
/// (`--headless --dump-dom`) ausgeführt, Textknoten samt Elternkette gelesen.
#[test]
fn zerlege_ueberkreuzt_wie_browser() {
    let u0 = |k| Unsicher { k, leer: false };
    // `</span>` schließt das innerste Element, nicht das zuerst geöffnete
    assert_eq!(
        zerlegen("_a [?b_ c]"),
        vec![
            t("a ", vec![Unterstrichen]),
            t("b", vec![Unterstrichen, u0(0)]),
            t(" c", vec![Unterstrichen]),
        ]
    );
    assert_eq!(
        zerlegen("[?a __b] c__ d"),
        vec![
            t("a ", vec![u0(0)]),
            t("b", vec![u0(0), Doppelt]),
            t(" c", vec![u0(0)]),
            t(" d", vec![]),
        ]
    );
    // `</s>` schließt auch offene Spans darüber, endgültig
    assert_eq!(
        zerlegen("[-a _b-] c_"),
        vec![
            t("a ", vec![Gestrichen]),
            t("b", vec![Gestrichen, Unterstrichen]),
            t(" c", vec![]),
        ]
    );
    assert_eq!(
        zerlegen("[-a {rot:b-] c}"),
        vec![
            t("a ", vec![Gestrichen]),
            t("b", vec![Gestrichen, Rot]),
            t(" c", vec![]),
        ]
    );
    // `<s>` wird nach fremdem `</span>` wieder geöffnet
    assert_eq!(
        zerlegen("{rot:x [-y} z-]"),
        vec![
            t("x ", vec![Rot]),
            t("y", vec![Rot, Gestrichen]),
            t(" z", vec![Gestrichen]),
        ]
    );
    // das fremde `</span>` aus dem alten Teil von `[alt→neu]` schließt das Neue
    assert_eq!(
        zerlegen("[_a→b_] c"),
        vec![
            t("b", vec![Ueberschrieben { vorher: "a".into() }]),
            t(" c", vec![]),
        ]
    );
}

#[test]
fn platzhalterzeichen_nur_in_zerlegen_ersetzt() {
    let s = "a\u{E000}b\u{E001}c\u{E002}d\u{E003}e";
    assert_eq!(
        zerlegen(s),
        vec![t("a\u{FFFD}b\u{FFFD}c\u{FFFD}d\u{FFFD}e", vec![])]
    );
    assert_eq!(schlicht(s), s);
    assert_eq!(ohne_auszeichnung(s), s);
}

#[test]
fn zerlege_erschoepfend_kurze_ketten() {
    let alphabet: Vec<char> = "[]?⟨⟩-^v□(○)_{}:→\ta".chars().collect();
    let mut n = 0u32;
    let mut stapel: Vec<Vec<char>> = vec![vec![]];
    while let Some(k) = stapel.pop() {
        let s: String = k.iter().collect();
        let aus: usize = zerlegen(&s)
            .iter()
            .map(|p| match p {
                Teil::Text { text, .. } => text.chars().count(),
                Teil::Tab => 1,
            })
            .sum();
        assert!(aus <= k.len(), "{s:?} -> {aus}");
        n += 1;
        if k.len() < 4 {
            for &c in &alphabet {
                let mut m = k.clone();
                m.push(c);
                stapel.push(m);
            }
        }
    }
    assert_eq!(n, 1 + 19 + 19 * 19 + 19u32.pow(3) + 19u32.pow(4));
}

/// Byte-Offset der Zeichenstelle `p` (hinter dem Ende: je weiteres Zeichen ein Byte).
fn byte_von(text: &str, p: usize) -> usize {
    let n = text.chars().count();
    if p <= n {
        text.char_indices().nth(p).map_or(text.len(), |(b, _)| b)
    } else {
        text.len() + (p - n)
    }
}

#[test]
fn lage_nicht_ascii_byte_offset() {
    // erwartet: echte Ausgabe von `sammel._lage_in_zeile` an der Zeichenstelle
    let text = "Müller ⟨Kind⟩ x";
    let z = obj(json!({"text": text}));
    for (p, soll) in [
        (0, 0.05),
        (6, 0.41),
        (7, 0.47),
        (12, 0.77),
        (13, 0.83),
        (14, 0.89),
        (15, 0.95),
        (20, 1.183),
    ] {
        assert_eq!(
            lage_in_zeile(&z, byte_von(text, p)),
            Some(soll),
            "Zeichen {p}"
        );
    }
    let text = "Müller\t⟨Kind⟩ ßx";
    let z = obj(json!({"text": text, "spalten": [0.1, 0.5]}));
    for (p, soll) in [
        (0, 0.1),
        (3, 0.3),
        (6, 0.5),
        (7, 0.5),
        (8, 0.55),
        (12, 0.75),
        (13, 0.8),
        (15, 0.9),
        (16, 0.95),
        (30, 1.644),
    ] {
        assert_eq!(
            lage_in_zeile(&z, byte_von(text, p)),
            Some(soll),
            "Zeichen {p}"
        );
    }
}

#[test]
fn lage_mitten_im_zeichen_ist_none() {
    let z = obj(json!({"text": "Müller"}));
    assert_eq!(lage_in_zeile(&z, 2), None); // Mitte von „ü“
    assert!(lage_in_zeile(&z, 1).is_some());
}

#[test]
fn lage_aus_kurz_stellen_start() {
    // Python: stellen() liefert start 2 (Zeichen), `_lage_in_zeile` -> 0.2
    let z = obj(json!({"text": "ä ⟨?⟩ [?ö] ü"}));
    let st = kurz_stellen(&z);
    assert_eq!(st.len(), 1);
    assert_eq!(st[0].start, 3); // Bytes
    assert_eq!(lage_in_zeile(&z, st[0].start), Some(0.2));
}
