#!/bin/bash
# Sockellicht: Die App (Benutzer cassetto) darf SPI benutzen (/dev/spidev0.0
# gehört der Gruppe spi). SPI selbst schaltet die Migration nicht ein: Das
# macht, wer einen Lichtstreifen einbaut (README, „Sockellicht“). Ohne
# /dev/spidev0.0 zeigt und tut die App nichts.
#
# Ändert keine App-Daten; mehrfach ausführbar. Bleibt nach einem Rückfall
# wirkungslos bestehen (ältere Versionen benutzen kein SPI).
set -euo pipefail

getent group spi >/dev/null || groupadd --system spi
usermod -aG spi cassetto

sync
echo "0010: cassetto darf SPI benutzen (Sockellicht)"
