//! Startpunkt der Desktop-App.

// Unter Windows ohne zusätzliches Konsolenfenster starten (nur im Release-Build).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gestalt::stil;
use lesepult_app::app::App;

fn main() -> iced::Result {
    // Nur die Fassung nennen, ohne Fenster (die CI prüft damit die Installationsdateien).
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("Lesepult {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    // Ohne Fenster: Auskunft für KI-Programme (siehe `mcp`).
    if std::env::args().nth(1).as_deref() == Some("--mcp") {
        #[cfg(windows)]
        laeuft_anzeigen("Lesepult-ki-laeuft\0");
        let (einstellungen, arbeit_wurzel) = lesepult_app::app::ablageorte();
        let q = lesepult_app::mcp::Quellen {
            einstellungen,
            heim: dirs::home_dir(),
            arbeit_wurzel,
            programm: Default::default(),
        };
        if let Err(e) = lesepult_app::mcp::dienen(&q, std::io::stdin().lock(), std::io::stdout()) {
            eprintln!("Lesepult: {e}");
        }
        return Ok(());
    }
    #[cfg(windows)]
    laeuft_anzeigen("Lesepult-laeuft\0");
    // Kein `application`: Foto, Text und Reiter können eigene Fenster haben (siehe `anordnung`).
    let mut programm = iced::daemon(App::starten, App::update, App::ansicht_von)
        .title(App::titel_von)
        .subscription(App::abo)
        .default_font(stil::SANS)
        // Die Spiegelseite zeichnet gedrehte und gestauchte Schrift als Umrisse
        // (Task 25g); ohne Kantenglättung wären sie gezackt.
        .antialiasing(true);
    for schrift in stil::SCHRIFTEN {
        programm = programm.font(schrift);
    }
    programm.run()
}

/// Meldet Windows unter einem festen Namen, dass Lesepult läuft, bis das Programm endet.
/// Installation und Deinstallation (`AppMutex` in `packaging/windows/lesepult.iss`) bitten
/// dann darum, es erst zu schließen. Mehrere Lesepulte dürfen weiter zugleich laufen. Unter
/// dem Namen für KI-Programme hält es nur das Deinstallieren auf ([Code] ebenda).
#[cfg(windows)]
fn laeuft_anzeigen(name: &str) {
    let name: Vec<u16> = name.encode_utf16().collect();
    // SAFETY: `name` endet mit 0 und lebt über den Aufruf. Das Handle bleibt absichtlich
    // offen; Windows schließt es mit dem Programm. Ein Fehler ist hier ohne Folgen.
    unsafe {
        windows_sys::Win32::System::Threading::CreateMutexW(std::ptr::null(), 0, name.as_ptr());
    }
}
