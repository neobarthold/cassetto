#!/bin/bash
# Eltern-App (Phase 3): „Jetzt aktualisieren“ ohne Root-Rechte für die App.
# cassetto-update.path beobachtet /run/cassetto/update-request (legt die App an) und
# startet dann cassetto-update.service. Die Unit gehört zur App, nicht zur Hardware:
# verlinkt nach /opt/cassetto/current/system/ (folgt der aktiven Version, nach einem
# Rückfall auf eine ältere Release zeigt der Link ins Leere und wirkt nicht) und
# per Symlink in paths.target.wants/ aktiviert (wie 0001, nicht per systemctl
# enable: current zeigt hier noch auf die alte Version).
# Ändert keine App-Daten; mehrfach ausführbar.
set -euo pipefail
R="${CASSETTO_RELEASE_DIR:?}"
SYS=/etc/systemd/system

[[ -f "$R/system/cassetto-update.path" ]] || { echo "0005: $R/system/cassetto-update.path fehlt" >&2; exit 1; }

ln -sfn /opt/cassetto/current/system/cassetto-update.path "$SYS/cassetto-update.path"
mkdir -p "$SYS/paths.target.wants"
ln -sfn "$SYS/cassetto-update.path" "$SYS/paths.target.wants/cassetto-update.path"

systemctl daemon-reload
sync
echo "0005: cassetto-update.path verlinkt und aktiviert"
