"""Erzeugt die eigenständige B-Seite inkl. CAD-Bildern und Druckdateien."""

import argparse
import base64
import io
import json
import re
import zipfile
from pathlib import Path

here = Path(__file__).resolve().parent
folder = here / "B-druck"
target = here.parents[1] / "docs" / "gehaeuse-b.html"
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument(
    "--render", action="store_true", help="Erster Durchlauf ohne Ersatzbilder"
)
args = parser.parse_args()


def data(kind, blob):
    return "data:" + kind + ";base64," + base64.b64encode(blob).decode("ascii")


def inline(match):
    src = match.group(1)
    code = (here / src).read_text(encoding="utf-8")
    if "</script" in code.lower():
        raise ValueError(src)
    if src.startswith("three/"):
        code = "/* " + (here / "three/LICENSE").read_text() + " */\n" + code
    return f"<script>/* {src} */\n{code}\n</script>"


page = (here / "seite-b.html").read_text()
package = io.BytesIO()
with zipfile.ZipFile(package, "w", zipfile.ZIP_DEFLATED) as z:
    for source in sorted(folder.glob("*")):
        if source.suffix in (".step", ".3mf", ".json"):
            z.writestr("B-druck/" + source.name, source.read_bytes())
    for name in ("b_druck.py", "b_pruefen.py", "b_montage.py", "cassetto.py", "licht.py", "licht_pruefen.py", "B-Druck.md"):
        z.writestr(name, (here / name).read_bytes())
page = page.replace("{{ZIP}}", data("application/zip", package.getvalue()))
page = page.replace(
    "{{PROBE}}", data("model/3mf", (folder / "00-probe.3mf").read_bytes())
)
names = ["liegend", "ruecken", "unten", "explosion", "detail", "schnitt"]
images = (
    []
    if args.render
    else [
        data("image/webp", (folder / (name + ".webp")).read_bytes()) for name in names
    ]
)
page = page.replace("{{BILDER}}", json.dumps(images))
page, n = re.subn(r'<script src="([^"]+)"></script>', inline, page)
assert n == 3 and not re.search(
    r'<script[^>]+src=|<link[^>]+href=["\'](?!data:)|{{[A-Z]', page
)
target.write_text(page)
print(
    n,
    "Skripte,",
    len(images),
    "Ersatzbilder und ZIP →",
    target,
    target.stat().st_size,
    "Bytes",
)
