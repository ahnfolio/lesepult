//! Messprogramm: Wie schnell und wie gut erkennt dieser Rechner Gesprochenes?
//!
//! `lesepult-diktat-messen [--ja] [--modelle ORDNER]`
//!
//! Lädt das Sprachmodell nach Rückfrage, erkennt die eingebaute Probe und lässt dann Sätze
//! ins Mikrofon vorlesen. `--ja`: ohne Rückfragen und ohne Mikrofon (für die CI). Das
//! Ergebnis steht zusätzlich in `lesepult-diktat-messung.txt`; der Ton wird nicht abgelegt.

use std::fmt::Write as _;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use lesepult_diktat::aufnahme::{Aufnahme, pegel};
use lesepult_diktat::befehle::{Aktion, Befehle, Zustand, auswerten, klein_woerter};
use lesepult_diktat::erkennung::Erkenner;
use lesepult_diktat::modell::Fortschritt;
use lesepult_diktat::{modell, wav};

const PROBE: &[u8] = include_bytes!("../../tests/daten/probe-de.wav");
const PROBE_TEXT: &str =
    "Montag den dritten März. Heute war schönes Wetter, wir gingen nach Zellingen.";
const DATEI: &str = "lesepult-diktat-messung.txt";
const HILFE: &str = "Aufruf: lesepult-diktat-messen [--ja] [--modelle ORDNER]";

/// Zum Vorlesen: Befehle, Namen, altes Deutsch, Buchstabieren.
const SAETZE: &[&str] = &[
    "Montag Komma den dritten März Punkt",
    "Kaspar Müller Komma Häcker in Zellingen neue Zeile",
    "Johann Hößl aus Retzbach Komma ledig",
    "Anna Maria Klammer auf Witwe Klammer zu neue Zeile",
    "geboren den zwölften Mai achtzehnhundertsechs",
    "der Leumund ist gut Komma hat kein Vermögen Punkt",
    "Der Vater, die Mutter und das Kind, alle waren da.",
    "buchstabieren ha ö es es el fertig",
];
const NAMEN: &[&str] = &[
    "Kaspar",
    "Müller",
    "Häcker",
    "Zellingen",
    "Johann",
    "Hößl",
    "Retzbach",
    "Anna",
    "Maria",
    "Witwe",
    "Leumund",
    "Vermögen",
    "Amersbach",
    "Endres",
    "Himmelstadt",
    "Margaretha",
];

struct Auftrag {
    ohne_frage: bool,
    ablage: Option<PathBuf>,
}

fn auftrag(mut args: impl Iterator<Item = String>) -> Result<Auftrag, &'static str> {
    let mut a = Auftrag {
        ohne_frage: false,
        ablage: modell::ablage(),
    };
    while let Some(x) = args.next() {
        match x.as_str() {
            "--ja" => a.ohne_frage = true,
            "--modelle" => a.ablage = Some(args.next().ok_or(HILFE)?.into()),
            _ => return Err(HILFE),
        }
    }
    Ok(a)
}

fn urteil(sekunden: f64) -> &'static str {
    match sekunden {
        s if s < 1.5 => "gut",
        s if s < 3.0 => "geht",
        _ => "zu langsam",
    }
}

/// Eine Zeile auf die Konsole und in den Bericht.
fn zeile(bericht: &mut String, s: &str) {
    println!("{s}");
    let _ = writeln!(bericht, "{s}");
}

/// Fragt und liest eine Zeile; `None` am Ende der Eingabe.
fn eingabe(frage: &str) -> Option<String> {
    print!("{frage}");
    let _ = io::stdout().flush();
    let mut s = String::new();
    match io::stdin().lock().read_line(&mut s) {
        Ok(n) if n > 0 => Some(s.trim().to_lowercase()),
        _ => None,
    }
}

fn gefragt(frage: &str) -> bool {
    eingabe(&format!("{frage} [J/n] ")).is_some_and(|s| matches!(s.as_str(), "" | "j" | "ja"))
}

/// Was die App einsetzen würde.
fn eingesetzt(aktionen: &[Aktion]) -> String {
    let mut s = String::new();
    for a in aktionen {
        let (text, anhaengen) = match a {
            Aktion::Text { text, anhaengen } => (text.as_str(), *anhaengen),
            Aktion::ZeileWeiter => ("⏎", false),
            Aktion::Tab => ("⇥", false),
            Aktion::Unsicher => ("[unsicher]", false),
            Aktion::Rueckgaengig => ("[rückgängig]", false),
        };
        if !s.is_empty() && !anhaengen {
            s.push(' ');
        }
        s.push_str(text);
    }
    s
}

fn oder_nichts(s: &str) -> &str {
    if s.is_empty() { "(nichts erkannt)" } else { s }
}

/// Bereitet alles vor und misst die eingebaute Probe; gibt den schnelleren Erkenner zurück.
fn probe(a: &Auftrag, namen: &[String], b: &mut String) -> Result<Erkenner, String> {
    zeile(
        b,
        &format!(
            "Lesepult: Messung fürs Diktat, Version {}",
            lesepult_kern::VERSION
        ),
    );
    let kerne = std::thread::available_parallelism().map_or(4, usize::from);
    #[cfg(target_arch = "x86_64")]
    let avx2 = if std::is_x86_feature_detected!("avx2") {
        ", mit AVX2"
    } else {
        ", ohne AVX2"
    };
    #[cfg(not(target_arch = "x86_64"))]
    let avx2 = "";
    zeile(
        b,
        &format!(
            "Rechner: {} {}, {kerne} Rechenkerne (logisch){avx2} {}",
            std::env::consts::OS,
            std::env::consts::ARCH,
            std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_default()
        ),
    );
    let ablage = a
        .ablage
        .as_ref()
        .ok_or("Kein Ordner für das Sprachmodell")?;
    if !modell::vollstaendig(&modell::pfad(ablage)) && !a.ohne_frage {
        let frage = format!(
            "Das Sprachmodell einmalig aus dem Internet laden ({} MB)?",
            modell::MB
        );
        if !gefragt(&frage) {
            return Err("Ohne Sprachmodell lässt sich nichts messen.".into());
        }
    }
    let ordner = modell::laden(ablage, &AtomicBool::new(false), |f| match f {
        Fortschritt::Laden(mb) => {
            print!("\r{mb} von {} MB geladen ", modell::MB);
            let _ = io::stdout().flush();
        }
        Fortschritt::Auspacken => println!("\nWird ausgepackt, das dauert etwa eine Minute …"),
    })
    .map_err(|e| e.to_string())?;
    let ton = wav::lesen(PROBE)?;
    zeile(b, &format!("\nEingebaute Probe: {PROBE_TEXT}"));

    // Meist ist die Zahl der echten Kerne am schnellsten; welche das ist, zeigt der Versuch.
    let mut threads = vec![(kerne / 2).max(1), kerne];
    threads.dedup();
    let mut bester: Option<(f64, Erkenner)> = None;
    for t in threads {
        let start = Instant::now();
        let e = Erkenner::laden(&ordner, t).map_err(|e| e.to_string())?;
        let laden = start.elapsed().as_secs_f64();
        // Der erste Lauf richtet noch ein und zählt nicht.
        e.erkennen(&ton, namen);
        let start = Instant::now();
        let text = e.erkennen(&ton, namen);
        let s = start.elapsed().as_secs_f64();
        zeile(
            b,
            &format!(
                "  {t:>2} Kerne: {s:.1} s warten ({}), Start des Modells {laden:.1} s – {}",
                urteil(s),
                oder_nichts(&text.text)
            ),
        );
        if bester.as_ref().is_none_or(|(b, _)| s < *b) {
            bester = Some((s, e));
        }
    }
    bester.map(|(_, e)| e).ok_or("Nichts gemessen".into())
}

fn aufnehmen(satz: &str) -> Result<Option<Vec<f32>>, String> {
    println!("\n  „{satz}“");
    if eingabe("  Eingabetaste drücken und vorlesen (x = aufhören) ").is_none_or(|s| s == "x") {
        return Ok(None);
    }
    let laeuft = Arc::new(AtomicBool::new(true));
    let mut a = Aufnahme::starten(laeuft).map_err(|e| e.to_string())?;
    eingabe("  Aufnahme läuft. Nach dem Vorlesen wieder die Eingabetaste drücken. ");
    match a.abholen(true) {
        (ton, None) => Ok(Some(ton)),
        (_, Some(e)) => Err(e.to_string()),
    }
}

/// Sätze vorlesen lassen und mit und ohne Namensliste erkennen.
fn vorlesen(e: &Erkenner, namen: &[String], b: &mut String) {
    println!(
        "\nJetzt mit deiner Stimme: {} kurze Sätze, genau so vorlesen, wie sie dastehen.\n\
         Steht dort das Wort „Komma“ oder „Punkt“, sprich es mit; Zeichen nicht mitsprechen.\n\
         Der Ton wird nicht gespeichert.",
        SAETZE.len()
    );
    let befehle = Befehle::default();
    let klein = klein_woerter();
    zeile(b, "\nVorgelesen:");
    for satz in SAETZE {
        let ton = match aufnehmen(satz) {
            Ok(Some(t)) => t,
            Ok(None) => break,
            Err(f) => {
                zeile(b, &format!("  {f}"));
                break;
            }
        };
        let laut = pegel(&ton);
        let ohne = e.erkennen(&ton, &[]);
        let start = Instant::now();
        let mit = e.erkennen(&ton, namen);
        let s = start.elapsed().as_secs_f64();
        let mut z = Zustand::default();
        let mut aktionen = auswerten(&mit.angesagt, &mut z, &befehle, &klein);
        aktionen.extend(z.abschliessen());
        zeile(b, &format!("  Soll:         {satz}"));
        zeile(b, &format!("  ohne Namen:   {}", oder_nichts(&ohne.text)));
        zeile(b, &format!("  mit Namen:    {}", oder_nichts(&mit.text)));
        if !mit.zeichen.is_empty() {
            let z: Vec<String> = mit
                .zeichen
                .iter()
                .map(|(c, s)| format!("„{c}“ {s:.2} s"))
                .collect();
            zeile(b, &format!("  Stimme bei:   {}", z.join(", ")));
        }
        zeile(b, &format!("  in der App:   {}", eingesetzt(&aktionen)));
        zeile(
            b,
            &format!(
                "  {:.1} s Ton, {s:.1} s warten ({}), Pegel {laut:.3}{}",
                ton.len() as f64 / wav::RATE as f64,
                urteil(s),
                if laut < 0.01 {
                    " – kaum Ton, bitte Mikrofon und Datenschutz-Einstellungen prüfen"
                } else {
                    ""
                }
            ),
        );
    }
}

fn main() {
    let a = match auftrag(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let namen: Vec<String> = NAMEN.iter().map(|n| (*n).to_owned()).collect();
    let mut bericht = String::new();
    let ergebnis = probe(&a, &namen, &mut bericht);
    match &ergebnis {
        Ok(e) if !a.ohne_frage => vorlesen(e, &namen, &mut bericht),
        Ok(_) => {}
        Err(e) => zeile(&mut bericht, e),
    }
    println!();
    match std::fs::write(DATEI, &bericht) {
        Ok(()) => {
            let pfad = std::env::current_dir().unwrap_or_default().join(DATEI);
            println!("Das Ergebnis steht auch in der Datei {}", pfad.display());
        }
        Err(e) => {
            println!("Das Ergebnis ließ sich nicht als Datei ablegen ({e}); bitte abschreiben.");
        }
    }
    if !a.ohne_frage {
        // Per Doppelklick gestartet, schlösse sich das Fenster sonst sofort.
        eingabe("Zum Schließen die Eingabetaste drücken. ");
    }
    if ergebnis.is_err() {
        std::process::exit(1);
    }
}
