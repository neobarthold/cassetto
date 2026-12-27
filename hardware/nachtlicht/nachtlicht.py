"""Cassetto Nachtlicht · parametrischer Drucksatz der Kugel. Python 3.12 -I, build123d 0.15.0.

Maße in mm. Ursprung in der Kugelachse auf der Vorderfläche der Steckdose, X nach rechts und Y nach oben
von vorn gesehen, Z ins Zimmer. Winkel zählen von oben im Uhrzeigersinn, von vorn gesehen.
Vor dem Druck das echte Netzteil messen und die Werte übergeben, zum Beispiel
`nachtlicht.py --out ~/nachtlicht-druck --mass platte_t=4.3 laenge=54.6`. Alles Übrige richtet sich danach.
"""

import argparse
import base64
import json
import math
import sys
import zipfile
import xml.etree.ElementTree as ET
from dataclasses import asdict, dataclass
from pathlib import Path

import manifold3d as mf
import numpy as np
import trimesh
from build123d import (
    Axis, Box, Circle, Compound, Cone, Cylinder, Edge, Face, Plane, Pos, Sphere, Vector, Wire,
    export_step, extrude, fillet, import_step, revolve,
)

ROOT = Path(__file__).resolve().parent
COPY = "Cassetto Nachtlicht · CC BY-NC-SA 4.0"


@dataclass(frozen=True)
class Netzteil:
    """Mean Well NGE12E05-USB. Vom Hersteller bemaßt sind nur Breite, Höhe und Länge (28 × 48 × 55, ±1).
    Alles andere ist aus der maßstäblichen Zeichnung vom 14.01.2026 abgegriffen und muss am Gerät gemessen werden."""
    breite: float = 28.0
    hoehe: float = 48.0
    laenge: float = 55.0
    ecke: float = 2.0
    platte_b: float = 31.2  # Steckerplatte zwischen Steckdose und Gehäuse
    platte_h: float = 30.45
    platte_t: float = 4.4
    hals_b: float = 36.0  # Eurostecker, taucht in die Steckdose
    hals_h: float = 14.5
    hals_t: float = 17.6
    stift_y: float = 9.0  # Steckachse über der Kugelachse
    usb_y: float = 10.0  # Mitte der Buchse über der Kugelachse


@dataclass(frozen=True)
class Umgebung:
    """Steckdose und USB-Stecker. Angenommen, nicht gemessen. Vom Händler des Kabels CU-AL-03-BK bemaßt sind nur
    stecker_t, knick_l und kabel_d, alles Übrige am Stecker ist aus seinen Fotos zurückgerechnet."""
    rahmen: float = 1.4  # so weit steht der Rahmen vor der Fläche, auf der das Netzteil aufliegt
    wippe: float = 43.5  # Unterkante der Schalterwippe über der Steckachse
    wippe_t: float = 2.5
    stecker_b: float = 16.0  # USB-Winkelstecker, größte Außenmaße des Kopfes
    stecker_h: float = 8.0
    stecker_t: float = 15.0  # so weit steht er vor dem Netzteil
    knick_l: float = 24.0  # Kopf und Knickschutz zusammen, in Richtung des Kabels
    knick_d: float = 8.4
    knick_z: float = 10.5  # Mitte des Knickschutzes vor dem Netzteil
    kabel_d: float = 5.0


@dataclass(frozen=True)
class Kugel:
    radius: float = 50.0
    mitte_z: float = 32.0
    wand: float = 1.6
    hinten: float = 2.2  # Hinterkante der Haube vor der Steckdose


@dataclass(frozen=True)
class Masse:
    spiel: float = 0.35  # je Seite um das Netzteil
    huelse: float = 1.9
    boden_z: float = 2.0
    flansch: float = 3.0
    flansch_r: float = 36.7  # passt durch die Öffnung der Haube
    boden_r: float = 33.3
    schaum: float = 1.5  # Luft vor dem Netzteil, dort drücken 2 mm Schaum
    steg: float = 1.6
    nase_r: float = 33.7
    tief_r: float = 28.0  # eine Nase reicht weiter nach innen: Riegel und eindeutige Lage
    nase_w: float = 8.0  # halbe Breite in Grad
    luft_w: float = 1.0
    dreh: float = 28.0
    schloss_w: float = 270.0
    schloss_r: float = 32.7
    stift_l: float = 6.0  # Gewindestift M3 × 6, bleibt immer im Fuß
    einsatz: float = 4.0  # Loch für die M3-Einpressmutter 5,7 lang: Hersteller verlangt 1,0 mehr Tiefe und 1,6 Wand
    einsatz_t: float = 6.9
    band_z: float = 26.0  # LED-Band seitlich und oben
    band_unten: float = 38.0
    band_b: float = 12.4  # für 12 mm breite Streifen, 144 LEDs je Meter
    band_t: float = 0.4
    funk_luft: float = 2.5  # Funkplatine über der Hülse: Platz für Lötstellen und für den USB-C-Stecker


def gemessen(klasse):
    """Werte aus `--mass name=wert …`, sonst die Vorgaben oben."""
    a = sys.argv[1:] if __name__ == "__main__" else []
    a = a[a.index("--mass") + 1:] if "--mass" in a else []
    w = dict(v.split("=") for v in a if "=" in v)
    return klasse(**{k: float(v.replace(",", ".")) for k, v in w.items() if k in klasse.__dataclass_fields__})


N, U, K, M = gemessen(Netzteil), gemessen(Umgebung), Kugel(), Masse()
P = 1000 / 144  # LED-Raster


def span(x, y, z):
    b = [sorted(v) for v in (x, y, z)]
    return Pos(*[(a + c) / 2 for a, c in b]) * Box(*[c - a for a, c in b])


def zyl(r, z, x=0, y=0):
    return Pos(x, y, sum(z) / 2) * Cylinder(r, abs(z[1] - z[0]))


def saeule(b, h, r, z):
    s = span((-b / 2, b / 2), (-h / 2, h / 2), z)
    return fillet(s.edges().filter_by(Axis.Z), r)


def ort(winkel, r):
    a = math.radians(winkel)
    return r * math.sin(a), r * math.cos(a)


def ringstueck(profil, winkel, halb):
    """Profil aus (r, z) um die Kugelachse gedreht, `halb` Grad zu jeder Seite."""
    pts = [Vector(r, 0, z) for r, z in profil]
    f = Face(Wire([Edge.make_line(a, b) for a, b in zip(pts, pts[1:] + pts[:1])]))
    s = revolve(f, Axis.Z, 2 * halb)
    s = s.rotate(Axis.Z, -halb if s.center().Y > 0 else halb)
    return s.rotate(Axis.Z, 90 - winkel)


def innen_r(z, r=None):
    r = r or K.radius - K.wand
    return math.sqrt(r * r - (MITTE_Z - z) ** 2)


def solide(s, name):
    k = s.solids()
    assert len(k) == 1 and k[0].is_valid, (name, len(k), [round(v.volume, 2) for v in k])
    return k[0]


HB, HH = N.breite / 2 + M.spiel, N.hoehe / 2 + M.spiel  # Hülse innen
AB, AH = HB + M.huelse, HH + M.huelse  # Hülse außen
TRAG = N.platte_t + 0.1  # Rückseite des Trägers, liegt mit 0,1 Luft auf den Schultern des Steckers
STEG = N.platte_t + N.laenge + M.schaum  # Rückseite der Stege vorn
VORN = STEG + M.steg
NASE_D = TRAG - 0.15 - K.hinten
NASEN = [M.schloss_w, M.schloss_w + 120, M.schloss_w + 240]  # verriegelt, die erste ist die tiefe
STUETZEN = [w + 60 for w in NASEN]
# Zwischen Außenrand und Aussparung für den Stecker. Links unten weicht die Schraube dem Ausschnitt für den Riegel aus.
SX = max(AB + 4, 20.6)
SY = math.sqrt(29.06 ** 2 - SX ** 2)
SCHRAUBEN = [(-AB - 2.85, -21.4), (-SX, SY), (SX, -SY), (SX, SY)]
# Ein längeres Netzteil schiebt die Kugel nach vorn, bis der Flansch gerade noch durch die Öffnung passt
MITTE_Z = K.mitte_z + max(0, N.platte_t + N.laenge - 59.4)
FLANSCH_V = TRAG + M.flansch
SCHLOSS = ort(M.schloss_w, M.schloss_r)
STIFT_ZU = K.hinten + 0.9 + 0.1  # Der Gewindestift greift in die Tasche der Haube
STIFT_AUF = TRAG + M.einsatz_t - M.stift_l  # ganz eingedreht, bis auf den Grund
VORNOBEN = N.usb_y + U.stecker_h / 2 + 0.3  # Unterkante des LED-Streifens vorn oben


def netzteil():
    oben = N.hoehe / 2
    s = saeule(N.breite, N.hoehe, N.ecke, (N.platte_t, N.platte_t + N.laenge))
    s += span((-N.platte_b / 2, N.platte_b / 2), (oben - N.platte_h, oben), (0, N.platte_t))
    s += span((-N.hals_b / 2, N.hals_b / 2), (N.stift_y - N.hals_h / 2, N.stift_y + N.hals_h / 2), (-N.hals_t, N.platte_t))
    s -= span((-6.6, 6.6), (N.usb_y - 2.9, N.usb_y + 2.9), (N.platte_t + N.laenge - 12, 80))
    for x in (-9.5, 9.5):
        s += zyl(2, (-36.6, -N.hals_t), x, N.stift_y)
    return solide(s, "netzteil")


def attrappe():
    """Ersatz für das Netzteil im Falltest: gleiche Außenform und Buchse, ohne Stecker, ohne Strom."""
    s = saeule(N.breite, N.hoehe, N.ecke, (N.platte_t, N.platte_t + N.laenge))
    s += span((-N.breite / 2, N.breite / 2), (N.hoehe / 2 - N.platte_h, N.hoehe / 2), (0, N.platte_t))
    return solide(s - span((-6.6, 6.6), (N.usb_y - 2.9, N.usb_y + 2.9), (N.platte_t + N.laenge - 12, 80)), "attrappe")


def luft(z):
    """Je drei Schlitze oben und unten, im Boden und im Träger deckungsgleich."""
    return [span((x - 2, x + 2), (s * 28.1, s * 31.4), z) for s in (-1, 1) for x in (-7, 0, 7)]


def traeger():
    # Flansch mit Fase am Rand, daran liegen die Stützen der Haube
    s = zyl(M.flansch_r, (TRAG, FLANSCH_V - 1.1)) + Pos(0, 0, FLANSCH_V - 0.55) * Cone(M.flansch_r, M.flansch_r - 1.1, 1.1)
    for i, w in enumerate(NASEN):
        r = (M.nase_r if i else M.tief_r) - 0.4
        s -= ringstueck([(r, 0), (60, 0), (60, 20), (r, 20)], w - M.dreh, M.nase_w + M.luft_w)
    s += saeule(2 * AB, 2 * AH, N.ecke + M.huelse, (TRAG, VORN))
    # Dome für die Einpressmuttern, zur Hülse hin angebunden
    hoch = TRAG + M.einsatz_t + 1
    for x, y in SCHRAUBEN:
        s += zyl(3.8, (TRAG, hoch), x, y)
        s += span((math.copysign(AB - 1, x), x), (y - 3.2, y + 3.2), (TRAG, hoch))
    s += zyl(3.8, (TRAG, hoch), *SCHLOSS) & zyl(M.flansch_r, (0, 40))
    # Netzteil von hinten, vorn drei Stege: nur die Buchse bleibt frei
    s -= saeule(2 * HB, 2 * HH, N.ecke, (0, STEG))
    # Fenster in der linken Wand: der Temperaturfühler liegt am Netzteil an
    s -= span((-AB - 1, -HB + 1), (-4, 4), (38, 44))
    s -= span((-HB, HB), (N.usb_y - 5.4, N.usb_y + 5.4), (STEG - 1, 90))
    for x, y in SCHRAUBEN + [SCHLOSS]:
        s -= zyl(M.einsatz / 2, (TRAG, TRAG + M.einsatz_t), x, y)
    for v in luft((0, FLANSCH_V + 1)):
        s -= v
    # Flache Führung für den LED-Streifen
    def band(z):
        return z - M.band_b / 2, z + M.band_b / 2
    t = M.band_t
    s -= span((AB - t, 60), (-30, 30), band(M.band_z))
    s -= span((-AB + t, -60), (-30, 30), band(M.band_z))
    s -= span((-AB, AB), (AH - t, 60), band(M.band_z))
    s -= span((-AB, AB), (-AH + t, -60), band(M.band_unten))
    # Zwei Ecken halten die Funkplatine unten, dazu Montageband
    f = M.funk_luft
    for q in (-1, 1):
        e = span((q * 7.6, q * 10.6), (-AH + 0.5, -AH - f - 3), (FLANSCH_V - 0.5, FLANSCH_V + 2))
        s += e - span((0, q * 9.1), (-AH - f + 0.1, -AH - f - 1.8), (FLANSCH_V, 40))
    return solide(s, "traeger")


def boden():
    s = zyl(M.boden_r, (M.boden_z, TRAG))
    oben, g = N.hoehe / 2, 0.6
    s -= span((-N.platte_b / 2 - g, N.platte_b / 2 + g), (oben - N.platte_h - g, oben + g), (0, 9))
    g = 0.5
    s -= span((-N.hals_b / 2 - g, N.hals_b / 2 + g), (N.stift_y - N.hals_h / 2 - g, N.stift_y + N.hals_h / 2 + g), (0, 9))
    # Unter dem Netzteil 0,1 mehr als seine Rückseite: dort greift der Boden dahinter
    s -= saeule(2 * HB, 2 * HH, N.ecke, (N.platte_t - 0.1, 9))
    for x, y in SCHRAUBEN:
        s -= zyl(1.7, (0, 9), x, y) + senkung(x, y, M.boden_z)
    for v in luft((0, 9)):
        s -= v
    # Der Ausschnitt endet 0,2 Grad hinter der Nase: das ist der Drehanschlag
    a, b = M.schloss_w - M.dreh - M.nase_w - 2, M.schloss_w + M.nase_w + 0.2
    r = M.tief_r - 0.4
    s -= ringstueck([(r, 0), (60, 0), (60, 9), (r, 9)], (a + b) / 2, (b - a) / 2)
    # Hinten eingelassen: „OBEN“ mit Pfeil, Ring = aufsetzen, Punkt = verriegelt
    t = M.boden_z + 0.6
    pfeil = [Vector(*p, 0) for p in ((0, -16.2), (-5, -22.2), (5, -22.2))]
    s -= schrift(OBEN, -8.4, t) + extrude(Face(Wire([Edge.make_line(a, b) for a, b in zip(pfeil, pfeil[1:] + pfeil[:1])])), t, dir=(0, 0, 1))
    s -= zyl(1.8, (0, t), *ort(M.schloss_w - M.dreh, 24)) - zyl(0.9, (0, t), *ort(M.schloss_w - M.dreh, 24))
    s -= zyl(1.8, (0, t), *ort(M.schloss_w, 24))
    return solide(s, "boden")


OBEN = [" ###  ####  ##### #   #", "#   # #   # #     ##  #", "#   # #   # #     # # #", "#   # ####  ####  #  ##", "#   # #   # #     #   #", "#   # #   # #     #   #", " ###  ####  ##### #   #"]


def schrift(zeilen, oben, z, p=0.9):
    """Punktschrift, lesbar von hinten. Die Punkte überlappen, sonst berühren sich Diagonalen nur an der Kante."""
    b = len(zeilen[0]) * p
    q = [Pos(b / 2 - (i + 0.5) * p, oben - (j + 0.5) * p, z / 2) * Box(p + 0.12, p + 0.12, z) for j, w in enumerate(zeilen) for i, c in enumerate(w) if c == "#"]
    return q[0].fuse(*q[1:])


def senkung(x, y, z):
    """Senkkopf M3: Ø 6,2 auf 1,45 Tiefe."""
    return Pos(x, y, z + 0.7) * Cone(3.15, 1.65, 1.5) + zyl(3.15, (z - 1, z - 0.05), x, y)


def anschluss():
    """Nasen und Stützen: gleich für jede Haube, die auf diesen Fuß passen soll."""
    z0, z1 = K.hinten, K.hinten + NASE_D
    teile = []
    for i, w in enumerate(NASEN):
        r = M.nase_r if i else M.tief_r
        teile.append(ringstueck([(r, z0), (60, z0), (60, z1), (r, z1)], w, M.nase_w))
    f = FLANSCH_V - 1.1 + 0.25 + M.flansch_r  # Fase des Flansches plus 0,25 Luft, der 45°-Überhang hängt etwas durch
    for w in STUETZEN:
        teile.append(ringstueck([(39.4, f - 39.4), (34.6, f - 34.6), (34.6, f - 34.6 + 1.4), (60, f - 34.6 + 1.4), (60, f - 39.4)], w, 6))
    return teile


def haube(aussen=None, innen=None):
    """Haube aus zwei Vollkörpern. Ohne Angabe die Kugel. Andere Formen bekommen denselben Anschluss."""
    m = Pos(0, 0, MITTE_Z)
    aussen = aussen or m * Sphere(K.radius)
    innen = innen or m * Sphere(K.radius - K.wand)
    s = aussen - innen
    for t in anschluss():
        s += t & aussen
    s -= span((-90, 90), (-90, 90), (-60, K.hinten))
    # Riegel: Tasche für den Gewindestift, dahinter nur ein Loch für den Sechskantschlüssel. Der Stift passt nicht hindurch.
    s -= zyl(1.8, (K.hinten + 0.9, 9), *SCHLOSS) + zyl(1.05, (0, 9), *SCHLOSS)
    return solide(s, "haube")


def einbauten():
    """Hüllen der Kaufteile, die nicht berührt werden dürfen."""
    t, h = M.band_t, 2.4
    e = {}
    for n, x in (("led-links", -1), ("led-rechts", 1)):
        e[n] = span((x * (AB - t), x * (AB - t + h)), (-3 * P, 3 * P), (M.band_z - 6, M.band_z + 6))
    e["led-oben"] = span((-1.5 * P, 1.5 * P), (AH - t, AH - t + h), (M.band_z - 6, M.band_z + 6))
    e["led-unten"] = span((-1.5 * P, 1.5 * P), (-AH + t, -AH + t - h), (M.band_unten - 6, M.band_unten + 6))
    e["led-vorn"] = span((-2 * P, 2 * P), (-14, -2), (VORN, VORN + h))
    e["led-vorn-oben"] = span((-1.5 * P, 1.5 * P), (VORNOBEN, VORNOBEN + 12), (VORN, VORN + h))
    b, d, k = U.stecker_b / 2, U.stecker_h / 2, U.kabel_d / 2
    vorn = N.platte_t + N.laenge + U.stecker_t
    e["usb-stecker"] = span((-b, b), (N.usb_y - d, N.usb_y + d), (N.platte_t + N.laenge, vorn))
    # XIAO ESP32-C6: 21 × 17,8, Platine 1,6 und USB-C 3,3 hoch, Buchse steht 1,5 vor
    o = -AH - M.funk_luft
    e["funkplatine"] = span((-8.9, 8.9), (o, o - 1.6), (FLANSCH_V, FLANSCH_V + 21)) + span((-4.6, 4.6), (o - 1.6, o - 4.9), (FLANSCH_V + 15, FLANSCH_V + 22.5))
    # Treiberplatine liegt flach auf dem Flansch: 10 × 5 Löcher, darunter 1,5 mm Montageband, darüber stehende Widerstände
    e["treiber"] = span((AB + 1, AB + 14.2), (-13.2, 13.2), (FLANSCH_V + 0.5, FLANSCH_V + 12))
    e["sicherung"] = span((AB + 0.3, AB + 5), (3, 17), (33, 50))
    e["fuehler"] = span((-AB - 1.6, -N.breite / 2 - 0.01), (-3.5, 3.5), (38.5, 43.5))  # liegt am Netzteil an
    # Knickschutz, dahinter das Kabel: über die Kante der Hülse, dann im engsten zumutbaren Bogen
    # (1,5-facher Durchmesser) an der rechten Seite nach hinten
    zk, xk, bogen = N.platte_t + N.laenge + U.knick_z, U.knick_l - b, 3 * k
    quer = lambda r, x0, x1, z: Pos((x0 + x1) / 2, N.usb_y, z) * Cylinder(r, x1 - x0, rotation=(0, 90, 0))
    e["knickschutz"] = quer(U.knick_d / 2, b, xk, zk)
    xb, zb = max(xk, AB) + 0.1, max(zk, VORN + 0.1 + k)
    kreis = Plane(origin=(xb, N.usb_y, zb), x_dir=(0, 1, 0), z_dir=(1, 0, 0)) * Circle(k)
    e["kabel"] = quer(k, xk, xb, zb) + revolve(kreis, Axis((xb, N.usb_y, zb - bogen), (0, 1, 0)), 90) + zyl(k, (50.1, zb - bogen), xb + bogen, N.usb_y)
    e["kondensator"] = span((-AB - 0.5, -AB - 9), (-8, 8), (FLANSCH_V + 0.5, FLANSCH_V + 10))
    return {k: solide(v, k) for k, v in e.items()}


def schraube(x, y, z):
    """Senkkopf M3 × 8."""
    s = zyl(1.5, (z, z + 8), x, y) + Pos(x, y, z + 0.75) * Cone(2.8, 1.5, 1.4)
    return solide(s, "schraube")


def stift(z):
    """Gewindestift M3 × 6 mit Innensechskant 1,5, der Sechskant zeigt zur Steckdose."""
    s = zyl(1.5, (z, z + M.stift_l), *SCHLOSS) - zyl(0.85, (z - 1, z + 2), *SCHLOSS)
    return solide(s, "stift")


def massiv(teil, x, y, innen, aussen, z):
    """Ist rund um ein Loch überall Material? Anteil des vollen Rings."""
    r = zyl(aussen, z, x, y) - zyl(innen, z, x, y)
    v = (teil & r)
    return (sum(q.volume for q in v.solids()) if v else 0) / r.volume


# ---------- Netze und Prüfung ----------
def netz(s, fein=0.03, winkel=0.12):
    v, f = s.tessellate(fein, winkel)
    t = trimesh.Trimesh(np.array([list(p) for p in v]).round(6), f, process=True)
    t.update_faces(t.nondegenerate_faces())
    t.remove_unreferenced_vertices()
    assert t.is_volume and t.body_count == 1 and abs(t.volume / s.volume - 1) < 0.004, (t.is_volume, t.body_count, t.volume / s.volume)
    return t


def fest(t):
    m = mf.Manifold(mf.Mesh(np.asarray(t.vertices, np.float32), np.asarray(t.faces, np.uint32)))
    assert m.status() == mf.Error.NoError, m.status()
    return m


def schnitt(a, b):
    return (a ^ b).volume()


def masse_pruefen():
    """Tippfehler und zu lange Netzteile abfangen, bevor gerechnet wird."""
    for w in (N, U):
        for k, v in asdict(w).items():
            soll = getattr(type(w), k)
            weit = 0.15 if w is N else 0.6
            assert v >= 0 and (k in ("rahmen", "wippe_t") or abs(v / soll - 1) <= weit), f"{k} = {v:g} mm ist unwahrscheinlich, üblich sind {soll:g}. Bitte nachmessen"
    assert MITTE_Z <= K.mitte_z + 0.51, f"platte_t und laenge ergeben zusammen {N.platte_t + N.laenge:.1f} mm, die Kugel fasst höchstens 59,9"


def pruefen(teile, kauf):
    """Prüft nur die Geometrie: Kollisionen, Anschläge, Materialreste. Kräfte, Wärme und Haltbarkeit sagt das nicht."""
    f = {k: fest(netz(v)) for k, v in teile.items()}
    e = {k: fest(netz(v)) for k, v in kauf.items()}
    n = fest(netz(netzteil()))
    zu_stift, auf_stift = fest(netz(stift(STIFT_ZU))), fest(netz(stift(STIFT_AUF)))
    schrauben = {f"schraube-{i}": fest(netz(schraube(x, y, M.boden_z))) for i, (x, y) in enumerate(SCHRAUBEN)}
    fuss = {"traeger": f["traeger"], "boden": f["boden"], "netzteil": n, **e, **schrauben}
    bericht = {}
    # 1. Eingebaut berührt sich nichts
    alle = {**fuss, "haube": f["haube"], "stift": zu_stift}
    namen = list(alle)
    treffer = {}
    for i, a in enumerate(namen):
        for b in namen[i + 1:]:
            if (v := schnitt(alle[a], alle[b])) > 0.02:
                treffer[f"{a} und {b}"] = round(v, 3)
    assert not treffer, "Diese Teile durchdringen sich (mm³): " + ", ".join(f"{k} {v}" for k, v in treffer.items())
    bericht["durchdringungen_mm3"] = 0
    # 2. Kleinster Abstand der Kaufteile zur Haube
    ab = {k: round(f["haube"].min_gap(v, 40), 2) for k, v in fuss.items()}
    bericht["abstand_zur_haube_mm"] = ab
    eng = min(e, key=ab.get)
    assert ab[eng] >= 1.0, f"{eng} kommt der Haube auf {ab[eng]} mm nahe, nötig ist 1,0" + (". usb_y oder stecker_h sind zu groß" if eng == "led-vorn-oben" else "")
    # 3. Aufsetzen: gerade von vorn, dann drehen. Der Gewindestift steckt dabei im Fuß. Alles muss frei laufen.
    zu = f["haube"]
    # manifold dreht mathematisch positiv (gegen den Uhrzeigersinn von vorn); Verriegeln ist im Uhrzeigersinn
    auf = lambda grad, z: zu.rotate((0, 0, grad)).translate((0, 0, z))
    offen = [*fuss.values(), auf_stift]
    stoss = lambda h: sum(schnitt(h, v) for v in offen)
    for z in np.arange(0, 82, 1.5):
        assert (v := stoss(auf(M.dreh, z))) < 0.02, f"Beim Aufsetzen stößt die Haube {z:g} mm vor dem Ziel an ({v:.2f} mm³)"
    for w in np.arange(0, M.dreh + 0.1, 2):
        assert (v := stoss(auf(w, 0))) < 0.02, f"Beim Drehen stößt die Haube {w:g} Grad vor dem Ziel an ({v:.2f} mm³)"
    # 4. Verriegelt: ziehen, drücken und drehen stoßen an, und nur eine Lage passt. Überschneidung, keine Kraft.
    bericht["anschlaege_mm3"] = {
        "ziehen_0.4": round(stoss(auf(0, 0.4)), 1),
        "druecken_0.4": round(stoss(auf(0, -0.4)), 1),
        "zurueckdrehen_3_grad": round(schnitt(auf(3, 0), zu_stift), 1),
        "weiterdrehen_3_grad": round(schnitt(auf(-3, 0), f["boden"]), 1),
        "falsch_aufgesetzt_120": round(stoss(auf(M.dreh + 120, 0)), 1),
        "falsch_aufgesetzt_240": round(stoss(auf(M.dreh + 240, 0)), 1),
    }
    assert min(bericht["anschlaege_mm3"].values()) > 0.5, f"Ein Anschlag fehlt: {bericht['anschlaege_mm3']}"

    def spiel(lage, gegen):
        """Letzte freie und erste anstoßende Stellung, in Schritten von 0,02."""
        w = next(float(w) for w in np.arange(0, 3, 0.02) if sum(schnitt(lage(w), v) for v in gegen) > 0.005)
        return [round(max(0, w - 0.02), 2), round(w, 2)]
    # Verriegelt heißt: Der Stift steckt in der Tasche. Nur Geometrie nach Zeichnung, der Druck kommt dazu.
    verriegelt = [*fuss.values(), zu_stift]
    bericht["spiel_verriegelt"] = {
        "ziehen_mm": spiel(lambda w: auf(0, w), verriegelt), "druecken_mm": spiel(lambda w: auf(0, -w), verriegelt),
        "zurueckdrehen_grad": spiel(lambda w: auf(w, 0), [zu_stift]), "weiterdrehen_grad": spiel(lambda w: auf(-w, 0), [f["boden"]]),
        "seitlich_groesstes_mm": max(spiel(lambda w: zu.translate((w * math.cos(r), w * math.sin(r), 0)), verriegelt) for r in np.arange(0, 6.28, math.pi / 8)),
    }
    # Der Anschlag muss den Stift genau genug vor die Tasche stellen: 0,3 Luft rundum
    assert math.radians(bericht["spiel_verriegelt"]["weiterdrehen_grad"][1]) * M.schloss_r < 0.28, f"Der Stift trifft die Tasche nicht sicher: {bericht['spiel_verriegelt']}"
    # 5. Netzteil: von hinten einschieben, danach hält es der Boden. Drücken fangen die Schultern des Steckers ab.
    for z in np.arange(0, 66, 2):
        assert (v := schnitt(n.translate((0, 0, -float(z))), f["traeger"])) < 0.02, f"Das Netzteil klemmt beim Einschieben im Träger ({v:.2f} mm³)"
        assert (v := schnitt(f["boden"].translate((0, 0, -float(z))), n)) < 0.02, f"Der Boden stößt an das Netzteil ({v:.2f} mm³)"
    bericht["netzteil_mm3"] = {
        "ziehen_0.5": round(schnitt(n.translate((0, 0, -0.5)), f["boden"]), 1),
        "druecken_0.5": round(schnitt(n.translate((0, 0, 0.5)), f["traeger"]), 1),
    }
    assert min(bericht["netzteil_mm3"].values()) > 5, f"Das Netzteil hat keinen Anschlag: {bericht['netzteil_mm3']}"
    # 6. Material: 1,6 rund um jede Einpressmutter und 1,2 rund um den Riegel. Um die Senkungen 1,1, an einer Stelle darf es weniger sein.
    r = M.einsatz / 2
    wand = {f"mutter_{i}": massiv(teile["traeger"], x, y, r, r + 1.6, (TRAG, TRAG + M.einsatz_t)) for i, (x, y) in enumerate([*SCHRAUBEN, SCHLOSS])}
    wand |= {f"senkung_{i}": massiv(teile["boden"], x, y, 3.16, 4.25, (M.boden_z, N.platte_t - 0.15)) for i, (x, y) in enumerate(SCHRAUBEN)}
    wand["riegel"] = massiv(teile["haube"], *SCHLOSS, 1.81, 3.0, (K.hinten, K.hinten + NASE_D))
    bericht["material_anteil"] = {k: round(v, 4) for k, v in wand.items()}
    for k, v in wand.items():
        assert v > (0.95 if k.startswith("senkung") else 0.998), f"Zu wenig Material um {k}: {100 * v:.1f} % des Rings"
    # 7. Umgebung: Rahmen der Steckdose und Schalterwippe, auch verkehrt herum eingesteckt
    luft_rahmen = M.boden_z - U.rahmen
    assert luft_rahmen >= 0.5, f"Der Rahmen steht zu weit vor, Luft {luft_rahmen:.2f}"
    wippe = fest(netz(solide(span((-40, 40), (N.stift_y + U.wippe, N.stift_y + U.wippe + 60), (0, U.rahmen + U.wippe_t)), "wippe")))
    kopf = zu.translate((0, -N.stift_y, 0)).rotate((0, 0, 180)).translate((0, N.stift_y, 0))
    bericht["steckdose"] = {"luft_zum_rahmen_mm": round(luft_rahmen, 2), "wippe_richtig_mm3": round(schnitt(zu, wippe), 1), "wippe_verkehrt_herum_mm3": round(schnitt(kopf, wippe), 1)}
    assert bericht["steckdose"]["wippe_richtig_mm3"] == 0, "Die Haube stößt an die Schalterwippe"
    # 8. Gewicht und Moment, geschätzt. Drehachse 8 mm hinter der Anlagefläche wie in IEC 60598-2-12, dazu der Fall,
    #    dass die Anlagefläche erst am Grund der Mulde liegt.
    dichte = 1.27e-3
    g = {k: (teile[k].volume * dichte, teile[k].center().Z) for k in teile}
    g["netzteil"] = (86, 26)
    g["elektronik_und_schrauben"] = (30, 30)
    m = sum(v[0] for v in g.values())
    nm = lambda achse: sum(v[0] / 1000 * 9.81 * (v[1] + achse) / 1000 for v in g.values())
    bericht["gewicht_geschaetzt_g"] = {k: round(v[0], 1) for k, v in g.items()} | {"zusammen": round(m, 1)}
    bericht["moment_geschaetzt_nm"] = {"anlage_an_der_flaeche": round(nm(8), 3), "anlage_in_der_mulde": round(nm(8 + N.hals_t), 3)}
    assert nm(8 + N.hals_t) < 0.25, "Das geschätzte Moment an der Steckdose ist zu groß"
    b = teile["haube"].bounding_box()
    bericht["aussen_mm"] = {"breite": round(b.size.X, 2), "ueber_steckachse": round(b.max.Y - N.stift_y, 2), "unter_steckachse": round(N.stift_y - b.min.Y, 2), "tiefe": round(b.max.Z, 2)}
    # Klebeplätze der Streifen vorn, gemessen von der Oberkante der Hülse nach unten
    bericht["kleben_mm"] = {"streifen_5": [round(AH + 2, 2), round(AH + 14, 2)], "streifen_6": [round(AH - VORNOBEN - 12, 2), round(AH - VORNOBEN, 2)]}
    bericht["steckdose"]["platz_unter_der_wippe_mm"] = round(U.wippe - bericht["aussen_mm"]["ueber_steckachse"], 2)
    assert bericht["steckdose"]["platz_unter_der_wippe_mm"] >= 2, "Unter der Schalterwippe bleiben weniger als 2 mm Platz"
    assert bericht["aussen_mm"]["tiefe"] <= 83, "Die Lampe wird tiefer als 83 mm"
    return bericht


# ---------- Ausgabe ----------
def drucklage(name, s):
    s = s.moved(Pos(0, 0, 0))
    b = s.bounding_box()
    return Pos(-b.min.X, -b.min.Y, -b.min.Z) * s


def make3mf(t, name, profil, out):
    v = "".join('<vertex x="%.6f" y="%.6f" z="%.6f"/>' % tuple(p) for p in t.vertices)
    f = "".join('<triangle v1="%d" v2="%d" v3="%d"/>' % tuple(p) for p in t.faces)
    modell = f'''<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xml:lang="de-DE" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
<metadata name="Title">{name}</metadata><metadata name="Designer">{COPY}</metadata><metadata name="Description">{profil}</metadata><metadata name="LicenseTerms">CC BY-NC-SA 4.0</metadata>
<resources><object id="1" type="model" name="{name}"><mesh><vertices>{v}</vertices><triangles>{f}</triangles></mesh></object></resources><build><item objectid="1"/></build></model>'''
    with zipfile.ZipFile(out / f"{name}.3mf", "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("[Content_Types].xml", '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/></Types>')
        z.writestr("_rels/.rels", '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>')
        z.writestr("3D/3dmodel.model", modell)


def zuruecklesen(out, name, s):
    """Liest die geschriebenen Dateien neu ein. Nur was auf der Platte liegt, zählt."""
    with zipfile.ZipFile(out / f"{name}.3mf") as z:
        assert not z.testzip()
        w = ET.fromstring(z.read("3D/3dmodel.model"))
    v = [[float(e.attrib[k]) for k in "xyz"] for e in w.findall(".//{*}vertex")]
    f = [[int(e.attrib[k]) for k in ("v1", "v2", "v3")] for e in w.findall(".//{*}triangle")]
    t = trimesh.Trimesh(v, f, process=False)
    assert t.is_volume and t.is_watertight and t.body_count == 1 and np.allclose(t.bounds[0], 0, atol=0.06), (name, t.is_volume, t.body_count, t.bounds[0])
    c = import_step(out / f"{name}.step")
    assert c.is_valid and len(c.solids()) == 1 and abs(c.volume / s.volume - 1) < 1e-5, name
    assert abs(t.volume / c.volume - 1) < 0.004 and np.allclose(t.extents, list(c.bounding_box().size), atol=0.1), name


def ansicht(gruppe, out):
    """Grobe Netze für die Bauanleitung und docs/nachtlicht.html, Punkte in 1/100 mm als Int16."""
    d = {}
    for n, s in gruppe:
        v, f = s.tessellate(0.06, 0.22)
        t = trimesh.Trimesh(np.array([list(p) for p in v]), f, process=True)
        t.update_faces(t.nondegenerate_faces())
        t.remove_unreferenced_vertices()
        assert len(t.vertices) < 65536
        b = lambda a, typ: base64.b64encode(np.asarray(a).astype(typ).tobytes()).decode()
        d[n] = {"p": b(np.round(t.vertices * 100), "<i2"), "i": b(t.faces, "<u2")}
    # Lage der Bauteile für die Filme der Bauanleitung
    m = {
        "AB": AB, "AH": AH, "HB": HB, "HH": HH, "STEG": STEG, "VORN": VORN, "FL": FLANSCH_V, "P": P,
        "schrauben": SCHRAUBEN, "schloss": SCHLOSS, "R": K.radius, "MZ": MITTE_Z, "hinten": K.hinten,
        **{k: getattr(N, k) for k in ("breite", "hoehe", "laenge", "platte_t", "hals_t", "stift_y", "usb_y")},
        "trag_z": TRAG, "stift_zu": STIFT_ZU, "stift_auf": STIFT_AUF, "vornoben": VORNOBEN, "stecker_t": U.stecker_t,
        **{k: getattr(U, k) for k in ("stecker_b", "stecker_h", "knick_l", "knick_d", "knick_z", "kabel_d")},
        **{k: getattr(M, k) for k in ("boden_z", "funk_luft", "flansch_r", "band_z", "band_unten", "band_t", "band_b", "dreh")},
    }
    kurz = lambda v: [kurz(x) for x in v] if isinstance(v, (list, tuple)) else round(v, 3)
    (out / "modell.js").write_text(
        f"/* {COPY}, erzeugt von nachtlicht.py */\nwindow.nachtlichtMasse=" + json.dumps({k: kurz(v) for k, v in m.items()}, separators=(",", ":"))
        + ";\nwindow.nachtlichtTeile=" + json.dumps(d, separators=(",", ":")) + ";\n")


# Steht nur als Beschreibung in der 3MF. Einstellen muss man es im Slicer.
FUSS = "PETG weiß · Düse 0,4 · Schicht 0,20 · 4 Wände · 5 Lagen oben und unten · 30 % Gyroid · ohne Stützen"
HAUBE = "PETG weiß · Düse 0,4 · Schicht 0,16, ab 60 mm 0,08 · nur Wände, 100 % · Rand 5 mm · ohne Stützen"
KUPPE = "PETG weiß · Düse 0,4 · Schicht 0,08 · nur Wände, 100 % · Rand 5 mm · ohne Stützen"
ATTRAPPE = "PETG · Düse 0,4 · Schicht 0,28 · Buchse nach unten · 85 % Füllung · nach dem Druck wiegen, Ziel 86 g"


def main():
    if not __debug__:
        raise RuntimeError("Prüfungen brauchen Python ohne -O")
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--out", type=Path, default=ROOT / "druck")
    p.add_argument("--nur-pruefen", action="store_true")
    p.add_argument("--mass", nargs="*", default=[], metavar="name=wert", help="gemessene Werte: " + ", ".join([*Netzteil.__dataclass_fields__, *Umgebung.__dataclass_fields__]))
    a = p.parse_args()
    fremd = [v for v in a.mass if v.split("=")[0] not in {*Netzteil.__dataclass_fields__, *Umgebung.__dataclass_fields__}]
    if fremd:
        p.error("unbekanntes Maß: " + ", ".join(fremd))
    if a.mass and not a.nur_pruefen and a.out.resolve() == (ROOT / "druck").resolve():
        p.error("mit eigenen Maßen bitte einen eigenen Ordner angeben, zum Beispiel --out ~/nachtlicht-druck")
    masse_pruefen()
    teile = {"traeger": traeger(), "boden": boden(), "haube": haube()}
    kauf = einbauten()
    bericht = pruefen(teile, kauf)
    print(json.dumps(bericht, ensure_ascii=False, indent=1))
    if a.nur_pruefen:
        return
    a.out.mkdir(parents=True, exist_ok=True)
    flach = lambda z: span((-90, 90), (-90, 90), (-60, z))
    druck = {
        "00-probe-fuss": (teile["traeger"] & flach(13), FUSS),
        "00-probe-haube": (teile["haube"] & flach(13), HAUBE),
        "00-probe-kuppe": (teile["haube"] & span((-90, 90), (-90, 90), (64, 90)), KUPPE),
        "00-attrappe": (attrappe().rotate(Axis.X, 180), ATTRAPPE),
        "01-traeger": (teile["traeger"], FUSS),
        "02-boden": (teile["boden"], FUSS),
        "03-haube-kugel": (teile["haube"], HAUBE),
    }
    bericht["druckteile"] = {}
    for name, (s, profil) in druck.items():
        s = solide(drucklage(name, s), name)
        t = netz(s, 0.015, 0.06)  # fein genug, dass man an der Kugel keine Flächen sieht
        assert export_step(s, a.out / f"{name}.step", write_pcurves=False)
        make3mf(t, name, profil, a.out)
        zuruecklesen(a.out, name, s)
        b = s.bounding_box().size
        bericht["druckteile"][name] = {"masse": [round(v, 2) for v in (b.X, b.Y, b.Z)], "volumen_cm3": round(s.volume / 1000, 2), "dreiecke": len(t.faces)}
    bericht["werte"] = {"netzteil": asdict(N), "umgebung": asdict(U), "kugel": asdict(K), "masse": asdict(M)}
    gruppe = [*teile.items(), ("netzteil", netzteil()), *kauf.items(), ("gewindestift", stift(STIFT_ZU)), *((f"schraube-{i}", schraube(x, y, M.boden_z)) for i, (x, y) in enumerate(SCHRAUBEN))]
    for n, s in gruppe:
        s.label = n
    assert export_step(Compound(children=[s for _, s in gruppe]), a.out / "baugruppe.step", write_pcurves=False)
    ansicht([*gruppe, ("probe-fuss", teile["traeger"] & flach(13)), ("probe-haube", teile["haube"] & flach(13)), ("probe-kuppe", druck["00-probe-kuppe"][0]), ("attrappe", attrappe())], a.out)
    (a.out / "pruefung.json").write_text(json.dumps(bericht, ensure_ascii=False, indent=1) + "\n")


if __name__ == "__main__":
    try:
        main()
    except AssertionError as e:
        sys.exit(f"Passt nicht: {e}. Es wurde nichts geschrieben, ältere Dateien im Ordner gehören zu einem früheren Lauf.")
