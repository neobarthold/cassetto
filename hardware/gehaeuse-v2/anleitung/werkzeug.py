"""Werkzeugliste der Bauanleitung: was gebraucht wird, in welcher Größe und auf welchen Seiten.

Die Seiten stehen nur hier. anleitung_buendeln.py leitet daraus die Werkzeugzeile jeder Seite ab.
"""

GRUPPEN = {
    "Mechanik": "Drucken, bohren, schrauben und zuschneiden.",
    "Löten": "Muttern einschmelzen und Leitungen anlöten.",
    "Messen": "Was „leihen“ trägt, brauchst du nur für die Prüfungen, zum Beispiel aus einem Makerspace.",
    "Hilfsmittel": "Schützen, ablegen und markieren.",
    "Computer": "Einrichten, testen und bedienen.",
}

LOETEN = ("magnet", "stecker", "schutz", "innenkabel", "adapter", "j1", "abzweig", "sensor", "chip", "zweig", "licht", "leistung")
LITZEN = ("magnet", "stecker", "leistung", "innenkabel", "adapter", "j1", "abzweig", "sensor", "chip", "zweig", "licht", "ton")
PI = ("sd", "installation", "spotify", "tonprobe", "bus", "lage", "klima", "rtc", "leistung", "ledtest", "gesamt", "lichtapp", "fehler")

WERKZEUG = [
    # Nummer, Gruppe, Symbol, Name, Kurzname, Hinweis, Menge, Zusatz, Seiten
    ("W01", "Mechanik", "drucker", "3D-Drucker", "3D-Drucker", "Bett ab 170 × 175 mm, Höhe ab 100 mm, Düse 0,4 mm", "1×", "", ("probe", "druck")),
    ("W02", "Mechanik", "messschieber", "Messschieber", "Messschieber", "Für Lochabstände, Schraubenköpfe, Stecker und Lautsprecherbox", "1×", "", ("probe", "druck", "stecker", "innenkabel", "licht", "ton", "platinen", "schlitten", "boxtausch")),
    ("W03", "Mechanik", "lehre", "Fühlerlehre 0,7 mm", "Fühlerlehre", "Ein Blatt oder mehrere, die zusammen 0,7 mm ergeben", "1×", "", ("probe",)),
    ("W04", "Mechanik", "Kreuzschlitz", "Schraubendreher mit feinen Bits", "Schraubendreher", "PH0 und PH1, Schlitz 2,5 mm, Innensechskant 1,5 und 2 mm, Torx T8 und T10. Klinge höchstens Ø 4 mm", "1×", "", ("sicherheit", "magnet", "stecker", "display", "pi", "laut", "lichteinbau", "platinen", "schlitten", "akku", "deckel", "lagen", "fehler", "boxtausch")),
    ("W05", "Mechanik", "inbus", "Winkelschlüssel 1,5 mm", "Winkelschlüssel 1,5", "Arme rund 45 und 14 mm, für die zwei Schrauben am Boxhalter. Ein Schraubendreher passt auch: höchstens 70 mm lang, davon 30 mm Klinge mit höchstens Ø 4 mm, Griff höchstens Ø 20 mm", "1×", "", ("ton", "boxtausch")),
    ("W06", "Mechanik", "bohrer", "Bohrer 2,05 mm", "Bohrer 2,05", "Mit Tiefenanschlag und geradem Handhalter, höchstens Ø 10 mm", "1×", "", ("einsaetze",)),
    ("W07", "Mechanik", "gewindebohrer", "Gewindebohrer M2 und M2,5", "Gewindebohrer", "M2 × 0,4 und M2,5 × 0,45 für Grundlöcher. Der Handhalter vom Bohrer passt auch hier", "2×", "", ("einsaetze",)),
    ("W08", "Mechanik", "entgrater", "Entgrater, Feile, kleine Zange", "Entgrater", "Für Stützen, Schienen, Kanten und Gitterlöcher", "1×", "", ("druck", "schieber")),
    ("W09", "Mechanik", "seitenschneider", "Seitenschneider", "Seitenschneider", "Für Litzen, Stiftleiste und Kabelbinder", "1×", "", LITZEN + ("kabel", "boxtausch")),
    ("W10", "Mechanik", "abisolierer", "Abisolierer", "Abisolierer", "Für Litzen mit 0,14 und 0,5 mm² und das Netzteilkabel mit AWG 18", "1×", "", LITZEN + ("boxtausch",)),
    ("W11", "Mechanik", "cutter", "Cutter oder Schere", "Cutter", "Für LED-Streifen, Moosgummi, Silikonband und Isolierpad", "1×", "", ("licht", "rahmen", "ton", "lichteinbau", "platinen", "deckel", "probe", "boxtausch")),
    ("W12", "Mechanik", "pinzette", "Pinzette aus Kunststoff", "Pinzette", "Für Displayband, Clips und microSD", "1×", "", ("dsi", "pi")),
    ("W13", "Löten", "Löten", "Lötstation", "Lötstation", "Temperatur einstellbar, feine Spitze", "1×", "", ("probe", "einsaetze") + LOETEN),
    ("W14", "Löten", "einpress", "Aufsatz für M3-Einpressmuttern", "M3-Aufsatz", "Muss zur Lötstation passen", "1×", "", ("probe", "einsaetze")),
    ("W15", "Löten", "zinn", "Lötzinn und Entlötlitze", "Lötzinn", "Dünnes Zinn mit Flussmittel. Die Litze nimmt Brücken wieder weg", "1×", "", LOETEN),
    ("W16", "Löten", "heissluft", "Heißluft für Schrumpfschlauch", "Heißluft", "Nie neben den Zellen oder am fertigen Gehäuse benutzen", "1×", "", ("magnet", "innenkabel", "abzweig", "sensor", "zweig", "licht", "stecker", "leistung")),
    ("W17", "Löten", "lupe", "Lupe", "Lupe", "Für Lötstellen und kleine Aufdrucke", "1×", "", ("akkuplatine", "sensor", "chip", "loeten")),
    ("W18", "Messen", "Messen", "Multimeter", "Multimeter", "Gleichspannung, Durchgang, Widerstand und Strom bis mindestens 3 A", "1×", "", ("sicherheit", "magnet", "stecker", "akkuplatine", "eingang", "schutz", "adapter", "pins", "j1", "abzweig", "sensor", "chip", "zweig", "licht", "loeten", "kontrolle", "power", "bus", "leistung", "ledtest", "gesamt", "rueck", "laden", "fehler", "innenkabel", "fuehler", "boxtausch")),
    ("W19", "Messen", "Oszilloskop", "Oszilloskop mit Tastkopf", "Oszilloskop", "Zeigt kurze Impulse und Spannungseinbrüche", "1×", "leihen", ("eingang", "sensor", "power", "leistung", "gesamt", "rueck", "ledtest", "laden")),
    ("W20", "Messen", "stromzange", "Stromtastkopf für Gleichstrom", "Stromtastkopf", "Für das Oszilloskop, bis mindestens 3 A. Immer nur eine Ader umfassen", "1×", "leihen", ("power", "leistung", "ledtest", "gesamt", "laden")),
    ("W21", "Messen", "labor", "Labornetzteil", "Labornetzteil", "5 V mit einstellbarer Strombegrenzung bis 3 A", "1×", "leihen", ("schutz", "innenkabel", "loeten", "power")),
    ("W22", "Messen", "last", "Elektronische Last", "Last", "An 5 V einstellbar bis 3 A", "1×", "leihen", ("eingang", "schutz", "innenkabel", "laden")),
    ("W23", "Messen", "messadapter", "USB-C-Messadapter", "Messadapter", "Mit Stecker und Buchse zum Durchschleifen, VBUS und Masse einzeln herausgeführt", "1×", "", ("eingang",)),
    ("W24", "Messen", "widerstaende", "Prüfwiderstände 1 kΩ und 100 Ω", "Prüfwiderstände", "100 Ω mit mindestens 0,5 W. Das geht auch mit vier Stück zu 100 Ω und 0,25 W: je zwei hintereinander, beide Paare nebeneinander. Nur zum Messen, der fest eingebaute 1 kΩ gehört zu Teil 30", "2×", "", ("eingang", "rueck")),
    ("W25", "Messen", "Fühler", "Temperaturfühler mit Aufzeichnung", "Temperaturfühler", "Isoliert, ein Wert alle 30 s auf allen sieben Kanälen", "7×", "leihen", ("akkuplatine", "eingang", "power", "fuehler", "laden", "lagen", "temperatur", "innenkabel")),
    ("W26", "Messen", "hygrometer", "Thermometer mit Luftfeuchte", "Vergleichsgerät", "Nur mit Klimasensor SHT45", "1×", "optional", ("klima",)),
    ("W27", "Hilfsmittel", "brille", "Schutzbrille", "Schutzbrille", "Beim Bohren, Schneiden, Löten und Entfernen der Stützen", "1×", "", ("probe", "druck", "einsaetze") + LOETEN),
    ("W28", "Hilfsmittel", "feuerfest", "Feuerfeste Unterlage", "Feuerfeste Unterlage", "Hart und nicht brennbar, für alles mit Zellen", "1×", "", ("akkuplatine", "eingang", "schlitten", "akku", "power", "leistung", "gesamt", "rueck", "fuehler", "laden", "lagen", "temperatur", "boxtausch")),
    ("W29", "Hilfsmittel", "unterlage", "Weiche Unterlage, fusselfreies Tuch", "Weiche Unterlage", "Schützt Glas und Displayfläche der Schale", "1×", "", ("einsaetze", "dsi", "rahmen", "display")),
    ("W30", "Hilfsmittel", "band", "Isolierband und Stift", "Band und Stift", "Polyimidband für Kontakte, Fühler und als Halt für Schrauben am Schraubendreher, Stift zum Markieren der Pole und für den Schaltschieber", "1×", "", ("magnet", "akkuplatine", "adapter", "j1", "ton", "fuehler", "schieber", "temperatur", "boxtausch", "fertig")),
    ("W31", "Hilfsmittel", "dose", "Verschließbare Dose", "Dose", "Kindersicher, für Schrauben, Magnete und Knopfzelle", "1×", "", ("sicherheit",)),
    ("W32", "Hilfsmittel", "lader", "USB-C-Netzteil 5 V", "USB-C-Netzteil", "Zum Laden bis zur Seite „Laden“. Teil 07 reicht, solange sein Kabel noch original ist", "1×", "", ("akkuplatine", "eingang", "power", "leistung", "gesamt")),
    ("W33", "Computer", "Terminal", "Mac mit Kartenleser", "Mac", "Mit Terminal und Raspberry Pi Imager", "1×", "", PI + ("temperatur",)),
    ("W34", "Computer", "handy", "Smartphone", "Smartphone", "Für Eltern-App und Fotos", "1×", "", ("kontrolle", "pair", "schieber", "fertig", "spotify", "leistung", "lichtapp")),
    ("W35", "Computer", "wlan", "WLAN und Zugänge", "WLAN, Zugänge", "Heim-WLAN, Lesezugriff auf das Cassetto-Projekt, Spotify Premium", "1×", "", ("sd", "installation", "spotify", "pair")),
]

# Symbole der Werkzeuge auf 72 × 52. Namen in Großschreibung kommen aus der ersten Anleitung.
W = 'fill="white"'
SYMBOLE = {
    "drucker": f'<path d="M8 48V5H64V48Z" {W}/><path d="M14 11H58V42H14Z" {W}/><path d="M14 18H58" /><path d="M30 14H42V22L36 27L30 22Z" {W}/><path d="M25 42V35H47V42Z" fill="url(#hatch)"/><path d="M4 48H68" stroke-width="4"/>',
    "messschieber": f'<path d="M4 14H68V22H16V40L9 34V22H4Z" {W}/><path d="M26 10H48V26H34V40L27 34V26H26Z" {W}/><path d="M53 14v4M58 14v4M63 14v4M31 18v4M36 18v4M41 18v4" />',
    "seitenschneider": f'<path d="M30 20Q42 22 45 8Q48 2 40 3Q30 6 27 16Z" {W}/><path d="M42 20Q30 22 27 8Q24 2 32 3Q42 6 45 16Z" {W}/><path d="M33 22Q18 30 20 49M39 22Q54 30 52 49" stroke-width="6"/><circle cx="36" cy="20" r="4.5" {W}/>',
    "lehre": f'<path d="M12 40L58 8L64 15L18 46Z" {W}/><path d="M12 40L66 22L68 31L18 46Z" {W}/><path d="M12 40L66 38V47L16 48Z" {W}/><circle cx="16" cy="43" r="3" fill="#111"/>',
    "inbus": f'<path d="M6 6H15V31Q15 36 20 36H67V45H16Q6 45 6 35Z" {W}/><path d="M10.500 6V33Q10.500 40.500 18 40.500H67" />',
    "bohrer": f'<path d="M4 21H26V31H4Z" {W}/><path d="M26 22H60L69 26L60 30H26Z" {W}/><path d="M31 30L39 22M39 30L47 22M47 30L55 22M55 30L61 24" />',
    "gewindebohrer": f'<path d="M31 20H41V38L36 48L31 38Z" {W}/><path d="M31 25h10M31 29h10M31 33h10M31 37h10" /><path d="M30 5H42V20H30Z" {W}/><path d="M5 9H67V16H5Z" {W}/>',
    "entgrater": f'<path d="M4 35L30 20L36 30L10 45Q4 46 3 41Z" {W}/><path d="M33 25L52 14Q60 11 58 4Q68 10 60 19L36 30Z" {W}/>',
    "abisolierer": '<path d="M10 7L40 26L62 9M10 45L40 26L62 43" stroke-width="5"/><circle cx="40" cy="26" r="5" fill="white"/><path d="M4 26H24" /><path d="M24 21V31" /><path d="M10 7L22 15M10 45L22 37" stroke-width="8"/>',
    "cutter": f'<path d="M4 38L42 15L50 26L12 48Q5 48 4 38Z" {W}/><path d="M42 15L62 3L68 6L50 26Z" {W}/><path d="M49 11l6 9M55 7l6 7" /><path d="M20 33l9-5" stroke-width="4"/>',
    "pinzette": f'<path d="M4 26Q30 6 68 23Q36 17 14 26Q36 35 68 29Q30 46 4 26Z" {W}/>',
    "einpress": f'<path d="M27 3H45V22H27Z" {W}/><path d="M31 22H41V32H31Z" {W}/><path d="M25 35H47V48H25Z" fill="url(#hatch)"/><path d="M8 40H25M47 40H64" /><path d="M58 8V24M53 19L58 25L63 19" />',
    "zinn": f'<ellipse cx="29" cy="12" rx="20" ry="7" {W}/><path d="M9 12V40Q29 52 49 40V12" {W}/><ellipse cx="29" cy="12" rx="6" ry="2.4" {W}/><path d="M9 22Q29 33 49 22M9 28Q29 39 49 28M9 34Q29 45 49 34" /><path d="M49 34Q62 32 60 18T67 5" />',
    "heissluft": f'<path d="M4 8H40V24H4Z" {W}/><path d="M40 11H50V21H40Z" {W}/><path d="M12 24H26L22 48H9Z" {W}/><path d="M55 9q4 3 0 7t0 7M62 9q4 3 0 7t0 7" />',
    "lupe": f'<path d="M40 32L64 48" stroke-width="6"/><circle cx="27" cy="22" r="18" {W}/><circle cx="27" cy="22" r="13" {W}/><path d="M19 20q3-7 10-7" />',
    "stromzange": f'<path d="M20 5Q4 14 14 28H26Q18 18 26 11Z" {W}/><path d="M24 5Q44 10 34 28H26Q32 18 24 11Z" {W}/><path d="M12 28H36V48H12Z" {W}/><path d="M36 40Q52 42 52 28T68 16" /><text x="24" y="43" font-family="Arial, Helvetica, sans-serif" font-weight="700" font-size="13" text-anchor="middle" stroke="none" fill="#111">A</text>',
    "labor": f'<path d="M4 6H68V46H4Z" {W}/><path d="M10 11H40V25H10Z" {W}/><text x="25" y="22" font-family="Arial, Helvetica, sans-serif" font-weight="700" font-size="11" text-anchor="middle" stroke="none" fill="#111">5,0 V</text><circle cx="54" cy="18" r="7" {W}/><path d="M54 18V12" /><circle cx="18" cy="36" r="4" fill="#111"/><circle cx="34" cy="36" r="4" {W}/>',
    "last": f'<path d="M4 6H68V46H4Z" {W}/><path d="M12 12v28M19 12v28M26 12v28" /><path d="M34 12H61V25H34Z" {W}/><text x="47.5" y="23" font-family="Arial, Helvetica, sans-serif" font-weight="700" font-size="11" text-anchor="middle" stroke="none" fill="#111">3 A</text><circle cx="40" cy="36" r="4" fill="#111"/><circle cx="55" cy="36" r="4" {W}/>',
    "messadapter": f'<path d="M4 19H20V33H4Z" {W}/><path d="M20 12H50V40H20Z" {W}/><circle cx="43" cy="19" r="3" fill="#111"/><circle cx="43" cy="33" r="3" {W}/><path d="M43 19Q58 16 68 8M43 33Q58 36 68 44" /><path d="M4 26h9" />',
    "widerstaende": f'<path d="M3 15H16M56 15H69M3 38H16M56 38H69" /><rect x="16" y="7" width="40" height="16" rx="6" {W}/><rect x="16" y="30" width="40" height="16" rx="6" {W}/><path d="M24 7v16M31 7v16M47 7v16M24 30v16M31 30v16M47 30v16" stroke-width="3.4"/>',
    "hygrometer": f'<rect x="8" y="5" width="56" height="42" rx="5" {W}/><path d="M14 11H58V41H14Z" {W}/><text x="36" y="24" font-family="Arial, Helvetica, sans-serif" font-weight="700" font-size="12" text-anchor="middle" stroke="none" fill="#111">21 °C</text><text x="36" y="38" font-family="Arial, Helvetica, sans-serif" font-weight="700" font-size="12" text-anchor="middle" stroke="none" fill="#111">45 %</text>',
    "brille": f'<path d="M4 16H68V32Q68 42 56 42Q44 42 40 32Q36 28 32 32Q28 42 16 42Q4 42 4 32Z" {W}/><path d="M12 23l8-3M48 23l8-3" /><path d="M4 18L1 10M68 18L71 10" stroke-width="4"/>',
    "feuerfest": f'<path d="M4 40L18 28H66L54 40Z" {W}/><path d="M4 40V46H54V40M54 46L66 34V28" /><path d="M36 24Q24 18 32 8Q34 12 37 11Q36 5 41 2Q41 9 46 13Q50 20 42 24Z" {W}/>',
    "unterlage": f'<path d="M5 36L20 16H67L54 36Z" {W}/><path d="M5 36Q3 44 9 44H50Q54 44 55 40L67 21V16" /><path d="M26 16q-3 9-11 20M38 16q-3 9-10 20M50 16q-3 9-10 20" stroke-dasharray="3 4"/>',
    "band": f'<circle cx="25" cy="28" r="20" {W}/><circle cx="25" cy="28" r="9" {W}/><path d="M25 48H46" /><path d="M50 44L64 9L70 12L56 46L50 49Z" {W}/><path d="M61 16l6 3" />',
    "dose": f'<path d="M12 18H60V46Q60 49 57 49H15Q12 49 12 46Z" {W}/><path d="M8 8H64V18H8Z" {W}/><path d="M17 8v10M25 8v10M33 8v10M41 8v10M49 8v10M57 8v10" /><path d="M28 34l6 6l11-13" stroke-width="4"/>',
    "lader": f'<path d="M6 12H34V42H6Z" {W}/><path d="M12 12V4M28 12V4" stroke-width="4"/><path d="M34 32Q50 32 48 20T58 12" /><rect x="56" y="4" width="13" height="16" rx="4" {W}/><path d="M60 12h5" />',
    "handy": f'<rect x="21" y="2" width="30" height="48" rx="5" {W}/><path d="M25 9H47V41H25Z" {W}/><path d="M33 45.5h6" /><circle cx="36" cy="25" r="6" {W}/>',
    "wlan": '<path d="M8 21Q36 -6 64 21M18 31Q36 14 54 31M27 40Q36 32 45 40" stroke-width="4"/><circle cx="36" cy="46" r="3.4" fill="#111"/>',
}
