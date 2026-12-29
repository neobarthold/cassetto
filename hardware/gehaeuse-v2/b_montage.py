"""Prüft die Montage durch die Bodenöffnung: Jede Baugruppe braucht einen kollisionsfreien Weg.

Gesucht wird rückwärts von der Endlage bis unter die Schale, mit Verschieben längs und
quer zur Displayschräge und Kippen um die Querachse. Python 3.12 -I, benötigt python-fcl.
Geprüft werden einzelne Lagen, alle 0,25 mm und 0,5°, gegen die Körper aus dem Modell. Unterwegs ist das bewegte
Teil als Ganzes außen um 0,3 mm je Seite vergrößert, das ist keine zugesagte Luft an jeder Kante. Kabel fehlen.
Gespeicherte Wege werden neu geprüft und nur dann neu gesucht, wenn einer nicht mehr frei ist. `--neu` sucht alle neu.
`--filme` schreibt nur punkte.json neu: Wege und Schraubpunkte für die Filme der Bauanleitung.
"""

import heapq
import importlib.util
import json
import math
import os
import sys
import time
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
import trimesh

ROOT = Path(__file__).resolve().parent
C, S = math.cos(math.radians(15)), math.sin(math.radians(15))
SLOPE = np.array([[0, C, S], [0, S, -C]])  # längs der Schräge, senkrecht nach innen
TOUCH = 0.01  # Flächen, die sich nur berühren, zählen nicht als Zusammenstoß
AIR = 0.3  # so viel größer wird ein Teil außen gerechnet, sobald es mehr als NEAR von seiner Endlage weg ist
NEAR = 3.0
UNSCREW = 8.2  # so weit fährt eine gelöste Schraube M2,5 × 8 gerade zurück


VERTICAL = np.array([[0, 1, 0], [0, 0, -1]])
SECONDS = 150  # Zeitgrenze je Baugruppe


def cad():
    spec = importlib.util.spec_from_file_location("b_druck", ROOT / "b_druck.py")
    b = importlib.util.module_from_spec(spec)
    sys.modules["b_druck"] = b
    spec.loader.exec_module(b)
    return b


def mesh(shapes):
    out = []
    for shape in shapes:
        vs, fs = shape.tessellate(0.05, 0.25)
        out.append(trimesh.Trimesh([list(v) for v in vs], fs, process=False))
    return trimesh.util.concatenate(out)


class Way:
    """Bewegtes Teil und feste Umgebung. Lagen sind (längs, quer, Winkel) ab der Endlage."""

    def __init__(self, moving, fixed, axes, lift, pivot=None, step=1.0, air=AIR, snug=None):
        self.axes, self.lift, self.step = axes, np.array(lift, dtype=float), step
        self.pivot = moving.bounds.mean(axis=0) if pivot is None else np.array(pivot, dtype=float)
        self.scene = trimesh.collision.CollisionManager()
        self.scene.add_object("fest", fixed)
        self.probes = []
        self.snug = snug is not None
        for shape, extra in [(moving, -TOUCH), (moving, air)] + [(snug, -TOUCH)] * self.snug:  # echte Größe und größer
            centre, size = shape.bounds.mean(axis=0), np.ptp(shape.bounds, axis=0)
            body = shape.copy()
            body.apply_translation(-centre)
            body.apply_scale((size + 2 * extra) / size)
            body.apply_translation(centre - self.pivot)
            probe = trimesh.collision.CollisionManager()
            probe.add_object("teil", body)
            self.probes.append(probe)
            if extra == air:
                self.pts = body.convex_hull.vertices
        self.cache = {}

    def matrix(self, u, v, angle, lift=True):
        t, rad = np.eye(4), math.radians(angle)
        t[1:3, 1:3] = [[math.cos(rad), -math.sin(rad)], [math.sin(rad), math.cos(rad)]]
        t[:3, 3] = self.pivot + u * self.axes[0] + v * self.axes[1] + (self.lift if lift else 0)
        return t

    def hit(self, matrix, far=9.0, wide=False):
        """far ist der Abstand zur Endlage. Auf dem letzten Millimeter gilt die eng sitzende Form, falls es eine gibt."""
        probe = self.probes[2 if self.snug and far < 1 else wide]
        probe.set_transform("teil", matrix)
        return self.scene.in_collision_other(probe)

    def free(self, state):
        if state not in self.cache:
            u, v, a = state[0] * self.step, state[1] * self.step, state[2]
            far = math.hypot(u, v)
            self.cache[state] = not self.hit(self.matrix(u, v, a), far, far > NEAR)
        return self.cache[state]

    def line(self, a, b):
        """Gerade Bewegung zwischen zwei Lagen, geprüft alle 0,25 mm und 0,5°."""
        a, b = np.array(a, dtype=float), np.array(b, dtype=float)
        count = int(np.ceil(np.abs((b - a) * (self.step / 0.25, self.step / 0.25, 2)).max()))
        return all(self.free(tuple((a + (b - a) * i / count).round(6))) for i in range(1, count + 1))

    def top(self, state):
        t = self.matrix(state[0] * self.step, state[1] * self.step, state[2])
        return float((self.pts @ t[:3, :3].T)[:, 2].max() + t[2, 3])


def search(label, way, tilt):
    """Sucht einen Weg im Raster. Trifft ein Schritt zwischen zwei Lagen etwas, wird er gesperrt und neu gesucht."""
    started, blocked = time.monotonic(), set()
    while True:
        path = route(label, way, tilt, blocked, started)
        bad = [(p, q) for p, q in zip(path, path[1:]) if not way.line(p, q)]
        if not bad:
            return path
        blocked.update(bad + [(q, p) for p, q in bad])


def route(label, way, tilt, blocked, started):
    """A* über (längs, quer, Winkel). Ziel: Oberkante unter der Deckelebene."""
    start = (0, 0, 0)
    assert way.free(start), label + ": Endlage nicht frei"
    turns = (-1, 0, 1) if tilt else (0,)
    moves = [
        (i, j, k) for i in (-1, 0, 1) for j in (-1, 0, 1) for k in turns if (i, j, k) != start
    ]
    low, high = (tilt if isinstance(tilt, tuple) else (-tilt, tilt))
    queue, cost, prev = [(way.top(start), 0, start)], {start: 0}, {}
    while queue:
        _, g, state = heapq.heappop(queue)
        if g > cost[state]:
            continue
        if way.top(state) < -1:
            path = [state]
            while state in prev:
                state = prev[state]
                path.append(state)
            return path
        for move in moves:
            nxt = tuple(p + q for p, q in zip(state, move))
            if not low <= nxt[2] <= high or abs(nxt[0] * way.step) > 120 or not way.free(nxt):
                continue
            if (state, nxt) in blocked:
                continue
            c = g + 1
            if c < cost.get(nxt, 1e9):
                # Nahe der Endlage ist es am engsten, dort gleich auch zwischen den Lagen prüfen
                if math.hypot(state[0], state[1]) * way.step <= NEAR and not way.line(state, nxt):
                    continue
                cost[nxt], prev[nxt] = c, state
                heapq.heappush(queue, (c + 1.6 * max(0, way.top(nxt)), c, nxt))
        if time.monotonic() - started > SECONDS:
            break
    raise AssertionError(label + ": kein Weg gefunden, " + str(len(way.cache)) + " Lagen geprüft")


def straighten(way, path):
    """Ersetzt Treppen des Rasters durch möglichst lange gerade Stücke, jedes davon geprüft."""
    out, i = [path[0]], 0
    while i < len(path) - 1:
        j, reach = i + 1, 2
        while i + reach < len(path) and way.line(path[i], path[i + reach]):
            j, reach = i + reach, reach * 2
        for k in range(min(len(path) - 1, i + reach), j, -max(1, reach // 16)):
            if way.line(path[i], path[k]):
                j = k
                break
        out.append(path[j])
        i = j
    return out


def travel(points, step, w, soft):
    """Lage im Film der Bauanleitung, dieselbe Rechnung wie travel() in anleitung/film3d.js."""
    pts = [(u * step, v * step + 0.12, a) for u, v, a in points]
    pts = np.array(pts + [(0, 0, 0)], dtype=float)
    run = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(pts, axis=0) * (1, 1, 0.9), axis=1))])
    i = np.arange(-8, 9)
    at = np.clip(w + i / 8 * soft * min(1, (1 - w) * 12), 0, 1) * run[-1]
    weight = np.exp(-i * i / 16)
    return [float((np.interp(at, run, pts[:, k]) * weight).sum() / weight.sum()) for k in range(3)], run[-1]


def filmed(way, path, soft):
    """Der Film rundet die Ecken um `soft`. Auch dieser Weg muss mit echten Maßen frei sein."""
    count = max(200, int(travel(path, way.step, 0, soft)[1] * 4))
    for k in range(count + 1):
        (u, v, a), _ = travel(path, way.step, k / count, soft)
        contact = v < 0.12 and abs(u) < 0.01 and abs(a) < 0.01  # das letzte Zehntel ist der gewollte Kontakt
        if not contact and way.hit(way.matrix(u, v, a, lift=False), math.hypot(u, v)):
            return False
    return True


def clear(label, moving, fixed, axes, tilt, lift, pivot=None, step=1.0, air=AIR, snug=None, known=None):
    way = Way(moving, fixed, axes, lift, pivot, step, air, snug)
    path = None
    if known:  # Ein gespeicherter Weg gilt nur, wenn er mit den jetzigen Teilen überall frei ist.
        known = [tuple(q) for q in known]
        if known[-1] == (0, 0, 0) and way.top(known[0]) < -1 and way.free(known[0]):
            if all(way.line(p, q) for p, q in zip(known, known[1:])):
                path = known
    fresh = path is None
    if fresh:
        path = straighten(way, search(label, way, tilt))
    soft = next((q for q in (0.018, 0.012, 0.008, 0.005, 0.003, 0.001) if filmed(way, path, q)), None)
    assert soft, label + ": Film stößt an"
    angles = [q[2] for q in path]
    print(label, "frei,", len(path), "Stützpunkte, Kippung", [min(angles), max(angles)], "neu gesucht" if fresh else "geprüft", soft, flush=True)
    return {"air": air, "tilt_deg": [min(angles), max(angles)], "soft": soft, "waypoints": [list(q) for q in path]}


def write(name, data):
    (ROOT / "B-druck" / name).write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n")


def film(model, jobs, report):
    """Alles, was die Filme aus dem CAD-Modell brauchen und im Netz nicht steht."""
    p, d = model.p, model.d
    row = lambda pts: [[round(float(v), 3) for v in q] for q in pts]
    base = tuple(model.socket.origin)
    return {
        "wege": {
            label: {
                "drehpunkt": row([moving.bounds.mean(axis=0) if pivot is None else pivot])[0],
                "laengs": row([axes[0]])[0], "quer": row([axes[1]])[0], "raster": grid,
                "punkte": report[label]["waypoints"], "rund": report[label]["soft"],
            }
            for label, moving, _, axes, _, _, pivot, grid, *_ in jobs
        },
        "eckdome": row((x, y, p.lid) for x, y in model.lid_screws),
        "rahmen": row((x, y, 77.6 + model.up) for x, y in model.frame_screws),
        "laschen": row((x, y, 9.3) for x, y in model.slide_screws),
        "arme": row((x, p.arm_y, 13) for _, xs in model.board_screws() for x in xs),
        "zurueck": UNSCREW,
        "gitter": row((x, 10.5, q) for x, q in model.box_posts),
        "sockel": row((x, d, q) for x, q in model.base_screws),
        "lichtloch": row([(model.light_hole[0], d, model.light_hole[1])])[0],
        "buchse": row([base])[0],
        "hebel": row([tuple(model.lever)])[0],
        "schieber_null": round(float(model.slide_stop), 3),
        "fenster": [round(float(v), 3) for v in model.window],
        "rippe": model.slide_key,
    }


def main():
    b = cad()
    model = b.PrintB(b.Parameters())
    model.tray()
    model.magnetic()
    model.modules()
    model.routing()
    groups = {}
    for name, part, _, kind in model.parts:
        groups.setdefault(kind, []).append((name, part))

    def take(kind, skip=()):
        return [p for n, p in groups[kind] if n not in skip]

    vertical = VERTICAL
    fixed = take("schale") + take("fassung") + take("riegel") + take("kontakt")
    jobs = []

    def job(label, parts, around, axes=SLOPE, tilt=0, pivot=None, grid=1.0, air=AIR, snug=None):
        jobs.append((label, mesh(parts), mesh(around), axes, tilt, 0.12 * axes[1], pivot, grid, air, snug and mesh(snug)))

    def step(label, parts, *later, **how):
        """Hindernisse sind alle vorher montierten Teile. `later` kommt danach dazu, etwa Schrauben."""
        job(label, parts, fixed, **how)
        fixed.extend(parts + list(later))

    # Moosgummi der Box: zwei Streifen am Gitter, zwei unter den Leisten der Schale, vier im Halter
    foam = [q for n, q in groups["ton"] if n == "Moosgummi Box"]
    in_shell = [q for q in foam if q.bounding_box().max.Y < 9]
    in_holder = [q for q in foam if not any(q is b for b in in_shell)]
    assert len(in_shell) == len(in_holder) == 4
    # Glas mit Silikonauflage, Displaygehäuse und Rahmen kommen als eine Einheit in die Schale.
    screws = [q for n, q in groups["rahmen"] if n == "Kopf M2,5 Rahmen"]
    unit = take("glas") + take("glasrahmen") + take("rahmen", ("Kopf M2,5 Rahmen",))
    step("Display im Rahmen", unit, *screws, tilt=75, pivot=(0, 8, 54), grid=0.5)
    fixed.extend(in_shell)
    fixed.extend(q for q in take("ton") if not any(q is b for b in in_shell))  # Weg der Box siehe unten
    # Pi, HAT und Adapter kommen einzeln hinein. Jedes ist kleiner als der ganze Stapel und nimmt denselben Weg.
    step("Pi mit HAT und Adapter", take("pi"), tilt=40)
    step("Lagesensor", [p for n, p in groups["sensor"] if n == "IIS2DULPX"], axes=vertical)
    step("Schutzplatine", take("schutz"), axes=vertical)
    # Der Schlitten läuft mit 0,3 mm Spiel in seinen Schienen, der Deckel ebenso in der Schale.
    sled = take("schlitten", ("Kopf M2,5 Schlitten",)) + take("ups", ("C-Winkel", "A-Winkel")) + take("zelle")
    step("Akku im Schlitten", sled, axes=vertical, air=0.1)

    # Ein Weg für Einbau und Tausch der Box, gerechnet im fertigen Gerät. Beim Tausch bleibt alles drin außer Deckel
    # samt Dichtung, Schaltschieber, Steckadapter und den zwei Schrauben. Biegsame Kabel liegen dann zur Seite.
    loose = ("deckel", "deckelschraube", "padboden", "schalter", "tonschraube", "stecker", "kabel", "leitung")
    inside = take("ton")
    adapter = next(q for n, q in groups["pi"] if n == "Steckadapter")
    rest = [q for _, q, _, kind in model.parts if kind not in loose and not any(q is b for b in inside + [adapter])]
    rest.append(model.over_hat(10))  # Platz für Klemmen, Klinke und Stifte auf dem Audio-HAT
    # Größte erlaubte Box samt vorstehenden Membranen. Am Platz sitzt sie eng. Sobald der Halter weg vom Gitter ist,
    # schiebt das Moosgummi hinten sie nach vorn, bis es wieder 2 mm dick ist. Unterwegs zählt deshalb diese Lage.
    # Jede kleinere Box steckt in diesem Körper. Die Streifen am Gitter geben nach und zählen nicht als Hindernis.
    p, edge = model.p, model.guards["Box"].bounding_box()
    rear = model.box_front + p.box_t + p.box_foam  # Innenseite der Rückwand von D09
    thick = p.box_deep - p.box_cone  # dünnste Box, deren Membranen noch ganz vorstehen dürfen
    snug = (edge.min.Y, (p.wall + rear - thick) / 2 - p.box_cone)
    freed = (rear - 2 - (p.box_t + p.box_more[2]), rear - 2 - p.box_deep)

    def boxed(front, tip):
        hull = b.span((edge.min.X, edge.max.X), (front, edge.max.Y), (edge.min.Z, edge.max.Z))
        mid = [(edge.min.Z + p.box_h + q) / 2 + edge.min.Z / 2 for q in (-p.box_less[1], p.box_more[1])]
        cones = [b.cyl(16, front - tip, (x, (front + tip) / 2, z), "y") for x in (-21, 21) for z in mid]
        return [q for n, q in groups["ton"] if n == "09-boxhalter"] + [hull] + cones

    ledge = [b.span((x - 10, x + 10), (p.wall, 8), (model.box_stop - 1, model.box_stop)) for x in (-22, 22)]
    job("Lautsprecherbox", boxed(*freed), rest + ledge, vertical, 20, (0, 16, 27.65), 0.5, snug=boxed(*snug))
    # Der einfache Weg aus der Anleitung, ohne Kippen und auch 0,3 daneben: (Abstand vom Sitz, Hub).
    by_hand = trimesh.collision.CollisionManager()
    by_hand.add_object("alles", mesh(rest + ledge))
    for body in (mesh(boxed(*snug)), mesh(boxed(*freed))):
        for off in (-0.3, 0, 0.3):
            stops = [(1.5 + off, 0.05), (2.5 + off, 3), (2.5 + off, 70)]
            for (y, z), (y2, z2) in zip(stops, stops[1:]):
                for t in np.linspace(0, 1, math.ceil((z2 - z) / 0.25) + 1):
                    at = trimesh.transformations.translation_matrix((0, y + (y2 - y) * t, -z - (z2 - z) * t))
                    assert not by_hand.in_collision_single(body, at), (off, at[1, 3], at[2, 3])
    # Ihre zwei Schrauben löst ein kurzer Schraubendreher: höchstens 70 lang, Klinge 30, Griff Ø 20. Gerade zurück,
    # bis die Schraube frei ist, dann schräg heraus, die Schraube klebt vorn dran.
    whole = rest + [adapter] + inside
    scene = trimesh.collision.CollisionManager()
    scene.add_object("alles", mesh(whole))
    for name, (x, z) in zip(("links", "rechts"), model.box_posts):
        head = 14.85  # Rückseite des Schraubenkopfs
        blade = [b.cyl(2, 30, (x, head + 15.2, z), "y"), b.cyl(10, 40, (x, head + 50.2, z), "y")]
        for back in np.arange(0, UNSCREW + 0.1, 0.5):
            assert not scene.in_collision_single(mesh([q.translate((0, float(back), 0)) for q in blade])), (name, back)
        tool = blade + [b.cyl(2.35, 1.5, (x, head - 0.775, z), "y"), b.cyl(1.25, 7.9, (x, head - 5.5, z), "y")]
        tool = [q.translate((0, UNSCREW, 0)) for q in tool]
        job("Schraubendreher " + name, tool, whole, axes=vertical, tilt=80, pivot=(x, head + UNSCREW, z))
        # Ein Winkelschlüssel 1,5 mm, 45 × 14, lässt sich dort in jeder Tiefe mindestens 120° schwenken.
        key = mesh([b.cyl(1, 45, (0, 22.5, 0), "y"), b.cyl(1, 14, (0, 45, -7))])
        for back in (0, 2.6, 5.2, UNSCREW):
            turns = [trimesh.transformations.rotation_matrix(math.radians(q), (0, 1, 0)) for q in range(0, 720, 10)]
            for t in turns:
                t[:3, 3] = (x, head + 0.2 + back, z)
            arc = best = 0
            for t in turns:
                arc = 0 if scene.in_collision_single(key, t) else arc + 10
                best = max(best, arc)
            assert best >= 120, ("Winkelschlüssel", name, back, best)

    fixed.extend(q for n, q in groups["ups"] if n in ("C-Winkel", "A-Winkel"))  # stecken vor dem Schließen
    step("Deckel mit Schaltschieber", take("deckel") + take("schalter"), axes=vertical, air=0.1)
    # Gerader Zugang mit Ø-4-mm-Klinge zu allen senkrechten Schrauben im Inneren
    shell = trimesh.collision.CollisionManager()
    shell.add_object("schale", mesh(take("schale") + take("riegel") + take("ton")))
    bare = trimesh.collision.CollisionManager()  # beim Bohren ist der Boxhalter noch nicht drin
    bare.add_object("schale", mesh(take("schale")))
    screws = [(*xy, 74.0 + model.up) for xy in model.frame_screws]
    screws += [(*xy, 5.4) for xy in model.slide_screws]
    screws += [(x, model.p.arm_y, 11.0) for _, xs in model.board_screws() for x in xs]
    for x, y, z in screws:
        blade = trimesh.creation.cylinder(2.0, z + 20, sections=48)
        blade.apply_translation((x, y, (z - 20) / 2))
        assert not shell.in_collision_single(blade), ("Schraubendreher", x, y)
    # Waagerecht zu den zwei Schrauben des Boxhalters, mit Platz für einen Handhalter bis Ø 11 mm
    for x, z in model.box_posts:
        blade = trimesh.creation.cylinder(5.5, 100, sections=48)
        blade.apply_transform(trimesh.transformations.rotation_matrix(np.pi / 2, (1, 0, 0)))
        blade.apply_translation((x, 65.2, z))
        assert not bare.in_collision_single(blade), ("Schraubendreher", x, z)
    print("Schraubendreher erreicht", len(screws), "senkrechte und 2 waagerechte innere Schrauben", flush=True)
    again = "--neu" in sys.argv
    if again:
        sys.argv.remove("--neu")
    if sys.argv[1:] == ["--filme"]:
        return write("punkte.json", film(model, jobs, json.loads((ROOT / "B-druck/montage.json").read_text())))
    every = list(jobs)
    if len(sys.argv) > 1:  # einzelne Schritte: b_montage.py "Display im Rahmen"
        jobs = [j for j in jobs if j[0] in sys.argv[1:]]
    stored = ROOT / "B-druck/montage.json"
    known = json.loads(stored.read_text()) if stored.exists() and not again else {}
    with ProcessPoolExecutor(min(5, max(1, (os.cpu_count() or 2) // 2))) as pool:
        futures = {q[0]: pool.submit(clear, *q, known.get(q[0], {}).get("waypoints")) for q in jobs}
    failed = {k: str(f.exception()) for k, f in futures.items() if f.exception()}
    assert not failed, failed
    report = {k: f.result() for k, f in futures.items()}
    if len(sys.argv) > 1:
        return
    write("montage.json", report)
    write("punkte.json", film(model, every, report))


if __name__ == "__main__":
    main()
