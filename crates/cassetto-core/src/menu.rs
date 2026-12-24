//! Versteckter Notzugang am Gerät (Phase 4), reine Logik ohne Slint:
//!
//! - [`Hold`]: Logo der Startseite [`HOLD`] lang gedrückt halten öffnet die
//!   Einstellungen. Zweimal schnell tippen ([`DOUBLE_TAP`]) schaltet das
//!   Display aus wie der Display-Schlaf; einmal tippen tut nichts.
//!   Kindersicher: Es gibt kein sichtbares Zahnrad.
//! - [`Menu`]: offen/zu, Seite, zweites Tippen für „Neu starten“ und
//!   „Entfernen“, Schließen nach [`IDLE_CLOSE`] ohne Berührung (nicht,
//!   solange der Hotspot läuft: Eltern stehen dann am Handy).

use std::time::Duration;

use cassetto_system::SetupPhase;

pub const HOLD: Duration = Duration::from_secs(3);
/// Logo: kürzer gedrückt zählt als Tippen
pub const TAP_MAX: Duration = Duration::from_millis(400);
/// Logo: zweites Tippen beginnt höchstens so lange nach dem Loslassen des
/// ersten (Doppeltippen = Display aus)
pub const DOUBLE_TAP: Duration = Duration::from_millis(450);
/// zweites Tippen muss innerhalb dieser Zeit kommen
pub const CONFIRM: Duration = Duration::from_secs(4);
pub const IDLE_CLOSE: Duration = Duration::from_secs(180);

fn ms(d: Duration) -> u64 {
    d.as_millis() as u64
}

/// Was ein Druck auf das Logo war (beim Loslassen).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Release {
    /// weder Tippen noch lang genug gehalten
    Other,
    /// einmal kurz getippt (wartet auf ein zweites)
    Tap,
    /// zweites kurzes Tippen kurz nach dem ersten
    DoubleTap,
    /// [`HOLD`] lang gehalten
    Long,
}

/// Langes Drücken und Doppeltippen des Logos.
#[derive(Debug, Default)]
pub struct Hold {
    down_at: Option<u64>,
    fired: bool,
    /// Loslassen des letzten kurzen Tippens (wartet auf das zweite)
    tapped_at: Option<u64>,
}

impl Hold {
    pub fn press(&mut self, now: u64) {
        self.down_at = Some(now);
        self.fired = false;
    }

    /// Lange genug gehalten? Liefert genau einmal je Druck `true`.
    pub fn fire(&mut self, now: u64) -> bool {
        match self.down_at {
            Some(t) if !self.fired && now.saturating_sub(t) >= ms(HOLD) => {
                self.fired = true;
                true
            }
            _ => false,
        }
    }

    /// Losgelassen: langes Drücken, Tippen oder Doppeltippen?
    pub fn release(&mut self, now: u64) -> Release {
        let long = self.fired || self.fire(now);
        let down_at = self.down_at.take();
        self.fired = false;
        let tapped = self.tapped_at.take();
        let Some(down_at) = down_at.filter(|_| !long) else {
            return if long { Release::Long } else { Release::Other };
        };
        if now.saturating_sub(down_at) > ms(TAP_MAX) {
            return Release::Other;
        }
        match tapped {
            Some(t) if down_at >= t && down_at - t <= ms(DOUBLE_TAP) => Release::DoubleTap,
            _ => {
                self.tapped_at = Some(now);
                Release::Tap
            }
        }
    }

    #[cfg(test)]
    fn is_down(&self) -> bool {
        self.down_at.is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Main = 0,
    Wifi = 1,
    Bluetooth = 2,
    Info = 3,
    /// neues WLAN über den Hotspot
    Hotspot = 4,
    /// Anordnung der Startseite
    Home = 5,
    /// Lichtlabor (Aussehen des Aufstehlichts, `lightlab.rs`)
    Light = 6,
    /// Aufstehlicht: was gilt, Start ohne bzw. mit Hörbuch (`wakelight.rs`)
    Wake = 7,
    /// „Gute Nacht“: Einschlafhörbuch und Stopp wählen, „Rot starten“
    /// (`night.rs`); nur über „Mit Hörbuch …“ der Seite Aufstehlicht
    Night = 8,
    /// Einstellungen des Aufstehlichts: Zeiten, An/Aus, „Heute aus“; nur über
    /// den Knopf „Einstellungen“ der Seite Aufstehlicht
    WakeSetup = 9,
}

#[derive(Debug, Default)]
pub struct Menu {
    open: bool,
    page: Page,
    restart_armed: Option<u64>,
    remove_armed: Option<(String, u64)>,
    /// Schließen ohne Berührung nach (Test-Abläufe: Zeitraffer); `None`:
    /// [`IDLE_CLOSE`]
    idle_close: Option<Duration>,
}

impl Menu {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn page(&self) -> Page {
        self.page
    }

    pub fn open(&mut self) {
        self.open = true;
        self.page = Page::Main;
        self.restart_armed = None;
        self.remove_armed = None;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.page = Page::Main;
        self.restart_armed = None;
        self.remove_armed = None;
    }

    pub fn go(&mut self, page: Page) {
        if self.open {
            self.page = page;
            self.restart_armed = None;
            self.remove_armed = None;
        }
    }

    /// Zurück: Hotspot → WLAN, Gute Nacht und Einstellungen des
    /// Aufstehlichts → Aufstehlicht, sonst → Übersicht.
    pub fn back(&mut self) {
        let to = match self.page {
            Page::Hotspot => Page::Wifi,
            Page::Night | Page::WakeSetup => Page::Wake,
            _ => Page::Main,
        };
        self.go(to);
    }

    /// „Neu starten“: erstes Tippen fragt nach, zweites (binnen
    /// [`CONFIRM`]) bestätigt. `true` = jetzt neu starten.
    pub fn tap_restart(&mut self, now: u64) -> bool {
        match self.restart_armed {
            Some(t) if now.saturating_sub(t) < ms(CONFIRM) => {
                self.restart_armed = None;
                true
            }
            _ => {
                self.restart_armed = Some(now);
                false
            }
        }
    }

    pub fn restart_armed(&self, now: u64) -> bool {
        self.restart_armed
            .is_some_and(|t| now.saturating_sub(t) < ms(CONFIRM))
    }

    /// „Entfernen“ (Bluetooth-Gerät): wie Neustart mit zweitem Tippen.
    pub fn tap_remove(&mut self, key: &str, now: u64) -> bool {
        match &self.remove_armed {
            Some((k, t)) if k == key && now.saturating_sub(*t) < ms(CONFIRM) => {
                self.remove_armed = None;
                true
            }
            _ => {
                self.remove_armed = Some((key.to_owned(), now));
                false
            }
        }
    }

    pub fn remove_armed(&self, key: &str, now: u64) -> bool {
        self.remove_armed
            .as_ref()
            .is_some_and(|(k, t)| k == key && now.saturating_sub(*t) < ms(CONFIRM))
    }

    /// Schließen ohne Berührung nach …
    pub fn idle_close_after(&self) -> Duration {
        self.idle_close.unwrap_or(IDLE_CLOSE)
    }

    /// Zeitraffer für Test-Abläufe (wie `SleepTimer::set_timeout_ms`).
    pub fn set_idle_close(&mut self, d: Option<Duration>) {
        self.idle_close = d;
    }

    /// Nach langer Zeit ohne Berührung schließen? (`last_input`: letzte
    /// Berührung, ms). Nicht, solange der Hotspot läuft.
    pub fn idle_close(&mut self, now: u64, last_input: u64, setup_running: bool) -> bool {
        let after = ms(self.idle_close_after());
        if self.open && !setup_running && now.saturating_sub(last_input) >= after {
            self.close();
            return true;
        }
        false
    }
}

/// Läuft die WLAN-Einrichtung (Hotspot startet, läuft oder verbindet)?
/// Schließen der Einstellungen bzw. Verlassen der Seite beendet sie dann.
pub fn setup_running(phase: SetupPhase) -> bool {
    matches!(
        phase,
        SetupPhase::Starting | SetupPhase::Hotspot | SetupPhase::Joining
    )
}

/// Hotspot-Seite zurück auf „WLAN“? Nur beim Übergang einer Einrichtung nach
/// „aus“ (Zeitlimit, Fehler, Erfolg vorbei), nicht schon, weil die Phase
/// noch „aus“ ist, während der WLAN-Thread den Start noch nicht gelesen hat.
pub fn setup_ended(before: SetupPhase, now: SetupPhase) -> bool {
    before != SetupPhase::Off && now == SetupPhase::Off
}

/// Inhalt des WLAN-QR-Codes (Handy-Kamera verbindet direkt):
/// `WIFI:T:WPA;S:<ssid>;P:<passwort>;;` mit `\` vor `\ ; , : "`.
pub fn wifi_qr_text(ssid: &str, password: &str) -> String {
    let esc = |s: &str| {
        s.chars()
            .flat_map(|c| {
                let special = matches!(c, '\\' | ';' | ',' | ':' | '"');
                special
                    .then_some('\\')
                    .into_iter()
                    .chain(std::iter::once(c))
            })
            .collect::<String>()
    };
    format!("WIFI:T:WPA;S:{};P:{};;", esc(ssid), esc(password))
}

/// QR-Code als RGBA-Bild (schwarz auf weiß, `scale` Pixel je Modul, 2 Module
/// Rand). `None`, wenn der Text nicht passt.
pub fn qr_rgba(text: &str, scale: u32) -> Option<(u32, Vec<u8>)> {
    let code = qrcode::QrCode::new(text.as_bytes()).ok()?;
    let n = code.width() as u32;
    let colors = code.to_colors();
    let quiet = 2;
    let size = (n + 2 * quiet) * scale;
    let mut px = vec![255u8; (size * size * 4) as usize];
    for (i, c) in colors.iter().enumerate() {
        if *c != qrcode::Color::Dark {
            continue;
        }
        let (mx, my) = (i as u32 % n + quiet, i as u32 / n + quiet);
        for y in my * scale..(my + 1) * scale {
            for x in mx * scale..(mx + 1) * scale {
                let o = ((y * size + x) * 4) as usize;
                px[o..o + 3].copy_from_slice(&[0, 0, 0]);
            }
        }
    }
    Some((size, px))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_press_opens_once() {
        let mut h = Hold::default();
        // kurzes Tippen: kein langes Drücken
        h.press(0);
        assert!(!h.fire(500));
        assert_eq!(h.release(600), Release::Other);
        // langes Drücken: genau einmal
        h.press(10_000);
        assert!(!h.fire(12_999));
        assert!(h.fire(13_000));
        assert!(!h.fire(14_000), "nur einmal je Druck");
        assert_eq!(h.release(15_000), Release::Long);
        // Timer kam zu spät (Ereignisschleife beschäftigt): Loslassen zählt
        h.press(20_000);
        assert_eq!(h.release(23_500), Release::Long);
        // nach dem Loslassen feuert nichts mehr
        assert!(!h.fire(30_000));
        assert!(!h.is_down());
    }

    #[test]
    fn double_tap_switches_the_display_off() {
        let mut h = Hold::default();
        h.press(1_000);
        assert_eq!(h.release(1_120), Release::Tap);
        h.press(1_400);
        assert_eq!(h.release(1_500), Release::DoubleTap);
        // drittes Tippen gleich danach beginnt von vorn
        h.press(1_700);
        assert_eq!(h.release(1_800), Release::Tap);
        // zu lange Pause zwischen den Tipps: zwei einzelne
        h.press(10_000);
        assert_eq!(h.release(10_100), Release::Tap);
        h.press(10_600);
        assert_eq!(h.release(10_700), Release::Tap);
        // zweiter Druck zu lang: kein Doppeltippen, nächstes beginnt neu
        h.press(20_000);
        assert_eq!(h.release(20_100), Release::Tap);
        h.press(20_300);
        assert_eq!(h.release(21_000), Release::Other);
        h.press(21_200);
        assert_eq!(h.release(21_300), Release::Tap);
        // Tippen, dann 3 s halten: öffnet, kein Doppeltippen danach
        h.press(30_000);
        assert_eq!(h.release(30_100), Release::Tap);
        h.press(30_300);
        assert!(h.fire(33_300));
        assert_eq!(h.release(33_400), Release::Long);
        h.press(33_600);
        assert_eq!(h.release(33_700), Release::Tap);
    }

    #[test]
    fn menu_pages_back_and_close() {
        let mut m = Menu::default();
        m.go(Page::Wifi);
        assert_eq!(m.page(), Page::Main, "zu: keine Seite");
        m.open();
        assert!(m.is_open());
        m.go(Page::Wifi);
        m.go(Page::Hotspot);
        m.back();
        assert_eq!(m.page(), Page::Wifi);
        m.back();
        assert_eq!(m.page(), Page::Main);
        m.go(Page::Home);
        m.back();
        assert_eq!(m.page(), Page::Main);
        m.go(Page::Light);
        m.back();
        assert_eq!(m.page(), Page::Main);
        m.go(Page::Wake);
        m.back();
        assert_eq!(m.page(), Page::Main);
        // Gute Nacht: zurück zur Aufstehlicht-Seite (nichts gestartet)
        m.go(Page::Night);
        m.back();
        assert_eq!(m.page(), Page::Wake);
        // Einstellungen des Aufstehlichts: ebenso
        m.go(Page::WakeSetup);
        m.back();
        assert_eq!(m.page(), Page::Wake);
        m.go(Page::Bluetooth);
        m.close();
        assert!(!m.is_open());
        m.open();
        assert_eq!(m.page(), Page::Main, "öffnet immer auf der Übersicht");
    }

    #[test]
    fn restart_and_remove_need_a_second_tap() {
        let mut m = Menu::default();
        m.open();
        assert!(!m.tap_restart(0));
        assert!(m.restart_armed(1_000));
        assert!(m.tap_restart(3_000));
        assert!(!m.restart_armed(3_000));
        // zu spät: fragt erneut
        assert!(!m.tap_restart(10_000));
        assert!(!m.tap_restart(15_000));
        assert!(m.tap_restart(16_000));
        // Entfernen je Gerät
        assert!(!m.tap_remove("A", 0));
        assert!(!m.tap_remove("B", 100), "anderes Gerät fragt neu");
        assert!(!m.remove_armed("A", 200));
        assert!(m.tap_remove("B", 300));
        // Seitenwechsel vergisst die Nachfrage
        assert!(!m.tap_remove("A", 0));
        m.go(Page::Main);
        assert!(!m.remove_armed("A", 1));
    }

    #[test]
    fn closes_when_idle_but_not_during_setup() {
        let mut m = Menu::default();
        m.open();
        assert!(!m.idle_close(179_000, 0, false));
        assert!(!m.idle_close(400_000, 0, true), "Hotspot läuft");
        assert!(m.idle_close(400_000, 0, false));
        assert!(!m.is_open());
        assert!(!m.idle_close(500_000, 0, false), "schon zu");
        // Zeitraffer (Test-Abläufe)
        m.set_idle_close(Some(Duration::from_secs(2)));
        m.open();
        assert!(!m.idle_close(1_999, 0, false));
        assert!(m.idle_close(2_000, 0, false));
        m.set_idle_close(None);
        assert_eq!(m.idle_close_after(), IDLE_CLOSE);
    }

    #[test]
    fn wifi_qr() {
        assert_eq!(
            wifi_qr_text("Cassetto-Setup", "12345678"),
            "WIFI:T:WPA;S:Cassetto-Setup;P:12345678;;"
        );
        assert_eq!(
            wifi_qr_text("a;b", "c:d\\"),
            "WIFI:T:WPA;S:a\\;b;P:c\\:d\\\\;;"
        );
        let (size, px) = qr_rgba("WIFI:T:WPA;S:Cassetto-Setup;P:12345678;;", 8).unwrap();
        assert_eq!(px.len(), (size * size * 4) as usize);
        // Rand weiß, Ecke des Suchmusters schwarz
        assert_eq!(&px[0..3], &[255, 255, 255]);
        let o = ((2 * 8 * size + 2 * 8) * 4) as usize;
        assert_eq!(&px[o..o + 3], &[0, 0, 0]);
    }

    #[test]
    fn hotspot_page_follows_only_real_ends() {
        use SetupPhase::*;
        // „Neues Netz“ getippt, Thread hat noch nicht reagiert: bleiben
        assert!(!setup_ended(Off, Off));
        assert!(!setup_ended(Off, Starting));
        assert!(!setup_ended(Starting, Hotspot));
        // Start gescheitert, Zeitlimit, Erfolg vorbei: zurück
        assert!(setup_ended(Starting, Off));
        assert!(setup_ended(Hotspot, Off));
        assert!(setup_ended(Joined, Off));
        assert!(setup_running(Starting) && setup_running(Hotspot) && setup_running(Joining));
        assert!(!setup_running(Off) && !setup_running(Joined));
    }
}
