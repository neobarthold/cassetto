"""Prüft die Montage durch die Bodenöffnung: Jede Baugruppe braucht einen kollisionsfreien Weg.

Gesucht wird rückwärts von der Endlage bis unter die Schale, mit Verschieben längs und
quer zur Displayschräge und Kippen um die Querachse. Python 3.12 -I, benötigt python-fcl.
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
SHRINK = 0.1  # Kontaktflächen gelten bis 0,1 mm je Seite als frei


VERTICAL = np.array([[0, 1, 0], [0, 0, -1]])
SECONDS = 60  # Zeitgrenze je Baugruppe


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


def clear(label, moving, fixed, axes, tilt, lift, pivot=None, step=1.0):
    """A* über (längs, quer, Winkel). Ziel: Oberkante unter der Deckelebene."""
    started = time.monotonic()
    body = moving.copy()
    centre = body.bounds.mean(axis=0)
    size = body.bounds[1] - body.bounds[0]
    body.apply_translation(-centre)
    body.apply_scale((size - 2 * SHRINK) / size)
    # Drehpunkt, z. B. die Vorderkante des Rahmens unter den Keilen
    if pivot is not None:
        shift = np.array(pivot) - centre
        body.apply_translation(-shift)
        centre = np.array(pivot, dtype=float)
    pts = body.convex_hull.vertices
    scene = trimesh.collision.CollisionManager()
    scene.add_object("fest", fixed)
    probe = trimesh.collision.CollisionManager()
    probe.add_object("teil", body)

    def matrix(state):
        u, v, a = state
        t = np.eye(4)
        rad = math.radians(a)
        t[1:3, 1:3] = [[math.cos(rad), -math.sin(rad)], [math.sin(rad), math.cos(rad)]]
        t[:3, 3] = centre + lift + u * step * axes[0] + v * step * axes[1]
        return t

    cache = {}

    def free(state):
        if state not in cache:
            probe.set_transform("teil", matrix(state))
            cache[state] = not scene.in_collision_other(probe)
        return cache[state]

    def top(state):
        t = matrix(state)
        return float((pts @ t[:3, :3].T)[:, 2].max() + t[2, 3])

    start = (0, 0, 0)
    assert free(start), label + ": Endlage nicht frei"
    turns = (-1, 0, 1) if tilt else (0,)
    moves = [
        (i, j, k) for i in (-1, 0, 1) for j in (-1, 0, 1) for k in turns if (i, j, k) != start
    ]
    queue, cost, prev = [(top(start), 0, start)], {start: 0}, {}
    while queue:
        _, g, state = heapq.heappop(queue)
        if g > cost[state]:
            continue
        if top(state) < -1:
            path = [state]
            while state in prev:
                state = prev[state]
                path.append(state)
            angles = [p[2] for p in path]
            result = {
                "steps": len(path),
                "checked": len(cache),
                "tilt_deg": [min(angles), max(angles)],
                "waypoints": [list(p) for p in path[:: max(1, len(path) // 12)]],
            }
            print(label, "frei,", len(path), "Schritte, Kippung", result["tilt_deg"], flush=True)
            return result
        for move in moves:
            nxt = tuple(p + q for p, q in zip(state, move))
            if abs(nxt[2]) > tilt or abs(nxt[0] * step) > 90 or not free(nxt):
                continue
            c = g + 1
            if c < cost.get(nxt, 1e9):
                cost[nxt], prev[nxt] = c, state
                heapq.heappush(queue, (c + 1.6 * max(0, top(nxt)), c, nxt))
        if time.monotonic() - started > SECONDS:
            break
    raise AssertionError(label + ": kein Weg gefunden, " + str(len(cache)) + " Lagen geprüft")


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
                "punkte": report[label]["waypoints"],
            }
            for label, moving, _, axes, _, _, pivot, grid in jobs
        },
        "eckdome": row((x, y, p.lid) for x, y in model.lid_screws),
        "rahmen": row((x, y, 77.6) for x, y in model.frame_screws),
        "laschen": row((x, y, 9.3) for x, y in model.slide_screws),
        "arme": row((x, p.arm_y, 13) for _, xs in model.board_screws() for x in xs),
        "gitter": row((s * 46 + dx, 10.5, model.speaker_z + 4) for s in (-1, 1) for dx in (-23.5, 23.5)),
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

    def step(label, parts, axes=SLOPE, tilt=0, lift=None, pivot=None, grid=1.0):
        # Hindernisse sind alle vorher montierten Teile, daher unabhängig rechenbar.
        lift = 0.12 * axes[1] if lift is None else np.array(lift)
        jobs.append((label, mesh(parts), mesh(fixed), axes, tilt, lift, pivot, grid))
        fixed.extend(parts)

    # Glas, Displaygehäuse, Auflage und Rahmen kommen als eine Einheit in die Schale.
    unit = take("glas") + take("rahmen", ("Kopf M2,5 Rahmen",))
    step("Display im Rahmen", unit, tilt=75, pivot=(0, 8, 54), grid=0.5)
    step("Lautsprecher links", take("tonlinks"), vertical, 20)
    step("Lautsprecher rechts", take("tonrechts"), vertical, 20)
    step("Pi mit HAT und Adapter", take("pi"), tilt=40)
    step("Lagesensor", [p for n, p in groups["sensor"] if n == "IIS2DULPX"], vertical)
    step("Schutzplatine", take("schutz"), vertical)
    step("Akku im Schlitten", take("schlitten", ("Kopf M2,5 Schlitten",)) + take("ups", ("C-Winkel", "A-Winkel")) + take("zelle"), vertical)
    step("Deckel mit Schaltschieber", take("deckel") + take("schalter"), vertical)
    # Gerader Zugang mit Ø-4-mm-Klinge zu allen senkrechten Schrauben im Inneren
    shell = trimesh.collision.CollisionManager()
    shell.add_object("schale", mesh(take("schale") + take("riegel") + take("tonlinks") + take("tonrechts")))
    screws = [(*xy, 74.0) for xy in model.frame_screws]
    screws += [(*xy, 5.4) for xy in model.slide_screws]
    screws += [(x, model.p.arm_y, 11.0) for _, xs in model.board_screws() for x in xs]
    for x, y, z in screws:
        blade = trimesh.creation.cylinder(2.0, z + 20, sections=48)
        blade.apply_translation((x, y, (z - 20) / 2))
        assert not shell.in_collision_single(blade), ("Schraubendreher", x, y)
    print("Schraubendreher erreicht", len(screws), "innere Schrauben", flush=True)
    if sys.argv[1:] == ["--filme"]:
        return write("punkte.json", film(model, jobs, json.loads((ROOT / "B-druck/montage.json").read_text())))
    every = list(jobs)
    if len(sys.argv) > 1:  # einzelne Schritte: b_montage.py "Display im Rahmen"
        jobs = [j for j in jobs if j[0] in sys.argv[1:]]
    with ProcessPoolExecutor(min(5, max(1, (os.cpu_count() or 2) // 2))) as pool:
        futures = {job[0]: pool.submit(clear, *job) for job in jobs}
    failed = {k: str(f.exception()) for k, f in futures.items() if f.exception()}
    assert not failed, failed
    report = {k: f.result() for k, f in futures.items()}
    if len(sys.argv) > 1:
        return
    write("montage.json", report)
    write("punkte.json", film(model, every, report))


if __name__ == "__main__":
    main()
