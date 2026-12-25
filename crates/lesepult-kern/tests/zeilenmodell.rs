//! Zeilenmodell für das Bearbeiten ohne Klammern (Task 11, Review Focus 3).
//! Verhalten gespiegelt aus `pruefen.html` (`#editleiste`, `formatieren`,
//! `alsKurzschrift`, `unterschied`); Texte sind erfunden.

use lesepult_kern::unsicher::zeilenmodell_lesen;
use lesepult_kern::zeilenmodell::{
    FormatArt, Stelle, Vermerk, Zeilenmodell, aus_auszeichnung, geaenderte_woerter,
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Modell mit den Vermerken aus `unsicher`, wie beim Öffnen des Felds (R26: nur so
/// gibt es Anfangs-Vermerke).
fn geladen(t: &str, unsicher: Value) -> Zeilenmodell {
    let z = json!({"text": t, "unsicher": unsicher});
    zeilenmodell_lesen(z.as_object().unwrap()).unwrap()
}

fn m(t: &str) -> Zeilenmodell {
    aus_auszeichnung(t).unwrap_or_else(|e| panic!("{t:?} nicht darstellbar: {}", e.grund))
}

/// Klartext-Index der ersten Fundstelle von `nadel` (in Modellzeichen).
fn idx(modell: &Zeilenmodell, nadel: &str) -> usize {
    let k = modell.klartext();
    let b = k.find(nadel).expect("im Klartext");
    modell.byte_zu_index(b).expect("Zeichengrenze")
}

// ---------- Rundlauf ----------

/// 30+ Einzelfälle: jede Zeile der Tabelle in `FORMAT.md` und Verschachtelungen.
const EINZELFAELLE: &[&str] = &[
    "",
    "Anna Muster",
    "⟨des⟩",
    "[?Ökonom]",
    "[?]",
    "⟨?⟩",
    "_49_",
    "__1878.__",
    "(○325)",
    "(○)",
    "[-Kasp.-]",
    "[4→5]",
    "[-Kasp.-][^J.^]",
    "[^ledig.^]",
    "[vam Rand v]",
    "[□8. ⟨Kd⟩]",
    "{rot:Anna}",
    "{blei:Muster}",
    "Anna ×+ oo 386⅓",
    "Anna\tMuster\t12",
    "[?⟨Ehefrau⟩]",
    "[□[?Meine Großmutter]]",
    "_a [?b] c_",
    "{rot:_12_}",
    "[?a][?b]",
    "__1878.__ _3_",
    "[4→_5_]",
    "(○) Anna (○12)",
    "⟨a ⟨?⟩ b⟩",
    "[?Anna] [?] [?Muster]",
    "{blei:[^x^]}",
    "[^{rot:3}^] Jan. [vdarunter v]",
    "Johann [?_Beispiel_]",
    "[-[?Kasp.]-]",
    "[□(○)] Anna",
    "Frz. Treudlein, Metzger\t(○)\t⟨?⟩ ⟨?⟩",
    "[?unehel.] ⟨Kind⟩ ⟨der⟩ [^ledig.^] Anna Muster\t_12_\t3. Jan.",
];

fn testseiten(ordner: &Path, aus: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(ordner).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            testseiten(&p, aus);
        } else if p.extension().is_some_and(|x| x == "json") {
            aus.push(p);
        }
    }
}

/// Jede Zeile aller mitgelieferten Testseiten.
fn alle_testzeilen() -> Vec<String> {
    let mut dateien = Vec::new();
    testseiten(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/daten"),
        &mut dateien,
    );
    let mut zeilen = Vec::new();
    for d in dateien {
        // kaputte Seiten (absichtlich, z. B. für Ladefehler) überspringen
        let Some(v) = std::fs::read_to_string(&d)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        else {
            continue;
        };
        for z in v["zeilen"].as_array().into_iter().flatten() {
            if let Some(t) = z["text"].as_str() {
                zeilen.push(t.to_owned());
            }
        }
    }
    zeilen
}

#[test]
fn rundlauf_alle_beispiele() {
    let zeilen = alle_testzeilen();
    assert!(zeilen.len() > 20, "Testseiten gefunden: {}", zeilen.len());
    assert!(EINZELFAELLE.len() >= 30);
    for t in zeilen
        .iter()
        .map(String::as_str)
        .chain(EINZELFAELLE.iter().copied())
    {
        let modell = aus_auszeichnung(t).unwrap_or_else(|e| panic!("{t:?}: {}", e.grund));
        assert_eq!(modell.zu_auszeichnung(), t);
    }
}

#[test]
fn nicht_darstellbar_meldet() {
    for t in [
        "[?a [-b]",      // unvollständig: eckige Klammer bliebe als Text
        "_a [?b_ c]",    // überkreuzt (Browser würde umbauen)
        "[-a",           // offen
        "⟨Kind",         // offen
        "a_b",           // loser Unterstrich
        "{rot:a",        // offen
        "[x→]",          // überschrieben ohne Neues
        "[--]",          // leere Auszeichnung
        "[4→5][4→6]",    // zwei gleiche Stücke ohne Grenze
        "_a__b_",        // zwei Unterstreichungen ohne Grenze
        "[?a\tb]",       // Tabulator in einer Stelle
        "{rot:a\tb}",    // Tabulator in einer Farbe
        "[_4_→5]",       // Auszeichnung im Alten
        "Anna ∿ Muster", // lose Platzhalterzeichen
        "Anna ○",        // lose Kreismarke
        "a\u{E000}b",    // Privatbereich
        "[?[-a-]]",      // gestrichen in der Stelle (Regex schneidet)
    ] {
        let e = aus_auszeichnung(t).expect_err(t);
        assert!(!e.grund.is_empty(), "{t:?}");
    }
}

// ---------- Formatknöpfe ----------

#[test]
fn formatknoepfe_reihenfolge_wie_editleiste() {
    use FormatArt::*;
    assert_eq!(
        FormatArt::ALLE,
        [
            IchUnsicher,
            Falsch,
            Unterstrichen,
            Doppelt,
            Blei,
            Rot,
            Kurzschrift,
            AusKurzschrift,
            Gestrichen,
            Darueber,
            Darunter,
            Umrahmt,
            Kreis
        ]
    );
}

#[test]
fn unterstreichen_und_wegnehmen() {
    let mut a = m("Anna Muster");
    assert!(a.umschalten(5, 11, FormatArt::Unterstrichen));
    assert_eq!(a.zu_auszeichnung(), "Anna _Muster_");
    assert_eq!(a.formate_bei(5, 11), vec![FormatArt::Unterstrichen]);
    assert!(a.umschalten(5, 11, FormatArt::Unterstrichen));
    assert_eq!(a.zu_auszeichnung(), "Anna Muster");
}

#[test]
fn gedrueckter_knopf_nimmt_ganzes_element_weg() {
    // wie `auspacken(vorhanden)`: das ganze Element, nicht nur die Auswahl
    let mut a = m("{rot:Anna Muster} 12");
    assert!(a.umschalten(5, 11, FormatArt::Rot));
    assert_eq!(a.zu_auszeichnung(), "Anna Muster 12");
}

#[test]
fn auswahl_ohne_rand_leerzeichen() {
    let mut a = m("Anna Muster, 12");
    assert!(a.umschalten(4, 12, FormatArt::Doppelt));
    assert_eq!(a.zu_auszeichnung(), "Anna __Muster__, 12");
}

#[test]
fn ich_unsicher_ohne_auswahl_wort() {
    let mut a = m("Anna Muster");
    assert!(a.umschalten(7, 7, FormatArt::IchUnsicher));
    assert_eq!(a.zu_auszeichnung(), "Anna [?Muster]");
    assert_eq!(
        a.stellen(),
        vec![Stelle {
            bereich: 5..11,
            vermerk: Vermerk {
                pruefer: true,
                nur_pruefer: true,
                falsch: false
            },
            herkunft: None,
            vermerk_start: Vermerk::default(),
        }]
    );
    // nur der Prüfer war unsicher: nochmal drücken nimmt die Stelle ganz weg
    assert!(a.umschalten(7, 7, FormatArt::IchUnsicher));
    assert_eq!(a.zu_auszeichnung(), "Anna Muster");
}

#[test]
fn ich_unsicher_an_stelle_der_maschine() {
    let mut a = m("Anna [?Muster]");
    assert_eq!(a.formate_bei(7, 7), vec![]);
    assert!(a.umschalten(7, 7, FormatArt::IchUnsicher));
    assert_eq!(a.zu_auszeichnung(), "Anna [?Muster]");
    assert!(a.vermerke()[0].pruefer);
    assert_eq!(a.formate_bei(7, 7), vec![FormatArt::IchUnsicher]);
    assert!(a.umschalten(7, 7, FormatArt::IchUnsicher));
    assert_eq!(a.zu_auszeichnung(), "Anna [?Muster]");
    assert_eq!(a.vermerke()[0], Vermerk::default());
}

#[test]
fn falsch_gelesen_legt_stelle_an_und_nimmt_weg() {
    let mut a = m("Anna Muster");
    assert!(a.umschalten(0, 4, FormatArt::Falsch));
    assert_eq!(a.zu_auszeichnung(), "[?Anna] Muster");
    assert_eq!(
        a.vermerke(),
        &[Vermerk {
            pruefer: false,
            nur_pruefer: true,
            falsch: true
        }]
    );
    assert_eq!(a.formate_bei(1, 1), vec![FormatArt::Falsch]);
    assert!(a.umschalten(1, 1, FormatArt::Falsch));
    assert_eq!(a.zu_auszeichnung(), "Anna Muster");

    // an einer Stelle der Maschine nur den Vermerk umschalten
    let mut b = m("[?Anna] Muster");
    assert!(b.umschalten(0, 4, FormatArt::Falsch));
    assert!(b.vermerke()[0].falsch);
    assert!(b.umschalten(0, 4, FormatArt::Falsch));
    assert_eq!(b.zu_auszeichnung(), "[?Anna] Muster");
    assert!(!b.vermerke()[0].falsch);
}

#[test]
fn kurzschrift_ersetzt_durch_platzhalter() {
    let mut a = m("Anna Muster");
    assert!(a.umschalten(0, 4, FormatArt::Kurzschrift));
    assert_eq!(a.zu_auszeichnung(), "⟨?⟩ Muster");
    assert_eq!(a.klartext(), "∿ Muster");
    assert_eq!(a.len(), 8);
    // ohne Wort keine Kurzschrift
    let mut b = m("Anna  Muster");
    assert!(!b.umschalten(5, 5, FormatArt::Kurzschrift));
}

#[test]
fn kurzschrift_teilt_unsichere_stelle() {
    let mut a = m("[?Anna Maria Muster] 12");
    let p = idx(&a, "Maria");
    assert!(a.umschalten(p, p + 5, FormatArt::Kurzschrift));
    assert_eq!(a.zu_auszeichnung(), "[?Anna] ⟨?⟩ [?Muster] 12");
    assert_eq!(a.stellen().len(), 2);
    // ganze Stelle ist Kurzschrift: Stelle verschwindet
    let mut b = m("Georg [?Muster] 12");
    assert!(b.umschalten(8, 8, FormatArt::Kurzschrift));
    assert_eq!(b.zu_auszeichnung(), "Georg ⟨?⟩ 12");
    assert!(b.stellen().is_empty());
}

#[test]
fn aus_kurzschrift_umschalten() {
    let mut a = m("Kind der Anna");
    assert!(a.umschalten(0, 4, FormatArt::AusKurzschrift));
    assert_eq!(a.zu_auszeichnung(), "⟨Kind⟩ der Anna");
    assert_eq!(a.formate_bei(2, 2), vec![FormatArt::AusKurzschrift]);
    assert!(a.umschalten(2, 2, FormatArt::AusKurzschrift));
    assert_eq!(a.zu_auszeichnung(), "Kind der Anna");
}

#[test]
fn alle_einfachen_knoepfe() {
    use FormatArt::*;
    for (art, soll) in [
        (Unterstrichen, "_Anna_ Muster"),
        (Doppelt, "__Anna__ Muster"),
        (Blei, "{blei:Anna} Muster"),
        (Rot, "{rot:Anna} Muster"),
        (AusKurzschrift, "⟨Anna⟩ Muster"),
        (Gestrichen, "[-Anna-] Muster"),
        (Darueber, "[^Anna^] Muster"),
        (Darunter, "[vAnnav] Muster"),
        (Umrahmt, "[□Anna] Muster"),
        (Kreis, "(○Anna) Muster"),
        (IchUnsicher, "[?Anna] Muster"),
        (Falsch, "[?Anna] Muster"),
    ] {
        let mut a = m("Anna Muster");
        assert!(a.umschalten(0, 4, art), "{art:?}");
        assert_eq!(a.zu_auszeichnung(), soll, "{art:?}");
        assert!(a.umschalten(0, 4, art), "{art:?} weg");
        assert_eq!(a.zu_auszeichnung(), "Anna Muster", "{art:?} weg");
    }
}

#[test]
fn verschachtelt_an_der_gemeinsamen_stelle() {
    let mut a = m("[?Anna Muster]");
    assert!(a.umschalten(5, 11, FormatArt::Rot));
    assert_eq!(a.zu_auszeichnung(), "[?Anna {rot:Muster}]");
    assert_eq!(a.bereiche().len(), 2);
}

#[test]
fn nicht_darstellbares_umschalten_aendert_nichts() {
    // gestrichen in einer unsicheren Stelle zerfiele beim Lesen
    let mut a = m("[?Anna Muster]");
    assert!(!a.umschalten(5, 11, FormatArt::Gestrichen));
    assert_eq!(a.zu_auszeichnung(), "[?Anna Muster]");
}

#[test]
fn formatierung_entfernen_innerstes_element() {
    let mut a = m("{rot:_Anna_ Muster}");
    assert!(a.formatierung_entfernen(1, 1));
    assert_eq!(a.zu_auszeichnung(), "{rot:Anna Muster}");
    assert!(a.formatierung_entfernen(1, 1));
    assert_eq!(a.zu_auszeichnung(), "Anna Muster");
    assert!(!a.formatierung_entfernen(1, 1));
}

#[test]
fn einfuegen_ohne_format() {
    let mut a = m("Anna");
    assert!(a.einfuegen(0, "[?x] ⟨y⟩ {z}"));
    assert_eq!(a.zu_auszeichnung(), "?x y zAnna");
    let mut b = m("");
    assert!(b.einfuegen(0, "a_b_c\r\nd\te ○ ∿"));
    assert_eq!(b.zu_auszeichnung(), "abc d e  ");
    assert!(!b.einfuegen(0, "[]{}"));
}

#[test]
fn einfuegen_erbt_links_ausser_am_rand_von_unsicher_und_kurzschrift() {
    let mut a = m("_12_ Jan.");
    assert!(a.einfuegen(2, "3"));
    assert_eq!(a.zu_auszeichnung(), "_123_ Jan.");

    // am rechten Rand: Getipptes ohne Leerraum vorn bleibt drin (R21 b)
    let mut b = m("[?Anna] Muster");
    assert!(b.einfuegen(4, "x"));
    assert_eq!(b.zu_auszeichnung(), "[?Annax] Muster");
    assert!(b.einfuegen(2, "y"));
    assert_eq!(b.zu_auszeichnung(), "[?Anynax] Muster");

    let mut c = m("⟨Kind⟩ der");
    assert!(c.einfuegen(4, "er"));
    assert_eq!(c.zu_auszeichnung(), "⟨Kinder⟩ der");

    // [?] ist ein Ganzes: am Rand nichts hinein
    let mut d = m("[?] Anna");
    assert!(d.einfuegen(1, "x"));
    assert_eq!(d.zu_auszeichnung(), "[?]x Anna");
}

#[test]
fn einfuegen_klammer_zu_im_kreis_teilt_den_kreis() {
    let mut a = m("(○ab)");
    assert!(a.einfuegen(1, ")"));
    assert_eq!(a.zu_auszeichnung(), "(○a))(○b)");
    assert!(
        aus_auszeichnung(&a.zu_auszeichnung())
            .unwrap()
            .gleicher_aufbau(&a)
    );
}

#[test]
fn tab_und_kreismarke_unteilbar() {
    let mut a = m("Anna\t(○)Muster ⟨?⟩");
    assert_eq!(a.klartext(), "Anna\t○Muster ∿");
    assert_eq!(a.len(), 14);
    assert_eq!(a.index_zu_byte(5), 5);
    assert_eq!(a.index_zu_byte(6), 5 + '○'.len_utf8());
    assert_eq!(a.index_zu_byte(99), a.klartext().len());
    assert_eq!(a.byte_zu_index(6), None);
    assert_eq!(a.byte_zu_index(5 + '○'.len_utf8()), Some(6));
    assert_eq!(a.byte_zu_index(a.klartext().len()), Some(14));
    assert_eq!(a.byte_zu_index(9999), None);

    let mut b = a.clone();
    assert!(b.loeschen(5, 6));
    assert_eq!(b.zu_auszeichnung(), "Anna\tMuster ⟨?⟩");
    assert!(b.loeschen(12, 13));
    assert_eq!(b.zu_auszeichnung(), "Anna\tMuster ");
    assert!(a.loeschen(4, 5));
    assert_eq!(a.zu_auszeichnung(), "Anna(○)Muster ⟨?⟩");

    let mut c = m("Anna Muster");
    assert!(c.kreismarke_einfuegen(4));
    assert_eq!(c.zu_auszeichnung(), "Anna(○) Muster");
    // Kreis ohne Auswahl = Kreismarke (wie `formatieren("kreis")`)
    assert!(c.umschalten(0, 0, FormatArt::Kreis));
    assert_eq!(c.zu_auszeichnung(), "(○)Anna(○) Muster");
    assert!(c.tab_einfuegen(1));
    assert_eq!(c.zu_auszeichnung(), "(○)\tAnna(○) Muster");
}

#[test]
fn loeschen_ueber_grenzen() {
    let mut a = m("Anna [?Muster] _12_");
    assert!(a.loeschen(3, 8));
    assert_eq!(a.zu_auszeichnung(), "Ann[?ter] _12_");
    assert!(a.loeschen(3, 6));
    assert_eq!(a.zu_auszeichnung(), "Ann _12_");
    assert!(a.stellen().is_empty());
}

#[test]
fn bereiche_fuer_den_highlighter() {
    use FormatArt::*;
    let a = m("[?Anna] _12_ ⟨?⟩ (○)\t{rot:x}");
    assert_eq!(
        a.bereiche(),
        vec![
            (0..4, vec![IchUnsicher]),
            (5..7, vec![Unterstrichen]),
            (8..9, vec![Kurzschrift]),
            (10..11, vec![Kreis]),
            (12..13, vec![Rot]),
        ]
    );
    let b = m("[4→5] Anna");
    assert_eq!(b.ueberschrieben(), vec![(0..1, "4".to_owned())]);
}

#[test]
fn nie_panik_bei_grenzen() {
    for t in EINZELFAELLE {
        let mut a = m(t);
        let n = a.len();
        a.einfuegen(n + 50, "x");
        a.loeschen(n + 9, 3);
        a.loeschen(usize::MAX, usize::MAX);
        for art in FormatArt::ALLE {
            a.umschalten(usize::MAX, 0, art);
            a.umschalten(n + 3, n + 1, art);
        }
        a.formatierung_entfernen(usize::MAX, 2);
        let _ = a.formate_bei(usize::MAX, 0);
        a.kreismarke_einfuegen(usize::MAX);
        a.tab_einfuegen(usize::MAX);
        let _ = a.index_zu_byte(usize::MAX);
        let _ = a.byte_zu_index(usize::MAX);
        let neu = aus_auszeichnung(&a.zu_auszeichnung()).unwrap();
        assert!(neu.gleicher_aufbau(&a), "{t:?}");
    }
}

// ---------- Zufallsfolgen ----------

/// Kleiner fester Zufallsgenerator (xorshift64*), keine Abhängigkeit.
struct Zufall(u64);

impl Zufall {
    fn naechste(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn bis(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.naechste() % n as u64) as usize
        }
    }
}

#[test]
fn zufaellige_bearbeitungen_bleiben_verlustfrei() {
    let mut z = Zufall(0x9E37_79B9_7F4A_7C15);
    let einfuegsel = [
        "a", " ", "x y", ")", "-", "^", "v", "?", "→", "(", ":", "□", "Ä", "12",
    ];
    let mut zeilen: Vec<String> = alle_testzeilen();
    zeilen.extend(EINZELFAELLE.iter().map(|s| s.to_string()));
    let mut schritte = 0;
    const ARTEN: usize = 9;
    let mut angenommen = [0usize; ARTEN];
    let mut versucht = [0usize; ARTEN];
    for runde in 0..400 {
        let t = &zeilen[runde % zeilen.len()];
        let mut a = m(t);
        let original = a.stellen().len();
        for _ in 0..40 {
            let n = a.len();
            let von = z.bis(n + 3);
            let bis = z.bis(n + 3);
            let art = FormatArt::ALLE[z.bis(FormatArt::ALLE.len())];
            let vorher = a.clone();
            let op = z.bis(ARTEN);
            let wort = einfuegsel[z.bis(einfuegsel.len())];
            let geaendert = match op {
                0 => a.einfuegen(von, wort),
                1 => a.loeschen(von, bis),
                2 | 3 => a.umschalten(von, bis, art),
                4 => a.formatierung_entfernen(von, bis),
                5 => a.kreismarke_einfuegen(von),
                6 => a.tab_einfuegen(von),
                7 => a.ersetzen(von, bis, wort),
                // Tippen nach Löschen an derselben Stelle (anhängige Stelle)
                _ => {
                    let (x, y) = (von.min(bis), von.max(bis));
                    a.loeschen(x, y) | a.einfuegen(x, wort)
                }
            };
            // `false` heißt: Text und Stellen unverändert
            if geaendert {
                angenommen[op] += 1;
            } else {
                assert!(a.gleicher_aufbau(&vorher));
                assert_eq!(a.stellen(), vorher.stellen());
            }
            versucht[op] += 1;
            let text = a.zu_auszeichnung();
            let neu = aus_auszeichnung(&text).unwrap_or_else(|e| {
                panic!(
                    "{text:?} nicht darstellbar ({}), vorher {:?}",
                    e.grund,
                    vorher.zu_auszeichnung()
                )
            });
            assert!(
                neu.gleicher_aufbau(&a),
                "{text:?} anders gelesen, vorher {:?}",
                vorher.zu_auszeichnung()
            );
            assert_eq!(neu.zu_auszeichnung(), text);
            assert_eq!(a.vermerke().len(), a.stellen().len());
            // Herkunft: nur ursprüngliche k, in Textreihenfolge, keine doppelt
            let h: Vec<usize> = a.stellen().iter().filter_map(|s| s.herkunft).collect();
            assert!(h.windows(2).all(|w| w[0] < w[1]), "{h:?}");
            assert!(h.iter().all(|&k| k < original), "{h:?}");
            schritte += 1;
        }
    }
    assert_eq!(schritte, 16_000);
    eprintln!("angenommen {angenommen:?} von {versucht:?}");
    // die Folgen prüfen echte Änderungen, nicht nur abgelehnte (Entfernen
    // findet bei Zufallsbereichen oft kein umschließendes Format)
    for op in 0..ARTEN {
        assert!(
            angenommen[op] * 8 > versucht[op],
            "Art {op}: {angenommen:?} von {versucht:?}"
        );
    }
}

// ---------- geänderte Wörter ----------

#[test]
fn geaenderte_woerter_findet_paar() {
    assert_eq!(
        geaenderte_woerter("Frz. Treudlein, Metzger", "Frz. Treutlein, Metzger"),
        Some(("Treudlein".to_owned(), "Treutlein".to_owned()))
    );
    // Auszeichnung außen herum fällt weg
    assert_eq!(
        geaenderte_woerter("Anna _Müllr_ 12", "Anna _Müller_ 12"),
        Some(("Müllr".to_owned(), "Müller".to_owned()))
    );
    // wie `unterschied()`: ohne Änderung kommt das Wort selbst (der Aufrufer
    // `schliesseInPlace` fragt vorher, ob sich etwas geändert hat)
    assert_eq!(
        geaenderte_woerter("Anna", "Anna"),
        Some(("Anna".to_owned(), "Anna".to_owned()))
    );
    assert_eq!(geaenderte_woerter("a\tb", "ac"), None);
    assert_eq!(geaenderte_woerter("Anna ", "Anna x"), None);
    // Klassen genau wie JavaScript: U+0085 ist kein `\s`, Ⅻ (Nl) kein `\p{L}`
    assert_eq!(
        geaenderte_woerter("a\u{85}b", "a\u{85}c"),
        Some(("a\u{85}b".to_owned(), "a\u{85}c".to_owned()))
    );
    assert_eq!(
        geaenderte_woerter("Nr Ⅻa", "Nr Ⅻb"),
        Some(("a".to_owned(), "b".to_owned()))
    );
    // aber U+00A0 und U+FEFF sind Leerraum
    assert_eq!(
        geaenderte_woerter("x\u{A0}Anna", "x\u{A0}Anne"),
        Some(("Anna".to_owned(), "Anne".to_owned()))
    );
    let lang = "x".repeat(41);
    assert_eq!(geaenderte_woerter(&lang, "y"), None);
}

// ---------- Korrigieren bleibt in der Auszeichnung (R21) ----------

#[test]
fn korrigieren_zeichenweise_bleibt_in_der_stelle() {
    let mut a = m("Anna [?Mustre] 12");
    assert!(a.loeschen(9, 11));
    assert!(a.einfuegen(9, "er"));
    assert_eq!(a.zu_auszeichnung(), "Anna [?Muster] 12");

    let mut b = m("Anna [?Mustre] 12");
    assert!(b.loeschen(9, 11));
    assert!(b.einfuegen(9, "e"));
    assert!(b.einfuegen(10, "r"));
    assert_eq!(b.zu_auszeichnung(), "Anna [?Muster] 12");

    let mut c = m("das ⟨Kidn⟩ der");
    assert!(c.loeschen(6, 8));
    assert!(c.einfuegen(6, "n"));
    assert!(c.einfuegen(7, "d"));
    assert_eq!(c.zu_auszeichnung(), "das ⟨Kind⟩ der");
}

#[test]
fn ersetzen_uebernimmt_formate_des_ersten_zeichens() {
    for (t, von, bis, neu, soll) in [
        ("Anna [?Mustre] 12", 9, 11, "er", "Anna [?Muster] 12"),
        ("das ⟨Kidn⟩ der", 6, 8, "nd", "das ⟨Kind⟩ der"),
        ("[?Anna Muster]", 5, 11, "Berta", "[?Anna Berta]"),
        ("_Muster_ 12", 0, 6, "Berta", "_Berta_ 12"),
        ("{rot:Anna} 12", 0, 4, "Berta", "{rot:Berta} 12"),
        ("[4→5] Jan.", 0, 1, "6", "[4→6] Jan."),
        ("⟨Kind⟩ der", 0, 4, "Kd", "⟨Kd⟩ der"),
        ("[?] Anna", 0, 1, "Hans", "[?Hans] Anna"),
        ("[□8. ⟨Kd⟩]", 3, 5, "Kind", "[□8. ⟨Kind⟩]"),
    ] {
        let mut a = m(t);
        assert!(a.ersetzen(von, bis, neu), "{t:?}");
        assert_eq!(a.zu_auszeichnung(), soll, "{t:?}");
    }
    // dieselbe Stelle: Vermerk und Herkunft bleiben
    let mut b = geladen(
        "x [?Anna Muster]",
        json!([{"stelle": "[?Anna Muster]", "pruefer": true}]),
    );
    assert!(b.ersetzen(7, 13, "Berta"));
    assert_eq!(b.stellen()[0].herkunft, Some(0));
    assert!(b.stellen()[0].vermerk.pruefer);
    // leerer Ersatz ist Löschen
    let mut c = m("Anna Muster");
    assert!(c.ersetzen(4, 11, "[]"));
    assert_eq!(c.zu_auszeichnung(), "Anna");
}

#[test]
fn geleerte_stelle_haengt_bis_zum_naechsten_tippen() {
    // ganz überschreiben, Zeichen für Zeichen
    let mut a = geladen(
        "Anna [?Muster] 12",
        json!([{"stelle": "[?Muster]", "falsch": true}]),
    );
    assert!(a.loeschen(5, 11));
    // nie ein `[?]`, das es vorher nicht gab
    assert_eq!(a.zu_auszeichnung(), "Anna  12");
    assert!(a.stellen().is_empty());
    assert!(a.einfuegen(5, "B"));
    assert_eq!(a.zu_auszeichnung(), "Anna [?B] 12");
    assert!(a.einfuegen(6, "erta"));
    assert_eq!(a.zu_auszeichnung(), "Anna [?Berta] 12");
    assert_eq!(a.stellen()[0].herkunft, Some(0));
    assert!(a.stellen()[0].vermerk.falsch);

    // ⟨…⟩ ebenso
    let mut k = m("das ⟨Kd⟩ der");
    assert!(k.loeschen(4, 6));
    assert!(k.einfuegen(4, "Kind"));
    assert_eq!(k.zu_auszeichnung(), "das ⟨Kind⟩ der");

    // nur das nächste Einfügen an derselben Stelle
    let mut b = m("Anna [?Muster] 12");
    assert!(b.loeschen(5, 11));
    assert!(b.einfuegen(0, "x"));
    assert!(b.einfuegen(6, "B"));
    assert_eq!(b.zu_auszeichnung(), "xAnna B 12");

    let mut c = m("Anna [?Muster] 12");
    assert!(c.loeschen(5, 11));
    assert!(c.einfuegen(4, "B"));
    assert_eq!(c.zu_auszeichnung(), "AnnaB  12");

    // jede andere Bearbeitung löscht den Merker, auch eine abgelehnte
    let mut d = m("Anna [?Muster] 12");
    assert!(d.loeschen(5, 11));
    assert!(!d.formatierung_entfernen(0, 0));
    assert!(d.einfuegen(5, "B"));
    assert_eq!(d.zu_auszeichnung(), "Anna B 12");

    // aus `[?]` wird beim Tippen eine gewöhnliche Stelle
    let mut e = m("[?] Anna");
    assert!(e.loeschen(0, 1));
    assert_eq!(e.zu_auszeichnung(), " Anna");
    assert!(e.einfuegen(0, "Hans"));
    assert_eq!(e.zu_auszeichnung(), "[?Hans] Anna");
}

#[test]
fn leerzeichen_nach_stelle_kommt_aussen() {
    let mut a = m("[?x]");
    assert!(a.einfuegen(1, " "));
    assert_eq!(a.zu_auszeichnung(), "[?x] ");
    let mut b = m("[?x]");
    assert!(b.einfuegen(1, " Anna"));
    assert_eq!(b.zu_auszeichnung(), "[?x] Anna");
    let mut c = m("⟨Kind⟩");
    assert!(c.einfuegen(4, " der"));
    assert_eq!(c.zu_auszeichnung(), "⟨Kind⟩ der");
}

// ---------- Herkunft der Stellen (R22) ----------

#[test]
fn herkunft_bleibt_bei_kurzschrift_teilung() {
    let mut a = m("[?x] [?Anna Kind] [?y]");
    assert_eq!(
        a.stellen().iter().map(|s| s.herkunft).collect::<Vec<_>>(),
        vec![Some(0), Some(1), Some(2)]
    );
    let p = idx(&a, "Kind");
    assert!(a.umschalten(p, p + 4, FormatArt::Kurzschrift));
    assert_eq!(a.zu_auszeichnung(), "[?x] [?Anna] ⟨?⟩ [?y]");
    assert_eq!(
        a.stellen().iter().map(|s| s.herkunft).collect::<Vec<_>>(),
        vec![Some(0), Some(1), Some(2)]
    );

    // rechter Teil einer Teilung und neue Stellen haben keine Herkunft
    let mut b = m("[?Anna Kind Maria] Muster");
    let p = idx(&b, "Kind");
    assert!(b.umschalten(p, p + 4, FormatArt::Kurzschrift));
    assert!(b.umschalten(19, 19, FormatArt::IchUnsicher));
    assert_eq!(b.zu_auszeichnung(), "[?Anna] ⟨?⟩ [?Maria] [?Muster]");
    assert_eq!(
        b.stellen().iter().map(|s| s.herkunft).collect::<Vec<_>>(),
        vec![Some(0), None, None]
    );

    // eine gelöschte Stelle nimmt ihre Herkunft mit, die anderen behalten ihre
    let mut c = m("[?a] [?b] [?c]");
    assert!(c.loeschen(0, 2));
    assert_eq!(
        c.stellen().iter().map(|s| s.herkunft).collect::<Vec<_>>(),
        vec![Some(1), Some(2)]
    );
}

// ---------- Kleinigkeiten ----------

#[test]
fn aus_kurzschrift_auf_kurzzeichen_abgelehnt() {
    let mut a = m("Anna ⟨?⟩");
    assert!(!a.umschalten(5, 6, FormatArt::AusKurzschrift));
    assert_eq!(a.zu_auszeichnung(), "Anna ⟨?⟩");
    let mut b = m("Anna ⟨?⟩ b");
    assert!(!b.umschalten(0, 8, FormatArt::AusKurzschrift));
    assert_eq!(b.zu_auszeichnung(), "Anna ⟨?⟩ b");
}

#[test]
fn formate_bei_der_schreibmarke_ohne_wort() {
    // wie `leisteZustand`: Formate des Zeichens links der Schreibmarke
    let a = m("Anna {rot:Muster}");
    assert_eq!(a.formate_bei(5, 5), vec![]);
    assert_eq!(a.formate_bei(6, 6), vec![FormatArt::Rot]);
    assert_eq!(a.formate_bei(11, 11), vec![FormatArt::Rot]);
    assert_eq!(a.formate_bei(0, 0), vec![]);
    // mit Auswahl: was die ganze Auswahl umschließt
    assert_eq!(a.formate_bei(5, 11), vec![FormatArt::Rot]);
    assert_eq!(a.formate_bei(3, 11), vec![]);
}

// ---------- Merker vergessen, gemeinsame Umschaltregel (Task 12) ----------

#[test]
fn anhaengig_vergessen_beim_cursorwechsel() {
    let mut a = m("Anna [?Muster] 12");
    assert!(a.loeschen(5, 11));
    a.anhaengig_vergessen();
    assert!(a.einfuegen(5, "B"));
    assert_eq!(a.zu_auszeichnung(), "Anna B 12");
    assert!(a.stellen().is_empty());

    // ohne Vergessen schreibt das Tippen in der Stelle weiter (Gegenprobe)
    let mut b = m("Anna [?Muster] 12");
    assert!(b.loeschen(5, 11));
    assert!(b.einfuegen(5, "B"));
    assert_eq!(b.zu_auszeichnung(), "Anna [?B] 12");
}

#[test]
fn vermerk_umschalten_regel() {
    // „ich unsicher“ (`pruefen.html:2074-2085`)
    let mut v = Vermerk::default();
    assert!(!v.umschalten(FormatArt::IchUnsicher));
    assert!(v.pruefer);
    assert!(!v.umschalten(FormatArt::IchUnsicher));
    assert!(!v.pruefer);
    let mut nur = Vermerk {
        pruefer: true,
        nur_pruefer: true,
        falsch: false,
    };
    assert!(
        nur.umschalten(FormatArt::IchUnsicher),
        "nur der Prüfer: Stelle weg"
    );
    // „falsch gelesen“ (`pruefen.html:2063-2073`)
    let mut f = Vermerk::default();
    assert!(!f.umschalten(FormatArt::Falsch));
    assert!(f.falsch);
    assert!(!f.umschalten(FormatArt::Falsch));
    assert!(!f.falsch);
    let mut nur_falsch = Vermerk {
        pruefer: false,
        nur_pruefer: true,
        falsch: true,
    };
    assert!(nur_falsch.umschalten(FormatArt::Falsch));
    assert!(!nur_falsch.falsch);
    // andere Knöpfe ändern keinen Vermerk
    let mut x = Vermerk::default();
    assert!(!x.umschalten(FormatArt::Rot));
    assert_eq!(x, Vermerk::default());
}

// ---------- Fix-Runde 1 (R23, R25) ----------

#[test]
fn vermerk_start_bleibt_beim_umschalten() {
    assert_eq!(
        m("[?Anna] x").stellen()[0].vermerk_start,
        Vermerk::default()
    );
    let start = Vermerk {
        pruefer: true,
        ..Vermerk::default()
    };
    let mut a = geladen("[?Anna] x", json!([{"stelle": "[?Anna]", "pruefer": true}]));
    assert_eq!(a.stellen()[0].vermerk_start, start);
    assert_eq!(a.stellen()[0].vermerk, start);
    assert!(a.umschalten(1, 1, FormatArt::Falsch));
    assert_eq!(a.stellen()[0].vermerk_start, start);
    assert!(a.stellen()[0].vermerk.falsch);
    // Weiterschreiben in einer geleerten Stelle trägt den Anfangs-Vermerk mit
    assert!(a.loeschen(0, 4));
    assert!(a.einfuegen(0, "Berta"));
    assert_eq!(a.zu_auszeichnung(), "[?Berta] x");
    assert_eq!(a.stellen()[0].vermerk_start, start);
    assert_eq!(a.stellen()[0].herkunft, Some(0));
}

#[test]
fn ks_linker_teil_behaelt_herkunft() {
    let mut a = geladen(
        "[?x] [?Anna Kind]",
        json!([{"stelle": "[?x]"}, {"stelle": "[?Anna Kind]", "pruefer": true}]),
    );
    let pruefer = Vermerk {
        pruefer: true,
        ..Vermerk::default()
    };
    let i = idx(&a, "Anna");
    assert!(a.umschalten(i, i + 4, FormatArt::Kurzschrift));
    assert_eq!(a.zu_auszeichnung(), "[?x] ⟨?⟩ [?Kind]");
    let st = a.stellen();
    assert_eq!(st.len(), 2);
    assert_eq!(st[1].herkunft, Some(1));
    assert_eq!(st[1].vermerk, pruefer);
    assert_eq!(st[1].vermerk_start, pruefer);
    // rechter Teil bei nicht leerem linkem Teil bleibt neu (R22)
    let mut b = m("[?Anna Kind]");
    let i = idx(&b, "Kind");
    assert!(b.umschalten(i, i + 4, FormatArt::Kurzschrift));
    assert_eq!(b.stellen()[0].herkunft, Some(0));
}

// ---------- Schreibmarke im Text (Task 25a) ----------

/// Modellzeichen → Byte-Stelle in der Auszeichnung: vor den Klammern, die mit dem Zeichen
/// öffnen, hinter denen, die vorher schließen; in einer Stelle bleibt sie in ihr.
#[test]
fn index_zu_text_byte_vor_klammern() {
    let t = "Anna [?Muster] geb.";
    let modell = m(t);
    let i = idx(&modell, "Muster");
    assert_eq!(modell.index_zu_text_byte(i), t.find("[?").unwrap());
    let nach = idx(&modell, " geb.");
    assert_eq!(
        modell.index_zu_text_byte(nach),
        t.find("] geb.").unwrap() + 1
    );
    let innen = idx(&modell, "ster");
    assert_eq!(modell.index_zu_text_byte(innen), t.find("ster").unwrap());
    assert_eq!(modell.index_zu_text_byte(0), 0);
    assert_eq!(modell.index_zu_text_byte(modell.len()), t.len());
    assert_eq!(modell.index_zu_text_byte(999), t.len());
}

#[test]
fn auszeichnung_einfuegen_aus_der_zwischenablage() {
    // neue Stelle vor einer alten: die alte behält Herkunft und Vermerk
    let mut z = geladen(
        "a [?Mus]ter",
        json!([{"stelle": "[?Mus]", "pruefer": true}]),
    );
    assert!(z.auszeichnung_einfuegen(0, "[?X] _y_\t"));
    assert_eq!(z.zu_auszeichnung(), "[?X] _y_\ta [?Mus]ter");
    let st = z.stellen();
    assert_eq!(st.len(), 2);
    assert_eq!(st[0].herkunft, None);
    assert_eq!(st[0].vermerk, Vermerk::default());
    assert_eq!(st[1].herkunft, Some(0));
    assert!(st[1].vermerk.pruefer);
    // erbt wie Tippen das Format links davon, mit Leerraum vorn nicht aus der Stelle
    let mut z = m("_ab_ c");
    assert!(z.auszeichnung_einfuegen(1, "x[-y-]"));
    assert_eq!(z.zu_auszeichnung(), "_ax[-y-]b_ c");
    let mut z = m("[?ab] c");
    assert!(z.auszeichnung_einfuegen(2, " ⟨?⟩"));
    assert_eq!(z.zu_auszeichnung(), "[?ab] ⟨?⟩ c");
    // ein Tab erbt nichts
    let mut z = m("_ab_");
    assert!(z.auszeichnung_einfuegen(2, "\tc"));
    assert_eq!(z.zu_auszeichnung(), "_ab_\tc");
    // nicht darstellbar, leer oder verlustbehaftet: unverändert
    let mut z = m("_ab_ c");
    for t in ["", "[x", "∿", "_a__b_"] {
        assert!(!z.auszeichnung_einfuegen(1, t), "{t:?}");
        assert_eq!(z.zu_auszeichnung(), "_ab_ c");
    }
}

#[test]
fn teilstelle_nie_in_einer_stelle() {
    // reines Format: an der Stelle, ohne das überreichende Format
    let t = m("_abcd_ e").teilstelle(2);
    assert_eq!(t.pos, 2);
    assert_eq!(t.ohne_formate, "abcd e");
    assert_eq!(&t.ohne_formate[..t.byte], "ab");
    // Stelle, gelesene Kurzschrift, Überschrieben: vor die äußerste solche
    assert_eq!(m("a [?Muster] e").teilstelle(5).pos, 2);
    assert_eq!(m("a ⟨Mus⟩ e").teilstelle(3).pos, 2);
    assert_eq!(m("a [4→56] e").teilstelle(3).pos, 2);
    assert_eq!(m("_x [?ab] y_").teilstelle(3).pos, 2);
    assert_eq!(m("_x [?ab] y_").teilstelle(4).pos, 4);
    // im Format vor der Stelle: nur das Format fällt weg, die Stelle bleibt
    let t = m("_x [?a] yz_").teilstelle(5);
    assert_eq!(t.pos, 5);
    assert_eq!(t.ohne_formate, "x [?a] yz");
    assert_eq!(&t.ohne_formate[..t.byte], "x [?a] y");
    // an einer Grenze bleibt alles
    let t = m("_ab_ [-c-]").teilstelle(2);
    assert_eq!(
        (t.pos, t.ohne_formate.as_str(), t.byte),
        (2, "_ab_ [-c-]", 4)
    );
}

/// Task 25h: Tippen hinter einem Kurzschrift-Platzhalter der Spiegelseite (eine Stelle
/// `[?…]`, die nur als `∿` gezeigt wird) darf nie in die Stelle geraten – sonst stünde
/// das Getippte unsichtbar in der „Lesung“.
#[test]
fn einfuegen_aussen_erbt_keine_stelle() {
    let mut z = m("Anna [?Musterfrau]");
    let ende = z.len();
    assert!(z.einfuegen_aussen(ende, "x"));
    assert_eq!(z.zu_auszeichnung(), "Anna [?Musterfrau]x");
    // reine Formate erbt es wie Tippen
    let mut z = m("_ab_");
    assert!(z.einfuegen_aussen(2, "c"));
    assert_eq!(z.zu_auszeichnung(), "_abc_");
    // `⟨…⟩` am rechten Rand ebenso nicht
    let mut z = m("a ⟨Mus⟩");
    let ende = z.len();
    assert!(z.einfuegen_aussen(ende, "y"));
    assert_eq!(z.zu_auszeichnung(), "a ⟨Mus⟩y");
    // eine geleerte Stelle („anhängig“) wird nicht wiederbelebt
    let mut z = m("a [?b] c");
    let p = idx(&z, "b");
    assert!(z.loeschen(p, p + 1));
    assert!(z.einfuegen_aussen(p, "x"));
    assert_eq!(z.zu_auszeichnung(), "a x c");
    // leer: nichts
    assert!(!m("a").einfuegen_aussen(1, ""));
}
