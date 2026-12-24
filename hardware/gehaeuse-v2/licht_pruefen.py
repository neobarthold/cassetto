"""Prüft `licht.py` ohne Gerät: Stromgrenze, Datenformat und sicheres Ausschalten."""

import random
import signal
import subprocess
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import licht as l


class Merker:
    def __init__(self):
        self.bilder = []

    def sende(self, bild, stufe):
        self.bilder.append((bild, stufe))


class Pruefung(unittest.TestCase):
    def test_kein_effekt_ueberschreitet_die_grenze(self):
        weiss = (1, 1, 1)
        effekte = [l.ruhig(weiss), l.puls(weiss), l.wechsel([weiss, (1, 0, 1)]), l.lauf(weiss), l.regenbogen()]
        effekte += [l.ruhig(f) for f in l.FARBEN.values()]
        for grenze in (150, 50, 23, 22, 0, 9999):
            for effekt in effekte:
                for i in range(300):
                    bild, stufe = l.begrenze(effekt(i / 10), grenze)
                    self.assertLessEqual(l.strom(bild, stufe), max(22, min(150, grenze)))

    def test_beliebige_farben(self):
        zufall = random.Random(1)
        for _ in range(2000):
            farben = [tuple(zufall.uniform(-1, 3) for _ in range(3)) for _ in range(l.LEDS)]
            bild, stufe = l.begrenze(farben)
            self.assertLessEqual(l.strom(bild, stufe), l.GRENZE)
            self.assertTrue(all(0 <= w <= 255 for f in bild for w in f))

    def test_eine_farbe_nutzt_das_budget(self):
        bild, stufe = l.begrenze([(1, 0, 0)] * l.LEDS)
        self.assertGreater(l.strom(bild, stufe), 148)

    def test_dunkel_bleibt_die_farbe(self):
        def licht(ton, prozent):
            k = (prozent / 100) ** 2.2
            bild, stufe = l.begrenze([tuple(w * k for w in ton)] * l.LEDS)
            return [w * stufe for w in bild[0]]
        rot, orange = licht(l.FARBEN["rot"], 10), licht(l.FARBEN["orange"], 10)
        self.assertEqual(rot[1], 0)
        self.assertAlmostEqual(orange[1] / orange[0], 0.2, delta=0.05)
        # Ausblenden geht in vielen Schritten und nie wieder heller.
        weg = [sum(licht(l.FARBEN["orange"], p)) for p in range(100, 0, -1)]
        self.assertTrue(all(b <= a * 1.01 for a, b in zip(weg, weg[1:])), weg)  # 1 %: Rundung
        self.assertGreater(len(set(weg)), 80)

    def test_stufe_passt_zum_bild(self):
        self.assertEqual(l.begrenze([(1, 0, 0)] * 22)[1], 10)
        self.assertEqual(l.begrenze([(0.01, 0, 0)] * 22)[1], 1)
        self.assertLessEqual(l.begrenze([(1, 1, 1)] * 22)[1], 4)  # Weiß: kleine Spitzen im PWM-Takt

    def test_format(self):
        gesendet = []
        spi = l.Spi.__new__(l.Spi)
        spi.datei = type("D", (), {"fileno": lambda self: 7})()
        echt, l.os.write = l.os.write, lambda fd, daten: gesendet.append(bytes(daten)) or len(daten)
        try:
            spi.sende([(1, 2, 3)] + [(0, 0, 0)] * 21, 9)
        finally:
            l.os.write = echt
        daten = gesendet[0]
        self.assertEqual(daten[:8], bytes([0, 0, 0, 0, 0xE9, 3, 2, 1]))
        self.assertEqual(len(daten), 4 + 22 * 4 + 6)
        self.assertEqual(daten[-6:], bytes(6))

    def test_am_ende_ist_es_aus(self):
        m = Merker()
        l.Licht(m).spiele(l.puls((1, 0, 0)), dauer=0.1)
        self.assertGreater(len(m.bilder), 2)
        self.assertEqual(m.bilder[-1], ([(0, 0, 0)] * 22, 0))

        def kaputt(zeit):
            raise RuntimeError
        m = Merker()
        with self.assertRaises(RuntimeError):
            l.Licht(m).spiele(kaputt)
        self.assertEqual(m.bilder, [([(0, 0, 0)] * 22, 0)])

    def test_beenden_von_aussen(self):
        for zeichen in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
            lauf = subprocess.Popen([sys.executable, l.__file__, "farbe", "gruen", "--trocken"], stdout=subprocess.PIPE)
            lauf.stdout.read(200)
            lauf.send_signal(zeichen)
            rest = lauf.communicate(timeout=5)[0].decode()
            self.assertEqual(lauf.returncode, 0)
            self.assertTrue(rest.rstrip().endswith(" 22.0 mA"), rest[-40:])


if __name__ == "__main__":
    unittest.main()
