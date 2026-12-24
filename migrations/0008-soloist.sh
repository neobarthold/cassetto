#!/bin/bash
# Phase 5: Spotify Soloist (der Cassetto als Spotify-Connect-Lautsprecher).
#
# 1. Pakete: pipewire + wireplumber (Soloist spielt nur über PipeWire oder
#    PulseAudio, nicht über ALSA), avahi-utils (avahi-browse zum Prüfen von
#    Spotify Connect). Ohne Empfehlungen (kein pipewire-pulse). Vorher: halb
#    eingerichtete Pakete fertig einrichten, freien Platz prüfen; auf eine
#    laufende Paketverwaltung (unattended-upgrades) bis 10 min warten.
# 2. Benutzer soloist (System, Heimat /var/lib/cassetto/soloist, Gruppe audio für
#    seine PipeWire-Dienste): Soloist ist eine fremde Programmdatei mit
#    Netzwerkdienst im Heimnetz und soll weder die Bibliothek noch die
#    Geheimnisse der App sehen. Der Heimatordner gehört root (755); soloist
#    schreibt nur in bin/ (755), data/ (700), cache/ (700), state/ (755:
#    status.json liest die App). Alles andere im Heimatordner wird entfernt
#    (auch ~/.config: kein eigener Benutzer-Dienst, der beim Booten startet).
# 3. PipeWire/WirePlumber nur für soloist, root-eigen unter /etc/systemd/user
#    (eingetragen für alle, mit ConditionUser=soloist: SSH-Sitzungen von cassetto
#    bekommen keins). Lingering für soloist (Benutzer-Manager ohne Anmeldung,
#    startet beim Booten). WirePlumber-Regel (kopiert): nur die WM8960, ohne
#    ACP (Mixer bleibt der App), keine Aufnahme.
# 4. Drop-in mit der UID von soloist für cassetto-soloist.service: nach
#    user@<uid>.service, Bus und Steuer-Socket des Benutzer-Managers gesperrt.
# 5. /etc/cassetto/soloist-key root:root 600 (der Dienst bekommt ihn per
#    LoadCredential=, sonst liest ihn niemand).
# 6. Units cassetto-soloist.service/.path, cassetto-soloist-refresh.service/.timer
#    nach current/system verlinken (gehören zur App, folgen der Version) und
#    eintragen. cassetto.service zieht sie ab 0.5.0 per Wants= mit hoch; der
#    Dienst lädt Soloist beim ersten Start selbst (hier kein Download).
#
# Die Quelle der App (fake/soloist) stellt diese Migration nicht um: Die App
# nimmt Soloist, wenn soloist-key und spotify-client.toml da sind und
# cassetto.toml keine Quelle festlegt.
#
# Ändert keine App-Daten; mehrfach ausführbar.
set -euo pipefail
R="${CASSETTO_RELEASE_DIR:?}"
SYS=/etc/systemd/system
USR=/etc/systemd/user
H=/var/lib/cassetto/soloist
APT_OPTS=(-q -o DPkg::Lock::Timeout=600)

put() { # put <quelle> <ziel> <modus>
    install -m "$3" "$1" "$2.new"
    mv -T "$2.new" "$2"
}

write() { # write <ziel> <modus> (Inhalt von stdin)
    cat >"$1.new"
    chmod "$2" "$1.new"
    mv -T "$1.new" "$1"
}

# 1. Pakete
need=()
for p in pipewire wireplumber avahi-utils; do
    dpkg-query -W -f='${Status}' "$p" 2>/dev/null | grep -q 'install ok installed' || need+=("$p")
done
if ((${#need[@]})); then
    free_kb=$(df -Pk / | awk 'NR == 2 { print $4 }')
    if ((free_kb < 300 * 1024)); then
        echo "0008: zu wenig Platz auf / ($((free_kb / 1024)) MB frei, 300 MB nötig)" >&2
        exit 1
    fi
    # Halb eingerichtete Pakete (Stromausfall während eines Updates) zuerst;
    # dpkg selbst wartet nicht auf die Sperre, also bis 10 min wiederholen
    if [[ -n "$(dpkg --audit 2>/dev/null)" ]]; then
        for i in $(seq 60); do
            if dpkg --configure -a; then break; fi
            if ((i == 60)); then
                echo "0008: dpkg --configure -a scheitert" >&2
                exit 1
            fi
            sleep 10
        done
    fi
    apt-get "${APT_OPTS[@]}" update
    DEBIAN_FRONTEND=noninteractive apt-get "${APT_OPTS[@]}" install -y --no-install-recommends "${need[@]}"
fi

# 2. Benutzer und Ordner
if ! id soloist >/dev/null 2>&1; then
    useradd --system --user-group --home-dir "$H" --no-create-home \
        --shell /usr/sbin/nologin --comment "Cassetto Spotify Soloist" soloist
fi
usermod -aG audio soloist
install -d -m 755 -o root -g root "$H"
chown root:root "$H"
chmod 755 "$H"
for d in bin data cache state; do
    # Stand vor 0.5.0-Test: Heimatordner gehörte soloist, Einträge könnten
    # Links sein
    if [[ -L "$H/$d" ]]; then rm -f "$H/$d"; fi
done
install -d -m 755 -o soloist -g soloist "$H/bin" "$H/state"
install -d -m 700 -o soloist -g soloist "$H/data" "$H/cache"
chown soloist:soloist "$H/bin" "$H/state" "$H/data" "$H/cache"
chmod 755 "$H/bin" "$H/state"
chmod 700 "$H/data" "$H/cache"
# Zustandsdateien eines früheren Teststands nach state/
for f in status.json paired; do
    if [[ -f "$H/$f" && ! -L "$H/$f" && ! -e "$H/state/$f" ]]; then
        mv -T "$H/$f" "$H/state/$f"
    fi
done
shopt -s dotglob nullglob
for e in "$H"/*; do
    case "${e##*/}" in
        bin | data | cache | state) ;;
        *) rm -rf -- "$e" ;;
    esac
done
shopt -u dotglob nullglob

# 3. PipeWire nur für soloist (root-eigen, nicht im Heimatordner)
systemctl --global disable pipewire-pulse.socket pipewire-pulse.service filter-chain.service 2>/dev/null || true
for u in pipewire.socket pipewire.service wireplumber.service \
    pipewire-pulse.socket pipewire-pulse.service filter-chain.service; do
    install -d -m 755 "$USR/$u.d"
    write "$USR/$u.d/50-cassetto.conf" 644 <<'EOF'
# Cassetto (Migration 0008): PipeWire nur für den Benutzer soloist
[Unit]
ConditionUser=soloist
EOF
done
install -d -m 755 "$USR/sockets.target.wants" "$USR/default.target.wants" "$USR/pipewire.service.wants"
ln -sfn /usr/lib/systemd/user/pipewire.socket "$USR/sockets.target.wants/pipewire.socket"
ln -sfn /usr/lib/systemd/user/pipewire.service "$USR/default.target.wants/pipewire.service"
ln -sfn /usr/lib/systemd/user/wireplumber.service "$USR/pipewire.service.wants/wireplumber.service"
ln -sfn /usr/lib/systemd/user/wireplumber.service "$USR/pipewire-session-manager.service"
install -d -m 755 /etc/wireplumber/wireplumber.conf.d
put "$R/system/50-cassetto-wireplumber.conf" /etc/wireplumber/wireplumber.conf.d/50-cassetto.conf 644
if loginctl show-user soloist -p Linger 2>/dev/null | grep -q 'Linger=yes'; then
    # Units und Konfiguration neu lesen
    systemctl --user -M soloist@ daemon-reload 2>/dev/null || true
    systemctl --user -M soloist@ start pipewire.socket pipewire.service 2>/dev/null || true
    systemctl --user -M soloist@ restart wireplumber.service 2>/dev/null ||
        echo "0008: WirePlumber von soloist nicht neu gestartet"
else
    loginctl enable-linger soloist
fi

# 4. UID-Drop-in (System-Units lösen %U nicht nach User= auf)
uid=$(id -u soloist)
install -d -m 755 "$SYS/cassetto-soloist.service.d"
write "$SYS/cassetto-soloist.service.d/50-cassetto-uid.conf" 644 <<EOF
# Cassetto (Migration 0008): Benutzer soloist hat die UID $uid.
# PipeWire läuft in user@$uid.service; Bus und Steuer-Socket des
# Benutzer-Managers sind für Soloist gesperrt (kein systemd-run --user).
[Unit]
Wants=user@$uid.service
After=user@$uid.service

[Service]
InaccessiblePaths=-/run/user/$uid/systemd -/run/user/$uid/bus
EOF

# 5. Schlüssel nur für root (der Dienst bekommt ihn per LoadCredential=)
if [[ -f /etc/cassetto/soloist-key ]]; then
    chown root:root /etc/cassetto/soloist-key
    chmod 600 /etc/cassetto/soloist-key
fi

# 6. Units (Symlinks nach current, wie 0001)
link_unit() { # link_unit <unit> [<target, dessen wants es bekommt>]
    ln -sfn "/opt/cassetto/current/system/$1" "$SYS/$1"
    if [[ -n "${2:-}" ]]; then
        mkdir -p "$SYS/$2.wants"
        ln -sfn "$SYS/$1" "$SYS/$2.wants/$1"
    fi
}
link_unit cassetto-soloist.service multi-user.target
link_unit cassetto-soloist.path paths.target
link_unit cassetto-soloist-refresh.service
link_unit cassetto-soloist-refresh.timer timers.target
systemctl daemon-reload

sync
echo "0008: Soloist eingerichtet (Benutzer soloist, PipeWire, Units; lädt Soloist beim ersten Start)"
