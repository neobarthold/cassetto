#!/bin/bash
# Cassetto: Sicherheitsnetz für die WLAN-Einrichtung (Migration 0007).
# Läuft alle 2 Minuten als root (cassetto-wifi-guard.timer).
#
# 1. Hotspot: Die App beendet ihren Hotspot „Cassetto-Setup“ selbst (Erfolg,
#    Abbrechen, Zeitlimit 10 min, beim Beenden und beim nächsten Start). Ist
#    die App aber weg (abgestürzt, gestoppt) oder läuft derselbe Hotspot
#    länger als 15 Minuten, baut dieses Skript ihn ab und verbindet das
#    bekannte WLAN. Gemessen wird je Hotspot (UUID): Ein neuer Hotspot fängt
#    bei null an. Wissen aus der alten Mello (pi/wifi-watchdog.sh): Sonst blieb
#    das Gerät auf seinem Hotspot, bis jemand den Stecker zog.
# 2. Offline: Ist wlan0 länger als 5 Minuten getrennt und die App läuft nicht
#    (ihr WLAN-Wächter fehlt dann), verbinden lassen wie
#    `nmcli device connect wlan0` (NetworkManager gibt nach einigen
#    Fehlschlägen von selbst auf).
#
# Bestehende WLAN-Profile werden nie geändert. Als Hotspot gilt nur ein Profil
# „Cassetto-Setup“ im Zugangspunkt-Betrieb (ein fremdes Netz gleichen Namens
# bleibt unberührt).
set -u
AP_NAME="Cassetto-Setup"
MAX_SECONDS=${CASSETTO_HOTSPOT_MAX_SECONDS:-900}
OFFLINE_SECONDS=${CASSETTO_OFFLINE_MAX_SECONDS:-300}
RUN_DIR=${CASSETTO_GUARD_RUN_DIR:-/run}
STATE=$RUN_DIR/cassetto-wifi-guard.hotspot
OFFLINE=$RUN_DIR/cassetto-wifi-guard.offline-since

log() { echo "cassetto-wifi-guard: $*"; }

app_running() {
    systemctl is-active --quiet cassetto.service
}

# Ist das Profil (Name oder UUID) ein Zugangspunkt?
is_ap() {
    [[ "$(nmcli -g 802-11-wireless.mode connection show "$1" 2>/dev/null)" == ap ]]
}

# UUID des aktiven eigenen Hotspots (leer: keiner)
active_hotspot() {
    local name uuid
    while IFS=: read -r name uuid; do
        if [[ "$name" == "$AP_NAME" ]] && is_ap "$uuid"; then
            echo "$uuid"
            return
        fi
    done < <(nmcli -t -f NAME,UUID connection show --active 2>/dev/null)
}

connect_known() {
    nmcli --wait 60 device connect wlan0 >/dev/null 2>&1 \
        || log "bekanntes WLAN noch nicht verbunden; NetworkManager versucht es weiter"
}

leave_hotspot() { # leave_hotspot <uuid> <grund>
    log "beende den Hotspot ($2) und verbinde das bekannte WLAN"
    nmcli connection down "$1" >/dev/null 2>&1 || true
    nmcli connection delete "$1" >/dev/null 2>&1 || true
    connect_known
    rm -f "$STATE"
}

now=$(date +%s)
uuid=$(active_hotspot)
if [[ -n "$uuid" ]]; then
    rm -f "$OFFLINE"
    seen_uuid="" since=""
    [[ -f "$STATE" ]] && read -r seen_uuid since < "$STATE"
    if [[ "$seen_uuid" != "$uuid" || ! "$since" =~ ^[0-9]+$ ]]; then
        since=$now
        echo "$uuid $since" > "$STATE"
    fi
    if ! app_running; then
        leave_hotspot "$uuid" "die App läuft nicht"
    elif (( now - since >= MAX_SECONDS )); then
        leave_hotspot "$uuid" "seit $(( (now - since) / 60 )) Minuten aktiv"
    fi
    exit 0
fi
rm -f "$STATE"

# Übrig gebliebenes (inaktives) Hotspot-Profil entfernen
while IFS=: read -r name uuid; do
    if [[ "$name" == "$AP_NAME" ]] && is_ap "$uuid"; then
        nmcli connection delete "$uuid" >/dev/null 2>&1 && log "altes Hotspot-Profil entfernt"
    fi
done < <(nmcli -t -f NAME,UUID connection show 2>/dev/null)

# wlan0 lange getrennt, App läuft nicht: bekanntes WLAN verbinden lassen
state=$(nmcli -g GENERAL.STATE device show wlan0 2>/dev/null)
if [[ "$state" == 30* ]]; then # 30 (disconnected)
    [[ -f "$OFFLINE" ]] || echo "$now" > "$OFFLINE"
    since=$(cat "$OFFLINE")
    [[ "$since" =~ ^[0-9]+$ ]] || since=$now
    if ! app_running && (( now - since >= OFFLINE_SECONDS )); then
        log "wlan0 seit $(( (now - since) / 60 )) Minuten getrennt, App läuft nicht: verbinde das bekannte WLAN"
        connect_known
        rm -f "$OFFLINE"
    fi
else
    rm -f "$OFFLINE"
fi
exit 0
