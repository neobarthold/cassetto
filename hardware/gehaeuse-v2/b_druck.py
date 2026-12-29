"""Cassetto B · parametrischer Drucksatz. Maßstab 1:1, mm, X rechts, Y hinten, Z oben.
Abgeleitet von Emiel Janson, Mello · CC BY-NC-SA. Ausführen mit Python 3.12 -I.
"""

import argparse
import base64
import importlib.util
import json
import math
import struct
import sys
import zipfile
from dataclasses import dataclass
from itertools import combinations
from pathlib import Path
from xml.sax.saxutils import escape

import numpy as np
import trimesh
from build123d import (
    Axis,
    Compound,
    Edge,
    Plane,
    Solid,
    Vector,
    Wire,
    Polygon,
    chamfer,
    export_step,
    extrude,
    fillet,
)

ROOT = Path(__file__).resolve().parent


def local(name):
    spec = importlib.util.spec_from_file_location(name, ROOT / (name + ".py"))
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


m = local("cassetto")
box, cyl, prism, rounded = m.box, m.cyl, m.prism, m.rounded
C, S, TAN = m.C, m.S, m.TAN
blue, night, ivory, rose, brass, metal, green = (
    "8cb5d3",
    "253951",
    "fff1d8",
    "d96c4b",
    "ffb546",
    "b2bec6",
    "337969",
)
COPY = "Cassetto B · nach Mello von Emiel Janson · CC BY-NC-SA"
PATTERN = "PETG · 0.4 mm nozzle · 0.20 mm layers · 5 walls · 6 top/bottom · 30% gyroid"


@dataclass(frozen=True)
class Parameters:
    depth: float = 147
    height: float = 88
    fit: float = 0.25  # Spiel je Seite
    pilot: float = 2.0  # Kernloch M2,5 vor dem Gewindeschnitt
    pad: float = 1.9
    bevel: float = 36
    port_x: float = 55.25
    d_x: float = -58.5  # linke Kante der D
    d_top: float = 76  # Pogo-Kante der D, Stecker zeigen zum Deckel
    wall: float = 3
    lid: float = 3
    lid_fit: float = 0.3  # Spalt rundum am Deckel
    arm_y: float = 35  # Schraubachse der beiden Platinenarme
    foam: float = 0.4  # verpresstes Moosgummi auf der Deckelauflage
    slide_fit: float = 0.3  # Spalt um den Schaltschieber in seinen Schienen
    lever_play: float = 0.5  # Luft je Seite zwischen Gabel und Schalterhebel
    insert_d: float = 4.0  # Loch für M3-Einpressmutter, z. B. 5,7 mm lang
    vents: bool = False
    # Lautsprecherbox aus dem Set des Audio-HAT, Händlermaße. Sie klemmt ohne Kleber im Halter.
    box_w: float = 100
    box_h: float = 45
    box_t: float = 21
    box_foam: float = 1.5  # 2 mm Moosgummi vorn, hinten und seitlich, verpresst
    box_dip: float = 1  # Mulde vor den Membranen in der 3 mm dicken Front
    box_cone: float = 1  # so weit dürfen die Membranen vorstehen
    box_deep: float = 22.5  # größte Tiefe samt Membranen, damit die Box am Rand der Öffnung vorbeikommt
    box_more: tuple = (1, 1.5, 1)  # so viel größer darf die Box in Breite, Höhe und Tiefe sein
    box_less: tuple = (0.5, 1, 0.5)  # und so viel kleiner
    sensor_pitch: float = 16.0  # Soldered 333363: Löcher Ø 3,2, je 3 mm vom Rand
    cable_d: float = 5
    cable_exit: float = 12.5
    glass: float = 0.7
    gasket: float = 0.35
    base: float = 11  # Tiefe des Lichtsockels hinter der Rückwand
    base_lip: float = 2  # so weit bleibt der Rand über der Lichtrinne zurück
    strip_w: float = 12  # Breite des LED-Streifens, 144 LEDs/m
    led_pitch: float = 1000 / 144


def pill(w, h, t, z):
    return box((w, h, t), (0, 0, z), h / 2 - 0.01)


def span(x, y, z):
    """Quader aus Grenzen, Reihenfolge beliebig."""
    lims = [sorted(v) for v in (x, y, z)]
    return box([b - a for a, b in lims], [(a + b) / 2 for a, b in lims])


def prismy(points, y0, y1):
    """Profil in XZ, entlang Y extrudiert."""
    base = Plane((0, (y0 + y1) / 2, 0), x_dir=(1, 0, 0), z_dir=(0, -1, 0))
    return extrude(base * Polygon(*points, align=None), amount=(y1 - y0) / 2, both=True)


def swept(points, r, diam):
    path = rounded(points, r)
    lead = Solid.sweep(
        Wire.make_circle(diam / 2, Plane(points[0], z_dir=path % 0)), path
    )
    return lead, path.length


def turn(shape, angle, axis=Axis.X):
    return shape.rotate(axis, angle) if angle else shape


def vol(sh):
    return sum(s.volume for s in sh.solids())


class PrintB(m.Model):
    def __init__(self, p):
        # Dach und Display sitzen 1 mm weiter hinten und höher als bei Mello, das gibt der Box Luft.
        self.back = 1.0
        self.mid = m.GLASS_CENTRE + self.back / C
        super().__init__(m.VARIANTS["B"], round((p.depth - m.D0) * 10))
        self.p = p
        self.up = p.height - self.h
        self.h, self.cap = p.height, self.cap + self.back
        self.front = self.h - self.cap * TAN
        # D steht kopf: USB-C, USB-A und Schalter liegen direkt an der Deckelöffnung.
        self.frame = Plane(
            (p.d_x, self.d - 35, p.d_top), x_dir=(-1, 0, 0), z_dir=(0, -1, 0)
        )
        self.socket = Plane(
            (p.port_x, self.d - p.bevel / 2, p.bevel / 2),
            x_dir=(1, 0, 0),
            z_dir=(0, -1, 1),
        )
        self.prints = {}
        self.wires = {}
        self.contacts = set()
        self.bezel = 1.6
        self.recess = self.bezel + p.glass + p.gasket
        self.catch = 8.8 + self.back  # Keilspitze, Abstand zur Gehäusefront
        self.ring_end = 10.6  # Tiefe des Displayrahmens unter der Schräge
        # M3 in den vier Ecken des Deckels. Rechts hinten liegt die Magnetnische.
        self.lid_screws = [(-71.6, 8.1), (71.6, 8.1), (-71.6, self.d - 8.1), (71.6, 88)]
        self.frame_screws = [(x, 99.2 + self.back) for x in (-67.5, 67.5)]
        self.slide_screws = [(-64.9, self.d - 6.4), (32.8, self.d - 6.4)]
        self.centre = self.dp(-49.56, 56.14, 1.17)
        # Schalterhebel der D laut Hersteller-STEP: 3 × 2,4 mm, 6,6 lang, 3 mm Weg.
        # Gezeichnet ist OFF, ON liegt zur USB-A-Buchse hin.
        self.lever = self.dp(-13.99, 62.46, 3.4)
        self.lever_travel = 3.0
        self.slide_half = 7.5  # halbe Breite der Schieberplatte
        self.slide_key = 5.2  # Rippe im Deckel, Nut im Schieber: passt nur richtig herum
        # Der Schieber geht 0,3 mm weiter als der Hebel, damit OFF sicher erreicht wird.
        self.slide_stop = self.lever.X - p.lever_play - 0.3
        middle = self.lever.X + self.lever_travel / 2 - 3
        self.window = (middle - 5.5, middle + 5.5)
        self.usb_a = self.dp(-32.77, 55.52, 3.3)
        # Abstand zwischen Gehäuse und Tisch je Lage. Auf dem Rücken trägt der Sockel.
        self.stand = {"liegend": p.pad, "ruecken": p.base + p.pad}
        self.base_edge = (71.5, 1.5, 82)  # halbe Breite, Unterkante, Oberkante des Sockels
        # M2,5 × 12 von außen in die beiden Schienen des Akkuschlittens
        self.base_screws = [(-66.1, 26), (-66.1, 41), (33.6, 26), (33.6, 58)]
        self.light_hole = (62.6, 48.9)
        # Der Boxhalter endet 0,8 mm über dem Deckel. Sein Boden ist 1,2 mm dick, die Box liegt lose darauf.
        self.box_floor = p.lid + 0.8
        self.box_front = p.wall + p.box_foam
        self.box_low = self.box_floor + 1.2
        self.speaker_z = self.box_low + p.box_h / 2
        self.box_stop = self.box_low + p.box_h + 0.5 + 2  # Leisten über der Box, 2 mm Moosgummi und 0,5 mm Luft
        # Zwischen vier Gitterlöchern, der gerade Weg nach hinten führt über die Platinenarme hinweg.
        self.box_posts = [(side * 60, self.speaker_z + 4) for side in (-1, 1)]
        # Die Box ist fest eingeklemmt. Zu festen Nachbarn reicht deshalb weniger als 3 mm, gemessen am Größtmaß, nur das Displaykabel am Nennmaß.
        self.close = {}
        self.close_limits = {
            "Box / Pi": 1.5,
            "Box / LCD": 0.8,  # die Prüfhülle ragt 0,8 mm über das Displaygehäuse hinaus
            "Box / 01-schale": 0.45,
            "Box / 02-deckel": 1.5,
            "Box / 03-displayrahmen": 0.8,
            "Pi / 09-boxhalter": 2.5,
            "09-boxhalter / 02-deckel": 0.7,
            "Displaystrom / Lautsprecherbox": 1.0,
        }

    def put(self, name, part, col, group, grams=0, guard=False):
        assert part.is_valid and vol(part) > 0, name
        self.add(name, part, col, grams, group)
        if guard:
            self.guards[name] = part

    def printpart(
        self, name, part, col, group, angle=0, localpart=None, quantity=1, test=False, fill=0.85
    ):
        assert len(part.solids()) == 1 and part.is_valid, (name, len(part.solids()))
        self.prints[name] = (
            turn(part if localpart is None else localpart, angle),
            quantity,
        )
        if not test:
            self.put(name, part, col, group, vol(part) * 0.00127 * fill)

    def mate(self, a, *others):
        for b in others:
            self.contacts.add(frozenset((a, b)))

    def tilt(self, size, normal, radius=0, x=0, s=None):
        return super().tilt(size, normal, radius, x, self.mid if s is None else s)

    def behind(self, x, v, t):
        """Punkt hinter dem Display, v von seiner Mitte nach vorn, t ab Glasrückseite nach innen."""
        q = Vector(x, self.mid - v, -self.bezel - self.p.glass - t).rotate(Axis.X, 15)
        return (q.X, q.Y, q.Z + self.front)

    def lead(self, name, path, r, d, group, colour, *connected):
        shape, length = swept(path, r, d)
        self.wires[name] = {
            "path": path,
            "length": round(length, 3),
            "radius": r,
            "diameter": d,
        }
        self.put(name, shape, colour, group, length * 0.026, True)
        self.mate(name, *connected)

    def corner(self, f, width, x):
        d = self.d
        return prism([(d + 1, -1), (d - f - 1, -1), (d + 1, f + 1)], width).translate(
            (x, 0, 0)
        )

    def cavity(self):
        """Innenraum der Schale, nach unten offen."""
        d, h = self.d, self.h
        pts = [(0, -20), (d, -20), (d, h), (self.cap, h), (0, self.front)]
        room = prism(pts, self.w, self.p.wall)
        return fillet(room.edges().filter_by(Axis.Z), 5)

    def shell(self):
        """Eine Schale ohne Fuge: Gitter, Schräge, Dach, Seiten, Rückwand, Nische."""
        p, d, h, z = self.p, self.d, self.h, self.speaker_z
        f, px, e = p.bevel, p.port_x, self.w / 2
        i = e - p.wall  # Innenseite der Seitenwand
        blank = prism([(0, 0), (d, 0), (d, h), (self.cap, h), (0, self.front)], self.w)
        blank = fillet(blank.edges().filter_by(Axis.Z), 8)

        def outline(edge):
            b = edge.bounding_box()
            crease = abs(b.min.Y - self.cap) < 0.01 and abs(b.max.Y - self.cap) < 0.01
            return b.min.Z > 40 and not crease

        blank = chamfer([k for k in blank.edges() if outline(k)], 1.4)
        blank = chamfer([k for k in blank.edges() if k.bounding_box().max.Z < 0.01], 0.8)
        solid, drills = [], []

        # Nische für den Magnetanschluss, rechts bis an die Seitenwand geschlossen.
        k = 5.2 * math.sqrt(2)
        left = px - 19.75
        niche = self.corner(f + k, e - left, (e + left) / 2)
        solid.append(niche)
        strip = d - f - k
        solid.append(span((left, e), (strip, strip + 6), (0, p.lid + p.foam + 3)))
        solid.append(
            span((left, e), (strip - 2.5, strip + 4), (p.lid + p.foam, p.lid + p.foam + 3))
        )
        # Harte Auflage neben der Nische, trägt den hinteren rechten Standfuß.
        solid.append(span((left - 3, left + 1), (strip, d - 14), (p.lid, p.lid + 3)))

        # Umlaufende Auflage, 45° angeschrägt. Hinten frei für den Akkuschlitten.
        # Vor der Box ist sie schmaler, 0,5 mm neben der unteren Boxkante.
        a, b = p.lid + p.foam, 2.5
        near = self.box_front - p.box_more[2] / 2 + self.box_low - 0.5 * math.sqrt(2)
        lip = near - a - 0.4
        reach, end = (p.box_w + p.box_more[0]) / 2 + 1, i - 4
        solid.append(prism([(2, a), (lip, a), (lip, a + 0.4), (2, near - 2)], 2 * reach))
        for side in (-1, 1):
            solid.append(
                prism(
                    [(2, a), (3 + b, a), (3 + b, a + 0.8), (2, a + 1.8 + b)], end - reach + 0.1
                ).translate((side * (end + reach - 0.1) / 2, 0, 0))
            )
        for side in (-1, 1):
            edge = [
                (side * (i + 1), a),
                (side * (i - b), a),
                (side * (i - b), a + 0.8),
                (side * (i + 1), a + 1.8 + b),
            ]
            solid.append(prismy(edge, 6, d - 8 if side < 0 else strip + 1))
            solid.append(span((side * 26, side * 34), (2.5, lip), (p.lid, a + 0.4)))
            solid.append(
                span((side * (i - b), side * (i + 1)), (46, 54), (p.lid, a + 0.5))
            )

        # Vier Deckeldome mit Einpressmuttern, zur Wand hin auslaufend.
        for x, y in self.lid_screws:
            side = 1 if x > 0 else -1
            solid.append(cyl(4.1, 10, (x, y, p.lid + 5)))
            solid.append(span((x, side * (i + 1)), (y - 4.1, y + 4.1), (p.lid, 13)))
            if y < 20 or y > d - 20:
                y1 = 2 if y < 20 else d - 2
                solid.append(span((x - 4.1, x + 4.1), (y, y1), (p.lid, 13)))
            solid.append(self.gusset(x - side * 4.1, y, 8.2, 13))
            drills.append(cyl(p.insert_d / 2, 6.4, (x, y, p.lid + 3.2)))
            drills.append(cyl(1.65, 9.2, (x, y, p.lid + 4.6)))

        # Displayrahmen: vorne drei 45°-Keile, hinten zwei senkrechte Schrauben.
        for x, width in ((0, 22), (-70, 8), (70, 8)):
            solid.append(prism(self.wedge(), width).translate((x, 0, 0)))
        for x, y in self.frame_screws:
            # Vorn abgeflacht: dort schwenkt beim Einbau die hintere Glaskante vorbei.
            solid.append(cyl(3.3, 6, (x, y, 80.6 + self.up)).cut(span((x - 5, x + 5), (y - 5, y - 2.3), (70, 100))))
            drills.append(cyl(p.pilot / 2, 7, (x, y, 79.8 + self.up)))
            drills.append(cyl(3.2, 5, (x, y, 5.4)))  # Platz für den Schraubendreher

        # Führungsschienen des Akkuschlittens an der Rückwand, unten verschraubt.
        for side, (x, y) in zip((-1, 1), self.slide_screws):
            inner = self.slide[0 if side < 0 else 1] + side * p.lid_fit
            outer = -69.4 if side < 0 else left + 1
            solid.append(span((inner, outer), (d - 10, d - 2), (9.3, h - 2)))
            solid.append(span((inner - side * 2.3, outer), (d - 10, d - 7.2), (9.3, h - 2)))
            solid.append(span((inner - side * 5, outer), (d - 10, d - 2), (77.4, h - 2)))
            drills.append(cyl(p.pilot / 2, 11, (x, y, 14)))

        # Zwei schmale Arme halten die Platinen von unten. Dahinter bleibt der Weg
        # für das Display frei.
        for side, holes in self.board_screws():
            tip = side * (min(abs(x) for x in holes) - 3.1)
            solid.append(span((tip, side * (i + 1)), (p.arm_y - 3, p.arm_y + 3), (13, 18)))
            solid.append(self.gusset(tip, p.arm_y, 6, 18))
            drills += [cyl(p.pilot / 2, 7, (x, p.arm_y, 16)) for x in holes]
        for x, q in self.box_posts:  # Platz für einen schmalen Handhalter mit Bohrer oder Gewindebohrer
            drills.append(cyl(6, 8, (x, p.arm_y, q), "y"))

        # Ösen für Kabelbinder an den Seitenwänden
        for side, y, q in ((-1, 95, 40), (1, 101, 34), (1, 52, 30)):
            tip = side * (i - 4.3)  # lässt den Displayrahmen vorbei
            rib = span((tip, side * (i + 1)), (y - 3, y + 3), (q, q + 3.5)).fuse(
                self.gusset(tip, y, 6, q + 3.5)
            )
            solid.append(
                rib.cut(span((side * (i - 2.9), side * (i - 1.2)), (y - 1.7, y + 1.7), (q - 1, q + 14)))
            )

        # Boxhalter, zwei Dome neben der Box mit 45°-Fuß zur Druckfläche hin.
        for x, q in self.box_posts:
            solid.append(cyl(3.4, 8.5, (x, 6.25, q), "y"))
            solid.append(
                prism([(2, q), (10.5, q), (10.5, q + 1), (2, q + 9.5)], 4).translate((x, 0, 0))
            )
            drills.append(cyl(p.pilot / 2, 8.4, (x, 7, q), "y"))

        # Anschlag über der Box: zwei Leisten mit Moosgummi darunter, zur Druckfläche hin unter 45°
        q = self.box_stop
        for side in (-1, 1):
            solid.append(prism([(2, q), (8, q), (8, q + 1.5), (2, q + 7.5)], 20).translate((side * 22, 0, 0)))

        # Lichtsockel: vier Schrauben von hinten in die Schienen, ein Loch für seine Leitung
        for x, q in self.base_screws:
            drills.append(cyl(p.pilot / 2, 10, (x, d - 4, q), "y"))
        x, q = self.light_hole
        drills.append(cyl(2.25, 9, (x, d - 1, q), "y"))

        room = self.cavity()
        part = blank.cut(room).fuse(*(q & blank for q in solid))
        part = part.cut(self.corner(f, 35.5, px))
        # Glas liegt von innen gegen eine 1,6-mm-Lippe, Fensterkante außen gefast.
        pocket = self.tilt(
            (143.4 + 2 * p.fit, 91.5 + 2 * p.fit, 1.8), self.bezel, 5 + p.fit
        )
        part = part.cut(pocket, self.tilt((138, 86, 8), -4, 4.5))
        rim = [
            k
            for k in part.edges()
            if self.on_slope(k) and k.bounding_box().max.X < 69.5
            and k.bounding_box().min.X > -69.5 and 6 < k.center().Y < 94
        ]
        part = chamfer(rim, 0.9)
        for x in range(-8, 9):
            for q in range(-2, 3):
                drills.append(cyl(2, 5, (8 * x, 1, z + 8 * q), "y"))
        # Mulde hinter dem Gitter, damit die Membranen frei schwingen
        q, k = 18.5, p.wall - p.box_dip
        drills.append(prism([(k, z - q + 1), (p.wall, z - q), (4, z - q), (4, z + q), (p.wall, z + q), (k, z + q - 1)], 79))
        part = part.cut(*drills, *(self.socket * q for q in self.mount_cuts()))
        self.printpart("01-schale", part, blue, "schale", 165)
        self.body = part

    def on_slope(self, edge):
        return all(
            abs(v.center().Z - self.front - v.center().Y * TAN) < 0.01
            for v in edge.vertices()
        )

    def wedge(self, gap=0):
        g = gap * math.sqrt(2)
        line = 61 + self.back + self.up  # Fläche liegt auf y + z = line
        y, z = (13, line - 13 + g) if gap else (self.catch, line - self.catch)
        low = 40 if gap else z - 1.5
        return [(2, line - 2 + g), (y, z), (y, low), (2, low)]

    def gusset(self, tip, y, width, z0):
        """45°-Auslauf von der freien Kante zur Seitenwand, druckt ohne Stütze."""
        side = 1 if tip > 0 else -1
        wall = side * (self.w / 2 - 2)
        run = abs(wall - tip)
        return prismy([(tip, z0 - 0.5), (tip, z0), (wall, z0 + run), (wall, z0 - 0.5)], y - width / 2, y + width / 2)

    def board_screws(self):
        half = self.p.sensor_pitch / 2
        return [(-1, (-62.5 - half, -62.5 + half)), (1, (54.5, 69.5))]

    def cover(self):
        """Bodendeckel: bündig in der Schale, vier Senkschrauben M3 × 8."""
        p, d, a = self.p, self.d, self.p.lid_fit
        i = self.w / 2 - p.wall
        lid = box((2 * (i - a), d - 6 - 2 * a, p.lid), (0, d / 2, p.lid / 2), 5 - a)
        left = p.port_x - 19.75
        strip = d - p.bevel - 5.2 * math.sqrt(2)
        lid = lid.cut(span((left - a, i + 2), (strip - a, d), (-1, 9)))
        # Versteifung und eine Leiste, die den hinteren Spalt abdeckt
        # Die Rippen beginnen hinter dem Boxhalter.
        front = self.box_front + p.box_t + p.box_foam + 2 + 2
        ribs = [span((x - 0.9, x + 0.9), (front, 96), (2, 5.2)) for x in (-42, -14, 14, 42)]
        ribs += [span((-42, 42), (y - 0.9, y + 0.9), (2, 5.2)) for y in (front + 1, 59, 90)]
        ribs.append(span((-52, 22), (d - 5.2, d - 3.6), (2, 5)))
        lid = lid.fuse(*ribs)
        for x, y in self.lid_screws:
            lid = lid.cut(
                cyl(1.7, 8, (x, y, 2)),
                Solid.make_cone(3.35, 1.65, 1.7, Plane((x, y, 0))),
            )
            head = Solid.make_cone(3.0, 1.5, 1.5, Plane((x, y, 0.15)))
            cross = [box(q, (x, y, 0.5)) for q in ((2.6, 0.6, 1), (0.6, 2.6, 1))]
            self.put("Kopf M3 Deckel", head.cut(*cross), "dfe5ea", "deckelschraube", 0.9)
        # Kerbe zum Anheben neben der Box, dahinter liegt die Auflage der Schale
        lid = lid.cut(span((-66.5, -55), (0, 5.4), (-1, 9)))
        if p.vents:
            for x0 in (-28, 0, 28):
                for q in range(5):
                    lid = lid.cut(box((18, 2.4, 9), (x0, 62 + 5.6 * q, 3), 1.19))
        lid = self.switch_window(lid)
        self.printpart("02-deckel", lid, "6f9cc0", "deckel")

    def switch_window(self, lid):
        """Schienen, Fenster und Zeichen für den Schaltschieber im Deckel."""
        p, x, y = self.p, self.lever.X, self.lever.Y
        top = p.lid + 2.5
        x0, x1 = self.slide_stop - 12, -36
        half = self.slide_half + p.slide_fit
        slope = half + p.lid + 0.7 + p.slide_fit * (math.sqrt(2) - 1)  # Flanke unter 45°
        for side in (-1, 1):
            rail = [
                (y + side * half, p.lid - 0.5),
                (y + side * half, slope - half),
                (y + side * (slope - top), top),
                (y + side * (half + 2.2), top),
                (y + side * (half + 2.2), p.lid - 0.5),
            ]
            base = Plane(((x0 + x1) / 2 - 0.75, 0, 0), x_dir=(0, 1, 0), z_dir=(1, 0, 0))
            lid = lid.fuse(
                extrude(base * Polygon(*rail, align=None), amount=(x1 - x0 + 1.5) / 2, both=True)
            )
        # Anschlag auf der Seite 0, gegenüber bleibt die Führung zum Einschieben offen.
        lid = lid.fuse(span((x0 - 1.5, x0), (y - half - 1, y + half + 1), (p.lid - 0.5, top)))
        key = y + self.slide_key
        lid = lid.fuse(span((x0 - 0.5, x1), (key - 0.5, key + 0.5), (p.lid - 0.5, p.lid + 1.1)))
        a, b = self.window
        lid = lid.cut(box((b - a, 6, 9), ((a + b) / 2, y, 2), 1.5))
        rim = [
            k
            for k in lid.edges()
            if k.bounding_box().max.Z < 0.001
            and a - 0.1 < k.center().X < b + 0.1
            and abs(k.center().Y - y) < 3.1
        ]
        lid = chamfer(rim, 1.5)
        ring = cyl(3, 0.8, (a - 6, y, 0)).cut(cyl(2.1, 2, (a - 6, y, 0)))
        return lid.cut(ring, box((0.9, 6, 0.8), (b + 5.5, y, 0)))

    def switch_slide(self, x):
        """Schaltschieber: Platte in den Schienen, Gabel um den Hebel der D."""
        p, y = self.p, self.lever.Y
        z0, z1 = p.lid + 0.1, p.lid + 2.3
        inner = 1.5 + p.lever_play
        outer = inner + 2.4
        w, key = self.slide_half, y + self.slide_key
        side = [(-w, z0), (w, z0), (w, z0 + 0.6), (w - 1.6, z1), (1.6 - w, z1), (-w, z0 + 0.6)]
        base = Plane((x, y, 0), x_dir=(0, 1, 0), z_dir=(1, 0, 0))
        plate = extrude(base * Polygon(*side, align=None), amount=5.9)
        plate = plate.fuse(extrude(base * Polygon(*side, align=None), amount=-12))
        tip, end = self.lever.Z, self.lever.Z + 5.06
        fork = [
            (x - outer, z1 - 0.5),
            (x + outer, z1 - 0.5),
            (x + outer, end),
            (x + inner + 1.5, end),
            (x + inner, end - 1.5),
            (x + inner, tip - 1.5),
            (x - inner, tip - 1.5),
            (x - inner, end - 1.5),
            (x - inner - 1.5, end),
            (x - outer, end),
        ]
        plate = plate.fuse(prismy(fork, y - 3.5, y + 3.5))
        plate = plate.cut(span((x - 13, x + 7), (key - 0.8, key + 0.8), (z0 - 1, z0 + 1.4)))
        # Drei Rillen für die Stiftspitze, durch das Fenster im Deckel erreichbar
        return plate.cut(
            *(span((x - 3 + q - 0.8, x - 3 + q + 0.8), (y - 3.4, y + 3.4), (z0 - 1, z0 + 1)) for q in (-2.5, 0, 2.5))
        )

    def switch(self):
        play = self.p.lever_play
        off, on = self.slide_stop, self.lever.X + self.lever_travel + play + 0.3
        a, b = self.window
        # Das Fenster bleibt in jeder Stellung von der Platte verdeckt.
        assert on - 12 <= a - 1 and off + 5.9 >= b + 1
        self.printpart("11-schalter", self.switch_slide(self.lever.X), rose, "schalter")
        self.guards["Schaltschieber"] = Compound(
            children=[self.switch_slide(x) for x in (off, on)]
        )

    def retainer(self):
        """Displayrahmen: vorne unter drei Keile schieben, hinten zwei Schrauben."""
        t0, t1 = self.recess, self.ring_end
        ring = self.tilt((143.2, 91.3, t1 - t0), t0, 4.8)
        # Ohren in Höhe der Rahmenunterseite, damit alles flach auf dem Bett liegt
        depth = self.tilt((160, 140, t1), 0)
        seat = 77.45 + self.up
        for x, y in self.frame_screws:
            ring = ring.fuse(span((x - 3.8, x + 3.8), (91 + self.back, y + 3.6), (seat - 7.45, seat)) & depth)
        # Vorne schmaler, damit der Steg zwischen Keil und Displaygehäuse durchpasst
        ring = ring.cut(self.tilt((129.4, 79.2, 30), -5, 3, s=self.mid - 0.9))
        cut = [prism(self.wedge(0.25), 160)]
        for x, y in self.frame_screws:
            cut.append(cyl(3.7, 12, (x, y, seat + 6)))
            cut.append(cyl(1.5, 20, (x, y, seat)))
            cut.append(cyl(2.9, 6, (x, y, seat - 2.5 - 3)))
            self.put("Kopf M2,5 Rahmen", cyl(2.3, 1.7, (x, y, seat - 3.35)), metal, "rahmen", 0.6)
        self.printpart("03-displayrahmen", ring.cut(*cut), "e8c37a", "rahmen", -15)

    def slider(self):
        """Akkuschlitten: außen an die D schrauben, dann von unten einschieben."""
        p, d = self.p, self.d
        x0, x1 = self.slide
        y0, y1 = d - 6.9, d - 3.3
        plate = span((x0, x1), (y0, y1), (6.2, 77))
        for a in (
            (x0 + 7, -0.5, 29, 67),
            (6.5, x1 - 7, 29, 67),
            (x0 + 7, x1 - 7, 0, 18),
        ):
            plate = plate.cut(span(a[:2], (y0 - 1, y1 + 1), a[2:]))
        for side, (x, y) in zip((-1, 1), self.slide_screws):
            tip = -67.2 if side < 0 else p.port_x - 19.75 - 0.3
            ear = span((x0 + 5 if side < 0 else x1 - 5, tip), (d - 9.3, y1), (6.2, 9.1))
            plate = plate.fuse(ear).cut(cyl(1.5, 9, (x, y, 7)))
            self.put("Kopf M2,5 Schlitten", cyl(2.3, 1.6, (x, y, 5.4)), metal, "schlitten", 0.7)
        for u in (-61.5, -3.5):
            for v in (3.5, 52.5):

                def hole(r, t, n, u=u, v=v):
                    return self.frame * cyl(r, t, (u, v, n))

                plate = plate.cut(hole(1.5, 9, -30), hole(2.8, 2, -30.75))
                self.put("Kopf M2,5 D", hole(2.3, 1.6, -30.65), metal, "schlitten", 0.6)
        self.printpart("04-akkuschlitten", plate, "e8c37a", "schlitten", -90)

    def light_areas(self, grow=0):
        """Grundriss der Lichtrinne: ein U entlang der drei freien Kanten, Eckfüße bleiben stehen."""
        e, _, top = self.base_edge
        w, g = self.p.strip_w + 0.6, grow
        z1, x1 = top - 2.6, e - 2.6
        rows = [((-61.5 - g, 61.5 + g), (z1 - w - g, z1 + g))]
        rows += [(sorted((s * (x1 - w - g), s * (x1 + g))), (46.6 - g, 72.4 + g)) for s in (-1, 1)]
        return rows

    def light(self):
        """Lichtsockel hinter der Rückwand: LED-Streifen in einer Rinne, matte Scheibe davor.

        Der Rand steht vor der Scheibe. Von oben und von der Seite ist deshalb nur der
        Schein auf Tisch und Wand zu sehen, nie die Lichtquelle.
        """
        p, d = self.p, self.d
        e, low, top = self.base_edge
        y1 = d + p.base
        part = span((-e, e), (d, y1), (low, top))
        part = fillet(part.edges().filter_by(Axis.Y), 6)
        # Die Nische läuft unter 45° durch den Sockel weiter.
        f = p.bevel
        part = part.cut(
            prism([(d - 1, -9), (y1 + 1, -9), (y1 + 1, f + p.base + 1), (d - 1, f - 1)], 60).translate((67.5, 0, 0))
        )
        floor, seat, plate = 1.2, 6.5, 1.0
        rim = []
        for x, z in self.light_areas():
            part = part.cut(span(x, (d + floor, y1 + 1), z))
        for x, z in self.light_areas(1):
            part = part.cut(span(x, (d + seat, y1 + 1), z))
        # Rand rund um die Rinne zurücknehmen, nur die Eckfüße und die Mitte tragen.
        lip = y1 - p.base_lip
        w = p.strip_w + 0.6
        rim.append(span((-61.5, 61.5), (lip, y1 + 1), (top - 2.6 - w - 1, top + 1)))
        for s in (-1, 1):
            rim.append(span((s * (e - 2.6 - w - 1), s * (e + 1)), (lip, y1 + 1), (30, 72.4)))
        part = part.cut(*rim)
        for x, q in self.base_screws:
            part = part.cut(cyl(1.5, 9, (x, d + 3, q), "y"), cyl(2.8, p.base, (x, d + 4 + p.base / 2, q), "y"))
            self.put("Kopf M2,5 Sockel", cyl(2.35, 1.55, (x, d + 4 + 0.775, q), "y"), metal, "sockelschraube", 0.9)
        x, q = self.light_hole
        part = part.cut(cyl(2.25, 6, (x, d, q), "y"))
        parts = part.solids()
        part = max(parts, key=lambda v: v.volume)
        assert sum(v.volume for v in parts) - part.volume < 0.01, len(parts)
        self.printpart("10-sockel", part, blue, "sockel", 90, fill=0.6)  # Rinne nach oben
        cover = None
        for x, z in self.light_areas(0.8):
            piece = span(x, (d + seat, d + seat + plate), z)
            cover = piece if cover is None else cover.fuse(piece)
        self.printpart("12-streuscheibe", cover.clean(), ivory, "scheibe", -90)
        # Streifen: rechts hinauf, oben nach links, links hinab. 3 + 16 + 3 LEDs.
        self.leds = []
        half, mid = p.strip_w / 2, e - 2.6 - w / 2
        zc = top - 2.6 - w / 2
        y = d + floor
        runs = [((mid, 51.4), (0, 1), 3), ((8 * p.led_pitch, zc), (-1, 0), 16), ((-mid, 51.4 + 3 * p.led_pitch), (0, -1), 3)]
        for (x, z), (dx, dz), n in runs:
            length = n * p.led_pitch
            cx, cz = x + dx * length / 2, z + dz * length / 2
            size = (length, 0.8, p.strip_w) if dx else (p.strip_w, 0.8, length)
            self.put("Streifen", box(size, (cx, y + 0.4, cz)), ivory, "led", 0.5 * n / 3)
            for i in range(n):
                t = (i + 0.5) * p.led_pitch
                at = (x + dx * t, y + 0.8, z + dz * t)
                self.leds.append(at)
                self.put("SK9822", box((5, 1.6, 5), (at[0], at[1] + 0.8, at[2])), brass, "led", 0.1)
        self.guards["LED"] = Compound(
            children=[span(x, (d + floor, d + seat), z) for x, z in self.light_areas(-0.3)]
        )

    def tray(self):
        d = self.d
        # Schlitten steht je Seite 4 mm über die D hinaus.
        self.slide = (self.p.d_x - 4, self.p.d_x + 89)
        self.shell()
        self.cover()
        self.switch()
        self.retainer()
        self.slider()
        self.light()
        p = self.p
        # Standfüße, reihum. Auf dem Rücken stehen sie am Lichtsockel.
        self.pads = {
            "Boden": [(-62, 12), (30, 12), (30, d - 12), (-62, d - 12)],
            "Ruecken": [(-66.4, 6.6), (32.4, 6.6), (66.4, 76.9), (-66.4, 76.9)],
        }
        for mode, spots in self.pads.items():
            for xx, yy in spots:
                pad = (
                    cyl(3.2, p.pad, (xx, yy, -p.pad / 2))
                    if mode == "Boden"
                    else cyl(3.2, p.pad, (xx, d + p.base + p.pad / 2, yy), "y")
                )
                self.put(
                    "Pad " + mode, pad, night, "padboden" if mode == "Boden" else "pads", 0.2
                )

    def screws(self, r, h, z):
        return [cyl(r, h, (i * 8, j * 10.4, z)) for i in [-1, 1] for j in [-1, 1]]

    def mount_cuts(self):
        a = self.p.fit
        return [
            box((32 + 2 * a, 27 + 2 * a, 4.2), (0, 0, 0.1), 2 + a),
            box((22, 10, 9), (0, 0, 3), 3),
            *self.screws(2.1 + a, 9, 3),
        ]

    def magnetic(self):
        p, a = self.p, self.p.fit

        def add(name, obj, col, group="kontakt", mass=0):
            self.put(name, self.socket * obj, col, group, mass)

        # Stirnplatte, mittige Nase bei z=0. Gegenstecker taucht 1 mm ein.
        plate = box((32, 27, 2.2), (0, 0, 1.1), 2)
        plate = plate.cut(
            pill(18.7 + 2 * a, 6 + 2 * a, 6, 2),
            pill(21.3, 8.6, 2.8, -0.55),
        )
        # Vier Zapfen durch die Wand, von innen verschraubt. Außen bleibt alles glatt.
        plate = plate.fuse(*self.screws(2.1, 3.8, 3.1)).cut(*self.screws(0.85, 6, 3.8))
        self.printpart("05-fassung", self.socket * plate, night, "fassung", 0, plate)
        self.guardport = self.socket * box((32, 27, 11.2), (0, 0, 5.6))
        self.guards["Fassung"] = self.guardport
        for head in self.screws(1.9, 1.6, 10):
            add("Kopf M2 Riegel", head, metal, "riegel", 0.4)
        # Stufe im Gegenhalter schließt den Flansch hinter der Fase ein.
        cap = box((30, 26, 5), (0, 0, 7.7), 2).fuse(pill(21.5, 9.5, 2.1, 4.45))
        cap = cap.cut(
            pill(18.7 + 2 * a, 6 + 2 * a, 5, 4.3),
            pill(9, 5.4, 11, 6),
            *self.screws(1.15, 9, 7.5),
            *self.screws(2.15, 2, 10.2),
        )
        self.printpart("06-riegel", self.socket * cap, blue, "riegel", 180, cap)
        end = box((5.8, 3, 1), (0, 0, 0.5), 1)
        device = pill(18.7, 6, 4.8, 3.4).fuse(pill(20.7, 8, 1, 2.7), end)
        for sx in (-1.4, 1.4):
            device = device.cut(cyl(0.75, 1.4, (sx, 0, 0.5)))
            add(
                "Kontakt 5V" if sx < 0 else "Kontakt GND",
                cyl(0.75, 1, (sx, 0, 0.5)),
                brass,
            )
            add("Loetpin", cyl(0.5, 1.5, (sx, 0, 6.55)), metal)
        add("EDAC MPF", device, "475364", "kontakt", 3)
        # MPM als verpolungssicheres Gegenstück, Bördelkante mechanisch hinterfasst.
        male = pill(18.2, 5.5, 4.7, -1.35).fuse(pill(20.2, 7.5, 1, -0.7))
        male = male.cut(box((6.2, 3.4, 2), (0, 0, 0.9), 1))
        add("EDAC MPM", male, night, "stecker", 3)
        for sx in (-1.4, 1.4):
            add("Federstift", cyl(0.5, 0.1, (sx, 0, -0.05)), brass, "stecker")
            add("Loetstift", cyl(0.3, 1.5, (sx, 0, -4.45)), metal, "stecker")

        def ears(r, t, q):
            return [cyl(r, t, (x, 0, q)) for x in (-12.7, 12.7)]

        lid = box((30.5, 13.8, 1.2), (0, 0, -1.8), 2.5).fuse(
            pill(20.8, 8.1, 1.9, -0.35), pill(22.8, 10, 1.2, -0.8)
        )
        lid = lid.cut(
            pill(18.2 + 2 * a, 5.5 + 2 * a, 6, 0),
            pill(20.2 + 2 * a, 7.5 + 2 * a, 3, -1.7),
        )
        lid = lid.cut(*ears(1.2, 5, -1.5), *ears(2, 1.5, -0.45))
        # Äußere Verschraubung von der Stirnseite, Hülsen sitzen im Hauptkörper.
        case = box(
            (30.5, 13.8, p.cable_exit - 2.4), (0, 0, -(p.cable_exit + 2.4) / 2), 2.5
        )
        case = case.fuse(pill(20.2, 7.5, 1.3, -1.95))
        case = case.cut(
            pill(18.2 + 2 * a, 5.5 + 2 * a, 3.6, -2.5),
            pill(13, 8, 6, -6.8),
            cyl(p.cable_d / 2 + a, 9, (0, 0, -11)),
            *ears(0.85, 9, -6.4),
        )
        for tip in ears(1.8, 0.85, -0.775):
            add("Kopf M2", tip, metal, "stecker")
        self.printpart("07-steckring", self.socket * lid, ivory, "stecker", 0, lid)
        self.printpart("08-griff", self.socket * case, rose, "stecker", 0, case)
        # Auf dem Rücken hebt der Sockel die Nische an, dort bleibt mehr Platz für den Bogen.
        self.external_clearance = {}
        self.external = {}
        for pose in ["liegend", "ruecken"]:
            start = self.socket.from_local_coords(Vector(0, 0, -p.cable_exit))
            n = self.socket.z_dir * (-1)
            axis = Vector(0, 1, 0) if pose == "liegend" else Vector(0, 0, -1)
            excess = p.bevel / 2 + self.stand[pose] - p.cable_exit / math.sqrt(2) - p.cable_d / 2
            radius = (excess - 0.6 / math.sqrt(2)) / (1 - 1 / math.sqrt(2))
            corner = start + n * (excess * math.sqrt(2))
            path = [tuple(start), tuple(corner), tuple(corner + axis * 63)]
            line, length = swept(path, radius, p.cable_d)
            self.external[pose] = line
            self.wires[pose] = {
                "path": path,
                "radius": radius,
                "length": length,
                "diameter": p.cable_d,
            }
            room = p.bevel / 2 + self.stand[pose] - (p.cable_exit + 6.9) / math.sqrt(2)
            self.external_clearance[pose] = room
            assert room >= 3 and radius >= 5 * p.cable_d
        self.put("Anschlussleitung", self.external["liegend"], night, "kabel")
        # Teststück: Originaltasche, vollständige Halterbohrungen, 45° und Anschlag
        f = p.bevel
        sample = prism(
            [
                (-f / 2, 0),
                (0, 0),
                (f, f),
                (f, f + 5.2 * math.sqrt(2)),
                (-2.2, 5.2 * math.sqrt(2) - 2.2),
                (-f / 2, 5.2 * math.sqrt(2) - 2.2),
            ],
            39,
        )
        test = Plane((0, f / 2, f / 2), x_dir=(1, 0, 0), z_dir=(0, -1, 1))
        sample = sample.cut(*(test * q for q in self.mount_cuts()))
        sample = sample.fuse(cyl(4.1, 13, (-13, -10, 6.5)))
        sample = sample.cut(
            cyl(p.insert_d / 2, 6.4, (-13, -10, 9.9)),
            cyl(1.65, 9.2, (-13, -10, 8.5)),
            box(
                (23, 13, 3),
                (8, -12, 5.2 * math.sqrt(2) - 2.2 - (p.glass + p.gasket) + 1.5),
                5 + a,
            ),
            box((17, 9, 9), (8, -12, 3), 3),
        )
        self.printpart("00-probe", sample, blue, "probe", test=True)

    def speaker(self):
        """Lautsprecherbox quer hinter dem Gitter. Moosgummi klemmt sie in den Halter und gegen das Gitter.

        Das Moosgummi klebt an den Druckteilen, die Box bleibt ohne Kleber."""
        p, foam = self.p, self.p.box_foam
        w, y0, z0 = p.box_w / 2, self.box_front, self.box_low
        y1, z1 = y0 + p.box_t, z0 + p.box_h
        zc = (z0 + z1) / 2
        # Größte Box, die noch passt. Das Moosgummi vorn und hinten teilt sich die Mehrtiefe.
        dx, dz, dy = p.box_more[0] / 2, p.box_more[1], p.box_more[2] / 2
        self.guards["Box"] = span((-w - dx, w + dx), (y0 - dy, y1 + dy), (z0, z1 + dz))
        for i in (0, 2):  # Moosgummi 2 mm: beim Kleinstmaß noch gedrückt, beim Größtmaß höchstens auf die Hälfte
            assert foam + p.box_less[i] / 2 <= 1.75 and foam - p.box_more[i] / 2 >= 1, (i, foam)
        # Auch vor weit vorstehenden Membranen der tiefsten Box bleibt 1 mm bis zum Grund der Mulde.
        for deep in (p.box_t + p.box_more[2], p.box_deep - p.box_cone):
            tip = p.wall + (p.box_t + 2 * foam - deep) / 2 - (p.box_deep - deep)
            assert tip - (p.wall - p.box_dip) >= 1, (deep, tip)
        assert self.box_stop - 1 >= z1 + dz  # die höchste Box drückt das obere Moosgummi höchstens auf die Hälfte
        # Form nach Produktfotos: Ecken 9 mm ausgeklinkt, in Bauteilmitte vier Ohren.
        n, ear = 9, y0 + 11.4
        body = span((-w, w), (y0, y1), (z0 + n, z1 - n)).fuse(
            span((n - w, w - n), (y0, y1), (z0, z1)), span((-w, w), (ear, ear + 2.6), (z0, z1))
        )
        for x in (-21, 21):
            body = body.cut(cyl(17.6, 1.2, (x, y0, zc), "y"))
        for x in (-46, 46):
            for q in (-18.5, 18.5):
                body = body.cut(cyl(2, 5, (x, ear + 1.3, zc + q), "y"))
        self.put("Lautsprecherbox", body, night, "ton", 60)
        for x in (-21, 21):
            self.put("Membran", cyl(16, 0.4, (x, y0 + 0.4, zc), "y"), metal, "ton")
        # Acht gleiche Streifen Moosgummi, 5 × 2 mm und 20 mm lang: zwei am Gitter zwischen den Löchern, zwei unter
        # den Leisten der Schale, vier im Halter.
        low, high = z0 + 9.5, z0 + 29.5
        for side in (-1, 1):
            grid, edge, mid = (side * 41.5, side * 46.5), (side * 42.5, side * 47.5), y0 + p.box_t / 2
            for strip in (
                span(grid, (p.wall, y0), (low, high)),
                span(edge, (y1, y1 + foam), (low, high)),
                span((side * w, side * (w + foam)), (mid - 2.5, mid + 2.5), (low, high)),
                span((side * 12, side * 32), (p.wall, 8), (self.box_stop - 2, self.box_stop)),
            ):
                self.put("Moosgummi Box", strip, night, "ton")
        # Boxhalter: Boden, Rückwand und Wangen, die Arme laufen unter 45° zu den Schrauben.
        seat, rear = 10.5, y1 + foam
        back = rear + 2
        (_, q), inner, outer = self.box_posts[1], w + foam, w + foam + 3
        top, tip, low = q + 3.6, self.box_posts[1][0] + 3.6, self.box_floor
        tub = span((-outer, outer), (seat, back), (low, z0)).fuse(
            span((-outer, outer), (rear, back), (low, top))
        )
        for side in (-1, 1):
            arm = [(side * a, b) for a, b in ((inner, top), (tip, top), (tip, q), (inner, q - tip + inner))]
            tub = tub.fuse(
                span((side * inner, side * outer), (seat, back), (low, top)), prismy(arm, seat, seat + 2.8)
            )
            # Einführschräge, damit sich das Moosgummi an den Seiten nicht abschält
            lead = Polygon((side * (inner - 1), seat - 1), (side * (inner + 1.2), seat - 1), (side * (inner + 1.2), seat), (side * (inner - 1), seat + 2.2), align=None)
            tub = tub.cut(extrude(Plane.XY.offset(z0) * lead, amount=top, dir=(0, 0, 1)))
        for x, q in self.box_posts:
            tub = tub.cut(cyl(1.55, 9, (x, seat, q), "y"))
            self.put("Kopf M2,5 Box", cyl(2.35, 1.55, (x, seat + 2.8 + 0.775, q), "y"), metal, "tonschraube", 0.7)
        halves = [(tub & span((0, side * 200), (-200, 200), (-200, 200))).volume for side in (-1, 1)]
        assert abs(halves[0] - halves[1]) < 0.01, ("Boxhalter nicht spiegelgleich", halves)
        # Druckt auf dem Boden stehend, wie eingebaut.
        self.printpart("09-boxhalter", tub, blue, "ton")

    def modules(self):
        p = self.p
        # Der Displayträger hält das Glas mechanisch zwischen Blende und Dichtstreifen.
        g = self.bezel
        self.put("Glas", self.tilt((143.4, 91.46, p.glass), g, 5), "172139", "glas", 30)
        tape = self.tilt((142.5, 90.5, p.gasket), g + p.glass, 4.6).cut(
            self.tilt((135, 82.5, 4), g, 3)
        )
        self.put("Silikonauflage", tape, night, "glasrahmen", 1)
        self.panel = self.tilt((126, 74, 10.5), g + p.glass)
        self.put(
            "Touch Display 2",
            self.tilt((125, 73, 9.7), g + p.glass, 2.5),
            metal,
            "glas",
            75,
        )
        pi_start = g + p.glass + 14.92
        pi = self.tilt((85, 56, 1.6), pi_start, 2, x=1.2)
        for x in (-37.8, 20.2):
            for y in (-24.5, 24.5):

                def onpi(r, t, q, x=x, y=y):
                    return (
                        cyl(r, t, (x, self.mid + y, -q))
                        .rotate(Axis.X, 15)
                        .translate((0, 0, self.front))
                    )

                post = onpi(2.5, 5.22, pi_start - 2.61).cut(
                    onpi(1.05, 7, pi_start - 2.61)
                )
                self.put("Pi-Gewindestuetze", post, brass, "glas", 0.5)
                pi = pi.cut(onpi(1.45, 3, pi_start + 0.8))
        self.put("Pi 3B", pi, green, "pi", 29)
        self.put(
            "USB und RJ45",
            self.tilt((19, 50, 16), pi_start + 1.6, 1, x=36),
            metal,
            "pi",
            16,
        )
        # Bestückte Seite zeigt vom Glas weg, USB nach rechts: GPIO liegt an der unteren Kante.
        self.put(
            "GPIO",
            self.tilt((51, 6, 12), pi_start + 1.6, x=-8.8, s=self.mid - 24),
            night,
            "pi",
            3,
        )
        self.put(
            "WM8960",
            self.tilt((65, 56, 2), pi_start + 13.6, 1.8, x=-8.8),
            "286b9c",
            "pi",
            18,
        )
        self.put(
            "Steckadapter",
            self.tilt((70, 30, 17), pi_start + 15.6, 1, x=-9, s=self.mid - 10),
            "446473",
            "pi",
            25,
        )
        self.stack = self.tilt((96, 56, 55.5 - pi_start), pi_start)
        self.over_hat = lambda t: self.tilt((65, 56, t), pi_start + 15.6, 1.8, x=-8.8)
        self.guards.update(Pi=self.stack, LCD=self.panel)
        self.mate("Pi", "LCD")
        self.speaker()
        board = box((22, 22, 1.6), (-62.5, p.arm_y + 8, 12.15), 2.5)
        for dx in (-p.sensor_pitch / 2, p.sensor_pitch / 2):
            board = board.cut(cyl(1.6, 4, (-62.5 + dx, p.arm_y, 12)))
        self.put("IIS2DULPX", board, "864487", "sensor", 4)
        self.guards["Lage"] = box((22, 22, 7), (-62.5, p.arm_y + 8, 9.5))
        # Beide Zusatzplatinen kleben mit 1 mm Isolierpad an der linken Wand.
        self.put(
            "SHT45",
            box((4.8, 25.5, 17.8), (-73.3, 78, 22), 1.4, Axis.X),
            "377e90",
            "sensor",
            3,
            True,
        )
        self.put(
            "DS3231",
            box((7.8, 25.4, 17.8), (-71.8, 118, 22), 1.4, Axis.X),
            "377e90",
            "sensor",
            8,
            True,
        )
        shield = box((21, 32, 1.6), (62, p.arm_y + 13, 12.15), 1)
        for dx in (-7.5, 7.5):
            shield = shield.cut(cyl(1.55, 4, (62 + dx, p.arm_y, 12)))
        self.put("Sperrplatine", shield, green, "schutz", 4)
        self.put(
            "TPS25947 Reserve", box((9, 13, 4), (62, p.arm_y + 16, 9.35)), night, "schutz", 1
        )
        self.guards["Schutz"] = box((21, 32, 7), (62, p.arm_y + 13, 9.5))
        # Die D wird über die vier vorhandenen Abstandhalter befestigt.
        self.guards["D"] = Compound(
            children=[
                self.db((85, 57.1, 38.6), (-42.5, 28.55, -8.8)),
                self.db((6, 6.5, 2.4), (-15.49, 59.21, 3.4)),
            ]
        )

        def ups(name, shape, col, grams=0, kind="ups"):
            self.put(name, shape, col, kind, grams)

        pcb = self.db((85, 56, 1.6), (-42.5, 28, -0.8))
        acrylic = self.db((85, 56, 1.5), (-42.5, 28, -27.35))
        for u in (-61.5, -3.5):
            for v in (3.5, 52.5):

                def post(r, t, n, u=u, v=v):
                    return self.frame * cyl(r, t, (u, v, n))

                acrylic = acrylic.cut(post(1.5, 3, -27.35))
                ups(
                    "M2.5 USV",
                    post(2.2, 25, -14.1).cut(post(1.05, 27, -14.1)),
                    metal,
                    2,
                )
                ups("M2.5 oben", post(2.2, 9, 4.5), metal, 1)
        ups("UPS HAT D", pcb, "2465a2", 26)
        ups("PMMA", acrylic, "718399", 9)
        for i, v in enumerate((17.3, 38.7), 1):
            ups(
                f"21700-{i}",
                self.frame * cyl(10.5, 70, (-42.5, v, -13.2), "x"),
                brass,
                70,
                "zelle",
            )
        for u in (-81, -4):
            ups("Zellhalter", self.db((6, 44.4, 21.8), (u, 28, -12.6)), night, 8)
        for u in (-18, -15.3, -12.6, -9.9):
            ups("Pogo", self.frame * cyl(0.9, 10.5, (u, 3.6, 5.25)), brass)
        ups("USB-C IN", self.db((9.6, 7.53, 3.25), (-49.56, 52.375, 1.625)), metal, 2)
        ups("H1 OUT", self.db((14.6, 11, 6.6), (-32.77, 50.02, 3.3)), metal, 3)
        ups("OFF ON", self.db((13, 5.6, 6), (-15.49, 53.06, 3.2)), metal, 2)
        ups("Schalterhebel", self.db((3, 6.6, 2.4), (-13.99, 59.16, 3.4)), night)
        ups("BOOT", self.db((6, 5, 3.5), (-73.4, 54.5, 1.75)), night)
        self.put(
            "C-Winkel",
            self.db((24, 12, 8), (-55.56, 62.14, 1.17)),
            night,
            "ups",
            5,
            True,
        )
        self.put(
            "A-Winkel",
            self.db((14, 13, 9), (-32.77, 62.02, 3.3)).cut(pcb),
            rose,
            "ups",
            5,
            True,
        )
        self.mate("D", "C-Winkel", "A-Winkel", "Schaltschieber")
        self.mass.append(("Kleinteile", 18, Vector(0, self.d / 2, self.h * 0.45)))

    def routing(self):
        base = self.socket.from_local_coords(Vector(0, 0, 11.2))
        x, y, z = base
        self.lead(
            "Ladeeingang",
            [tuple(base), (x, y - 9, z + 9), (62, 95, 9.5), (62, self.p.arm_y + 29, 9.5)],
            8,
            4,
            "leitung",
            night,
            "Fassung",
            "Schutz",
        )
        # Kurzer Weg zur USB-C-Buchse der D, beide Enden liegen an der Öffnung.
        x, y, z = self.dp(-67.56, 63.14, 1.17)
        self.lead(
            "Ladekabel",
            [(54, self.p.arm_y + 29, 9.5), (54, 93, 9.5), (30, 93, z), (30, y, z), (x, y, z)],
            8,
            4,
            "leitung",
            night,
            "Schutz",
            "C-Winkel",
        )
        # H1 speist den Abzweig am Adapter. Leitung endet an der Prüfhülle.
        base = self.dp(-32.77, 66.1, 7.8)
        normal = Vector(0, -1, 0.55).normalized()
        contact = self.stack.intersect(Edge.make_line(base, base + normal * 65))
        tip = min(contact.vertices(), key=lambda v: (v.center() - base).length).center()
        out = Solid.make_cylinder(2.4, (tip - base).length, Plane(base, z_dir=normal))
        self.put(
            "H1-Kabel",
            out.cut(self.stack, self.guards["A-Winkel"]),
            rose,
            "leitung",
            4,
            True,
        )
        self.wires["H1-Kabel"] = {
            "path": [tuple(base), tuple(tip)],
            "length": (tip - base).length,
            "diameter": 4.8,
        }
        self.mate("H1-Kabel", "Pi", "A-Winkel")
        # Kabel der Box: oben links aus der ausgeklinkten Ecke, neben dem Pi vorbei zum Audio-HAT.
        # Es liegt höher als die Schrauben des Boxhalters, damit der Schraubendreher auch später hinkommt.
        x, y, z = -self.p.box_w / 2, self.box_front + 12.7, self.box_low + self.p.box_h - 4.6
        q = self.box_posts[0][1] + 6
        self.lead(
            "Tonleitung",
            [(x, y, z), (x - 8, y, z), (x - 8, 40, q), (self.stack.bounding_box().min.X, 40, q)],
            4,
            2.4,
            "leitung",
            night,
            "Box",
            "Pi",
        )
        # Stromkabel des Displays, zwei Adern Ø 1,6. Zwischen Box und Pi bleiben nur 3 mm. Deshalb liegt es
        # am Rücken des Displays bis x = -45,5 und geht dann durch die ausgeklinkte Ecke der Box am Pi vorbei.
        self.lead(
            "Displaystrom",
            [self.behind(-45.5, 31, 10.5), self.behind(-45.5, 31, 16), self.behind(-45.5, 28, 20)],
            3,
            3.2,
            "leitung",
            night,
            "Box",
            "Pi",
            "LCD",
        )
        part = {n: q for n, q, *_ in self.parts}
        self.close["Displaystrom / Lautsprecherbox"] = round(
            self.guards["Displaystrom"].distance_to(part["Lautsprecherbox"]), 5
        )
        self.close["09-boxhalter / 02-deckel"] = round(part["09-boxhalter"].distance_to(part["02-deckel"]), 5)
        # Vier Adern vom Lichtsockel durch die Rückwand, an der rechten Wand nach vorn zum Adapter
        x, q = self.light_hole
        base = Vector(x, 92, q)
        contact = self.stack.intersect(Edge.make_line(base, base + Vector(-60, -24, 0)))
        tip = min(contact.vertices(), key=lambda v: (v.center() - base).length).center()
        self.lead(
            "LED-Kabel",
            [(x, self.d + 1.2, q), tuple(base), tuple(tip)],
            5,
            2.8,
            "leitung",
            green,
            "LED",
            "Pi",
        )
        self.lead(
            "I2C",
            [(-62.5, 54.25, 9.5), (-62.5, 63, 9.5), (-62.5, 63, 24), (-48, 63, 24)],
            5,
            3,
            "leitung",
            brass,
            "Lage",
            "Pi",
        )

    def validate(self):
        independent = {}
        for (a, u), (b, v) in combinations(self.guards.items(), 2):
            if frozenset((a, b)) in self.contacts:
                continue
            pair = next((k for k in (a + " / " + b, b + " / " + a) if k in self.close_limits), None)
            table = self.close if pair else independent
            table[pair or a + " / " + b] = round(u.distance_to(v), 5)
        mounts = {
            "02": {"Schaltschieber"},
            "01": {
                "LED",
                "LED-Kabel",
                "Box",
                "D",
                "Lage",
                "SHT45",
                "DS3231",
                "Schutz",
                "Fassung",
            },
            "03": {"LCD"},
            "04": {"D"},
            "05": {"Fassung"},
            "06": {"Fassung", "Ladeeingang"},
            "07": {"Fassung"},
            "08": {"Fassung"},
            "09": {"Box"},
            "10": {"LED", "LED-Kabel"},
            "12": {"LED", "LED-Kabel"},
            "11": {"D", "Schaltschieber"},
        }
        mating = {}
        for name, obj in self.guards.items():
            for n, p, _, _ in self.parts:
                if not (n[:2].isdigit() and n[2] == "-"):
                    continue
                dist = round(obj.distance_to(p), 5)
                table = mating if name in mounts.get(n[:2], set()) else independent
                if name + " / " + n in self.close_limits:
                    table = self.close
                table[name + " / " + n] = dist
        for pose, line in self.external.items():
            for i, (name, obj, _, group) in enumerate(self.parts):
                if group in ("stecker", "kabel"):
                    continue
                independent[f"Aussenkabel {pose} / {i} {name}"] = round(
                    line.distance_to(obj), 5
                )
        gaps = dict(sorted(independent.items(), key=lambda item: item[1]))
        print("Kleinste Abstände:", list(gaps.items())[:12], flush=True)
        assert min(gaps.values()) >= 3, {k: v for k, v in gaps.items() if v < 3}
        print("Box, Abstand und Grenze:", {k: (v, self.close_limits[k]) for k, v in self.close.items()}, flush=True)
        assert self.close.keys() == self.close_limits.keys()
        assert all(v >= self.close_limits[k] for k, v in self.close.items()), self.close
        mass = sum(g for _, g, _ in self.mass)
        cg = sum((pt * g for _, g, pt in self.mass), Vector()) / mass
        stability = {}
        for mode, spots in self.pads.items():
            lying = mode == "Boden"
            side = self.stand["liegend" if lying else "ruecken"]
            height = (cg.Z if lying else self.d - cg.Y) + side
            px, py = cg.X, cg.Y if lying else cg.Z
            # Abstand des Schwerpunkts zur nächsten Kante des Vierecks aus den Füßen
            margin = min(
                ((bx - ax) * (py - ay) - (by - ay) * (px - ax)) / math.hypot(bx - ax, by - ay)
                for (ax, ay), (bx, by) in zip(spots, spots[1:] + spots[:1])
            )
            assert margin > 0
            stability[mode] = {
                "margin": round(margin, 2),
                "height": round(height, 2),
                "angle": round(math.degrees(math.atan2(margin, height)), 2),
                "tip_N": round(
                    9.81 * mass / 1000 * margin / ((self.h if lying else self.d) + side), 2
                ),
            }
        # Tatsächliche Außenmaße der Haube in beiden Lagen, nicht nur der Nennquerschnitt.
        distances = {}
        for mode in ["liegend", "ruecken"]:
            shell = [
                obj.bounding_box()
                for _, obj, _, group in self.parts
                if group == "stecker"
            ]
            clearance = min(
                (b.min.Z if mode == "liegend" else self.d - b.max.Y) + self.stand[mode]
                for b in shell
            )
            assert abs(self.external_clearance[mode] - clearance) < 0.01
            distances[mode] = round(clearance, 3)
            b = self.external[mode].bounding_box()
            assert (
                abs((b.min.Z if mode == "liegend" else self.d - b.max.Y) + self.stand[mode])
                < 0.001
            )
        cells = min(
            p.distance_to(self.stack) for _, p, _, kind in self.parts if kind == "zelle"
        )
        result = {
            "license": COPY,
            "parameters": vars(self.p),
            "size": [self.w, self.d, self.h],
            "size_total": [self.w, self.d + self.p.base, self.h],
            "mass_g": round(mass, 1),
            "cg": [round(v, 2) for v in cg],
            "pads": self.pads,
            "stability": stability,
            "plug_clearance": distances,
            "cell_to_stack": round(cells, 3),
            "hardware_weights": [
                (n, round(g, 2), [round(a, 2) for a in c]) for n, g, c in self.mass
            ],
            "independent": gaps,
            "close": {k: {"mm": v, "min": self.close_limits[k]} for k, v in self.close.items()},
            "mounts": mating,
            "interfaces": [
                sorted(c) for c in sorted(self.contacts, key=lambda c: sorted(c))
            ],
            "wires": self.wires,
            "parts": {},
            "assembly_count": len(self.parts),
        }
        print(
            "Stand",
            result["mass_g"],
            result["cg"],
            stability,
            distances,
            cells,
            flush=True,
        )
        return result

    def output(self, out):
        result = self.validate()
        out.mkdir(exist_ok=True, parents=True)
        for name, (part, qty) in sorted(self.prints.items()):
            # Drucklage am Ursprung, nicht die Koordinaten der Baugruppe.
            bb = part.bounding_box()
            part = part.translate(-bb.min)
            part.label = name + " - " + COPY
            assert export_step(part, out / (name + ".step"), write_pcurves=False)
            result["parts"][name] = {
                "count": qty,
                "volume": round(vol(part), 4),
                "bed_size": [round(v, 3) for v in bb.size],
                "triangles": make3mf(part, name, out),
            }
            print(name, result["parts"][name], flush=True)
        allparts = Compound(children=[p for _, p, _, _ in self.parts], label=COPY)
        assert export_step(allparts, out / "baugruppe.step", write_pcurves=False)
        (out / "pruefung.json").write_text(
            json.dumps(result, ensure_ascii=False, indent=2) + "\n"
        )
        self.viewer(out, result)

    def viewer(self, out, result):
        origin = (1, 0, 0)
        plane = Plane(origin, z_dir=(1, 0, 0))
        meshes = []
        objects = self.parts + [
            ("Leitung Stand", self.external["ruecken"], night, "kabel2")
        ]
        caps = []
        for name, part, color, kind in objects:
            for surface in part.intersect(plane) or []:
                if surface.area > 0.001:
                    caps.append((name, surface, color, "schnitt"))

        def encode(items, fmt, scale):
            data = b"".join(
                struct.pack("<3" + fmt, *(round(v * scale) for v in item))
                for item in items
            )
            return base64.b64encode(data).decode("ascii")

        for name, part, color, kind in objects + caps:
            vs, fs = part.tessellate(0.09, 0.26)
            assert len(vs) < 65536
            meshes.append([name, color, kind, encode(vs, "h", 100), encode(fs, "H", 1)])
        output = {
            k: result[k]
            for k in ["size", "mass_g", "cg", "stability", "parts", "cell_to_stack"]
        }
        output.update(
            section=[origin, [1, 0, 0]],
            front=self.front,
            mid=round(self.mid, 3),
            glass=self.bezel,
            socket=list(self.socket.origin),
            base=self.p.base,
            ton=[46, round(self.box_front + 11.4, 2), round(self.box_low + self.p.box_h / 2, 2)],
            leds=[[round(v, 2) for v in at] for at in self.leds],
            usv=list(self.frame.origin),
            meshes=meshes,
        )
        (out / "modell.js").write_text(
            "/* "
            + COPY
            + " */\nwindow.cassettoDruck="
            + json.dumps(output, separators=(",", ":"))
            + ";\n"
        )


def make3mf(part, name, out):
    vs, fs = part.tessellate(0.025, 0.16)
    mesh = trimesh.Trimesh(
        vertices=np.array([list(v) for v in vs]).round(6), faces=fs, process=True
    )
    mesh.update_faces(mesh.nondegenerate_faces())
    mesh.remove_unreferenced_vertices()
    assert (
        mesh.is_volume
        and mesh.body_count == 1
        and abs(mesh.volume / vol(part) - 1) < 0.002
    ), (name, mesh.is_volume, mesh.body_count, mesh.volume / vol(part))
    vertices = "".join(
        '<vertex x="{:.6f}" y="{:.6f}" z="{:.6f}"/>'.format(*tuple(v))
        for v in mesh.vertices
    )
    triangles = "".join(
        '<triangle v1="{}" v2="{}" v3="{}"/>'.format(*t) for t in mesh.faces
    )
    profile = (
        PATTERN
        if name[:2] in ("01", "02", "10")
        else PATTERN.replace("30% gyroid", "100% rectilinear")
    )
    model = f'''<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xml:lang="de-DE" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
<metadata name="Title">{escape(name)}</metadata><metadata name="Designer">{COPY}</metadata>
<metadata name="Description">{profile}</metadata><metadata name="LicenseTerms">CC BY-NC-SA</metadata>
<resources><object id="1" type="model" name="{name}"><mesh><vertices>{vertices}</vertices><triangles>{triangles}</triangles></mesh></object></resources>
<build><item objectid="1"/></build></model>'''
    with zipfile.ZipFile(out / (name + ".3mf"), "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr(
            "[Content_Types].xml",
            '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/></Types>',
        )
        z.writestr(
            "_rels/.rels",
            '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>',
        )
        z.writestr("3D/3dmodel.model", model)
    return len(mesh.faces)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("CAD-Prüfungen benötigen Python ohne -O")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--vents", action="store_true", help="15 optionale Schlitze im Deckel"
    )
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    model = PrintB(Parameters(vents=args.vents))
    model.tray()
    model.magnetic()
    model.modules()
    model.routing()
    model.output(args.out or ROOT / ("B-luft" if args.vents else "B-druck"))
