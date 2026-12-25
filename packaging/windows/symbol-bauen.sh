#!/bin/sh
# Erzeugt aus packaging/macos/AppIcon.icns (vorher packaging/macos/symbol-bauen.sh) die Symbole
# für Windows (packaging/windows/lesepult.ico) und Linux (packaging/linux/lesepult.png).
# Nur macOS (iconutil, sips). Ohne den Rand, den macOS um das Symbol lässt.
set -eu
cd "$(dirname "$0")/../.."
ARBEIT=$(mktemp -d)
trap 'rm -rf "$ARBEIT"' EXIT
iconutil -c iconset packaging/macos/AppIcon.icns -o "$ARBEIT/s.iconset"
# Das Quadrat liegt bei 1024 px zwischen 100 und 924.
sips -c 824 824 "$ARBEIT/s.iconset/icon_512x512@2x.png" --out "$ARBEIT/voll.png" >/dev/null
set --
for g in 16 20 24 32 40 48 64 128 256; do
  sips -z $g $g "$ARBEIT/voll.png" --out "$ARBEIT/$g.png" >/dev/null
  set -- "$@" "$ARBEIT/$g.png"
done
python3 packaging/windows/ico.py packaging/windows/lesepult.ico "$@"
cp "$ARBEIT/256.png" packaging/linux/lesepult.png
echo "Erzeugt: packaging/windows/lesepult.ico, packaging/linux/lesepult.png"
