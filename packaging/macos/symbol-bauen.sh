#!/bin/sh
# Erzeugt packaging/macos/AppIcon.icns aus symbol.svg (nur macOS: Quick Look, sips, iconutil).
# Das Symbol ist das Pult aus dem Logo (crates/gestalt/assets/lesepult-logo.svg), Strich GRUEN.
set -eu
cd "$(dirname "$0")/../.."
ARBEIT=$(mktemp -d)
qlmanage -t -s 1024 -o "$ARBEIT" packaging/macos/symbol.svg >/dev/null 2>&1
python3 -I packaging/macos/ecken.py "$ARBEIT/symbol.svg.png" "$ARBEIT/symbol.png"
SET="$ARBEIT/AppIcon.iconset"
mkdir -p "$SET"
for g in 16 32 128 256 512; do
  sips -z $g $g "$ARBEIT/symbol.png" --out "$SET/icon_${g}x${g}.png" >/dev/null
  sips -z $((g*2)) $((g*2)) "$ARBEIT/symbol.png" --out "$SET/icon_${g}x${g}@2x.png" >/dev/null
done
iconutil -c icns "$SET" -o packaging/macos/AppIcon.icns
rm -rf "$ARBEIT"

echo "Erzeugt: packaging/macos/AppIcon.icns"
