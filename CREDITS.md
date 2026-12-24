# Credits

## Emiel Janson · Mello

Dieses Projekt baut stark auf **[Mello](https://github.com/emieljanson/mello)** von **[Emiel Janson](https://github.com/emieljanson)** auf. Danke, Emiel, dass du Mello gebaut, erklärt und offen geteilt hast.

| Von Emiel | Was hier daraus wurde |
|---|---|
| Die Idee: ein Spotify-Lautsprecher für Kinder ohne Ablenkung, große Cover, wenige Knöpfe | Grundlage des ganzen Geräts |
| Die Bauteile: Raspberry Pi 3B, Touch Display 2 (5"), WM8960 Audio HAT | unverändert übernommen |
| Das [Gehäuse](https://makerworld.com/en/models/2692843-distraction-free-spotify-player-for-kids) | Die erste Anleitung nutzt es unverändert. Das neue Gehäuse ist davon abgeleitet: schräges Display, Lautsprecher und Gitter folgen dem Original, neu sind Tiefe, Bodendeckel, Akku, Magnetanschluss und Lichtsockel. |
| Umgang mit Spotify Soloist (`mello/api/soloist.py`, `run-soloist.sh`) | `crates/cassetto-player/src/source/soloist.rs`, `system/cassetto-soloist.sh` |
| WLAN-Wächter und Einrichtung per Hotspot (`wifi_keeper.py`, `setup_menu.py`, `wifi-watchdog.sh`) | `crates/cassetto-system/src/keeper.rs`, `wifictl.rs`, `system/cassetto-wifi-guard.sh` |
| Bluetooth (`bluetooth.py`) | `crates/cassetto-system/src/bt.rs` |
| Lautstärkestufen, automatische Pause, Weiterhören, Display-Schlaf | `crates/cassetto-library/src/settings.rs`, `crates/cassetto-core/src/audio.rs`, `power.rs` |

Die Software hier ist in Rust und Slint neu geschrieben. Sie übernimmt Verhalten, Werte und Erfahrungen aus Emiels Python-Programm. Dafür gilt dessen [MIT-Lizenz](LICENSES/MIT-mello-emieljanson.txt), Copyright (c) 2025 Emiel Janson. Das Gehäuse steht laut Originaldatei unter CC BY-NC-SA, die abgeleiteten Gehäuse und Anleitungen deshalb auch.

Dieses Projekt ist unabhängig. Emiel hat es weder geprüft noch in Auftrag gegeben, und Fehler darin gehen nicht auf Emiel zurück. Wer ein fertiges Gerät möchte, findet Emiels eigenes Vorhaben unter [mello.kids](https://mello.kids/).

## Weitere Grundlagen

- [Slint](https://slint.dev) für die Oberfläche, GPL-3.0
- [femtovg](https://github.com/femtovg/femtovg) mit kleinem Patch in `vendor/femtovg`, MIT oder Apache-2.0
- [three.js](https://threejs.org) in den Anleitungen, MIT
- [build123d](https://github.com/gumyr/build123d) für die Gehäuse
- Schriften [Nunito](https://github.com/googlefonts/nunito) und [Inter](https://github.com/rsms/inter), SIL Open Font License 1.1
- Schriftzug im Logo gezeichnet nach [Shrikhand](https://github.com/jonpinhorn/shrikhand) von Jonny Pinhorn, SIL Open Font License 1.1
- Alle Bibliotheken der Programme mit Lizenztext: `licenses/THIRD-PARTY-LICENSES.txt` in jeder Release, erzeugt von `scripts/lizenzen.py`
