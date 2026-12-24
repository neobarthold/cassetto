#!/usr/bin/env bash
# Dreht die Touch-Eingabe auf dem Pi passend zur Bild-Drehung.
#
# Hintergrund: Das Panel ist hochkant (720 × 1280), die App zeichnet quer
# (1280 × 720). Slint linuxkms dreht nur das Bild (SLINT_KMS_ROTATION, 0/90/180/270,
# cassetto-core setzt unter Linux 90, wenn nichts gesetzt ist). Touch-Koordinaten
# reicht Slint 1.19 ungedreht weiter; deshalb dreht libinput sie über eine
# Kalibriermatrix (udev-Regel), passend zur gewählten Drehung.
#
# Herleitung (Slint: canvas.rotate(w) dann translate, Touch-Achsen = Panel-Achsen):
#    90: Bildschirm (sx, sy) = (720 − wy, wx)   → Fenster x = sy,     y = 1 − sx
#   270: Bildschirm (sx, sy) = (wy, 1280 − wx)  → Fenster x = 1 − sy, y = sx
#
# Aufruf:  scripts/pi-rotation.sh 90|270
# Danach cassetto-core mit derselben Drehung starten, z. B.
#   SLINT_KMS_ROTATION=270 ~/cassetto/cassetto-core
#
# Variablen: CASSETTO_HOST (Standard cassetto.local), CASSETTO_USER (cassetto),
#            CASSETTO_SSH_KEY (~/.ssh/cassetto_ed25519)
set -euo pipefail

HOST="${CASSETTO_HOST:-cassetto.local}"
USER_="${CASSETTO_USER:-cassetto}"
KEY="${CASSETTO_SSH_KEY:-$HOME/.ssh/cassetto_ed25519}"
SSH=(ssh -i "$KEY" -o IdentitiesOnly=yes -o BatchMode=yes)

case "${1:-}" in
    90)  MATRIX="0 1 0 -1 0 1" ;;
    270) MATRIX="0 -1 1 1 0 0" ;;
    0)   MATRIX="1 0 0 0 1 0" ;;
    *)   echo "Aufruf: $0 90|270 (0 = Regel neutral)" >&2; exit 1 ;;
esac

RULE="ENV{ID_INPUT_TOUCHSCREEN}==\"1\", ENV{LIBINPUT_CALIBRATION_MATRIX}=\"$MATRIX\""

echo "→ udev-Regel für Drehung $1 auf $HOST: $MATRIX"
"${SSH[@]}" "$USER_@$HOST" "echo '# cassetto: Touch passend zu SLINT_KMS_ROTATION=$1 (scripts/pi-rotation.sh)
$RULE' | sudo tee /etc/udev/rules.d/99-cassetto-touch.rules >/dev/null && \
    sudo udevadm control --reload && \
    sudo udevadm trigger --subsystem-match=input --action=change && \
    sleep 1 && udevadm info /dev/input/event0 | grep LIBINPUT_CALIBRATION || true"

echo "✓ Touch gedreht. cassetto-core mit SLINT_KMS_ROTATION=$1 starten."
