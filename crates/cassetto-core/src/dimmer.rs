//! Beleuchtung gedimmt halten und sicher zurückstellen – gemeinsam für das
//! Lichtlabor (`lightlab.rs`) und das Aufstehlicht (`wakelight.rs`).
//!
//! Beim Beginn wird die bisherige Stufe gemerkt und zusätzlich in
//! `<App-Daten>/backlight-restore` geschrieben; beim Ende (jeder Weg)
//! zurückgeschrieben und die Datei gelöscht. Findet der nächste Start die
//! Datei (Absturz, Neustart mit Licht), schreibt er den Wert zurück
//! ([`restore_on_start`]). Gedimmt wird nur, wenn das Zurückschreiben
//! gesichert ist (Stufe lesbar und Datei geschrieben). Höchstens einer dimmt
//! zur Zeit (das Lichtlabor liegt in den Einstellungen, das Aufstehlicht
//! endet, bevor sie öffnen).

use std::path::{Path, PathBuf};

use crate::power::Backlight;

/// Dateiname der gemerkten Beleuchtungsstufe im App-Daten-Ordner
pub const RESTORE_FILE: &str = "backlight-restore";

/// Bezug, wenn das Gerät keine höchste Stufe meldet (Touch Display 2)
const LEVEL_REF: u32 = cassetto_library::settings::WAKE_LEVEL_REF;

/// Wert, den das Ende zurückschreibt: 0 (Display war aus) nie, dann
/// `max_brightness`.
pub fn restore_value(saved: u32, max: Option<u32>) -> u32 {
    if saved == 0 {
        max.unwrap_or(LEVEL_REF)
    } else {
        saved
    }
}

/// Stufe in die Wiederherstellungs-Datei schreiben.
pub fn save_restore(file: &Path, level: u32) -> std::io::Result<()> {
    std::fs::write(file, format!("{level}\n"))
}

/// Wiederherstellungs-Datei lesen (ohne Löschen). `None`: keine Datei oder
/// unlesbar.
pub fn read_restore(file: &Path) -> Option<u32> {
    std::fs::read_to_string(file).ok()?.trim().parse().ok()
}

/// Wiederherstellungs-Datei löschen (fehlt sie: nichts).
pub fn remove_restore(file: &Path) {
    if let Err(e) = std::fs::remove_file(file)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        log::warn!("{}: {e}", file.display());
    }
}

/// App-Start und Programmende: Liegt noch eine gemerkte Stufe (Absturz oder
/// Neustart mit gedimmter Beleuchtung), zurückschreiben. Gelöscht wird die
/// Datei erst, wenn das Zurückschreiben geklappt hat (oder sie unlesbar ist);
/// ohne Beleuchtung bleibt sie für den nächsten Start liegen.
pub fn restore_on_start(b: Option<&mut Backlight>, file: &Path, when: &str) {
    if !file.exists() {
        return;
    }
    let Some(v) = read_restore(file) else {
        log::warn!("BELEUCHTUNG {} unlesbar, gelöscht", file.display());
        remove_restore(file);
        return;
    };
    let Some(b) = b else {
        log::warn!(
            "BELEUCHTUNG {} bleibt liegen (Beleuchtung nicht gefunden)",
            file.display()
        );
        return;
    };
    let v = restore_value(v, b.max_level());
    match b.set_level(v) {
        Ok(()) => {
            log::info!(
                "BELEUCHTUNG aus {} zurück auf {v} ({when}): {}",
                file.display(),
                b.describe()
            );
            remove_restore(file);
        }
        Err(e) => log::error!("BELEUCHTUNG nicht zurückgesetzt ({when}): {e}"),
    }
}

/// `<App-Daten>/backlight-restore`. Gelesen wird sie immer (auch wenn der
/// Ordner gerade nicht beschreibbar ist); lässt sie sich beim Beginn nicht
/// schreiben, wird nicht gedimmt.
pub fn restore_file(app_dir: &Path) -> PathBuf {
    app_dir.join(RESTORE_FILE)
}

/// Wohin die gemerkte Stufe beim Ende geht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum After {
    /// Display bleibt an (Bedienung)
    On,
    /// Display schläft danach: Beleuchtung aus, Stufe gilt beim Wecken
    Sleep,
}

/// Wer gerade dimmt und was zurückgeschrieben wird.
#[derive(Debug, Default)]
pub struct Dimmer {
    /// wer dimmt (Log-Präfix: „LICHTLABOR“, „AUFSTEHLICHT“); `None` = keiner
    owner: Option<&'static str>,
    /// Stufe vor dem Beginn (zurückschreiben beim Ende); `None`: nicht
    /// gesichert, es wird nicht gedimmt
    saved: Option<u32>,
    /// zuletzt geschriebene Stufe (nur Änderungen schreiben)
    written: Option<u32>,
    /// Schreibvorgänge in sysfs seit dem Start (Test-Abläufe)
    pub writes: u32,
}

impl Dimmer {
    pub fn active(&self) -> bool {
        self.owner.is_some()
    }

    /// Darf gedimmt werden (Zurückschreiben gesichert)?
    pub fn controllable(&self) -> bool {
        self.active() && self.saved.is_some()
    }

    /// Dimmen beginnen: bisherige Stufe merken und in `file` sichern.
    /// `Ok`: gesichert, [`Dimmer::set`] wirkt. Schon aktiv (anderer
    /// Besitzer): übernimmt den gemerkten Wert.
    pub fn begin(
        &mut self,
        owner: &'static str,
        b: Option<&Backlight>,
        file: Option<&Path>,
    ) -> Result<(), String> {
        if self.active() {
            self.owner = Some(owner);
            return if self.saved.is_some() {
                Ok(())
            } else {
                Err("nicht gesichert".into())
            };
        }
        self.owner = Some(owner);
        self.written = None;
        let Some(b) = b else {
            self.saved = None;
            return Err("Beleuchtung hier nicht steuerbar".into());
        };
        // Liegt noch eine Datei (Zurückschreiben beim Start gescheitert),
        // gilt ihr Wert: Die jetzige Stufe kann noch die gedimmte aus dem
        // Absturz sein
        let left = file.and_then(read_restore);
        self.saved = left.or_else(|| b.normal_level());
        let secured = match (self.saved, file) {
            (Some(_), Some(_)) if left.is_some() => Ok(()),
            (Some(v), Some(f)) => save_restore(f, v).map_err(|e| format!("{}: {e}", f.display())),
            (None, _) => Err("Stufe unlesbar".into()),
            (_, None) => Err("keine Wiederherstellungs-Datei".into()),
        };
        match &secured {
            Ok(()) => log::info!(
                "{owner} Beleuchtung vorher {} ({})",
                self.saved.map_or("?".into(), |v| v.to_string()),
                b.describe()
            ),
            Err(e) => {
                self.saved = None;
                log::warn!("{owner} Beleuchtung bleibt unverändert: {e}");
            }
        }
        secured
    }

    /// Stufe setzen (nie 0), nur bei Änderung der Zahl und nur gesichert.
    /// `wake`: Beleuchtung dabei einschalten (aus dem Display-Schlaf, ohne
    /// Aufblitzen in der alten Stufe). Nicht gesichert: nichts, auch kein
    /// Einschalten (sonst leuchtete es in der alten, vollen Stufe; das
    /// Aufstehlicht bleibt dann dunkel).
    pub fn set(&mut self, b: Option<&mut Backlight>, level: u32, wake: bool) -> bool {
        let level = level.max(1);
        let Some(b) = b else { return false };
        if !self.controllable() || (self.written == Some(level) && !wake) {
            return false;
        }
        let r = if wake {
            b.on_at_level(level)
        } else {
            b.set_level(level)
        };
        match r {
            Ok(()) => {
                self.written = Some(level);
                self.writes += 1;
                log::debug!("{} Beleuchtung {level}", self.owner.unwrap_or("?"));
                true
            }
            Err(e) => {
                log::warn!(
                    "{} Beleuchtung {level} nicht gesetzt: {e}",
                    self.owner.unwrap_or("?")
                );
                false
            }
        }
    }

    /// Dimmen beenden: Stufe zurück (bzw. für den Schlaf vormerken), Datei
    /// löschen, wenn das geklappt hat. Ohne aktives Dimmen nichts. `true`:
    /// zurückgeschrieben.
    pub fn end(
        &mut self,
        b: Option<&mut Backlight>,
        file: Option<&Path>,
        after: After,
        why: &str,
    ) -> bool {
        let Some(owner) = self.owner.take() else {
            return false;
        };
        self.written = None;
        let max = b.as_ref().and_then(|b| b.max_level());
        let saved = self.saved.take().map(|v| restore_value(v, max));
        // Datei nur löschen, wenn die Stufe wirklich zurück ist; sonst
        // versucht es das Programmende bzw. der nächste Start noch einmal
        let restored = match (saved, b) {
            (Some(v), Some(b)) => {
                let r = match after {
                    After::On => b.set_level(v),
                    After::Sleep => b.off_with_level(v),
                };
                match r {
                    Ok(()) => {
                        log::info!("{owner} beendet ({why}), Beleuchtung zurück auf {v}");
                        true
                    }
                    Err(e) => {
                        log::error!("{owner} Beleuchtung nicht zurückgesetzt ({why}): {e}");
                        false
                    }
                }
            }
            // nichts gemerkt: kein Dimmen, keine eigene Datei; eine ältere
            // (Zurückschreiben beim Start gescheitert) bleibt liegen. Ein- bzw.
            // ausschalten wie verlangt (das dunkle Aufstehlicht hatte sie aus)
            (_, b) => {
                if let Some(b) = b
                    && let Err(e) = b.set_on(after == After::On)
                {
                    log::warn!("Beleuchtung nicht schaltbar: {e}");
                }
                log::info!("{owner} beendet ({why})");
                false
            }
        };
        if restored && let Some(f) = file {
            remove_restore(f);
        }
        restored
    }
}

/// Abstand der erneuten Versuche, eine gemerkte Stufe zurückzuschreiben
const RETRY_MS: u64 = 60_000;

impl crate::App {
    /// Alle [`RETRY_MS`] (aus `sleep_tick`): Liegt noch eine gemerkte Stufe,
    /// während keiner dimmt (Zurückschreiben beim Start gescheitert, z. B.
    /// Schreibrecht noch nicht da), erneut versuchen.
    pub fn backlight_retry_restore(&self, now: u64) {
        if self.dimmer.borrow().active() || now.saturating_sub(self.restore_retry.get()) < RETRY_MS
        {
            return;
        }
        self.restore_retry.set(now);
        if let Some(f) = self.backlight_restore_file.as_deref()
            && f.exists()
        {
            restore_on_start(self.backlight.borrow_mut().as_mut(), f, "erneut");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cassetto-dim-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sysfs(root: &Path, level: u32) -> Backlight {
        let dev = root.join("bl").join("panel_backlight@1");
        std::fs::create_dir_all(&dev).unwrap();
        std::fs::write(dev.join("brightness"), format!("{level}\n")).unwrap();
        std::fs::write(dev.join("max_brightness"), "31\n").unwrap();
        std::fs::write(dev.join("bl_power"), "0\n").unwrap();
        Backlight::detect(&root.join("bl")).unwrap()
    }

    #[test]
    fn restore_file_roundtrip() {
        let dir = temp("file");
        let f = restore_file(&dir);
        assert_eq!(read_restore(&f), None, "keine Datei");
        save_restore(&f, 15).unwrap();
        assert_eq!(read_restore(&f), Some(15));
        assert!(f.exists(), "Lesen löscht nicht");
        remove_restore(&f);
        assert!(!f.exists());
        remove_restore(&f); // fehlt: kein Fehler
        std::fs::write(&f, "Unsinn").unwrap();
        assert_eq!(read_restore(&f), None);
        assert_eq!(restore_value(0, Some(31)), 31);
        assert_eq!(restore_value(0, None), LEVEL_REF);
        assert_eq!(restore_value(9, Some(31)), 9);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Absturz mit gedimmter Beleuchtung: Der nächste Start schreibt die
    /// gemerkte Stufe zurück.
    #[test]
    fn restore_on_start_after_crash() {
        let root = temp("crash");
        let mut b = sysfs(&root, 1);
        let dev = root.join("bl").join("panel_backlight@1");
        let f = root.join(RESTORE_FILE);
        // keine Datei: nichts ändern
        restore_on_start(Some(&mut b), &f, "Start");
        assert_eq!(b.level(), Some(1));
        save_restore(&f, 15).unwrap();
        restore_on_start(Some(&mut b), &f, "Start");
        assert_eq!(b.level(), Some(15));
        assert!(!f.exists());
        // ohne Beleuchtung: Datei bleibt für den nächsten Start
        save_restore(&f, 3).unwrap();
        restore_on_start(None, &f, "Start");
        assert!(f.exists());
        // Schreiben scheitert: Datei bleibt ebenfalls
        std::fs::remove_file(dev.join("brightness")).unwrap();
        std::fs::create_dir(dev.join("brightness")).unwrap();
        restore_on_start(Some(&mut b), &f, "Start");
        assert!(f.exists(), "nicht zurückgesetzt: Datei bleibt");
        // unlesbar: gelöscht
        std::fs::write(&f, "Unsinn").unwrap();
        restore_on_start(Some(&mut b), &f, "Start");
        assert!(!f.exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn dimmer_saves_sets_and_restores() {
        let root = temp("dim");
        let mut b = sysfs(&root, 15);
        let f = root.join(RESTORE_FILE);
        let mut d = Dimmer::default();
        assert!(!d.set(Some(&mut b), 3, false), "nicht begonnen");
        d.begin("TEST", Some(&b), Some(&f)).unwrap();
        assert_eq!(read_restore(&f), Some(15));
        assert!(d.set(Some(&mut b), 3, false));
        assert!(!d.set(Some(&mut b), 3, false), "gleiche Stufe nicht erneut");
        assert_eq!(b.level(), Some(3));
        assert_eq!(d.writes, 1);
        assert!(d.end(Some(&mut b), Some(&f), After::On, "Test"));
        assert_eq!(b.level(), Some(15));
        assert!(!f.exists());
        assert!(
            !d.end(Some(&mut b), Some(&f), After::On, "Test"),
            "schon zu"
        );
        // Ende in den Schlaf: aus, Stufe für das Wecken zurück, kein Aufblitzen
        d.begin("TEST", Some(&b), Some(&f)).unwrap();
        d.set(Some(&mut b), 7, false);
        assert!(d.end(Some(&mut b), Some(&f), After::Sleep, "Test"));
        assert_eq!(b.describe(), "bl_power=1 brightness=15");
        // aus dem Schlaf ins Licht: Stufe, dann an
        d.begin("TEST", Some(&b), Some(&f)).unwrap();
        assert!(d.set(Some(&mut b), 7, true));
        assert_eq!(b.describe(), "bl_power=0 brightness=7");
        // ohne Datei: kein Dimmen, Stufe bleibt
        d.end(Some(&mut b), Some(&f), After::On, "Test");
        assert!(d.begin("TEST", Some(&b), None).is_err());
        assert!(!d.set(Some(&mut b), 2, false));
        assert_eq!(b.level(), Some(15));
        d.end(Some(&mut b), None, After::On, "Test");
        let _ = std::fs::remove_dir_all(root);
    }

    /// Nicht gesichert (Datei nicht schreibbar): Aus dem Schlaf schaltet
    /// `set(.., wake)` nicht in der alten, vollen Stufe ein; das Ende schaltet
    /// wie verlangt ein bzw. aus, ohne die Stufe zu ändern.
    #[test]
    fn unsecured_never_lights_up_at_full_level() {
        let root = temp("unsecured");
        let mut b = sysfs(&root, 31);
        // Ordner statt Datei: Sichern scheitert
        let f = root.join(RESTORE_FILE);
        std::fs::create_dir(&f).unwrap();
        b.set_on(false).unwrap();
        let mut d = Dimmer::default();
        assert!(d.begin("TEST", Some(&b), Some(&f)).is_err());
        assert!(!d.controllable());
        assert!(!d.set(Some(&mut b), 3, true), "nicht gesichert");
        assert_eq!(b.describe(), "bl_power=1 brightness=31", "bleibt aus");
        assert!(!d.end(Some(&mut b), Some(&f), After::On, "Test"));
        assert_eq!(b.describe(), "bl_power=0 brightness=31", "Oberfläche: an");
        d.begin("TEST", Some(&b), Some(&f)).unwrap_err();
        d.end(Some(&mut b), Some(&f), After::Sleep, "Test");
        assert_eq!(b.describe(), "bl_power=1 brightness=31", "Schlaf: aus");
        assert!(f.is_dir(), "fremde Datei bleibt");
        let _ = std::fs::remove_dir_all(root);
    }
}
