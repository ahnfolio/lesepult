//! Welche Fassung im öffentlichen Repository steht. Alles, was nicht genau passt (fremde
//! Adresse, keine Prüfsumme), zählt als „keine neue Fassung“.

use lesepult_kern::einstellungen::Fassung;
use serde_json::Value;

/// Nicht `releases/latest`: Das übergeht Vorabversionen.
pub const ADRESSE: &str = "https://api.github.com/repos/ahnfolio/lesepult/releases?per_page=10";
/// Seite mit allen Fassungen.
pub const SEITE: &str = "https://github.com/ahnfolio/lesepult/releases";

/// Datei dieses Systems; ohne gibt es keine Aktualisierung.
pub const DATEI: Option<&str> = if cfg!(target_os = "macos") {
    Some("Lesepult-macos.dmg")
} else if cfg!(all(windows, target_arch = "x86_64")) {
    Some("Lesepult-Setup.exe")
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some("Lesepult-x86_64.AppImage")
} else {
    None
};

fn zahlen(version: &str) -> Option<[u32; 3]> {
    let mut teile = version.split('.').map(|t| {
        t.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| t.parse::<u32>().ok())
            .flatten()
    });
    let z = [teile.next()??, teile.next()??, teile.next()??];
    teile.next().is_none().then_some(z)
}

/// Ist die Fassung `a` neuer als `b`? Unlesbares ist nie neuer.
pub fn neuer(a: &str, b: &str) -> bool {
    matches!((zahlen(a), zahlen(b)), (Some(a), Some(b)) if a > b)
}

/// Stimmen Nummer, Adressen und Form der Prüfsumme? Gilt auch für einen gemerkten Fund.
pub fn gueltig(f: &Fassung) -> bool {
    let Some(datei) = DATEI else { return false };
    gueltig_fuer(f, datei)
}

fn gueltig_fuer(f: &Fassung, datei: &str) -> bool {
    zahlen(&f.version).is_some()
        && f.url == format!("{SEITE}/download/v{}/{datei}", f.version)
        && f.seite == format!("{SEITE}/tag/v{}", f.version)
        && f.sha256.len() == 64
        && f.sha256
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Die höchste Fassung mit der Datei `datei` aus der Antwort von [`ADRESSE`].
pub fn aus_antwort(json: &str, datei: &str) -> Result<Option<Fassung>, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let liste = v.as_array().ok_or(tr!(
        "unerwartete Antwort von GitHub",
        "unexpected response from GitHub"
    ))?;
    Ok(liste
        .iter()
        .filter(|r| r["draft"] != true)
        .filter_map(|r| {
            let version = r["tag_name"].as_str()?.strip_prefix('v')?;
            let d = r["assets"]
                .as_array()?
                .iter()
                .find(|a| a["name"] == datei)?;
            let f = Fassung {
                version: version.to_owned(),
                seite: r["html_url"].as_str()?.to_owned(),
                url: d["browser_download_url"].as_str()?.to_owned(),
                sha256: d["digest"].as_str()?.strip_prefix("sha256:")?.to_owned(),
                groesse: d["size"].as_u64()?,
            };
            gueltig_fuer(&f, datei).then_some(f)
        })
        .max_by_key(|f| zahlen(&f.version)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const D: &str = "Lesepult-Setup.exe";

    fn release(version: &str) -> Value {
        json!({
            "tag_name": format!("v{version}"),
            "html_url": format!("{SEITE}/tag/v{version}"),
            "draft": false,
            "prerelease": true,
            "assets": [
                {"name": "Anderes.zip", "size": 1},
                {
                    "name": D,
                    "size": 14_434_686,
                    "digest": format!("sha256:{}", "a1".repeat(32)),
                    "browser_download_url": format!("{SEITE}/download/v{version}/{D}"),
                },
            ],
        })
    }

    fn lesen(v: Value) -> Option<String> {
        aus_antwort(&v.to_string(), D).unwrap().map(|f| f.version)
    }

    #[test]
    fn vergleich() {
        assert!(neuer("0.10.0", "0.9.0"));
        assert!(neuer("1.0.0", "0.9.9"));
        for (a, b) in [
            ("0.3.0", "0.3.0"),
            ("0.2.9", "0.3.0"),
            ("x", "0.1.0"),
            ("0.3", "0.1.0"),
            ("0.3.0.1", "0.1.0"),
            ("+1.0.0", "0.1.0"),
            ("", "0.1.0"),
        ] {
            assert!(!neuer(a, b), "{a} {b}");
        }
    }

    #[test]
    fn hoechste_fassung() {
        let mut entwurf = release("9.0.0");
        entwurf["draft"] = json!(true);
        let liste = json!([
            release("0.9.0"),
            entwurf,
            release("0.10.0"),
            release("0.3.0")
        ]);
        let f = aus_antwort(&liste.to_string(), D).unwrap().unwrap();
        assert_eq!(f.version, "0.10.0");
        assert_eq!(f.groesse, 14_434_686);
        assert_eq!(f.sha256, "a1".repeat(32));
    }

    #[test]
    fn unpassendes_zaehlt_nicht() {
        assert_eq!(lesen(json!([])), None);
        assert_eq!(lesen(json!([{}, null, 3])), None);
        for (feld, wert) in [
            ("name", json!("Lesepult-macos.dmg")),
            ("digest", json!(null)),
            ("digest", json!("sha512:abc")),
            ("digest", json!("sha256:abc")),
            (
                "browser_download_url",
                json!("https://example.org/Lesepult-Setup.exe"),
            ),
            (
                "browser_download_url",
                json!(format!("{SEITE}/download/v0.4.0/../../x/{D}")),
            ),
        ] {
            let mut r = release("0.4.0");
            r["assets"][1][feld] = wert.clone();
            assert_eq!(
                lesen(json!([r, release("0.3.0")])),
                Some("0.3.0".into()),
                "{feld} {wert}"
            );
        }
        let mut r = release("0.4.0");
        r["html_url"] = json!("https://example.org");
        assert_eq!(lesen(json!([r])), None);
    }

    #[test]
    fn unsinn_ist_ein_fehler() {
        assert!(aus_antwort("", D).is_err());
        assert!(aus_antwort("<html>", D).is_err());
        assert!(aus_antwort(r#"{"message":"rate limit"}"#, D).is_err());
    }
}
