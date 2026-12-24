#!/usr/bin/env python3
"""Sammelt die Lizenztexte aller Bibliotheken, die in den Programmen stecken.

    python3 scripts/lizenzen.py <ausgabe.txt>

Grundlage ist `cargo metadata` für aarch64-Linux: alles, was cassetto-core und
cassetto-updater zur Laufzeit brauchen (ohne Test- und Bau-Werkzeuge). Gleiche
Texte erscheinen einmal mit allen Bibliotheken, zu denen sie gehören. Liegt
einer Bibliothek kein Text bei, steht ihre Lizenz mit Quelle in der Übersicht.
Die Datei kommt mit in jede Release (scripts/make-release.sh).
"""

import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
TARGET = "aarch64-unknown-linux-gnu"
PROGRAMME = ("cassetto-core", "cassetto-updater")
DATEI = re.compile(r"(licen[sc]e|copying|notice|copyright|unlicense)", re.I)


def pakete():
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", TARGET],
        cwd=ROOT, check=True, stdout=subprocess.PIPE).stdout
    meta = json.loads(out)
    by_id = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    todo = [i for i, p in by_id.items() if p["name"] in PROGRAMME]
    if len(todo) != len(PROGRAMME):
        sys.exit("lizenzen: Programme nicht gefunden")
    seen = set()
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    own = set(meta["workspace_members"])
    return sorted((by_id[i] for i in seen if i not in own), key=lambda p: (p["name"], p["version"]))


def texte(paket):
    ordner = pathlib.Path(paket["manifest_path"]).parent
    dateien = {f for f in ordner.iterdir() if f.is_file() and DATEI.search(f.name)}
    dateien |= {f for d in ordner.iterdir() if d.is_dir() and d.name.lower() in ("licenses", "license") for f in d.iterdir() if f.is_file()}
    if paket.get("license_file"):
        dateien.add((ordner / paket["license_file"]).resolve())
    for f in sorted(dateien):
        if f.is_file() and f.suffix not in (".rs", ".toml", ".py", ".html"):
            yield f.name, f.read_text("utf-8", "replace").strip()


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    liste = pakete()
    gruppen, ohne = {}, []
    for p in liste:
        gefunden = False
        for name, text in texte(p):
            gefunden = True
            key = re.sub(r"\s+", " ", text)
            gruppen.setdefault(key, (text, []))[1].append(f'{p["name"]} {p["version"]}')
        if not gefunden:
            ohne.append(p)
    for name, pfad in (("Schrift Nunito", "crates/cassetto-core/ui/fonts/OFL.txt"),
                       ("Schrift Nunito (Eltern-App)", "crates/cassetto-web/assets/fonts/OFL-Nunito.txt"),
                       ("Schrift Inter (Eltern-App)", "crates/cassetto-web/assets/fonts/OFL-Inter.txt")):
        text = (ROOT / pfad).read_text("utf-8").strip()
        gruppen.setdefault(re.sub(r"\s+", " ", text), (text, []))[1].append(name)

    strich = "=" * 78
    out = ["Lizenzen der Bibliotheken und Schriften in dieser Software", strich, ""]
    for p in liste:
        out.append(f'{p["name"]} {p["version"]} · {p.get("license") or "siehe Text"} · {p.get("repository") or "crates.io"}')
    if ohne:
        out += ["", "Ohne beigelegten Text, es gilt die genannte Lizenz:", ""]
        out += [f'  {p["name"]} {p["version"]} · {p.get("license")}' for p in ohne]
        fehlt = [p["name"] for p in ohne if not p.get("license")]
        if fehlt:
            sys.exit(f"lizenzen: weder Text noch Angabe bei {', '.join(fehlt)}")
    for text, namen in gruppen.values():
        out += ["", strich, ", ".join(sorted(set(namen))), strich, "", text]
    pathlib.Path(sys.argv[1]).write_text("\n".join(out) + "\n", "utf-8")
    print(f"lizenzen: {len(liste)} Bibliotheken, {len(gruppen)} Texte, {len(ohne)} ohne eigenen Text")


if __name__ == "__main__":
    main()
