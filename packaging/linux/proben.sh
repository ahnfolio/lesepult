#!/bin/sh
# Probe der AppImage in der CI (braucht eine Anzeige, etwa xvfb-run, dazu xdotool,
# python3-xlib und imagemagick):
#   packaging/linux/proben.sh <AppImage> <Version>
# Nennt sie ihre Fassung, öffnet sie ein Fenster, und beendet sie sich beim Schließen?
set -eu
BILD=$(realpath "$1")
chmod +x "$BILD"
test "$("$BILD" --version)" = "Lesepult $2"

# Eigene Einstellungen, damit die Probe nichts Vorhandenes anfasst.
HOME=$(mktemp -d)
export HOME
unset XDG_CONFIG_HOME XDG_DATA_HOME || true
"$BILD" &
PID=$!
FENSTER=$(timeout 60 xdotool search --sync --onlyvisible --name '^Lesepult' | head -1)
echo "Fenster: $(xdotool getwindowname "$FENSTER")"
sleep 5
kill -0 "$PID"
import -window root "${RUNNER_TEMP:-/tmp}/probe-linux.png"
# Schließen wie über das Kreuz (das kann erst ein neueres xdotool als das der CI)
python3 - "$FENSTER" <<'PY'
import sys
from Xlib import X, display
from Xlib.protocol import event
d = display.Display()
f = d.create_resource_object("window", int(sys.argv[1]))
daten = (32, [d.intern_atom("WM_DELETE_WINDOW"), X.CurrentTime, 0, 0, 0])
f.send_event(event.ClientMessage(window=f, client_type=d.intern_atom("WM_PROTOCOLS"), data=daten))
d.sync()
PY
for _ in $(seq 30); do
  if ! kill -0 "$PID" 2>/dev/null; then
    wait "$PID"
    echo "Sauber beendet."
    exit 0
  fi
  sleep 1
done
echo "Lesepult hat sich nach dem Schließen nicht beendet." >&2
kill "$PID"
exit 1
