#!/usr/bin/env bash
# Richtet Cassetto auf einem Raspberry Pi ein (läuft AUF dem Pi, als root).
#
#   sudo ./install.sh --from <ordner>        Release aus Ordner (manifest.json,
#                                            cassetto-<v>-aarch64.tar.zst, *.minisig)
#   sudo ./install.sh --latest               neueste Release von GitHub laden
#
# Optionen:
#   --token-file <datei>   nur für private Repos: GitHub-Lese-Token nach
#                          /etc/cassetto/github-token übernehmen
#   --channel stable|beta  Update-Kanal (Standard stable; bleibt sonst wie er ist)
#   --source <quelle>      nur zum Testen: z. B. file:///home/cassetto/releases
#   --pubkey <datei>       öffentlicher Schlüssel zum Prüfen (Standard:
#                          ../keys/cassetto-release.pub neben diesem Skript)
#   --test-pubkey <datei>  Test-Build: Schlüssel nach /etc/cassetto/updater-test.pub
#                          (nur Updater mit Feature test-keys beachten ihn)
#   --no-reboot            nicht neu starten
#   --force                auch einrichten, wenn die Version schon aktiv ist
#
# Schritte: Pakete, Benutzer cassetto mit Gruppen, Ordner, Release laden und prüfen
# (minisign + sha256). Ist genau diese Version schon aktiv: nichts zu tun
# (Exit 0, Token und Konfiguration bleiben unverändert), außer mit --force.
# Sonst Konfiguration, Token, dann `cassetto-updater install`: entpacken nach
# /opt/cassetto/releases/<v>, alle Migrationen, /opt/cassetto/current umschalten.
# Läuft gerade ein Update, wartet `cassetto-updater install` darauf (höchstens
# 10 min, sonst Exit ≠ 0). Danach Neustart: Die App startet von selbst.
set -euo pipefail

say() { echo "install: $*"; }
die() { echo "install: FEHLER: $*" >&2; exit 1; }

[[ $EUID -eq 0 ]] || die "bitte mit sudo starten"
[[ "$(uname -m)" == aarch64 ]] || die "nur für Raspberry Pi OS 64-bit (aarch64)"

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
FROM=""
LATEST=""
TOKEN_FILE=""
CHANNEL=""
SOURCE=""
PUBKEY=""
TEST_PUBKEY=""
REBOOT=1
FORCE=""
REPO_SLUG="neobarthold/cassetto"

while [[ $# -gt 0 ]]; do
    case "$1" in
        --from) FROM="$2"; shift 2 ;;
        --latest) LATEST=1; shift ;;
        --token-file) TOKEN_FILE="$2"; shift 2 ;;
        --channel) CHANNEL="$2"; shift 2 ;;
        --source) SOURCE="$2"; shift 2 ;;
        --pubkey) PUBKEY="$2"; shift 2 ;;
        --test-pubkey) TEST_PUBKEY="$2"; shift 2 ;;
        --no-reboot) REBOOT=""; shift ;;
        --force) FORCE=1; shift ;;
        *) die "unbekannte Option $1" ;;
    esac
done
[[ -n "$FROM" || -n "$LATEST" ]] || die "--from <ordner> oder --latest angeben"
[[ -z "$CHANNEL" || "$CHANNEL" == stable || "$CHANNEL" == beta ]] || die "Kanal: stable oder beta"

# ------------------------------------------------------------------ Pakete
need=()
for p in minisign:minisign zstd:zstd curl:curl amixer:alsa-utils python3:python3; do
    command -v "${p%%:*}" >/dev/null || need+=("${p#*:}")
done
if (( ${#need[@]} )); then
    say "installiere ${need[*]}"
    DEBIAN_FRONTEND=noninteractive apt-get update -q
    DEBIAN_FRONTEND=noninteractive apt-get install -y -q "${need[@]}"
fi

# ------------------------------------------------------------------ Benutzer, Ordner
if ! id cassetto >/dev/null 2>&1; then
    say "lege Benutzer cassetto an"
    useradd -m -s /bin/bash cassetto
fi
usermod -aG video,render,input,audio,tty cassetto

# /etc/cassetto: Durchgang für die App (cassetto liest cassetto.toml, updater.toml,
# spotify-client.toml), aber nicht auflisten; github-token bleibt root 600.
# Bestehende Geräte: Migration 0006 setzt dieselben Rechte.
install -d -m 711 -o root -g root /etc/cassetto
chmod 711 /etc/cassetto
install -d -m 755 -o root -g root /opt/cassetto /opt/cassetto/releases /var/lib/cassetto

CONF=/etc/cassetto/updater.toml
old_channel="$(sed -n 's/^channel *= *"\(.*\)"/\1/p' "$CONF" 2>/dev/null || true)"
CHANNEL_EFF="${CHANNEL:-${old_channel:-stable}}"

# ------------------------------------------------------------------ Schlüssel
# Test-Schlüssel: prüft schon diese Release; nach /etc/cassetto erst unten
[[ -n "$TEST_PUBKEY" ]] && PUBKEY="$TEST_PUBKEY"
[[ -n "$PUBKEY" ]] || PUBKEY="$SCRIPT_DIR/../keys/cassetto-release.pub"
[[ -f "$PUBKEY" ]] || die "öffentlicher Schlüssel fehlt: $PUBKEY (--pubkey angeben)"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

# ------------------------------------------------------------------ Release holen
if [[ -n "$LATEST" ]]; then
    TOKEN_SRC="${TOKEN_FILE:-/etc/cassetto/github-token}"
    [[ -z "$TOKEN_FILE" || -s "$TOKEN_FILE" ]] || die "$TOKEN_FILE fehlt oder ist leer"
    # Öffentliches Repo: ohne Token. Liegt eins da, wird es benutzt.
    HDR="$WORK/auth"
    if [[ -s "$TOKEN_SRC" ]]; then
        ( umask 077; printf 'Authorization: Bearer %s\n' "$(tr -d '[:space:]' < "$TOKEN_SRC")" > "$HDR" )
    else
        : > "$HDR"
    fi
    gh_get() {   # gh_get <url> <accept> <ziel>
        curl -fsSL --retry 3 --connect-timeout 20 -H @"$HDR" -H "Accept: $2" \
            -H "X-GitHub-Api-Version: 2022-11-28" -o "$3" "$1"
    }
    gh_get "https://api.github.com/repos/$REPO_SLUG/releases?per_page=30" \
        application/vnd.github+json "$WORK/releases.json" || die "GitHub-Releases nicht lesbar (Internet? Ein abgelaufenes Token in $TOKEN_SRC löschen)"
    python3 -I - "$CHANNEL_EFF" "$WORK/releases.json" > "$WORK/assets.txt" <<'PY'
import json, re, sys
channel, path = sys.argv[1], sys.argv[2]
def key(tag):
    m = re.match(r'^v?(\d+)\.(\d+)\.(\d+)(?:-(.+))?$', tag)
    if not m: return None
    return (int(m[1]), int(m[2]), int(m[3]), 0 if m[4] else 1, m[4] or '')
best = None
for r in json.load(open(path)):
    k = key(r['tag_name'])
    if not k or r.get('draft'): continue
    # stable: weder auf GitHub als Vorabversion markiert noch mit "-" im Tag
    if channel != 'beta' and (r.get('prerelease') or k[3] == 0): continue
    if best is None or k > best[0]: best = (k, r)
if not best: sys.exit('keine passende Release gefunden')
for a in best[1]['assets']:
    print(a['name'], a['url'])
PY
    DL="$WORK/release"
    mkdir -p "$DL"
    while read -r name url; do
        [[ "$name" =~ ^[A-Za-z0-9._-]+$ ]] || die "seltsamer Asset-Name: $name"
        say "lade $name"
        gh_get "$url" application/octet-stream "$DL/$name"
    done < "$WORK/assets.txt"
    rm -f "$HDR"
    FROM="$DL"
fi
FROM="$(cd "$FROM" && pwd)"
[[ -f "$FROM/manifest.json" ]] || die "$FROM/manifest.json fehlt"

# ------------------------------------------------------------------ prüfen
minisign -Vm "$FROM/manifest.json" -p "$PUBKEY" -q || die "Signatur von manifest.json ungültig"
TARBALL="$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["tarball"])' "$FROM/manifest.json")"
SHA="$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["sha256"])' "$FROM/manifest.json")"
VERSION="$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$FROM/manifest.json")"
[[ "$TARBALL" =~ ^cassetto-[0-9A-Za-z.-]+-aarch64\.tar\.zst$ ]] || die "Tarball-Name: $TARBALL"
minisign -Vm "$FROM/$TARBALL" -p "$PUBKEY" -q || die "Signatur von $TARBALL ungültig"
echo "$SHA  $FROM/$TARBALL" | sha256sum -c --quiet - || die "Prüfsumme von $TARBALL falsch"
say "Release $VERSION: Signaturen und Prüfsumme ok"

ACTIVE="$(basename "$(readlink /opt/cassetto/current 2>/dev/null || echo none)")"
if [[ "$ACTIVE" == "$VERSION" && -z "$FORCE" ]]; then
    say "$VERSION ist schon aktiv, nichts zu tun (erzwingen: --force)"
    exit 0
fi

# ------------------------------------------------------------------ Konfiguration, Token
if [[ -n "$TOKEN_FILE" ]]; then
    install -m 600 -o root -g root "$TOKEN_FILE" /etc/cassetto/github-token
    say "Token übernommen (/etc/cassetto/github-token, 600)"
fi

if [[ ! -f "$CONF" || -n "$CHANNEL" || -n "$SOURCE" ]]; then
    {
        echo "# Cassetto Updater (scripts/install.sh, docs/entwicklung.md, Abschnitt Updates)"
        echo "channel = \"$CHANNEL_EFF\""
        echo "repo = \"$REPO_SLUG\""
        if [[ -n "$SOURCE" ]]; then echo "source = \"$SOURCE\""; fi
    } > "$CONF"
fi
chown root:root "$CONF"
chmod 644 "$CONF"
if [[ -f /etc/cassetto/spotify-client.toml ]]; then
    chown root:cassetto /etc/cassetto/spotify-client.toml
    chmod 640 /etc/cassetto/spotify-client.toml
fi
# Soloist-Schlüssel: nur root (cassetto-soloist.service bekommt ihn per
# LoadCredential=; die App prüft nur, ob er da ist)
if [[ -f /etc/cassetto/soloist-key ]]; then
    chown root:root /etc/cassetto/soloist-key
    chmod 600 /etc/cassetto/soloist-key
fi
[[ -f /etc/cassetto/cassetto.toml ]] && chmod 644 /etc/cassetto/cassetto.toml
say "Kanal $CHANNEL_EFF ($CONF)"
if [[ -n "$TEST_PUBKEY" ]]; then
    install -m 644 -o root -g root "$TEST_PUBKEY" /etc/cassetto/updater-test.pub
    say "TEST-Schlüssel aktiv (/etc/cassetto/updater-test.pub)"
fi

# ------------------------------------------------------------------ einrichten
zstd -dc "$FROM/$TARBALL" | tar -xf - -C "$WORK" ./bin/cassetto-updater
FORCE_ARG=()
[[ -n "$FORCE" ]] && FORCE_ARG=(--force)
OUT="$("$WORK/bin/cassetto-updater" install --from "$FROM" "${FORCE_ARG[@]}" | tee /dev/stderr)" \
    || die "cassetto-updater install gescheitert"
if grep -q UNCHANGED <<<"$OUT"; then
    say "$VERSION ist inzwischen aktiv, nichts zu tun"
    exit 0
fi

say "eingerichtet: $(readlink /opt/cassetto/current)"
if [[ -n "$REBOOT" ]]; then
    say "Neustart in 3 s – danach startet Cassetto von selbst"
    sleep 3
    systemctl reboot
elif grep -q REBOOT_REQUIRED <<<"$OUT"; then
    say "Neustart nötig: sudo systemctl reboot"
else
    systemctl start cassetto-update.timer
    systemctl restart cassetto.service
fi
