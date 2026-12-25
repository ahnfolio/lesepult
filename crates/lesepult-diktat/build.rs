//! Windows: Das Messprogramm bekommt UTF-8 als Zeichensatz. Ohne das öffnet ein Teil von
//! sherpa-onnx keine Dateien in Ordnern mit Umlaut (siehe `erkennung::pfad_geht`).

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=utf8.manifest");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let ordner = std::env::var("CARGO_MANIFEST_DIR").expect("setzt Cargo");
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{ordner}\\utf8.manifest");
    }
}
