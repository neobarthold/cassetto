"""Werkzeugliste für das Nachtlicht. Einträge und Symbole kommen aus ../../gehaeuse-v2/anleitung/werkzeug.py, hier stehen die Seiten dazu."""

import importlib.util
import re
from pathlib import Path

_quelle = Path(__file__).resolve().parents[2] / "gehaeuse-v2" / "anleitung"
_spec = importlib.util.spec_from_file_location("werkzeug_akku", _quelle / "werkzeug.py")
_akku = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_akku)
_alt = {row[0]: row for row in _akku.WERKZEUG}

GRUPPEN = {
    "Mechanik": "Drucken, schrauben, schneiden und kleben.",
    "Löten": "Muttern einschmelzen, Streifen und Litzen anlöten.",
    "Messen": "Messschieber und Multimeter brauchst du auf jeden Fall.",
    "Hilfsmittel": "Schützen, ablegen und markieren.",
    "Computer": "Testprogramm aufspielen und bedienen.",
}
LOETEN = ("streifen", "treiber", "kabel", "tisch")


def _zeile(nummer, seiten, hinweis=None, zusatz="", gruppe=None, menge=None, name=None):
    """Zeile aus der Akku-Liste mit eigenen Seiten."""
    row = list(_alt[nummer])
    row[1], row[5], row[6], row[7] = gruppe or row[1], hinweis or row[5], menge or row[6], zusatz
    row[3:5] = [name, name] if name else row[3:5]
    return (*row[:8], tuple(seiten))


WERKZEUG = [
    # Nummer, Gruppe, Symbol, Name, Kurzname, Hinweis, Menge, Zusatz, Seiten
    _zeile("W01", ("passprobe", "kuppe", "drucken"), "Bett ab 110 × 110 mm, Höhe ab 80 mm, Düse 0,4 mm"),
    _zeile("W02", ("netzteil", "werte", "treiber", "leds"), "Mit Tiefenmaß, auf 0,1 mm genau. An der Steckdose nur außen am Kunststoff", gruppe="Messen"),
    ("W03", "Messen", "lineal", "Lineal aus Kunststoff", "Lineal", "Mindestens 15 cm. An der Steckdose kommt kein Metall in die Nähe der Löcher", "1×", "", ("steckdose",)),
    _zeile("W04", ("passprobe", "muttern", "licht", "fall", "boden", "haube", "wechseln"), "Innensechskant 2 mm für die Senkschrauben und 1,5 mm für den Gewindestift. Der Schlüssel mit 1,5 mm ist dünner als 2 mm und passt durch das Loch in der Haube"),
    _zeile("W08", ("passprobe", "drucken", "treiber"), "Für Fäden und Kanten, auch an der Lochrasterplatine"),
    _zeile("W09", LOETEN, "Für Litzen, Drähte und das USB-Kabel"),
    _zeile("W10", ("treiber", "kabel", "tisch"), "Für Litzen mit 0,14 und 0,25 mm² und die dünnen Adern des USB-Kabels"),
    _zeile("W11", ("streifen", "treiber", "boden", "stecker"), "Cutter für die Lochrasterplatine, Schere für Streifen, Schaum und Klebeband"),
    _zeile("W13", ("passprobe", "muttern", *LOETEN)),
    _zeile("W14", ("passprobe", "muttern"), "Muss zur Lötstation passen. Zur Not geht eine alte, saubere Spitze"),
    _zeile("W15", LOETEN),
    _zeile("W16", ("kabel",), "Ein Feuerzeug geht auch, mit Abstand und nie am gedruckten Teil"),
    _zeile("W17", ("treiber", "tisch", "kontrolle")),
    _zeile("W18", ("treiber", "kabel", "tisch", "erststrom", "strom", "fall", "fehler"), "Durchgang, Diodentest, Widerstand und Gleichspannung, dazu zwei Messklemmen"),
    _zeile("W21", ("kabel", "erststrom", "strom", "licht", "fall", "fehler"), "5,0 V, Grenze zwischen 0,1 und 0,7 A einstellbar", "leihen"),
    ("W38", "Messen", "usbbuchse", "USB-A-Buchse mit Schraubklemmen", "USB-Buchse", "Verbindet das Labornetzteil mit dem Stecker der Lampe. Plus und Minus stehen darauf, trotzdem nachmessen", "1×", "", ("kabel", "erststrom", "strom", "licht", "fall")),
    ("W39", "Messen", "usbverl", "USB-A-Verlängerung", "USB-Verlängerung", "Für 5 V durch die leere Hülse, solange das Netzteil nicht eingebaut ist", "1×", "", ("licht", "fall")),
    _zeile("W25", ("waerme",), "Dünne Fühler, isoliert: einer am Netzteil, einer außen an der Haube, einer für die Zimmerluft", "leihen", menge="3×"),
    ("W40", "Messen", "waage", "Küchenwaage", "Waage", "Für die Attrappe im Falltest", "1×", "", ("fall",)),
    _zeile("W27", ("drucken", "muttern", *LOETEN, "erststrom", "fall")),
    _zeile("W30", ("streifen", "treiber", "kabel", "waerme"), "Polyimidband für blanke Stellen und Fühler, Stift zum Beschriften"),
    _zeile("W31", ("sicherheit",), "Kindersicher, für Schrauben, Muttern und Gewindestift"),
    _zeile("W33", ("werte", "programm"), "Mac, Windows oder Linux. Dazu ein USB-C-Kabel, das auch Daten überträgt", name="Computer"),
    _zeile("W34", ("kuppe", "erststrom", "strom", "kontrolle", "einschalten", "licht", "waerme"), "Für die Testseite der Lampe, als Licht und für Fotos"),
]

W = 'fill="white"'
_text = lambda x, y, s, wort: f'<text x="{x}" y="{y}" font-family="Arial, Helvetica, sans-serif" font-weight="700" font-size="{s}" text-anchor="middle" stroke="none" fill="#111">{wort}</text>'
_grund = (_quelle / "grundlage.html").read_text(encoding="utf-8")


def _teil(nummer):
    """Symbol eines Bauteils aus der ersten Anleitung."""
    return re.search(rf'<div class="part"[^>]*id="teil-{nummer}".*?<svg[^>]*>(.*?)</svg>', _grund, re.S).group(1)


SYMBOLE = _akku.SYMBOLE | {
    "streifen": _teil("09"), "kondensator": _teil("11"), "elko": _teil("12"), "widerstand": _teil("13"), "lochraster": _teil("15"), "schrumpf": _teil("22"),
    "lineal": f'<rect x="4" y="16" width="64" height="20" rx="2" {W}/><path d="M12 16v9M20 16v6M28 16v9M36 16v6M44 16v9M52 16v6M60 16v9" />',
    "usbbuchse": f'<rect x="26" y="10" width="40" height="32" rx="4" {W}/><rect x="42" y="17" width="24" height="18" rx="2" {W}/><path d="M46 26H62" stroke-width="5"/><circle cx="34" cy="19" r="4" {W}/><circle cx="34" cy="33" r="4" {W}/><path d="M4 19H30M4 33H30" />',
    "usbverl": f'<path d="M4 16H18V36H4Z" {W}/><path d="M8 22h5M8 30h5" /><path d="M18 26Q28 6 38 26T54 26" stroke-width="5"/><path d="M52 14H68V38H52Z" {W}/><path d="M60 19V33" stroke-width="5"/>',
    "waage": f'<path d="M8 12H64L58 20H14Z" {W}/><path d="M12 20H60V46H12Z" {W}/><rect x="22" y="27" width="28" height="12" rx="2" {W}/>' + _text(36, 37, 10, "86 g"),
    "stecknetzteil": f'<path d="M22 12H58Q62 12 62 16V44Q62 48 58 48H22Z" {W}/><path d="M12 18H22V38H12Z" {W}/><path d="M2 22H12M2 34H12" stroke-width="4"/><rect x="54" y="20" width="8" height="14" fill="#111" stroke="none"/><path d="M30 20H46V32H30Z" {W}/>',
    "xiao": f'<rect x="14" y="8" width="46" height="38" rx="4" {W}/><rect x="24" y="16" width="24" height="22" rx="2" fill="url(#hatch)"/><rect x="4" y="19" width="14" height="16" rx="5" {W}/>'
            + "".join(f'<circle cx="{20 + i * 6}" cy="{y}" r="1.6" fill="#111" stroke="none"/>' for i in range(7) for y in (12, 42)),
    "winkelusb": f'<path d="M6 8H34V22H6Z" {W}/><path d="M10 12h6M10 18h6" /><path d="M34 4H54V26H34Z" {W}/><path d="M44 26V34Q44 44 54 44H68" stroke-width="6"/>',
    "litze": '<path d="M4 14Q24 2 36 14T68 14" stroke-width="5"/><path d="M4 28Q24 16 36 28T68 28" stroke-width="5"/><path d="M4 42Q24 30 36 42T68 42" stroke-width="5"/>',
    "dip": f'<rect x="12" y="14" width="48" height="24" rx="2" {W}/><path d="M12 21q6 5 0 10" /><path d="M17 14V6M25 14V6M33 14V6M41 14V6M49 14V6M56 14V6M17 38V46M25 38V46M33 38V46M41 38V46M49 38V46M56 38V46" stroke-width="3"/>',
    "diode": f'<path d="M2 26H16M56 26H70" /><rect x="16" y="16" width="40" height="20" rx="3" {W}/><path d="M47 16V36" stroke-width="6"/>',
    "ntc": f'<circle cx="16" cy="26" r="10" {W}/><path d="M24 21H68M24 31H68" />' + _text(16, 31, 13, "ϑ"),
    "gewindestift": f'<path d="M14 15H54L62 22V30L54 37H14Z" {W}/><path d="M22 15l-5 22M30 15l-5 22M38 15l-5 22M46 15l-5 22M54 15l-5 22" /><path d="M6 26H14" stroke-width="5"/>',
    "filament": f'<circle cx="34" cy="26" r="22" {W}/><circle cx="34" cy="26" r="15" fill="url(#hatch)"/><circle cx="34" cy="26" r="6" {W}/><path d="M34 48H60Q68 48 68 40" />',
}
