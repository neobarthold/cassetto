# Cassetto mit zwei 21700-Zellen

> [!CAUTION]
> **Prototyp, bitte noch nicht nachbauen.** Die Schutzschaltungen für den Ladeweg sind nicht ausgelegt, der Ladeeingang ist nicht gemessen. Nicht über den Magnetanschluss laden, nicht unbeaufsichtigt betreiben, nicht ins Kinderzimmer stellen.

Abgeleitet vom Gehäuse von [Emiel Janson](https://github.com/emieljanson/mello), siehe [CREDITS.md](../../CREDITS.md). Lizenz: [CC BY-NC-SA 4.0](../../LICENSES/CC-BY-NC-SA-4.0.txt).

**Hauptmodell ist jetzt [B-druck](B-druck/).** Die [eigenständige Montage- und Modellseite](../../docs/gehaeuse-b.html) enthält Drucksatz und Teststück zum Herunterladen. [Druckhinweise, Montage und Prüfplan](B-Druck.md) beschreiben die ausgewählte Ausführung: eine Schale ohne sichtbare Schrauben, ein Bodendeckel mit vier M3-Schrauben, Magnetfase und zwei Standlagen. Der elektrische Aufbau erfordert gesonderte Schutzschaltungen und reale Messungen. Schritt für Schritt führt die [illustrierte Bauanleitung](../../docs/bauanleitung-akku/index.html) durch den Aufbau.

## Archiv der ursprünglichen Auswahl

Die Ordner A, B und S dokumentieren den früheren Vergleich. Ihre Maße, Kabelwege, Standlagen und Empfehlungen gelten ausschließlich für diese alte Studie. Die [Vergleichsseite](../../docs/gehaeuse-varianten.html) zeigt die drei Gehäuse im selben Maßstab. Ansicht wählen, mit der Maus oder einem Finger drehen, zum Zoomen die Großansicht öffnen. Die Seite läuft im Browser mit WebGL auch direkt von der Festplatte. Die Modelle sind in der HTML-Datei enthalten. Für die externen CAD-Links beim Kopieren die relative Lage von `docs` und `hardware` erhalten.

## Entscheidung der damaligen Studie

**A ist meine Empfehlung für den Nachttisch.** Sie behält den Grundriss und hat mit 46,3 mm auf dem Rücken den größten Abstand zur nächsten Kippkante. Die Last sitzt tief. Vor dem Druck sind besonders der Stecker neben H1 und der Abstand zum rechten Lautsprecher zu prüfen. Die beiden Zellen liegen unter dem Pi. Ihre Temperatur ist beim Laden im geschlossenen Gerät zu messen.

**S** bewahrt die Proportionen. Ein Streifen hinter dem Glas bleibt frei. Die seitliche USV hat den größten Abstand zum Pi, verschiebt den Schwerpunkt aber nach rechts. **B** hält die ursprüngliche Höhe und steht auf dem Boden am sichersten. Auf der Front beträgt die Reserve nur 12,9 mm. Schon ein Zug am Kabel kann diese Lage destabilisieren.

| Schale B × T × H in mm | Masse | Engstes unabhängiges Paar | D zum Pi | Zellmantel zum Pi | Kippwinkel Boden / Rücken / Front |
|---|---:|---|---:|---:|---|
| A · 159,4 × 103,8 × 124,59 | 799 g | 3,040 mm zwischen A- und C-Stecker | 7,61 mm | 20,81 mm | 34,8° / 41,0° / 35,3° |
| B · 159,4 × 141,9 × 85,69 | 793 g | 3,037 mm zwischen USV und Ladekabel | 6,03 mm | 19,41 mm | 51,2° / 25,6° / 9,1° |
| S · 195,9 × 127,57 × 105,31 | 851 g | 3,000 mm zwischen zwei Sensorplätzen und zwischen Buchse und Lagesensor | 15,35 mm | 28,55 mm | 45,4° / 29,9° / 17,4° |

Mit Flansch und Standpads beträgt der Platzbedarf ohne Außenkabel bei A 164,4 × 106,8 × 126,09 mm, bei B 164,4 × 144,9 × 87,19 mm und bei S 200,9 × 130,57 × 106,81 mm. Die Nachkommastellen dienen dem Abgleich mit dem Modell. Drucktoleranzen und Streuungen der Kaufteile können die Abstände aufzehren.

## Aufbau und Bezugssystem

X zeigt von vorn gesehen nach rechts, Y nach hinten, Z nach oben. Der Ursprung liegt mittig an der unteren Vorderkante der Schale. Das alte STEP verwendet X für die Tiefe. Das importierte Original hat einen Körper, 103,798 × 159,400 × 85,690 mm in seinen Achsen und 354,77 cm³ Material. Die neue Konstruktion übernimmt das 15°-Display, zwei Lautsprecherachsen mit 92 mm Abstand und das Gitter mit 17 × 5 Löchern Ø 4 im 8-mm-Raster. Die alte hintere Kabelöffnung entfällt. Bei B liegen hinten nur die vier versenkten USV-Schrauben und die rutschfesten Pads. Alle Schraubenköpfe müssen bündig sitzen.

- Die [Displayzeichnung, Seite 4](https://datasheets.raspberrypi.com/display/touch-display-2-product-brief.pdf) gibt 143,4 × 91,46 mm, R5, 0,7 mm Glas und 14,92 mm bis zur Pi-Auflage ab Glasrückseite an. Die Tasche mit 144,2 × 92,3 mm und R5,4 lässt etwa 0,4 mm pro Seite. Das Glas sitzt 0,9 mm unter der Oberfläche. Auf dem Absatz mit Durchlass 134 × 81,5 mm bleibt eine umlaufende Auflage. Dünne Isolierauflage und Halter mit der Glasstärke abstimmen. Bei S ist die Glasmitte 10 mm nach links versetzt.
- Der Pi 3B sitzt mit 58 × 49 mm Lochraster an der Displayrückseite. Seine Prüfhülle für HAT, Adapter, Lötstellen und innenliegende Stecker misst 96 × 56 mm von 16,52 bis 55 mm unter der äußeren Schräge. Für die Displayelektronik sind 126 × 74 × 10,5 mm ab Glasrückseite frei. Die Lautsprecherhüllen messen Ø 40 × 20 mm. Magnet, Anschlussfahnen und DSI-Schlaufe sind am realen Gerät zu vermessen. Die Baugruppe vereinfacht das Innenleben innerhalb dieser Hüllen.
- Das [Hersteller-STEP der D](https://files.waveshare.com/wiki/UPS-HAT-D/UPS-HAT-D%203D%20Drawing.zip) umfasst 297 Volumenkörper, zusammen 85 × 62,464 × 38,6 mm. Die 85 × 56 mm große Platine liegt in lokalen Koordinaten von u = −85 bis 0, v = 0 bis 56 und n = −1,6 bis 0. Die Schutzplatte beginnt bei n = −28,1. Die Pogo-Spitzen enden bei n = 10,5. Bei A ist die volle Hülle bis v = 62,5 reserviert. Bei B und S reicht sie bis v = 57,1, darüber liegt nur der Schalter in einem eigenen Block bis 62,5. Die optionale Referenzprüfung kontrolliert das am STEP.
- A trägt die D flach auf dem abnehmbaren Boden, B stehend an der Rückwand und S längs an der rechten Seitenwand. Vier 3-mm-Hülsen liegen ausschließlich unter den Stützpunkten der PMMA-Platte. Das Lochbild der D hat 58 × 49 mm bei u = −61,5 und −3,5, v = 3,5 und 52,5. Die Montage hat Ø 2,9 mm Durchgang und eine Kopfsenkung Ø 5,5 mm. Schraubenlänge, Gewindeeingriff in die vorhandenen M2,5-Bolzen, PMMA, Isolierung und Unterlegscheiben prüfen. Kein Schraubendruck auf Zellen oder Halter, keine losen Metallteile über den Pogo-Pins.
- Die Ladebuchse, H1, BOOT und der Schalter liegen an der Anschlusskante. Die Schaltermitte liegt bei A etwa bei (−2 / 83,2 / 38,1), B (28,5 / 103,8 / 68,5) und S (59,9 / 40,6 / 68,5). Schalter bei offener Montage bedienen, bevor die Displayeinheit eingesetzt wird. Kein außen zugänglicher Schieber. Zum Service bei A den Boden mit der USV abnehmen, bei B und S die Displayeinheit lösen. Leitungen müssen sich vorher lösen lassen.
- Der IIS2DULPX liegt auf zwei angeformten Schraubdomen. Zwei M2-Einsätze und ein diagonales Raster von 17 × 17 mm sind angenommen und vor der Ausarbeitung am Breakout zu bestätigen. Zwei SK9822 liegen am mittleren Gitter hinter einem Diffusor. Optionale Hüllen nehmen SHT45 und DS3231 auf. SHT45 zur seitlichen Luftöffnung führen und gegen Eigenwärme abschirmen. Die RTC nur mit separat verschlossenem, kindersicherem Knopfzellenfach einsetzen. Abschließende Halter für Lautsprecher, Glas, Klimasensor, RTC und Leitungen sind Teil der nächsten Stufe.

## Welche Größe wurde gesucht?

Für vorgegebene Montageorte, D-Drehungen, Hüllen und Kabelverläufe sucht `cassetto.py` zunächst die geometrische Untergrenze und prüft dann die Kandidaten aufsteigend. A variiert ausschließlich die Höhe, B die Tiefe, S skaliert alle drei Außenmaße mit demselben Faktor. Gemessen wird mit OpenCascade zwischen den Körpern, einschließlich der Kabelbögen. Für die Innenstecker gelten die unten angegebenen Grenzmaße. Die endgültige Schale mit Radien, Schraubdomen, Lippe und Boden wird zusätzlich gegen alle Einbauhüllen geprüft. Montageflächen, unmittelbar verbundene Gegenstücke und Passungen sind von der 3-mm-Regel ausgenommen. Der Prüfbericht listet diese Wandkontakte separat auf.

| Variante | Erstes passendes Rastermaß | Der unmittelbar kleinere Kandidat scheitert an |
|---|---|---|
| A | +38,9 mm Höhe | +38,8 mm lassen 2,98842 mm zwischen USV-Hülle und rechtem Lautsprecher |
| B | +38,1 mm Tiefe | +38,0 mm lassen 2,98864 mm zwischen 5-V-Leitung und Displayrückteil |
| S | +22,9 % | +22,8 % lassen 2,99983 mm zwischen H1-Stecker und Displayrückteil |

Die Ergebnisse sind Minima in diesem Raster und dieser Anordnung. Sie sind keine Fertigungszugabe. Vor dem finalen Entwurf die Toleranzen des konkreten Druckers und der Steckverbinder ergänzen und die Suche wiederholen. Bei S zeigt bereits das kleine Defizit des vorherigen Kandidaten, dass die Rechengenauigkeit über der erreichbaren Fertigungsgenauigkeit liegt.

## USB-C an der linken Seite

Die linke Wand ist bei allen drei Einbaurichtungen frei. Bei S trägt die rechte Wand die USV. Der Außenstecker verlässt das Gerät parallel zur Stellfläche. Für den Stecker und den zugfreien seitlichen Kabelbogen mindestens 60 mm außerhalb einplanen. Das Kabel darf weder unter das Gerät noch um das Bett geführt werden.

| Variante | Achse ab Front / Boden | Achshöhe über Tisch, Boden / Rücken / Front | Freie Kabelmittellinie innen |
|---|---|---|---|
| A | 79 / 27 mm | 28,5 / 26,3 / 80,5 mm | 225,5 mm |
| B | 91,8 / 21 mm | 22,5 / 51,6 / 93,3 mm | 234,5 mm |
| S | 50,5 / 23 mm | 24,5 / 78,57 / 52 mm | 234,5 mm |

Die ältere Planung in Git-Stand `8a04d91` nennt [B0GWR2ZLPM](https://www.amazon.de/dp/B0GWR2ZLPM), rund Ø 22 mm, 30 cm, 3 A und etwa 8 mm Einbautiefe. Eine belastbare Maßzeichnung dieses Artikels war nicht abrufbar. Die mechanische Vergleichsbasis ist deshalb [Adafruit 4218](https://www.adafruit.com/product/4218). Der Anbieter nennt Bohrungen von 21,5 bis etwa 27 mm und Wandstärken bis 16 mm. Die [Maßaufnahme](https://cdn-blog.adafruit.com/uploads/2022/05/4218_diameters.png) zeigt ca. Ø 29,5 mm mit Mutter und Ø 27,5 mm am Kragen. Die [Zeichnung PCM-0165](https://cdn-shop.adafruit.com/product-files/4218/P4218_C12430-001_PCM-0165_TYPE_C_F-_MTYPE_C_M__30CM.pdf) nennt Ø 4,8 mm und 300 ± 15 mm Gesamtlänge. Sie enthält keine belastbare 3-A-Freigabe. Die Darstellung der zusammengefassten Versorgungspins ist missverständlich. Diese Referenz ist **keine elektrische Kaufempfehlung**.

Das Modell reserviert Ø 22,4 mm in einer 3-mm-Wand, Ø 30 × 5 mm für die Mutter, einen Gewindekörper Ø 21,8 bis 20 mm ab Außenwand und Ø 12 bis 28,5 mm einschließlich Knickschutz. Die Länge ab Außenwand ist eine Annahme. Der äußere Kragen steht 5 mm vor. Für A gilt ein gerader Innenstecker bis 13,5 × 34 × 9,5 mm. B und S brauchen eine andere Durchführung mit flachem 90°-Stecker bis 24 × 12 × 8 mm. Der gerade Stecker der Referenz passt dort nicht. Die 25 mm des Winkelendes sind ein angesetztes Wegmaß. 7 mm Eintauchtiefe des Steckers sind einkalkuliert. Der USB-A-Winkelkörper darf 14 × 13 × 9 mm nicht überschreiten.

Die Leitungsmitte folgt Geraden und tangentialen Bögen mit 19,2 mm Radius (4 × Kabeldurchmesser als Annahme). Die Schleifen in `pruefung.json` sind auf 300 mm Nennlänge gelöst. Mit dem Muster nachmessen, besonders die ±15 mm Streuung, den zulässigen Biegeradius und Platz zum Anziehen der Mutter. Die Umspritzung am Flansch und eine isolierende Klemme am geraden Abschnitt nach dem Bogen sollen die Steckverbindung entlasten. Bei A bietet sich der lange vordere Querabschnitt an, bei B der untere Querabschnitt und bei S der hintere. Die Klemme, Servicelänge und Montagereihenfolge am ausgewählten Entwurf festlegen. Leitungen dürfen weder an den Zellen scheuern noch die Pogo-Pins berühren.

## Elektrische Entscheidung und Prüfgrenzen

1. **Getrennte USV, Ausgang H1 bevorzugt.** Der [Schaltplan](https://files.waveshare.com/wiki/UPS-HAT-D/UPS_HAT_(D)_Schematic.pdf) führt H1 auf die 5-V-Schiene. Ein kurzer, stromgeeigneter Winkelabgang lässt sich lösen und vermeidet eine improvisierte Kontaktierung freistehender Federstifte. Der rote Kabelkörper Ø 4,8 reicht bis zur Pi-Hülle. Innerhalb der Hülle gehen zwei kurze isolierte Adern, z. B. 0,5 mm², zum zugentlasteten, gegen Überstrom geschützten 5-V-/GND-Abzweig am Adapter, Pin 2 / 6 parallel zu J1. Pin 4 am Displaystecker bleibt frei. Sicherung, Stromtragfähigkeit und Verpolschutz vor Freigabe dimensionieren. GPIO-Einspeisung umgeht den üblichen Eingangsschutz des Pi. Keine zweite Versorgung über Mikro-USB, kein Rückspeisen. H1 nur nach eigenem Kontakt-, Last- und Temperaturtest verwenden. Bei ungenügender Belastbarkeit einen verriegelten, geprüften Träger für die Pogo-Kontakte neu konstruieren.
2. **Last messen.** Aus der bisherigen Planung ergeben 1,34 A Pi + 0,28 A Display + 0,60 A Ton + 0,04 A Logik/Sensoren + 0,05 A LED rund 2,31 A. 2,5 A sind ein Prüfziel, keine garantierte Ausgangsleistung. Laut [Waveshare](https://www.waveshare.com/wiki/UPS_HAT_(D)) gelten ca. 4 A nur bei vollen Zellen und angeschlossener Versorgung. Die Grenze von H1 ist separat zu klären. Mit niedrigem und hohem Ladezustand, WLAN, Ton und beleuchtetem Display testen. Am Pi 4,75–5,25 V und keine Unterspannung, Aussetzer oder Neustarts beim Ein- und Ausstecken. Beim Laden unter Last steigenden Ladezustand nachweisen. Die alte 2-A-Buchse entfällt.
3. **Nur 5 V am Eingang.** Die D besitzt bereits je 5,1 kΩ an CC1 und CC2. Ohne Zellen zunächst auf Kurzschluss, getrennte CC-Durchleitung und fehlende zusätzliche Widerstände prüfen. In beiden inneren und beiden äußeren Steckrichtungen mit geeigneter USB-C-Last und 5-V-/3-A-Quelle bis zum vorgesehenen Strom prüfen. Keine höhere Spannung anfordern. Bei ungeklärtem Pinplan oder auffälligem Spannungsfall die Durchführung verwerfen.
4. **I²C optional.** INA219 bei 0x43 und MCU bei 0x2D kollidieren nicht mit 0x18, 0x1a, 0x44 oder 0x68. SDA und SCL über eine isolierte Kontaktierung und gemeinsame Masse, ausschließlich 3,3-V-Buspegel. Pull-ups und Buskapazität kontrollieren. Warnschwelle, Abschalten und Wiederanlauf bei leerem Akku testen. Keine Softwareänderung in diesem Entwurf.

## Druck und Sicherheit

- Schale mit offener Unterkante aufs Bett, Boden separat flach. 3 mm Nennwand, R8 außen an den Ecken, R5 innen, kurze Brücken über den Lüftungsschlitzen. Für 0,4-mm-Düse vier bis fünf Konturen als Startpunkt. Die waagerechte USB-Öffnung, Dome und Auflage benötigen lokale Stützen. Die breiten Dachflächen bei B und S im Slicer auf Brücken prüfen, bei Bedarf abstützen oder die Blende später abtrennen. Die vier Bodendome haben 4,1-mm-Piloten für M3-Einsätze und der Boden Ø 3,4 mm Durchgang. Einsatzdatenblatt, Schraubenköpfe, Drehmoment, Fugen und Wandfestigkeit zuerst an einem Abschnitt prüfen.
- PETG als Rechenbasis, ASA als wärmebeständigere Option mit geeignetem Drucker und Abluft. PLA nahe den Zellen wegen der geringeren Wärmeformbeständigkeit vermeiden. Die Materialwahl allein bietet keinen Brandschutz. Seitliche Lüftung in zwei Höhen mit je fünf Schlitzen 2,8 × 13 mm pro Reihe und Seite. Drei kleinere Luftöffnungen zum SHT45. Luftwege frei halten, nicht auf Decke, Matratze oder Kissen laden.
- Je vier rutschfeste Pads pro Lage, 1,5 mm vorstehend, Ø 10 mm am Boden und Ø 8 mm auf Rückseite und Front. Gegen Ablösen und Verschlucken sichern. Die Schätzung verwendet 1,27 g/cm³ PETG mit effektiv 85 % Material im CAD-Volumen, 70 g pro Zelle, 105 g Display und Modellmassen aus `weights`. Der kleinste Abstand der Schwerpunktprojektion zur Linie zweier benachbarter Padmitten geteilt durch die Schwerpunktshöhe liefert den Tangens des Kippwinkels. Tisch eben und starr, ohne Zug oder Rutschen. Am Muster Neigung, Schieben und Kabelzug in allen drei Lagen testen, besonders B auf der Front.
- **Laden im geschlossenen Gehäuse nur als beaufsichtigter Prüfaufbau.** Passende, unbeschädigte, gleiche 21700-Flat-Tops mit gleichem Ladezustand verwenden. Zellen vor Montagearbeiten herausnehmen. Erst trocken ohne Zellen montieren. Polung, Isolierung, sichere Zellhalter und zugentlastete Kontakte prüfen. Temperaturfühler an beiden Zellen, Ladebuchse, Innensteckern, Wandler und zugänglicher Oberfläche anbringen. Bei niedrigem und hohem Ladezustand mit maximaler Last in allen drei Lagen bis zur thermischen Beharrung testen. Projektgrenzen beim Laden sind 5 bis unter 40 °C an beiden Zellen. Abbruch ab 40 °C an Zelle oder Außenfläche, 45 °C an Buchse oder Stecker und 70 °C am Wandler. Strengere Herstellervorgaben gehen vor. Bei Geruch, Verformung oder instabiler Versorgung sofort abbrechen. Keine Nutzung im Kinderzimmer vor mechanischer, elektrischer und thermischer Freigabe.

## Reproduktion und Dateien

Mit Python 3.12 in einer Umgebung mit `build123d==0.15.0` und `trimesh==5.2.5` aus diesem Verzeichnis starten. Die externen STEP-Modelle sind nur zum optionalen Referenzabgleich erforderlich. Ein einzelner Variantenbuchstabe begrenzt die Generierung und Prüfung auf diese Variante.

```sh
python -I cassetto.py
python -I verify.py
python -I verify.py --original /tmp/cassetto-cad/orig.step --ups /tmp/cassetto-cad/dl/upsd/UPS-HAT_D.stp
```

- [cassetto.py](cassetto.py) enthält Parameter, Montagekoordinaten, Suche, B-Rep-Konstruktion und Export. [verify.py](verify.py) importiert die STEP-Dateien neu und prüft Volumina, Maße, Überschneidungen und STL-Netze. Python ohne Optimierung verwenden, damit die Prüfungen aktiv bleiben.
- [ansicht.js](ansicht.js) liest die lokalen Dreiecksnetze und Schnitte. Maße, Winkel, Masse und Schwerpunkt kommen aus dem Export. Redaktionelle Texte und Empfehlung bei Parameteränderungen aktualisieren. [Three.js 0.160.1](three/three-0.160.1.min.js) ist lokal eingebunden, [MIT-Lizenz](three/LICENSE).
- A, B und S enthalten jeweils `gehaeuse.step` (zwei Teile), `baugruppe.step` (66 Körper), `schale.stl`, `boden.stl`, `modell.js` und `pruefung.json`. STL in Millimetern. Das Prüfergebnis gilt für die vereinfachten Bauteilhüllen und nominalen Kabelwege. Die Dateien dienen der Auswahl und der weiteren Ausarbeitung.

| Datei | A | B | S |
|---|---|---|---|
| Druckteile | [gehaeuse.step](A/gehaeuse.step) | [gehaeuse.step](B/gehaeuse.step) | [gehaeuse.step](S/gehaeuse.step) |
| Baugruppe | [baugruppe.step](A/baugruppe.step) | [baugruppe.step](B/baugruppe.step) | [baugruppe.step](S/baugruppe.step) |
| Schale | [schale.stl](A/schale.stl) | [schale.stl](B/schale.stl) | [schale.stl](S/schale.stl) |
| Boden | [boden.stl](A/boden.stl) | [boden.stl](B/boden.stl) | [boden.stl](S/boden.stl) |
| Ansichtsnetz | [modell.js](A/modell.js) | [modell.js](B/modell.js) | [modell.js](S/modell.js) |
| Messbericht | [pruefung.json](A/pruefung.json) | [pruefung.json](B/pruefung.json) | [pruefung.json](S/pruefung.json) |

**Herkunft und Lizenz.** Die Gehäuse sind abgeleitete Neuzeichnungen von [Mello, Emiel Janson](https://makerworld.com/en/models/2692843-distraction-free-spotify-player-for-kids). Original und abgeleitete Gehäuse unter CC BY-NC-SA gemäß der Lizenzangabe im Original. Geändert wurden Außenmaße, Wandaufbau, Teilung, Aufnahmen, Lüftung, Buchse und Standflächen. Keine Original-STEP-Datei ist im Paket enthalten. Technische Platzhalter sind vereinfachte eigene Darstellungen.
