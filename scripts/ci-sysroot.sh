#!/usr/bin/env bash
# Debian-trixie-arm64-Sysroot für den Cross-Build ohne Pi (CI-Fallback auf
# x86-Runnern, .github/workflows/release.yml, builder=zigbuild).
#
# Läuft auf Debian/Ubuntu (x86_64) mit sudo. Legt den Sysroot mit mmdebstrap an
# (Paket-Skripte laufen per qemu-user) und biegt absolute Symlinks wie
# scripts/pi-sysroot.sh in den Sysroot um. Danach:
#   CASSETTO_SYSROOT=<ziel> scripts/pi-build.sh
#
# Aufruf: scripts/ci-sysroot.sh <ziel>
set -euo pipefail

DEST="${1:?Aufruf: $0 <ziel>}"
PACKAGES=(libc6-dev libinput-dev libudev-dev libgbm-dev libdrm-dev libxkbcommon-dev
          libfontconfig-dev libfreetype-dev libegl-dev libgles-dev)

sudo apt-get update -q
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -q mmdebstrap qemu-user-static \
    binfmt-support arch-test gpg curl

# Schlüssel des Debian-Archivs für trixie (Hostsysteme haben sie evtl. nicht)
KEYRING="$(mktemp -d)/debian-trixie.gpg"
for k in archive-key-13.asc archive-key-13-security.asc; do
    curl -fsSL "https://ftp-master.debian.org/keys/$k"
done | gpg --dearmor > "$KEYRING"

sudo mmdebstrap --arch=arm64 --variant=minbase --mode=root \
    --keyring="$KEYRING" \
    --include="$(IFS=,; echo "${PACKAGES[*]}")" \
    trixie "$DEST" "deb http://deb.debian.org/debian trixie main"
sudo chown -R "$(id -u):$(id -g)" "$DEST"

fixed=0
while IFS= read -r -d '' link; do
    target="$(readlink "$link")"
    if [[ "$target" == /* ]]; then
        ln -sfn "$DEST$target" "$link"
        fixed=$((fixed + 1))
    fi
done < <(find "$DEST/usr" -type l -print0)
echo "✓ Sysroot in $DEST ($(du -sh "$DEST" | cut -f1)), $fixed Symlinks umgebogen"
