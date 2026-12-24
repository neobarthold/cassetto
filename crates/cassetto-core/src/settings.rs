//! Einstellungen am Gerät (Phase 4): Anbindung von `menu.rs` (Logik) und
//! `cassetto_system` (WLAN, Bluetooth) an die Oberfläche (`ui/settings.slint`).
//!
//! Öffnen nur über langes Drücken des Logos auf der Startseite (3 s; im
//! Aufstehlicht nicht, dort beendet 5 s Halten das Rot). Zweimal schnell auf
//! das Logo tippen schaltet das Display aus wie der Display-Schlaf. Der Zustand
//! der System-Threads kommt per `invoke_from_event_loop` ([`App::on_system_changed`]);
//! die Ansicht wird nur gebaut, solange die Einstellungen offen sind.

use std::time::Duration;

use slint::{Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, Timer, VecModel};

use cassetto_library::settings::HomeLayout;
use cassetto_system::{BtCmd, SetupPhase, SystemState, WifiCmd};

use crate::menu::{self, Page};
use crate::{App, KeyValue, SettingsView, SysRow, audio};

/// Doppeltippen auf das Logo: so lange nach dem Loslassen geht das Display aus
const LOGO_SLEEP_DELAY: Duration = Duration::from_millis(300);

impl App {
    fn sys_state(&self) -> SystemState {
        self.system.as_ref().map(|s| s.state()).unwrap_or_default()
    }

    // ---------- Logo lang drücken, doppelt tippen ----------

    pub fn on_logo_hold(&self, down: bool) {
        self.note_activity();
        let now = self.mono_ms();
        if down {
            self.hold.borrow_mut().press(now);
            let weak = self.ui.clone();
            self.hold_timer.start(
                slint::TimerMode::SingleShot,
                menu::HOLD + Duration::from_millis(20),
                move || {
                    if weak.upgrade().is_some() {
                        crate::with_app(|a| a.hold_elapsed());
                    }
                },
            );
        } else {
            self.hold_timer.stop();
            // Ausleihe vor dem `match` beenden: Öffnen setzt `hold` im Licht
            // zurück (`light_reset`)
            let release = self.hold.borrow_mut().release(now);
            match release {
                menu::Release::Long if !self.menu.borrow().is_open() => {
                    // Timer kam nicht rechtzeitig: jetzt öffnen
                    self.open_settings();
                }
                menu::Release::DoubleTap => {
                    // erst kurz nach dem Loslassen: Der Eingabe-Beobachter
                    // sähe die letzten Ereignisse dieser Berührung sonst als
                    // weckende Berührung
                    Timer::single_shot(LOGO_SLEEP_DELAY, || {
                        crate::with_app(|a| a.logo_sleep());
                    });
                }
                _ => {}
            }
        }
    }

    /// Doppeltippen auf das Logo: Display aus wie nach 2 min ohne Berührung
    /// (im Fenster des Aufstehlichts Licht statt Schwarz). Nicht, solange
    /// Einstellungen, Lichtlabor oder Licht zu sehen sind.
    fn logo_sleep(&self) {
        if self.menu.borrow().is_open()
            || self.lab_is_open()
            || self.wake_light_visible()
            || self.sleep.borrow().asleep()
        {
            return;
        }
        log::info!("Display aus (Logo doppelt getippt)");
        self.sleep.borrow_mut().sleep_now();
        self.fall_asleep();
    }

    fn hold_elapsed(&self) {
        if self.hold.borrow_mut().fire(self.mono_ms()) {
            self.open_settings();
        }
    }

    // ---------- Öffnen, Schließen, Seiten ----------

    pub fn open_settings(&self) {
        log::info!("Einstellungen geöffnet (Logo gehalten)");
        // Aufstehlicht (auch Rot) weicht, solange die Einstellungen offen sind
        self.wake_settings_opened();
        self.note_activity();
        // schon offen (sollte nicht vorkommen): Seite sauber verlassen,
        // sonst bliebe ein offenes Lichtlabor verwaist
        if self.menu.borrow().is_open() {
            self.leave_page();
        }
        self.menu.borrow_mut().open();
        self.night_forget_choice();
        if let Some(s) = &self.system {
            s.wifi(WifiCmd::Refresh);
            s.bt(BtCmd::Refresh);
        }
        self.refresh_settings();
        self.ui().set_settings_open(true);
        self.report_settings_open(true);
        self.snapshot_later("p4-settings-main", Duration::from_millis(600));
    }

    /// Eltern-App wissen lassen, ob die Einstellungen offen sind (dann
    /// lehnt sie die Vorschau des Aufstehlichts mit Erklärung ab).
    fn report_settings_open(&self, open: bool) {
        if let Some(w) = self.web.borrow().as_ref() {
            w.set_device_settings_open(open);
        }
    }

    pub fn close_settings(&self) {
        self.note_activity();
        self.leave_page();
        // Schließen beendet eine laufende Einrichtung immer, egal auf
        // welcher Seite (sonst liefe der Hotspot unsichtbar weiter)
        self.stop_setup();
        self.menu.borrow_mut().close();
        self.ui().set_settings_open(false);
        self.report_settings_open(false);
        log::info!("Einstellungen geschlossen");
        // im Rot gleich wieder das Licht
        self.wake_tick();
    }

    /// Laufende WLAN-Einrichtung beenden (Hotspot aus).
    fn stop_setup(&self) {
        if let Some(s) = &self.system
            && menu::setup_running(s.state().setup.phase)
        {
            s.wifi(WifiCmd::SetupStop);
        }
    }

    /// Seite verlassen: laufende Suche bzw. Einrichtung beenden, Lichtlabor
    /// verlassen (Beleuchtung zurück).
    fn leave_page(&self) {
        let page = self.menu.borrow().page();
        if page == Page::Light {
            self.lab_exit("Einstellungen");
        }
        let Some(s) = &self.system else { return };
        match page {
            Page::Bluetooth if s.state().bt.scanning => s.bt(BtCmd::Scan(false)),
            Page::Hotspot => self.stop_setup(),
            _ => {}
        }
    }

    pub fn settings_back(&self) {
        self.note_activity();
        self.leave_page();
        self.menu.borrow_mut().back();
        self.refresh_settings();
    }

    pub fn settings_page(&self, page: i32) {
        self.note_activity();
        let page = match page {
            1 => Page::Wifi,
            2 => Page::Bluetooth,
            3 => Page::Info,
            4 => Page::Hotspot,
            5 => Page::Home,
            6 => Page::Light,
            7 => Page::Wake,
            9 => Page::WakeSetup,
            _ => Page::Main,
        };
        self.menu.borrow_mut().go(page);
        if page == Page::Light && self.menu.borrow().page() == Page::Light {
            self.lab_enter();
        }
        if page == Page::Bluetooth
            && let Some(s) = &self.system
        {
            s.bt(BtCmd::Refresh);
        }
        self.refresh_settings();
    }

    // ---------- Aktionen ----------

    pub fn wifi_pick(&self, uuid: &str) {
        self.note_activity();
        if let Some(s) = &self.system {
            s.wifi(WifiCmd::Activate(uuid.to_owned()));
        }
    }

    pub fn wifi_new(&self) {
        self.note_activity();
        let Some(s) = &self.system else { return };
        s.wifi(WifiCmd::SetupStart);
        self.menu.borrow_mut().go(Page::Hotspot);
        self.refresh_settings();
    }

    pub fn wifi_cancel(&self) {
        self.note_activity();
        if let Some(s) = &self.system {
            s.wifi(WifiCmd::SetupStop);
        }
        self.menu.borrow_mut().go(Page::Wifi);
        self.refresh_settings();
    }

    pub fn bt_scan(&self) {
        self.note_activity();
        if let Some(s) = &self.system {
            let scanning = s.state().bt.scanning;
            s.bt(BtCmd::Scan(!scanning));
        }
    }

    /// Gerät antippen: gefunden → koppeln, gekoppelt → verbinden/trennen.
    pub fn bt_tap(&self, address: &str) {
        self.note_activity();
        let Some(s) = &self.system else { return };
        let st = s.state().bt;
        if st.busy.is_some() {
            return;
        }
        let cmd = match st.devices.iter().find(|d| d.address == address) {
            Some(d) if d.paired && d.connected => BtCmd::Disconnect(address.to_owned()),
            Some(d) if d.paired => BtCmd::Connect(address.to_owned()),
            Some(_) => BtCmd::Pair(address.to_owned()),
            None => return,
        };
        s.bt(cmd);
    }

    pub fn bt_remove(&self, address: &str) {
        self.note_activity();
        let now = self.mono_ms();
        if self.menu.borrow_mut().tap_remove(address, now) {
            if let Some(s) = &self.system {
                s.bt(BtCmd::Remove(address.to_owned()));
            }
        } else {
            self.refresh_later(menu::CONFIRM);
        }
        self.refresh_settings();
    }

    pub fn settings_pair_code(&self) {
        self.note_activity();
        let r = match self.web.borrow().as_ref() {
            Some(w) => w.show_pairing_code(),
            None => Err("Eltern-App läuft nicht".into()),
        };
        if let Err(e) = r {
            self.show_toast(&e);
        }
    }

    pub fn settings_restart(&self) {
        self.note_activity();
        let now = self.mono_ms();
        if !self.menu.borrow_mut().tap_restart(now) {
            self.refresh_later(menu::CONFIRM);
            self.refresh_settings();
            return;
        }
        log::info!("Neustart am Gerät angefordert");
        self.refresh_settings();
        if std::env::var_os("CASSETTO_DEMO").is_some() {
            log::warn!("Test-Ablauf (CASSETTO_DEMO): kein Neustart");
            return;
        }
        let Some(s) = self.system.clone() else {
            self.show_toast("Neustart nicht möglich");
            return;
        };
        self.show_toast("Startet neu …");
        // D-Bus-Aufruf (bis 10 s) nicht im UI-Thread
        let spawned = std::thread::Builder::new()
            .name("reboot".into())
            .spawn(move || {
                if let Err(e) = s.reboot() {
                    log::error!("Neustart nicht möglich: {e}");
                    let _ = slint::invoke_from_event_loop(|| {
                        crate::with_app(|a| a.show_toast("Neustart nicht möglich"))
                    });
                }
            });
        if let Err(e) = spawned {
            log::error!("Neustart-Thread nicht startbar: {e}");
            self.show_toast("Neustart nicht möglich");
        }
    }

    /// Startseite: Anordnung wählen (0 automatisch, 1 eine Reihe, 2 zwei
    /// Reihen). Gilt sofort; gespeichert über den Wiedergabe-Thread wie die
    /// Lautstärkestufe (dessen Verbindung schreibt). Die Seite bleibt offen,
    /// wie beim Wechsel des WLAN.
    pub fn settings_home_layout(&self, choice: i32) {
        self.note_activity();
        let layout = match choice {
            1 => HomeLayout::OneRow,
            2 => HomeLayout::TwoRows,
            _ => HomeLayout::Auto,
        };
        if self.lib.borrow().settings.home_layout == layout {
            return;
        }
        log::info!("Startseite: {}", layout.as_str());
        self.lib.borrow_mut().settings.home_layout = layout;
        self.set_home_figures();
        self.player
            .send(cassetto_player::player::Command::SaveSetting(
                cassetto_library::settings::KEY_HOME_LAYOUT.into(),
                layout.as_str().into(),
            ));
        self.refresh_settings();
    }

    /// Ansicht nach Ablauf einer Nachfrage („Wirklich?“) auffrischen.
    fn refresh_later(&self, after: Duration) {
        Timer::single_shot(after + Duration::from_millis(50), || {
            crate::with_app(|a| a.refresh_settings())
        });
    }

    // ---------- Zustand aus den System-Threads ----------

    pub fn on_system_changed(&self) {
        let st = self.sys_state();
        // Ausgang: Bluetooth nur mit Audio-Stack (audio::BT_AUDIO_ROUTING)
        self.volume
            .set_output(audio::output_for(st.bt.connected_audio().is_some()));
        // Einrichtung läuft: Display bleibt an (Eltern lesen das Passwort ab)
        if matches!(
            st.setup.phase,
            SetupPhase::Starting | SetupPhase::Hotspot | SetupPhase::Joining
        ) {
            if self.sleep.borrow().asleep() {
                self.wake();
            }
            self.note_activity();
        }
        // Hotspot-Seite folgt der Einrichtung, auch nach Zeitlimit/Erfolg,
        // aber nur bei einem echten Ende (nicht, solange der Start noch
        // unterwegs ist)
        let before = self.last_setup_phase.replace(st.setup.phase);
        let page = self.menu.borrow().page();
        if page == Page::Hotspot && menu::setup_ended(before, st.setup.phase) {
            self.menu.borrow_mut().go(Page::Wifi);
        }
        if st.setup.phase == SetupPhase::Joined
            && self.last_joined.borrow().as_deref() != st.setup.target.as_deref()
        {
            *self.last_joined.borrow_mut() = st.setup.target.clone();
            if let Some(t) = &st.setup.target {
                self.show_toast(&format!("WLAN verbunden: {t}"));
            }
        }
        if st.setup.phase == SetupPhase::Off {
            *self.last_joined.borrow_mut() = None;
        }
        if self.menu.borrow().is_open() {
            self.refresh_settings_with(&st);
        }
    }

    /// Jede Sekunde (aus `sleep_tick`): Schließen nach langer Pause. Im
    /// Lichtlabor (man liegt im Bett und schaut) erst nach
    /// [`crate::lightlab::IDLE_CLOSE`].
    pub fn settings_tick(&self) {
        if !self.menu.borrow().is_open() {
            return;
        }
        if self.lab_is_open() {
            // vergessenes Labor: nach langer Pause ganz schließen
            if self.lab_idle() {
                log::info!(
                    "LICHTLABOR {} min ohne Berührung, Einstellungen geschlossen",
                    crate::lightlab::IDLE_CLOSE.as_secs() / 60
                );
                self.close_settings();
            }
            return;
        }
        let setup = self.system.as_ref().is_some_and(|s| s.portal_active());
        let last = self.last_input.load(std::sync::atomic::Ordering::SeqCst);
        if self
            .menu
            .borrow_mut()
            .idle_close(self.mono_ms(), last, setup)
        {
            log::info!(
                "Einstellungen nach {} s ohne Berührung geschlossen",
                self.menu.borrow().idle_close_after().as_secs()
            );
            self.stop_setup();
            self.ui().set_settings_open(false);
            self.report_settings_open(false);
            self.wake_tick();
        }
    }

    pub fn refresh_settings(&self) {
        let st = self.sys_state();
        self.refresh_settings_with(&st);
    }

    fn refresh_settings_with(&self, st: &SystemState) {
        let view = self.settings_view(st);
        let ui = self.ui();
        if ui.get_settings() != view {
            ui.set_settings(view);
        }
    }

    fn hotspot_qr(&self, ssid: &str, password: &str) -> Option<Image> {
        if password.is_empty() {
            return None;
        }
        let text = menu::wifi_qr_text(ssid, password);
        let mut cache = self.hs_qr.borrow_mut();
        if let Some((t, img)) = cache.as_ref()
            && *t == text
        {
            return Some(img.clone());
        }
        let (size, px) = menu::qr_rgba(&text, 8)?;
        let buf = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&px, size, size);
        let img = Image::from_rgba8(buf);
        *cache = Some((text, img.clone()));
        Some(img)
    }

    fn settings_view(&self, st: &SystemState) -> SettingsView {
        let now = self.mono_ms();
        let m = self.menu.borrow();
        let w = &st.wifi;
        let b = &st.bt;
        let wifi_sub = if !w.available {
            "nicht verfügbar".to_string()
        } else if matches!(st.setup.phase, SetupPhase::Hotspot | SetupPhase::Starting) {
            "Einrichtung läuft".into()
        } else if w.link.connected {
            w.link.ssid.clone().unwrap_or_default()
        } else {
            "nicht verbunden".into()
        };
        let bt_sub = if !b.available {
            "nicht verfügbar".to_string()
        } else if let Some(d) = b.connected_audio() {
            d.name.clone()
        } else {
            let n = b.devices.iter().filter(|d| d.paired).count();
            match n {
                0 => "kein Gerät".into(),
                1 => "1 Gerät gekoppelt".into(),
                n => format!("{n} Geräte gekoppelt"),
            }
        };
        let wifi_rows: Vec<SysRow> = w
            .saved
            .iter()
            .map(|n| {
                let on = w.link.connected && w.link.uuid.as_deref() == Some(n.uuid.as_str());
                SysRow {
                    key: n.uuid.as_str().into(),
                    title: n.ssid.as_str().into(),
                    sub: if on {
                        match w.link.signal {
                            Some(s) => format!("Verbunden · Empfang {s} %").into(),
                            None => "Verbunden".into(),
                        }
                    } else {
                        "Antippen zum Verbinden".into()
                    },
                    on,
                    busy: false,
                    action: "".into(),
                    armed: false,
                }
            })
            .collect();
        let bt_row = |d: &cassetto_system::BtDevice| SysRow {
            key: d.address.as_str().into(),
            title: if d.name.is_empty() {
                d.address.as_str().into()
            } else {
                d.name.as_str().into()
            },
            sub: if d.paired && d.connected {
                "Verbunden · antippen zum Trennen".into()
            } else if d.paired {
                "Antippen zum Verbinden".into()
            } else if d.audio {
                "Kopfhörer/Lautsprecher · antippen zum Koppeln".into()
            } else {
                "Antippen zum Koppeln".into()
            },
            on: d.paired && d.connected,
            busy: b.busy.as_deref() == Some(d.address.as_str()),
            action: if d.paired {
                "Entfernen".into()
            } else {
                "".into()
            },
            armed: m.remove_armed(&d.address, now),
        };
        let bt_paired: Vec<SysRow> = b.devices.iter().filter(|d| d.paired).map(bt_row).collect();
        let bt_found: Vec<SysRow> = b.devices.iter().filter(|d| !d.paired).map(bt_row).collect();
        let message = match m.page() {
            Page::Wifi => w.busy.clone().or(w.message.clone()),
            Page::Bluetooth => b.message.clone(),
            _ => None,
        }
        .unwrap_or_default();
        let hs = &st.setup;
        let hs_phase = match hs.phase {
            SetupPhase::Off => 0,
            SetupPhase::Starting => 1,
            SetupPhase::Hotspot => 2,
            SetupPhase::Joining => 3,
            SetupPhase::Joined => 4,
        };
        let qr = self.hotspot_qr(&hs.ssid, &hs.password);
        let wk = self.wake_page();
        let (night_tiles, night_selected, night_stop) = self.night_tiles();
        let update = crate::read_update_status();
        let info = vec![
            ("Version", crate::service::VERSION.to_string()),
            (
                "Adresse",
                match (&w.link.ip, w.link.connected) {
                    (Some(ip), true) => format!("{ip} · cassetto.local"),
                    _ => "–".into(),
                },
            ),
            ("WLAN", wifi_sub.clone()),
            ("Update", update),
            ("Bluetooth", bt_sub.clone()),
        ];
        SettingsView {
            page: m.page() as i32,
            wifi_sub: wifi_sub.into(),
            bt_sub: bt_sub.into(),
            info_sub: format!("Version {}", crate::service::VERSION).into(),
            message: message.into(),
            wifi_rows: ModelRc::new(VecModel::from(wifi_rows)),
            wifi_busy: w.busy.is_some(),
            bt_paired: ModelRc::new(VecModel::from(bt_paired)),
            bt_found: ModelRc::new(VecModel::from(bt_found)),
            bt_scanning: b.scanning,
            bt_available: b.available,
            hs_phase,
            hs_ssid: hs.ssid.as_str().into(),
            hs_password: hs.password.as_str().into(),
            hs_address: hs.address.as_str().into(),
            hs_target: hs.target.clone().unwrap_or_default().into(),
            hs_error: hs.error.clone().unwrap_or_default().into(),
            hs_left: if hs.ends_in_s > 0 {
                format!(
                    "Endet in {} min, dann zurück ins bisherige WLAN",
                    hs.ends_in_s.div_ceil(60)
                )
                .into()
            } else {
                "".into()
            },
            hs_has_qr: qr.is_some(),
            hs_qr: qr.unwrap_or_default(),
            info: ModelRc::new(VecModel::from(
                info.into_iter()
                    .map(|(k, v)| KeyValue {
                        key: k.into(),
                        value: v.into(),
                    })
                    .collect::<Vec<_>>(),
            )),
            restart_armed: m.restart_armed(now),
            home_layout: match self.lib.borrow().settings.home_layout {
                HomeLayout::Auto => 0,
                HomeLayout::OneRow => 1,
                HomeLayout::TwoRows => 2,
            },
            wake_on: wk.on,
            wake_time: wk.time.into(),
            wake_weekend: wk.weekend.into(),
            wake_status: wk.status.into(),
            wake_sub: wk.sub.into(),
            wake_skipped: wk.skipped,
            wake_can_skip: wk.can_skip,
            wake_skip_title: wk.skip_title.into(),
            wake_skip_sub: wk.skip_sub.into(),
            wake_started: wk.started,
            wake_can_start: wk.can_start,
            wake_start_title: wk.start_title.into(),
            wake_start_sub: wk.start_sub.into(),
            wake_book_ok: wk.book_ok,
            wake_book_sub: wk.book_sub.into(),
            wake_morning: wk.morning.into(),
            wake_morning_time: wk.morning_time.into(),
            wake_active: wk.active,
            wake_plan: wk.plan.into(),
            night_tiles,
            night_selected,
            night_stop,
        }
    }
}

/// Slint-Callbacks der Einstellungen anbinden.
pub fn connect(ui: &crate::MainWindow) {
    ui.on_logo_hold(|d| crate::with_app(|a| a.on_logo_hold(d)));
    ui.on_settings_close(|| crate::with_app(|a| a.close_settings()));
    ui.on_settings_back(|| crate::with_app(|a| a.settings_back()));
    ui.on_settings_page(|p| crate::with_app(|a| a.settings_page(p)));
    ui.on_wifi_pick(|k| crate::with_app(|a| a.wifi_pick(&k)));
    ui.on_wifi_new(|| crate::with_app(|a| a.wifi_new()));
    ui.on_wifi_cancel(|| crate::with_app(|a| a.wifi_cancel()));
    ui.on_bt_scan(|| crate::with_app(|a| a.bt_scan()));
    ui.on_bt_tap(|k| crate::with_app(|a| a.bt_tap(&k)));
    ui.on_bt_remove(|k| crate::with_app(|a| a.bt_remove(&k)));
    ui.on_pair_code(|| crate::with_app(|a| a.settings_pair_code()));
    ui.on_restart(|| crate::with_app(|a| a.settings_restart()));
    ui.on_home_layout(|c| crate::with_app(|a| a.settings_home_layout(c)));
    ui.on_night_pick(|i| crate::with_app(|a| a.night_pick(i)));
    ui.on_night_stop(|m| crate::with_app(|a| a.night_stop(m)));
    ui.on_night_start(|| crate::with_app(|a| a.night_start()));
}
