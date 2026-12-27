//! Task 25e: Satz der Spiegelseite. Die Seiten sind erfunden.

use lesepult_kern::satz::{
    Breitenmass, SCHRIFT_MIN, Schaetzbreite, blatt_hoehe, setzen, text_lage,
};
use lesepult_kern::seite::Seite;
use serde_json::{Value, json};

fn seite(v: &Value) -> Seite {
    Seite::aus_bytes(v.to_string().as_bytes()).unwrap()
}

fn mass() -> Schaetzbreite {
    Schaetzbreite { verhaeltnis: 1.0 }
}

fn nah(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} != {b}");
}

#[test]
fn groesse_aus_zeilenabstand() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.10, "text": "a"},
        {"n": 2, "y": 0.15, "text": "b"},
        {"n": 3, "y": 0.20, "text": "c"}]}));
    let satz = setzen(&s, 1.0, &mass());
    nah(satz.felder[0].groesse, 0.62 * 0.05);
    nah(satz.zeilen[1].groesse, 0.62 * 0.05);
}

#[test]
fn teile_an_spalten() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.9, "text": "A\tB", "spalten": [0.1, 0.6]}]}));
    let t = &setzen(&s, 1.0, &mass()).zeilen[0].teile;
    assert_eq!(t.len(), 2);
    nah(t[0].x0, 0.1);
    nah(t[1].x0, 0.6);
    assert_eq!((t[0].von, t[0].bis, t[1].von, t[1].bis), (0, 1, 2, 3));
}

#[test]
fn teile_an_tabstopps() {
    let s = seite(&json!({"tabstopps": [0.5], "zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.9, "text": "A\tB", "spalten": [null, null]}]}));
    let t = &setzen(&s, 1.0, &mass()).zeilen[0].teile;
    nah(t[0].x0, 0.1);
    nah(t[1].x0, 0.5);
}

#[test]
fn teil_ohne_anfang_folgt_dem_vorigen() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.9, "text": "A\tB"}]}));
    let satz = setzen(&s, 1.0, &mass());
    let g = satz.zeilen[0].groesse;
    let t = &satz.zeilen[0].teile;
    nah(t[1].x0, t[0].x1 + 0.5 * g);
}

#[test]
fn skala_begrenzt() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.0, "x1": 0.6, "text": "Haus"},
        {"n": 2, "y": 0.2, "x0": 0.0, "x1": 0.6, "text": "Haus"}]}));
    let t = &setzen(&s, 1.0, &mass()).zeilen[0].teile[0];
    nah(t.skala, 1.0);
    assert!(t.x1 < 0.6);
    nah(t.x0, 0.0);
}

#[test]
fn skala_staucht_lange_zeile() {
    // Schrift 0,62 × 0,1 = 0,062; 10 × 0,47 em = 0,2914 breit; frei 0,25 → ≈ 0,858
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.0, "x1": 0.25, "text": "abcdeabcde"},
        {"n": 2, "y": 0.2, "x0": 0.0, "x1": 0.25, "text": "a"}]}));
    let t = &setzen(&s, 1.0, &mass()).zeilen[0].teile[0];
    assert!(t.skala >= 0.7 && t.skala < 1.0, "{}", t.skala);
    nah(t.x1, 0.25);
}

/// U2 (zu stark gedreht): Eine Zeile, die auf einem nicht quadratischen Foto genau 2°
/// steigt, deren Grundlinie aber an beiden Enden auf Schnörkel trifft, gibt 2° ± 0,2°;
/// das Seitenverhältnis ist eingerechnet.
#[test]
fn winkel_robust_und_im_seitenverhaeltnis() {
    let verhaeltnis = 0.7; // Breite / Höhe
    let steigung = 2f64.to_radians().tan();
    // y wächst in Fotohöhen, x in Fotobreiten: dy = dx · Breite/Höhe · tan(2°)
    let mut gl: Vec<Value> = (0..9)
        .map(|k| {
            let x = 0.1 + 0.1 * f64::from(k);
            json!([x, 0.3 + (x - 0.1) * verhaeltnis * steigung])
        })
        .collect();
    gl[0][1] = json!(0.3 - 0.02); // Oberlänge am Anfang
    gl[8][1] = json!(gl[8][1].as_f64().unwrap() + 0.03); // Schnörkel am Ende
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.3, "x0": 0.1, "x1": 0.9, "text": "Anna Maria Muster geb. Probe",
         "grundlinie": gl}]}));
    let m = Schaetzbreite { verhaeltnis };
    let w = setzen(&s, verhaeltnis, &m).zeilen[0].winkel.to_degrees();
    assert!((w - 2.0).abs() <= 0.2, "{w}°");
}

/// U2: höchstens ±8°; eine kurze Grundlinie (wenige Zeichen) nimmt den Winkel ihres
/// Feldes; von rechts nach links gezeichnet steht die Zeile nie auf dem Kopf (B 375).
#[test]
fn winkel_begrenzt_kurz_und_rueckwaerts() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.10, "x0": 0.1, "x1": 0.9, "text": "lange Zeile",
         "grundlinie": [[0.1, 0.10], [0.9, 0.12]]},
        {"n": 2, "y": 0.15, "x0": 0.1, "x1": 0.9, "text": "steil",
         "grundlinie": [[0.1, 0.10], [0.9, 0.40]]},
        {"n": 3, "y": 0.20, "x0": 0.1, "x1": 0.15, "text": "kurz",
         "grundlinie": [[0.1, 0.20], [0.11, 0.21]]},
        {"n": 4, "y": 0.25, "x0": 0.1, "x1": 0.9, "text": "rückwärts",
         "grundlinie": [[0.9, 0.27], [0.1, 0.25]]}]}));
    let z = setzen(&s, 1.0, &mass()).zeilen;
    let lang = (0.02f64).atan2(0.8);
    nah(z[0].winkel, lang);
    nah(z[1].winkel, 8f64.to_radians());
    // Median der verlässlichen Zeilen des Feldes (lang, 8°, rückwärts)
    assert!(z[2].winkel > 0.0 && z[2].winkel < 0.1, "{}", z[2].winkel);
    nah(z[3].winkel, lang);
}

/// B-I1: Zwei Zeilen mit einer Leerzeile dazwischen blähen die Schrift nicht auf; der
/// Abstand des Feldes bleibt nahe der Zeilenhöhe der Seite.
#[test]
fn groesse_ohne_aufblaehen() {
    let s = seite(&json!({
        "felder": [{"id": "f-aaaaaaaa", "kasten": [0.05, 0.05, 0.45, 0.6]},
                   {"id": "f-bbbbbbbb", "kasten": [0.55, 0.05, 0.95, 0.6]}],
        "zeilen": [
            {"n": 1, "y": 0.10, "x0": 0.06, "x1": 0.44, "text": "a", "feld": "f-aaaaaaaa"},
            {"n": 2, "y": 0.13, "x0": 0.06, "x1": 0.44, "text": "b", "feld": "f-aaaaaaaa"},
            {"n": 3, "y": 0.16, "x0": 0.06, "x1": 0.44, "text": "c", "feld": "f-aaaaaaaa"},
            {"n": 4, "y": 0.19, "x0": 0.06, "x1": 0.44, "text": "d", "feld": "f-aaaaaaaa"},
            {"n": 5, "y": 0.10, "x0": 0.56, "x1": 0.94, "text": "Kopf", "feld": "f-bbbbbbbb"},
            {"n": 6, "y": 0.40, "x0": 0.56, "x1": 0.94, "text": "Fuß", "feld": "f-bbbbbbbb"}]}));
    let satz = setzen(&s, 1.0, &mass());
    nah(satz.felder[0].groesse, 0.62 * 0.03);
    assert!(
        satz.felder[1].groesse <= 1.5 * 0.03 * 0.62 + 1e-9,
        "{}",
        satz.felder[1].groesse
    );
}

/// B-I1: Zeilen nebeneinander ohne Felder (eine gedachte) verschränken sich nicht: der
/// Abstand kommt je Zeile von der nächsten tieferen, die sie waagerecht überlappt.
#[test]
fn groesse_bei_zeilen_nebeneinander() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.100, "x0": 0.05, "x1": 0.45, "text": "a"},
        {"n": 2, "y": 0.115, "x0": 0.55, "x1": 0.95, "text": "b"},
        {"n": 3, "y": 0.130, "x0": 0.05, "x1": 0.45, "text": "c"},
        {"n": 4, "y": 0.145, "x0": 0.55, "x1": 0.95, "text": "d"},
        {"n": 5, "y": 0.160, "x0": 0.05, "x1": 0.45, "text": "e"},
        {"n": 6, "y": 0.175, "x0": 0.55, "x1": 0.95, "text": "f"}]}));
    let g = setzen(&s, 1.0, &mass()).felder[0].groesse;
    nah(g, 0.62 * 0.03);
}

/// R92: Passt eine Zeile auch bei 0,7 nicht, bleibt die Skala 0,7 und ihre Schrift wird
/// kleiner; sie endet nicht hinter ihrem Platz, solange 0,6 der Schrift dafür reichen.
#[test]
fn zu_lange_zeile_wird_kleiner() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.10, "x0": 0.0, "x1": 0.3, "text": "abcdeabcdeabcdeabcde"},
        {"n": 2, "y": 0.20, "x0": 0.0, "x1": 0.2, "text": "a"}]}));
    let satz = setzen(&s, 1.0, &mass());
    let z = &satz.zeilen[0];
    let t = &z.teile[0];
    assert!((0.7..0.71).contains(&t.skala), "{}", t.skala);
    assert!(
        t.groesse < satz.felder[0].groesse && t.groesse > SCHRIFT_MIN * z.groesse,
        "{} {}",
        t.groesse,
        satz.felder[0].groesse
    );
    assert!(t.x1 <= 0.3 + 1e-6, "{}", t.x1);
    assert_eq!(satz.zeilen[1].teile[0].groesse, satz.felder[0].groesse);
}

/// R104: Drei Spalten, die erste viel zu schmal: nur ihre Schrift wird kleiner (nie unter
/// 0,6), die anderen behalten die des Feldes und ihren Anfang.
#[test]
fn zu_schmale_spalte_verkleinert_nur_sich() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.10, "x0": 0.1, "x1": 0.9, "spalten": [0.1, 0.18, 0.6],
         "text": "abcdeabc\tAnna Muster\tHaus 12"},
        {"n": 2, "y": 0.15, "x0": 0.1, "x1": 0.9, "text": "a"}]}));
    let satz = setzen(&s, 1.0, &mass());
    let g = satz.felder[0].groesse;
    let t = &satz.zeilen[0].teile;
    assert!(t[0].groesse < g && t[0].groesse >= 0.6 * g - 1e-12, "{t:?}");
    nah(t[1].groesse, g);
    nah(t[2].groesse, g);
    nah(t[1].x0, 0.18);
    nah(t[2].x0, 0.6);
    kein_ueberlapp(t);
}

/// R104: Auch bei 0,6 zu breit: der Lauf nutzt den Platz bis zum nächsten Text; reicht er
/// darüber hinaus, rückt der nächste (ohne kleiner zu werden), der übernächste bleibt.
#[test]
fn viel_zu_breiter_lauf_schiebt_den_naechsten() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.10, "x0": 0.1, "x1": 0.9, "spalten": [0.1, 0.13, 0.6],
         "text": "abcdeabcdeabcde\tAnna\tHaus"},
        {"n": 2, "y": 0.15, "x0": 0.1, "x1": 0.9, "text": "a"}]}));
    let satz = setzen(&s, 1.0, &mass());
    let g = satz.felder[0].groesse;
    let t = &satz.zeilen[0].teile;
    nah(t[0].groesse, 0.6 * g);
    assert!(t[1].x0 > 0.13);
    nah(t[1].groesse, g);
    nah(t[2].groesse, g);
    nah(t[2].x0, 0.6);
    kein_ueberlapp(t);
}

/// R104: Der letzte Lauf darf über sein Ende bis zum Rand der Seite, nie darüber.
#[test]
fn letzter_lauf_bis_zum_seitenrand() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.10, "x0": 0.7, "x1": 0.75, "text": "abcdeabcde"},
        {"n": 2, "y": 0.15, "x0": 0.1, "x1": 0.9, "text": "a"},
        {"n": 3, "y": 0.20, "x0": 0.9, "x1": 0.95,
         "text": "abcdeabcdeabcdeabcdeabcde"}]}));
    let satz = setzen(&s, 1.0, &mass());
    let g = satz.felder[0].groesse;
    let t = &satz.zeilen[0].teile[0];
    assert!(t.x1 > 0.75 && t.x1 < 1.0, "{t:?}");
    nah(t.skala, 0.7);
    nah(t.groesse, 0.6 * g);
    let t = &satz.zeilen[2].teile[0];
    assert!(t.x1 <= 1.0 && t.skala < 0.7, "{t:?}");
}

/// R104: Anfänge, die nicht aufsteigen (Messfehler), machen nichts winzig.
#[test]
fn verdrehte_spalten_bleiben_lesbar() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.10, "x0": 0.1, "x1": 0.9, "spalten": [0.3, 0.2, 0.6],
         "text": "Anna\tMaria\tHaus"},
        {"n": 2, "y": 0.15, "x0": 0.1, "x1": 0.9, "text": "a"}]}));
    let satz = setzen(&s, 1.0, &mass());
    let g = satz.felder[0].groesse;
    let t = &satz.zeilen[0].teile;
    assert!(t.iter().all(|t| t.groesse >= 0.6 * g - 1e-12), "{t:?}");
    nah(t[1].groesse, g);
    nah(t[2].groesse, g);
    kein_ueberlapp(t);
}

#[test]
fn ohne_lage_unter_vorgaenger() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.10, "x0": 0.2, "x1": 0.8, "text": "a"},
        {"n": 2, "y": 0.20, "x0": 0.2, "x1": 0.8, "text": "b"},
        {"n": 3, "text": "c"}]}));
    let z = &setzen(&s, 1.0, &mass()).zeilen[2];
    assert!(z.ohne_lage);
    nah(z.y, 0.30);
    nah(z.winkel, 0.0);
    nah(z.teile[0].x0, 0.0);
}

#[test]
fn ohne_lage_ganz_oben() {
    let s = seite(
        &json!({"felder": [{"id": "f-aaaaaaaa", "kasten": [0.1, 0.2, 0.9, 0.8]}],
        "zeilen": [{"n": 1, "text": "c", "feld": "f-aaaaaaaa"}]}),
    );
    let satz = setzen(&s, 1.0, &mass());
    let z = &satz.zeilen[0];
    assert!(z.ohne_lage);
    assert!(z.y > 0.2 && z.y < 0.2 + 0.1, "{}", z.y);
    nah(z.teile[0].x0, 0.1);
}

#[test]
fn quelltext_zeile_markiert() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "text": "[?a [-b]"},
        {"n": 2, "y": 0.2, "text": "gut"}]}));
    let satz = setzen(&s, 1.0, &mass());
    assert!(satz.zeilen[0].quelltext);
    assert!(!satz.zeilen[1].quelltext);
}

#[test]
fn leere_seite_kein_absturz() {
    let s = seite(&json!({"zeilen": []}));
    let satz = setzen(&s, 1.0, &mass());
    assert!(satz.zeilen.is_empty());
    assert_eq!(satz.felder.len(), 1);
    assert!(mass().breite("", 0.1) == 0.0);
}

fn teile(v: Value) -> (Vec<lesepult_kern::satz::TeilSatz>, f64) {
    let s = seite(&v);
    let z = setzen(&s, 1.0, &mass()).zeilen.remove(0);
    (z.teile, z.groesse)
}

fn kein_ueberlapp(t: &[lesepult_kern::satz::TeilSatz]) {
    for w in t.windows(2) {
        assert!(w[1].x0 >= w[0].x1, "{w:?}");
    }
}

#[test]
fn run_ohne_spalten_bleibt_in_der_zeile() {
    let (t, _) = teile(json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.33, "text": "Anna Muster\t12"},
        {"n": 2, "y": 0.15, "x0": 0.1, "x1": 0.33, "text": "x"}]}));
    kein_ueberlapp(&t);
    assert!(t[1].x1 <= 0.33 + 1e-9, "{t:?}");
    nah(t[0].x0, 0.1);
}

#[test]
fn run_nach_tabstopp_bleibt_in_der_zeile() {
    let (t, _) = teile(json!({"tabstopps": [0.5], "zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.9, "text": "A\tBBBB\tC"}]}));
    kein_ueberlapp(&t);
    nah(t[1].x0, 0.5);
    assert!(t[2].x1 <= 0.9 + 1e-9, "{t:?}");
}

#[test]
fn unbekannter_teil_zwischen_bekannten_ueberlappt_nicht() {
    let (t, _) = teile(json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.9, "text": "AAAA\tBBBB\tC",
         "spalten": [0.1, null, 0.6]}]}));
    kein_ueberlapp(&t);
    nah(t[2].x0, 0.6);
}

#[test]
fn mehr_tabs_als_stopps_folgen_einander() {
    let (t, g) = teile(json!({"tabstopps": [0.3], "zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.9, "text": "A\tB\tC\tD"}]}));
    kein_ueberlapp(&t);
    nah(t[1].x0, 0.3);
    assert!(t[2].x0 >= t[1].x1 + 0.5 * g * t[1].skala - 1e-9, "{t:?}");
    assert!(t[3].x0 >= t[2].x1 + 0.5 * g * t[2].skala - 1e-9, "{t:?}");
}

#[test]
fn gestreckter_run_mit_skala_zwischen_1_und_1_4() {
    // natuerlich 6 x 0,47 x 0,062 = 0,17484 + Luecke 0,031 + 0,02914 = 0,23498; frei 0,3
    let (t, _) = teile(json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.0, "x1": 0.3, "text": "abcdef\tabc"},
        {"n": 2, "y": 0.2, "x0": 0.0, "x1": 0.3, "text": "x"}]}));
    assert!(t[0].skala > 1.0 && t[0].skala <= 1.4, "{t:?}");
    nah(t[0].skala, t[1].skala);
    nah(t[1].x1, 0.3);
    kein_ueberlapp(&t);
}

/// Task 25g: Eine Kurzschrift-Stelle steht auf der Spiegelseite nur als `∿`; gemessen
/// wird darum `∿`, nie die Lesung der Maschine darin.
#[test]
fn kurzschrift_stelle_als_platzhalter_gemessen() {
    struct Zeigt(std::cell::RefCell<Vec<String>>);
    impl Breitenmass for Zeigt {
        fn breite(&self, text: &str, _g: f64) -> f64 {
            self.0.borrow_mut().push(text.to_owned());
            text.chars().count() as f64 * 0.01
        }
    }
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.9, "text": "Anna [?Musterfrau] Bauer",
         "unsicher": [{"stelle": "[?Musterfrau]", "kurzschrift": true}]}]}));
    let m = Zeigt(Default::default());
    let satz = setzen(&s, 1.0, &m);
    assert_eq!(*m.0.borrow(), vec!["Anna ∿ Bauer".to_string()]);
    // Die Stellen bleiben Modellzeichen der ganzen Zeile.
    assert_eq!(satz.zeilen[0].teile[0].bis, 21);
    assert_eq!(
        lesepult_kern::satz::kurzschrift_bereiche(s.zeile(0).unwrap()),
        vec![5..15]
    );
}

/// Task 25g, Fix-Runde 1: Auch in Quelltext-Zeilen (Modell lehnt ab) wird eine
/// Kurzschrift-Stelle nur als `∿` gemessen, ebenso `⟨…⟩`; die Stellen bleiben rohe Zeichen.
#[test]
fn kurzschrift_in_quelltext_zeile_als_platzhalter() {
    struct Zeigt(std::cell::RefCell<Vec<String>>);
    impl Breitenmass for Zeigt {
        fn breite(&self, text: &str, _g: f64) -> f64 {
            self.0.borrow_mut().push(text.to_owned());
            text.chars().count() as f64 * 0.01
        }
    }
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.9, "text": "Anna [?Musterfrau] [?a ⟨Musterb⟩",
         "unsicher": [{"stelle": "[?Musterfrau]", "kurzschrift": true}]}]}));
    let m = Zeigt(Default::default());
    let satz = setzen(&s, 1.0, &m);
    assert!(satz.zeilen[0].quelltext);
    assert_eq!(*m.0.borrow(), vec!["Anna [?∿] [?a ⟨∿⟩".to_string()]);
    assert_eq!(satz.zeilen[0].teile[0].bis, 32, "rohe Zeichen");
    assert_eq!(
        lesepult_kern::satz::kurzschrift_bereiche(s.zeile(0).unwrap()),
        vec![7..17, 24..31]
    );
}

/// Task 25g: Der Satz nennt den waagerechten Bereich der Zeile (für die Schreiblinie).
#[test]
fn zeile_kennt_ihren_bereich() {
    let s = seite(
        &json!({"felder": [{"id": "f-1", "kasten": [0.05, 0.05, 0.95, 0.5]}],
        "zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.2, "x1": 0.7, "text": "", "feld": "f-1"},
        {"n": 2, "text": "ohne Lage", "feld": "f-1"}]}),
    );
    let satz = setzen(&s, 1.0, &mass());
    nah(satz.zeilen[0].x0, 0.2);
    nah(satz.zeilen[0].x1, 0.7);
    nah(satz.zeilen[1].x0, 0.05);
    nah(satz.zeilen[1].x1, 0.95);
}

// ---------- Task 25p: Zeilen stehen, wo sie im Foto stehen (R106) ----------

/// Seite aus Zeilen über die ganze Breite mit Grundlinien der Winkel `grad` (Seitenverhältnis 1).
fn schraege_seite(grad: &[f64]) -> Seite {
    let zeilen: Vec<Value> = grad
        .iter()
        .enumerate()
        .map(|(i, g)| {
            let y = 0.1 + 0.08 * i as f64;
            let d = 0.4 * g.to_radians().tan();
            json!({"n": i + 1, "y": y, "x0": 0.1, "x1": 0.9, "text": "Anna Muster und Georg Probe",
                "grundlinie": [[0.1, y - d], [0.9, y + d]]})
        })
        .collect();
    seite(&json!({"zeilen": zeilen}))
}

fn grade(s: &Seite) -> Vec<f64> {
    setzen(s, 1.0, &mass())
        .zeilen
        .iter()
        .map(|z| z.winkel.to_degrees())
        .collect()
}

/// R106 A: Weicht eine Zeile mehr als 2° von ihren Nachbarn ab, gilt deren Median.
#[test]
fn winkel_ausreisser_nimmt_nachbarn() {
    for (i, w) in grade(&schraege_seite(&[1.0, 1.0, 7.0, 1.0, 1.0, 1.0]))
        .into_iter()
        .enumerate()
    {
        assert!((w - 1.0).abs() < 1e-6, "Zeile {i}: {w}");
    }
    // unter 2° bleibt der eigene Winkel
    let w = grade(&schraege_seite(&[1.0, 1.0, 2.9, 1.0, 1.0, 1.0]));
    assert!((w[2] - 2.9).abs() < 1e-6, "{w:?}");
}

/// R106 A: Eine einheitlich schräge Seite bleibt schräg; ±8° bleibt die Grenze.
#[test]
fn einheitlich_schraege_seite_bleibt() {
    for w in grade(&schraege_seite(&[6.0; 6])) {
        assert!((w - 6.0).abs() < 1e-6, "{w}");
    }
    for w in grade(&schraege_seite(&[12.0; 6])) {
        assert!((w - 8.0).abs() < 1e-6, "{w}");
    }
}

/// R106 A: Mit weniger als drei Nachbarn gilt der eigene Winkel wie bisher.
#[test]
fn zwei_zeilen_bleiben_wie_sie_sind() {
    let w = grade(&schraege_seite(&[0.0, 6.0]));
    assert!(w[0].abs() < 1e-6 && (w[1] - 6.0).abs() < 1e-6, "{w:?}");
    let w = grade(&schraege_seite(&[0.0, 6.0, 0.0]));
    assert!((w[1] - 6.0).abs() < 1e-6, "{w:?}");
}

/// R106 A: Zeilen des eigenen Feldes gehen vor; ein schräg geschriebener Zettel neben
/// geradem Text behält seine Schräge.
#[test]
fn winkel_nachbarn_aus_dem_eigenen_feld() {
    let mut zeilen = Vec::new();
    for i in 0..5 {
        let y = 0.1 + 0.08 * f64::from(i);
        let d = 0.15 * 6f64.to_radians().tan();
        zeilen.push(
            json!({"n": 2 * i + 1, "y": y, "x0": 0.05, "x1": 0.45, "text": "gerade Zeile",
            "feld": "f-aaaaaaaa", "grundlinie": [[0.05, y], [0.45, y]]}),
        );
        zeilen.push(
            json!({"n": 2 * i + 2, "y": y, "x0": 0.6, "x1": 0.9, "text": "Zettel",
            "feld": "f-bbbbbbbb", "grundlinie": [[0.6, y - d], [0.9, y + d]]}),
        );
    }
    let s = seite(&json!({
        "felder": [{"id": "f-aaaaaaaa", "kasten": [0.05, 0.05, 0.45, 0.6]},
                   {"id": "f-bbbbbbbb", "kasten": [0.55, 0.05, 0.95, 0.6]}],
        "zeilen": zeilen}));
    for (i, w) in grade(&s).into_iter().enumerate() {
        let soll = if i % 2 == 0 { 0.0 } else { 6.0 };
        assert!((w - soll).abs() < 1e-6, "Zeile {i}: {w}");
    }
}

/// R106 B: Ohne `x0`/`x1` dreht die Zeile um die Mitte ihrer Grundlinie, sonst um ihre
/// eigene Mitte.
#[test]
fn drehpunkt_mitte_der_grundlinie() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.10, "text": "Anna Muster", "grundlinie": [[0.6, 0.10], [0.7, 0.10], [0.9, 0.11]]},
        {"n": 2, "y": 0.20, "x0": 0.2, "x1": 0.6, "text": "Anna", "grundlinie": [[0.6, 0.2], [0.9, 0.21]]},
        {"n": 3, "y": 0.30, "text": "ohne Grundlinie"}]}));
    let z = setzen(&s, 1.0, &mass()).zeilen;
    nah(z[0].drehpunkt, 0.75);
    nah(z[1].drehpunkt, 0.4);
    nah(z[2].drehpunkt, 0.5);
}

/// R106 C: Zwei Zeilen dichter als sonst im Feld: beide höchstens Abstand / 0,84; die
/// anderen behalten die Schrift des Feldes.
#[test]
fn enge_zeilen_kleinere_schrift() {
    let ys = [0.10, 0.15, 0.20, 0.22, 0.27, 0.32];
    let zeilen: Vec<Value> = ys
        .iter()
        .enumerate()
        .map(|(i, y)| json!({"n": i + 1, "y": y, "x0": 0.1, "x1": 0.9, "text": "Anna Muster"}))
        .collect();
    let satz = setzen(&seite(&json!({"zeilen": zeilen})), 1.0, &mass());
    let g = satz.felder[0].groesse;
    nah(g, 0.62 * 0.05);
    for (i, z) in satz.zeilen.iter().enumerate() {
        // in Stufen von 0,05 der Schrift des Feldes: 0,02 / 0,84 = 0,768 g → 0,75 g
        let soll = if i == 2 || i == 3 { 0.75 * g } else { g };
        nah(z.teile[0].groesse, soll);
        if i == 2 || i == 3 {
            assert!(z.teile[0].groesse <= 0.02 / 0.84);
        }
        nah(z.groesse, g);
        nah(z.y, ys[i]);
    }
}

/// R106 C: Zeilen dicht untereinander, aber nebeneinander (waagerecht ohne Überdeckung),
/// verkleinern einander nicht.
#[test]
fn nebeneinander_verkleinert_nicht() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.10, "x0": 0.05, "x1": 0.45, "text": "links"},
        {"n": 2, "y": 0.11, "x0": 0.55, "x1": 0.95, "text": "rechts"},
        {"n": 3, "y": 0.15, "x0": 0.05, "x1": 0.45, "text": "links"},
        {"n": 4, "y": 0.16, "x0": 0.55, "x1": 0.95, "text": "rechts"}]}));
    let satz = setzen(&s, 1.0, &mass());
    for z in &satz.zeilen {
        nah(z.teile[0].groesse, z.groesse);
    }
}

/// R106 C: Eine Einfügung fast auf gleicher Höhe drückt die Schrift nie unter 0,6; auch
/// zusammen mit einem zu schmalen Platz (R104) nicht.
#[test]
fn einfuegung_nicht_unter_grenze() {
    let s = seite(&json!({"zeilen": [
        {"n": 1, "y": 0.10, "x0": 0.1, "x1": 0.9, "text": "Anna Muster und Georg Probe"},
        {"n": 2, "y": 0.15, "x0": 0.1, "x1": 0.9, "text": "Anna Muster und Georg Probe"},
        {"n": 3, "y": 0.152, "x0": 0.2, "x1": 0.25, "text": "eingefügt und lang"},
        {"n": 4, "y": 0.20, "x0": 0.1, "x1": 0.9, "text": "Anna Muster und Georg Probe"}]}));
    let satz = setzen(&s, 1.0, &mass());
    let g = satz.felder[0].groesse;
    nah(satz.zeilen[1].teile[0].groesse, SCHRIFT_MIN * g);
    nah(satz.zeilen[2].teile[0].groesse, SCHRIFT_MIN * g);
    nah(satz.zeilen[3].teile[0].groesse, g);
}

/// R106 D: Leere Teile vor dem ersten Text ohne bekannte Spalte nehmen keinen Platz ein:
/// der Text beginnt bei `x0`. Sie stehen dicht davor, jeder an seiner Stelle.
#[test]
fn leere_teile_vor_text_ohne_platz() {
    let (t, g) = teile(json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.4, "x1": 0.9, "text": "\t\t\tAnna\t\tMuster"}]}));
    assert_eq!(t.len(), 6);
    nah(t[3].x0, 0.4);
    nah(t[3].groesse, g);
    for k in 0..3 {
        assert!(t[k].x0 < t[k + 1].x0, "{t:?}");
        assert!(t[k].x1 <= 0.4 && t[k].x0 > 0.4 - g, "dicht davor: {t:?}");
    }
    // leere Teile hinter dem ersten Text behalten ihre Lücke
    assert!(
        t[5].x0 >= t[3].x1 + 2.0 * 0.5 * g * t[3].skala - 1e-9,
        "{t:?}"
    );
    // am linken Rand nie außerhalb der Seite
    let (t, _) = teile(json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.0, "x1": 0.9, "text": "\t\tAnna"}]}));
    assert!(t.iter().all(|t| t.x0 >= 0.0), "{t:?}");
    nah(t[2].x0, 0.0);
    // nur Leerzeichen zählt als leer
    let (t, _) = teile(json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.4, "x1": 0.9, "text": "  \tAnna"}]}));
    nah(t[1].x0, 0.4);
    assert!(t[0].x1 <= 0.4 + 1e-9, "{t:?}");
}

/// R107 (zu R106 D): Der erste Teil mit Text beginnt immer bei `x0`, auch wenn für ihn oder
/// für leere Teile davor eine Spalte weiter rechts bekannt ist; die bekannte Spalte eines
/// leeren Teils stellt nur diesen Teil. Ohne `x0` bleibt die Zeile, wie sie war.
#[test]
fn leere_teile_mit_bekannter_spalte_behalten_platz() {
    let (t, g) = teile(json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.6, "x1": 0.9, "text": "\t\tAnna", "spalten": [0.1, 0.3, 0.6]}]}));
    nah(t[0].x0, 0.1);
    nah(t[1].x0, 0.3);
    nah(t[2].x0, 0.6);
    nah(t[2].groesse, g);
    let (t, _) = teile(json!({"tabstopps": [0.3, 0.6], "zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.6, "x1": 0.9, "text": "\t\tAnna"}]}));
    assert!(t[0].x0 < 0.3, "{t:?}");
    nah(t[1].x0, 0.3);
    nah(t[2].x0, 0.6);
    let (t, g) = teile(json!({"zeilen": [{"n": 1, "y": 0.1, "text": "\t\tAnna"}]}));
    nah(t[2].x0, 2.0 * 0.5 * g);
}

/// R107: So schreibt die Felderkennung `spalten` (die ersten Teile bekannt, der Rest `null`):
/// Der Text rückt nicht hinter die Spalte eines leeren Teils.
#[test]
fn text_beginnt_bei_x0_trotz_spalten_leerer_teile() {
    for (seite, erster, x0) in [
        (
            json!({"zeilen": [{"n": 1, "y": 0.1, "x0": 0.4, "x1": 0.95,
                "text": "\t\t\tAnna Muster\t12", "spalten": [0.4, 0.8, null, null, null]}]}),
            3,
            0.4,
        ),
        (
            json!({"tabstopps": [0.3], "zeilen": [
                {"n": 1, "y": 0.1, "x0": 0.6, "x1": 0.95, "text": "\t\t\tAnna"}]}),
            3,
            0.6,
        ),
        (
            json!({"zeilen": [{"n": 1, "y": 0.1, "x0": 0.4, "x1": 0.95,
                "text": "\tAnna\t12", "spalten": [0.4, 0.7, null]}]}),
            1,
            0.4,
        ),
    ] {
        let (t, g) = teile(seite);
        nah(t[erster].x0, x0);
        nah(t[erster].groesse, g);
        assert!(t.windows(2).all(|w| w[0].x0 < w[1].x0), "{t:?}");
        assert!(t[..erster].iter().all(|t| t.x1 <= x0), "{t:?}");
        kein_ueberlapp(&t);
    }
}

/// R106 E (N1): Der freie Platz hinter `x1` endet vor dem Text einer anderen Zeile auf
/// gleicher Höhe, auch in einem anderen Feld; steht sie tiefer, zählt sie nicht.
#[test]
fn letzte_spalte_endet_vor_nachbarfeld() {
    let s = |y: f64| {
        seite(&json!({
            "felder": [{"id": "f-aaaaaaaa", "kasten": [0.05, 0.05, 0.45, 0.6]},
                       {"id": "f-bbbbbbbb", "kasten": [0.55, 0.05, 0.95, 0.6]}],
            "zeilen": [
                {"n": 1, "y": 0.10, "x0": 0.1, "x1": 0.4, "spalten": [0.1, 0.38], "feld": "f-aaaaaaaa",
                 "text": "Anna\tabcdeabcdeabcdeabcdeabcdeabcdeabcdeabcdeabcde"},
                {"n": 2, "y": 0.15, "x0": 0.1, "x1": 0.4, "text": "a", "feld": "f-aaaaaaaa"},
                {"n": 3, "y": y, "x0": 0.6, "x1": 0.9, "text": "Nachbar", "feld": "f-bbbbbbbb"}]}))
    };
    let m = mass();
    let t = setzen(&s(0.101), 1.0, &m).zeilen[0].teile[1].clone();
    assert!(t.x1 <= 0.6 && t.x1 > 0.5, "{t:?}");
    nah(t.x0, 0.38);
    let t = setzen(&s(0.3), 1.0, &m).zeilen[0].teile[1].clone();
    assert!(t.x1 > 0.6, "ohne Nachbar der freie Platz: {t:?}");
}

/// R106 E (N2): Beginnt ein Teil rechts von `x1` und ist dort Platz, behält er seine
/// Schrift und Breite. (N3) Kein Teil ragt über den Seitenrand.
#[test]
fn teil_rechts_von_x1_behaelt_schrift() {
    let (t, g) = teile(json!({"zeilen": [
        {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.4, "spalten": [0.1, 0.5], "text": "Anna\tMuster"}]}));
    nah(t[1].x0, 0.5);
    nah(t[1].groesse, g);
    nah(t[1].skala, 1.0);
    for (x, text) in [
        (0.5, "abcdeabcdeabcdeabcdeabcdeabcdeabcdeabcdeabcde"),
        (0.97, "abcdeabcde"),
        (1.02, "abcdeabcde"),
    ] {
        let (t, g) = teile(json!({"zeilen": [
            {"n": 1, "y": 0.1, "x0": 0.1, "x1": 0.4, "spalten": [0.1, x], "text": format!("Anna\t{text}")}]}));
        assert!(t.iter().all(|t| t.x1 <= 1.0 + 1e-9 && t.x0 < 1.0), "{t:?}");
        assert!(t[1].groesse >= SCHRIFT_MIN * g - 1e-12, "{t:?}");
        assert!(t[1].x1 > t[1].x0, "{t:?}");
        kein_ueberlapp(&t);
    }
}

/// Zeilen eines Feldes `feld` (oder einer Seitenhälfte) mit dem Winkel `grad`.
fn schraege_zeilen(anzahl: usize, grad: f64, (x0, x1): (f64, f64), mehr: &Value) -> Vec<Value> {
    (0..anzahl)
        .map(|i| {
            let y = 0.1 + 0.08 * i as f64;
            let d = (x1 - x0) / 2.0 * grad.to_radians().tan();
            let mut z = json!({"n": 1, "y": y, "x0": x0, "x1": x1, "text": "Anna Muster",
                "grundlinie": [[x0, y - d], [x1, y + d]]});
            for (k, v) in mehr.as_object().unwrap() {
                z[k] = v.clone();
            }
            z
        })
        .collect()
}

/// R107 (zu R106 A): Nachbarn kommen nur aus demselben Feld; ein kurzer schräger Zettel
/// (unter 4 Zeilen) neben geradem Text behält seine Winkel.
#[test]
fn kurzes_schraeges_feld_behaelt_winkel() {
    for n in 1..=4 {
        let mut zeilen = schraege_zeilen(6, 0.0, (0.05, 0.45), &json!({"feld": "f-aaaaaaaa"}));
        zeilen.extend(schraege_zeilen(
            n,
            6.0,
            (0.55, 0.95),
            &json!({"feld": "f-bbbbbbbb"}),
        ));
        let s = seite(&json!({
            "felder": [{"id": "f-aaaaaaaa", "kasten": [0.05, 0.05, 0.45, 0.6]},
                       {"id": "f-bbbbbbbb", "kasten": [0.55, 0.05, 0.95, 0.6]}],
            "zeilen": zeilen}));
        let w = grade(&s);
        assert!(w[..6].iter().all(|w| w.abs() < 1e-6), "{n}: {w:?}");
        assert!(w[6..].iter().all(|w| (w - 6.0).abs() < 1e-6), "{n}: {w:?}");
    }
}

/// R107: Bei einer Doppelseite gelten Nachbarn nur aus derselben Hälfte, auch wenn ein Feld
/// über beide reicht.
#[test]
fn doppelseite_haelften_getrennt() {
    for n in 1..=5 {
        for feld in [false, true] {
            let mehr = |t: &str| {
                if feld {
                    json!({"seite_teil": t, "feld": "f-aaaaaaaa"})
                } else {
                    json!({"seite_teil": t})
                }
            };
            let mut zeilen = schraege_zeilen(6, -3.0, (0.05, 0.45), &mehr("links"));
            zeilen.extend(schraege_zeilen(n, 3.0, (0.55, 0.95), &mehr("rechts")));
            let mut v = json!({"zeilen": zeilen});
            if feld {
                v["felder"] = json!([{"id": "f-aaaaaaaa", "kasten": [0.0, 0.0, 1.0, 1.0]}]);
            }
            let w = grade(&seite(&v));
            assert!(w[..6].iter().all(|w| (w + 3.0).abs() < 1e-6), "{n}: {w:?}");
            assert!(w[6..].iter().all(|w| (w - 3.0).abs() < 1e-6), "{n}: {w:?}");
        }
    }
}

/// Review M2: Die Schrift enger Zeilen ändert sich in Stufen, nicht mit jedem kleinen
/// Unterschied im Abstand.
#[test]
fn enge_schrift_in_stufen() {
    let anteil = |d: f64| {
        let zeilen: Vec<Value> = [0.10, 0.15, 0.20, 0.20 + d, 0.27, 0.32]
            .iter()
            .enumerate()
            .map(|(i, y)| json!({"n": i + 1, "y": y, "x0": 0.1, "x1": 0.9, "text": "Anna"}))
            .collect();
        let z = setzen(&seite(&json!({"zeilen": zeilen})), 1.0, &mass())
            .zeilen
            .remove(2);
        z.teile[0].groesse / z.groesse
    };
    nah(anteil(0.0200), 0.75);
    nah(anteil(0.0202), 0.75);
}

/// R108 (M4): Eine bekannte Spalte, die nicht rechts vom Textanfang liegt, gilt für die
/// Teile dahinter nicht; der erste Text behält Schrift und Breite, der nächste folgt ihm.
#[test]
fn spalte_links_vom_textanfang_zaehlt_nicht() {
    for v in [
        json!({"tabstopps": [0.3, 0.5, 0.8], "zeilen": [
            {"n": 1, "y": 0.1, "x0": 0.6, "x1": 0.95, "text": "\tAnna\tMuster\t12"}]}),
        json!({"zeilen": [{"n": 1, "y": 0.1, "x0": 0.6, "x1": 0.95,
            "text": "\tAnna\tMuster\t12", "spalten": [0.1, 0.3, 0.6, 0.8]}]}),
    ] {
        let (t, g) = teile(v);
        nah(t[1].x0, 0.6);
        nah(t[1].groesse, g);
        assert!(t[1].skala >= 1.0, "{t:?}");
        nah(t[2].x0, t[1].x1 + 0.5 * g * t[1].skala);
        nah(t[2].groesse, g);
        nah(t[3].x0, 0.8);
        kein_ueberlapp(&t);
    }
}

/// Eine Seite ohne Foto und ohne Lagen: Die Zeilen stehen untereinander, alle passen auf das
/// Blatt (es wächst mit), und [`text_lage`] nennt dieselbe Höhe wie der Satz.
#[test]
fn reiner_text_passt_ganz_auf_das_blatt() {
    let mit = |n: usize| {
        let z: Vec<Value> = (1..=n).map(|i| json!({"n": i, "text": "Anna"})).collect();
        seite(&json!({"zeilen": z}))
    };
    assert_eq!(blatt_hoehe(&mit(3)), blatt_hoehe(&mit(0)));
    let mut abstand = Vec::new();
    for n in [3, 200] {
        let s = mit(n);
        let h = blatt_hoehe(&s);
        let satz = setzen(&s, 1.0 / h, &mass());
        for (i, z) in satz.zeilen.iter().enumerate() {
            nah(z.y, text_lage(&s, i).unwrap());
        }
        let letzte = satz.zeilen.last().unwrap();
        assert!(letzte.y + letzte.groesse < 1.0, "{}", letzte.y);
        abstand.push((satz.zeilen[1].y - satz.zeilen[0].y) * h);
    }
    nah(abstand[0], abstand[1]);
    // Mit Foto oder mit einer Lage gilt das nicht.
    let mit_foto = seite(&json!({"bild": "a.jpg", "zeilen": [{"n": 1, "text": "a"}]}));
    let mit_lage = seite(&json!({"zeilen": [{"n": 1, "y": 0.1, "text": "a"}]}));
    assert_eq!(
        (text_lage(&mit_foto, 0), text_lage(&mit_lage, 0)),
        (None, None)
    );
}
