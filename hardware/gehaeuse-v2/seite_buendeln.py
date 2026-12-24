"""Bündelt seite.html mit Three.js und den Modelldaten zu einer einzigen Offline-Datei.

Aufruf: python3 hardware/gehaeuse-v2/seite_buendeln.py
Ergebnis: docs/gehaeuse-varianten.html (funktioniert ohne Nachladen weiterer Dateien).
"""
import re
from pathlib import Path

here = Path(__file__).resolve().parent
target = here.parents[1] / "docs" / "gehaeuse-varianten.html"
page = (here / "seite.html").read_text(encoding="utf-8")


def inline(match):
    src = match.group(1)
    code = (here / src).read_text(encoding="utf-8")
    if "</script" in code.lower():
        raise SystemExit(f"{src} enthält </script und kann nicht eingebettet werden")
    return f"<script>/* {src} */\n{code}\n</script>"


bundled, count = re.subn(r'<script src="([^"]+)"></script>', inline, page)
# Links in seite.html sind bereits relativ zu docs/ geschrieben.
target.write_text(bundled, encoding="utf-8")
print(f"{count} Skripte eingebettet -> {target} ({target.stat().st_size // 1024} KB)")
