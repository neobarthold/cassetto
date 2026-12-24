#!/bin/bash
# Ton über das WM8960-Audio-HAT: Device-Tree-Overlay (wirkt nach Neustart),
# cassetto-audio.service, das bei jedem Start den Mixer so stellt, dass der
# Lautsprecher spielt (system/cassetto-audio.sh), und cassetto-touch-fix.service:
# Mit dem Overlay scheitert die erste Erkennung des Touch-Controllers.
#
# Beide Units samt Skript werden KOPIERT (nach /etc/systemd/system bzw.
# /usr/local/lib/cassetto), nicht nach /opt/cassetto/current verlinkt: Das Overlay
# bleibt nach einem Rückfall auf eine ältere Version in config.txt, also
# müssen auch die Units bleiben (README, „Migrationen“). Ändert eine spätere
# Release sie, kopiert eine neue Migration sie erneut.
set -euo pipefail
R="${CASSETTO_RELEASE_DIR:?}"
CONFIG=/boot/firmware/config.txt
SYS=/etc/systemd/system
LIB=/usr/local/lib/cassetto
changed=0

if ! grep -qE '^dtoverlay=wm8960-soundcard' "$CONFIG"; then
    # nicht an Ort und Stelle ändern (vfat, siehe 0002): .new, sync, umbenennen
    cp -p "$CONFIG" "$CONFIG.new"
    printf '\n[all]\n# cassetto (Migration 0003): WM8960-Audio-HAT\ndtoverlay=wm8960-soundcard\n' >> "$CONFIG.new"
    sync
    mv "$CONFIG.new" "$CONFIG"
    sync
    changed=1
    echo "0003: config.txt: dtoverlay=wm8960-soundcard"
fi

command -v amixer >/dev/null || DEBIAN_FRONTEND=noninteractive apt-get install -y -q alsa-utils

install -d -m 755 "$LIB"
mkdir -p "$SYS/multi-user.target.wants"
for name in cassetto-audio cassetto-touch-fix; do
    install -m 755 "$R/system/$name.sh" "$LIB/$name.sh.new"
    mv "$LIB/$name.sh.new" "$LIB/$name.sh"
    # mv ersetzt auch einen früheren Symlink nach current (statt durch ihn
    # hindurch in die Release zu schreiben); .new ist für systemd keine Unit
    install -m 644 "$R/system/$name.service" "$SYS/$name.service.new"
    mv -T "$SYS/$name.service.new" "$SYS/$name.service"
    ln -sfn "$SYS/$name.service" "$SYS/multi-user.target.wants/$name.service"
done
sync
systemctl daemon-reload

# Läuft das HAT schon (zweiter Lauf, Gerät schon neu gestartet): Mixer sofort stellen
if grep -q wm8960 /proc/asound/cards 2>/dev/null; then
    bash "$LIB/cassetto-audio.sh" || true
fi

sync
if (( changed )); then
    touch "${CASSETTO_REBOOT_MARKER:?}"
    echo "0003: Neustart nötig"
fi
