"""Werkzeugliste für das Originalgehäuse. Einträge und Symbole kommen aus ../werkzeug.py, hier stehen die Seiten dazu.

Seiten der Erweiterung sind eigens aufgeführt: Was nur dort vorkommt, trägt den Zusatz „Erweiterung“.
"""

import importlib.util
from pathlib import Path

_spec = importlib.util.spec_from_file_location("werkzeug_akku", Path(__file__).resolve().parents[1] / "werkzeug.py")
_akku = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_akku)
_alt = {row[0]: row for row in _akku.WERKZEUG}

GRUPPEN = {
    "Mechanik": "Drucken, schrauben, schneiden und kleben.",
    "Löten": "Stromkabel bauen, später den Steckadapter.",
    "Messen": "Multimeter und USB-C-Messgerät reichen für das Grundgerät.",
    "Hilfsmittel": "Schützen, ablegen und markieren.",
    "Computer": "Einrichten, testen und bedienen.",
}
PI = ("sd", "installation", "spotify", "tonprobe", "leistung", "fehler")
LOETEN = ("adapter", "j1", "sensor", "chip", "zweig", "licht", "loeten")
TESTS = ("bus", "lage", "klima", "rtc", "ledtest", "gesamt", "lichtapp")


def _zeile(nummer, seiten, weiter=(), hinweis=None, zusatz=None, name=None, kurz=None):
    """Zeile aus der Akku-Liste mit eigenen Seiten."""
    row = list(_alt[nummer])
    if name:
        row[3], row[4] = name, kurz or name
    if hinweis:
        row[5] = hinweis
    row[7] = zusatz if zusatz is not None else "" if seiten else "Erweiterung"
    return (*row[:8], tuple(seiten) + tuple(weiter))


WERKZEUG = [
    _zeile("W01", ("druck",), hinweis="Bett ab 170 × 115 mm, Höhe ab 90 mm, Düse 0,4 mm"),
    _zeile("W02", ("druck", "profil"), ("einbauraum", "platz"), hinweis="Für Schale und Bohrung, später für Platz und Lochabstände"),
    _zeile("W04", ("pi", "anschluss"), hinweis="Kreuzschlitz PH0 und PH1 für den Pi, Schlitz 2,5 mm für die grüne Klemme"),
    _zeile("W08", ("druck",), name="Kleine Zange und Feile", kurz="Zange, Feile", hinweis="Zum Entfernen der Stützen und für die Gitterlöcher"),
    _zeile("W09", ("stromkabel", "ton"), LOETEN[:-1], hinweis="Für Kabel und Litzen"),
    _zeile("W10", ("stromkabel", "ton"), LOETEN[:-1], hinweis="Für die dünnen Adern von Display, Buchse und Lautsprecher"),
    _zeile("W11", (), ("licht",), hinweis="Zum Trennen des LED-Streifens"),
    ("W36", "Mechanik", "heisskleber", "Heißklebepistole", "Heißkleber", "Für Buchse und Lautsprecherbox", "1×", "", ("rueckwand", "ton")),
    _zeile("W13", ("stromkabel",), LOETEN),
    _zeile("W15", ("stromkabel",), LOETEN),
    _zeile("W16", ("stromkabel",), ("sensor", "zweig", "licht"), hinweis="Ein Feuerzeug geht auch, mit Abstand und nie am Gehäuse"),
    _zeile("W17", (), ("sensor", "chip", "loeten")),
    _zeile("W18", ("quelle", "stromkabel"), ("budget", "adapter", "pins", "j1", "sensor", "chip", "zweig", "licht", "loeten", "bus", "ledtest", "gesamt"), hinweis="Gleichspannung und Durchgang"),
    ("W37", "Messen", "messgeraet", "USB-C-Messgerät", "USB-C-Messgerät", "Kleines Zwischenstück mit Anzeige für Volt und Ampere", "1×", "", ("power", "leistung", "gesamt")),
    _zeile("W22", ("quelle",), zusatz="wenn vorhanden", hinweis="An 5 V bis 1,9 A einstellbar. Ohne sie misst du später am fertigen Gerät"),
    _zeile("W19", (), ("budget", "sensor", "ledtest", "gesamt"), hinweis="Zeigt kurze Impulse und Spannungseinbrüche. Zum Beispiel aus einem Makerspace"),
    _zeile("W20", (), ("ledtest", "gesamt"), hinweis="Für das Oszilloskop, bis mindestens 3 A. Immer nur eine Ader umfassen"),
    _zeile("W21", (), ("loeten",), hinweis="5 V mit einstellbarer Strombegrenzung"),
    _zeile("W26", (), ("klima",)),
    _zeile("W27", ("druck", "stromkabel"), LOETEN, hinweis="Beim Entfernen der Stützen, Schneiden und Löten"),
    _zeile("W29", ("dsi", "pi", "hat", "anschluss", "schliessen"), hinweis="Schützt das Glas, solange es unten liegt"),
    _zeile("W30", ("quelle", "stromkabel"), ("adapter", "j1"), hinweis="Zum Isolieren blanker Enden und zum Markieren"),
    _zeile("W31", ("sicherheit",), hinweis="Kindersicher, für Schrauben, Buchsen und Knopfzelle"),
    _zeile("W33", PI, TESTS),
    _zeile("W34", ("kontrolle", "pair", "spotify", "schliessen", "fertig", "leistung"), ("lichtapp",)),
    _zeile("W35", ("sd", "installation", "spotify", "pair"), hinweis="Heim-WLAN und Spotify Premium"),
]

W = 'fill="white"'
SYMBOLE = _akku.SYMBOLE | {
    "heisskleber": f'<path d="M14 12H52L60 18V24H34L30 46H16L20 24H14Z" {W}/><path d="M60 19H67V23H60Z" {W}/><path d="M4 15H14V21H4Z" {W}/><path d="M33 24Q42 26 40 33H32" /><path d="M66 30q-3 5 0 7q3-2 0-7Z" fill="#111"/>',
    "messgeraet": f'<rect x="16" y="10" width="40" height="32" rx="5" {W}/><path d="M22 16H50V30H22Z" {W}/><text x="36" y="27" font-family="Arial, Helvetica, sans-serif" font-weight="700" font-size="10" text-anchor="middle" stroke="none" fill="#111">1,4 A</text>'
                  f'<rect x="4" y="21" width="12" height="10" rx="4" {W}/><path d="M56 21H68V31H56Z" {W}/><path d="M29 36h14" />',
}
