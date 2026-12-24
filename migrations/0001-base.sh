#!/bin/bash
# Grundeinrichtung: Gruppen, Datenordner, udev-Regeln, systemd-Units,
# keine Anmelde-Konsole auf dem Display.
#
# Units werden nicht kopiert, sondern nach /opt/cassetto/current/system/ verlinkt:
# Sie folgen damit der aktiven Version (auch beim Rückfall). Aktiviert wird per
# Symlink in *.wants/ (wie systemctl enable), weil current beim ersten
# Einrichten erst nach den Migrationen umgeschaltet wird.
set -euo pipefail
R="${CASSETTO_RELEASE_DIR:?}"
SYS=/etc/systemd/system

id cassetto >/dev/null 2>&1 || { echo "Benutzer cassetto fehlt (scripts/install.sh legt ihn an)" >&2; exit 1; }
usermod -aG video,render,input,audio,tty cassetto

install -d -m 755 -o root -g root /var/lib/cassetto
install -d -m 750 -o cassetto -g cassetto /var/lib/cassetto/app

install -m 644 "$R/system/99-cassetto-touch.rules" /etc/udev/rules.d/99-cassetto-touch.rules
install -m 644 "$R/system/99-cassetto-console.rules" /etc/udev/rules.d/99-cassetto-console.rules
udevadm control --reload || true
udevadm trigger --subsystem-match=input --action=change || true
udevadm trigger --subsystem-match=tty --action=change || true

link_unit() {   # link_unit <unit> [<target, dessen wants es bekommt>]
    ln -sfn "/opt/cassetto/current/system/$1" "$SYS/$1"
    if [[ -n "${2:-}" ]]; then
        mkdir -p "$SYS/$2.wants"
        ln -sfn "$SYS/$1" "$SYS/$2.wants/$1"
    fi
}
link_unit cassetto.service multi-user.target
link_unit cassetto-boot-check.service multi-user.target
link_unit cassetto-trial.service multi-user.target
link_unit cassetto-update.service
link_unit cassetto-update.timer timers.target

# Die App zeichnet auf tty1; dort soll nie eine Anmeldung erscheinen
systemctl disable getty@tty1.service 2>/dev/null || true
systemctl mask getty@tty1.service

systemctl daemon-reload
# Alles auf die Karte, bevor der Updater die Migration als erledigt vermerkt
sync
echo "0001: Units verlinkt, getty@tty1 maskiert"
