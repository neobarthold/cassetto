#!/bin/bash
# Spotify Soloist für den Cassetto (cassetto-soloist.service, Benutzer soloist).
# Wissen aus der alten Mello (pi/soloist/run-soloist.sh):
#
# - Soloist meldet sich nur beim Start an und versucht es danach nicht
#   wieder. Nach einem Stromausfall startete er vor dem WLAN und blieb
#   abgemeldet. Deshalb: erst bis 90 s aufs Internet warten.
# - Ist er trotzdem abgemeldet, obwohl der Cassetto schon einmal gekoppelt war
#   (Marker state/paired), und das Internet ist da: neu starten (höchstens 5 ×,
#   mit wachsender Pause 1, 2, 4, 8 min). Ein neuer Cassetto wartet einfach, bis
#   jemand „Cassetto“ in Spotify wählt.
# - Exit 10 = Build abgelaufen (90 Tage, nächtliche Erneuerung verpasst):
#   neuen laden (erzwungen höchstens alle 6 h, cassetto-updater). Nur wenn
#   wirklich ein neuer Build eingesetzt wurde, geht es weiter; sonst Exit 10
#   und systemd versucht es mit wachsender Pause (bis 30 min) wieder.
#
# Neuer Build (nächtliche Erneuerung, state/restart-needed): Neustart erst,
# wenn nichts spielt (kein PipeWire-Knoten „running“). Danach Probestart
# (state/pending-build): `ctl status` muss binnen 60 s antworten und Soloist
# darf nicht zweimal scheitern; sonst zurück zu bin/soloist.prev und die
# Bauzeit nach state/bad-builds (cassetto-updater setzt sie nie wieder ein).
#
# Lief Soloist mindestens 10 min und endet dann mit einem Fehler, startet ihn
# das Skript selbst neu (zählt nicht in die wachsende Pause von systemd).
#
# Der Schlüssel kommt per LoadCredential= aus /etc/cassetto/soloist-key und wird
# mit „soloist setup-api-key“ (stdin) in den Datenordner übernommen – nie auf
# der Befehlszeile (sonst sichtbar in ps). Ton geht über PipeWire des
# Benutzers soloist (Lingering, Migration 0008); Soloist kennt kein ALSA.
set -uo pipefail

H=/var/lib/cassetto/soloist
BIN=$H/bin/soloist
PREV=$H/bin/soloist.prev
DATA=$H/data
CACHE=$H/cache
ST=$H/state
UPDATER=/opt/cassetto/current/bin/cassetto-updater
NAME=${CASSETTO_SOLOIST_NAME:-Cassetto}
WS=${CASSETTO_SOLOIST_WS:-127.0.0.1:9090}
CHECK_URL=${CASSETTO_SOLOIST_CHECK_URL:-https://apresolve.spotify.com/}
BOOT_WAIT=${CASSETTO_SOLOIST_BOOT_WAIT:-90}
LOGIN_CHECK_EVERY=${CASSETTO_SOLOIST_LOGIN_CHECK_EVERY:-30}
TRIAL_SECS=${CASSETTO_SOLOIST_TRIAL_SECS:-60}
MAX_LOGIN_RETRIES=5
LONG_RUN=600
KEY=${CREDENTIALS_DIRECTORY:-/nonexistent}/soloist-key

log() { echo "cassetto-soloist: $*" >&2; }

if [[ ! -s $KEY ]]; then
    log "Schlüssel fehlt (LoadCredential soloist-key aus /etc/cassetto/soloist-key)"
    exit 1
fi

XDG_RUNTIME_DIR=/run/user/$(id -u)
export XDG_RUNTIME_DIR
stopping=0
child=""
trap 'stopping=1; [[ -n "$child" ]] && kill -TERM "$child" 2>/dev/null' TERM INT

online() {
    # Jede Antwort zählt (auch eine Fehlerseite): Spotify ist erreichbar
    curl -s -o /dev/null --connect-timeout 4 --max-time 6 "$CHECK_URL"
}

# `ctl status` (höchstens 10 s); Ausgabe auf stdout, Exit ≠ 0 = keine Antwort
ctl_status() {
    timeout 10 "$BIN" ctl status --ws "$WS" 2>/dev/null
}

# Spielt gerade etwas? Ein PipeWire-Knoten im Zustand „running“ (nach einer
# Pause noch ≈ 5 s, bis PipeWire das Gerät schlafen legt). Unbekannt (pw-dump
# fehlt/hängt) zählt als „spielt“: lieber später neu starten als mitten in
# einer Folge.
playing() {
    local out
    out=$(timeout 5 pw-dump 2>/dev/null) || return 0
    grep -q '"state": "running"' <<<"$out"
}

pause() { # pause <sekunden>, durch TERM unterbrechbar
    # TERM kam schon (während ctl status/pw-dump lief, der Trap wartet auf
    # deren Ende): nicht mehr schlafen, sonst tötet systemd nach
    # TimeoutStopSec mit SIGKILL
    ((stopping)) && return
    sleep "$1" &
    wait $! 2>/dev/null
}

# Neuer Build startet nicht richtig: zurück zum vorigen, Bauzeit merken
rollback() {
    local b
    b=$(head -c 32 "$ST/pending-build" 2>/dev/null | tr -cd '0-9')
    log "neuer Soloist-Build ${b:-?} startet nicht richtig ($1): zurück zum vorigen"
    if [[ -n $b ]]; then
        echo "$b" >>"$ST/bad-builds"
    fi
    if ! mv -f "$PREV" "$BIN"; then
        log "vorigen Build nicht zurückgesetzt"
    fi
    rm -f "$ST/pending-build" "$ST/restart-needed"
}

# Build abgelaufen (Exit 10): neuen laden (erzwungen höchstens alle 6 h,
# cassetto-updater). Erfolg nur, wenn wirklich eine neue Datei eingesetzt wurde.
renew_expired() {
    local before after
    log "Soloist-Build abgelaufen, lade einen neuen"
    before=$(stat -c %i "$BIN" 2>/dev/null)
    "$UPDATER" soloist-refresh --force --expired
    after=$(stat -c %i "$BIN" 2>/dev/null)
    if [[ -n $after && $after != "$before" ]]; then
        rm -f "$ST/restart-needed"
        return 0
    fi
    log "kein neuer Build eingesetzt"
    return 1
}

waited=0
while ((stopping == 0 && waited < BOOT_WAIT)) && ! online; do
    sleep 2
    waited=$((waited + 2))
done
((waited > 0)) && log "${waited} s aufs Internet gewartet"
((stopping)) && exit 0

# PipeWire des Benutzers soloist (startet mit dem Benutzer-Manager). Ohne
# Socket hätte Soloist keinen Ton: abbrechen, systemd versucht es wieder.
for _ in {1..30}; do
    [[ -S $XDG_RUNTIME_DIR/pipewire-0 ]] && break
    ((stopping)) && exit 0
    sleep 1
done
if [[ ! -S $XDG_RUNTIME_DIR/pipewire-0 ]]; then
    log "PipeWire fehlt ($XDG_RUNTIME_DIR/pipewire-0), Soloist hätte keinen Ton"
    exit 1
fi

if [[ ! -x $BIN ]]; then
    log "Soloist fehlt, lade ihn"
    "$UPDATER" soloist-refresh || exit 1
fi
# frisch gestartet: läuft ohnehin mit der neuesten Datei
rm -f "$ST/restart-needed"
# Probestart ohne Rückweg gibt es nicht
[[ -x $PREV ]] || rm -f "$ST/pending-build"

# Fehlermeldungen von setup-api-key könnten den Schlüssel zitieren: nur
# eine allgemeine Meldung ins Journal
setup_key() { # setup_key <programmdatei>
    "$1" setup-api-key --data-dir "$DATA" <"$KEY" >/dev/null 2>&1
}
setup_key "$BIN"
rc=$?
if ((rc == 10)) && [[ ! -s $ST/pending-build ]]; then
    # Exit 10 schon hier (abgelaufener Build, falls setup-api-key das prüft):
    # sonst bliebe der Dienst bis zur nächtlichen Erneuerung ohne Soloist
    renew_expired || exit 10
    setup_key "$BIN"
    rc=$?
fi
if ((rc != 0)); then
    # Neuer Build im Probestart: Schafft es der vorige, liegt es am neuen
    # Build (startet gar nicht) – zurück, sonst hinge der Dienst in der
    # Neustart-Schleife fest. Scheitert auch der vorige, ist es der Schlüssel.
    if [[ -s $ST/pending-build && -x $PREV ]] && setup_key "$PREV"; then
        rollback "setup-api-key gescheitert"
    else
        log "Schlüssel nicht übernommen (setup-api-key gescheitert; Schlüssel falsch oder widerrufen?)"
        exit 1
    fi
fi

login_retries=0
next_login_retry=0
trial_failures=0
while ((stopping == 0)); do
    trial=0
    if [[ -s $ST/pending-build && -x $PREV ]]; then
        trial=1
        log "Probestart des neuen Builds $(head -c 32 "$ST/pending-build" | tr -cd '0-9')"
    fi
    # Lautstärke bleibt 100: Cassetto regelt über den Mixer der WM8960
    "$BIN" \
        --device-name "$NAME" \
        --data-dir "$DATA" \
        --cache-dir "$CACHE" \
        --cache-size 200 \
        --initial-volume 100 \
        --ws "$WS" \
        ${CASSETTO_SOLOIST_VERBOSE:+--verbose} &
    child=$!
    started=$SECONDS
    answered=0
    action=""

    while ((stopping == 0)) && kill -0 "$child" 2>/dev/null; do
        if ((trial)); then pause 5; else pause "$LOGIN_CHECK_EVERY"; fi
        ((stopping)) && break
        kill -0 "$child" 2>/dev/null || break
        st=""
        if st=$(ctl_status) && [[ -n $st ]]; then
            answered=1
        fi
        if ((trial)); then
            if ((answered && SECONDS - started >= TRIAL_SECS)); then
                log "neuer Build läuft (ctl status antwortet)"
                rm -f "$ST/pending-build"
                trial=0
                trial_failures=0
            elif ((!answered && SECONDS - started >= TRIAL_SECS)); then
                action=trial
                kill -TERM "$child" 2>/dev/null
                break
            fi
            continue
        fi
        if grep -q 'logged in: no' <<<"$st"; then
            if ((login_retries < MAX_LOGIN_RETRIES && SECONDS >= next_login_retry)) &&
                [[ -e $ST/paired ]] && online; then
                login_retries=$((login_retries + 1))
                next_login_retry=$((SECONDS + 60 * (1 << (login_retries - 1))))
                log "abgemeldet, obwohl schon gekoppelt: starte neu ($login_retries/$MAX_LOGIN_RETRIES)"
                action=login
                kill -TERM "$child" 2>/dev/null
                break
            fi
        elif grep -q 'logged in' <<<"$st"; then
            login_retries=0
            next_login_retry=0
            [[ -e $ST/paired ]] || { : >"$ST/paired" && log "mit Spotify gekoppelt"; }
        fi
        if [[ -e $ST/restart-needed ]] && ! playing; then
            log "neuer Soloist-Build bereit und nichts spielt: starte neu"
            rm -f "$ST/restart-needed"
            action=swap
            kill -TERM "$child" 2>/dev/null
            break
        fi
    done

    wait "$child"
    code=$?
    child=""
    # Von systemd beendet ist kein Fehler
    ((stopping)) && exit 0
    case $action in
        login | swap) continue ;;
    esac
    if ((trial)); then
        trial_failures=$((trial_failures + 1))
        if [[ $action == trial ]]; then
            why="ctl status antwortet nicht binnen ${TRIAL_SECS} s"
        else
            why="beendet mit Code $code"
        fi
        if ((trial_failures >= 2)); then
            rollback "$why"
            trial_failures=0
        else
            log "neuer Build: $why, versuche ihn noch einmal"
            pause 5
        fi
        continue
    fi
    if ((code == 10)); then
        renew_expired || exit 10
        continue
    fi
    if ((SECONDS - started >= LONG_RUN)); then
        log "Soloist lief $(((SECONDS - started) / 60)) min und endete mit Code $code: starte neu"
        pause 5
        continue
    fi
    exit "$code"
done
exit 0
