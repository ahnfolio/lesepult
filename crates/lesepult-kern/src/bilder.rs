//! Bilder ohne Python: Originalfoto finden, Arbeitskopie anlegen, Vorschauen, Ausschnitte
//! und der Median des Zeilenabstands.
//!
//! Gespiegelt aus `pruefen.py` (`bild`, `_bild_aus_foto`), `werkzeuge/ort.py`
//! (`finde_foto`, `baue_bilder`), `werkzeuge/projekt.py` (`_arbeitskopie`) und
//! `werkzeuge/sammel.py` (`ausschnitt`, `umgebung`, `zeilenabstand`). Zeilenangaben
//! stehen an den Stellen. Pixel sind nicht bytegleich zu Pillow (anderer Resampler, anderer
//! JPEG-Encoder); Größen und Ausschnittkästen sind es.

use crate::ort::{Muster, Projekt};
use crate::seite::Seite;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, Rgba, RgbaImage};
use serde_json::Value;
use std::fs;
use std::io::BufWriter;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;
use unicode_normalization::UnicodeNormalization;

/// Längste Seite der Arbeitskopie (`thumbnail((1800, 1800))`, ort.py:288).
const ARBEITSKOPIE_SEITE: u32 = 1800;
/// JPEG-Qualität der Arbeitskopie (`quality=85`, ort.py:289).
const ARBEITSKOPIE_QUALITAET: u8 = 85;
/// Rand um den Kasten eines Ausschnitts (`rand = 0.004`, sammel.py:276).
const RAND: f64 = 0.004;
/// Wie weit die Stelle außerhalb des Umrisses verblasst (`blend(…, 0.72)`, sammel.py:287).
const BLASS: f64 = 0.72;
/// Farbe der Umrisslinie `#2F7FD8` (sammel.py:288).
const LINIE: [u8; 3] = [47, 127, 216];
/// Zeilenabstand, wenn die Seite keinen hergibt (sammel.py:301).
const ZEILENABSTAND_STANDARD: f64 = 0.035;

/// `innerhalb` (pruefen.py:40), nur lexikalisch: `rel` ist relativ, ohne `..`, nicht leer.
fn sicher_relativ(rel: &str) -> Option<PathBuf> {
    let p = Path::new(rel);
    let mut aus = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Normal(n) => aus.push(n),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!aus.as_os_str().is_empty()).then_some(aus)
}

fn text<'a>(s: &'a Seite, feld: &str) -> Option<&'a str> {
    s.doc()
        .get(feld)
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
}

/// Pfad der Arbeitskopie der Seite: Feld `arbeitskopie` ohne das erste `_bilder/`
/// (`.replace("_bilder/", "", 1)`, pruefen.py:112) unter [`Projekt::bilder`]. `None`, wenn
/// das Feld fehlt oder der Pfad nach außen führt. Die Datei muss nicht existieren.
pub fn arbeitskopie_pfad(p: &Projekt, s: &Seite) -> Option<PathBuf> {
    let rel = text(s, "arbeitskopie")?.replacen("_bilder/", "", 1);
    Some(p.bilder().join(sicher_relativ(&rel)?))
}

/// Eine Abschrift ohne Foto: Die Seite nennt weder `bild` noch `foto` noch `arbeitskopie`. Nennt
/// sie eines, das fehlt, ist das ein Fehler und wird gemeldet.
pub fn ohne_foto(s: &Seite) -> bool {
    ["bild", "foto", "arbeitskopie"]
        .iter()
        .all(|k| text(s, k).is_none_or(|t| t.trim().is_empty()))
}

/// Warum es keine Arbeitskopie gibt, wenn [`arbeitskopie_pfad`] nichts liefert.
pub fn keine_kopie(s: &Seite) -> &'static str {
    if ohne_foto(s) {
        tr!("Die Seite hat kein Foto.", "The page has no photo.")
    } else {
        tr!(
            "Die Seite nennt keine Arbeitskopie.",
            "The page does not name a working copy."
        )
    }
}

/// Sammelt in einem Gang `<name>.JPG` (`gross`) und `<name>.jpg` (`klein`) unter `ordner`
/// (wie `rglob`, auch in Unterordnern; Verknüpfungen auf Ordner werden nicht betreten).
/// Gibt `true` zurück, sobald ein zweites `.JPG` gefunden ist: dann ist das Ergebnis
/// mehrdeutig (`.JPG` hat Vorrang), und die Suche bricht ab.
fn rglob_foto(
    ordner: &Path,
    name: &str,
    gross: &mut Vec<PathBuf>,
    klein: &mut Vec<PathBuf>,
) -> bool {
    let Ok(lesen) = fs::read_dir(ordner) else {
        return false;
    };
    let (jpg_gross, jpg_klein) = (format!("{name}.JPG"), format!("{name}.jpg"));
    for e in lesen.flatten() {
        let pfad = e.path();
        let Ok(art) = e.file_type() else { continue };
        if art.is_dir() {
            if rglob_foto(&pfad, name, gross, klein) {
                return true;
            }
            continue;
        }
        let datei = e.file_name();
        let datei = datei.to_string_lossy();
        if datei == jpg_gross {
            gross.push(pfad);
            if gross.len() > 1 {
                return true;
            }
        } else if datei == jpg_klein {
            klein.push(pfad);
        }
    }
    false
}

/// Grund auf Deutsch: Die Meldungen von `image` sind englisch.
fn nicht_lesbar(quelle: &Path, e: &image::ImageError) -> String {
    let grund = match e {
        image::ImageError::Unsupported(_) => {
            tr!("kein JPG- oder PNG-Bild", "not a JPG or PNG image").into()
        }
        image::ImageError::Decoding(_) => tr!(
            "die Datei ist beschädigt oder unvollständig",
            "the file is damaged or incomplete"
        )
        .into(),
        e => e.to_string(),
    };
    trf!(
        "Foto lässt sich nicht lesen ({}): {grund}",
        "Photo cannot be read ({}): {grund}",
        quelle.display()
    )
}

/// Dateiname (ohne Endung) des Originalfotos einer Dickert-Seite.
pub(crate) fn dickert_name(s: &Seite) -> Option<String> {
    text(s, "arbeitskopie")
        .or_else(|| text(s, "bild"))
        .and_then(|t| Path::new(t).file_stem())
        .map(|n| n.to_string_lossy().into_owned())
}

/// Originalfoto der Seite.
///
/// Dickert (`muster == Dickert`, `finde_foto`, ort.py:255): `<name>.JPG`, sonst `<name>.jpg`,
/// rekursiv unter `fotos`; genau ein Treffer, sonst Fehler. `name` ist der Dateiname
/// (ohne Endung) der Arbeitskopie (pruefen.py:192), ersatzweise des Felds `bild`.
///
/// Frei (`_bild_aus_foto`, pruefen.py:218-222): Feld `foto` relativ zu `fotos`, die Datei
/// muss vorhanden sein. Liest nur Verzeichnisse, nie im Oberflächen-Thread aufrufen.
pub fn foto_finden(p: &Projekt, s: &Seite) -> Result<PathBuf, String> {
    let fotos = p.fotos.as_deref().filter(|f| f.is_dir()).ok_or(tr!(
        "Fotoordner nicht gefunden – in den Projekteinstellungen festlegen",
        "Photo folder not found – set it in the project settings"
    ))?;
    match p.muster {
        Muster::Dickert => {
            let name = dickert_name(s).ok_or(tr!(
                "Die Seite nennt weder `arbeitskopie` noch `bild`",
                "The page names neither `arbeitskopie` nor `bild`"
            ))?;
            let (mut gross, mut klein) = (Vec::new(), Vec::new());
            let abgebrochen = rglob_foto(fotos, &name, &mut gross, &mut klein);
            // `.JPG` hat Vorrang (Python: `rglob(.JPG) or rglob(.jpg)`).
            let mut treffer = if gross.is_empty() { klein } else { gross };
            if treffer.len() != 1 {
                return Err(trf!(
                    "{name}: {}{} Treffer im Fotoordner {}",
                    "{name}: {}{} matches in the photo folder {}",
                    if abgebrochen {
                        tr!("mindestens ", "at least ")
                    } else {
                        ""
                    },
                    treffer.len(),
                    fotos.display()
                ));
            }
            Ok(treffer.remove(0))
        }
        Muster::Frei => {
            let rel = text(s, "foto").ok_or(tr!(
                "Die Seite hat kein Feld `foto`",
                "The page has no field `foto`"
            ))?;
            let quelle = sicher_relativ(rel).map(|r| fotos.join(r)).ok_or_else(|| {
                trf!(
                    "Foto liegt außerhalb des Fotoordners: {rel}",
                    "Photo is outside the photo folder: {rel}"
                )
            })?;
            // Umlaute: Der Mac schreibt sie manchmal zerlegt („u“ + Punkte), Windows nicht.
            let andere: [fn(&str) -> String; 2] = [|r| r.nfc().collect(), |r| r.nfd().collect()];
            std::iter::once(quelle)
                .chain(andere.iter().map(|f| fotos.join(f(rel))))
                .find(|q| q.is_file())
                .ok_or_else(|| trf!("Foto fehlt: {rel}", "Photo missing: {rel}"))
        }
    }
}

/// Größe wie `Image.thumbnail` (Pillow `preserve_aspect_ratio`): Seitenverhältnis bleibt,
/// nie vergrößern, gerundet zum näheren Seitenverhältnis (bei Gleichstand abgerundet).
fn thumbnail_groesse((b, h): (u32, u32), (mb, mh): (u32, u32)) -> (u32, u32) {
    if (mb >= b && mh >= h) || b == 0 || h == 0 || mb == 0 || mh == 0 {
        return (b, h);
    }
    let aspekt = f64::from(b) / f64::from(h);
    let runden = |zahl: f64, fehler: &dyn Fn(f64) -> f64| {
        let (u, o) = (zahl.floor(), zahl.ceil());
        (if fehler(o) < fehler(u) { o } else { u }).max(1.0) as u32
    };
    if f64::from(mb) / f64::from(mh) >= aspekt {
        let y = f64::from(mh);
        (runden(y * aspekt, &|n| (aspekt - n / y).abs()), mh)
    } else {
        let x = f64::from(mb);
        (
            mb,
            runden(x / aspekt, &|n| {
                if n == 0.0 {
                    0.0
                } else {
                    (aspekt - x / n).abs()
                }
            }),
        )
    }
}

/// Wie [`thumbnail_groesse`], mit Lanczos (`Image.LANCZOS`). Über `DynamicImage`, damit die
/// Rechnung im (optimierten) Bildpaket läuft und nicht im Debug-Code dieses Pakets.
fn einpassen(bild: DynamicImage, max: (u32, u32)) -> DynamicImage {
    let (b, h) = thumbnail_groesse((bild.width(), bild.height()), max);
    if (b, h) == (bild.width(), bild.height()) {
        bild
    } else {
        bild.resize_exact(b, h, FilterType::Lanczos3)
    }
}

/// Drehung im Uhrzeigersinn (`rotate(-drehung, expand=True)`, ort.py:282); nur Vielfache
/// von 90 Grad, wie sie `seite.py --drehung 0|90|180|270` schreibt.
fn drehen(bild: DynamicImage, drehung: f64) -> Result<DynamicImage, String> {
    if !drehung.is_finite() || drehung % 90.0 != 0.0 {
        return Err(trf!(
            "Drehung {drehung} wird nicht unterstützt (nur Vielfache von 90)",
            "Rotation {drehung} is not supported (only multiples of 90)"
        ));
    }
    Ok(match (drehung.rem_euclid(360.0) / 90.0) as u8 {
        1 => bild.rotate90(),
        2 => bild.rotate180(),
        3 => bild.rotate270(),
        _ => bild,
    })
}

/// Legt die Arbeitskopie der Seite an (oder ersetzt sie) und gibt ihren Pfad zurück:
/// EXIF-Ausrichtung beachten, dann `drehung` im Uhrzeigersinn, RGB, längste Seite höchstens
/// 1800 Pixel (Lanczos, nie vergrößert), JPEG Qualität 85.
///
/// Geschrieben wird über `~lesepult-*.tmp` im Zielordner und dann umbenannt (bei gesperrter
/// Datei bis zu 25 Versuche); das Original wird nie verändert. **Liest und schreibt große
/// Dateien und rechnet: läuft nur außerhalb des Oberflächen-Threads** (`task::blockierend`).
pub fn arbeitskopie_anlegen(p: &Projekt, s: &Seite) -> Result<PathBuf, String> {
    let ziel = arbeitskopie_pfad(p, s).ok_or(tr!(
        "Die Seite hat keine gültige `arbeitskopie`",
        "The page has no valid `arbeitskopie`"
    ))?;
    let sperre = kopie_sperre(&ziel);
    let _g = sperre.lock().unwrap_or_else(|e| e.into_inner());
    anlegen_gesperrt(p, s, &ziel, None)
}

/// Wie [`arbeitskopie_anlegen`], aber nur, wenn die Kopie fehlt. Offene Seite und Übersicht
/// wollen oft dieselbe: Wer zuletzt an die Reihe kommt, holt das Original nicht noch einmal.
pub fn arbeitskopie_ergaenzen(p: &Projekt, s: &Seite) -> Result<PathBuf, String> {
    let ziel = arbeitskopie_pfad(p, s).ok_or(tr!(
        "Die Seite hat keine gültige `arbeitskopie`",
        "The page has no valid `arbeitskopie`"
    ))?;
    let sperre = kopie_sperre(&ziel);
    let _g = sperre.lock().unwrap_or_else(|e| e.into_inner());
    if ziel.is_file() {
        return Ok(ziel);
    }
    anlegen_gesperrt(p, s, &ziel, None)
}

/// Fotoordner, deren Original zuletzt nicht rechtzeitig kam, und wann: Für
/// [`ORIGINAL_PAUSE`] fragt [`arbeitskopie_zeigen`] dort nicht wieder (sonst hinge an jeder
/// Seite ein weiterer Faden) – außer es kommt doch noch (Ruling R103).
static ORIGINAL_HAENGT: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<PathBuf, std::time::Instant>>,
> = std::sync::LazyLock::new(Default::default);
const ORIGINAL_PAUSE: Duration = Duration::from_secs(60);

/// „Erneut versuchen“: Der nächste Zugriff fragt wieder nach den Originalen.
pub fn originale_erneut_versuchen() {
    ORIGINAL_HAENGT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clear();
}

/// Pfad und Bytes des Originalfotos. Mit `frist` wird höchstens so lange gewartet (Suchen und
/// Lesen laufen in einem eigenen Faden, der dann allein zu Ende liest; er schreibt nichts).
fn original_holen(
    p: &Projekt,
    s: &Seite,
    frist: Option<Duration>,
) -> Result<(PathBuf, Vec<u8>), String> {
    fn holen(p: &Projekt, s: &Seite) -> Result<(PathBuf, Vec<u8>), String> {
        let quelle = foto_finden(p, s)?;
        let bytes = fs::read(&quelle).map_err(|e| {
            trf!(
                "Foto lässt sich nicht öffnen ({}): {e}",
                "Photo cannot be opened ({}): {e}",
                quelle.display()
            )
        })?;
        Ok((quelle, bytes))
    }
    let Some(frist) = frist else {
        return holen(p, s);
    };
    let ordner = p.fotos.clone().unwrap_or_default();
    let sperre = || ORIGINAL_HAENGT.lock().unwrap_or_else(|e| e.into_inner());
    let haengt = || {
        tr!(
            "der Fotoordner antwortet nicht",
            "the photo folder is not responding"
        )
        .to_string()
    };
    if sperre()
        .get(&ordner)
        .is_some_and(|t| t.elapsed() < ORIGINAL_PAUSE)
    {
        return Err(haengt());
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let (p, s) = (p.clone(), s.clone());
    std::thread::spawn(move || {
        let ergebnis = holen(&p, &s);
        let mut marken = ORIGINAL_HAENGT.lock().unwrap_or_else(|e| e.into_inner());
        // R103: kam es doch noch, ist der Ordner erreichbar, nur langsam
        if ergebnis.is_ok() {
            marken.remove(&p.fotos.clone().unwrap_or_default());
        }
        let _ = tx.send(ergebnis);
    });
    rx.recv_timeout(frist).unwrap_or_else(|_| {
        // Unter derselben Sperre wie das Senden: gerade noch gekommen gilt; sonst ist die
        // Marke gesetzt, bevor der Faden sie wieder löschen kann
        let mut marken = sperre();
        rx.try_recv().unwrap_or_else(|_| {
            marken.insert(ordner, std::time::Instant::now());
            Err(haengt())
        })
    })
}

/// [`arbeitskopie_anlegen`] unter der Sperre der Kopie `ziel`; merkt danach Drehung und Stand
/// der neuen Kopie ([`DREHUNG_DATEI`]).
fn anlegen_gesperrt(
    p: &Projekt,
    s: &Seite,
    ziel: &Path,
    frist: Option<Duration>,
) -> Result<PathBuf, String> {
    let ziel = ziel.to_path_buf();
    let (quelle, bytes) = original_holen(p, s, frist)?;
    if let (Ok(a), Ok(b)) = (ziel.canonicalize(), quelle.canonicalize())
        && a == b
    {
        return Err(tr!(
            "Die Arbeitskopie wäre das Originalfoto selbst",
            "The working copy would be the original photo itself"
        )
        .into());
    }
    let drehung = s
        .doc()
        .get("drehung")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);

    let mut decoder = ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| {
            trf!(
                "Foto lässt sich nicht öffnen ({}): {e}",
                "Photo cannot be opened ({}): {e}",
                quelle.display()
            )
        })?
        .into_decoder()
        .map_err(|e| nicht_lesbar(&quelle, &e))?;
    let ausrichtung = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut bild = DynamicImage::from_decoder(decoder).map_err(|e| nicht_lesbar(&quelle, &e))?;
    bild.apply_orientation(ausrichtung);
    let rgb = DynamicImage::ImageRgb8(drehen(bild, drehung)?.into_rgb8());
    let klein = einpassen(rgb, (ARBEITSKOPIE_SEITE, ARBEITSKOPIE_SEITE)).into_rgb8();

    jpeg_schreiben(&ziel, &klein)?;
    // Task 25n: die Kopie trägt jetzt die Drehung der Seite
    let _ = drehung_merken(p, &ziel, crate::felder::drehung(s));
    Ok(ziel)
}

/// Schreibt `bild` als JPEG (Qualität 85) nach `ziel`: über `~lesepult-*.tmp` im Zielordner,
/// auf die Platte gebracht, dann umbenannt (bei gesperrter Datei bis zu 25 Versuche).
fn jpeg_schreiben(ziel: &Path, bild: &image::RgbImage) -> Result<(), String> {
    let ordner = ziel
        .parent()
        .ok_or(tr!("Zielpfad ohne Ordner", "Target path without folder"))?;
    fs::create_dir_all(ordner)
        .map_err(|e| trf!("Ordner {}: {e}", "Folder {}: {e}", ordner.display()))?;
    let zwischen = ordner.join(format!("~lesepult-{}.tmp", uuid::Uuid::new_v4().simple()));
    let ergebnis = (|| -> Result<(), String> {
        let datei = fs::File::create(&zwischen).map_err(|e| e.to_string())?;
        let mut aus = BufWriter::new(datei);
        JpegEncoder::new_with_quality(&mut aus, ARBEITSKOPIE_QUALITAET)
            .encode_image(bild)
            .map_err(|e| e.to_string())?;
        aus.into_inner()
            .map_err(|e| e.to_string())?
            .sync_all()
            .map_err(|e| e.to_string())?;
        umbenennen(&zwischen, ziel)
    })();
    if ergebnis.is_err() {
        let _ = fs::remove_file(&zwischen);
    }
    ergebnis.map_err(|e| {
        trf!(
            "Arbeitskopie {}: {e}",
            "Working copy {}: {e}",
            ziel.display()
        )
    })
}

/// Name der Datei unter [`Projekt::bilder`], die je Arbeitskopie festhält, mit welcher
/// `drehung` sie gebaut ist und welchen Stand (Größe und Änderungszeit in ns) sie danach hatte
/// (Task 25n, „Foto drehen“): `{"<Pfad unter _bilder>": {"drehung": 180, "stand": "<Bytes>:<ns>"}}`.
/// Gleiches Format in `werkzeuge/ort.py`. Sie gehört zu den Arbeitskopien dieses Rechners
/// (wie `seitenflaeche.json`, nicht synchronisiert).
const DREHUNG_DATEI: &str = "drehung.json";

/// Nur ein Faden liest und schreibt [`DREHUNG_DATEI`] zugleich.
static DREHUNG_SPERRE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Je Arbeitskopie eine Sperre: Ausrichten (Neubau) und Lesen einer Kopie geschehen nie
/// zugleich mit einem Neubau derselben Kopie in einem anderen Faden.
#[allow(clippy::type_complexity)]
static KOPIE_SPERREN: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<PathBuf, std::sync::Arc<std::sync::Mutex<()>>>>,
> = std::sync::LazyLock::new(Default::default);

fn kopie_sperre(pfad: &Path) -> std::sync::Arc<std::sync::Mutex<()>> {
    KOPIE_SPERREN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(pfad.to_path_buf())
        .or_default()
        .clone()
}

fn bilder_schluessel(p: &Projekt, pfad: &Path) -> String {
    pfad.strip_prefix(p.bilder())
        .unwrap_or(pfad)
        .to_string_lossy()
        .replace('\\', "/")
}

fn drehungen_lesen(p: &Projekt) -> serde_json::Map<String, Value> {
    fs::read(p.bilder().join(DREHUNG_DATEI))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| match v {
            Value::Object(o) => Some(o),
            _ => None,
        })
        .unwrap_or_default()
}

/// Stand einer Datei: `"<Größe in Bytes>:<Änderungszeit in ns seit 1970>"` (wie
/// `ort._stand` in Python: `st_size`, `st_mtime_ns`).
pub fn datei_stand(pfad: &Path) -> Result<String, String> {
    let m = fs::metadata(pfad).map_err(|e| format!("{}: {e}", pfad.display()))?;
    let ns = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    Ok(format!("{}:{ns}", m.len()))
}

/// Merkt, dass die Arbeitskopie `pfad` (so, wie sie jetzt ist) mit `drehung` gebaut ist.
fn drehung_merken(p: &Projekt, pfad: &Path, drehung: u16) -> Result<(), String> {
    let stand = datei_stand(pfad)?;
    let _sperre = DREHUNG_SPERRE.lock().unwrap_or_else(|e| e.into_inner());
    let mut alle = drehungen_lesen(p);
    alle.insert(
        bilder_schluessel(p, pfad),
        serde_json::json!({ "drehung": drehung, "stand": stand }),
    );
    json_atomar(&p.bilder().join(DREHUNG_DATEI), &Value::Object(alle))
}

/// Der gemerkte Eintrag der Kopie: (Drehung, Stand); `None` ohne (gültigen) Eintrag.
fn drehung_gemerkt(p: &Projekt, pfad: &Path) -> Option<(u16, String)> {
    let _sperre = DREHUNG_SPERRE.lock().unwrap_or_else(|e| e.into_inner());
    let alle = drehungen_lesen(p);
    let e = alle.get(&bilder_schluessel(p, pfad))?.as_object()?;
    let d = e.get("drehung")?.as_u64().filter(|d| d % 90 == 0)?;
    Some(((d % 360) as u16, e.get("stand")?.as_str()?.to_owned()))
}

/// Task 25n, „Foto drehen“ (Fix-Runde 1): Sorgt dafür, dass die Arbeitskopie der Seite mit
/// der `drehung` der Seite gebaut ist. Gemerkt ist je Kopie Drehung und Stand
/// ([`DREHUNG_DATEI`]). Stimmen beide (die Kopie ist seitdem unverändert, die Drehung gleich),
/// bleibt sie. Sonst wird sie **aus dem Originalfoto neu gebaut** ([`arbeitskopie_anlegen`],
/// mit der Drehung der Seite – genau wie `seite.py`); die Kopie selbst wird nie gedreht und
/// neu kodiert. Einzige Ausnahme ohne Neubau: eine Seite mit `drehung` 0, deren Kopie ohne
/// Eintrag ist (so lag jede Kopie vor Task 25n; eine Seite wurde bis dahin nie nach dem
/// Anlegen ihrer Kopie gedreht) oder seit einem Eintrag mit Drehung 0 ersetzt wurde (jeder
/// Bau legt sie für eine Seite mit 0 ungedreht an) – sie wird gemerkt. Ist das Original nicht
/// erreichbar, ist das ein Fehler (die Kopie bleibt; nie raten) – nur zum Zeigen gibt es
/// [`arbeitskopie_zeigen`]. `true`, wenn neu gebaut wurde; ohne Kopie nichts. **Liest und
/// schreibt Bilddateien: nur außerhalb des Oberflächen-Threads.**
pub fn arbeitskopie_ausrichten(p: &Projekt, s: &Seite) -> Result<bool, String> {
    let Some(pfad) = arbeitskopie_pfad(p, s) else {
        return Ok(false);
    };
    let sperre = kopie_sperre(&pfad);
    let _g = sperre.lock().unwrap_or_else(|e| e.into_inner());
    match ausrichten_gesperrt(p, s, &pfad, None)? {
        Ausrichtung::Passt => Ok(false),
        Ausrichtung::NeuGebaut => Ok(true),
        Ausrichtung::Ungeprueft(e) => Err(ungeprueft_text(&e)),
    }
}

/// Wie die Arbeitskopie zur Drehung ihrer Seite steht.
enum Ausrichtung {
    Passt,
    NeuGebaut,
    /// Ruling R102: Nichts Gültiges ist gemerkt, was der `drehung` widerspräche, und neu
    /// bauen ging nicht (Grund). Die Kopie ist unverändert und nichts wurde gemerkt.
    Ungeprueft(String),
}

fn ungeprueft_text(grund: &str) -> String {
    trf!(
        "Ob das Foto zur Drehung der Seite passt, ist nicht geprüft: {grund}",
        "Whether the photo matches the rotation of the page has not been checked: {grund}"
    )
}

/// `frist`: so lange höchstens auf das Original warten, wenn die Kopie notfalls ungeprüft
/// gilt.
fn ausrichten_gesperrt(
    p: &Projekt,
    s: &Seite,
    pfad: &Path,
    frist: Option<Duration>,
) -> Result<Ausrichtung, String> {
    if !pfad.is_file() {
        return Ok(Ausrichtung::Passt);
    }
    let soll = crate::felder::drehung(s);
    let stand = datei_stand(pfad)?;
    let widerspricht = match drehung_gemerkt(p, pfad) {
        Some((d, st)) if st == stand && d == soll => return Ok(Ausrichtung::Passt),
        // unbekannter Bau (kein Eintrag, oder die Kopie wurde seitdem ersetzt, ohne dass sich
        // die Drehung geändert hat) bei einer Seite mit Drehung 0: jeder Bau (`seite.py`,
        // Python-App, diese App) legt sie ungedreht an
        None | Some((0, _)) if soll == 0 => {
            // Ein Fehler beim Schreiben verhindert nur das Merken.
            let _ = drehung_merken(p, pfad, 0);
            return Ok(Ausrichtung::Passt);
        }
        e => e.is_some_and(|(d, _)| d != soll),
    };
    match anlegen_gesperrt(p, s, pfad, if widerspricht { None } else { frist }) {
        Ok(_) => Ok(Ausrichtung::NeuGebaut),
        Err(e) if widerspricht => Err(trf!(
            "Das Foto passt nicht zur Drehung der Seite und lässt sich nicht neu anlegen: {e}",
            "The photo does not match the rotation of the page and cannot be created again: {e}"
        )),
        Err(e) => Ok(Ausrichtung::Ungeprueft(e)),
    }
}

/// Liest die Arbeitskopie der Seite mit `lesen`, nachdem sie ausgerichtet ist
/// ([`arbeitskopie_ausrichten`]) – beides unter der Sperre der Kopie, damit kein anderer
/// Faden sie dazwischen neu baut. `lesen` bekommt den Pfad (die Datei kann fehlen). Für
/// alles, was aus dem Foto Lagen gewinnt: eine ungeprüfte Kopie ist ein Fehler.
pub fn arbeitskopie_lesen<T>(
    p: &Projekt,
    s: &Seite,
    lesen: impl FnOnce(&Path) -> Result<T, String>,
) -> Result<T, String> {
    lesen_gesperrt(p, s, None, |pfad, ungeprueft| match ungeprueft {
        Some(e) => Err(ungeprueft_text(e)),
        None => lesen(pfad),
    })
}

/// Wie [`arbeitskopie_lesen`], nur zum **Zeigen** (Ruling R102): Ist für die Kopie keine
/// andere Drehung gemerkt und das Original nicht (in `frist`) erreichbar, bekommt `lesen` die
/// vorhandene Kopie und den Grund, warum sie ungeprüft ist. Wer damit etwas anzeigt, das
/// Lagen aus dem Foto annimmt, sperrt das. Eine Kopie mit anderer gemerkter Drehung bleibt
/// ein Fehler.
pub fn arbeitskopie_zeigen<T>(
    p: &Projekt,
    s: &Seite,
    frist: Duration,
    lesen: impl FnOnce(&Path, Option<&str>) -> Result<T, String>,
) -> Result<T, String> {
    lesen_gesperrt(p, s, Some(frist), lesen)
}

fn lesen_gesperrt<T>(
    p: &Projekt,
    s: &Seite,
    frist: Option<Duration>,
    lesen: impl FnOnce(&Path, Option<&str>) -> Result<T, String>,
) -> Result<T, String> {
    let pfad = arbeitskopie_pfad(p, s).ok_or_else(|| keine_kopie(s))?;
    let sperre = kopie_sperre(&pfad);
    let _g = sperre.lock().unwrap_or_else(|e| e.into_inner());
    match ausrichten_gesperrt(p, s, &pfad, frist)? {
        Ausrichtung::Ungeprueft(e) => lesen(&pfad, Some(&e)),
        _ => lesen(&pfad, None),
    }
}

/// Umbenennen mit Wiederholung bei gesperrter Datei (wie beim Speichern der Seiten).
fn umbenennen(von: &Path, nach: &Path) -> Result<(), String> {
    crate::speichern::umbenennen_wiederholt(
        von,
        nach,
        &mut |von, nach| fs::rename(von, nach),
        &mut |d| std::thread::sleep(d),
    )
    .map_err(|e| crate::speichern::sperre_benennen(e).to_string())
}

/// Lädt ein Bild als RGBA (ohne EXIF-Ausrichtung, wie `Image.open` bei den Ausschnitten;
/// Arbeitskopien sind schon aufrecht). Liest eine Datei, nicht im Oberflächen-Thread.
pub fn bild_laden(pfad: &Path) -> Result<RgbaImage, String> {
    image::open(pfad)
        .map(|b| b.to_rgba8())
        .map_err(|e| trf!("Bild {}: {e}", "Image {}: {e}", pfad.display()))
}

/// Lädt ein Bild für die Foto-Ansicht: wie [`bild_laden`], aber ist eine Seite länger
/// als `hoechstens` (eine von Hand abgelegte, übergroße Arbeitskopie), wird es so weit
/// verkleinert. So bleibt der Speicher begrenzt; Arbeitskopien (≤ 1800 px) bleiben
/// unverändert. Liest eine Datei, nicht im Oberflächen-Thread.
pub fn bild_laden_hoechstens(pfad: &Path, hoechstens: u32) -> Result<RgbaImage, String> {
    let bild = bild_laden(pfad)?;
    if bild.width() <= hoechstens && bild.height() <= hoechstens {
        return Ok(bild);
    }
    Ok(einpassen(DynamicImage::ImageRgba8(bild), (hoechstens, hoechstens)).into_rgba8())
}

/// Name der Zwischenspeicher-Datei der Seitenflächen unter [`Projekt::bilder`].
const SEITENFLAECHE_DATEI: &str = "seitenflaeche.json";
/// Fassung der Erkennung im Zwischenspeicher (`"fassung"`): Einträge einer anderen (oder ohne,
/// vor Task 25m: Blattkante als Stufe) werden neu gerechnet.
const SEITENFLAECHE_FASSUNG: u64 = 2;

/// Seitenfläche (`[x0, y0, x1, y1]`, Bruchteile des Fotos) der Seite, aus ihrer
/// Arbeitskopie (Task 25j, Erkennung: [`crate::layout::seitenflaeche`]). Zwischengespeichert in
/// `<arbeit>/_bilder/seitenflaeche.json` als `{"<Pfad der Kopie unter _bilder>": {"kasten":
/// [x0, y0, x1, y1], "stand": <Änderungszeit der Kopie in Nanosekunden>, "fassung": 2}}`: Ein
/// Eintrag mit gleichem Stand und gleicher Fassung ([`SEITENFLAECHE_FASSUNG`]) gilt, bei
/// neuerer (oder anderer) Kopie oder älterer Erkennung wird neu gerechnet. Fremde
/// Schlüssel bleiben erhalten, eine unlesbare Datei wird ignoriert und neu geschrieben;
/// schlägt das Schreiben fehl, gilt das Ergebnis trotzdem. Pixel werden nie abgeschnitten,
/// Original und Arbeitskopie bleiben unverändert. **Liest eine Datei und rechnet: nur
/// außerhalb des Oberflächen-Threads** (`task::blockierend`, mit Frist).
pub fn seitenflaeche_der_seite(p: &Projekt, s: &Seite) -> Result<[f64; 4], String> {
    // Task 25n: unter der Sperre der Kopie, nachdem sie zur Drehung der Seite passt
    // (nur zum Zeigen: auch eine ungeprüfte Kopie; der Eintrag hängt an ihrem Stand)
    arbeitskopie_zeigen(p, s, Duration::from_secs(5), |pfad, _| {
        seitenflaeche_gesperrt(p, pfad)
    })
}

/// [`seitenflaeche_der_seite`] für die (ausgerichtete) Kopie `pfad`.
fn seitenflaeche_gesperrt(p: &Projekt, pfad: &Path) -> Result<[f64; 4], String> {
    let pfad = pfad.to_path_buf();
    // Stand in ns (Fix-Runde 25n, M2: Drehen und Rückgängig in derselben Sekunde)
    let stand = fs::metadata(&pfad)
        .and_then(|m| m.modified())
        .map_err(|e| {
            trf!(
                "Arbeitskopie {}: {e}",
                "Working copy {}: {e}",
                pfad.display()
            )
        })?
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    let schluessel = pfad
        .strip_prefix(p.bilder())
        .unwrap_or(&pfad)
        .to_string_lossy()
        .replace('\\', "/");
    let datei = p.bilder().join(SEITENFLAECHE_DATEI);
    let mut alle: serde_json::Map<String, Value> = fs::read(&datei)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| match v {
            Value::Object(o) => Some(o),
            _ => None,
        })
        .unwrap_or_default();
    if let Some(k) = alle.get(&schluessel).and_then(|e| {
        (e.get("stand")?.as_u64()? == stand && e.get("fassung")?.as_u64()? == SEITENFLAECHE_FASSUNG)
            .then(|| kasten_lesen(e.get("kasten")?))
            .flatten()
    }) {
        return Ok(k);
    }
    let grau = image::open(&pfad)
        .map_err(|e| trf!("Bild {}: {e}", "Image {}: {e}", pfad.display()))?
        .to_luma8();
    let k = crate::layout::seitenflaeche(&grau);
    if k.iter().any(|v| !v.is_finite()) {
        return Err(tr!(
            "Die Seitenfläche ließ sich nicht bestimmen",
            "The page area could not be determined"
        )
        .into());
    }
    alle.insert(
        schluessel,
        serde_json::json!({ "kasten": k, "stand": stand, "fassung": SEITENFLAECHE_FASSUNG }),
    );
    // Ein Fehler beim Schreiben (gesperrt, schreibgeschützt) verhindert nur das Merken.
    let _ = json_atomar(&datei, &Value::Object(alle));
    Ok(k)
}

fn kasten_lesen(v: &Value) -> Option<[f64; 4]> {
    let a = v.as_array()?;
    let z: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
    let k: [f64; 4] = z.try_into().ok()?;
    (a.len() == 4 && k.iter().all(|x| (0.0..=1.0).contains(x))).then_some(k)
}

/// Schreibt JSON atomar: Zwischendatei im selben Ordner, auf die Platte gebracht, umbenannt.
fn json_atomar(ziel: &Path, wert: &Value) -> Result<(), String> {
    let ordner = ziel
        .parent()
        .ok_or(tr!("Zielpfad ohne Ordner", "Target path without folder"))?;
    fs::create_dir_all(ordner).map_err(|e| e.to_string())?;
    let zwischen = ordner.join(format!("~lesepult-{}.tmp", uuid::Uuid::new_v4().simple()));
    let ergebnis = (|| -> Result<(), String> {
        let text = serde_json::to_vec_pretty(wert).map_err(|e| e.to_string())?;
        let mut f = fs::File::create(&zwischen).map_err(|e| e.to_string())?;
        std::io::Write::write_all(&mut f, &text).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
        drop(f);
        umbenennen(&zwischen, ziel)
    })();
    if ergebnis.is_err() {
        let _ = fs::remove_file(&zwischen);
    }
    ergebnis
}

/// Kontrast für die Foto-Ansicht (Knopf „Kontrast“): Die Helligkeit wird linear
/// gestreckt, sodass das hellste und das dunkelste Hundertstel der Pixel (nach
/// Luminanz) ganz hell bzw. ganz dunkel werden. Alle drei Farbkanäle bekommen dieselbe
/// Abbildung (Grau bleibt grau), Alpha bleibt. Ein Bild ohne Spanne bleibt unverändert.
pub fn kontrast(bild: &RgbaImage) -> RgbaImage {
    let n = (bild.width() as usize) * (bild.height() as usize);
    if n == 0 {
        return bild.clone();
    }
    let mut anzahl = [0usize; 256];
    for p in bild.pixels() {
        let y = 0.299 * f64::from(p[0]) + 0.587 * f64::from(p[1]) + 0.114 * f64::from(p[2]);
        anzahl[y.round().clamp(0.0, 255.0) as usize] += 1;
    }
    // Wert an der Stelle `rang` der sortierten Luminanzen.
    let bei = |rang: usize| {
        let mut summe = 0;
        for (wert, &a) in anzahl.iter().enumerate() {
            summe += a;
            if summe > rang {
                return wert as f64;
            }
        }
        255.0
    };
    let (unten, oben) = (bei(n / 100), bei(n - 1 - n / 100));
    if oben <= unten {
        return bild.clone();
    }
    let mut aus = bild.clone();
    for p in aus.pixels_mut() {
        for c in 0..3 {
            let v = (f64::from(p[c]) - unten) * 255.0 / (oben - unten);
            p[c] = v.round().clamp(0.0, 255.0) as u8;
        }
    }
    aus
}

/// Verkleinert so, dass das Bild in `max` (Breite, Höhe) passt; Seitenverhältnis bleibt,
/// kleinere Bilder bleiben unverändert (wie `thumbnail`).
pub fn vorschau(bild: &RgbaImage, max: (u32, u32)) -> RgbaImage {
    einpassen(DynamicImage::ImageRgba8(bild.clone()), max).into_rgba8()
}

/// Was ausgeschnitten wird.
#[derive(Debug, Clone, PartialEq)]
pub enum Ausschnitt {
    /// Genau `[x0, y0, x1, y1]` (Bruchteile von Breite/Höhe) plus Rand 0,004; mit `umriss`
    /// (mehr als zwei Punkte) außerhalb blass und die Linie blau.
    Kasten {
        kasten: [f64; 4],
        umriss: Option<Vec<[f64; 2]>>,
    },
    /// Um die Stelle (`x`, Standard 0,5; `y`): von `x - 0,02` mit `breite`, `abstand · 0,75`
    /// über und unter `y`.
    Um {
        x: Option<f64>,
        y: f64,
        abstand: f64,
        breite: f64,
    },
    /// Ganze Seitenbreite, `zeilen` Zeilenabstände über und unter `y`, in voller Auflösung;
    /// über den Rand hinaus weiß aufgefüllt (`umgebung`, sammel.py:251).
    Umgebung { y: f64, zeilen: f64, abstand: f64 },
}

/// Ausschnitt aus dem Bild (`ausschnitt`, sammel.py:268, und `umgebung`, sammel.py:251).
///
/// `hoehe` ist die Zielhöhe in Pixeln (Breite mit Lanczos entsprechend, `hoehe == 0`: nicht
/// skalieren); [`Ausschnitt::Umgebung`] bleibt wie in Python in voller Auflösung.
pub fn ausschnitt(bild: &RgbaImage, a: &Ausschnitt, hoehe: u32) -> RgbaImage {
    let (b, h) = bild.dimensions();
    let (bf, hf) = (f64::from(b), f64::from(h));
    let (kasten, umriss) = match a {
        Ausschnitt::Umgebung { y, zeilen, abstand } => {
            return umgebung(bild, *y, *zeilen, *abstand);
        }
        Ausschnitt::Kasten { kasten, umriss } => {
            let [x0, y0, x1, y1] = *kasten;
            (
                [
                    ((x0 - RAND) * bf).max(0.0),
                    ((y0 - RAND) * hf).max(0.0),
                    ((x1 + RAND) * bf).min(bf),
                    ((y1 + RAND) * hf).min(hf),
                ],
                umriss.as_deref().filter(|u| u.len() > 2),
            )
        }
        Ausschnitt::Um {
            x,
            y,
            abstand,
            breite,
        } => {
            let x = x.unwrap_or(0.5);
            (
                [
                    ((x - 0.02) * bf).max(0.0),
                    ((y - abstand * 0.75) * hf).max(0.0),
                    ((x - 0.02 + breite) * bf).min(bf),
                    ((y + abstand * 0.75) * hf).min(hf),
                ],
                None,
            )
        }
    };
    // `tuple(int(v) for v in box)`: gegen null abgeschnitten
    let [l, o, r, u] = kasten.map(|v| v as u32);
    if r <= l || u <= o {
        return RgbaImage::new(0, 0);
    }
    let mut c = imageops::crop_imm(bild, l, o, r - l, u - o).to_image();
    if let Some(umriss) = umriss {
        let punkte: Vec<(f64, f64)> = umriss
            .iter()
            .map(|[px, py]| (px * bf - f64::from(l), py * hf - f64::from(o)))
            .collect();
        umriss_zeichnen(&mut c, &punkte);
    }
    if hoehe == 0 || c.height() == hoehe {
        return c;
    }
    let f = f64::from(hoehe) / f64::from(c.height());
    let breite = ((f64::from(c.width()) * f) as u32).max(1);
    DynamicImage::ImageRgba8(c)
        .resize_exact(breite, hoehe, FilterType::Lanczos3)
        .into_rgba8()
}

fn umgebung(bild: &RgbaImage, y: f64, zeilen: f64, abstand: f64) -> RgbaImage {
    let (b, h) = bild.dimensions();
    let halb = (zeilen * abstand * f64::from(h)) as i64;
    let mitte = (y * f64::from(h)) as i64;
    let (oben, unten) = (mitte - halb, mitte + halb);
    let hoehe = (unten - oben).max(0) as u32;
    let mut voll = RgbaImage::from_pixel(b, hoehe, Rgba([255, 255, 255, 255]));
    let (von, bis) = (oben.max(0), unten.min(i64::from(h)));
    if bis > von {
        let stueck = imageops::crop_imm(bild, 0, von as u32, b, (bis - von) as u32);
        imageops::replace(&mut voll, &*stueck, 0, von - oben);
    }
    voll
}

/// Punkt-im-Vieleck (gerade-ungerade) für das Pixel `(x, y)`.
fn im_vieleck(punkte: &[(f64, f64)], x: f64, y: f64) -> bool {
    let mut innen = false;
    for (i, &(x1, y1)) in punkte.iter().enumerate() {
        let (x2, y2) = punkte[(i + 1) % punkte.len()];
        if (y1 > y) != (y2 > y) && x < x1 + (y - y1) / (y2 - y1) * (x2 - x1) {
            innen = !innen;
        }
    }
    innen
}

/// Außerhalb des Umrisses 72 % zu Weiß, dann die Linie `#2F7FD8` mit `max(1, Höhe / 45)`
/// Pixeln Breite (sammel.py:285-289).
fn umriss_zeichnen(c: &mut RgbaImage, punkte: &[(f64, f64)]) {
    let blass = |v: u8| {
        (f64::from(v) * (1.0 - BLASS) + 255.0 * BLASS)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    for (x, y, px) in c.enumerate_pixels_mut() {
        if !im_vieleck(punkte, f64::from(x), f64::from(y)) {
            *px = Rgba([blass(px[0]), blass(px[1]), blass(px[2]), px[3]]);
        }
    }
    let breite = (c.height() / 45).max(1);
    let farbe = Rgba([LINIE[0], LINIE[1], LINIE[2], 255]);
    for (i, &a) in punkte.iter().enumerate() {
        linie(c, a, punkte[(i + 1) % punkte.len()], breite, farbe);
    }
}

/// Strecke der Breite `breite` (bei 1 Pixel Schritt für Schritt, sonst als Rechteck).
fn linie(c: &mut RgbaImage, a: (f64, f64), b: (f64, f64), breite: u32, farbe: Rgba<u8>) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let laenge = dx.hypot(dy);
    if breite <= 1 {
        let schritte = laenge.ceil().max(1.0) as u32;
        for i in 0..=schritte {
            let t = f64::from(i) / f64::from(schritte);
            setzen(c, (a.0 + dx * t).round(), (a.1 + dy * t).round(), farbe);
        }
        return;
    }
    let (nx, ny) = if laenge > 0.0 {
        (
            -dy / laenge * f64::from(breite) / 2.0,
            dx / laenge * f64::from(breite) / 2.0,
        )
    } else {
        (0.0, f64::from(breite) / 2.0)
    };
    let ecken = [
        (a.0 + nx, a.1 + ny),
        (b.0 + nx, b.1 + ny),
        (b.0 - nx, b.1 - ny),
        (a.0 - nx, a.1 - ny),
    ];
    let von_x = ecken
        .iter()
        .map(|e| e.0)
        .fold(f64::MAX, f64::min)
        .floor()
        .max(0.0) as u32;
    let bis_x = ecken
        .iter()
        .map(|e| e.0)
        .fold(f64::MIN, f64::max)
        .ceil()
        .max(0.0) as u32;
    let von_y = ecken
        .iter()
        .map(|e| e.1)
        .fold(f64::MAX, f64::min)
        .floor()
        .max(0.0) as u32;
    let bis_y = ecken
        .iter()
        .map(|e| e.1)
        .fold(f64::MIN, f64::max)
        .ceil()
        .max(0.0) as u32;
    for y in von_y..=bis_y.min(c.height().saturating_sub(1)) {
        for x in von_x..=bis_x.min(c.width().saturating_sub(1)) {
            if im_vieleck(&ecken, f64::from(x), f64::from(y)) {
                c.put_pixel(x, y, farbe);
            }
        }
    }
}

fn setzen(c: &mut RgbaImage, x: f64, y: f64, farbe: Rgba<u8>) {
    if x >= 0.0 && y >= 0.0 && (x as u32) < c.width() && (y as u32) < c.height() {
        c.put_pixel(x as u32, y as u32, farbe);
    }
}

/// Median der Abstände aufeinanderfolgender Zeilen-`y` (`zeilenabstand`, sammel.py:298):
/// nur Zahlen als `y`, nur Abstände über 0,004, sortiert das Element bei `len / 2`; ohne
/// Abstand 0,035.
pub fn zeilenabstand(s: &Seite) -> f64 {
    let ys: Vec<f64> = (0..s.zeilen_anzahl())
        .filter_map(|i| s.zeile(i)?.get("y")?.as_f64())
        .collect();
    let mut ds: Vec<f64> = ys
        .windows(2)
        .map(|w| w[1] - w[0])
        .filter(|d| *d > 0.004)
        .collect();
    ds.sort_by(f64::total_cmp);
    ds.get(ds.len() / 2)
        .copied()
        .unwrap_or(ZEILENABSTAND_STANDARD)
}
