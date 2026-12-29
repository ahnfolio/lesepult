//! Speichern im Hintergrund, Notablage und „erst speichern, dann wechseln oder
//! schließen“ (Regel R38 neu).
//!
//! **Ablauf** (wie `geaendert`/`speichere` in pruefen.html:1011-1053): Jede Änderung geht
//! über [`OffeneSeite::aendern`]; gleich danach ruft die App [`OffeneSeite::geaendert`]
//! (Rückgängig-Schritt, „in Bearbeitung“, Speicherzeitpunkt `jetzt + 1,2 s`) und legt
//! die Seite in die Notablage ([`NotablageDienst`], im Hintergrund). `Takt` (alle 250 ms,
//! `iced::time::every`) startet das Speichern, sobald es fällig ist; es läuft über
//! `task::blockierend` (nie im Oberflächen-Thread), höchstens ein Vorgang je Seite. Vorher bekommen fehlende Zeilen und Einträge ihre ids (`ids_vergeben`, nur in
//! dieser Seite). Das Ergebnis kommt als `Gespeichert` zurück.
//!
//! **Zustände** ([`SpeicherStatus`]): `Sauber` → (Änderung) `Offen` → (fällig) `Laeuft`
//! → `Gespeichert(hh:mm)`, oder `Fehler` (neuer Versuch nach 5 s, pruefen.html:1051), oder
//! `Konflikt` (pausiert, Dialog, siehe [`crate::konflikt`]). Eine Änderung während
//! `Laeuft` bekommt eine neue Revision: Das Ergebnis setzt `geaendert` nur zurück, wenn
//! seine Revision noch die der Seite ist; sonst bleibt die Seite offen und wird beim
//! nächsten Takt wieder gespeichert. Ohne Änderung wird nie gespeichert.
//!
//! **Hängender Schreiber (R44):** Der Speichervorgang läuft ohne äußere Frist, damit nie
//! ein verwaister Schreiber neben einem neuen schreibt. Ist er nach der Frist der
//! Einstellungen plus [`SPEICHER_FRIST_ZUSATZ`] nicht zurück, zeigt die Titelzeile
//! [`HAENGT`] (`SpeicherStatus::Haengt`); ein neuer Vorgang für die Seite startet erst,
//! wenn das echte Ergebnis da ist. Die laufenden Schreiber führt die App selbst
//! ([`LaufenderSchreiber`], Schlüssel daten-Pfad und `rel`), unabhängig von Tab und Seite
//! (R49): Auch nach „Verwerfen und …“ startet für die Seite kein zweiter Schreiber und
//! kein „Wiederherstellen“, bis der frühere fertig ist (ein spätes `Ok` wird übernommen, ein spätes `Err` führt
//! zum gewöhnlichen neuen Versuch). Jeder Versuch merkt sich den `stand` seiner Bytes: Meldet
//! ein späterer Versuch einen Konflikt und hat die Platte genau diesen `stand`, hat der
//! frühere Versuch geschrieben, und es ist kein Konflikt.
//!
//! **Notablage:** `<Ordner der Einstellungen>/notablage/` (in Tests unter `tempfile`).
//! Geschrieben bei jeder Änderung, entfernt nach erfolgreichem Speichern derselben
//! Revision. Aufträge laufen nacheinander; je Seite schreibt nur der neueste, ältere werden
//! übersprungen (so geht der letzte Stand nie verloren). Beim Start bietet die App die
//! Einträge an („Wiederherstellen“/„Verwerfen“), auch unlesbare Dateien (nur
//! „Verwerfen“). Wird eine Seite geöffnet, für die eine Notfassung bekannt ist (vom Start
//! oder nach „Verwerfen und …“), bietet die App sie sofort an; bis zur Entscheidung sind
//! Änderungen an der Seite gesperrt (R45), so wird eine Notfassung nie still
//! überschrieben. Schließen und Beenden warten, bis die Aufträge der Notablage für die
//! betroffenen Seiten fertig sind (R46). pruefen.html hat keine Notablage.
//!
//! **Mehrere Notfassungen je Seite (R52):** Eine Notfassung einer früheren Sitzung wird nie
//! ersetzt, auch wenn das Lesen beim Start über die Frist hinaus hängt und die Seite
//! inzwischen geändert wird: Vor dem ersten Schreiben der Hauptdatei einer Seite in dieser
//! Sitzung legt [`NotablageDienst`] eine vorhandene Datei beiseite und die App liest sie
//! nach. Das Angebot hält alle Notfassungen (neueste zuerst); die neueste noch nicht
//! entschiedene ist das Angebot der Seite, die anderen bleiben gelistet, bis sie verworfen
//! oder wiederhergestellt sind. „Verwerfen und …“ legt die Seite als eigene Notfassung in
//! eine eigene Datei. Unlesbare Dateien bleiben gelistet und werden nur auf „Verwerfen“
//! gelöscht.
//!
//! **Wechseln und Schließen** (Seite öffnen, auch dieselbe und „Erneut versuchen“,
//! Blättern, Tab schließen, Fenster schließen, „Lesepult beenden“): erst speichern und
//! auf das Ergebnis warten ([`App::nach_speichern`]); bei Erfolg weiter, bei einem
//! Fehler der Dialog „Nicht gespeichert – trotzdem …?“, bei einem Konflikt erst der
//! Konfliktdialog (kein Wechsel). Wie `oeffne`/`wechsleProjekt` in pruefen.html:514, 677.
//! Solange gewartet wird, steht „Wird vor dem Schließen gespeichert …“ da; ein neuer
//! Wunsch ersetzt den wartenden (mit Meldung). Hängt der Schreiber, kommt nach der Frist
//! der Dialog „Nicht gespeichert – trotzdem …?“.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use iced::widget::{Column, button, column, row};
use iced::{Alignment, Element, Length, Task};
use lesepult_kern::format::{formatieren, stand};
use lesepult_kern::ids;
use lesepult_kern::notablage::{Notablage, NotablageEintrag, eintrag_lesen, neue_kennung};
use lesepult_kern::ort::Projekt;
use lesepult_kern::seite::{Seite, SeitenStand};
use lesepult_kern::speichern::{SpeicherFehler, speichern};

use crate::app::{App, Dialog, Message, Schliessen, Tab, Workspace};
use crate::pruefen::VERSUCHE_MERKEN;
use crate::task::blockierend;
use gestalt::{klein, stil, t};

/// Pause nach der letzten Änderung bis zum Speichern (pruefen.html:1019).
pub const SPEICHER_PAUSE: Duration = Duration::from_millis(1200);
/// Neuer Versuch nach einem Fehler (pruefen.html:1051).
pub const WIEDERHOLEN_NACH: Duration = Duration::from_secs(5);
/// Abstand der `Takt`-Nachrichten.
pub const TAKT: Duration = Duration::from_millis(250);
/// Zusätzlich zur Frist der Einstellungen: so lange darf das Speichern dauern, bevor die
/// App [`HAENGT`] zeigt (die 25 Umbenenn-Versuche des Kerns warten zusammen etwa 19 s).
pub const SPEICHER_FRIST_ZUSATZ: Duration = Duration::from_secs(25);

/// Meldung bei der ersten Änderung einer nicht begonnenen Seite (pruefen.html:1013).
pub const IN_BEARBEITUNG: sprache::Wort = sprache::Wort::neu(
    "Seite ist jetzt „in Bearbeitung“",
    "Page is now “in progress”",
);

/// Status, wenn der Schreiber über die Frist hinaus nicht zurück ist (R44, R47).
pub const HAENGT: sprache::Wort = sprache::Wort::neu(
    "Speichern dauert … (der Speicherort antwortet nicht)",
    "Saving takes a while … (the storage location is not responding)",
);

/// Meldung, solange vor dem Schließen gespeichert wird.
pub const VOR_DEM_SCHLIESSEN: sprache::Wort = sprache::Wort::neu(
    "Wird vor dem Schließen gespeichert …",
    "Saving before closing …",
);

/// R45: Meldung, wenn eine Änderung abgelehnt wird, weil über die Notfassung der Seite noch
/// nicht entschieden ist.
pub const NOTFASSUNG_OFFEN: sprache::Wort = sprache::Wort::neu(
    "Für diese Seite liegt eine Notfassung vor – erst wiederherstellen oder verwerfen",
    "There is an emergency copy of this page – restore or discard it first",
);

/// R49: Status und Meldung, solange ein früherer Schreiber derselben Seite läuft.
pub const FRUEHER_LAEUFT: sprache::Wort = sprache::Wort::neu(
    "Ein früherer Speichervorgang dieser Seite läuft noch …",
    "An earlier save of this page is still running …",
);

/// R50: Meldung, wenn eine Änderung abgelehnt wird, weil die Notablage beim Start noch
/// gelesen wird.
pub const NOTABLAGE_LIEST: sprache::Wort = sprache::Wort::neu(
    "Die Notablage wird noch gelesen …",
    "The emergency storage is still being read …",
);

/// Klein b (Runde 3): Meldung, wenn das Lesen der Notablage beim Start die Frist
/// überschreitet.
pub const NOTABLAGE_HAENGT: sprache::Wort = sprache::Wort::neu(
    "Die Notablage ist gerade nicht lesbar (der Speicherort antwortet nicht) – Änderungen werden angenommen; Notfassungen werden angeboten, sobald sie lesbar ist",
    "The emergency storage cannot be read right now (the storage location is not responding) – changes are accepted; emergency copies are offered as soon as it can be read",
);

/// R49: Ein laufender Schreiber, geführt in der App mit dem Schlüssel (daten-Pfad, `rel`),
/// unabhängig von Tab und offener Seite. Solange er läuft, startet für denselben Schlüssel
/// kein Speichern und kein „Wiederherstellen“; `gespeichert` entfernt ihn immer.
#[derive(Debug, Clone)]
pub struct LaufenderSchreiber {
    pub schluessel: NotablageSchluessel,
    /// Revision des Versuchs (global eindeutig).
    pub revision: u64,
    /// Der `stand`, den der Schreiber auf der Platte erwartet hat.
    pub erwartet: Option<String>,
    pub seit: Instant,
    /// Marke der eigenen Notfassungen beim Start (Klein b, Runde 5): Nur eine danach
    /// entstandene baut auf diesem Versuch auf.
    pub marke: u64,
    pub frist: Duration,
    /// Über die Frist hinaus ([`HAENGT`]).
    pub haengt: bool,
}
/// D-I4: Ein Schreiber für eine andere Seite (Fundstellen, „Zuschnitt für folgende
/// Seiten“). Solange er läuft, startet für dieselbe Seite kein Speichern (wie R49), und
/// Schließen wartet auf ihn (D-I2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FremderSchreiber {
    pub nr: u64,
    pub tab: u64,
    pub schluessel: NotablageSchluessel,
}

/// D-C1: Titel des Dialogs, wenn Schließen über die Frist auf Hintergrundarbeit wartet.
pub const NOTABLAGE_ANTWORTET_NICHT: sprache::Wort = sprache::Wort::neu(
    "Die Notablage antwortet nicht – trotzdem schließen?",
    "The emergency storage is not responding – close anyway?",
);

/// D-C2: Meldung, wenn ein Eintrag im Nachschlagen ohne Stichwort das Schließen aufhält.
pub const NACHSCHLAG_OHNE_STICHWORT: sprache::Wort = sprache::Wort::neu(
    "Ein Eintrag im Nachschlagen ist nicht gespeichert (ohne Stichwort) – erst ein Stichwort eingeben oder verwerfen.",
    "An entry in the reference is not saved (no headword) – enter a headword first or discard it.",
);

/// D-C2: Meldung, wenn das Speichern eines Eintrags im Nachschlagen beim Schließen scheitert.
pub const NACHSCHLAG_NICHT_GESPEICHERT: sprache::Wort = sprache::Wort::neu(
    "Ein Eintrag im Nachschlagen ließ sich nicht speichern – das Schließen ist abgebrochen.",
    "An entry in the reference could not be saved – closing was cancelled.",
);

/// Zustand des Speicherns einer offenen Seite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpeicherStatus {
    /// Nichts zu speichern, noch nicht gespeichert.
    Sauber,
    /// Änderungen warten auf das Speichern.
    Offen,
    /// Ein Speichervorgang läuft.
    Laeuft,
    /// Der Speichervorgang ist über die Frist hinaus nicht zurück ([`HAENGT`]).
    Haengt,
    /// Ein früherer Schreiber derselben Seite läuft noch (R49, [`FRUEHER_LAEUFT`]); wenn er
    /// endet, wird gespeichert.
    FrueherLaeuft,
    /// Zuletzt gespeichert um (hh:mm).
    Gespeichert(String),
    /// Speichern ist gescheitert; neuer Versuch um `naechster_versuch`.
    Fehler {
        text: String,
        naechster_versuch: Instant,
    },
    /// Die Datei wurde anderswo geändert: Speichern pausiert, bis der Konflikt gelöst ist.
    Konflikt,
}

impl SpeicherStatus {
    /// Text in der Titelzeile wie `status()` in pruefen.html:1021-1026: „Änderungen
    /// offen“, „Gespeichert 14:02“, „Nicht gespeichert: …“; im Konflikt „Konflikt“.
    pub fn text(&self) -> Option<String> {
        match self {
            SpeicherStatus::Sauber => None,
            SpeicherStatus::Offen | SpeicherStatus::Laeuft => {
                Some(tr!("Änderungen offen", "Unsaved changes").into())
            }
            SpeicherStatus::Gespeichert(z) => Some(trf!("Gespeichert {z}", "Saved {z}")),
            SpeicherStatus::Fehler { text, .. } => {
                Some(trf!("Nicht gespeichert: {text}", "Not saved: {text}"))
            }
            SpeicherStatus::Haengt => Some(HAENGT.t().into()),
            SpeicherStatus::FrueherLaeuft => Some(FRUEHER_LAEUFT.t().into()),
            SpeicherStatus::Konflikt => Some(tr!("Konflikt", "Conflict").into()),
        }
    }

    /// Braucht die Seite Aufmerksamkeit (Fehler, Hängen, Konflikt)? Dann trägt ihr Tab eine
    /// Warnung, auch im Hintergrund.
    pub fn warnung(&self) -> bool {
        matches!(
            self,
            SpeicherStatus::Fehler { .. } | SpeicherStatus::Haengt | SpeicherStatus::Konflikt
        )
    }
}

/// Uhr der App: `Instant` für die Zeitpunkte, Datum und Uhrzeit für `bearbeitet`, die
/// Sicherungen und „Gespeichert hh:mm“. In Tests fest gestellt ([`Uhr::stellen`]).
#[derive(Debug, Clone, Default)]
pub struct Uhr {
    fest: Arc<Mutex<Option<(Instant, jiff::civil::DateTime)>>>,
}

impl Uhr {
    /// Stellt die Uhr fest (nur Tests): `zeit` wie `2026-12-04T14:02:05` (Ortszeit).
    pub fn stellen(&self, jetzt: Instant, zeit: &str) {
        let dt: jiff::civil::DateTime = zeit.parse().expect("Zeit wie 2026-12-04T14:02:05");
        *self.fest.lock().unwrap_or_else(|e| e.into_inner()) = Some((jetzt, dt));
    }

    fn fest(&self) -> Option<(Instant, jiff::civil::DateTime)> {
        *self.fest.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn jetzt(&self) -> Instant {
        self.fest().map_or_else(Instant::now, |(i, _)| i)
    }

    /// Ortszeit.
    fn ortszeit(&self) -> jiff::civil::DateTime {
        self.fest()
            .map_or_else(|| jiff::ZonedDateTime::now().datetime(), |(_, d)| d)
    }

    /// Datum für `bearbeitet` (JJJJ-MM-TT) wie `new Date().toISOString().slice(0, 10)` in
    /// pruefen.html:1014, also in UTC; fest gestellt der Tag der gestellten Zeit.
    pub fn heute(&self) -> String {
        match self.fest() {
            Some((_, d)) => d.strftime("%Y-%m-%d").to_string(),
            None => jiff::Timestamp::now().strftime("%Y-%m-%d").to_string(),
        }
    }

    /// Zeitstempel der Sicherungen `JJJJMMTT-HHMMSS` (Ortszeit, wie `time.strftime` in
    /// pruefen.py:142).
    pub fn stempel(&self) -> String {
        self.ortszeit().strftime("%Y%m%d-%H%M%S").to_string()
    }

    /// „14:02“ (wie `toLocaleTimeString("de-DE", …)`, pruefen.html:1043).
    pub fn uhrzeit(&self) -> String {
        self.ortszeit().strftime("%H:%M").to_string()
    }
}

/// Zeit einer Notfassung für die Anzeige („04.12.2026 14:02“, Ortszeit).
pub fn zeit_text(zeit: SystemTime) -> String {
    jiff::Timestamp::try_from(zeit)
        .map(|ts| {
            ts.to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime(tr!("%d.%m.%Y %H:%M", "%Y-%m-%d %H:%M"))
                .to_string()
        })
        .unwrap_or_default()
}

/// Wie eine Seite geschrieben wird: Projekt, `rel`, Seite, erwarteter `stand`, Zeitstempel
/// der Sicherung → neuer `stand`. Standard ist `speichern::speichern` des Kerns; Tests setzen
/// einen ein, der über `speichern_mit` Sperre oder Fehler vortäuscht.
pub type Schreiber = Arc<
    dyn Fn(&Projekt, &str, &Seite, Option<&str>, &str) -> Result<String, SpeicherFehler>
        + Send
        + Sync,
>;

/// Der Schreiber des Kerns (`speichern::speichern`).
pub fn standard_schreiber() -> Schreiber {
    Arc::new(speichern)
}

/// Schlüssel einer Notfassung: (Projekt, `rel`).
pub type NotablageSchluessel = (String, String);

/// Kennung einer Notfassung: ihre `id` (ohne: die Datei, aus der sie gelesen wurde).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Kennung {
    pub id: Option<String>,
    pub datei: PathBuf,
}

impl Kennung {
    pub fn von(e: &NotablageEintrag) -> Kennung {
        Kennung {
            id: e.id.clone(),
            datei: e.datei.clone(),
        }
    }
}

/// Was der Dienst über die Dateien der Notablage weiß (R52).
#[derive(Debug, Default)]
struct Belegung {
    /// Seiten, deren Hauptdatei diese Sitzung geschrieben hat (mit ihrer Kennung). Nur
    /// diese Hauptdateien darf die Sitzung ersetzen oder entfernen; jede andere ist eine
    /// Notfassung einer früheren Sitzung und wird vor dem ersten Schreiben beiseitegelegt.
    eigene: HashMap<NotablageSchluessel, String>,
    /// Wiederhergestellte Notfassungen je Seite, mit der Nummer des ersten Auftrags, der
    /// ihren Inhalt trägt (vorgemerkt vor ihm): Ihre Datei wird entfernt, sobald ein solcher
    /// Auftrag die Hauptdatei oder eine eigens abgelegte Notfassung geschrieben oder nach
    /// dem Speichern aufgeräumt hat.
    abloesen: HashMap<NotablageSchluessel, Vec<(Kennung, u64)>>,
    /// Beiseitegelegte Dateien: alter Name → neue Namen.
    verschoben: HashMap<PathBuf, Vec<PathBuf>>,
    /// Entschiedene Notfassungen (verworfen oder wiederhergestellt): nie wieder angeboten,
    /// eine eigene wird nicht mehr geschrieben.
    erledigt: HashSet<Kennung>,
}

impl Belegung {
    /// Ist die Notfassung entschieden? Mit Kennung an der Kennung (auch unter einem neuen
    /// Namen), ohne an der Datei.
    fn ist_erledigt(&self, id: Option<&str>, datei: &Path) -> bool {
        self.erledigt.iter().any(|k| match (k.id.as_deref(), id) {
            (Some(a), Some(b)) => a == b,
            (None, None) => {
                k.datei == datei
                    || self
                        .verschoben
                        .get(&k.datei)
                        .is_some_and(|l| l.iter().any(|p| p == datei))
            }
            _ => false,
        })
    }
}

/// Die Reihe der Aufträge (Runde 5): Jeder Auftrag zieht beim Einreihen eine Nummer und
/// läuft erst, wenn alle früheren fertig sind, also genau in der Reihenfolge des
/// Einreihens und immer nur einer.
#[derive(Debug, Default)]
struct Reihe {
    /// Nummer des nächsten Auftrags.
    naechste: u64,
    /// Nummer des Auftrags, der jetzt dran ist.
    dran: u64,
    /// Fertige Aufträge nach `dran` (ein Auftrag, dessen Thread nie startete, gilt als
    /// fertig, sobald seine Arbeit verworfen ist).
    fertig: std::collections::BTreeSet<u64>,
}

type Warteschlange = Arc<(Mutex<Reihe>, std::sync::Condvar)>;

/// Platz eines Auftrags in der [`Reihe`]; beim Aufgeben (auch ohne zu laufen) ist er fertig.
#[derive(Debug)]
struct Platz {
    reihe: Warteschlange,
    nr: u64,
}

impl Platz {
    fn ziehen(reihe: &Warteschlange) -> Platz {
        let mut r = reihe.0.lock().unwrap_or_else(|e| e.into_inner());
        let nr = r.naechste;
        r.naechste += 1;
        Platz {
            reihe: reihe.clone(),
            nr,
        }
    }

    /// Wartet, bis alle früheren Aufträge fertig sind.
    fn warten(&self) {
        let mut r = self.reihe.0.lock().unwrap_or_else(|e| e.into_inner());
        while r.dran != self.nr {
            r = self.reihe.1.wait(r).unwrap_or_else(|e| e.into_inner());
        }
    }
}

impl Drop for Platz {
    fn drop(&mut self) {
        let mut r = self.reihe.0.lock().unwrap_or_else(|e| e.into_inner());
        r.fertig.insert(self.nr);
        loop {
            let dran = r.dran;
            if !r.fertig.remove(&dran) {
                break;
            }
            r.dran += 1;
        }
        self.reihe.1.notify_all();
    }
}

/// Was ein Auftrag der Notablage braucht (läuft allein, in der Reihe des Dienstes).
#[derive(Debug, Clone)]
struct Ablage {
    notablage: Notablage,
    belegung: Arc<Mutex<Belegung>>,
}

impl Ablage {
    fn belegung(&self) -> std::sync::MutexGuard<'_, Belegung> {
        self.belegung.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Wo die Notfassung `k` liegen kann: ihre Datei oder, beiseitegelegt, deren neue Namen.
    fn orte(&self, k: &Kennung) -> Vec<PathBuf> {
        let mut orte = vec![k.datei.clone()];
        if let Some(neu) = self.belegung().verschoben.get(&k.datei) {
            orte.extend(neu.iter().cloned());
        }
        orte
    }

    /// Entfernt genau die Notfassung `k` von `schluessel` (nie eine andere Datei, nie die
    /// Datei `ausser`).
    fn genau_entfernen(
        &self,
        k: &Kennung,
        schluessel: &NotablageSchluessel,
        ausser: Option<&Path>,
    ) -> std::io::Result<()> {
        for p in self.orte(k) {
            if Some(p.as_path()) == ausser {
                continue;
            }
            if self.notablage.notfassung_entfernen(
                &p,
                k.id.as_deref(),
                &schluessel.0,
                &schluessel.1,
            )? {
                break;
            }
        }
        Ok(())
    }

    /// Entfernt die wiederhergestellten Notfassungen der Seite, deren Inhalt der Auftrag
    /// `nr` trägt (vorgemerkt vor ihm); ihr Inhalt ist jetzt sicher woanders. Später
    /// vorgemerkte und was scheitert, bleiben für einen späteren Auftrag.
    fn abloesen(
        &self,
        schluessel: &NotablageSchluessel,
        nr: u64,
        ausser: Option<&Path>,
    ) -> std::io::Result<()> {
        let (liste, mut bleibt): (Vec<_>, Vec<_>) = self
            .belegung()
            .abloesen
            .remove(schluessel)
            .unwrap_or_default()
            .into_iter()
            .partition(|(_, ab)| *ab <= nr);
        let mut fehler = Ok(());
        for (k, ab) in liste {
            if let Err(e) = self.genau_entfernen(&k, schluessel, ausser) {
                bleibt.push((k, ab));
                fehler = Err(e);
            }
        }
        if !bleibt.is_empty() {
            self.belegung()
                .abloesen
                .entry(schluessel.clone())
                .or_default()
                .extend(bleibt);
        }
        fehler
    }

    /// Schreibt die Seite in ihre Hauptdatei (R52): Hat diese Sitzung sie noch nicht
    /// geschrieben und liegt dort eine Datei, wird diese erst beiseitegelegt (nie ersetzt),
    /// außer sie ist die eben wiederhergestellte Notfassung. Liefert den neuen Namen einer
    /// beiseitegelegten Datei.
    fn ablegen(
        &self,
        schluessel: &NotablageSchluessel,
        nr: u64,
        neue_id: String,
        zusatz: &str,
        seite: &Seite,
        erwartet: Option<&str>,
    ) -> std::io::Result<Option<PathBuf>> {
        let (projekt, rel) = (&schluessel.0, &schluessel.1);
        let haupt = self.notablage.datei(projekt, rel);
        let eigen = self.belegung().eigene.get(schluessel).cloned();
        let mut beiseite = None;
        let id = match eigen {
            Some(id) => id,
            None => {
                if std::fs::symlink_metadata(&haupt).is_ok() {
                    // Diese Sitzung hat die Hauptdatei nie angefasst: Sie ist, was beim
                    // Start dort lag. Ist sie die wiederhergestellte Notfassung und trägt
                    // dieser Auftrag ihren Inhalt (vorgemerkt vor ihm), darf sie ersetzt
                    // werden.
                    let abgeloest = {
                        let b = self.belegung();
                        !b.verschoben.contains_key(&haupt)
                            && b.abloesen.get(schluessel).is_some_and(|l| {
                                l.iter().any(|(k, ab)| k.datei == haupt && *ab <= nr)
                            })
                    };
                    if !abgeloest {
                        let neu = self.notablage.beiseitelegen(&haupt, zusatz)?;
                        self.belegung()
                            .verschoben
                            .entry(haupt.clone())
                            .or_default()
                            .push(neu.clone());
                        beiseite = Some(neu);
                    }
                }
                neue_id
            }
        };
        self.notablage
            .schreiben(&haupt, &id, projekt, rel, seite, erwartet)?;
        self.belegung().eigene.insert(schluessel.clone(), id);
        self.abloesen(schluessel, nr, Some(&haupt))?;
        Ok(beiseite)
    }

    /// Entfernt die Hauptdatei der Seite, aber nur, wenn diese Sitzung sie geschrieben hat;
    /// dazu die wiederhergestellten Notfassungen der Seite.
    fn entfernen(&self, schluessel: &NotablageSchluessel, nr: u64) -> std::io::Result<()> {
        self.haupt_freigeben(schluessel)?;
        self.abloesen(schluessel, nr, None)
    }

    fn haupt_freigeben(&self, schluessel: &NotablageSchluessel) -> std::io::Result<()> {
        if self.belegung().eigene.contains_key(schluessel) {
            match std::fs::remove_file(self.notablage.datei(&schluessel.0, &schluessel.1)) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
            self.belegung().eigene.remove(schluessel);
        }
        Ok(())
    }

    /// Legt eine eigene Notfassung (nach „Verwerfen und …“) in ihre eigene Datei
    /// `k.datei`; das wird nie übersprungen (Runde 5), nur eine schon entschiedene wird
    /// nicht mehr geschrieben. Steht danach kein neuerer Auftrag für die Hauptdatei an
    /// (`neuester`), ist die Hauptdatei dieser Sitzung (ein älterer Stand derselben Seite)
    /// überflüssig; sonst gehört sie dem neueren Auftrag.
    fn auslagern(
        &self,
        schluessel: &NotablageSchluessel,
        lage: Lage,
        k: &Kennung,
        seite: &Seite,
        erwartet: Option<&str>,
    ) -> std::io::Result<()> {
        let erledigt = self.belegung().ist_erledigt(k.id.as_deref(), &k.datei);
        if !erledigt {
            let id = k.id.as_deref().unwrap_or_default();
            self.notablage.schreiben(
                &k.datei,
                id,
                &schluessel.0,
                &schluessel.1,
                seite,
                erwartet,
            )?;
        }
        if lage.neuester {
            self.haupt_freigeben(schluessel)?;
        }
        self.abloesen(schluessel, lage.nr, Some(&k.datei))
    }
}

/// Wo ein Auftrag in der Reihe steht.
#[derive(Debug, Clone, Copy)]
struct Lage {
    /// Seine Nummer.
    nr: u64,
    /// Kein neuerer Auftrag für die Hauptdatei derselben Seite steht an.
    neuester: bool,
}

/// Notablage im Hintergrund. Aufträge laufen einzeln und in der Reihenfolge, in der sie
/// eingereiht wurden ([`Reihe`]). Ein Auftrag für die Hauptdatei einer Seite (ablegen,
/// entfernen) wird übersprungen, wenn schon ein neuerer für dieselbe Hauptdatei ansteht;
/// `auslagern` und `verwerfen` werden nie übersprungen. `offen` zählt je Seite die
/// Aufträge, deren Ergebnis (`NotablageGeschrieben`) die App noch nicht bekommen hat (R46:
/// Schließen wartet darauf).
///
/// **Mehrere Notfassungen je Seite (R52):** Eine Notfassung einer früheren Sitzung wird nie
/// ersetzt. Liegt beim ersten Schreiben einer Seite in dieser Sitzung schon eine Hauptdatei
/// da, wird sie beiseitegelegt (`<Name>.<Zeit>.json`, Kennung und Inhalt bleiben), und die
/// App liest sie nach (`NotablageGeschrieben { beiseite }`). Jede Notfassung hat eine
/// Kennung; die Notfassungen dieser Sitzung tragen die Kennung der Sitzung vorn
/// ([`NotablageDienst::ist_eigen`]) und werden beim Lesen nicht noch einmal angeboten.
#[derive(Debug, Clone)]
pub struct NotablageDienst {
    ablage: Ablage,
    ordner: PathBuf,
    sitzung: String,
    zaehler: Arc<AtomicU64>,
    neueste: Arc<Mutex<HashMap<NotablageSchluessel, u64>>>,
    reihe: Warteschlange,
    offen: Arc<Mutex<HashMap<NotablageSchluessel, usize>>>,
}

impl NotablageDienst {
    pub fn neu(ordner: PathBuf) -> NotablageDienst {
        NotablageDienst {
            ablage: Ablage {
                notablage: Notablage::neu(ordner.clone()),
                belegung: Arc::default(),
            },
            ordner,
            sitzung: neue_kennung(),
            zaehler: Arc::default(),
            neueste: Arc::default(),
            reihe: Arc::default(),
            offen: Arc::default(),
        }
    }

    /// Ergebnis eines Auftrags ist angekommen.
    pub fn erledigt(&self, schluessel: &NotablageSchluessel) {
        let mut offen = self.offen.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = offen.get_mut(schluessel) {
            *n -= 1;
            if *n == 0 {
                offen.remove(schluessel);
            }
        }
    }

    /// Seiten mit Aufträgen, deren Ergebnis noch nicht da ist (für den Dialog „Die Notablage
    /// antwortet nicht“), sortiert.
    pub fn offene(&self) -> Vec<NotablageSchluessel> {
        let mut l: Vec<NotablageSchluessel> = self
            .offen
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .cloned()
            .collect();
        l.sort();
        l
    }

    /// Laufen noch Aufträge für eine Seite, auf die `gemeint` passt?
    pub fn laeuft(&self, gemeint: impl Fn(&NotablageSchluessel) -> bool) -> bool {
        self.offen
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .any(gemeint)
    }

    pub fn ordner(&self) -> &PathBuf {
        &self.ordner
    }

    /// Stammt die Notfassung aus dieser Sitzung?
    pub fn ist_eigen(&self, e: &NotablageEintrag) -> bool {
        e.id.as_deref().is_some_and(|id| {
            id.strip_prefix(self.sitzung.as_str())
                .is_some_and(|rest| rest.starts_with('-'))
        })
    }

    /// Ist über die Notfassung schon entschieden (verworfen oder wiederhergestellt)?
    pub fn ist_erledigt(&self, e: &NotablageEintrag) -> bool {
        self.ablage
            .belegung()
            .ist_erledigt(e.id.as_deref(), &e.datei)
    }

    /// Dieselbe Notfassung (gleiche Kennung; ohne Kennung: dieselbe Datei, auch
    /// beiseitegelegt)?
    pub fn dieselbe(&self, a: &NotablageEintrag, b: &NotablageEintrag) -> bool {
        if a.projekt != b.projekt || a.rel != b.rel {
            return false;
        }
        match (&a.id, &b.id) {
            (Some(x), Some(y)) => x == y,
            (None, None) => {
                let bel = self.ablage.belegung();
                let neu = |von: &PathBuf, nach: &PathBuf| {
                    bel.verschoben.get(von).is_some_and(|l| l.contains(nach))
                };
                a.datei == b.datei || neu(&a.datei, &b.datei) || neu(&b.datei, &a.datei)
            }
            _ => false,
        }
    }

    /// Neuer Name einer beiseitegelegten Datei, falls `pfad` beiseitegelegt wurde.
    pub fn verschoben(&self, pfad: &Path) -> Option<PathBuf> {
        self.ablage
            .belegung()
            .verschoben
            .get(pfad)
            .and_then(|l| l.last().cloned())
    }

    /// Eine neue eigene Notfassung der Seite: Kennung und ihre eigene Datei.
    pub fn neue_notfassung(&self, schluessel: &NotablageSchluessel) -> Kennung {
        let id = self.neue_id();
        Kennung {
            datei: self
                .ablage
                .notablage
                .nebendatei(&schluessel.0, &schluessel.1, &id),
            id: Some(id),
        }
    }

    fn neue_id(&self) -> String {
        let n = self.zaehler.fetch_add(1, Ordering::SeqCst) + 1;
        format!("{}-{n}", self.sitzung)
    }

    /// Die Notfassung ist entschieden: nie wieder anbieten, eine eigene nicht mehr schreiben.
    pub fn erledigen(&self, k: Kennung) {
        self.ablage.belegung().erledigt.insert(k);
    }

    /// Die Notfassung `k` von `schluessel` ist wiederhergestellt: Ihre Datei wird entfernt,
    /// sobald ihr Inhalt in der Notablage oder auf der Platte sicher ist.
    /// Nur Aufträge, die ab jetzt eingereiht werden, tragen ihren Inhalt.
    pub fn abloesen(&self, schluessel: &NotablageSchluessel, k: Kennung) {
        let ab = self
            .reihe
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .naechste;
        self.ablage
            .belegung()
            .abloesen
            .entry(schluessel.clone())
            .or_default()
            .push((k, ab));
    }

    /// Stand des Zählers der eigenen Notfassungen: Eine eigene Notfassung, die danach
    /// entsteht, ist [`NotablageDienst::eigen_nach`] dieser Marke.
    pub fn marke(&self) -> u64 {
        self.zaehler.load(Ordering::SeqCst)
    }

    /// Stammt die Notfassung aus dieser Sitzung und entstand sie nach `marke`?
    pub fn eigen_nach(&self, e: &NotablageEintrag, marke: u64) -> bool {
        self.ist_eigen(e)
            && e.id
                .as_deref()
                .and_then(|id| id.rsplit('-').next())
                .and_then(|n| n.parse::<u64>().ok())
                .is_some_and(|n| n > marke)
    }

    fn auftrag(
        &self,
        schluessel: NotablageSchluessel,
        haupt: bool,
        arbeit: impl FnOnce(&Ablage, Lage) -> std::io::Result<Option<PathBuf>> + Send + 'static,
    ) -> Task<Message> {
        let platz = Platz::ziehen(&self.reihe);
        let nr = platz.nr;
        if haupt {
            self.neueste
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(schluessel.clone(), nr);
        }
        *self
            .offen
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(schluessel.clone())
            .or_default() += 1;
        let zurueck = schluessel.clone();
        let (ablage, neueste) = (self.ablage.clone(), self.neueste.clone());
        Task::perform(
            blockierend(move || {
                platz.warten();
                // Alle früheren Aufträge sind fertig: steht für die Hauptdatei noch ein
                // neuerer an als dieser?
                let neuester = neueste
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(&schluessel)
                    .is_none_or(|n| *n <= nr);
                if haupt && !neuester {
                    return Ok(None); // ein neuerer Auftrag für dieselbe Seite schreibt
                }
                let ergebnis = arbeit(&ablage, Lage { nr, neuester }).map_err(|e| e.to_string());
                drop(platz);
                ergebnis
            }),
            move |e| {
                let e = e.and_then(|r| r);
                Message::NotablageGeschrieben {
                    schluessel: zurueck.clone(),
                    beiseite: e.as_ref().ok().cloned().flatten(),
                    ergebnis: e.map(|_| ()),
                }
            },
        )
    }

    /// Legt die Seite in ihre Hauptdatei (R52: eine Notfassung einer früheren Sitzung dort
    /// wird vorher beiseitegelegt, nie ersetzt; ihr neuer Name trägt `zusatz`, die Zeit
    /// `JJJJMMTT-HHMMSS`).
    pub fn ablegen(
        &self,
        projekt: String,
        rel: String,
        seite: Seite,
        erwartet: Option<String>,
        zusatz: String,
    ) -> Task<Message> {
        let schluessel = (projekt, rel);
        let (k, id) = (schluessel.clone(), self.neue_id());
        self.auftrag(schluessel, true, move |a, lage| {
            a.ablegen(&k, lage.nr, id, &zusatz, &seite, erwartet.as_deref())
        })
    }

    /// Nach dem Speichern: entfernt die Hauptdatei der Seite, wenn diese Sitzung sie
    /// geschrieben hat (nie eine Notfassung einer früheren Sitzung), dazu die
    /// wiederhergestellten Notfassungen der Seite. Nie die Seite selbst.
    pub fn entfernen(&self, projekt: String, rel: String) -> Task<Message> {
        let schluessel = (projekt, rel);
        let k = schluessel.clone();
        self.auftrag(schluessel, true, move |a, lage| {
            a.entfernen(&k, lage.nr).map(|()| None)
        })
    }

    /// „Verwerfen und …“: legt die Seite als eigene Notfassung `k` in ihre eigene Datei
    /// (auch nach einem späten Schreiber mit neuer Erwartung, dann wird sie ersetzt). Nie
    /// übersprungen, auch wenn schon ein neuerer Auftrag für die Hauptdatei ansteht
    /// (Runde 5).
    pub fn auslagern(&self, e: &NotablageEintrag) -> Task<Message> {
        let schluessel = (e.projekt.clone(), e.rel.clone());
        let (k, kennung) = (schluessel.clone(), Kennung::von(e));
        let (seite, erwartet) = (e.seite.clone(), e.erwartet.clone());
        self.auftrag(schluessel, false, move |a, lage| {
            a.auslagern(&k, lage, &kennung, &seite, erwartet.as_deref())
                .map(|()| None)
        })
    }

    /// „Verwerfen“: entfernt genau diese Notfassung (auch beiseitegelegt), nie eine andere
    /// Datei und nie die Seite. Sie ist sofort entschieden.
    pub fn verwerfen(&self, e: &NotablageEintrag) -> Task<Message> {
        let schluessel = (e.projekt.clone(), e.rel.clone());
        let (k, kennung) = (schluessel.clone(), Kennung::von(e));
        self.erledigen(kennung.clone());
        self.auftrag(schluessel, false, move |a, _| {
            a.genau_entfernen(&kennung, &k, None).map(|()| None)
        })
    }

    /// Alle Notfassungen und die unlesbaren Dateien, im Hintergrund gelesen
    /// (`NotablageGelesen`, ohne Frist, damit es auch spät noch ankommt). Daneben wacht eine
    /// Frist (in ms, `frist`; die App kann sie ändern, sobald die Einstellungen geladen sind):
    /// Ist das Lesen dann nicht fertig, kommt `NotablageFrist { nr, abgelaufen: true }`,
    /// sonst gleich nach dem Lesen mit `abgelaufen: false`.
    pub fn liste(&self, frist: Arc<AtomicU64>, nr: u64) -> Task<Message> {
        let ablage = self.ablage.notablage.clone();
        let (fertig, warten) = std::sync::mpsc::channel::<()>();
        let lesen = Task::perform(
            blockierend(move || {
                let r = (ablage.liste(), ablage.unlesbare());
                let _ = fertig.send(());
                r
            }),
            Message::NotablageGelesen,
        );
        let wache = Task::perform(
            blockierend(move || {
                let start = Instant::now();
                loop {
                    let ende = Duration::from_millis(frist.load(Ordering::SeqCst));
                    let Some(rest) = ende.checked_sub(start.elapsed()).filter(|r| !r.is_zero())
                    else {
                        return true;
                    };
                    match warten.recv_timeout(rest.min(Duration::from_millis(100))) {
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                        _ => return false,
                    }
                }
            }),
            move |e| Message::NotablageFrist {
                nr,
                abgelaufen: e.unwrap_or(false),
            },
        );
        Task::batch([lesen, wache])
    }

    /// Liest eine einzelne Datei der Notablage nach (eine eben beiseitegelegte), im
    /// Hintergrund und außerhalb der Reihe; Ergebnis `NotablageNachgelesen`.
    pub fn nachlesen(&self, pfad: PathBuf) -> Task<Message> {
        let p = pfad.clone();
        Task::perform(
            blockierend(move || match eintrag_lesen(&p) {
                Ok(e) => Ok(e),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(None),
                Err(e) => Err(Some(e.to_string())),
            }),
            move |e| Message::NotablageNachgelesen {
                pfad: pfad.clone(),
                ergebnis: e.unwrap_or_else(|t| Err(Some(t))),
            },
        )
    }

    /// Löscht eine unlesbare Datei der Notablage (nur Dateien in ihrem Ordner, und nur
    /// wenn sie noch unlesbar ist, siehe `Notablage::unlesbar_entfernen`).
    ///
    /// Scheitert es (etwa weil die Datei gerade nicht lesbar ist), bleibt sie gelistet.
    pub fn unlesbar_loeschen(&self, pfad: PathBuf) -> Task<Message> {
        let ablage = self.ablage.notablage.clone();
        let platz = Platz::ziehen(&self.reihe);
        let p = pfad.clone();
        Task::perform(
            blockierend(move || {
                // In der Reihe wie `ablegen`: nie mitten in einen Schreibvorgang.
                platz.warten();
                let ergebnis = ablage.unlesbar_entfernen(&p).map_err(|e| e.to_string());
                drop(platz);
                ergebnis
            }),
            move |e| Message::NotablageUnlesbarGeloescht(pfad.clone(), e.and_then(|r| r)),
        )
    }
}

/// Frist in Millisekunden (für die Wache der Notablage).
fn frist_ms(frist: Duration) -> u64 {
    u64::try_from(frist.as_millis()).unwrap_or(u64::MAX)
}

/// Text des Dialogs, wenn vor dem Wechseln oder Schließen nicht gespeichert werden konnte.
pub fn nicht_gespeichert_text(was: &Schliessen) -> &'static str {
    match was {
        Schliessen::Wechseln { .. } => {
            tr!(
                "Nicht gespeichert – trotzdem wechseln? Die Änderungen bleiben in der Notablage.",
                "Not saved – switch anyway? The changes stay in the emergency storage."
            )
        }
        Schliessen::Fenster | Schliessen::Tab(_) => {
            tr!(
                "Nicht gespeichert – trotzdem schließen? Die Änderungen bleiben in der Notablage.",
                "Not saved – close anyway? The changes stay in the emergency storage."
            )
        }
    }
}

/// Aufschrift des bestätigenden Knopfs (R41: ausdrücklich verwerfen).
pub fn verwerfen_knopf(was: &Schliessen) -> &'static str {
    match was {
        Schliessen::Wechseln { .. } => tr!("Verwerfen und wechseln", "Discard and switch"),
        Schliessen::Fenster | Schliessen::Tab(_) => {
            tr!("Verwerfen und schließen", "Discard and close")
        }
    }
}

/// Meldung, wenn ein neuer Wunsch einen wartenden ersetzt (Klein f).
pub const ERSETZT_SCHLIESSEN: sprache::Wort = sprache::Wort::neu(
    "Der vorige Wunsch ist ersetzt – wird vor dem Schließen gespeichert …",
    "The previous request was replaced – saving before closing …",
);
/// Wie [`ERSETZT_SCHLIESSEN`], beim Wechseln.
pub const ERSETZT_WECHSELN: sprache::Wort = sprache::Wort::neu(
    "Der vorige Wunsch ist ersetzt – wird vor dem Wechseln gespeichert …",
    "The previous request was replaced – saving before switching …",
);

/// Gilt `was` für den Tab `id`?
fn gemeint(was: &Schliessen, id: u64) -> bool {
    match was {
        Schliessen::Fenster => true,
        Schliessen::Tab(t) | Schliessen::Wechseln { tab: t, .. } => *t == id,
    }
}

/// Ein vorbereiteter Speichervorgang (Arbeit für den Hintergrund).
type Auftrag = Box<dyn FnOnce() -> Result<String, SpeicherFehler> + Send>;

impl App {
    /// Nach jeder Nachricht: jede gerade geänderte Seite nachbearbeiten
    /// ([`OffeneSeite::geaendert`]) und in die Notablage legen. Die Meldung „Seite ist
    /// jetzt „in Bearbeitung““ kommt nur, wenn die Nachricht nicht selbst etwas gemeldet hat
    /// (`melden_frei`): dann behält ihre Meldung das letzte Wort, wie beim Kasten in
    /// pruefen.html:937-938; den Stand zeigt ohnehin die Titelzeile.
    pub(crate) fn aenderungen_nachbearbeiten(&mut self, melden_frei: bool) -> Task<Message> {
        let (jetzt, heute, stempel) = (self.uhr.jetzt(), self.uhr.heute(), self.uhr.stempel());
        let mut ablegen = Vec::new();
        let (mut wechsel, mut abgelehnt) = (false, false);
        for t in &mut self.tabs {
            let Tab::Projekt(p) = t else {
                continue;
            };
            let name = p.notablage_name();
            let Some(o) = p.offen.as_mut() else {
                continue;
            };
            abgelehnt |= std::mem::take(&mut o.abgelehnt);
            if o.ausstehend.is_none() {
                continue;
            }
            wechsel |= o.geaendert(jetzt, &heute);
            ablegen.push((name, o.rel.clone(), o.seite.clone(), o.stand.clone()));
        }
        if abgelehnt {
            self.notfassung_melden();
        } else if wechsel && melden_frei {
            self.melden(IN_BEARBEITUNG.t(), false, None);
        }
        let Some(dienst) = &self.notablage else {
            return Task::none();
        };
        Task::batch(
            ablegen
                .into_iter()
                .map(|(p, r, s, e)| dienst.ablegen(p, r, s, e, stempel.clone()))
                .collect::<Vec<_>>(),
        )
    }

    /// Braucht das Speichern den Takt? Ja, wenn irgendwo ein Speichern fällig ist (nicht
    /// pausiert, kein Schreiber unterwegs) oder ein Schreiber läuft, dessen Frist noch
    /// überwacht wird. Hängt er schon oder ist die Seite im Konflikt, tickt nichts.
    pub fn speichern_wartet(&self) -> bool {
        self.laufende.iter().any(|l| !l.haengt)
            || self.tabs.iter().any(|t| match t {
                Tab::Projekt(p) => p.offen.as_ref().is_some_and(|o| {
                    o.faellig.is_some()
                        && o.unterwegs.is_none()
                        && o.speicher != SpeicherStatus::Konflikt
                        && !self.schreiber_laeuft(&(p.notablage_name(), o.rel.clone()))
                }),
                Tab::Start => false,
            })
    }

    /// R49: Läuft für (Projekt, `rel`) noch ein Schreiber?
    pub(crate) fn schreiber_laeuft(&self, schluessel: &NotablageSchluessel) -> bool {
        self.laufende.iter().any(|l| &l.schluessel == schluessel)
            || self
                .fremde_schreiber
                .iter()
                .any(|f| &f.schluessel == schluessel)
    }

    /// D-I4: Ein Schreiber einer anderen Seite beginnt; gibt seine Nummer zurück.
    pub(crate) fn fremd_beginnt(&mut self, tab: u64, schluessel: NotablageSchluessel) -> u64 {
        let nr = crate::pruefen::naechste_revision();
        self.fremde_schreiber.push(FremderSchreiber {
            nr,
            tab,
            schluessel,
        });
        nr
    }

    /// D-I4: Der Schreiber `nr` ist fertig; wartet die offene Seite darauf (R49
    /// „Früher läuft“), wird jetzt gespeichert.
    pub(crate) fn fremd_fertig(&mut self, nr: u64) {
        let Some(i) = self.fremde_schreiber.iter().position(|f| f.nr == nr) else {
            return;
        };
        let f = self.fremde_schreiber.remove(i);
        let jetzt = self.uhr.jetzt();
        self.frueher_fertig(&f.schluessel, jetzt);
    }

    /// Schlüssel der offenen Seite im Tab.
    fn schluessel_von(&self, tab: u64) -> Option<NotablageSchluessel> {
        self.tabs.iter().find_map(|t| match t {
            Tab::Projekt(p) if p.id == tab => p
                .offen
                .as_ref()
                .map(|o| (p.notablage_name(), o.rel.clone())),
            _ => None,
        })
    }

    /// Hängt ein Schreiber für die offene Seite des Tabs (auch ein früherer)?
    fn schreiber_haengt(&self, tab: u64) -> bool {
        self.schluessel_von(tab)
            .is_some_and(|k| self.laufende.iter().any(|l| l.schluessel == k && l.haengt))
    }

    /// `Takt`: merkt hängende Schreiber (R44) und startet jedes fällige Speichern (geändert,
    /// nicht pausiert, keins unterwegs).
    pub(crate) fn takt(&mut self, jetzt: Instant) -> Task<Message> {
        self.schliessen_frist_pruefen(jetzt);
        let mut neu_haengend = Vec::new();
        for l in &mut self.laufende {
            if !l.haengt && jetzt >= l.seit + l.frist {
                l.haengt = true;
                neu_haengend.push(l.revision);
            }
        }
        for t in &mut self.tabs {
            if let Tab::Projekt(p) = t
                && let Some(o) = p.offen.as_mut()
                && o.speicher == SpeicherStatus::Laeuft
                && o.unterwegs.is_some_and(|r| neu_haengend.contains(&r))
            {
                o.speicher = SpeicherStatus::Haengt;
            }
        }
        if !neu_haengend.is_empty()
            && let Some(was) = self.warten.clone()
            && self
                .betroffene(&was)
                .iter()
                .any(|id| self.schreiber_haengt(*id))
        {
            self.nicht_gespeichert(was, HAENGT.t().to_string());
        }
        let faellig: Vec<u64> = self
            .tabs
            .iter()
            .filter_map(|t| match t {
                Tab::Projekt(p) => p
                    .offen
                    .as_ref()
                    .filter(|o| {
                        o.geaendert
                            && o.unterwegs.is_none()
                            && !o.gesperrt()
                            && o.speicher != SpeicherStatus::Konflikt
                            && o.faellig.is_some_and(|f| jetzt >= f)
                    })
                    .map(|_| p.id),
                Tab::Start => None,
            })
            .collect();
        Task::batch(
            faellig
                .into_iter()
                .map(|id| self.speichern_starten(id))
                .collect::<Vec<_>>(),
        )
    }

    /// Dialog „Nicht gespeichert – trotzdem …?“ statt weiter zu warten. Ist schon ein
    /// anderer Dialog offen, wird er nicht ersetzt, sondern danach gezeigt.
    fn nicht_gespeichert(&mut self, was: Schliessen, fehler: String) {
        self.warten = None;
        self.wartemeldung_weg();
        self.dialog_einreihen(Dialog::NichtGespeichert { was, fehler });
    }

    /// Zeigt einen Dialog, der nicht von einer Nutzeraktion kommt (Konflikt, „Nicht
    /// gespeichert“, das Angebot der Notablage): Ist ein anderer offen, wird er nicht
    /// ersetzt; der neue kommt danach ([`App::dialog_nachruecken`]). Nur ein gleichartiger
    /// (derselbe Konflikt, ein anderes „Nicht gespeichert“, die Notablage) wird ersetzt.
    pub(crate) fn dialog_einreihen(&mut self, neu: Dialog) {
        let ersetzen = match (&self.dialog, &neu) {
            (None, _) => true,
            // Alles andere geht vor; der Fortschritt kommt danach wieder.
            (Some(Dialog::Lauf), _) => true,
            (Some(Dialog::NichtGespeichert { .. }), Dialog::NichtGespeichert { .. }) => true,
            (Some(Dialog::Konflikt { tab: a, .. }), Dialog::Konflikt { tab: b, .. }) => a == b,
            (Some(Dialog::Notablage), Dialog::Notablage) => true,
            _ => false,
        };
        if ersetzen {
            self.dialog = Some(neu);
        } else if !self.dialoge_danach.contains(&neu) {
            self.dialoge_danach.push(neu);
        }
    }

    /// Nach jeder Nachricht: Ist kein Dialog offen, kommt der nächste wartende, sofern er
    /// noch gilt (bei „Nicht gespeichert“: es gibt noch Ungespeichertes).
    pub(crate) fn dialog_nachruecken(&mut self) {
        while self.dialog.is_none() && !self.dialoge_danach.is_empty() {
            let d = self.dialoge_danach.remove(0);
            let gilt = match &d {
                Dialog::NichtGespeichert { was, .. } => !self.betroffene(was).is_empty(),
                Dialog::Konflikt { tab, .. } => self
                    .tabs
                    .iter()
                    .any(|t| matches!(t, Tab::Projekt(p) if p.id == *tab && p.offen.as_ref().is_some_and(|o| o.speicher == SpeicherStatus::Konflikt))),
                Dialog::Notablage => {
                    !self.notablage_angebot.is_empty() || !self.notablage_unlesbar.is_empty()
                }
                _ => true,
            };
            if gilt {
                self.dialog = Some(d);
            }
        }
        if self.dialog.is_none() && self.lauf.as_ref().is_some_and(|l| !l.versteckt) {
            self.dialog = Some(Dialog::Lauf);
        }
    }

    /// Bereitet das Speichern der offenen Seite des Tabs vor: nur bei Änderung, nicht im
    /// Konflikt, keins unterwegs. Vergibt fehlende ids (nur in dieser Seite), vermerkt die
    /// Revision als unterwegs und den `stand` der Bytes dieses Versuchs.
    fn speicherauftrag(&mut self, tab: u64) -> Option<(String, u64, Auftrag)> {
        let (zeit, jetzt, heute) = (self.uhr.stempel(), self.uhr.jetzt(), self.uhr.heute());
        let schreiber = self.schreiber.clone();
        let schluessel = self.schluessel_von(tab)?;
        let frueher = self.schreiber_laeuft(&schluessel);
        let t = self.tab_mit_id(tab)?;
        let (projekt, frist) = (t.projekt.clone(), t.frist + SPEICHER_FRIST_ZUSATZ);
        let o = t.offen.as_mut()?;
        if !o.geaendert
            || o.unterwegs.is_some()
            || o.gesperrt()
            || o.speicher == SpeicherStatus::Konflikt
        {
            return None;
        }
        if frueher {
            // R49: Ein früherer Schreiber (etwa nach „Verwerfen und wechseln“) läuft noch;
            // wenn er endet, wird erneut versucht.
            o.speicher = SpeicherStatus::FrueherLaeuft;
            return None;
        }
        // D-I1: „in Bearbeitung“ und `bearbeitet` gehören in diesen Stand.
        o.vor_dem_speichern(&heute);
        // Regel: ids nur in einer Seite, die ohnehin gespeichert wird (R27).
        ids::ids_vergeben(&mut o.seite, &mut ids::neue_id);
        let (rel, seite, erwartet, revision) =
            (o.rel.clone(), o.seite.clone(), o.stand.clone(), o.revision);
        o.unterwegs = Some(revision);
        o.faellig = None;
        o.speicher = SpeicherStatus::Laeuft;
        // Dieselben Bytes, die der Kern schreibt (`speichern_mit`).
        let bytes = formatieren(&serde_json::Value::Object(seite.doc().clone()));
        o.versuche.push((revision, stand(bytes.as_bytes())));
        if o.versuche.len() > VERSUCHE_MERKEN {
            o.versuche.remove(0);
        }
        let marke = self.notablage.as_ref().map_or(0, NotablageDienst::marke);
        self.laufende.push(LaufenderSchreiber {
            schluessel,
            revision,
            erwartet: erwartet.clone(),
            seit: jetzt,
            marke,
            frist,
            haengt: false,
        });
        let r = rel.clone();
        // R44: keine äußere Frist; der Schreiber läuft bis zu seinem echten Ergebnis.
        let auftrag: Auftrag =
            Box::new(move || schreiber(&projekt, &r, &seite, erwartet.as_deref(), &zeit));
        Some((rel, revision, auftrag))
    }

    /// Startet das Speichern der offenen Seite des Tabs im Hintergrund; Ergebnis
    /// `Gespeichert`.
    pub(crate) fn speichern_starten(&mut self, tab: u64) -> Task<Message> {
        let Some((rel, revision, auftrag)) = self.speicherauftrag(tab) else {
            return Task::none();
        };
        Task::perform(blockierend(auftrag), move |e| Message::Gespeichert {
            tab,
            rel: rel.clone(),
            revision,
            ergebnis: e.unwrap_or_else(|text| Err(SpeicherFehler::Io(text))),
        })
    }

    /// Nur für Tests: speichert jede geänderte Seite sofort und synchron in diesem Thread
    /// (dieselbe Arbeit wie im Hintergrund) und gibt das Ergebnis als `Gespeichert` an
    /// `update`. Liefert die Folgeaufgaben (etwa das Entfernen aus der Notablage).
    pub fn speichern_sofort(&mut self) -> Task<Message> {
        let ids: Vec<u64> = self
            .tabs
            .iter()
            .filter_map(|t| match t {
                Tab::Projekt(p) => Some(p.id),
                Tab::Start => None,
            })
            .collect();
        let mut folgen = Vec::new();
        for tab in ids {
            if let Some((rel, revision, auftrag)) = self.speicherauftrag(tab) {
                let ergebnis = auftrag();
                folgen.push(self.update(Message::Gespeichert {
                    tab,
                    rel,
                    revision,
                    ergebnis,
                }));
            }
        }
        Task::batch(folgen)
    }

    /// Ergebnis eines Speichervorgangs (auch ein spätes nach [`HAENGT`]).
    pub(crate) fn gespeichert(
        &mut self,
        tab: u64,
        rel: String,
        revision: u64,
        ergebnis: Result<String, SpeicherFehler>,
    ) -> Task<Message> {
        let (jetzt, uhrzeit) = (self.uhr.jetzt(), self.uhr.uhrzeit());
        // R49: Der Schreiber ist fertig, immer (auch wenn Tab oder Seite weg sind).
        let lauf = self
            .laufende
            .iter()
            .position(|l| l.revision == revision)
            .map(|i| self.laufende.remove(i));
        let betroffen = self
            .warten
            .as_ref()
            .is_some_and(|z| self.betroffene(z).contains(&tab));
        let eigene_seite = self.tab_mit_id(tab).is_some_and(|t| {
            t.offen
                .as_ref()
                .is_some_and(|o| o.rel == rel && o.unterwegs == Some(revision))
        });
        if !eigene_seite {
            // Tab geschlossen oder Seite gewechselt (verworfen): das Ergebnis betrifft keine
            // offene Fassung mehr, aber vielleicht eine Notfassung oder die wieder geöffnete
            // Seite.
            let folgen = match &lauf {
                Some(l) => self.fremdes_ergebnis(l, &ergebnis),
                None => Task::none(),
            };
            self.nach_frueherem(lauf.as_ref(), jetzt);
            return Task::batch([folgen, self.weiter_warten()]);
        }
        let Some(t) = self.tab_mit_id(tab) else {
            return self.weiter_warten();
        };
        let name = t.notablage_name();
        let Some(o) = t.offen.as_mut() else {
            return self.weiter_warten();
        };
        o.unterwegs = None;
        // R44: Konflikt, aber die Platte hat genau die Bytes eines eigenen Versuchs: der hat
        // geschrieben (sein Ergebnis ging verloren), also kein Konflikt.
        let geschrieben = match ergebnis {
            Ok(stand) => Ok((stand, revision)),
            Err(SpeicherFehler::Konflikt { jetzt: platte }) => {
                match o.versuche.iter().rev().find(|(_, s)| *s == platte) {
                    Some(&(rev, _)) => Ok((platte, rev)),
                    None => Err(SpeicherFehler::Konflikt { jetzt: platte }),
                }
            }
            Err(e) => Err(e),
        };
        let mut entfernen = false;
        match geschrieben {
            Ok((stand, rev)) => {
                // R14: der neue `stand` aus den geschriebenen Bytes ist die nächste Erwartung.
                o.stand = Some(stand);
                o.versuche.clear();
                if o.revision == rev {
                    o.geaendert = false;
                    o.faellig = None;
                    o.speicher = SpeicherStatus::Gespeichert(uhrzeit);
                    let seite = o.seite.clone();
                    t.uebersicht_auffrischen(&rel, &seite);
                    entfernen = true;
                } else {
                    // Inzwischen weiter geändert: offen lassen, gleich wieder speichern.
                    o.speicher = SpeicherStatus::Offen;
                    o.faellig.get_or_insert(jetzt);
                }
            }
            Err(SpeicherFehler::Konflikt { .. }) => {
                o.speicher = SpeicherStatus::Konflikt;
                o.faellig = None;
                self.dialog_einreihen(Dialog::Konflikt {
                    tab,
                    bestaetigen: false,
                });
                if betroffen {
                    self.warten = None;
                    self.wartemeldung_weg();
                }
            }
            Err(e) => {
                let text = e.to_string();
                o.speicher = SpeicherStatus::Fehler {
                    text: text.clone(),
                    naechster_versuch: jetzt + WIEDERHOLEN_NACH,
                };
                o.faellig = Some(jetzt + WIEDERHOLEN_NACH);
                if betroffen && let Some(was) = self.warten.clone() {
                    self.nicht_gespeichert(was, text);
                }
            }
        }
        self.nach_frueherem(lauf.as_ref(), jetzt);
        let weg = match (&self.notablage, entfernen) {
            (Some(d), true) => d.entfernen(name, rel),
            _ => Task::none(),
        };
        // Steht noch der Dialog „Nicht gespeichert“ (nach dem Hängen) und ist jetzt alles
        // gespeichert, geschieht, was gewünscht war.
        let erledigt = match self.dialog.clone() {
            Some(Dialog::NichtGespeichert { was, .. })
                if entfernen && self.betroffene(&was).is_empty() =>
            {
                self.dialog = None;
                self.ausfuehren(was)
            }
            _ => Task::none(),
        };
        Task::batch([weg, erledigt, self.weiter_warten()])
    }

    /// R49: Ergebnis eines Schreibers, dessen Seite nicht mehr offen ist. Hat er geschrieben
    /// (`Ok`), liegt seine Fassung C_W auf der Platte. Die gemerkte Notfassung derselben
    /// Seite aus dieser Sitzung (sie enthält C_W oder eine spätere Fassung davon) erwartet
    /// jetzt den neuen `stand`; eine Notfassung einer früheren Sitzung baut nie auf C_W auf
    /// und bleibt, wie sie ist. Eine wieder geöffnete Seite behält ihren alten `stand`
    /// (R51): Sie zeigt die ältere Fassung C0, und C0 + Änderung über C_W zu schreiben ist
    /// ehrlich ein Konflikt.
    fn fremdes_ergebnis(
        &mut self,
        l: &LaufenderSchreiber,
        ergebnis: &Result<String, SpeicherFehler>,
    ) -> Task<Message> {
        let Ok(neu) = ergebnis else {
            return Task::none();
        };
        let Some(d) = self.notablage.clone() else {
            return Task::none();
        };
        let mut ablegen = Vec::new();
        for e in &mut self.notablage_angebot {
            // Klein b (Runde 5): nur eigene, die entstanden, während der Schreiber lief.
            if (e.projekt.clone(), e.rel.clone()) == l.schluessel
                && e.erwartet == l.erwartet
                && d.eigen_nach(e, l.marke)
            {
                e.erwartet = Some(neu.clone());
                ablegen.push(d.auslagern(e));
            }
        }
        Task::batch(ablegen)
    }

    /// R49: Ein Schreiber ist fertig: jede offene Seite mit demselben Schlüssel, die auf ihn
    /// gewartet hat, wird gleich erneut gespeichert.
    fn nach_frueherem(&mut self, lauf: Option<&LaufenderSchreiber>, jetzt: Instant) {
        if let Some(l) = lauf {
            self.frueher_fertig(&l.schluessel.clone(), jetzt);
        }
    }

    /// Kein Schreiber läuft mehr für `schluessel`: die offene Seite dort speichert (wieder).
    fn frueher_fertig(&mut self, schluessel: &NotablageSchluessel, jetzt: Instant) {
        if self.schreiber_laeuft(schluessel) {
            return;
        }
        for t in &mut self.tabs {
            if let Tab::Projekt(p) = t
                && p.notablage_name() == schluessel.0
                && let Some(o) = p.offen.as_mut().filter(|o| o.rel == schluessel.1)
                && o.geaendert
                && o.unterwegs.is_none()
            {
                o.faellig.get_or_insert(jetzt);
                if o.speicher == SpeicherStatus::FrueherLaeuft {
                    o.speicher = SpeicherStatus::Offen;
                }
            }
        }
    }

    /// Tabs, deren offene Seite vor `was` gespeichert werden muss.
    pub(crate) fn betroffene(&self, was: &Schliessen) -> Vec<u64> {
        self.tabs
            .iter()
            .filter_map(|t| match t {
                Tab::Projekt(p)
                    if gemeint(was, p.id) && p.offen.as_ref().is_some_and(|o| o.geaendert) =>
                {
                    Some(p.id)
                }
                _ => None,
            })
            .collect()
    }

    /// Erst speichern, dann `was` (Seite wechseln, Tab oder Fenster schließen). Ohne
    /// Änderung sofort; sonst wartet die App auf das Ergebnis ([`App::weiter_warten`]),
    /// beim Schließen mit der Meldung [`VOR_DEM_SCHLIESSEN`]. Eine neue Bitte ersetzt eine
    /// wartende (mit Meldung).
    pub(crate) fn nach_speichern(&mut self, was: Schliessen) -> Task<Message> {
        // Was noch erkannt wird, kommt erst auf die Seite.
        if self.diktat_vor_wechsel(&was) {
            return Task::none();
        }
        // Task 25: Eine Zeile im Feld wird erst übernommen (wie `inPlace` in der Web-App);
        // geht das nicht (gesperrt, inzwischen anders geändert), bleibt alles mit Meldung.
        let tabs: Vec<u64> = self
            .tab_ids()
            .into_iter()
            .filter(|&id| gemeint(&was, id))
            .collect();
        if !self.editoren_uebernehmen(&tabs) {
            return Task::none();
        }
        // Task 27: ungespeicherter Text im Quelltext des Inspektors hält den Wechsel auf.
        if !self.quelltexte_vor_wechsel(&tabs) {
            return Task::none();
        }
        // D-C2: ein geänderter Eintrag im Nachschlagen wird vor dem Schließen gespeichert
        // (das Schließen wartet darauf); ohne Stichwort hält er es mit Meldung auf.
        let mut nachschlag = Vec::new();
        if !matches!(was, Schliessen::Wechseln { .. }) {
            for &id in &tabs {
                nachschlag.push(self.merkzettel_sichern(id));
                let Some(t) = self.tab_mit_id(id) else {
                    continue;
                };
                match t.nachschlagen.karte_ungespeichert() {
                    Some(true) => nachschlag.push(self.nachschlag_fertig_in(id)),
                    Some(false) => {
                        if let Some(i) = self
                            .tabs
                            .iter()
                            .position(|t| matches!(t, Tab::Projekt(p) if p.id == id))
                        {
                            self.aktiv = i;
                        }
                        self.melden(
                            NACHSCHLAG_OHNE_STICHWORT.t(),
                            false,
                            Some((tr!("Verwerfen", "Discard"), Message::NachschlagAbbrechen)),
                        );
                        return Task::batch(nachschlag);
                    }
                    None => {}
                }
            }
        }
        let alt = self.warten.take().or(self.nach_notablage.take());
        let ersetzt = alt.is_some_and(|a| a != was);
        self.warten = Some(was.clone());
        let task = Task::batch([Task::batch(nachschlag), self.weiter_warten()]);
        if self.warten.is_some() || self.nach_notablage.is_some() {
            let schliessen = !matches!(was, Schliessen::Wechseln { .. });
            let text = match (ersetzt, schliessen) {
                (true, true) => Some(ERSETZT_SCHLIESSEN.t()),
                (true, false) => Some(ERSETZT_WECHSELN.t()),
                (false, true) => Some(VOR_DEM_SCHLIESSEN.t()),
                (false, false) => None,
            };
            if let Some(text) = text {
                self.melden(text, false, None);
            }
        }
        task
    }

    /// Nimmt eine Wartemeldung weg (nicht eine andere Meldung).
    fn wartemeldung_weg(&mut self) {
        if self.meldung.as_ref().is_some_and(|m| {
            [
                VOR_DEM_SCHLIESSEN.t(),
                ERSETZT_SCHLIESSEN.t(),
                ERSETZT_WECHSELN.t(),
            ]
            .contains(&m.text.as_str())
        }) {
            self.meldung = None;
        }
    }

    /// Prüft das Warten: alles gespeichert → ausführen; ein Konflikt → Konfliktdialog,
    /// kein Wechsel; ein hängender Schreiber → Dialog „Nicht gespeichert“; sonst die nötigen
    /// Speichervorgänge starten (die übrigen laufen schon).
    pub(crate) fn weiter_warten(&mut self) -> Task<Message> {
        let Some(was) = self.warten.clone() else {
            return Task::none();
        };
        let ids = self.betroffene(&was);
        if ids.is_empty() {
            self.warten = None;
            return self.ausfuehren(was);
        }
        let mut tasks = Vec::new();
        for id in ids {
            let speicher = self
                .tab_mit_id(id)
                .and_then(|t| t.offen.as_ref())
                .map(|o| o.speicher.clone());
            match speicher {
                Some(SpeicherStatus::Konflikt) => {
                    self.warten = None;
                    self.wartemeldung_weg();
                    self.dialog_einreihen(Dialog::Konflikt {
                        tab: id,
                        bestaetigen: false,
                    });
                    return Task::batch(tasks);
                }
                Some(SpeicherStatus::Haengt) => {
                    self.nicht_gespeichert(was, HAENGT.t().to_string());
                    return Task::batch(tasks);
                }
                _ if self.schreiber_haengt(id) => {
                    self.nicht_gespeichert(was, HAENGT.t().to_string());
                    return Task::batch(tasks);
                }
                _ => tasks.push(self.speichern_starten(id)),
            }
        }
        Task::batch(tasks)
    }

    /// Führt `was` aus (alles ist gespeichert oder verworfen). Fenster und Tab schließen
    /// erst, wenn die Aufträge der Notablage für ihre Seiten fertig sind (R46).
    fn ausfuehren(&mut self, was: Schliessen) -> Task<Message> {
        self.ausfuehren_mit(was, false)
    }

    /// Was Schließen (Fenster, Tab) noch abwarten muss, als Zeilen für den Dialog (D-C1,
    /// D-I2): Aufträge der Notablage (R46), Änderungen anderer Seiten aus den Fundstellen,
    /// „Zuschnitt für folgende Seiten“, Einträge und Schreiber im Nachschlagen. Ein
    /// Seitenwechsel wartet auf nichts davon.
    pub(crate) fn schliessen_ausstehend(&self, was: &Schliessen) -> Vec<String> {
        if matches!(was, Schliessen::Wechseln { .. }) {
            return Vec::new();
        }
        let mut aus = Vec::new();
        if let (Schliessen::Fenster, Some(l)) = (was, &self.lauf) {
            aus.push(l.titel.clone());
        }
        let projekte: Vec<(u64, String)> = self
            .tabs
            .iter()
            .filter_map(|t| match t {
                Tab::Projekt(p) if gemeint(was, p.id) => Some((p.id, p.notablage_name())),
                _ => None,
            })
            .collect();
        if let Some(d) = &self.notablage {
            for (projekt, rel) in d.offene() {
                if matches!(was, Schliessen::Fenster) || projekte.iter().any(|(_, n)| *n == projekt)
                {
                    let name = self.zuletzt_name(std::path::Path::new(&projekt));
                    aus.push(trf!(
                        "Notablage: {name} · {rel}",
                        "Emergency storage: {name} · {rel}"
                    ));
                }
            }
        }
        for (id, _) in &projekte {
            let fund = self
                .fund_warteschlange
                .iter()
                .filter(|a| a.tab() == *id)
                .count()
                + usize::from(self.fund_laeuft.as_ref().is_some_and(|l| l.tab == *id));
            if fund > 0 {
                aus.push(trf!(
                    "Fundstellen: {fund} Änderung(en) anderer Seiten",
                    "Places: {fund} change(s) on other pages"
                ));
            }
            for f in self.fremde_schreiber.iter().filter(|f| f.tab == *id) {
                if !self.fund_laeuft.as_ref().is_some_and(|l| l.tab == *id) {
                    aus.push(trf!(
                        "Seite {} wird geschrieben",
                        "Writing page {}",
                        f.schluessel.1
                    ));
                }
            }
            if let Some(t) = self.tabs.iter().find_map(|t| match t {
                Tab::Projekt(p) if p.id == *id => Some(p),
                _ => None,
            }) && let Some(w) = t.nachschlagen.ausstehend()
            {
                aus.push(trf!("Nachschlagen: {w}", "Reference: {w}"));
            }
            if let Some(t) = self.tabs.iter().find_map(|t| match t {
                Tab::Projekt(p) if p.id == *id => Some(p),
                _ => None,
            }) && let Some(w) = t.aufbereiten.ausstehend()
            {
                aus.push(trf!("Aufbereiten: {w}", "Prepare entries: {w}"));
            }
            if (self.tab_ref(*id)).is_some_and(|t| t.merkzettel.ausstehend()) {
                aus.push(tr!("Merkzettel", "Notes").into());
            }
            if let Some(w) = self.tab_ref(*id).and_then(|t| t.aufbereiten.uebergibt()) {
                aus.push(trf!("Aufbereiten: {w}", "Prepare entries: {w}"));
            }
        }
        aus
    }

    /// Wie [`App::ausfuehren`]; mit `trotzdem` ohne zu warten („Trotzdem schließen“).
    fn ausfuehren_mit(&mut self, was: Schliessen, trotzdem: bool) -> Task<Message> {
        if !trotzdem && !self.schliessen_ausstehend(&was).is_empty() {
            if was == Schliessen::Fenster {
                // Der Lauf räumt noch auf (keine halben Dateien), dann schließt das Fenster.
                self.lauf_abbrechen();
            }
            self.nach_notablage = Some(was);
            if self.meldung.is_none() {
                self.melden(VOR_DEM_SCHLIESSEN.t(), false, None);
            }
            return self.schliessen_frist_stellen();
        }
        self.schliessen_seit = None;
        if matches!(self.dialog, Some(Dialog::Haengt { .. })) {
            self.dialog = None;
        }
        self.wartemeldung_weg();
        match was {
            Schliessen::Fenster if self.einbauen_vor_dem_ende() => iced::exit(),
            Schliessen::Fenster => Task::none(),
            Schliessen::Tab(id) => {
                if let Some(i) = self
                    .tabs
                    .iter()
                    .position(|t| matches!(t, Tab::Projekt(p) if p.id == id))
                {
                    self.tab_schliessen(i);
                }
                Task::none()
            }
            Schliessen::Wechseln { tab, rel } => {
                let wieder = self.wiederherstellen.clone();
                let Some(t) = self.projekt_mut().filter(|t| t.id == tab) else {
                    return Task::none();
                };
                let herstellen = wieder
                    .is_some_and(|(projekt, r)| r == rel && projekt == t.notablage_name())
                    && t.pfad(&rel).is_some();
                let geht = if t.seite_oeffnen(&rel) {
                    true
                } else if herstellen {
                    // Die Seitenliste ist vielleicht noch nicht gelesen.
                    t.waehlen(&rel);
                    t.workspace = Workspace::Pruefen;
                    true
                } else {
                    false
                };
                if !geht {
                    return Task::none();
                }
                self.datei_offen = false;
                self.seite_laden(rel)
            }
        }
    }

    /// D-C1: Frist für ein wartendes Schließen (einmal je Warten; geprüft im Takt,
    /// [`App::schliessen_frist_pruefen`]).
    fn schliessen_frist_stellen(&mut self) -> Task<Message> {
        if self.schliessen_seit.is_none() {
            self.schliessen_seit = Some(self.uhr.jetzt());
        }
        Task::none()
    }

    /// Im Takt: Wartet ein Schließen länger als die Frist auf Hintergrundarbeit, fragt der
    /// Dialog [`NOTABLAGE_ANTWORTET_NICHT`].
    fn schliessen_frist_pruefen(&mut self, jetzt: Instant) {
        let Some(seit) = self.schliessen_seit else {
            return;
        };
        if jetzt < seit + self.frist() {
            return;
        }
        self.schliessen_seit = None;
        let Some(was) = self.nach_notablage.clone() else {
            return;
        };
        if !self.schliessen_ausstehend(&was).is_empty() {
            self.dialog_einreihen(Dialog::Haengt { was });
        }
    }

    /// „Weiter warten“: der Dialog geht, die Frist beginnt neu.
    pub(crate) fn schliessen_weiter_warten(&mut self) -> Task<Message> {
        if matches!(self.dialog, Some(Dialog::Haengt { .. })) {
            self.dialog = None;
        }
        if self.nach_notablage.is_some() {
            self.schliessen_frist_stellen()
        } else {
            Task::none()
        }
    }

    /// „Trotzdem schließen“: ohne weiter zu warten (was aussteht, steht im Dialog).
    pub(crate) fn schliessen_trotzdem(&mut self, was: Schliessen) -> Task<Message> {
        self.dialog = None;
        self.nach_notablage = None;
        self.ausfuehren_mit(was, true)
    }

    /// Nach jeder Nachricht: Wartet ein Schließen und ist nichts mehr ausstehend, geht es
    /// weiter (D-I2: auch nach Fundstellen, Zuschnitt, Nachschlagen). Scheiterte das
    /// Speichern eines Eintrags im Nachschlagen, wird das Schließen abgebrochen.
    pub(crate) fn schliessen_weiter(&mut self) -> Task<Message> {
        let Some(was) = self.nach_notablage.clone() else {
            return Task::none();
        };
        let gescheitert = self.tabs.iter().any(|t| match t {
            Tab::Projekt(p) if gemeint(&was, p.id) => p.nachschlagen.gescheitert(),
            _ => false,
        });
        if gescheitert {
            self.nach_notablage = None;
            self.schliessen_seit = None;
            if matches!(self.dialog, Some(Dialog::Haengt { .. })) {
                self.dialog = None;
            }
            self.melden(NACHSCHLAG_NICHT_GESPEICHERT.t(), true, None);
            return Task::none();
        }
        let zettel = self.tabs.iter().position(
            |t| matches!(t, Tab::Projekt(p) if gemeint(&was, p.id) && p.merkzettel.gescheitert()),
        );
        if let Some(i) = zettel {
            self.nach_notablage = None;
            self.schliessen_seit = None;
            if matches!(self.dialog, Some(Dialog::Haengt { .. })) {
                self.dialog = None;
            }
            self.aktiv = i;
            self.melden(crate::merkzettel::NICHT_GESPEICHERT.t(), true, None);
            return Task::none();
        }
        // Eine Antwort, die sich nicht speichern ließ: bleiben und fragen.
        let antwort = self.tabs.iter().position(
            |t| matches!(t, Tab::Projekt(p) if gemeint(&was, p.id) && p.aufbereiten.gescheitert()),
        );
        if let Some(i) = antwort {
            self.nach_notablage = None;
            self.schliessen_seit = None;
            if matches!(self.dialog, Some(Dialog::Haengt { .. })) {
                self.dialog = None;
            }
            self.aktiv = i;
            self.melden(
                crate::aufbereiten::ANTWORT_NICHT_GESPEICHERT.t(),
                true,
                Some((
                    tr!("Verwerfen", "Discard"),
                    Message::Aufbereiten(crate::aufbereiten::AufbereitenNachricht::Verwerfen),
                )),
            );
            return Task::none();
        }
        if self.schliessen_ausstehend(&was).is_empty() {
            self.nach_notablage = None;
            return self.ausfuehren(was);
        }
        Task::none()
    }

    /// Ergebnis eines Auftrags der Notablage; wartet ein Schließen darauf, geht es weiter.
    ///
    /// R52: Hat der Auftrag eine Notfassung einer früheren Sitzung beiseitegelegt
    /// (`beiseite`), wird sie unter ihrem neuen Namen nachgelesen und angeboten, auch wenn
    /// das Lesen beim Start sie verpasst hat oder noch läuft.
    pub(crate) fn notablage_geschrieben(
        &mut self,
        schluessel: NotablageSchluessel,
        beiseite: Option<PathBuf>,
        ergebnis: Result<(), String>,
    ) -> Task<Message> {
        let mut nachlesen = Task::none();
        if let Some(d) = self.notablage.clone() {
            d.erledigt(&schluessel);
            if let Some(neu) = beiseite {
                // Eine schon als unlesbar gemeldete Datei heißt jetzt anders.
                for p in &mut self.notablage_unlesbar {
                    if d.verschoben(p).as_ref() == Some(&neu) {
                        *p = neu.clone();
                    }
                }
                nachlesen = d.nachlesen(neu);
            }
        }
        if let Err(e) = ergebnis {
            self.melden(
                trf!(
                    "Notablage nicht geschrieben: {e}",
                    "Emergency storage not written: {e}"
                ),
                true,
                None,
            );
        }
        let weiter = match self.nach_notablage.take() {
            Some(was) => self.ausfuehren(was),
            None => Task::none(),
        };
        Task::batch([nachlesen, weiter])
    }

    /// R52: Eine beiseitegelegte Notfassung ist nachgelesen: anbieten, wenn sie noch nicht
    /// bekannt und nicht entschieden ist; eine unlesbare bleibt mit „Verwerfen“ gelistet.
    pub(crate) fn notablage_nachgelesen(
        &mut self,
        pfad: PathBuf,
        ergebnis: Result<Option<NotablageEintrag>, Option<String>>,
    ) {
        let neu = match ergebnis {
            Ok(Some(e)) => self.angebot_aufnehmen(e, true),
            Ok(None) | Err(Some(_)) => {
                if self.notablage_unlesbar.contains(&pfad) {
                    false
                } else {
                    self.notablage_unlesbar.push(pfad);
                    true
                }
            }
            Err(None) => false, // inzwischen entfernt (verworfen oder abgelöst)
        };
        if neu {
            self.angebot_ordnen();
            self.notfassungen_pruefen();
            self.dialog_einreihen(Dialog::Notablage);
        }
    }

    /// Nimmt eine gelesene Notfassung ins Angebot auf, wenn sie nicht aus dieser Sitzung
    /// stammt, nicht entschieden und nicht schon bekannt ist (R52: mehrere je Seite
    /// erlaubt). Ist sie bekannt und `ort_neu`, gilt ihr neuer Dateiname. `true`: neu.
    fn angebot_aufnehmen(&mut self, e: NotablageEintrag, ort_neu: bool) -> bool {
        let Some(d) = self.notablage.clone() else {
            return false;
        };
        if d.ist_eigen(&e) || d.ist_erledigt(&e) {
            return false;
        }
        if let Some(a) = self
            .notablage_angebot
            .iter_mut()
            .find(|a| d.dieselbe(a, &e))
        {
            if ort_neu {
                a.datei = e.datei;
            }
            return false;
        }
        self.notablage_angebot.push(e);
        true
    }

    /// Neueste Notfassung zuerst (so steht je Seite die neueste, noch nicht entschiedene
    /// oben: sie ist das Angebot der Seite, R52).
    fn angebot_ordnen(&mut self) {
        self.notablage_angebot
            .sort_by_key(|a| std::cmp::Reverse(a.zeit));
    }

    /// Sperrt jede offene, unveränderte Seite, für die eine Notfassung angeboten wird (R45).
    fn notfassungen_pruefen(&mut self) {
        let ids: Vec<(u64, String)> = self
            .tabs
            .iter()
            .filter_map(|t| match t {
                Tab::Projekt(p) => p
                    .offen
                    .as_ref()
                    .filter(|o| !o.geaendert)
                    .map(|o| (p.id, o.rel.clone())),
                Tab::Start => None,
            })
            .collect();
        for (tab, rel) in ids {
            self.notfassung_pruefen(tab, &rel);
        }
    }

    /// „Verwerfen und …“ (R41) im Dialog „Nicht gespeichert“: führt `was` ohne Speichern
    /// aus. Die Notablage bleibt (nichts wird dort entfernt), und die App merkt sich die
    /// Notfassung, damit sie beim Wiederöffnen der Seite angeboten wird (R45).
    pub(crate) fn verwerfen_und(&mut self, was: Schliessen) -> Task<Message> {
        self.meldung = None;
        self.dialog = None;
        self.warten = None;
        let mut gemerkt = Vec::new();
        let dienst = self.notablage.clone();
        for t in &mut self.tabs {
            let Tab::Projekt(p) = t else {
                continue;
            };
            if !gemeint(&was, p.id) {
                continue;
            }
            let projekt = p.notablage_name();
            let Some(o) = p.offen.as_mut().filter(|o| o.geaendert) else {
                continue;
            };
            // R52: eine eigene Notfassung in ihrer eigenen Datei, unabhängig von der
            // Hauptdatei der Seite (die eine spätere Änderung wieder schreibt).
            let kennung = dienst
                .as_ref()
                .map(|d| d.neue_notfassung(&(projekt.clone(), o.rel.clone())));
            gemerkt.push(NotablageEintrag {
                projekt,
                rel: o.rel.clone(),
                seite: o.seite.clone(),
                erwartet: o.stand.clone(),
                zeit: SystemTime::now(),
                id: kennung.as_ref().and_then(|k| k.id.clone()),
                datei: kennung.map(|k| k.datei).unwrap_or_default(),
            });
            if matches!(was, Schliessen::Wechseln { .. }) {
                o.geaendert = false;
                o.faellig = None;
                o.speicher = SpeicherStatus::Sauber;
            }
        }
        let mut tasks = Vec::new();
        for e in gemerkt {
            if let Some(d) = &dienst {
                tasks.push(d.auslagern(&e));
            }
            // R52: Andere Notfassungen derselben Seite bleiben angeboten.
            self.notablage_angebot.push(e);
        }
        self.angebot_ordnen();
        // Erst die Aufträge (R46: Schließen wartet auf sie), dann ausführen.
        let jetzt = Task::batch(tasks);
        let weiter = self.ausfuehren(was);
        Task::batch([jetzt, weiter])
    }

    /// Strg+S, „jetzt versuchen“: die offene Seite des aktiven Tabs gleich speichern; im
    /// Konflikt den Konfliktdialog zeigen statt zu schreiben.
    pub(crate) fn jetzt_speichern(&mut self) -> Task<Message> {
        let Some(t) = self.projekt() else {
            return Task::none();
        };
        let id = t.id;
        match t.offen.as_ref().map(|o| &o.speicher) {
            Some(SpeicherStatus::Konflikt) => {
                self.dialog = Some(Dialog::Konflikt {
                    tab: id,
                    bestaetigen: false,
                });
                Task::none()
            }
            Some(_) => {
                let task = self.speichern_starten(id);
                let frueher = self
                    .tab_mit_id(id)
                    .and_then(|t| t.offen.as_ref())
                    .is_some_and(|o| o.speicher == SpeicherStatus::FrueherLaeuft);
                if frueher {
                    self.melden(FRUEHER_LAEUFT.t(), false, None);
                }
                task
            }
            None => Task::none(),
        }
    }

    /// `g` (pruefen.html:2379) und `StandSetzen`: Stand der offenen Seite über den
    /// zentralen Änderungsweg. Meldung „Seite: …“ (pruefen.html:1009).
    pub(crate) fn stand_setzen(&mut self, st: Option<SeitenStand>) {
        if self.laedt_sperrt() {
            return;
        }
        let o = match st {
            None => self.navigierbar(),
            Some(_) => self.projekt_mut().and_then(|t| t.offen.as_mut()),
        };
        let Some(o) = o else {
            return;
        };
        let st = st.unwrap_or(if o.seite.stand_der_seite() == SeitenStand::Geprueft {
            SeitenStand::Bearbeitung
        } else {
            SeitenStand::Geprueft
        });
        if o.stand_aendern(st) {
            self.melden(trf!("Seite: {}", "Page: {}", st.name()), false, None);
        }
    }

    /// Rückgängig (`true`) oder Wiederholen auf der offenen Seite des aktiven Tabs.
    pub(crate) fn verlauf(&mut self, zurueck: bool) {
        if self.laedt_sperrt() {
            return;
        }
        if let Some(o) = self.projekt_mut().and_then(|t| t.offen.as_mut()) {
            o.verlauf_anwenden(zurueck);
        }
    }

    /// Liest die Notablage im Hintergrund (beim Start); Ergebnis `NotablageGelesen`.
    /// R50: Bis das Ergebnis da ist, sind Änderungen an offenen Seiten gesperrt. Die Frist
    /// ist die der Einstellungen; kommen diese erst danach, gilt ab dann ihre Frist (gezählt
    /// vom Beginn des Lesens, siehe [`App::notablage_frist_setzen`]).
    pub fn notablage_lesen(&mut self) -> Task<Message> {
        let Some(d) = &self.notablage else {
            return Task::none();
        };
        self.notablage_lesung += 1;
        // Eine eigene Frist je Lesung: eine frühere Wache läuft mit ihrer weiter.
        self.notablage_frist = Arc::new(AtomicU64::new(frist_ms(self.frist())));
        let task = d.liste(self.notablage_frist.clone(), self.notablage_lesung);
        self.notablage_liest = true;
        for t in &mut self.tabs {
            if let Tab::Projekt(p) = t
                && let Some(o) = p.offen.as_mut()
            {
                o.notablage_offen = true;
            }
        }
        task
    }

    /// Klein b (Runde 4): Die Einstellungen sind geladen; die Wache des Lesens beim Start
    /// nimmt ihre Frist (die Lesung begann vielleicht noch mit der Standardfrist).
    pub(crate) fn notablage_frist_setzen(&mut self) {
        self.notablage_frist
            .store(frist_ms(self.frist()), Ordering::SeqCst);
    }

    /// Die Frist des Lesens beim Start: Ist es nicht fertig, wird die Sperre aufgehoben
    /// (Meldung [`NOTABLAGE_HAENGT`]); die Notfassungen kommen, sobald das Lesen doch klappt.
    pub(crate) fn notablage_frist(&mut self, nr: u64, abgelaufen: bool) {
        if !abgelaufen || !self.notablage_liest || nr != self.notablage_lesung {
            return;
        }
        self.notablage_liest = false;
        for t in &mut self.tabs {
            if let Tab::Projekt(p) = t
                && let Some(o) = p.offen.as_mut()
            {
                o.notablage_offen = false;
            }
        }
        self.melden(NOTABLAGE_HAENGT.t(), true, None);
    }

    /// Notfassungen gelesen: anbieten, wenn welche da sind (auch unlesbare Dateien). Eine
    /// schon offene, unveränderte Seite mit Notfassung wird gesperrt (R45).
    pub(crate) fn notablage_gelesen(
        &mut self,
        ergebnis: Result<(Vec<NotablageEintrag>, Vec<PathBuf>), String>,
    ) {
        self.notablage_liest = false;
        for t in &mut self.tabs {
            if let Tab::Projekt(p) = t
                && let Some(o) = p.offen.as_mut()
            {
                o.notablage_offen = false;
            }
        }
        match ergebnis {
            Ok((liste, unlesbar)) => {
                // R52: alle Notfassungen, mehrere je Seite; ohne die dieser Sitzung und die
                // schon entschiedenen. Eine schon bekannte (etwa nachgelesen unter ihrem
                // neuen Namen) behält ihren Eintrag.
                for e in liste {
                    self.angebot_aufnehmen(e, false);
                }
                self.angebot_ordnen();
                // Eine inzwischen beiseitegelegte Datei unter ihrem neuen Namen.
                let verschoben = |p: PathBuf| match &self.notablage {
                    Some(d) => d.verschoben(&p).unwrap_or(p),
                    None => p,
                };
                for p in unlesbar.into_iter().map(verschoben).collect::<Vec<_>>() {
                    if !self.notablage_unlesbar.contains(&p) {
                        self.notablage_unlesbar.push(p);
                    }
                }
                self.notfassungen_pruefen();
                if !self.notablage_angebot.is_empty() || !self.notablage_unlesbar.is_empty() {
                    // Klein a (Runde 4): nie einen offenen Dialog ersetzen.
                    self.dialog_einreihen(Dialog::Notablage);
                }
            }
            Err(e) => self.melden(
                trf!(
                    "Notablage nicht lesbar: {e}",
                    "Emergency storage not readable: {e}"
                ),
                true,
                None,
            ),
        }
    }

    /// R45: Die eben geladene Seite `rel` im Tab `tab`: ist für sie eine Notfassung
    /// bekannt, wird sie gesperrt und die Notablage angeboten („Wiederherstellen“ oder
    /// „Verwerfen“). So wird eine Notfassung nie still überschrieben.
    ///
    /// Läuft vor dem Anwenden einer ausstehenden Wiederherstellung (R50); wartet eine auf
    /// diese Seite, öffnet sich kein Dialog (sie wird gleich angewendet). Wird die
    /// Notablage noch gelesen, bleibt die Seite bis dahin gesperrt.
    pub(crate) fn notfassung_pruefen(&mut self, tab: u64, rel: &str) {
        let liest = self.notablage_liest;
        let Some(t) = self.tab_mit_id(tab) else {
            return;
        };
        let name = t.notablage_name();
        if let Some(o) = t.offen.as_mut().filter(|o| o.rel == rel) {
            o.notablage_offen = liest;
        }
        let gleich_hergestellt = self
            .wiederherstellen
            .as_ref()
            .is_some_and(|(p, r)| *p == name && r == rel);
        if !self
            .notablage_angebot
            .iter()
            .any(|e| e.projekt == name && e.rel == rel)
        {
            return;
        }
        if let Some(o) = self
            .tab_mit_id(tab)
            .and_then(|t| t.offen.as_mut())
            .filter(|o| o.rel == rel)
        {
            o.notfassung = true;
            if self.dialog.is_none() && !gleich_hergestellt {
                self.dialog = Some(Dialog::Notablage);
            }
        }
    }

    /// Schließt den Dialog der Notablage, wenn nichts mehr anzubieten ist.
    fn notablage_dialog_pruefen(&mut self) {
        if self.notablage_angebot.is_empty()
            && self.notablage_unlesbar.is_empty()
            && self.dialog == Some(Dialog::Notablage)
        {
            self.dialog = None;
        }
    }

    /// „Verwerfen“: entfernt genau diese Notfassung (R52: auch beiseitegelegt, nie eine
    /// andere), nie eine Seite; eine offene Seite dazu ist wieder änderbar, sobald keine
    /// weitere Notfassung für sie angeboten wird.
    pub(crate) fn notablage_verwerfen(&mut self, i: usize) -> Task<Message> {
        if i >= self.notablage_angebot.len() {
            return Task::none();
        }
        let e = self.notablage_angebot.remove(i);
        self.notablage_dialog_pruefen();
        // R52: Solange eine weitere Notfassung der Seite offen ist, bleibt sie gesperrt
        // (die nächste ist jetzt das Angebot der Seite).
        let weitere = self
            .notablage_angebot
            .iter()
            .any(|a| a.projekt == e.projekt && a.rel == e.rel);
        for t in &mut self.tabs {
            if let Tab::Projekt(p) = t
                && p.notablage_name() == e.projekt
                && let Some(o) = p.offen.as_mut().filter(|o| o.rel == e.rel)
            {
                o.notfassung = weitere;
            }
        }
        match &self.notablage {
            Some(d) => d.verwerfen(&e),
            None => Task::none(),
        }
    }

    /// „Verwerfen“ einer unlesbaren Datei der Notablage: löscht sie.
    pub(crate) fn notablage_unlesbar_verwerfen(&mut self, i: usize) -> Task<Message> {
        if i >= self.notablage_unlesbar.len() {
            return Task::none();
        }
        let pfad = self.notablage_unlesbar.remove(i);
        self.notablage_dialog_pruefen();
        match &self.notablage {
            Some(d) => d.unlesbar_loeschen(pfad),
            None => Task::none(),
        }
    }

    /// „Wiederherstellen“: Projekt öffnen (oder wählen), Seite frisch laden und die
    /// abgelegte Fassung als Änderung übernehmen ([`App::wiederherstellen_anwenden`]); sie
    /// wird dann mit Konfliktprüfung gegen den abgelegten `stand` gespeichert.
    pub(crate) fn notablage_wiederherstellen(&mut self, i: usize) -> Task<Message> {
        if i >= self.notablage_angebot.len() {
            return Task::none();
        }
        // R50: Das Angebot bleibt, bis die Wiederherstellung angewendet ist; scheitert das
        // Laden oder wird sie ersetzt, ist es noch da.
        let e = self.notablage_angebot[i].clone();
        let schluessel = (e.projekt.clone(), e.rel.clone());
        if self.schreiber_laeuft(&schluessel) {
            // R49: erst, wenn der frühere Schreiber dieser Seite fertig ist.
            self.melden(FRUEHER_LAEUFT.t(), false, None);
            return Task::none();
        }
        if self.dialog == Some(Dialog::Notablage) {
            self.dialog = None;
        }
        let ordner = PathBuf::from(&e.projekt);
        let offen = self
            .tabs
            .iter()
            .position(|t| matches!(t, Tab::Projekt(p) if p.notablage_name() == e.projekt));
        self.wiederherstellen = Some(schluessel);
        self.wiederherstellen_kennung = Some(Kennung::von(&e));
        match offen {
            Some(i) => {
                self.aktiv = i;
                self.datei_offen = false;
                self.wiederherstellen_weiter()
            }
            None => self.oeffnen(ordner),
        }
    }

    /// Wartet eine Wiederherstellung auf das aktive Projekt, wird ihre Seite geöffnet (erst
    /// speichern, dann wechseln wie jeder Seitenwechsel).
    pub(crate) fn wiederherstellen_weiter(&mut self) -> Task<Message> {
        let Some((projekt, rel)) = self.wiederherstellen.clone() else {
            return Task::none();
        };
        let Some(t) = self.projekt().filter(|t| t.notablage_name() == projekt) else {
            return Task::none();
        };
        let tab = t.id;
        self.nach_speichern(Schliessen::Wechseln { tab, rel })
    }

    /// Die frisch geladene Seite `rel` im Tab `tab`: wartet eine Wiederherstellung auf
    /// sie, wird die abgelegte Fassung als Änderung übernommen, `stand` ist der abgelegte.
    /// Angewendet wird die gewählte Notfassung, wenn sie noch angeboten wird; erst jetzt
    /// verlässt sie das Angebot (R50). Andere Notfassungen der Seite bleiben angeboten
    /// (R52); eine ältere auf eine neuere Fassung der Platte gibt beim Speichern einen
    /// ehrlichen Konflikt, weil ihr `stand` der abgelegte ist. Ihre Datei wird entfernt,
    /// sobald ihr Inhalt in der Notablage oder auf der Platte sicher ist.
    pub(crate) fn wiederherstellen_anwenden(&mut self, tab: u64, rel: &str) {
        let Some(t) = self.tab_mit_id(tab) else {
            return;
        };
        let name = t.notablage_name();
        if self.wiederherstellen != Some((name.clone(), rel.to_string())) {
            return;
        }
        self.wiederherstellen = None;
        let gewaehlt = self.wiederherstellen_kennung.take();
        let Some(i) = self.notablage_angebot.iter().position(|e| {
            e.projekt == name
                && e.rel == rel
                && gewaehlt
                    .as_ref()
                    .is_none_or(|k| e.ist(k.id.as_deref(), &k.datei))
        }) else {
            return; // inzwischen verworfen
        };
        if self.schluessel_von(tab).is_none_or(|k| k.1 != rel) {
            return;
        }
        let e = self.notablage_angebot.remove(i);
        if let Some(d) = &self.notablage {
            let k = Kennung::von(&e);
            d.erledigen(k.clone());
            d.abloesen(&(name.clone(), rel.to_string()), k);
        }
        let Some(o) = self.tab_mit_id(tab).and_then(|t| t.offen.as_mut()) else {
            return;
        };
        o.notfassung = false;
        o.stand = e.erwartet.clone();
        o.aendern_als(tr!("Wiederhergestellt", "Restored"), |s| {
            *s = e.seite.clone()
        });
        if e.erwartet.is_none() {
            // Ohne erwarteten `stand` nie ungeprüft schreiben: gleich ein Konflikt, die
            // Nutzer entscheiden (Klein b).
            o.speicher = SpeicherStatus::Konflikt;
            o.faellig = None;
            self.dialog = Some(Dialog::Konflikt {
                tab,
                bestaetigen: false,
            });
        }
        let text = trf!(
            "Ungespeicherte Änderungen von {} wiederhergestellt",
            "Unsaved changes from {} restored",
            zeit_text(e.zeit)
        );
        let weitere = self.notablage_angebot.len();
        if weitere > 0 {
            self.melden(
                trf!(
                    "{text} – {weitere} weitere in der Notablage",
                    "{text} – {weitere} more in the emergency storage"
                ),
                false,
                Some((tr!("Zeigen", "Show"), Message::NotablageZeigen)),
            );
        } else {
            self.melden(text, false, None);
        }
    }
}

/// Dialog „Nicht gespeichert – trotzdem schließen/wechseln?“; nennt Projekt und Seite
/// jeder ungespeicherten Seite (auch in Tabs im Hintergrund).
pub fn nicht_gespeichert_dialog<'a>(
    app: &'a App,
    was: &'a Schliessen,
    fehler: &'a str,
) -> Element<'a, Message> {
    let mut inhalt = column![t(nicht_gespeichert_text(was))].spacing(10);
    for id in app.betroffene(was) {
        inhalt = inhalt.push(t(crate::konflikt::ort_text(app, id)).font(stil::SANS_HALBFETT));
    }
    inhalt = inhalt.push(klein(fehler).style(stil::gedaempft));
    gestalt::dialog(
        tr!("Nicht gespeichert", "Not saved"),
        None,
        inhalt.into(),
        vec![
            button(t(tr!("Abbrechen", "Cancel")))
                .padding([7, 14])
                .style(stil::flach)
                .on_press(Message::MenueSchliessen)
                .into(),
            button(t(verwerfen_knopf(was)))
                .padding([7, 14])
                .style(stil::knopf)
                .on_press(Message::VerwerfenUndSchliessen(was.clone()))
                .into(),
        ],
        520.0,
        Message::MenueSchliessen,
    )
}

/// D-C1: Schließen wartet über die Frist: was aussteht, „Weiter warten“, „Trotzdem
/// schließen“.
pub fn haengt_dialog<'a>(app: &'a App, was: &'a Schliessen) -> Element<'a, Message> {
    let mut inhalt = Column::new().spacing(6);
    for zeile in app.schliessen_ausstehend(was) {
        inhalt = inhalt.push(t(zeile).font(stil::SANS_HALBFETT));
    }
    gestalt::dialog(
        NOTABLAGE_ANTWORTET_NICHT.t(),
        Some(tr!(
            "Was hier steht, ist noch nicht geschrieben; schließt die App jetzt, fehlt es.",
            "What is listed here has not been written yet; if the app closes now, it is lost."
        )),
        inhalt.into(),
        vec![
            button(t(tr!("Weiter warten", "Keep waiting")))
                .padding([7, 14])
                .style(stil::flach)
                .on_press(Message::SchliessenWeiterWarten)
                .into(),
            button(t(tr!("Trotzdem schließen", "Close anyway")))
                .padding([7, 14])
                .style(stil::knopf)
                .on_press(Message::SchliessenTrotzdem(was.clone()))
                .into(),
        ],
        520.0,
        Message::SchliessenWeiterWarten,
    )
}

/// Dialog beim Start: Notfassungen mit „Wiederherstellen“ und „Verwerfen“.
pub fn notablage_dialog(app: &App) -> Element<'_, Message> {
    let mut liste = Column::new().spacing(8);
    for (i, e) in app.notablage_angebot.iter().enumerate() {
        let projekt = app.zuletzt_name(std::path::Path::new(&e.projekt));
        // R52: Das Angebot ist neueste zuerst; eine weitere derselben Seite ist älter.
        let aelter = app.notablage_angebot[..i]
            .iter()
            .any(|a| a.projekt == e.projekt && a.rel == e.rel);
        let zeile = if aelter {
            trf!(
                "{projekt} · von {} · ältere Notfassung dieser Seite",
                "{projekt} · from {} · older emergency copy of this page",
                zeit_text(e.zeit)
            )
        } else {
            trf!(
                "{projekt} · von {}",
                "{projekt} · from {}",
                zeit_text(e.zeit)
            )
        };
        liste = liste.push(
            row![
                column![
                    t(e.rel.as_str()).font(stil::SANS_HALBFETT),
                    klein(zeile).style(stil::gedaempft),
                ]
                .spacing(2)
                .width(Length::Fill),
                button(t(tr!("Verwerfen", "Discard")))
                    .padding([6, 12])
                    .style(stil::flach)
                    .on_press(Message::NotablageVerwerfen(i)),
                button(t(tr!("Wiederherstellen", "Restore")))
                    .padding([6, 12])
                    .style(stil::knopf)
                    .on_press(Message::NotablageWiederherstellen(i)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    for (i, pfad) in app.notablage_unlesbar.iter().enumerate() {
        let name = pfad
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        liste = liste.push(
            row![
                column![
                    t(name).font(stil::SANS_HALBFETT),
                    klein(tr!(
                        "Unlesbare Notfassung – lässt sich nicht wiederherstellen",
                        "Unreadable emergency copy – cannot be restored"
                    ))
                    .style(stil::gedaempft),
                ]
                .spacing(2)
                .width(Length::Fill),
                button(t(tr!("Verwerfen", "Discard")))
                    .padding([6, 12])
                    .style(stil::flach)
                    .on_press(Message::NotablageUnlesbarVerwerfen(i)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    gestalt::dialog(
        tr!("Ungespeicherte Änderungen", "Unsaved changes"),
        Some(tr!(
            "Diese Seiten wurden nicht gespeichert (Absturz, Sperre, Konflikt). Wiederherstellen öffnet die Seite und speichert sie mit Konfliktprüfung; Verwerfen entfernt nur die Notfassung, nie die Seite.",
            "These pages were not saved (crash, lock, conflict). Restoring opens the page and saves it with a conflict check; discarding only removes the emergency copy, never the page."
        )),
        liste.into(),
        vec![
            button(t(tr!("Später", "Later")))
                .padding([7, 14])
                .style(stil::flach)
                .on_press(Message::MenueSchliessen)
                .into(),
        ],
        620.0,
        Message::MenueSchliessen,
    )
}
