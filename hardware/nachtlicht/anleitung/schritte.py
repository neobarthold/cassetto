"""Inhalt der Bauanleitung für das Nachtlicht. `anleitung_buendeln.py nachtlicht` macht daraus die Seite.

Aufbau wie in ../../gehaeuse-v2/anleitung/schritte.py, alle Seiten sind eigene. Zeichnungen stehen in zeichnungen.py.
EIGENE sind Seiten mit Bedienung statt Aufgaben: Ausprobieren, Messwerte und Fehlersuche.
Zu den Seiten mit Film gibt es je Aufgabe ein Standbild in bilder/, siehe original/standbilder.cjs.
"""

import base64
import importlib.util
import json
from pathlib import Path

hier = Path(__file__).resolve().parent
_spec = importlib.util.spec_from_file_location("zeichnungen", hier / "zeichnungen.py")
Z = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(Z)
gemeinsam = Z.gemeinsam
neu, t, _befehl = gemeinsam.neu, gemeinsam.t, gemeinsam._befehl
STIL, SKRIPT = gemeinsam.STIL, gemeinsam.SKRIPT

DRUCK = "../../hardware/nachtlicht/druck/"
extern = lambda href, text: f'<a target="_blank" rel="noopener noreferrer" href="{href}">{text}</a>'
PROJEKT = extern("https://github.com/neobarthold/cassetto/archive/refs/heads/main.zip", "Cassetto-Projekt als ZIP")
datei = lambda name: f'<a href="{DRUCK}{name}.3mf" download>{name}.3mf</a>'


def lampenfilm(text):
    """Filmtechnik aus ../../gehaeuse-v2/anleitung/film3d.js ohne die Teile des Cassetto."""
    def ersetze(von, bis, neu):
        nonlocal text
        assert text.count(von) == 1 and text.count(bis) == 1, (text.count(von), von, text.count(bis), bis)
        a, b = text.index(von), text.index(bis)
        assert a < b, (von, bis)
        text = text[:a] + neu + text[b:]

    ersetze("  // Viele kleine Netze eines Bauteils", "  // ---------------------------------------------------------------- Zusätzliche Körper", "")
    ersetze("  const AUS = [0, Math.SQRT1_2", "  const point = (g, p, axis)", "")
    ersetze("  const seatOn = (object, x, y)", "  // Werkzeug: Spitze im Ursprung", "  const plus = [0, 0, 1];\n  window.nachtlichtKoerper({T, vec, add, mul, shape, plain, rod, slab, wire, ring, screwset});\n")
    ersetze("  if (AKKU) {\n  for (let n = 1; n <= 6; n++) {", "  // ---------------------------------------------------------------- Bewegen", "")
    ersetze("    P, AUS, EIN, QUER, INNEN, add,", " mul, ease, part, between, parts,", "    P, add,")
    ersetze("  if (!AKKU) window.cassettoKoerper(", "  return {\n    canvas, parts, filme,", "  const filme = window.cassettoFilme(P, {add, mul, ease, part, T, mitte: name => parts[name].center.toArray()});\n")
    return text


def _bild(name):
    file = hier / "bilder" / f"{name}.webp"
    return f"data:image/webp;base64,{base64.b64encode(file.read_bytes()).decode()}" if file.exists() else ""


def film(slug, *texte):
    """Standbilder zu einem Film, eins je Aufgabe."""
    return [
        (f'<image width="640" height="410" href="{_bild(f"{slug}-{n}")}"/>' if _bild(f"{slug}-{n}") else t(320, 205, f"Bild {n}", 30), text)
        for n, text in enumerate(texte, 1)
    ]


# ---------------------------------------------------------------- Teile

TEILE_NEU = [
    ("01", "Strom", "stecknetzteil", "Netzteil Mean Well NGE12E05-USB", "5 V, 2,4 A, USB-A nach vorn, Eurostecker. Nur genau dieses Modell passt in den Träger", "1×", 10.80, "https://www.reichelt.com/de/en/shop/product/usb_charger_12_w_5_v_usb-a_euro_plug-386108"),
    ("07", "Strom", "winkelusb", "USB-Kabel mit Winkelstecker", "USB-A, nach links abgewinkelt, 30 cm. Der Stecker steht höchstens 15,5 mm vor. Du brauchst nur ihn und 4,5 cm Kabel", "1×", 5.45, "https://partsdata.de/USB-Kabel-Stecker-A-abgewinkelt-LINKS-30cm/CU-AL-03-BK"),
    ("13", "Strom", "sicherung", "Schmelzsicherung 750 mA flink", "Axial mit Drahtenden, 125 V, höchstens 7,2 × 2,8 mm. Genauso gut ist die superflinke Littelfuse 0251.750. Eine als Ersatz", "2×", 0.68, "https://www.smdv.de/products/59297/ESKA-823616-Picofuse-Kleinstsicherung-axial-bedrahtet-rund-750mA-125V-Flink-F-1St..html"),
    ("15", "Strom", "diode", "Schottky-Diode 1N5817", "Lässt keinen Strom vom Computer zu den LEDs", "1×", 0.05, "https://www.reichelt.com/de/en/shop/product/schottky_diode_do41_20_v_1_a-41848"),
    ("02", "Elektronik", "xiao", "Seeed XIAO ESP32-C6", "Funkplatine, 21 × 17,8 mm. Ohne angelötete Stiftleisten kaufen", "1×", 8.50, "https://www.berrybase.de/en/seeed-xiao-esp32-c6-wi-fi-6-ble-5.0-zigbee-thread-512kb-sram-4mb-flash-uart-spi-risc-v"),
    ("03", "Elektronik", "streifen", "LED-Streifen SK9822, 144 je Meter", "25 LEDs, ohne Silikonhülle, höchstens 12 mm breit. Ein Meter reicht für fünf Lampen", "17,4 cm", 27.50, "https://www.amazon.de/dp/B0BYS2QPK2"),
    ("04", "Elektronik", "dip", "Treiber SN74AHCT125N", "Gehäuse DIP-14. Macht aus 3,3 V ein Signal mit 5 V", "1 aus 10", 8.99, "https://www.amazon.de/dp/B0H8NWSP87"),
    ("05", "Elektronik", "kondensator", "Kondensator 100 nF", "Keramik, 2,54 mm Rastermaß", "1×", 0.05, "https://www.berrybase.de/keramikkondensator-100nf-50v-10-tht-2-54mm"),
    ("06", "Elektronik", "elko", "Elko 470 µF, 10 V", "Höchstens Ø 8 × 12 mm. Der Elko aus dem Cassetto ist zu dick", "1×", 0.30, "https://www.reichelt.com/de/en/shop/product/e-cap_radial_470_uf_10_v_105_c_low_esr-200288"),
    ("08", "Elektronik", "widerstand", "Widerstand 10 kΩ", "1 %. Zwei am Treiber, einer am Fühler", "3×", 0.30, "https://www.berrybase.de/metallschichtwiderstand-10-0-kohm-1-4w-1-0207-axial-durchsteckmontage"),
    ("09", "Elektronik", "widerstand", "Widerstand 100 Ω", "In den zwei Signalen zu den LEDs", "2×", 0.10, "https://www.berrybase.de/metallschichtwiderstand-100-0-ohm-1-4w-1-0207-axial-durchsteckmontage"),
    ("14", "Elektronik", "ntc", "Temperaturfühler NTC 10 kΩ", "B-Wert 3950 bis 3977, Perle höchstens Ø 3,5 mm", "1×", 0.39, "https://www.reichelt.com/de/en/shop/product/ntc_resistor_0_5_w_10_kohm-13553"),
    ("16", "Elektronik", "lochraster", "Lochrasterplatine 3 × 7 cm", "2,54 mm Raster. Zugeschnitten auf 10 × 5 Löcher", "1 aus 10", 3.30, "https://www.berrybase.de/lochrasterplatine-doppelseitig-3x7cm-10-stueck"),
    ("10", "Elektronik", "litze", "Litze 0,14 mm²", "Für Signale, je 10 m in Gelb, Blau und Grün", "je 40 cm", 4.50, "https://www.berrybase.de/kupferlitze-isoliert-1x0-14mm-10m"),
    ("17", "Elektronik", "litze", "Litze 0,25 mm²", "Für 5 V und Masse, je 10 m in Rot und Schwarz", "je 50 cm", 7.38, "https://leds-and-more.de/10-Meter-Kabel-Litze-flexibel-Schwarz-025-mm-Ring"),
    ("19", "Elektronik", "schrumpf", "Schrumpfschlauch", "Sortiment, du brauchst Ø 1,5 bis 6 mm", "Rest", 2.20, "https://www.berrybase.de/en/heat-shrink-tubing-set-100-pieces-black"),
    ("11", "Mechanik", "schraube", "Senkschraube M3 × 8", "Innensechskant 2 mm, Edelstahl. Packung mit 100", "4×", 1.24, "https://www.schraubenhandel24.de/schrauben/gewindeschrauben/senkschrauben/iso-10642/iso-10642-senkschrauben-isk-edelstahl-a2/iso-10642-senkschrauben-edelstahl-a2-m3x8-100st"),
    ("12", "Mechanik", "gewindestift", "Gewindestift M3 × 6", "DIN 913, Innensechskant 1,5 mm. Er ist der Riegel der Haube", "1×", 0.49, "https://www.v2a-schrauben-billiger.de/Gewindestaebe-Stifte-Muffen/InnenSechskant-Gewindestifte/Gewindestifte-DIN-913-Kegelkuppe/Gewindestifte-M3x6-DIN913-A2::51.html"),
    ("18", "Mechanik", "mutter", "Einpressmutter M3", "ruthex RX-M3x5.7. Fünf für die Lampe, fünf für die Passprobe", "10×", 8.99, "https://www.ruthex.de/en/products/ruthex-gewindeeinsatz-m3-100-stuck-rx-m3x5-7-messing-gewindebuchsen"),
    ("20", "Mechanik", "moos", "Silikonschaum 2 oder 3 mm", "Weich, bis mindestens 100 °C, 25 × 45 mm. Erst nach dem Messen kaufen: Welche Dicke du brauchst, zeigt „Messwerte eintragen“", "1×", None, None),
    ("21", "Mechanik", "band", "Klebeband", "Montageband 1 mm dick, weißes Gewebeband, Polyimidband. Dazu ein Stück schwarzes", "Reste", None, None),
    ("22", "Mechanik", "filament", "Filament in Weiß", "PETG, rund 125 g mit allen Proben, dazu 90 g in beliebiger Farbe für die Attrappe. Mehr auf der Seite „Drucken“", "215 g", None, None),
]
KURZ = {
    "01": "Netzteil", "02": "Funkplatine", "03": "LED-Streifen", "04": "Treiber", "05": "100 nF", "06": "Elko", "07": "USB-Kabel", "08": "10 kΩ",
    "09": "100 Ω", "10": "Litze 0,14", "11": "M3 × 8", "12": "Gewindestift", "13": "Sicherung", "14": "Fühler", "15": "Diode", "16": "Lochraster",
    "17": "Litze 0,25", "18": "Einpressmuttern", "19": "Schrumpfschlauch", "20": "Silikonschaum", "21": "Klebeband", "22": "Filament",
}
DRUCKTEILE = [
    ("D01", "01-traeger", "Träger", "Umschließt das Netzteil, trägt LEDs und Elektronik. 73 × 73 × 58 mm, rund 33 g", "1×"),
    ("D02", "02-boden", "Boden", "Hält das Netzteil von hinten. 66 × 67 × 2,5 mm, rund 7 g", "1×"),
    ("D03", "03-haube-kugel", "Haube", "Die Kugel. 100 × 100 × 80 mm, rund 51 g", "1×"),
    ("D04", "00-probe-fuss", "Probe Fuß", "Hinterer Rand des Trägers, zum Probieren. Rund 13 g", "1×"),
    ("D05", "00-probe-haube", "Probe Haube", "Hinterer Rand der Haube, zum Probieren. Rund 8 g", "1×"),
    ("D06", "00-probe-kuppe", "Probe Kuppe", "Vorderster Teil der Haube, zeigt Druckbild und Licht. Rund 11 g", "1×"),
    ("D07", "00-attrappe", "Attrappe", "Ersetzt das Netzteil im Falltest. 28 × 48 × 59 mm, gewogen rund 86 g", "1×"),
]
SZENEN = {
    row[1]: f'<image width="144" height="104" preserveAspectRatio="xMidYMid slice" href="{_bild(f"druckteile-{n}")}"/>' if _bild(f"druckteile-{n}") else t(72, 60, row[0], 26)
    for n, row in enumerate(DRUCKTEILE, 1)
}
TEILE_OHNE = tuple(f"{n:02d}" for n in range(1, 27))
TEILE_TEXT = {}
UMBAU = "Umbau"
ORDNUNG = ["Strom", "Elektronik", "Mechanik", "Druckteile"]
BEGRIFFE = [
    (r"Netzteil", "01", True), (r"Funkplatine|XIAO", "02", False), (r"LED-Streifen", "03", True), (r"Treiber", "04", True), (r"100 nF", "05", True),
    (r"Elko", "06", True), (r"Winkelstecker", "07", False), (r"10 kΩ", "08", True), (r"100 Ω", "09", True), (r"Senkschrauben", "11", False),
    (r"Gewindestift", "12", False), (r"Schmelzsicherung", "13", False), (r"Temperaturfühler", "14", True), (r"Diode", "15", False),
    (r"Lochraster", "16", False), (r"Muttern|Einpressmuttern", "18", True), (r"Schrumpfschlauch", "19", True), (r"Silikonschaum", "20", False),
    (r"Montageband|Polyimidband|Gewebeband", "21", True), (r"PETG", "22", False),
    (r"Träger", "D01", True), (r"Boden", "D02", True), (r"Haube", "D03", True),
]


def preise(summen, gesamt):
    return [
        ("Alle", f"{gesamt} in ganzen Packungen"), ("Strom", summen["Strom"]), ("Elektronik", summen["Elektronik"]),
        ("Mechanik", summen["Mechanik"] + " + Filament"), ("Druckteile", "rund 215 g Filament"),
    ]


# ---------------------------------------------------------------- Rahmen der Seite

START_LINKS = [
    ("#ausprobieren", "Ausprobieren: eine Nacht im Zeitraffer"), ("#sicherheit", "Zuerst lesen: Sicherheit"), ("#offen", "Was noch fehlt"),
    ("#teile", "Teile und Preise"), ("../nachtlicht.html", "Konzept mit allen Entscheidungen"),
]
TAUSCH_SEITE = [
    ("'Alle Pflichtpunkte abgehakt'", "'Alle Häkchen gesetzt. Das ist deine eigene Liste, keine Freigabe.'"),
    ("<title>Cassetto · Bauanleitung</title>", "<title>Cassetto · Nachtlicht bauen</title>"),
    ("const store='cassetto.aufbau.original.v2';", "const store='cassetto.aufbau.nachtlicht.v1';"),
    ('<a class="long" href="#budget">Strombudget</a>', '<a class="long" href="#ausprobieren">Ausprobieren</a>'),
    ("document.title=target.dataset.title+' · Cassetto';", "document.title=target.dataset.title+' · Cassetto Nachtlicht';"),
]
ENDE = (
    "Die Häkchen liegen nur in diesem Browser. Eigener Entwurf zum Cassetto, CC BY-NC-SA 4.0, das Testprogramm GPL-3.0. Netzteil nach Datenblatt, "
    "Bauteile vereinfacht. Teile und Preise vom 26.12.2026."
    '<a href="../../index.html">Startseite ↗</a><a href="../nachtlicht.html">Konzept und Quellen ↗</a><a href="../../hardware/nachtlicht/README.md">Druckdaten und CAD ↗</a>'
)
PFLICHT = "['Pflicht','Stopp'].includes(p.dataset.kind)"

_knopf = lambda key, rows, an: "".join(f'<button type="button" data-{key}="{k}" aria-pressed="{str(k == an).lower()}">{v}</button>' for k, v in rows)
_gruppe = lambda label, key, rows, an="": f'<div class="set" role="group" aria-label="{label}">{_knopf(key, rows, an)}</div>'

BETRACHTER = (
    '<div class="m3d" hidden><div class="m3d-view"><canvas tabindex="0" role="img" aria-label="3D-Modell des Nachtlichts. '
    'Ziehen oder Pfeiltasten drehen, Plus und Minus zoomen."></canvas><div class="m3d-tools">'
    '<button type="button" class="sign m3d-out" aria-label="Herauszoomen">−</button><button type="button" class="sign m3d-in" aria-label="Hineinzoomen">+</button>'
    '<button type="button" class="sign m3d-reset" aria-label="Ansicht zurücksetzen">↺</button><button type="button" class="m3d-full">Vollbild</button></div>'
    '<div class="m3d-info" aria-live="polite"></div><div class="m3d-wait">Das Modell wird aufgebaut …</div></div><div class="m3d-controls">'
    '<div class="m3d-row"><b>Aufbau</b><div class="mix">' + _gruppe("Aufbau wählen", "k", [("0", "Fertig"), ("35", "Haube ab"), ("100", "Teileübersicht")], "0")
    + '<input class="m3d-k" type="range" min="0" max="100" value="0" aria-label="Wie weit das Modell zerlegt ist"></div></div>'
    '<div class="m3d-row"><b>Blick</b><div class="mix">' + _gruppe("Blickrichtung wählen", "blick", [("vorn", "Vorn"), ("seite", "Seite"), ("hinten", "Hinten")], "vorn")
    + '<button type="button" class="m3d-wechsel">Haube wechseln</button><select class="m3d-teil" aria-label="Teil im Modell zeigen"><option value="">Teil zeigen …</option></select></div></div>'
    '<div class="m3d-row"><b>Licht</b>' + _gruppe("Licht wählen", "licht", [("aus", "Aus"), ("rot", "Rot"), ("gruen", "Grün"), ("warm", "Warmweiß")], "aus") + "</div></div></div>"
)

# ---------------------------------------------------------------- Seite „Ausprobieren“


def _schalter(key, name, text, an=False):
    return f'<div class="z-zeile"><span><b>{name}</b><small>{text}</small></span><button type="button" role="switch" class="z-schalter" data-schalter="{key}" aria-checked="{str(an).lower()}" aria-label="{name}"></button></div>'


FARBEN = [("#ffac5a", "Warmweiß"), ("#ff7b00", "Orange"), ("#ff5a8a", "Rosa"), ("#ba00ff", "Violett"), ("#0000ff", "Blau"), ("#00c8a0", "Türkis")]
AUSPROBIEREN = (
    '<div class="z-seite"><div class="z-links"><div class="zimmer"><canvas tabindex="0" role="img" aria-label="Nachtlicht in der Steckdose neben der Tür. Ziehen oder Pfeiltasten drehen den Blick."></canvas>'
    '<p class="aus">Dieser Browser zeigt kein 3D. In Safari oder Chrome geöffnet geht es.</p><output class="z-uhr">19:00</output></div>'
    '<div class="z-bahn"><button type="button" class="z-spiel" aria-label="Nacht abspielen">▶</button><div class="z-strecke"><div class="z-leiste" aria-hidden="true"></div>'
    '<input class="z-zeit" type="range" min="1080" max="1980" value="1140" aria-label="Uhrzeit"></div></div>'
    '<div class="z-stunden" aria-hidden="true"><span>18</span><span>21</span><span>0</span><span>3</span><span>6</span><span>9 Uhr</span></div>'
    '<p class="z-satz" aria-live="polite"></p><div class="m3d-row"><b>Zeigen</b><div class="set" role="group" aria-label="Zu einem Zeitpunkt springen">'
    + "".join(f'<button type="button" data-sprung="{k}">{v}</button>' for k, v in [("abend", "Abend"), ("rot", "Rot"), ("uebergang", "Übergang"), ("gruen", "Grün"), ("tag", "Tag")])
    + '</div></div><p class="z-hinweis">Eine Beispielnacht mit einer Stunde Grün, kein Foto. Dunkle Stufen sind für den Bildschirm angehoben. Wie Lauflicht und Regenbogen über die Kugel laufen, ist vereinfacht.</p></div>'
    '<div class="z-rechts"><section><h2 class="kit">Aufstehlicht</h2>'
    + _schalter("folgt", "Folgt dem Cassetto", "Rot heißt liegen bleiben, Grün heißt aufstehen.", True)
    + _schalter("nachtrot", "Rot in der Nacht", "Aus: Die Lampe bleibt bis zum Aufstehen dunkel.", True)
    + _schalter("heute", "Heute aus", "In dieser Nacht kein Rot und am Morgen kein Grün.")
    + '<div class="z-zeile"><b>Helligkeit</b>' + _gruppe("Helligkeit von Rot und Grün", "stufe", [("0", "Dunkel"), ("1", "Mittel"), ("2", "Hell")], "1") + "</div>"
    '<div class="z-zeile z-zeiten"><label>Nacht ab<input type="time" name="rot" value="19:30"></label><label>Aufstehen<input type="time" name="auf" value="07:00"></label></div><p class="z-fehler" role="status"></p></section>'
    '<section><h2 class="kit">Eigenes Licht</h2>' + _schalter("eigen", "Abends leuchten", "Ab 18:30 Uhr, bis die Nacht beginnt.", True)
    + '<div class="z-eigen">' + _gruppe("Bewegung", "effekt", [("ruhig", "Ruhig"), ("puls", "Puls"), ("wechsel", "Wechsel"), ("lauf", "Lauflicht"), ("regenbogen", "Regenbogen")], "ruhig")
    + '<div class="z-farben m3d-colors" role="group" aria-label="Farbe">' + "".join(
        f'<button type="button" data-farbe="{c}" aria-pressed="false" aria-label="{n}" title="{n}" style="background:{c}"></button>' for c, n in FARBEN)
    + '</div><label class="z-regler">Helligkeit<input type="range" name="hell" min="5" max="100" value="40"><output></output></label>'
    '<label class="z-regler">Durchgang<input type="range" name="tempo" min="2" max="30" value="6"><output></output></label></div></section>'
    '<section><h2 class="kit">Störungen</h2>' + _schalter("router", "WLAN nachts aus", "Der Router schaltet das WLAN von 23 bis 6 Uhr ab.")
    + _schalter("ausfall", "Stromausfall", "Um 2 Uhr ist der Strom zehn Minuten weg.") + "</section></div></div>"
)

# ---------------------------------------------------------------- Seite „Messwerte“

WERTE = [
    # Name im CAD, Beschriftung, Vorgabe, passt ohne Änderung von, bis, wo messen. Was nur zusammen stört, prüft SKRIPT_EIGEN
    ("Netzteil", [
        ("breite", "Breite", 28.0, 27.5, 28.5, "am Gehäuse, an der dicksten Stelle"),
        ("hoehe", "Höhe", 48.0, 47.5, 48.5, "am Gehäuse, an der dicksten Stelle"),
        ("laenge", "Länge", 55.0, 54.3, 55.5, "von der Rückseite bis vorn, ohne Platte und Stecker"),
    ]),
    ("Stecker am Netzteil", [
        ("platte_t", "Platte, Dicke", 4.4, 4.3, 4.5, "die Stufe zwischen Stecker und Gehäuse"),
        ("platte_b", "Platte, Breite", 31.2, 30.0, 32.4, "quer"),
        ("platte_h", "Platte, Höhe", 30.45, 29.5, 31.0, "hochkant"),
        ("hals_b", "Eurostecker, Breite", 36.0, 34.5, 37.0, "das Teil, das in die Steckdose taucht"),
        ("hals_h", "Eurostecker, Höhe", 14.5, 13.0, 15.5, "das Teil, das in die Steckdose taucht"),
        ("stift_y", "Stifte über der Mitte", 9.0, 8.5, 9.3, "Mitte der Stifte bis Mitte des Gehäuses"),
        ("usb_y", "USB über der Mitte", 10.0, 9.7, 10.3, "Mitte der USB-Buchse bis Mitte des Gehäuses"),
    ]),
    ("USB-Winkelstecker", [
        ("stecker_t", "Kopf, Höhe über der Buchse", 15.0, 6.0, 15.5, "eingesteckt gemessen"),
        ("stecker_b", "Kopf, Breite", 16.0, 7.0, 16.5, "in Richtung des Kabels, ohne Knickschutz"),
        ("stecker_h", "Kopf, Dicke", 8.0, 4.0, 9.0, "quer zum Kabel"),
        ("knick_l", "Kopf mit Knickschutz, Länge", 24.0, 10.0, 24.5, "in Richtung des Kabels, bis es beweglich wird"),
        ("knick_d", "Knickschutz, Durchmesser", 8.4, 4.0, 9.0, "an der dicksten Stelle"),
        ("knick_z", "Knickschutz, Mitte über der Buchse", 10.5, 5.0, 11.0, "eingesteckt gemessen, bis zur Mitte des Kabels"),
        ("kabel_d", "Kabel, Durchmesser", 5.0, 2.5, 5.5, "hinter dem Knickschutz"),
    ]),
    ("Steckdose", [("rahmen", "Überstand des Rahmens", 1.4, 0.0, 1.5, "so weit steht der Rahmen vor der Steckdose")]),
]
_zahl = lambda v: f"{v:g}".replace(".", ",")
WERTE_SEITE = (
    '<div class="w-seite"><div class="w-felder"><p class="lead">Trag ein, was du gemessen hast. Leere Felder rechnen mit dem Wert aus dem Datenblatt oder der Zeichnung.</p>'
    + "".join(
        f'<section><h2 class="kit">{titel}</h2>' + "".join(
            f'<label class="w-feld"><span><b>{name}</b><small>{wo}</small></span><input type="text" inputmode="decimal" name="{key}" placeholder="{_zahl(vor)}" data-von="{von}" data-bis="{bis}" data-vor="{vor}" aria-label="{titel}, {name} in Millimeter"><i>mm</i>'
            f'<em>{"bis " + _zahl(bis) if titel in ("USB-Winkelstecker", "Steckdose") else _zahl(von) + " bis " + _zahl(bis)}</em></label>' for key, name, vor, von, bis, wo in felder) + "</section>"
        for titel, felder in WERTE)
    + '</div><div class="w-ergebnis"><div class="w-klebt"><h2 class="kit">Ergebnis</h2><p class="w-urteil" aria-live="polite"></p><p class="w-text"></p><div class="w-befehl" hidden>'
    + _befehl("git clone https://github.com/neobarthold/cassetto.git\ncd cassetto/hardware/nachtlicht\npython3.12 -m venv ~/nachtlicht-cad\n~/nachtlicht-cad/bin/pip install build123d==0.15.0 trimesh==5.2.6 manifold3d==4.0.0\n~/nachtlicht-cad/bin/python -I nachtlicht.py --out ~/nachtlicht-druck --mass ", "Computer · Terminal")
    + '<p class="w-text">Das Skript rechnet alle Teile neu und prüft sie. Erst wenn alles passt, schreibt es die Dateien in den Ordner <code>nachtlicht-druck</code>. Dann druckst du nur diese. Sonst nennt es den Grund und schreibt nichts.</p>'
    '<p class="w-text">Windows: <code>py -3.12</code> statt <code>python3.12</code>, und der Ordner <code>bin</code> heißt dort <code>Scripts</code>.</p></div>'
    '<p class="w-text w-schaum" hidden></p>'
    '<label class="task"><input type="checkbox" id="werte-c0"><span>Alle Maße sind eingetragen, und ich drucke die Dateien, die dazu passen.</span></label></div></div></div>'
)

# ---------------------------------------------------------------- Seite „Fehler finden“

FEHLER = [
    ("Alles bleibt dunkel, kein WLAN „Nachtlicht-Test“", "Sicherung durchgebrannt, USB-Stecker nicht ganz drin oder Diode falsch herum", "Stromlos den Durchgang der Sicherung messen. Dann mit dem Labornetzteil die 5 V verfolgen: Stecker, Sicherung, Diode, XIAO", "kabel"),
    ("Die Sicherung ist durchgebrannt", "Kurzschluss oder viel zu hoher Strom", "Nie überbrücken. Erst die Ursache finden, dann stromlos eine neue 750-mA-Sicherung einlöten", "erststrom"),
    ("Testseite geht, LEDs bleiben dunkel", "Signal kommt nicht an: DI und CI vertauscht, Streifen falsch herum oder Treiber ohne 5 V", "Pfeile auf den Streifen prüfen. Pin 14 am Treiber braucht 5 V, Pin 1 und Pin 4 liegen an Masse", "treiber"),
    ("Ab einer LED ist es dunkel oder wild", "Lötstelle zwischen zwei Streifen oder eine defekte LED", "Die letzte gute LED zählen. Der Fehler liegt an ihr oder direkt dahinter", "tisch"),
    ("Falsche Farben", "Der Streifen sortiert die Farben anders", "Im Testprogramm die Reihenfolge Blau, Grün, Rot anpassen", "programm"),
    ("Flackern oder Blitzen", "Wackelkontakt an Masse, Elko fehlt oder ist verpolt", "Alle Masse-Lötstellen nachlöten, Elko prüfen", "tisch"),
    ("„Fühler fehlt“", "Leitung zum Fühler ab oder Kurzschluss am Fühler", "Ohne Strom zwischen D0 und D2 rund 10 kΩ messen, bei 25 °C. Die Sperre endet erst, wenn die Lampe neu startet", "tisch"),
    ("„Zu warm“", "Netzteil ab 60 °C oder Chip ab 95 °C", "Ausstecken, abkühlen lassen, nicht weiter betreiben. Ursache suchen, bevor sie wieder leuchtet", "waerme"),
    ("Dunkler Fleck oder heller Punkt", "Stufen passen nicht zu deiner Haube", "Regler je Streifen nachstellen", "licht"),
    ("Haube geht nicht auf", "Der Gewindestift steckt noch in der Haube", "Hinten nach rechts drehen, bis er ansteht. Dann Haube nach links", "wechseln"),
    ("Haube sitzt locker", "Riegel offen oder Nase gebrochen", "Riegel nach links zudrehen. Bei gebrochener Nase die Haube neu drucken", "haube"),
    ("Summen, Geruch, Verfärbung", "Netzteil oder Steckdose defekt", "Raumsicherung aus, dann ausstecken. Netzteil entsorgen, Steckdose von einer Elektrofachkraft prüfen lassen", "sicherheit"),
]

# ---------------------------------------------------------------- Texte der Montageseiten

def tafel(kopf, zeilen, titel):
    zelle = lambda i, v: f'<th scope="row">{v}</th>' if not i else f"<td>{v}</td>"
    return (
        f'<div class="tafel" tabindex="0" role="region" aria-label="{titel}"><table><caption>{titel}</caption><thead><tr>' + "".join(f'<th scope="col">{k}</th>' for k in kopf)
        + "</tr></thead><tbody>" + "".join("<tr>" + "".join(zelle(i, v) for i, v in enumerate(z)) + "</tr>" for z in zeilen) + "</tbody></table></div>")


LOCHPLAN = tafel(("Pin", "Loch", "Verbunden mit"), [
    ("1", "D3", "Masse, über E3"), ("2", "D4", "E4: <code>D10</code> der Funkplatine, dazu 10 kΩ nach E3"), ("3", "D5", "E5: 100 Ω, dann DI von Streifen 1"), ("4", "D6", "Masse, über E6"),
    ("5", "D7", "E7: <code>D8</code> der Funkplatine, dazu 10 kΩ nach E6"), ("6", "D8", "E8: 100 Ω, dann CI von Streifen 1"), ("7", "D9", "Masse, über E9"), ("8", "A9", "frei, nicht an B9"),
    ("9", "A8", "Masse, über B8"), ("10", "A7", "Masse, über B7"), ("11", "A6", "frei, nicht an B6"), ("12", "A5", "Masse, über B5"), ("13", "A4", "Masse, über B4"), ("14", "A3", "5 V, über A2 und A1"),
    ("5 V", "A1", "A1, A2, A3 und A1, B1, C1. Von A2 zu den LEDs, von B1 durch die Diode zu <code>5V</code> der Funkplatine"),
    ("Masse", "E10", "E10, D10, C10, B10, dann B10 bis B4. Auf der anderen Seite E10, E9, D9 und isoliert E9, E6, E3. Von E3 weiter über E2 und E1 nach D1"),
], "Alle Verbindungen der Treiberplatine")
_ampere = lambda v: f"{v:g}".replace(".", ",") + " A"
STROMTAFEL = tafel(("Einstellung", "LEDs gerechnet", "Lampe erwartet", "Stopp über"), [
    (name, f"{ma}&nbsp;mA", ("rund " if soll < 0.15 else "bis ") + _ampere(soll).replace(" ", "&nbsp;"), _ampere(halt).replace(" ", "&nbsp;")) for name, ma, soll, halt in Z.STROM_WERTE], "Strom bei 5,0 V, gerechnet mit den Startwerten der sechs Regler")
KLEBEBILD = f'<svg class="drawing kleben" viewBox="0 0 640 410" role="img" aria-label="Trägervorderseite. Streifen 6: Unterkante 12 mm unter der Oberkante der Hülse, er schließt oben bündig ab. Streifen 5: Oberkante 28,3 mm, Unterkante 40,3 mm unter der Oberkante. Beide mittig.">{Z.KLEBEN}</svg>'

V, M, D, E, B, F, A = "Vorbereiten", "Messen", "Drucken", "Elektronik", "Zusammenbau", "Nur mit Fachkraft", "Alltag"

OFFEN = [
    ("Vor dem Bau", "zuerst klären und messen", [
        ("fachkraft", "Elektrofachkraft finden", "Sie beurteilt Konstruktion, Leitung, Sicherung und Material und ist beim ersten Einstecken dabei.", "halt"),
        ("dose", "Steckdose prüfen lassen", "Fester Sitz, Kinderschutz, Überstand des Rahmens. Bei Zweifeln durch eine Elektrofachkraft.", "steckdose"),
        ("masse", "Netzteil und USB-Stecker messen", "Mean Well nennt nur Breite, Höhe und Länge. Der Rest ist aus der Zeichnung abgegriffen, beim USB-Stecker zum Teil aus Fotos.", "werte"),
    ]),
    ("Beim ersten Bau", "bisher nur gerechnet, noch nie gebaut", [
        ("passung", "Passprobe drucken", "Zeigt, ob Netzteil, Muttern und Drehverschluss passen.", "passprobe"),
        ("kuppe", "Kuppe drucken", "Vorn ist die Kugel fast flach. Ob das ohne Stützen sauber wird, zeigt nur der Druck.", "kuppe"),
        ("licht", "Licht einstellen", "Die Stufen je Streifen sind Startwerte aus einer Rechnung.", "licht"),
        ("waerme", "Wärme messen", "Wie warm Netzteil und Haube werden, ist offen.", "waerme"),
        ("fall", "Falltest", "Ob die Haube einen Sturz aushält, ist offen.", "fall"),
    ]),
    ("In der Software", "noch nicht auf einer echten Lampe erprobt", [
        ("firmware", "Endgültiges Programm der Lampe", "Ein erstes Programm mit WLAN, Rot und Grün gibt es, es lief aber nur im Emulator. Bluetooth und Updates fehlen noch. Gebaut wird deshalb mit dem Testprogramm.", "verbinden"),
        ("app", "Karte in der Eltern-App", "Sie ist gebaut, aber ausgeschaltet, bis eine echte Lampe damit läuft. „Ausprobieren“ zeigt, wie sie sich verhält.", "ausprobieren"),
        ("freigabe", "Freigabe für Nacht und Kinderzimmer", "Kommt erst, wenn alle Prüfungen bestanden sind und eine fachkundige Person die Lampe geprüft hat.", "freigabe"),
    ]),
]

SEITEN = [
    neu(
        "start", V, "Cassetto Nachtlicht", bild=Z.BILD_START,
        text="Eine Kugel für die Steckdose. Rot heißt liegen bleiben, Grün heißt aufstehen.",
        hinweis="Entwurf vom 29.12.2026. Fertig sind Konstruktion, Druckdaten, Filme und ein Testprogramm. Gedruckt und gebaut wurde die Lampe noch nicht, alle Werte sind gerechnet. „3D-Modell“ zeigt sie zum Drehen und Zerlegen.",
        warnung="Für Erwachsene mit Löterfahrung. Nachbauen kannst du die Lampe bis 5 V auf dem Tisch. An die Steckdose kommt sie nur zusammen mit einer Elektrofachkraft.",
    ),
    neu("ausprobieren", V, "Ausprobieren"),
    neu(
        "teile", V, "Teileübersicht",
        hinweis="Preise je Zeile für ganze Packungen, geprüft am 26.12.2026, ohne Versand, Filament, Schaum und Klebeband. Rechnest du nur den Anteil, der in der Lampe steckt, sind es rund 37 €. "
                "Hast du Licht und Sensoren am Cassetto schon gebaut, sind Streifen, Treiber, Widerstände, Litze und Lochraster oft noch da. Dann kaufst du ebenfalls für rund 37 € ein.",
        warnung="Kein anderes Netzteil nehmen. Nur dieses Modell passt in den Träger, und nur für dieses ist der Betrieb in der geschlossenen Kugel geklärt.",
    ),
    neu(
        "werkzeug", V, "Werkzeugübersicht",
        hinweis="Die Zahlen führen zu den Seiten, auf denen du das Werkzeug brauchst. Was „leihen“ trägt, brauchst du nur für einzelne Prüfungen. Das Labornetzteil gehört dazu: Es begrenzt den Strom, eine Powerbank tut das nicht zuverlässig.",
    ),
    neu(
        "sicherheit", V, "Sicher arbeiten", "Stopp", werkzeug=("Stromlos", "Schutz"),
        punkte=[
            "Das Netzteil bleibt immer geschlossen. Die 230 V bleiben darin, in allen gedruckten Teilen gibt es nur 5 V.",
            "Alles wird auf dem Tisch gebaut und mit 5 V getestet, zuerst am Labornetzteil. Es begrenzt den Strom, falls etwas falsch verlötet ist.",
            "Vor jedem Löten, Umstecken und Öffnen: Licht auf „Aus“, dann alle Stecker ziehen, auch USB-C. Eine Minute warten und am Elko nachmessen. Dort liegen weniger als 0,5 V.",
            "Bis zur Freigabe leuchtet die Lampe nur, wenn ein Erwachsener im selben Raum ist. Nie über Nacht, nie im Kinderzimmer, nie hinter Vorhang, Bett oder Kissen.",
            "Beim Bauen Kinder fernhalten. Schrauben, Muttern und Gewindestift in einer Dose sammeln, Kabelreste gleich wegräumen.",
            "Riecht, summt oder verfärbt sich etwas: Auf dem Tisch sofort den Stecker ziehen. An der Steckdose zuerst die Raumsicherung ausschalten, dann ausstecken. Nicht noch einmal versuchen.",
        ],
        hinweis='Nachbauen kannst du bis zur Seite <a href="#halt">„Hier anhalten“</a>. Danach folgt ein Versuchsplan für eine Elektrofachkraft. Das Netzteil NGE12E05-USB darf in der geschlossenen Kugel laufen. Das Handbuch verlangt aber gute Belüftung und Fachpersonal für den Einbau. '
                "Wärmetest und Fachkraft gehören deshalb trotzdem dazu. " + extern("https://www.meanwell.com/Upload/PDF/Adaptor_GE.pdf", "Handbuch ↗"),
        warnung="Die Prüfzeichen gelten nur für das Netzteil allein. Die fertige Lampe hat niemand geprüft. Du baust und betreibst sie auf eigene Verantwortung.",
        bilder=[
            (Z.SICHER_ZU, "Netzspannung nur im fertigen Netzteil."), (Z.SICHER_TISCH, "Auf dem Tisch ohne Steckdose."), (Z.SICHER_STROMLOS, "Erst stromlos, dann anfassen."), (Z.SICHER_AUFSICHT, "Versuch nur unter Aufsicht."),
            (Z.SICHER_DOSE, "Kleinteile sofort in die Dose."), (Z.SICHER_AUS, "An der Steckdose erst die Raumsicherung."),
        ],
    ),
    neu(
        "ueberblick", V, "Was wohin kommt", teile=("01", "03", "D01", "D02", "D03"),
        punkte=[
            "<b>A</b> Netzteil. Hinten der Stecker, vorn die USB-Buchse mit 5 V.",
            "<b>B</b> Träger und Boden. Der Träger umschließt das Netzteil, der Boden hält es von hinten fest.",
            "<b>C</b> 25 LEDs und die Elektronik. Sie sitzen außen auf dem Träger.",
            "<b>D</b> Haube. Aufsetzen, nach rechts drehen, hinten verriegeln.",
        ],
        hinweis="Drehen und auseinanderziehen kannst du alles im 3D-Modell auf der ersten Seite. In echt drehst du die Haube zuerst um 28°, bevor sie sich abziehen lässt.",
        bilder=film("ueberblick", "A · Das fertige Netzteil.", "B · Träger und Boden aus dem Drucker.", "C · LEDs und Elektronik.", "D · Die Haube als Kugel."),
    ),
    neu("offen", V, "Offene Punkte", text="Die Lampe ist fertig konstruiert, aber noch nicht erprobt. Diese Punkte fehlen, Stand 29.12.2026.", punkte=OFFEN),
    # ---------------------------------------------------------------- Messen
    neu(
        "steckdose", M, "Steckdose prüfen", "Stopp", werkzeug=("Prüfen",),
        punkte=[
            "Einen gewöhnlichen Stecker ein- und ausstecken. Die Steckdose bewegt sich nicht, der Stecker sitzt fest. Nirgends dunkle Stellen oder Risse.",
            "In die beiden Löcher schauen, ohne etwas hineinzustecken. Dahinter muss ein fest eingebauter Kinderschutz sitzen. Er schützt auch dann, wenn die Lampe einmal nicht steckt. Eingeklebte Schutzscheiben passen nicht, sie halten den Stecker auf Abstand.",
            "Platz messen, von der Mitte zwischen den Löchern aus: 41 mm nach oben, 59 mm nach unten, 50 mm nach links und rechts müssen frei sein. Das Lineal liegt außen auf dem Rahmen und ist aus Kunststoff. Kein Metall kommt in die Nähe der Löcher.",
            "82 mm vor der Steckdose bleibt alles frei, von der Wand aus sind das rund 92 mm: kein Vorhang, kein Bett, keine Tür, die dagegen schlägt.",
        ],
        hinweis="Eine Schalterwippe über der Steckdose muss mindestens 43 mm über der Mitte beginnen. In unserem Beispiel sind es 43,5 mm. Miss deine nach, und zwar in beiden Stellungen der Wippe.",
        warnung="Fehlt der Kinderschutz oder wackelt etwas, tauscht eine Elektrofachkraft die Steckdose. Keine Mehrfachsteckdose und kein Zwischenstecker.",
        bilder=film("steckdose", "Fest, sauber, unbeschädigt.", "Der Kinderschutz sitzt in der Steckdose selbst.", "So viel Platz braucht die Kugel.", "Nichts darf davor hängen."),
    ),
    neu(
        "netzteil", M, "Netzteil messen", "Pflicht", werkzeug=("Aufmaß",), teile=("01", "07"),
        punkte=[
            "Breite und Höhe des Gehäuses messen, jeweils an der dicksten Stelle.",
            "Länge messen: von der Rückseite des Gehäuses bis ganz nach vorn. Platte und Stecker zählen nicht mit.",
            "Dicke der Platte zwischen Stecker und Gehäuse messen. Auf 0,1 mm genau, dieses Maß entscheidet über den festen Sitz.",
            "An der Steckdose messen, wie weit der Rahmen vor der Fläche steht, auf der das Netzteil später aufliegt. Das Tiefenmaß berührt nur den Kunststoff ganz außen, nie die Mulde mit den Löchern.",
            "USB-Winkelstecker einstecken und Kopf und Knickschutz messen. Der Knickschutz ist die steife Tülle, aus der das Kabel kommt. Das Kabel zeigt von vorn gesehen nach rechts.",
        ],
        hinweis="Alle Werte trägst du auf der nächsten Seite ein. Dort steht auch, welche weiteren Maße noch fehlen. Zeigt das Kabel nach links, ist es das falsche: Die Buchse dieses Netzteils sitzt verkehrt herum, deshalb heißt das passende im Laden „links abgewinkelt“.",
        bilder=film("netzteil", "Breite und Höhe.", "Länge ohne Stecker.", "Die Platte ist rund 4,4 mm dick.", "Überstand des Rahmens.", "Der Winkelstecker bestimmt die Tiefe der Kugel."),
    ),
    neu("werte", M, "Messwerte eintragen", "Pflicht", werkzeug=("Aufmaß", "Terminal"),
        hinweis="Die Grenzen gelten für die fertigen Dateien und sind gerechnet. Die Seite prüft auch Maße, die nur zusammen stören. Ob es wirklich passt, zeigt erst die Passprobe. Die Eingaben bleiben in diesem Browser."),
    # ---------------------------------------------------------------- Drucken
    neu(
        "passprobe", D, "Passprobe", "Pflicht", werkzeug=("Löten", "Schrauben"), teile=("01", "11", "12", "18", "D02", "D04", "D05"),
        punkte=[
            f"D04, D05 und den Boden D02 drucken: {datei('00-probe-fuss')}, {datei('00-probe-haube')}, {datei('02-boden')}. Dann fünf Muttern in D04 einschmelzen, wie auf der Seite „Muttern einschmelzen“. Hier darfst du üben. Zuletzt den Gewindestift von hinten in die Mutter am Rand drehen, bis er ansteht.",
            "Netzteil von hinten in D04 schieben, ohne Kraft. Boden darüber fädeln und mit vier Senkschrauben festziehen. Das Netzteil darf danach nicht wackeln.",
            "D05 von vorn aufsetzen und nach rechts bis zum Anschlag drehen. Es geht leicht und rastet nirgends hart ein.",
            "Von hinten den Gewindestift mit 1,5 mm Innensechskant nach links drehen, bis er ansteht. Jetzt lässt sich D05 weder drehen noch abziehen. Nach rechts öffnet er wieder. Zum Schluss alles auseinandernehmen und den Stift für den Träger aufheben.",
        ],
        hinweis="Die Probe endet vor den vorderen Stegen. Wie fest der Schaum drückt, siehst du erst am ganzen Träger. Klemmt das Netzteil, alle Maße noch einmal messen und eintragen. Dreht sich die Haube zu schwer, erst die Druckkanten entgraten, dann am Drucker die Ausdehnung der ersten Schicht verringern.",
        bilder=film("passprobe", "Zwei Proben, zusammen rund 21 g.", "Der echte Boden hält das Netzteil.", "Aufsetzen und nach rechts drehen.", "Der Gewindestift ist der Riegel."),
    ),
    neu(
        "kuppe", D, "Kuppe und Licht proben", "Pflicht", werkzeug=("Prüfen",), teile=("22", "D06"),
        punkte=[
            f"D06 drucken: {datei('00-probe-kuppe')}. Schicht durchgehend 0,08 mm, nur Wände, ohne Stützen, volle Kühlung.",
            "Innen dürfen Fäden hängen. Außen muss die Kuppe glatt und geschlossen sein. Sonst langsamer oder kühler drucken und noch einmal probieren.",
            "Mit dem Handylicht von innen gegen die Kuppe leuchten, 4 cm Abstand. Der Lichtfleck soll weich sein. Siehst du einzelne Punkte, ist das Weiß zu durchsichtig.",
        ],
        hinweis="Diese Probe kostet rund 11 g und eine knappe Stunde. Die ganze Haube dauert mehrere Stunden.",
        bilder=[(Z.KUPPE, "Der schwierigste Teil des Drucks."), 0, 0],
    ),
    neu(
        "drucken", D, "Drucken", "Pflicht", werkzeug=("Schutz",), teile=("22", "D01", "D02", "D03"),
        punkte=[
            f"Träger D01: {datei('01-traeger')}. Schicht 0,2 mm, 4 Wände, 30 % Gyroid, ohne Stützen. Vorn überbrückt der Drucker 29 mm frei, das hängt innen leicht durch. Danach muss das Netzteil trotzdem bis nach vorn gehen.",
            f"Boden D02: {datei('02-boden')}. Gleiche Einstellungen. Hast du ihn für die Passprobe gedruckt und er passt, nimm ihn.",
            f"Haube D03: {datei('03-haube-kugel')}. Nur Wände, Schicht 0,16 mm, ab 60 mm Höhe 0,08 mm, 5 mm Rand gegen Ablösen, ohne Stützen.",
        ],
        hinweis="Die Einstellungen stehen nur als Text in den Dateien, du trägst sie selbst im Druckprogramm ein. Alle Teile in Weiß, sonst schluckt der Träger das Licht. "
                "Passen deine Maße nicht zu den fertigen Dateien, druckst du die neu gerechneten. Die Links hier sind dann gesperrt.",
        warnung="Gewöhnliches PETG brennt, wenn man es anzündet. Für Träger und Boden ist ein weißes Material mit UL 94 V-0 bei dieser Wandstärke die bessere Wahl. PLA wird zu früh weich und scheidet aus.",
        bilder=film("drucken", "Die Platte liegt unten.", "Flach auf dem Bett.", "Die Öffnung liegt unten."),
    ),
    neu(
        "muttern", D, "Muttern einschmelzen", werkzeug=("Löten", "Schrauben", "Schutz"), teile=("11", "12", "18", "D01"),
        punkte=[
            "Träger mit der Rückseite nach oben hinlegen. Fünf Löcher brauchen eine Mutter: vier in den Ecken, eine am Rand.",
            "Mutter mit der schmalen Seite aufsetzen. Mit 220 bis 230 °C langsam und gerade hineindrücken, bis sie bündig sitzt. Lötspitze gerade herausziehen und abkühlen lassen.",
            "In jede Mutter eine Senkschraube von Hand eindrehen und wieder heraus. Sie muss gerade laufen.",
            "Gewindestift in die Mutter am Rand drehen, mit dem Innensechskant nach hinten, bis er ansteht. Solange die Haube sitzt, hält sie ihn fest. Ohne Haube lässt er sich ganz herausdrehen.",
        ],
        hinweis="Von hinten gesehen sitzt die fünfte Mutter rechts am Rand. Steht eine Mutter vor, noch einmal erwärmen und mit einem flachen Metallstück andrücken.",
        warnung="Die Lötspitze ist heiß genug für schwere Verbrennungen. Beim Einschmelzen lüften.",
        bilder=film("muttern", "Vier in die Ecken, eine an den Rand.", "Langsam und gerade.", "Jede Mutter einmal probieren.", "Der Gewindestift steht nicht vor."),
    ),
    # ---------------------------------------------------------------- Elektronik, alles mit 5 V
    neu(
        "programm", E, "Testprogramm aufspielen", "Pflicht", Z.PROGRAMM, werkzeug=("Terminal",), teile=("02",),
        punkte=[
            "Funkplatine allein mit einem USB-C-Datenkabel an den Computer stecken. Noch ist nichts angelötet.",
            f'{extern("https://www.arduino.cc/en/software", "Arduino IDE")} öffnen. In den Einstellungen als zusätzliche Boardverwalter-Adresse eintragen: <code>https://espressif.github.io/arduino-esp32/package_esp32_index.json</code>. Im Boardverwalter „esp32“ von Espressif in Version 4.0.0 installieren.',
            f"{PROJEKT} laden und entpacken. Darin <code>firmware/nachtlicht-test/nachtlicht-test.ino</code> öffnen, als Board <b>XIAO_ESP32C6</b> wählen, dazu den Anschluss, und hochladen.",
            "Seriellen Monitor mit 115200 Baud öffnen. Nach spätestens zehn Sekunden steht dort das WLAN-Passwort der Lampe. Aufschreiben, du brauchst es auf dem Tisch wieder.",
            "Am Handy erscheint das WLAN „Nachtlicht-Test“. Mehr prüfst du jetzt nicht: Der Wert für das Netzteil ist noch Unsinn, denn der Temperaturfühler fehlt.",
            "Funkplatine vom Computer trennen.",
        ],
        befehl=_befehl(
            "git clone https://github.com/neobarthold/cassetto.git\n"
            "cd cassetto\n"
            "arduino-cli core update-index --additional-urls https://espressif.github.io/arduino-esp32/package_esp32_index.json\n"
            "arduino-cli core install esp32:esp32@4.0.0 --additional-urls https://espressif.github.io/arduino-esp32/package_esp32_index.json\n"
            "arduino-cli board list\n"
            "arduino-cli compile --upload --port PORT --fqbn esp32:esp32:XIAO_ESP32C6 firmware/nachtlicht-test\n"
            "arduino-cli monitor --port PORT --config baudrate=115200", "Oder im Terminal · PORT ersetzen, vorhandenen Ordner nicht noch einmal laden"),
        hinweis="Das Programm ist fehlerfrei übersetzt, Stromgrenze und Abschaltung sind am Rechner durchgespielt. Auf einer echten Lampe lief es noch nie. Es kennt nur Testfarben, keine Aufstehzeit. Das Paket für die Funkplatine braucht rund 9 GB freien Platz, danach belegt es 7 GB.",
        warnung="Ist die Elektronik angelötet, nie Computer und Netzteil gleichzeitig anstecken.",
    ),
    neu(
        "streifen", E, "LED-Streifen zuschneiden", werkzeug=("Schneiden", "Löten"), teile=("03",),
        punkte=[
            "Zuerst 25 LEDs von der Rolle abschneiden. Daraus mit fünf Schnitten sechs Stücke machen: 6, 3, 6, 3, 4 und 3 LEDs. Immer mitten durch die Kupferflächen schneiden.",
            "Jedes Stück beschriften: 1 rechts, 2 oben, 3 links, 4 unten, 5 vorn, 6 vorn oben. Der aufgedruckte Pfeil zeigt die Richtung der Daten.",
            "Aufdruck lesen: Am Anfang stehen DI und CI, am Ende DO und CO. Dazu 5 V und GND. Notieren, in welcher Reihenfolge sie bei dir liegen.",
            "Alle Kontakte an beiden Enden dünn verzinnen. Kurz erhitzen, sonst löst sich das Kupfer.",
        ],
        hinweis="Rechts und links gelten immer von vorn gesehen, also vom Zimmer aus. Eine LED ist 7 mm lang, das längste Stück misst 42 mm. " + extern("https://www.pololu.com/file/0J1234/sk9822_datasheet.pdf", "Datenblatt SK9822 ↗"),
        bilder=[(Z.SCHNEIDEN, "Fünf Schnitte, 25 LEDs."), (Z.BESCHRIFTEN, "Die Daten laufen von Stück 1 bis Stück 6."), (Z.KONTAKTE, "Beispiel. Dein Streifen kann anders sortiert sein."), (Z.VERZINNEN, "Alle Enden vorbereiten.")],
    ),
    neu(
        "treiber", E, "Treiberplatine löten", "Pflicht", werkzeug=("Löten", "Messen", "Schutz"), teile=("04", "05", "08", "09", "10", "15", "16", "17"),
        punkte=[
            "Lochraster auf 10 × 5 Löcher zuschneiden, höchstens 26 × 13 mm: Schutzbrille auf, auf beiden Seiten entlang einer Lochreihe mehrmals anritzen, über einer Tischkante brechen, Kanten feilen, Staub feucht aufwischen. Treiber in die Reihen A und D stecken: Pin 1 in D3, Pin 14 in A3. Die Kerbe zeigt zu Spalte 1. Auf der Rückseite anlöten.",
            "Auf der Rückseite verbinden, wie gezeichnet. Der Blick geht durch die Platine von oben. Pin 14 kommt an 5 V, die Pins 1, 4, 7, 9, 10, 12 und 13 an Masse. Zwischen E3, E6 und E9 läuft isolierte Litze.",
            "Oben bestücken: 100 nF zwischen C1 und D1. Je 10 kΩ von E4 nach E3 und von E7 nach E6. In E5 und E8 steht je ein 100 Ω. In B1 steht die Diode, der Ring zeigt nach oben.",
            "Mit dem Multimeter prüfen: Zwischen 5 V und Masse gibt es keinen Durchgang. Auch nicht zwischen zwei benachbarten Pins, die nicht verbunden sein sollen.",
            "Litzen anlöten, je 6 cm: vier zur Funkplatine und vier zu den LEDs. Alles bleibt unter 8 mm Bauhöhe.",
        ],
        hinweis="Pin 1, 4, 10 und 13 schalten die vier Kanäle ein, wenn sie an Masse liegen. Benutzt werden zwei, die Eingänge der anderen liegen ebenfalls an Masse. " + extern("https://www.ti.com/lit/ds/symlink/sn74ahct125.pdf", "Datenblatt Treiber ↗") + " " + extern("https://www.vishay.com/docs/88525/1n5817.pdf", "Datenblatt Diode ↗"),
        befehl=LOCHPLAN,
        warnung="Rückseite spiegelverkehrt? Dann stimmt nichts mehr. Vor dem Löten Spalte 1 und Reihe A auf beiden Seiten anzeichnen.",
        bilder=[
            (Z.PLATINE_1, "Reihe A liegt später am Träger."), (Z.PLATINE_2, "Verbindungen, von oben durch die Platine gesehen."), (Z.PLATINE_3, "Vier Widerstände, ein Kondensator, eine Diode."),
            (Z.PLATINE_4, "Vor dem ersten Strom messen."), (Z.ANSCHLUESSE, "Oben kommt 5 V an, unten gehen Signale und Masse ab."),
        ],
    ),
    neu(
        "kabel", E, "USB-Kabel mit Sicherung", "Pflicht", werkzeug=("Schneiden", "Löten", "Messen"), teile=("07", "13", "17", "19"),
        punkte=[
            "Kabel 4,5 cm hinter dem Knickschutz abschneiden. Der Knickschutz bleibt dran.",
            "Mantel 2 cm weit entfernen und den Schirm zurückschieben. Alle vier Adern 3 mm abisolieren und auffächern. Keine berührt eine andere oder den Schirm.",
            "USB-Buchse ans Labornetzteil klemmen: 5,0 V, höchstens 0,1 A. Stecker einstecken und mit dem Multimeter die zwei Adern suchen, zwischen denen 5 V liegen. Meist sind es Rot und Schwarz, aber nur die Messung zählt. Plus und Minus beschriften, ausschalten, Stecker ziehen.",
            "Die zwei anderen Adern und den Schirm kürzen und jeden für sich mit Schrumpfschlauch isolieren.",
            "Plus-Ader auf 1 cm kürzen. Schrumpfschlauch aufschieben, Schmelzsicherung einlöten, dahinter 7,5 cm rote Litze mit 0,25 mm². Schrumpfschlauch über die ganze Sicherung.",
            "Minus-Ader mit 6,5 cm schwarzer Litze verlängern und isolieren. Am Mantelende eine Lage Schrumpfschlauch. Dann noch einmal messen wie vorhin: An der roten Litze liegen +5 V.",
        ],
        hinweis="Die Sicherung sitzt so nah wie möglich am Stecker. Sie ist ein zusätzlicher Schutz bei sehr hohem Strom, keine sichere Abschaltung: Bei wenig zu viel Strom kann sie lange halten, und bei einem harten Kurzschluss schaltet meist zuerst das Netzteil ab und versucht es immer wieder. "
                "Leuchten durch einen Fehler alle LEDs voll, fließen gerechnet 1,5 A. Die Littelfuse 0251.750 trennt dann laut "
                + extern("https://www.ideadigitalcontent.com/files/11468/ID-SPE-v1-littelfuse_fuse_251_253_datasheet.pdf", "Datenblatt ↗") + " nach höchstens einer Sekunde. Für die ESKA haben wir keine Kennlinie gefunden.",
        warnung="Die Sicherung nur kurz erhitzen und ihre Drähte 5 mm vom Körper entfernt löten. Nie durch Draht oder einen stärkeren Wert ersetzen.",
        bilder=[
            (Z.KABEL_1, "Nur der Stecker und 4,5 cm Kabel."), (Z.KABEL_2, "Alle vier Adern offen, bevor etwas abgeschnitten wird."), (Z.KABEL_MESS, "Messen, welche Ader Plus ist."),
            (Z.KABEL_ISO, "Zwei Adern bleiben, zwei enden hier."), (Z.KABEL_3, "Die Schmelzsicherung liegt in der Plus-Ader."), (Z.KABEL_4, "Fertig zum Anlöten."),
        ],
    ),
    neu(
        "tisch", E, "Alles auf dem Tisch verlöten", "Pflicht", werkzeug=("Löten", "Messen"), teile=("02", "03", "06", "08", "10", "14", "17"),
        punkte=[
            "LED-Streifen der Reihe nach verbinden, immer vom Ende des einen zum Anfang des nächsten: 5 V an 5 V, DO an DI, CO an CI, GND an GND. Litzen: 35 mm von 1 nach 2, 25 mm von 2 nach 3, 40 mm von 3 nach 4, 65 mm von 4 nach 5, 50 mm von 5 nach 6.",
            "Treiberplatine an den Anfang von Streifen 1: A2 an 5 V, E1 an GND, der Widerstand in E5 an DI, der in E8 an CI.",
            "Treiberplatine an die Funkplatine: Diode an <code>5V</code>, E2 an <code>GND</code>, E4 an <code>D10</code>, E7 an <code>D8</code>.",
            "USB-Kabel an die Treiberplatine: Rot hinter der Sicherung an A1, Schwarz an E10.",
            "Elko ans Ende von Streifen 3: Plus an 5 V, der markierte Streifen an GND. 10 kΩ von <code>D0</code> nach <code>D1</code> der Funkplatine. Fühler mit einer Ader an <code>D0</code>. Die andere gehört an <code>D2</code>, bleibt aber bis zum ersten Einschalten offen.",
            "Alle Lötstellen mit der Lupe ansehen, dann ohne Strom messen. Rot hinter der Sicherung hat Durchgang zu Pin 14 des Treibers und zum Plus des Elkos, Schwarz zu Pin 7 und zum Minus. Zwischen Rot und Schwarz piept es höchstens kurz. Diodentest von A1 nach <code>5V</code> am XIAO: 0,2 bis 0,4 V.",
        ],
        hinweis="Lege die Streifen so hin, wie sie später sitzen: 1 rechts, 2 oben, 3 links, 4 unten, 5 und 6 davor. Die Kabel zu Elko und Fühler sind 5 cm lang. Die Längen haben Reserve, beim Einbau kürzt du sie.",
        warnung="Elko verpolt heißt: Er kann platzen. Der helle Streifen auf dem Becher ist Minus.",
        bilder=[
            (Z.TISCH_LED, "Sechs Streifen in einer Kette."), (Z.TISCH_TREIBER, "Vom Treiber zum ersten Streifen."), (Z.TISCH_FUNK, "Vier Litzen zur Funkplatine."),
            (Z.TISCH_KABEL, "Der Strom läuft zuerst durch die Sicherung."), (Z.TISCH_REST, "Elko und Temperaturfühler."), (Z.TISCH_PRUEFEN, "Erst messen, dann Strom. Der Durchgang von Rot nach Schwarz wäre ein Kurzschluss."),
        ],
    ),
    neu(
        "erststrom", E, "Erster Strom", "Pflicht", werkzeug=("Messen", "Prüfen"), teile=("02", "13", "14"),
        punkte=[
            "Alles auf Karton auslegen, nichts Blankes berührt sich. Labornetzteil auf 5,0 V und höchstens 0,3 A stellen, USB-Buchse anklemmen und Plus und Minus nachmessen. Ausschalten, Lampe einstecken, einschalten. Es fließen rund 0,1 A. Springt die Begrenzung an, sofort ausschalten und den Fehler suchen.",
            "Handy mit dem WLAN „Nachtlicht-Test“ verbinden und <code>http://192.168.4.1</code> öffnen. „Kein Internet“ ist richtig, trotzdem verbunden bleiben. Dort steht „Fühler fehlt“, und keine Farbe lässt sich einschalten: Eine Ader des Fühlers ist ja noch offen.",
            "Ausschalten, Stecker ziehen, eine Minute warten. Die offene Ader an <code>D2</code> löten und isolieren. Wieder einschalten: Nach rund drei Sekunden steht dort die Zimmertemperatur. Fühler mit zwei Fingern halten, der Wert steigt.",
            "„Einzeln“ antippen. Alle 25 LEDs leuchten nacheinander, erst rot, dann grün, dann blau. Auch die letzte.",
            "Dreimal aus- und einschalten. Nach jedem Start bleibt die Lampe dunkel.",
        ],
        hinweis="Das Programm gibt die LEDs erst nach drei guten Messungen frei. Fällt der Fühler aus, werden sie sofort dunkel. Nach drei schlechten Messungen bleibt die Sperre, bis die Lampe neu startet.",
        warnung="Leuchtet eine LED ungewollt voll weiß oder riecht etwas, sofort ausschalten. Die LEDs blenden, nicht direkt hineinsehen.",
        bilder=[(Z.ERST_STROM, "Der erste Strom ist begrenzt."), (Z.ERST_SEITE, "Die Testseite der Lampe, noch ohne Fühler."), (Z.ERST_FUEHLER, "Der Fühler reagiert."), (Z.ERST_EINZELN, "Bis zur letzten LED."), (Z.ERST_DUNKEL, "Nach dem Start immer dunkel.")],
    ),
    neu(
        "strom", E, "Strom und Spannung prüfen", "Pflicht", werkzeug=("Messen",), teile=("04", "13"),
        punkte=[
            "Stromlos zwei Messklemmen setzen: rot an Pin 14 des Treibers, schwarz an Pin 7. Labornetzteil auf 5,0 V und höchstens 0,7 A stellen, einschalten.",
            "Die Zeilen der Tabelle nacheinander einstellen, jede eine halbe Minute. Zeigt das Labornetzteil mehr als den Wert „Stopp“, sofort ausschalten und den Fehler suchen. Springt die Begrenzung an, zählt die Messung nicht.",
            "Beim Wärmetest zeigt das Multimeter mindestens 4,75 V. Dann ausschalten, die Klemmen ans Ende von Streifen 6 setzen, 5 V und GND, und noch einmal messen: wieder mindestens 4,75 V.",
            "Wärmetest zehn Minuten laufen lassen und danebenbleiben. Danach „Aus“, ausschalten, Stecker ziehen, eine Minute warten. Mit dem Handrücken prüfen: Keine Lötstelle, keine Litze und nicht die Sicherung ist heiß.",
        ],
        befehl=STROMTAFEL,
        hinweis="Warum 4,75 V? Das Netzteil darf laut Datenblatt selbst nur 4,75 V liefern. Verliert die Leitung höchstens 0,25 V, bekommt der Treiber auch dann seine 4,5 V. "
                "Das Programm rechnet jedes Bild auf höchstens 350 mA im Mittel für die LEDs herunter. Ohne diese Rechnung bräuchten 25 voll weiße LEDs rund 1,5 A.",
        warnung="Stromgrenze und Sicherung sind zwei verschiedene Dinge, keins ersetzt das andere. Nie zum Testen kurzschließen und nie die Grenze im Programm anheben.",
        bilder=[(Z.SPANNUNG, "Spannung dort messen, wo sie gebraucht wird."), (Z.STROM, "Gerechnete Werte, noch nicht gemessen."), 0, (Z.AMPERE, "Hier wird nichts heiß.")],
    ),
    # ---------------------------------------------------------------- Zusammenbau. Licht und Falltest kommen vor dem Netzteil
    neu(
        "leds", B, "LEDs aufkleben", werkzeug=("Prüfen",), teile=("03", "D01"),
        punkte=[
            "Streifen 1 rechts in die flache Führung kleben, 6 LEDs. Der Anfang liegt unten, die Daten laufen nach oben.",
            "Streifen 2 oben, 3 LEDs von rechts nach links. Streifen 3 links, 6 LEDs von oben nach unten.",
            "Streifen 4 unten, 3 LEDs von links nach rechts. Er sitzt 12 mm weiter vorn als die anderen.",
            "Streifen 5 vorn unter der Öffnung, 4 LEDs von rechts nach links. Streifen 6 darüber, 3 LEDs von links nach rechts. Beide genau nach der Zeichnung ausmessen und anzeichnen.",
        ],
        befehl=KLEBEBILD,
        hinweis="Rechts und links gelten von vorn gesehen. Direkt unter Streifen 6 sitzt später der USB-Stecker, dort zählt jeder halbe Millimeter. Bis zur Haube bleiben gerechnet 5 mm. Hast du die Teile neu gerechnet, stehen deine Maße im Terminal unter „kleben_mm“.",
        bilder=film("leds", "Streifen 1, rechts.", "Streifen 2 oben, Streifen 3 links.", "Streifen 4, unten.", "Streifen 5 und 6, vorn."),
    ),
    neu(
        "einbau", B, "Elektronik befestigen", werkzeug=("Prüfen",), teile=("02", "04", "06", "14", "21", "D01"),
        punkte=[
            "Funkplatine unten zwischen die zwei Ecken setzen. Dahinter kommen zwei bis drei Lagen Montageband, bis die Lücke von 2,5 mm gefüllt ist. Der USB-C-Anschluss zeigt nach vorn.",
            "Treiberplatine rechts flach auf die Platte des Trägers kleben, mit zwei Lagen Montageband, damit keine Lötspitze aufliegt. Reihe A liegt am Träger, die Litzen gehen kurz nach unten.",
            "Elko links mit Montageband befestigen. Er berührt keine Lötstelle.",
            "Fühler links in das kleine Fenster legen und seine Litzen mit Polyimidband halten. Angedrückt wird er erst, wenn das Netzteil sitzt.",
        ],
        hinweis="Die Litzen sind länger als nötig. Kürze sie stromlos oder lege sie flach hinter die Streifen, ohne Schlaufe nach außen. Die rote Ladeanzeige der Funkplatine kann ohne Akku flackern. Ein Stück schwarzes Klebeband darüber, sonst leuchtet nachts ein roter Punkt durch.",
        warnung="Alle Litzen müssen hinter den LEDs liegen. Eine Litze vor einer LED macht später einen Schatten.",
        bilder=film("einbau", "Funkplatine unten.", "Treiberplatine rechts.", "Elko links.", "Der Fühler liegt im Fenster."),
    ),
    neu(
        "licht", B, "Licht einstellen", "Pflicht", werkzeug=("Prüfen", "Foto"), teile=("03", "D01", "D02", "D03"),
        punkte=[
            "Boden ohne Netzteil anschrauben. USB-Verlängerung von hinten durch die leere Hülse schieben und vorn auf den Winkelstecker stecken. Haube aufsetzen, drehen und verriegeln wie bei der Passprobe.",
            "Labornetzteil mit 5,0 V und höchstens 0,7 A anschließen. Im dunklen Zimmer Warmweiß mit 40 % zeigen und die sechs Regler verstellen, bis Rand und Mitte gleich hell wirken. Die Lampe merkt sich die Werte.",
            "Von beiden Seiten, von oben und vom Bett aus ansehen. Kein heller Punkt blendet, der Stecker rechts neben der Mitte ist nicht als Schatten zu sehen.",
            "Rot mit 10 % zeigen und zehn Minuten im Dunkeln warten. Ist es noch zu hell, 5 % nehmen. Danach auch Grün ansehen.",
            "Die Werte aufschreiben. Sie gelten nur für dieses Filament und diese Haube. Dann „Aus“, Stecker ziehen und die Haube wieder abnehmen.",
        ],
        hinweis="Startwerte: rechts und links 70 %, oben 100 %, unten 45 %, vorn 14 %, vorn oben 8 %. Diese sechs Regler rechnen direkt in Lichtmenge, nur der Regler für die ganze Lampe in empfundener Helligkeit. Ganz gleichmäßig wird die Kugel nicht: Vor dem Knickschutz des USB-Kabels ist sie gerechnet gut halb so hell wie im Durchschnitt. Bei 5 % Rot bleibt Streifen 6 ganz dunkel.",
        warnung="Die Lampe liegt dabei auf dem Tisch. Das Netzteil ist noch nicht eingebaut. Eine Powerbank geht hier auch, sie begrenzt den Strom bei einem Fehler aber nicht zuverlässig.",
        bilder=[(Z.LICHT_AUFBAU, "5 V kommen von hinten durch die leere Hülse."), (Z.REGLER, "Ein Regler je Streifen."), (Z.BLICKE, "Aus allen Richtungen ansehen."), (Z.AUGE, "Erst die Augen gewöhnen."), (Z.NOTIZ, "Werte notieren.")],
    ),
    neu(
        "fall", B, "Falltest mit Attrappe", "Pflicht", werkzeug=("Prüfen", "Schutz"), teile=("20", "D01", "D02", "D03", "D07"),
        punkte=[
            f"Attrappe D07 drucken: {datei('00-attrappe')}. Buchse nach unten, 85 % Füllung. Sie soll 82 bis 90 g wiegen wie das echte Netzteil, sonst die Füllung ändern.",
            "Attrappe einbauen wie das Netzteil: Schaum auf die Stege, von hinten einschieben, Boden mit vier Schrauben. Winkelstecker in ihre Buchse stecken, Haube verriegeln. Kein Strom.",
            "Dreimal aus 80 cm Höhe auf Holzboden fallen lassen: auf die Kuppe, auf die Seite, auf den hinteren Rand. Schutzbrille auf.",
            "Nichts ist gerissen, die Haube sitzt, nichts klappert, keine Kante ist scharf. Haube abnehmen: Keine Lötstelle, keine Litze und kein Bauteil hat sich gelöst.",
            "Attrappe ausbauen. Ohne Strom messen: zwischen 5 V und Masse kein Dauerton. Dann mit der USB-Verlängerung ans Labornetzteil, 5,0 V und höchstens 0,3 A, und „Einzeln“ laufen lassen. Alle 25 LEDs leuchten noch.",
        ],
        hinweis="80 cm entsprechen einer Lampe, die beim Ausstecken aus der Hand rutscht. Was danach repariert oder neu gedruckt wird, wird noch einmal fallen gelassen.",
        warnung="Fällt die Lampe später mit echtem Netzteil herunter, kommt das Netzteil weg. Risse darin siehst du nicht.",
        bilder=[(Z.ATTRAPPE, "Die Attrappe ersetzt das Netzteil."), 0, (Z.FALL, "Drei Stürze."), (Z.HEIL, "Heil oder neu drucken."), (Z.LICHT_AUFBAU, "Zum Schluss noch einmal 5 V.")],
    ),
    neu(
        "boden", B, "Netzteil einsetzen", "Pflicht", werkzeug=("Schneiden", "Schrauben"), teile=("01", "11", "14", "20", "D01", "D02"),
        punkte=[
            "Silikonschaum in Streifen schneiden und innen auf die vorderen Stege kleben. Die Dicke steht auf der Seite „Messwerte eintragen“. Die Öffnung für USB bleibt frei.",
            "Netzteil von hinten einschieben, die USB-Buchse voran, bis der Schaum drückt. Dann links im Fenster den Fühler mit Polyimidband fest an das Netzteil drücken und das Band rundum ankleben.",
            "Boden über den Stecker fädeln. Der Schriftzug OBEN steht oben.",
            "Vier Senkschrauben über Kreuz handfest anziehen. Das Netzteil darf sich nicht bewegen, die Schraubenköpfe stehen nicht vor.",
        ],
        hinweis="Bei 4,4 mm Platte und 55 mm Länge bleiben 1,5 mm Platz, 2 mm Schaum werden um ein Viertel gedrückt. Ist das Netzteil danach locker, dickeren Schaum nehmen. Lässt sich der Boden nur mit Kraft anlegen, dünneren. Nie zwei Lagen übereinander.",
        warnung="Kein Klebstoff am Netzteil und keine Schraube in seinem Gehäuse.",
        bilder=film("boden", "Schaum auf die Stege.", "Netzteil hinein, dann den Fühler andrücken.", "OBEN steht oben.", "Über Kreuz anziehen."),
    ),
    neu(
        "stecker", B, "USB-Stecker verbinden", werkzeug=("Schneiden", "Prüfen"), teile=("07", "13", "21"),
        punkte=[
            "Winkelstecker bis zum Anschlag in die Buchse stecken. Das Kabel zeigt von vorn gesehen nach rechts.",
            "Kabel hinter dem Knickschutz in einem engen Bogen nach hinten legen, zur Treiberplatine. Seitlich steht es höchstens 1 cm über die Hülse hinaus. Nichts steht unter Zug.",
            "Stecker, Knickschutz und Kabel vorn mit einer Lage weißem Gewebeband umwickeln. Schwarz würde in der Kugel einen dunklen Fleck machen.",
        ],
        hinweis="Willst du später ein neues Programm aufspielen, ziehst du zuerst diesen Stecker und dann erst das USB-C-Kabel an.",
        bilder=film("stecker", "Bis zum Anschlag.", "Die Sicherung liegt hinter den LEDs.", "Weiß statt schwarz."),
    ),
    neu(
        "kontrolle", B, "Kontrolle vor der Haube", "Stopp", werkzeug=("Prüfen", "Foto"), teile=("11", "13", "14"),
        punkte=[
            "Rundum ansehen und ein Foto machen: nichts Blankes, nichts Loses, keine Litze am Rand. Die Sicherung ist eingelötet, der Fühler drückt am Netzteil an.",
            "Die drei Lücken am Rand des Trägers sind frei. Dort rasten gleich die Nasen der Haube ein.",
            "Rückseite: vier Schrauben fest, OBEN steht oben, zwischen den Stiften liegt nichts. Leicht schütteln, nichts klappert.",
        ],
        warnung="Ist etwas unklar, hier anhalten. Ab jetzt siehst du es nicht mehr.",
        bilder=film("kontrolle", "Einmal ganz herum.", "Drei Lücken für drei Nasen.", "Die Rückseite kommt gleich an die Wand."),
    ),
    neu(
        "haube", B, "Haube aufsetzen", "Pflicht", werkzeug=("Schrauben",), teile=("12", "D03"),
        punkte=[
            "Gewindestift hinten nach rechts drehen, bis er ansteht. Dann die Haube gerade von vorn aufsetzen. Der Ring auf der Rückseite zeigt die Lage zum Aufsetzen.",
            "Haube andrücken, bis sie rundum anliegt. Sie passt nur in einer von drei Lagen.",
            "Von vorn gesehen nach rechts drehen, 28° bis zum Anschlag. Von hinten steht die Haube jetzt am Punkt.",
            "Gewindestift nach links drehen, bis er ansteht. Danach an der Haube drehen und ziehen: Sie gibt weniger als einen halben Millimeter nach.",
        ],
        hinweis="Rund viereinhalb Umdrehungen, nur mit zwei Fingern am Schlüssel. Fest anziehen ist nicht nötig, der Stift steckt in einer Tasche der Haube und kommt nicht heraus, solange sie sitzt.",
        bilder=film("haube", "Gerade von vorn.", "Drei Nasen, drei Lücken.", "Nach rechts bis zum Anschlag.", "Links herum ist zu."),
    ),
    # ---------------------------------------------------------------- Versuchsplan für die Steckdose
    neu(
        "halt", F, "Hier anhalten", "Stopp", werkzeug=("Prüfen",), teile=("01",),
        punkte=[
            "Eingebaut ist genau das Mean Well NGE12E05-USB. Nur für dieses Netzteil ist der Betrieb in der geschlossenen Kugel geklärt. Mit einem anderen endet der Bau hier.",
            "Eine Elektrofachkraft kennt Konstruktion, Leitung, Sicherung und Material. Sie hält den Versuch für vertretbar und ist beim ersten Einstecken dabei.",
            "Alle Seiten davor sind abgehakt, auch Passprobe, Strom, Falltest und Kontrolle. Die Steckdose ist geprüft.",
        ],
        hinweis="Bis hierher war alles stromlos oder lief mit 5 V auf dem Tisch. Die nächsten vier Seiten sind keine Bauanleitung, sondern ein Versuchsplan, den ihr zusammen durchgeht.",
        warnung="Fehlt ein Punkt, kommt die Lampe nicht in die Steckdose. Ausprobieren kannst du sie weiter mit 5 V auf dem Tisch, ohne Netzteil, so wie beim Einstellen des Lichts.",
        bilder=[(Z.HALT, "Drei Bedingungen, keine davon ist verzichtbar."), 0, 0],
    ),
    neu(
        "einschalten", F, "Erstes Mal in der Steckdose", "Pflicht", werkzeug=("Prüfen",),
        punkte=[
            "Rückseite prüfen: Riegel zu, vier Schrauben fest, OBEN zeigt nach oben. Der Weg zur Raumsicherung ist frei.",
            "Die Raumsicherung ausschalten, gerade und ohne Kraft einstecken, wieder einschalten. Nur die Schrift OBEN zeigt, was oben ist: Der Eurostecker passt auch verkehrt herum. Stößt die Kugel irgendwo an, nicht drücken.",
            "Am Handy nacheinander Rot, Grün und Warmweiß zeigen, je eine Minute.",
            "Zehn Minuten danebenbleiben. Es summt nicht, riecht nicht, und die Haube berührt den Rahmen der Steckdose nicht. Dann „Aus“, Raumsicherung aus, ausstecken.",
        ],
        hinweis="Verkehrt herum sitzt die Kugel 18 mm höher und kann an einen Schalter stoßen. Sie ragt 82 mm vor die Steckdose, vor die Wand also rund 92 mm.",
        warnung="Nie mit offener Haube einstecken, auch nicht „nur kurz“.",
        bilder=film("einschalten", "Erst die Rückseite.", "Gerade einstecken.", "Farben am Handy wechseln.", "Zuhören, riechen, hinsehen."),
    ),
    neu(
        "waerme", F, "Wärme prüfen", "Stopp", werkzeug=("Fühler", "Foto"), teile=("01", "14"),
        punkte=[
            "Ausgesteckt die Haube abnehmen. Einen dünnen Messfühler neben den eingebauten ans Netzteil kleben, sein Draht geht durch einen unteren Schlitz im Träger und im Boden nach hinten hinaus. Einen zweiten oben außen auf die Haube, einen dritten einen Meter entfernt in die Zimmerluft. Haube schließen und verriegeln. Klemmt sie, liegt der Draht falsch.",
            "Einstecken, „Wärmetest“ starten und dabeibleiben. Alle zehn Minuten alle Werte aufschreiben, auch den eingebauten. Fertig ist der Test, wenn sich 30 Minuten lang nichts mehr als 0,5 °C ändert. Nach vier Stunden schaltet er sich ab. War die Kurve bis dahin nicht flach, ist er nicht bestanden.",
            "Umrechnen: gemessener Wert plus (25 minus Zimmertemperatur). Bestanden sind höchstens 60 °C am Netzteil und höchstens 45 °C auf der Haube. Das Zimmer hat dabei 18 bis 25 °C, wärmer als 25 °C wird nicht heruntergerechnet. Der eingebaute Fühler weicht höchstens 5 °C ab.",
            "Sofort abbrechen bei gemessenen 60 °C am Netzteil oder 45 °C auf der Haube, bei Geruch, Geräusch, „Fühler fehlt“ oder wenn die Lampe von selbst ausgeht. Raumsicherung aus, dann ausstecken.",
        ],
        hinweis="Beide Grenzen haben wir selbst gewählt, als Vorsicht. Sie beweisen nicht, dass Netzteil, Kleber und Filament das auf Dauer aushalten, das beurteilt die Fachkraft. Nach dem Test ausstecken, abkühlen lassen, Messdrähte entfernen, dann „Kontrolle“ und „Haube aufsetzen“ wiederholen.",
        warnung="Die Abschaltung im Programm ist keine sichere Trennung. Sie macht nur die LEDs dunkel, das Netzteil bleibt unter Spannung. Bricht die Datenleitung, können LEDs sogar ihre letzte Farbe behalten.",
        bilder=[(Z.FUEHLER_ORTE, "Zwei Messpunkte, dazu die Zimmerluft."), (Z.WAERME_KURVE, "Warten, bis die Kurve flach ist. Beispiel, keine Messung."), (Z.WAERME_RECHNEN, "Immer auf 25 °C umrechnen."), (Z.WAERME_AUS, "Beim kleinsten Zweifel aus.")],
    ),
    neu(
        "dauerlauf", F, "Dauerlauf am Tag", "Pflicht", werkzeug=("Prüfen",),
        punkte=[
            "Fünf Tage lang je acht Stunden leuchten lassen, zum Beispiel Rot mit 10 %. Immer ist ein Erwachsener da, abends wird ausgesteckt.",
            "Jeden Abend beim Ausstecken prüfen: Stifte und Steckdose sind sauber und nur handwarm, die Haube sitzt fest, die Rückseite ist unverändert.",
        ],
        hinweis="Das zeigt frühe Fehler, mehr nicht. Fünf gute Tage beweisen nicht, dass die Lampe Jahre hält.",
        bilder=[(Z.DAUER, "Fünf Tage unter Aufsicht."), 0],
    ),
    neu(
        "freigabe", F, "Freigabe", "Stopp", Z.STUFEN,
        punkte=[
            "Eingebaut ist das Mean Well NGE12E05-USB, ungeöffnet und unverändert. Dieses Netzteil darf in der geschlossenen Kugel laufen.",
            "Eine fachkundige Person hat die fertige Lampe als Steckdosen-Nachtlicht beurteilt und für gut befunden, nach IEC 60598-2-12 und EN IEC 60598-1.",
            "Wärme, Fall und Dauerlauf sind bestanden und mit Datum aufgeschrieben.",
            "Die endgültige Software läuft, mit sicherer Kopplung, gespeichertem Plan und Abschaltung bei Fehlern.",
        ],
        hinweis="Geklärt ist bisher nur das Netzteil, die anderen drei Punkte sind offen. Ob Riegel, Schrauben, Leitung, Material und Wärme zur Norm passen, entscheidet die Fachperson, nicht diese Anleitung. Gerechnet bringt die Lampe 0,11 Nm auf die Steckdose, erlaubt sind 0,25 Nm.",
        warnung="Solange ein Haken fehlt: nur unter Aufsicht, nicht über Nacht, nicht im Kinderzimmer. Verkaufen und verschenken schließt dieses Projekt bis dahin aus.",
        befehl='<div id="review"></div>',
    ),
    # ---------------------------------------------------------------- Alltag
    neu(
        "wechseln", A, "Haube wechseln", werkzeug=("Stromlos", "Schrauben"), teile=("12", "D03"),
        punkte=[
            "Lampe ausstecken. Von vorn kommt niemand an den Riegel.",
            "Hinten den Gewindestift nach rechts drehen, bis er ansteht. Dann nicht weiter daran drehen: Ohne Haube lässt er sich nach links ganz herausschrauben.",
            "Haube von vorn gesehen nach links drehen, 28°, und gerade abziehen.",
            "Neue Haube aufsetzen, nach rechts bis zum Anschlag drehen, Gewindestift nach links bis zum Anschlag.",
        ],
        hinweis="Heute gibt es nur die Kugel. Später sind andere Formen auf demselben Fuß möglich. Nach dem Wechsel die sechs Lichtregler neu einstellen. Abwischen nur ausgesteckt, mit einem trockenen Tuch.",
        bilder=film("wechseln", "Zuerst ausstecken.", "Rechts herum ist offen.", "Nach links drehen und abziehen.", "Aufsetzen, drehen, verriegeln."),
    ),
    neu(
        "verbinden", A, "Mit dem Cassetto verbinden", bild=Z.VERBINDEN,
        punkte=[
            "Geplant: Noch vor dem Einstecken in der Eltern-App „Nachtlicht hinzufügen“ antippen und den Code auf der Rückseite scannen. In der Steckdose ist er verdeckt. Jede Lampe hat ihren eigenen Code, sonst könnte sie jeder in der Nähe übernehmen.",
            "Geplant: WLAN im Alltag, Bluetooth zum Einrichten und wenn das WLAN ausfällt. Den Plan für die nächste Nacht speichert die Lampe selbst.",
            "Geplant: Farbe, Helligkeit, Bewegung und „Rot in der Nacht“ in der Eltern-App. Auf „Ausprobieren“ kannst du das schon durchspielen.",
        ],
        hinweis="Das geht noch nicht. Ein erstes Programm mit WLAN und die Karte in der Eltern-App gibt es, beide liefen aber nur am Rechner, und die Karte ist ausgeschaltet. Bluetooth und Updates fehlen. Bis dahin steuerst du die Lampe über ihre Testseite. Wie alles zusammenspielen soll, steht im "
                '<a href="../nachtlicht.html#funk">Konzept</a>.',
    ),
    neu("fehler", A, "Fehler finden", werkzeug=("Stromlos", "Messen"),
        warnung="Zuerst ausstecken, abkühlen lassen, Haube abnehmen und das Netzteil ausbauen. Widerstände messen, löten und Sicherung tauschen nur ohne Strom. Zum Ausprobieren danach Labornetzteil mit 5,0 V und höchstens 0,3 A. In der Steckdose bleibt die Haube immer zu."),
]

_nummer = {p["id"]: f"{i:02d}" for i, p in enumerate(SEITEN, 1)}
_titel = {p["id"]: p["titel"] for p in SEITEN}
FEHLER_SEITE = '<div class="f-liste">' + "".join(
    f'<section><h2>{was}</h2><p><b>Grund</b>{grund}.</p><p><b>Lösung</b>{tun}.</p><a class="goto" href="#{seite}" aria-label="Seite {_nummer[seite]} · {_titel[seite]}">Seite {_nummer[seite]}</a></section>'
    for was, grund, tun, seite in FEHLER) + "</div>"
EIGENE = {"ausprobieren": AUSPROBIEREN, "werte": WERTE_SEITE, "fehler": FEHLER_SEITE}

STIL_EIGEN = """
.m3d-row .m3d-wechsel{padding:9px 14px;font-size:14px;border-width:1.5px}
.z-seite{display:grid;grid-template-columns:minmax(0,1.35fr) minmax(0,1fr);gap:0 5%;align-items:start;padding-top:22px}
.z-links{position:sticky;top:8px}
.zimmer{position:relative;height:clamp(330px,38vw,520px);border-radius:8px;overflow:hidden;background:#1b1512}
.zimmer canvas{position:absolute;inset:0;width:100%;height:100%;display:block;cursor:grab;touch-action:pan-y;outline-offset:-5px;user-select:none;-webkit-user-select:none}
.zimmer canvas:active{cursor:grabbing}
.zimmer .aus{display:none;position:absolute;inset:0;place-items:center;padding:24px;color:#fff;text-align:center}.zimmer.ohne .aus{display:grid}.zimmer.ohne canvas{display:none}
.z-uhr{position:absolute;left:12px;top:12px;background:#fff;border-radius:5px;padding:6px 11px;font:700 20px/1 var(--mono)}
.z-bahn{display:grid;grid-template-columns:46px 1fr;gap:14px;align-items:center;margin-top:14px}
.z-bahn .z-spiel{width:46px;height:40px;padding:0}
.z-strecke{position:relative;height:40px}
.z-leiste{position:absolute;left:0;right:0;top:9px;height:22px;border:1.5px solid;border-radius:5px;overflow:hidden;background:#fff}
.z-leiste i{position:absolute;top:0;bottom:0}.z-leiste .rot{background:#e5261a}.z-leiste .gruen{background:#23b152}.z-leiste .uebergang{background:linear-gradient(90deg,#e5261a,#23b152);min-width:3px}.z-leiste .eigen{background:#ffc27a}
.z-leiste .funk{top:auto;height:7px;background:repeating-linear-gradient(45deg,#111 0 3px,#fff 3px 6px)}.z-leiste .funk span{display:none}
.z-zeit{position:absolute;inset:0;width:100%;height:40px;margin:0;appearance:none;-webkit-appearance:none;background:none;cursor:pointer}
.z-zeit::-webkit-slider-thumb{-webkit-appearance:none;width:15px;height:38px;border-radius:5px;background:#111;border:2px solid #fff;box-shadow:0 0 0 1.5px #111}
.z-zeit::-moz-range-thumb{width:12px;height:34px;border-radius:5px;background:#111;border:2px solid #fff;box-shadow:0 0 0 1.5px #111}
.z-stunden{display:flex;justify-content:space-between;margin:4px 0 0 60px;font:700 12px/1 var(--mono);color:#444}
.z-satz{min-height:3em;margin:14px 0 4px;font-size:18px;line-height:1.45;font-weight:700}
.z-hinweis{margin-top:8px;font-size:14px;line-height:1.5;color:#444}
.z-rechts .kit{margin:26px 0 4px}.z-rechts section:first-child .kit{margin-top:0}
.z-zeile{display:flex;align-items:center;justify-content:space-between;gap:12px 18px;padding:13px 0;border-bottom:1px solid var(--line);flex-wrap:wrap}
.z-zeile>span{flex:1 1 60%;min-width:0}.z-zeile small{display:block;margin-top:2px;font-size:14px;line-height:1.4;color:#444}
.z-zeile .z-schalter{flex:none}
.z-schalter{position:relative;width:52px;height:30px;padding:0;border-radius:16px;border-width:1.8px;background:#fff}
.z-schalter:before{content:"";position:absolute;left:3px;top:3px;width:20.4px;height:20.4px;border-radius:50%;background:#111}
.z-schalter[aria-checked=true],.z-schalter[aria-checked=true]:not(:disabled):hover{background:#111}.z-schalter[aria-checked=true]:before{left:25px;background:#fff}
.z-schalter[aria-checked=false]:not(:disabled):hover{background:var(--soft)}
.z-seite .set{display:inline-flex;border:1.5px solid;border-radius:7px;padding:3px;gap:3px;background:#fff;flex-wrap:wrap}
.z-seite .set button{border:0;border-radius:4px;padding:8px 12px;font-size:14px;white-space:nowrap}.z-seite .set button[aria-pressed=true]{background:#111;color:#fff}
.z-zeiten{justify-content:flex-start;gap:12px 26px}.z-zeiten label{display:flex;align-items:center;gap:10px;font-weight:700}
.z-zeiten input{font:700 16px/1 var(--mono);padding:8px;border:1.5px solid;border-radius:6px;background:#fff}
.z-eigen{display:grid;gap:14px;padding:14px 0}.z-eigen .set{justify-self:start}
.z-regler{display:grid;grid-template-columns:92px 1fr 52px;gap:12px;align-items:center;font-weight:700}.z-regler input{width:100%;margin:0;accent-color:#111}.z-regler output{font:700 14px/1 var(--mono);text-align:right}
.w-seite{display:grid;grid-template-columns:minmax(0,1.15fr) minmax(0,1fr);gap:0 6%;align-items:start}
.w-felder .lead{max-width:none;margin:22px 0 0;font-size:19px;line-height:1.45;font-weight:400;letter-spacing:0}
.w-feld{display:grid;grid-template-columns:1fr 82px auto 104px;gap:4px 10px;align-items:center;padding:11px 0;border-bottom:1px solid var(--line);cursor:text}
.w-feld small{display:block;font-size:14px;line-height:1.4;color:#444}.w-feld i{font-style:normal}.w-feld em{white-space:nowrap;font:700 12px/1.3 var(--mono);text-align:right;color:#444}
.w-feld input{width:100%;font:700 17px/1 var(--mono);padding:10px 8px;border:1.5px solid;border-radius:6px;text-align:right;background:#fff}
.w-feld input::placeholder{color:#767676;font-weight:400}.w-feld.neu input{background:#111;color:#fff}.w-feld.falsch input{outline:3px double #111;outline-offset:2px}
.w-klebt{position:sticky;top:14px;border:1.8px solid;border-radius:8px;padding:4px 20px 20px;margin-top:24px}.w-klebt .kit{margin-top:14px}
.w-urteil{font-size:21px;line-height:1.3;font-weight:850;letter-spacing:-.02em}.w-text{margin-top:10px;font-size:15px;line-height:1.5}.w-befehl .command{margin:16px 0}.w-klebt .task{margin-top:14px;padding:14px 0 0;border-top:1px solid var(--line)}
.tafel{overflow-x:auto;margin:20px 0}.tafel table{width:100%;border-collapse:collapse;font-size:15px;line-height:1.4}.tafel caption{text-align:left;font-weight:850;padding-bottom:8px}
.tafel th,.tafel td{padding:8px 12px 8px 0;border-bottom:1px solid var(--line);text-align:left;vertical-align:top}.tafel thead th{font:700 12px/1.3 var(--mono);border-bottom:1.8px solid}.tafel tbody th{white-space:nowrap}
@media(max-width:560px){.tafel table{font-size:14px}.tafel th,.tafel td{padding-right:8px}.tafel thead th{font-size:11px;letter-spacing:-.03em}.tafel tbody th{white-space:normal}}
.kleben{display:block;width:100%;height:auto;margin:18px 0;border:1.5px solid var(--line);border-radius:8px}
.m3d-teil{font:inherit;font-size:14px;padding:8px 10px;border:1.5px solid;border-radius:7px;background:#fff;color:#111;max-width:100%}
.z-fehler:not(:empty){margin-top:10px;font-weight:700}
a.gesperrt{text-decoration:line-through;color:#444;cursor:not-allowed}
.w-klebt .task:has(input:disabled){opacity:.55}
.f-liste{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,330px),1fr));gap:0 5%;padding-top:14px}
.f-liste section{display:grid;grid-template-columns:1fr auto;gap:8px 14px;align-content:start;padding:18px 0;border-bottom:1px solid var(--line)}
.f-liste h2{grid-column:1/-1;margin:0;font-size:19px;line-height:1.25;letter-spacing:-.02em}.f-liste p{grid-column:1;font-size:15px;line-height:1.45}.f-liste p b{display:block;font:700 11px/1.5 var(--mono);letter-spacing:.06em;text-transform:uppercase;color:#444}
.f-liste .goto{grid-column:2;grid-row:2/4;align-self:end}
@media(max-width:860px){.z-seite,.w-seite{grid-template-columns:minmax(0,1fr)}.w-klebt{position:static}}
@media(max-width:860px) and (min-height:600px){.z-links{display:contents}.zimmer{position:sticky;top:0;z-index:2;height:min(76vw,38vh);border-radius:0;margin:0 -17px}}
@media(max-width:720px){.w-feld{grid-template-columns:1fr 78px auto}.w-feld em{grid-column:1/-1;text-align:left}.z-seite .set{display:flex}.z-seite .set button{flex:1 1 auto;padding:9px 6px;font-size:13.5px}}
@media print{.zimmer,.z-bahn,.z-stunden,.w-befehl{display:none!important}}
"""

SKRIPT_EIGEN = """// Ausprobieren: Das Zimmer rechnet nur, solange die Seite offen ist.
{
 const seite=byId('ausprobieren');let zimmer=null;
 function schau(){
  if(current!==seite){if(zimmer)zimmer.stop();return}
  if(!zimmer){try{laden('m3d-three','m3d-zimmer');zimmer=window.nachtlichtZimmer()}catch(error){console.warn('Zimmer',error);seite.querySelector('.zimmer').classList.add('ohne');return}seite.zimmer=zimmer}
  zimmer.start();
 }
 window.addEventListener('hashchange',()=>setTimeout(schau));setTimeout(schau,60);
}
// Messwerte: vergleicht mit den Grenzen der fertigen Dateien und schreibt den Befehl für das CAD-Skript.
{
 const seite=byId('werte'),felder=[...seite.querySelectorAll('.w-feld input')],urteil=seite.querySelector('.w-urteil'),text=seite.querySelector('.w-text'),befehl=seite.querySelector('.w-befehl'),pre=befehl.querySelector('pre'),anfang=pre.textContent,schaum=seite.querySelector('.w-schaum'),haken=byId('werte-c0');
 state.werte=state.werte||{};
 const zahl=v=>Number(v.trim().replace(',','.')),feld=n=>felder.find(f=>f.name===n),w=n=>feld(n).value.trim()?zahl(feld(n).value):+feld(n).dataset.vor,komma=v=>String(Math.round(v*100)/100).replace('.',',');
 // Steckdose, Stecker und Kabel dürfen kleiner sein als in der Zeichnung, das Netzteil nicht
 const lose=n=>/^(stecker|knick|kabel|rahmen)/.test(n);
 const links=[...document.querySelectorAll('a[href$=".3mf"]')].map(a=>[a,a.getAttribute('href')]);
 function sperre(zu){for(const [a,href] of links){a.classList.toggle('gesperrt',zu);if(zu){a.removeAttribute('href');a.title='Passt nicht zu deinen Messwerten'}else{a.setAttribute('href',href);a.removeAttribute('title')}}}
 function rechne(){
  const neu=[],falsch=[],leer=[],grund=[];let ende='';
  for(const f of felder){
   const zeile=f.closest('.w-feld'),name=zeile.querySelector('b').textContent,v=f.value.trim(),z=zahl(v),vor=+f.dataset.vor;
   zeile.classList.remove('neu','falsch');
   if(!v){leer.push(name);continue}
   if(!Number.isFinite(z)||(f.name==='rahmen'?z<0||z>8:Math.abs(z/vor-1)>(lose(f.name)?.6:.15))){zeile.classList.add('falsch');falsch.push(name);continue}
   if(z>+f.dataset.bis||z<+f.dataset.von&&!lose(f.name)){zeile.classList.add('neu');neu.push(name)}
  }
  const luft=60.9-w('platte_t')-w('laenge');
  if(!falsch.length){
   // Was einzeln passt, kann zusammen stören
   if(w('platte_t')+w('laenge')>59.901)ende='Platte und Länge ergeben zusammen '+komma(w('platte_t')+w('laenge'))+' mm. Mehr als 59,9 mm passen nicht in die Kugel. Miss noch einmal nach.';
   else if(w('rahmen')>1.5)ende='Der Rahmen steht zu weit vor. Auf dieser Steckdose würde die Lampe am Rahmen anstoßen.';
   if(luft>2.401)grund.push('Vor dem Netzteil bliebe zu viel Luft.');
   if(w('hoehe')/2-w('platte_h')<-7.001)grund.push('Die Platte reicht zusammen mit der Höhe zu weit nach unten.');
   if(w('stift_y')+w('hals_h')/2>16.701||w('stift_y')-w('hals_h')/2<1.299)grund.push('Der Eurostecker stößt am Ausschnitt im Boden an.');
   if(w('usb_y')+w('stecker_h')/2>14.601)grund.push('Der USB-Stecker kommt dem oberen LED-Streifen zu nahe.');
   // Abstand zur Haube wie im CAD-Skript: Innenradius 48,4 mm. Ein längeres Netzteil schiebt die neu gerechnete Kugel nach vorn
   const vorn=w('platte_t')+w('laenge'),b=w('stecker_b')/2,abstand=mitte=>48.4-Math.max(Math.hypot(b,w('usb_y')+w('stecker_h')/2,vorn+w('stecker_t')-mitte),Math.hypot(w('knick_l')-b,Math.hypot(w('usb_y'),vorn+w('knick_z')-mitte)+w('knick_d')/2));
   if(!ende&&abstand(32+Math.max(0,vorn-59.4))<1.045)ende='Dieses USB-Kabel ist zu groß für die Kugel. Zwischen Stecker und Haube bliebe weniger als 1 mm. Nimm das Kabel aus der Teileliste.';
   else if(abstand(32)<1.045)grund.push('Der USB-Stecker kommt der Haube zu nahe.');
  }
  const rest=leer.length?' Noch offen: '+leer.length+' von '+felder.length+' Maßen.':'';
  befehl.hidden=schaum.hidden=true;let gut=false,eigene=false;
  if(falsch.length){urteil.textContent='Bitte prüfen';text.textContent=falsch.join(', ')+': Dieser Wert kann nicht stimmen. In Millimetern eingeben, zum Beispiel 28,2.';eigene=true}
  else if(ende){urteil.textContent='Passt nicht';text.textContent=ende;eigene=true}
  else if(neu.length||grund.length){
   urteil.textContent='Neue Druckdaten nötig';eigene=true;gut=!leer.length;
   text.textContent=(neu.length?neu.join(', ')+(neu.length>1?' liegen':' liegt')+' außerhalb der Grenzen. ':'')+(grund.length?grund.join(' ')+' ':'')+'Die fertigen Dateien passen nicht.'+rest;
   pre.textContent=anfang+felder.filter(f=>f.value.trim()&&zahl(f.value)!==+f.dataset.vor).map(f=>f.name+'='+zahl(f.value)).join(' ');befehl.hidden=false;
   schaum.hidden=!!leer.length;schaum.textContent='Schaum vor dem Netzteil: 2 mm dick. Die neuen Teile lassen dafür 1,5 mm Platz.';
  }
  else if(leer.length===felder.length){urteil.textContent='Noch keine Werte';text.textContent='Miss das Netzteil, den USB-Stecker und die Steckdose.'}
  else if(leer.length){urteil.textContent='Bis hier passt es';text.textContent='Alle eingetragenen Werte liegen in den Grenzen.'+rest}
  else{
   gut=true;urteil.textContent='Rechnerisch passt es';text.textContent='Du kannst die fertigen Dateien drucken. Fang mit der Passprobe an, sie entscheidet.';
   schaum.hidden=false;schaum.textContent='Schaum vor dem Netzteil: '+(luft<=1.601?2:3)+' mm dick. Dort bleiben '+komma(luft)+' mm Platz.';
  }
  sperre(eigene);haken.disabled=!gut;if(!gut)loese([haken]);
 }
 // Neue Maße machen alte Haken ungültig: den für die Werte und die der Passprobe
 function loese(boxen){let da=false;for(const b of boxen)if(b.checked){b.checked=state.checked[b.id]=false;da=true}if(da){save();showStats()}}
 for(const f of felder){f.value=state.werte[f.name]||'';f.addEventListener('input',()=>{state.werte[f.name]=f.value;save();loese([haken,...byId('passprobe').querySelectorAll('input[type=checkbox]')]);rechne()})}
 rechne();
}
"""

# Vergleich mit den Vorgaben im CAD-Skript, damit beides nicht auseinanderläuft.
_cad = json.loads((hier.parent / "druck" / "pruefung.json").read_text(encoding="utf-8"))["werte"]
for _titel_, _felder in WERTE:
    for _key, _, _vor, _von, _bis, _ in _felder:
        assert ({**_cad["netzteil"], **_cad["umgebung"]})[_key] == _vor and _von <= _vor <= _bis, (_key, _vor)
