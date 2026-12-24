#!/usr/bin/env bash
# Baut aus fertigen aarch64-Programmdateien eine Release:
#   <ausgabe>/v<version>/cassetto-<version>-aarch64.tar.zst (+ .minisig)
#   <ausgabe>/v<version>/manifest.json                  (+ .minisig)
# Dieselbe Struktur liest der Updater aus GitHub Releases oder lokal
# (--source file://<ausgabe>/).
#
# Inhalt des Tarballs: bin/cassetto-core, bin/cassetto-updater, system/, migrations/, licenses/, VERSION
#
# Aufruf:
#   scripts/make-release.sh --version 0.1.1 --key <minisign.key> [--out dist]
#       [--bin-dir target/aarch64-unknown-linux-gnu/release] [--migrations migrations]
#       [--min-updater 0.1.0] [--prerelease]
# Benutzt von .github/workflows/release.yml und für Tests auf dem Gerät (docs/entwicklung.md).
# Der Schlüssel muss ohne Passwort sein (minisign -G -W).
set -euo pipefail

REPO="$(cd "$(dirname "$0")/.." && pwd)"
VERSION=""
KEY=""
OUT="$REPO/dist"
BIN_DIR="$REPO/target/aarch64-unknown-linux-gnu/release"
MIGRATIONS="$REPO/migrations"
MIN_UPDATER="0.1.0"
PRERELEASE=""

while [[ $# -gt 0 ]]; do
    case "$1" in
        --version) VERSION="${2#v}"; shift 2 ;;
        --key) KEY="$2"; shift 2 ;;
        --out) OUT="$2"; shift 2 ;;
        --bin-dir) BIN_DIR="$2"; shift 2 ;;
        --migrations) MIGRATIONS="$2"; shift 2 ;;
        --min-updater) MIN_UPDATER="$2"; shift 2 ;;
        --prerelease) PRERELEASE=1; shift ;;
        *) echo "unbekannte Option $1" >&2; exit 2 ;;
    esac
done
[[ -n "$VERSION" && -n "$KEY" ]] || { echo "Aufruf: $0 --version X.Y.Z --key <minisign.key> [...]" >&2; exit 2; }
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]] || { echo "keine gültige Version: $VERSION" >&2; exit 2; }
[[ -z "$PRERELEASE" && "$VERSION" == *-* ]] && PRERELEASE=1
command -v minisign >/dev/null || { echo "minisign fehlt (brew/apt install minisign)" >&2; exit 1; }
command -v zstd >/dev/null || { echo "zstd fehlt" >&2; exit 1; }

for b in cassetto-core cassetto-updater; do
    [[ -x "$BIN_DIR/$b" ]] || { echo "$BIN_DIR/$b fehlt – erst bauen" >&2; exit 1; }
    if command -v file >/dev/null && ! file -b "$BIN_DIR/$b" | grep -q 'aarch64'; then
        echo "$BIN_DIR/$b ist keine aarch64-Programmdatei" >&2; exit 1
    fi
done

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
chmod 755 "$STAGE"
mkdir -p "$STAGE/bin" "$STAGE/system" "$STAGE/migrations" "$STAGE/licenses"
install -m 755 "$BIN_DIR/cassetto-core" "$BIN_DIR/cassetto-updater" "$STAGE/bin/"
for f in "$REPO"/system/*; do
    case "$f" in
        *.sh) install -m 755 "$f" "$STAGE/system/" ;;
        *) install -m 644 "$f" "$STAGE/system/" ;;
    esac
done
for f in "$MIGRATIONS"/*.sh; do
    [[ -e "$f" ]] || continue
    install -m 755 "$f" "$STAGE/migrations/"
done
# Lizenztexte: GPL-3.0, Mello von Emiel Janson (MIT) und alle Bibliotheken.
# Der Bau-Job legt die Sammlung neben die Programme, sonst entsteht sie hier.
install -m 644 "$REPO/LICENSE" "$REPO/CREDITS.md" "$REPO/LICENSES/MIT-mello-emieljanson.txt" "$STAGE/licenses/"
if [[ -s "$BIN_DIR/THIRD-PARTY-LICENSES.txt" ]]; then
    install -m 644 "$BIN_DIR/THIRD-PARTY-LICENSES.txt" "$STAGE/licenses/"
else
    python3 "$REPO/scripts/lizenzen.py" "$STAGE/licenses/THIRD-PARTY-LICENSES.txt"
    chmod 644 "$STAGE/licenses/THIRD-PARTY-LICENSES.txt"
fi
printf '%s\n' "$VERSION" > "$STAGE/VERSION"
chmod 644 "$STAGE/VERSION"

DEST="$OUT/v$VERSION"
rm -rf "$DEST"
mkdir -p "$DEST"
TARBALL="cassetto-$VERSION-aarch64.tar.zst"

# Reproduzierbar: sortiert, Besitzer root, feste Zeit; ohne macOS-Metadaten
EPOCH="${SOURCE_DATE_EPOCH:-$(git -C "$REPO" log -1 --format=%ct 2>/dev/null || date +%s)}"
if tar --version 2>/dev/null | grep -q GNU; then
    tar -C "$STAGE" --sort=name --owner=0 --group=0 --numeric-owner \
        --mtime="@$EPOCH" -cf - . | zstd -q -19 -T0 -o "$DEST/$TARBALL"
else
    COPYFILE_DISABLE=1 tar -C "$STAGE" --uid 0 --gid 0 --no-xattrs --no-mac-metadata \
        -cf - . | zstd -q -19 -T0 -o "$DEST/$TARBALL"
fi

if command -v sha256sum >/dev/null; then
    SHA="$(sha256sum "$DEST/$TARBALL" | cut -d' ' -f1)"
else
    SHA="$(shasum -a 256 "$DEST/$TARBALL" | cut -d' ' -f1)"
fi
SIZE="$(wc -c < "$DEST/$TARBALL" | tr -d ' ')"
CHANNEL=stable
PRE=false
if [[ -n "$PRERELEASE" ]]; then CHANNEL=beta; PRE=true; fi

cat > "$DEST/manifest.json" <<JSON
{
  "version": "$VERSION",
  "tarball": "$TARBALL",
  "sha256": "$SHA",
  "size": $SIZE,
  "min_updater_version": "$MIN_UPDATER",
  "channel": "$CHANNEL",
  "prerelease": $PRE
}
JSON

minisign -S -s "$KEY" -m "$DEST/$TARBALL" -t "cassetto $VERSION $TARBALL" >/dev/null
minisign -S -s "$KEY" -m "$DEST/manifest.json" -t "cassetto $VERSION manifest.json" >/dev/null

echo "✓ Release $VERSION in $DEST ($((SIZE / 1024)) kB, $CHANNEL)"
ls -1 "$DEST"
