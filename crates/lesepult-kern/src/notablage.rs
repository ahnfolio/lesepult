//! Notablage: Seiten, die nicht gespeichert werden konnten (gesperrt, Konflikt,
//! Fehler), damit keine Eingabe verloren geht. Python hat keine Entsprechung.
//!
//! Der Ordner wird übergeben; die App nimmt einen lokalen Ordner, nie Nextcloud.
//!
//! **Dateinamen:** Die Hauptdatei einer Seite heißt `<16 Hex-Zeichen von SHA-1 über
//! "projekt\0rel">.json`. Das überlebt `/` in `rel` und beliebige Projektnamen
//! (Sonderzeichen, Länge, Groß-/Kleinschreibung auf Windows und macOS). Daneben kann es
//! Nebendateien `<dieselben 16 Zeichen>.<Zusatz>.json` geben (R52): eine beiseitegelegte
//! Notfassung einer früheren Sitzung ([`Notablage::beiseitelegen`]) oder eine, die die App
//! eigens abgelegt hat. Mehrere Notfassungen je Seite sind also möglich; [`Notablage::liste`]
//! liefert alle.
//!
//! **Inhalt:** `{"id", "projekt", "rel", "erwartet", "seite_text"}`. `id` ist die Kennung
//! der Notfassung; sie bleibt beim Beiseitelegen gleich, so erkennt die App dieselbe
//! Notfassung unter einem anderen Namen wieder (ältere Dateien ohne `id`: an der Datei).
//! `seite_text` ist die Schreibweise der Seite (`Seite::zu_bytes`) als Zeichenkette
//! und wird beim Lesen wie jede Seitendatei geparst, so geht keine Zahl verloren.
//! `zeit` eines Eintrags ist die Änderungszeit der Datei (Beiseitelegen ändert sie nicht).

use crate::seite::Seite;
use crate::speichern::{sperre_benennen, umbenennen_wiederholt};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

/// Ordner mit Notfassungen.
#[derive(Debug, Clone)]
pub struct Notablage {
    ordner: PathBuf,
}

/// Eine abgelegte Seite samt dem `stand`, auf dem sie aufbaute.
#[derive(Debug, Clone)]
pub struct NotablageEintrag {
    pub projekt: String,
    pub rel: String,
    pub seite: Seite,
    /// `stand` der Datei beim Laden (`None`: ohne Konfliktprüfung).
    pub erwartet: Option<String>,
    /// Wann abgelegt (Änderungszeit der Notfassung).
    pub zeit: SystemTime,
    /// Kennung der Notfassung (`None`: ältere Datei ohne Kennung).
    pub id: Option<String>,
    /// Die Datei, aus der der Eintrag gelesen wurde.
    pub datei: PathBuf,
}

impl NotablageEintrag {
    /// Ist dies die Notfassung mit Kennung `id` (ohne Kennung: aus der Datei `datei`)?
    pub fn ist(&self, id: Option<&str>, datei: &Path) -> bool {
        match (self.id.as_deref(), id) {
            (Some(a), Some(b)) => a == b,
            (None, None) => self.datei == datei,
            _ => false,
        }
    }
}

impl Notablage {
    pub fn neu(ordner: PathBuf) -> Self {
        Notablage { ordner }
    }

    pub fn ordner(&self) -> &Path {
        &self.ordner
    }

    /// Hauptdatei der Seite.
    pub fn datei(&self, projekt: &str, rel: &str) -> PathBuf {
        self.ordner
            .join(format!("{}.json", schluessel_name(projekt, rel)))
    }

    /// Nebendatei der Seite: `<Name der Hauptdatei>.<zusatz>.json`.
    pub fn nebendatei(&self, projekt: &str, rel: &str, zusatz: &str) -> PathBuf {
        self.ordner
            .join(format!("{}.{zusatz}.json", schluessel_name(projekt, rel)))
    }

    /// Legt die Seite in ihrer Hauptdatei ab (ersetzt sie) mit einer neuen Kennung. Die App
    /// nimmt [`Notablage::schreiben`] und legt eine fremde Hauptdatei vorher beiseite.
    pub fn ablegen(
        &self,
        projekt: &str,
        rel: &str,
        seite: &Seite,
        erwartet: Option<&str>,
    ) -> std::io::Result<()> {
        let id = neue_kennung();
        self.schreiben(
            &self.datei(projekt, rel),
            &id,
            projekt,
            rel,
            seite,
            erwartet,
        )
    }

    /// Schreibt eine Notfassung mit Kennung `id` nach `ziel` (im Ordner der Notablage). Erst
    /// in eine Zwischendatei, dann umbenennen, damit nie eine halbe Datei liegt. Ist das Ziel
    /// gesperrt (Virenscanner), bis zu 25 Versuche wie bei den Seiten; blockiert dann etwa
    /// 20 s. Scheitert es, bleibt die alte Datei.
    pub fn schreiben(
        &self,
        ziel: &Path,
        id: &str,
        projekt: &str,
        rel: &str,
        seite: &Seite,
        erwartet: Option<&str>,
    ) -> std::io::Result<()> {
        self.schreiben_mit(
            ziel,
            id,
            (projekt, rel),
            seite,
            erwartet,
            &mut |von, nach| std::fs::rename(von, nach),
            &mut |d| std::thread::sleep(d),
        )
    }

    /// Wie [`Notablage::schreiben`] für die Seite (`projekt`, `rel`), mit austauschbarem
    /// Umbenennen und Warten (für Tests).
    #[allow(clippy::too_many_arguments)]
    pub fn schreiben_mit(
        &self,
        ziel: &Path,
        id: &str,
        (projekt, rel): (&str, &str),
        seite: &Seite,
        erwartet: Option<&str>,
        umbenennen: &mut dyn FnMut(&Path, &Path) -> std::io::Result<()>,
        warten: &mut dyn FnMut(Duration),
    ) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.ordner)?;
        let inhalt = json!({
            "id": id,
            "projekt": projekt,
            "rel": rel,
            "erwartet": erwartet,
            "seite_text": String::from_utf8_lossy(&seite.zu_bytes()),
        });
        static ZAEHLER: AtomicU64 = AtomicU64::new(0);
        let tmp = ziel.with_extension(format!(
            "{}-{}.tmp",
            std::process::id(),
            ZAEHLER.fetch_add(1, Ordering::Relaxed)
        ));
        let geschrieben = (|| {
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(&serde_json::to_vec_pretty(&inhalt)?)?;
            // Erst auf der Platte, dann umbenennen: nach einem Absturz liegt nie eine leere
            // oder halbe Notfassung unter dem richtigen Namen.
            f.sync_all()
        })();
        geschrieben
            .and_then(|()| {
                umbenennen_wiederholt(&tmp, ziel, umbenennen, warten).map_err(sperre_benennen)
            })
            .inspect_err(|_| {
                let _ = std::fs::remove_file(&tmp);
            })
    }

    /// R52: Legt die Datei `datei` (im Ordner der Notablage) unter einem neuen, freien Namen
    /// `<Stamm>.<zusatz>.json` (bei Bedarf `<zusatz>-2`, `-3`, …) daneben, ohne sie zu lesen
    /// und ohne je eine andere Datei zu ersetzen; Inhalt und Änderungszeit bleiben. Liefert
    /// den neuen Namen.
    pub fn beiseitelegen(&self, datei: &Path, zusatz: &str) -> std::io::Result<PathBuf> {
        self.beiseitelegen_mit(datei, zusatz, |p| std::fs::remove_file(p))
    }

    /// Wie [`Notablage::beiseitelegen`], mit eigenem Löschen (Tests). Scheitert nach dem
    /// harten Link das Löschen des alten Namens, wird der Link wieder entfernt und der
    /// Fehler gemeldet: nie bleiben zwei Namen derselben Notfassung (Runde 5).
    fn beiseitelegen_mit(
        &self,
        datei: &Path,
        zusatz: &str,
        loeschen: impl Fn(&Path) -> std::io::Result<()>,
    ) -> std::io::Result<PathBuf> {
        let stamm = datei
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        for n in 1..1000 {
            let name = if n == 1 {
                format!("{stamm}.{zusatz}.json")
            } else {
                format!("{stamm}.{zusatz}-{n}.json")
            };
            let ziel = self.ordner.join(name);
            // Ein harter Link scheitert, wenn das Ziel schon da ist: nie ersetzen.
            match std::fs::hard_link(datei, &ziel) {
                Ok(()) => {
                    return match loeschen(datei) {
                        Ok(()) => Ok(ziel),
                        // Der alte Name ist inzwischen weg (zweite Sitzung, Nutzer): der neue
                        // ist der einzige – er bleibt (A-M6, nie die letzte Fassung löschen).
                        Err(e)
                            if e.kind() == std::io::ErrorKind::NotFound
                                || std::fs::symlink_metadata(datei).is_err() =>
                        {
                            Ok(ziel)
                        }
                        Err(e) => {
                            // Zurück: der neue Name verschwindet, der alte bleibt.
                            if let Err(e2) = std::fs::remove_file(&ziel) {
                                return Err(std::io::Error::other(trf!(
                                    "{e}; der zweite Name {} ließ sich nicht entfernen: {e2}",
                                    "{e}; the second name {} could not be removed: {e2}",
                                    ziel.display()
                                )));
                            }
                            Err(e)
                        }
                    };
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(e),
                // Ohne harte Links (manche Dateisysteme): umbenennen, wenn das Ziel frei ist.
                Err(_) if std::fs::symlink_metadata(&ziel).is_err() => {
                    umbenennen_wiederholt(
                        datei,
                        &ziel,
                        &mut |von, nach| {
                            // Beim Warten kann dort etwas entstanden sein: nie ersetzen.
                            if std::fs::symlink_metadata(nach).is_ok() {
                                return Err(std::io::ErrorKind::AlreadyExists.into());
                            }
                            std::fs::rename(von, nach)
                        },
                        &mut |d| std::thread::sleep(d),
                    )
                    .map_err(sperre_benennen)?;
                    return Ok(ziel);
                }
                Err(_) => continue,
            }
        }
        Err(std::io::Error::other(tr!(
            "kein freier Name in der Notablage",
            "no free name in the emergency storage"
        )))
    }

    /// Entfernt die Notfassung mit Kennung `id` (ohne Kennung: die Datei selbst) aus der
    /// Datei `pfad`, aber nur, wenn dort jetzt genau diese Notfassung von (`projekt`, `rel`)
    /// liegt; sonst bleibt alles, wie es ist. `Ok(true)`: entfernt.
    pub fn notfassung_entfernen(
        &self,
        pfad: &Path,
        id: Option<&str>,
        projekt: &str,
        rel: &str,
    ) -> std::io::Result<bool> {
        if pfad.parent() != Some(self.ordner.as_path()) {
            return Ok(false);
        }
        match eintrag_lesen(pfad) {
            Ok(Some(e)) if e.projekt == projekt && e.rel == rel && e.ist(id, pfad) => {
                std::fs::remove_file(pfad)?;
                Ok(true)
            }
            Ok(_) => Ok(false),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }
}

/// Eine neue, zufällige Kennung (für Notfassungen und Sitzungen der App).
pub fn neue_kennung() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// 16 Hex-Zeichen von SHA-1 über `projekt\0rel`.
fn schluessel_name(projekt: &str, rel: &str) -> String {
    let mut h = Sha1::new();
    h.update(projekt.as_bytes());
    h.update([0]);
    h.update(rel.as_bytes());
    h.finalize()
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl Notablage {
    /// Entfernt die Hauptdatei der Seite; fehlt sie, passiert nichts.
    pub fn entfernen(&self, projekt: &str, rel: &str) {
        let _ = std::fs::remove_file(self.datei(projekt, rel));
    }

    /// Alle lesbaren Notfassungen (Haupt- und Nebendateien, mehrere je Seite möglich),
    /// älteste zuerst. Unlesbares wird übersprungen ([`Notablage::unlesbare`]).
    pub fn liste(&self) -> Vec<NotablageEintrag> {
        let Ok(es) = std::fs::read_dir(&self.ordner) else {
            return Vec::new();
        };
        let mut l: Vec<NotablageEintrag> = es
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| eintrag_lesen(&e.path()).ok().flatten())
            .collect();
        l.sort_by(|a, b| (a.zeit, &a.projekt, &a.rel).cmp(&(b.zeit, &b.projekt, &b.rel)));
        l
    }
}

impl Notablage {
    /// Dateien `*.json` im Ordner, die sich nicht als Notfassung lesen lassen (kaputt oder
    /// fremd); [`Notablage::liste`] übergeht sie. Die App zeigt sie an, damit sie nicht
    /// unbemerkt liegen bleiben.
    pub fn unlesbare(&self) -> Vec<PathBuf> {
        let Ok(es) = std::fs::read_dir(&self.ordner) else {
            return Vec::new();
        };
        let mut l: Vec<PathBuf> = es
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension().is_some_and(|x| x == "json")
                    && p.is_file()
                    && match eintrag_lesen(p) {
                        Ok(Some(_)) => false,
                        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
                        Ok(None) => true,
                    }
            })
            .collect();
        l.sort();
        l
    }

    /// Löscht eine unlesbare Datei der Notablage. Nur eine Datei direkt in ihrem Ordner, und
    /// nur wenn sie jetzt noch unlesbar ist (inzwischen kann dort eine echte Notfassung
    /// liegen); sonst ein Fehler, und nichts wird gelöscht.
    pub fn unlesbar_entfernen(&self, pfad: &std::path::Path) -> std::io::Result<()> {
        if pfad.parent() != Some(self.ordner.as_path()) || !pfad.is_file() {
            return Err(std::io::Error::other(tr!(
                "Datei liegt nicht in der Notablage",
                "File is not in the emergency storage"
            )));
        }
        // Gelöscht wird nur ungültiger Inhalt; bei jedem Fehler der Platte (etwa einer
        // Sperre durch einen Virenscanner) bleibt die Datei (Runde 5).
        match eintrag_lesen(pfad) {
            Ok(None) => std::fs::remove_file(pfad),
            Ok(Some(_)) => Err(std::io::Error::other(tr!(
                "Die Datei ist inzwischen eine lesbare Notfassung und bleibt",
                "The file has become a readable emergency copy in the meantime and stays"
            ))),
            Err(_) => Err(std::io::Error::other(tr!(
                "Die Datei ist gerade nicht lesbar – später erneut versuchen",
                "The file cannot be read right now – try again later"
            ))),
        }
    }
}

/// Liest eine Notfassung: `Err` bei einem Fehler der Platte (etwa: Datei fehlt), `Ok(None)`,
/// wenn die Datei da ist, sich aber nicht als Notfassung lesen lässt (unlesbar).
pub fn eintrag_lesen(pfad: &Path) -> std::io::Result<Option<NotablageEintrag>> {
    let zeit = std::fs::metadata(pfad)?.modified()?;
    let bytes = std::fs::read(pfad)?;
    let Ok(j) = serde_json::from_slice::<Value>(&bytes) else {
        return Ok(None);
    };
    let text = |k: &str| j.get(k)?.as_str().map(str::to_owned);
    let (Some(projekt), Some(rel), Some(seite_text)) =
        (text("projekt"), text("rel"), text("seite_text"))
    else {
        return Ok(None);
    };
    let Ok(seite) = Seite::aus_bytes(seite_text.as_bytes()) else {
        return Ok(None);
    };
    Ok(Some(NotablageEintrag {
        projekt,
        rel,
        seite,
        erwartet: text("erwartet"),
        zeit,
        id: text("id"),
        datei: pfad.to_path_buf(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runde 5, Klein c: Scheitert nach dem harten Link das Löschen des alten Namens, bleibt
    /// kein zweiter Name, und es gibt auch keinen Link unter `-2`.
    #[test]
    fn beiseitelegen_ohne_loeschen_laesst_keinen_zweiten_namen() {
        let t = tempfile::tempdir().unwrap();
        let n = Notablage::neu(t.path().to_path_buf());
        let haupt = n.ordner().join("abc.json");
        std::fs::write(&haupt, b"{}").unwrap();
        let fehler = n
            .beiseitelegen_mit(&haupt, "zeit", |_| {
                Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
            })
            .unwrap_err();
        assert_eq!(fehler.kind(), std::io::ErrorKind::PermissionDenied);
        let namen: Vec<_> = std::fs::read_dir(t.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(namen, vec![std::ffi::OsString::from("abc.json")]);
        // Ein neuer Versuch nimmt wieder den ersten Namen.
        let neu = n.beiseitelegen(&haupt, "zeit").unwrap();
        assert_eq!(neu, n.ordner().join("abc.zeit.json"));
        assert!(!haupt.exists());
    }

    /// Schluss-Review A-M6: Ist der alte Name inzwischen weg, als das Löschen scheitert,
    /// bleibt der neue (die einzige Fassung) stehen.
    #[test]
    fn beiseitelegen_loescht_nie_den_letzten_namen() {
        let t = tempfile::tempdir().unwrap();
        let n = Notablage::neu(t.path().to_path_buf());
        let haupt = n.ordner().join("abc.json");
        std::fs::write(&haupt, b"{\"a\": 1}").unwrap();
        let ziel = n
            .beiseitelegen_mit(&haupt, "zeit", |p| {
                // Eine zweite Sitzung entfernt den alten Namen gerade jetzt.
                std::fs::remove_file(p)?;
                Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
            })
            .expect("der neue Name bleibt");
        assert_eq!(std::fs::read(&ziel).unwrap(), b"{\"a\": 1}");
    }
}
