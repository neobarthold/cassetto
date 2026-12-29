"""Rechnet die Linienzeichnungen der Bauanleitung aus dem CAD-Modell B.

Jede Szene wird als SVG-Gruppe für die Zeichenfläche 640 × 410 in `anleitung/bilder.json`
abgelegt, dazu kleine Bilder der Druckteile. Aktive Teile sind kräftig gezeichnet, verdeckte Kanten entfallen. Mit Szenennamen
als Argument werden nur diese neu gerechnet. Python 3.12 -I, benötigt build123d.
"""

import functools
import importlib.util
import json
import math
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent
OUT = ROOT / "anleitung" / "bilder.json"
W, H = 640, 410
THIN, BOLD = 1.0, 2.3
FONT = 'font-family="Arial, Helvetica, sans-serif" font-weight="700"'


def cad():
    spec = importlib.util.spec_from_file_location("b_druck", ROOT / "b_druck.py")
    b = importlib.util.module_from_spec(spec)
    sys.modules["b_druck"] = b
    spec.loader.exec_module(b)
    return b


def unit(v):
    n = math.sqrt(sum(c * c for c in v))
    return tuple(c / n for c in v)


def cross(a, b):
    return (
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    )


def dot(a, b):
    return sum(p * q for p, q in zip(a, b))


class Scene:
    """Parallelprojektion. `eye` zeigt vom Gerät zur Kamera, `up` ist im Bild oben."""

    def __init__(self, eye, up, area=(20, 14, 620, 396), pen=BOLD):
        self.eye = unit(eye)
        self.right = unit(cross(up, self.eye))
        self.up = cross(self.eye, self.right)
        self.area = area
        self.pen = pen
        self.items = []
        self.marks = []

    def add(self, shapes, bold=False, move=(0, 0, 0), dash=False):
        for s in shapes:
            self.items.append((s.translate(move) if any(move) else s, bold, dash))
        return self

    def raw(self, p):
        return dot(p, self.right), dot(p, self.up)

    def at(self, p):
        x, y = self.raw(p)
        return (
            round(self.ox + (x - self.cx) * self.k, 1),
            round(self.oy - (y - self.cy) * self.k, 1),
        )

    def arrow(self, a, b, width=3.6):
        self.marks.append(("arrow", a, b, width))
        return self

    def label(self, p, text, shift=(0, 0), size=17, anchor="middle", lead=False, part=""):
        self.marks.append(("label", p, text, shift, size, anchor, lead, part))
        return self

    def name(self, p, text, shift, part=""):
        """Beschriftung mit Führungslinie, Text auf der Seite, zu der die Linie zeigt."""
        return self.label(p, text, shift, 18, "start" if shift[0] >= 0 else "end", True, part)

    def ring(self, p, r=9):
        self.marks.append(("ring", p, r))
        return self

    def number(self, p, text, shift=(0, 0), lead=True):
        self.marks.append(("number", p, text, shift, lead))
        return self

    def edges(self):
        from build123d import Edge
        from build123d.topology import downcast
        from nanocct.BRepLib import BRepLib
        from nanocct.gp import gp_Ax2, gp_Dir, gp_Pnt
        from nanocct.HLRAlgo import HLRAlgo_Projector
        from nanocct.HLRBRep import HLRBRep_Algo, HLRBRep_HLRToShape
        from nanocct.TopAbs import TopAbs_ShapeEnum
        from nanocct.TopExp import TopExp_Explorer

        algo = HLRBRep_Algo()
        for shape, _, _ in self.items:
            algo.Add(shape.wrapped)
        frame = gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(*self.eye), gp_Dir(*self.right))
        algo.Projector(HLRAlgo_Projector(frame))
        algo.Update()
        algo.Hide()
        result = HLRBRep_HLRToShape(algo)
        for shape, bold, dash in self.items:
            lines = []
            for kind in (result.VCompound, result.OutLineVCompound):
                found = kind(shape.wrapped)
                if found is None or found.IsNull():
                    continue
                walk = TopExp_Explorer(downcast(found), TopAbs_ShapeEnum.TopAbs_EDGE)
                while walk.More():
                    edge = downcast(walk.Current())
                    walk.Next()
                    BRepLib.BuildCurves3d_s(edge, 1e-6)
                    e = Edge(edge)
                    length = e.length
                    if length < 0.05:
                        continue
                    straight = e.geom_type.name == "LINE"
                    n = 1 if straight else max(3, min(40, math.ceil(length / 1.2)))
                    lines.append(
                        [(p.X, p.Y) for p in e.positions([i / n for i in range(n + 1)])]
                    )
            yield lines, bold, dash

    def svg(self):
        drawn = list(self.edges())
        pts = [p for lines, _, _ in drawn for line in lines for p in line]
        pts += [self.raw(q) for mark in self.marks if mark[0] == "arrow" for q in mark[1:3]]
        xs, ys = [p[0] for p in pts], [p[1] for p in pts]
        x0, y0, x1, y1 = self.area
        self.k = min((x1 - x0) / (max(xs) - min(xs)), (y1 - y0) / (max(ys) - min(ys)))
        self.cx, self.cy = (max(xs) + min(xs)) / 2, (max(ys) + min(ys)) / 2
        self.ox, self.oy = (x0 + x1) / 2, (y0 + y1) / 2

        def flat(p):
            return (
                self.ox + (p[0] - self.cx) * self.k,
                self.oy - (p[1] - self.cy) * self.k,
            )

        paths = {}
        for lines, bold, dash in drawn:
            paths.setdefault((bold, dash), []).extend(
                chain([[flat(p) for p in line] for line in lines])
            )
        out = []
        for (bold, dash), lines in sorted(paths.items()):
            extra = ' stroke-dasharray="4 5"' if dash else ""
            out.append(
                f'<path fill="none" stroke-width="{self.pen if bold else THIN}"{extra} '
                f'd="{"".join(map(track, lines))}"/>'
            )
        order = {"ring": 0, "arrow": 1, "number": 2, "label": 3}
        for mark in sorted(self.marks, key=lambda m: order[m[0]]):
            out.append(getattr(self, "draw_" + mark[0])(*mark[1:]))
        return "".join(out)

    def draw_arrow(self, a, b, width):
        (x0, y0), (x1, y1) = self.at(a), self.at(b)
        return (
            f'<path d="M{x0} {y0}L{x1} {y1}" fill="none" stroke="#fff" stroke-width="{width + 5}"/>'
            f'<path d="M{x0} {y0}L{x1} {y1}" fill="none" stroke-width="{width}" '
            'marker-end="url(#arr)"/>'
        )

    def leader(self, p, shift):
        x, y = self.at(p)
        return (
            f'<path d="M{x} {y}L{x + shift[0]:.1f} {y + shift[1]:.1f}" fill="none" '
            'stroke="#fff" stroke-width="4.5"/>'
            f'<path d="M{x} {y}L{x + shift[0]:.1f} {y + shift[1]:.1f}" fill="none" '
            f'stroke-width="1.5"/><circle cx="{x}" cy="{y}" r="2.9" fill="#111" stroke="none"/>'
        )

    def draw_ring(self, p, r):
        x, y = self.at(p)
        return "".join(
            f'<circle cx="{x}" cy="{y}" r="{r}" fill="none" stroke="{c}" stroke-width="{w}"/>'
            for c, w in (("#fff", 7), ("#111", 3.2))
        )

    def draw_label(self, p, text, shift, size, anchor, lead, part=""):
        x0, y0 = self.at(p)
        gap = {"start": 6, "end": -6, "middle": 0}[anchor] if lead else 0
        drop = (size * 0.35 if anchor != "middle" else (size if shift[1] > 0 else -6)) if lead else 0
        # Text ganz im Bild halten, die Führungslinie folgt.
        w = width(text, size)
        left = x0 + shift[0] + gap - {"start": 0, "end": w, "middle": w / 2}[anchor]
        base = y0 + shift[1] + drop
        dx = min(max(left, 8), 632 - w) - left
        dy = min(max(base, size), 402) - base
        shift = (shift[0] + dx, shift[1] + dy)
        x, y = x0 + shift[0], y0 + shift[1]
        out = self.leader(p, shift) if lead else ""
        words = (
            f'<text x="{x + gap:.1f}" y="{y + drop:.1f}" {FONT} font-size="{size}" '
            f'text-anchor="{anchor}" stroke="#fff" stroke-width="5" paint-order="stroke" '
            f'fill="#111">{text}</text>'
        )
        if part:
            words = f'<a href="#teile" data-part="{part}" tabindex="-1">{words}</a>'
        return out + words

    def draw_number(self, p, text, shift, lead):
        x, y = self.at(p)
        out = self.leader(p, shift) if lead else ""
        x, y = x + shift[0], y + shift[1]
        return out + (
            f'<circle cx="{x:.1f}" cy="{y:.1f}" r="15" fill="#111" stroke="#fff" stroke-width="2"/>'
            f'<text x="{x:.1f}" y="{y + 5.6:.1f}" {FONT} font-size="16" text-anchor="middle" '
            f'stroke="none" fill="#fff">{text}</text>'
        )


def width(text, size):
    """Ungefähre Breite in Arial fett."""
    em = {c: 0.3 for c in "iljtfr.,·:;'()|I "} | {c: 0.88 for c in "mwMW"}
    return size * sum(em.get(c, 0.72 if c.isupper() else 0.58) for c in text)


def chain(lines):
    """Hängt Kanten mit gemeinsamen Endpunkten aneinander, das spart Platz."""
    ends = {}
    key = lambda p: (round(p[0] * 5), round(p[1] * 5))
    out = []
    for line in lines:
        ends.setdefault(key(line[0]), []).append(line)
        ends.setdefault(key(line[-1]), []).append(line)
    used = set()
    for line in lines:
        if id(line) in used:
            continue
        used.add(id(line))
        run = list(line)
        while True:
            nxt = next((c for c in ends.get(key(run[-1]), ()) if id(c) not in used), None)
            if nxt is None:
                break
            used.add(id(nxt))
            run += nxt[1:] if key(nxt[0]) == key(run[-1]) else nxt[-2::-1]
        out.append(run)
    return out


def track(line):
    def num(v):
        return f"{v:.1f}".rstrip("0").rstrip(".")

    keep = [line[0]]
    for i in range(1, len(line) - 1):
        a, b, c = keep[-1], line[i], line[i + 1]
        area = abs((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]))
        if area > 0.22 * max(1, math.dist(a, c)):
            keep.append(b)
    keep.append(line[-1])
    return "M" + "L".join(num(x) + " " + num(y) for x, y in keep)


class Device:
    """Alle Körper des Modells nach Gruppen, wie in b_montage.py."""

    def __init__(self):
        self.b = cad()
        self.m = self.b.PrintB(self.b.Parameters())
        self.m.tray()
        self.m.magnetic()
        self.m.modules()
        self.m.routing()

    def get(self, *kinds, only=None, skip=()):
        out = []
        for name, part, _, kind in self.m.parts:
            if (kind in kinds or name in kinds) and name not in skip:
                if only is None or name in only:
                    out.append(part)
        assert out, kinds
        return out

    def crop(self, parts, lo, hi):
        from build123d import Box, Pos

        size = [q - p for p, q in zip(lo, hi)]
        window = Pos(*[(p + q) / 2 for p, q in zip(lo, hi)]) * Box(*size)
        out = []
        for part in parts:
            cut = part.intersect(window)
            if cut is not None:
                out += list(cut.solids()) if hasattr(cut, "solids") else list(cut)
        return out


VORN = dict(eye=(-0.55, -0.85, -1.15), up=(0, 0, -1))  # kopfüber, Blick auf die Rückwand innen
HINTEN = dict(eye=(-0.5, 0.95, -1.2), up=(0, 0, -1))  # kopfüber, Blick auf das Gitter innen
SOCKET = (0, 1, -1)  # Achse des Magnetanschlusses nach außen
NORMAL = (0, 0.2588, -0.9659)  # Displaynormale ins Gehäuse
INNEN = ("schale", "glas", "rahmen", "pi", "ups", "zelle", "schlitten", "sensor", "schutz",
         "ton", "sockel", "riegel", "kontakt", "fassung")


BUCHSE = ("fassung", "kontakt", "riegel")  # sitzt ab der Seite „Magnetbuchse einsetzen“ in der Schale


def far(v, d):
    return tuple(c * d for c in unit(v))


def add(a, b):
    return tuple(p + q for p, q in zip(a, b))


HINTERN = ("sockel", "scheibe", "sockelschraube")


def whole(d):
    return d.get(
        "schale", "deckel", "schalter", "deckelschraube", "glas", "pads", "padboden", "fassung", "kontakt", *HINTERN,
        skip=("Touch Display 2", "Pi-Gewindestuetze"),
    )


def liegend(d):
    s = Scene((-0.55, -1, 0.75), (0, 0, 1), (16, 70, 322, 390))
    return s.add(whole(d), True)


def aufrecht(d):
    # Auf der Rückwand stehend: Y zeigt nach unten, das Display nach vorn.
    s = Scene((-0.6, -0.42, 1), (0, -1, 0), (366, 40, 622, 390))
    return s.add(whole(d), True)


def ruecken(d):
    return Scene((-0.6, -0.42, 1), (0, -1, 0)).add(whole(d), True)


def unten(d):
    s = Scene((-0.5, -0.8, -1.2), (0, 0, -1), (60, 44, 590, 396)).add(whole(d), True)
    shifts = ((-46, 6), (10, 40), (-46, -14), (34, -34))
    for i, ((x, y), shift) in enumerate(zip(d.m.lid_screws, shifts)):
        s.number((x, y, 0), str(i + 1), shift)
    return s


def probe(d):
    s = Scene((-0.8, -1, 0.7), (0, 0, 1), (130, 20, 480, 384))
    return s.add([d.m.prints["00-probe"][0]], True)


def druck(d):
    s = Scene((-0.75, 1, 0.62), (0, 0, 1), (50, 16, 590, 366))
    return s.add([d.m.prints["01-schale"][0]], True)


def einsaetze(d):
    from build123d import Cylinder, Pos

    s = Scene(**HINTEN)
    s.add(d.get("schale"))
    for x, y in d.m.lid_screws:
        s.add([Pos(x, y, -40) * (Cylinder(2.8, 5.7) - Cylinder(1.5, 7))], True)
        s.arrow((x, y, -34), (x, y, -3), 2.6)
    return s


def ueberblick(d):
    # Gerät in Rückenlage, die Teile kommen nach rechts aus der Öffnung.
    s = Scene((-0.95, -0.5, -0.62), (0, -1, 0), (14, 20, 626, 366))
    s.add(d.get("schale", "pads", "ton", *HINTERN))
    s.add(d.get("glas"), True, (0, 0, -96))
    s.add(d.get("03-displayrahmen"), True, (0, 0, -128))
    s.add(d.get("pi"), True, (0, 0, -168))
    s.add(d.get("ups", "zelle", "04-akkuschlitten", skip=("C-Winkel", "A-Winkel")), True, (0, 0, -262))
    s.add(d.get("deckel", "schalter"), True, (0, 0, -330))
    for p, t in (((0, 6, -20), "A"), ((0, 6, -80), "B"), ((0, 40, -140), "C"),
                 ((-20, 104, -240), "D"), ((0, 3, -330), "E")):
        s.number(p, t, (0, -34))
    return s


def fuehler(d):
    # Längsschnitt neben der Mitte, von rechts gesehen, mit den Messpunkten.
    s = Scene((1, 0, 0), (0, 0, 1), (40, 48, 600, 374))
    window = ((-90, -5, -5), (-22, 162, 90))
    s.add(d.crop(d.get("schale", "deckel", "sockel"), *window), True)
    s.add(d.crop(d.get("glas", "pi", "ups", "04-akkuschlitten", "03-displayrahmen",
                       "ton", "pads", "padboden", "scheibe", "led"), *window))
    s.add(d.crop(d.get("zelle"), *window), True)
    s.number((-22, 125.2, 58.7), "1", (0, 0), False)
    s.number((-22, 125.2, 37.3), "2", (0, 0), False)
    s.number((-22, 112.4, 45), "3", (-62, 22))
    s.number((-22, 120, d.m.h), "4", (0, -28))
    return s


def buchse(d):
    s = Scene((0.2, 1, -0.8), (0, 0, 1), (300, 30, 620, 380))
    s.add(niche(d, 80))
    s.add(d.get("fassung", "kontakt"), True)
    return s


def niche(d, right):
    # Nur das zusammenhängende Stück um die Fase, ohne abgeschnittene Dome und Schienen.
    parts = d.crop(d.get("schale"), (22, 84, -1), (right, 148, 52))
    return [max(parts, key=lambda p: p.volume)]


def magnet(d):
    s = Scene((1, 0.34, -0.2), (0, 0, 1), (30, 20, 610, 392))
    s.add(niche(d, 74))
    s.add(d.get("fassung", "kontakt"), True, far(SOCKET, 34))
    s.add(d.get("riegel"), True, far(SOCKET, -42))
    c = tuple(d.m.socket.origin)
    s.arrow(add(c, far(SOCKET, 27)), add(c, far(SOCKET, 5)))
    s.arrow(add(c, far(SOCKET, -36)), add(c, far(SOCKET, -14)))
    return s


def stecker(d):
    s = Scene((-0.9, 0.55, 0.12), (0, 0.5, 0.5), (24, 60, 616, 350))
    s.add(d.get("07-steckring", "Kopf M2"), True)
    s.add(d.get("EDAC MPM", "Federstift", "Loetstift"), True, far(SOCKET, 24))
    s.add(d.get("08-griff"), True, far(SOCKET, 52))
    c = tuple(d.m.socket.origin)
    s.arrow(add(c, far(SOCKET, 21)), add(c, far(SOCKET, 9)))
    s.arrow(add(c, far(SOCKET, 49)), add(c, far(SOCKET, 32)))
    return s


def displayrahmen(d):
    s = Scene((-0.55, -0.85, -0.95), (0, 0, -1), (24, 14, 616, 396))
    s.add(d.get("glas"), True)
    s.add(d.get("Silikonauflage"), False, far(NORMAL, 34))
    s.add(d.get("03-displayrahmen"), True, far(NORMAL, 66))
    return s


def display(d):
    # Lage aus dem gerechneten Montageweg: Die hintere Kante ist drin, die am Gitter noch draußen.
    s = Scene((-0.62, 0.9, -0.95), (0, 0, -1))
    s.add(d.get("schale", *BUCHSE)).add(auf_weg("Display im Rahmen", d.get(*EINHEIT), 3), True)
    return s.arrow((0, 20, -92), (0, 44, -52))


def front(d):
    return d.crop(d.get("schale"), (-80, -1, -1), (80, 24, 58))


def stützen(d, t):
    """Die vier Gewindestützen des Pi im Displaymodell, t zählt ab der Glasrückseite nach innen."""
    return [d.m.behind(x, v, t) for x in (-37.8, 20.2) for v in (24.5, -24.5)]


def boxkabel(d, *points):
    """Kabel der Lautsprecherbox ab der ausgeklinkten Ecke, frei verlegt."""
    p = d.m.p
    start = (-p.box_w / 2, d.m.box_front + 12.7, d.m.box_low + p.box_h - 4.6)
    return [d.b.swept([start, *points], 5, 2.4)[0]]


BOX = ("Lautsprecherbox", "Membran")


def moosgummi(d, schale):
    """Je vier Streifen: am Gitter und unter den Leisten der Schale, die anderen im Halter."""
    return [q for q in d.get("Moosgummi Box") if (q.bounding_box().max.Y < 9) == schale]


def tonteil(d):
    """Halter mit Box, so wie er ins Gehäuse kommt"""
    return d.get(*BOX, "09-boxhalter") + moosgummi(d, False)


def lautsprecher(d):
    s = Scene((-0.55, 1, -0.55), (0, 0, -1), (20, 24, 620, 392))
    s.add(front(d)).add(moosgummi(d, True), True)
    s.add(d.get(*BOX), True, (0, 34, 0))
    s.add(d.get("09-boxhalter") + moosgummi(d, False), True, (0, 72, 0))
    for x, q in d.m.box_posts:
        s.arrow((x, 78, q), (x, 18, q), 3)
    return s


SOCKEL = dict(eye=(0.5, 1, 0.7), up=(0, 0, 1))  # Blick von hinten in die Lichtrinne


def lichtsockel(d):
    s = Scene(SOCKEL["eye"], SOCKEL["up"], (20, 14, 620, 396))
    s.add(d.get("sockel"), True)
    s.add(d.get("led"), True, (0, 34, 0))
    s.add(d.get("scheibe"), True, (0, 68, 0))
    s.add(d.get("sockelschraube"), True, (0, 68, 0))
    return s


def pi(d):
    s = Scene(**HINTEN)
    s.add(d.get("schale", *BUCHSE, "glas", "rahmen", "ton", "sockel"))
    s.add(d.get("pi"), True, far(NORMAL, 92))
    for x in (-37.8, 20.2):
        p = (x, 78, 60)
        s.arrow(add(p, far(NORMAL, 74)), add(p, far(NORMAL, 13)), 2.8)
    return s


def platinen(d):
    s = Scene(**HINTEN)
    s.add(d.get("schale", *BUCHSE, "glas", "rahmen", "pi", "ton", "sockel"))
    s.add(d.get("IIS2DULPX"), True, (0, 0, -44))
    s.add(d.get("SHT45", "DS3231"), True)
    s.add(d.get("schutz"), True, (0, 0, -44))
    s.arrow((-62.5, 43, -28), (-62.5, 43, 4), 2.8)
    s.arrow((62, 48, -32), (62, 48, 4), 2.8)
    return s


def schlitten(d):
    s = Scene((-0.75, 1, 0.42), (0, 0, 1), (20, 14, 620, 396))
    s.add(d.get("ups", "zelle", skip=("C-Winkel", "A-Winkel")), True)
    s.add(d.get("04-akkuschlitten"), True, (0, 62, 0))
    s.add(d.get("Kopf M2,5 D"), True, (0, 96, 0))
    for x in (3, -55):
        for z in (72.5, 23.5):
            s.arrow((x, 236, z), (x, 210, z), 2.4)
    return s


def akku(d):
    s = Scene(**VORN)
    s.add(d.get("schale", *BUCHSE, "glas", "rahmen", "pi", "sensor", "schutz", "ton", "sockel"))
    s.add(d.get("ups", "zelle", "04-akkuschlitten", skip=("C-Winkel", "A-Winkel")), True, (0, 0, -96))
    s.arrow((-72, 120, -60), (-72, 120, -6))
    return s


def kabelplan(d):
    # Blick genau in die Öffnung, Front unten. Rechts am Gerät liegt links im Bild.
    s = Scene((0, 0, -1), (0, 1, 0), (118, 8, 536, 402))
    s.add(d.get(*INNEN))
    s.add(d.get("leitung"), True)
    s.number((62, 84, 9), "1", (-62, 0))
    s.number((30, 97, 9), "2", (-14, -34))
    s.number((-25.7, 92, 9), "3", (-40, 10))
    s.number((-56, 63, 9), "4", (50, -20))
    s.number((-58, 30, 36), "5", (54, 20))
    s.number((50, 87, 47), "6", (52, 34))
    s.number((-45.5, 30.5, 36), "7", (-46, 30))
    return s


def deckel(d):
    s = Scene(**VORN)
    s.add(d.get(*INNEN, "leitung"))
    s.add(d.get("deckel", "schalter"), True, (0, 0, -78))
    s.add(d.get("deckelschraube"), True, (0, 0, -112))
    for x, y in d.m.lid_screws:
        s.arrow((x, y, -108), (x, y, -84), 2.4)
    return s


def usv(d):
    # Die D allein, Anschlusskante nach vorn, Pogo-Seite oben.
    s = Scene((-0.35, -0.9, -0.95), (0, -1, 0), (20, 30, 420, 350))
    s.add(d.get("ups", "zelle", skip=("C-Winkel", "A-Winkel")), True)
    for i, p in enumerate(((-44.5, 107, 14), (-25.7, 106, 21), (-8.9, 109, 20), (14.9, 109, 19))):
        s.number(p, str(i + 1), (12, 52))
    return s


def seite(d):
    s = Scene((-1, 0, 0), (0, 0, 1), (30, 190, 300, 360))
    return s.add(whole(d), True)


def seite_ruecken(d):
    s = Scene((-1, 0, 0), (0, -1, 0), (420, 90, 590, 360))
    return s.add(whole(d), True)


def steckt(d):
    s = Scene((0.95, 0.8, -0.35), (0, 0, 1), (30, 14, 610, 396))
    s.add(whole(d))
    s.add(d.get("stecker", "kabel"), True, far(SOCKET, 34))
    c = tuple(d.m.socket.origin)
    s.arrow(add(c, far(SOCKET, 30)), add(c, far(SOCKET, 10)))
    return s


# ---------------------------------------------------------------- Bilder zu einzelnen Schritten
# Name: Seite in schritte.py und Nummer des Schritts.

AB = (0, 0, 1)  # im kopfüber stehenden Gerät nach unten, also in die Öffnung hinein
AUS, EIN = unit(SOCKET), unit((0, -1, 1))


def cyl(p, axis, r, h):
    from build123d import Plane, Solid

    return Solid.make_cylinder(r, h, Plane(p, z_dir=axis))


def cone(p, axis, r0, r1, h):
    from build123d import Plane, Solid

    return Solid.make_cone(r0, r1, h, Plane(p, z_dir=axis))


def slab(lo, hi):
    from build123d import Box, Pos

    return Pos(*[(a + b) / 2 for a, b in zip(lo, hi)]) * Box(*[b - a for a, b in zip(lo, hi)])


def iron(p, axis):
    """Lötkolben mit der Spitze bei p, der Griff liegt in Richtung axis."""
    return [cone(p, axis, 0.7, 2.6, 9), cyl(add(p, far(axis, 9)), axis, 2.6, 9),
            cyl(add(p, far(axis, 18)), axis, 4.6, 20)]


def screw(p, axis, length=8, r=1.25, head=2.3, high=1.6):
    """Schraube, Kopfunterseite bei p, eingedreht wird in Richtung axis."""
    back = tuple(-c for c in axis)
    return [cyl(p, axis, r, length), cyl(p, back, head, high)]


def insert(p, axis):
    return cyl(p, axis, 2.8, 5.7) - cyl(add(p, far(axis, -1)), axis, 1.5, 8)


def lötdraht(d, side, start, run=(0, 0, 0), length=16):
    c = tuple(d.m.socket.origin)
    a = add(add(c, (side * 1.4, 0, 0)), far(EIN, start))
    b = add(a, far(EIN, length))
    return d.b.swept([a, b, add(b, (side * 16, -3, 6))], 4, 1.7)[0]


def probe_1(d):
    s = Scene((-0.8, -1, 0.7), (0, 0, 1), (90, 26, 470, 392))
    s.add([d.m.prints["00-probe"][0]], True).add([slab((-36, -34, -2.4), (36, 52, 0))])
    s.name((19.5, 20, 25), "Teststück D00", (70, -30), "D00")
    return s.name((36, -34, 0), "Druckbett", (40, -8))


def probe_2(d):
    s = Scene((-0.8, -1, 0.7), (0, 0, 1), (120, 18, 520, 392))
    s.add(d.crop([d.m.prints["00-probe"][0]], (-20, -19, -1), (20, 9, 20)))
    x, y = -13, -10
    s.add([insert((x, y, 21), (0, 0, 1))], True).add(iron((x, y, 30), (0, 0, 1)), True)
    s.arrow((x, y, 20), (x, y, 14), 3)
    s.name((x + 2.8, y, 24), "M3-Mutter", (80, -10), "34")
    return s.name((x + 4, y, 9), "Dom", (96, -40))


def probe_3(d):
    s = Scene((-0.55, -1, 0.95), (0, 0, 1), (110, 24, 470, 392))
    s.add(d.crop([d.m.prints["00-probe"][0]], (-20, -19, -1), (20, 9, 20)))
    s.add([d.b.box((22.4, 12.4, 0.7), (8, -12, 15), 5)], True)
    s.add([d.b.box((22.4, 12.4, 0.5), (8, -12, 25), 5) - d.b.box((17, 8, 3), (8, -12, 25), 3)], True)
    s.arrow((8, -12, 13.6), (8, -12, 6), 3)
    s.name((19, -12, 15), "0,7-mm-Lehre", (50, -6))
    return s.name((19, -12, 25), "0,35-mm-Auflage", (50, -6), "37")


def probe_4(d):
    s = Scene((1, 0.34, -0.2), (0, 0, 1), (60, 20, 580, 392))
    o = (-55.25, -111, 0)
    s.add([d.m.prints["00-probe"][0]])
    s.add(d.get("06-riegel"), True, add(o, far(AUS, -34)))
    for name, k in (("05-fassung", 24), ("07-steckring", 46), ("08-griff", 58)):
        s.add(d.get(name), True, add(o, far(AUS, k)))
    c = add(tuple(d.m.socket.origin), o)
    s.arrow(add(c, far(AUS, -24)), add(c, far(AUS, -9)), 3)
    s.arrow(add(c, far(AUS, 21)), add(c, far(AUS, 5)), 3)
    s.name(add(c, add(far(AUS, -41), (0, 8, 8))), "Riegel D06", (40, -22), "D06")
    s.name(add(c, add(far(AUS, 24), (0, 8, 8))), "Fassung D05", (56, -34), "D05")
    s.name(add(c, add(far(AUS, 45), (0, 4, 4))), "Steckring D07", (40, -44), "D07")
    return s.name(add(c, add(far(AUS, 64), (0, -4, -4))), "Griff D08", (-60, 6), "D08")


def druck_1(d):
    s = Scene((-0.75, 1, 0.62), (0, 0, 1), (60, 14, 580, 352))
    part = d.m.prints["01-schale"][0]
    b = part.bounding_box()
    s.add([part], True)
    return s.add([slab((b.min.X - 14, b.min.Y - 14, b.min.Z - 3), (b.max.X + 14, b.max.Y + 14, b.min.Z))])


def druck_2(d):
    # Schnitt durch die Magnetnische in Drucklage: Display unten, Öffnung oben.
    up = unit(NORMAL)
    s = Scene((-1, 0, 0), up, (50, 60, 590, 372))
    m, tan = d.m, 0.26795
    s.add(d.crop(d.get("schale"), (50, -1, -1), (80, 148, 90)))
    line = [(-14, m.front - 14 * tan), (170, m.front + 170 * tan)]
    bed = line + [(y - 0.8, z + 3) for y, z in reversed(line)]
    s.add([d.b.prism(bed, 28).translate((65, 0, 0))])
    for i in range(8):
        y = m.cap + 2 + 5 * i
        z = m.front + y * tan
        s.add([cyl((62, y, z), up, 0.7, (z - m.h) / 0.9659)], True)
    for i in range(6):
        y = 113 + 5.6 * i
        z = y - 103.65
        s.add([cyl((62, y, z), tuple(-c for c in up), 0.7, (82.7 - z) / 0.9659)], True)
    s.name((62, m.cap + 22, m.front + (m.cap + 22) * tan - 3), "Stützen unter dem Dach", (-40, 54))
    s.name((62, 118, 40), "Stützen unter der Magnetnische", (-60, -120))
    return s.name((62, 8, m.front + 8 * tan + 2), "Druckbett", (-6, 46))


def druck_3(d):
    from build123d import Axis

    s = Scene((-0.3, -0.8, 1.5), (0, 0, 1), (30, 14, 610, 396))
    s.add([slab((-125, -125, -3), (125, 125, 0))])
    for name, x, y, turn, text, dy in (
        ("02-deckel", -44, 50, 0, "Deckel D02", 0), ("03-displayrahmen", -48, -74, 0, "Displayrahmen D03", 0),
        ("04-akkuschlitten", 86, 73, 90, "Akkuschlitten D04", 0), ("09-boxhalter", 42, -51, 90, "D09", 0),
        ("05-fassung", 84, -104, 0, "D05", 0), ("06-riegel", 84, -62, 0, "D06", 0),
        ("07-steckring", 74, -4, 90, "D07", 0), ("08-griff", 104, -4, 90, "D08", 0),
        ("11-schalter", 113, -62, 0, "D11", 0),
    ):
        part = d.m.prints[name][0].rotate(Axis.Z, turn)
        b = part.bounding_box()
        c = b.center()
        s.add([part.translate((x - c.X, y - c.Y, -b.min.Z))], True)
        s.label((x, y, 0), text, (0, 6), 15, part=text[-3:])
    return s


def druck_5(d):
    s = Scene((-0.3, -0.8, 1.5), (0, 0, 1), (60, 14, 580, 396))
    s.add([slab((-100, -80, -3), (100, 80, 0))])
    for name, y, text in (("10-sockel", 24, "Lichtsockel D10"), ("12-streuscheibe", -48, "Streuscheibe D12")):
        part = d.m.prints[name][0]
        b = part.bounding_box()
        c = b.center()
        s.add([part.translate((-c.X, y - c.Y, -b.min.Z))], True)
        s.label((0, y - (18 if name[:2] == "10" else -11), 12), text, (0, 6), 17, part=text[-3:])
    return s


def druck_4(d):
    s = Scene(**VORN)
    s.add(d.get("schale"))
    s.add(d.crop(d.get("schale"), (-70, 136.5, 9), (-59.5, 144.5, 84)), True)
    s.add(d.crop(d.get("schale"), (31, 136.5, 9), (38, 144.5, 84)), True)
    s.name((-65, 138, 14), "Schienen frei", (-60, -44))
    return s.name((-40, 0, 30), "85 Löcher frei", (-110, 50))


def einsaetze_1(d):
    s = Scene(**HINTEN)
    s.add(d.get("schale"))
    for x, y in d.m.lid_screws:
        s.add([insert((x, y, -42), AB)], True)
        s.arrow((x, y, -34), (x, y, -3), 2.6)
    x, y = d.m.lid_screws[0]
    s.add(iron((x, y, -48), (0, 0, -1)), True)
    s.name((x + 2.8, y, -39), "M3-Mutter", (54, -20), "34")
    return s.name((71.6, 88, 3), "Eckdom", (90, 10))


def einsaetze_2(d):
    s = Scene((-0.1, 0.42, -1), (0, 1, 0), (120, 14, 520, 396))
    s.add(d.get("schale"))
    for x, q in d.m.box_posts:
        s.ring((x, 10.5, q), 8)
    for x in (-70.75, -54.25, 54.5, 69.5):
        s.ring((x, 35, 13), 8)
    for x, y in d.m.frame_screws:
        s.ring((x, y, 77), 8)
    for x, y in d.m.slide_screws:
        s.ring((x, y, 9.3), 8)
    s.name((-60, 10.5, q), "2 am Gitter", (60, 40))
    s.name((-70.75, 35, 13), "4 an den Armen", (30, 0))
    s.name((-67.5, 100.2, 79), "2 am Display", (34, 0))
    s.name((67.5, 100.2, 79), "am Display", (-66, 16))
    return s.name((-64.9, 140.6, 9.3), "2 Schienen", (34, -10))


def einsaetze_3(d):
    s = Scene((-0.5, -1, 1), (0, 0, 1), (40, 70, 600, 372))
    s.add([d.m.prints["05-fassung"][0]], True, (-20, 0, 0))
    grip = d.m.prints["08-griff"][0]
    s.add([grip], True, (20, 0, -grip.bounding_box().min.Z))
    top = grip.bounding_box().max.Z - grip.bounding_box().min.Z - 1.3
    for x in (-8, 8):
        for y in (-10.4, 10.4):
            s.ring((x - 20, y, 5), 10)
    for x in (-12.7, 12.7):
        s.ring((x + 20, 0, top), 10)
    s.label((-20, 13.5, 0), "Fassung D05 · 4 Löcher", (0, -96), 18, part="D05")
    return s.label((20, 6.9, top), "Griff D08 · 2 Löcher", (10, -56), 18, part="D08")


def einsaetze_4(d):
    s = Scene(VORN["eye"], VORN["up"], (20, 14, 520, 396))
    s.add(d.get("schale"))
    s.add(d.crop(d.get("schale"), (-70, 136.5, 9), (-59.5, 144.5, 84)), True)
    s.add(d.crop(d.get("schale"), (31, 136.5, 9), (38, 144.5, 84)), True)
    s.add(d.get("04-akkuschlitten"), True, (0, 0, -96))
    s.arrow((-72, 120, -60), (-72, 120, -6))
    s.name((0, 141, -84), "Akkuschlitten D04", (70, -46), "D04")
    s.name((34, 138, 26), "Schiene", (-60, 70))
    return s.name((-65, 138, 12), "Schiene", (56, 26))


def einsaetze_5(d):
    s = Scene(VORN["eye"], VORN["up"], (20, 14, 520, 396))
    s.add(d.get("schale")).add(d.get("deckel"), True, (0, 0, -80))
    s.arrow((-73, 20, -72), (-73, 20, -8), 3)
    s.name((-60, 100, -80), "Deckel D02", (60, -50), "D02")
    return s.name((-79, 120, 30), "Schale D01", (30, 60), "D01")


def einsaetze_6(d):
    s = Scene((0.45, 1, 0.35), (0, 0, 1), (60, 14, 580, 396))
    s.add(d.get("schale"), True)
    for x, q in d.m.base_screws:
        s.ring((x, d.m.d, q), 9)
    x, q = d.m.light_hole
    s.name((x, d.m.d, q), "Loch für das Lichtkabel", (-46, 140))
    return s.name((-66.1, d.m.d, 26), "4 Löcher hinten", (-40, 96))


def lötseite(d, area=(60, 20, 580, 392)):
    return Scene((0.6, -1, 0.95), (0, 0, 1), area)


def magnet_1(d):
    s = lötseite(d, (120, 40, 520, 380))
    s.add(d.get("kontakt"), True)
    for side in (-1, 1):
        s.add([lötdraht(d, side, 6.6)], True)
    c = tuple(d.m.socket.origin)
    tip = lambda x: add(add(c, (x * 17.4, -3, 6)), far(EIN, 22.6))
    s.label(tip(-1), "+ Plus", (-12, -12), 20, "end").label(tip(1), "− Minus", (46, 10), 20, "start")
    return s.name(add(c, (-9, 0, 0)), "MPF", (-70, 20), "06")


def magnet_2(d):
    s = lötseite(d)
    s.add(d.get("05-fassung"), True)
    s.add(d.get("kontakt"), True, far(EIN, 24))
    for side in (-1, 1):
        s.add([lötdraht(d, side, 30.6, length=10)], True)
    c = tuple(d.m.socket.origin)
    s.arrow(add(c, far(EIN, 23)), add(c, far(EIN, 9)), 3)
    s.name(add(c, add((-9.5, 0, 0), far(EIN, 27))), "MPF", (-70, -6), "06")
    return s.name(tuple(d.m.socket.from_local_coords((-12, -11, 3))), "Fassung D05", (-50, 10), "D05")


def magnet_3(d):
    s = Scene((1, 0.34, -0.2), (0, 0, 1), (20, 20, 560, 392))
    s.add(niche(d, 74))
    s.add(d.get("fassung", "kontakt"), True, far(AUS, 32))
    s.add(d.get("06-riegel"), True, far(AUS, -36))
    c = tuple(d.m.socket.origin)
    for x in (-8, 8):
        for y in (-10.4, 10.4):
            at = d.m.socket.from_local_coords((x, y, 9.2))
            s.add(screw(add(tuple(at), far(AUS, -48)), AUS, 8, 1, 1.9), True)
    s.arrow(add(c, far(AUS, 26)), add(c, far(AUS, 5)))
    s.arrow(add(c, far(AUS, -30)), add(c, far(AUS, -12)))
    s.name(add(c, add(far(AUS, 32), (0, 9, 9))), "Fassung D05", (24, -30), "D05")
    s.name(add(c, add(far(AUS, -43), (0, -9, -9))), "Riegel D06", (-10, 60), "D06")
    return s.name(add(c, add(far(AUS, -58), (0, 7.5, 7.5))), "4 × M2 × 8", (60, -6), "35")


def magnet_4(d):
    s = Scene((0.35, 1, -0.75), (0, 0, 1), (110, 24, 470, 386))
    s.add(niche(d, 80)).add(d.get("fassung", "kontakt"), True)
    c = tuple(d.m.socket.origin)
    return s.name(add(c, (-14, 6, 6)), "bündig, keine Schraube", (90, -60))


def stecker_2(d):
    s = Scene((-0.9, 0.55, 0.12), (0, 0.5, 0.5), (24, 60, 616, 350))
    s.add(d.get("07-steckring"), True)
    s.add(d.get("EDAC MPM", "Federstift", "Loetstift"), True, far(AUS, 24))
    s.add(d.get("08-griff"), True, far(AUS, 50))
    c = tuple(d.m.socket.origin)
    s.add([cyl(add(c, far(AUS, 62)), AUS, 2.5, 30)], True)
    s.arrow(add(c, far(AUS, 21)), add(c, far(AUS, 9)))
    s.arrow(add(c, far(AUS, 48)), add(c, far(AUS, 32)))
    s.label(add(c, far(AUS, 2)), "Steckring D07", (0, 124), 18, part="D07")
    s.label(add(c, far(AUS, 26)), "MPM", (0, 92), 18, part="27")
    s.label(add(c, far(AUS, 57)), "Griff D08", (0, 136), 18, part="D08")
    return s.label(add(c, far(AUS, 82)), "Kabel", (0, 44), 18)


def stecker_3(d):
    s = Scene((-0.75, -0.7, 0.95), (0, 0.3, 0.9), (60, 30, 580, 384))
    s.add(d.get("07-steckring", "08-griff", "EDAC MPM", "Federstift"), True)
    c = tuple(d.m.socket.origin)
    s.add([cyl(add(c, far(AUS, 12.5)), AUS, 2.5, 22)], True)
    for x in (-12.7, 12.7):
        top = add(add(c, (x, 0, 0)), far(AUS, 0.8))
        s.add(screw(add(top, far(EIN, 20)), AUS, 8, 1, 1.8, 0.85), True)
        s.arrow(add(top, far(EIN, 10.5)), add(top, far(EIN, 1)), 3)
    s.name(add(add(c, (12.7, 0, 0)), far(EIN, 18)), "2 × M2 × 8, flacher Kopf", (-20, -100), "35")
    s.name(add(c, add((-15, 0, 0), far(AUS, 2))), "D07", (50, 30), "D07")
    return s.name(add(c, add((-15, 0, 0), far(AUS, 9))), "D08", (50, 40), "D08")


def usv_offen(d, cells, plate, area):
    s = Scene((-0.55, 1, 0.55), (0, 0, 1), area)
    s.add(d.get("ups", skip=("C-Winkel", "A-Winkel", "PMMA")), True)
    if cells is not None:
        s.add(d.get("zelle"), True, (0, cells, 0))
    if plate is not None:
        s.add(d.get("PMMA"), False, (0, plate, 0))
    return s


def akkuplatine_3(d):
    s = usv_offen(d, 40, 84, (30, 24, 560, 386))
    s.arrow((-16, 152, 48), (-16, 138, 48), 3)
    s.name((-51, 165, 58), "2 Zellen", (40, -110), "29")
    return s.name((-58, 224, 30), "Schutzplatte", (10, 42))


def akkuplatine_4(d):
    s = Scene((-0.35, -0.9, -0.95), (0, -1, 0), (40, 60, 520, 392))
    s.add(d.get("ups", skip=("C-Winkel", "A-Winkel")))
    for x in (-40.5, -43.2, -45.9, -48.6):
        s.add([cyl((x, 111.6, 72.4), (0, -1, 0), 1.25, 12)], True)
    return s.name((-40.5, 100, 72.4), "4 Kontaktstifte isolieren", (90, -14))


def kabelbild(d, bold, marks, left):
    s = Scene((0, 0, -1), (0, 1, 0), (left, 8, left + 418, 402))
    s.add(d.get(*INNEN))
    names = [n for n, _, _, k in d.m.parts if k == "leitung"]
    rest = [n for n in names if n not in bold]
    if rest:
        s.add(d.get(*rest))
    s.add(d.get(*bold), True)
    all_ = {"1": ((62, 84, 9), (-62, 0)), "2": ((30, 97, 9), (-14, -34)), "3": ((-25.7, 92, 9), (-40, 10)),
            "4": ((-56, 63, 9), (50, -20)), "5": ((-58, 30, 36), (54, 20)),
            "6": ((50, 87, 47), (52, 34)), "7": ((-45.5, 30.5, 36), (-46, 30))}
    for k in marks:
        s.number(all_[k][0], k[0], all_[k][1])
    return s


def kabel_1(d):
    s = kabelbild(d, ("Ladeeingang", "Ladekabel"), "12", 168)
    s.name((66, 114, 18), "Magnetbuchse", (-30, -50), "06")
    s.name((66, 40, 8), "Schutz 2", (-60, 40), "30")
    return s.name((-2, 110, 12), "USB-C", (30, -64), "31")


def kabel_2(d):
    s = kabelbild(d, ("H1-Kabel",), "3", 54)
    s.name((-25.7, 109, 12), "USB-A an H1", (150, -40), "32")
    return s.name((-25.7, 60, 16), "Steckadapter", (150, 30))


def kabel_3(d):
    s = kabelbild(d, ("I2C", "Tonleitung", "LED-Kabel", "Displaystrom"), "4567", 54)
    return s.name((-62, 44, 11), "Lagesensor", (54, 26), "08")


def kabel_4(d):
    s = Scene(VORN["eye"], VORN["up"], (40, 14, 560, 396))
    s.add(d.get(*INNEN, "leitung"))
    s.add(d.get("deckel"), True, (0, 0, -76))
    for x, y in d.m.lid_screws:
        if (x, y) != (71.6, 88):  # liegt im Bild unter dem Deckel
            s.ring((x, y, 2), 9)
    s.arrow((-73, 20, -68), (-73, 20, -14), 3)
    s.name((-71.6, 138.9, 2), "Dome frei lassen", (-6, -34))
    return s.name((60, 92, -76), "Deckel D02", (30, -14), "D02")


def innenkabel_4(d):
    s = Scene((-0.5, -0.75, -0.7), (0, 0, -1), (70, 110, 570, 340))
    s.add(d.get("C-Winkel"), True, (14, 0, 0)).add(d.get("A-Winkel"), True, (-6, 0, 0))
    s.label((11, 106.8, 8), "USB-C · ≤ 24 × 12 × 8 mm", (0, -96), 18, part="31")
    return s.label((-31, 104, 8), "USB-A · ≤ 14 × 13 × 9 mm", (0, 96), 18, part="32")


def sensor_2(d):
    s = Scene((0.75, 0.5, -1), (0, 0, -1), (20, 14, 580, 396))
    s.add(d.get("schale", *BUCHSE, "glas", "rahmen", "pi", "ton"))
    s.add(d.get("SHT45", "DS3231", "IIS2DULPX"), True)
    s.name((-62, 45, 11), "Lagesensor", (50, -70), "08")
    s.name((-72, 78, 14), "SHT45", (-20, -80), "23")
    return s.name((-72, 118, 14), "DS3231", (-70, -40), "24")


def j1(d):
    """Stecker J1 auf der Rückseite des Displays mit seinem Stromkabel"""
    plug = d.b.box((9, 7, 5), (0, 0, 0)).rotate(d.b.Axis.X, 15).translate(d.m.behind(-21.5, 21, 11.4))
    way = [d.m.behind(-21.5, *q) for q in ((24, 11.4), (31, 11.4), (31, 44))]
    return [plug, d.b.swept(way, 3, 3.2)[0]]


def dsi_1(d):
    s = Scene((-0.55, -0.85, -0.95), (0, 0, -1), (24, 40, 616, 372))
    s.add(d.get("glas"), True).add([d.m.tilt((214, 140, 3), -5, x=0, s=46)])
    s.name((-50, 8, 60), "Display, Glas unten", (-70, 30), "02")
    return s.name(add((40, 40, 66), far(NORMAL, 9)), "Rückseite oben", (60, -120))


def dsi_3(d):
    s = Scene((-0.55, -0.85, -0.95), (0, 0, -1), (24, 24, 616, 380))
    s.add(d.get("glas"))
    s.add([d.m.tilt((16, 0.6, 46), 12, x=-44, s=40), *j1(d)], True)
    s.name(add((-44, 38, 66), far(NORMAL, 44)), "Displayband", (50, -16))
    return s.name(d.m.behind(-21.5, 31, 38), "Stromkabel an J1", (-60, -10))


def rahmen_1(d):
    s = Scene((-0.55, -0.85, 0.95), (0, 0, 1), (24, 20, 616, 392))
    s.add(d.get("03-displayrahmen"), True)
    s.add(d.get("Silikonauflage"), True, far(NORMAL, -40))
    p = (-69, 50, 70)
    s.arrow(add(p, far(NORMAL, -36)), add(p, far(NORMAL, -5)), 3)
    s.name(add((-40, 8, 60), far(NORMAL, -40)), "Weiche Auflage", (-150, 44), "37")
    return s.name((-40, 8, 58), "Displayrahmen D03", (40, 40), "D03")


def rahmen_2(d):
    s = Scene((-0.55, -0.85, -0.95), (0, 0, -1), (24, 20, 616, 392))
    s.add(d.get("glas"), True).add(d.get("Silikonauflage", "03-displayrahmen"), True, far(NORMAL, 56))
    p = (-68, 50, 70)
    s.arrow(add(p, far(NORMAL, 48)), add(p, far(NORMAL, 5)), 3)
    s.name(add((40, 8, 58), far(NORMAL, 58)), "Displayrahmen D03", (-60, -90), "D03")
    return s.name((-50, 8, 60), "Display 02, Glas unten", (-30, 40), "02")


def rahmen_3(d):
    s = Scene((-0.55, -0.85, -0.95), (0, 0, -1), (24, 24, 616, 380))
    s.add(d.get("glas"), False).add(d.get("glasrahmen", "03-displayrahmen"), True)
    s.add([d.m.tilt((16, 0.6, 46), 12, x=-44, s=40), *j1(d)], True)
    s.name(add((-44, 38, 66), far(NORMAL, 44)), "Displayband", (50, -16))
    return s.name(d.m.behind(-21.5, 31, 38), "Stromkabel J1", (-60, -10))


def display_1(d):
    s = Scene(HINTEN["eye"], HINTEN["up"], (40, 30, 600, 380))
    s.add(d.get("schale", *BUCHSE), True).add([slab((-104, -22, d.m.h), (104, 172, d.m.h + 4))])
    s.name((-20, 60, 74), "Fenster staubfrei", (-20, -190))
    return s.name((-104, 120, 86), "weiche Unterlage", (-20, 34))


def auf_weg(name, parts, w):
    """Teile an einer Stelle des Wegs aus b_montage.py. w zählt die Stützpunkte von außen, 7.5 liegt mittig dazwischen."""
    from build123d import Axis

    way = json.loads((ROOT / "B-druck/punkte.json").read_text())["wege"][name]
    pts, i = way["punkte"], min(int(w), len(way["punkte"]) - 2)
    u, v, angle = [p + (q - p) * (w - i) for p, q in zip(pts[i], pts[i + 1])]
    move = [way["raster"] * (u * p + v * q) for p, q in zip(way["laengs"], way["quer"])]
    axis = Axis(tuple(way["drehpunkt"]), (1, 0, 0))
    return [p.rotate(axis, angle).translate(tuple(move)) for p in parts]


EINHEIT = ("glas", "glasrahmen", "03-displayrahmen")


def display_schnitt(d, w):
    """Schnitt am Keil, Öffnung oben, Front mit dem Gitter rechts."""
    s = Scene((1, 0, 0), (0, 0, -1), (30, 60, 560, 372))
    s.add(d.crop(d.get("schale"), (-90, -1, -1), (-62, 148, 90)))
    unit = d.crop(d.get(*EINHEIT), (-90, -1, 20), (-62, 160, 90))
    return s.add(auf_weg("Display im Rahmen", unit, w), True)


def display_2(d):
    s = display_schnitt(d, 4)
    s.arrow((-70, 52, -34), (-70, 80, -10), 3)
    s.name((-70, 104, 33), "hintere Kante zuerst", (20, 76))
    return s.name((-70, 66, 8), "Display im Rahmen", (-130, -84), "D03")


def display_3(d):
    s = display_schnitt(d, 10)
    s.arrow((-70, 76, 38), (-70, 48, 30), 3)
    s.ring((-70, 7.5, 54.8), 20)
    return s.name((-70, 7.5, 54.8), "Keil am Gitter", (-70, -150))


def display_4(d):
    # Senkrecht von unten, nur so sind beide Schrauben frei zu sehen.
    s = Scene((0, 0, -1), (0, 1, 0), (110, 12, 530, 398))
    s.add(d.get("schale", *BUCHSE)).add(d.get(*EINHEIT))
    s.add(d.get("Kopf M2,5 Rahmen"), True)
    for x, y in d.m.frame_screws:
        s.ring((x, y, 74), 11)
    s.name((-67.5, 100.2, 76), "M2,5 × 8", (40, -30), "35")
    return s.name((67.5, 100.2, 76), "M2,5 × 8", (-44, -30), "35")


BOXBLICK = dict(eye=(-0.4, -1, -0.62), up=(0, 0, -1))  # kopfüber, Blick auf die Membranen


def ton_1(d):
    s = Scene(BOXBLICK["eye"], BOXBLICK["up"], (40, 60, 600, 350))
    s.add(d.get("Lautsprecherbox", "Membran"), True)
    s.add(boxkabel(d, (-66, 17.2, 45), (-66, 17.2, 4), (-82, 17.2, 4)), True)
    return s.name((-82, 17.2, 4), "5 mm blank", (30, -60), "03")


def ton_2(d):
    s = Scene((-0.55, -1, 0.75), (0, 0, 1), (30, 50, 610, 380))
    s.add(d.get("09-boxhalter"))
    for strip in moosgummi(d, False):  # erst die zwei hinten, dann die zwei seitlichen
        way = (0, -34, 0)
        s.add([strip], True, way)
        c = tuple(strip.center())
        s.arrow(add(c, (0, -30, 0)), add(c, (0, -4, 0)), 2.4)
    s.name((58, 12, 33), "Boxhalter D09", (-20, -70), "D09")
    return s.name((51, -22, 10), "4 × Moosgummi, 2 mm", (-90, 70), "37")


def ton_3(d):
    s = Scene((-0.3, 1, -0.95), (0, 0, -1), (24, 24, 616, 392))
    s.add(front(d))
    for strip in moosgummi(d, True):  # zwei ans Gitter, zwei unter die Leisten
        c = tuple(strip.center())
        way = (0, 26, 0) if c[2] < 48 else (0, 0, -30)
        s.add([strip], True, way)
        s.arrow(add(c, tuple(0.85 * v for v in way)), add(c, tuple(0.15 * v for v in way)), 2.4)
    s.name((-44, 30, 24), "zwischen Reihe 3 und 4", (30, 96), "37")
    return s.name((22, 6, 21), "unter die Leisten", (-60, -84), "37")


def ton_4(d):
    s = Scene(BOXBLICK["eye"], BOXBLICK["up"], (30, 40, 610, 380))
    s.add(d.get(*BOX), True, (0, -30, 0)).add(d.get("09-boxhalter") + moosgummi(d, False))
    s.add(boxkabel(d, (-62, 17.2, 45), (-62, 17.2, 62)), True, (0, -30, 0))
    s.name((50, 20, 4), "Boxhalter D09", (-10, -40), "D09")
    return s.name((-62, -12.8, 60), "Kabel weg vom Boden", (-40, 26), "03")


def ton_5(d):
    # Stromkabel des Displays liegt flach auf dessen Rücken bis neben die ausgeklinkte Ecke der Box
    s = Scene((-0.35, 0.75, -1), (0, 0, -1), (24, 24, 616, 392))
    s.add(d.crop(d.get("schale", "rahmen", "glas"), (-80, -1, -1), (80, 74, 90)))
    way = [(-21.5, 24, 10.6), (-21.5, 30, 10.6), (-45.5, 30, 10.6), (-45.5, 30, 44)]
    s.add([d.b.swept([d.m.behind(*q) for q in way], 4, 3.2)[0]], True)
    s.add([d.b.box((9, 7, 5), (0, 0, 0)).rotate(d.b.Axis.X, 15).translate(d.m.behind(-21.5, 21, 8.6))], True)
    s.name(d.m.behind(-21.5, 21, 11), "Stromkabel vom Display", (90, 74), "02")
    return s.name(d.m.behind(-45.5, 30, 42), "Ecke der Box", (-60, -34), "02")


def box_schnitt(d, w, *innen):
    """Schnitt durch eine Leiste der Schale, Öffnung oben, Front mit dem Gitter rechts."""
    s = Scene((1, 0, 0), (0, 0, -1), (60, 40, 540, 380))
    lo, hi = (-60, -1, -1), (-22, 148, 90)
    s.add(d.crop(d.get("schale", *innen), lo, hi)).add(d.crop(moosgummi(d, True), lo, hi))
    return s.add(auf_weg("Lautsprecherbox", d.crop(tonteil(d), lo, hi), w), True)


def ton_6(d):
    s = box_schnitt(d, 3.6, "glas", "rahmen")
    s.arrow((-22, 42, -34), (-22, 42, 14), 3).arrow((-22, 42, 18), (-22, 30, 30), 3)
    return s.name((-22, 16, -22), "Box im Halter", (-190, -10), "D09")


def boxtausch_1(d):
    s = Scene(VORN["eye"], VORN["up"], (20, 14, 580, 396))
    s.add(d.get(*INNEN, "leitung")).add(d.get("deckel", "schalter"), True, (0, 0, -70))
    s.arrow((-73, 20, -12), (-73, 20, -58), 3)
    return s.name((-60, 143, -70), "Deckel D02", (-20, -24), "D02")


def boxtausch_4(d):
    s = Scene((-0.12, 1, -0.8), (0, 0, -1), (24, 24, 616, 392))
    s.add(d.get("schale", *BUCHSE, "glas", "rahmen", "pi", "ton", "sensor", "schutz", skip=("Steckadapter", "SHT45", "DS3231")))
    for x, q in d.m.box_posts:
        s.ring((x, 14.85, q), 17)
    x, q = d.m.box_posts[1]
    return s.name((x, 14.85, q), "frei von Kabeln", (-30, -96))


def boxtausch_5(d):
    s = Scene((-0.55, 1, -0.55), (0, 0, -1), (30, 40, 610, 392))
    s.add(front(d)).add(moosgummi(d, True)).add(tonteil(d))
    for x, q in d.m.box_posts:
        s.add(screw((x, 44, q), (0, -1, 0)), True)
        s.arrow((x, 17, q), (x, 34, q), 2.4)
    x, q = d.m.box_posts[0]
    return s.name((x, 45, q), "2 × M2,5 × 8", (20, 62), "35")


def boxtausch_6(d):
    s = box_schnitt(d, 3.6, "glas", "rahmen", "Pi 3B", "WM8960", "ups", "schlitten", "zelle")
    s.arrow((-22, 30, 14), (-22, 40, 2), 3).arrow((-22, 42, -2), (-22, 42, -40), 3)
    return s.name((-22, 16, -22), "Box im Halter", (-190, -10), "D09")


def ton_7(d):
    s = Scene((-0.55, 1, -0.55), (0, 0, -1), (30, 40, 610, 392))
    s.add(front(d)).add(moosgummi(d, True)).add(tonteil(d), True)
    for x, q in d.m.box_posts:
        s.add(screw((x, 44, q), (0, -1, 0)), True)
        s.arrow((x, 34, q), (x, 17, q), 2.4)
    x, q = d.m.box_posts[0]
    return s.name((x, 45, q), "2 × M2,5 × 8", (20, 62), "35")


def lichteinbau_1(d):
    s = Scene(SOCKEL["eye"], SOCKEL["up"], (20, 40, 620, 386))
    s.add(d.get("sockel")).add(d.get("led"), True, (0, 30, 0))
    for p in ((62.6, 62), (0, 73), (-62.6, 62)):
        s.arrow((p[0], 176, p[1]), (p[0], 156, p[1]), 3)
    s.name((62.6, 179, 54), "Anfang (IN), 3 LEDs", (-40, 84), "09")
    s.name((10, 179, 77), "16 LEDs", (-10, -40), "09")
    return s.name((-62.6, 179, 54), "3 LEDs", (-14, 70), "09")


def lichteinbau_2(d):
    s = Scene(SOCKEL["eye"], SOCKEL["up"], (20, 40, 620, 386))
    s.add(d.get("sockel", "led")).add(d.get("scheibe"), True, (0, 30, 0))
    for x in (62.6, -62.6):
        s.arrow((x, 180, 56), (x, 160, 56), 3)
    s.name((0, 184, 73), "Streuscheibe D12", (30, 70), "D12")
    return s.name((0, 158, 20), "Lichtsockel D10", (60, 60), "D10")


def lichteinbau_3(d):
    s = Scene((0.75, 1, 0.55), (0, 0, 1), (20, 14, 620, 396))
    s.add(d.get("schale", "fassung", "kontakt"))
    s.add(d.get("sockel", "scheibe"), True, (0, 46, 0))
    x, q = d.m.light_hole
    s.add([cyl((x, 193, q), (0, -1, 0), 1.4, 36)], True)
    for a, b in d.m.base_screws:
        s.add(screw((a, 226, b), (0, -1, 0), 12), True).arrow((a, 212, b), (a, 200, b), 2.2)
    s.name((x, 168, q), "4 Adern durch das Loch", (-30, 110), "20")
    return s.name((33.6, 228, 26), "4 × M2,5 × 12", (-30, 60), "35")


PLATINE = ("Pi 3B", "USB und RJ45", "GPIO")


def pi_1(d):
    s = Scene(HINTEN["eye"], HINTEN["up"], (20, 14, 580, 396))
    s.add(d.get("schale", *BUCHSE, "glas", "rahmen", "ton", "sockel"))
    s.add(d.get(*PLATINE), True, far(NORMAL, 96))
    for x in (-37.8, 20.2):
        p = (x, 78, 62)
        s.arrow(add(p, far(NORMAL, 82)), add(p, far(NORMAL, 8)), 2.8)
    return s.name(add((43, 50, 40), far(NORMAL, 96)), "Pi ohne HAT", (-60, -14), "01")


def pi_2(d):
    s = Scene(HINTEN["eye"], HINTEN["up"], (20, 14, 580, 396))
    s.add(d.get("schale", *BUCHSE, "glas", "rahmen", "ton", "sockel")).add(d.get(*PLATINE), True)
    down = tuple(-c for c in unit(NORMAL))
    for seat in stützen(d, 16.5):
        x, y, _ = seat
        s.add(screw(add(seat, far(NORMAL, 76)), down, 6), True)
        s.arrow(add(seat, far(NORMAL, 68)), add(seat, far(NORMAL, 2)), 2.2)
        order = {(-1, 1): "1", (1, -1): "2", (1, 1): "3", (-1, -1): "4"}[(1 if x > 0 else -1, 1 if y > 50 else -1)]
        s.label(add(seat, far(NORMAL, 76)), order, (-16, 4), 20)
    return s.name(add(stützen(d, 16.5)[0], far(NORMAL, 76)), "4 × M2,5 über Kreuz", (-40, -64))


def pi_3(d):
    s = Scene((0.45, 0.7, -1.2), (0, 0, -1), (30, 14, 610, 396))
    lo, hi = (-66, 20, -1), (6, 90, 90)
    s.add(d.crop(d.get("glas", "rahmen", *PLATINE), lo, hi))
    s.add([d.m.tilt((0.8, 16, 12), 9.5, x=-46), d.m.tilt((7, 16, 0.8), 21, x=-42.6)], True)
    return s.name((-46, 55, 54), "Displayband", (-40, -110))


def im_geraet(d, *extra):
    s = Scene(HINTEN["eye"], HINTEN["up"], (20, 14, 580, 396))
    return s.add(d.get("schale", *BUCHSE, "glas", "rahmen", "ton", "sockel", *extra))


def hat_3(d):
    s = im_geraet(d, *PLATINE)
    s.add(d.get("WM8960"), True)
    return s.name((25, 32, 36), "Audio-HAT", (-70, -120), "03")


def laut_4(d):
    s = im_geraet(d, *PLATINE, "WM8960")
    s.add(d.get("Steckadapter"), True, far(NORMAL, 70))
    for x in (-30, 14):
        p = (x, 58, 45)
        s.arrow(add(p, far(NORMAL, 62)), add(p, far(NORMAL, 8)), 2.8)
    return s.name(add((-8.8, 51, 21.7), far(NORMAL, 70)), "Steckadapter", (-150, -70))


def platinen_2(d):
    s = im_geraet(d, "pi")
    s.add(d.get("IIS2DULPX", "schutz"), True, (0, 0, -40))
    for x in (-70.75, -54.25, 54.5, 69.5):
        s.add(screw((x, 35, -48), AB, 6), True)
    s.arrow((-62.5, 45, -26), (-62.5, 45, 6), 2.8).arrow((62, 48, -30), (62, 48, 4), 2.8)
    s.name((-73, 45, -28), "Lagesensor", (24, 48), "08")
    s.name((52, 56, -30), "Schutz 2", (-40, -44), "30")
    return s.name((-70.75, 35, -49), "je 2 × M2,5 × 6", (30, -44), "35")


def platinen_3(d):
    s = Scene((0.75, 0.5, -1), (0, 0, -1), (20, 14, 580, 396))
    s.add(d.get("schale", *BUCHSE, "glas", "rahmen", "pi", "ton", "sockel", "sensor", skip=("SHT45", "DS3231")))
    s.add(d.get("SHT45", "DS3231"), True, (30, 0, -46))
    for y in (78, 118):
        s.arrow((-44, y, -22), (-70, y, 12), 2.8)
    s.name((-42, 78, -34), "SHT45", (-10, -70), "23")
    return s.name((-42, 118, -34), "DS3231", (-60, -40), "24")


def schlitten_1(d):
    s = Scene((-0.75, 1, 0.42), (0, 0, 1), (100, 40, 620, 384))
    s.add(d.get("ups", "zelle", skip=("C-Winkel", "A-Winkel")))
    s.add(d.get("04-akkuschlitten"), True, (0, 58, 0))
    for x in (3, -55):
        for z in (72.5, 23.5):
            s.add(screw((x, 236, z), (0, -1, 0)), True).arrow((x, 226, z), (x, 204, z), 2.4)
    s.name((3, 237, 72.5), "4 × M2,5 × 8", (-24, -60), "35")
    s.name((22, 199, 80), "Akkuschlitten D04", (0, -50), "D04")
    return s


def schlitten_3(d):
    s = Scene((-0.4, -0.55, -1), (0, 0, -1), (30, 40, 560, 380))
    s.add(d.get("ups", "zelle", skip=("C-Winkel", "A-Winkel"))).add(d.get("04-akkuschlitten"), True)
    s.name((-66, 138, 6.2), "Laschen", (-4, -50))
    s.name((-44.5, 106, 14), "Schalter", (90, 66))
    s.name((-25.7, 105, 21), "USB-A", (-70, 118))
    return s.name((-8.9, 109, 20), "USB-C", (-90, 80))


def schlitten_4(d):
    s = usv_offen(d, 0, 0, (30, 30, 560, 386))
    return s.add(d.get("04-akkuschlitten"), True, (0, 0.2, 0))


def akku_1(d):
    s = Scene(VORN["eye"], VORN["up"], (20, 14, 560, 396))
    s.add(d.get("schale", *BUCHSE, "glas", "rahmen", "pi", "sensor", "schutz", "ton", "sockel"))
    s.add(d.get("ups", "zelle", "04-akkuschlitten", skip=("C-Winkel", "A-Winkel")), True, (0, 0, -96))
    s.arrow((-72, 120, -60), (-72, 120, -6))
    s.name((34, 141, -60), "Akkuschlitten D04", (46, -8), "D04")
    s.name((34, 138, 40), "Schiene", (-60, 50))
    return s.name((-65, 138, 12), "Schiene", (56, 26))


def akku_2(d):
    s = Scene(VORN["eye"], VORN["up"], (20, 14, 560, 396))
    s.add(d.get("schale", *BUCHSE, "glas", "rahmen", "pi", "sensor", "schutz", "ton", "sockel"))
    s.add(d.get("ups", "zelle", "04-akkuschlitten", skip=("C-Winkel", "A-Winkel")))
    for x, y in d.m.slide_screws:
        s.add(screw((x, y, -36), AB, 10), True).arrow((x, y, -24), (x, y, 1), 3)
    return s.name((32.8, 140.6, -36), "2 × M2,5 × 10", (40, -10), "35")


def akku_3(d):
    s = Scene((-0.2, -0.45, -1), (0, 0, -1), (40, 60, 600, 392))
    s.add(d.crop(d.get("schale"), (-80, 84, -1), (38, 148, 60)))
    s.add(d.get("ups", "zelle", "04-akkuschlitten", skip=("C-Winkel", "A-Winkel")), True)
    for p, text, shift in (((14.9, 109, 19), "BOOT", (-70, 60)), ((-8.9, 109, 20), "USB-C", (-90, 92)),
                           ((-25.7, 106, 21), "USB-A", (-90, 126)), ((-44.5, 107, 14), "Schalter", (-70, 162))):
        s.name(p, text, shift)
    return s


def akku_4(d):
    s = Scene((1, 0, 0), (0, 0, 1), (30, 40, 610, 380))
    window = ((-34, 20, -1), (-2, 148, 87))
    s.add(d.crop(d.get("schale"), *window))
    s.add(d.crop(d.get("glas", "pi", "ups", "zelle", "04-akkuschlitten",
                       skip=("C-Winkel", "A-Winkel")), *window), True)
    s.name((-2, 51, 29.9), "Steckadapter", (-60, 84))
    s.name((-2, 112, 50), "Akkuplatine", (-40, -190), "28")
    return s


def rueckenlage(d, eye, area):
    parts = d.get("schale", "glas", "pads", *HINTERN, "fassung", "kontakt", "pi", "ups", "zelle", "schlitten",
                  "rahmen", "sensor", "schutz", skip=("C-Winkel", "A-Winkel", "Touch Display 2", "Pi-Gewindestuetze"))
    return Scene(eye, (0, -1, 0), area).add(parts, True)


def power_2(d):
    return rueckenlage(d, (-0.6, -0.42, 1), (20, 60, 290, 340))


def power_2b(d):
    s = rueckenlage(d, (0.5, -0.42, -1), (340, 60, 610, 340))
    return s.name((-44.5, 107, 13), "Schalter", (20, 90))


def power_4(d):
    s = Scene((-0.35, -0.9, -0.95), (0, -1, 0), (40, 60, 540, 380))
    s.add(d.get("ups", "zelle", skip=("C-Winkel", "A-Winkel")))
    s.add(d.get("A-Winkel"), True, (0, 0, -34))
    s.arrow((-25.7, 107, 14), (-25.7, 107, -10), 3.4)
    s.name((-25.7, 104, -20), "2  USB-A ziehen", (70, 10), "32")
    return s.name((-44.5, 107, 14), "1  Schalter OFF", (-70, 126))


def laden_1(d):
    s = Scene((0.95, 0.8, -0.35), (0, 0, 1), (30, 14, 560, 396))
    s.add(whole(d)).add(d.get("stecker", "kabel"), True, far(AUS, 34))
    c = tuple(d.m.socket.origin)
    return s.arrow(add(c, far(AUS, 30)), add(c, far(AUS, 10)))


def rueck_3(d):
    s = Scene((0.95, 0.8, -0.35), (0, 0, 1), (30, 14, 560, 396))
    s.add(whole(d)).add(d.get("stecker", "kabel"), True, far(AUS, 34))
    c = add(tuple(d.m.socket.origin), (0, -12, -12))
    return s.arrow(add(c, far(AUS, 10)), add(c, far(AUS, 32)), 3.4)


def ziehen(d):
    s = Scene((0.95, 0.8, -0.35), (0, 0, 1), (30, 14, 560, 396))
    s.add(whole(d)).add(d.get("stecker", "kabel"), True, far(AUS, 22))
    return s.arrow((55.25, 231, -15), (55.25, 262, -15))


def deckelstueck(d):
    # Nur die Ecke des Deckels um den Schaltschieber, die Innenseite zeigt nach oben.
    return d.crop(d.get("deckel"), (-76.4, 84, -1), (4, 126, 9))


def schieber_1(d):
    s = Scene((-0.35, -0.9, 1.05), (0, 0, 1), (30, 40, 610, 380))
    s.add(deckelstueck(d))
    s.add(d.get("11-schalter"), True, (36, 0, 0))
    y = d.m.lever.Y
    s.arrow((-26, y, 4), (-39, y, 4), 3.4)
    s.name((-8.5, y - 3, 17), "Schaltschieber D11", (-30, -44), "D11")
    s.name((-57.6, y - 6, 5.5), "Anschlag", (-40, -70))
    s.name((-40, y + d.m.slide_key, 4.1), "Rippe", (44, -44))
    return s.name((-46, y - 9.4, 5.5), "Schienen", (-60, 84))


def schieber_2(d):
    s = Scene((-0.35, -0.9, 1.05), (0, 0, 1), (30, 40, 610, 380))
    s.add(deckelstueck(d))
    s.add([d.m.switch_slide(d.m.slide_stop)], True)
    y = d.m.lever.Y
    s.name((d.m.slide_stop + 3, y - 3.5, 17), "Gabel", (70, -40))
    return s.name((-57.2, y - 6, 5.3), "am Anschlag = 0", (-20, -84))


def schieber_3(d):
    # Kante der Akkuplatine mit Schalter und USB-A, wie sie zur Öffnung zeigt
    s = Scene((-0.25, -0.75, -1), (0, 0, -1), (50, 60, 590, 330))
    s.add(d.crop(d.get("ups", skip=("C-Winkel", "A-Winkel", "OFF ON", "Schalterhebel")),
                 (-58.6, 98, 8), (-14, 114, 40)))
    s.add(d.get("OFF ON", "Schalterhebel"), True)
    x, y, z = d.m.lever
    s.arrow((x + 9, y, z - 2), (x + 2.4, y, z - 2), 3.4)
    s.name((x, y - 1.2, z + 1), "Hebel zur Ecke = OFF", (50, -56), "28")
    return s.name((-25.7, 101, 24), "USB-A", (-40, 90))


def schieber_4(d):
    # Schnitt längs durch Fenster und Gabel, das Gerät steht kopfüber.
    s = Scene((0, -1, 0), (0, 0, -1), (60, 20, 580, 384))
    y = d.m.lever.Y
    window = ((-68, y, -1), (-22, y + 10, 32))
    s.add(d.crop(d.get("deckel", "ups", skip=("Schalterhebel", "C-Winkel", "A-Winkel")), *window))
    s.add(d.crop(d.get("schalter", "Schalterhebel"), *window), True)
    pen = (d.m.lever.X - 3, y + 1, 4.1)
    s.add([cone(pen, (0, 0, -1), 0.4, 1.6, 6), cyl(add(pen, (0, 0, -6)), (0, 0, -1), 1.6, 9)], True)
    s.name((d.m.lever.X, y, 15), "Hebel", (110, -20), "28")
    s.name((d.m.lever.X - 3.4, y, 9), "Gabel", (-110, 20), "D11")
    s.name((-28, y, 1.5), "Deckel D02", (-10, -60), "D02")
    return s.name(add(pen, (0, 0, -12)), "Stift", (-60, 0))


def schieber_5(d):
    s = Scene((-0.12, 0.3, -1), (0, 1, 0), (40, 40, 600, 380))
    s.add(d.crop(d.get("deckel"), (-76.4, 88, -1), (-16, 128, 3)), True)
    s.add([d.m.switch_slide(d.m.lever.X)])
    a, b = d.m.window
    y = d.m.lever.Y
    s.name((a - 6, y + 3, 0), "0 = aus", (30, -60))
    s.name((b + 5.5, y + 3, 0), "I = ein", (-30, -60))
    s.label(((a + b) / 2, y - 14, 0), "einschalten", (0, 0), 18)
    return s.arrow((a + 1, y - 9, -0.5), (b - 1, y - 9, -0.5), 3)


def deckel_1(d):
    s = Scene((-0.35, -0.9, 1.05), (0, 0, 1), (20, 14, 580, 396))
    s.add(d.get("deckel"))
    # Moosgummi am Rand des Deckels. Lücken an den harten Auflagen der Schale: vorn bei X ±26 bis 34, seitlich bei
    # Y 46 bis 54 und neben der Magnetnische. Vorn links bleibt die Kerbe frei.
    s.add([slab((a, 3.3, 3), (b, 5.3, 4)) for a, b in ((-53, -35), (-25, 25), (35, 60))], True)
    s.add([slab((x, a, 3), (x + 2, b, 4)) for x, a, b in ((-76.4, 16, 45), (-76.4, 55, 128), (74.4, 16, 45), (74.4, 55, 78))], True)
    s.name((-75.4, 90, 4), "Moosgummi", (-20, -70), "37")
    s.name((30, 4.3, 3), "hier frei", (20, 60))
    s.name((-61, 4, 1), "Kerbe frei", (-6, 70))
    return s.name((-75.4, 50, 3), "hier frei", (-30, 96))


def deckel_2(d):
    s = Scene(VORN["eye"], VORN["up"], (20, 14, 580, 396))
    s.add(d.get(*INNEN, "leitung")).add(d.get("deckel", "schalter"), True, (0, 0, -70))
    s.arrow((-73, 20, -62), (-73, 20, -8), 3)
    s.name((-60, 143, -70), "Deckel D02", (-20, -24), "D02")
    return s.name((56, 104, -68), "Aussparung zur Magnetnische", (-30, -64))


def deckel_3(d):
    s = Scene(VORN["eye"], VORN["up"], (20, 30, 580, 396))
    s.add(d.get("schale", *BUCHSE, "sockel")).add(d.get("deckel", "schalter"), True)
    for (x, y), order in zip(d.m.lid_screws, "1342"):
        s.add([cone((x, y, -36), AB, 3, 1.5, 1.6), cyl((x, y, -34.4), AB, 1.5, 6.4)], True)
        s.arrow((x, y, -26), (x, y, -3), 2.6)
        s.label((x, y, -31), order, (-17, 6), 20)
    return s.name((71.6, 88, -34), "4 × M3 × 8 Senkkopf", (16, -50), "35")


def deckel_4(d):
    s = Scene((-0.5, 0.95, -0.85), (0, 0, -1), (90, 30, 560, 370))
    s.add(whole_ohne_pads(d)).add(d.get("pads", "padboden"), True)
    s.name((30, 12, -1.9), "4 am Deckel", (-60, -56), "36")
    return s.name((-66.4, 159.9, 76.9), "4 am Lichtsockel", (-6, 60), "36")


def deckel_5(d):
    # Blick auf den Deckel, die Front unten im Bild
    s = Scene((-0.08, 0.25, -1), (0, 1, 0), (110, 24, 540, 380))
    s.add(whole_ohne_pads(d)).add(d.get("padboden"), True)
    for a, b, text, shift in (((-62, 118), (0, 118), "62", (0, -8)), ((0, 118), (30, 118), "30", (0, -8)), ((30, 0), (30, 12), "12", (-18, 6)), ((-54, 0), (-54, 135), "135", (-24, 40))):
        a, b = (*a, -0.5), (*b, -0.5)
        s.arrow(a, b, 2).arrow(b, a, 2)
        s.label(tuple((u + v) / 2 for u, v in zip(a, b)), text, shift, 20)
    s.label((0, -4, 0), "Front", (0, 26), 18)
    return s.name((56, 122, 0), "Magnetnische", (-40, -30))


def _usba(d, *way):
    # Der USB-A-Stecker vor seiner Buchse, das Gerät steht kopfüber
    s = Scene((-0.3, -0.8, -1.1), (0, 0, -1), (50, 50, 590, 370))
    s.add(d.crop(d.get("ups", skip=("C-Winkel", "A-Winkel")), (-58.6, 98, 8), (-6, 114, 40)))
    s.add(d.get("A-Winkel"), True, (0, -4, -22))
    s.arrow(*way, 3.4)
    return s.name((-20, 104, -10), "USB-A-Stecker", (60, -30), "32")


def schieber_6(d):
    return _usba(d, (-37, 104, 10), (-37, 104, -10))


def deckel_6(d):
    return _usba(d, (-37, 104, -10), (-37, 104, 10))


def whole_ohne_pads(d):
    return d.get("schale", "deckel", "schalter", "deckelschraube", "fassung", "kontakt", *HINTERN)


def lagen_2(d):
    s = Scene((1, 0, 0), (0, 0, 1), (16, 200, 330, 352))
    return s.add(whole(d)).add(d.get("stecker"), True).add([d.m.external["liegend"]], True)


def lagen_2b(d):
    s = Scene((1, 0, 0), (0, -1, 0), (372, 100, 624, 352))
    return s.add(whole(d)).add(d.get("stecker"), True).add([d.m.external["ruecken"]], True)


def lagen_4(d):
    return Scene((-1, 0, 0), (0, -1, 0), (240, 50, 430, 360)).add(whole(d), True)


def temperatur_4(d):
    luft = d.b.PrintB(d.b.Parameters(vents=True))
    luft.cover()
    s = Scene((-0.5, -1, 1.1), (0, 0, 1), (60, 30, 580, 372))
    return s.add([luft.prints["02-deckel"][0]], True)


UEBERBLICK = (
    (("schale", "pads", "ton", *HINTERN), (), 0, "A", (0, 6, -20), "Schale D01", "D01"),
    (("glas",), (), -96, "B", (0, 6, -80), "", ""),
    (("03-displayrahmen",), (), -128, "B", (0, 6, -80), "", ""),
    (("pi",), (), -168, "C", (0, 40, -140), "", ""),
    (("ups", "zelle", "04-akkuschlitten"), ("C-Winkel", "A-Winkel"), -262, "D", (-20, 104, -240), "", ""),
    (("deckel", "schalter"), (), -330, "E", (0, 3, -330), "", ""),
)


def ueberblick_n(d, key):
    s = Scene((-0.95, -0.5, -0.62), (0, -1, 0), (14, 20, 626, 366))
    spot = None
    for kinds, skip, z, letter, p, _, _ in UEBERBLICK:
        s.add(d.get(*kinds, skip=skip), letter == key, (0, 0, z))
        if letter == key:
            spot = p
    return s.number(spot, key, (0, -34))


def ueberblick_1(d):
    return ueberblick_n(d, "A")


def ueberblick_2(d):
    return ueberblick_n(d, "B")


def ueberblick_3(d):
    return ueberblick_n(d, "C")


def ueberblick_4(d):
    return ueberblick_n(d, "D")


def ueberblick_5(d):
    return ueberblick_n(d, "E")


def sicherheit_2(d):
    s = Scene(VORN["eye"], VORN["up"], (20, 14, 560, 396))
    s.add(d.get("schale", *BUCHSE, "glas", "rahmen", "pi", "sensor", "schutz", "ton", "sockel"))
    s.add(d.get("ups", "04-akkuschlitten", skip=("C-Winkel", "A-Winkel")), True, (0, 0, -84))
    s.add(d.get("zelle"), True, (0, 0, -84))
    s.arrow((-72, 120, -6), (-72, 120, -60))
    return s.name((34, 141, -50), "Schlitten mit Zellen", (30, -8), "D04")


SCHRITTE = [
    f for name, f in list(globals().items())
    if callable(f) and name.rstrip("b").rpartition("_")[2].isdigit() and "_" in name
] + [ziehen]

# Kleine Bilder der Druckteile für die Teileliste, in Drucklage auf 144 × 104.
TEILE = {
    "00-probe": (-0.8, -1, 0.7),
    "01-schale": (-0.75, 1, 0.62),
    "02-deckel": (-0.5, -1, 1.1),
    "03-displayrahmen": (-0.5, -1, 1.1),
    "04-akkuschlitten": (-0.5, -1, 1.1),
    "05-fassung": (-0.5, -1, 1),
    "06-riegel": (-0.5, -1, 1),
    "07-steckring": (-0.5, -1, 1),
    "08-griff": (-0.6, -1, 0.8),
    "09-boxhalter": (-0.5, -1, 1),
    "10-sockel": (-0.5, -1, 1.1),
    "11-schalter": (-0.6, -1, 0.75),
    "12-streuscheibe": (-0.5, -1, 1.1),
}


def druckteil(d, name):
    s = Scene(TEILE[name], (0, 0, 1), (3, 3, 141, 101), 1.3)
    return s.add([d.m.prints[name][0]], True)


SCENES = [
    liegend, aufrecht, ruecken, unten, probe, druck, einsaetze, ueberblick, fuehler, magnet,
    stecker, displayrahmen, display, lautsprecher, lichtsockel, pi, platinen, schlitten, akku,
    kabelplan, deckel, usv, buchse, seite, seite_ruecken, steckt,
]


@functools.cache
def geraet():
    return Device()


def work(name):
    device = geraet()
    scene = druckteil(device, name) if name in TEILE else globals()[name](device)
    art = scene.svg()
    return name, art


def main():
    order = [s.__name__ for s in SCENES + SCHRITTE] + list(TEILE)
    names = sys.argv[1:] or order
    data = json.loads(OUT.read_text()) if OUT.exists() else {}
    with ProcessPoolExecutor(max_workers=6) as pool:
        for name, art in pool.map(work, names):
            data[name] = art
            print(name, len(art), "Zeichen", flush=True)
    OUT.parent.mkdir(exist_ok=True)
    data = {k: data[k] for k in order if k in data}
    OUT.write_text(json.dumps(data, ensure_ascii=False, indent=1) + "\n")


if __name__ == "__main__":
    main()
