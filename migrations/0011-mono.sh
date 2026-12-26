#!/bin/bash
# Mono als Standard: Hinter das Gitter passt nur eine Lautsprecherbox, sie hängt
# nur an einem Kanal. cassetto-audio.sh legt deshalb beide Kanäle zusammen. Migration
# 0003 hat das Skript nach /usr/local/lib/cassetto kopiert, hier kommt die neue
# Fassung dorthin.
#
# Bleibt nach einem Rückfall bestehen und passt zu älteren Versionen (sie stellen
# nur die Lautstärke). Ändert keine App-Daten; mehrfach ausführbar.
set -euo pipefail
R="${CASSETTO_RELEASE_DIR:?}"
LIB=/usr/local/lib/cassetto

install -d -m 755 "$LIB"
install -m 755 "$R/system/cassetto-audio.sh" "$LIB/cassetto-audio.sh.new"
mv "$LIB/cassetto-audio.sh.new" "$LIB/cassetto-audio.sh"

# Läuft das HAT schon, gilt es sofort, sonst ab dem nächsten Start
if grep -q wm8960 /proc/asound/cards 2>/dev/null; then
    bash "$LIB/cassetto-audio.sh" || true
fi

sync
echo "0011: Ton auf Mono"
