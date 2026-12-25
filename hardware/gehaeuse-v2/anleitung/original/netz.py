"""Macht aus der STEP-Datei des Originalgehäuses das Netz für 3D-Modell und Filme (modell.js).

Die STEP-Datei liegt nicht im Projekt, sie steht bei Emiel Janson: https://makerworld.com/en/models/2692843
Aufruf:  uv run --python 3.12 --with build123d==0.15.0 --with numpy python -I netz.py <Datei.step>
"""

import base64
import json
import math
import sys
from pathlib import Path

import numpy as np
from build123d import import_step

shape = import_step(sys.argv[1])
# X rechts, Y hinten, Z oben. Vorderkante bei Y = 0, Standfläche bei Z = 0, Maße in mm.
move = lambda p: (-p.Y, p.X + 6.7462, p.Z + 31.281)
turn = lambda n: np.array((-n.Y, n.X, n.Z))
points, faces = shape.tessellate(0.12, 0.5)
v, f = np.array([move(p) for p in points]), np.array(faces)
# STEP-Flächen teilen sich keine Ecken, so bleiben die Kanten scharf.
packed = np.rint(v * 100).astype("<i2")
assert len(v) < 65536 and abs(packed / 100 - v).max() < 0.006

# Bezugsflächen: Auflage des Glases, Rand der Vertiefung, Haltepunkte, Bohrung
c, s = math.cos(math.radians(15)), math.sin(math.radians(15))
plane = [(face.area, np.array(move(face.center())), turn(face.normal_at())) for face in shape.faces() if "PLANE" in str(face.geom_type)]
like = lambda n: [row for row in sorted(plane, key=lambda r: -r[0]) if np.dot(row[2], n) > 0.9999]
height = lambda p: p[2] - p[1] * s / c
seat, rim = like((0, -s, c))[:2]
front = height(rim[1])
glass = (front - height(seat[1])) * c
along = lambda p: p[1] * c + (p[2] - front) * s
low = min(along(r[1]) for r in like((0, c, s)))
high = max(along(r[1]) for r in like((0, -c, -s)))
posts = sorted({tuple(round(x, 1) for x in move(face.axis_of_rotation.position))[::2] for face in shape.faces()
                if "CYLINDER" in str(face.geom_type) and abs(face.radius - 3.8) < 0.01})
top = next(r[1][1] for r in like((0, 1, 0)) if 40 < r[0] < 100 and r[1][1] < 20)
assert len(posts) == 4, posts
size = v.max(0) - v.min(0)
data = {
    "size": [round(x, 2) for x in size.tolist()],
    "front": round(float(front), 3),
    "glass": round(float(glass) - 0.7, 3),
    "mid": round(float(low + high) / 2, 3),
    "ton": [posts[-1][0], round(float(top), 2), round((posts[0][1] + posts[1][1]) / 2, 2)],
    "buchse": [48.0, round(float(size[1]), 2), 10.28],
    "leds": [],
    "punkte": {"wege": {}},
}
print(data, len(v), len(f), "Vertiefung", round(high - low, 2), "Haltepunkte", posts)
b64 = lambda a: base64.b64encode(a.tobytes()).decode()
data["meshes"] = [["schale", "e8a13c", "schale", b64(packed), b64(f.astype("<u2"))]]
Path(__file__).with_name("modell.js").write_text(
    "/* Gehäuse: Mello von Emiel Janson, CC BY-NC-SA 4.0, https://makerworld.com/en/models/2692843 · unverändert vermascht mit netz.py */\n"
    "window.cassettoDruck=" + json.dumps(data, separators=(",", ":")) + ";\n", encoding="utf-8")
