#!/bin/bash
# Firmware des Nachtlichts bauen und im Emulator gegen den echten Web-Server
# prüfen, ohne Chip. Braucht espflash und QEMU von Espressif, woher steht in
# docs/entwicklung.md, „Firmware des Nachtlichts“. Liegt QEMU nicht im PATH:
#
#   NACHTLICHT_QEMU=/voller/pfad/qemu-system-riscv32 scripts/nachtlicht-emulator.sh
set -euo pipefail
cd "$(dirname "$0")/.."

export NACHTLICHT_QEMU="${NACHTLICHT_QEMU:-qemu-system-riscv32}"
machines=$("$NACHTLICHT_QEMU" -machine help 2>&1 || true)
if [[ "$machines" != *esp32c6* ]]; then
  echo "QEMU fehlt oder kennt den ESP32-C6 nicht: $NACHTLICHT_QEMU" >&2
  exit 1
fi

target=target/emulator
export NACHTLICHT_ABBILD="$PWD/firmware/nachtlicht/$target/nachtlicht.bin"
(
  # eigene Einstellungen für den Prozessor des Chips
  cd firmware/nachtlicht
  cargo build --locked --release --no-default-features --target-dir "$target"
  # qio: Im Modus dio liest der Emulator den Speicher falsch.
  espflash save-image --chip esp32c6 --flash-size 4mb --flash-mode qio --merge \
    --partition-table partitions.csv --target-app-partition ota_0 \
    "$target/riscv32imac-unknown-none-elf/release/nachtlicht" "$NACHTLICHT_ABBILD"
)
cargo test -p cassetto-lamp --test emulator -- --ignored
