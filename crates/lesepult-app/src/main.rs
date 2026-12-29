//! Startpunkt der Desktop-App.

// Unter Windows ohne zusätzliches Konsolenfenster starten (nur im Release-Build).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gestalt::stil;
use lesepult_app::app::App;

/// Symbol des Fensters (Windows, Linux); unter macOS kommt es aus der App.
const SYMBOL: &[u8] = include_bytes!("../../../packaging/linux/lesepult.png");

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
        };
        if let Err(e) = lesepult_app::mcp::dienen(&q, std::io::stdin().lock(), std::io::stdout()) {
            eprintln!("Lesepult: {e}");
        }
        return Ok(());
    }
    #[cfg(windows)]
    laeuft_anzeigen("Lesepult-laeuft\0");
    let mut programm = iced::application(App::neu, App::update, App::view)
        .title(App::titel)
        .subscription(App::abo)
        .default_font(stil::SANS)
        .window(iced::window::Settings {
            size: iced::Size::new(1440.0, 900.0),
            // Schmaler wird es nicht: Band und Fußleiste zeigen dann noch jeden Knopf. So passt
            // auf einem Laptop der Browser daneben (Seiten ohne Foto).
            min_size: Some(iced::Size::new(640.0, 560.0)),
            icon: iced::window::icon::from_file_data(SYMBOL, None).ok(),
            // Gleicher Name wie die `.desktop`-Datei: So findet der Schreibtisch das Symbol.
            #[cfg(target_os = "linux")]
            platform_specific: iced::window::settings::PlatformSpecific {
                application_id: "io.github.joberndo.lesepult".into(),
                ..Default::default()
            },
            ..Default::default()
        })
        // Die Spiegelseite zeichnet gedrehte und gestauchte Schrift als Umrisse
        // (Task 25g); ohne Kantenglättung wären sie gezackt.
        .antialiasing(true)
        // Schließen fragt erst die App (`Message::FensterSchliessen`): sie speichert vorher
        // und wartet auf das Ergebnis.
        .exit_on_close_request(false);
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
