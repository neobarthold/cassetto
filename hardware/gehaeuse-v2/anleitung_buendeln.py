"""Erzeugt docs/bauanleitung-akku/index.html aus schritte.py, bilder.json, dem CAD-Modell und der ersten Anleitung."""

import base64
import importlib.util
import json
import re
from pathlib import Path

here = Path(__file__).resolve().parent
docs = here.parents[1] / "docs"
target = docs / "bauanleitung-akku" / "index.html"
old = (docs / "bauanleitung" / "index.html").read_text(encoding="utf-8")
scenes = json.loads((here / "anleitung" / "bilder.json").read_text(encoding="utf-8"))


def module(name):
    spec = importlib.util.spec_from_file_location(name, here / "anleitung" / f"{name}.py")
    loaded = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(loaded)
    return loaded


src, gear = module("schritte"), module("werkzeug")


def one(pattern, text, flags=re.S):
    found = re.findall(pattern, text, flags)
    assert len(found) == 1, (len(found), pattern)
    return found[0]


articles = {
    m.group(1): m.group(0)
    for m in re.finditer(r'<article[^>]*? id="([^"]+)".*?</article>', old, re.S)
}
icons = dict(
    (name, art)
    for art, name in re.findall(
        r'<span class="tool"><svg[^>]*>(.*?)</svg><em>([^<]+)</em></span>', old, re.S
    )
)
parts = re.findall(r'<div class="part".*?</small></div></div>', old, re.S)
part_of = {re.search(r'id="teil-(\d+)"', p).group(1): p for p in parts}
icons["netzteil"] = one(r"<svg[^>]*>(.*?)</svg>", part_of["07"])

# Symbole der neuen Teile, gezeichnet auf 72 × 52
dot = '<circle cx="{}" cy="{}" r="{}" fill="{}"/>'
icons.update(
    gehaeuse='<path d="M6 45V24L45 8H64V45Z" fill="white"/><path d="M12 24L43 11.5" stroke-width="4"/>',
    magnet='<rect x="6" y="10" width="60" height="32" rx="6" fill="white"/><rect x="18" y="16" width="36" height="20" rx="10" fill="white"/>'
    + dot.format(30, 26, 3.4, "#111") + dot.format(42, 26, 3.4, "#111"),
    usv='<rect x="4" y="6" width="64" height="40" rx="3" fill="white"/><rect x="10" y="10" width="52" height="13" rx="6" fill="white"/><rect x="10" y="26" width="52" height="13" rx="6" fill="white"/><path d="M14 46v4h9v-4M31 46v4h11v-4M50 46v4h7v-4" fill="none"/>',
    zelle='<rect x="8" y="13" width="54" height="26" rx="6" fill="white"/><path d="M18 13v26" /><path d="M62 21h4v10h-4" fill="white"/><path d="M47 22v8M43 26h8" />',
    schutz='<rect x="6" y="8" width="60" height="36" rx="3" fill="white"/><rect x="26" y="18" width="20" height="16" rx="1" fill="url(#hatch)"/>'
    + dot.format(14, 16, 3, "white") + dot.format(14, 36, 3, "white"),
    winkel='<rect x="26" y="6" width="38" height="22" rx="4" fill="white"/><rect x="32" y="28" width="18" height="17" fill="white"/><path d="M26 14H6M26 21H6" stroke-width="4"/>',
    sicherung='<rect x="12" y="16" width="48" height="20" rx="3" fill="white"/><path d="M22 16v20M50 16v20M22 26q7-8 14 0t14 0M2 26h10M60 26h10" fill="none"/>',
    mutter='<path d="M22 10H50V42H22Z" fill="url(#hatch)"/><ellipse cx="36" cy="10" rx="14" ry="5" fill="white"/><ellipse cx="36" cy="10" rx="7" ry="2.5" fill="white"/><path d="M22 42Q36 50 50 42" fill="none"/>',
    schraube='<path d="M20 8H52L43 17H29Z" fill="white"/><path d="M30 17V45L36 49L42 45V17Z" fill="white"/><path d="M30 24l12-3M30 31l12-3M30 38l12-3" fill="none"/>',
    pad=dot.format(20, 28, 13, "white") + dot.format(52, 28, 13, "white") + '<path d="M7 28v5a13 13 0 0 0 26 0v-5M39 28v5a13 13 0 0 0 26 0v-5" fill="none"/>',
    moos='<path d="M10 16Q36 2 62 16V26Q36 12 10 26Z" fill="url(#hatch)"/><path d="M10 34Q36 20 62 34V44Q36 30 10 44Z" fill="white"/>',
)

icons.update(gear.SYMBOLE)
icons["Schrauben"] = icons["Kreuzschlitz"]


def fill(art):
    art = re.sub(r"\{\{icon:(\w+)\}\}", lambda m: icons[m.group(1)], art)
    return re.sub(
        r"\{\{szene:(\w+)\}\}", lambda m: scenes[m.group(1)], art
    )


def figure(art, title, extra=""):
    if art.startswith("alt:"):
        return one(r"<figure>.*?</figure>", articles[art[4:]])
    return (
        f'<figure><svg class="drawing" viewBox="0 0 640 410" role="img" aria-label="{title}">'
        f"{fill(art)}</svg>{extra}</figure>"
    )


def order(page):
    """Zu jeder Aufgabe die Nummer ihres Bildes, dazu die Bilder in dieser Reihenfolge."""
    pictures, which = [], []
    for entry in page["bilder"]:
        if isinstance(entry, int):
            which.append(which[entry])
        elif entry is None:
            which.append(which[-1])
        else:
            which.append(len(pictures))
            pictures.append(entry)
    return pictures, which


# Drehbuch der Filme: je Seite so viele Abschnitte wie Aufgaben
FILME = {
    slug: len(re.findall(r"^    \{s: ", body, re.M))
    for slug, body in re.findall(r"^  (\w+): \[\n(.*?)^  \],", (here / "anleitung/film3d-schritte.js").read_text(encoding="utf-8"), re.S | re.M)
}


def film(page):
    slug = page["id"]
    if slug not in FILME:
        return ""
    assert FILME[slug] == len(page["punkte"]) == len(order(page)[0]), (slug, FILME[slug], len(page["punkte"]))
    return f' data-film="{slug}"'


def stage(page, extra):
    """Ein Bild je Schritt. Gezeigt wird das zum nächsten offenen Punkt, blättern geht immer."""
    pictures, which = order(page)
    out = ""
    for n, (art, text) in enumerate(pictures):
        steps = " ".join(str(i) for i, w in enumerate(which) if w == n)
        # Masken brauchen je Einsatz einen eigenen Namen.
        art = re.sub(r"fokus(\d+)", lambda m: f"fokus-{page['id']}-{n}", fill(art))
        out += (
            f'<div class="pic" data-steps="{steps}"{" hidden" if n else ""}><svg class="drawing" viewBox="0 0 640 410" '
            f'role="img" aria-label="{text}">{art}</svg><p>{text}</p></div>'
        )
    return (
        f'<figure class="steps"{film(page)}><div class="stage">{out}<div class="flip"><button class="back" aria-label="Voriges Bild">‹</button>'
        f'<output>Bild 1 von {len(pictures)}</output><button class="on" aria-label="Nächstes Bild">›</button></div></div>{extra}</figure>'
    )


euro = lambda v: f"{v:.2f}".replace(".", ",") + " €"


def card(number, cat, symbol, name, note, amount, price, link):
    plain = name.replace('"', "")
    art, box, klass = icons.get(symbol), "0 0 72 52", "part"
    if number.startswith("D"):
        art, box, klass = scenes[symbol], "0 0 144 104", "part printed"
    head = (
        f'<a target="_blank" rel="noopener noreferrer" href="{link}">{name}</a>'
        if link and link.startswith("http")
        else f'<a target="_blank" rel="noopener" href="{link}">{name}</a>' if link else f"<b>{name}</b>"
    )
    return (
        f'<div class="{klass}" data-cat="{cat}" id="teil-{number}"><input type="checkbox" '
        f'id="teilcheck-{number}" aria-label="{plain} vorhanden"><svg viewBox="{box}" '
        f'aria-hidden="true"><g stroke-width="2.1">{art}</g></svg><div><span class="cat">'
        f'{number} · {cat}</span>{head}<p>{note}</p></div><div class="qty">{amount}'
        f"<small>{euro(price) if price else 'Druck' if number[0] == 'D' else 'offen'}</small></div></div>"
    )


names, cards, sums = {}, {}, {}
for number, html in part_of.items():
    if number in ("05", "06", "07"):
        continue
    html = html.replace('data-cat="Umbau"', 'data-cat="Elektronik"').replace("· Umbau<", "· Elektronik<")
    if number == "09":
        assert "nur 2 nutzen" in html
        html = html.replace("nur 2 nutzen", "22 nutzen, in Stücken zu 3, 16 und 3")
    cards[number] = html
    names[number] = re.search(r'aria-label="(.*?) vorhanden"', html).group(1)
    cat = re.search(r'data-cat="([^"]+)"', html).group(1)
    price = float(re.search(r"<small>([\d,]+) €", html).group(1).replace(",", "."))
    sums[cat] = sums.get(cat, 0) + price
for row in src.TEILE_NEU:
    cards[row[0]] = card(*row)
    names[row[0]] = row[3]
    sums[row[1]] = sums.get(row[1], 0) + (row[6] or 0)
for number, file, name, note, amount in src.DRUCKTEILE:
    cards[number] = card(number, "Druckteile", file, name, f"{note}<br>{file}.3mf", amount, None, None)
    names[number] = f"{name} · {file}.3mf"
short = {**src.KURZ, **{row[0]: row[2] for row in src.DRUCKTEILE}}
assert set(short) == set(names) == set(cards), set(short) ^ set(names)
assert abs(sums["Elektronik"] - 72.89) < 0.005, sums
ORDER = ["Grundgerät", "Druckteile", "Gehäuse", "Akku", "Elektronik", "Optional"]
cards = sorted(
    cards.items(),
    key=lambda c: (ORDER.index(re.search(r'data-cat="([^"]+)"', c[1]).group(1)), c[0]),
)


def partlinks(numbers):
    if not numbers:
        return ""
    out = "".join(
        f'<a href="#teile" data-part="{n}" title="{names[n]}" aria-label="Teil {n} · {names[n]}"><b>{n}</b>{short[n]}</a>'
        for n in numbers
    )
    return f'<figcaption class="numbers">Teile {out}</figcaption>'


numbers = {p["id"]: f"{i:02d}" for i, p in enumerate(src.SEITEN, 1)}
titles = {p["id"]: p["titel"] or re.search(r'data-title="([^"]+)"', articles[p["von"] or p["id"]]).group(1) for p in src.SEITEN}
tools_on = {slug: [row for row in gear.WERKZEUG if slug in row[8]] for slug in numbers}
for row in gear.WERKZEUG:
    assert row[1] in gear.GRUPPEN and set(row[8]) <= set(numbers) and len(set(row[8])) == len(row[8]), row
# Jedes Symbol oben auf der Seite braucht sein Werkzeug in der Zeile darunter.
BEHIND = {
    "Aufmaß": ("W02",), "Schrauben": ("W04", "W05"), "Schneiden": ("W09", "W11"), "Löten": ("W13",),
    "Messen": ("W18",), "Oszilloskop": ("W19",), "Fühler": ("W25", "W26"), "Terminal": ("W33", "W34"), "microSD": ("W33",), "Foto": ("W34",),
}


def checked(html, slug):
    html = html.replace("<em>Kreuzschlitz</em>", "<em>Schrauben</em>")
    have = {row[0] for row in tools_on[slug]}
    for name in re.findall(r"<em>([^<]+)</em></span>", html):
        assert name not in BEHIND or have & set(BEHIND[name]), (slug, name)
    return html


def toollinks(slug):
    """Werkzeugzeile unter dem Bild."""
    if slug == "werkzeug" or not tools_on[slug]:
        return ""
    out = "".join(
        f'<a href="#werkzeug" data-part="{row[0]}" title="{row[3]}" aria-label="Werkzeug {row[3]}">{row[4]}</a>'
        for row in tools_on[slug]
    )
    return f'<div class="numbers need">Werkzeug {out}</div>'


def toolcard(number, group, symbol, name, short, note, amount, extra, where):
    links = " ".join(f'<a href="#{slug}" title="{titles[slug]}" aria-label="Seite {numbers[slug]} · {titles[slug]}">{numbers[slug]}</a>' for slug in sorted(where, key=numbers.get))
    return (
        f'<div class="part gear" id="teil-{number}"><input type="checkbox" id="teilcheck-{number}" aria-label="{name} vorhanden">'
        f'<svg viewBox="0 0 72 52" aria-hidden="true"><g stroke-width="2.1">{icons[symbol]}</g></svg><div><span class="cat">{number} · {group}</span>'
        f'<b>{name}</b><p>{note}</p><p class="where">Seite {links}</p></div><div class="qty">{amount}<small>{extra}</small></div></div>'
    )


def toollist():
    out = ""
    for group, text in gear.GRUPPEN.items():
        rows = [row for row in gear.WERKZEUG if row[1] == group]
        out += f'<h2 class="kit">{group}<small>{text}</small></h2><div class="parts">{"".join(toolcard(*row) for row in rows)}</div>'
    return f'<div id="toollist" data-title="Werkzeug">{out}</div>'


PRINTED = r"(?:(?:" + "|".join(sorted({row[2] for row in src.DRUCKTEILE}, key=len, reverse=True)) + r") )?(D\d\d)"
TERMS = re.compile(
    rf"(?<![\w-])(?:{PRINTED}|" + "|".join(f"(?P<t{i}>{t[0]})" for i, t in enumerate(src.BEGRIFFE)) + r")(?![\w-])"
)


def ref(number, text):
    return f'<a class="ref" href="#teile" data-part="{number}" title="{number} · {names[number]}">{text}</a>'


def linkify(html, listed):
    """Verweist Teile im Text auf die Teileliste: D-Nummern immer, Begriffe einmal je Seite."""
    seen, inside = set(), 0

    def found(m):
        if m.group(1):
            number = m.group(1)
        else:
            i = next(int(k[1:]) for k, v in m.groupdict().items() if v)
            _, number, only_listed = src.BEGRIFFE[i]
            known = m.group(0) in seen or (number[0] == "D" and number in seen)
            if known or (only_listed and number not in listed):
                return m.group(0)
        seen.update((number, m.group(0)))
        return ref(number, m.group(0))

    # Nur Aufgaben und Hinweise, nie in Links, Befehlen oder Bildern.
    out = []
    for part in re.split(r'(<label class="task">.*?</label>|<div class="note.*?</p></div>)', html, flags=re.S):
        if not part.startswith(("<label", '<div class="note')):
            out.append(part)
            continue
        for token in re.split(r"(<[^>]+>)", part):
            if token.startswith("<"):
                inside += len(re.findall(r"^<(?:a|code)\b", token)) - len(re.findall(r"^</(?:a|code)>", token))
            elif not inside:
                token = TERMS.sub(found, token)
            out.append(token)
    assert inside == 0
    return "".join(out)


def tasks(slug, points):
    return "\n".join(
        f'<label class="task"><input type="checkbox" id="{slug}-{"s" if slug in FILME else "c"}{i}"><span>{p}</span></label>'
        for i, p in enumerate(points)
    )


def shots(page, html):
    """Setzt an jede Aufgabe den Knopf zu ihrem Bild."""
    if not page["bilder"]:
        return html
    _, which = order(page)
    numbers = iter(which)
    assert html.count('<label class="task">') == len(which), (page["id"], html.count('<label class="task">'), len(which))
    return re.sub(
        r'(<label class="task">.*?)</label>',
        lambda m: f'{m.group(1)}<button type="button" class="shot">Bild {next(numbers) + 1}</button></label>',
        html, flags=re.S,
    )


# Bilder der laufenden App, siehe B-Druck.md
SCHIRME = [
    ("startseite", "Startseite"), ("folgen", "Folge wählen"), ("hoerspiel", "Hörspiel läuft"), ("einschlafen", "Gute Nacht"),
    ("rot", "Noch schlafen"), ("hinweis", "Zu früh getippt"), ("gruen", "Aufstehen"), ("einstellungen", "Einstellungen"),
    ("kopplung", "Eltern-App koppeln"), ("aus", "Display aus"),
]

LICHTER = [("aus", "Aus"), ("ruhig", "Ruhig"), ("puls", "Puls"), ("farben", "Farben"), ("lauf", "Lauf")]
FARBEN = [
    ("rot", "Rot", "#e5261a"), ("orange", "Orange", "#ff8a1f"), ("warm", "Warmweiß", "#ffd9a3"),
    ("gruen", "Grün", "#23c552"), ("blau", "Blau", "#2f62f0"), ("violett", "Violett", "#9a43e8"),
]


def viewer():
    """Umschalter und Bedienung des 3D-Modells auf der Titelseite."""
    group = lambda label, key, rows: f'<div class="set" role="group" aria-label="{label}">' + "".join(
        f'<button type="button" data-{key}="{k}" aria-pressed="false">{v}</button>' for k, v in rows) + "</div>"
    screens = "".join(
        f'<button type="button" data-screen="{k}" aria-pressed="false">{"<i></i>" if k == "aus" else "<img alt=" + chr(34) * 2 + ">"}{v}</button>'
        for k, v in SCHIRME
    )
    return (
        '<div class="m3d" hidden><div class="m3d-view"><canvas tabindex="0" role="img" aria-label="3D-Modell des Cassetto. '
        'Ziehen oder Pfeiltasten drehen, Plus und Minus zoomen."></canvas><div class="m3d-labels" hidden><svg aria-hidden="true"></svg></div>'
        '<button type="button" class="m3d-nr" aria-pressed="true" hidden>Nummern</button><div class="m3d-tools">'
        '<button type="button" class="sign m3d-out" aria-label="Herauszoomen">−</button><button type="button" class="sign m3d-in" aria-label="Hineinzoomen">+</button>'
        '<button type="button" class="sign m3d-reset" aria-label="Ansicht zurücksetzen">↺</button><button type="button" class="m3d-full">Vollbild</button></div>'
        '<div class="m3d-info" aria-live="polite"></div><div class="m3d-wait">Das Modell wird aufgebaut …</div></div><div class="m3d-controls">'
        '<div class="m3d-row"><b>Lage</b>' + group("Lage wählen", "pose", [("tag", "Am Tag"), ("nacht", "Zum Einschlafen"), ("kopf", "Auf dem Kopf")]) + "</div>"
        '<div class="m3d-row"><b>Aufbau</b><div class="mix">' + group("Aufbau wählen", "k", [("0", "Fertig"), ("28", "Deckel ab"), ("100", "Explosion")])
        + '<input class="m3d-k" type="range" min="0" max="100" value="0" aria-label="Wie weit das Modell zerlegt ist"></div></div>'
        '<div class="m3d-row"><b>Licht</b><div class="mix">' + group("Lichteffekt wählen", "licht", LICHTER)
        + '<div class="m3d-colors" role="group" aria-label="Lichtfarbe wählen">' + "".join(
            f'<button type="button" data-farbe="{k}" aria-pressed="false" aria-label="{v}" title="{v}" style="background:{c}"></button>' for k, v, c in FARBEN) + "</div></div></div>"
        f'<div class="m3d-row top"><b>Display</b><div class="m3d-screens" role="group" aria-label="Bild auf dem Display">{screens}</div></div></div></div>'
    )


def bundle():
    """Daten des 3D-Modells als ruhende Skripte, die Seite startet sie beim ersten Klick."""
    model = (here / "B-druck" / "modell.js").read_text(encoding="utf-8")
    head, body = model.split("window.cassettoDruck=", 1)
    data = json.loads(body.rstrip().rstrip(";"))
    points = json.loads((here / "B-druck" / "punkte.json").read_text(encoding="utf-8"))
    data = {k: data[k] for k in ("size", "front", "glass", "usv", "base", "leds")} | {"punkte": points, "meshes": [m for m in data["meshes"] if m[2] != "schnitt"]}
    shots = [
        {"id": k, "bild": "" if k == "aus" else "data:image/webp;base64," + base64.b64encode((here / "anleitung/bildschirme" / f"{k}.webp").read_bytes()).decode()}
        for k, _ in SCHIRME
    ]
    out = {
        "three": "/* " + (here / "three/LICENSE").read_text() + " */\n" + (here / "three/three-0.160.1.min.js").read_text(encoding="utf-8"),
        "netze": head + "window.cassettoDruck=" + json.dumps(data, separators=(",", ":")) + ";",
        "teile": (here / "anleitung/modell3d-teile.js").read_text(encoding="utf-8"),
        "ansicht": (here / "anleitung/modell3d.js").read_text(encoding="utf-8"),
        "film": (here / "anleitung/film3d.js").read_text(encoding="utf-8"),
        "schritte": (here / "anleitung/film3d-schritte.js").read_text(encoding="utf-8"),
        "schirme": json.dumps(shots, separators=(",", ":")),
    }
    assert not any("</script" in v.lower() or "<!--" in v for v in out.values())
    return '<dialog id="m3d-gross" aria-label="3D-Modell im Vollbild"></dialog>' + "".join(
        f'<script type="{"application/json" if k == "schirme" else "text/plain"}" id="m3d-{k}">{v}</script>\n' for k, v in out.items())


def notes(page, warnung_zuerst=False):
    out = [f'<div class="note"><p>{page["hinweis"]}</p></div>' if page["hinweis"] else "",
           f'<div class="note warning"><p>{page["warnung"]}</p></div>' if page["warnung"] else ""]
    return "".join(reversed(out) if warnung_zuerst else out)


def todo(page):
    """Sammelliste: Punkte mit eigener Kennung, gruppiert, mit Sprung zur Seite."""
    out = f'<p class="lead">{page["text"]}</p>'
    for group, text, rows in page["punkte"]:
        out += f'<section><h2 class="kit">{group}<small>{text}</small></h2>'
        for key, name, note, goal in rows:
            jump = f'<a class="goto" href="#{goal}" aria-label="Seite {numbers[goal]} · {titles[goal]}">Seite {numbers[goal]}</a>' if goal else ""
            task = linkify(f'<label class="task"><input type="checkbox" id="offen-{key}"><span><b>{name}</b><br>{note}</span></label>', ())
            out += task.replace("</label>", jump + "</label>")
        out += "</section>"
    return f'<div class="todo">{out}</div>'


def shell(page, num, title, kind, tools, body, cover=False):
    badge = f'<b class="{"halt" if kind in ("Pflicht", "Stopp") else ""}">{kind}</b>' if kind else ""
    klass = ' class="cover"' if cover else ""
    return (
        f'<article tabindex="-1" id="{page["id"]}" data-num="{num}" data-group="{page["gruppe"]}" '
        f'data-title="{title}" data-kind="{kind}"{klass} hidden>\n<div class="bar"><span class="eyebrow">'
        f'{page["gruppe"]}{badge}</span><span class="sticker">C &nbsp;·&nbsp; {num}</span></div>'
        f'<div class="title"><div class="heading"><span class="folio">{num}</span><h1>{title}</h1></div>'
        f'<div class="tools">{tools}</div></div>{body}</article>'
    )


def fresh(page, num):
    slug, title = page["id"], page["titel"]
    tools = "".join(
        f'<span class="tool"><svg viewBox="0 0 72 52" aria-hidden="true"><g stroke-width="2.1">'
        f"{icons[w]}</g></svg><em>{w}</em></span>"
        for w in page["werkzeug"]
    )
    if slug == "teile":
        total = sum(v for k, v in sums.items() if k != "Optional")
        rows = [("Alle", f"{euro(total)} + Druck, Schrauben, Sonderteile")]
        sums["Druckteile"] = 0
        rows += [(k, {"Optional": "Extras nach Bedarf", "Gehäuse": euro(sums[k]) + " + Druck, Schrauben",
                      "Druckteile": "13 Teile + Teststück", "Akku": euro(sums[k]) + " + Sonderteile"}.get(k, euro(sums[k]))) for k in ORDER]
        buttons = "".join(
            f'<button class="filter" data-cat="{k}" data-price="{v}">{k}</button>' for k, v in rows
        )
        body = (
            f'<div id="partlist" data-title="Teile"><div class="group" role="group" aria-label="Teile filtern">{buttons}<span class="price" '
            f'id="subtotal"></span></div><div class="parts">{chr(10).join(c for _, c in cards)}</div>'
            '<div class="note"><p>Preise je Zeile für ganze Packungen: Grundgerät, Elektronik und Optional vom '
            "13.12.2026, Akku und Gehäuse vom 21.12.2026. Versand und Werkzeug kommen hinzu. Hast du das erste "
            "Gerät schon gebaut, kannst du Pi, Display, Audio-HAT, Speicherkarte und Elektronik weiterverwenden."
            '</p></div><div class="note warning"><p>Schutzschaltung noch nicht bestellen, ihre Auslegung folgt nach der Messung. Für beide Winkelstecker '
            "vor der Bestellung einen Nachweis für 3 A verlangen.</p></div></div>"
        )
        return shell(page, num, title, page["art"], tools, body)
    if slug == "offen":
        return shell(page, num, title, "", tools, todo(page))
    if slug == "werkzeug":
        return shell(page, num, title, page["art"], tools, toollist() + notes(page))
    if slug == "start":
        cover = figure(page["bild"], title, viewer()).replace(
            "<figure>",
            '<figure><div class="m3d-switch" role="group" aria-label="Darstellung"><button type="button" data-view="zeichnung" aria-pressed="true">Zeichnung</button>'
            '<button type="button" data-view="modell" aria-pressed="false">3D-Modell</button></div>', 1)
        body = (
            f'<div class="layout">{cover}<div class="actions"><h2 class="hero">Cassetto'
            f'</h2><p class="lead">{page["text"]}</p>{notes(page, True)}<div class="coverlinks">'
            '<a href="#offen">Offene Punkte ↗</a><a href="#teile">Teile prüfen ↗</a><a href="#werkzeug">Werkzeug prüfen ↗</a><a href="#sicherheit">Zuerst lesen: Sicherheit ↗</a>'
            '<a href="../bauanleitung/index.html">Originalgehäuse ohne Akku ↗</a></div></div></div>'
        )
        return shell(page, num, title, "", tools, body, True)
    below = partlinks(page["teile"]) + toollinks(slug)
    drawing = stage(page, below) if page["bilder"] else figure(page["bild"], title, below)
    body = (
        f'<div class="layout">{drawing}<div class="actions">'
        f'{tasks(slug, page["punkte"])}\n{page["befehl"] or ""}{notes(page)}</div></div>'
    )
    body = shots(page, linkify(body, page["teile"]))
    return shell(page, num, title, page["art"], tools, body)


def carried(page, num):
    html = articles[page["von"] or page["id"]]
    for before, after in page["tausch"]:
        assert html.count(before) == 1, (page["id"], html.count(before), before)
        html = html.replace(before, after)
    title = page["titel"] or re.search(r'data-title="([^"]+)"', html).group(1)
    kind = page["art"] if page["art"] is not None else re.search(r'data-kind="([^"]*)"', html).group(1)
    tools = one(r'<div class="tools">(.*?)</div></div><div class="layout">', html)
    body = html[html.index('<div class="layout">') : html.rindex("</article>")]
    listed = page["teile"] or re.findall(r'data-part="(\d+)"', html)
    body = re.sub(r'<figcaption class="numbers">.*?</figcaption>', "", body, flags=re.S)
    below = partlinks(listed) + toollinks(page["id"])
    body = body.replace("</figure>", below + "</figure>", 1)
    if page["bilder"]:
        body = re.sub(r"<figure>.*?</figure>", lambda m: stage(page, below), body, count=1, flags=re.S)
    # Schwarze Kreise mit Teilenummer im Bild
    body = re.sub(
        r'<circle [^>]*r="19" fill="#111" ?/><text [^>]*>(\d\d)</text>',
        lambda m: f'<a href="#teile" data-part="{m.group(1)}" tabindex="-1">{m.group(0)}</a>', body,
    )
    if page["bild"]:
        body = re.sub(r"<figure>.*?</figure>", lambda m: figure(page["bild"], title, below), body, count=1, flags=re.S)
    if page["punkte"]:
        start = body.index('<label class="task">')
        end = body.rindex("</label>") + len("</label>")
        body = body[:start] + tasks(page["id"], page["punkte"]) + body[end:]
    if page["dazu"]:
        end = body.rindex("</label>") + len("</label>")
        extra = tasks(page["id"], page["dazu"]).replace("-c", "-d")
        body = body[:end] + "\n" + extra + body[end:]
    if page["hinweis"] or page["warnung"]:
        assert body.count('<div class="note') == 1, page["id"]
        body = re.sub(r'<div class="note.*?</p></div>', lambda m: notes(page), body, count=1, flags=re.S)
    return shell(page, num, title, kind, tools, shots(page, linkify(body, listed)))


pages = [
    checked((fresh if p["quelle"] == "neu" else carried)(p, numbers[p["id"]]), p["id"]) for p in src.SEITEN
]
page = old[: old.index('<article tabindex="-1" id="start"')] + "\n".join(pages) + "\n" + old[old.index("</main>") :]


def swap(before, after):
    global page
    assert page.count(before) == 1, (page.count(before), before)
    page = page.replace(before, after)


swap("<title>Cassetto · Bauanleitung</title>", "<title>Cassetto · Bauanleitung mit Akku</title>")
swap('<a class="long" href="#budget">Strombudget</a>', '<a class="long" href="#strom">Stromweg</a>')
swap(
    '<a href="#teile">Teile</a>',
    '<a href="#teile" data-list="partlist" aria-haspopup="dialog">Teile</a><a href="#werkzeug" data-list="toollist" aria-haspopup="dialog">Werkzeug</a>',
)
swap(
    "Dieser Browser speichert Häkchen nur bis zum Schließen der Seite.</div>",
    "Diese Ansicht merkt sich Häkchen und Seite nur bis zum Schließen. In Safari oder Chrome geöffnet bleiben sie erhalten.</div>"
    '<div id="return" class="frame" hidden><button></button></div>',
)
swap(
    '<dialog id="contents"',
    '<dialog id="drawer" aria-labelledby="drawer-title"><div class="toc-head"><h2 id="drawer-title">Teile</h2>'
    '<button id="drawer-close" aria-label="Liste schließen">×</button></div><div id="drawer-list"></div></dialog>\n'
    '<dialog id="contents"',
)
swap("</style></head>", src.STIL + (here / "anleitung/modell3d.css").read_text(encoding="utf-8") + (here / "anleitung/film3d.css").read_text(encoding="utf-8") + "</style></head>")
block = page[page.index("document.querySelectorAll('[data-part]')") : page.index("show(location.hash.slice(1)||state.last,false);")]
assert block.count("addEventListener") == 1 and len(block) < 900
swap(block, src.SKRIPT + (here / "anleitung/modell3d-seite.js").read_text(encoding="utf-8") + (here / "anleitung/film3d-seite.js").read_text(encoding="utf-8"))
swap("return [...p.querySelectorAll('input')]", "return [...p.querySelectorAll('input[type=checkbox]')]")
swap("<script>'use strict';", bundle() + "<script>'use strict';")
swap("if(dialog.open||e.altKey", "if(dialog.open||drawer.open||e.altKey")
swap("document.querySelectorAll('.part').forEach", "document.querySelectorAll('#partlist .part').forEach")
swap("const store='cassetto.aufbau.original.v2';", "const store='cassetto.aufbau.akku.v1';")
swap(
    '<a href="../hardware-umbau.html">Zum Hardwareplan</a></noscript>',
    '<a href="../gehaeuse-b.html">Zum Gehäuse</a></noscript>',
)
page = re.sub(
    r'<div class="end">.*?</div></dialog>',
    '<div class="end">Die Häkchen liegen nur in diesem Browser. Gehäuse B nach Mello von Emiel Janson, CC BY-NC-SA. '
    "Zeichnungen aus dem CAD-Modell berechnet, Elektronik vereinfacht. Entwurf vom 21.12.2026."
    '<a href="../gehaeuse-b.html">Modell und Druckdaten ↗</a><a href="../bauanleitung/index.html">Originalgehäuse '
    'ohne Akku ↗</a><a href="../hardware-umbau.html">Hardwareplan und Quellen ↗</a></div></dialog>',
    page,
    flags=re.S,
)
# Vorläufige Seiten zählen am Ende wie offene Pflichtpunkte.
swap("['Pflicht','Stopp'].includes(p.dataset.kind)", "['Pflicht','Stopp','Vorläufig'].includes(p.dataset.kind)")
# Die alten Gehäusezeichnungen werden nicht mehr gebraucht.
for name in ("grille-row", "perforation", "shell-open", "glass", "shell-closed", "shell"):
    if f'href="#{name}"' not in page[page.index("</defs>") :]:
        start = page.index(f'<g id="{name}">')
        depth, pos = 0, start
        for m in re.finditer(r"<g\b|</g>", page[start:]):
            depth += 1 if m.group(0) == "<g" else -1
            if depth == 0:
                pos = start + m.end()
                break
        page = page[:start] + page[pos:]

# Andere Dokumente öffnen daneben, die Anleitung bleibt stehen.
page = page.replace('<a href="../', '<a target="_blank" rel="noopener" href="../')
ids = re.findall(r' id="([^"]+)"', page)
assert len(ids) == len(set(ids)), [i for i in ids if ids.count(i) > 1]
for ref in re.findall(r'href="#([^"]+)"', page) + ["teil-" + n for n in re.findall(r'data-part="(\w+)"', page)]:
    assert ref in ids, ref
assert "{{" not in page and "shell-" not in page.replace("shell-session", "")
target.parent.mkdir(exist_ok=True)
target.write_text(page, encoding="utf-8")
print(len(pages), "Seiten →", target, target.stat().st_size, "Bytes")
print({k: round(v, 2) for k, v in sums.items()})
