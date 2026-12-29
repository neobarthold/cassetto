"""Inhalt der Bauanleitung für Gehäuse B. `anleitung_buendeln.py` macht daraus die Seite.

alt(id, …)  übernimmt eine Seite aus grundlage.html, `tausch` ersetzt Text darin.
neu(id, …)  ist eine eigene Seite. Bilder kommen aus bilder.json oder sind hier gezeichnet.

`bilder` gehört Punkt für Punkt zu den Aufgaben: (Zeichnung, Bildtext), eine Zahl für das Bild
eines früheren Punkts, sonst None für das Bild davor. Die Seite zeigt immer das Bild zum
nächsten offenen Punkt.
"""

import html
import itertools
import re
from pathlib import Path

FONT = 'font-family="Arial, Helvetica, sans-serif" font-weight="700" stroke="none" fill="#111"'
FONT_ALT = 'font-family="Arial, Helvetica, sans-serif" font-weight="700" font-size="18" text-anchor="start" stroke="none" fill="#111"'
DOCS = "../gehaeuse-b.html"
WIKI = "https://www.waveshare.com/wiki/UPS_HAT_(D)"


def neu(id, gruppe, titel, art="", bild="", text="", werkzeug=(), teile=(), punkte=(), hinweis="", warnung="", befehl=None, bilder=()):
    return dict(locals(), quelle="neu")


def alt(id, gruppe, von=None, titel=None, art=None, bild=None, teile=None, punkte=None, hinweis=None, warnung=None, tausch=(), dazu=(), bilder=(), werkzeug=None):
    return dict(locals(), quelle="alt")


def t(x, y, text, size=18, anchor="middle"):
    return f'<text x="{x}" y="{y}" {FONT} font-size="{size}" text-anchor="{anchor}">{text}</text>'


def tn(x, y, text, part, size=18, anchor="middle"):
    """Beschriftung im Bild, die das Teil in der Teileliste öffnet."""
    return f'<a href="#teile" data-part="{part}" tabindex="-1">{t(x, y, text, size, anchor)}</a>'


def box(x, y, w, h, r=7, dash=False):
    extra = ' stroke-dasharray="7 6"' if dash else ""
    return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="white"{extra}/>'


def line(d, w=3, tip=False):
    end = ' marker-end="url(#arr)"' if tip else ""
    return f'<path d="{d}" fill="none" stroke-width="{w}"{end}/>'


def icon(name, x, y, k):
    return f'<g transform="translate({x} {y}) scale({k})" stroke-width="2.1">{{{{icon:{name}}}}}</g>'


def szene(name, x=0, y=0, k=1):
    return f'<g transform="translate({x} {y}) scale({k})">{{{{szene:{name}}}}}</g>'


def nummer(x, y, text):
    return (
        f'<circle cx="{x}" cy="{y}" r="16" fill="#111" stroke="none"/><text x="{x}" y="{y + 6}" '
        f'{FONT.replace("#111", "#fff")} font-size="17" text-anchor="middle">{text}</text>'
    )


ERSTE = (Path(__file__).resolve().parent / "grundlage.html").read_text(encoding="utf-8")
ZAEHLER = itertools.count(1)


def altbild(id, *tausch):
    """Zeichnung aus der ersten Anleitung ohne ihren Rahmen."""
    art = re.search(rf'<article[^>]*? id="{id}".*?<svg class="drawing"[^>]*>(.*?)</svg>(?:<figcaption|</figure>)', ERSTE, re.S).group(1)
    for before, after in tausch:
        assert art.count(before) == 1, (id, art.count(before), before)
        art = art.replace(before, after)
    return art


def fokus(art, felder, dazu=""):
    """Blendet alles außerhalb der Felder ab: (x, y, Breite, Höhe) oder Ecken eines Vielecks als Text."""
    n = next(ZAEHLER)
    holes = "".join(
        f'<polygon points="{f}" fill="#000"/>' if isinstance(f, str)
        else '<rect x="{}" y="{}" width="{}" height="{}" rx="8" fill="#000"/>'.format(*f)
        for f in felder
    )
    return (
        f'{art}<mask id="fokus{n}" maskUnits="userSpaceOnUse" x="0" y="0" width="640" height="410">'
        f'<rect width="640" height="410" fill="#fff"/><g stroke="none">{holes}</g></mask>'
        f'<rect width="640" height="410" fill="#fff" fill-opacity=".86" stroke="none" mask="url(#fokus{n})"/>{dazu}'
    )


def kreuz(x, y, r=20):
    k = r * 0.38
    return f'<circle cx="{x}" cy="{y}" r="{r}" fill="white"/>' + line(f"M{x - k} {y - k}L{x + k} {y + k}M{x + k} {y - k}L{x - k} {y + k}", 4)


def haken(x, y, r=20):
    return f'<circle cx="{x}" cy="{y}" r="{r}" fill="white"/>' + line(f"M{x - r * .45} {y}L{x - r * .1} {y + r * .38}L{x + r * .5} {y - r * .42}", 4)


def messer(x, y, text, r=19):
    """Messgerät als Schaltzeichen."""
    return f'<circle cx="{x}" cy="{y}" r="{r}" fill="white"/>' + t(x, y + 7, text, 20)


def mass(x0, y0, x1, y1, text, dx=0, dy=-10, anchor="middle"):
    """Maßlinie mit Text."""
    ends = line(f"M{x0} {y0 - 8}V{y0 + 8}M{x1} {y1 - 8}V{y1 + 8}", 1.6) if y0 == y1 else line(f"M{x0 - 8} {y0}H{x0 + 8}M{x1 - 8} {y1}H{x1 + 8}", 1.6)
    return line(f"M{x0} {y0}L{x1} {y1}", 1.6) + ends + t((x0 + x1) / 2 + dx, (y0 + y1) / 2 + dy, text, 18, anchor)


def zelle(x, y, w=150, h=52, voll=None):
    """Liegende Rundzelle, `voll` füllt sie von links."""
    out = box(x, y, w, h, 9) + f'<rect x="{x + w}" y="{y + h * .3}" width="7" height="{h * .4}" fill="white"/>'
    if voll is not None:
        out += f'<rect x="{x + 6}" y="{y + 6}" width="{(w - 12) * voll:.0f}" height="{h - 12}" rx="4" fill="#111" stroke="none"/>'
    return out


# ---------------------------------------------------------------- eigene Zeichnungen

BILD_START = (
    szene("liegend")
    + szene("aufrecht")
    + line("M338 252Q352 216 372 200", 3.6, True)
    + t(168, 60, "Am Tag", 21)
    + t(494, 30, "Zum Einschlafen", 21)
)

BILD_STROMLOS = (
    "".join(icon(name, 24 + 125 * i, 74, 1.22) for i, name in enumerate(("handy", "netzteil", "usv", "winkel", "Messen")))
    + "".join(nummer(68 + 125 * i, 44, str(i + 1)) for i in range(5))
    + "".join(line(f"M{118 + 125 * i} 106H{138 + 125 * i}", 3.4, True) for i in range(4))
    + "".join(t(68 + 125 * i, 176 + 22 * k, text, 15) for i, zeilen in enumerate((
        ("Herunterfahren",), ("Netzteil ziehen,", "Magnetkabel ab"), ("Schieber auf 0,", "innen OFF"), ("USB-A ziehen",), ("0 V messen",)
    )) for k, text in enumerate(zeilen))
    + box(60, 244, 520, 120, 12)
    + t(320, 294, "Ausstecken reicht nicht mehr.", 25)
    + t(320, 332, "Der Akku versorgt das Gerät weiter.", 20)
)


def _herunterfahren(zuletzt, text):
    """Zwei Handybilder und der letzte Handgriff."""
    weiss = FONT.replace("#111", "#fff")
    handy = "".join(
        box(x, 66, 172, 282, 18) + box(x + 10, 84, 152, 238, 5) + line(f"M{x + 72} 335H{x + 100}", 2.4) for x in (22, 236)
    )
    return (
        handy
        + t(44, 114, "Gerät", 20, "start")
        + line("M44 140H172M44 160H150M44 190H172M44 210H134", 2.4)
        + '<rect x="38" y="262" width="140" height="40" rx="10" fill="#111" stroke="none"/>'
        + f'<text x="108" y="288" {weiss} font-size="17" text-anchor="middle">Herunterfahren</text>'
        + haken(322, 142, 26)
        + t(322, 210, "Jetzt darf", 21)
        + t(322, 238, "der Strom", 21)
        + t(322, 266, "weg", 21)
        + "".join(line(f"M{x} 207H{x + 28}", 3.4, True) for x in (201, 415))
        + "".join(nummer(x, 36, n) for x, n in ((108, "1"), (322, "2"), (534, "3")))
        + zuletzt
        + t(108, 384, "Zweimal tippen", 19)
        + t(322, 384, "Meldung abwarten", 19)
        + t(534, 384, text, 19)
    )


AUS_PLATINE = _herunterfahren(icon("usv", 452, 148, 2.25), "Schalter OFF")
AUS_SCHIEBER = _herunterfahren(
    # wie auf dem Deckel von unten gesehen: I links, 0 rechts
    box(484, 176, 100, 62, 18)
    + box(495, 187, 78, 40, 10)
    + '<rect x="531" y="190" width="39" height="34" rx="7" fill="url(#hatch)"/>'
    + line("M466 190V224", 5)
    + '<circle cx="606" cy="207" r="14" fill="white" stroke-width="5"/>'
    + line("M500 268H570", 3.6, True),
    "Schieber auf 0",
)


BILD_MASSE = (
    # Hebel von der Seite und von oben
    t(160, 30, "Schalterhebel", 20)
    + box(36, 172, 108, 44, 4) + line("M20 216H160", 4)
    + '<rect x="78" y="96" width="24" height="76" fill="url(#hatch)"/>'
    + mass(126, 96, 126, 172, "6,6", 24, 6)
    + t(90, 246, "von der Seite", 16)
    + box(184, 126, 122, 62, 6)
    + '<rect x="196" y="142" width="38" height="30" fill="url(#hatch)"/>'
    + box(234, 142, 38, 30, 0, True)
    + mass(196, 110, 234, 110, "3")
    + mass(290, 142, 290, 172, "2,4", 34, 6)
    + line("M215 204H250", 3, True) + t(233, 228, "Weg 3", 16)
    + t(245, 254, "von oben", 16)
    + line("M20 274H620", 1.4)
    # Platine des Lagesensors, Lautsprecherbox
    + t(490, 30, "Lagesensor", 20)
    + box(430, 82, 132, 132, 8)
    + "".join(f'<circle cx="{x}" cy="100" r="10" fill="white"/>' for x in (448, 544))
    + mass(448, 66, 544, 66, "16")
    + mass(430, 240, 562, 240, "22", 0, -8)
    + mass(590, 82, 590, 214, "22", 22, 6)
    + t(112, 350, "Lautsprecherbox", 20)
    + t(112, 374, "Ecken frei, 9 × 9", 16)
    + '<path d="M231 312H361V327H376V369H361V384H231V369H216V327H231Z" fill="white"/><circle cx="262" cy="348" r="28" fill="white"/><circle cx="262" cy="348" r="12" fill="url(#hatch)"/><circle cx="330" cy="348" r="28" fill="white"/>'
    + mass(216, 304, 376, 304, "99,5 bis 101", 0, -7)
    + box(430, 312, 34, 72, 2)
    + mass(430, 304, 464, 304, "20,5 bis 22", 0, -13) + t(447, 404, "mit Membran bis 22,5", 15) + mass(492, 312, 492, 384, "44 bis 46,5", 52, 6)
)


def _strom():
    out = []
    for x, y, w, h, a, b in [
        (16, 40, 128, 76, "Netzteil", "5,1 V · 3 A"),
        (186, 40, 128, 76, "Schutz 1", "am Netzteil"),
        (356, 40, 122, 76, "Magnet", "Kabel ↔ Gerät"),
        (356, 168, 122, 76, "Schutz 2", "im Gerät"),
        (166, 158, 148, 96, "Akkuplatine", "2 × 21700"),
        (186, 306, 108, 76, "Sicherung", "H1 · USB-A"),
        (356, 288, 122, 50, "Display · J1", ""),
        (356, 350, 122, 50, "Pi · 2 / 6", ""),
    ]:
        out.append(box(x, y, w, h, 7, a.startswith("Schutz")))
        out.append(t(x + w / 2, y + (h / 2 - 3 if b else h / 2 + 6), a, 18))
        if b:
            out.append(t(x + w / 2, y + h / 2 + 21, b, 13.5))
    out += [
        line("M144 78H184", 3.4, True),
        line("M314 78H354", 3.4, True),
        line("M417 116V166", 3.4, True),
        line("M356 206H316", 3.4, True),
        line("M240 254V304", 3.4, True),
        line("M294 344H324V313H354", 3.4, True),
        line("M324 344V375H354", 3.4, True),
        t(560, 74, "außen", 18),
        t(560, 212, "innen", 18),
        t(560, 340, "≤ 1,90 A", 22),
        t(560, 364, "zum Start", 14),
        line("M500 142H626", 1.4),
        t(84, 212, "H1 = 5 V aus", 14),
        t(84, 230, "dem Akku", 14),
    ]
    return "".join(out)


BILD_ABZWEIG = (
    box(20, 120, 118, 150, 12)
    + t(79, 174, "H1", 24)
    + t(79, 202, "USB-A", 17)
    + t(55, 240, "−", 22)
    + t(103, 240, "+", 22)
    + line("M103 252V317H168")
    + box(168, 296, 86, 42, 6)
    + line("M168 317H254", 2)
    + t(211, 364, "Sicherung", 15)
    + line("M254 317H292V100H421M55 252V384H352V152H421M292 258H421M352 308H421")
    + line("M343 258h18", 9).replace("<path", '<path stroke="white"')
    + line("M343 258Q352 243 361 258", 9).replace("<path", '<path stroke="white"')
    + line("M343 258Q352 243 361 258")
    + '<circle cx="292" cy="258" r="5" fill="#111"/><circle cx="352" cy="308" r="5" fill="#111"/>'
    + box(421, 62, 185, 120)
    + box(421, 229, 185, 107)
    + t(512, 44, "Display · J1", 21)
    + t(514, 374, "Adapter", 21)
    + t(511, 108, "+5 V", 19)
    + t(512, 160, "GND", 19)
    + t(512, 265, "2 · +5 V", 19)
    + t(512, 314, "6 · GND", 19)
)

BILD_EINGANG = (
    szene("usv")
    + icon("Messen", 456, 60, 2.5)
    + line("M299 264C310 420 640 400 612 142", 2.6)
    + t(530, 40, "V am USB-C-Eingang", 17)
    + t(170, 392, "kein Ladekabel · kein Pi", 17)
)

BILD_SCHUTZ = (
    box(24, 96, 252, 150, 10)
    + box(364, 96, 252, 150, 10)
    + t(150, 72, "Schutz 1 · am Netzteil", 19)
    + t(490, 72, "Schutz 2 · im Gerät", 19)
    + icon("schutz", 98, 122, 1.45)
    + icon("schutz", 438, 122, 1.45)
    + line("M276 171H362", 3.6, True)
    + t(319, 156, "Magnet", 14)
    + t(150, 278, "schaltet bei Kurzschluss", 16)
    + t(150, 299, "am freien Kabel ab", 16)
    + t(490, 278, "sperrt Strom aus dem Akku", 16)
    + t(490, 299, "an die Magnetkontakte", 16)
    + t(320, 362, "Schaltung fehlt noch. Nicht bestellen.", 21)
)

BILD_FOTO = icon("Foto", 14, 40, 2.3) + szene("kabelplan", 128, 34, 0.86) + (
    line("M196 72V36H240M576 36H620V72M196 348V384H240M576 384H620V348", 4)
)

BILD_POWER = (
    szene("usv", 0, 60, 0.86)
    + line("M150 372V340", 3.8, True)
    + t(150, 396, "Schalter ON", 18)
    + line("M368 196H414", 3.8, True)
    + icon("Messen", 424, 84, 2.6)
    + t(516, 60, "4,75–5,25 V am Pi", 18)
    + t(516, 262, "≤ 1,75 A ohne Licht", 18)
    + t(516, 316, "Magnetkabel bleibt ab", 16)
)

BILD_RUECK = szene("buchse") + (
    icon("Messen", 40, 108, 2.6)
    + line("M212 198C224 340 380 330 434 232", 2.6)
    + t(140, 78, "&lt; 50 mV nach 1 s", 19)
    + t(110, 290, "ohne Ladekabel", 16)
)

BILD_LAGEN = (
    szene("seite")
    + szene("seite_ruecken")
    + line("M22 361H308M412 361H598", 2)
    + line("M588 80Q614 114 614 172", 3.2, True)
    + t(166, 60, "Liegend", 22)
    + t(504, 60, "Rücken", 22)
    + t(166, 394, "kippt seitlich ab 38°", 17)
    + t(504, 394, "kippt zum Deckel ab 25°", 17)
)

# ---------------------------------------------------------------- Zeichnungen zu einzelnen Schritten

STROM = _strom()

METALL = (
    zelle(96, 150, 330, 92)
    + t(150, 206, "−", 34) + t(392, 206, "+", 34)
    + line("M92 262C60 350 470 372 440 214", 9)
    + kreuz(530, 190, 40)
    + t(262, 96, "Akkuzelle", 22)
    + t(262, 384, "Schlüssel, Schraube, Drahtrest", 18)
)

DOSE = (
    box(150, 170, 340, 170, 14) + box(132, 120, 376, 54, 12)
    + line("M296 120V104H344V120", 3)
    + t(320, 236, "Magnete · Zellen", 22) + t(320, 270, "Knopfzelle · Schrauben", 22)
    + t(320, 76, "Dose zu, außer Reichweite", 22) + haken(520, 330, 26)
)

NUR_H1 = (
    box(190, 100, 290, 190, 10) + t(335, 206, "Pi", 34)
    + box(230, 284, 54, 26, 4) + t(257, 342, "Micro-USB", 18) + kreuz(257, 378, 20)
    + "".join(f'<circle cx="{214 + 13 * i}" cy="{y}" r="4" fill="#111"/>' for i in range(20) for y in (118, 132))
    + box(20, 86, 110, 80, 8) + t(75, 122, "H1", 24) + t(75, 146, "Akkuplatine", 14)
    + line("M130 125H188", 4, True) + haken(75, 204, 20)
)

NETZKABEL = (
    icon("netzteil", 20, 92, 2.2) + t(100, 76, "Netzteil bleibt zu", 18)
    + line("M178 156H236", 4) + box(238, 116, 130, 80, 8, True) + t(303, 152, "Schutz 1", 20) + t(303, 176, "am Netzteil", 14)
    + line("M368 156H470", 4) + line("M470 156C500 156 500 126 530 126H580M470 156C500 156 500 186 530 186H580", 3)
    + '<circle cx="584" cy="126" r="5" fill="#111"/><circle cx="584" cy="186" r="5" fill="#111"/>'
    + t(560, 108, "+", 24) + t(560, 218, "−", 24)
    + line("M206 238V172", 3, True) + t(206, 264, "Kabel hier auftrennen", 19)
    + t(320, 340, "5-V-Seite. Nie das Netzteil öffnen.", 21)
)


def _kontakte(x, y, dreh=False):
    a, b = ("−", "+") if dreh else ("+", "−")
    return (
        f'<rect x="{x}" y="{y}" width="150" height="74" rx="37" fill="white"/>'
        f'<circle cx="{x + 48}" cy="{y + 37}" r="15" fill="white"/><circle cx="{x + 102}" cy="{y + 37}" r="15" fill="white"/>'
        + t(x + 48, y + 45, a, 24) + t(x + 102, y + 45, b, 24)
    )


GEDREHT = (
    t(160, 50, "Richtig herum", 21) + _kontakte(85, 80) + _kontakte(85, 236)
    + line("M133 232V160M187 232V160", 2.4) + haken(160, 356, 24)
    + t(480, 50, "Um 180° gedreht", 21) + _kontakte(405, 80) + _kontakte(405, 236, True)
    + line("M405 190H555", 2.4).replace("/>", ' stroke-dasharray="7 7"/>') + t(480, 180, "darf nicht", 17) + t(480, 218, "leiten", 17)
    + line("M572 262C604 262 604 300 572 300", 3, True)
    + kreuz(480, 356, 24)
    + t(28, 122, "Gerät", 16, "start").replace('x="28"', 'x="14"') + t(14, 278, "Kabel", 16, "start")
)

ZWEI_ZELLEN = (
    zelle(40, 84, 240, 76) + t(160, 132, "Zelle 1", 22)
    + zelle(40, 236, 240, 76) + t(160, 284, "Zelle 2", 22)
    + line("M290 122H372M290 274H372", 2.4) + messer(394, 122, "V", 24) + messer(394, 274, "V", 24)
    + line("M424 122H500V178M424 274H500V218", 2.4) + t(500, 208, "gleich?", 24)
    + t(320, 376, "Nur einlegen, wenn beide Werte gleich sind", 18)
)

ABKLINGEN = (
    box(24, 44, 120, 46) + t(84, 74, "OFF", 20) + box(24, 100, 120, 46) + t(84, 130, "ON", 20)
    + t(84, 172, "Schalter", 16)
    + line("M200 340H616", 2.6, True) + line("M200 340V44", 2.6, True) + t(214, 40, "Spannung am Ladeeingang", 16, "start")
    + line("M220 90C236 250 262 312 330 322L596 328", 3.6)
    + line("M200 304H606", 1.6).replace("/>", ' stroke-dasharray="7 7"/>') + t(560, 292, "50 mV", 17)
    + "".join(line(f"M{x} 334V346", 2.6) + t(x, 370, text, 17) for x, text in ((220, "0"), (330, "1 s"), (450, "10 s"), (580, "60 s")))
    + line("M330 200V296", 3, True) + t(330, 186, "ab hier darunter", 17)
    + t(410, 398, "nach dem Abziehen", 15)
)


def widerstand(x, text, offen=False):
    """Messkreis: Spannung zwischen den beiden Leitungen, dazwischen der Widerstand."""
    out = line(f"M{x} 110H{x + 160}M{x} 290H{x + 160}", 2.8) + line(f"M{x + 122} 110V181M{x + 122} 219V290", 2.4) + messer(x + 122, 200, "V")
    if not offen:
        out += line(f"M{x + 46} 110V160M{x + 46} 240V290", 2.8) + box(x + 34, 160, 24, 80, 3)
    return out + t(x + (62 if offen else 80), 344, text, 19)


WIDERSTAENDE = (
    widerstand(24, "ohne", True) + widerstand(240, "mit 1 kΩ") + widerstand(456, "mit 100 Ω")
    + "".join(nummer(x, 60, n) for x, n in ((104, "1"), (320, "2"), (536, "3")))
    + t(20, 104, "+", 20).replace('x="20"', 'x="14"') + t(14, 297, "−", 20)
)

LAST_H1 = (
    zelle(40, 70, 130, 46, 0.35) + zelle(40, 126, 130, 46, 0.35) + t(105, 204, "halb leer", 18)
    + line("M182 120H236", 3.4, True) + box(238, 66, 160, 116) + t(318, 118, "Akkuplatine", 20) + t(318, 146, "Schalter ON", 15)
    + line("M398 98H470", 3.4, True) + t(434, 84, "H1", 16) + box(472, 66, 130, 62) + t(537, 104, "Last", 20)
    + line("M318 182V262", 2.6) + t(330, 226, "USB-C, kein Ladekabel", 17, "start") + messer(318, 284, "V", 22)
    + t(320, 362, "Dieselbe Messung noch einmal", 19)
)

SCHUTZ_2 = (
    box(20, 120, 140, 110) + t(90, 170, "Magnet-", 19) + t(90, 194, "buchse", 19)
    + box(248, 100, 150, 150, 8, True) + t(323, 170, "Schutz 2", 21) + t(268, 146, "IN", 16, "start") + t(378, 146, "OUT", 16, "end")
    + box(486, 120, 136, 110) + t(554, 170, "Akku-", 19) + t(554, 194, "platine", 19)
    + line("M160 141H246", 3.6, True) + line("M398 141H484", 3.6, True) + line("M160 212H246M398 212H484", 3)
    + '<circle cx="204" cy="141" r="5" fill="#111"/>' + line("M204 141V262M204 330V356", 2.6) + box(192, 262, 24, 68, 3)
    + t(230, 302, "1 kΩ", 19, "start") + line("M184 356H224M191 364H217M198 372H210", 2.6) + t(234, 370, "Masse", 17, "start")
    + t(203, 100, "+", 22) + t(442, 122, "+", 22) + t(442, 240, "−", 22)
)

SCHUTZ_MASS = (
    box(226, 70, 188, 286, 6)
    + '<circle cx="253" cy="112" r="14" fill="white"/><circle cx="387" cy="112" r="14" fill="white"/>'
    + box(276, 176, 88, 84, 4) + t(320, 310, "Schutz 2", 19)
    + mass(226, 380, 414, 380, "21 mm", 108, 6, "start") + mass(196, 70, 196, 356, "32 mm", -40, 6)
    + mass(253, 48, 387, 48, "15 mm") + t(440, 118, "Ø 3,1 mm, isoliert", 18, "start") + t(440, 220, "höchstens 7 mm hoch", 18, "start")
)

LITZE = (
    '<circle cx="150" cy="180" r="100" fill="white"/><circle cx="108" cy="180" r="38" fill="white"/><circle cx="192" cy="180" r="38" fill="white"/>'
    '<circle cx="108" cy="180" r="21" fill="url(#hatch)"/><circle cx="192" cy="180" r="21" fill="url(#hatch)"/>'
    + mass(50, 312, 250, 312, "höchstens Ø 4 mm", 0, 34) + t(150, 58, "2 × 0,5 mm²", 20)
    + line("M350 330V220Q350 110 460 110H610", 17) + line("M350 330V220Q350 110 460 110H610", 11).replace("<path", '<path stroke="white"')
    + line("M460 220L385 145", 2, True) + '<circle cx="460" cy="220" r="4" fill="#111"/>' + t(476, 236, "Radius ab 8 mm", 19, "start")
)


def _lochraster():
    """Draufsicht im Raster 2,54 mm, dieselben Plätze wie der Adapter in modell3d-teile.js. (0, 0) ist hinten links."""
    k, x0, y0 = 7.6, 54, 84
    px, py = lambda x: round(x0 + k * x, 1), lambda y: round(y0 + k * (30 - y), 1)

    def rect(x, y, w, h, r=2, sw=2):
        return box(px(x - w / 2), py(y + h / 2), round(w * k, 1), round(h * k, 1), r).replace("/>", f' stroke-width="{sw}"/>')

    dot = lambda x, y, q, fill="#111": f'<circle cx="{px(x):.1f}" cy="{py(y):.1f}" r="{q}" fill="{fill}" stroke-width="1.4"/>'
    grid = "".join(dot(5.99 + 2.54 * i, 4.91 + 2.54 * j, 1.6, "#999").replace("/>", ' stroke="none"/>') for i in range(24) for j in range(8))
    head = rect(35.2, 26.5, 50.8, 5.08) + "".join(dot(11.07 + 2.54 * i, y, 3.6) for i in range(20) for y in (25.23, 27.77))
    pin1 = f'<circle cx="{px(11.07):.1f}" cy="{py(25.23):.1f}" r="8" fill="none" stroke-width="2.4"/>' + line(f"M{px(11.07) - 6:.0f} {py(25.23) + 6:.0f}L{px(5.6):.0f} {py(22):.0f}", 1.6)
    chip = "".join(rect(11.07 + 2.54 * i, y, 1.3, 1.8, 1, 1.4) for i in range(7) for y in (12.53, 20.15)) + rect(18.69, 16.34, 19, 6.4, 3)
    small = rect(29.6, 16.34, 2, 3.6, 2, 1.6) + "".join(
        line(f"M{px(31.39):.0f} {py(y):.1f}H{px(41.55):.0f}", 1.6) + rect(36.47, y, 6, 1.9, 5, 1.6) for y in (12.53, 15.07, 17.61, 20.15)
    )
    elko = rect(54.5, 16.34, 16, 10, 8) + line(f"M{px(60.9):.0f} {py(21.34):.0f}V{py(11.34):.0f}", 1.4)
    fuses = "".join(rect(x, 5.6, 22, 7, 3) + rect(x, 5.6, 19, 4.8, 10, 1.6) for x in (26.5, 54))
    plug = "".join(rect(x, 4.91, 2.5, 2.5, 1, 1.6) for x in (5.99, 8.53, 11.07)) + dot(5.99, 4.91, 4) + dot(11.07, 4.91, 4)
    return (
        box(x0, y0, 70 * k, 30 * k, 5) + grid + head + pin1 + chip + small + elko + fuses + plug
        + t(px(3.6), py(20.4), "Pin 1", 15) + t(px(18.69), py(15.6), "Treiber", 17) + t(px(53.2), py(15.6), "Elko", 17)
        + t(px(26.5), py(4.9), "2 A träge", 15) + t(px(54), py(4.9), "500 mA", 15) + t(px(7.4), py(7.4), "Display", 14)
        + t(320, 40, "Buchsenleiste 2 × 20 auf der Unterseite", 18) + line(f"M320 48V{py(29.2):.0f}", 1.6)
        + mass(x0, 338, px(70), 338, "70 mm", -150, 28) + mass(604, y0, 604, py(0), "30", 10, 6, "start")
        + t(px(70), 366, "Raster 2,54 mm, Plätze als Vorschlag", 16, "end")
    )


def leiste(voll, schraffiert, offen, legende):
    """40-poliger Stecker des Pi, Pin 1 unten links."""
    out = [box(30, 112, 580, 108, 6), t(604, 92, "USB / LAN →", 18, "end")]
    for pin in range(1, 41):
        x, y = 50 + 28.42 * ((pin - 1) // 2), 193 if pin % 2 else 142
        look = "#111" if pin in voll else "url(#hatch)" if pin in schraffiert else "white"
        w = 3.4 if pin in offen else 1.2 if look == "white" else 2
        out.append(f'<circle cx="{x:.1f}" cy="{y}" r="12.4" fill="{look}" stroke-width="{w}"/>')
        if pin in schraffiert:
            out.append(f'<circle cx="{x:.1f}" cy="{y}" r="8.6" fill="#fff" stroke="none"/>')
        out.append(t(round(x, 1), y + 4, str(pin), 11).replace('fill="#111"', 'fill="#fff"') if pin in voll else t(round(x, 1), y + 4, str(pin), 11))
    for i, (kind, text) in enumerate(legende):
        x, y = 150, 268 + 42 * i
        look = {"voll": "#111", "schraffiert": "url(#hatch)", "offen": "white"}[kind]
        out.append(f'<circle cx="{x}" cy="{y}" r="12.4" fill="{look}" stroke-width="{3.4 if kind == "offen" else 2}"/>' + t(x + 28, y + 6, text, 19, "start"))
    return "".join(out)


ERST_PRUEFEN = (
    box(24, 120, 180, 130) + t(114, 176, "Netzgerät", 21) + t(114, 204, "Strom begrenzt", 16)
    + line("M204 158H330M204 214H330", 3) + t(224, 146, "+", 22) + t(224, 240, "−", 22)
    + box(332, 120, 190, 130) + t(427, 192, "Adapter", 22)
    + kreuz(566, 184, 24) + t(566, 240, "HAT, Pi", 16) + messer(266, 158, "A", 16)
    + t(320, 330, "Danach wieder spannungsfrei", 20)
)

LICHT_AB = (
    box(40, 100, 190, 170) + t(135, 180, "Adapter", 22) + t(135, 206, "fertig", 16)
    + line("M230 140H300M230 170H300M230 200H300M230 230H300", 3)
    + line("M380 140H430M380 170H430M380 200H430M380 230H430", 3)
    + kreuz(340, 185, 28) + box(430, 100, 180, 76) + t(520, 145, "Treiber", 20) + box(430, 194, 180, 76) + t(520, 239, "LED-Streifen", 20)
    + t(320, 334, "Beide bleiben beim ersten Test ab", 20)
)

MESSPUNKTE = (
    BILD_ABZWEIG
    + '<circle cx="272" cy="317" r="17" fill="white"/>' + t(272, 324, "A", 19)
    + line("M398 258V264M398 302V308", 2.4) + messer(398, 283, "V", 17)
    + t(20, 56, "A: Strom hinter der Sicherung", 16, "start") + t(20, 82, "V: Spannung am Pi", 16, "start")
)

QUELLE = (
    box(20, 110, 170, 116) + t(105, 160, "Netzgerät", 21) + t(105, 188, "5 V, begrenzt", 16)
    + line("M190 142H300M190 196H300", 3.4) + messer(246, 142, "A", 17)
    + box(302, 110, 130, 116) + t(367, 162, "Abzweig", 20) + t(367, 188, "statt H1", 16)
    + line("M432 142H494", 3.4, True) + line("M432 196H494", 3.4, True)
    + box(496, 100, 126, 56) + t(559, 135, "Display", 19) + box(496, 176, 126, 56) + t(559, 211, "Pi", 19)
    + box(302, 292, 130, 68) + t(367, 332, "H1 · Akku", 18) + line("M367 290V228", 2.4).replace("/>", ' stroke-dasharray="7 7"/>') + kreuz(367, 260, 17)
    + t(105, 270, "höchstens 1,75 A", 18)
)

SENSORLOCH = (
    box(140, 90, 360, 200, 10)
    + '<circle cx="180" cy="134" r="18" fill="white"/><circle cx="460" cy="134" r="18" fill="white"/>' + box(268, 160, 104, 84, 5)
    + line("M180 134V60M460 134V60", 1.4) + mass(180, 60, 460, 60, "selbst messen") + t(320, 330, "Lagesensor", 21) + t(320, 362, "Das Modell rechnet mit 16 mm", 17)
)

OHNE_KNOPFZELLE = (
    box(60, 90, 270, 210, 10) + '<circle cx="195" cy="195" r="72" fill="white" stroke-dasharray="8 7"/>' + t(195, 190, "Fach", 20) + t(195, 214, "bleibt leer", 17)
    + t(195, 336, "Uhr DS3231", 20)
    + '<circle cx="490" cy="180" r="62" fill="url(#hatch)"/><circle cx="490" cy="180" r="42" fill="white"/>' + t(490, 187, "CR1220", 17)
    + kreuz(490, 288, 26) + t(490, 346, "Knopfzelle verschlossen weg", 15)
)

SCHRAUBENKOPF = (
    '<path d="M196 116H404V192H196Z" fill="white"/><path d="M250 192H350V330H250Z" fill="white"/>'
    + line("M250 222L350 206M250 248L350 232M250 274L350 258M250 300L350 284M250 326L350 310", 2)
    + mass(196, 84, 404, 84, "höchstens Ø 5,2 mm") + mass(440, 116, 440, 192, "höchstens 1,9 mm", 20, 6, "start")
    + t(320, 378, "M2,5 × 8", 21)
)

LADEWEG = [(6, 30, 482, 96), (398, 110, 38, 60), (156, 150, 332, 112)]
LADEMESSUNG = fokus(
    STROM.replace(t(560, 340, "≤ 1,90 A", 22), "").replace(t(560, 364, "zum Start", 14), ""),
    LADEWEG + [(346, 342, 142, 66)],
    messer(336, 206, "V", 17) + messer(334, 78, "A", 17) + line("M478 375H500", 2.4) + messer(518, 375, "V", 17)
    + t(560, 318, "4,75–5,25 V", 19) + t(560, 340, "an beiden V", 15),
)

LADESTAND = (
    "".join(zelle(40 + 200 * i, 130, 130, 70, v) for i, v in enumerate((0.25, 0.5, 0.8)))
    + line("M184 165H226", 3.4, True) + line("M384 165H426", 3.4, True)
    + line("M60 270H580", 2.6, True) + t(320, 306, "Zeit, die Musik läuft weiter", 19) + t(320, 86, "Der Ladestand steigt", 22)
)

VERLAUF = (
    line("M80 340H610", 2.6, True) + line("M80 340V50", 2.6, True) + t(92, 46, "Temperatur", 17, "start") + t(600, 370, "Zeit", 17, "end")
    + line("M80 126H600", 2).replace("/>", ' stroke-dasharray="8 7"/>') + t(596, 114, "Abbruch: 40 °C an Zelle oder Außenfläche", 16, "end")
    + line("M80 290C180 200 280 176 580 168", 3.4)
    + "".join(f'<circle cx="{x}" cy="{y}" r="5" fill="#111"/>' for x, y in ((80, 290), (130, 250), (180, 222), (230, 203), (280, 191), (330, 183), (380, 178)))
    + mass(180, 270, 230, 270, "alle 30 s", 36, 6, "start")
)

FUEHLER = szene("fuehler") + nummer(48, 36, "5") + t(74, 42, "Magnetbuchse", 16, "start") + nummer(236, 36, "6") + t(262, 42, "Magnetstecker", 16, "start") + nummer(48, 82, "7") + t(74, 88, "Raumluft", 16, "start")
STANDLAGEN = szene("lagen_2") + szene("lagen_2b")
KIPPEN = szene("lagen_4") + line("M182 66H240", 5, True) + t(120, 72, "≈ 2 N", 24) + t(120, 98, "rund 200 g", 17) + line("M452 74Q506 96 512 150", 3, True)

CHIP = altbild("chip")
# Eine Box an LP und LN, die rechte Hälfte der alten Zeichnung entfällt.
LAUT = altbild("laut", ("M485 118Q462 155 350 192V231M504 119V151Q504 186 416 197V231", ""))
LAUT = re.sub(r'<g transform="translate\(401 32\).*?</g>|<text x="(?:129|519)" y="163".*?</text>', "", LAUT) + t(420, 82, "eine Box, beide Kanäle", 20) + "".join(f'<circle cx="{170 + 15.6 * i:.0f}" cy="351" r="3" fill="#111"/>' for i in range(20)) + t(498, 357, "← 40 Stifte", 16, "start")
OHNE_PI = re.sub(r"<text[^>]*>(?:DISPLAY|USB / LAN →)</text>", "", altbild("dsi"))
zeile = lambda i, rechts=False: (388, 54 + 43 * i, 160, 42) if rechts else (84, 54 + 43 * i, 170, 42)


def _streifen(was):
    """Die drei Stücke des LED-Streifens in ihrer Lage im Sockel, von hinten gesehen."""
    out, k = [], 27
    def stueck(x, y, n, dx, dy):
        lang, breit = n * k, 46
        w, h = (lang, breit) if dx else (breit, lang)
        x0, y0 = min(x, x + dx * lang), min(y, y + dy * lang)
        out.append(box(x0 - (0 if dx else 23), y0 - (23 if dx else 0), w, h, 3))
        for i in range(n):
            cx, cy = x + dx * (i + .5) * k, y + dy * (i + .5) * k
            out.append(f'<rect x="{cx - 8:.1f}" y="{cy - 8:.1f}" width="16" height="16" rx="2" fill="#111" stroke="none"/>')
    stueck(66, 216, 3, 0, -1)
    stueck(104, 100, 16, 1, 0)
    stueck(574, 135, 3, 0, 1)
    out += [line("M66 128V106H98", 2.6, True), line("M540 100H574V129", 2.6, True)]
    if was == "lauf":
        return "".join(out) + line("M22 226V60H618V210", 4, True) + t(320, 262, "erst links hinauf, dann nach rechts,", 21) + t(320, 290, "zuletzt rechts hinab", 21) + t(320, 344, "Blick von hinten, von vorn ist es umgekehrt", 18)
    if was == "schnitt":
        out += [mass(104, 58, 536, 58, "16 LEDs · 111 mm"), mass(116, 135, 116, 216, "3 LEDs · 21 mm", 14, 6, "start"), mass(524, 135, 524, 216, "3 LEDs · 21 mm", -14, 6, "end")]
        out += [t(320, 300, "Nur an den Schnittmarken trennen,", 21), t(320, 328, "mitten durch die Kontakte", 21)]
    else:
        out += ['<circle cx="66" cy="262" r="13" fill="white"/>', line("M58 218V254M63.500 218V252M69 218V252M74.500 218V254", 2)]
        out += [t(96, 236, "IN", 22, "start"), t(96, 268, "Loch in der Rückwand", 18, "start")]
        out += [line("M66 276V318H330", 3, True), t(344, 325, "zum Steckadapter", 19, "start"), t(320, 376, "Blick von hinten auf den Lichtsockel", 18)]
    return "".join(out)


def _ecke():
    """Zwei Streifenstücke über Eck: außen bleibt außen."""
    zeichen = ("5V", "CI", "DI", "GND")
    out = [box(70, 218, 176, 176, 4), box(300, 26, 320, 176, 4)]
    out.append('<rect x="118" y="292" width="80" height="80" rx="6" fill="#111" stroke="none"/><rect x="400" y="74" width="80" height="80" rx="6" fill="#111" stroke="none"/>')
    for i, z in enumerate(zeichen):
        x, y = 92 + 44 * i, 48 + 44 * i
        out.append(f'<rect x="{x - 14}" y="222" width="28" height="22" rx="3" fill="url(#hatch)"/><rect x="304" y="{y - 14}" width="22" height="28" rx="3" fill="url(#hatch)"/>')
        out.append(line(f"M{x} 232V{y}H314", 3.4))
        out.append(t(x, 266, z, 15) + t(334, y + 6, z, 15, "start"))
    return "".join(out) + t(420, 262, "Gleiche Zeichen verbinden", 21) + t(420, 292, "Drähte kurz und isoliert", 18)


def _strahlen():
    """Schein auf dem Tisch rund um den Sockel."""
    out = [line("M40 352H600", 1.6)]
    out += [line(f"M{x0} {y0}L{x1} {y1}", 3) for x0, y0, x1, y1 in (
        (262, 368, 250, 388), (320, 374, 316, 396), (378, 368, 386, 388), (204, 360, 176, 376), (440, 358, 470, 374))]
    return "".join(out)


def _wandschein():
    return line("M150 30V372", 1.6) + "".join(line(d, 3) for d in ("M232 150L176 118", "M226 196H168", "M232 240L176 268")) + t(136, 24, "Wand", 18)


LICHTMESSUNG = fokus(STROM, [(176, 284, 312, 122), (496, 312, 134, 62)])

# Das Programm kommt unverändert aus licht.py, die Prüfung dazu steht in licht_pruefen.py.
_test = re.search(r'<div class="command">(?:(?!</div></article>).)*sudo dtparam spi=on.*?</pre></div>', ERSTE[ERSTE.index(' id="ledtest"'):], re.S)
ERSTER_TEST = _test.group(0)


def _befehl(text, kopf="Pi · SSH"):
    return (
        f'<div class="command"><div class="cmdhead">{kopf}<button class="copy" aria-live="polite">Kopieren</button></div>'
        f'<pre tabindex="0">{html.escape(text)}</pre></div>'
    )


# Ton prüfen: beide Kanäle laufen auf die eine Box an LP und LN
_adern = lambda x: line(f"M{x} 172V240M{x + 34} 172V240", 4)
MONO = (
    box(70, 60, 200, 112, 8) + t(170, 124, "Audio-HAT", 22)
    + t(120, 206, "LN", 18, "end") + t(196, 206, "LP", 18, "start") + _adern(136)
    + '<g transform="translate(62 240) scale(1.25)"><rect width="174" height="73" rx="9" fill="white"/><circle cx="49" cy="36" r="28" fill="white"/>'
    '<circle cx="49" cy="36" r="12" fill="url(#hatch)"/><circle cx="125" cy="36" r="28" fill="white"/><circle cx="125" cy="36" r="20" fill="white"/></g>'
    + t(470, 88, "links", 24) + t(470, 200, "rechts", 24)
    + line("M400 80H290", 3.8, True) + line("M400 192Q340 192 290 130", 3.8, True)
    + t(470, 300, "Beide Kanäle", 22) + t(470, 328, "aus einer Box", 22)
)
MONO_BEFEHL = _befehl(
    "sudo speaker-test -D plughw:wm8960soundcard -c 2 -t wav -l 1"
)


def tonprobe(gruppe):
    """Seite „Ton prüfen“ für beide Anleitungen."""
    return neu(
        "tonprobe", gruppe, "Ton prüfen", "Pflicht", MONO, werkzeug=("Terminal", "Prüfen"), teile=("03",),
        punkte=[
            "Am Cassetto leise stellen und die Wiedergabe anhalten. Am Mac mit <code>ssh cassetto@cassetto.local</code> anmelden.",
            "Den Block einfügen. Eine Stimme sagt „Front Left“, dann „Front Right“. Du musst beides hören.",
        ],
        hinweis="Die Box hängt nur an einem Kanal. Damit nichts fehlt, legt Cassetto ab Version 1.0.1 beide Kanäle von selbst zusammen. Fehlt eine der beiden Ansagen, in der Eltern-App unter „Gerät“ aktualisieren. Fehlt sie weiter, muss <code>amixer -c wm8960soundcard sget 'DAC Mono Mix'</code> „Mono“ zeigen, den Grund nennt sonst <code>systemctl status cassetto-audio.service</code>. Kommt „Device or resource busy“, zehn Sekunden warten und noch einmal versuchen.",
        befehl=MONO_BEFEHL,
    )


LICHTPROGRAMM = _befehl(
    "cat > licht.py <<'ENDE'\n" + (Path(__file__).resolve().parents[1] / "licht.py").read_text(encoding="utf-8") + "ENDE"
) + _befehl(
    "G=150\nsudo dtparam spi=on\nsudo udevadm settle\n"
    "for f in rot gruen blau; do sudo python3 licht.py farbe $f --grenze $G --dauer 3; done\n"
    "sudo python3 licht.py lauf blau --grenze $G --sekunden 6 --dauer 12\n"
    "sudo python3 licht.py puls rot --grenze $G --hell 40 --dauer 12\n"
    "sudo python3 licht.py wechsel rot orange violett --grenze $G --dauer 18\n"
    "sudo python3 licht.py regenbogen --grenze $G --dauer 15"
)

# Zusammen 280 s, der Lasttest daneben dauert 300 s.
LICHTLAST = _befehl(
    "G=150\nsudo dtparam spi=on\nsudo udevadm settle\n"
    "sudo python3 licht.py farbe rot --grenze $G --dauer 140\n"
    "sudo python3 licht.py regenbogen --grenze $G --dauer 140",
    "Zweites Fenster · Pi · SSH",
)

# Erst nach bestandenem Test dauerhaft: SPI an, Stromgrenze der App, Neustart.
LICHTAPP = _befehl(
    r"""G=150
sudo python3 - $G <<'ENDE' && sudo reboot
import os, re, subprocess, sys, tomllib
datei, grenze = "/etc/cassetto/cassetto.toml", int(sys.argv[1])
os.listdir(os.path.dirname(datei))
try:
    alt = open(datei).read()
except FileNotFoundError:
    alt = ""
neu = f"light_max_ma = {grenze}\n" + re.sub(r"(?m)^[ \t]*light_max_ma.*\n?", "", alt)
assert tomllib.loads(neu)["light_max_ma"] == grenze
subprocess.run(["raspi-config", "nonint", "do_spi", "0"], check=True, stdin=subprocess.DEVNULL)
with open(datei + ".neu", "w") as f:
    f.write(neu)
os.chmod(datei + ".neu", 0o644)
os.replace(datei + ".neu", datei)
print("gespeichert: light_max_ma =", grenze)
ENDE"""
) + _befehl("journalctl -u cassetto.service -b | grep SOCKELLICHT", "Nach dem Neustart · Pi · SSH")

# Volle Last für den Temperaturtest: läuft ohne Fenster weiter und endet spätestens nach zwölf Stunden von selbst.
# Die App schaltet das Display sonst nach zwei Minuten dunkel. Die Ausnahme liegt in /run und ist nach einem Neustart weg.
DAUERLAST = _befehl(
    "G=150\nD=/run/systemd/system/cassetto.service.d\nsudo mkdir -p $D\n"
    "printf '[Service]\\nEnvironment=CASSETTO_SLEEP_S=86400 CASSETTO_AUTO_PAUSE_S=0\\n' | sudo tee $D/waermetest.conf\n"
    "sudo systemctl daemon-reload\nsudo systemctl restart cassetto\n"
    "for b in /sys/class/backlight/*; do cat $b/max_brightness | sudo tee $b/brightness; done\n"
    "sudo dtparam spi=on\nsudo udevadm settle\n"
    "sudo systemd-run --collect --unit=waermelast -p RuntimeMaxSec=12h sh -c 'for i in 1 2 3 4; do yes >/dev/null & done; wait'\n"
    "sudo systemd-run --collect --unit=waermelicht -p RuntimeMaxSec=12h python3 $HOME/licht.py regenbogen --grenze $G",
    "Volle Last starten · Pi · SSH",
) + _befehl("date; systemctl is-active waermelast waermelicht\npaste /sys/class/backlight/*/brightness /sys/class/backlight/*/max_brightness\nvcgencmd get_throttled", "Alle 30 Minuten prüfen · Pi · SSH") + _befehl(
    "sudo systemctl stop waermelast waermelicht\n! systemctl is-active --quiet waermelast waermelicht \\\n  && sudo rm -f /run/systemd/system/cassetto.service.d/waermetest.conf \\\n"
    "  && sudo systemctl daemon-reload \\\n  && sudo systemctl restart cassetto \\\n  && echo wieder normal",
    "Nach dem Durchgang beenden · Pi · SSH",
)


def _lichtkarte(tippen, knopf="", schein=True):
    """Handy mit einer Karte aus dem Tab „Gerät“, daneben das Gerät."""
    schalter = lambda y, an: (
        f'<rect x="196" y="{y}" width="40" height="22" rx="11" fill="{"#111" if an else "white"}"/>'
        f'<circle cx="{225 if an else 207}" cy="{y + 11}" r="8" fill="white"/>'
    )
    farben = "".join(f'<circle cx="{58 + 32 * i}" cy="226" r="11" fill="{f}"/>' for i, f in enumerate(("white", "url(#hatch)", "white", "#111", "white", "white")))
    karte = (
        t(44, 104, "Sockellicht", 20, "start") + t(44, 142, "Von selbst", 16, "start") + schalter(125, True)
        + t(44, 184, "Eigenes Licht", 16, "start") + schalter(167, True) + farben
        + line("M44 270H236", 3) + '<circle cx="150" cy="270" r="9" fill="#111"/>'
    ) if tippen == "Sockellicht" else (
        t(44, 104, tippen, 20, "start") + line("M44 134H236M44 156H190M44 178H214", 2.4)
        + '<rect x="40" y="226" width="200" height="44" rx="10" fill="#111" stroke="none"/>'
        + f'<text x="140" y="254" {FONT.replace("#111", "#fff")} font-size="16" text-anchor="middle">{knopf}</text>'
    )
    return (
        box(26, 52, 228, 306, 20) + box(36, 72, 208, 256, 5) + line("M126 343H154", 2.4) + karte
        + line("M268 206H306", 3.6, True)
        + f'<g transform="translate(254 34) scale(.8)">{szene("ruecken", 0, 0, .84)}{_strahlen() if schein else ""}</g>'
    )


# ---------------------------------------------------------------- Teileliste
# Nummern 01–04 und 08–26 wie in der ersten Anleitung, sonst passen die übernommenen Seiten nicht.

TEILE_NEU = [
    # Nummer, Kategorie, Symbol, Name, Hinweis, Menge, Preis, Link
    ("05", "Gehäuse", "gehaeuse", "PETG-Filament", "Ca. 390 cm³ für D01 bis D12, dazu Teststück und Stützen · Streuscheibe D12 in Weiß oder Natur", "1×", None, DOCS + "#druck"),
    ("06", "Akku", "magnet", "EDAC MPF · Magnetbuchse", "MPF-VC0-102-2P00-A00 · 3 A · Gerät", "1×", 6.13, "https://de.rs-online.com/web/p/magnetische-steckverbinder/0882166/"),
    ("07", "Akku", "netzteil", "Raspberry Pi Netzteil SC0217", "5,1 V / 3 A · festes Kabel AWG18", "1×", 7.90, "https://www.berrybase.de/offizielles-raspberry-pi-usb-c-netzteil-5-1v-3-0a-eu-schwarz"),
    ("27", "Akku", "magnet", "EDAC MPM · Magnetstecker", "MPM-VC0-102-2R00-A00 · 3 A · Kabel", "1×", 6.53, "https://de.rs-online.com/web/p/magnetische-steckverbinder/0882170/"),
    ("28", "Akku", "usv", "Waveshare UPS HAT (D)", "Mit Haltern für zwei 21700-Zellen", "1×", 24.90, "https://www.berrybase.de/waveshare-ups-hat-d-fuer-raspberry-pi-i2c-ueberwachung-pogo-pin-type-c-ueberstromschutz-5v"),
    ("29", "Akku", "zelle", "BAK N21700CG-50 · Flat Top", "Neues, gleiches Paar · 5.000 mAh · 3,85 € je Zelle. Bis Ø 21,4 × 70,75 mm, vor dem Einlegen mit dem Halter der Akkuplatine vergleichen", "2×", 7.70, "https://www.berrybase.de/bak-n21700cg50-lithium-ionen-akku-21700-flat-top-ausfuehrung-5000mah-kapazitaet-15a-3-6v"),
    ("30", "Akku", "schutz", "Schutzschaltung TPS25947", "Schutz 1 mit TPS259474L, schaltet ab · Schutz 2 mit TPS259470L, sperrt rückwärts · Auslegung fehlt, noch nicht bestellen · dazu 1 Widerstand 1 kΩ, fest eingebaut", "2×", None, "https://www.ti.com/product/TPS25947"),
    ("31", "Akku", "winkel", "USB-C-Winkelstecker innen", "≤ 24 × 12 × 8 mm · Nachweis für 3 A verlangen", "1×", None, DOCS + "#teile"),
    ("32", "Akku", "winkel", "USB-A-Winkelstecker innen", "≤ 14 × 13 × 9 mm · Nachweis für 3 A verlangen", "1×", None, DOCS + "#teile"),
    ("33", "Akku", "sicherung", "Sicherung für H1 mit Halter", "2 A träge · 5 × 20 mm · Glasrohr nach IEC 60127-2 Blatt 3, zum Beispiel Schurter FST 0034.3120. Keramik nach Blatt 5 darf bei 4,2 A bis zu 30 Minuten brauchen · dazu ein eigener Halter, höchstens 10 mm hoch, der Halter 18 ist nur für das Licht · Eignung für Gleichstrom erfragen", "1×", None, "https://www.schurter.com/de/datasheet/typ_FST_5x20.pdf"),
    ("34", "Gehäuse", "mutter", "M3-Einpressmuttern", "ruthex RX-M3x5.7 · 100 Stück, 5 nutzen, davon eine fürs Teststück", "5×", 8.99, "https://www.ruthex.de/en/products/ruthex-gewindeeinsatz-m3-100-stuck-rx-m3x5-7-messing-gewindebuchsen"),
    ("35", "Gehäuse", "schraube", "Schraubensatz", "4 M3×8 Senkkopf · 8 M2,5×8, 4 M2,5×12, 2 M2,5×10 und 4 M2,5×6 mit Kopf rund Ø 4,7 × 1,55 mm (ISO 7380) · 4 M2×8 mit Kopf bis Ø 4,1 mm · 2 M2×8 extraflach, bis Ø 3,6 × 0,85 mm", "28×", None, DOCS + "#teile"),
    ("36", "Gehäuse", "pad", "Gummifüße Ø 6,4 × 1,9 mm", "Selbstklebend, transparent · 34 Stück, 8 nutzen", "8×", 3.40, "https://www.modulor.de/bumper-selbstklebende-elastikpuffer-rund.html"),
    ("37", "Gehäuse", "moos", "Moosgummi, Silikonband, Kleber", "Moosgummi, selbstklebend: 2 × 1 mm für den Deckel, rund 30 cm · 5 × 2 mm für die Box, 16 cm · Silikon 0,35 mm · 2K-Kleber", "1×", None, DOCS + "#teile"),
    ("38", "Gehäuse", "schraube", "Kleinteile", "Weißes, nicht leitendes Klebeband für die Lichtrinne · Isolierscheiben M2,5 · Isolierpad 1 mm · Kabelbinder · M2,5-Abstandshalter nur, falls der Audio-HAT wackelt", "1×", None, None),
]

# D-Nummern sind die gedruckten Teile. D01 entspricht der Datei 01-schale.3mf.
DRUCKTEILE = [
    # Nummer, Datei, Name, Hinweis, Menge
    ("D00", "00-probe", "Teststück", "Nur zum Probieren, gehört nicht ins Gerät", "1×"),
    ("D01", "01-schale", "Schale", "Großes Gehäuseteil · 30 % Gyroid · mit Stützen", "1×"),
    ("D02", "02-deckel", "Deckel", "Schließt die Unterseite · 30 % Gyroid", "1×"),
    ("D03", "03-displayrahmen", "Displayrahmen", "Drückt das Display von innen ans Fenster", "1×"),
    ("D04", "04-akkuschlitten", "Akkuschlitten", "Trägt die Akkuplatine in den Schienen der Rückwand", "1×"),
    ("D05", "05-fassung", "Fassung", "Hält die Magnetbuchse, außen in der Fase", "1×"),
    ("D06", "06-riegel", "Riegel", "Klemmt die Fassung von innen fest", "1×"),
    ("D07", "07-steckring", "Steckring", "Vorderseite des Magnetsteckers", "1×"),
    ("D08", "08-griff", "Griff", "Rückseite des Magnetsteckers, führt das Kabel", "1×"),
    ("D09", "09-boxhalter", "Boxhalter", "Hält die Lautsprecherbox hinter dem Gitter", "1×"),
    ("D10", "10-sockel", "Lichtsockel", "Sitzt hinten an der Schale, darin liegt der LED-Streifen · 30 % Gyroid", "1×"),
    ("D11", "11-schalter", "Schaltschieber", "Bringt den Schalter der Akkuplatine durch den Deckel nach außen", "1×"),
    ("D12", "12-streuscheibe", "Streuscheibe", "Macht aus 22 Punkten einen weichen Schein · 1 mm, Weiß oder Natur", "1×"),
]

# Kurznamen für die Nummern unter den Bildern
KURZ = {
    "01": "Pi", "02": "Display", "03": "Audio-HAT", "04": "microSD", "05": "PETG", "06": "Magnetbuchse",
    "07": "Netzteil", "08": "Lagesensor", "09": "LED-Streifen", "10": "Treiber", "11": "100 nF", "12": "470 µF",
    "13": "10 kΩ", "14": "100 Ω", "15": "Lochraster", "16": "Buchsenleiste", "17": "Stiftleiste",
    "18": "Sicherungshalter", "19": "Sicherung LED", "20": "Signallitze", "21": "Litze 0,5 mm²",
    "22": "Schrumpfschlauch", "23": "Klimasensor", "24": "Uhr", "25": "Knopfzelle", "26": "Abstandshalter",
    "27": "Magnetstecker", "28": "Akkuplatine", "29": "Zellen", "30": "Schutzschaltung", "31": "USB-C-Winkel",
    "32": "USB-A-Winkel", "33": "Sicherung H1", "34": "M3-Muttern", "35": "Schrauben", "36": "Pads",
    "37": "Dichtung, Kleber", "38": "Kleinteile",
}

# Begriffe im Text, die zur Teileliste führen, je Seite beim ersten Vorkommen. Mit True nur,
# wenn das Teil auch unter dem Bild steht, weil das Wort sonst etwas anderes meinen kann.
BEGRIFFE = [
    (r"Schale", "D01", False), (r"Deckel", "D02", False), (r"Rahmen", "D03", False), (r"Schlitten", "D04", False),
    (r"Schaltschieber|Schieber", "D11", False), (r"Riegel", "D06", False), (r"Griff", "D08", False), (r"Boxhalter", "D09", False), (r"Halter", "D09", True), (r"Lichtsockel|Sockel", "D10", False), (r"Streuscheibe", "D12", False),
    (r"USB-C-Winkel", "31", False), (r"USB-A-Winkel|USB-A-Stecker", "32", False), (r"Winkelstecker", "31", True),
    (r"MPF|Magnetbuchse", "06", False), (r"MPM|Magnetsteckers?", "27", False), (r"Netzteil", "07", False),
    (r"Akkuplatine", "28", False), (r"Zellen", "29", False), (r"Knopfzelle|CR1220", "25", False),
    (r"Schutz [12]|Schutzschaltung", "30", False), (r"Sicherungshalter", "18", False), (r"500 mA flink", "19", True),
    (r"Sicherung", "33", True), (r"M3-Einpressmuttern?|M3-Muttern", "34", False),
    (r"\d × M[\d,]+ × \d+(?: Senkkopf)?|durch M2,5 × 8", "35", True), (r"Pads", "36", True),
    (r"Moosgummi|Weiche Auflage|0,35-mm-Auflage|isolierendem Kleber", "37", False),
    (r"weißem Klebeband|Isolierscheiben|Isolierpad|Kabelbindern", "38", True), (r"IIS2DULPX|Lagesensor", "08", False),
    (r"SK9822|Streifen", "09", True), (r"DIP-14|Treiber", "10", True), (r"100 nF", "11", True),
    (r"470 µF|Elko", "12", False), (r"10 kΩ", "13", True), (r"100 Ω", "14", True), (r"Lochraster", "15", True),
    (r"Buchsenleiste", "16", True), (r"Drei Stifte|dreipoligen Stromanschluss", "17", True),
    (r"0,5 mm²", "21", True), (r"SHT45", "23", False), (r"DS3231|ADA5188", "24", False),
    (r"microSD-Karte|Zielkarte", "04", True), (r"Audio-HAT|Waveshare-HAT|HAT", "03", True),
    (r"Lautsprecherbox(?:en)?|Box", "03", True), (r"Display", "02", True), (r"Pi(?: 3)?", "01", True),
]

# Abweichungen der Teilekarten gegenüber grundlage.html: entfallene Nummern, Gruppe und Textstellen
TEILE_OHNE = ("05", "06", "07")
UMBAU = "Elektronik"
TEILE_TEXT = {
    "03": [("Im Set: zwei Lautsprecherboxen, 100 × 45 × 21 mm", "Im Set: zwei Lautsprecherboxen, 100 × 45 × 21 mm. Eine kommt in den Boxhalter D09, die zweite bleibt übrig")],
    "09": [("nur 2 nutzen", "22 nutzen, in Stücken zu 3, 16 und 3")],
    "12": [("Minus an Masse", "Ø 10 × 16 mm, liegend einbauen: Über dem Adapter sind nur 10 mm Platz. Besser passt der kleinere Elko der Lampe, 470 µF und 10 V, Ø 8 mm · Minus an Masse")],
    "18": [("LED-Zweig · DC-Eignung prüfen", "Für das Licht. Höchstens 10 mm hoch · DC-Eignung prüfen")],
    "19": [("500 mA flink · DC-Eignung prüfen", "500 mA flink für das Licht. Die 2 A im Satz sind auch flink und passen nicht für H1 · DC-Eignung prüfen")],
}
ORDNUNG = ["Grundgerät", "Druckteile", "Gehäuse", "Akku", "Elektronik", "Optional"]


def preise(summen, gesamt):
    """Filter der Teileliste mit ihrem Preis."""
    return [
        ("Alle", f"{gesamt} + Druck, Schrauben, Sonderteile"), ("Grundgerät", summen["Grundgerät"]), ("Druckteile", "12 Teile + Teststück"),
        ("Gehäuse", summen["Gehäuse"] + " + Druck, Schrauben"), ("Akku", summen["Akku"] + " + Sonderteile"), ("Elektronik", summen["Elektronik"]),
        ("Optional", "Extras nach Bedarf"),
    ]


# ---------------------------------------------------------------- Rahmen der Seite

START_LINKS = [
    ("#offen", "Offene Punkte"), ("#teile", "Teile prüfen"), ("#werkzeug", "Werkzeug prüfen"), ("#sicherheit", "Zuerst lesen: Sicherheit"),
    ("../bauanleitung/index.html", "Originalgehäuse ohne Akku"),
]
# Neuer Speicherstand, weil sich viele Schritte geändert haben. Aus dem alten kommen nur unveränderte Teile und Werkzeuge mit.
SPEICHER = (
    "const store='cassetto.aufbau.akku.v2';\n"
    "try{const alt=JSON.parse(localStorage.getItem('cassetto.aufbau.akku.v1'));"
    "if(alt&&alt.checked&&!localStorage.getItem(store))localStorage.setItem(store,JSON.stringify({last:'start',"
    "checked:Object.fromEntries(Object.entries(alt.checked).filter(([k])=>/^teilcheck-(?!12|18|19|29|30|33|35|36|37|38|W05)(W?\\d)/.test(k)))}))}catch{}"
)
TAUSCH_SEITE = [
    ("<title>Cassetto · Bauanleitung</title>", "<title>Cassetto · Bauanleitung mit Akku</title>"),
    ('<a class="long" href="#budget">Strombudget</a>', '<a class="long" href="#strom">Stromweg</a>'),
    ("const store='cassetto.aufbau.original.v2';", SPEICHER),
    # „Vorläufig“ endet nicht mit dem Häkchen, sondern erst, wenn die Seite geändert ist.
    ("&&!complete(p));", "&&(p.dataset.kind==='Vorläufig'||!complete(p)));"),
    ("a.textContent=p.dataset.title+' ↗';review", "a.textContent=p.dataset.title+(p.dataset.kind==='Vorläufig'?' · noch vorläufig':'')+' ↗';review"),
    ('<a href="../hardware-umbau.html">Zum Hardwareplan</a></noscript>', '<a href="../gehaeuse-b.html">Zum Gehäuse</a></noscript>'),
]
ENDE = (
    "Die Häkchen liegen nur in diesem Browser. Gehäuse B nach Mello von Emiel Janson, CC BY-NC-SA. "
    "Zeichnungen aus dem CAD-Modell berechnet, Elektronik vereinfacht. Entwurf vom 29.12.2026."
    '<a href="../gehaeuse-b.html">Modell und Druckdaten ↗</a><a href="../bauanleitung/index.html">Originalgehäuse '
    'ohne Akku ↗</a><a href="../hardware-umbau.html">Hardwareplan und Quellen ↗</a>'
)
# Vorläufige Seiten zählen am Ende immer als offen, siehe TAUSCH_SEITE.
PFLICHT = "['Pflicht','Stopp','Vorläufig'].includes(p.dataset.kind)"

# ---------------------------------------------------------------- Teileliste als Seitenleiste

STIL = """
.command pre{max-height:380px;overflow:auto}
#drawer{margin:0 0 0 auto;width:min(580px,100vw);max-width:none;height:100vh;height:100dvh;max-height:none;border:0;border-left:1.5px solid;border-radius:0;overscroll-behavior:contain}
#drawer[open]{animation:slide .18s ease-out}
@keyframes slide{from{transform:translateX(40px);opacity:0}}
@media(prefers-reduced-motion:reduce){#drawer[open]{animation:none}}
#drawer .toc-head{z-index:1}
#drawer-list{padding:0 22px calc(40px + env(safe-area-inset-bottom))}
#drawer .parts{grid-template-columns:1fr}
.part:focus{outline:none}
.part.lit{outline:3px solid #111;outline-offset:-1px;background:var(--soft);padding-left:12px;padding-right:12px;border-radius:6px}
.part.printed{grid-template-columns:28px 104px 1fr auto}
.part.printed svg{width:104px;height:75px}
.kit{display:flex;flex-wrap:wrap;align-items:baseline;gap:4px 16px;margin:34px 0 12px;font-size:25px;letter-spacing:-.03em}
.kit small{font-size:14px;font-weight:400;letter-spacing:0;color:#444}
.kit:first-child{margin-top:24px}
.gear b{font-size:16px;line-height:1.25}
.where{display:flex;flex-wrap:wrap;align-items:center;gap:4px 5px}
.part .where a{font:700 12px/1 var(--mono);padding:5px 6px;border:1px solid var(--line);border-radius:4px;text-decoration:none;color:#111}
.part .where a:after{content:none}
.part .where a:hover,.where a[aria-current]{background:#111;color:#fff!important}
.need{margin-top:10px}
.need a{background:var(--soft);border-color:var(--soft)}
.ref{text-decoration:underline dotted 1.5px;text-underline-offset:4px;cursor:pointer}
.ref:hover{background:#111;color:#fff;text-decoration:none;box-shadow:0 0 0 3px #111;border-radius:1px}
.numbers a{display:inline-flex;align-items:center;gap:7px;width:auto;height:33px;padding:0 12px;border-radius:17px;font:600 13px/1 Arial,Helvetica,sans-serif;text-transform:none;white-space:nowrap}
.numbers b{font:700 12px/1 var(--mono)}
svg a{cursor:pointer}
svg a:hover text{text-decoration:underline}
.steps{position:sticky;top:0}
.stage{background:#fff}
.pic p{min-height:2.9em;margin-top:10px;font-size:17px;line-height:1.4;font-weight:700;text-align:center;text-wrap:balance}
.flip{display:flex;align-items:center;justify-content:center;gap:16px;margin-top:4px}
.flip button{width:46px;height:38px;padding:0 0 3px;font-size:25px;line-height:1}
.flip output{font:700 12px/1.3 var(--mono);letter-spacing:.06em;text-transform:uppercase;min-width:10em;text-align:center}
.task:has(.shot){grid-template-columns:25px 1fr auto}
.shot{align-self:start;padding:6px 9px;font:700 12px/1.2 var(--mono);white-space:nowrap;border-width:1.3px}
.shot[aria-pressed=true]{background:#111;color:#fff}
.task.now:before{content:"";position:absolute;left:-15px;top:12px;bottom:12px;width:5px;border-radius:3px;background:#111}
.task.now:first-of-type:before{top:2px}
.todo{display:grid;grid-template-columns:1fr 1fr;gap:0 6%;align-items:start;padding-bottom:24px}
.todo .lead{grid-column:1/-1;max-width:none;margin:22px 0 0;font-size:19px;line-height:1.45;font-weight:400;letter-spacing:0}
.todo .kit{margin-bottom:14px;padding-bottom:12px;border-bottom:1.5px solid}
.todo .task{grid-template-columns:25px 1fr auto}
.goto{align-self:start;padding:6px 9px;font:700 12px/1.2 var(--mono);white-space:nowrap;border:1.3px solid;border-radius:6px;color:#111;text-decoration:none}
.goto:hover{background:#111;color:#fff}
@media(max-width:720px){.todo{grid-template-columns:1fr}}
#return{padding:10px 0;border-bottom:1px solid}
#return button{font-size:14px;padding:8px 14px}
@media(max-width:720px){#drawer-list{padding-left:17px;padding-right:17px}.part.printed{grid-template-columns:23px 74px 1fr auto}.part.printed svg{width:74px;height:54px}.numbers a{width:auto;height:31px;padding:0 10px;font-size:12px}
.steps{display:contents}.stage{margin:0 -17px;padding:11px 17px 9px;border-bottom:1px solid var(--line)}.stage .drawing{max-height:34vh}.pic p{font-size:15px;margin-top:5px;min-height:2.8em}.flip{margin-top:2px}.flip button{height:34px}.steps .numbers{margin:12px 0 4px}.task.now:before{left:-13px}}
@media(max-width:370px){.headlinks{gap:9px;font-size:12px}#open{padding:8px 7px;gap:6px}.brand{font-size:26px}}
@media(max-width:720px) and (min-height:600px){.stage{position:sticky;top:0;z-index:2}}
@media print{#return,.flip,.shot{display:none!important}.steps{position:static;display:block}.stage{display:grid;grid-template-columns:1fr 1fr;gap:8px;position:static;border:0}.pic[hidden]{display:block!important}.pic p{font-size:11px;min-height:0}.task.now:before{display:none}}
"""

SKRIPT = """const drawer=byId('drawer');
const lists=['partlist','toollist'].map(id=>({node:byId(id),home:byId(id).parentNode,after:byId(id).nextSibling}));
function putBack(){
 lists.forEach(({node,home,after})=>{
  if(node.parentNode!==home)home.insertBefore(node,after);
  node.querySelectorAll('.lit').forEach(p=>p.classList.remove('lit'));
 });
}
function closeParts(){if(drawer.open)drawer.close();putBack()}
// Teile und Werkzeug öffnen neben der Seite, damit sie nicht verloren geht.
function openParts(id,number){
 const {node,home}=lists.find(l=>l.node.id===id);
 putBack();
 if(current!==home){byId('drawer-title').textContent=node.dataset.title;byId('drawer-list').append(node);if(!drawer.open)drawer.showModal()}
 if(id==='partlist')filter('Alle');
 node.querySelectorAll('.where a').forEach(a=>a.toggleAttribute('aria-current',a.hash==='#'+current.id));
 if(!number){drawer.scrollTop=0;if(current===home)window.scrollTo(0,0);return}
 const part=byId('teil-'+number);
 part.classList.add('lit');part.tabIndex=-1;part.focus({preventScroll:true});
 part.scrollIntoView({block:'center'});
}
byId('drawer-close').onclick=closeParts;
drawer.addEventListener('close',closeParts);
drawer.addEventListener('click',e=>{
 const link=e.target.closest('.where a');
 if(link){e.preventDefault();closeParts();visit(link.hash.slice(1))}
 else if(e.target===drawer)closeParts();
});
dialog.addEventListener('click',e=>{if(e.target===dialog)dialog.close()});
document.querySelectorAll('[data-list]').forEach(a=>a.onclick=e=>{e.preventDefault();openParts(a.dataset.list)});
document.querySelectorAll('[data-part]').forEach(a=>a.addEventListener('click',e=>{e.preventDefault();openParts(a.dataset.part[0]==='W'?'toollist':'partlist',a.dataset.part)}));
// Bilder folgen den Häkchen: gezeigt wird das Bild zum nächsten offenen Punkt.
document.querySelectorAll('.steps').forEach(figure=>{
 const pics=[...figure.querySelectorAll('.pic')],page=figure.closest('article');
 const marks=[...page.querySelectorAll('.task')],shots=[...page.querySelectorAll('.shot')];
 const steps=pics.map(p=>p.dataset.steps.split(' ').map(Number));
 const back=figure.querySelector('.back'),on=figure.querySelector('.on');
 let shown=0;
 function pick(step){
  shown=steps.findIndex(list=>list.includes(step));
  pics.forEach((p,i)=>p.hidden=i!==shown);
  marks.forEach((m,i)=>m.classList.toggle('now',i===step));
  shots.forEach((b,i)=>b.setAttribute('aria-pressed',String(steps[shown].includes(i))));
  figure.querySelector('output').textContent='Bild '+(shown+1)+' von '+pics.length;
  back.disabled=!shown;on.disabled=shown===pics.length-1;
  figure.dataset.jetzt=step;figure.dispatchEvent(new Event('bild'));
 }
 function follow(){
  const open=marks.findIndex(m=>!m.querySelector('input').checked);
  pick(open<0?marks.length-1:open);
 }
 marks.forEach((m,i)=>m.querySelector('input').addEventListener('change',e=>e.target.checked?follow():pick(i)));
 shots.forEach((b,i)=>b.onclick=e=>{e.preventDefault();pick(i)});
 back.onclick=()=>pick(steps[shown-1][0]);
 on.onclick=()=>pick(steps[shown+1][0]);
 follow();
});
// Nach einem Sprung über Links oder Inhalt führt eine Leiste zur vorherigen Seite zurück.
let origin=null;
function remember(page){
 origin=page;byId('return').hidden=!page;
 if(page)byId('return').firstChild.textContent='↩ Weiter bei '+page.dataset.num+' · '+page.dataset.title;
}
byId('return').firstChild.onclick=()=>visit(origin.id);
window.addEventListener('hashchange',()=>{
 if(dialog.open)dialog.close();
 closeParts();
 const before=current;
 show(location.hash.slice(1)||'start');
 const jump=Math.abs(pages.indexOf(before)-index())>1;
 remember(jump&&current!==origin&&before.id!=='start'?before:null);
});
"""

# ---------------------------------------------------------------- Seiten

# Volle Rechenlast auf allen vier Kernen, fünf Minuten lang
LAST = ("vcgencmd get_throttled\n", "for i in 1 2 3 4; do timeout 300 yes >/dev/null &amp; done; wait\nvcgencmd get_throttled\n")

V, G, A, E, I, B, S, P = (
    "Vorbereiten", "Gehäuse", "Akku", "Elektronik", "Einbau", "Inbetriebnahme", "Software", "Prüfen",
)

# Was noch fehlt: Überschrift, Zusatz, Punkte aus Kennung, Titel, Text und Seite dazu.
OFFEN = [
    ("Vor dem großen Druck", "danach stehen die endgültigen Dateien fest", [
        ("probe", "Teststück D00 fertig prüfen", "Die Form passt beim ersten Testdruck. Noch offen: Grundfläche messen, Mutter einschmelzen, Glasauflage prüfen, D05 bis D08 drucken und anprobieren.", "probe"),
        ("hebel", "Schalterhebel der Akkuplatine messen", "Entscheidet über Deckel D02 und Schaltschieber D11. Gerechnet ist mit 3 mm Breite, 2,4 mm Dicke, 6,6 mm Länge und 3 mm Weg.", "druck"),
        ("streifen", "LED-Streifen messen", "Entscheidet über Lichtsockel D10. Gerechnet ist mit höchstens 12 mm Breite, 4 mm Höhe und 144 LEDs je Meter.", "licht"),
        ("ton", "Lautsprecherbox messen", "Entscheidet über Schale D01, Deckel D02 und Boxhalter D09. Gerechnet ist mit einer Box aus dem Set des Audio-HAT, 100 × 45 × 21 mm nach Händlerangaben. Es passen auch 99,5 bis 101 mm Länge, 44 bis 46,5 mm Höhe und 20,5 bis 22 mm Tiefe. Die Tiefe zweimal messen: ohne die Membranen und mit ihnen. Mit ihnen höchstens 22,5 mm, und keine steht mehr als 1 mm vor, auch nicht, wenn sie sich bewegt. Alle vier Ecken müssen ausgespart sein, mindestens 9 × 9 mm, denn durch eine davon läuft das Stromkabel des Displays. Die Ohren in den Ecken sind im Modell 2,6 mm dick und beginnen 11,4 mm hinter der Front. Das Kabel der Box muss im Gerät links oben herauskommen, weg vom Deckel. Sonst die Box um 180° drehen. Passt es auch dann nicht, hier stoppen. Beide Kabel brauchen rund 12 cm. Miss auch die zweite Box, sie ist der Ersatz.", "druck"),
        ("platine", "Lagesensor messen", "Entscheidet über Schale D01. Gerechnet ist mit einer Platine von 22 × 22 mm und 16 mm Lochabstand, so steht es in der Zeichnung des Herstellers.", "druck"),
    ]),
    ("Vor dem Magnetkabel", "danach lassen sich die Schutzschaltungen auslegen", [
        ("nachweis", "Nachweis für 3 A anfragen", "Beim Händler für beide Winkelstecker, vor der Bestellung. Die Schutzschaltung noch nicht bestellen.", "teile"),
        ("eingang", "Ladeeingang messen", "Alle Werte notieren. Bis dahin nie über den Magnetanschluss laden.", "eingang"),
    ]),
    ("In der Software", "noch nicht gebaut", [
        ("software", "Aufstellen erkennen", "Das Bild dreht sich noch nicht mit, und die Einschlafzeit startet noch nicht beim Aufstellen.", "lagen"),
    ]),
]

SEITEN = [
    neu(
        "start", V, "Cassetto mit Akku", bild=BILD_START,
        text="Mit Akku, Magnetkabel und zwei Standlagen.",
        hinweis="Entwurf vom 29.12.2026, neu mit der Lautsprecherbox aus dem Set des Audio-HAT. Die Passungen warten auf das Teststück, der Ladeanschluss auf eine Messung. Betroffene Seiten tragen das Zeichen „Vorläufig“. Baut stark auf <a target=\"_blank\" rel=\"noopener noreferrer\" href=\"https://github.com/emieljanson/mello\">Mello von Emiel Janson ↗</a> auf. Danke, Emiel!",
        warnung="Prototyp, bitte noch nicht nachbauen. Die Schutzschaltungen für den Akku fehlen noch. Nicht über den Magnetanschluss laden und nie unbeaufsichtigt betreiben.",
    ),
    neu(
        "offen", V, "Offene Punkte",
        text="Das Gerät ist noch nicht fertig erprobt. Diese Punkte fehlen, Stand 29.12.2026. Messwerte und Fotos sind im Projekt willkommen.",
        punkte=OFFEN,
    ),
    neu(
        "teile", V, "Teileübersicht",
        hinweis="Preise je Zeile für ganze Packungen: Grundgerät, Elektronik und Optional vom 25.12.2026, Akku und Gehäuse vom 21.12.2026. Versand und Werkzeug kommen hinzu. "
                "Hast du das erste Gerät schon gebaut, kannst du Pi, Display, Audio-HAT, Speicherkarte und Elektronik weiterverwenden.",
        warnung="Schutzschaltung noch nicht bestellen, ihre Auslegung folgt nach der Messung. Für beide Winkelstecker vor der Bestellung einen Nachweis für 3 A verlangen.",
    ),
    neu(
        "werkzeug", V, "Werkzeugübersicht",
        hinweis="Die Zahlen führen zu den Seiten, auf denen du das Werkzeug brauchst. Auf jeder Seite steht unter dem Bild, was du bereitlegst. Verbrauchsmaterial wie Kleber und Schrumpfschlauch findest du in der Teileübersicht.",
    ),
    neu(
        "sicherheit", V, "Sicher arbeiten", "Stopp", BILD_STROMLOS, werkzeug=("Stromlos", "Schutz"),
        punkte=[
            "Vor jeder Arbeit innen immer so: <b>1</b> herunterfahren wie auf der Seite „Eltern-App koppeln“ und warten, bis nichts mehr läuft. <b>2</b> Netzteil aus der Steckdose, dann das Magnetkabel ab. <b>3</b> Ist der Deckel zu: Schaltschieber auf 0, dann öffnen. Der Schalter der Akkuplatine muss auf OFF stehen. <b>4</b> USB-A-Stecker ziehen. <b>5</b> Am Steckadapter zwischen Plus und Masse messen: 0 V.",
            "Vor dem Löten zusätzlich den ganzen Schlitten mit den Zellen herausziehen und weglegen. Auch am Elko 0 V messen.",
            "Zellen, Zellhalter und Akkuplatine bleiben immer unter Spannung, auch bei OFF. Nie kurzschließen, drücken oder anbohren. Beschädigte Zellen nicht verwenden. Kein loses Metall und kein Werkzeug daneben.",
            "Nur Erwachsene. Kinder fernhalten. Magnete, Zellen, Knopfzelle und Schrauben nie offen liegen lassen. Schrauben zählen, bevor der Deckel zugeht.",
            "Micro-USB am Pi bleibt immer frei. Den Pi speist nur H1 der Akkuplatine.",
        ],
        warnung="Bei Wärme, Geruch, Verformung oder Zischen: Netzteil aus der Steckdose, Abstand halten, Gerät nur gefahrlos ins Freie bringen. Die Einspeisung über GPIO umgeht den Eingangsschutz des Pi.",
        bilder=[            (BILD_STROMLOS, "Ausschalten immer in dieser Reihenfolge."),
            (szene("sicherheit_2"), "Vor dem Löten den Schlitten mit den Zellen herausziehen."),
            (METALL, "Metall zwischen Plus und Minus einer Zelle macht einen Kurzschluss."),
            (DOSE, "Kleinteile sofort wegschließen."),
            (NUR_H1, "Strom kommt nur aus H1. Micro-USB bleibt leer."),
        ],
    ),
    neu(
        "strom", V, "So fließt der Strom", bild=_strom(), teile=("07", "27", "06", "30", "28", "33"),
        punkte=[
            "Das Netzteil lädt nur die Akkuplatine. Pi und Display hängen immer am Ausgang H1. Beim Ein- und Ausstecken soll das Gerät deshalb weiterlaufen.",
            "Zum Start gilt das bisherige Budget: höchstens 1,75 A ohne Licht und 1,90 A mit Licht, gemessen hinter der Sicherung. Das Licht selbst bekommt im Mittel höchstens 150 mA, bei hoher Grundlast 50 mA. Darauf achtet das Programm.",
            "Gleichzeitig laden und spielen braucht mehr Strom am Eingang. Magnetkontakte und Kabel sind auf 3 A begrenzt. Den nutzbaren Bereich erst messen, dann festlegen.",
        ],
        hinweis="Die gestrichelten Schutzschaltungen sind noch nicht ausgelegt. Schutz 1 bleibt auf jeden Fall nötig, weil die Kontakte am freien Kabel offen liegen.",
        bilder=[            (STROM, "Der ganze Stromweg vom Netzteil bis zum Pi."),
            (fokus(STROM, [(176, 284, 312, 122), (496, 312, 134, 62)]), "Hinter der Sicherung messen: höchstens 1,90 A mit Licht."),
            (fokus(STROM, LADEWEG), "Der Ladeweg. Auf der ganzen Strecke höchstens 3 A."),
        ],
    ),
    neu(
        "ueberblick", V, "Was wohin kommt", bild=szene("ueberblick"), teile=("D01", "D02", "D03", "D04", "D10", "01", "02", "03", "28"),
        punkte=[
            "<b>A</b> Schale aus einem Stück. Die Lautsprecherbox sitzt innen am Gitter, der Lichtsockel außen an der Rückwand. Auf dem Rücken steht das Gerät auf ihm.",
            "<b>B</b> Display im Rahmen. Beide kommen immer zusammen hinein.",
            "<b>C</b> Pi mit Audio-HAT und Steckadapter auf der Displayrückseite.",
            "<b>D</b> Akkuplatine mit zwei Zellen auf dem Schlitten.",
            "<b>E</b> Deckel mit vier Schrauben. Der Magnetanschluss bleibt beim Öffnen an der Schale.",
        ],
        hinweis=f'Zum Drehen und Auseinanderziehen: <a href="{DOCS}">3D-Modell öffnen ↗</a>',
        bilder=[            (szene("ueberblick_1"), "A · Schale D01 mit Lautsprecherbox und Lichtsockel D10."),
            (szene("ueberblick_2"), "B · Display im Displayrahmen D03."),
            (szene("ueberblick_3"), "C · Pi mit Audio-HAT und Steckadapter."),
            (szene("ueberblick_4"), "D · Akkuplatine auf dem Akkuschlitten D04."),
            (szene("ueberblick_5"), "E · Deckel D02 mit Schaltschieber D11."),
        ],
    ),
    # ---------------------------------------------------------------- Gehäuse
    neu(
        "probe", G, "Teststück drucken", "Pflicht", szene("probe"), werkzeug=("Aufmaß", "Prüfen"), teile=("D00", "D05", "D06", "D07", "D08", "05", "34", "37"),
        punkte=[
            "Teststück D00 in PETG drucken: 0,4-mm-Düse, 0,20-mm-Schichten, fünf Wände, massiv, ohne Stützen. Lage nicht ändern.",
            "Schräge und Löcher ansehen: glatt, rund und offen. Nach den Fotos vom 22.12.2026 passt beides. Grundfläche mit dem Messschieber messen, sie hat 39 × 54 mm.",
            "M3-Einpressmutter in den Dom schmelzen. Er darf nicht reißen, die Mutter sitzt gerade und bündig.",
            "Glasauflage mit einer 0,7-mm-Lehre und der 0,35-mm-Auflage prüfen.",
            "Fäden und Grate in der Vertiefung mit dem Cutter entfernen, vor allem in den Ecken. Dann D05, D06, D07 und D08 drucken und in der Fase anprobieren. Der Flansch soll ohne Gewalt sitzen, Spiel 0,25 mm je Seite.",
        ],
        hinweis="Passt etwas nicht, <code>fit</code> oder <code>pilot</code> in <code>b_druck.py</code> ändern und neu ausgeben. Erst danach die große Schale drucken.",
        bilder=[            (szene("probe_1"), "So liegt das Teststück D00 auf dem Druckbett."),
            None,
            (szene("probe_2"), "M3-Mutter mit dem Lötkolben in den Dom schmelzen."),
            (szene("probe_3"), "Lehre und weiche Auflage in die Vertiefung legen."),
            (szene("probe_4"), "Riegel D06 von innen, Fassung D05 von außen. Davor Steckring D07 und Griff D08."),
        ],
    ),
    neu(
        "druck", G, "Zwölf Teile drucken", "Vorläufig", szene("druck") + t(320, 398, "Displayseite auf dem Druckbett", 17), werkzeug=("Schutz", "Prüfen"), teile=("D01", "D02", "D03", "D04", "D05", "D06", "D07", "D08", "D09", "D10", "D11", "D12", "05"),
        punkte=[
            "Vor dem Druck am echten Teil messen und mit dem Bild vergleichen: den Schalterhebel der Akkuplatine für D02 und D11, die Platine des Lagesensors für D01, die Lautsprecherbox für D01, D02 und D09 und den LED-Streifen für D10. Bei der Box gilt der Bereich im Bild, die Tiefe ohne die Membranen gemessen, und alle vier Ecken sind ausgespart. Weicht etwas ab, noch nicht drucken, sondern die Maße in b_druck.py anpassen.",
            "Für alle Teile von Hand einstellen: 0,4-mm-Düse, 0,20-mm-Schichten, fünf Wände, je sechs Boden- und Deckschichten.",
            "Schale D01 mit der Displayseite nach unten drucken. Bauraum 160 × 165 × 97 mm plus Rand. 30 % Gyroid.",
            "Stützen außen unter dem hinteren Dach und innen unter der Magnetnische. Baumstützen mit 0,2 mm Abstand.",
            "Deckel D02 mit 30 % Gyroid, D03 bis D09 und D11 massiv, alle ohne Stützen. Boxhalter D09 steht dabei auf seinem Boden. Schaltschieber D11 gern in einer anderen Farbe, dann siehst du ihn im Fenster besser.",
            "Lichtsockel D10 mit der Rinne nach oben und 30 % Gyroid. Streuscheibe D12 in weißem oder naturfarbenem PETG, fünf Schichten sind genug. Beide ohne Stützen.",
            "Stützen restlos entfernen, 85 Gitterlöcher und beide Schienen freimachen, Kanten entgraten.",
        ],
        hinweis="D01 ist die Datei 01-schale.3mf, die übrigen Nummern entsprechend. Nimm die Dateien vom 29.12.2026 oder neuer, in ältere passt die Lautsprecherbox nicht. Unter dem Dach bleibt eine etwas rauere Fläche. Kein PLA in Akkunähe. Die endgültigen Dateien hängen vom Teststück und von deinen Maßen ab.",
        bilder=[            (BILD_MASSE, "Mit diesen Maßen ist gerechnet, alle in mm."),
            (szene("druck_1"), "Schale D01: Displayseite unten, Öffnung oben."),
            None,
            (szene("druck_2"), "Schnitt von der Seite. Die senkrechten Striche sind Stützen."),
            (szene("druck_3"), "Die übrigen Teile, je mit der flachen Seite nach unten."),
            (szene("druck_5"), "Lichtsockel D10 mit der Rinne nach oben, Streuscheibe D12 flach."),
            (szene("druck_4"), "Nach dem Entfernen der Stützen müssen Schienen und Löcher frei sein."),
        ],
    ),
    neu(
        "einsaetze", G, "Muttern und Gewinde", bild=szene("einsaetze"), werkzeug=("Löten", "Prüfen"), teile=("D01", "D02", "D04", "D05", "D08", "34"),
        punkte=[
            "Schale D01 mit der Öffnung nach oben auf eine weiche Unterlage stellen.",
            "Vier M3-Muttern mit dem Lötkolben gerade in die Eckdome schmelzen, bis sie bündig sitzen.",
            "Die zehn 2,0-mm-Löcher auf 2,05 mm aufbohren, nie durch die Außenwand. Die Tiefe vorher am Bohrer markieren: Schienen 10 mm, Arme 6,5 mm, Displayrahmen 5,5 mm, Boxhalter 7,5 mm.",
            "In dieselben zehn Löcher M2,5-Gewinde schneiden, genauso tief. Zu den zwei Löchern am Boxhalter geht es waagerecht durch die runden Mulden in den Platinenarmen. Dort Bohrer und Gewindebohrer in einen schmalen Handhalter spannen, ein Windeisen lässt sich nicht drehen.",
            "Die vier Löcher hinten außen auch auf 2,05 mm aufbohren und M2,5 schneiden, beides höchstens 9 mm tief. Das einzelne Loch daneben bleibt glatt.",
            "In Fassung D05 und Griff D08 die sechs 1,7-mm-Löcher auf M2 schneiden.",
            "Akkuschlitten D04 ohne Akku in die zwei Schienen an der Rückwand schieben. Er muss leicht laufen. Wieder herausziehen.",
            "Deckel D02 auflegen. Er liegt rundum bündig auf. Wieder abnehmen.",
        ],
        hinweis="Schrauben überall nur leicht von Hand anziehen. Gerissene Dome nicht weiterverwenden.",
        bilder=[
            (szene("einsaetze_1"), "Öffnung nach oben, das schräge Displayfenster nach unten."),
            (szene("einsaetze_1"), "Mutter aufsetzen, mit dem Lötkolben gerade hineindrücken."),
            (szene("einsaetze_2"), "Zehn Löcher aufbohren, eins nach dem anderen."),
            (szene("einsaetze_2"), "Danach in alle zehn ein Gewinde schneiden."),
            (szene("einsaetze_6"), "Vier Löcher für den Lichtsockel: erst bohren, dann das Gewinde."),
            (szene("einsaetze_3"), "Vier Löcher in der Fassung, zwei im Griff."),
            (szene("einsaetze_4"), "Hinein bis zum Anschlag, dann wieder heraus."),
            (szene("einsaetze_5"), "Nur probieren, noch nicht verschrauben."),
        ],
    ),
    neu(
        "magnet", G, "Magnetbuchse einsetzen", bild=szene("magnet") + tn(150, 224, "D06 innen", "D06", 17, "end") + tn(548, 330, "D05 außen", "D05", 17, "start"), werkzeug=("Schrauben", "Löten"), teile=("D01", "D05", "D06", "06", "21", "22", "35", "37"),
        punkte=[
            "Zwei Adern mit 0,5 mm², mindestens 100 mm lang, an die Lötpins der Magnetbuchse MPF löten. Kurz und mit wenig Hitze.",
            "Selbst festlegen, welche Ader Plus ist, und sie markieren. EDAC gibt keine Polung vor. Beide Lötstellen isolieren.",
            "MPF von hinten in Fassung D05 setzen. Den Flansch mit isolierendem Kleber sichern, die Kontakte bleiben frei.",
            "Fassung D05 von außen in die Nische stecken, die Adern zuerst.",
            "Beide Adern durch Riegel D06 führen und ihn von innen gegensetzen.",
            "Mit 4 × M2 × 8 verschrauben. Köpfe höchstens Ø 4,1 mm.",
            "Prüfen: Kontakte liegen bündig, nichts wackelt, außen ist keine Schraube zu sehen.",
        ],
        hinweis="Jetzt kommst du durch das leere Displayfenster gut an die vier Schrauben. Später nicht mehr.",
        bilder=[
            (szene("magnet_1"), "Eine Ader nach der anderen anlöten."),
            (szene("magnet_1"), "Plus markieren, dann beide Lötstellen überziehen."),
            (szene("magnet_2"), "Gerade hineinschieben, bis der Flansch aufliegt."),
            (szene("magnet_3"), "Erst die Adern durch die Wand, dann die Fassung."),
            (szene("magnet_3"), "Riegel und Fassung nehmen die Wand in die Mitte."),
            (szene("magnet_3"), "Von innen anziehen, immer die Schraube gegenüber."),
            (szene("magnet_4"), "So sieht es fertig von außen aus."),
        ],
    ),
    # ---------------------------------------------------------------- Akku
    neu(
        "akkuplatine", A, "Akkuplatine kennenlernen", bild=szene("usv", 60, 10, 1.15), werkzeug=("Messen", "Schutz", "Fühler"), teile=("28", "29"),
        punkte=[
            "<b>1</b> Schalter · <b>2</b> H1, 5 V Ausgang (USB-A) · <b>3</b> Ladeeingang (USB-C) · <b>4</b> BOOT. Diese Kante zeigt später zum Deckel.",
            "Zwei neue, gleiche Zellen messen. Beide brauchen dieselbe Spannung. Bei Abweichung zuerst nach Herstellerangabe angleichen.",
            "Die vier federnden Kontaktstifte isolieren, solange noch keine Zelle steckt. Sie bleiben unbenutzt.",
            "Schalter auf OFF, Schutzplatte abnehmen. Zellen nach dem Aufdruck im Halter einlegen, Polung vor dem Eindrücken zweimal prüfen. Schutzplatte wieder anschrauben.",
        ],
        hinweis=f'Erstes Laden und Einschalten nach dem <a target="_blank" rel="noopener noreferrer" href="{WIKI}">Handbuch von Waveshare ↗</a>, offen auf feuerfester Unterlage und nie unbeaufsichtigt. Die Platine gibt erst Strom ab, wenn sie einmal geladen oder BOOT gedrückt wurde. Bis zur Seite „Laden“ lädst du immer so: drei Fühler dran, Schalter OFF, USB-A ab, USB-C-Netzteil direkt an Anschluss 3, Lade-LED aus heißt voll.',
        warnung="Vor jedem direkten Laden drei Temperaturfühler isoliert aufkleben: einen auf jede Zelle, einen auf den Wandler. Wo sie sitzen, zeigt die Seite „Fühler anbringen“ mit 1, 2 und 3. Nur laden, solange beide Zellen zwischen 5 und unter 40 °C haben. Sofort das Netzteil ziehen bei 40 °C an einer Zelle, 70 °C am Wandler, schnellem Anstieg, Geruch oder wenn ein Fühler ausfällt.",
        bilder=[            (szene("usv", 60, 10, 1.15), "1 Schalter · 2 USB-A (H1) · 3 USB-C zum Laden · 4 BOOT."),
            (ZWEI_ZELLEN, "Beide Zellen einzeln messen."),
            (szene("akkuplatine_4"), "Die vier Kontaktstifte einzeln überziehen."),
            (szene("akkuplatine_3"), "Beide Zellen liegen zwischen Platine und Schutzplatte."),
        ],
    ),
    neu(
        "eingang", A, "Ladeeingang messen", "Stopp", BILD_EINGANG, werkzeug=("Messen", "Oszilloskop"), teile=("28", "29"),
        punkte=[
            "Akkuplatine mit vollen Zellen, ohne Ladekabel und ohne Pi. USB-C-Messadapter an den Ladeeingang (3) stecken und VBUS gegen Masse messen.",
            "Schalter OFF und ON messen. Danach durch den Messadapter kurz laden, mit den drei Fühlern von der Seite „Akkuplatine kennenlernen“. Abziehen und sofort sowie nach 1, 10 und 60 s messen.",
            "Zuerst hochohmig, dann mit 1 kΩ und zuletzt mit 100 Ω zwischen VBUS und Masse. Kurze Impulse mit dem Oszilloskop erfassen.",
            "Mit teilentladenen Zellen und mit Last an H1 wiederholen. Alle Werte notieren.",
        ],
        warnung="Ziel mit 1 kΩ: nach 1 s unter 50 mV. Mit 100 Ω: unter 0,5 mA, also ebenfalls unter 50 mV. Kein erneuter Anstieg. Ohne Widerstand nur notieren, die Kondensatoren halten die Spannung dann länger. Werte notieren und noch nicht weiterbauen. Sie entscheiden über Schutz 2. Nie ein Amperemeter direkt an die Kontakte legen.",
        bilder=[            (BILD_EINGANG, "Spannung am leeren USB-C-Eingang messen."),
            (ABKLINGEN, "So soll die Spannung mit 1 kΩ nach dem Abziehen fallen."),
            (WIDERSTAENDE, "Dreimal messen: ohne Widerstand, mit 1 kΩ, mit 100 Ω."),
            (LAST_H1, "Dasselbe mit halb leeren Zellen und Last an H1."),
        ],
    ),
    neu(
        "schutz", A, "Schutzschaltungen", "Vorläufig", BILD_SCHUTZ, werkzeug=("Löten", "Messen"), teile=("30",),
        punkte=[
            "<b>Schutz 1</b> sitzt nahe am Netzteil. Er muss unter 3 A abschalten und nach einem Fehler aus bleiben, deshalb die Ausführung TPS259474L. Er ist unabhängig von der Messung nötig.",
            "<b>Schutz 2</b> sitzt zwischen Magnetbuchse und Ladeeingang: IN an die Buchse, OUT an die Akkuplatine, 1 kΩ von IN nach Masse. Ob er bleibt, entscheidet die Messung. Der Widerstand bleibt in jedem Fall.",
            "Platz im Gerät: 21 × 32 × 7 mm, zwei isolierte Bohrungen Ø 3,1 mm im Abstand 15 mm.",
        ],
        warnung="Hier endet der gesicherte Teil. Schaltplan, Bauteilwerte und Platine sind noch nicht entwickelt. Bis dahin das Gerät nicht über den Magnetanschluss laden.",
        bilder=[            (fokus(BILD_SCHUTZ, [(14, 48, 272, 262)]), "Schutz 1 sitzt außen am Netzteil."),
            (SCHUTZ_2, "Schutz 2 sitzt im Gerät zwischen Magnetbuchse und Akkuplatine."),
            (SCHUTZ_MASS, "So viel Platz hat Schutz 2 im Gerät."),
        ],
    ),
    neu(
        "innenkabel", A, "Innenleitungen vorbereiten", "Vorläufig", szene("kabelplan"), werkzeug=("Löten", "Messen"), teile=("06", "21", "22", "30", "31", "32", "33"),
        punkte=[
            "<b>1</b> Magnetbuchse → Schutz 2: ca. 69 mm. <b>2</b> Schutz 2 → USB-C-Winkel: ca. 82 mm.",
            "<b>3</b> USB-A-Winkel → Sicherung am Steckadapter: rund 70 mm. In gerader Linie sind es 47 mm, der Rest ist Bogen und Zugabe, damit sich der Stecker noch ziehen lässt.",
            "Zu Leitung <b>1</b> und <b>2</b> etwas Zugabe zum Stecken rechnen. Zwei hochflexible Adern mit 0,5 mm², zusammen höchstens Ø 4 mm, Biegeradius ab 8 mm. Leitung <b>3</b> bekommt zusätzlich einen durchgehenden Schrumpfschlauch, damit höchstens Ø 4,8 mm.",
            "Beide Winkelstecker nachmessen und mit 3 A auf Erwärmung prüfen, bevor sie ins Gehäuse kommen.",
            "Leitung <b>1</b> und <b>2</b> einzeln durchmessen, bevor Schutz 2 dazwischenkommt: Plus und Minus haben je Durchgang, untereinander keinen. Durch Schutz 2 hindurch sagt ein Durchgangstest nichts, er sperrt ohne Strom.",
        ],
        hinweis="Blick in die offene Unterseite, die Front liegt unten. Rechts am Gerät ist hier links. Der USB-C-Stecker führt nur VBUS und Masse, die CC-Widerstände sitzen auf der Akkuplatine.",
        bilder=[            (szene("kabel_1"), "Leitung 1: Magnetbuchse bis Schutz 2. Leitung 2: Schutz 2 bis USB-C."),
            (szene("kabel_2"), "Leitung 3: USB-A bis Steckadapter."),
            (LITZE, "Links der Querschnitt, rechts der engste Bogen."),
            (szene("innenkabel_4"), "Größer dürfen die Winkelstecker nicht sein."),
            0,
        ],
    ),
    # ---------------------------------------------------------------- Elektronik
    alt("sd", E, tausch=[("Anschließend auswerfen und in den ausgeschalteten Pi stecken.", "Anschließend auswerfen und aufheben. In den Pi kommt sie auf der Seite „Pi aufsetzen“.")]),
    alt("adapter", E, tausch=[("Buchsenleiste 2 × 20 von unten", "Zuerst den Audio-HAT ansehen: Oben müssen zwei Reihen mit je 20 Stiften frei sein, die Klemmen sitzen wie im Bild auf der Seite „Ton und Adapter anschließen“. Sieht er anders aus, hier stoppen. Dann Buchsenleiste 2 × 20 von unten"),
        ("Keine Leiterbrücken zum HAT.", "Keine Leiterbrücken zum HAT. Kein Bauteil höher als 10 mm über der Platine. Vom Audio-HAT bis zur höchsten Stelle höchstens 22,5 mm, vor dem Einbau nachmessen. Nur der Stecker des Displays darf höher sein, bis 29 mm."),
        ("weder die Taste noch die Lautsprecherklemmen berühren.", "weder die Taste noch die Lautsprecherklemmen berühren. Stößt er an, nicht drücken: Lötspitzen an der Unterseite kürzen und mit Isolierband abdecken.")], bilder=[            (altbild("adapter"), "Der Steckadapter sitzt später auf dem Audio-HAT."),
            (fokus(altbild("adapter"), [(400, 98, 226, 226)]), "Schnitt: Die Buchsenleiste sitzt unten, gelötet wird oben."),
            (_lochraster(), "Blick von oben. Ein Vorschlag für die Plätze, zwei Halter für zwei Sicherungen."),
    ]),
    alt("pins", E, bilder=[            (fokus(altbild("pins"), [(34, 126, 31, 84), (474, 60, 152, 44)]), "Pin 1 und 2 liegen am Ende, das von USB und LAN weg zeigt."),
            (altbild("pins"), "Diese Pins werden verbunden."),
            (leiste((12, 35, 38, 40), (19, 21, 23, 24, 26), (11,), (("voll", "belegt vom Ton (I²S)"), ("schraffiert", "nur für das Licht (SPI0)"), ("offen", "Pin 11 bleibt frei"))), "Diese Pins sind vergeben oder bleiben frei."),
    ]),
    alt("j1", E, bilder=[            (fokus(altbild("j1"), [(48, 58, 220, 312)]), "Der Stecker nutzt nur die Reihe 2 / 4 / 6."),
            (altbild("j1"), "Plus an 2, Masse an 6, die Mitte bleibt frei."),
            (altbild("j1") + icon("Messen", 474, 306, 1.7), "Von Pin 2 und Pin 6 jeweils bis J1 messen."),
    ]),
    neu(
        "abzweig", E, "Strom aus dem Akku", "Stopp", BILD_ABZWEIG, werkzeug=("Löten", "Messen"), teile=("02", "15", "17", "21", "22", "32", "33"),
        punkte=[
            "Plus von H1 zuerst auf die Sicherung am Steckadapter führen. Dahinter teilen: ein Zweig an Display-J1, einer an Pin 2. Das Stück vor der Sicherung ist nicht abgesichert. Es bleibt rund 70 mm kurz, steckt ganz in Schrumpfschlauch und wird an beiden Enden gegen Zug und Scheuern gesichert.",
            "Masse von H1 an J1-Minus und Pin 6. Jede Verbindung löten, isolieren und gegen Zug sichern.",
            "Sicherung mit 2 A träge einsetzen, Glasrohr nach IEC 60127-2 Blatt 3, nie größer. Laut Norm hält sie 3 A mindestens eine Stunde aus und schmilzt bei 4,2 A nach höchstens zwei Minuten. Ob sie auch Gleichstrom sicher trennt, beim Hersteller erfragen, das Datenblatt nennt nur Wechselstrom. Mehr als 3 A dürfen Leitung und Stecker nicht tragen. Ohne diese Sicherung nie aus dem Akku einschalten.",
            "Alles spannungslos durchmessen. Keine Verbindung zwischen Plus und Masse. Der mittlere Platz am Stromstecker bleibt frei.",
        ],
        warnung="J1 am Audio-HAT ist ein Lautsprecherausgang. Dort nie Strom einspeisen. Die alte Verkabelung der 2-A-Buchse darf nicht mit in dieses Gehäuse.",
        bilder=[            (fokus(BILD_ABZWEIG, [(14, 112, 130, 98), (84, 200, 40, 128), (90, 286, 210, 86), (280, 86, 318, 42), (280, 86, 24, 242), (280, 243, 318, 32)]), "Plus: von H1 durch die Sicherung zu Display und Pin 2."),
            (fokus(BILD_ABZWEIG, [(14, 112, 130, 98), (36, 200, 38, 196), (36, 372, 328, 26), (341, 138, 24, 258), (341, 138, 257, 30), (341, 292, 257, 32)]), "Masse: von H1 ohne Sicherung zu Display und Pin 6."),
            (fokus(BILD_ABZWEIG, [(150, 284, 122, 90)]), "Die Sicherung kommt als Erstes nach dem Stecker."),
            (BILD_ABZWEIG + icon("Messen", 160, 140, 1.6), "Plus gegen Masse messen: kein Durchgang."),
        ],
    ),
    alt(
        "sensor", E,
        tausch=[
            ("Lageplatine starr an der Wand befestigen. SHT45 mit Luftweg zum Gitter und Abstand zum Pi. Sensoröffnung frei lassen.",
             "Leitungen lang genug für den linken Arm und die linke Wand lassen. Das SHT45 misst hier die Luft im Gehäuse, nicht die Raumluft."),
        ],
        bilder=[            (altbild("sensor"), "Vier Leitungen gehen an alle Module."),
            (szene("sensor_2"), "Hier sitzen die Module später: an der linken Wand."),
            (fokus(altbild("sensor"), [(28, 36, 152, 262)]), "JP1 und JP2 auf dem Lagesensor (08) nachsehen."),
        ],
    ),
    alt("chip", E, tausch=[("Pi 19 → IC 2, Pi 23 → IC 5.", "Pi 19 → IC 2, Pi 23 → IC 5, beide noch nicht anlöten.")], bilder=[            (fokus(CHIP, [zeile(0), zeile(3), zeile(6), zeile(0, True), (288, 42, 66, 38), (252, 44, 34, 34)], t(320, 402, "100 nF direkt zwischen 14 und 7", 17)), "Versorgung und Freigabe: 14, 7, 1 und 4."),
            (fokus(CHIP, [zeile(1), zeile(2), zeile(4), zeile(5)], t(320, 402, "2 und 5 zusätzlich über je 10 kΩ an GND", 17)), "Die beiden Signalwege: 2 → 3 und 5 → 6."),
            (fokus(CHIP, [zeile(i, True) for i in range(1, 7)]), "Die unbenutzte rechte Seite."),
    ]),
    alt("zweig", E, tausch=[
        ("5 V, GND, MOSI und SCLK zum Lichtzweig erst nach bestandener Grundlastmessung anlöten.", "Vier Verbindungen zum Lichtzweig bleiben jetzt offen: 5 V, GND, MOSI (Pin 19) und SCLK (Pin 23). Markiere sie. Du lötest sie erst nach bestandener Grundlastmessung an."),
        ("470 µF am Streifeneingang.", "470 µF auf dem Adapter, direkt am Abgang zum Streifen. Leg ihn flach hin, denn nichts darf mehr als 10 mm über die Platine ragen."),
    ], bilder=[            (fokus(altbild("zweig"), [(6, 12, 606, 86), (462, 60, 162, 290), (6, 318, 606, 54), (60, 84, 122, 250)]), "Oben 5 V, unten Masse. Beide gehen an Treiber und Streifen."),
            (fokus(altbild("zweig"), [(166, 26, 152, 66)]), "Die Sicherung sitzt vor allem anderen."),
            (fokus(altbild("zweig"), [(340, 70, 74, 280), (396, 284, 74, 34)]), "470 µF am Abgang zum Streifen. Plus oben."),
    ]),
    neu(
        "licht", E, "Lichtstreifen vorbereiten", bild=_streifen("schnitt"), werkzeug=("Schneiden", "Löten", "Messen"), teile=("09", "20", "22"),
        punkte=[
            "Breite des Streifens messen, er darf höchstens 12 mm breit sein. An den Schnittmarken in drei Stücke trennen: 3, 16 und 3 LEDs. Der Rest bleibt übrig.",
            "Die Stücke wie im Bild hinlegen, alle Pfeile in dieselbe Richtung. An beiden Ecken gleiche Zeichen mit vier kurzen Drähten verbinden. Heißt der Ausgang DO und CO, dann DO an DI und CO an CI. Außen bleibt außen, die Drähte kreuzen sich nicht.",
            "Vier Adern Signallitze, je 20 cm, an den Anfang (IN) löten: 5 V, GND, DI und CI. Lötstellen isolieren und die Adern beschriften.",
            "Durchmessen: 5 V und GND führen vom Anfang bis zum letzten Stück. DI und CI nur über jede Ecke messen, dazwischen gibt jede LED das Signal selbst weiter. Kein Durchgang zwischen 5 V und GND.",
        ],
        hinweis="22 LEDs brauchen dunkel rund 22 mA. Eine Farbe mit voller Kraft bräuchte 462 mA, Weiß 1,34 A. So viel darf der Akku nie liefern, deshalb begrenzt das Programm jedes einzelne Bild auf rechnerisch 150 mA im Mittel, bei hoher Grundlast auf 50 mA. Die Sicherung mit 500 mA hilft nur bei einem Fehler.",
        bilder=[            (_streifen("schnitt"), "Drei Stücke, zusammen rund 15 cm."),
            (_ecke(), "Eine Ecke von nahem. Die Reihenfolge der Zeichen kann bei dir anders sein."),
            (_streifen("in"), "Blick von hinten. Der Anfang liegt links unten, dort ist das Loch für die Adern."),
            (_streifen("in") + icon("Messen", 330, 154, 2.2), "5 V und GND bis zum letzten Stück messen, DI und CI nur über die Ecken."),
        ],
    ),
    alt(
        "loeten", E,
        tausch=[("Adapter aufstecken, Displaystrom anschließen, Kabel sichern. Treiber", "Der Adapter kommt erst im Gehäuse auf den HAT. Treiber"),
               ("mit begrenztem Strom an isolierten", "mit 5 V und höchstens 100 mA an isolierten")],
        bilder=[            (fokus(altbild("loeten"), [(378, 84, 246, 200), (420, 40, 170, 60), (400, 296, 212, 72)]), "Oben gut, unten eine Brücke zum Nachbarn."),
            (ERST_PRUEFEN, "Der Adapter wird zuerst allein geprüft."),
            (LICHT_AB, "Treiber und Streifen bleiben getrennt."),
        ],
    ),
    # ---------------------------------------------------------------- Einbau
    alt(
        "dsi", I, titel="Displayband am Display",
        punkte=[
            "Display mit der Vorderseite auf eine saubere weiche Unterlage legen. Für Pi 3 das breite 15↔15-Band verwenden.",
            "Clip am Display beidseitig öffnen. Kontakte weg vom Panel, Band gerade einschieben und verriegeln.",
            "Den kleinen Stromstecker an J1 des Displays stecken. Band und Kabel frei liegen lassen, der Pi folgt erst im Gehäuse.",
        ],
        bilder=[            (szene("dsi_1"), "Das Glas liegt unten auf einer weichen Unterlage."),
            (OHNE_PI, "Band gerade in den Anschluss am Display schieben."),
            (szene("dsi_3"), "Beide Kabel stehen frei nach oben."),
        ],
    ),
    neu(
        "rahmen", I, "Display in den Rahmen", bild=szene("displayrahmen"), werkzeug=("Prüfen",), teile=("D03", "02", "37"),
        punkte=[
            "Weiche Auflage 0,35 mm auf den Glasrand von Displayrahmen D03 kleben. Keine Überlappung, keine Falten.",
            "Display mit dem Glas nach unten auf eine weiche Unterlage legen. Band und Stromkabel zeigen nach oben.",
            "Beide Kabel durch die Öffnung im Rahmen führen und den Rahmen auflegen. Seine zwei Schraubohren liegen an der langen Seite, die weiter weg vom Stromkabel ist. Er berührt nur den Glasrand, nicht das Metallgehäuse.",
        ],
        hinweis="Einzeln passt der Rahmen später nicht mehr am Displaygehäuse vorbei. Beim Anheben beide Teile zusammen festhalten.",
        bilder=[
            (szene("rahmen_1"), "Die Auflage schützt das Glas vor dem harten Rahmen."),
            (szene("rahmen_2"), "Glas nach unten, Kabel nach oben."),
            (szene("rahmen_3"), "Ab jetzt gehören Display und Rahmen zusammen."),
        ],
    ),
    neu(
        "display", I, "Display einsetzen", bild=szene("display"), werkzeug=("Schrauben", "Prüfen"), teile=("D01", "D03", "02", "35"),
        punkte=[
            "Schale kopfüber auf eine weiche Unterlage stellen. Glas und Fenster staubfrei wischen.",
            "Display mit Rahmen schräg halten, Glas nach unten. Die hintere Kante zuerst in die Schale führen, das ist die mit den zwei Schraublöchern. Die andere Kante bleibt noch draußen und folgt danach.",
            "Ist alles drin, nach vorn zum Gitter schieben, bis die Kante unter den drei Keilen liegt. Dann hinten langsam absenken, bis das Glas rundum aufliegt. Kabel nicht einklemmen.",
            "Hinten links und rechts mit 2 × M2,5 × 8 sichern. Nur leicht anziehen.",
        ],
        warnung="Das Glas darf nicht unter Spannung stehen. Klemmt es, wieder herausnehmen und Stützreste suchen.",
        bilder=[
            (szene("display_1"), "Die Schale D01 steht mit der Öffnung nach oben."),
            (szene("display_2"), "Schnitt von der Seite, rechts das Gitter: Die hintere Kante kommt zuerst hinein."),
            (szene("display_3"), "Erst nach vorn unter den Keil schieben, dann hinten absenken."),
            (szene("display_4"), "Zwei Schrauben halten die hintere Kante."),
        ],
    ),
    neu(
        "ton", I, "Lautsprecherbox einsetzen", "Vorläufig", szene("lautsprecher"), werkzeug=("Schneiden", "Schrauben"), teile=("D01", "D09", "03", "35", "37"),
        punkte=[
            "Im Set des Audio-HAT hängen zwei Lautsprecherboxen an einem weißen Stecker. Du brauchst nur eine. Ihre rote und schwarze Ader dicht am Stecker abschneiden und 5 mm abisolieren.",
            "Vier Streifen Moosgummi, 5 × 2 mm und 20 mm lang, in den Boxhalter D09 kleben: zwei hinten ganz außen, je einen links und rechts. Vorher messen, wie breit der Halter innen ist, gerechnet sind es 103 mm. Auf die Box selbst kommt nichts.",
            "Vier weitere Streifen in die Schale D01 kleben: zwei hochkant ans Gitter, zwischen die dritte und vierte Lochspalte von außen. Zwei auf die kurzen Leisten daneben, auf die Seite zur Öffnung.",
            "Box von vorn in den Halter drücken, bis sie hinten anliegt. Sie klemmt ohne Kleber. Die Membranen schauen heraus, das Kabel liegt an der offenen Seite, nicht am Boden. Dann mit der Box nach unten schütteln: Sie darf nicht rutschen. Rutscht sie seitlich, 0,2 mm Karton unter einen der beiden seitlichen Streifen legen, aber nur, wenn die Box mindestens 2,2 mm schmaler ist als der Halter innen. Bei 103 mm also bis 100,8 mm. Sonst erst die Streifen prüfen.",
            "Stromkabel des Displays flach zur Seite mit dem Displayband legen, wie im Bild. Dort läuft es später durch die ausgesparte Ecke der Box. Zwischen Box und Pi ist kein Platz dafür.",
            "Der Boden des Halters zeigt zur Öffnung. Die Box in den Halter drücken und beides gerade hineinführen, mit 2,5 mm Abstand zwischen dem Halter und seinen zwei Schraubdomen am Gitter. Auf den letzten 3 mm dabei langsam nach vorn, bis auf 1,5 mm. Erst ganz unten bis an die Dome schieben. Die zwei Adern der Box dabei zur Mitte halten, sonst bleiben sie am linken Platinenarm hängen. Kein Kabel einklemmen.",
            "Halter mit 2 × M2,5 × 8 festschrauben. Der Weg führt durch die runden Mulden in den Platinenarmen. Vorher das Kabel der Magnetbuchse und die zwei Adern der Box zur Seite biegen und mit Klebeband halten. Vor beiden Schrauben liegt dann nichts mehr. Die Schraube mit etwas Klebeband am Werkzeug halten, dann fällt sie nicht ins Gerät.",
            "Prüfen: Das Gerät in alle Richtungen drehen und leicht schütteln. Nichts klappert, nichts berührt die Membranen, beide Kabel liegen frei. Klappert die Box nach vorn und hinten, 0,2 mm Karton unter die Streifen am Gitter legen, aber nur bei einer Box unter 21,5 mm Tiefe. Die zwei Streifen unter den Leisten sind nur ein Anschlag, dort darf ein kleiner Spalt bleiben.",
        ],
        hinweis="Eine Box genügt. Cassetto legt den linken und den rechten Kanal von selbst zusammen. Du kannst auch die Box aus dem ersten Gerät nehmen, dann vorher die Kleberreste an den vier Ohren entfernen. Wie fest die Box klemmt, ist nur gerechnet und am echten Gerät noch nicht erprobt. Ist sie einmal defekt, hilft die Seite „Lautsprecherbox tauschen“.",
        bilder=[
            (szene("ton_1"), "Eine Box abschneiden, die zweite bleibt übrig."),
            (szene("ton_2"), "Das Moosgummi klebt am Halter, nicht an der Box."),
            (szene("ton_3"), "Zwei Streifen ans Gitter, zwei auf die Leisten."),
            (szene("ton_4"), "Die Box klemmt im Halter und lässt sich wieder herausziehen."),
            (szene("ton_5"), "Das Kabel liegt flach auf dem Rücken des Displays."),
            (szene("ton_6"), "Schnitt von der Seite, rechts das Gitter: gerade hinein, zum Schluss schräg nach vorn."),
            (szene("ton_7"), "Winkelschlüssel oder kurzer Schraubendreher, nur leicht anziehen."),
            (szene("ton_7"), "Schütteln und horchen."),
        ],
    ),
    neu(
        "lichteinbau", I, "Lichtsockel anbauen", bild=szene("lichtsockel"), werkzeug=("Schrauben", "Prüfen"), teile=("D10", "D12", "09", "20", "35", "37", "38"),
        punkte=[
            "Den Boden der Rinne im Lichtsockel D10 mit weißem Klebeband bekleben. So wirft sie mehr Licht zurück.",
            "Adern durch das Loch im Boden fädeln und die drei Streifenstücke einkleben. Die LEDs zeigen aus der Rinne heraus. Der Anfang liegt am Loch.",
            "Streuscheibe D12 mit vier kleinen Klebepunkten auf den Absatz setzen. Sie darf nicht auf den LEDs aufliegen.",
            "Adern von außen durch das Loch in der Rückwand schieben. Lichtsockel ansetzen, Aussparung zur Magnetnische.",
            "Lichtsockel mit 4 × M2,5 × 12 leicht festschrauben.",
            "Von innen prüfen: Akkuschlitten D04 gleitet noch frei, die Magnetnische ist offen. Schlitten wieder herausnehmen.",
        ],
        hinweis="Alles andere bleibt noch getrennt: Die vier Adern kommen erst nach der bestandenen Grundlastmessung an den Steckadapter. Später siehst du von vorn und von der Seite nur den Schein auf Tisch und Wand. Von hinten bleibt die matte Scheibe sichtbar.",
        bilder=[
            (szene("lichteinbau_1"), "Weißes Band auf den Boden der Rinne kleben."),
            (szene("lichteinbau_1"), "Drei Stücke einkleben. Der Anfang sitzt am Loch."),
            (szene("lichteinbau_2"), "Mit Klebepunkten lässt sie sich später wieder lösen."),
            (szene("lichteinbau_3"), "Erst die Adern durch das Loch, dann der Sockel."),
            (szene("lichteinbau_3"), "Vier Schrauben von hinten."),
            (szene("einsaetze_4"), "Der Akkuschlitten D04 muss weiter leicht laufen."),
        ],
    ),
    neu(
        "pi", I, "Pi aufsetzen", bild=szene("pi"), werkzeug=("Schrauben", "Stromlos"), teile=("01", "02", "04"),
        punkte=[
            "microSD-Karte in den Schlitz auf der Unterseite des Pi stecken.",
            "Pi ohne HAT schräg durch die Öffnung führen und auf die vier Stützen des Displays legen. Das Stromkabel des Displays bleibt daneben, nie unter dem Pi oder zwischen Pi und Box.",
            "Mit den vier M2,5-Schrauben aus dem Display-Set über Kreuz handfest anziehen. Kein Druck auf das Glas.",
            "Displayband in den Anschluss DISPLAY stecken, Kontakte zu USB und Ethernet. Dann verriegeln.",
        ],
        hinweis='Audio-HAT und Steckadapter folgen auf den nächsten Seiten. <a target="_blank" rel="noopener noreferrer" href="https://raw.githubusercontent.com/raspberrypi/documentation/master/documentation/asciidoc/accessories/touch-display-2/about.adoc">Montage des Displays ↗</a>',
        bilder=[
            (szene("pi_1"), "Karte einsetzen, solange du gut herankommst."),
            (szene("pi_1"), "Der Pi kommt auf die Rückseite des Displays."),
            (szene("pi_2"), "Reihenfolge 1 bis 4, immer die Schraube gegenüber."),
            (szene("pi_3"), "Das Band geht um die Kante des Pi."),
        ],
    ),
    alt(
        "hat", I,
        punkte=[
            "Audio-HAT über den Pi halten. Pin 1 und die beiden äußeren Pinpaare ausrichten, alle 40 Pins müssen fluchten.",
            '<a target="_blank" rel="noopener noreferrer" href="https://www.waveshare.com/media/catalog/product/w/m/wm8960-audio-hat-3.jpg">Waveshare-HAT</a> senkrecht aufsetzen und gleichmäßig nach unten drücken.',
            "Prüfen: Oben sind zwei Reihen mit je 20 Stiften frei.",
            "Prüfen: Der HAT wackelt nicht. Sonst mit M2,5-Abstandshaltern nach Aufmaß sichern.",
        ],
        bilder=[
            (fokus(altbild("hat"), ["226,28 250,18 450,92 432,124 224,52", "226,196 250,186 450,260 432,292 224,220"]), "Beide Leisten müssen genau übereinander liegen."),
            (altbild("hat"), "Den Audio-HAT gerade nach unten drücken."),
            (szene("hat_3"), "Hier kommt später der Steckadapter hin."),
            (szene("hat_3"), "So sitzt der Audio-HAT im Gerät."),
        ],
    ),
    alt(
        "laut", I, titel="Ton und Adapter anschließen", bild=LAUT,
        punkte=[
            "Die rote Ader der Box in die Klemme LP schrauben, die schwarze in LN. Das Bild zeigt den HAT so, wie du ihn mit dem Gitter zu dir siehst: die 40 Stifte vorn, die Klemmen dahinter. Von der anderen Seite ist die Reihenfolge umgekehrt. Es gilt immer der Aufdruck am HAT.",
            "Schrauben anziehen, Litzen auf festen Sitz und lose Drähtchen prüfen.",
            "RN und RP bleiben leer. LN nie mit GND verbinden. Die Klemmen jetzt fotografieren, gleich verdeckt sie der Adapter.",
        ],
        dazu=["Steckadapter auf den HAT stecken, Pin 1 auf Pin 1. Displaystrom an den dreipoligen Stecker. Er berührt weder die Taste noch die Klemmen."],
        bilder=[            (LAUT, "Rot an LP, Schwarz an LN. Die 40 Stifte liegen vorn, zum Gitter hin."),
            (fokus(LAUT, [(182, 224, 142, 128)]), "Beide Schrauben fest anziehen."),
            (fokus(LAUT, [(314, 224, 142, 128), (520, 250, 94, 86)]), "Zwei Klemmen bleiben leer."),
            (szene("laut_4"), "Der Steckadapter kommt oben auf den Audio-HAT."),
        ],
    ),
    neu(
        "platinen", I, "Platinen verschrauben", bild=szene("platinen") + tn(84, 78, "08", "08") + tn(462, 66, "30", "30"), werkzeug=("Schrauben", "Aufmaß"), teile=("08", "23", "24", "30", "35", "38"),
        punkte=[
            "Lochabstand am Lagesensor messen. Das Modell nimmt 16 mm an.",
            "Lagesensor mit 2 × M2,5 × 6 und Isolierscheiben auf den linken Arm schrauben. Bauteile zeigen zum Deckel.",
            "Schutz 2 genauso mit 2 × M2,5 × 6 und Isolierscheiben auf den rechten Arm schrauben.",
            "Optional SHT45 und DS3231 mit 1 mm Isolierpad an die linke Wand kleben.",
            "Uhr DS3231 nur ohne Knopfzelle betreiben, solange das Fach keinen eigenen kindersicheren Verschluss hat.",
        ],
        hinweis="Das Gerät steht kopfüber: Was am Gerät links ist, liegt im Bild rechts. Entfällt Schutz 2 nach der Messung, bleibt der rechte Arm leer. Dann braucht die Leitung zum Ladeeingang dort eine Zugentlastung.",
        bilder=[
            (SENSORLOCH, "Von Lochmitte zu Lochmitte messen."),
            (szene("platinen_2"), "Lagesensor auf den linken Arm."),
            (szene("platinen_2"), "Schutz 2 auf den rechten Arm."),
            (szene("platinen_3"), "Beide Module an die linke Wand kleben."),
            (OHNE_KNOPFZELLE, "Das Batteriefach der Uhr bleibt leer."),
        ],
    ),
    neu(
        "schlitten", I, "Akku auf den Schlitten", bild=szene("schlitten"), werkzeug=("Schrauben", "Stromlos"), teile=("D04", "28", "29", "35"),
        punkte=[
            "Schalter der Akkuplatine auf OFF stellen.",
            "Durchsichtige Schutzplatte festhalten und ihre vier Schrauben lösen. Die Platte bleibt immer auf den Zellen.",
            "Akkuschlitten D04 auf die Schutzplatte legen.",
            "Mit 4 × M2,5 × 8 über Kreuz festschrauben. Köpfe höchstens Ø 5,2 mm und 1,9 mm hoch. Prüfen, dass die Schrauben in den Metallstützen greifen.",
            "Prüfen: Schalter, USB-A und USB-C liegen auf der Seite mit den beiden Laschen.",
            "Prüfen: Zellen sitzen fest und richtig herum. Schalter bleibt auf OFF.",
        ],
        hinweis="Halter und Zellen dürfen keine Klemmkraft aufnehmen. Kontaktstifte bleiben isoliert.",
        bilder=[
            (szene("schlitten_3"), "Hebel zur Ecke heißt OFF."),
            (szene("schlitten_1"), "Eine Hand hält die Platte, die andere schraubt."),
            (szene("schlitten_1"), "Löcher über die vier Metallstützen."),
            (SCHRAUBENKOPF, "Höhere Köpfe stoßen später an die Rückwand."),
            (szene("schlitten_3"), "Anschlüsse und Laschen zeigen zur selben Seite."),
            (szene("schlitten_4"), "Der fertige Einschub mit Akku."),
        ],
    ),
    neu(
        "akku", I, "Akku einschieben", bild=szene("akku"), werkzeug=("Schrauben", "Schutz"), teile=("D01", "D04", "28", "35"),
        punkte=[
            "Kabel zur Seite legen. Schlitten in beide Schienen der Rückwand setzen und gerade bis zum Anschlag schieben.",
            "Mit 2 × M2,5 × 10 durch die Laschen sichern.",
            "Prüfen: Schalter, BOOT und beide Buchsen liegen frei an der Öffnung.",
            "Abstand zu Pi und Adapter prüfen. An der engsten Stelle sind es rechnerisch 9 mm. Nichts berührt die Kontaktstifte.",
        ],
        hinweis="Zum Herausnehmen in umgekehrter Reihenfolge: Schalter OFF, beide Stecker ziehen, zwei Schrauben lösen.",
        bilder=[
            (szene("akku_1"), "Akkuschlitten D04 gerade in die Schienen schieben."),
            (szene("akku_2"), "Zwei Schrauben halten die Laschen."),
            (szene("akku_3"), "Alle Anschlüsse bleiben von unten erreichbar."),
            (szene("akku_4"), "Schnitt von der Seite: Zwischen beiden Platinen bleibt Luft."),
        ],
    ),
    neu(
        "kabel", I, "Kabel verlegen", bild=szene("kabelplan"), werkzeug=("Schneiden", "Prüfen"), teile=("D02", "06", "30", "31", "32", "38"),
        punkte=[
            "<b>1</b> Magnetbuchse zu Schutz 2 · <b>2</b> weiter zum USB-C-Eingang. Beide an den Ösen der rechten Wand mit Kabelbindern abfangen. Den USB-C-Winkel noch nicht einstecken, du lädst vorerst direkt an diesem Anschluss.",
            "<b>3</b> USB-A zum Abzweig am Steckadapter. Noch nicht einstecken.",
            "<b>4</b> I²C zum Lagesensor · <b>5</b> Lautsprecherbox · <b>6</b> Licht, noch getrennt. Seine vier Adern laufen vom Loch in der Rückwand an der rechten Wand nach vorn. <b>7</b> Der Displaystrom liegt schon in der Ecke der Box.",
            "Kein Kabel liegt über einem Deckeldom, auf einer Zelle oder an einem Kontaktstift. Deckel probeweise auflegen, er muss ohne Druck schließen.",
        ],
        hinweis="Blick in die offene Unterseite, die Front liegt unten. Rechts am Gerät ist hier links.",
        bilder=[            (szene("kabel_1"), "1 und 2: der Ladeweg. Noch nicht einstecken."),
            (szene("kabel_2"), "3: Strom für Pi und Display. Noch nicht einstecken."),
            (szene("kabel_3"), "4 Lagesensor · 5 Lautsprecherbox · 6 Licht · 7 Display."),
            (szene("kabel_4"), "Über den Eckdomen darf nichts liegen."),
        ],
    ),
    # ---------------------------------------------------------------- Inbetriebnahme
    neu(
        "kontrolle", B, "Foto zur Kontrolle", "Stopp", BILD_FOTO, werkzeug=("Foto", "Schutz"),
        punkte=[
            "Offene Unterseite, Abzweig mit Sicherung, Adapter und Polung am Displaystecker fotografieren. Dazu das Foto der Klemmen von der Seite „Ton und Adapter anschließen“ ansehen.",
            "Kontaktstellen isoliert, Zugentlastung fest, Nachbarpins ohne Brücke. LED-Zweig samt DI und CI getrennt.",
            "Messpunkte für die Spannung am Pi und den Strom hinter H1 vorbereiten. Strom nur in Reihe und in der abgesicherten Buchse für große Ströme messen, oft mit 10 A beschriftet. Das Kabel danach sofort zurück auf V stecken. Masse des Oszilloskops nur an GND.",
        ],
        warnung="Bei einem unklaren Anschluss nicht einschalten. Das Foto ersetzt keine elektrische Prüfung. Am besten sieht noch jemand mit Erfahrung in Elektronik darauf. Fotos ohne Schlüssel und Codes weitergeben.",
        bilder=[            (BILD_FOTO, "Offene Unterseite, alles im Bild."),
            (LICHT_AB, "Treiber und Streifen sind noch getrennt."),
            (MESSPUNKTE, "Zwei Messstellen: Strom A und Spannung V."),
        ],
    ),
    neu(
        "power", B, "Zum ersten Mal einschalten", "Pflicht", BILD_POWER, werkzeug=("Oszilloskop", "Messen"), teile=("28", "29", "32", "33"),
        punkte=[
            "Akku vorher voll laden, mit drei Fühlern wie auf der Seite „Akkuplatine kennenlernen“, und das USB-C-Netzteil wieder abziehen. Dann ohne Akku beginnen: strombegrenzte 5-V-Quelle an den Abzweig anstelle von H1. Kein Kurzschluss, Pi startet, höchstens 1,75 A ohne Licht.",
            "Per SSH <code>sudo poweroff</code> eingeben, 30 s warten, dann die Quelle trennen. Gerät auf den Rücken stellen, der Deckel bleibt ab. So siehst du das Display und erreichst den Schalter. Vor der Installation erscheint die Schrift quer, das ist richtig so.",
            "Sicherung mit 2 A träge eingesetzt? USB-A-Stecker in H1 stecken, Schalter auf ON. Kommt kein Strom, einmal BOOT drücken. Am Pi 4,75–5,25 V messen, Strom ab dem ersten Moment beobachten.",
            "Start abwarten. Bei falschem Bild, Geruch oder Wärme sofort Schalter auf OFF und USB-A ziehen.",
        ],
        warnung="Das Magnetkabel bleibt bis zur Seite „Laden“ weg. Nie zwei Quellen gleichzeitig anschließen.",
        bilder=[            (QUELLE, "Erster Start ohne Akku. H1 bleibt ausgesteckt."),
            (szene("power_2") + szene("power_2b") + t(158, 380, "Vorderseite", 18) + t(470, 380, "Unterseite, Deckel ab", 18), "Das Gerät steht auf dem Rücken. Du siehst das Display und erreichst den Schalter."),
            (BILD_POWER, "Einstecken, einschalten, messen."),
            (szene("power_4"), "Notfall: erst 1, dann 2."),
        ],
    ),
    alt("installation", S),
    alt("spotify", S),
    alt(
        "pair", S,
        tausch=[("Alle vier Touch-Ecken und beide Kanäle kontrollieren.", "Alle vier Ecken des Displays antippen."),
                ("Lagesensor, Klimasensor und Uhr nutzt die App noch nicht.", "Lagesensor, Klimasensor und Uhr nutzt die App noch nicht.<br>„Herunterfahren“ gibt es ab Version 0.12.0. Ist die App nicht erreichbar, per SSH <code>sudo poweroff</code> eingeben und 30 s warten.")],
        dazu=["Ausschalten üben: am Handy „Gerät“ öffnen und ganz unten zweimal auf „Herunterfahren“ tippen. Warten, bis „Jetzt darf der Strom weg“ erscheint. Schalter der Akkuplatine auf OFF, danach zum Weiterarbeiten wieder auf ON."],
        bilder=[            (szene("ruecken"), "Cassetto und Handy müssen im selben WLAN sein."),
            0,
            0,
            (AUS_PLATINE, "Den Strom erst nach der Meldung in der App abschalten."),
        ],
    ),
    tonprobe(S),
    # ---------------------------------------------------------------- Prüfen
    alt("bus", P, tausch=[("Grundlast ≤ 1,85 A", "Grundlast ≤ 1,75 A")]),
    alt("lage", P, tausch=[('<pre tabindex="0">sudo python3 -', '<pre tabindex="0">sudo modprobe i2c-dev\nsudo python3 -')], bilder=[            (altbild("lage"), "Der Lagesensor (08) antwortet auf 0x18."),
            (BILD_START, "Langsam von einer Lage in die andere stellen."),
            0,
    ]),
    alt("klima", P, tausch=[("Nur mit SHT45 an 0x44. Den Sensor im Luftstrom des Gitters lassen.", "Nur mit SHT45 an 0x44. Der Sensor sitzt an der linken Wand und misst die Luft im Gehäuse."), ('<pre tabindex="0">sudo python3 -', '<pre tabindex="0">sudo modprobe i2c-dev\nsudo python3 -')]),
    alt("rtc", P, tausch=[("if test ! -e /sys/bus/i2c/devices/1-0068/driver; then", "sudo modprobe i2c-dev\nif test ! -e /sys/bus/i2c/devices/1-0068/driver; then")]),
    alt(
        "leistung", P,
        tausch=[("beide Tonkanäle prüfen", "Ton prüfen"), ("Nach dem Test herunterfahren, Stillstand abwarten und ausstecken.", "Aus dem Akku messen, bei vollen und bei fast leeren Zellen. Danach stromlos machen wie auf der Seite „Sicher arbeiten“, samt Schlitten heraus und 0 V am Adapter und am Elko."), LAST,
               ("höchstens 1,85 A anliegen", "höchstens 1,75 A anliegen"), ("Grundlast ≤ 1,85 A", "Grundlast ≤ 1,75 A"),
               ("Bleibt die Last zu hoch, stoppen.", "Bleiben es 1,75 bis 1,85 A, geht das Licht nur mit 50 mA. Dann noch vor dem Anlöten die ersten zwei Schritte der Seite „Licht in der App einschalten“ mit <code>G=50</code> machen. Der zweite Block muss „höchstens 50 mA“ zeigen, sonst hier stoppen und nichts anlöten. Auch über 1,85 A stoppen."),
               ("Auf Kurzschlüsse prüfen, wieder aufstecken und ab dem ersten Einschalten messen.", "Auf Kurzschlüsse prüfen, Adapter aufstecken und den Schlitten wieder einsetzen wie auf der Seite „Akku einschieben“. Dann bei OFF den USB-A-Stecker einstecken und erst danach einschalten. Ab dem ersten Einschalten messen.")],
    ),
    alt(
        "ledtest", P, titel="Licht testen", teile=("D10", "D12", "09", "10"),
        punkte=[
            "Nur nach bestandener Grundlastmessung. Ab dem Einschalten messen. Bei Weißblitz oder über 1,90 A abbrechen. Falls der Geräteknoten fehlt, SPI über <code>sudo raspi-config</code> aktivieren und neu starten.",
            "Den ersten Block auf dem Pi einfügen, er legt das Programm <code>licht.py</code> an. Lag die Grundlast zwischen 1,75 und 1,85 A, im zweiten Block <code>G=50</code> statt <code>G=150</code> setzen. Er zeigt alles nacheinander, zuerst je 3 s Rot, Grün und Blau. Der Schein ist rundum gleichmäßig und flackert nicht.",
            "Dann wandert ein blauer Lichtpunkt, von vorn gesehen rechts hinauf, oben nach links und links hinab. Springt er, sind zwei Stücke vertauscht.",
            "Zum Schluss pulsiert es rot, wechselt die Farben und läuft als Regenbogen. Einmal liegend mit der Rückseite nah an der Wand und einmal auf dem Rücken ansehen: Du siehst nur den Schein, keine einzelne LED. Auf dem Rücken ist er noch schmal, erst die Pads heben das Gerät weiter an.",
            "Bei einem Ausfall herunterfahren und stromlos machen. Der Streifen kann seinen letzten Zustand halten.",
        ],
        hinweis="Farben: rot, orange, warm, gruen, blau, violett oder jeder Wert wie <code>'#ff8800'</code>. Mit <code>--hell 20</code> wird es dunkler, mit <code>--sekunden 6</code> langsamer, mit <code>--dauer 60</code> geht es von selbst aus. Meldet es „wird schon von einem anderen Programm gesteuert“, in der Eltern-App unter „Gerät“ beim Sockellicht beide Schalter ausschalten. Das Programm hält jedes Bild im Mittel unter 150 mA. Eigene Programme dürfen den Streifen nur über <code>Licht.zeige</code> ansteuern, sonst fehlt diese Grenze.",
        tausch=[(ERSTER_TEST, LICHTPROGRAMM)],
        bilder=[            (LICHTMESSUNG, "Der Strom hinter der Sicherung, mit und ohne Licht."),
            (szene("ruecken", 128, 0, 0.84) + _strahlen(), "Auf dem Rücken scheint das Licht auf den Tisch."),
            (_streifen("lauf"), "Von hinten gesehen läuft der Punkt so."),
            (szene("liegend", 220, -30, 1.1) + _wandschein(), "Liegend scheint es nach hinten an die Wand."),
            None,
        ],
    ),
    alt(
        "gesamt", P,
        tausch=[
            ("Bei Überschreitung, heißer Buchse oder Neustart", "Bei Überschreitung, heißem Stecker oder Neustart"),
            ("Ziel ≤ 1,90 A  ·  max. 2 A", "Ziel ≤ 1,90 A hinter H1"),
            ("Die absolute Grenze der Buchse beträgt 2 A.", "Hält die Sicherung mit 2 A träge nicht, die Last senken und nie eine größere einsetzen. Die LEDs takten ihr Licht, kurze Spitzen liegen deshalb über dem Mittelwert."),
            ("Lasttest bei ROT und GRÜN wiederholen. Lichtzweig höchstens 50 mA im Betrieb.", "Zwei Fenster mit SSH öffnen. Im zweiten das Licht starten, gleich danach im ersten den Lasttest. So laufen Rot und Regenbogen je 140 s unter Last. Lichtzweig im Mittel höchstens 150 mA, dunkel rund 22 mA. Lag die Grundlast über 1,75 A, <code>G=50</code> setzen."),
            LAST,
            ('<div class="command"><div class="cmdhead">Pi · SSH', LICHTLAST + '<div class="command"><div class="cmdhead">Erstes Fenster · Pi · SSH'),
        ],
    ),
    neu(
        "lichtapp", P, "Licht in der App einschalten", "", _lichtkarte("Sockellicht"), werkzeug=("Prüfen",), teile=("D10", "09"),
        text="Ab jetzt steuert die App das Licht.",
        punkte=[
            "Am Handy unter „Gerät“ „Jetzt aktualisieren“ tippen. Das Licht braucht mindestens Version 0.13.0, sie steht dort bei „Installiert“.",
            "Den ersten Block einfügen. Er meldet „gespeichert“ mit der neuen Grenze, dann startet der Cassetto neu. Fehlt „gespeichert“, den Block noch einmal einfügen. Fehlt es wieder, hier stoppen. Steht es da und er startet trotzdem nicht neu, <code>sudo reboot</code> eingeben. Lag die Grundlast zwischen 1,75 und 1,85 A, vorher <code>G=50</code> setzen. Danach zeigt der zweite Block „gefunden (höchstens 150 mA)“, mit <code>G=50</code> steht dort 50. Steht dort etwas anderes, nicht weitermachen.",
            "Unter „Gerät“ bei „Sockellicht“ das eigene Licht einschalten, Farbe und Bewegung wählen, dann wieder ausschalten. Fehlt die Karte, Version und ersten Block prüfen.",
            "Beim Aufstehlicht „10 s am Cassetto zeigen“ tippen. Der Sockel leuchtet erst rot, dann grün, zusammen mit dem Display.",
        ],
        hinweis="Von selbst leuchtet es orange, solange das Einschlafhörbuch läuft, und danach gar nicht mehr. Zum Aufstehlicht wird es rot und grün. Das eigene Licht geht aus, sobald das Aufstehlicht rot wird, und beim Ausschalten des Cassetto.",
        befehl=LICHTAPP,
        bilder=[            (_lichtkarte("Software", "Jetzt aktualisieren", False), "Erst den Cassetto aktualisieren."),
            (szene("ruecken", 128, 0, 0.84) + _strahlen(), "Nach dem Neustart läuft kurz ein violetter Lichtpunkt."),
            (_lichtkarte("Sockellicht"), "Das eigene Licht zum Ausprobieren."),
            (_lichtkarte("Aufstehlicht", "10 s am Cassetto zeigen"), "So prüfst du Rot und Grün am Tag."),
        ],
    ),
    neu(
        "rueck", P, "Rückspannung prüfen", "Stopp", BILD_RUECK, werkzeug=("Messen", "Oszilloskop"), teile=("06", "28"),
        punkte=[
            "Erst stromlos machen wie auf der Seite „Sicher arbeiten“. Dann den USB-C-Winkel in den Ladeeingang stecken, das Gerät ist damit fertig verkabelt. Kein Kabel klemmt, nichts liegt an Kontakten. Danach den USB-A-Stecker wieder einstecken.",
            "Spannung zwischen beiden Kontakten der Fase messen, bei Schalter OFF und ON, Pi aus und unter Last.",
            "Im Gerät sitzt jetzt fest ein Widerstand mit 1 kΩ. Dreimal messen: ohne weiteren Widerstand, mit zusätzlich 1 kΩ und mit zusätzlich 100 Ω. Jeweils sofort sowie nach 1, 10 und 60 s.",
        ],
        warnung="Ziel in allen drei Fällen: nach 1 s unter 50 mV. Darüber den Ladeweg trennen und nicht weiterbauen. Die Kontakte liegen offen und Kinder kommen heran. Nach dem ersten Laden wird dieselbe Messung wiederholt.",
        bilder=[            (szene("kabel_1"), "Leitung 2 kommt jetzt in den USB-C-Eingang."),
            (BILD_RUECK, "An den beiden offenen Kontakten messen."),
            (WIDERSTAENDE, "Dreimal messen, jeweils zusätzlich zum eingebauten Widerstand."),
        ],
    ),
    neu(
        "stecker", P, "Magnetkabel bauen", "Vorläufig", szene("stecker") + tn(76, 396, "D08", "D08") + tn(338, 330, "MPM", "27") + tn(560, 330, "D07", "D07"), werkzeug=("Löten", "Messen"), teile=("D07", "D08", "07", "22", "27", "30", "35", "37"),
        punkte=[
            "Jetzt erst das Netzteilkabel umbauen, danach lädt es nur noch über den Magneten. Nur das Kleinspannungsende des Netzteilkabels wird geändert. Das Netzteil bleibt geschlossen. Die Arbeit gehört in eine Fachwerkstatt.",
            "Kabel durch Griff D08 führen, MPM kurz und mit wenig Hitze anlöten. MPM in Steckring D07 setzen, den Flansch mit isolierendem Kleber sichern. Das Kabel mit einer vergossenen Verdickung gegen Zug sichern.",
            "Steckring D07 und Griff D08 mit 2 × M2 × 8 verschrauben. Köpfe höchstens Ø 3,6 mm und 0,85 mm hoch.",
            "Stecker an die Buchse setzen und durchmessen: Plus trifft Plus. Isolierung und Auszugskraft prüfen. Um 180° gedreht oder schräg angesetzt darf kein Kontakt entstehen.",
        ],
        warnung="Ohne Schutzschaltung am Netzteil bleibt das Kabel spannungslos. Eine Büroklammer könnte sonst beide Kontakte überbrücken und heiß werden.",
        bilder=[            (NETZKABEL, "Schutz 1 sitzt im Kabel, nahe am Netzteil."),
            (szene("stecker_2"), "Reihenfolge: Kabel, Griff D08, Magnetstecker (MPM), Steckring D07."),
            (szene("stecker_3"), "Zwei Schrauben von vorn halten D07 und D08 zusammen."),
            (GEDREHT, "Beide Fälle mit dem Multimeter prüfen."),
        ],
    ),
    neu(
        "fuehler", P, "Fühler anbringen", "Pflicht", FUEHLER, werkzeug=("Fühler", "Stromlos"), teile=("28", "29", "06"),
        punkte=[
            "Gerät stromlos machen wie auf der Seite „Sicher arbeiten“.",
            "Sieben Fühler isoliert mit Polyimidband anbringen: <b>1</b> und <b>2</b> Zellen, <b>3</b> Wandler der Akkuplatine, <b>4</b> wärmste Außenfläche, <b>5</b> und <b>6</b> beide Hälften des Magnetanschlusses, <b>7</b> Raumluft. Kommst du an 1 bis 3 nicht heran, den USB-C-Winkel ziehen und den Schlitten herausnehmen. Er bleibt bis nach der Probe draußen.",
            "Die Drähte durch ein freies Loch am Rand des Gitters hinausführen und innen genug Länge lassen. Sie berühren keine Kontakte und liegen nicht unter dem Deckel.",
            "Aufzeichnung starten: Alle sieben Kanäle zeigen Raumtemperatur, alle 30 s kommt ein Wert. Jeden Fühler kurz mit dem Finger wärmen, nur sein Kanal darf steigen.",
            "Ist der Schlitten draußen, erst jetzt einsetzen und die Drähte ohne Zug mitführen. Drähte am Gitter gegen Zug sichern, alle sieben Kanäle zeigen weiter Werte. Bei OFF den USB-C-Winkel in den Ladeeingang stecken, falls er ab ist, zuletzt den USB-A-Stecker.",
        ],
        warnung="Ohne alle sieben Fühler nicht über den Magneten laden. Sie bleiben bis zum Ende der Seite „Temperatur messen“ im Gerät. Nur für die Attrappen auf der Seite „Beide Lagen prüfen“ kommen 1 bis 3 kurz ab.",
        bilder=[
            (BILD_STROMLOS, "Erst stromlos machen, in dieser Reihenfolge."),
            (FUEHLER, "Hier kommen die sieben Fühler hin."),
            (FUEHLER, "Die Drähte gehen vorn am Rand des Gitters hinaus."),
            (VERLAUF, "Alle Kanäle vor dem ersten Laden prüfen."),
            (szene("deckel_6"), "Stecker gerade bis zum Anschlag einstecken."),
        ],
    ),
    neu(
        "laden", P, "Laden", "Vorläufig", szene("steckt"), werkzeug=("Messen", "Schutz"), teile=("06", "07", "27", "30"),
        punkte=[
            "Nur mit fertiger und geprüfter Schutzschaltung. Die sieben Fühler zeichnen auf, beide Zellen haben zwischen 5 und unter 40 °C. Der Schalter steht noch auf OFF, der USB-A-Stecker steckt. Magnetstecker zuerst ansetzen, dann das Netzteil in die Steckdose stecken.",
            "Am Ladeeingang 4,75–5,25 V messen. Strom in Stufen steigern, höchstens 3 A am Eingang. Dann den Schalter auf ON, den Start abwarten und am Pi ebenfalls 4,75–5,25 V messen.",
            "Wechsel zwischen Netz und Akku: Während Musik läuft, das Netzteil mehrmals aus der Steckdose ziehen und wieder einstecken. Der Magnetstecker bleibt dabei dran. Kein Neustart, keine Unterspannung, kein Knacken.",
            "Rückspannung noch einmal: Netzteil aus der Steckdose, Magnetkabel abziehen und sofort an den Kontakten messen, dann nach 1, 10 und 60 s. Es gelten dieselben Grenzen wie auf der Seite „Rückspannung prüfen“.",
            "Laden bei laufendem Gerät, ein eigener Versuch. Erst messen: stromlos machen wie auf der Seite „Sicher arbeiten“, also OFF, USB-A ab und 0 V am Adapter. 30 Minuten ruhen lassen, dann die Spannung jeder Zelle mit isolierten Messspitzen messen. Die Zellen stehen dabei weiter unter Spannung.",
            "Bei OFF den USB-A-Stecker einstecken, dann ON. Magnetkabel ansetzen, Netzteil in die Steckdose und eine Stunde Musik spielen. Danach genauso stromlos machen, 30 Minuten warten und messen. Es soll mehr im Akku sein als vorher. Das zeigt nur die Richtung, nicht die Menge. Das Gerät bleibt danach stromlos.",
        ],
        warnung="Das Magnetkabel nie an- oder abstecken, solange das Netzteil Strom hat. Immer zuerst das Netzteil aus der Steckdose ziehen, dann das Kabel ab und wegräumen. Sofort abbrechen bei Werten außerhalb des Fensters, 40 °C an einer Zelle oder außen, 45 °C am Stecker, 70 °C am Wandler, schnellem Anstieg, Geruch oder wenn ein Fühler ausfällt.",
        bilder=[            (szene("laden_1"), "Erst den Magnetstecker, dann das Netzteil."),
            (LADEMESSUNG, "Spannung an V, Strom an A."),
            (szene("laden_1"), "Nur das Netzteil aus- und einstecken, der Magnet bleibt dran."),
            (szene("rueck_3"), "Sofort messen, wenn das Kabel ab ist."),
            (BILD_STROMLOS, "Vor jeder Messung an den Zellen: stromlos, dann 30 Minuten warten."),
            (LADESTAND, "Nach einer Stunde soll mehr im Akku sein als vorher."),
        ],
    ),
    neu(
        "schieber", P, "Schalter nach außen führen", bild=szene("schieber_5"), werkzeug=("Prüfen", "Stromlos"), teile=("D02", "D11", "28", "32"),
        punkte=[
            "Deckel D02 mit der Innenseite nach oben legen. Schaltschieber D11 von der offenen Seite in die Schienen schieben, Gabel nach oben. Verdreht passt er nicht hinein.",
            "Hin und her schieben. Er muss leicht laufen. Klemmt er, die Schienen glätten.",
            "Bis zum Anschlag schieben. Das ist die Stellung 0. Dann loslassen: Beim Auflegen rückt er von selbst knapp 1 mm zur Mitte.",
            "Gerät stromlos machen wie auf der Seite „Sicher arbeiten“, falls es noch läuft. Der Schalter der Akkuplatine steht dann auf OFF: Hebel zur Ecke, weg von der USB-A-Buchse.",
            "Prüfen, dass der USB-A-Stecker gezogen ist. So startet der Pi beim Probieren nicht.",
            "Deckel ohne Schrauben auflegen. Die Gabel greift um den Hebel.",
            "Mit einem Stift von 0 auf I und zurück schieben. Der Schalter muss beide Male hörbar einrasten. Nur so weit schieben, bis er klickt. Dann den Deckel abnehmen.",
        ],
        hinweis="Der Schieber sitzt vertieft und braucht einen Stift, damit Kinderfinger ihn nicht nebenbei verstellen. Ein Kinderschutz ist das nicht. Vor dem Ausschalten immer herunterfahren, sonst kann die Speicherkarte Schaden nehmen.",
        bilder=[
            (szene("schieber_1"), "Von der offenen Seite in die Schienen schieben."),
            (szene("schieber_1"), "Einige Male hin und her bewegen."),
            (szene("schieber_2"), "Am Anschlag steht der Schieber auf 0."),
            (szene("schieber_3"), "Der Hebel steht zur Ecke, das heißt OFF."),
            (szene("schieber_6"), "Gerade am Stecker ziehen, nicht am Kabel."),
            (szene("schieber_4"), "Die Gabel nimmt den Hebel zwischen sich."),
            (szene("schieber_4"), "Schieber und Hebel bewegen sich zusammen."),
        ],
    ),
    neu(
        "deckel", P, "Deckel schließen", "Pflicht", szene("deckel"), werkzeug=("Schrauben", "Prüfen"), teile=("D01", "D02", "D10", "D11", "35", "36", "37"),
        punkte=[
            "Deckel D02 mit der Innenseite nach oben legen, die Vorderseite zu dir. Moosgummi 2 × 1 mm vorn und an beiden Seiten bündig auf den Rand kleben, wie im Bild. Frei bleiben die Kerbe vorn links, die vier Schraublöcher und fünf harte Auflagen: vorn 26 bis 34 mm links und rechts der Mitte, an beiden Seiten 46 bis 54 mm von vorn und neben der Aussparung für den Magneten. In die Schale kommt kein Moosgummi, dort wäre es beim Tausch der Box im Weg.",
            "Schalter der Akkuplatine auf OFF, Schieber D11 im Deckel auf 0. Den Schieber dann loslassen, er rückt beim Schließen von selbst ein kleines Stück zur Mitte.",
            "USB-A-Stecker wieder einstecken, falls er noch ab ist. Der Schalter bleibt auf OFF. Alle Schrauben zählen, nichts liegt lose im Gerät.",
            "Deckel D02 einlegen, Aussparung zur Magnetnische. Die Gabel greift um den Hebel. Der Deckel liegt bündig, kein Kabel drückt.",
            "Mit 4 × M3 × 8 Senkkopf über Kreuz handfest verschrauben.",
            "Vier Pads auf den Deckel kleben. Die Front zeigt zu dir: 30 mm links und 62 mm rechts der Mitte, je 12 und 135 mm von der Front.",
            "Vier Pads auf die vier erhöhten Ecken des Lichtsockels kleben. Prüfen, dass sich kein Pad abziehen lässt.",
        ],
        hinweis="Die Fühler von der Seite „Fühler anbringen“ bleiben für die nächsten Tests drin, ihre Drähte gehen durch das Gitter. Schließt der Deckel nicht ganz, nie drücken: abheben und nachsehen, ob Schalter und Schieber gleich stehen und kein Kabel im Weg liegt. Zum Öffnen herunterfahren, Netzteil aus der Steckdose, Magnetkabel ab, Schieber auf 0. Dann den Deckel an der Kerbe anheben. Sie liegt vorn links, wenn der Cassetto normal steht. Bevor du innen etwas anfasst, ganz stromlos machen wie auf der Seite „Sicher arbeiten“.",
        bilder=[
            (szene("deckel_1"), "Innenseite des Deckels: Moosgummi mit Lücken am Rand."),
            (szene("deckel_2"), "Beide müssen gleich stehen, sonst schließt der Deckel nicht."),
            (szene("deckel_6"), "Gerade bis zum Anschlag einstecken."),
            (szene("deckel_2"), "Gerade absenken, nicht drücken."),
            (szene("deckel_3"), "Reihenfolge 1 bis 4, immer die Schraube gegenüber."),
            (szene("deckel_5"), "Maße in mm. Die 30 mm liegen auf der Seite der Magnetnische."),
            (szene("deckel_4"), "Acht Pads: vier am Deckel, vier am Lichtsockel."),
        ],
    ),
    neu(
        "lagen", P, "Beide Lagen prüfen", "Test", BILD_LAGEN, werkzeug=("Prüfen", "Stromlos", "Schrauben"), teile=("29", "36"),
        punkte=[
            "Geprüft wird ohne Akku. Stromlos machen wie auf der Seite „Sicher arbeiten“, dann auch den USB-C-Winkel ziehen. Fühler 1 bis 3 brauchen innen genug Draht, sonst am Gitter nachschieben. Kommst du heran, sie von Zellen und Wandler lösen. Kommst du nicht heran, bleiben sie dran, bis der Schlitten draußen ist.",
            "Den Schlitten vorsichtig herausnehmen, spätestens jetzt die drei Fühler lösen und ihre Drähte im Gerät zur Seite kleben. Statt der Zellen zwei gleich schwere, nicht leitende Attrappen einlegen, je rund 70 g. Dafür Schlitten und Schutzplatte abschrauben, danach wieder festschrauben. Schlitten und Deckel einsetzen, USB-A und USB-C bleiben ab.",
            "Auf ebener Fläche liegend und auf dem Rücken stellen. Alle vier Pads tragen, nichts kippelt.",
            "Mit angesetztem Magnetkabel wiederholen, das Netzteil bleibt dabei aus der Steckdose. Der Stecker liegt nicht auf, das Kabel läuft flach weg.",
            "Am Kabel ziehen: Der Stecker muss sich lösen, bevor das Gerät rutscht oder kippt.",
            "Auf dem Rücken oben leicht drücken. Rechnerisch reichen schon rund 2 N zum Kippen, das entspricht etwa 200 g. Gerät weit vom Tischrand und vom Bett aufstellen.",
            "Zurückbauen: Deckel ab, Schlitten heraus, Attrappen gegen die beiden Zellen tauschen. Polung zweimal prüfen, Schalter auf OFF. Fühler 1 bis 3 wieder fest auf Zellen und Wandler kleben, jeden an seinen alten Platz. Noch draußen jeden kurz mit dem Finger wärmen, nur sein Kanal darf steigen.",
            "Schlitten einsetzen wie auf der Seite „Akku einschieben“, die Drähte ohne Zug mitführen und am Gitter wieder sichern. Alle sieben Kanäle zeigen Werte. Bei OFF erst den USB-C-Winkel in den Ladeeingang stecken, dann den USB-A-Stecker. Schließen wie auf der Seite „Deckel schließen“.",
        ],
        hinweis="Drehen des Bildes und Einschlafzeit beim Aufstellen fehlen noch in der App. Bis dahin steht das Bild auf dem Rücken auf dem Kopf.",
        bilder=[            (FUEHLER, "Fühler 1 bis 3 sitzen auf den Zellen und am Wandler."),
            (szene("sicherheit_2"), "Schlitten heraus, Attrappen statt Zellen einlegen."),
            (BILD_LAGEN, "Links liegend, rechts auf dem Rücken."),
            (STANDLAGEN, "Mit Kabel: Es läuft in beiden Lagen flach weg."),
            (szene("ziehen"), "Waagerecht am Kabel ziehen."),
            (KIPPEN, "Auf dem Rücken kippt es am leichtesten."),
            (VERLAUF, "Vor dem Einsetzen jeden der drei Kanäle prüfen."),
            (szene("akku_1"), "Mit den Zellen wieder gerade einschieben."),
        ],
    ),
    neu(
        "temperatur", P, "Temperatur messen", "Stopp", FUEHLER, werkzeug=("Fühler", "Schutz"), teile=("28", "29", "06"),
        punkte=[
            "Alle sieben Fühler von der Seite „Fühler anbringen“ sitzen noch und zeichnen auf. Im Gerät sind wieder die Zellen, der Deckel ist verschraubt.",
            "Geschlossen, unter Aufsicht, auf harter feuerfester Fläche. Die Lautsprecherbox verdeckt den größten Teil des Gitters, deshalb zählt dieser Test besonders. Es sind vier Durchgänge: liegend und auf dem Rücken, je einmal ausgeschaltet und einmal unter voller Last. Jedes Mal mit fast leeren Zellen anfangen, bis zum Ende laden und noch 30 Minuten warten.",
            "Volle Last heißt: Display ganz hell, lauter Ton, Rechenlast und Licht. In der Eltern-App das Aufstehlicht ausschalten und beim Sockellicht beide Schalter. Dann den ersten Block einfügen, die App startet dabei neu. Lag die Grundlast über 1,75 A, vorher <code>G=50</code> setzen. Danach laute Musik starten. Nach drei Minuten muss das Display noch leuchten. Ohne den Block schläft es nach zwei Minuten ein.",
            "Alles muss bis 30 Minuten nach dem Laden durchhalten. Alle 30 Minuten den zweiten Block einfügen und mit Uhrzeit notieren: zweimal „active“, zwei gleiche Zahlen für die volle Helligkeit, Display hell, Ton läuft. Fehlt etwas davon, zählt der Durchgang nicht. Danach den dritten Block einfügen. Steht am Ende nicht „wieder normal“, den Cassetto neu starten, das beendet alles. Zum Schluss Aufstehlicht und Sockellicht wieder einstellen.",
            "Bei zu viel Wärme Ursache klären, Deckel mit Schlitzen drucken (<code>--vents</code>) und alles wiederholen.",
        ],
        warnung="Abbruch bei 40 °C an Zelle oder Außenfläche, 45 °C am Stecker, 70 °C am Wandler, schnellem Anstieg, Geruch, Verformung oder Ausfall eines Fühlers. Nur laden, solange die Zellen zwischen 5 und unter 40 °C haben. Nichts schaltet von selbst ab.",
        befehl=DAUERLAST,
        bilder=[            (FUEHLER, "Alle sieben Fühler müssen Werte liefern."),
            (STANDLAGEN, "In beiden Lagen je zweimal voll laden."),
            (BILD_START, "Display, Ton, Rechenlast und Licht laufen zugleich."),
            (VERLAUF, "Alle Fühler über die ganze Zeit aufzeichnen."),
            (szene("temperatur_4"), "Der Deckel mit Schlitzen, falls es zu warm wird."),
        ],
    ),
    alt(
        "fehler", P,
        punkte=[
            "Kein Strom → Schieber auf I, Ladestand, BOOT kurz drücken, Sitz des USB-A-Steckers und Sicherung prüfen. Neustart → Spannung am Pi unter Last und Ladestand prüfen.",
            "Lädt nicht → Magnetkontakte säubern, Polung und Schutzschaltung prüfen.",
            "Touch fehlt → DSI und <code>systemctl status cassetto-touch-fix.service</code> prüfen. Kein Ton → Klemmen LP und LN prüfen, dann <code>aplay -l</code>. Dort steht <code>wm8960soundcard</code>. Stimmen fehlen → Seite „Ton prüfen“. Box defekt → Seite „Lautsprecherbox tauschen“.",
            "I²C fehlt → 3,3 V, Masse und Pull-ups prüfen. Falsche Farben → DI/CI, Pfeile, BGR und Treiber prüfen.",
            "Hitze oder Geruch → Netzteil aus der Steckdose, Kabel ab, Abstand halten. Erst nach dem Abkühlen öffnen.",
        ],
        hinweis="Vor jeder Korrektur stromlos machen wie auf der Seite „Sicher arbeiten“. Danach die betroffenen Prüfungen wiederholen.",
    ),
    neu(
        "boxtausch", P, "Lautsprecherbox tauschen", "Bei Bedarf", werkzeug=("Stromlos", "Messen", "Schrauben"), teile=("D02", "D09", "03", "35", "37"),
        punkte=[
            "Nur wenn die Box defekt ist. Herunterfahren, Netzteil aus der Steckdose, Magnetkabel ab, Schaltschieber auf 0. Die vier Schrauben lösen und den Deckel D02 gerade abheben. Sein Moosgummi geht mit.",
            "Der Schalter der Akkuplatine steht auf OFF. USB-A-Stecker ziehen und am Steckadapter zwischen Plus und Masse 0 V messen. Zellen und Akkuplatine bleiben unter Spannung.",
            "Steckadapter gerade vom Audio-HAT abziehen, seine Kabel bleiben dran. Spannt das Stromkabel des Displays, vorher seinen Stecker vom Adapter ziehen und die Richtung merken. Darunter die rote und die schwarze Ader der Box aus den Klemmen LP und LN lösen.",
            "Den Weg freimachen, bevor Werkzeug hineinkommt: Adapter und alle Kabel vor den zwei Schrauben zur Seite legen und mit Klebeband halten, auch die zwei Adern der Box. Stört das Ladekabel an der rechten Wand, dort den Kabelbinder öffnen.",
            "Die zwei Schrauben am Boxhalter D09 lösen. Mit dem Schraubendreher erst 8 mm gerade zurück, dann schräg heraus. Etwas Klebeband hält die Schraube fest. Beide zählen und weglegen.",
            "Die Box in den Halter drücken und beides gerade zurückziehen, bis der Halter 1,5 mm von seinen zwei Schraubdomen weg ist. Dort stoppen, gleich dahinter sitzt der Pi. Dann anheben und den Abstand auf den ersten 3 mm gleichmäßig auf 2,5 mm vergrößern. Erst mit diesen 2,5 mm gerade herausheben, sonst streift die Box vorn an der Schale. Stößt etwas an, nie drücken, sondern ein Stück zurück.",
            "Alte Box aus dem Halter ziehen. Das Moosgummi bleibt an Halter und Schale. Neue Box messen und vorbereiten, in den Halter drücken und schütteln wie auf der Seite „Lautsprecherbox einsetzen“.",
            "Auf demselben Weg zurück: gerade hinein mit 2,5 mm Abstand zwischen Halter und Schraubdomen, auf den letzten 3 mm langsam auf 1,5 mm, erst ganz unten bis an die Dome. Mit 2 × M2,5 × 8 festschrauben. Die zwei Adern dabei zur Mitte halten.",
            "Rote Ader in die Klemme LP schrauben, schwarze in LN. Steckadapter wieder aufstecken, Pin 1 auf Pin 1. Kein Stift bleibt daneben frei. Den Stecker des Displays genauso herum wie vorher. Alle Kabel zurücklegen und das Ladekabel wieder an den Ösen festbinden.",
            "USB-A-Stecker einstecken, dann den Schalter der Akkuplatine auf ON. Ton prüfen wie auf der Seite „Ton prüfen“. Danach herunterfahren und den Schalter auf OFF, der USB-A-Stecker bleibt stecken. Schrauben zählen und schließen wie auf der Seite „Deckel schließen“. Muss innen doch noch etwas geändert werden, vorher wieder stromlos machen wie auf der Seite „Sicher arbeiten“.",
        ],
        hinweis="Die zweite Box aus dem Set des Audio-HAT aufheben, sie passt als Ersatz. Moosgummi und Pads nur ersetzen, wenn sie beschädigt sind. Der Weg ist am Modell gerechnet, auch mit der größten erlaubten Box, und am echten Gerät noch nicht erprobt.",
        bilder=[
            (szene("boxtausch_1"), "Erst der Schieber auf 0, dann der Deckel gerade ab."),
            (szene("schieber_6"), "USB-A-Stecker ziehen, dann 0 V messen."),
            (LAUT, "Unter dem Adapter: Rot aus LP, Schwarz aus LN. Die 40 Stifte liegen vorn, zum Gitter hin."),
            (szene("boxtausch_4"), "Vor diesen zwei Schrauben darf kein Kabel liegen."),
            (szene("boxtausch_5"), "Nur diese zwei Schrauben halten die Box."),
            (szene("boxtausch_6"), "Schnitt von der Seite, rechts das Gitter: schräg vom Gitter weg, dann heraus."),
            (szene("ton_4"), "Neue Box in den Halter drücken und schütteln."),
            (szene("ton_6"), "Derselbe Weg zurück: gerade hinein, zum Schluss schräg nach vorn."),
            (szene("laut_4"), "Erst die Adern, dann der Adapter."),
            (szene("deckel_6"), "Erst den Ton prüfen, dann den Deckel schließen."),
        ],
    ),
    alt(
        "fertig", P,
        punkte=[
            "Alle Seiten mit „Pflicht“ und „Stopp“ abgehakt und keine Seite mehr „Vorläufig“? Vorher gehört das Gerät nicht ins Kinderzimmer.",
            "Am Handy eine Figur öffnen und ein Album importieren. Am Cassetto Cover antippen. Wiedergabe und Pause testen.",
            "Zum Ausschalten in der Eltern-App unter „Gerät“ ganz unten zweimal auf „Herunterfahren“ tippen. Warten, bis „Jetzt darf der Strom weg“ erscheint.",
            "Erst dann den Schieber in der Unterseite mit einem Stift auf 0 stellen. Zum Einschalten auf I.",
        ],
        bilder=[            (szene("ruecken", 0, 30, 0.86) + '<g transform="translate(556 250) scale(2.1)"><circle cx="0" cy="0" r="20" fill="white"/><path d="M-10 0L-3 8L11 -9" fill="none" stroke-width="4"/></g>', "Alles geprüft? Dann ist der Cassetto fertig."),
            None,
            (AUS_SCHIEBER, "Erst herunterfahren, dann den Schieber auf 0."),
            (szene("schieber_5"), "0 und I stehen neben dem Schieber. Der Pfeil zeigt zum Einschalten."),
        ],
        hinweis=f'Das Sockellicht stellst du in der Eltern-App unter „Gerät“ ein. <a href="{DOCS}">Modell, Druckdaten und Prüfplan ↗</a>',
    ),
]
