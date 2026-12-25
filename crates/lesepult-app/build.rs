//! Windows: Symbol und Versionsangaben in `lesepult.exe` einbauen (Startmenü, Taskleiste,
//! Eigenschaften der Datei). Auf den anderen Systemen gibt es nichts zu tun.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../packaging/windows/lesepult.ico");
    println!("cargo:rerun-if-changed=../lesepult-diktat/utf8.manifest");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("../../packaging/windows/lesepult.ico")
            .set("ProductName", "Lesepult")
            .set("FileDescription", "Lesepult")
            // Das Sprachmodell liegt oft unter einem Benutzernamen mit Umlaut.
            .set_manifest_file("../lesepult-diktat/utf8.manifest")
            .compile()
            .expect("Symbol und Versionsangaben einbauen");
    }
}
