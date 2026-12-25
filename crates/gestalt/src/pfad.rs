//! Symbolpfade im 24er Raster (Strichsymbole, ohne umschließendes `<svg>`).
//!
//! Herkunft: Hausgeschichte (`house-history/crates/app/src/ui.rs`) und der
//! Entwurfsgenerator `bauen.py` (`I_*`, `LOGO_LESEPULT`).

pub const HAUS: &str = r#"<path d="M3 11 12 4l9 7"/><path d="M5 10v10h14V10"/>"#;
pub const KARTE: &str = r#"<path d="m9 4-6 2v14l6-2 6 2 6-2V4l-6 2z"/><path d="M9 4v14M15 6v14"/>"#;
pub const QUELLE: &str = r#"<path d="M5 4h11l3 3v13H5z"/><path d="M9 10h6M9 14h6"/>"#;
pub const PRUEFEN: &str = r#"<path d="M12 3 2 20h20z"/><path d="M12 10v4M12 17h.01"/>"#;
pub const LUPE: &str = r#"<circle cx="11" cy="11" r="7"/><path d="m20 20-4-4"/>"#;
pub const LUPE_MINUS: &str = r#"<circle cx="11" cy="11" r="7"/><path d="m20 20-4-4M8 11h6"/>"#;
pub const GANZ: &str = r#"<path d="M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5"/>"#;
pub const ZURUECK: &str = r#"<path d="m15 18-6-6 6-6"/>"#;
pub const WEITER: &str = r#"<path d="m9 18 6-6-6-6"/>"#;
pub const UNTEN: &str = r#"<path d="m6 9 6 6 6-6"/>"#;
pub const RUECKGAENGIG: &str = r#"<path d="M9 14 4 9l5-5"/><path d="M4 9h10a6 6 0 0 1 0 12h-3"/>"#;
pub const WIEDERHOLEN: &str = r#"<path d="m15 14 5-5-5-5"/><path d="M20 9H10a6 6 0 0 0 0 12h3"/>"#;
pub const PLUS: &str = r#"<path d="M12 5v14M5 12h14"/>"#;
pub const KREUZ: &str = r#"<path d="M6 6l12 12M18 6 6 18"/>"#;
pub const RASTER: &str = r#"<rect x="4" y="4" width="6" height="6"/><rect x="14" y="4" width="6" height="6"/><rect x="4" y="14" width="6" height="6"/><rect x="14" y="14" width="6" height="6"/>"#;
pub const TABELLE: &str =
    r#"<rect x="3" y="4" width="18" height="16" rx="1"/><path d="M3 9h18M9 4v16M15 4v16"/>"#;
pub const HAKEN: &str = r#"<path d="m5 12 5 5 9-10"/>"#;
pub const PFEIL: &str = r#"<path d="M5 12h14M13 6l6 6-6 6"/>"#;
pub const STIFT: &str = r#"<path d="M4 20h4L19 9l-4-4L4 16z"/>"#;
pub const ORDNER: &str = r#"<path d="M3 7h6l2 2h10v10H3z"/>"#;
/// Laden: Pfeil nach unten in eine Ablage.
pub const LADEN: &str = r#"<path d="M12 4v11M8 11l4 4 4-4"/><path d="M4 15v5h16v-5"/>"#;
pub const EXPORT: &str = r#"<path d="M12 15V4M8 8l4-4 4 4"/><path d="M5 14v6h14v-6"/>"#;

// Aus `bauen.py`.
/// Mikrofon (`I_MIKRO`).
pub const MIKRO: &str = r#"<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5 11a7 7 0 0 0 14 0"/><path d="M12 18v3"/>"#;
/// Mikrofon, das gerade eine Stimme hört (gefüllt).
pub const MIKRO_STIMME: &str = r#"<rect x="9" y="3" width="6" height="11" rx="3" fill="black"/><path d="M5 11a7 7 0 0 0 14 0"/><path d="M12 18v3"/>"#;
/// Person (`I_PERSON`), Kopf und Schultern.
pub const PERSON: &str = r#"<circle cx="12" cy="8" r="4"/><path d="M4 21a8 8 0 0 1 16 0"/>"#;
/// Warndreieck (`I_WARN`).
pub const WARN: &str = r#"<path d="M12 3l10 18H2z"/><path d="M12 10v5"/><path d="M12 18h.01"/>"#;
/// Dokument mit Eselsohr (`I_DOKUMENT`).
pub const DOKUMENT: &str = r#"<path d="M6 3h8l4 4v14H6z"/><path d="M14 3v4h4"/>"#;
/// Lupe mit Plus (`I_LUPE_PLUS`).
pub const LUPE_PLUS: &str =
    r#"<circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/><path d="M11 8v6M8 11h6"/>"#;
/// Pult, Zeichen des Lesepults (Pfade von `LOGO_LESEPULT`).
pub const PULT: &str =
    r#"<path d="M4 14l16-5"/><path d="M12 11.5V21"/><path d="M8 21h8"/><path d="M7 9.5l8-2.5"/>"#;

/// Kreis mit „i“ für `info` (der Entwurf zeichnet ein „i“ im Kreis, kein Pfad in `bauen.py`).
pub const INFO: &str =
    r#"<circle cx="12" cy="12" r="9"/><path d="M12 11v6"/><path d="M12 7.5h.01"/>"#;

/// Kette (zwei Glieder), Werkzeug „Gekoppelt“: Foto und Abschrift folgen einander.
pub const KOPPLUNG: &str = r#"<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1"/><path d="M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>"#;
