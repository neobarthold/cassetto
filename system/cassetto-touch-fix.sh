#!/bin/bash
# Cassetto: Touch-Controller (Goodix, I2C 10-005d) nachträglich anbinden.
#
# Mit dem WM8960-Overlay scheitert die erste Erkennung des Touch Display 2 beim
# Booten ("Goodix-TS 10-005d: I2C communication failure: -5"); ein zweiter
# Versuch etwas später klappt. Ist der Touch schon da, tut das Skript nichts.
set -u
DRV=/sys/bus/i2c/drivers/Goodix-TS
DEV=10-005d

for _ in $(seq 20); do
    [[ -e "$DRV/bind" ]] && break
    sleep 0.5
done
if [[ -e "$DRV/$DEV" ]]; then
    echo "cassetto-touch-fix: Touch schon angebunden"
    exit 0
fi
if [[ ! -w "$DRV/bind" ]]; then
    echo "cassetto-touch-fix: kein Goodix-Treiber ($DRV), nichts zu tun"
    exit 0
fi
for i in 1 2 3 4 5; do
    echo "$DEV" > "$DRV/bind" 2>/dev/null || true
    sleep 1
    if [[ -e "$DRV/$DEV" ]]; then
        echo "cassetto-touch-fix: Touch angebunden (Versuch $i)"
        udevadm settle --timeout=5 || true
        exit 0
    fi
done
echo "cassetto-touch-fix: Touch nach 5 Versuchen nicht angebunden" >&2
exit 0
