# Entwicklerdoku

Aufbau, Konfiguration, Tests, Updates und Releases im Detail. Überblick und Einrichtung stehen in der [README](../README.md), was von Emiel Jansons Mello stammt, in [CREDITS.md](../CREDITS.md). „Alte Mello“ meint hier immer Emiels Original.

Konzept und Entwürfe liegen daneben: `konzept.html`, `prototyp.html`, `aufstehlicht.html`, `einschlafhoerbuch.html`, `hardware-umbau.html`. Pfade gelten ab der obersten Ebene des Repos.

**Stand: Phase 5 (Spotify).** Der Cassetto startet beim Einschalten direkt in die App
(`cassetto.service`) und aktualisiert sich selbst aus signierten GitHub Releases, mit Probestart und automatischem
Rückfall (siehe [Updates](#updates)). Die App hat eine Bibliothek in SQLite (Figuren, Folgen, Kapitel, Hörstand,
Einstellungen) und spielt über eine austauschbare Musikquelle ab: Weiterhören an der gespeicherten Stelle,
Kapitel vor/zurück, Springen per Fortschrittsleiste, Auto-Pause („Gute Nacht“), Lautstärke in drei Stufen über den
WM8960-Mixer, Display-Schlaf nach 2 min. Mit Soloist-Schlüssel und Spotify-Zugang spielt der Cassetto echtes Spotify
über **Spotify Soloist** (Spotify-Connect-Lautsprecher „Cassetto“, Migration 0008 richtet alles ein); ohne läuft die **simulierte
Quelle** (spielt „stumm“ in Echtzeit) mit der Beispiel-Bibliothek aus dem Prototyp (siehe
[Spotify](#spotify)).

Seit Phase 3 verwalten Eltern den Cassetto vom Handy im Heimnetz unter **http://cassetto.local** (oder der IP-Adresse):
koppeln per Code vom Gerätebildschirm, Figuren suchen und importieren, Reihenfolge, Ausblenden, „Neue Folgen
automatisch“, Einstellungen, Update-Status und „Jetzt aktualisieren“ (siehe [Eltern-App](#eltern-app)).

Seit Phase 4 gibt es einen versteckten Notzugang am Gerät: **Logo „cassetto“ auf der Startseite 3 s halten** öffnet die
Einstellungen (WLAN, Bluetooth, Kopplungscode, Info, Neu starten); **zweimal schnell auf das Logo tippen** schaltet das
Display aus. Neue WLANs kommen über den Hotspot
„Cassetto-Setup“ mit Einrichtungsseite aufs Gerät, ein WLAN-Wächter holt verlorene Verbindungen zurück, Bluetooth-
Kopfhörer lassen sich suchen, koppeln und verbinden (siehe [Einstellungen am Gerät](#einstellungen-am-gerät)).
Ton über Bluetooth fehlt noch (siehe [Bluetooth-Ton](#bluetooth-ton-nächster-schritt)).

## Starten

```sh
cargo run -p cassetto-core --release
```

Das Fenster ist fest 1280 × 720 (logische Pixel) und nicht skalierbar. App-Daten (Bibliothek `library.db`,
Cover `covers/`) liegen in

- Gerät: `/var/lib/cassetto/app/` (wenn beschreibbar)
- sonst: `~/Library/Application Support/cassetto` (Mac) bzw. `~/.local/share/cassetto` (Linux) – nur von Hand
  gestartet. Als Dienst (`NOTIFY_SOCKET` gesetzt) weicht die App nicht still aus: Ist `/var/lib/cassetto/app/`
  nicht beschreibbar, steht ein Fehler im Log und sie läuft ohne Speichern (Bibliothek nur im Speicher).
- oder `CASSETTO_APP_DIR=<ordner>` (Entwicklung, Tests)

Ist die Bibliothek leer und die Quelle `fake`, legt die App die Beispiel-Bibliothek an (7 Figuren, 614 Folgen à
8–14 Kapitel, Hörstand wie im Prototyp). Ein Hintergrund-Thread erzeugt dazu die Beispiel-Cover
(`covers/sample-<figur>-<nr>_<236|262|480>.png`, gut 1.800 Dateien, ca. 190 MB, ca. 2–6 s am Mac, einige Minuten
auf dem Pi). Fehlende Cover werden beim Anzeigen erzeugt; der Ordner `covers/` ist von der Datensicherung des
Updaters ausgenommen.

### Konfiguration

`/etc/cassetto/cassetto.toml` (fehlt sie: Standardwerte; unbekannte Schlüssel werden ignoriert). Die App läuft als
`cassetto` und muss die Datei lesen können: `sudo install -m 644 -o root -g root cassetto.toml /etc/cassetto/` (Ordner
`/etc/cassetto` 0711, siehe Migration 0006). Fehlen die Leserechte, steht im Log „KEINE LESERECHTE“:

Ohne `source` leitet die App die Quelle ab: **Soloist**, wenn `/etc/cassetto/soloist-key` und
`/etc/cassetto/spotify-client.toml` beide da sind, sonst `fake`. Ein eingetragenes `source` (oder `CASSETTO_SOURCE`)
gewinnt immer. Keine Migration schreibt `cassetto.toml` (siehe [Spotify](#spotify)).

```toml
source = "fake"                       # "fake" (simuliert) oder "soloist"; fehlt: abgeleitet (s. o.)
soloist_url = "ws://127.0.0.1:9090"   # WebSocket von Spotify Soloist
web_port = 80                         # Eltern-App (fehlt: 80 im Dienst, sonst 8080)
light_max_ma = 150                    # Sockellicht: Stromgrenze in mA, höchstens 150
lamps = false                         # Nachtlicht für die Steckdose (Entwurf, siehe „Nachtlicht“)
```

Einstellungen der Eltern stehen in der Bibliothek (Tabelle `settings`, Standard in Klammern):
`auto_pause_minutes` (30; 15/30/60/120, 0 = unbegrenzt), `resume_hours` (Weiterhören-Dauer, 96; 12/24/48/96),
`volume_levels` (JSON, drei Stufen je Ausgang, Standard wie die alte Mello: Lautsprecher 88/94/98 %,
Bluetooth 20/40/65 %), `volume_level` (gewählte Stufe 0–2, Standard 1). Nur am Gerät einstellbar (die Eltern-App
liest und schreibt sie nicht, ein Speichern dort lässt sie stehen): `home_layout` (Startseite, `auto`;
`one_row`/`two_rows`) und `wake_look` (Aussehen des Aufstehlichts aus dem
[Lichtlabor](#lichtlabor--aussehen-des-aufstehlichts), JSON; Standard „Zu früh“ Mond · Rot · 66 % · Groß ·
Beleuchtung 7 · Ruhig, „Aufstehen“ Verlauf · Grün · 73 % · Mittel · Beleuchtung 10 · Atmen, Stufen bezogen auf
`level_max` 31). Am Gerät **und** in der Eltern-App einstellbar ([Aufstehlicht](#aufstehlicht)): `wake_enabled`
(aus; `1`/`0`), `wake_time` (Aufstehzeit Mo–Fr-Morgen, `07:00`), `wake_weekend_time` (Sa/So-Morgen, `08:00`),
`wake_red_minutes` (Rot-Vorlauf, 0; 0/30/60/90/120/150/180, 0 = „Ab Start“: Rot nur nach „Jetzt starten“),
`wake_green_minutes` (Grün-Dauer, 60; 15/30/60/120), `wake_skip` („Heute aus“: Datum `YYYY-MM-DD` des ausgesetzten
Morgens, leer = keiner), `wake_start` („Jetzt starten“: Datum des gestarteten Morgens, leer = keiner).
Einschlafhörbuch: `sleep_episode` (Folge der letzten Wahl auf „Gute Nacht“, leer = keine; „Ohne Hörbuch“ lässt sie
stehen), `sleep_stop` (Stopp nach 15/30/45/60 min oder 0 = Hörbuchende, Standard 30; bis 2026-12 hieß 0
„Kapitelende“, gespeicherte 0 gilt jetzt als Hörbuchende), `sleep_session` (nur das Gerät
schreibt: laufende bzw. letzte Nacht als JSON `{"morning":"2026-12-08","episode":12,"stop_at":…,"ended":false}`;
fehlt `ended`, gilt die Nacht als nicht beendet). Bis
2026-12 war der Standard-Vorlauf 150 min: Geräte, auf denen der Vorlauf nie gespeichert wurde, zeigen nach dem
Update nachts kein Rot mehr ohne Start. Zeiten
`HH:MM`, jede Minute gültig (am Gerät 5-min-Schritte). Fehlende oder ungültige Werte gelten als Standard, je Feld.

Umgebungsvariablen für Entwicklung und Tests: `CASSETTO_CONFIG` (andere Datei), `CASSETTO_APP_DIR`, `CASSETTO_SOURCE`,
`CASSETTO_FAKE_SPEED` (Zeitraffer der simulierten Quelle), `CASSETTO_AUTO_PAUSE_S` (Auto-Pause in Sekunden),
`CASSETTO_SLEEP_S` (Display-Schlaf in Sekunden), `CASSETTO_WEB_PORT` (Port der Eltern-App), `CASSETTO_NO_WEB=1` (Eltern-App
aus), `CASSETTO_SAMPLE_GROW=<n>` (Beispielkatalog: n zusätzliche Folgen je Figur, simuliert neue Veröffentlichungen),
`CASSETTO_SNAPSHOT_DIR` (zusätzlich: PNG des Gerätebildschirms, wenn der Kopplungscode oder ein Toast erscheint),
`CASSETTO_SYSTEM=real|fake|off` (WLAN/Bluetooth: echt über NetworkManager/BlueZ, Attrappe, aus; Standard echt unter
Linux, Attrappe am Mac), `CASSETTO_HOTSPOT_S` (Zeitlimit des Einrichtungs-Hotspots, Standard 600),
`CASSETTO_BACKLIGHT_ROOT` (nachgebautes sysfs statt `/sys/class/backlight`), `CASSETTO_TIMESYNC_FILE` (Datei, deren
Dasein „Uhrzeit synchronisiert“ heißt; Standard unter Linux `/run/systemd/timesync/synchronized`, am Mac gilt die
Zeit ohne Datei als sicher), `CASSETTO_FAKE_CLOCK=2026-12-05T04:29:30` (lokale Startzeit der Uhr des Aufstehlichts)
und `CASSETTO_FAKE_CLOCK_SPEED=<faktor>` (Zeitraffer dazu; beide nur mit Env aktiv), `CASSETTO_LIGHT_DEV`
(Datei statt `/dev/spidev0.0`) und `CASSETTO_UPTIME_FILE` (Datei statt `/proc/uptime`: unter 120 s heißt frisch
eingeschaltet), siehe [Sockellicht](#sockellicht).

## Messen

Log-Level über `RUST_LOG` (Standard `info`, Einzelwerte je Cover mit `debug`):

```sh
RUST_LOG=info  cargo run -p cassetto-core --release   # Figur öffnen, Cover-Zusammenfassungen
RUST_LOG=cassetto_core=debug cargo run -p cassetto-core --release   # zusätzlich jedes Cover einzeln
```

Geloggt werden:

- `Start → erster Frame`
- `Vorwärmen Folgen-Seite / Player-Seite` (direkt nach dem ersten Frame, siehe unten)
- `Figur öffnen: … Model gesetzt nach X ms` (Tippen bis Model gesetzt) und `Tippen → erster Frame X ms`
- `Cover dekodiert: N Bilder, Ø/max je Bild` (je Ladefenster), mit `debug` jedes Cover einzeln

Bildrate über Slint (in Slint 1.19 unterstützt, wirkt mit femtovg, Skia und Software-Renderer):

```sh
# FPS dauerhaft messen (zeichnet jeden Frame neu) und jede Sekunde auf die Konsole schreiben
SLINT_DEBUG_PERFORMANCE=refresh_full_speed,console cargo run -p cassetto-core --release

# nur zeichnen, wenn sich etwas ändert (realistischer Betrieb), FPS als Overlay im Fenster
SLINT_DEBUG_PERFORMANCE=refresh_lazy,overlay,console cargo run -p cassetto-core --release
```

Optionen: genau ein Modus (`refresh_full_speed` oder `refresh_lazy`) plus mindestens eine Ausgabe (`console`, `overlay`).

Automatischer Ablauf ohne Touch (öffnet Benjamin Blümchen mit 156 Folgen, springt zu 100 und 150,
öffnet Folge 101, geht zurück; nützlich später auf dem Pi per SSH):

```sh
CASSETTO_DEMO=1 RUST_LOG=info cargo run -p cassetto-core --release
```

Test-Ablauf der Wiedergabe (Phase 2, ca. 90 s): Figur öffnen, Folge 24 weiterhören („lädt“, dann Kapitel 5),
Kapitel vor/zurück und Fortschrittsleiste per simulierter Berührung, Lautstärke 3 → 1 → 2, Wechsel auf Folge 25
während der Wiedergabe, Auto-Pause („Gute Nacht“), Display-Schlaf, Wecken per Berührung auf den Play-Knopf (darf
nichts auslösen), Play. Je Schritt eine Logzeile `P2TEST …` (Seite, Zustand, Kapitel, Position, Mixer-Wert,
`bl_power`/`brightness`), mit `CASSETTO_SNAPSHOT_DIR` ein PNG je Schritt:

```sh
CASSETTO_APP_DIR=/tmp/cassetto-p2 CASSETTO_DEMO=player CASSETTO_AUTO_PAUSE_S=25 CASSETTO_SLEEP_S=40 \
  CASSETTO_SNAPSHOT_DIR=/tmp/cassetto-p2-snaps cargo run -p cassetto-core --release
```

## Prüfen

```sh
cargo fmt --all --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p cassetto-updater -p cassetto-core --all-targets --features cassetto-updater/test-keys,cassetto-updater/test-broken-version,cassetto-core/test-crash,cassetto-core/test-crash-late -- -D warnings
shellcheck scripts/*.sh migrations/*.sh system/*.sh
node --check crates/cassetto-web/assets/app.js && node --check crates/cassetto-web/assets/setup.js
actionlint                       # Workflows (Actions sind auf Commit-SHAs gepinnt, siehe Kopf von ci.yml)
```

Dasselbe läuft in GitHub Actions bei jedem Push (`.github/workflows/ci.yml`, Linux; Tests zusätzlich auf macOS).

## Aufbau

```
Cargo.toml                      Workspace
crates/cassetto-common/            Version (CASSETTO_VERSION), Gerätepfade, Status-Dateien des Updaters
crates/cassetto-catalog/           Suche und Import (Phase 3), blockierend, ohne Slint
  src/spotify.rs                Spotify Web-API (Client-Credentials, Paging, 401/429)
  src/sample.rs                 Beispielkatalog (Treffer aus dem Prototyp) für source = "fake"
  src/title.rs                  Folgennummer aus Albumtiteln, Lieder/Sammelboxen/Hörbücher erkennen
  src/import.rs                 Figur importieren, Abgleich „Neue Folgen automatisch“, Figurenbilder, Figur löschen
  src/covers.rs                 Cover einmal laden, in 236/262/480 als PNG ablegen
  tests/                        Spotify gegen gespeicherte Antworten (fixtures/spotify), Import mit Beispielkatalog
crates/cassetto-web/               Eltern-App: Web-Server im cassetto-core-Prozess (axum, eigener Thread)
  src/api.rs                    JSON-Schnittstelle, Token-Pflicht, Host-/Herkunftsprüfung
  src/lamps.rs                  Nachtlichter: Karte und Gegenstelle der Lampen
  src/pairing.rs                Kopplungscode, Fehlversuch-Grenze, Token (nur SHA-256 gespeichert)
  src/security.rs               erlaubte Host-Namen, Origin/Referer, Cookie, Gerätename
  src/tests.rs, src/tests/      API-Tests gegen den Router (tower::ServiceExt)
  assets/                       Oberfläche: index.html, app.css, app.js (ohne Build-Schritt), Schriften (OFL);
                                setup.html/setup.js: Einrichtungsseite im Hotspot (Phase 4)
  examples/demo.rs              Eltern-App ohne Gerät (Mac, Screenshots)
crates/cassetto-library/           Bibliothek in SQLite (rusqlite, SQLite mitgebaut), auch vom Web-Server genutzt
  src/lib.rs                    Figuren, Folgen, Kapitel, Hörstand, Weiterhören-Auswahl, Einstellungen (mit Tests)
  src/schema.rs                 Schema und Umstellungen (PRAGMA user_version)
  src/settings.rs               Einstellungen der Eltern mit Standardwerten
  src/wake.rs                   Aufstehlicht: Zeitlogik (Rot/Übergang/Grün, „Heute aus“), lokale Uhr, Synchronisation (mit Tests)
  src/light.rs                  Sockellicht: Einstellungen (mit Tests)
  src/lamp.rs, src/lamps.rs     Nachtlicht: Plan für 48 h aus den Aufstehzeiten; Lampen in der Datenbank (mit Tests)
  src/sample.rs                 Beispiel-Bibliothek aus dem Prototyp
crates/cassetto-light/             Licht ohne Betriebssystem (`no_std`), für Sockellicht und Nachtlicht
  src/scene.rs, src/sk9822.rs   Bewegungen, Überblenden; Farben und Strom für SK9822
  src/plan.rs, src/lamp.rs      Plan des Nachtlichts; was die Lampe zeigt, Wärmeschutz, Speicher
  src/link.rs, src/radio.rs     Funk: Code, Schlüssel, Unterschriften; was die Lampe fragt
  src/http.rs                   Frage und Antwort als HTTP
  src/store.rs, src/setup.rs    Speichern, das einen Stromausfall übersteht; Code und WLAN vom Rechner
crates/cassetto-lamp/              virtuelles Nachtlicht am Rechner (nicht auf dem Gerät)
  examples/nachtlicht.rs        Eltern-App und Lampe zusammen, mit Zeitraffer
  src/bin/nachtlicht-einrichten.rs  Code, Aufkleber und WLAN für eine echte Lampe vorbereiten
  tests/funk.rs                 virtuelle Lampe gegen den echten Web-Server
  tests/emulator.rs             echte Firmware im Emulator gegen den echten Web-Server
firmware/nachtlicht/               Programm für den Funkchip, eigener Arbeitsbereich (siehe „Firmware des Nachtlichts“)
crates/cassetto-system/            WLAN, Bluetooth, Neustart, Herunterfahren (Phase 4), ohne Slint, zwei eigene Threads
  src/service.rs                SystemHandle: Befehle rein, Zustand raus (Oberfläche und Web-Server),
                                Neustart der Threads nach Panic
  src/relink.rs                 Anbindung an NetworkManager/BlueZ, erneuert sich alle 30 s (mit Tests)
  src/wifi.rs, wifictl.rs       Schnittstelle Wifi, Einrichtung über den Hotspot, Umschalten (mit Tests)
  src/keeper.rs                 WLAN-Wächter (Zeitlogik, mit Tests)
  src/bt.rs                     Schnittstelle Bluetooth, Suchen/Koppeln/Verbinden/Wiederverbinden (mit Tests)
  src/nm.rs, bluez.rs, power.rs NetworkManager, BlueZ, logind über D-Bus (zbus, blockierend)
  src/fake.rs                   Attrappen für Tests und Mac
  tests/wifi_guard.rs           system/cassetto-wifi-guard.sh mit Attrappen für nmcli/systemctl/date
  examples/probe.rs             Prüfwerkzeug fürs Gerät (status, scan, bt-scan, hotspot)
crates/cassetto-player/            Wiedergabe, unabhängig von Slint
  src/player.rs                 Zustandsmaschine im eigenen Thread (Befehle rein, Zustand/Hörstand raus)
  src/source/mod.rs             Schnittstelle MusicSource
  src/source/fake.rs            simulierte Quelle (spielt stumm in Echtzeit)
  src/source/soloist.rs         Spotify Soloist über WebSocket (Reconnect, Vorspulen, Eigenheiten);
                                SoloistMonitor: Verbindung/Anmeldung für die Eltern-App
  tests/soloist.rs              Soloist-Client gegen nachgebauten Soloist-Dienst
crates/cassetto-updater/           Updater (eigene kleine Programmdatei, siehe „Updates“)
  src/apply.rs                  Abläufe: prüfen, installieren, Probestart, bestätigen, Rückfall, boot-check
  src/source.rs                 Quellen: GitHub Releases oder lokaler Ordner (file://), Auswahl je Kanal
  src/verify.rs                 minisign-Signaturen, sha256, manifest.json
  src/archive.rs                tar.zst sicher entpacken (keine absoluten Pfade, kein .., keine Links)
  src/migrate.rs                Migrationen in Reihenfolge, Neustart-Marker
  src/soloist.rs                Soloist laden/prüfen/erneuern (soloist-refresh), Rückweg soloist.prev, zurückgenommene Builds
crates/cassetto-core/
  Cargo.toml                    Slint je Plattform (Mac: winit + femtovg, Linux/Pi: linuxkms-noseat + femtovg)
  build.rs                      kompiliert ui/app.slint per slint-build
  src/main.rs                   Fenster, Navigation, Player-Anbindung, fensterweises Laden der Cover, Vorwärmen
  src/view.rs                   Bibliothek im Speicher des UI-Threads (Figur öffnen liest nie aus SQLite)
  src/config.rs                 /etc/cassetto/cassetto.toml, Umgebungsvariablen, Ort der App-Daten
  src/audio.rs                  Lautstärkestufen, Stummschalten, amixer im eigenen Thread
  src/power.rs                  Display-Schlaf (Zeitlogik, Beleuchtung über sysfs, Eingaben mitlesen)
  src/demo.rs                   feste Abläufe ohne Touch (CASSETTO_DEMO=1 / player / settings / spotify / ui / lightlab / wakelight)
  src/menu.rs                   Notzugang: langes Drücken, Seiten, Nachfragen, WLAN-QR-Code (mit Tests)
  src/settings.rs               Einstellungen am Gerät: Anbindung an cassetto-system und Slint
  src/lightlab.rs               Lichtlabor (Aussehen des Aufstehlichts): Werte, Speichern, Beleuchtung, Ablauf (mit Tests)
  src/wakelight.rs              Aufstehlicht am Gerät: Takt, Licht/Hinweis, Sperre, Einstellungsseite, Vorschau (mit Tests)
  src/light.rs                  Sockellicht: was wann leuchtet (mit Tests)
  src/strip.rs                  Lichtstreifen SK9822 an SPI: Bewegungen, Stromgrenze, eigener Thread (mit Tests)
  src/dimmer.rs                 Beleuchtung gedimmt halten und sicher zurückstellen (Labor und Aufstehlicht, mit Tests)
  src/grid.rs                   Ladefenster, Slots des virtualisierten Rasters, Sprungleisten-Marken (mit Tests)
  src/lru.rs                    kleiner LRU-Cache für dekodierte Cover (mit Tests)
  src/covers.rs                 Cover und Figurenbilder laden (app/covers), Beispiel-Cover erzeugen, runde Ecken einbacken (mit Tests)
  src/bench.rs                  Benchmark-Modus (CASSETTO_BENCH=1), nur mit Env-Variable aktiv
  src/service.rs                systemd: READY=1 nach erstem Frame, /run/cassetto/healthy, Watchdog
  ui/app.slint                  Hauptfenster 1280 × 720, Seitenwechsel, Schlaf-Fläche
  ui/home.slint                 Ebene 1: Figuren (2 Reihen à 262 px)
  ui/figure.slint               Ebene 2: Folgen (2 Reihen à 236 px, Weiterhören-Kachel, Sprungleiste)
  ui/player.slint               Ebene 3: Player (Kapitel-Leiste, Zeiten, vor/zurück, Auto-Pause-Pill)
  ui/components.slint           Press (Nachgeben auf 0,94 in 80 ms), Knöpfe, Icons, Cover, Eckmaske, Equalizer
  ui/topbar.slint               Logo, „läuft gerade“-Pill
  ui/overlay.slint              Toast „Neu: <Figur>“, Kopplungscode (Eltern-App)
  ui/settings.slint             Einstellungen am Gerät (Übersicht, WLAN, Bluetooth, Info, neues WLAN)
  ui/lightlab.slint             Lichtlabor: Formen des Lichts (`LightView`), Bedienfeld mit Chips und Schiebereglern
  ui/wakelight.slint            Aufstehlicht: Licht bzw. Hinweis „Noch schlafen“ über allem, Halten beendet Rot
  ui/theme.slint, types.slint   Farben/Maße, Datentypen der Models
  ui/fonts/                     Nunito (variable, SIL OFL 1.1, siehe OFL.txt)
system/                         systemd-Units, udev-Regeln, Audio-/Touch-Skripte (landen in jeder Release);
                                cassetto-soloist.{service,sh,path}, cassetto-soloist-refresh.{service,timer},
                                50-cassetto-wireplumber.conf (Phase 5)
migrations/NNNN-name.sh         Systemschritte, laufen beim Update als root (siehe „Updates“)
keys/cassetto-release.pub         öffentlicher Schlüssel der Releases (minisign)
.github/workflows/              ci.yml (Prüfungen), release.yml (Release bei Tag v*)
scripts/install.sh              Gerät neu einrichten (läuft auf dem Pi)
scripts/make-release.sh         Tarball + manifest.json + Signaturen (CI und Tests)
scripts/ci-sysroot.sh           Debian-trixie-arm64-Sysroot für den CI-Fallback (zigbuild)
scripts/pi-sysroot.sh           Sysroot vom Pi holen (Cross-Build)
scripts/pi-build.sh             Cross-Build Mac → Pi (cargo-zigbuild), beide Programme
scripts/pi-deploy.sh            Programmdatei (und Beispiel-Cover) auf den Pi kopieren
scripts/pi-rotation.sh          Touch-Drehung passend zu SLINT_KMS_ROTATION (udev-Regel)
vendor/femtovg/                 femtovg 0.28.0 mit kleinem Patch (siehe „Zeichnen auf dem Pi“)
```

### Wiedergabe

```
UI-Thread (Slint)  ──Command──▶  Player-Thread  ──▶  MusicSource (fake | soloist)
   ▲  LibraryView                   │  eigene SQLite-Verbindung (Hörstand schreiben)
   └──────── Event::Snapshot / Event::Progress (invoke_from_event_loop)
```

- **Folge antippen:** Der Player schaltet den Ausgang sofort stumm (Mixer `Speaker` 0 %, der WM8960 hat keinen
  Stumm-Schalter), die Oberfläche zeigt im selben Moment „Lädt …“. Start an der gespeicherten Stelle (Kapitel +
  Position), wenn jünger als `resume_hours`, sonst von vorn. Laut wird es erst, wenn die Quelle „spielt“ meldet
  (so ist auch das Vorspulen bei Spotify nicht zu hören).
- **Kapitel zurück** in den ersten 5 s eines Kapitels: voriges Kapitel, sonst Kapitelanfang. **Kapitel vor** im
  letzten Kapitel: Folge gilt als gehört und hält an wie am Ende; eine nächste Folge startet nie von selbst.
- **Ende der Folge:** anhalten, als gehört markieren (Stelle zurück auf den Anfang); Play spielt sie von vorn.
  Bewusst kein automatisches Weiterspielen der nächsten Folge (Abends soll es enden).
- **Auto-Pause:** zählt nur Wiedergabezeit; nach N Minuten Pause und „Gute Nacht“ in der Pill („Unbegrenzt“: nie, keine Pill). Play startet die
  Zeit neu, ebenso jedes Weiterspielen nach einer Pause. Ein Folgenwechsel während der Wiedergabe setzt sie nicht
  zurück (sonst ließe sie sich durch Wechseln umgehen).
- **Hörstand** wird alle 10 s während der Wiedergabe, bei Pause, bei Folgenwechsel und beim Beenden (auch SIGTERM
  vom Updater/systemd) gespeichert, immer im Player-Thread (SQLite `synchronous=FULL`: nach einem Stromausfall ist
  jeder gespeicherte Stand da). Nicht gespeichert wird während „Lädt …“ und solange die Stelle unverändert ist; eine
  gehörte Folge verliert ihren Haken erst nach 10 s Weiterhören (kurzes Antippen ändert nichts).
- **Nach dem Start** steht die zuletzt gehörte Folge pausiert in der „läuft gerade“-Pill; Play setzt dort fort.
  Spielt Spotify beim Start noch (Neustart der App während der Wiedergabe), wird angehalten; war es diese Folge,
  übernimmt der Player ihre Stelle.
- **Quelle verliert die Folge** (Soloist-Verbindung weg, anderes Gerät, Fehler): Der Player fragt weiter ab und
  übernimmt die Folge wieder, sobald die Quelle sie als spielend oder pausiert meldet. Stumm ist der Ausgang nur,
  solange geladen oder über mehrere Kapitel gesprungen wird; in jedem anderen Zustand ist er wieder an.
- **„Gute Nacht“** bleibt bestehen: Spielt die Quelle danach trotzdem (verlorene Pause), pausiert der Player erneut.
- **Display-Schlaf:** nach 2 min ohne Berührung (auch während der Wiedergabe) Beleuchtung aus: `bl_power` = 1,
  notfalls `brightness` = 0 (Schreibrecht: udev-Regel aus Migration 0004). Beides überlebt das Programmende; beim
  Start und beim Beenden schaltet die App die Beleuchtung deshalb immer ein (`bl_power` = 0, `brightness` =
  `max_brightness`, falls 0). Eingaben liest ein Thread je Touch-/Tastengerät unter `/dev/input/event*` mit (alle
  5 s wird nach neuen Geräten gesehen); Wischen auf der Startseite zählt auch. Im Schlaf liegt eine schwarze Fläche mit TouchArea über allem: Die weckende Berührung
  löst nichts aus (die Fläche bleibt, bis der Finger losgelassen ist). Im Schlaf stehen Equalizer-Takt und
  Positions-Updates still (Log beim Aufwachen: „im Schlaf N Frames gezeichnet“).
- **Lautstärke:** Knopf schaltet 1 → 2 → 3 Balken, Wert aus `volume_levels` für den aktiven Ausgang, per
  `amixer -c wm8960soundcard sset Speaker N%` im Audio-Thread (keine neue C-Bibliothek im Build; der Knopf wird
  selten gedrückt). Ausgang `Bluetooth` ist in der Schnittstelle vorgesehen (Phase 4).
- **Einschlafhörbuch** (`Command::PlaySleep`, nur aus „Rot starten“, siehe [Aufstehlicht](#aufstehlicht)): laufende
  Folge anhalten (Hörstand gespeichert), Start am **Anfang des gespeicherten Kapitels** (gehört: von vorn;
  `resume_hours` gilt nicht), in **Lautstärkestufe 1** – die gewählte Stufe (`volume_level`) bleibt, der Player
  setzt nur eine Vorgabe im Audio-Thread (`AudioGate::set_sleep_volume`, gilt für den aktiven Ausgang, also auch
  Bluetooth). Keine Auto-Pause; eigene **Stopp-Uhr in Wandzeit ab Start** (läuft auch in Pausen weiter) bzw.
  **Hörbuchende** (`SleepStop::BookEnd`: das gewählte Hörbuch ganz, immer von vorn, über alle Kapitel; die
  letzte Minute leiser wie vor jedem Folgenende). **Stopp:** 60 s in 6
  Stufen leiser, von Stufe 1 bis ≈ 24 dB darunter (Lautsprecher 19 Prozentpunkte, nie unter 40 %: `Speaker` des
  WM8960 hat 1 dB je Rohwert 0..127, `amixer … N%` setzt den Rohwert linear; Bluetooth kubisch ≈ 0,4 × Stufe 1,
  nie unter 5 %), dann stumm und Pause. **Danach bleibt der Mixer still** (0 %), bis jemand ausdrücklich wieder
  abspielt (Folge antippen, Play, nächstes Hörbuch – jeweils erst stumm, dann die gewählte Stufe); nie ohne
  Beleg lauter. Das gilt auch für eine Wiedergabe, die danach von außen kommt (Spotify-App am Handy): Sie bleibt
  stumm, der Lautstärke-Knopf ändert daran nichts; frei wird der Ausgang erst mit Play am Cassetto. Die Quelle wird entladen, sobald sie 2 s ohne Wechsel bestätigt still ist (`Paused`, `Idle`);
  nicht verbunden sowie gerade verbunden und noch unbestätigt (Soloist fragt nach) zählen nicht, „Ende“ erst nach
  einer zusätzlichen Pause und 2 s ohne Wechsel. Spielt
  sie weiter, wird erneut pausiert, nach 5 Versuchen trotzdem entladen – still bleibt es. Vor dem Folgenende endet das
  Ausblenden an der Folgengrenze. Hörstand danach auf den **Anfang des Kapitels, in dem gestoppt wurde** (Play
  lädt dort; eine gehörte Folge, in der kaum 10 s weitergehört wurde, bleibt gehört). Ende der Folge: Stopp wie
  oben, gilt als gehört. Ist das Hörbuch nicht ladbar, hält die vorige Folge trotzdem an. Der Snapshot meldet den Zustand
  (`sleep`: läuft, wird leiser, hält an, vorbei; Stopp-Zeitpunkt).

**Datenschema** (`cassetto-library`, Schema-Version 4): `characters`, `episodes`, `tracks` (Kapitel: URI, Titel,
Dauer – nötig für Kapitelmarken und das gezielte Vorspulen), `progress`, `settings`; seit Schema 2 (Phase 3)
zusätzlich `characters.skip_music`, `characters.synced_at`, `skipped_albums` (beim Import abgewählte Alben) und
`devices` (gekoppelte Handys, nur der SHA-256 des Tokens); seit Schema 3 `characters.image_key` (Bild der Figur im
Cover-Ordner, `NULL` = Verlauf) und `characters.image_tried_at` (letzter erfolgloser Versuch); seit Schema 4
`characters.kind` (`figure` bzw. `sleep` für die versteckte Figur „Einschlafen“: nie auf der Startseite, nie in der
Figurenliste, ohne Abgleich) und `sleep_items` (Liste der Einschlafhörbücher: Verweis auf eine Folge, eigene der
Figur „Einschlafen“ oder eine einer Figur, `ON DELETE CASCADE`; Reihenfolge `sort`). Release 0.2.x
(Schema 1) öffnet eine Bibliothek mit Schema 2 nur lesend, eine App mit Schema 2 eine mit Schema 3 ebenso (und eine
mit Schema 3 eine mit Schema 4). Die App stellt das Schema
beim Start selbst um, jeder Schritt in einer Transaktion. Findet sie eine neuere Schema-Version (nach einem
Rückfall ohne Datenrestore), öffnet sie die Bibliothek nur lesend und speichert nichts. Ist die Datei gar nicht
nutzbar, startet die App mit einer leeren Bibliothek nur im Speicher (sie muss starten, sonst nimmt der Updater
die Version zurück; die Eltern-App räumt dann den Cover-Ordner nicht auf, löscht keine Cover und lädt keine Bilder
nach, `Library::into_emergency`); Reste der früheren Ersatzdatei `/tmp/cassetto-fallback.db*` räumt sie weg. Ein Hörstand mit
Zeitpunkt in der Zukunft (Uhr nach Neustart ohne Netz zurück, der Pi hat keine Echtzeituhr) gilt als frisch – für
Kachel und Wiedergabe gleich.

### Wie die Cover geladen werden

1. Beim Öffnen einer Figur steht nicht jede Folge im Model, sondern nur die Kacheln im Ladefenster
   (sichtbar plus je eine Bildschirmbreite links und rechts, höchstens 32). Das Model hat fest 32 Zeilen
   („Slots“, `grid::SLOTS`); Folge `i` steht immer in Slot `i % 32`, leere Slots haben `n == 0`. Die
   Kachelposition folgt in Slint aus `n`, die Scrollfläche aus `episode-count`.
2. Slint meldet jede Änderung der Scrollposition (`changed content-x`). Rust berechnet das Fenster sofort neu;
   überschreitet es eine Spaltengrenze, werden nur die Slots der Kacheln neu belegt, die hinein- oder
   herausfallen (`grid::slot_changes`). Slint legt dabei keine Elemente neu an.
3. Fehlende Cover gehen an zwei Worker-Threads. Die lesen und dekodieren das PNG, backen die runden Ecken als
   Alpha ein (RGBA, vormultipliziert, `covers::round_corners`) und geben das Bild per
   `slint::invoke_from_event_loop` an den UI-Thread. Aufträge, die beim schnellen Wischen aus dem Fenster
   gefallen sind, werden übersprungen.
4. Dekodierte Bilder bleiben in einem LRU-Cache (40 Einträge), damit Zurückwischen nicht erneut dekodiert.

### Zeichnen auf dem Pi (femtovg)

- **Kein `clip: true` mit runden Ecken.** femtovg legt für jeden runden Clip ein Zwischenbild (FBO) im
  GPU-Speicher an; mit einem pro Kachel lief beim Wischen der CMA-Speicher voll (Allokationsfehler,
  Abstürze). Stattdessen: Ecken im Cover-Bild (siehe oben), Platzhalter und Überlagerungen als Rectangles
  mit gleichem `border-radius`. Das über den Rand ragende Kürzel (`CoverMono`) schneidet ein
  Rechteck-Clip (nur Scissor) ab, `CornerMask` deckt die Ecken in Hintergrundfarbe ab.
- **Text unter Drehung.** linuxkms dreht das Bild (`SLINT_KMS_ROTATION=90`) über die
  Canvas-Transformation. femtovg zeichnet Text dann nicht aus dem Glyphen-Atlas, sondern jedes Zeichen als
  Pfad. Der Patch in `vendor/femtovg` (Stellen mit `cassetto-Patch`, eingebunden über `[patch.crates-io]`)
  nutzt den Atlas auch bei 90°/180°/270° und für Schriften bis 300 px. Bei jedem Slint-/femtovg-Update
  prüfen, ob er noch nötig ist.
- **Wenig Verlaufsflächen.** Jede Verlaufsfläche kostet auf dem VideoCore spürbar GPU-Zeit. `CoverArt`
  zeichnet Verlauf und Lichtpunkt nur, solange kein Bild da ist; der Hintergrund der Figuren-Kacheln kommt
  als Bild aus Rust (`covers::render_figure_art`). Hat die Figur ein Bild (`image_key`), ist es dieses Bild
  (`covers/<key>_262.png`, `covers::load_figure_photo`: mittig quadratisch, 262 px, Ecken eingebacken), ohne
  Kürzel und mit dunklerer Namensleiste. Der UI-Thread dekodiert es einmal je Schlüssel (262er-PNG, wenige ms)
  und behält es; Neuladen der Bibliothek mit denselben Figuren dekodiert nichts neu. Unlesbar → Verlauf.
  Dasselbe Bild klein neben dem Zurück-Knopf der Folgen-Ebene (72 px) und über dem Titel im Player (56 px),
  `covers::load_figure_thumb` mit eigenem Eckenradius; ohne Bild dort die Farbfläche mit Kürzel.
- **Equalizer im Takt.** Die Balken bewegen sich in Schritten eines gemeinsamen Takts (`EqClock`,
  Timer im Hauptfenster): 8 Schritte/s für 5 s nach Start der Wiedergabe oder Seitenwechsel, danach
  2 Schritte/s, ohne Wiedergabe gar nicht. femtovg zeichnet bei jeder Änderung den ganzen Bildschirm neu.
- **Vorwärmen.** Direkt nach dem ersten Frame zeichnet `App::warm_up` die Folgen- und die Player-Seite
  einmal unsichtbar (`Window::take_snapshot`), damit Shader, Glyphen und Verlaufsbilder beim ersten echten
  Öffnen bereitliegen (zwei Schritte à ≈ 0,3 s). Abschalten zum Vergleichen: `CASSETTO_NO_WARMUP=1`.
- **mmap-Schwelle.** Unter Linux setzt `main` die mmap-Schwelle von glibc fest auf 128 kB, damit
  freigegebene Cover-Puffer sofort an das System zurückgehen.

## Auf dem Pi

Gerät: Raspberry Pi 3B+ mit Touch Display 2 (5", Panel 720 × 1280 hochkant, im Gehäuse quer), Raspberry Pi OS
Lite 64-bit (Trixie, glibc 2.41). `crates/cassetto-core/Cargo.toml` wählt für Linux `backend-linuxkms-noseat` +
`renderer-femtovg`: direkt auf KMS/DRM, OpenGL ES über Mesa vc4, ohne Desktop und ohne libseat.

Alle Skripte lesen `CASSETTO_HOST` (Standard `cassetto.local`), `CASSETTO_USER` (`cassetto`) und `CASSETTO_SSH_KEY`
(`~/.ssh/cassetto_ed25519`).

### Einmalig am Mac

```sh
brew install zig pkgconf
cargo install cargo-zigbuild
rustup target add aarch64-unknown-linux-gnu
scripts/pi-sysroot.sh --install-deps   # -dev-Pakete auf dem Pi + Sysroot nach .sysroot/ (~510 MB, ~40 s)
```

`scripts/pi-sysroot.sh` ohne Argument aktualisiert nur den Sysroot (nach `apt upgrade` auf dem Pi).

### Bauen und kopieren

```sh
scripts/pi-build.sh             # cargo zigbuild --release --target aarch64-unknown-linux-gnu.2.41
scripts/pi-deploy.sh            # Programmdatei nach ~/cassetto/cassetto-core
scripts/pi-deploy.sh --covers   # zusätzlich die Beispiel-Cover vom Mac (~190 MB) nach ~/cassetto/appdata/covers
```

Schriften und Oberfläche sind in die Programmdatei eingebaut. Von Hand gestartet (`CASSETTO_APP_DIR=~/cassetto/appdata`)
bleiben die App-Daten des Dienstes unberührt. Ohne `--covers` erzeugt das Programm die Beispiel-Cover beim ersten
Start selbst (auf dem Pi einige Minuten im Hintergrund). Eine neue Programmdatei startet beim ersten Mal langsamer
(Mesa übersetzt die Shader neu, Vorwärmen ≈ 12 s statt 0,3 s; danach aus dem Shader-Cache).

### Starten

Im Betrieb läuft die App als Dienst `cassetto.service` aus `/opt/cassetto/current` (siehe „Updates“). Zum Messen
oder für eine eigene Programmdatei per SSH den Dienst vorher stoppen und danach wieder starten:

```sh
sudo systemctl stop cassetto.service      # danach: sudo systemctl start cassetto.service
journalctl -u cassetto.service -f         # Log des Dienstes
```

```sh
export CASSETTO_APP_DIR=~/cassetto/appdata
~/cassetto/cassetto-core
CASSETTO_BENCH=1 ~/cassetto/cassetto-core                                   # Benchmark, beendet sich selbst
CASSETTO_BENCH=1 CASSETTO_SNAPSHOT_DIR=~/cassetto/snaps ~/cassetto/cassetto-core  # plus PNG je Bildschirm
CASSETTO_DEMO=player CASSETTO_AUTO_PAUSE_S=25 CASSETTO_SLEEP_S=40 ~/cassetto/cassetto-core   # Test-Ablauf Wiedergabe
SLINT_DEBUG_PERFORMANCE=refresh_full_speed,console ~/cassetto/cassetto-core   # maximale Bildrate
```

### Benchmark (`CASSETTO_BENCH=1`)

Fester Ablauf ohne Touch (Modul `src/bench.rs`, ohne die Variable inaktiv): Startseite 2 s ruhig → Startseite
animiert ans Ende und zurück (je 2,5 s; die 7 Figuren werden dafür 3× wiederholt, sonst passt alles auf einen
Bildschirm) → Benjamin Blümchen (156 Folgen) öffnen → Folgen-Raster in 6 s ans Ende, in 6 s zurück → Sprung auf
100 → Folge 101 im Player → zurück. Am Ende eine Zeile `BENCH phase=…` je Phase:

| Feld | Bedeutung |
|---|---|
| `first_frame_ms` | Aktion (z. B. Figur öffnen) → erstes gezeichnetes Bild |
| `fps`, `interval_ms p50/p95/max` | Abstand zwischen Frames während der Animation (60 Hz = 16,7 ms) |
| `render_ms` | CPU-Zeit je Frame (BeforeRendering → AfterRendering, ohne Warten auf die GPU) |
| `cpu` | CPU-Zeit des Prozesses / Wandzeit (100 % = ein Kern) |
| `rss_mb` | VmRSS am Phasenende; `BENCH memory` zusätzlich Leerlauf und Spitze (VmHWM) |

Dazu `BENCH decode size=236|480` (Ø/max Dekodierzeit je Cover) und `BENCH start` (Start → erster Frame).

### Drehung und Touch

Das Panel ist hochkant, die App zeichnet 1280 × 720. Slint linuxkms dreht das Bild über `SLINT_KMS_ROTATION`
(`0`, `90`, `180`, `270`); cassetto-core setzt unter Linux `90`, wenn die Variable fehlt. Touch-Koordinaten gibt
Slint 1.19 **ungedreht** weiter; deshalb dreht eine udev-Regel (`LIBINPUT_CALIBRATION_MATRIX`) die Touch-Eingabe:

```sh
scripts/pi-rotation.sh 90                          # aktiv: Bild 90°, Touch-Matrix "0 1 0 -1 0 1"
scripts/pi-rotation.sh 270                         # Bild steht auf dem Kopf? Dann Touch auf 270 …
SLINT_KMS_ROTATION=270 ~/cassetto/cassetto-core         # … und App mit 270 starten
```

Bild- und Touch-Drehung müssen immer zusammenpassen.

### Bekannte Eigenheit

linuxkms prüft laufende Animationen nur nach einem gezeichneten Frame. Eine Animation über `animation-tick()`,
deren erster Schritt nichts Sichtbares ändert, startet deshalb erst mit dem nächsten Frame. Die eigenen
Scroll-/Sprung-Animationen (`FigureView.jump-to`, `scroll-to-fraction`) setzen ihre Startzeit deshalb einen
Frame (16 ms) vor jetzt: Schon der erste Schritt bewegt das Raster und löst einen Frame aus. So startet ein
Sprung auch ohne Touch (Aufruf aus Rust, Benchmark ohne `request_redraw()`).

## Eltern-App

Web-Server im cassetto-core-Prozess (`crates/cassetto-web`): eigener Thread mit eigener Tokio-Runtime (`current_thread`),
axum, eigene SQLite-Verbindung. Änderungen meldet er der Oberfläche über Ereignisse (`WebEvent`, per
`invoke_from_event_loop`): Bibliothek neu laden (Raster, offene Figur, Pill; ≈ 10–25 ms auf dem Pi), Toast
„Neu: <Figur>“ (Startseite scrollt zur neuen Figur), Kopplungscode, Einstellungen (Auto-Pause, Weiterhören,
Lautstärkestufen wirken sofort). Panic oder belegter Port beenden nie die App: Ein Aufpasser startet den Server
nach 2 s, 4 s, … (höchstens 60 s) neu. Port 80 im Dienst (`AmbientCapabilities=CAP_NET_BIND_SERVICE` in
`cassetto.service`), sonst 8080; geht 80 nicht, nimmt er 8080. `cassetto.local` kommt vom Avahi des Pi (Hostname
`cassetto`).

**Oberfläche** (`crates/cassetto-web/assets/`): handgeschriebenes HTML/CSS/JS (ES-Modul), per `include_bytes!` in
der Programmdatei, Gestaltung nach der Eltern-App im Prototyp (Tabs Figuren / Suchen / Gerät, Import-Sheet,
Update-Karte, Einschlafhörbücher nach `docs/einschlafhoerbuch.html`), hell/dunkel nach System, Schriften Nunito und Inter lokal (SIL OFL 1.1, `assets/fonts/`).
Ausprobieren ohne Gerät: `cargo run -p cassetto-web --example demo -- /tmp/cassetto-web-demo 8080` (Kopplungscode
steht auf der Konsole).

**Kopplung:** Ein unbekanntes Handy sieht „Mit Cassetto verbinden“ und fordert einen Code an; das Gerät zeigt ihn
2 min lang groß an (weckt auch aus dem Display-Schlaf, Antippen schließt). Höchstens 5 Fehlversuche je Code,
danach neuer Code frühestens nach 30 s. Nach Eingabe: Token (256 Bit, Zufall des Systems) als Cookie
`cassetto_session` (HttpOnly, SameSite=Strict, 1 Jahr); in `devices` steht nur sein SHA-256, mit Name (aus dem
User-Agent), User-Agent und Zeitpunkten. Liste und Entfernen unter „Gerät“.

**Schutz:** Alle `/api/*` außer `session`, `pair/start` und `pair` verlangen das Token. Jede schreibende Anfrage
(auch die Kopplung) muss per `Origin` (sonst `Referer`) von genau diesem Host kommen. Host-Namen außerhalb des
Heimnetzes (nicht IP, nicht `localhost`, nicht ohne Punkt, nicht `.local`/`.fritz.box`/`.home.arpa`/`.lan`/
`.home`/`.internal`) werden abgewiesen (DNS-Rebinding). Seite mit Content-Security-Policy (Skripte nur vom Gerät).

| Anfrage | Zweck |
|---|---|
| `GET /api/session` · `POST /api/pair/start` · `POST /api/pair {code}` | Kopplung (ohne Token) |
| `GET /api/library` | Figuren mit Folgenzahl, gehört, ausgeblendet, Reihenfolge; `sleep.count` (Zahl der Einschlafhörbücher) |
| `GET/PATCH/DELETE /api/characters/{id}` | Folgen einer Figur; Name, `hidden`, `auto_follow`, `skip_music`; löschen samt Covern und Bild |
| `GET /api/characters/{id}/image` | Bild der Figur (PNG, 262 px, `Cache-Control: private, max-age=300`); ohne Bild 404. Figuren in `library`/`characters` tragen dafür `image` (Adresse mit Schlüssel, sonst `null`) |
| `POST /api/characters/{id}/sync` | jetzt nach neuen Folgen suchen |
| `PUT /api/order {ids}` · `PATCH /api/episodes/{id} {hidden}` | Reihenfolge; Folge aus-/einblenden |
| `GET /api/search?q=` · `GET /api/catalog/{artist}/albums?skip_music=&full=` | Suche (≤ 10); Vorschau mit Filter (Spotify: nur Seite 1 + `total`, `complete: false`; `full=true` für „Auswählen“) |
| `POST /api/import {artist_id, name, auto_follow, skip_music, selected?, deselected?, image_url?}` · `GET /api/jobs/{id}` | Import, Fortschritt (Polling); dieselbe Figur läuft oder wartet schon: 409 `queued` |
| `GET /api/jobs` · `DELETE /api/jobs/{id}` | laufende und wartende Importe (`sleep: true` = Einschlafhörbuch); Import abbrechen |
| `GET /api/sleep` | Einschlafhörbücher in Reihenfolge: Folge, Titel, `cover` (Adresse oder `null`), Kapitel, Dauer, `progress` (0..1), `chapter`, `heard`, `figure` (Name) bzw. `origin` (Spotify), `last` (= `sleep_episode`); dazu laufende Aufträge |
| `GET /api/sleep/search?q=` | Albensuche (Spotify `type=album`, Markt DE, ≤ 10; keine Spotify-Hörbücher) mit `in_list`, laufendem `job` und `figure`/`figure_episode_id`, wenn eine Figur das Album schon als Folge hat |
| `POST /api/sleep {episode_id}` · `PUT /api/sleep/order {ids}` | Folge einer Figur aufnehmen (hinten; schon drin: `added: false`, unbekannt: 404); Reihenfolge |
| `POST /api/sleep/import {album_id, name?}` | Album holen: Auftrag wie ein Import (Fortschritt über `/api/jobs/{id}`; am Ende `episode_id`, `added` und bei einer Folge einer Figur `figure`). Figuren und Einschlafhörbücher teilen sich die Grenze von drei Aufträgen; 429 `busy` nennt, was sie belegt |
| `DELETE /api/sleep/{episode_id}` | aus der Liste; eigene Folge samt Kapiteln, Hörstand und unbenutztem Cover löschen (dann `LibraryChanged` ans Gerät); war es `sleep_episode`, wird die Wahl geleert |
| `GET /api/episodes/{id}/cover` | Cover einer Folge (PNG, 236 px); ohne Datei 404 |
| `GET/PUT /api/settings` | Auto-Pause 15/30/60/120 oder 0 (unbegrenzt), Weiterhören 12/24/48/96 h, Lautstärkestufen, Aufstehlicht (`wake_*`, siehe [Aufstehlicht](#aufstehlicht)), Sockellicht (`light`: Objekt mit den geänderten Feldern `auto`, `auto_level`, `on`, `effect`, `colors`, `level`, `seconds`; Antwort `null` ohne Lichtstreifen, `problem` bei einer Störung, siehe [Sockellicht](#sockellicht)); Antwort zusätzlich `wake_status`, `wake_morning`, `wake_morning_label`, `wake_skipped`, `wake_skip_label`, `wake_start`, `wake_started`, `wake_can_start`, `wake_start_label`, `wake_start_sub`. `wake_start_current: true/false` startet das Rot von Hand bzw. nimmt es zurück (409 `too_early`/`done`/`unsynced`, nicht zusammen mit „Heute aus“). `wake_skip_current: true/false` setzt „Heute aus“ für den Morgen beim Eintreffen bzw. nimmt es zurück (ohne sichere Uhrzeit 409 `unsynced`); ein `wake_skip`-Datum vor diesem Morgen: 409 `stale`. Einschlafhörbuch: `sleep_stop` 15/30/45/60 oder 0 (bis zum Hörbuchende), `sleep_episode` (Folge aus der Liste, `null`/`""` = ohne; nicht mehr in der Liste oder gelöscht: 409 `not_listed` „Liste neu laden“, nichts gespeichert, mit Start auch kein Rot). Mit `wake_start_current: true` startet die `sleep_episode` dieser Anfrage das Hörbuch (fehlt sie: ohne; läuft in dieser Nacht schon eins oder wird ausgeblendet, übergeht das Gerät den Start). `sleep_status` (`null` ohne Nacht dieses Morgens; eine beendete Nacht nur, solange der Morgen gestartet ist): `episode`, `title`, `cover`, `c1`/`c2` (Verlauf ohne Cover), `book_end`, `stop_time` („20:00“), `minutes_left`, `fading` (Stopp läuft), `ended`, `text`; ohne sichere Uhrzeit ohne Uhrzeit und Rest; Lesefehler: `null`. Mehrere Schlüssel in einer Transaktion |
| `POST /api/sleep/stop` | „Hörbuch jetzt stoppen“: Gerät blendet aus (60 s), Rot läuft weiter; ohne laufende Nacht (`sleep_session`) 409 `not_running` |
| `POST /api/wake/preview` | „10 s am Cassetto zeigen“: Aufstehlicht einmal ablaufen lassen; Einstellungen am Gerät offen: 409 `busy` |
| `GET /api/update` · `POST /api/update` | Version, `update-status.json`, läuft gerade; „Jetzt aktualisieren“ |
| `GET /api/devices` · `DELETE /api/devices/{id}` | gekoppelte Handys |
| `POST /api/system/power-off` | „Herunterfahren“ über logind; 409 `updating` bei angefordertem oder laufendem Update und im Probestart, 503 `unsupported` ohne Gerät, 500 `power`, wenn logind ablehnt |
| `GET /api/spotify` | Quelle, Soloist läuft/angemeldet/aktiv, Build-Alter, letzte Prüfung (`soloist/state/status.json`) |

Fehler `rate_limited` tragen `retry_at` (Unix-Zeit); die Eltern-App zeigt „Spotify-Grenze erreicht …“ mit der
Uhrzeit. Ein **Import an der Grenze scheitert nicht**: Der Auftrag geht auf `waiting` (mit `retry_at`), wartet ohne
die Import-Sperre (Abgleich und andere Importe laufen weiter) und startet dann von selbst neu: beim ersten Mal genau
zur angezeigten Uhrzeit, danach mit Backoff (mindestens 15 min, 30 min, 1 h, … höchstens 6 h), höchstens 10 Versuche
und 48 h. Ohne Netz wartet ein Auftrag ebenso, außer beim allerersten Versuch aus der Eltern-App. Laufende und
wartende Aufträge stehen in `app/pending-imports.json` (samt Versuchen und Wartebeginn) und werden nach einem
Neustart wieder eingereiht. Höchstens drei Aufträge gleichzeitig (laufend oder wartend). Passt eine Albenliste nie
ins Budget (mehr als 39 Seiten, also über 390 Alben), scheitert der Import sofort (`too_many_albums`, ohne
`retry_at`). „Auswählen“ an der Grenze lädt die Liste
zur angegebenen Uhrzeit von selbst, solange das Sheet offen ist; „Alle Folgen“ lässt sich sofort übertragen.

**Import** (`crates/cassetto-catalog`): Alben seitenweise holen → Folgennummer aus dem Titel („Folge 12: …“,
„012/…“, „Nr. 12“, „Teil 12“, „Reihe 12: …“, „#12“, „(12)“; sonst zählt das Erscheinungsdatum) → mit Schalter
„Lieder-Alben weglassen“ Lieder/Songs/Hits/Karaoke/Musik/Soundtrack/Musical/Best of, Sammelboxen („Box“,
„Folgen 1-3“) und Hörbücher/Lesungen weglassen → Doppelte (gleiche Nummer bzw. gleicher Titel) weglassen, die
älteste Ausgabe bleibt → je Album Kapitel und Cover (einmal laden, 236/262/480 als PNG in `app/covers/sp-<id>_*.png`),
Folge samt Kapiteln in einer Transaktion → Bild der Figur: `image_url` aus der Suche (nur von Spotifys CDN), sonst
einmal `GET /v1/artists/{id}` (größtes Bild; zählt nicht ins Seitenbudget der Albenliste), abgelegt wie ein Cover
(`app/covers/sp-artist-<id>_*.png`); klappt das nicht, bleibt der Import gültig (Kachel mit Verlauf). Die Figur bleibt
bis zum Ende ausgeblendet; scheitert der Import, wird sie samt Covern und Bild wieder entfernt. „Auswählen“ im Sheet: die ausdrücklich abgewählten Alben (`deselected`) stehen in
`skipped_albums` und kommen beim Abgleich nicht als „neu“ zurück; Alben, die die Eltern nicht gesehen haben (während
des Wartens erschienen), werden weder übertragen noch gesperrt, der Abgleich bringt sie als neu. Ohne `deselected`
(ältere Eltern-App) gelten alle nicht gewählten als abgewählt. Import und Abgleich laufen nacheinander (nie zwei gleichzeitig).

**Einschlafhörbücher** (`docs/einschlafhoerbuch.html`): eigene, dunkel abgesetzte Zeile ganz oben im Tab „Figuren“
(„N Hörbücher · nur abends“), dahinter die Liste mit Cover, Kapiteln, Dauer, Stand und Fortschrittsbalken,
„zuletzt“ für `sleep_episode`, sortieren per Griff. Antippen öffnet Stand und Herkunft mit „Aus der Liste nehmen“
bzw. „Hörbuch löschen“ (zweimal tippen wie bei „Figur löschen“; Wischen gibt es in der App sonst nirgends).
„+ Hörbuch hinzufügen“: Sheet mit Spotify (Albensuche, „+“ holt das Album, „drin“) oder „Aus der Bibliothek“
(Figur wählen, Folgen anhaken; die Folge bleibt bei ihrer Figur und teilt den Hörstand). Ein Album von Spotify wird
Folge der versteckten Figur „Einschlafen“ (Kapitel und Cover wie beim Import, kein Lieder-Filter, kein Abgleich,
kein Figurenbild) und hängt hinten an der Liste; steht es schon drin, wird nichts doppelt geholt. Hat eine Figur das
Album schon als Folge (gleiche Quelle), zeigt die Suche statt „+“ „bei „Kokos““ und nimmt beim Antippen diese Folge
auf (auch ein Import holt es dann nicht noch einmal). Album und Suche
haben eigene Endpunkte (`GET /v1/albums/{id}`, `search?type=album`) und zählen nicht ins Seitenbudget der
Albenliste. Aufnehmen, Holen und Sortieren meldet der Server dem Gerät nicht: Startseite und Figuren ändern sich
nicht, „Gute Nacht“ liest die Liste beim Öffnen. `sleep_episode`/`sleep_stop` gehen wie alle Einstellungen per
`SettingsChanged` ans Gerät (es verwirft eine Wahl, die nicht mehr in der Liste steht). Wird eine eigene Folge
gelöscht, kommt `LibraryChanged`: Das Gerät lädt neu und stoppt ein gerade laufendes, gelöschtes Hörbuch. Starten
und Stoppen am Abend: Gerät → Aufstehlicht (siehe [Aufstehlicht](#aufstehlicht)); dafür `WebEvent::SleepStart`
(immer nach dem `WakeChanged` mit dem Start) und `WebEvent::SleepStop`.

**Neue Folgen automatisch:** Der Web-Thread prüft 2 min nach dem Start und dann stündlich, ob Figuren mit
`auto_follow` seit 24 h nicht abgeglichen wurden (höchstens zwei Figuren je Takt, die am längsten nicht abgeglichenen
zuerst); neue Alben (gleicher Filter, keine Doppelten zu vorhandenen
Nummern) landen hinten, Toast „Neue Folge: <Figur>“. Ohne Zugang oder Netz passiert nichts (nächster Versuch
beim nächsten Takt). Im selben Takt bekommen Figuren ohne Bild (vor dem Figurenbild importiert) es nach
(`import::backfill_images`, höchstens drei je Takt, nie versuchte zuerst); ebenso Figuren, deren Bilddateien fehlen
oder leer sind (Stromausfall, Sicherung ohne `covers/`). Das Gerät baut die Kacheln dann neu auf. Rate-Limit, kein
Netz, gestörter Bild-Server (5xx) oder fehlende bzw. falsche Zugangsdaten (Token-Abfrage abgelehnt): Rest beim
nächsten Takt, nichts vermerkt. Betrifft ein Fehler nur eine Figur (kein Bild, Bild-Server lehnt das Bild ab
oder leitet weiter, Bild über 4 MB, Spotify lehnt nur diesen Künstler ab), wird er bei ihr vermerkt
(`image_tried_at`, nächster Versuch nach 7 Tagen) und die nächste Figur kommt dran. Bilder werden nur von Spotifys
CDN und ohne Weiterleitungen geladen. Jedes Cover und Bild entsteht als drei Zwischendateien, die erst auf die
Karte gehen (`fsync`), dann umbenannt werden, dann einmal `fsync` des Ordners.

**Quelle:** `source = "fake"` → Beispielkatalog (Treffer aus dem Prototyp plus die Figuren der
Beispiel-Bibliothek, je zwei Lieder-Alben und eine Sammelbox; Cover erzeugt das Gerät; dazu sechs ruhige Alben für
die Einschlafhörbücher wie „Mondbär – Gute-Nacht-Geschichten“, mit erzeugtem Cover). `source = "soloist"` →
Spotify Web-API; fehlt `/etc/cassetto/spotify-client.toml`, meldet die Suche „Spotify-Zugang fehlt noch“ (ohne
eingetragenes `source` bleibt die App dann bei `fake`, siehe [Konfiguration](#konfiguration)).

**Titel echter Reihen** (geprüft an „Die drei ??? Kids“, „Bibi Blocksberg“, „Benjamin Blümchen“, Nov. 2026):
Alben ohne Folgennummer mit ≥ 150 Kapiteln („Grusel-Fälle“ mit 369) und Komposita auf „-folgen“ ohne klares
„Folge N“ („Weihnachtsfolgen“; nicht die Verben „verfolgen/befolgen/erfolgen/nachfolgen“) sind Sammlungen. „Mini-Fall 09“ (Bindestrich-Wort) ist keine Folgennummer. **Unterreihen** mit eigener Zählung
(„Benjamin Minis - Folge 8“, „Englisch lernen mit Bibi Blocksberg - Folge 3“, „Kampf um Kartoffelbrei - Teil 4“):
Reihe = Text vor der Nummer; die Reihe mit den meisten Nummern ist die Hauptreihe. Eine andere Reihe mit mindestens
zwei Alben, deren Nummern sich mit der Hauptreihe überschneiden, verliert ihre Nummern: Ihre Folgen fallen nicht
mehr als „doppelt“ weg und stehen nach Erscheinen hinter der Hauptreihe. Ausnahme **Neuauflage**: trägt mindestens
die Hälfte der gemeinsamen Nummern denselben Titel („Kokosnuss - Folge 1: Der Vulkan“ neben „Folge 1: Der Vulkan“),
ist es dieselbe Zählung, die neuere Ausgabe fällt als „doppelt“ weg. „feat.“, „gesungen von“, „…song“ sind
Lieder.

**Spotify-Limits** (mit echten Zugangsdaten gemessen, 23.11.2026): Suche höchstens 10 Treffer, Albenliste 10 je
Seite (Standard nur 5), Kapitel 50 je Seite. Die Albenliste eines Künstlers ist stark begrenzt: nach ≈ 100 Seiten in
kurzer Zeit 429 mit `Retry-After` ≈ 24 h, nur für diesen Endpunkt (Suche und Kapitel liefen weiter). Deshalb
(`spotify.rs`, Stand dauerhaft in `app/spotify-limits.json`, übersteht Neustarts):
- `Retry-After` wird gespeichert; bis dahin lehnt der Cassetto jede Albenliste sofort ab, ohne Spotify zu fragen.
- eigenes Budget: höchstens 40 Seiten je Stunde und 150 je Tag. Passt eine ganze Liste nicht mehr (Gesamtzahl aus
  Seite 1), wird gar nicht erst weitergeblättert.
- 10 je Seite; die angenommene Größe wird gemerkt. Nur wenn 10 noch nie angenommen wurde, nach einem 400 einmal
  Spotifys Standard (5, doppelt so viele Seiten); nach 7 Tagen wird 10 neu probiert.
- Vorschau im Import-Sheet nur Seite 1 und Gesamtzahl; die ganze Liste lädt „Auswählen“ oder der Import, danach
  1 h im Speicher. 250 ms Pause zwischen Seiten.
- ganze Listen bleiben gespeichert (`app/spotify-albums/<Künstler-ID>.json`, höchstens 100): zuletzt vor < 1 h
  geprüft → ohne Abfrage; bis 7 Tage nach dem Laden → nur Seite 1 holen, sind Gesamtzahl und Seite 1 gleich, gilt
  die gespeicherte Liste (auch für die Vorschau, „Auswählen“ ist sofort da), sonst ganz neu laden; ist bei dieser
  Prüfung die Grenze erreicht, gilt die gespeicherte Liste trotzdem; älter als 7 Tage → ganz neu.
- der tägliche Abgleich liest je Gruppe (Alben, Singles; neueste zuerst) nur Seiten bis 60 Tage vor dem letzten
  Abgleich, einmal pro Woche je Figur die ganze Liste (gespeichert und mit Seite 1 geprüft, sonst neu geladen; ist
  die Prüfung an der Grenze nicht möglich, wird der Abgleich später wiederholt statt die ungeprüfte Liste zu nehmen),
  höchstens zwei Figuren je Stunde.

Ein großer Import (Bibi Blocksberg: 27 Seiten, 230 Folgen) braucht so ≈ 27 + 250 Abfragen.
Nicht abspielbare Alben/Kapitel (`is_playable: false`, Markt DE) werden weggelassen.

**„Jetzt aktualisieren“ ohne Root:** Die App legt `/run/cassetto/update-request` an (`RuntimeDirectory` von
`cassetto.service`, gehört `cassetto`). `cassetto-update.path` (`PathExists=`) startet daraufhin `cassetto-update.service`;
dessen `ExecStartPre` und der Updater (`check-and-apply`) löschen die Anforderung, es gibt also genau einen Lauf.
Die App zeigt „Prüft und installiert …“ (`systemctl is-active cassetto-update.service`), übersteht den Neustart
(Polling) und dann das Ergebnis aus `update-status.json`.

**Herunterfahren** (Tab „Gerät“, ganz unten; am Cassetto selbst gibt es nur „Neu starten“): zweimal tippen (Nachfrage 5 s),
dann fährt logind das Gerät herunter; die App speichert dabei wie bei jedem Ende den Hörstand. Das Handy zeigt
„Cassetto fährt herunter …“ und fragt jede Sekunde nach. Ab der ersten ausbleibenden Antwort zählt es 30 s herunter
(der Web-Server endet früh, danach enden die übrigen Dienste und die Speicherkarte wird ausgehängt) und meldet erst
dann „Jetzt darf der Strom weg“. Antwortet der Cassetto nach 60 s noch, heißt es „Cassetto läuft noch“. Wieder einschalten
geht nur über den Strom: Netzteil ziehen und einstecken bzw. mit Akku den Schieber auf 0 und wieder auf I.

## Einstellungen am Gerät

**Öffnen:** Logo „cassetto“ oben links auf der Startseite **3 s gedrückt halten** (Halte-Fläche vom Bildschirmrand
bis 230 px, ganze Topbar-Höhe; `Theme.logo-hold`). Es gibt kein sichtbares Zahnrad; einmal kurz tippen tut nichts,
auch keinen Hinweis. **Zweimal schnell tippen** (je unter 400 ms gedrückt, das zweite höchstens 450 ms nach dem
ersten) schaltet das Display aus wie der Display-Schlaf nach 2 min (300 ms nach dem Loslassen, damit die letzten
Ereignisse dieser Berührung es nicht gleich wieder wecken; im Grün-Fenster des Aufstehlichts Grün-Licht statt
Schwarz); nicht bei offenen Einstellungen, im Lichtlabor oder im Licht. Der Lautstärke-Knopf schaltet nur die Lautstärke. Schließen mit ✕ (oder nach 3 min ohne Berührung,
außer während der WLAN-Einrichtung und im Lichtlabor). Während das Aufstehlicht leuchtet, gibt es die Halte-Fläche
nicht: Im Rot erst 5 s halten (Rot endet, Oberfläche), im Grün antippen (siehe [Aufstehlicht](#aufstehlicht)). Übersicht mit acht Kacheln (4 × 2):

| Kachel | Was |
|---|---|
| WLAN | gespeicherte Netze (verbundenes mit Haken und Empfang), antippen = umschalten; „Neues Netz“ |
| Bluetooth | gekoppelte Geräte (antippen = verbinden/trennen, „Entfernen“ mit Nachfrage), „Suchen“ (30 s), gefundene Geräte antippen = koppeln |
| Eltern-App | zeigt den Kopplungscode (wie „Mit Cassetto verbinden“ am Handy) |
| Info | Version, Adresse (IP · cassetto.local), WLAN, Update-Status, Bluetooth |
| Neu starten | zweimal tippen (Nachfrage „Nochmal tippen“, 4 s), dann Neustart über logind |
| Startseite | Anordnung der Figuren: automatisch, eine Reihe, zwei Reihen |
| Lichtlabor | Aussehen des Aufstehlichts einstellen (siehe unten) |
| Aufstehlicht | zeigt, was gilt (Aufstehzeit des nächsten Morgens „Aufstehen · Di 15.12. 07:00“, Zustand „Jetzt: An · Grün ab 07:00“, „Mo–Fr 07:00 · Sa, So 08:00“) und startet: **„Ohne Hörbuch“** (Zeile „Rot bis 07:00, dann Grün“) startet sofort, **„Mit Hörbuch …“** (Zeile: letzte Wahl, z. B. „Mondbär · Stopp nach 30 Min“) öffnet die Seite **Gute Nacht** (Einschlafhörbuch und Stopp wählen, „Rot starten“); gestartet ein Knopf „Start zurücknehmen“. Knopf **„Einstellungen“** öffnet **Aufstehlicht einstellen**: An/Aus, Aufstehzeit wochentags und Wochenende (−/+ in 5-min-Schritten), „Heute aus“/„Morgen früh aus“/„Wieder an“, Zustand |

Werkseinstellungen gibt es bewusst nicht. Die Eltern-App zeigt unter „Gerät“ WLAN und Bluetooth nur an
(`GET /api/system`); verwaltet wird am Gerät.

### Lichtlabor – Aussehen des Aufstehlichts

Legt fest, wie das [Aufstehlicht](#aufstehlicht) aussieht (nachts „zu früh“, ab der Aufstehzeit „du darfst
aufstehen“). Die Einstellung wird gespeichert (`wake_look`, siehe [Konfiguration](#konfiguration)); das
Aufstehlicht zeichnet mit denselben Formen (`LightView` in `ui/lightlab.slint`). Das
Display ist ein LCD mit **einer** Hintergrundbeleuchtung (`/sys/class/backlight/panel_backlight@1`, `brightness`
0..31): Schwarz glimmt mit, was nachts vom Bett aus taugt, hängt von Pixelfarbe **und** Beleuchtungsstufe ab. Das
Labor lässt das am Gerät ausprobieren, für zwei Zustände getrennt:

| Parameter | Wahl |
|---|---|
| Form | Fläche, Rahmen, Streifen (unten), Verlauf (von unten), Punkt (Mitte), Mond („Zu früh“) bzw. Sonne („Aufstehen“) |
| Farbe | Grün, Mint, Gelbgrün, Gelb, Orange, Rot, Rosa, Lila |
| Stärke | Schieberegler 1..100 % (Farbe × Stärke auf Schwarz), −/+ je 1 |
| Größe | Klein, Mittel, Groß |
| Beleuchtung | Schieberegler 1..`max_brightness` (nie 0), −/+ je 1, wirkt sofort |
| Effekt | Ruhig, Atmen (6 s, 55–100 %) |

Vorgaben (am Gerät ausgesucht, Stufen bei `max_brightness` 31): „Zu früh“ Mond · Rot · 66 % · Groß · Beleuchtung 7 ·
Ruhig, „Aufstehen“ Verlauf · Grün · 73 % · Mittel · Beleuchtung 10 · Atmen. **Standard** setzt den gewählten Zustand
auf die Vorgabe zurück (zweimal tippen, Nachfrage „Wirklich?“, 4 s). **Vorschau** blendet die Bedienung aus (jede Berührung holt sie zurück, ohne etwas
auszulösen); **Ablauf** zeigt 8 s „Zu früh“, blendet 3 s über (Beleuchtung stufenweise) und bleibt bei „Aufstehen“
bis zur Berührung. Jede Änderung schreibt `LICHTLABOR <Zustand>: <Zusammenfassung>` ins Journal (Regler beim
Loslassen), so lässt sich die gewählte Kombination später nachlesen:
`journalctl -u cassetto | grep LICHTLABOR`.

Gespeichert wird bei jeder geloggten Änderung (Chip, Loslassen des Reglers, −/+, Standard; nicht je Zwischenwert
beim Ziehen) als JSON in der Tabelle `settings`, Schlüssel `wake_look`, z. B.
`{"level_max":31,"early":{"shape":"himmel","color":"rot","strength":66,"size":"gross","level":7,"effect":"ruhig"},"wake":{…}}`.
Formen, Farben, Größen und Effekte stehen als Name drin (nicht als Stelle), die Beleuchtungsstufe zusammen mit dem
`max_brightness`, auf das sie sich bezieht (`level_max`): Auf einem anderen Panel rechnet das Labor sie beim Betreten
proportional um. Einzelne ungültige Felder fallen auf ihre Vorgabe zurück bzw. werden in ihren Bereich geklemmt
(Stärke 1..100, Stufe 1..`level_max`). Ältere Versionen ignorieren den Schlüssel (kein Schema-Update). Solange das Labor offen ist, schläft
das Display nicht ein und die Einstellungen schließen nicht von selbst. Die Beleuchtungsstufe von vorher wird beim
Betreten gemerkt und in `<App-Daten>/backlight-restore` geschrieben, beim Verlassen (Zurück, ✕, Programmende)
zurückgesetzt und die Datei gelöscht; findet der nächste Start die Datei (Absturz, Neustart im Labor), setzt er die
Stufe zurück. Ohne Beleuchtung (Mac) laufen die Regler über 1..31, die Zusammenfassung sagt „hier nicht steuerbar“.

```sh
CASSETTO_APP_DIR=/tmp/cassetto-ll CASSETTO_SYSTEM=fake CASSETTO_NO_WEB=1 CASSETTO_DEMO=lightlab \
  CASSETTO_SNAPSHOT_DIR=/tmp/cassetto-ll-snaps cargo run -p cassetto-core --release      # Mac, PNGs ll-*.png
```

Mit `CASSETTO_BACKLIGHT_ROOT=<Ordner>` (nachgebautes sysfs mit `panel_backlight@1/{brightness,max_brightness,bl_power}`)
prüft der Ablauf am Mac auch Beleuchtung und Wiederherstellen (Zeilen `LLTEST …`). Der Ablauf prüft außerdem den in
SQLite gespeicherten Wert (`LLTEST gespeichert …`) und speichert zum Schluss wieder das Aussehen von vorher.

### Aufstehlicht

Vor der Aufstehzeit zeigt der Cassetto „Zu früh“ (Standard: roter Mond), ab der Aufstehzeit „Aufstehen“ (grüner
Verlauf); Aussehen aus `wake_look` (Lichtlabor). Standard **aus** (`wake_enabled`), Einstellungen siehe
[Konfiguration](#konfiguration). Zeitlogik ohne Slint in `cassetto-library/src/wake.rs` (Gerät und Eltern-App
rechnen gleich), am Gerät `cassetto-core/src/wakelight.rs`.

| Zeit (Beispiel Mo, 07:00, Rot 2,5 h, Grün 1 h) | Gerät |
|---|---|
| bis 04:30 | wie immer (Display-Schlaf nach 2 min, Beleuchtung aus) |
| 04:30–07:00 **Rot** | Licht sofort über allem, auch bei wachem Display; Beleuchtung auf die Stufe „Zu früh“. Keine Startseite, keine neue Wiedergabe (auch nicht aus Rust/Test-Abläufen: `AUFSTEHLICHT Rot: … abgewiesen`); eine laufende Folge läuft bis Auto-Pause oder Folgenende weiter. Einzige Ausnahme: das Einschlafhörbuch aus „Rot starten“ (siehe unten). Tippen: dunkler Hinweis „Noch schlafen · Aufstehen ab 07:00“ (Rot-Farbe, gedämpft), nach 10 s ohne Berührung wieder Licht |
| 07:00–07:05 **Übergang** | Formen kreuzweise überblendet (wie Lichtlabor-„Ablauf“), Beleuchtung stufenweise; Takt 1 s |
| 07:05–08:00 **Grün** | ersetzt den schwarzen Schlafbildschirm: wach bleibt die Oberfläche, nach 2 min Ruhe kommt das Grün-Licht statt Schwarz; Tippen weckt in die Oberfläche (die Berührung löst nichts aus). Lief Rot, geht es ohne Tippen weiter ins Grün |
| ab 08:00 | Licht aus → Display-Schlaf wie heute (Beleuchtung aus, Stufe für das Wecken zurück) |

- **Morgen entscheidet:** Wochentags-Zeit für Mo–Fr-Morgen, Wochenend-Zeit für Sa/So-Morgen; ein Rot, das am
  Vorabend beginnt (Aufstehzeit 01:00, Vorlauf 3 h), gehört zum Morgen danach. Vorlauf 0 („Ab Start“, Standard)
  = Rot nur nach „Jetzt starten“; Grün kommt trotzdem zur Aufstehzeit.
- **„Jetzt starten“** (Einstellungen → Kachel „Aufstehlicht“ → „Ohne Hörbuch“, oder „Mit Hörbuch …“ → Seite
  „Gute Nacht“ → „Rot starten“, oder Eltern-App): schaltet an, setzt
  `wake_start` auf den laufenden bzw. nächsten Morgen und nimmt dessen „Heute aus“ zurück. Am Gerät schließen
  die Einstellungen und Rot kommt sofort; aus der Eltern-App kommt Rot, sobald die Einstellungen am Gerät zu
  sind (ein Hörbuch aus der Eltern-App beginnt trotzdem sofort; ist am Gerät gerade „Gute Nacht“ offen, springt
  die Seite zurück auf „Aufstehlicht“, damit dort nicht eine zweite Wahl startet; im Lichtlabor gilt dasselbe:
  Ton sofort, Rot erst nach dem Schließen). Zur Aufstehzeit Übergang und Grün wie oben. Gilt nur für diesen Morgen. Geht frühestens 14 h vor der
  Aufstehzeit (07:00 → ab 17:00; mittags gestartet sperrte es sonst bis zum nächsten Morgen) und nur vor der
  Aufstehzeit („Aufstehzeit schon vorbei“); ohne sichere Uhrzeit nicht (beide Start-Knöpfe ausgegraut, die
  Zeile sagt warum). Gestartet steht statt beider Knöpfe „Start zurücknehmen“ (Seite bleibt offen). „Heute aus“ für denselben Morgen und Ausschalten nehmen den Start mit
  zurück. Eltern-App:
  `wake_start_current: true/false`, Morgen bestimmt der Server; zu früh 409 `too_early`, Grün läuft 409 `done`,
  ohne sichere Uhrzeit 409 `unsynced`.
- **Gute Nacht** (Seite 8, nur über „Mit Hörbuch …“, `cassetto-core/src/night.rs`): die Einschlafhörbücher der
  Eltern-App (Cover 236 px, Balken, „Weiter bei Kapitel N“ bzw. Dauer), waagerecht wischbar; vorausgewählt die
  Wahl vom letzten Abend, wenn sie noch in der Liste steht, sonst das erste. Chips „Stopp nach“ 15 · 30 · 45 ·
  60 · **Hörbuchende** (das gewählte Hörbuch ganz, immer von vorn; die Kacheln zeigen dann die Dauer statt „Weiter
  bei Kapitel N“). Leere Liste: „Mit Hörbuch …“ ausgegraut („Erst Hörbücher in
  der Eltern-App hinzufügen“); leert die Eltern-App die Liste bei offener Seite, steht dort der Hinweis
  „Einschlafhörbücher in der Eltern-App hinzufügen“ und „Rot starten“ ist ausgegraut. Antippen wählt nur; Zurück ‹ startet nichts;
  schließt wie die anderen Seiten nach 3 min ohne Berührung. **„Rot starten“** speichert die Wahl
  (`sleep_episode`, `sleep_stop`), startet wie oben und mit Hörbuch dessen Wiedergabe (siehe
  [Wiedergabe](#wiedergabe)). Das Kind bedient im Rot nichts: Licht und Hinweis bleiben wie sonst.
- **Rot-Sperre und Einschlafhörbuch:** Der Start aus „Rot starten“ bzw. „Jetzt starten“ der Eltern-App ist die
  einzige Wiedergabe, die im Rot durchgeht (`AUFSTEHLICHT Rot: Einschlafhörbuch … erlaubt`), und nur mit
  gestartetem Aufstehlicht für diesen Morgen; das Rot nach Plan (Vorlauf > 0) startet nie ein Hörbuch. Alles
  andere bleibt abgewiesen, auch Play nach dem Stopp. **Stopp** nach der gewählten Zeit bzw. am Hörbuchende; zur
  **Aufstehzeit** (Übergang) und mit **„Hörbuch jetzt stoppen“** (Eltern-App, Rot läuft weiter) mit
  Ausblenden (60 s); **„Start zurücknehmen“, „Heute aus“, Aufstehlicht aus** (am Gerät oder aus der Eltern-App):
  sofort pausiert („Heute aus“ nur für den Morgen dieser Nacht). Die Nacht steht in `sleep_session` (vor dem
  Start gespeichert; ein Stopp von außen speichert sofort `stop_at` = jetzt, damit die Eltern-App „Wird
  ausgeblendet …“ zeigt) und gilt erst als beendet, wenn der Player den Stopp fertig meldet. Solange sie läuft
  oder ausgeblendet wird, startet kein zweites Hörbuch („Rot starten“, Eltern-App, zweites Handy: nur geloggt). **Neustart der App** mit
  nicht beendeter Nacht: Mixer startet still, der Player hält die Quelle an (`RecoverSleep`, wartet auch, bis
  Soloist verbunden ist und meldet, und pausiert erneut, falls Spotify noch spielt), Hörstand auf den
  Kapitelanfang, Stopp gilt als erreicht; der Mixer bleibt still bis zum nächsten Abspielen – nach einem Absturz
  nie plötzlich laut. Die „läuft gerade“-Pill zeigt ab dem Start das Hörbuch (bzw. nichts bei Folgen der Figur
  „Einschlafen“), nie die Folge vom Abend.
- **Eltern-App und Wahl:** `sleep_episode`/`sleep_stop` aus der Eltern-App (`SettingsChanged`) und Änderungen
  der Liste (`LibraryChanged`) übernimmt das Gerät; nur solange seine eigene Speicherung der Wahl noch in der
  Warteschlange liegt, gilt die eigene. Eine Wahl, die nicht mehr in der Liste steht, fällt weg; eine offene
  Seite „Gute Nacht“ lädt neu; läuft ein Hörbuch, das entfernt wurde, wird es beim nächsten Ereignis sofort
  (still) angehalten (eine gelöschte eigene Folge meldet die Eltern-App immer; eine Folge einer Figur, die nur aus
  der Liste genommen wird, meldet sie nicht, dann läuft sie bis zum Stopp). Beendet ist die Nacht erst, wenn der
  Player den Stopp meldet. „Rot starten“, während der Morgen inzwischen schon gestartet ist: Hörbuch trotzdem.
- **Ausweg für Eltern:** im Rot **irgendwo 5 s halten** (`END_HOLD`) setzt den Morgen aus wie „Heute aus“ (ein
  Start von Hand für ihn entfällt mit, ein Einschlafhörbuch hält an) und zeigt die Oberfläche (wie vor dem Rot). Nichts davon ist zu
  sehen, auch kein Fortschritt; kürzer gehalten ist es ein Tippen (Hinweis „Noch schlafen“). „Wieder an“ am Gerät
  oder in der Eltern-App bringt den Zeitplan zurück; ein Start von Hand läuft neu über „Ohne Hörbuch“ bzw. „Mit Hörbuch …“. Eine Halte-Fläche oben links gibt es im Licht nicht mehr. Solange
  die Einstellungen (oder das Lichtlabor) offen sind, gibt es kein Licht; nach dem Schließen gilt wieder der
  Zeitplan.
- **„Heute aus“** setzt den laufenden bzw. nächsten Morgen aus (`wake_skip` = sein Datum, samt Rot am Vorabend);
  am Folgetag gilt das Licht von selbst wieder. Am Gerät und in der Eltern-App, beide mit denselben Wörtern: Knopf
  „Heute aus“ bzw. „Morgen früh aus“ (Morgen erst nach Mitternacht), ausgesetzt „Wieder an“; Zustand „Aus für
  Di 08.12. – danach wieder an“. Den Morgen bestimmt immer, wer die Änderung annimmt (Gerät beim Tippen, Server
  beim Eintreffen von `wake_skip_current`), nie eine lange offene Seite.
- **Nur mit sicherer Uhrzeit:** Der Pi hat keine Echtzeituhr. Licht und Sperre nur, wenn
  `/run/systemd/timesync/synchronized` existiert (systemd-timesyncd); sonst wie heute, eine Logzeile je Wechsel
  (`AUFSTEHLICHT Uhrzeit nicht synchronisiert …`). Lokale Zeit über `localtime_r` (Systemzeitzone).
- **Zeitzone muss stimmen:** Die Zeiten gelten in der Zeitzone des Systems; das Gerät steht auf
  `Europe/Berlin`. Prüfen mit `timedatectl` (Zeile `Time zone`), setzen mit
  `sudo timedatectl set-timezone Europe/Berlin`. Bei einer Neueinrichtung die Zeitzone schon im Raspberry Pi
  Imager setzen (Einstellungen → Gebietsschema). Keine Migration.
- **Beleuchtung:** Stufen aus `wake_look`, umgerechnet auf `max_brightness`; gemerkt und gesichert wie im
  Lichtlabor (`dimmer.rs`, `<App-Daten>/backlight-restore`, nach Absturz beim Start zurück). Aus dem Schlaf
  erst die Stufe, dann `bl_power` = 0 (kein Aufblitzen); zurück in den Schlaf erst aus, dann die alte Stufe.
  Lässt sich die Stufe nicht sichern (Datei nicht schreibbar, Stufe unlesbar), gibt es kein Licht in voller
  Helligkeit: Sperre bleibt, Bildschirm schwarz und Beleuchtung aus wie im Schlaf (`AUFSTEHLICHT Beleuchtung nicht
  gesichert …`); nur der Hinweis „Noch schlafen“ erscheint dann in der jetzigen Stufe.
- **Neustart im Fenster:** Das Programmende lässt sichtbares Licht in seiner Stufe (kein Zurück auf voll, die
  Datei `backlight-restore` bleibt die Sicherung). Der Start bestimmt den Zustand vor dem Einschalten der
  Beleuchtung: im Rot (und im Grün, wenn die Datei liegt, das Licht also zu sehen war) direkt in die Lichtstufe
  statt erst voll an; sonst wie bisher zurückschreiben und einschalten.
- **Last:** Takt alle 15 s (Übergang 1 s, Vorschau 100 ms), unveränderte Ansicht wird nicht neu gesetzt: ruhiges
  Licht zeichnet nach dem ersten Bild nichts mehr. „Atmen“ nur, solange das Licht zu sehen ist (20 Schritte/s wie
  im Lichtlabor); Equalizer und Laufschrift stehen unter dem Licht still. Log beim Verlassen: „im Licht N Frames
  gezeichnet“ (auf dem Pi noch zu messen).
- **Gerät und Eltern-App** schreiben nur die Schlüssel, die sie ändern; die Eltern-App meldet dem Gerät nur die
  geänderten Felder (`WebEvent::WakeChanged`), damit keiner den anderen mit einem älteren Stand überschreibt. Das
  Gerät legt diese Werte zusätzlich in dieselbe Speicher-Warteschlange (Wiedergabe-Thread) wie seine eigenen
  Änderungen: Für Speicher und Datenbank gilt so die Reihenfolge des UI-Threads.
- **Eltern-App** (Gerät → Aufstehlicht): Schalter, „Aufstehen ab“ wochentags und Wochenende (Uhrzeit-Feld),
  „Rot vorher“ (Chip „Ab Start“ für 0), „Grün bleibt an“, „Jetzt starten“/„Start zurücknehmen“ (Zeile darunter
  wie am Gerät: „Rot bis 07:00, dann Grün“, „Geht ab 17:00“), Zustand (`wake_status`: „Rot bis 07:00“, „Grün bis 08:00“, „An · Rot ab 04:30“,
  „Aus“, „Aus für Di 08.12. – danach wieder an“, „Uhrzeit nicht synchronisiert“), „Heute aus“/„Morgen früh
  aus“/„Wieder an“, „10 s am Cassetto zeigen“ (`POST /api/wake/preview`: 8 s „Zu früh“, 3 s Übergang, „Aufstehen“
  bis 13 s, dann zurück wie vorher; Knopf solange gesperrt; erneut während einer Vorschau: von vorn, danach
  trotzdem zurück wie vor der ersten; nicht während die Einstellungen am Gerät offen sind: 409 mit Erklärung).
  Uhrzeiten werden 600 ms nach der letzten Änderung bzw. beim Verlassen des Felds gespeichert, Anfragen
  nacheinander; der Gerät-Tab lädt beim Zurückkehren in die App neu.
- **Einschlafhörbuch aus der Eltern-App** (Gerät → Aufstehlicht, nach `docs/einschlafhoerbuch.html`): vor dem
  Start „Heute Abend“ mit der Wahl (Cover, Titel, „Weiter bei Kapitel N“ bzw. Dauer; antippen öffnet die
  Auswahl mit „Ohne Hörbuch“ vorn; leere Liste: Hinweis mit Link zur Liste) und „Stopp nach“ 15 · 30 · 45 · 60 ·
  Hörbuchende (ohne Hörbuch ausgegraut). Jede Änderung speichert `sleep_episode`/`sleep_stop` sofort, das Gerät
  wählt sie auf „Gute Nacht“ vor. „Jetzt starten“ schickt die Wahl mit; die Zeile darunter ergänzt „· Hörbuch
  stoppt um 20:00“ (Uhr des Handys) bzw. „· Hörbuch bis zum Ende“ (`sleep_status.book_end`, Text „Bis zum
  Hörbuchende“). Läuft ein Hörbuch (`sleep_status`), zeigt
  eine zweite Karte „Läuft gerade“ mit „Stopp um 20:00 · noch 23 Min“ und „Hörbuch jetzt stoppen“ (einmal
  tippen: nichts geht verloren, es blendet 60 s aus; während des Ausblendens „Wird ausgeblendet …“ und gesperrt,
  auch nach Neuladen), danach „Hörbuch ist für heute aus“ (nur solange der Morgen gestartet ist). Solange es
  läuft, fragt die Karte alle 30 s nach (nach dem Start nach 1 s, beim Ausblenden alle 10 s; nicht erreichbar:
  immer seltener, bis 2 min); die Vorschau „stoppt um …“ wird minütlich aufgefrischt. „Jetzt starten“ ist
  während der Anfrage und 1 s danach gesperrt (Doppeltipp). Eine Folge, die nicht mehr in der Liste steht: 409,
  die Karte lädt neu.

Test-Ablauf ohne Touch (verstellt die Uhr selbst, Montag 06:29:57, Rot 30 min, Grün 15 min; Zeilen `WLTEST …` mit
Beleuchtung, Prüfungen als `WLTEST richtig: …` bzw. `WLTEST FEHLER: …`, PNGs `wl-*.png`; stellt zum Schluss die
Einstellungen von vorher wieder her). Läuft nur mit eigenem `CASSETTO_APP_DIR` (ein Abbruch ließe sonst Testwerte in
der echten Datenbank). Prüft u. a. Play/Pause über den echten Knopf im Rot, Schließen der Einstellungen per
Zeitablauf im Rot (Zeitraffer), 3 s oben links im Rot öffnet nichts, kurzes Tippen oben links im Grün, doppelte Vorschau, Rot ohne gesicherte
Beleuchtung und den Start von Hand (Mo 20:00 „Ab Start“: Logo kurz getippt öffnet nichts, doppelt getippt schaltet
das Display aus (`wl-17b`), 3 s gehalten die Übersicht →
Kachel Aufstehlicht, „Ohne Hörbuch“ → Rot, zurücknehmen, Zurück → Übersicht,
erneut starten → Di 07:00 Übergang, Grün; −/+ über „Einstellungen“ (`wl-6b`); PNGs
`wl-17`–`wl-22`) und das Einschlafhörbuch (legt eine Liste wie im Konzept an, Zeitraffer: Stopp nach 8 s, 6 s
Ausblenden; PNGs `wl-23`–`wl-33`): „Mit Hörbuch …“ öffnet „Gute Nacht“, Zurück startet nichts, Hörbuch und
Stopp über die echten Kacheln und Chips wählen, „Rot starten“ → Rot und Wiedergabe am Kapitelanfang in Stufe 1
(laufende Folge angehalten, Pill nicht mehr die Folge vom Abend), andere Folge im Rot abgewiesen, Hinweis, Stopp
mit Ausblenden (Mixer-Werte `[88, 84, 80, 76, 72, 69, 0]`, danach still), Play danach abgewiesen, letzte Wahl
vorausgewählt, „Start zurücknehmen“, „Heute aus“ und „Aufstehlicht aus“ pausieren sofort, nachgestellter Neustart
bei noch spielender Quelle (still, Quelle angehalten), Rot nach Plan mit gespeicherter Wahl ohne Hörbuch, „Ohne
Hörbuch“ sofort nur Rot (letzte Hörbuch-Wahl bleibt), Aufstehzeit blendet aus (Hörbuchende), Eltern-App ändert Liste
und Wahl bei offener Seite, leere Liste („Mit Hörbuch …“ ausgegraut); dann die Eltern-App über dieselben Ereignisse wie der Server (PNGs `wl-34`–`wl-38`): „Jetzt starten“ mit
Hörbuch, während am Gerät „Gute Nacht“ offen ist → Seite zurück auf „Aufstehlicht“, Ton sofort, Rot erst nach dem
Schließen, zweiter Start bei laufendem Hörbuch übergangen, „Hörbuch jetzt stoppen“ → Stopp sofort gespeichert,
Ausblenden, Rot bleibt, Start während des Ausblendens übergangen, erneut starten nach beendeter Nacht und „Start
zurücknehmen“ → sofort pausiert, Start ohne Hörbuch → nur Rot; zum Schluss gibt erst eine angetippte Folge den Ausgang frei (94 %).
Danach Rot beenden durch Halten (PNGs `wl-40`–`wl-42`): 4,6 s gehalten noch Rot, 5 s → Morgen ausgesetzt und
gespeichert, Startseite, Loslassen tippt dort nichts an, „Wieder an“ → Rot, 1 s gehalten → Hinweis. Am Ende setzt er `sleep_episode`,
`sleep_stop`, `sleep_session` und die Liste zurück; ein zweiter Lauf im selben `CASSETTO_APP_DIR` beginnt gleich.
Ohne die Sync-Datei prüft er nur „kein Licht, keine Sperre“:

```sh
mkdir -p /tmp/wl-bl/panel_backlight@1 && printf '15\n' > /tmp/wl-bl/panel_backlight@1/brightness \
  && printf '31\n' > /tmp/wl-bl/panel_backlight@1/max_brightness && printf '0\n' > /tmp/wl-bl/panel_backlight@1/bl_power
touch /tmp/wl-sync
CASSETTO_BACKLIGHT_ROOT=/tmp/wl-bl CASSETTO_TIMESYNC_FILE=/tmp/wl-sync CASSETTO_APP_DIR=/tmp/cassetto-wl CASSETTO_SYSTEM=fake \
  CASSETTO_NO_WEB=1 CASSETTO_DEMO=wakelight CASSETTO_SNAPSHOT_DIR=/tmp/cassetto-wl-snaps cargo run -p cassetto-core --release
```

### Sockellicht

Indirektes Licht im neuen Gehäuse: 22 × SK9822 hinten im Lichtsockel, zu sehen ist nur der Schein. Was wann
leuchtet, steht in `cassetto-core/src/light.rs`, der Streifen in `src/strip.rs`, die Einstellungen in
`cassetto-library/src/light.rs`.

| Lage | Licht (Stufe „Mittel“) |
|---|---|
| Rot, Einschlafhörbuch läuft | Orange, 10 %; wird mit dem Ton dunkler |
| Rot nach dem Einschlafhörbuch | aus bis zum Übergang (auch nach einem Neustart in der Nacht) |
| Rot ohne Hörbuch | Rot, 10 % |
| Übergang | Rot blendet zu Grün, im Takt des Displays |
| Grün | Grün atmet, 40 %, 6 s je Atemzug |
| Einschalten (3 s), „Jetzt aktualisieren“ | violetter Lichtpunkt läuft; nicht bei Rot oder Grün, nicht wenn nur die App neu startet |
| sonst | eigenes Licht aus der Eltern-App oder aus |

**Eltern-App** (Tab „Gerät“, Karte „Sockellicht“, nur mit eingebautem Streifen): „Leuchtet von selbst“ mit
Dunkel/Mittel/Hell (nachts 5/10/20 %, morgens 20/40/80 %) und „Eigenes Licht“ mit Bewegung (Ruhig, Puls,
Farbwechsel, Lauflicht, Regenbogen), Farben, Helligkeit und Sekunden je Durchgang. Solange „Leuchtet von selbst“
an ist, gehen Rot und Grün vor. Beide aus = Licht ganz aus.

**Nachts keine Überraschung:** Das eigene Licht geht von selbst nur aus, nie an. Beginnt Rot oder wurde der Cassetto
neu eingeschaltet (auch nach einem Stromausfall), stellt die App `light_on` auf 0, ebenso, wenn Rot vorzeitig
endet („Heute aus“, 5 s halten); ein Neustart nur der App ändert nichts. Direkt nach dem Einschalten ist die
Uhrzeit noch nicht sicher. Ob der Lichtpunkt grüßt, entscheidet dann die ungefähre Uhrzeit, auf die systemd die
Uhr beim Hochfahren stellt (am Gerät noch nicht geprüft).

Einstellungen: `light_auto` (1), `light_auto_level`
(1; 0–2), `light_on` (0), `light_effect` (`ruhig`; `puls`/`wechsel`/`lauf`/`regenbogen`), `light_colors`
(`#ffac5a`; bis zu 6, mit Komma), `light_level` (40; 5–100 %), `light_seconds` (6; 1–30).

**Einbauen:** SPI ist auf dem Pi ab Werk aus. Ohne `/dev/spidev0.0` zeigt und tut die App nichts. Mit
eingebautem Streifen einmal einschalten:

```sh
sudo raspi-config nonint do_spi 0 && sudo reboot
journalctl -u cassetto.service -b | grep SOCKELLICHT     # „/dev/spidev0.0 gefunden (höchstens 150 mA)“
```

**Feste Regeln:**

- **Strom:** Jedes Bild geht durch `strip::limit`, der ganze Streifen bleibt im Mittel unter 150 mA. Ist die
  gemessene Grundlast hoch (1,75–1,85 A, siehe Bauanleitung), `light_max_ma = 50` in `/etc/cassetto/cassetto.toml`; mehr
  als 150 gilt nie, und ist die Datei fehlerhaft, gelten 50. Die Werte sind gerechnet, am echten Streifen ist noch
  nichts gemessen.
- **Dunkel heißt gesendet:** Die LEDs halten ihre letzte Farbe. Die App schickt deshalb beim Ende (Neustart,
  Update, Herunterfahren) ein dunkles Bild und beim Start noch eins (nach einem Absturz).
- **Ein Programm steuert:** Solange es leuchtet, sperrt die App `/dev/spidev0.0`. Das Prüfprogramm
  `hardware/gehaeuse-v2/licht.py` (Bauanleitung; Branch `gehaeuse-v2`) meldet dann „wird schon von einem anderen
  Programm gesteuert“, umgekehrt steht es in der Eltern-App. Zum Prüfen beide Schalter in der Eltern-App
  ausschalten.
- **Kein Blinken:** Kein Durchgang ist kürzer als 1 s.

Ohne Streifen ausprobieren: `CASSETTO_LIGHT_DEV=<leere Datei>`, die App hängt dort jedes Bild an (98 Byte: 4 Null,
22 × Stufe/Blau/Grün/Rot, 6 Null). `RUST_LOG=info,cassetto_core::light=debug` zeigt jede Änderung.
Einschalten nachspielen: `CASSETTO_UPTIME_FILE` mit `25.0` als Inhalt, `CASSETTO_FAKE_CLOCK=…T02:00:00`, und die Datei aus
`CASSETTO_TIMESYNC_FILE` erst nach ein paar Sekunden anlegen.

### Nachtlicht

Leuchtende Kugel für die Steckdose, noch **nicht gebaut** (Konzept: [nachtlicht.html](nachtlicht.html)). Fertig sind
der Plan im Cassetto, die Karte in der Eltern-App, eine virtuelle Lampe und das [Programm für den
Funkchip](#firmware-des-nachtlichts), noch ohne Bluetooth. Auf dem Gerät ist alles aus, bis
`lamps = true` in `cassetto.toml` steht: Dann erst gibt es die Karte und die Pfade `/api/lamps…` und `/api/lamp/…`.

**Ausprobieren ohne Hardware:**

```sh
cargo run -p cassetto-lamp --example nachtlicht
```

Eltern-App auf http://localhost:8080 (auch vom Handy im selben WLAN), Lampe auf http://localhost:8090. Dort lassen
sich die Zeit vorstellen und raffen, WLAN und Strom abschalten und der Temperaturfühler stören. Alles liegt in
`/tmp/cassetto-probe`; ein anderer Ordner und andere Ports: `… -- <ordner> 8080 8090`. Gegen einen echten Cassetto (mit
`lamps = true`): `cargo run -p cassetto-lamp -- http://<adresse> /tmp/nachtlicht 8090`.

**Wer entscheidet was:** Der Cassetto rechnet aus Aufstehzeiten, Einstellungen der Lampe und „von Hand“ einen Plan
für 48 h (`cassetto-library/src/lamp.rs`, Regeln dort im Kopf). Die Lampe führt ihn allein aus, auch ohne WLAN und nach
einem Stromausfall, sobald sie die Uhrzeit wieder sicher kennt. Unsicher, abgelaufen, zu warm: dunkel. Sie fragt
laufend nach (`POST /api/lamp/sync`, der Cassetto wartet bis zu 25 s auf eine Änderung). „Heute aus“ und „Jetzt
starten“ am Gerät kommen so innerhalb von 2 s an, spätestens jede Stunde gibt es einen neuen Plan. Der Cassetto
speichert, was die Lampe bestätigt hat; daher die Texte „gespeichert“, „übertragen“, „bestätigt“ in der Eltern-App.

**Koppeln:** Der Code auf der Rückseite (16 Zeichen, 75 Bit Zufall, ein Prüfzeichen) geht nie über Funk. Der QR-Code
daneben enthält `http://cassetto.local/#lampe=<Code>` und wird mit der Kamera-App gescannt, denn eine Seite ohne HTTPS
darf die Kamera nicht benutzen. Lampe und Cassetto weisen sich damit gegenseitig aus und rechnen einen neuen
Schlüssel aus. Danach ist jede Nachricht unterschrieben (HMAC-SHA256), Antworten gelten nur für genau eine Frage.
Verschlüsselt ist nichts: Es sind Uhrzeiten und Farben. Nach „Entfernen“ bleibt die Lampe dunkel und atmet erst nach
dem nächsten Einstecken wieder weiß. Kennt der Cassetto den Schlüssel nicht mehr (neu aufgesetzt), versucht die Lampe es
von selbst wieder mit dem Code.

**Datenbank:** Die Tabelle `lamps` entsteht erst mit der ersten Lampe und ohne neue Schema-Nummer. So kann eine ältere
Version nach einem Rückfall die Bibliothek weiter schreiben. Der Schlüssel jeder Lampe liegt dort im Klartext.

| Anfrage | Zweck |
|---|---|
| `GET /api/lamps` | alle Lampen mit Einstellungen, `state` (`wartet`/`verbunden`/`getrennt`), `sync`, fertigen Texten und `problem` |
| `POST /api/lamps {code, name}` | hinzufügen; `added`: Nummer |
| `PATCH /api/lamps/{id}` | `name`, `follow`, `red`, `night`, `own`, `own_from`, `own_until`, `effect`, `colors`, `level`, `seconds` |
| `POST /api/lamps/{id}/switch {on}` | von Hand, bis zum nächsten Wechsel im Plan |
| `DELETE /api/lamps/{id}` | entfernen; die Lampe löscht Schlüssel und Plan, sobald sie sich meldet |
| `POST /api/lamp/hello` · `POST /api/lamp/sync` | nur für Lampen, ohne Token, mit Unterschrift |

### Firmware des Nachtlichts

`firmware/nachtlicht` ist das Programm für den XIAO ESP32-C6 (Rust ohne Betriebssystem, `esp-hal`). Was die Lampe zeigt
und fragt, kommt aus `cassetto-light`, genau wie bei der virtuellen Lampe. **Bisher lief es nur im Emulator, nie auf
einem echten Chip.** Bluetooth und Updates über den Cassetto fehlen noch.

**Bauen:** einmal `rustup target add riscv32imac-unknown-none-elf`, dann im Ordner `firmware/nachtlicht`:

```sh
cargo build --release                         # für den Chip
cargo build --release --no-default-features   # für den Emulator: Netzwerkkarte statt WLAN, erdachte Fühler
```

**Im Emulator prüfen** (rund 20 s, ohne Chip): `scripts/nachtlicht-emulator.sh`. Dazu gehören
[espflash](https://github.com/esp-rs/espflash) (geprüft mit 4.7.0) und [QEMU von
Espressif](https://github.com/espressif/qemu/releases) (`qemu-riscv32-softmmu`, geprüft mit
`esp-develop-9.2.2-20261109`); das übliche QEMU kennt den Chip nicht. Der Test koppelt, schaltet um, zieht mehrmals den
Stecker, kurz nachdem ein neuer Plan kam, und entfernt die Lampe wieder. Nicht nachgebildet sind WLAN, Antenne, LEDs,
Taste, Temperaturfühler, Zufall, der Wechsel zwischen Threads (das Licht läuft dort in einem Interrupt) und der Neustart
im Betrieb.

**Auf den Chip** (über USB-C, ohne Netzteil):

```sh
cargo run -p cassetto-lamp --bin nachtlicht-einrichten -- ~/nachtlicht   # im Hauptordner
cd firmware/nachtlicht
cargo build --release
espflash erase-flash --chip esp32c6           # nur beim ersten Mal
espflash write-bin --chip esp32c6 0xb000 ~/nachtlicht/fest.bin
espflash flash --chip esp32c6 --flash-size 4mb --partition-table partitions.csv --target-app-partition ota_0 \
  --monitor target/riscv32imac-unknown-none-elf/release/nachtlicht
```

`nachtlicht-einrichten` fragt nach dem WLAN (2,4 GHz) und schreibt `fest.bin` und `aufkleber.svg` für die Rückseite. In
beiden steht der Code, in `fest.bin` auch das WLAN-Passwort: nicht weitergeben. Ein zweiter Aufruf mit demselben Ordner
ändert nur das WLAN, Code und Adresse bleiben, der Aufkleber gilt weiter. Taste BOOT fünf Sekunden drücken: Schlüssel
und Plan sind weg, Code und WLAN bleiben.

**Speicher** (`partitions.csv`, 4 MB):

| Bereich | Größe | Inhalt |
|---|---|---|
| `fest` | 4 KB | Code, WLAN, Adresse des Cassetto. Schreibt nur der Rechner |
| `ota_0`, `ota_1` | je 2,03 MB | Programm und Platz für das nächste |
| `stand` | 64 KB | Schlüssel und Plan, reihum in 8 Plätzen mit Zähler und Prüfsumme |

Gemessen am 27.12.2026: Das Programm belegt 0,71 MB (35 %), mit Bluetooth und einem kleinen Probedienst wären es 1,16 MB
(57 %). Ein Bild zu rechnen dauert geschätzt 1 ms (Befehle im Emulator gezählt), alle 40 ms ist eins fällig.

**Sicherheit im Betrieb:** Nach dem Einschalten sind die LEDs dunkel, bis die Uhrzeit sicher ist (ungekoppelt atmen sie
weiß). Das Licht hat Vorrang vor dem Funk und einen eigenen Stack von 16 KB: Im Interrupt nähme es sich den der gerade
laufenden Aufgabe, und die des WLANs hat nur knapp 7 KB. Bleibt das Licht 8 s stehen oder der Funk 5 min, startet ein
Wächter den Chip neu, ebenso nach einem Absturz. Temperaturen misst dagegen der Ablauf mit dem kleinsten Vorrang, weil
sich Fühler und Funk eine Leitung im Chip teilen. Kommt 10 s lang keine, geht das Licht aus, nach 30 s bleibt es bis zum
nächsten Einstecken aus. Meldet sich der Cassetto trotz WLAN 15 min nicht, verbindet sich die Lampe neu. Im Protokoll
(USB) stehen nie Code, Schlüssel, WLAN-Name oder Passwort.

**Auf dem echten Chip noch zu prüfen:** Empfang mit der eingebauten Antenne, Verbindung über Tage (auch mit nächtlicher
WLAN-Pause), Suche nach `cassetto.local`, Farben und Ruhe der LEDs neben dem WLAN, beide Temperaturen gegen ein
Thermometer (auch bei schlafendem Funk), Taste, Neustart durch den Wächter und freier Arbeitsspeicher (steht nach jedem
Verbinden im Protokoll).

**Vor Updates über den Cassetto:** Der Startcode, den `espflash` mitbringt, kehrt nach einem Fehlstart nicht zum vorigen
Programm zurück (`CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE` ist aus). Dafür braucht es einen eigenen, mit ESP-IDF gebauten,
und der kommt nur über USB auf den Chip.

### Neues WLAN (Hotspot „Cassetto-Setup“)

1. „Neues Netz“: Der Cassetto sucht Netze (der WLAN-Chip kann im Hotspot-Betrieb nicht suchen) und startet den
   Hotspot **„Cassetto-Setup“** (WPA2, **12 Zeichen** aus Ziffern und Kleinbuchstaben ohne 0/o/1/l/i, neu je
   Einrichtung, groß auf dem Gerät plus QR-Code für die Handy-Kamera). Entscheidung: mit Passwort statt offen,
   damit Nachbarn während der 10 min nicht in die Einrichtung kommen; das Passwort steht nur auf dem Gerät, nie
   in der Web-API. Das Profil liegt nur im Speicher von NetworkManager (`AddConnectionUnsaved`), nie auf der
   Karte.
2. Das Handy öffnet die Einrichtungsseite von selbst (Captive Portal): dnsmasq des Hotspots löst jeden Namen auf
   `10.42.0.1` auf (Migration 0007), der Web-Server leitet jeden fremden Host und `/` auf
   `http://10.42.0.1/setup` um. Sonst im Browser `10.42.0.1` öffnen.
3. Netz wählen (oder „Anderes Netz“ für versteckte; was nicht in der Suchliste stand, wird als verstecktes Netz
   angelegt), Passwort, „Verbinden“. „Cassetto-Setup“ selbst ist als Ziel gesperrt. Die Seite antwortet sofort,
   dann endet der Hotspot (ein Funkteil), das neue Profil `cassetto-<ssid>` wird angelegt (erst nur im Speicher)
   und bis zu 3 × 45 s verbunden, 2,5 s Pause dazwischen. Ein verlorener Handshake sieht für NetworkManager aus
   wie ein falsches Passwort: Schluss erst nach der zweiten Ablehnung („Passwort falsch oder Verbindung
   abgebrochen“). Gründe des Geräts zählen erst ab dem eigenen Aktivierungsstart (kein alter Grund von vorher).
4. **Klappt es:** Profil wird gespeichert (`Save`), Toast „WLAN verbunden“. **Klappt es nicht:** Profil wieder
   gelöscht, bekannte Netze bleiben unberührt (sie werden nie geändert oder getrennt), Hotspot kommt mit
   demselben Passwort zurück, Gerät und Seite zeigen den Grund, erneut versuchen geht.
5. **Abbrechen, Zurück, ✕ (auf jeder Seite), Zeitlimit (10 min) oder Hotspot verschwunden (zwei Takte à 5 s):**
   Hotspot aus, zurück ins bekannte Netz. Beim Beenden stößt die App das bekannte Netz nur an (ohne zu warten),
   beim nächsten Start baut sie einen übrig gebliebenen Hotspot ab; als Sicherheitsnetz tut das auch
   `cassetto-wifi-guard.timer` (root, alle 2 min: Hotspot ohne laufende App oder derselbe Hotspot, gemessen je UUID,
   länger als 15 min; außerdem wlan0 länger als 5 min getrennt, während die App nicht läuft →
   `nmcli device connect wlan0`).

Die App trennt nie eine Verbindung, die sie selbst aktiviert hat, auch nicht nach Ablauf ihrer Wartezeit:
NetworkManager sperrt ein von Hand getrenntes Profil für das automatische Verbinden (das Heimnetz käme dann nicht
mehr von selbst zurück). Aufgeräumt wird nur, was die App angelegt hat, und zwar durch Löschen.

`GET /api/setup` und `POST /api/setup/connect` brauchen kein Token, antworten aber nur, solange der Hotspot läuft
(am Gerät gestartet), und nur Geräten aus dem Hotspot-Netz `10.42.0.0/24` (Adresse des Gegenübers); `POST` prüft
wie alle schreibenden Anfragen die Herkunft.

### WLAN-Wächter

Wissen aus der alten Mello (`wifi_keeper.py`): NetworkManager gibt nach einigen gescheiterten Versuchen auf (ein
Router, der nach einem Stromausfall langsam hochfährt, reicht). Der WLAN-Thread schaut alle 15 s nach; ist der
Cassetto länger als 20 s offline und es gibt gespeicherte Netze, lässt er NetworkManager das beste bekannte Netz
verbinden (`ActivateConnection` mit `/`, wie `nmcli device connect wlan0`), 3 Versuche je Runde, Runden alle 30 s.
Während der Einrichtung hält er still. Läuft NetworkManager beim Start nicht oder startet er neu, bindet sich der
WLAN-Thread alle 30 s neu an (und sucht das Gerät neu); ebenso der Bluetooth-Thread an BlueZ (Agent nach einem
Neustart von BlueZ neu angemeldet). Ein Panic in einem der beiden Threads startet dessen Schleife nach 5 s neu;
nach 5 Panics in 10 min bricht die App ab, und systemd startet sie neu. Energiesparen des WLAN-Chips ist aus (`wifi.powersave = 2`, Migration 0007,
wirkt ab der nächsten Verbindung).

### Bluetooth

BlueZ über D-Bus (`cassetto-system/src/bluez.rs`), Wissen aus der alten Mello (`bluetooth.py`): Suche nur über
klassisches Bluetooth (`Transport=bredr`, sonst findet der Pi 3 manche Kopfhörer nicht), vor dem Koppeln die
Suche anhalten, Kopplungs-Agent „NoInputNoOutput“ (bestätigt nur das Gerät, das der Cassetto gerade selbst koppelt), zweiter
Versuch nach 2 s, danach vertrauen und verbinden. Das zuletzt verbundene Gerät (`app/bluetooth-last`) wird
alle 5 s geprüft und wieder verbunden, nach Fehlschlag mit 30 s Pause (nach 10 Fehlschlägen 2 min). Von Hand
getrennt oder entfernt: kein automatisches Wiederverbinden. Bluetooth ist auf Raspberry Pi OS ab Werk per rfkill
gesperrt; Migration 0007 entsperrt es.

### Bluetooth-Ton (nächster Schritt)

Kopplung und Verbindung sind fertig, der **Ton bleibt aber auf dem Lautsprecher** (`audio::BT_AUDIO_ROUTING =
false`; die Bluetooth-Seite sagt das). Grund: Bluetooth braucht einen Audio-Server mit Bluetooth-Modul; bis Phase 4 gab es keinen. Für A2DP braucht es (wie in der alten Mello) **PipeWire + WirePlumber +
`libspa-0.2-bluetooth`** – und zwar als Dienst ohne Anmelde-Sitzung (der Benutzer `cassetto` hat keine): Lingering
für `cassetto` (`loginctl enable-linger cassetto`) oder ein systemweiter PipeWire-Dienst, `XDG_RUNTIME_DIR` in
`cassetto.service`, die WirePlumber-Regel der alten Mello (`pi/wireplumber/50-mello-speaker.conf`: WM8960 vor
Kopfhörerbuchse/HDMI), Soloist auf den PipeWire-Ausgang. Dann in `audio.rs`: `BT_AUDIO_ROUTING = true`, ein
PipeWire-Mixer (`wpctl set-volume @DEFAULT_AUDIO_SINK@`) für `Output::Bluetooth` und Standard-Senke umschalten
(alte Mello: `pactl set-default-sink`/`move-sink-input`, A2DP- statt HFP-Senke wählen; Pi-3-Eigenheit: verbunden
ohne A2DP → Bluetooth-Dienst neu starten und neu verbinden). Die Stufen je Ausgang sind schon da
(Lautsprecher 88/94/98 %, Bluetooth 20/40/65 %), `Volume::set_output` schaltet bereits beim Verbinden/Trennen.
Bewusst nicht in dieser Phase: ohne Kopfhörer nicht testbar, und ein Fehler im Audio-Stack machte den
Lautsprecher stumm. Seit Phase 5 läuft PipeWire + WirePlumber bereits für den Benutzer `soloist` (Migration 0008,
`monitor.bluez` dort aus); für Bluetooth-Ton fehlen `libspa-0.2-bluetooth`, BlueZ-Monitor an und das Umschalten
der Senke.

### Testen am Gerät

```sh
CASSETTO_SYSTEM=fake CASSETTO_DEMO=settings CASSETTO_SNAPSHOT_DIR=/tmp/p4 cargo run -p cassetto-core --release   # Mac
probe status | scan | bt-scan [s] | bt-scan-all [s] | hotspot [s]                               # Pi, Beispiel probe
```

`CASSETTO_DEMO=settings` hält das Logo per simulierter Berührung, geht alle Seiten durch (Zeilen
`P4TEST …`, PNGs `p4-*.png`), tippt „Neu starten“ nur einmal (im Test-Ablauf startet nie etwas neu). Den echten
Hotspot nur mit `CASSETTO_DEMO_HOTSPOT=1`. **Alles, was wlan0 vom Heimnetz trennt (Hotspot, anderes Netz), nur mit
Totmannschalter:** vorher `sudo systemd-run --on-active=150 --unit=cassetto-deadman-$RANDOM /usr/bin/nmcli connection
up netplan-wlan0-Wifi`, danach den Timer stoppen; die SSH-Sitzung ist während des Hotspots weg, Prüfungen also
vorher als eigenen Prozess starten (`setsid nohup …`). Port 80 für den Test-Build: `systemd-run` mit
`AmbientCapabilities=CAP_NET_BIND_SERVICE`.

## Spotify

Der Cassetto ist ein Spotify-Connect-Lautsprecher „Cassetto“ über **Spotify Soloist** (Spotifys eigener Connect-Client
ohne Oberfläche). Die App steuert ihn über seinen WebSocket (`ws://127.0.0.1:9090`,
`crates/cassetto-player/src/source/soloist.rs`); Suche und Import laufen über die Spotify Web-API
(`crates/cassetto-catalog/src/spotify.rs`).

**Was der Besitzer liefert** (Spotify Premium):

| Datei | Inhalt | Rechte |
|---|---|---|
| `/etc/cassetto/soloist-key` | Soloist-API-Schlüssel (developer.spotify.com/dashboard/soloist) | root:root 600 |
| `/etc/cassetto/spotify-client.toml` | `client_id`/`client_secret` einer Spotify-Entwickler-App (Suche/Import, wirkt ohne Neustart) | root:cassetto 640 |

Ablegen: `sudo install -m 600 -o root -g root soloist-key /etc/cassetto/` und
`sudo install -m 640 -o root -g cassetto spotify-client.toml /etc/cassetto/`, dann `sudo systemctl restart cassetto` (die
App leitet die Quelle beim Start ab; Soloist startet von selbst, sobald der Schlüssel liegt: `cassetto-soloist.path`).
Danach einmal **„Cassetto“ in der Spotify-App
wählen** (gleiches WLAN, Lautsprecher-Symbol): Soloist speichert die Anmeldung in seinem Datenordner. Bis dahin
zeigt der Player „Spotify nicht verbunden – wähle in der Spotify-App einmal „Cassetto““, die Eltern-App unter
„Gerät“ → Spotify „noch nicht verbunden“.

**Migration 0008** (läuft mit dem Update auf 0.5.0, mehrfach ausführbar):

1. Pakete `pipewire`, `wireplumber`, `avahi-utils` (ohne Empfehlungen; vorher `dpkg --configure -a`, falls nötig,
   Platzprüfung ≥ 300 MB, bis 10 min Warten auf die Paketsperre). Soloist spielt nur über PipeWire oder
   PulseAudio, nicht direkt über ALSA.
2. Benutzer **`soloist`** (System, Gruppe `audio` für seine PipeWire-Dienste). Heimat `/var/lib/cassetto/soloist/`
   gehört **root** (755); `soloist` schreibt nur in `bin/` (`soloist`, `soloist.prev`), `data/` (Anmeldung,
   Schlüssel; 700), `cache/` (700, höchstens 200 MB) und `state/` (755: `status.json`, `paired`, Marker, Lock,
   Download). Alles andere dort entfernt 0008 (auch `~/.config`: kein eigener Benutzer-Dienst, der über Lingering
   beim Booten startet). Entscheidung: eigener Benutzer statt `cassetto`, weil Soloist eine fremde Programmdatei mit
   Netzwerkdienst im Heimnetz ist; er sieht weder die Bibliothek der App noch `/etc/cassetto/*` (Schlüssel per
   `LoadCredential=`). Der Ordner wird vom Updater nicht gesichert oder zurückgespielt: Die Anmeldung übersteht
   jeden Rückfall.
3. PipeWire nur für `soloist`, root-eigen: `/etc/systemd/user/{pipewire,wireplumber,…}.d/50-cassetto.conf` mit
   `ConditionUser=soloist`, Units dort eingetragen (SSH-Sitzungen von `cassetto` bekommen keins), **Lingering** für
   `soloist`. WirePlumber-Regel `/etc/wireplumber/wireplumber.conf.d/50-cassetto.conf` (kopiert): alle Karten aus außer
   der WM8960 (`~wm8960` auf Name/Langname, passt auf `wm8960soundcard` und `wm8960-soundcard`), dort **ohne ACP**
   (`api.alsa.use-acp = false`: PipeWire öffnet nur das PCM-Gerät und fasst den ALSA-Mixer nie an; ACP würde auch
   mit „pro-audio“ Mixer-Pfade/Routen setzen), Aufnahme-Knoten aus, Software-Lautstärke fest 100 %, nichts wird
   gespeichert/wiederhergestellt. **Die Lautstärke regelt weiter die App** über `Speaker` (`audio.rs`).
4. `cassetto-soloist.service.d/50-cassetto-uid.conf` mit der UID von `soloist` (System-Units lösen `%U` nicht nach
   `User=` auf): nach `user@<uid>.service`, `InaccessiblePaths=` für `/run/user/<uid>/systemd` und `…/bus`.
5. `/etc/cassetto/soloist-key` → root:root 600.
6. Units **`cassetto-soloist.service`**, **`cassetto-soloist.path`** (startet den Dienst, sobald der Schlüssel liegt),
   **`cassetto-soloist-refresh.service`/`.timer`** nach `current/system/` verlinkt und eingetragen; `cassetto.service`
   zieht sie per `Wants=` mit hoch. 0008 lädt Soloist **nicht** (der Dienst lädt ihn beim ersten Start).

Die Quelle stellt 0008 nicht um: Die App leitet sie ab (siehe [Konfiguration](#konfiguration)). Mit Schlüssel und
Spotify-Zugang entfernt sie die Beispiel-Bibliothek beim Start selbst („Beispiel-Bibliothek entfernt“, siehe
unten), die Eltern-App sucht in Spotify. Nach einem Rückfall auf eine Version vor 0.5.0 gibt es kein `source`, also
ihre Standardquelle.

**Sandkasten** (`cassetto-soloist.service`, ebenso `cassetto-soloist-refresh.service`): `PrivateDevices=yes` (Ton nur
über den PipeWire-Socket; `/dev/snd` brauchen nur die PipeWire-Dienste von `soloist`), `ProtectSystem=strict` mit
`ReadWritePaths=` nur für die vier Ordner, `ProtectProc=invisible`, `ProtectClock`, `ProtectKernel*`,
`RestrictNamespaces`, `LockPersonality`, `NoNewPrivileges`, `CapabilityBoundingSet=` (leer),
`RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6 AF_NETLINK`, `SystemCallFilter=@system-service` (sonst EPERM).
Der Refresh-Dienst zusätzlich `ProtectHome=yes` (ohne `/run/user`); dort läuft auch das `--version` eines frisch
geladenen Builds. Downloads nur über HTTPS.

**Dienst** (`system/cassetto-soloist.sh`, Wissen aus `run-soloist.sh` der alten Mello): startet nur mit
Schlüssel (`ConditionFileNotEmpty`); wartet bis 90 s aufs Internet (Soloist meldet sich nur beim Start an); ohne
PipeWire-Socket nach 30 s Exit 1; übernimmt den Schlüssel per `soloist setup-api-key` (stdin, nie auf der
Befehlszeile; dessen Meldungen landen nicht im Journal); startet
`soloist --device-name Cassetto --data-dir … --cache-dir … --cache-size 200 --initial-volume 100 --ws 127.0.0.1:9090`;
prüft alle 30 s `soloist ctl status` (höchstens 10 s): abgemeldet, obwohl schon einmal gekoppelt
(`state/paired`) und online → neu starten (höchstens 5 ×, Pause dazwischen 1, 2, 4, 8 min). Exit 10 (Build
abgelaufen) → `soloist-refresh --force` (lädt höchstens alle 6 h wirklich); nur wenn danach ein neuer Build
liegt, weiter, sonst Exit 10. Endet Soloist nach ≥ 10 min Laufzeit, startet das Skript ihn selbst neu. Sonst
Neustart durch systemd: 10 s, dann in 8 Schritten wachsend bis 30 min (`RestartSteps=8`,
`RestartMaxDelaySec=30min`; z. B. falscher oder widerrufener Schlüssel). Nach einem Update (Umschalten oder
Rückfall) startet der Updater einen laufenden Soloist neu (`systemctl try-restart`), damit Skript und Unit der
aktiven Version gelten.

**Erneuerung:** Spotify-Builds laufen 90 Tage nach dem Bauen ab und dürfen nicht in die Release (Lizenz).
`cassetto-soloist-refresh.timer` (täglich zwischen 03:30 und 04:30, nachgeholt, nach `time-sync.target`) startet
`cassetto-updater soloist-refresh` als `soloist`: Bauzeit aus `soloist --version` (`… build 1795413686 …`), ab
**45 Tagen** neu laden (`soloist_release_arm64.tar.gz`), nur die Datei `soloist` entpacken, `--version` muss
laufen und darf nicht schon abgelaufen sein, die Bauzeit darf nicht in `state/bad-builds` stehen. Dann die alte
Datei als `bin/soloist.prev` behalten (harter Link) und die neue atomar einsetzen; `state/pending-build` und
`state/restart-needed` anlegen. Scheitert es, läuft der alte Build weiter (45 Tage Luft). Ergebnis in
`/var/lib/cassetto/soloist/state/status.json` (`ok` | `renewed` | `no-key` | `failed`), sichtbar in der Eltern-App
unter „Gerät“ → Spotify (Build-Alter, „läuft in N Tagen ab“, letzte Prüfung).

**Wechsel auf den neuen Build** (`cassetto-soloist.sh`): erst, wenn nichts spielt (kein PipeWire-Knoten „running“
laut `pw-dump`; unbekannt zählt als „spielt“). Danach **Probestart**: `ctl status` muss binnen 60 s antworten und
der Build darf nicht zweimal scheitern (scheitert schon `setup-api-key`, mit `soloist.prev` aber nicht: sofort);
sonst `soloist.prev` zurück, Bauzeit nach `state/bad-builds` (wird nie wieder automatisch eingesetzt; von Hand:
Zeile löschen).

**Von Hand:**

```sh
systemctl status cassetto-soloist                                     # läuft? (Log: journalctl -u cassetto-soloist)
sudo -u soloist /var/lib/cassetto/soloist/bin/soloist ctl status -w 127.0.0.1:9090   # logged in: yes/no
avahi-browse -rt _spotify-connect._tcp                            # Cassetto sichtbar (Name = Geräte-ID)
sudo systemctl start cassetto-soloist-refresh                         # jetzt prüfen/erneuern
sudo systemctl stop cassetto-soloist.path cassetto-soloist               # anhalten (ohne .path startet er sofort wieder)
cat /var/lib/cassetto/soloist/state/{status.json,pending-build,bad-builds}
```

**Bibliothek:** Mit `source = "soloist"` legt die App keine Beispiel-Bibliothek an. Eine vorhandene entfernt sie
beim Start selbst, wenn es sonst nichts gibt (ihre Folgen sind bei Spotify nicht abspielbar). Von Hand, z. B. wenn
schon eigene Figuren daneben stehen: `sudo systemctl stop cassetto && sudo -u cassetto /opt/cassetto/current/bin/cassetto-core
--reset-sample-library && sudo systemctl start cassetto` (entfernt nur Figuren der Beispiel-Bibliothek samt Folgen
und Hörstand). Die Beispiel-Cover bleiben liegen (`/var/lib/cassetto/app/covers/sample-*`, ca. 190 MB; löschen
schadet nicht).

**Am Gerät prüfen** (braucht den Besitzer, einmal „Cassetto“ gewählt): Folge starten (Zeit bis Ton), Weiterhören in
Kapitel > 12 (Vorspulen in Schüben), Pause/Weiter, Kapitel vor/zurück, Ende der Folge, Soloist-Neustart während
der Wiedergabe (Reconnect). Ohne Anmeldung: `CASSETTO_DEMO=spotify CASSETTO_SNAPSHOT_DIR=…` (Startseite, erste Figur,
Folge antippen → Hinweis, Zeilen `P5TEST …`).

Nicht übernommen aus der alten Mello: das direkte Abspielen einzelner Kapitel mit gelernter Reihenfolge
(`play_orders.py`) und das lückenlose Weiterspielen über Spotifys Warteschlange. Hier spielt immer das ganze
Album mit Album-Wiederholung; das Ende erkennt der Client selbst. Fällt beim echten Test Stille zwischen Kapiteln
auf (Hörbücher in 3-min-Teilen), ist das der nächste Schritt.

## Updates

Alles nach der Ersteinrichtung kommt per Update. Auf dem Gerät:

```
/opt/cassetto/releases/<version>/   bin/cassetto-core, bin/cassetto-updater, system/, migrations/, VERSION
/opt/cassetto/current  -> releases/<aktive Version>     (wird atomar umgeschaltet)
/opt/cassetto/previous -> releases/<Reserve>
/var/lib/cassetto/                  app/ (App-Daten), backup-<version>/app/, update-state.json,
                                 update-status.json, migrations-applied
/etc/cassetto/ (root, 0711)         cassetto.toml, updater.toml (644), spotify-client.toml (root:cassetto, 640),
                                 soloist-key und github-token (root, 600); Durchgang ohne Auflisten (Migration 0006)
/var/lib/cassetto/soloist/          Spotify Soloist (root 755; Benutzer soloist schreibt bin/, data/, cache/,
                                 state/; Migration 0008) – nicht gesichert, übersteht Rückfälle
/run/cassetto/healthy               Version, die gerade läuft (schreibt die App nach dem ersten Frame)
```

### Ablauf (`cassetto-updater check-and-apply`)

`cassetto-update.timer` startet `cassetto-update.service` (als root) jede Nacht zwischen 02:30 und 03:30, nach einer
Nacht ohne Strom beim nächsten Einschalten.

1. Lock, offenen Probestart erledigen.
2. Neueste Release im Kanal von GitHub holen (ohne Anmeldung; liegt ein Token in `/etc/cassetto/github-token`, benutzt der Updater es); nicht neuer als die aktive
   oder früher gescheitert → `up-to-date`. Netz nach dem Booten noch nicht da: 6 × 10 s warten.
3. `manifest.json` laden, minisign-Signatur prüfen (eingebauter Schlüssel `keys/cassetto-release.pub`), Tarball
   laden (Größenlimit, Timeouts), Signatur und sha256 prüfen. Ohne gültige Signatur passiert nichts weiter.
   Kanal `stable` nimmt nur Releases ohne Vorabversion – geprüft am signierten Manifest (`prerelease` und `-` in
   der Version), nicht nur an der Markierung auf GitHub.
4. Entpacken nach `releases/<v>.partial` (nur Dateien/Ordner, kein `..`), prüfen, `sync`, umbenennen.
5. Platz für die Datensicherung prüfen (eine alte Sicherung zählt nicht als frei: sie liegt neben der neuen, bis
   die fertig ist), App stoppen – scheitert das, Abbruch (`failed`), die App läuft weiter, gesichert wird nie im
   laufenden Betrieb –, App-Daten (`app/`, ohne große Medien, siehe unten) nach `backup-<alt>.partial/` kopieren,
   `sync`, umbenennen in `backup-<alt>/`.
6. Neue Migrationen ausführen (Nummer > zuletzt angewandte), nach jeder `sync`, dann vermerken. Scheitert eine:
   Update `failed`, kein Umschalten, alte App startet wieder.
7. `update-state.json` = Probestart, Symlinks umschalten, `daemon-reload`, App starten.
8. **Probestart:** gesund = `cassetto.service` aktiv (`READY=1` kommt erst nach dem ersten Frame) und
   `/run/cassetto/healthy` nennt die neue Version. Das muss die App nach höchstens 90 s erreichen und danach **60 s**
   halten, ohne dass `NRestarts` sich ändert (länger als `WatchdogSec=30`: ein Hänger oder später Absturz fällt
   auf). Vor „gesund“ ist ein Absturz erlaubt, ab dem zweiten gilt es als Absturzschleife; ganzer Probestart
   höchstens 180 s. Danach wird der **Update-Weg** geprüft: `releases/<neu>/bin/cassetto-updater --version` nennt die
   neue Version, und `cassetto-update.timer`, `cassetto-update.service`, `cassetto-boot-check.service`,
   `cassetto-trial.service` (ab 0.3.0 auch `cassetto-update.path`) sind geladen und nicht maskiert (eine leere Unit-Datei gilt als maskiert). Erst dann
   bestätigt: alte Version bleibt als Reserve, ältere Releases und Sicherungen werden gelöscht.
   **Nicht gesund** (eine der Bedingungen verletzt): Version sofort in `update-state.json` unter `failed`
   vermerken, Daten zurückspielen, `current` zurück, App starten, Status `rolled-back`. Eine Version in `failed`
   wird nicht wieder automatisch installiert (eine neuere schon) und nie bestätigt: Findet ein Lauf einen offenen
   Probestart, dessen Version in `failed` steht (Rückfall unterbrochen), setzt er den Rückfall fort, statt neu zu
   bewerten. Scheitert das Zurückspielen der Daten, bleibt der Probestart offen (Status `failed`) und der nächste
   Lauf oder `boot-check` versucht es erneut. Reicht der Platz für die Kopie der Sicherung nicht, fällt der
   Updater ohne Datenrestore zurück (Daten der neuen Version bleiben, steht im Status). **Fehlt die Reserve**
   (`releases/<alt>`), gibt es nichts zum Zurückfallen: Der Probestart wird geschlossen (Status `failed`,
   Version in `failed`, `previous` wie vor dem Probestart), die neue Version bleibt aktiv, eine neuere Release
   kann sie später ersetzen.
9. **Stromausfall/Neustart im Probestart:** `cassetto-boot-check.service` läuft beim Booten vor der App. Findet es
   einen unbestätigten Probestart aus einem früheren Boot (oder älter als 5 min), rollt es zurück. Zeigt `current`
   gar nicht auf die Version des Probestarts (Strom weg zwischen Speichern und Umschalten), wird er ohne
   `failed`-Eintrag verworfen.
10. **Migration verlangt Neustart** (z. B. `config.txt`): Sie legt `$CASSETTO_REBOOT_MARKER` an. Der Updater schaltet
   um, merkt `reboot_pending` und startet neu. Nach dem Neustart beginnt `boot-check` den Probestart,
   `cassetto-trial.service` (nach `cassetto.service`) bewertet ihn wie in Schritt 7. Fällt der Strom auch in diesem
   Probestart aus, rollt der nächste `boot-check` zurück.

Die Units in `/etc/systemd/system/` sind Symlinks nach `/opt/cassetto/current/system/`: Sie wechseln mit der
Version und beim Rückfall mit zurück (Ausnahme: Hardware-Units, siehe „Migrationen“).

**`previous` nach einem Rückfall:** `current` zeigt wieder auf die Reserve; `previous` zeigt dann wieder dorthin,
wohin es vor dem Probestart gezeigt hat (`trial.previous_before`), also auf die letzte bestätigte Version vor
der aktiven. Gibt es die Release nicht mehr (oder ist sie die aktive), wird der `previous`-Link entfernt – er
zeigt nie auf dieselbe Version wie `current`.

**Datensicherung:** gesichert wird nur `/var/lib/cassetto/app/`, ohne die Unterordner in
`cassetto_common::paths::BACKUP_EXCLUDE` (`covers`, `media`, `cache`: große Medien, die sich neu laden lassen).
Beim Rückfall wird die Sicherung in `app.restore/` kopiert, die ausgenommenen Ordner wandern aus dem aktuellen
`app/` hinüber, `sync`, dann tauscht `renameat2(RENAME_EXCHANGE)` beide Ordner atomar. Kann das Dateisystem
das nicht (`EINVAL`/`ENOSYS`/`EOPNOTSUPP`; ext4 kann es), tauscht der Updater über drei `rename` mit dem
Hilfsnamen `.app.old` (jeweils mit fsync), was nach einem Stromausfall zu Ende geführt wird. Bevor
`app.restore/` gelöscht wird (am Anfang jedes Zurückspielens, nach einem Fehler, beim Aufräumen, am Anfang von
`check-and-apply`), wandern Medienordner, die dort liegen, zurück nach `app/`: Ein unterbrochenes oder
gescheitertes Zurückspielen verliert keine Medien.

**App bleibt nicht aus:** Stirbt der Updater, nachdem er die App gestoppt hat, startet `cassetto-update.service`
sie per `ExecStopPost=… cassetto-updater ensure-app` wieder (nur ohne offenen Probestart; immer Exit 0, Rückgriff
auf die Reserve wie bei den anderen Units). Ebenso am Anfang jedes `check-and-apply`. `boot-check` startet die
App nicht selbst: Beim Booten startet systemd `cassetto.service` ohnehin danach.

**Auf die Karte bringen:** ext4 schreibt neue Dateien erst nach bis zu ~30 s. Der Updater ruft `sync` nach dem
Entpacken, nach der Sicherung, nach jeder Migration und nach dem Zurückspielen – jeweils bevor ein Symlink, ein
Vermerk oder `update-state.json` sich darauf verlässt.

**Exit-Codes und Rückgriff auf die Reserve:** `0` ok/aktuell/kein Internet/nichts zu tun, `1` Update gescheitert
oder zurückgenommen, `2` Start- oder Konfigurationsfehler (Aufruf, `updater.toml`, Schlüssel), `101` Panic.
`cassetto-update.service`, `cassetto-boot-check.service` und `cassetto-trial.service` nehmen den Updater aus
`/opt/cassetto/previous` nur bei `2`, `101` oder ≥ `126` (nicht ausführbar, fehlt, Signal), nicht bei `1`.
Unbekannte Schlüssel in `updater.toml` sind kein Fehler, sie werden nur geloggt.

### Kanäle und Konfiguration

`/etc/cassetto/updater.toml`:

```toml
channel = "stable"          # stable: nur Releases ohne "-" (auch im signierten Manifest); beta: auch Vorabversionen
repo = "neobarthold/cassetto"
# source = "file:///home/cassetto/releases"   # nur zum Testen: Ordner mit v<version>/<Assets>
```

### Status

`/var/lib/cassetto/update-status.json` nach jedem Lauf (später liest die Eltern-App sie):

```json
{ "time": 1795390616, "result": "ok", "message": "0.1.4 installiert und gestartet (vorher 0.1.1)",
  "current": "0.1.4", "last_ok": 1795390616 }
```

`result`: `ok` | `up-to-date` | `no-internet` | `failed` | `rolled-back`; `last_ok` = letzter Lauf mit `ok`
oder `up-to-date`. Ohne RTC kann `time` nach einem Stromausfall kurz zurückspringen (der Pi hat keine Uhr).

### Von Hand

```sh
sudo systemctl start cassetto-update            # jetzt prüfen und installieren (wartet bis zum Ende)
journalctl -u cassetto-update -u cassetto-boot-check -u cassetto-trial   # Log
/opt/cassetto/current/bin/cassetto-updater status  # Status-Datei
systemctl list-timers cassetto-update.timer     # nächster Lauf
```

**Von Hand zurück auf die Reserve** (z. B. wenn eine bestätigte Version später Probleme macht):

```sh
sudo systemctl stop cassetto
sudo ln -sfn releases/<reserve> /opt/cassetto/.current.new && sudo mv -T /opt/cassetto/.current.new /opt/cassetto/current
sudo systemctl daemon-reload && sudo systemctl start cassetto
```

Die Version, von der man weggeht, danach in `update-state.json` unter `failed` eintragen, sonst installiert der
nächste Lauf sie wieder.

### Migrationen

`migrations/NNNN-name.sh` (4 Ziffern, a–z/0–9/-), laufen mit bash als root, aufsteigend, jede nur einmal
(`/var/lib/cassetto/migrations-applied`). Sie müssen mehrfach ausführbar sein und mit alten Versionen
zusammenpassen (beim Rückfall werden sie nicht zurückgenommen). Umgebung: `CASSETTO_RELEASE_DIR`, `CASSETTO_VERSION`,
`CASSETTO_REBOOT_MARKER`. Sie laufen bei gestoppter App, nach der Datensicherung und vor dem Umschalten.

Regeln:

- **Migrationen ändern nur das System, nie App-Daten** (`/var/lib/cassetto/app/`, deshalb gibt es kein
  `CASSETTO_DATA_DIR` mehr). App-Daten stellt die App beim Start selbst um und schreibt dabei eine
  Schema-Version mit, damit eine ältere Version (nach einem Rückfall) neuere Daten erkennt und nicht
  kaputtschreibt. Beim Rückfall spielt der Updater ohnehin die Sicherung von vor dem Update zurück.
- **Am Ende `sync`** (der Updater macht es danach auch noch einmal, bevor er die Migration vermerkt).
- **Veröffentlichte Migrationen nie mehr ändern:** Ist eine Release mit einer Migration erschienen, bleibt die
  Datei, wie sie ist (Geräte haben sie schon angewandt und führen sie nicht noch einmal aus). Korrekturen
  kommen als neue Migration mit der nächsten Nummer.
- **Dateien auf `/boot/firmware` (vfat) nie an Ort und Stelle ändern:** neue Fassung als `.new` schreiben,
  `sync`, umbenennen, `sync` (wie 0002/0003).
- **Hardware-Units werden kopiert, nicht verlinkt:** Units (und ihre Skripte), die eine Hardware-Migration
  braucht (Overlay in `config.txt`, Treiber), kopiert die Migration nach `/etc/systemd/system/` bzw.
  `/usr/local/lib/cassetto/`. Die Hardware-Änderung bleibt nach einem Rückfall auf eine ältere Version bestehen,
  also müssen auch die Units bleiben, auch wenn die ältere Release sie nicht kennt. Ändert eine spätere Release
  sie, kopiert eine neue Migration sie erneut. Units, die nur zur App gehören, bleiben Symlinks nach `current`.
- **Ausnahme: WLAN-Wächter (0007) wird ebenfalls kopiert**, obwohl er keine Hardware-Migration ist:
  `cassetto-wifi-guard.timer`/`.service` und das Skript sind ein Sicherheitsnetz für den Fall, dass die App
  ausfällt. Nach einem Rückfall auf eine ältere Version (oder einem kaputten `current`) müssen sie weiter
  wirken, um einen zurückgelassenen Hotspot abzubauen bzw. das bekannte WLAN zu verbinden; ohne Hotspot tun
  sie nichts.

Bisher:

| Nr. | Was |
|---|---|
| 0001 | Gruppen, `/var/lib/cassetto/app`, udev-Regeln (Touch-Drehung, `/dev/tty0` für die App), Units verlinken und aktivieren, `getty@tty1` maskieren |
| 0002 | Ruhiger Start: `quiet loglevel=3 vt.global_cursor_default=0 consoleblank=0 logo.nologo` in `cmdline.txt` ergänzen, `disable_splash=1` (Neustart) |
| 0003 | WM8960: `dtoverlay=wm8960-soundcard` (Neustart), `cassetto-audio.service` (Mixer bei jedem Start: Output Mixer PCM an, Playback 0 dB, Speaker 94 %), `cassetto-touch-fix.service` (Goodix-Touch nachträglich anbinden, wenn die erste Erkennung am WM8960 scheitert); beide Units kopiert, Skripte in `/usr/local/lib/cassetto/` |
| 0004 | Display-Schlaf: udev-Regel `99-cassetto-backlight.rules` (Gruppe `video` darf `bl_power` und `brightness` schreiben), sofort angewandt |
| 0005 | Eltern-App: `cassetto-update.path` nach `current/system/` verlinken und in `paths.target.wants/` eintragen („Jetzt aktualisieren“); `cassetto.service` zieht sie per `Wants=` sofort mit hoch |
| 0006 | Rechte unter `/etc/cassetto`: Ordner 0711 (die App liest ihre Dateien, kann aber nicht auflisten), `cassetto.toml`/`updater.toml`/`updater-test.pub` 644, `spotify-client.toml`/`soloist-key` root:cassetto 640 (`soloist-key` ab 0008 root 600), `github-token` root 600 (bis 0.2.0 war der Ordner 0700 und die App lief still mit Standardwerten) |
| 0007 | Phase 4: polkit-Regel `50-cassetto.rules` (cassetto darf genau `network-control`, `settings.modify.system`, `wifi.scan`, `wifi.share.protected` von NetworkManager und neu starten; polkitd wird bei Bedarf nach `apt-get update` nachinstalliert), `99-cassetto-wifi-powersave.conf` (Energiesparen aus, ab nächster Verbindung), dnsmasq-Regel des Hotspots (Captive Portal), Bluetooth per rfkill entsperren, `cassetto-wifi-guard.timer` (Hotspot nicht zurücklassen); alles kopiert, bestehende WLAN-Profile unberührt |
| 0008 | Phase 5: Spotify Soloist – Pakete `pipewire`/`wireplumber`/`avahi-utils`, Benutzer `soloist` (Heimat `/var/lib/cassetto/soloist` gehört root, schreibbar nur `bin/data/cache/state`), PipeWire nur für ihn (root-eigen mit `ConditionUser=soloist`, Lingering, WirePlumber-Regel ohne ACP kopiert), UID-Drop-in, `soloist-key` root 600, `cassetto-soloist.{service,path}` und `cassetto-soloist-refresh.{service,timer}` verlinkt; lädt Soloist nicht und schreibt keine `cassetto.toml` (siehe [Spotify](#spotify)) |
| 0009 | „Herunterfahren“ in der Eltern-App: `50-cassetto.rules` neu kopieren (cassetto darf zusätzlich `org.freedesktop.login1.power-off*`) |
| 0010 | Sockellicht: `cassetto` in die Gruppe `spi`; schaltet SPI nicht ein (siehe [Sockellicht](#sockellicht)) |
| 0011 | Mono als Standard: `cassetto-audio.sh` neu kopieren (`DAC Mono Mix` = Mono, weil nur eine Box ins Originalgehäuse passt) und sofort anwenden |

Neue Units in einer späteren Release: in einer Migration nach `/opt/cassetto/current/system/` verlinken und in
`*.wants/` eintragen (wie 0001), nicht per `systemctl enable` (der Symlink zeigt beim Ausführen noch auf die
alte Version).

### Testen ohne GitHub

Test-Build mit eigenem Schlüssel und lokaler Quelle (der Release-Build kennt nur `keys/cassetto-release.pub`):

```sh
brew install minisign zstd                                                    # einmalig
minisign -G -W -p target/test-keys/test.pub -s target/test-keys/test.key     # einmalig
CASSETTO_VERSION=0.1.1 scripts/pi-build.sh --features cassetto-updater/test-keys    # Test-Updater
#   Rückfall-Tests (zusätzlich zu cassetto-updater/test-keys):
#     cassetto-core/test-crash            App beendet sich vor dem ersten Frame
#     cassetto-core/test-crash-late       App stürzt 20 s nach dem ersten Frame ab
#     cassetto-updater/test-broken-version  `cassetto-updater --version` scheitert (Update-Weg kaputt)
scripts/make-release.sh --version 0.1.1 --key target/test-keys/test.key --out target/test-releases
rsync -a target/test-releases/ cassetto@cassetto.local:releases/
# auf dem Pi: Test-Schlüssel und Quelle eintragen, dann wie gewohnt
sudo install -m 644 test.pub /etc/cassetto/updater-test.pub
echo 'source = "file:///home/cassetto/releases"' | sudo tee -a /etc/cassetto/updater.toml
sudo systemctl start cassetto-update
```

Der Test-Updater nimmt `/etc/cassetto/updater-test.pub` (oder `--pubkey`/`CASSETTO_UPDATER_PUBKEY`) nur, wenn die Datei
da ist; sonst prüft er wie der Release-Build mit dem eingebauten Schlüssel.

## Gerät neu einrichten

Raspberry Pi OS Lite 64-bit (Trixie) mit Benutzer `cassetto`, SSH, WLAN (Raspberry Pi Imager). Dann vom Mac:

```sh
scp -r scripts keys cassetto@<ip>:cassetto-install/
ssh -t cassetto@<ip> 'sudo cassetto-install/scripts/install.sh --latest'
```

`install.sh` installiert fehlende Pakete (minisign, zstd, …), legt Benutzer/Gruppen, `/opt/cassetto`,
`/var/lib/cassetto`, `/etc/cassetto` (0711, Token und Soloist-Schlüssel 600, Spotify-Zugang root:cassetto 640) und `updater.toml` (644) an, lädt die neueste Release des Kanals, prüft
Signaturen und sha256 mit `keys/cassetto-release.pub`, richtet sie mit `cassetto-updater install` ein (alle
Migrationen) und startet neu. Danach startet die App von selbst. Mit einer Release aus einem Ordner statt
GitHub: `--from <ordner>` (mit `manifest.json`, Tarball, `.minisig`). Weitere Optionen im Kopf von
`scripts/install.sh` (`--channel beta`, `--no-reboot`, `--force`, Test: `--test-pubkey`, `--source`).

Ist die Version schon aktiv, tut `install.sh` nichts (Exit 0, Token und `updater.toml` bleiben unverändert);
`--force` richtet sie trotzdem neu ein (Release-Ordner wird atomar getauscht). Läuft gerade ein Update, wartet
`cassetto-updater install` darauf (höchstens 10 min, sonst Exit 1).

## Release erstellen

Ein Tag `v<semver>` auf `main` baut und veröffentlicht die Release (`.github/workflows/release.yml`):

```sh
git tag v0.1.1 && git push origin v0.1.1          # stable
git tag v0.2.0-beta.1 && git push origin v0.2.0-beta.1   # mit "-": Vorabversion, nur Kanal beta
```

Der Workflow baut `cassetto-core` und `cassetto-updater` für aarch64 mit `CASSETTO_VERSION` aus dem Tag, packt
`cassetto-<v>-aarch64.tar.zst` samt Lizenztexten (`licenses/`, siehe `scripts/lizenzen.py`), schreibt `manifest.json` (Version, sha256, Größe, `min_updater_version`, Kanal) und
signiert beides mit minisign (Secret `CASSETTO_SIGNING_KEY`, privater Schlüssel ohne Passwort; Gegenprobe mit
`keys/cassetto-release.pub`). Die Version in den `Cargo.toml` muss dafür nicht angepasst werden.

Build-Weg: Standard ist der native arm64-Runner `ubuntu-24.04-arm` (glibc 2.39 ≤ 2.41 auf dem Gerät).
Steht der nicht zur Verfügung (Job bleibt „Queued“), Repo-Variable
`CASSETTO_BUILDER=zigbuild` setzen (Settings → Secrets and variables → Actions → Variables) und den Workflow
von Hand mit dem Tag starten: Dann baut `ubuntu-24.04` (x86) mit cargo-zigbuild gegen einen
Debian-trixie-arm64-Sysroot (`scripts/ci-sysroot.sh`). Der Release-Job prüft, dass keine glibc über 2.41
verlangt wird.

