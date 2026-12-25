#!/bin/sh
# Packt Lesepult für Linux (x86_64) in eine einzige Datei, die ohne Installation startet.
#   packaging/linux/appimage-bauen.sh  → target/Lesepult-x86_64.AppImage
# LP_BINARY: fertiges Programm; sonst wird hier gebaut. Werkzeuge kommen in fester Fassung mit
# geprüfter Summe von github.com/AppImage.
set -eu
cd "$(dirname "$0")/../.."
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
if [ -z "${LP_BINARY:-}" ]; then
  cargo build --release -p lesepult-app
  LP_BINARY=target/release/lesepult
fi

ARBEIT=$(mktemp -d)
trap 'rm -rf "$ARBEIT"' EXIT
holen() { # Adresse, SHA-256, Ziel
  curl -fsSL --retry 3 -o "$3" "$1"
  echo "$2  $3" | sha256sum -c - >/dev/null
}
holen https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage \
  ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0 "$ARBEIT/appimagetool"
holen https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64 \
  2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d "$ARBEIT/runtime"
chmod +x "$ARBEIT/appimagetool"

BAUM="$ARBEIT/Lesepult.AppDir"
install -Dm755 "$LP_BINARY" "$BAUM/usr/bin/lesepult"
install -Dm644 crates/gestalt/assets/fonts/OFL.txt "$BAUM/usr/share/doc/lesepult/OFL-Schriften.txt"
install -Dm644 LICENSE "$BAUM/usr/share/doc/lesepult/LICENSE"
install -Dm644 packaging/FREMDLIZENZEN.txt "$BAUM/usr/share/doc/lesepult/FREMDLIZENZEN.txt"
install -Dm644 packaging/linux/lesepult.desktop "$BAUM/usr/share/applications/io.github.joberndo.lesepult.desktop"
install -Dm644 packaging/linux/lesepult.png "$BAUM/usr/share/icons/hicolor/256x256/apps/lesepult.png"
cp packaging/linux/lesepult.desktop "$BAUM/io.github.joberndo.lesepult.desktop"
cp packaging/linux/lesepult.png "$BAUM/lesepult.png"
ln -s lesepult.png "$BAUM/.DirIcon"
ln -s usr/bin/lesepult "$BAUM/AppRun"

ARCH=x86_64 VERSION="$VERSION" "$ARBEIT/appimagetool" --appimage-extract-and-run --no-appstream \
  --runtime-file "$ARBEIT/runtime" "$BAUM" target/Lesepult-x86_64.AppImage
echo "Gebaut: target/Lesepult-x86_64.AppImage"
