#!/bin/sh
# Baut Lesepult.app für macOS.
#   packaging/macos/app-bauen.sh                 → target/Lesepult.app
#   packaging/macos/app-bauen.sh ~/Applications  → zusätzlich dorthin installieren
# Das Symbol (AppIcon.icns) erzeugt packaging/macos/symbol-bauen.sh aus symbol.svg.
set -eu
cd "$(dirname "$0")/../.."
# Version aus [workspace.package] der Cargo.toml im Wurzelordner
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
APP=target/Lesepult.app

# LP_BINARY: fertiges Programm (z. B. Universal-Build der CI); sonst hier bauen
if [ -z "${LP_BINARY:-}" ]; then
  cargo build --release -p lesepult-app
  LP_BINARY=target/release/lesepult
fi

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$LP_BINARY" "$APP/Contents/MacOS/lesepult"

cp packaging/macos/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"

# NSMicrophoneUsageDescription schon jetzt: das Diktat (Etappe B) braucht das Mikrofon.
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Lesepult</string>
  <key>CFBundleDisplayName</key><string>Lesepult</string>
  <key>CFBundleIdentifier</key><string>io.github.joberndo.lesepult</string>
  <key>CFBundleExecutable</key><string>lesepult</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleDevelopmentRegion</key><string>de</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>Für das Diktat; der Ton bleibt auf diesem Rechner.</string>
</dict>
</plist>
PLIST

# Ohne Apple-Konto nur „ad hoc“ signiert. Nötig ist das trotzdem: Eine heruntergeladene App
# ohne gültige Signatur des ganzen Bündels nennt macOS „beschädigt“ und bietet kein Öffnen an.
codesign --force --sign - "$APP"
codesign --verify --strict "$APP"

echo "Gebaut: $APP"
if [ "${1:-}" != "" ]; then
  mkdir -p "$1"
  rm -rf "$1/Lesepult.app"
  cp -R "$APP" "$1/"
  echo "Installiert: $1/Lesepult.app"
fi
