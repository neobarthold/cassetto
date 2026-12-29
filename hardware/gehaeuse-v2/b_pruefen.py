"""Liest die fertigen 3MF und STEP aus dem Dateisystem erneut ein. Python 3.12 -I."""

import argparse
import json
import xml.etree.ElementTree as ET
import zipfile
from itertools import combinations
from pathlib import Path

import numpy as np
import trimesh
from build123d import import_step


def read_mesh(path):
    with zipfile.ZipFile(path) as z:
        assert not z.testzip()
        rel = ET.fromstring(z.read("_rels/.rels"))[0]
        part = ET.fromstring(z.read(rel.attrib["Target"].lstrip("/")))
    assert part.attrib["unit"] == "millimeter"
    assert len(part.findall(".//{*}item")) == len(part.findall(".//{*}object")) == 1
    assert "PETG" in part.find('.//{*}metadata[@name="Description"]').text

    def rows(tag, attrs, t):
        return [[t(a.attrib[k]) for k in attrs] for a in part.findall(".//{*}" + tag)]

    return trimesh.Trimesh(
        vertices=rows("vertex", "xyz", float),
        faces=rows("triangle", ["v1", "v2", "v3"], int),
        process=False,
    )


# Kleinster erlaubter Abstand in mm rund um die Box im Maß 100 × 45 × 21, gemessen an der STEP-Baugruppe
AIR = {
    ("Lautsprecherbox", "Pi 3B"): 2.5,
    ("Lautsprecherbox", "Touch Display 2"): 2.5,
    ("Lautsprecherbox", "03-displayrahmen"): 2.5,
    ("Lautsprecherbox", "02-deckel"): 1.5,
    ("Lautsprecherbox", "01-schale"): 0.8,
    ("Membran", "01-schale"): 1.5,
    ("09-boxhalter", "Pi 3B"): 2.5,
    ("09-boxhalter", "02-deckel"): 0.7,
}


def verify(folder):
    data = json.loads((folder / "pruefung.json").read_text())
    assert (
        len(data["parts"]) == 13
        and sum(v["count"] for v in data["parts"].values()) == 13
    )
    assert (
        min(data["independent"].values()) >= 3
        and min(data["plug_clearance"].values()) >= 3
    )
    assert all(v["margin"] > 0 for v in data["stability"].values())
    assert len(data["close"]) == 8 and all(v["mm"] >= v["min"] for v in data["close"].values())
    for name, item in data["parts"].items():
        mesh = read_mesh(folder / (name + ".3mf"))
        assert (
            mesh.is_volume
            and mesh.body_count == 1
            and mesh.is_watertight
            and mesh.is_winding_consistent
        ), name
        assert mesh.nondegenerate_faces().all() and len(mesh.faces) == item["triangles"]
        assert np.allclose(mesh.bounds[0], 0, atol=0.025)
        assert np.allclose(mesh.extents, item["bed_size"], atol=0.025)
        cad = import_step(folder / (name + ".step"))
        assert cad.is_valid and len(cad.solids()) == 1, name
        assert (
            abs(cad.volume / item["volume"] - 1) < 1e-5
            and abs(mesh.volume / cad.volume - 1) < 0.002
        )
        print(name, len(mesh.faces), "Dreiecke, geschlossen, STEP OK")
    complete = import_step(folder / "baugruppe.step")
    assert complete.is_valid and len(complete.children) == data["assembly_count"]
    parts = [(obj, obj.bounding_box()) for obj in complete.children]
    conflicts = []
    tested = 0
    for (p, a), (q, b) in combinations(parts, 2):
        if any(
            min(i, j) - max(k, l) < 1e-5
            for i, j, k, l in zip(a.max, b.max, a.min, b.min)
        ):
            continue
        tested += 1
        common = sum(v.volume for v in p.intersect(q) or [])
        if common > 1e-4:
            conflicts.append((p.label, q.label, common))
    assert not conflicts, conflicts
    named = {}
    for obj in complete.children:
        named.setdefault(obj.label, []).append(obj)
    for (a, b), least in AIR.items():
        gap = min(p.distance_to(q) for p in named[a] for q in named[b])
        print(a, "/", b, round(gap, 2), "mm")
        assert gap >= least, (a, b, gap)
    print(
        len(parts),
        "Komponenten,",
        len(complete.solids()),
        "Volumenkörper,",
        tested,
        "Boolesche Prüfungen, ohne Durchdringung",
    )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Python ohne -O starten")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "folder", nargs="?", type=Path, default=Path(__file__).parent / "B-druck"
    )
    verify(parser.parse_args().folder)
