#!/bin/bash
# „Herunterfahren“ in der Eltern-App: Die App (Benutzer cassetto, ohne
# Anmelde-Sitzung) darf das Gerät über logind auch ausschalten. Dazu die
# polkit-Regel aus 0007 in der neuen Fassung kopieren (zusätzlich
# org.freedesktop.login1.power-off*).
#
# Nach einem Rückfall bleibt die Regel wirkungslos bestehen (ältere Versionen
# schalten nicht aus). Ändert keine App-Daten; mehrfach ausführbar.
set -euo pipefail
R="${CASSETTO_RELEASE_DIR:?}"
DST=/etc/polkit-1/rules.d/50-cassetto.rules

install -d -m 755 /etc/polkit-1/rules.d
install -m 644 "$R/system/50-cassetto.rules" "$DST.new"
mv -T "$DST.new" "$DST"
# polkitd liest rules.d bei Änderungen neu ein; Neustart nur, wenn er läuft
systemctl try-restart polkit.service 2>/dev/null || true

sync
echo "0009: Herunterfahren aus der Eltern-App erlaubt (polkit)"
