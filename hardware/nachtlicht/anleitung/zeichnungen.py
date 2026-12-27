"""Zeichnungen für die Bauanleitung des Nachtlichts, alle auf 640 × 410. Bausteine aus ../../gehaeuse-v2/anleitung/schritte.py.

Lochplan und Leitungen müssen zu netze.js passen: dort liegen dieselben Bauteile im 3D-Modell.
"""

import importlib.util
from pathlib import Path

_spec = importlib.util.spec_from_file_location("gemeinsam", Path(__file__).resolve().parents[2] / "gehaeuse-v2" / "anleitung" / "schritte.py")
gemeinsam = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(gemeinsam)
t, box, line, icon, nummer, kreuz, haken, mass, fokus = (getattr(gemeinsam, n) for n in ("t", "box", "line", "icon", "nummer", "kreuz", "haken", "mass", "fokus"))

kreis = lambda x, y, r, fill="white", w=2.4: f'<circle cx="{x}" cy="{y}" r="{r}" fill="{fill}" stroke-width="{w}"/>'
punkt = lambda x, y, r=5: f'<circle cx="{x}" cy="{y}" r="{r}" fill="#111" stroke="none"/>'
flaeche = lambda x, y, w, h, r=0, fill="#111": f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{fill}" stroke="none"/>'
weiss = lambda x, y, text, size=18, anchor="middle": t(x, y, text, size, anchor).replace('fill="#111"', 'fill="#fff"')


# ---------------------------------------------------------------- Titelbild: vorn und von der Seite, 1 mm = 1,7
def _start():
    k, x, y = 1.7, 170, 226  # Mitte der Steckdose
    q = lambda b, h, my, r: box(round(x - b * k / 2, 1), round(y - my * k - h * k / 2, 1), round(b * k, 1), round(h * k, 1), r)
    vorn = q(80.7, 151.8, 35.5, 8) + q(55.2, 55.2, 71, 3) + line(f"M{x - 20} {y - 71 * k}H{x + 20}", 2) + q(55.2, 55.2, 0, 3)
    ball = kreis(x, y + 9 * k, round(50 * k, 1), "white", 3.4)
    glanz = line(f"M{x - 56} {y - 6}Q{x - 44} {y - 38} {x - 14} {y - 48}", 2)
    w, my = 420, y + 9 * k  # Wand und Kugelmitte in der Seitenansicht
    r, mz = 50 * k, w + 32 * k
    import math
    rand = math.sqrt(r * r - (32 * k - 2.2 * k) ** 2)
    seite = (
        line(f"M{w} 40V{y + 130}", 3.4) + "".join(line(f"M{w} {yy}L{w - 16} {yy + 16}", 1.6) for yy in range(52, y + 118, 22))
        + box(w, y - 111.4 * k, 1.4 * k, 151.8 * k, 1)
        + f'<path d="M{w + 2.2 * k:.1f} {my - rand:.1f}A{r:.1f} {r:.1f} 0 1 1 {w + 2.2 * k:.1f} {my + rand:.1f}Z" fill="white" stroke-width="3.4"/>'
        + f'<g stroke-dasharray="5 5" stroke-width="1.8">{box(round(w + 4.4 * k, 1), round(my - 24 * k, 1), 55 * k, 48 * k, 4)}</g>'
        + f'<g stroke-width="1.8">{box(w - 17.6 * k, y - 7.2 * k, 17.6 * k, 14.5 * k, 3)}</g>' + line(f"M{w - 17.6 * k} {y}H{w - 36.6 * k}", 5)
        + t(w + 32 * k, my + 6, "Netzteil", 17)
    )
    return (
        vorn + ball + glanz + seite
        + mass(w, y + 112, w + 82 * k, y + 112, "82 mm", 0, 26)
        + mass(round(x - 50 * k, 1), y + 112, round(x + 50 * k, 1), y + 112, "100 mm", 0, 26)
        + t(x, 392, "von vorn", 17) + t(w + 41 * k, 392, "von der Seite", 17)
    )


BILD_START = _start()

# ---------------------------------------------------------------- Sicherheit
_steck = icon("stecknetzteil", 40, 96, 2.3)
SICHER_ZU = _steck + kreuz(196, 112, 24) + t(120, 260, "nie öffnen", 24) + line("M330 70V330", 1.6) + icon("brille", 380, 100, 2.1) + haken(560, 120, 24) + t(470, 260, "nur 5 V in der Kugel", 22) + t(320, 372, "230 V bleiben im fertigen Netzteil", 24)
SICHER_TISCH = (
    box(60, 120, 150, 84, 12) + t(135, 158, "Labornetzteil", 19) + t(135, 184, "5 V, begrenzt", 18) + line("M210 162H300", 4, True)
    + box(312, 96, 268, 132, 12) + t(446, 150, "Elektronik", 24) + t(446, 184, "auf dem Tisch", 20)
    + icon("stecknetzteil", 96, 268, 1.6) + kreuz(262, 306, 24) + t(446, 318, "Netzteil liegt daneben", 20)
)
SICHER_STROMLOS = "".join(nummer(120 + 200 * i, 62, str(i + 1)) for i in range(3)) + "".join(line(f"M{x} 170H{x + 34}", 3.4, True) for x in (203, 403)) + (
    box(44, 110, 152, 120, 12) + t(120, 180, "„Aus“", 28) + icon("winkelusb", 262, 116, 1.7) + kreuz(376, 122, 17)
    + kreis(520, 170, 60, "white", 3) + t(520, 180, "unter", 17) + t(520, 160, "0 V", 26) + t(520, 200, "0,5 V", 17)
    + t(120, 276, "am Handy", 19) + t(320, 276, "alle Stecker ziehen,", 19) + t(320, 302, "auch USB-C", 19) + t(520, 276, "am Elko messen", 19)
    + t(320, 362, "Erst dann löten, umstecken oder öffnen", 24)
)
SICHER_AUFSICHT = (
    kreis(118, 172, 74, "white", 3.4) + line("M66 152Q80 118 112 110", 2) + icon("handy", 204, 118, 2)
    + haken(372, 128, 26) + t(412, 124, "ein Erwachsener", 21, "start") + t(412, 150, "im selben Raum", 21, "start")
    + kreuz(372, 226, 26) + t(412, 222, "über Nacht", 21, "start") + t(412, 248, "im Kinderzimmer", 21, "start")
    + t(320, 352, "Bis zur Freigabe nur unter Aufsicht", 25)
)
SICHER_DOSE = icon("dose", 60, 90, 3) + t(168, 300, "Schrauben, Muttern,", 20) + t(168, 326, "Stift, Magnetreste", 20) + icon("winkelusb", 376, 110, 2.6) + t(472, 300, "Kabel nie offen", 20) + t(472, 326, "liegen lassen", 20)
SICHER_DOSE = SICHER_DOSE.replace("Stift, Magnetreste", "Gewindestift")
SICHER_AUS = (
    box(70, 80, 180, 210, 10) + "".join(box(92 + 38 * i, 120, 26, 66, 3) + flaeche(98 + 38 * i, 126 if i != 2 else 158, 14, 22, 2) for i in range(4))
    + nummer(92, 52, "1") + t(160, 324, "Sicherung aus", 22) + line("M282 184H350", 4, True)
    + nummer(412, 52, "2") + icon("stecknetzteil", 386, 104, 2.5) + t(484, 324, "dann ausstecken", 22)
)

# ---------------------------------------------------------------- Netzteil: welche Maße
MASSE = (
    box(150, 78, 250, 196, 8) + box(104, 82, 24, 132, 3) + box(128, 82, 22, 132, 2) + line("M40 122H104M40 174H104", 9) + line("M40 122H104M40 174H104", 5).replace("<path", '<path stroke="white"')
    + box(378, 150, 22, 30, 2) + t(276, 182, "Netzteil", 22)
    + mass(150, 300, 400, 300, "C", 0, 26) + mass(434, 78, 434, 274, "B", 20, 8) + mass(128, 56, 150, 56, "D", 0, -14)
    + box(490, 78, 116, 196, 8) + box(522, 146, 52, 24, 2) + mass(490, 300, 606, 300, "A", 0, 26)
    + t(200, 382, "von der Seite", 17) + t(548, 382, "von vorn", 17)
)

# ---------------------------------------------------------------- Kuppe
KUPPE = (
    f'<path d="M84 250A120 120 0 0 1 300 250Z" fill="white" stroke-width="3.4"/>' + line("M60 250H324", 4) + t(192, 300, "Probe Kuppe", 22) + t(192, 326, "knapp 20 mm hoch", 18)
    + f'<path d="M388 250A110 110 0 0 1 588 250" fill="none" stroke-width="3.4"/><path d="M396 250A102 102 0 0 1 580 250" fill="none" stroke-width="2"/>'
    + "".join(line(f"M{488 + 24 * i} 258L{488 + 40 * i} 196", 2, True) for i in (-2, -1, 0, 1, 2)) + kreis(488, 276, 15) + t(488, 324, "Licht von innen", 20)
    + t(320, 372, "Hier hängt der Druck am weitesten über", 21)
)

# ---------------------------------------------------------------- Programm
PROGRAMM = (
    icon("Terminal", 40, 96, 2.9) + line("M262 176H372", 7) + box(372, 162, 34, 28, 5) + icon("xiao", 398, 96, 2.9)
    + t(144, 300, "Computer", 22) + t(318, 150, "USB-C", 20) + t(504, 300, "Funkplatine allein", 22) + t(320, 364, "Noch ist nichts angelötet", 24)
)

# ---------------------------------------------------------------- LED-Streifen
STUECKE = [("1", 6, "rechts"), ("2", 3, "oben"), ("3", 6, "links"), ("4", 3, "unten"), ("5", 4, "vorn"), ("6", 3, "vorn oben")]


def _band(x, y, zahl, k=20.0, pfeil=True):
    """LED-Streifen: Rechteck, LEDs, Kontakte an den Enden."""
    w = zahl * k
    out = box(x, y, w, 44, 2)
    for i in range(zahl):
        out += f'<g stroke-width="1.8">{box(round(x + (i + .5) * k - 7, 1), y + 15, 14, 14, 1)}{kreis(round(x + (i + .5) * k, 1), y + 22, 3.6, "white", 1.4)}</g>'
    return out


def _schneiden():
    out, x = "", 40
    for n, zahl, _ in STUECKE:
        out += _band(x, 100, zahl, 21.6) + t(x + zahl * 10.8, 188, str(zahl), 24)
        x += zahl * 21.6
        if n != "6":
            out += line(f"M{x:.1f} 74V166", 2.4).replace("<path", '<path stroke-dasharray="6 5"')
    lupe = kreis(180, 300, 74, "white", 3) + line("M180 226V374", 2.4).replace("<path", '<path stroke-dasharray="6 5"')
    for i in range(4):
        lupe += box(152, 246 + i * 28, 56, 16, 8)
    return out + t(40, 58, "25 LEDs, 5 Schnitte", 24, "start") + line("M234 144Q246 200 214 236", 2) + lupe + icon("cutter", 292, 254, 1.6) + t(430, 288, "mitten durch die", 20, "start") + t(430, 314, "Kupferflächen", 20, "start")


SCHNEIDEN = _schneiden()


def _beschriften():
    out = ""
    for i, (n, zahl, wo) in enumerate(STUECKE):
        x, y = 34 + 310 * (i % 2), 60 + 112 * (i // 2)
        out += nummer(x + 14, y + 22, n) + _band(x + 40, y, zahl, 26) + line(f"M{x + 46} {y + 62}H{x + 34 + zahl * 26}", 3, True)
        out += t(x + 48, y + 88, wo, 18, "start")
    return out + t(320, 402, "Pfeil = Richtung der Daten, steht auf dem Streifen", 18)


BESCHRIFTEN = _beschriften()


def _pads(ende, wort):
    x = 70 if ende == "an" else 356
    out = box(x, 88, 214, 208, 4)
    for i, name in enumerate(("5V", "DI" if ende == "an" else "DO", "CI" if ende == "an" else "CO", "GND")):
        y = 104 + i * 48
        out += (flaeche(x if ende == "an" else x + 174, y, 40, 30, 4) + t(x + 56, y + 22, name, 22, "start") if ende == "an"
                else flaeche(x + 174, y, 40, 30, 4) + t(x + 160, y + 22, name, 22, "end"))
    return out + t(x + 107, 336, wort, 22)


KONTAKTE = _pads("an", "Anfang") + _pads("aus", "Ende") + line("M292 192H346", 4, True) + t(320, 56, "Die Reihenfolge ist je nach Hersteller anders", 20) + t(320, 382, "Es zählt der Aufdruck auf deinem Streifen", 20)
VERZINNEN = (
    box(60, 130, 400, 110, 4) + "".join(flaeche(60, 142 + 24 * i, 30, 15, 7) + flaeche(430, 142 + 24 * i, 30, 15, 7) for i in range(4))
    + "".join(box(120 + 62 * i, 162, 46, 46, 2) + kreis(143 + 62 * i, 185, 14) for i in range(5)) + icon("Löten", 466, 60, 2.1)
    + mass(44, 130, 44, 240, "12", -20, 6, "middle") + t(260, 320, "Alle Kontakte dünn verzinnen", 24) + t(260, 352, "Silikon, falls vorhanden, vorher abziehen", 19)
)

# ---------------------------------------------------------------- Lochplan der Treiberplatine
LX, LY, LK = 92, 92, 50
loch = lambda reihe, spalte: (LX + (spalte - 1) * LK, LY + "ABCDE".index(reihe) * LK)
PLUS = ["A1 A3", "A1 C1"]
MASSE_WEG = ["D1 E1", "E1 E3", "E3 D3", "E6 D6", "E9 D9", "E9 E10", "E10 B10", "B10 B4", "B4 A4", "B5 A5", "B7 A7", "B8 A8"]
SIGNAL = ["D4 E4", "D5 E5", "D7 E7", "D8 E8"]


def _platine(namen=True):
    out = box(LX - 30, LY - 30, 9 * LK + 60, 4 * LK + 60, 5)
    for s in range(1, 11):
        out += t(loch("A", s)[0], LY - 40, str(s), 17) if namen else ""
        for r in "ABCDE":
            out += kreis(*loch(r, s), 6.5, "white", 1.6)
    return out + ("".join(t(LX - 48, loch(r, 1)[1] + 6, r, 19) for r in "ABCDE") if namen else "")


def _chip(blass=False):
    (x0, y0), (x1, y1) = loch("A", 3), loch("D", 9)
    out = f'<g{" opacity=.35" if blass else ""}>' + box(x0 - 16, y0 + 24, x1 - x0 + 32, y1 - y0 - 48, 4) + f'<path d="M{x0 - 16} {(y0 + y1) / 2 - 14}a14 14 0 0 1 0 28" fill="white"/>' + t((x0 + x1) / 2, (y0 + y1) / 2 + 7, "SN74AHCT125N", 20)
    for i in range(7):
        for r, n in (("A", 14 - i), ("D", 1 + i)):
            x, y = loch(r, 3 + i)
            out += line(f"M{x} {y}V{y + (24 if r == 'A' else -24)}", 5) + kreis(x, y, 9, "#111") + t(x, y + (42 if r == "A" else -31), str(n), 13)
    return out.replace(" opacity=.35", ' opacity=".35"') + "</g>"


def _weg(paare, muster=""):
    out = ""
    for p in paare:
        a, b = p.split()
        (x0, y0), (x1, y1) = loch(a[0], int(a[1:])), loch(b[0], int(b[1:]))
        out += f'<path d="M{x0} {y0}L{x1} {y1}" fill="none" stroke-width="11"{muster}/>'
    return out


def _loecher(namen):
    return "".join(kreis(*loch(n[0], int(n[1:])), 6, "white", 2) for n in namen.split())


SCHRAFF = ' stroke="#9a9a9a"'
_bruecken = _weg(PLUS) + _weg(MASSE_WEG, SCHRAFF) + _weg(SIGNAL, ' stroke-dasharray="3 9" stroke-width="8"'.replace(' stroke-width="8"', ""))
_isoliert = "".join(line(f"M{loch('E', a)[0]} {loch('E', a)[1]}Q{loch('E', a)[0] + 75} {loch('E', a)[1] + 40} {loch('E', a + 3)[0]} {loch('E', a + 3)[1]}", 4) for a in (3, 6))
PLATINE_1 = _platine() + _chip() + t(320, 366, "Von oben: Kerbe links, Pin 1 in D3", 22)
PLATINE_2 = (
    _platine() + _bruecken + _isoliert + _loecher("A1 A2 A3 B1 C1 D1 E1 E2 E3 D3 D6 E6 D9 E9 E10 D10 C10 B10 B8 B7 B5 B4 A4 A5 A7 A8 D4 E4 D5 E5 D7 E7 D8 E8")
    + line("M96 366H132", 11) + t(142, 372, "5 V", 18, "start") + line("M216 366H252", 11).replace("<path", f"<path{SCHRAFF}") + t(262, 372, "Masse", 18, "start")
    + line("M348 366H384", 11).replace("<path", '<path stroke-dasharray="3 9"') + t(394, 372, "Signal", 18, "start") + line("M478 366H514", 4) + t(524, 372, "isoliert", 18, "start")
)


def _steher(name, text, ziel=None, dx=0, dy=0, anchor="middle"):
    """Stehendes Bauteil von oben: Kreis über dem Loch, bei Bedarf mit Beinchen zum Nachbarloch."""
    x, y = loch(name[0], int(name[1:]))
    out = line(f"M{x} {y}L{loch(ziel[0], int(ziel[1:]))[0]} {loch(ziel[0], int(ziel[1:]))[1]}", 3) + punkt(*loch(ziel[0], int(ziel[1:])), 5) if ziel else ""
    return out + kreis(x, y, 14, "white", 3) + punkt(x, y, 4) + t(x + dx, y + dy, text, 16, anchor)


_c1, _d1 = loch("C", 1), loch("D", 1)
KLEINTEILE = (
    f'<rect x="{_c1[0] - 13}" y="{_c1[1] - 4}" width="26" height="{LK + 8}" rx="12" fill="url(#hatch)"/>' + punkt(*_c1) + punkt(*_d1)
    + _steher("E4", "10 kΩ", "E3", 0, 53) + _steher("E7", "10 kΩ", "E6", 0, 53) + _steher("E5", "100 Ω", None, 2, 53) + _steher("E8", "100 Ω", None, 2, 53)
    + _steher("B1", "", None) + line(f"M{loch('B', 1)[0] - 9} {loch('B', 1)[1] - 8}H{loch('B', 1)[0] + 9}", 4)
)
PLATINE_3 = _platine() + _chip(True) + KLEINTEILE + flaeche(loch("B", 1)[0] + 17, loch("B", 1)[1] - 10, 48, 20, 0, "#fff") + t(loch("B", 1)[0] + 20, loch("B", 1)[1] + 6, "Diode", 15, "start") + t(_c1[0] + 18, _c1[1] + 31, "100 nF", 15, "start") + t(320, 388, "B1, E5 und E8 stehen: Das obere Bein wird gleich zum Anschluss", 18)
PLATINE_4 = (
    _platine() + _chip(True) + KLEINTEILE
    + kreis(604, 200, 28) + t(604, 208, "Ω", 24) + line(f"M604 172C604 40 330 66 {loch('A', 3)[0] + 7} {loch('A', 3)[1] - 7}", 2.8) + line(f"M604 228C604 330 540 330 {loch('E', 9)[0] + 7} {loch('E', 9)[1] + 6}", 2.8)
    + t(306, 388, "Zwischen 5 V (A3) und Masse (E9) piept nichts", 20)
)


def _anschluesse():
    out = _platine(False) + _chip(True) + KLEINTEILE
    for w in ("10 kΩ", "100 Ω"):  # Werte stehen im Bild davor
        out = out.replace(f">{w}<", "><")
    (a1, ay), (a2, _) = loch("A", 1), loch("A", 2)
    bx, by = loch("B", 1)
    out += line(f"M{a1} {ay}V38", 3) + t(a1 - 4, 28, "A1 · Kabel rot", 16) + line(f"M{a2} {ay}V48H{a2 + 28}", 3) + t(a2 + 36, 54, "A2 · LED 5 V", 16, "start")
    out += line(f"M{bx} {by}H52", 3) + t(48, by - 14, "B1", 16, "end") + t(48, by + 6, "Funk", 16, "end") + t(48, by + 26, "5 V", 16, "end")
    for s, eins, zwei in [(1, "LED", "GND"), (2, "Funk", "GND"), (4, "Funk", "D10"), (5, "LED", "DI"), (7, "Funk", "D8"), (8, "LED", "CI"), (10, "Kabel", "schwarz")]:
        x, y = loch("E", s)
        out += line(f"M{x} {y + (14 if s in (4, 5, 7, 8) else 4)}V334", 3) + t(x, 352, f"E{s}", 16) + t(x, 372, eins, 15) + t(x, 391, zwei, 15)
    return out


ANSCHLUESSE = _anschluesse()

# ---------------------------------------------------------------- USB-Kabel und Sicherung
_stecker = box(40, 150, 74, 46, 3) + line("M52 164h14M52 182h14", 2.4) + box(114, 136, 74, 74, 8) + box(133, 210, 36, 22, 5) + line("M133 217H169M133 225H169", 2)
_mantel = lambda bis: f'<path d="M151 210V238Q151 262 176 262H{bis}" fill="none" stroke-width="24"/><path d="M151 212V238Q151 262 176 262H{bis}" fill="none" stroke="white" stroke-width="18"/>'
KABEL_1 = _stecker + _mantel(330) + line("M330 226V298", 2.4).replace("<path", '<path stroke-dasharray="6 5"') + icon("seitenschneider", 344, 182, 1.7) + mass(151, 330, 330, 330, "4,5 cm", 0, 28) + line("M151 236V320", 1.6).replace("<path", '<path stroke-dasharray="3 5"') + t(204, 156, "Knickschutz bleibt dran", 18, "start") + line("M202 160L170 214", 2) + t(420, 330, "Rest weglegen", 20, "start")
_adern4 = "".join(line(f"M300 {254 + 6 * i}Q340 {254 + 6 * i} 380 {190 + 48 * i}H{446 if i in (0, 3) else 404}", 4) for i in range(4))
KABEL_2 = (
    _stecker + _mantel(300) + "".join(line(f"M300 {254 + 6 * i}Q340 {254 + 6 * i} 380 {150 + 62 * i}H440", 4) + line(f"M440 {150 + 62 * i}H466", 7) for i in range(4))
    + "".join(t(480, 156 + 62 * i, w, 20, "start") for i, w in enumerate(("rot", "weiß", "grün", "schwarz"))) + t(320, 80, "3 mm blank, nichts berührt sich", 22)
)
KABEL_MESS = (
    box(26, 96, 158, 128, 10) + t(105, 142, "Labornetzteil", 18) + t(105, 172, "5,0 V", 22) + t(105, 202, "höchstens 0,1 A", 16) + line("M184 150H226", 4) + line("M184 180H226", 4)
    + box(226, 134, 62, 62, 6) + t(257, 122, "Buchse", 17) + box(288, 144, 62, 42, 3) + line("M350 156Q392 150 420 112H452", 4) + line("M350 162H402", 3) + line("M350 168H402", 3) + line("M350 174Q392 182 420 236H452", 4)
    + kreis(546, 174, 52, "white", 3) + t(546, 184, "+5,0 V", 21) + line("M452 112Q520 96 540 122", 3) + line("M452 236Q520 252 540 226", 3) + t(470, 92, "rote Messspitze: Plus", 16) + t(470, 282, "schwarze Messspitze: Minus", 16)
    + t(320, 334, "Zeigt es −5 V, ist es genau umgekehrt", 22) + t(320, 366, "Plus und Minus mit Klebeband beschriften", 19)
)
KABEL_ISO = (
    _stecker + _mantel(300) + _adern4 + t(456, 197, "gemessen: +5 V", 20, "start") + t(456, 341, "gemessen: Masse", 20, "start")
    + box(398, 226, 46, 24, 6) + box(398, 274, 46, 24, 6) + t(456, 244, "weiß, isoliert", 18, "start") + t(456, 292, "grün, isoliert", 18, "start")
)
KABEL_3 = (
    line("M40 160H180", 5) + line("M460 160H600", 5) + box(180, 136, 280, 48, 24, True) + line("M200 160H262M378 160H440", 3) + box(262, 142, 116, 36, 12)
    + t(320, 167, "750 mA", 20) + punkt(214, 160, 7) + punkt(426, 160, 7) + t(110, 130, "vom Stecker", 19) + t(530, 130, "zur Platine", 19)
    + t(320, 230, "Schrumpfschlauch über alles", 20) + line("M320 204V190", 2.4, True)
    + t(320, 306, "Ist sie durchgeschmolzen, bleibt alles dunkel.", 21) + t(320, 336, "Danach Fehler suchen, erst dann eine neue einlöten.", 19)
)
KABEL_4 = (
    _stecker + _mantel(262) + box(262, 236, 30, 26, 3).replace('height="26"', 'height="52"') + line("M292 252H330M400 252H560", 5) + box(330, 238, 70, 28, 12) + line("M292 276Q330 300 400 300H540", 5)
    + mass(400, 214, 560, 214, "7,5 cm rot", 0, -12) + mass(292, 336, 540, 336, "6,5 cm schwarz", 0, 28) + t(320, 90, "Litze mit 0,25 mm²", 22)
)

# ---------------------------------------------------------------- Alles auf dem Tisch
def _kiste(x, y, w, h, name, unter="", size=19):
    return box(x, y, w, h, 7) + t(x + w / 2, y + h / 2 + (6 if not unter else -3), name, size) + (t(x + w / 2, y + h / 2 + 19, unter, 15) if unter else "")


def _tisch():
    leds = [(1, 392, 44), (2, 516, 44), (3, 516, 124), (4, 392, 124), (5, 392, 204), (6, 516, 204)]
    out = _kiste(20, 44, 116, 60, "USB-A", "Stecker") + _kiste(168, 54, 74, 40, "F", "") + t(205, 40, "750 mA", 14)
    out += line("M136 66H168M242 66H262", 4) + line("M136 90H156V118H262", 4) + _kiste(262, 44, 96, 98, "Treiber", "10 × 5")
    out += _kiste(228, 230, 130, 104, "Funkplatine", "XIAO")
    out += "".join(line(d, 3) for d in ("M280 142V230", "M296 142V230", "M322 142V230", "M338 142V230"))
    out += t(270, 176, "5V", 14, "end") + t(270, 196, "GND", 14, "end") + t(348, 176, "D10", 14, "start") + t(348, 196, "D8", 14, "start")
    out += '<circle cx="280" cy="206" r="0"/>'
    out += f'<path d="M273 214h14M273 204h14l-7 10z" fill="white" stroke-width="2.4"/>'
    for n, x, y in leds:
        out += _kiste(x, y, 92, 48, "", "") + nummer(x + 22, y + 24, str(n)) + t(x + 62, y + 30, f"{STUECKE[n - 1][1]}×", 18)
    out += "".join(line(d, 3, True) for d in ("M358 68H388", "M484 68H512", "M562 92V120", "M516 148H488", "M438 172V200", "M484 228H512"))
    out += _kiste(516, 300, 104, 46, "470 µF", "", 17) + line("M608 148H630V322H620", 3) + t(568, 372, "ans Ende von 3", 15)
    out += _kiste(40, 252, 116, 60, "Fühler", "NTC 10 kΩ", 18) + line("M156 266H228M156 298H228", 3) + t(192, 258, "D0", 14) + t(192, 318, "D2", 14) + f'<g stroke-width="2.4">{box(206, 344, 60, 20, 8)}</g>' + t(276, 360, "10 kΩ von D0 nach D1", 15, "start")
    return out


TISCH = _tisch()
TISCH_LED = fokus(TISCH, [(384, 36, 250, 226)])
TISCH_TREIBER = fokus(TISCH, [(254, 36, 130, 112), (384, 36, 108, 64)])
TISCH_FUNK = fokus(TISCH, [(254, 36, 110, 112), (222, 148, 158, 192)])
TISCH_KABEL = fokus(TISCH, [(12, 26, 352, 120)])
TISCH_REST = fokus(TISCH, [(506, 116, 134, 264), (30, 244, 334, 94), (198, 336, 250, 36)])
TISCH_PRUEFEN = t(320, 48, "Ohne Strom: Wo piept das Multimeter?", 24) + "".join(
    t(34, 112 + 56 * i, a, 19, "start") + line(f"M202 {106 + 56 * i}H236", 3, True) + t(246, 112 + 56 * i, b, 19, "start") + (haken if gut else kreuz)(590, 106 + 56 * i, 16) + line(f"M34 {134 + 56 * i}H610", 1.2)
    for i, (a, b, gut) in enumerate((("Rot am Kabel", "Pin 14 und Plus am Elko", True), ("Schwarz am Kabel", "Pin 7 und Minus am Elko", True), ("Rot am Kabel", "Schwarz: höchstens ganz kurz", False)))
) + t(320, 316, "Diodentest: Rot auf A1, Schwarz auf 5V am XIAO", 20) + t(320, 346, "0,2 bis 0,4 V sind richtig", 20)

# ---------------------------------------------------------------- Erster Strom
ERST_STROM = (
    _kiste(22, 118, 164, 112, "Labornetzteil", "", 20).replace(">Labornetzteil<", "><") + t(104, 152, "Labornetzteil", 19) + t(104, 184, "5,0 V", 22) + t(104, 212, "höchstens 0,3 A", 16)
    + line("M186 162H228", 4) + line("M186 188H228", 4) + box(228, 142, 76, 66, 6) + t(266, 180, "USB-A", 17) + t(266, 130, "Buchse", 17) + line("M304 175H350", 4, True)
    + box(358, 104, 254, 144, 12) + t(485, 166, "Elektronik", 22) + t(485, 194, "auf Karton", 18) + t(320, 312, "Es fließen rund 0,1 A", 24) + t(320, 346, "Springt die Begrenzung an: sofort ausschalten", 20)
)
_handy = lambda zeilen: box(230, 22, 180, 330, 20) + box(242, 46, 156, 278, 5) + "".join(zeilen)
ERST_SEITE = _handy([t(320, 80, "Nachtlicht-Test", 17), flaeche(252, 94, 136, 56, 6, "#f1f1ee"), t(320, 118, "Fühler fehlt:", 14), t(320, 138, "LEDs aus", 14)] + [box(252 + 70 * (i % 2), 162 + 40 * (i // 2), 64, 32, 7) + t(284 + 70 * (i % 2), 183 + 40 * (i // 2), w, 11) for i, w in enumerate(("Aus", "Rot", "Grün", "Warmweiß", "Weiß", "Einzeln", "Wärmetest"))]) + t(116, 180, "WLAN der", 19) + t(116, 206, "Lampe", 19) + t(524, 180, "192.168.4.1", 19) + t(320, 388, "Ohne Fühler bleibt alles dunkel, so soll es sein", 20)
ERST_EINZELN = "".join(nummer(46 + (i % 9) * 68, 96 + (i // 9) * 84, str(i + 1)) for i in range(25)) + "".join(line(f"M{66 + (i % 9) * 68} {96 + (i // 9) * 84}H{76 + (i % 9) * 68}", 2.4) for i in range(24) if i % 9 != 8) + t(320, 352, "Alle 25 der Reihe nach: rot, grün, blau", 23)
ERST_FUEHLER = icon("Fühler", 60, 100, 2.6) + line("M262 170H340", 4, True) + t(396, 182, "23 °C", 32) + line("M452 170H492", 3.4, True) + t(552, 182, "29 °C", 32) + t(150, 300, "Mit zwei Fingern", 20) + t(150, 326, "halten", 20) + t(470, 300, "Die Anzeige steigt", 20)
ERST_DUNKEL = "".join(box(40 + 200 * i, 130, 160, 96, 10) + t(120 + 200 * i, 186, w, 21) for i, w in enumerate(("ausschalten", "einschalten", "dunkel"))) + line("M202 178H236", 3.4, True) + line("M402 178H436", 3.4, True) + haken(520, 270, 22) + t(320, 80, "Dreimal hintereinander", 24) + t(320, 340, "Nach jedem Start bleibt die Lampe dunkel", 22)


# ---------------------------------------------------------------- Strom: gerechnete Werte, siehe firmware/nachtlicht-test
# Anzeige, LEDs gerechnet in mA, Lampe erwartet in A, Abbruch in A
STROM_WERTE = [("Aus", 25, 0.1, 0.25), ("Rot 10 %, die ganze Nacht", 27, 0.1, 0.25), ("Grün 40 %, hellster Moment", 61, 0.2, 0.3), ("Warmweiß 40 %", 79, 0.2, 0.35), ("Warmweiß oder Weiß 100 %", 350, 0.5, 0.6), ("Wärmetest", 350, 0.5, 0.6)]


def _strom():
    x0, k, out = 258, 540, t(34, 46, "Strom der ganzen Lampe", 22, "start")
    for i, (name, _, soll, halt) in enumerate(STROM_WERTE):
        y = 74 + 46 * i
        out += t(34, y + 19, name, 16, "start") + flaeche(x0, y, soll * k, 26, 3, "url(#hatch)") + box(x0, y, soll * k, 26, 3).replace('fill="white"', 'fill="none"') + line(f"M{x0 + halt * k:.0f} {y - 6}V{y + 32}", 5)
    out += line(f"M{x0} 356H{x0 + .65 * k:.0f}", 2) + "".join(line(f"M{x0 + v * k:.0f} 350V362", 2) + t(x0 + v * k, 382, f"{v:.1f}".replace(".", ",") + " A", 15) for v in (0, .2, .4, .6))
    return out + box(34, 344, 34, 20, 3).replace('fill="white"', 'fill="url(#hatch)"') + t(76, 360, "erwartet", 16, "start") + line("M160 342V368", 5) + t(172, 360, "Stopp", 16, "start")


STROM = _strom()
SPANNUNG = (
    box(60, 120, 230, 130, 8) + t(175, 192, "Treiber", 22) + kreis(110, 120, 9, "#111") + kreis(240, 250, 9, "#111") + t(110, 100, "Pin 14, 5 V", 18) + t(240, 282, "Pin 7, Masse", 18)
    + line("M119 120Q340 60 396 150", 3) + line("M249 250Q350 290 396 214", 3) + kreis(450, 182, 62, "white", 3.2) + t(450, 178, "4,75 V", 24) + t(450, 204, "oder mehr", 16)
    + t(320, 340, "Klemmen nur im ausgeschalteten Zustand umsetzen", 21) + t(320, 370, "Danach dasselbe am Ende von Streifen 6", 19)
)
AMPERE = _kiste(24, 118, 170, 116, "", "") + t(109, 152, "Labornetzteil", 19) + t(109, 188, "0,45 A", 28) + t(109, 218, "höchstens 0,7 A", 16) + line("M194 176H252", 4, True) + kreis(356, 176, 88, "white", 3.4) + t(356, 184, "Wärmetest", 21) + icon("handy", 486, 118, 1.6) + t(320, 326, "Zehn Minuten danebenbleiben, nichts wird heiß", 22)


# ---------------------------------------------------------------- Vorderseite des Trägers mit den Klebemaßen, 1 mm = 5,4
def _kleben(ab=26.25, halb=16.25, usb=10.0, vornoben=14.3):
    k, x, o = 5.4, 300, 52
    y = lambda v: round(o + (ab - v) * k, 1)
    feld = lambda b, oben, unten, r=2, **_: box(round(x - b * k, 1), y(oben), round(2 * b * k, 1), round((oben - unten) * k, 1), r)
    out = feld(halb, ab, -ab, 20) + f'<g stroke-dasharray="6 5">{feld(14.25, usb + 5.4, usb - 5.4)}</g>' + t(x, y(usb) + 6, "USB-Öffnung", 17)
    for zahl, oben, unten in ((3, vornoben + 12, vornoben), (4, -2, -14)):
        b = zahl * 3.472
        out += feld(b, oben, unten) + "".join(box(round(x + (i + .5 - zahl / 2) * 6.944 * k - 13, 1), y((oben + unten) / 2) - 13, 26, 26, 2) for i in range(zahl))
    rechts, links = x + halb * k, x - halb * k
    out += line(f"M{rechts + 6} {y(ab)}H{rechts + 150}", 1.6) + line(f"M{rechts + 6} {y(vornoben)}H{rechts + 60}", 1.6) + mass(rechts + 44, y(ab), rechts + 44, y(vornoben), "12", 12, 6, "start")
    out += line(f"M{rechts + 6} {y(-2)}H{rechts + 150}", 1.6) + mass(rechts + 130, y(ab), rechts + 130, y(-2), "28,3", 12, 6, "start")
    out += line(f"M{links - 6} {y(-14)}H{links - 60}", 1.6) + line(f"M{links - 6} {y(ab)}H{links - 60}", 1.6) + mass(links - 44, y(ab), links - 44, y(-14), "40,3", -12, 6, "end")
    return out + t(links - 20, y(20.3) + 6, "Streifen 6", 17, "end").replace(f'x="{links - 20}"', 'x="150"') + t(x, 372, "Streifen 6 schließt oben bündig ab. Beide sitzen in der Mitte.", 18) + t(x, 398, "Alle Maße ab Oberkante der Hülse", 16)


KLEBEN = _kleben()

# ---------------------------------------------------------------- Prüfen am fertigen Stück
def _kugel(x, y, r, dose=True):
    return kreis(x, y, r, "white", 3.4) + line(f"M{x - r * .66:.0f} {y - r * .28:.0f}Q{x - r * .5:.0f} {y - r * .68:.0f} {x - r * .1:.0f} {y - r * .76:.0f}", 2)


LICHT_AUFBAU = (
    _kugel(330, 170, 118) + box(238, 112, 140, 116, 6) + t(308, 218, "leere Hülse", 17) + line("M96 170H330", 9) + line("M96 170H330", 4).replace("<path", '<path stroke="white"') + box(312, 154, 44, 32, 3) + box(356, 146, 34, 48, 5)
    + _kiste(14, 124, 118, 92, "5 V", "Labornetzteil", 24) + line("M232 304L262 184", 2) + t(20, 328, "USB-Verlängerung, von hinten hindurch", 19, "start") + line("M470 116L394 158", 2) + t(476, 112, "Winkelstecker", 19, "start") + t(476, 138, "der Lampe", 19, "start")
    + t(320, 378, "Das Netzteil ist noch nicht eingebaut", 22)
)
REGLER = _handy(
    [t(320, 78, "Stufe je Streifen", 15)]
    + [t(249, 112 + 36 * i, n, 11.5, "start") + line(f"M318 {107 + 36 * i}H384", 4) + kreis(318 + w * .66, 107 + 36 * i, 7) for i, (n, w) in enumerate((("rechts", 70), ("oben", 100), ("links", 70), ("unten", 45), ("vorn", 14), ("vorn oben", 8)))]
) + _kugel(110, 180, 78) + t(110, 296, "Flecken?", 20) + line("M196 180H222", 4, True) + line("M418 180H444", 4, True) + _kugel(534, 180, 78) + t(534, 296, "gleichmäßig", 20)
BLICKE = _kugel(320, 176, 84) + "".join(line(d, 4, True) for d in ("M90 176H222", "M550 176H418", "M150 330L252 240", "M320 40V80")) + t(84, 160, "von links", 19, "start") + t(556, 160, "von rechts", 19, "end") + t(150, 360, "vom Bett aus", 19) + t(344, 44, "von oben", 19, "start")
AUGE = _kugel(150, 170, 84) + t(150, 292, "Rot 10 %", 22) + line("M250 170H372", 4, True) + f'<path d="M392 170Q466 104 540 170Q466 236 392 170Z" fill="white" stroke-width="3.4"/>' + kreis(466, 170, 26) + punkt(466, 170, 11) + t(466, 292, "nach 10 Minuten im Dunkeln", 19) + t(320, 368, "Zu hell? Stufe 5 % einstellen", 22)
NOTIZ = box(130, 40, 380, 316, 6) + t(320, 82, "Meine Stufen", 24) + "".join(t(170, 132 + 36 * i, n, 20, "start") + line(f"M380 {136 + 36 * i}H470", 2) for i, n in enumerate(("rechts, links", "oben", "unten", "vorn", "vorn oben", "Haube, Filament")))

FUEHLER_ORTE = (
    _kugel(196, 180, 116) + f'<g stroke-dasharray="6 5">{box(116, 118, 150, 126, 5)}</g>' + t(192, 192, "Netzteil", 18) + line("M78 74V286", 4)
    + kreis(132, 134, 9, "#111") + kreis(202, 66, 9, "#111") + nummer(382, 118, "1") + t(408, 125, "am Netzteil", 21, "start") + t(408, 150, "höchstens 60 °C", 19, "start") + nummer(382, 206, "2") + t(408, 213, "außen, auf der Haube", 21, "start") + t(408, 238, "höchstens 45 °C", 19, "start")
    + line("M132 134Q246 100 364 118", 2) + line("M202 66Q306 90 364 200", 2) + t(320, 352, "Grenzen selbst gewählt, umgerechnet auf 25 °C im Zimmer", 20)
)
_kurve = lambda y0, y1: f'<path d="M90 {y0}C190 {y1 + 14} 260 {y1 + 2} 380 {y1}S540 {y1} 580 {y1}" fill="none" stroke-width="4"/>'
WAERME_KURVE = line("M90 60V310H590", 3) + _kurve(280, 120) + _kurve(284, 190) + t(480, 108, "Netzteil", 19) + t(480, 180, "Haube", 19) + t(90, 342, "0", 18) + t(336, 342, "2 Stunden", 18) + t(580, 342, "4", 18) + line("M400 250H560", 3) + line("M400 242V258M560 242V258", 2) + t(480, 280, "30 min fast gleich", 18) + t(74, 52, "°C", 18)
WAERME_RECHNEN = (
    t(320, 60, "Auf ein Zimmer mit 25 °C umrechnen", 24) + _kiste(40, 104, 150, 86, "52 °C", "gemessen", 26) + t(214, 156, "+", 30) + _kiste(238, 104, 164, 86, "25 − 21", "Zimmer: 21 °C", 26) + t(426, 156, "=", 30) + _kiste(450, 104, 150, 86, "56 °C", "zählt", 26)
    + haken(120, 262, 20) + t(156, 269, "unter 60 °C am Netzteil: bestanden", 21, "start") + kreuz(120, 318, 20) + t(156, 325, "Die Grenze wird nie höher gesetzt", 21, "start")
)
WAERME_AUS = icon("Fühler", 44, 84, 2.2) + t(124, 246, "über 60 °C,", 20) + t(124, 272, "Geruch, Ausfall", 20) + line("M222 150H262", 4, True) + nummer(300, 96, "1") + t(330, 103, "Raumsicherung aus", 21, "start") + nummer(300, 156, "2") + t(330, 163, "ausstecken", 21, "start") + nummer(300, 216, "3") + t(330, 223, "nicht weiter betreiben", 21, "start") + t(320, 330, "Das Programm macht nur die LEDs dunkel.", 20) + t(320, 358, "Das Netzteil bleibt unter Spannung.", 20)

ATTRAPPE = _kugel(160, 170, 96) + box(104, 128, 112, 84, 4) + t(160, 166, "Attrappe", 18) + t(160, 190, "86 g", 18) + haken(262, 92, 22) + _kugel(480, 170, 96) + icon("stecknetzteil", 432, 132, 1.3) + kreuz(582, 92, 22) + t(160, 310, "zum Fallenlassen", 20) + t(480, 310, "nie fallen lassen", 20) + t(320, 372, "Ein gefallenes Netzteil kommt nie mehr in die Steckdose", 20)
FALL = _kugel(150, 104, 52) + line("M150 170V290", 4, True).replace("<path", '<path stroke-dasharray="8 7"') + line("M40 320H380", 5) + mass(300, 104, 300, 320, "80 cm", 12, 6, "start") + "".join(nummer(456, 96 + 78 * i, str(i + 1)) + t(484, 103 + 78 * i, w, 20, "start") for i, w in enumerate(("auf die Kuppe", "auf die Seite", "auf den Rand"))) + t(210, 366, "Holzboden", 19)
HEIL = _kugel(150, 170, 92) + line("M190 116L172 146L196 170L170 208", 3) + kreuz(250, 90, 24) + t(150, 306, "Riss oder Haube lose", 20) + _kugel(480, 170, 92) + haken(580, 90, 24) + t(480, 306, "alles fest, nichts klappert", 20) + t(320, 372, "Bei Rissen: Druck verbessern und neu testen", 20)

HALT = (
    "".join(box(36, 40 + 78 * i, 568, 62, 8) + nummer(70, 71 + 78 * i, str(i + 1)) + t(102, 65 + 78 * i, a, 20, "start") + t(102, 88 + 78 * i, b, 16, "start") for i, (a, b) in enumerate((
        ("Genau dieses Netzteil ist drin", "Mean Well NGE12E05-USB, darf in der Kugel laufen"), ("Eine Elektrofachkraft ist dabei", "kennt die Konstruktion und hält sie für vertretbar"), ("Alle Seiten davor sind abgehakt", "auch Falltest und Kontrolle"))))
    + t(320, 316, "Fehlt eins davon, endet der Bau hier", 25) + t(320, 352, "Mit 5 V auf dem Tisch leuchtet die Lampe trotzdem", 19)
)
DAUER = "".join(box(38 + 116 * i, 110, 100, 116, 8) + t(88 + 116 * i, 144, f"Tag {i + 1}", 19) + haken(88 + 116 * i, 186, 20) for i in range(5)) + t(320, 74, "Fünf Tage, je acht Stunden", 24) + t(320, 286, "Nur solange ein Erwachsener da ist", 22) + t(320, 318, "Abends ausstecken", 22)
STUFEN = "".join(
    box(36, 34 + 84 * i, 568, 68, 8) + nummer(70, 68 + 84 * i, str(i + 1)) + t(102, 62 + 84 * i, a, 21, "start") + t(102, 86 + 84 * i, b, 17, "start")
    for i, (a, b) in enumerate((("Das richtige Netzteil", "Mean Well NGE12E05-USB, ungeöffnet"), ("Fachkundige Prüfung", "Nachtlicht für die Steckdose, IEC 60598-2-12"), ("Alle Prüfungen bestanden", "Wärme, Fall, Dauerlauf, Rückseite"), ("Endgültige Software", "sicher gekoppelt, mit Plan und Fehlerabschaltung")))
)

VERBINDEN = (
    icon("handy", 26, 96, 2.1) + t(102, 246, "Eltern-App", 20) + line("M182 150H232", 4, True) + '<g transform="translate(232 72) scale(.3)"><use href="#shell-closed"/></g>' + t(322, 246, "Cassetto", 20)
    + line("M424 132H480", 4, True) + line("M424 170H480", 3, True).replace("<path", '<path stroke-dasharray="7 6"') + _kugel(548, 150, 58) + t(548, 246, "Nachtlicht", 20) + t(452, 118, "WLAN", 15) + t(452, 194, "Bluetooth", 15)
    + t(320, 318, "Geplant, noch nicht programmiert", 24)
)
