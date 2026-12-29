# Cassetto Nachtlicht

> [!CAUTION]
> **Noch nicht gedruckt, noch nicht gebaut.** Alle Maße kommen aus Datenblättern, aus der Zeichnung des Netzteils oder aus Rechnung. Nachbauen geht bis zum Test mit 5 V auf dem Tisch. Das Netzteil darf in der geschlossenen Kugel laufen. In die Steckdose kommt die Lampe trotzdem nur zusammen mit einer Elektrofachkraft, siehe [„Hier anhalten“](../../docs/bauanleitung-nachtlicht/index.html#halt). Nicht über Nacht und nicht im Kinderzimmer, bis alles auf der Seite [„Freigabe“](../../docs/bauanleitung-nachtlicht/index.html#freigabe) erfüllt ist.

Eine leuchtende Kugel für die Steckdose, die Rot und Grün des Aufstehlichts mitmachen soll.

- [Bauanleitung](../../docs/bauanleitung-nachtlicht/index.html) mit 3D-Modell, Filmen, Teileliste und einer Vorschau zum Ausprobieren
- [Konzept](../../docs/nachtlicht.html) mit Entscheidungen, Verbindung zum Cassetto und Quellen
- [Testprogramm](../../firmware/nachtlicht-test/nachtlicht-test.ino) für den XIAO ESP32-C6, GPL-3.0
- [Programm der Lampe](../../docs/entwicklung.md#firmware-des-nachtlichts), GPL-3.0, bisher nur im Emulator gelaufen

Hardware und Anleitung stehen unter [CC BY-NC-SA 4.0](../../LICENSES/CC-BY-NC-SA-4.0.txt).

230 V gibt es nur im fertigen Netzteil Mean Well NGE12E05-USB. Es wird nie geöffnet. In den gedruckten Teilen sind ausschließlich 5 V. Die Prüfzeichen gelten für das Netzteil allein, nicht für die Lampe.

## Dateien

| Datei in `druck/` | Was | Größe in mm | PETG |
|---|---|---|---|
| `00-probe-fuss`, `00-probe-haube` | Passprobe: die hinteren Scheiben von Träger und Haube | 73 × 73 × 8,5 und 93 × 93 × 10,8 | 21 g |
| `00-probe-kuppe` | der vorderste Teil der Haube: Druckbild und Licht | 77 × 77 × 18 | 11 g |
| `00-attrappe` | ersetzt beim Falltest das Netzteil, mit 85 % Füllung gleich schwer | 28 × 48 × 59,4 | 86 g |
| `01-traeger` | umschließt das Netzteil, trägt LEDs und Elektronik | 73 × 73 × 58 | 33 g |
| `02-boden` | hält das Netzteil von hinten | 66 × 67 × 2,5 | 7 g |
| `03-haube-kugel` | die Kugel | 100 × 100 × 79,8 | 51 g |

Jedes Teil gibt es als 3MF zum Drucken und als STEP zum Bearbeiten. `baugruppe.step` zeigt alles eingebaut, `pruefung.json` enthält die Prüfwerte, `modell.js` die Netze für Bauanleitung und Konzept. Druckeinstellungen stehen in den 3MF nur als Text, im Druckprogramm stellst du sie selbst ein.

## Gemessene Werte eintragen

Mean Well nennt nur Breite, Höhe und Länge, mit ±1 mm. Platte, Stecker und USB-Buchse sind aus der Zeichnung abgegriffen. Deshalb zuerst messen:

```sh
python3.12 -m venv ~/nachtlicht-cad
~/nachtlicht-cad/bin/pip install build123d==0.15.0 trimesh==5.2.6 manifold3d==4.0.0
~/nachtlicht-cad/bin/python -I nachtlicht.py --out ~/nachtlicht-druck --mass platte_t=4.6 laenge=54.2
~/nachtlicht-cad/bin/python -I nachtlicht.py --nur-pruefen --mass platte_t=4.6   # schreibt nichts
```

Eigene Maße brauchen einen eigenen Ordner, damit die fertigen Dateien in `druck/` bleiben. Passt etwas nicht, nennt das Skript den Grund und schreibt nichts. Unter Windows heißt es `py -3.12` und `Scripts` statt `bin`.

| Maß | Name | Modell | Rechnerisch passt |
|---|---|---|---|
| Netzteil, Breite × Höhe | `breite`, `hoehe` | 28 × 48 | 27,5 bis 28,5 × 47,5 bis 48,5 |
| Netzteil, Länge ohne Stecker | `laenge` | 55 | 54,3 bis 55,5 |
| Platte zwischen Stecker und Netzteil | `platte_t` | 4,4 | 4,3 bis 4,5 |
| Schalterrahmen, Überstand vor der Steckdose | `rahmen` | 1,4 | bis 1,5 |
| USB-Winkelstecker, Höhe über der Buchse | `stecker_t` | 15 | bis 15,5 |
| USB-Winkelstecker, Länge mit Knickschutz | `knick_l` | 24 | bis 24,5 |
| Knickschutz, Durchmesser | `knick_d` | 8,4 | bis 9 |
| Knickschutz, Mitte über der Buchse | `knick_z` | 10,5 | bis 11 |

Alle weiteren Maße mit Grenzen stehen auf der Seite [„Messwerte eintragen“](../../docs/bauanleitung-nachtlicht/index.html#werte), die auch den Befehl schreibt. Manche Maße stören nur zusammen, das prüft die Seite ebenfalls. Platte und Länge dürfen zusammen höchstens 59,9 mm ergeben, sonst braucht es eine größere Kugel. Ob es wirklich passt, zeigt erst die Passprobe.

## Verdrahtung

Noch nicht erprobt. Lochplan, Tabelle aller Pins und Bilder stehen in der [Bauanleitung](../../docs/bauanleitung-nachtlicht/index.html#treiber).

| Von | Nach |
|---|---|
| USB rot | Schmelzsicherung 750 mA flink, danach 5 V für LEDs, Treiber und Elko |
| 5 V | Schottky-Diode 1N5817, danach Pin 5V des XIAO |
| USB schwarz | GND für alles |
| XIAO D10 (GPIO18) | Treiber 1A, 1Y über 100 Ω an DI |
| XIAO D8 (GPIO19) | Treiber 2A, 2Y über 100 Ω an CI |
| Treiber 1A und 2A | je 10 kΩ nach GND |
| Treiber 1OE, 2OE, 3OE, 4OE, 3A, 4A | GND |
| Fühler NTC 10 kΩ, B 3950 | zwischen D0 (GPIO0) und D2 (GPIO2), dazu 10 kΩ von D0 nach D1 (GPIO1) |

Reihenfolge der 25 LEDs, von vorn gesehen: rechts von unten nach oben (6), oben (3), links nach unten (6), unten (3), vorn (4), vorn oben (3). SK9822 über SPI, Modus 0, 1 MHz, 110 Bytes je Bild. Die Diode verhindert, dass ein Computer am USB-C-Anschluss die LEDs speist. Trotzdem nie Computer und Netzteil gleichzeitig anstecken.

Die Schmelzsicherung ist zusätzlicher Schutz für den Fall, dass alle LEDs voll leuchten: gerechnet 1,5 A. Das ist das Doppelte ihres Nennstroms: Die Littelfuse 0251.750 trennt dann laut Datenblatt nach höchstens 1 s, für die ESKA 823616 haben wir keine Kennlinie gefunden. Bei einem harten Kurzschluss schaltet voraussichtlich zuerst das Netzteil ab und versucht es immer wieder.

Das Testprogramm hält die LEDs rechnerisch unter 350 mA. Es macht sie erst nach drei guten Temperaturmessungen an und sofort dunkel, wenn der Fühler fehlt, das Netzteil 60 °C oder der Chip 95 °C erreicht. Nach drei schlechten Messungen bleibt es dunkel, bis die Lampe neu startet. Das trennt keinen Strom: Das Netzteil bleibt unter Spannung.

## Neue Hauben

`haube(aussen, innen)` in `nachtlicht.py` nimmt zwei beliebige Vollkörper und setzt Nasen, Stützen und die Tasche für den Riegel selbst hinein. Wer in einem anderen Programm zeichnet, nimmt `00-probe-haube.step` als hinteren Rand. `pruefen()` testet, ob sich die Haube aufsetzen lässt, hält und nichts berührt.

## Was das Skript prüft

- Eingebaut durchdringt sich nichts, zur Haube bleibt überall mindestens 1 mm Luft, wo nichts anliegen soll.
- Die Haube lässt sich gerade aufsetzen und um 28° drehen, falsch herum passt sie nicht. Verriegelt hat sie nach der Zeichnung 0,1 mm Spiel nach vorn, 0,2 mm nach hinten, 0,3 mm zur Seite und 0,8° beim Drehen. Der Druck kommt dazu.
- Das Netzteil lässt sich einschieben und sitzt danach fest. Vom USB-Kabel ist ein grober Körper dabei. Die dünnen Litzen sind nur im 3D-Modell gezeichnet und nicht Teil dieser Prüfung.
- Um Muttern, Senkungen und Riegel steht die volle Wand.
- Rahmen und Schalterwippe bleiben frei, unter der Wippe sind mindestens 2 mm Platz. Verkehrt herum stößt die Lampe an.
- Unmögliche Maße werden vor dem Rechnen abgelehnt.
- Geschriebene Dateien werden neu eingelesen und verglichen.

Gewicht und Drehmoment sind Schätzungen aus Volumen und Datenblatt: rund 205 g und 0,08 bis 0,11 Nm. IEC 60598-2-12 erlaubt 0,25 Nm. Nicht geprüft sind Festigkeit, Wärme, Fall und Funk, das geht nur am gebauten Stück.

## Bauanleitung ändern

Inhalt in `anleitung/schritte.py` und `werkzeug.py`, Zeichnungen in `zeichnungen.py`, Filme in `film3d-schritte.js`, 3D-Teile in `netze.js`, Vorschau in `zimmer.js`.

```sh
python3 ../gehaeuse-v2/anleitung_buendeln.py nachtlicht
node ../gehaeuse-v2/anleitung/original/standbilder.cjs <playwright-core> <Chrome> nachtlicht  # nach Änderungen am Film, danach noch einmal bündeln
```
