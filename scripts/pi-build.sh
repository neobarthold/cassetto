#!/usr/bin/env bash
# Cross-Build Mac → Raspberry Pi (aarch64, Raspberry Pi OS Trixie, glibc 2.41).
#
# Linker ist zig (über cargo-zigbuild), Header/Bibliotheken kommen aus dem
# Sysroot `.sysroot/` (siehe scripts/pi-sysroot.sh; anderer Ort: CASSETTO_SYSROOT,
# z. B. in CI ein Debian-trixie-arm64-Sysroot aus scripts/ci-sysroot.sh).
#
# Einmalig am Mac:
#   brew install zig pkgconf
#   cargo install cargo-zigbuild
#   rustup target add aarch64-unknown-linux-gnu
#
# Aufruf:  scripts/pi-build.sh [weitere cargo-Argumente]
#   z. B.  CASSETTO_VERSION=0.1.1 scripts/pi-build.sh
#          scripts/pi-build.sh --features cassetto-updater/test-keys   (Test-Build, siehe docs/entwicklung.md)
# Ergebnis: target/aarch64-unknown-linux-gnu/release/{cassetto-core,cassetto-updater}
set -euo pipefail

REPO="$(cd "$(dirname "$0")/.." && pwd)"
SYSROOT="${CASSETTO_SYSROOT:-$REPO/.sysroot}"
TARGET=aarch64-unknown-linux-gnu
# Debian-Multiarch-Ordner (anders benannt als das Rust-Target)
MULTIARCH=aarch64-linux-gnu
# glibc-Version des Pi: zig linkt gegen genau diese Symbolversionen.
GLIBC=2.41

if [[ ! -d "$SYSROOT/usr/lib/$MULTIARCH" ]]; then
    echo "Kein Sysroot in $SYSROOT – erst scripts/pi-sysroot.sh ausführen." >&2
    exit 1
fi

# shellcheck disable=SC1091
[[ -f "$HOME/.cargo/env" ]] && source "$HOME/.cargo/env"

# pkg-config nur im Sysroot suchen lassen und Pfade dort hinein umschreiben.
export PKG_CONFIG_ALLOW_CROSS=1
export PKG_CONFIG_SYSROOT_DIR="$SYSROOT"
export PKG_CONFIG_LIBDIR="$SYSROOT/usr/lib/$MULTIARCH/pkgconfig:$SYSROOT/usr/share/pkgconfig"
unset PKG_CONFIG_PATH

# Linker-Suchpfad auf die Bibliotheken des Pi. (zig/lld ignoriert -rpath-link
# und verlangt die indirekten Abhängigkeiten von libinput & Co. nicht.)
LIBDIR="$SYSROOT/usr/lib/$MULTIARCH"
export RUSTFLAGS="${RUSTFLAGS:-} -L native=$LIBDIR"
# Header für bindgen/cc, falls ein Crate C-Code baut.
export CFLAGS_aarch64_unknown_linux_gnu="--sysroot=$SYSROOT -I$SYSROOT/usr/include -I$SYSROOT/usr/include/$MULTIARCH"
export BINDGEN_EXTRA_CLANG_ARGS_aarch64_unknown_linux_gnu="--sysroot=$SYSROOT"

cd "$REPO"
start=$(date +%s)
cargo zigbuild --release -p cassetto-core -p cassetto-updater --target "$TARGET.$GLIBC" "$@"
end=$(date +%s)

echo "✓ gebaut in $((end - start)) s (Version ${CASSETTO_VERSION:-aus Cargo.toml}):"
for b in cassetto-core cassetto-updater; do
    BIN="$REPO/target/$TARGET/release/$b"
    echo "  $BIN ($(du -h "$BIN" | cut -f1))"
done
