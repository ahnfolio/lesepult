#!/bin/sh
# Probe der automatischen Aktualisierung mit dem gebauten Abbild (CI):
#   packaging/macos/aktualisieren-proben.sh target/Lesepult-macos.dmg 0.3.0 [Ordner]
# Eine „ältere“ App im Ordner (sonst ein eigener, der wieder wegkommt) wird durch die aus dem
# Abbild ersetzt und nennt dann ihre Fassung. Das Fenster und der Neustart mit `open`
# gehören nicht zur Probe.
set -eu
cd "$(dirname "$0")/../.."
DMG=$(realpath "$1")
ORDNER=${3:-$(mktemp -d)}
APP="$ORDNER/Lesepult-Probe.app"
trap 'rm -rf "$APP"; [ -n "${3:-}" ] || rm -rf "$ORDNER"' EXIT
mkdir -p "$APP/Contents/MacOS"
echo alt > "$APP/Contents/MacOS/lesepult"
LESEPULT_PROBE_DMG="$DMG" LESEPULT_PROBE_VERSION="$2" LESEPULT_PROBE_ZIEL="$APP" \
LESEPULT_PROBE_SHA256=$(shasum -a 256 "$DMG" | cut -d' ' -f1) \
  cargo test -p lesepult-app --lib -- --ignored --exact aktualisierung::einbau::tests::echtes_abbild
codesign --verify --strict "$APP"
test "$("$APP/Contents/MacOS/lesepult" --version)" = "Lesepult $2"
if xattr -r "$APP" | grep -q com.apple.quarantine; then
  echo "Die neue Fassung würde beim ersten Start gesperrt." >&2
  exit 1
fi
ls -A "$ORDNER"
echo "Aktualisiert."
