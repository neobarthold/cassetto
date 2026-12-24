#!/bin/bash
# Ruhiger Start: kein Regenbogen, keine Kernel-Meldungen und kein Cursor auf
# dem Display, Bildschirm nie schwarz geschaltet. Ergänzt nur, ersetzt nichts.
# Wirkt nach einem Neustart (fordert ihn an, wenn sich etwas geändert hat).
#
# Dateien auf /boot/firmware (vfat) nie an Ort und Stelle ändern: neue Fassung
# als .new schreiben, sync, umbenennen, sync. Ein Stromausfall hinterlässt so
# die alte oder die neue Datei, nie eine leere (sonst bootet der Pi nicht).
set -euo pipefail
BOOT=/boot/firmware
CMDLINE="$BOOT/cmdline.txt"
CONFIG="$BOOT/config.txt"
changed=0

[[ -f "$CMDLINE.cassetto-orig" ]] || cp -p "$CMDLINE" "$CMDLINE.cassetto-orig"
line="$(head -n1 "$CMDLINE")"
for tok in quiet loglevel=3 vt.global_cursor_default=0 consoleblank=0 logo.nologo; do
    key="${tok%%=*}"
    # vorhanden (auch mit anderem Wert)? Dann nicht anfassen
    if ! grep -qE "(^| )${key//./\\.}(=| |$)" <<<"$line"; then
        line="$line $tok"
        changed=1
    fi
done
if (( changed )); then
    printf '%s\n' "$line" > "$CMDLINE.new"
    sync
    mv "$CMDLINE.new" "$CMDLINE"
    sync
    echo "0002: cmdline.txt ergänzt: $line"
fi

[[ -f "$CONFIG.cassetto-orig" ]] || cp -p "$CONFIG" "$CONFIG.cassetto-orig"
if ! grep -qE '^disable_splash=1' "$CONFIG"; then
    cp -p "$CONFIG" "$CONFIG.new"
    printf '\n[all]\n# cassetto (Migration 0002): kein Regenbogen beim Start\ndisable_splash=1\n' >> "$CONFIG.new"
    sync
    mv "$CONFIG.new" "$CONFIG"
    sync
    changed=1
    echo "0002: config.txt: disable_splash=1"
fi

sync
if (( changed )); then
    touch "${CASSETTO_REBOOT_MARKER:?}"
    echo "0002: Neustart nötig"
fi
