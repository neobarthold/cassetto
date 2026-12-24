#!/usr/bin/env bash
# Kopiert die Pi-Programmdatei nach ~/cassetto/ auf dem Pi.
#
# Schriften und .slint-Dateien sind in die Programmdatei eingebaut; es gibt
# keine weiteren Assets. Beispiel-Cover erzeugt das Programm beim ersten Start
# selbst (<App-Daten>/covers). Mit --covers werden stattdessen die fertigen
# Cover vom Mac kopiert (deterministisch erzeugt, also identisch und deutlich
# schneller als das Erzeugen auf dem Pi) nach ~/cassetto/appdata/covers; von Hand
# dann mit CASSETTO_APP_DIR=~/cassetto/appdata starten (docs/entwicklung.md, „Auf dem Pi“).
#
# Aufruf:
#   scripts/pi-deploy.sh            # nur Programmdatei
#   scripts/pi-deploy.sh --covers   # zusätzlich Beispiel-Cover vom Mac
#
# Variablen: CASSETTO_HOST (Standard cassetto.local), CASSETTO_USER (cassetto),
#            CASSETTO_SSH_KEY (~/.ssh/cassetto_ed25519)
set -euo pipefail

HOST="${CASSETTO_HOST:-cassetto.local}"
USER_="${CASSETTO_USER:-cassetto}"
KEY="${CASSETTO_SSH_KEY:-$HOME/.ssh/cassetto_ed25519}"
REPO="$(cd "$(dirname "$0")/.." && pwd)"
BIN="$REPO/target/aarch64-unknown-linux-gnu/release/cassetto-core"
RSYNC_SSH="ssh -i $KEY -o IdentitiesOnly=yes -o BatchMode=yes"

if [[ ! -x "$BIN" ]]; then
    echo "Keine Programmdatei unter $BIN – erst scripts/pi-build.sh ausführen." >&2
    exit 1
fi

# Zielordner vorab anlegen (das rsync von macOS kennt kein --mkpath)
$RSYNC_SSH "$USER_@$HOST" 'mkdir -p ~/cassetto/appdata/covers'

echo "→ Programmdatei nach $USER_@$HOST:~/cassetto/"
rsync -az -e "$RSYNC_SSH" "$BIN" "$USER_@$HOST:cassetto/cassetto-core"

if [[ "${1:-}" == "--covers" ]]; then
    # App-Daten am Mac (config.rs `app_dir`), anderer Ort: CASSETTO_APP_DIR
    SRC="${CASSETTO_APP_DIR:-$HOME/Library/Application Support/cassetto}/covers/"
    if [[ ! -d "$SRC" ]]; then
        echo "Keine Cover in $SRC – einmal am Mac 'cargo run -p cassetto-core --release' starten." >&2
        exit 1
    fi
    echo "→ Beispiel-Cover nach $USER_@$HOST:~/cassetto/appdata/covers/"
    rsync -a -e "$RSYNC_SSH" "$SRC" "$USER_@$HOST:cassetto/appdata/covers/"
fi

echo "✓ bereit: ssh $USER_@$HOST ~/cassetto/cassetto-core"
