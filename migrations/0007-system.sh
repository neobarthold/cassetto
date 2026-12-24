#!/bin/bash
# Systemfunktionen (Phase 4): WLAN und Bluetooth aus der App.
#
# 1. polkit-Regel: Die App (Benutzer cassetto, ohne Anmelde-Sitzung) darf genau
#    die nötigen NetworkManager-Aktionen (Verbinden, Profile anlegen/speichern/
#    löschen, Suche, Hotspot mit Passwort) und das Gerät neu starten (logind).
#    polkitd ist auf Raspberry Pi OS Trixie installiert; fehlt es, wird es
#    nachinstalliert (ohne polkit lehnt NetworkManager Nicht-root-Aufrufe ab).
#    Bluetooth (BlueZ) braucht keine Regel: Seine D-Bus-Policy erlaubt Aufrufe
#    allen lokalen Benutzern (auf dem Gerät als cassetto geprüft).
# 2. WLAN-Energiesparen aus (wie die alte Mello). Wirkt ab der nächsten
#    Verbindung (Neustart, Wechsel); die bestehende Verbindung wird hier
#    bewusst NICHT neu aufgebaut (das Gerät hängt nur am WLAN).
# 3. Captive Portal: dnsmasq des Hotspots löst jeden Namen auf 10.42.0.1 auf.
# 4. Bluetooth entsperren (rfkill). Raspberry Pi OS sperrt es ab Werk; die
#    Sperre merkt sich systemd-rfkill über Neustarts.
# 5. WLAN-Wächter (Timer, root): baut einen zurückgelassenen Hotspot ab und
#    verbindet das bekannte WLAN, wenn die App nicht läuft.
#
# Bestehende WLAN-Profile bleiben unberührt. Ändert keine App-Daten; mehrfach
# ausführbar. Dateien werden KOPIERT: Nach einem Rückfall bleiben sie
# wirkungslos bestehen (ältere Versionen fragen weder NetworkManager noch
# BlueZ, und ohne Hotspot tut der Wächter nichts).
set -euo pipefail
R="${CASSETTO_RELEASE_DIR:?}"
LIB=/usr/local/lib/cassetto
SYS=/etc/systemd/system

put() { # put <quelle> <ziel> <modus>
    install -m "$3" "$1" "$2.new"
    mv -T "$2.new" "$2"
}

# 1. polkit
if ! command -v pkcheck >/dev/null && [[ ! -x /usr/lib/polkit-1/polkitd ]]; then
    # Paketlisten erst auffrischen (auf einem frischen Image oft veraltet)
    apt-get update -q
    DEBIAN_FRONTEND=noninteractive apt-get install -y -q polkitd
fi
install -d -m 755 /etc/polkit-1/rules.d
put "$R/system/50-cassetto.rules" /etc/polkit-1/rules.d/50-cassetto.rules 644
# polkitd liest rules.d bei Änderungen neu ein; Neustart nur, wenn er läuft
systemctl try-restart polkit.service 2>/dev/null || true

# 2. Energiesparen aus (gilt ab der nächsten Verbindung)
install -d -m 755 /etc/NetworkManager/conf.d
put "$R/system/99-cassetto-wifi-powersave.conf" /etc/NetworkManager/conf.d/99-cassetto-wifi-powersave.conf 644

# 3. Captive Portal (nur geteilte Verbindungen = Hotspot)
install -d -m 755 /etc/NetworkManager/dnsmasq-shared.d
put "$R/system/cassetto-captive.conf" /etc/NetworkManager/dnsmasq-shared.d/cassetto-captive.conf 644
# Konfiguration neu lesen, ohne Verbindungen anzufassen
nmcli general reload conf 2>/dev/null || true

# 4. Bluetooth entsperren (sysfs; das Programm rfkill ist nicht installiert)
for r in /sys/class/rfkill/rfkill*; do
    [[ -e "$r/type" ]] || continue
    if [[ "$(cat "$r/type")" == bluetooth && "$(cat "$r/soft")" == 1 ]]; then
        echo 0 > "$r/soft" && echo "0007: Bluetooth entsperrt ($(cat "$r/name"))"
    fi
done
# gemerkten Zustand gleich mitziehen (sonst erst beim Herunterfahren)
for f in /var/lib/systemd/rfkill/*:bluetooth; do
    [[ -f "$f" ]] || continue
    echo 0 > "$f"
done

# 5. WLAN-Wächter
install -d -m 755 "$LIB"
put "$R/system/cassetto-wifi-guard.sh" "$LIB/cassetto-wifi-guard.sh" 755
for u in cassetto-wifi-guard.service cassetto-wifi-guard.timer; do
    put "$R/system/$u" "$SYS/$u" 644
done
mkdir -p "$SYS/timers.target.wants"
ln -sfn "$SYS/cassetto-wifi-guard.timer" "$SYS/timers.target.wants/cassetto-wifi-guard.timer"
systemctl daemon-reload
systemctl start cassetto-wifi-guard.timer || true

sync
echo "0007: WLAN/Bluetooth für die App eingerichtet (polkit, Energiesparen aus ab nächster Verbindung, Captive Portal, Bluetooth entsperrt, Wächter)"
