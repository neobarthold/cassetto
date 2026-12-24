#!/bin/bash
# Eltern-App (Phase 3): Die App (Benutzer cassetto) muss ihre Konfiguration lesen
# können. Bis 0.2.0 legte install.sh /etc/cassetto mit 0700 root an – dann las die
# App weder cassetto.toml (Quelle) noch updater.toml (Kanal) noch
# spotify-client.toml und lief still mit Standardwerten.
#   /etc/cassetto                 root:root 0711 (Durchgang, aber nicht auflisten)
#   cassetto.toml, updater.toml,  root:root 0644 (keine Geheimnisse)
#   updater-test.pub
#   spotify-client.toml,       root:cassetto 0640 (Geheimnisse, nur die App liest)
#   soloist-key
#   github-token               root:root 0600 (nur der Updater)
# Fehlende Dateien werden übersprungen. Ändert keine App-Daten; mehrfach ausführbar.
set -euo pipefail
E=/etc/cassetto

install -d -m 711 -o root -g root "$E"
chown root:root "$E"
chmod 711 "$E"

for f in cassetto.toml updater.toml updater-test.pub; do
    [[ -f "$E/$f" ]] || continue
    chown root:root "$E/$f"
    chmod 644 "$E/$f"
done
if getent group cassetto >/dev/null; then
    for f in spotify-client.toml soloist-key; do
        [[ -f "$E/$f" ]] || continue
        chown root:cassetto "$E/$f"
        chmod 640 "$E/$f"
    done
fi
if [[ -f "$E/github-token" ]]; then
    chown root:root "$E/github-token"
    chmod 600 "$E/github-token"
fi

sync
echo "0006: Rechte unter $E angepasst"
