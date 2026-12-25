"""Inhalt der Bauanleitung für das Originalgehäuse. `anleitung_buendeln.py original` macht daraus die Seite.

Aufbau wie in ../schritte.py: alt(…) übernimmt eine Seite aus ../grundlage.html, neu(…) ist eine eigene.
Erst kommt das Grundgerät, wie Emiel Janson es im Video baut, danach die Erweiterung mit Licht und Sensoren.
Zu den Seiten mit Film gibt es je Aufgabe ein Standbild in bilder/, siehe standbilder.cjs.
"""

import base64
import importlib.util
from pathlib import Path

hier = Path(__file__).resolve().parent
_spec = importlib.util.spec_from_file_location("gemeinsam", hier.parent / "schritte.py")
gemeinsam = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(gemeinsam)
alt, neu, altbild, t, box, line, icon = (getattr(gemeinsam, n) for n in ("alt", "neu", "altbild", "t", "box", "line", "icon"))
_befehl = gemeinsam._befehl
STIL, SKRIPT = gemeinsam.STIL, gemeinsam.SKRIPT

VIDEO = "https://www.youtube.com/watch?v=4tn8OtKkvs8"
MODELL = "https://makerworld.com/en/models/2692843-distraction-free-spotify-player-for-kids"
extern = lambda href, text: f'<a target="_blank" rel="noopener noreferrer" href="{href}">{text}</a>'


def film(slug, *texte):
    """Standbilder zu einem Film, eins je Aufgabe."""
    out = []
    for n, text in enumerate(texte, 1):
        file = hier / "bilder" / f"{slug}-{n}.webp"
        art = t(320, 205, f"Bild {n}", 30)
        if file.exists():
            art = f'<image width="640" height="410" href="data:image/webp;base64,{base64.b64encode(file.read_bytes()).decode()}"/>'
        out.append((art, text))
    return out


# ---------------------------------------------------------------- Teile

KURZ = {
    "01": "Pi", "02": "Display", "03": "Audio-HAT", "04": "microSD", "05": "Gehäuse", "06": "USB-C-Buchse",
    "07": "Netzteil", "08": "Lagesensor", "09": "LED-Streifen", "10": "Treiber", "11": "100 nF", "12": "470 µF",
    "13": "10 kΩ", "14": "100 Ω", "15": "Lochraster", "16": "Buchsenleiste", "17": "Stiftleiste",
    "18": "Sicherungshalter", "19": "Sicherung LED", "20": "Signallitze", "21": "Litze 0,5 mm²",
    "22": "Schrumpfschlauch", "23": "Klimasensor", "24": "Uhr", "25": "Knopfzelle", "26": "Abstandshalter",
}
BEGRIFFE = [
    (r"Schale", "05", False), (r"Buchse", "06", True), (r"Netzteil", "07", False), (r"Lautsprecherbox(?:en)?", "03", False),
    (r"Audio-HAT|HAT", "03", False), (r"Schrumpfschlauch", "22", True), (r"microSD-Karte|Zielkarte", "04", True),
    (r"IIS2DULPX|Lageplatine|Lagesensor", "08", False), (r"SK9822|Streifen", "09", True), (r"DIP-14|Treiber", "10", True),
    (r"100 nF", "11", True), (r"470 µF|Elko", "12", True), (r"10 kΩ", "13", True), (r"100 Ω", "14", True), (r"Lochraster", "15", True),
    (r"Buchsenleiste", "16", True), (r"Drei Stifte", "17", True), (r"Sicherungshalter", "18", False), (r"SHT45", "23", False),
    (r"DS3231|ADA5188", "24", False), (r"Knopfzelle|CR1220", "25", False), (r"M2,5-Abstandshaltern?", "26", False),
    (r"Display", "02", True), (r"Pi(?: 3)?", "01", True),
]
TEILE_NEU, DRUCKTEILE, TEILE_OHNE = [], [], ()
UMBAU = "Erweiterung"
TEILE_TEXT = {
    "03": [("Im Set: zwei Lautsprecherboxen, 100 × 45 × 21 mm", "Im Set: zwei Lautsprecherboxen, 100 × 45 × 21 mm. Du brauchst eine")],
    "05": [("Unverändert · Druck nach Aufwand", "3MF unverändert drucken · Kosten nach Aufwand")],
    "22": [("Sortiment · 100 Teile", "Zwei Stück schon fürs Grundgerät, siehe Stromkabel · 100 Teile")],
}
ORDNUNG = ["Grundgerät", "Erweiterung", "Optional"]


def preise(summen, gesamt):
    return [
        ("Alle", f"{gesamt} mit Erweiterung"), ("Grundgerät", summen["Grundgerät"] + " + Druck"),
        ("Erweiterung", summen["Erweiterung"]), ("Optional", "Extras nach Bedarf"),
    ]


# ---------------------------------------------------------------- Rahmen der Seite

START_LINKS = [
    ("#teile", "Teile prüfen"), ("#werkzeug", "Werkzeug prüfen"), ("#sicherheit", "Zuerst lesen: Sicherheit"),
    ("#umbau", "Schon gebaut? Licht und Sensoren"), ("../bauanleitung-akku/index.html", "Größeres Gehäuse mit Akku, Entwurf"),
]
TAUSCH_SEITE = [
    ("const store='cassetto.aufbau.original.v2';", "const store='cassetto.aufbau.original.v3';"),
    ('<a class="long" href="#budget">Strombudget</a>', '<a class="long" href="#umbau">Erweiterung</a>'),
]
ENDE = (
    "Die Häkchen liegen nur in diesem Browser. Gehäuse und Ablauf: Mello von Emiel Janson, CC BY-NC-SA. Schale aus seiner STEP-Datei, "
    "Bauteile vereinfacht. Teile und Preise vom 25.12.2026."
    f'{extern(MODELL, "Druckdaten bei MakerWorld ↗")}{extern(VIDEO, "Video von Emiel ↗")}'
    '<a href="../hardware-umbau.html">Hardwareplan und Quellen ↗</a><a href="../../README.md">README ↗</a>'
)
# Die Erweiterung ist freiwillig und zählt am Ende nicht als offen.
PFLICHT = "['Pflicht','Stopp'].includes(p.dataset.kind)&&p.dataset.group!=='Erweiterung'"

# ---------------------------------------------------------------- Zeichnungen und Befehle

PLATZ = altbild(
    "platz",
    ('<rect x="288" y="310" width="64" height="25" rx="4" fill="white" /><circle cx="307" cy="322" r="7" fill="#111" /><circle cx="332" cy="322" r="7" fill="#111" />',
     box(150, 300, 340, 40, 4) + t(320, 326, "Lautsprecherbox", 17) + box(502, 310, 40, 25, 4)
     + '<circle cx="514" cy="322" r="6" fill="#111"/><circle cx="530" cy="322" r="6" fill="#111"/>'),
    ('<path d="M338 324L432 388" fill="none" /><circle cx="338" cy="324" r="3" fill="#111" /><circle cx="432" cy="388" r="19" fill="#111" /><text x="432" y="394"',
     '<path d="M530 326L560 388" fill="none"/><circle cx="560" cy="388" r="19" fill="#111" /><text x="560" y="394"'),
)

_adern = lambda x: line(f"M{x} 172V236M{x + 34} 172V236", 4)
MONO = (
    box(70, 60, 200, 112, 8) + t(170, 124, "Audio-HAT", 22) + box(130, 236, 90, 0.1, 0)
    + t(120, 206, "LP", 18, "end") + t(196, 206, "LN", 18, "start") + _adern(136)
    + '<g transform="translate(62 240) scale(1.25)"><rect width="174" height="73" rx="9" fill="white"/><circle cx="49" cy="36" r="28" fill="white"/>'
    '<circle cx="49" cy="36" r="12" fill="url(#hatch)"/><circle cx="125" cy="36" r="28" fill="white"/><circle cx="125" cy="36" r="20" fill="white"/></g>'
    + t(470, 88, "links", 24) + t(470, 200, "rechts", 24)
    + line("M400 80H290", 3.8, True) + line("M400 192Q340 192 290 130", 3.8, True)
    + t(470, 300, "Beide Kanäle", 22) + t(470, 328, "aus einer Box", 22)
)
MONO_BEFEHL = _befehl(
    "sudo amixer -c wm8960soundcard sset 'DAC Mono Mix' Mono\n"
    "sudo alsactl store wm8960soundcard\n"
    "sudo speaker-test -D plughw:wm8960soundcard -c 2 -t wav -l 1"
)
_licht = gemeinsam.LICHTAPP
assert _licht.count("G=150") == 1
LICHTAPP = _licht.replace("G=150", "G=50")
LAST = gemeinsam.LAST
_karte = gemeinsam._lichtkarte("Sockellicht", schein=False)
LICHTKARTE = _karte[:_karte.index('<g transform="translate(254 34)')] + '<g transform="translate(300 74) scale(.62)"><use href="#shell-closed"/></g>'

MESSGERAET = (
    icon("netzteil", 30, 120, 2) + box(236, 130, 128, 92, 9) + t(300, 170, "1,40 A", 24) + t(300, 200, "5,08 V", 24)
    + line("M178 176H228", 3.8, True) + line("M372 176H422", 3.8, True)
    + '<circle cx="478" cy="176" r="48" fill="white"/><rect x="444" y="162" width="68" height="28" rx="14" fill="white"/><rect x="456" y="172" width="44" height="8" rx="4" fill="#111"/>'
    + t(300, 262, "Messgerät", 18) + t(478, 262, "Buchse am Gerät", 18) + t(320, 340, "höchstens 1,85 A", 26)
)

V, G, Z, B, S, P, X = "Vorbereiten", "Gehäuse", "Zusammenbau", "Inbetriebnahme", "Software", "Prüfen", "Erweiterung"

SEITEN = [
    neu(
        "start", V, "Cassetto", bild='<g transform="translate(92 14) scale(0.91)"><use href="#shell-closed"/></g>',
        text="Vom Originalgehäuse bis zur ersten Geschichte.",
        hinweis=f'Baut stark auf {extern("https://github.com/emieljanson/mello", "Mello von Emiel Janson ↗")} auf. Danke, Emiel! Gehäuse und Ablauf stammen von dort, '
                f'hier siehst du ihn beim Bauen: {extern(VIDEO, "Video ↗")}. Diese Anleitung steht wie das Gehäuse unter CC BY-NC-SA.',
        warnung="Nur für Erwachsene mit etwas Löterfahrung. Ein Netzteil mit 5 V und 2 A speist alles über die Buchse hinten.",
    ),
    neu(
        "teile", V, "Teileübersicht",
        hinweis="Preise je Zeile für ganze Packungen, geprüft am 25.12.2026. Versand, Werkzeug, Druck, Heißkleber und Lötzinn kommen hinzu. "
                "Die Teile 08 bis 26 gehören zur Erweiterung mit Licht und Sensoren. Fürs Grundgerät brauchst du davon nur etwas Schrumpfschlauch.",
        warnung="Beim Audio-HAT das Set mit Lautsprecher bestellen. Es gibt ihn auch ohne. Bei einem Pi 3B+ statt 3B den Strombedarf neu messen.",
    ),
    neu(
        "werkzeug", V, "Werkzeugübersicht",
        hinweis="Die Zahlen führen zu den Seiten, auf denen du das Werkzeug brauchst. Was „Erweiterung“ trägt, brauchst du für das Grundgerät nicht.",
    ),
    alt(
        "sicherheit", V,
        punkte=[
            "Nur Erwachsene. Kinder fernhalten. Netzteil geschlossen lassen. Nur am 5-V-Teil arbeiten.",
            "Vor jeder Arbeit innen herunterfahren: am Handy in der Eltern-App unter „Gerät“ ganz unten zweimal auf „Herunterfahren“ tippen. Warten, bis „Jetzt darf der Strom weg“ erscheint, dann hinten ausstecken.",
            "Nur die hintere USB-C-Buchse speist ein. Micro-USB am Pi bleibt immer frei, auch zum Testen.",
            "Lötkolben und Heißklebepistole nie über dem Display ablegen. Heißkleber braucht rund eine Minute zum Abkühlen.",
        ],
        warnung="Der Strom über die Stifte umgeht die Sicherung des Pi. Bei Wärme, Geruch oder flackerndem Bild sofort ausstecken. Ist die App nicht erreichbar, per SSH herunterfahren und 30 s warten:",
    ),
    neu(
        "ueberblick", V, "Was wohin kommt", teile=("01", "02", "03", "05", "06"),
        punkte=[
            "<b>A</b> Schale aus einem Stück. Oben offen, vorn das Gitter.",
            "<b>B</b> USB-C-Buchse in der Rückwand. Ihr Kabel teilt sich zum Display und zum Pi.",
            "<b>C</b> Eine Lautsprecherbox innen am Gitter.",
            "<b>D</b> Display mit Pi und Audio-HAT auf der Rückseite. Es liegt oben im Rahmen und ist zugleich der Deckel.",
        ],
        hinweis="Alles drehbar und zum Auseinanderziehen: das 3D-Modell auf der ersten Seite.",
        bilder=film("ueberblick", "A · Die Schale, gedruckt in einem Stück.", "B · Buchse und Stromkabel.", "C · Lautsprecherbox hinter dem Gitter.", "D · Display, Pi und Audio-HAT als ein Stapel."),
    ),
    # ---------------------------------------------------------------- Gehäuse
    alt(
        "druck", G, titel="Gehäuse drucken",
        punkte=[
            f'{extern(MODELL, "Mello von Emiel Janson")} bei MakerWorld laden und die 3MF-Datei in Originalgröße öffnen. Die Standfläche liegt auf dem Druckbett.',
            "Die Einstellungen so lassen: PLA, 0,2 mm Schichten, 2 Wände, 15 % Gyroid und die schon gesetzten Baumstützen.",
            "Stützen entfernen. Alle 85 Löcher im Gitter und die Bohrung Ø 12 mm in der Rückwand müssen frei sein.",
            "Displayglas ohne Kraft probeweise oben auflegen. Es liegt rundum auf und klemmt nicht. Danach wieder zur Seite legen.",
        ],
        hinweis="Die Maße der Schale stehen auf der nächsten Seite. Die Schale nicht nachbohren und nicht skalieren.",
    ),
    alt("profil", G, titel="Maße der Schale"),
    # ---------------------------------------------------------------- Zusammenbau
    alt(
        "quelle", Z, titel="Buchse und Netzteil prüfen", teile=("06", "07"), werkzeug=("Messen",),
        punkte=[
            "Eine Buchse aus dem Beutel nehmen. Die blanken Enden ihrer zwei Adern dürfen sich nie berühren.",
            "Netzteil einstecken und an die Buchse stecken. Mit dem Multimeter messen: Rot ist Plus, Schwarz ist Minus, dazwischen 4,75 bis 5,25 V.",
            "USB-C-Stecker umdrehen und noch einmal messen. In beiden Richtungen muss Spannung da sein.",
            "Mit einer elektronischen Last bis 1,90 A steigern, die Spannung bleibt über 4,75 V. Ohne Last prüfst du das später auf der Seite „Stromverbrauch messen“.",
            "Netzteil wieder ausstecken.",
        ],
        hinweis="Die Buchse hat nur zwei Adern und meldet sich nicht beim Netzteil an. Manche USB-C-Netzteile bleiben deshalb ohne Spannung. Dann hilft ein einfaches 5-V-Netzteil mit USB-A und 2 A samt Kabel von USB-A auf USB-C.",
    ),
    neu(
        "stromkabel", Z, "Stromkabel bauen", werkzeug=("Schneiden", "Löten", "Messen"), teile=("02", "06", "07", "22"),
        punkte=[
            "Stromkabel aus dem Display-Set nehmen. Es hat einen kleinen Stecker für das Display und einen dreipoligen für die Stifte des Pi. In der Mitte durchschneiden.",
            "Alle sechs Aderenden 8 mm abisolieren: vier am Displaykabel, zwei an der Buchse. Je ein Stück Schrumpfschlauch auf die zwei Adern der Buchse schieben.",
            "Die drei roten Enden zusammendrehen und verlöten. Danach die drei schwarzen.",
            "Schrumpfschlauch über beide Lötstellen schieben und erwärmen. Nichts Blankes bleibt sichtbar.",
            "Vom kleinen zum dreipoligen Stecker durchmessen: Rot führt an einen Rand, Schwarz an den anderen, die Mitte bleibt leer. Zwischen Rot und Schwarz gibt es keinen Durchgang. Dann das Netzteil anstecken: An beiden Steckern liegen rund 5 V an, Rot ist Plus. Wieder ausstecken.",
        ],
        hinweis="So versorgt eine Buchse Display und Pi zugleich. Erst löten, dann einbauen: Mit angelöteter Buchse passen beide Stecker noch durch die Bohrung.",
        warnung="Die Farben nicht glauben, sondern messen. Verpolt gehen Display und Pi sofort kaputt.",
        bilder=film("stromkabel", "In der Mitte durchschneiden.", "Erst der Schrumpfschlauch, dann löten.", "Drei rote zusammen, drei schwarze zusammen.", "Der Schlauch deckt die ganze Lötstelle ab.", "Rot außen, Schwarz außen, die Mitte ist leer."),
    ),
    neu(
        "rueckwand", Z, "Buchse einsetzen", werkzeug=("Prüfen",), teile=("05", "06"),
        punkte=[
            "Beide Stecker und das Kabel von außen durch die Bohrung in der Rückwand fädeln. Von hinten gesehen liegt sie unten links.",
            "Einen Ring Heißkleber um die Buchse legen und sie bis zum Rand hineindrücken. Der Schlitz liegt waagerecht. Kein Kleber in den Schlitz.",
            "Abkühlen lassen. Das Netzteilkabel ein- und ausstecken, das Netzteil steckt dabei nicht in der Steckdose. Die Buchse darf sich nicht drehen und nicht lockern.",
        ],
        hinweis="Die Rückwand ist 10 mm dick. Reicht das Gewinde der Buchse nicht bis nach innen, hält der Heißkleber allein. So hat Emiel sie auch befestigt.",
        bilder=film("rueckwand", "Von außen nach innen fädeln.", "Mit Heißkleber bis zum Rand eindrücken.", "Erst prüfen, wenn der Kleber kalt ist."),
    ),
    neu(
        "ton", Z, "Lautsprecherbox einkleben", werkzeug=("Schneiden", "Prüfen"), teile=("03", "05"),
        punkte=[
            "Im Set des Audio-HAT hängen zwei Lautsprecherboxen an einem weißen Stecker. Du brauchst nur eine. Ihre rote und schwarze Ader dicht am Stecker abschneiden und 5 mm abisolieren.",
            "Ohne Kleber probieren: Box quer hinter das Gitter halten, Membranen nach vorn. Die vier Ohren liegen auf den vier Haltepunkten.",
            "Heißkleber auf die vier Haltepunkte geben und die Box andrücken, bis er fest ist. Kein Kleber auf die Membranen.",
            "Leicht rütteln: Nichts klappert. Das Kabel liegt frei und reicht nach oben aus der Schale heraus.",
        ],
        hinweis="Eine Box füllt das Gitter fast aus, für die zweite ist kein Platz. Damit trotzdem nichts vom Hörspiel fehlt, stellst du den Ton später auf Mono.",
        bilder=film("ton", "Eine Box abschneiden, die zweite bleibt übrig.", "Die Ohren passen genau auf die Haltepunkte.", "Vier Klebepunkte, dann andrücken.", "Das Kabel schaut oben heraus."),
    ),
    alt("sd", Z),
    neu(
        "dsi", Z, "Displayband am Display", werkzeug=("Prüfen",), teile=("02",),
        punkte=[
            "Display mit dem Glas nach unten auf eine saubere, weiche Unterlage legen.",
            "Das breite Band für den Pi 3 nehmen, es hat an beiden Enden 15 Kontakte. Clip am Display auf beiden Seiten öffnen. Band gerade einschieben, die Kontakte zeigen weg vom Display.",
            "Clip schließen. Ganz leicht am Band ziehen, es darf nicht herausrutschen.",
        ],
        hinweis='Das Band nicht knicken. ' + extern("https://raw.githubusercontent.com/raspberrypi/documentation/master/documentation/asciidoc/accessories/touch-display-2/about.adoc", "Montage bei Raspberry Pi ↗"),
        bilder=film("dsi", "Glas nach unten, Anschlüsse nach oben.", "Band gerade in den Anschluss schieben.", "Das freie Ende kommt gleich an den Pi."),
    ),
    neu(
        "pi", Z, "Pi aufschrauben", werkzeug=("Schrauben",), teile=("01", "02", "04"),
        punkte=[
            "microSD-Karte in den Schlitz auf der Unterseite des Pi stecken.",
            "Pi auf die vier Stützen des Displays legen. Seine Stiftleiste liegt an der Seite, an der das Display seinen Stromanschluss hat.",
            "Mit den vier M2,5-Schrauben aus dem Display-Set über Kreuz handfest anziehen. Kein Druck auf das Glas.",
            "Band in den Anschluss DISPLAY am Pi stecken, die Kontakte zeigen zu USB und Ethernet. Dann verriegeln.",
        ],
        hinweis="Der Anschluss DISPLAY liegt am Rand mit der microSD-Karte. Der gleiche in der Mitte heißt CAMERA und bleibt leer.",
        bilder=film("pi", "Die Karte steckt unter der Platine.", "Vier Stützen, vier Löcher.", "Reihenfolge 1 bis 4, immer die Schraube gegenüber.", "Das Band geht um die Kante des Pi."),
    ),
    neu(
        "hat", Z, "Audio-HAT aufstecken", werkzeug=("Prüfen", "Stromlos"), teile=("01", "03"),
        punkte=[
            "Audio-HAT über die Stiftleiste halten. Er deckt die halbe Fläche des Pi ab. Alle 40 Stifte müssen fluchten.",
            "Senkrecht und gleichmäßig nach unten drücken, bis er aufsitzt.",
            "Prüfen: Oben sind zwei Reihen mit je 20 Stiften frei. An keinem Ende steht ein Stift des Pi daneben.",
        ],
        hinweis='Wackelt er, mit M2,5-Abstandshaltern sichern. So sieht er aus: ' + extern("https://www.waveshare.com/media/catalog/product/w/m/wm8960-audio-hat-3.jpg", "Foto bei Waveshare ↗"),
        bilder=film("hat", "Beide Leisten liegen genau übereinander.", "Gerade nach unten drücken.", "Auf diese Stifte kommt gleich der Strom."),
    ),
    neu(
        "anschluss", Z, "Strom und Ton anschließen", "Pflicht", werkzeug=("Schrauben", "Prüfen", "Stromlos"), teile=("01", "02", "03", "06"),
        punkte=[
            "Der Stapel liegt neben der offenen Schale, Glas nach unten. Den kleinen Stromstecker in J1 am Display stecken.",
            "Den dreipoligen Stecker auf die freien Stifte des Audio-HAT stecken: äußere Reihe am Rand, Stift 2, 4 und 6. Rot kommt auf 2, ganz ans Ende. Schwarz kommt auf 6.",
            "Die rote Ader der Lautsprecherbox in die grüne Klemme LP schrauben, die schwarze in LN.",
            "Prüfen: Keine Litze steht ab, RN und RP bleiben leer. LN berührt nie Masse.",
        ],
        hinweis="Auch auf dem Audio-HAT gibt es eine weiße Buchse J1. Sie ist für Lautsprecher, dort kommt kein Strom hin.",
        warnung="Stift 1 mit 3,3 V liegt direkt neben Stift 2. Um einen Stift versetzt oder verdreht gesteckt, geht der Pi beim Einschalten kaputt. Zweimal nachzählen.",
        bilder=film("anschluss", "Der kleine Stecker passt nur in einer Richtung.", "Rot ans Ende auf Stift 2, Schwarz auf Stift 6.", "Rot in LP, Schwarz in LN.", "Zwei Klemmen bleiben leer."),
    ),
    # ---------------------------------------------------------------- Inbetriebnahme
    alt(
        "kontrolle", B, teile=("06", "02", "03"),
        punkte=[
            "Lötstellen, den Stecker auf Stift 2, 4 und 6, J1 am Display und die Klemmen LP und LN fotografieren.",
            "Auf dem Foto noch einmal nachzählen. Nichts Blankes liegt offen, keine Litze berührt einen Nachbarn.",
            "Micro-USB am Pi ist leer.",
        ],
        warnung="Bei einem unklaren Anschluss nicht einschalten. Am besten sieht noch jemand mit Erfahrung in Elektronik darauf. Fotos ohne Schlüssel und Codes weitergeben.",
    ),
    alt(
        "power", B, teile=("06", "07"), werkzeug=("Prüfen",),
        punkte=[
            "Den Stapel vorsichtig umdrehen und schräg an die Schale lehnen. Die Platinen berühren nichts aus Metall.",
            "USB-C-Messgerät zwischen Netzteil und Buchse stecken, dann das Netzteil in die Steckdose. Es zeigt rund 5 V und beim Start höchstens 1,85 A.",
            "Nach kurzer Zeit erscheint Schrift auf dem Display. Sie steht quer, das ist vor der Installation richtig so.",
            "Bleibt es dunkel, wird etwas heiß oder riecht es, sofort ausstecken und die letzten Seiten prüfen.",
        ],
        hinweis="Am Pi leuchtet Rot für Strom, Grün flackert beim Lesen der Speicherkarte.",
    ),
    # ---------------------------------------------------------------- Software
    alt("installation", S),
    alt("spotify", S),
    alt(
        "pair", S,
        tausch=[("Alle vier Touch-Ecken und beide Kanäle kontrollieren.", "Alle vier Ecken des Displays antippen."),
                ("Lagesensor, Klimasensor und Uhr nutzt die App noch nicht.", "Ist die App beim Ausschalten nicht erreichbar, per SSH <code>sudo poweroff</code> eingeben und 30 s warten.")],
        dazu=["Ausschalten üben: am Handy „Gerät“ öffnen und ganz unten zweimal auf „Herunterfahren“ tippen. Warten, bis „Jetzt darf der Strom weg“ erscheint, dann hinten ausstecken. Zum Weitermachen wieder einstecken."],
    ),
    neu(
        "mono", S, "Ton auf Mono stellen", "Pflicht", MONO, werkzeug=("Terminal", "Prüfen"), teile=("03",),
        punkte=[
            "Am Cassetto die Wiedergabe anhalten. Am Mac mit <code>ssh cassetto@cassetto.local</code> anmelden.",
            "Den Block einfügen. Der erste Befehl legt beide Kanäle zusammen, der zweite merkt sich das für jeden Neustart.",
            "Hinhören: Der dritte Befehl sagt „Front Left“ und „Front Right“. Du musst beides hören.",
            "Herunterfahren, neu einstecken und nur den dritten Befehl wiederholen. Wieder ist beides zu hören.",
        ],
        hinweis="Ohne diesen Schritt spielt die Box nur den linken Kanal. Bei Hörspielen fehlen dann Stimmen und Geräusche, die rechts liegen. Kommt „Device or resource busy“, zehn Sekunden warten und den dritten Befehl wiederholen.",
        befehl=MONO_BEFEHL,
    ),
    # ---------------------------------------------------------------- Prüfen
    alt(
        "leistung", P, titel="Stromverbrauch messen", bild=MESSGERAET, teile=("06", "07"), tausch=[LAST], werkzeug=("Prüfen", "Terminal"),
        punkte=[
            "USB-C-Messgerät zwischen Netzteil und Buchse stecken. Display auf volle Helligkeit stellen und ein Hörspiel in der lautesten Stufe abspielen.",
            "Den Block einfügen. Er lastet den Pi fünf Minuten lang voll aus. Das Messgerät zeigt dabei höchstens 1,85 A und mindestens 4,75 V.",
            "Vorher und nachher muss <code>throttled=0x0</code> dastehen. Alles andere heißt, dass die Spannung eingebrochen ist oder der Pi zu warm wurde.",
            "Buchse und Netzteil anfassen: höchstens handwarm.",
            "Zu viel Strom? In der Eltern-App die lauteste Stufe senken und neu messen.",
        ],
        hinweis="Buchse und Netzteil sind für 2 A ausgelegt. Gerechnet braucht das Grundgerät unter Volllast rund 1,8 A. Bleibt der Wert über 1,85 A, das Gerät so nicht betreiben.",
    ),
    neu(
        "schliessen", P, "Gehäuse schließen", "Stopp", werkzeug=("Prüfen", "Stromlos"), teile=("02", "05"),
        punkte=[
            "Herunterfahren und hinten ausstecken. Den Stapel mit beiden Händen über die Schale halten, Glas nach oben. Das Displaykabel liegt innen.",
            "Kabel in die Schale legen. Keins liegt auf dem Rand, auf den gleich das Glas kommt, und keins vor den Membranen.",
            "Stapel gerade absenken, bis das Glas rundum in der Vertiefung liegt. Klemmt es, wieder herausnehmen und nach einem Kabel suchen. Nie drücken.",
            "Einstecken und prüfen: Bild richtig herum, Ton da, alle vier Ecken reagieren. Steht das Bild auf dem Kopf, ausstecken und den Stapel um 180° gedreht einsetzen.",
        ],
        hinweis="Nach einer Stunde Hörspiel die Schale anfassen. Sie darf warm sein, aber nicht heiß.",
        warnung="Das Display ist der einzige Deckel, und nichts schraubt ihn fest. Prüfen, ob er sich herausheben lässt, wenn das Gerät kopfüber gehalten wird. Dann das Glas an den Ecken mit lösbarem Montagekleber sichern.",
        bilder=film("schliessen", "Display mit Pi und Audio-HAT als ein Stapel.", "Kabel nach innen, der Rand bleibt frei.", "Gerade absenken, ohne Druck.", "Fertig, wenn das Glas rundum aufliegt."),
    ),
    alt(
        "fehler", P,
        punkte=[
            "Kein Strom → Netzteil und Buchse in beiden Steckrichtungen prüfen. Neustart mitten im Spielen → Lötstellen und Strom messen.",
            "Display dunkel, Pi leuchtet → J1 am Display und beide Enden des Bandes prüfen.",
            "Touch fehlt → per SSH <code>systemctl status cassetto-touch-fix.service</code> prüfen und neu starten.",
            "Kein Ton → Klemmen LP und LN prüfen, dann <code>aplay -l</code>. Dort steht <code>wm8960soundcard</code>. Stimmen fehlen → Seite „Ton auf Mono stellen“.",
            "Hitze oder Geruch → sofort ausstecken. Lötstellen, Buchse und Stecker auf Stift 2, 4 und 6 prüfen.",
        ],
        hinweis="Vor jeder Korrektur herunterfahren und ausstecken. Danach die betroffenen Prüfungen wiederholen. Keine Fehler? Weiter zur ersten Geschichte.",
    ),
    alt(
        "fertig", P,
        punkte=[
            "Alle Seiten mit „Pflicht“ und „Stopp“ abgehakt? Unten steht, was noch fehlt.",
            "Am Handy eine Figur öffnen und ein Album importieren. Am Cassetto auf das Cover tippen. Wiedergabe und Pause testen.",
            "Zum Ausschalten in der Eltern-App unter „Gerät“ zweimal auf „Herunterfahren“ tippen und erst nach „Jetzt darf der Strom weg“ ausstecken.",
        ],
        hinweis="Das Grundgerät ist fertig. Die folgenden Seiten sind freiwillig: Licht hinter dem Gitter und Sensoren für später.",
    ),
    # ---------------------------------------------------------------- Erweiterung
    neu(
        "umbau", X, "Licht und Sensoren nachrüsten", bild=altbild("adapter"), teile=("08", "09", "10", "15", "23", "24"),
        punkte=[
            "Das Grundgerät läuft und braucht unter Volllast höchstens 1,85 A. Sonst reicht der Strom nicht für das Licht.",
            "Entscheiden, was du brauchst. Das Licht aus zwei LEDs steuert die App schon. Lagesensor, Klimasensor und Uhr kannst du einbauen und testen, die App nutzt sie noch nicht.",
            "Ein Steckadapter auf dem Audio-HAT verbindet alles. Der dreipolige Stromstecker zieht vom HAT auf den Adapter um.",
        ],
        hinweis="Freiwillig und deutlich aufwendiger als das Grundgerät.",
        warnung="Diese Erweiterung ist gerechnet, aber noch nicht nachgebaut. Jede Messung auf den folgenden Seiten ist deshalb wichtig.",
    ),
    alt("budget", X),
    alt("einbauraum", X, tausch=[("Pi, HAT und bestückten Adapter samt Lötstellen aufbauen und messen.", "Pi, HAT und bestückten Adapter samt Lötstellen aufbauen und messen. Unter dem Adapter ragen grüne Klemme, Kopfhörerbuchse und Taste des HAT rund 5 bis 9 mm hoch.")]),
    alt(
        "platz", X, bild=PLATZ,
        tausch=[("Für das Licht mittig hinter dem Gitter 16 × 14 × 6 mm mit Diffusor prüfen. Lautsprecher zuerst probeweise einsetzen. Bei Konflikt Licht weglassen.",
                 "Für das Licht ist nur neben der Lautsprecherbox Platz, hinter den äußeren zwei Lochspalten. Dort sind rechnerisch 17 mm frei. 16 × 14 × 6 mm mit Diffusor am Gerät prüfen, bei Konflikt das Licht weglassen."),
                ("Die Lautsprecher und Halter fehlen im Modell.", "Halter und Kabel fehlen in der Rechnung.")],
    ),
    alt("adapter", X),
    alt("pins", X),
    alt("j1", X, tausch=[("Drei Stifte für die Positionen", "Der dreipolige Stecker sitzt bisher auf dem HAT und kommt jetzt auf den Adapter. Drei Stifte für die Positionen")]),
    alt("sensor", X),
    alt("chip", X),
    alt("zweig", X),
    alt("licht", X),
    alt("loeten", X),
    alt("bus", X),
    alt("lage", X, tausch=[('<pre tabindex="0">sudo python3 -', '<pre tabindex="0">sudo modprobe i2c-dev\nsudo python3 -')]),
    alt("klima", X, tausch=[('<pre tabindex="0">sudo python3 -', '<pre tabindex="0">sudo modprobe i2c-dev\nsudo python3 -')]),
    alt("rtc", X, tausch=[("if test ! -e /sys/bus/i2c/devices/1-0068/driver; then", "sudo modprobe i2c-dev\nif test ! -e /sys/bus/i2c/devices/1-0068/driver; then")]),
    alt(
        "ledtest", X,
        tausch=[("SPI0 exklusiv. Falls der Geräteknoten fehlt,", "Der Block hält die App an, damit sie nicht dazwischenfunkt, und startet sie am Ende wieder. Falls der Geräteknoten fehlt,"),
                ("# Erst nach bestandener Lastprüfung. SPI0 exklusiv.\n", "# Erst nach bestandener Lastprüfung.\nsudo systemctl stop cassetto.service\n"),
                ("\nPY</pre>", "\nPY\nsudo systemctl start cassetto.service</pre>"),
                (" Zukünftige Software muss diese Grenze ebenfalls erzwingen.", " Für die App stellst du sie auf der letzten Seite ein.")],
    ),
    alt("gesamt", X, tausch=[LAST]),
    neu(
        "lichtapp", X, "Licht in der App einschalten", "", LICHTKARTE, werkzeug=("Prüfen",), teile=("09",),
        punkte=[
            "Am Handy unter „Gerät“ prüfen, dass mindestens Version 0.13.0 installiert ist.",
            "Den ersten Block einfügen, der Cassetto startet neu. <code>light_max_ma = 50</code> hält das Licht unter 50 mA. Danach zeigt der zweite Block „gefunden (höchstens 50 mA)“.",
            "Unter „Gerät“ bei „Sockellicht“ das eigene Licht einschalten, eine Farbe wählen und wieder ausschalten.",
            "Beim Aufstehlicht „10 s am Cassetto zeigen“ tippen. Beide LEDs leuchten erst rot, dann grün, zusammen mit dem Display.",
        ],
        hinweis="Die App rechnet mit den 22 LEDs des Akkugehäuses. Zwei LEDs leuchten deshalb schwach und brauchen rechnerisch unter 10 mA. Bei „Lauf“ sind sie die meiste Zeit dunkel.",
        befehl=LICHTAPP,
    ),
]
