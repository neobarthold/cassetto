#!/bin/bash
# Display-Schlaf (Phase 2): Die App darf die Hintergrundbeleuchtung schalten.
# udev-Regel, die bl_power und brightness der Gruppe video beschreibbar macht
# (cassetto.service läuft mit SupplementaryGroups=video), und sofort anwenden.
# Ändert keine App-Daten; mehrfach ausführbar. Bleibt nach einem Rückfall
# wirkungslos bestehen (ältere Versionen schreiben nichts nach /sys).
set -euo pipefail
R="${CASSETTO_RELEASE_DIR:?}"

install -m 644 "$R/system/99-cassetto-backlight.rules" /etc/udev/rules.d/99-cassetto-backlight.rules.new
mv -T /etc/udev/rules.d/99-cassetto-backlight.rules.new /etc/udev/rules.d/99-cassetto-backlight.rules
udevadm control --reload || true
udevadm trigger --subsystem-match=backlight --action=change || true
udevadm settle --timeout=10 || true

for d in /sys/class/backlight/*; do
    [[ -e "$d/bl_power" ]] || continue
    echo "0004: $d bl_power $(stat -c '%G %A' "$d/bl_power")"
done
sync
echo "0004: udev-Regel für die Hintergrundbeleuchtung installiert"
