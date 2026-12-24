#!/usr/bin/env bash
# Holt (oder aktualisiert) den Sysroot für den Cross-Build Mac → Raspberry Pi.
#
# Der Sysroot enthält Header, Bibliotheken und pkg-config-Dateien des Pi, gegen
# die `scripts/pi-build.sh` linkt. Er landet in `.sysroot/` (steht in .gitignore).
#
# Voraussetzungen auf dem Pi (einmalig, das Skript installiert sie mit --install-deps):
#   libinput-dev libudev-dev libgbm-dev libdrm-dev libxkbcommon-dev
#   libfontconfig-dev libfreetype-dev libegl-dev libgles-dev
#
# Aufruf:
#   scripts/pi-sysroot.sh                 # nur synchronisieren
#   scripts/pi-sysroot.sh --install-deps  # vorher die -dev-Pakete auf dem Pi installieren
#
# Variablen: CASSETTO_HOST (Standard cassetto.local), CASSETTO_USER (cassetto),
#            CASSETTO_SSH_KEY (~/.ssh/cassetto_ed25519)
set -euo pipefail

HOST="${CASSETTO_HOST:-cassetto.local}"
USER_="${CASSETTO_USER:-cassetto}"
KEY="${CASSETTO_SSH_KEY:-$HOME/.ssh/cassetto_ed25519}"
REPO="$(cd "$(dirname "$0")/.." && pwd)"
SYSROOT="$REPO/.sysroot"
SSH=(ssh -i "$KEY" -o IdentitiesOnly=yes -o BatchMode=yes)
RSYNC_SSH="ssh -i $KEY -o IdentitiesOnly=yes -o BatchMode=yes"

DEV_PACKAGES=(libinput-dev libudev-dev libgbm-dev libdrm-dev libxkbcommon-dev
              libfontconfig-dev libfreetype-dev libegl-dev libgles-dev)

if [[ "${1:-}" == "--install-deps" ]]; then
    echo "→ Installiere -dev-Pakete auf $HOST"
    "${SSH[@]}" "$USER_@$HOST" "sudo DEBIAN_FRONTEND=noninteractive apt-get update -q && \
        sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -q rsync ${DEV_PACKAGES[*]}"
fi

mkdir -p "$SYSROOT/usr/lib" "$SYSROOT/usr/share"

# Trixie hat "merged /usr": /lib ist ein Symlink auf usr/lib. Wir spiegeln das,
# damit Pfade wie /lib/aarch64-linux-gnu/libc.so.6 im Sysroot auflösbar sind.
ln -sfn usr/lib "$SYSROOT/lib"

# Große Ordner, die zum Linken nicht gebraucht werden, auslassen.
EXCLUDES=(--exclude 'dri/' --exclude 'gconv/' --exclude 'perl*/' --exclude 'python3*/'
          --exclude 'gdk-pixbuf*/' --exclude 'girepository*/' --exclude 'libLLVM*'
          --exclude '*.a' --exclude 'gstreamer*/' --exclude 'vdpau/')

echo "→ rsync /usr/include"
rsync -a --delete -e "$RSYNC_SSH" "$USER_@$HOST:/usr/include/" "$SYSROOT/usr/include/"
echo "→ rsync /usr/lib/aarch64-linux-gnu"
rsync -a --delete "${EXCLUDES[@]}" -e "$RSYNC_SSH" \
    "$USER_@$HOST:/usr/lib/aarch64-linux-gnu/" "$SYSROOT/usr/lib/aarch64-linux-gnu/"
echo "→ rsync /usr/share/pkgconfig"
rsync -a --delete -e "$RSYNC_SSH" "$USER_@$HOST:/usr/share/pkgconfig/" "$SYSROOT/usr/share/pkgconfig/"

# Absolute Symlinks (z. B. libfoo.so -> /lib/aarch64-linux-gnu/libfoo.so.1)
# zeigen am Mac ins Leere. Wir biegen sie relativ zum Sysroot um.
echo "→ Absolute Symlinks auflösen"
fixed=0
while IFS= read -r -d '' link; do
    target="$(readlink "$link")"
    if [[ "$target" == /* ]]; then
        ln -sfn "$SYSROOT$target" "$link"
        fixed=$((fixed + 1))
    fi
done < <(find "$SYSROOT/usr" -type l -print0)
echo "   $fixed Symlinks umgebogen"

du -sh "$SYSROOT" | awk '{print "✓ Sysroot bereit: " $1 " in '"$SYSROOT"'"}'
