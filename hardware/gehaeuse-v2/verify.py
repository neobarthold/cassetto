"""Neues Einlesen der CAD- und Druckdaten. Vom Modellgenerator unabhängige Prüfung."""

import argparse
import json
from itertools import combinations
from pathlib import Path

import numpy as np
import trimesh
from build123d import import_step


def verify(folder):
    report = json.loads((folder / "pruefung.json").read_text())
    assert min(report["gaps"].values()) >= 3
    assert report["previous"]["gap"] < 3
    for name in ("gehaeuse", "baugruppe"):
        cad = import_step(folder / (name + ".step"))
        assert cad.is_valid
        solids = cad.solids()
        print(folder.name, name, len(solids), "Volumenkörper", flush=True)
        if name == "gehaeuse":
            assert len(solids) == 2
            assert np.allclose(list(cad.bounding_box().size), report["dimensions"], atol=0.001)
            print("STEP-Volumendelta (mm³)", sum(report["volume"]) - cad.volume)
            assert abs(sum(report["volume"]) / cad.volume - 1) < 5e-6
        else:
            assert len(solids) >= 60
            errors = []
            parts = [(obj, obj.bounding_box()) for obj in cad.children]
            for (p, a), (q, b) in combinations(parts, 2):
                if any(
                    min(i, j) - max(k, l) < 1e-5 for i, j, k, l in zip(a.max, b.max, a.min, b.min)
                ):
                    continue
                common = sum(v.volume for v in p.intersect(q) or [])
                if common > 1e-4:
                    errors.append((p.label, q.label, round(common, 4)))
            assert not errors, errors
    for stem, volume in zip(("schale", "boden"), report["volume"]):
        mesh = trimesh.load_mesh(folder / (stem + ".stl"))
        assert mesh.is_volume and mesh.body_count == 1 and mesh.is_watertight
        assert mesh.nondegenerate_faces().all() and mesh.is_winding_consistent
        assert abs(mesh.volume / volume - 1) < 0.0002
        print(folder.name, stem, len(mesh.faces), "Dreiecke, geschlossen")


def references(original, ups):
    """Optionale Prüfung der nur lesend verwendeten externen STEP-Referenzen."""
    if original:
        source = import_step(original)
        assert np.allclose(list(source.bounding_box().size), [103.798, 159.4, 85.6901], atol=0.002)
        assert abs(source.volume - 354771.843) < 0.01
        print("Mello-Referenz", source.bounding_box().size)
    if ups:
        source = import_step(ups)
        solids = source.solids()
        assert len(solids) == 297
        limits = source.bounding_box()
        assert np.allclose(list(limits.min), [-85, 0, -28.1], atol=0.001)
        assert np.allclose(list(limits.max), [0, 62.464, 10.5], atol=0.001)
        # Alle über v=57,1 hinausreichenden Körper gehören zum Schalter.
        protruding = [s.bounding_box() for s in solids if s.bounding_box().max.Y > 57.1]
        assert protruding
        for b in protruding:
            assert -19 <= b.min.X <= b.max.X <= -9 and 1 <= b.min.Z <= b.max.Z <= 7
        print("UPS-Referenz", len(solids), "Körper in der Prüfhülle", limits.size)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Für die CAD-Prüfung Python ohne -O verwenden.")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--original", type=Path)
    parser.add_argument("--ups", type=Path)
    parser.add_argument("variants", nargs="*")
    args = parser.parse_args()
    references(args.original, args.ups)
    for letter in args.variants or "ABS":
        verify(Path(__file__).parent / letter)
