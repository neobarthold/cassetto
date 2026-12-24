#!/usr/bin/env python3
"""Sockellicht des Cassetto: 22 × SK9822 an SPI0, jede LED einzeln. Nur Bordmittel von Python.

    sudo python3 licht.py farbe rot              steht still
    sudo python3 licht.py puls gruen             atmet
    sudo python3 licht.py wechsel rot orange     blendet reihum
    sudo python3 licht.py lauf blau              ein Lichtpunkt wandert
    sudo python3 licht.py regenbogen
    sudo python3 licht.py aus

Das Licht läuft bis Strg+C oder bis `--dauer` vorbei ist und geht dann aus. `--trocken` zeigt
die Farben im Terminal statt am Gerät. Eigene Effekte: eine Funktion von der Zeit in Sekunden
auf 22 Farben (rot, grün, blau, je 0 bis 1) an `Licht.spiele` geben. Farbwerte wie '#ff8800'
im Terminal immer in Anführungszeichen setzen.

Reihenfolge von vorn gesehen: 0–2 rechts hinauf, 3–18 oben nach links, 19–21 links hinab.
"""

import argparse
import fcntl
import math
import os
import re
import signal
import struct
import sys
import time

LEDS = 22
GRENZE = 150  # mA für den ganzen Streifen, siehe Strombudget in der Bauanleitung
RUHE = 1.0  # mA je LED, auch wenn sie dunkel ist
KANAL = 20.0  # mA je Farbe bei voller Helligkeit
FARBEN = {
    "rot": (1, 0, 0), "orange": (1, 0.2, 0), "warm": (1, 0.42, 0.1),
    "gruen": (0, 1, 0), "blau": (0, 0, 1), "violett": (0.5, 0, 1),
}


def farbe(text):
    """Name aus FARBEN oder #rrggbb."""
    if text in FARBEN:
        return FARBEN[text]
    if re.fullmatch("#[0-9a-fA-F]{6}", text):
        return tuple((int(text[i : i + 2], 16) / 255) ** 2.2 for i in (1, 3, 5))
    raise argparse.ArgumentTypeError(f"Farbe {text!r} unbekannt. Möglich: {', '.join(FARBEN)} oder #rrggbb")


def strom(bild, stufe):
    """Geschätzter Strom in mA für ein Bild aus 22 × (rot, grün, blau), je 0 bis 255."""
    return len(bild) * RUHE + KANAL * stufe / 31 * sum(map(sum, bild)) / 255


def begrenze(farben, grenze=GRENZE):
    """Macht aus Farben von 0 bis 1 ein Bild, das unter der Stromgrenze bleibt."""
    if len(farben) != LEDS:
        raise ValueError(f"{LEDS} Farben nötig, nicht {len(farben)}")
    frei = min(grenze, GRENZE) - LEDS * RUHE
    if frei <= 0:
        return [(0, 0, 0)] * LEDS, 0
    voll = frei * 31 / (LEDS * KANAL)  # Stufe, bei der eine Farbe auf allen LEDs das Budget füllt
    werte = [[min(1.0, max(0.0, w)) for w in f] for f in farben]
    k = min(1.0, LEDS / (sum(map(sum, werte)) or 1))
    # Kleinste Stufe, die reicht: So bleiben Farben auch dunkel fein abgestuft und Stromspitzen klein.
    spitze = k * max(map(max, werte))
    stufe = min(31, max(1, math.ceil(voll * spitze)))
    genau = [[255 * min(1.0, w * k * voll / stufe) for w in f] for f in werte]
    bild = [tuple(round(w) for w in f) for f in genau]
    if strom(bild, stufe) > min(grenze, GRENZE):  # Runden darf die Grenze nie reißen
        bild = [tuple(int(w) for w in f) for f in genau]
    return bild, stufe


# ---------------------------------------------------------------- Effekte: Zeit → 22 Farben


def ruhig(ton):
    return lambda zeit: [ton] * LEDS


def puls(ton, sekunden=4):
    def bild(zeit):
        v = 0.03 + 0.97 * (0.5 - 0.5 * math.cos(2 * math.pi * zeit / sekunden)) ** 2.2
        return [tuple(w * v for w in ton)] * LEDS
    return bild


def wechsel(toene, sekunden=3):
    def bild(zeit):
        i, rest = divmod(zeit / sekunden, 1)
        a, b = toene[int(i) % len(toene)], toene[(int(i) + 1) % len(toene)]
        v = max(0.0, rest * 2 - 1)  # erst halten, dann überblenden
        return [tuple(p + (q - p) * v for p, q in zip(a, b))] * LEDS
    return bild


def lauf(ton, sekunden=3):
    def bild(zeit):
        out = []
        for i in range(LEDS):
            weg = abs((i / LEDS - zeit / sekunden + 0.5) % 1 - 0.5)
            v = 0.02 + 0.98 * math.exp(-weg * weg * 90)
            out.append(tuple(w * v for w in ton))
        return out
    return bild


def regenbogen(sekunden=14):
    def ton(h):
        return tuple(min(1, max(0, abs((h + n / 3) % 1 * 6 - 3) - 1)) ** 2 for n in (0, 2, 1))
    return lambda zeit: [ton(zeit / sekunden + i / LEDS * 0.25) for i in range(LEDS)]


# ---------------------------------------------------------------- Ausgabe


class Spi:
    """SPI0 mit 1 MHz. Nur ein Programm darf den Streifen steuern."""

    def __init__(self, pfad="/dev/spidev0.0"):
        try:
            self.datei = open(pfad, "r+b", buffering=0)
        except FileNotFoundError:
            raise SystemExit("SPI fehlt. Erst „sudo dtparam spi=on“ eingeben.")
        except PermissionError:
            raise SystemExit("Mit sudo starten.")
        try:
            fcntl.flock(self.datei, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise SystemExit("Das Licht wird schon von einem anderen Programm gesteuert.")
        fcntl.ioctl(self.datei, 0x40016B01, bytes([0]))  # Modus 0
        fcntl.ioctl(self.datei, 0x40016B03, bytes([8]))  # 8 Bit
        fcntl.ioctl(self.datei, 0x40046B04, struct.pack("=I", 1_000_000))

    def sende(self, bild, stufe):
        # Start, je LED Helligkeit und Blau, Grün, Rot, dann Nullen, damit alle übernehmen.
        daten = bytes(4) + b"".join(bytes([0xE0 | stufe, b, g, r]) for r, g, b in bild)
        daten += bytes(4 + (LEDS + 15) // 16)
        if os.write(self.datei.fileno(), daten) != len(daten):
            raise OSError("SPI-Transfer unvollständig")


class Terminal:
    """Zeigt den Streifen als farbige Kästchen."""

    def sende(self, bild, stufe):
        hell = [tuple(int(255 * (w / 255) ** 0.45) for w in f) for f in bild]
        zeile = "".join("\x1b[48;2;{};{};{}m  ".format(*f) for f in hell)
        print(f"\r{zeile}\x1b[0m {strom(bild, stufe):5.1f} mA", end="", flush=True)


class Licht:
    def __init__(self, ausgabe=None, grenze=GRENZE):
        self.ausgabe = ausgabe or Spi()
        self.grenze = grenze

    def zeige(self, farben):
        """Einziger Weg zum Streifen. Die Stromgrenze gilt deshalb für jeden Effekt."""
        self.ausgabe.sende(*begrenze(farben, self.grenze))

    def aus(self):
        self.ausgabe.sende([(0, 0, 0)] * LEDS, 0)

    def spiele(self, effekt, hell=100, dauer=None, takt=1 / 50):
        k = (min(100, max(0, hell)) / 100) ** 2.2  # für das Auge gleichmäßig
        start = time.monotonic()
        try:
            while (zeit := time.monotonic() - start) < (math.inf if dauer is None else dauer):
                self.zeige([tuple(w * k for w in f) for f in effekt(zeit)])
                time.sleep(takt)
        finally:
            self.aus()


def main():
    p = argparse.ArgumentParser(description="Sockellicht des Cassetto steuern")
    p.add_argument("effekt", choices=("farbe", "puls", "wechsel", "lauf", "regenbogen", "aus"))
    p.add_argument("farben", nargs="*", type=farbe, metavar="farbe", help=", ".join(FARBEN) + " oder '#rrggbb' mit Anführungszeichen")
    p.add_argument("--hell", type=float, default=100, help="Helligkeit in Prozent")
    p.add_argument("--sekunden", type=float, help="Länge eines Durchgangs")
    p.add_argument("--dauer", type=float, help="nach so vielen Sekunden ausschalten")
    p.add_argument("--grenze", type=float, default=GRENZE, help=f"Stromgrenze in mA, höchstens {GRENZE}")
    p.add_argument("--trocken", action="store_true", help="im Terminal zeigen, ohne Gerät")
    a = p.parse_args()
    if a.sekunden is not None and a.sekunden < 0.5:
        p.error("--sekunden mindestens 0,5, schnelleres Blinken ist für Kinder nicht geeignet")
    toene = a.farben or [FARBEN["rot"]]
    extra = {} if a.sekunden is None else {"sekunden": a.sekunden}
    licht = Licht(Terminal() if a.trocken else None, a.grenze)
    if a.effekt == "aus":
        return licht.aus()
    effekt = {
        "farbe": lambda: ruhig(toene[0]),
        "puls": lambda: puls(toene[0], **extra),
        "wechsel": lambda: wechsel(toene if len(toene) > 1 else [FARBEN["rot"], FARBEN["gruen"]], **extra),
        "lauf": lambda: lauf(toene[0], **extra),
        "regenbogen": lambda: regenbogen(**extra),
    }[a.effekt]()
    for zeichen in (signal.SIGTERM, signal.SIGHUP):  # Herunterfahren, getrennte SSH-Sitzung
        signal.signal(zeichen, lambda *_: sys.exit(0))
    try:
        licht.spiele(effekt, a.hell, a.dauer)
    except KeyboardInterrupt:
        pass
    if a.trocken:
        print()


if __name__ == "__main__":
    main()
