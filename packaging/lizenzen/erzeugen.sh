#!/bin/sh
# Schreibt packaging/FREMDLIZENZEN.txt neu (liegt jedem fertigen Paket bei). Nötig, wenn sich in
# Cargo.lock Bausteine ändern.
#   cargo install --locked cargo-about --features cli
#   packaging/lizenzen/erzeugen.sh
set -eu
cd "$(dirname "$0")/../.."
T=packaging/lizenzen/teile
ZIEL=packaging/FREMDLIZENZEN.txt
RUST=$(mktemp)
trap 'rm -f "$RUST"' EXIT
cargo about generate -c packaging/lizenzen/about.toml -m crates/lesepult-app/Cargo.toml \
  packaging/lizenzen/rust.hbs -o "$RUST"
teil() { # Überschrift, Datei
  printf '\n========================================================================\n%s\n\n' "$1"
  cat "$2"
}
{
  cat packaging/lizenzen/kopf.txt
  teil "ONNX Runtime (Microsoft), MIT" "$T/onnxruntime.txt"
  teil "utf8proc, MIT und Unicode" "$T/utf8proc.txt"
  teil "PortAudio, MIT" "$T/portaudio.txt"
  teil "KISS FFT (Mark Borgerding), BSD-3-Clause" "$T/kissfft.txt"
  teil "AppImage type2-runtime (nur Linux-Datei), MIT" "$T/type2-runtime.txt"
  teil "squashfuse (nur Linux-Datei), BSD-2-Clause" "$T/squashfuse.txt"
  teil "Zstandard (nur Linux-Datei), BSD-3-Clause" "$T/zstd.txt"
  teil "libfuse, Teil in lib/ und include/ (nur Linux-Datei), LGPL-2.1" "$T/libfuse-LGPL2.txt"
  teil "Rust-Bausteine" "$RUST"
  teil "Bausteine in ONNX Runtime" "$T/onnxruntime-fremdteile.txt"
} | sed 's/&quot;/"/g; s/&#x27;/'"'"'/g; s/&lt;/</g; s/&gt;/>/g; s/&amp;/\&/g' | tr -d '\r' > "$ZIEL"
echo "Geschrieben: $ZIEL"
