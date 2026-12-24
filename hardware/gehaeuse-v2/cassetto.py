"""Cassetto, Entwurfsmodelle A / B / S. Millimeter, X rechts, Y nach hinten, Z oben.
Nach Mello von Emiel Janson, CC BY-NC-SA, siehe README.md. Python 3.12, build123d 0.15.
"""

import argparse
import base64
import json
import math
import struct
from dataclasses import dataclass
from itertools import combinations
from pathlib import Path

import trimesh
from build123d import (
    Axis,
    Box,
    Color,
    Compound,
    Cylinder,
    Edge,
    Kind,
    Plane,
    Polygon,
    Solid,
    Vector,
    Wire,
    export_step,
    export_stl,
    extrude,
    fillet,
    offset,
)

ROOT = Path(__file__).resolve().parent
W0, D0, H0 = 159.4, 103.8, 85.69
T, GAP = 3.0, 3.0
D_WIDTH, D_EDGE, D_THICK = 85.0, 62.5, 38.6
ANGLE = 15.0
C, S = math.cos(math.radians(ANGLE)), math.sin(math.radians(ANGLE))
TAN = S / C
GLASS_START = 6.0
GLASS_CENTRE = GLASS_START + 91.5 / 2
STACK_DEPTH = 55.0  # inklusive Reserve für Stecker und Adapter
STACK_W, STACK_L = 96.0, 56.0
PORT_R, NUT_R, BARREL = 11.2, 15.0, 28.5
LEAD_R, BEND = 2.4, 19.2
# Farbwerte auch für die Offline-Ansicht
IVORY, DARK, METAL = "f7f0dd", "30323d", "adb8c0"
PCB, GREEN, GOLD, SIGNAL = "2465a2", "277961", "ffb53b", "6cebc6"


@dataclass(frozen=True)
class Variant:
    name: str
    shell: str
    port_y: float
    port_z: float
    glass_x: float

    # Wachstumsraster: A und B in 0,1 mm, S in 0,1 Prozentpunkten
    def size(self, tick):
        k = 1 + tick / 1000 if self.name == "S" else 1
        w = round(W0 * k, 2)
        d = round(D0 * k + (tick / 10 if self.name == "B" else 0), 2)
        h = round(H0 * k + (tick / 10 if self.name == "A" else 0), 2)
        cap = 99.5 if self.name == "B" else d - 9.0
        return w, d, h, cap


VARIANTS = {
    "A": Variant("A", "88b9af", 79, 27, 0),
    "B": Variant("B", "97b8d9", 91.8, 21, 0),
    "S": Variant("S", "b5a2dc", 50.5, 23, -10),
}


def box(size, centre, radius=0, axis=Axis.Z):
    shape = Box(*size)
    if radius:
        shape = fillet(shape.edges().filter_by(axis), radius)
    return shape.translate(centre)


def cyl(r, h, centre, axis="z"):
    rot = {"x": (0, 90, 0), "y": (90, 0, 0), "z": (0, 0, 0)}
    return Cylinder(r, h, rotation=rot[axis]).translate(centre)


def rounded(points, r):
    """Tangentiale Kreisbögen auch bei Ebenenwechsel. Verwirft zu kurze Geraden."""
    p = [Vector(*v) for v in points]
    edges = []
    start = p[0]
    for a, b, c in zip(p, p[1:], p[2:]):
        u, v = (a - b).normalized(), (c - b).normalized()
        h = math.acos(u.dot(v)) / 2
        t = r / math.tan(h)
        m = b + (u + v).normalized() * (r / math.sin(h) - r)
        if (b + u * t - start).dot(u) > 1e-5:
            raise ValueError(f"Knick {b}, {start}")
        edges.extend(
            [Edge.make_line(start, b + u * t), Edge.make_three_point_arc(b + u * t, m, b + v * t)]
        )
        start = b + v * t
    assert (p[-1] - start).dot(v) > 0
    return Wire(edges + [Edge.make_line(start, p[-1])])


def prism(points, w, inset=0):
    section = Polygon(*points, align=None)
    if inset:
        section = offset(section, -inset, kind=Kind.INTERSECTION)
    return extrude(Plane.YZ * section, amount=w / 2 - inset, both=True)


class Model:
    def __init__(self, variant, tick):
        self.var, self.tick = variant, tick
        self.id = variant.name
        self.w, self.d, self.h, self.cap = variant.size(tick)
        self.front = self.h - self.cap * TAN
        self.speaker_z = self.front - 31.5
        self.profile = [(0, 0), (self.d, 0), (self.d, self.h), (self.cap, self.h), (0, self.front)]
        self.parts, self.guards, self.mass = [], {}, []
        self.e = self.w / 2
        self.port = (-self.e, variant.port_y, variant.port_z)
        self.gx = variant.glass_x
        # Herstellerkoordinaten der UPS: PCB u=-85..0, v=0..56, n=-1,6..0.
        # n ist die Pogo-Seite. Schutzplatte n=-28,1 liegt auf vier Hülsen.
        if self.id == "A":
            self.frame = Plane((60.5, self.d / 2 + 45.3, 34.1), x_dir=(0, 1, 0), z_dir=(0, 0, 1))
        elif self.id == "B":
            self.frame = Plane((42.5, self.d - 34.1, 6), x_dir=(1, 0, 0), z_dir=(0, -1, 0))
        else:
            self.frame = Plane((self.e - 34.1, self.d - 101, 6), x_dir=(0, -1, 0), z_dir=(-1, 0, 0))
        self.ups = self.db((D_WIDTH, D_EDGE, D_THICK), (-42.5, 31.25, -8.8))
        if self.id != "A":
            self.ups = Compound(
                children=[
                    self.db((85, 57.1, 38.6), (-42.5, 28.55, -8.8)),
                    self.db((10, 5.4, 6), (-14, 59.8, 4)),
                ]
            )
        self.stack = self.tilt((STACK_W, STACK_L, STACK_DEPTH - 16.52), 16.52)
        self.panel = self.tilt((126, 74, 10.5), 1.6)
        self.centre = self.dp(-49.56, 56.14, 1.17)
        self.usb_a = self.dp(-32.77, 55.52, 3.3)

    def dp(self, *xyz):
        return self.frame.from_local_coords(Vector(*xyz))

    def db(self, size, centre):
        return self.frame * box(size, centre)

    def tilt(self, size, normal, radius=0, x=0, s=GLASS_CENTRE):
        return (
            box(size, (x, s, -normal - size[2] / 2), radius)
            .rotate(Axis.X, ANGLE)
            .translate((self.gx, 0, self.front))
        )

    def add(self, name, shape, color, grams=0, group="innen"):
        shape.label, shape.color = name, Color("#" + color)
        self.parts.append((name, shape, color, group))
        if grams:
            self.mass.append((name, grams, shape.center()))

    def guards_base(self):
        self.guards.update(D=self.ups, Pi=self.stack, LCD=self.panel)
        for side in (-1, 1):
            self.guards[f"Ton{side}"] = cyl(20, 20, (side * 46, 13, self.speaker_z), "y")
        self.guards["LED"] = box((17, 8, 14), (0, 7, self.speaker_z))
        # Angenommene kompakte USB-A-Winkelkappe und Abgang Richtung Adapter.
        plug = self.db((14, 13, 9), (-32.77, 62.02, 3.3))
        self.guards["A-Stecker"] = plug
        # Gerader C-Stecker bei A, liegender 90°-Abgang bei B und S
        if self.id == "A":
            self.plug = self.db((13.5, 34, 9.5), (-49.56, 73.14, 1.17))
            self.tail = self.dp(-49.56, 90.14, 1.17)
        else:
            self.plug = self.db((24, 12, 8), (-55.56, 62.14, 1.17))
            self.tail = self.dp(-67.56, 63.14, 1.17)
        self.guards["C-Stecker"] = self.plug
        self.guards["Buchse"] = cyl(NUT_R, 5, (-self.e + 5.5, *self.port[1:]), "x").fuse(
            cyl(10.9, 17, (-self.e + 11.5, *self.port[1:]), "x"),
            cyl(6, BARREL - 20, (-self.e + (BARREL + 20) / 2, *self.port[1:]), "x"),
        )

    def criterion(self):
        """Monotone, notwendige Bedingung, die das Raster nach unten begrenzt."""
        if self.id == "A":
            return self.speaker_z - 20 - self.ups.bounding_box().max.Z
        if self.id == "B":
            return self.ups.bounding_box().min.Y - self.stack.bounding_box().max.Y
        return min(
            self.ups.bounding_box().min.Y - 23,
            self.ups.distance_to(self.panel),
            self.ups.distance_to(self.stack),
        )

    def leads(self):
        x, y, z = self.tail
        ex, ey, ez = -self.e + BARREL, *self.port[1:]

        def path(q):
            if self.id == "A":
                return [
                    (x, y, z),
                    (q, y, z),
                    (q, 8.5, z),
                    (-8, 8.5, 20),
                    (-8, ey, ez),
                    (ex, ey, ez),
                ]
            if self.id == "B":
                return [
                    (x, y, z),
                    (-63, y, z),
                    (-48, y, 8.5),
                    (-48, 51, 8.5),
                    (q, 51, 8.5),
                    (q, ey, ez),
                    (ex, ey, ez),
                ]
            return [(x, y, z), (x, q, z), (-31, q, z), (-31, q, ez), (-31, ey, ez), (ex, ey, ez)]

        # 300 mm inkl. 5 mm Flansch und 7 mm Eintauchtiefe des Steckers.
        target = 300 - BARREL - 5 - 7 - (34 if self.id == "A" else 25)
        lo, hi = {"A": (58, 71), "B": (-9, 12), "S": (self.d - 13, self.d - 8.4)}[self.id]
        for _ in range(16):
            mid = (lo + hi) / 2
            q = -mid if self.id == "A" else mid
            wire = rounded(path(q), BEND)
            if wire.length < target:
                lo = mid
            else:
                hi = mid
        self.wire, self.route = wire, path(q)
        self.length_error = abs(wire.length - target)
        self.guards["Ladekabel"] = Solid.sweep(
            Wire.make_circle(LEAD_R, Plane(self.tail, z_dir=wire % 0)), wire
        )
        # 5-V-Litze tritt rechtwinklig aus H1 aus und endet an der Pi-Hülle.
        base = self.dp(-32.77, {"A": 68, "B": 67, "S": 65}[self.id], 7.8)
        normal = self.frame.z_dir
        if self.id == "B":
            normal = Vector(0, -1, -0.9).normalized()
        if self.id == "S":
            normal = Vector(-1, 0, -0.58).normalized()
        target_face = self.stack
        segment = Edge.make_line(base, base + normal * 65)
        contact = target_face.intersect(segment)
        assert contact, (base, normal)
        tip = min(contact.vertices(), key=lambda v: (v.center() - base).length).center()
        self.guards["5V"] = Solid.make_cylinder(2.4, (tip - base).length, Plane(base, z_dir=normal))

    def sensors(self):
        # x-Vorzeichen, Tiefe, Höhe, Reserve für Platine einschließlich Stecker
        if self.id == "S":
            return [(-1, 80.5, 23), (-1, 108.5, 28), (-1, 19.5, 28)]
        if self.id == "B":
            return [(1, 41, 23), (1, 72, 23), (1, 106, 23)]
        return [(1, 40, 26), (1, 72, 26), (-1, 80, 59)]

    def guard_sensors(self):
        for name, (side, y, z) in zip(["Lage", "RTC", "Klima"], self.sensors()):
            self.guards[name] = box(
                (10, 24 if name == "Lage" else 26, 23),
                ((self.e - (13.2 if self.id == "S" and name != "Lage" else 11)) * side, y, z),
            )

    def checks(self):
        self.guards_base()
        self.leads()
        self.guard_sensors()
        # Beabsichtigte Schnittstellen zwischen Teil und Buchse / Gegenstück.
        contacts = [
            ("D", "A-Stecker"),
            ("D", "C-Stecker"),
            ("Buchse", "Ladekabel"),
            ("C-Stecker", "Ladekabel"),
            ("A-Stecker", "5V"),
            ("Pi", "5V"),
            ("Pi", "LCD"),
        ]
        self.gaps = {}
        for (a, u), (b, v) in combinations(self.guards.items(), 2):
            if (a, b) not in contacts:
                self.gaps[a + " / " + b] = u.distance_to(v)
        # Die Schleife muss auch vom eigenen Buchsenkörper frei bleiben.
        edges = self.wire.edges()
        self.gaps["Kabel / Rueckweg zur Buchse"] = min(
            e.distance_to(self.guards["Buchse"]) - LEAD_R for e in edges[:-1]
        )
        return min(self.gaps.values())

    def shell(self):
        outer = prism(self.profile, self.w)
        outer = fillet(outer.edges().filter_by(Axis.Z), 8)
        bottom = [ed for ed in outer.edges() if ed.bounding_box().max.Z < 0.01]
        outer = fillet(bottom, 2.4)
        top = [ed for ed in outer.edges() if ed.bounding_box().min.Z > self.front - 1]
        outer = fillet(top, 2.5)
        inner = prism(self.profile, self.w, T)
        inner = fillet(inner.edges().filter_by(Axis.Z), 5)
        self.outer = outer
        # Horizontaler Schnitt, geschlossene Bodenplatte. Schale mit offener Unterseite.
        cut = box((self.w + 4, self.d + 4, 10), (0, self.d / 2, T - 5))
        floor = outer & cut
        ring = outer.cut(inner, cut)
        # 0,7 Glas + 0,9 Dichtungstiefe. Die Auflage stützt nur den Glasrand.
        lip = self.tilt((144.2, 92.3, 5.6), -4, 5.4)
        window = self.tilt((134, 81.5, 15), -2, 3.8)
        ring = ring.cut(lip, window)
        fixes, drills, bolts = [], [], []
        for side in (-1, 1):
            for yc in (10, self.d - 10):
                xc = side * (self.e - 7)
                fixes.append(cyl(4.6, 9, (xc, yc, 7.5)))
                drills.append(cyl(2.05, 7, (xc, yc, 5.5)))
                bolts += [cyl(1.7, 6, (xc, yc, 1)), cyl(3.1, 2.6, (xc, yc, 0.6))]
        # Der IIS2DULPX sitzt fest auf zwei Gewindedomen, Raster vor Druck bestätigen.
        side, y, z = self.sensors()[0]
        for sign in (-1, 1):
            yy, zz = y + sign * 8.5, z + sign * 8.5
            fixes.append(cyl(3.3, 3.6, (side * (self.e - 4.2), yy, zz), "x"))
            drills.append(cyl(1.42, 4.7, (side * (self.e - 4.45), yy, zz), "x"))
        # M2,5-Raster aus dem D-STEP. Hülsen tragen nur die vier Stützpunkte.
        spacers, holes = [], []
        for u in (-61.5, -3.5):
            for v in (3.5, 52.5):

                def pillar(r, h, n, u=u, v=v):
                    return self.frame * cyl(r, h, (u, v, n))

                spacers.append(pillar(3, 3.6, -29.9))
                holes += [pillar(1.45, 8, -31.1), pillar(2.75, 2.6, -33.65)]
        if self.id == "A":
            floor = floor.fuse(*spacers).cut(*holes)
        else:
            fixes.extend(spacers)
            drills.extend(holes)
        floor = floor.cut(*bolts)
        ring = ring.fuse(*fixes).cut(*drills)
        self.before_vents = ring.volume
        ports = [cyl(PORT_R, 7, (-self.e + 1.5, *self.port[1:]), "x")]
        # Luftwege ausschließlich an den Flanken, in jeder Lage frei.
        for side in (-1, 1):
            zones = {
                "A": [(38, 48), (70, 75)],
                "B": [(47, 43), (self.d - 25, 48)],
                "S": [(45, 50), (self.d - 27, 49)],
            }[self.id]
            for ym, zm in zones:
                for i in range(-2, 3):
                    ports.append(
                        box((7, 2.8, 13), (side * (self.e - 1.5), ym + 5.4 * i, zm), 1.39, Axis.X)
                    )
        xsign, yc, zc = self.sensors()[2]
        for delta in (-5.4, 0, 5.4):
            ports.append(box((7, 2.8, 9), (xsign * (self.e - 1.5), yc + delta, zc), 1.39, Axis.X))
        for i in range(-8, 9):
            for j in range(-2, 3):
                ports.append(cyl(2, 6, (8 * i, 1.5, self.speaker_z + 8 * j), "y"))
        ring = ring.cut(*ports)
        assert self.before_vents - ring.volume > 85 * math.pi * 4 * T + math.pi * PORT_R**2 * T
        self.ring, self.floor = ring, floor
        for name, part, col in [("Schale", ring, self.var.shell), ("Boden", floor, DARK)]:
            assert part.is_valid and len(part.solids()) == 1, (
                name,
                part.is_valid,
                len(part.solids()),
            )
            self.add(name, part, col, part.volume * 0.00127 * 0.85, "druck")
        # Volumenüberschneidungen auch für Montageschnittstellen ausschließen.
        self.wall = {}
        for name, g in self.guards.items():
            for n, p in [("Schale", ring), ("Boden", floor)]:
                dist = g.distance_to(p)
                if dist < 0.001:
                    v = sum(x.volume for x in g.intersect(p) or [])
                    assert v < 1e-4, (name, n, v)
                self.wall[name + " / " + n] = dist

    def check_wall(self):
        mounts = {
            "D / Boden" if self.id == "A" else "D / Schale",
            "Ton1 / Schale",
            "Ton-1 / Schale",
            "LED / Schale",
            "Buchse / Schale",
            "Lage / Schale",
        }
        return {k: round(v, 3) for k, v in self.wall.items() if k not in mounts and v < GAP - 1e-5}

    def assembly(self):
        # Display, Rückteil, Distanzhülsen und aufgesetzter Pi mit HAT/Adapter
        self.add("Glas", self.tilt((143.4, 91.5, 0.7), 0.9, 5), "191c2b", 30, "glas")
        self.add("Touch Display 2", self.tilt((125, 73, 9.7), 1.6, 2.5), METAL, 75)
        for x in (-37.8, 20.2):
            for y in (-24.5, 24.5):
                post = cyl(2.5, 5.22, (x, GLASS_CENTRE + y, -13.91))
                self.add(
                    "Pi-Huelse",
                    post.rotate(Axis.X, ANGLE).translate((self.gx, 0, self.front)),
                    IVORY,
                )
        self.add("Pi 3B", self.tilt((85, 56, 1.6), 16.52, 2, x=1.2), GREEN, 29)
        self.add("USB und RJ45", self.tilt((19, 50, 16), 18.12, 1, x=36), METAL, 16)
        self.add("GPIO", self.tilt((51, 6, 12), 18.12, x=-7, s=GLASS_CENTRE + 24), DARK, 3)
        self.add("WM8960", self.tilt((65, 56, 2), 30.12, 1.8, x=-7), PCB, 18)
        self.add(
            "Steckadapter",
            self.tilt((70, 30, 17), 32.12, 1, x=-9, s=GLASS_CENTRE + 10),
            "446473",
            25,
        )
        # Die beiden Membranen sitzen unmittelbar hinter dem 8-mm-Raster.
        for x in (-46, 46):
            self.add("Lautsprecher", cyl(20, 7, (x, 6.5, self.speaker_z), "y"), "262735", 12)
            self.add("Magnet", cyl(14, 13, (x, 16.5, self.speaker_z), "y"), "505465", 24)
        self.add("Diffusor", box((17, 2, 7), (0, 4, self.speaker_z), 2.5, Axis.Y), SIGNAL, 1)
        for x in (-3.47, 3.47):
            self.add("SK9822", box((5, 3, 5), (x, 6.5, self.speaker_z)), GOLD, 0.5)
        self.add("Streifen", box((15, 1, 10), (0, 8.5, self.speaker_z)), IVORY)
        for name, tag, size, g in [
            ("Lage", "IIS2DULPX", (1.6, 22, 22), 4),
            ("RTC", "DS3231", (7.8, 25.4, 17.8), 8),
            ("Klima", "SHT45", (4.8, 25.5, 17.7), 3),
        ]:
            x, y, z = self.guards[name].center()
            if name == "Lage":
                x += math.copysign(4.2, x)
            sensor = box(size, (x, y, z), 1.4, Axis.X)
            if name == "Lage":
                for sign in (-1, 1):
                    sensor = sensor.cut(cyl(1.15, 4, (x, y + sign * 8.5, z + sign * 8.5), "x"))
            self.add(tag, sensor, "c24753" if name == "Lage" else "3b708b", g)
        self.add("UPS HAT D", self.db((85, 56, 1.6), (-42.5, 28, -0.8)), PCB, 26)
        self.add("PMMA", self.db((85, 56, 1.5), (-42.5, 28, -27.35)), "65728b", 9)
        for i, v in enumerate((17.3, 38.7), 1):
            self.add(
                f"21700-{i}", self.frame * cyl(10.5, 70, (-42.5, v, -13.2), "x"), GOLD, 70, "zelle"
            )
        for u in (-81, -4):
            self.add("Zellhalter", self.db((6, 44.4, 21.8), (u, 28, -12.6)), DARK, 8)
        for u in (-61.5, -3.5):
            for v in (3.5, 52.5):
                self.add("M2.5 USV", self.frame * cyl(2.2, 25, (u, v, -14.1), "z"), METAL, 2)
                self.add("M2.5 oben", self.frame * cyl(2.2, 9, (u, v, 4.5), "z"), METAL, 1)
        for u in (-18, -15.3, -12.6, -9.9):
            self.add("Pogo", self.frame * cyl(0.9, 10.5, (u, 3.6, 5.25)), GOLD)
        self.add("USB-C IN", self.db((9.6, 7.53, 3.25), (-49.56, 52.375, 1.625)), METAL, 2)
        self.add("H1 OUT", self.db((14.6, 11, 6.6), (-32.77, 50.02, 3.3)), METAL, 3)
        self.add("OFF ON", self.db((9, 11.7, 4), (-14, 56.6, 4)), "df7259", 2)
        self.add("BOOT", self.db((6, 5, 3.5), (-73.4, 54.5, 1.75)), DARK)
        for name, g in [("A-Stecker", 5), ("C-Stecker", 5), ("5V", 5), ("Ladekabel", 13)]:
            component = self.guards[name]
            if name == "A-Stecker":
                component = component.cut(self.db((85, 56, 1.6), (-42.5, 28, -0.8)))
            if name == "5V":
                component = component.cut(self.stack, self.guards["A-Stecker"])
            self.add(name, component, "df7259" if name == "5V" else "42516c", g)
        _, y, z = self.port
        self.add(
            "Gewinde",
            cyl(10.9, 20, (-self.e + 10, y, z), "x").fuse(
                cyl(6, BARREL - 20, (-self.e + (BARREL + 20) / 2, y, z), "x")
            ),
            DARK,
            5,
        )
        self.add(
            "Mutter",
            cyl(NUT_R, 5, (-self.e + 5.5, y, z), "x").cut(cyl(10.9, 7, (-self.e + 5.5, y, z), "x")),
            METAL,
            4,
        )
        flange = cyl(13.75, 5, (-self.e - 2.5, y, z), "x")
        flange = fillet(flange.edges().filter_by_position(Axis.X, -self.e - 5.1, -self.e - 4.9), 1)
        slot = box((7, 10, 4), (-self.e - 2.5, y, z), 1.95, Axis.X)
        self.add("USB-C Flansch", flange.cut(slot), DARK, 5, "port")
        self.add("USB-C Zunge", box((1, 7, 0.9), (-self.e - 4, y, z)), IVORY, 0, "port")
        # Pads ragen 1,5 mm vor. Für die Standrechnung zählen nur ihre Mittelpunkte.
        self.pads = {
            "Boden": (self.e - 15, 13, self.d - 13),
            "Ruecken": (self.e - 13, 8, self.h - 8),
            "Front": (self.e - 13, 8, self.front - 7),
        }
        for mode, (dx, lo, hi) in self.pads.items():
            for x in (-dx, dx):
                for i in [lo, hi]:
                    if mode == "Boden":
                        pad = cyl(5, 1.5, (x, i, -0.75))
                    else:
                        pad = cyl(4, 1.5, (x, -0.75 if mode == "Front" else self.d + 0.75, i), "y")
                    self.add("Pad " + mode, pad, DARK, 0.5, "pad")
        # Kleine Komponenten ohne sichere Einbaukoordinaten als zentrale Pauschale.
        self.mass.append(("Kleinteile", 20, Vector(0, self.d / 2, self.h * 0.45)))
        for label, part, _, _ in self.parts:
            assert part.is_valid and part.volume > 0, label

    def report(self):
        mass = sum(m for _, m, _ in self.mass)
        cg = sum((p * m for _, m, p in self.mass), Vector()) / mass
        stability = {}
        for name, (dx, lo, hi) in self.pads.items():
            q = cg.Y if name == "Boden" else cg.Z
            height = {"Boden": cg.Z, "Ruecken": self.d - cg.Y, "Front": cg.Y}[name] + 1.5
            edge = min(dx - abs(cg.X), q - lo, hi - q)
            assert edge > 0
            stability[name] = {
                "margin": round(edge, 2),
                "height": round(height, 2),
                "angle": round(math.degrees(math.atan2(edge, height)), 2),
            }
        prev = Model(self.var, self.tick - 1)
        prev.checks()
        key = min(prev.gaps, key=prev.gaps.get)
        assert prev.gaps[key] < GAP or prev.length_error > 0.002
        cell_gap = min(p.distance_to(self.stack) for _, p, _, kind in self.parts if kind == "zelle")
        return {
            "cell_to_pi": round(cell_gap, 4),
            "variant": self.id,
            "dimensions": [self.w, self.d, self.h],
            "front": self.front,
            "port": self.port,
            "glass_x": self.gx,
            "tick": self.tick,
            "previous": {
                "pair": key,
                "gap": round(prev.gaps[key], 5),
                "cableError": prev.length_error,
            },
            "gaps": {k: round(v, 5) for k, v in sorted(self.gaps.items(), key=lambda i: i[1])},
            "walls": {k: round(v, 5) for k, v in sorted(self.wall.items(), key=lambda i: i[1])},
            "route": self.route,
            "length": self.wire.length,
            "radius": BEND,
            "pads": self.pads,
            "mass": round(mass, 1),
            "cg": [round(t, 2) for t in cg],
            "stability": stability,
            "weights": [(n, round(g, 2), [round(a, 2) for a in c]) for n, g, c in self.mass],
            "volume": [round(s.volume, 4) for s in (self.ring, self.floor)],
        }

    def export(self):
        assert not self.check_wall(), self.check_wall()
        self.assembly()
        folder = ROOT / self.id
        folder.mkdir(exist_ok=True)
        for name, p in [("schale", self.ring), ("boden", self.floor)]:
            ok = export_stl(p, folder / (name + ".stl"), tolerance=0.035, angular_tolerance=0.18)
            assert ok
            path = folder / (name + ".stl")
            # OCCT liefert an der Dachkante zwei Nullflächen bei Float32-Rundung.
            mesh = trimesh.load_mesh(path)
            mesh.update_faces(mesh.nondegenerate_faces())
            mesh.remove_unreferenced_vertices()
            assert (
                mesh.is_volume and mesh.body_count == 1 and abs(mesh.volume / p.volume - 1) < 0.0002
            )
            mesh.export(path)
            with path.open("r+b") as out:
                out.write(b"Cassetto - nach Mello von Emiel Janson - CC BY-NC-SA".ljust(80))
        for name, parts in [
            ("gehaeuse", [self.ring, self.floor]),
            ("baugruppe", [p for _, p, _, _ in self.parts]),
        ]:
            group = Compound(
                children=parts, label=f"Cassetto {self.id} - nach Mello von Emiel Janson - CC BY-NC-SA"
            )
            ok = export_step(group, folder / (name + ".step"), write_pcurves=False)
            assert ok
        report = self.report()
        (folder / "pruefung.json").write_text(
            json.dumps(report, indent=2, ensure_ascii=False) + "\n"
        )
        print(
            self.id,
            report["dimensions"],
            report["previous"],
            report["cg"],
            report["mass"],
            report["stability"],
        )
        # Kompaktes Dreiecksnetz für file://, Koordinaten in Hundertstelmillimetern.
        meshes = []
        # Reale Schnittflächen als Deckflächen der drei interaktiven Schnitte.
        slices = {
            "A": ((0, 47, 0), (0, 1, 0)),
            "B": ((1, 0, 0), (1, 0, 0)),
            "S": ((82, 0, 0), (-1, 0, 0)),
        }
        origin, direction = slices[self.id]
        plane = Plane(origin, z_dir=direction)
        faces = []
        for name, p, color, kind in self.parts:
            for surface in p.intersect(plane) or []:
                if surface.area > 0.001:
                    faces.append((name, surface, color, "schnitt"))
        for name, p, color, kind in self.parts + faces:
            vs, fs = p.tessellate(0.09, 0.26)
            assert len(vs) < 65536

            def encoded(items, fmt, scale):
                data = b"".join(
                    struct.pack("<3" + fmt, *(round(v * scale) for v in item)) for item in items
                )
                return base64.b64encode(data).decode("ascii")

            meshes.append([name, color, kind, encoded(vs, "h", 100), encoded(fs, "H", 1)])
        output = {
            "section": [origin, direction],
            "cg": report["cg"],
            "mass": report["mass"],
            "stability": report["stability"],
            "cellGap": report["cell_to_pi"],
            "size": report["dimensions"],
            "glass": self.gx,
            "front": self.front,
            "meshes": meshes,
        }
        (folder / "modell.js").write_text(
            "/* Mello · Emiel Janson · CC BY-NC-SA */\nwindow.cassetto"
            + self.id
            + "="
            + json.dumps(output, separators=(",", ":"))
            + ";\n"
        )


def fit(v):
    low, high = 0, 600
    while low + 1 < high:
        mid = (low + high) // 2
        if Model(v, mid).criterion() >= GAP - 1e-6:
            high = mid
        else:
            low = mid
    for tick in range(high, 601):
        model = Model(v, tick)
        if model.checks() >= GAP - 1e-6 and model.length_error < 0.002:
            return model
    raise ValueError("Kein Einbau gefunden")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Für die CAD-Prüfung Python ohne -O verwenden.")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("variants", nargs="*", help="A B S")
    args = parser.parse_args()
    for name in args.variants or VARIANTS:
        model = fit(VARIANTS[name])
        model.shell()
        model.export()
