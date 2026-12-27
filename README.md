<h1><picture><source media="(prefers-color-scheme: dark)" srcset="docs/logo/cassetto-dunkel.svg"><img src="docs/logo/cassetto-hell.svg" alt="Cassetto" width="380"></picture></h1>

Ein Hörspiel-Lautsprecher für Kinder zum Selberbauen: Figuren antippen, Folge aussuchen, zuhören. Er spielt über Spotify, merkt sich die Stelle und zeigt nachts mit Rot und Grün, ob schon Zeit zum Aufstehen ist.

> **Baut stark auf [Mello](https://github.com/emieljanson/mello) von [Emiel Janson](https://github.com/emieljanson) auf.** Die Idee, die Auswahl der Bauteile, die Form des Gehäuses und viel Wissen darüber, wie Spotify, Bluetooth und WLAN auf dem Raspberry Pi zuverlässig laufen, stammen von Emiel. Ohne diese Arbeit gäbe es dieses Projekt nicht. Danke, Emiel! Was genau woher kommt, steht in [CREDITS.md](CREDITS.md). Dieses Projekt ist unabhängig und kein offizieller Nachfolger. Das Original: [Quelltext](https://github.com/emieljanson/mello) · [Gehäuse](https://makerworld.com/en/models/2692843-distraction-free-spotify-player-for-kids) · [Bauvideo](https://youtu.be/4tn8OtKkvs8) · [mello.kids](https://mello.kids/)

**In English:** A build-it-yourself audiobook speaker for kids, running on a Raspberry Pi 3B with a 5" touch display. It builds heavily on [Mello by Emiel Janson](https://github.com/emieljanson/mello): the idea, the choice of parts, the shape of the case and a lot of the hard-won knowledge are Emiel's work. The software here is a rewrite in Rust and Slint; the interface and all documents are in German. The battery case is an **untested prototype – please do not build or charge it yet**.

![Startseite mit Figuren](hardware/gehaeuse-v2/anleitung/bildschirme/startseite.webp)

## Was er kann

- **Hören:** Figuren und ihre Folgen, Weiterhören an der gemerkten Stelle, Kapitel, automatische Pause
- **Eltern-App:** im Browser des Handys, nur im Heimnetz: Figuren suchen, sortieren und ausblenden, Einstellungen, Updates
- **Aufstehlicht:** Rot heißt liegen bleiben, Grün heißt aufstehen
- **Einschlafen:** Hörbuch zum Einschlafen, das von selbst leiser wird und aufhört
- **Updates:** signiert, nachts von selbst, mit Rückfall auf die alte Version

## Zwei Gehäuse

| | Originalgehäuse | Neues Gehäuse mit Akku |
|---|---|---|
| Stand | Anleitung vorhanden | **Prototyp, nicht fertig erprobt** |
| Strom | Netzteil | Akku und Magnetkabel, dazu Licht im Sockel |
| Druckdaten | [bei Emiel Janson](https://makerworld.com/en/models/2692843-distraction-free-spotify-player-for-kids) | [hardware/gehaeuse-v2](hardware/gehaeuse-v2/README.md) |
| Bauanleitung | [im Browser öffnen](https://neobarthold.github.io/cassetto/docs/bauanleitung/) | [Entwurf ansehen](https://neobarthold.github.io/cassetto/docs/bauanleitung-akku/) |

Alles auf einen Blick: **[neobarthold.github.io/cassetto](https://neobarthold.github.io/cassetto/)**. Die Anleitungen sind einzelne HTML-Dateien aus [docs/](docs) und laufen heruntergeladen auch ohne Internet.

> [!CAUTION]
> **Das Gehäuse mit Akku bitte noch nicht nachbauen.** Die Schutzschaltungen für den Ladeweg sind nicht ausgelegt, der Ladeeingang ist nicht gemessen, und es gibt noch kein fertiges Gerät. Lithium-Zellen können bei Fehlern brennen. Nicht über den Magnetanschluss laden, nicht unbeaufsichtigt betreiben, nicht ins Kinderzimmer stellen.

## Zubehör: Nachtlicht

Eine leuchtende Kugel für die Steckdose, 3D-gedruckt, mit WLAN und Bluetooth. Sie soll Rot und Grün des Aufstehlichts mitmachen. **Entwurf, noch nie gedruckt oder gebaut.** Vorhanden sind Konstruktion, Bauanleitung, ein Testprogramm für die LEDs und eine virtuelle Lampe, mit der sich Plan und Karte in der Eltern-App [am Rechner ausprobieren](docs/entwicklung.md#nachtlicht) lassen. Das [Programm für den Funkchip](docs/entwicklung.md#firmware-des-nachtlichts) lief bisher nur im Emulator und noch ohne Bluetooth, auf dem Cassetto ist die Karte deshalb ausgeschaltet. Nachbauen geht bis zum Test mit 5 V auf dem Tisch.

[Ausprobieren](https://neobarthold.github.io/cassetto/docs/bauanleitung-nachtlicht/#ausprobieren) · [Bauanleitung](https://neobarthold.github.io/cassetto/docs/bauanleitung-nachtlicht/) · [Konzept](https://neobarthold.github.io/cassetto/docs/nachtlicht.html) · [Druckdaten](hardware/nachtlicht/README.md)

> [!CAUTION]
> **In die Steckdose nur mit einer Elektrofachkraft.** Das Netzteil darf in der geschlossenen Kugel laufen, die ganze Lampe hat aber noch niemand geprüft. Bis dahin nicht über Nacht und nicht im Kinderzimmer.

## Software einrichten

Du brauchst einen Raspberry Pi 3B mit Raspberry Pi OS Lite 64-bit (Trixie), Benutzer `cassetto` und SSH, das Raspberry Pi Touch Display 2 (5") und ein WM8960 Audio HAT.

```sh
git clone https://github.com/neobarthold/cassetto.git && cd cassetto
scp -r scripts keys cassetto@cassetto.local:cassetto-install/
ssh -t cassetto@cassetto.local 'sudo cassetto-install/scripts/install.sh --latest'
```

Das Skript lädt die neueste Release, prüft Signatur und Prüfsumme, richtet alles ein und startet neu.

**Spotify:** Du brauchst Premium, einen eigenen [Soloist-Schlüssel](https://developer.spotify.com/documentation/soloist) und eine eigene [Entwickler-App](https://developer.spotify.com/dashboard). Schlüssel gehören nur auf dein Gerät, nie ins Repo. Halte dich an die [Regeln für Entwickler](https://developer.spotify.com/policy). Ohne Zugang läuft der Cassetto mit einer Beispiel-Bibliothek ohne Ton. Die Schritte stehen in der [Entwicklerdoku](docs/entwicklung.md#spotify).

## Mitentwickeln

Am Mac startet die Oberfläche ohne Gerät im Fenster:

```sh
cargo run -p cassetto-core --release
```

Aufbau, Konfiguration, Tests, Updates und Releases beschreibt die [Entwicklerdoku](docs/entwicklung.md). Verweise auf die „README“ in `system/` und `migrations/` meinen dieses Dokument. Fehler und Ideen gern als Issue, Sicherheitslücken bitte wie in [SECURITY.md](SECURITY.md) beschrieben.

## Lizenz

| Teil | Lizenz |
|---|---|
| Software, auch `firmware/` | [GPL-3.0](LICENSE) |
| Gehäuse, Druckdaten und Anleitungen: `hardware/`, `docs/bauanleitung*`, `docs/startseite/`, `docs/gehaeuse-*.html`, `docs/nachtlicht.html` | [CC BY-NC-SA 4.0](LICENSES/CC-BY-NC-SA-4.0.txt), nach Mello von Emiel Janson |
| Wissen und Werte aus der Software von Emiel Janson | [MIT](LICENSES/MIT-mello-emieljanson.txt) |
| `vendor/femtovg`, `hardware/gehaeuse-v2/three`, Schriften | eigene Lizenz im jeweiligen Ordner |

Die Gehäuse dürfen nicht verkauft oder anders kommerziell genutzt werden.

Ein privates Bastelprojekt ohne Gewähr. Wer nachbaut, ist selbst für die Sicherheit verantwortlich, besonders bei Strom, Akkus und allem, was Kinder in die Hand bekommen. Keine Verbindung zu Spotify, Raspberry Pi oder den Rechteinhabern der genannten Hörspiele. Die Namen in der Beispiel-Bibliothek dienen nur der Anschauung, Bilder der Hörspiele enthält das Repo nicht.
