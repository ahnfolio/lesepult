//! Blockierende Arbeit außerhalb des Oberflächen-Threads.
//!
//! **Regel:** Die App liest und schreibt nie im Oberflächen-Thread. Jede Datei-Ein- und
//! -Ausgabe (Projekt öffnen, Seiten lesen, `ort::python_projekte`, Einstellungen laden
//! und speichern, den Ordner im Finder/Explorer zeigen) läuft als
//!
//! ```ignore
//! Task::perform(task::blockierend(move || arbeit()), Message::Ergebnis)
//! ```
//!
//! Die Kern-Funktionen mit Frist (`datei::mit_frist`, `datei::lesen`, …) blockieren
//! selbst bis zur Frist; auch sie werden nur innerhalb von [`blockierend`] aufgerufen.
//! Das Ergebnis kommt als eigene Nachricht zurück, so lassen sich alle Abläufe in Tests
//! ohne Laufzeit nachspielen.
//!
//! Ausnahmen nur für Tests: `App::mit_einstellungen` liest die übergebene Datei sofort,
//! `App::projekt_laden_sofort` liest ein Projekt und `App::speichern_sofort` speichert
//! synchron in diesem Thread.

use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;

use iced::futures::Stream;
use iced::futures::channel::{mpsc, oneshot};
use lesepult_kern::datei::{FristFehler, mit_frist_spaet};

/// Führt `arbeit` auf einem eigenen Thread aus; die Zukunft liefert ihr Ergebnis.
///
/// Stürzt die Arbeit ab (Panik) oder lässt sich der Thread nicht starten, endet die
/// Zukunft trotzdem: mit `Err(Text)`. Die Oberfläche bekommt so immer eine Nachricht und
/// kann den Fehler sichtbar melden, statt auf ein Ergebnis zu warten, das nie kommt.
/// Arbeit, die selbst `Result` liefert, flacht [`blockierend_ergebnis`] ab.
pub fn blockierend<T: Send + 'static>(
    arbeit: impl FnOnce() -> T + Send + 'static,
) -> impl Future<Output = Result<T, String>> {
    let (sender, empfaenger) = oneshot::channel();
    let gestartet = std::thread::Builder::new()
        .name("lesepult-arbeit".into())
        .spawn(move || {
            let ergebnis = catch_unwind(AssertUnwindSafe(arbeit)).map_err(|p| absturz_text(&*p));
            let _ = sender.send(ergebnis);
        });
    async move {
        if let Err(e) = gestartet {
            return Err(trf!(
                "Arbeits-Thread nicht gestartet: {e}",
                "Worker thread not started: {e}"
            ));
        }
        match empfaenger.await {
            Ok(ergebnis) => ergebnis,
            Err(_) => Err(tr!(
                "Arbeit im Hintergrund abgebrochen",
                "Background work cancelled"
            )
            .into()),
        }
    }
}

/// Wie [`blockierend`] für Arbeit, die selbst ein `Result` liefert: Ein Absturz wird zu
/// `Err(E::from(Text))`, das Ergebnis der Arbeit bleibt unverändert.
pub fn blockierend_ergebnis<T: Send + 'static, E: From<String> + Send + 'static>(
    arbeit: impl FnOnce() -> Result<T, E> + Send + 'static,
) -> impl Future<Output = Result<T, E>> {
    let zukunft = blockierend(arbeit);
    async move {
        match zukunft.await {
            Ok(ergebnis) => ergebnis,
            Err(text) => Err(E::from(text)),
        }
    }
}

/// Stand einer Arbeit mit Frist, deren Ergebnis auch spät noch zählt ([`mit_nachzuegler`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fortgang<T> {
    /// Die Frist ist um, die Arbeit läuft weiter; [`Fortgang::Fertig`] kommt noch.
    Dauert,
    /// Das Ergebnis, vor oder nach der Frist.
    Fertig(Result<T, String>),
}

/// Führt `arbeit` auf einem eigenen Thread aus. Der Strom liefert ihr Ergebnis; dauert sie länger
/// als `frist`, vorher einmal [`Fortgang::Dauert`]. Langsam ist nicht gescheitert: Ein Foto, das
/// die Nextcloud erst nach Minuten bringt, erscheint dann von selbst. Kommt nie etwas, bleibt es
/// bei `Dauert`, und die Arbeit zählt in `datei::haengende`.
pub fn mit_nachzuegler<T: Send + 'static>(
    frist: Duration,
    arbeit: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> impl Stream<Item = Fortgang<T>> + Send + 'static {
    let (sender, strom) = mpsc::unbounded();
    let fertig = |r: Result<Result<T, String>, FristFehler>| {
        Fortgang::Fertig(match r {
            Ok(ergebnis) => ergebnis,
            Err(_) => Err(tr!(
                "Die Arbeit im Hintergrund ist abgestürzt.",
                "The background work crashed."
            )
            .into()),
        })
    };
    std::thread::spawn(move || {
        // Das Tor hält ein spätes Ergebnis auf, bis `Dauert` verschickt ist.
        let (tor, offen) = std::sync::mpsc::channel::<()>();
        let spaet = sender.clone();
        let ergebnis = mit_frist_spaet(frist, arbeit, move |r| {
            let _ = offen.recv();
            let _ = spaet.unbounded_send(fertig(r));
        });
        let _ = sender.unbounded_send(match ergebnis {
            Err(FristFehler::Abgelaufen) => Fortgang::Dauert,
            r => fertig(r),
        });
        drop(tor);
    });
    strom
}

fn absturz_text(p: &(dyn std::any::Any + Send)) -> String {
    let grund = p
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| p.downcast_ref::<String>().cloned());
    match grund {
        Some(g) => trf!(
            "Die Arbeit im Hintergrund ist abgestürzt: {g}",
            "The background work crashed: {g}"
        ),
        None => tr!(
            "Die Arbeit im Hintergrund ist abgestürzt.",
            "The background work crashed."
        )
        .into(),
    }
}

#[cfg(test)]
mod tests {
    use super::{Fortgang, blockierend, blockierend_ergebnis, mit_nachzuegler};
    use iced::futures::StreamExt;
    use iced::futures::executor::block_on;
    use std::sync::mpsc;
    use std::time::Duration;

    /// Wartet auf die Zukunft in einem Thread, höchstens 10 s (ein Hängen wäre der Fehler).
    fn mit_frist<T: Send + 'static>(
        zukunft: impl std::future::Future<Output = T> + Send + 'static,
    ) -> Option<T> {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(block_on(zukunft));
        });
        rx.recv_timeout(Duration::from_secs(10)).ok()
    }

    #[test]
    fn nachzuegler_kommt_nach_der_frist() {
        let (frei, warten) = mpsc::channel::<()>();
        let mut strom = Box::pin(mit_nachzuegler(Duration::from_millis(50), move || {
            let _ = warten.recv();
            Ok(7)
        }));
        assert_eq!(block_on(strom.next()), Some(Fortgang::Dauert));
        frei.send(()).unwrap();
        assert_eq!(block_on(strom.next()), Some(Fortgang::Fertig(Ok(7))));
        assert_eq!(block_on(strom.next()), None);
    }

    #[test]
    fn nachzuegler_rechtzeitig_nur_das_ergebnis() {
        let frist = Duration::from_secs(20);
        let alle = |arbeit: fn() -> Result<u8, String>| {
            block_on(mit_nachzuegler(frist, arbeit).collect::<Vec<_>>())
        };
        assert_eq!(alle(|| Ok(7)), [Fortgang::Fertig(Ok(7))]);
        assert_eq!(
            alle(|| Err("x".into())),
            [Fortgang::Fertig(Err("x".into()))]
        );
        let absturz = alle(|| panic!("Absturz im Test"));
        assert!(
            matches!(absturz.as_slice(), [Fortgang::Fertig(Err(t))] if t.contains("abgestürzt"))
        );
    }

    #[test]
    fn laeuft_auf_eigenem_thread() {
        let hier = std::thread::current().id();
        let (dort, wert) = block_on(blockierend(|| (std::thread::current().id(), 41 + 1))).unwrap();
        assert_ne!(hier, dort);
        assert_eq!(wert, 42);
    }

    #[test]
    fn absturz_liefert_fehler_statt_zu_haengen() {
        let ergebnis = mit_frist(blockierend(|| -> u8 { panic!("Absturz im Test") }))
            .expect("die Zukunft darf nicht hängen");
        let text = ergebnis.unwrap_err();
        assert!(text.contains("abgestürzt"), "{text}");
        assert!(text.contains("Absturz im Test"), "{text}");
    }

    #[test]
    fn absturz_in_ergebnis_arbeit_wird_zum_fehlerwert() {
        let ergebnis = mit_frist(blockierend_ergebnis(|| -> Result<u8, String> {
            panic!("Absturz")
        }))
        .expect("die Zukunft darf nicht hängen");
        assert!(ergebnis.unwrap_err().contains("abgestürzt"));
        let ok = mit_frist(blockierend_ergebnis(|| Ok::<u8, String>(7))).unwrap();
        assert_eq!(ok, Ok(7));
    }
}
