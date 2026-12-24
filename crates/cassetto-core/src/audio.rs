//! Lautstärke: drei Stufen je Ausgang (Werte aus den Einstellungen), Knopf
//! schaltet zyklisch. Stummschalten beim Folgenwechsel (siehe
//! `cassetto_player::AudioGate`).
//!
//! Einschlafhörbuch ([`VolumeState::sleep`]): Der Player setzt statt der
//! gewählten Stufe Stufe 1 und blendet in sechs Stufen aus, über denselben
//! Audio-Thread wie Stummschalten und Knopf. Die gewählte Stufe
//! (`volume_level`) bleibt dabei unverändert und gilt wieder, sobald
//! ausdrücklich abgespielt wird; nach dem Stopp bleibt der Ausgang still.
//!
//! Ausblenden ([`fade_percent`]): sechs hörbare Stufen von Stufe 1 bis eine
//! feste Spanne von ≈ 24 dB darunter, danach stumm (0 %). Annahme zur
//! Abbildung (Linux-Treiber `wm8960.c`, Datenblatt): `Speaker Playback
//! Volume` hat die Rohwerte 0..127 mit 1 dB je Schritt (127 = +6 dB, 121 =
//! 0 dB), unter 48 ist der Ausgang stumm; `amixer sset Speaker N%` (ohne
//! `-M`) setzt den Rohwert linear auf N % von 127. 1 % ≈ 1,27 dB, die
//! Spanne also [`SPEAKER_FADE_SPAN_PCT`] = 19 %, nie unter
//! [`SPEAKER_FADE_MIN_PCT`] = 40 % (≈ Rohwert 51, knapp über stumm). Gleiche
//! Prozent-Schritte sind damit gleiche dB-Schritte (≈ 4,8 dB). Bluetooth
//! (noch ohne Audio-Stack, siehe unten): PipeWire-Lautstärken sind kubisch,
//! −24 dB ≈ Faktor 0,4 auf den Prozentwert, nie unter 5 % (`BT_RANGE`).
//!
//! Umsetzung über den ALSA-Mixer des WM8960, Regler `Speaker`, per
//! `amixer`-Aufruf in einem eigenen Thread. Begründung gegen das `alsa`-Crate:
//! keine neue C-Bibliothek (libasound) im Sysroot, in CI und im
//! zigbuild-Fallback; Lautstärke ändert sich selten (Knopfdruck, Folgenwechsel),
//! ein Prozessstart (~10 ms) im Hintergrund stört nicht; `amixer` ist durch
//! Migration 0003 ohnehin installiert und `cassetto-audio.sh` stellt denselben
//! Regler. Der WM8960 hat keinen Stumm-Schalter, stumm = `Speaker` 0 %
//! (wie die alte Mello).
//!
//! Ausgänge: `Speaker` (WM8960) und `Bluetooth`. Die Stufen tragen beide
//! Werte (Bluetooth wie die alte Mello: 20/40/65 %, Lautsprecher 88/94/98 %).
//! Ton über Bluetooth braucht einen Audio-Stack mit A2DP (PipeWire +
//! WirePlumber + bluez-Plugin), den es auf dem Gerät noch nicht gibt
//! ([`BT_AUDIO_ROUTING`] = false, docs/entwicklung.md „Bluetooth-Ton“): Bis dahin bleibt
//! der Ausgang auch mit verbundenem Kopfhörer der Lautsprecher.

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use cassetto_library::VolumeLevel;
use cassetto_library::settings::BT_RANGE;
use cassetto_player::AudioGate;
use cassetto_player::player::SLEEP_FADE_STEPS;

pub const WM8960_CARD: &str = "wm8960soundcard";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    Speaker,
    /// Bluetooth-Kopfhörer/-Lautsprecher (A2DP)
    Bluetooth,
}

/// Gibt es einen Weg, den Ton auf Bluetooth zu schicken? Noch nicht: Die
/// Musikquelle (Soloist) spielt über ALSA direkt auf den WM8960. Kommt
/// PipeWire dazu, schaltet [`output_for`] auf Bluetooth um, sobald ein
/// Kopfhörer verbunden ist, und ein PipeWire-Mixer stellt dessen Lautstärke.
pub const BT_AUDIO_ROUTING: bool = false;

/// Ausgang für den aktuellen Zustand (verbundener Bluetooth-Kopfhörer).
pub fn output_for(bt_audio_connected: bool) -> Output {
    if bt_audio_connected && BT_AUDIO_ROUTING {
        Output::Bluetooth
    } else {
        Output::Speaker
    }
}

pub trait Mixer: Send {
    fn set_percent(&mut self, output: Output, percent: u8) -> Result<(), String>;
}

/// `amixer -c wm8960soundcard sset Speaker N%`
pub struct Amixer {
    pub card: String,
}

impl Mixer for Amixer {
    fn set_percent(&mut self, output: Output, percent: u8) -> Result<(), String> {
        let control = match output {
            Output::Speaker => "Speaker",
            Output::Bluetooth => {
                // ohne Audio-Stack nichts zu stellen (siehe BT_AUDIO_ROUTING);
                // kein Fehler, sonst wiederholte der Audio-Thread endlos
                log::debug!("Bluetooth-Lautstärke {percent} %: kein Bluetooth-Mixer");
                return Ok(());
            }
        };
        let out = std::process::Command::new("amixer")
            .args([
                "-q",
                "-c",
                &self.card,
                "sset",
                control,
                &format!("{percent}%"),
            ])
            .output()
            .map_err(|e| format!("amixer: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(format!(
                "amixer {}: {}",
                out.status,
                String::from_utf8_lossy(&out.stderr).trim()
            ))
        }
    }
}

/// Ohne Audio-Hardware (Mac, Pi ohne HAT): nur loggen.
pub struct NullMixer;

impl Mixer for NullMixer {
    fn set_percent(&mut self, output: Output, percent: u8) -> Result<(), String> {
        log::debug!("Lautstärke (ohne Mixer): {output:?} {percent} %");
        Ok(())
    }
}

/// Passender Mixer für dieses Gerät.
pub fn detect_mixer() -> Box<dyn Mixer> {
    let cards = std::fs::read_to_string("/proc/asound/cards").unwrap_or_default();
    if cards.contains(&format!("[{WM8960_CARD}")) {
        log::info!("Lautstärke über amixer, Karte {WM8960_CARD}, Regler Speaker");
        Box::new(Amixer {
            card: WM8960_CARD.into(),
        })
    } else {
        log::info!("Kein WM8960 gefunden: Lautstärke wird nur geloggt");
        Box::new(NullMixer)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VolumeState {
    pub levels: [VolumeLevel; 3],
    /// 0..=2
    pub level: u8,
    pub output: Output,
    pub muted: bool,
    /// Einschlafhörbuch: Stufe 1 in Sechsteln (6 = voll, 0 = still) statt
    /// `level`; `None` = gewählte Stufe
    pub sleep: Option<u8>,
}

impl VolumeState {
    /// Wert für den Mixer.
    pub fn target(&self) -> (Output, u8) {
        let pct = |l: VolumeLevel| match self.output {
            Output::Speaker => l.speaker,
            Output::Bluetooth => l.bt,
        };
        let v = match self.sleep {
            _ if self.muted => 0,
            Some(n) => fade_percent(pct(self.levels[0]), self.fade_floor(), n),
            None => pct(self.levels[self.level.min(2) as usize]),
        };
        (self.output, v)
    }

    /// Leisester hörbarer Wert beim Ausblenden (≈ 24 dB unter Stufe 1)
    fn fade_floor(&self) -> u8 {
        let full = match self.output {
            Output::Speaker => self.levels[0].speaker,
            Output::Bluetooth => self.levels[0].bt,
        };
        fade_floor(self.output, full)
    }
}

/// Ausblenden am Lautsprecher: so viel Prozent unter Stufe 1 (≈ 24 dB, siehe
/// oben) …
pub const SPEAKER_FADE_SPAN_PCT: u8 = 19;
/// … aber nie unter diesem Wert (darunter ist der WM8960 bald stumm)
pub const SPEAKER_FADE_MIN_PCT: u8 = 40;

/// Leisester hörbarer Wert beim Ausblenden für Stufe 1 = `full` %.
pub fn fade_floor(output: Output, full: u8) -> u8 {
    let floor = match output {
        Output::Speaker => full
            .saturating_sub(SPEAKER_FADE_SPAN_PCT)
            .max(SPEAKER_FADE_MIN_PCT),
        // kubisch: −24 dB ≈ 0,4 × Prozent
        Output::Bluetooth => ((full as u32 * 2 / 5) as u8).max(BT_RANGE.0),
    };
    floor.min(full)
}

/// Ausblenden: `n` von [`SLEEP_FADE_STEPS`]. 6 = Stufe 1 (`full`), 1 =
/// `floor`, dazwischen gleichmäßig in Mixer-Prozent; 0 = stumm.
pub fn fade_percent(full: u8, floor: u8, n: u8) -> u8 {
    let steps = SLEEP_FADE_STEPS;
    if n == 0 {
        return 0;
    }
    if n >= steps {
        return full;
    }
    let floor = floor.min(full);
    floor + ((full - floor) as u32 * (n - 1) as u32 / (steps - 1) as u32) as u8
}

/// Erster neuer Versuch nach einem gescheiterten `amixer`, danach doppelt so
/// lange bis [`RETRY_MAX`]
const RETRY_FIRST: Duration = Duration::from_millis(100);
const RETRY_MAX: Duration = Duration::from_secs(5);

/// Wendet den jeweils neuesten Wert an. Scheitert der Mixer, wird derselbe
/// Wert wiederholt, bis er sitzt oder ein neuer kommt: Bliebe das Aufheben der
/// Stummschaltung hängen, wäre der Lautsprecher bis zum nächsten Wechsel stumm.
fn mixer_loop(mixer: &mut dyn Mixer, rx: &mpsc::Receiver<(Output, u8)>) {
    let mut last = None;
    let mut pending: Option<(Output, u8)> = None;
    let mut failures = 0u32;
    loop {
        let mut want = match pending {
            Some(p) => {
                let wait = RETRY_FIRST
                    .saturating_mul(1 << failures.saturating_sub(1).min(6))
                    .min(RETRY_MAX);
                match rx.recv_timeout(wait) {
                    Ok(w) => w,
                    Err(mpsc::RecvTimeoutError::Timeout) => p,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            }
            None => match rx.recv() {
                Ok(w) => w,
                Err(_) => return,
            },
        };
        // nur den neuesten Wert anwenden
        while let Ok(newer) = rx.try_recv() {
            want = newer;
        }
        if last == Some(want) {
            pending = None;
            continue;
        }
        match mixer.set_percent(want.0, want.1) {
            Ok(()) => {
                if failures > 0 {
                    log::info!("Lautstärke nach {failures} Fehlversuchen gesetzt");
                }
                log::info!("Lautstärke: {:?} {} %", want.0, want.1);
                last = Some(want);
                pending = None;
                failures = 0;
            }
            Err(e) => {
                if failures == 0 {
                    log::warn!("Lautstärke nicht gesetzt, versuche es weiter: {e}");
                }
                failures += 1;
                pending = Some(want);
            }
        }
    }
}

/// Lautstärke-Steuerung; teilbar zwischen UI- und Player-Thread.
#[derive(Clone)]
pub struct Volume {
    state: Arc<Mutex<VolumeState>>,
    tx: mpsc::Sender<(Output, u8)>,
}

impl Volume {
    /// `sleep`: gleich beim ersten Stellen die Lautstärke des
    /// Einschlafhörbuchs (nach einem Neustart mitten in der Nacht `Some(0)`:
    /// still, bis der Player weiß, dass nichts mehr spielt).
    pub fn start(
        mut mixer: Box<dyn Mixer>,
        levels: [VolumeLevel; 3],
        level: u8,
        sleep: Option<u8>,
    ) -> Self {
        let state = VolumeState {
            levels,
            level: level.min(2),
            output: Output::Speaker,
            muted: false,
            sleep,
        };
        let (tx, rx) = mpsc::channel::<(Output, u8)>();
        let spawned = thread::Builder::new()
            .name("audio".into())
            .spawn(move || mixer_loop(mixer.as_mut(), &rx));
        if let Err(e) = spawned {
            log::error!("Audio-Thread nicht startbar, Lautstärke bleibt: {e}");
        }
        let v = Self {
            state: Arc::new(Mutex::new(state)),
            tx,
        };
        v.apply();
        v
    }

    fn update(&self, f: impl FnOnce(&mut VolumeState)) {
        if let Ok(mut s) = self.state.lock() {
            f(&mut s);
        }
        self.apply();
    }

    fn apply(&self) {
        if let Ok(s) = self.state.lock() {
            let _ = self.tx.send(s.target());
        }
    }

    pub fn state(&self) -> VolumeState {
        *self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set_level(&self, level: u8) {
        self.update(|s| s.level = level.min(2));
    }

    /// Eltern-App (Phase 3) ändert die Stufen
    #[allow(dead_code)]
    pub fn set_levels(&self, levels: [VolumeLevel; 3]) {
        self.update(|s| s.levels = levels);
    }

    /// Bluetooth-Kopfhörer verbunden/getrennt. Nur bei einem Wechsel wird
    /// der Mixer neu gestellt.
    pub fn set_output(&self, output: Output) {
        if self.state().output != output {
            log::info!("Ausgang: {output:?}");
            self.update(|s| s.output = output);
        }
    }

    pub fn gate(&self) -> Box<dyn AudioGate> {
        Box::new(Gate(self.clone()))
    }
}

struct Gate(Volume);

impl AudioGate for Gate {
    fn set_muted(&self, muted: bool) {
        self.0.update(|s| s.muted = muted);
    }
    fn set_sleep_volume(&self, n: Option<u8>) {
        self.0.update(|s| s.sleep = n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cassetto_library::settings::DEFAULT_VOLUME_LEVELS;
    use std::time::{Duration, Instant};

    struct Recorder(Arc<Mutex<Vec<(Output, u8)>>>);

    impl Mixer for Recorder {
        fn set_percent(&mut self, output: Output, percent: u8) -> Result<(), String> {
            self.0.lock().unwrap().push((output, percent));
            Ok(())
        }
    }

    fn wait_for(log: &Arc<Mutex<Vec<(Output, u8)>>>, want: (Output, u8)) {
        let deadline = Instant::now() + Duration::from_secs(2);
        while log.lock().unwrap().last() != Some(&want) {
            assert!(
                Instant::now() < deadline,
                "{want:?} fehlt: {:?}",
                log.lock().unwrap()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn levels_cycle_and_map_to_speaker_percent() {
        let mut s = VolumeState {
            levels: DEFAULT_VOLUME_LEVELS,
            level: 0,
            output: Output::Speaker,
            muted: false,
            sleep: None,
        };
        let pcts: Vec<u8> = (0..3)
            .map(|l| {
                s.level = l;
                s.target().1
            })
            .collect();
        assert_eq!(pcts, [88, 94, 98]);
        s.output = Output::Bluetooth;
        assert_eq!(s.target(), (Output::Bluetooth, 65));
        s.muted = true;
        assert_eq!(s.target().1, 0);
    }

    #[test]
    fn bluetooth_output_waits_for_audio_stack() {
        assert_eq!(output_for(false), Output::Speaker);
        // ohne Audio-Stack bleibt der Lautsprecher, auch mit Kopfhörer
        assert_eq!(
            output_for(true),
            if BT_AUDIO_ROUTING {
                Output::Bluetooth
            } else {
                Output::Speaker
            }
        );
        // Bluetooth-Stufen der alten Mello, je Stufe eigener Wert
        let mut s = VolumeState {
            levels: DEFAULT_VOLUME_LEVELS,
            level: 0,
            output: Output::Bluetooth,
            muted: false,
            sleep: None,
        };
        let pcts: Vec<u8> = (0..3)
            .map(|l| {
                s.level = l;
                s.target().1
            })
            .collect();
        assert_eq!(pcts, [20, 40, 65]);
        // Ausgang wechseln stellt den Mixer mit dem Wert des neuen Ausgangs
        let log = Arc::new(Mutex::new(Vec::new()));
        let v = Volume::start(
            Box::new(Recorder(log.clone())),
            DEFAULT_VOLUME_LEVELS,
            2,
            None,
        );
        wait_for(&log, (Output::Speaker, 98));
        v.set_output(Output::Bluetooth);
        wait_for(&log, (Output::Bluetooth, 65));
        v.set_output(Output::Speaker);
        wait_for(&log, (Output::Speaker, 98));
        // Amixer: Bluetooth ist kein Fehler (kein endloses Wiederholen)
        let mut a = Amixer { card: "x".into() };
        assert!(a.set_percent(Output::Bluetooth, 40).is_ok());
    }

    /// Mixer, der die nächsten `fail` Aufrufe scheitern lässt.
    struct Flaky {
        log: Arc<Mutex<Vec<(Output, u8)>>>,
        fail: Arc<Mutex<u32>>,
    }

    impl Mixer for Flaky {
        fn set_percent(&mut self, output: Output, percent: u8) -> Result<(), String> {
            let mut f = self.fail.lock().unwrap();
            if *f > 0 {
                *f -= 1;
                return Err("amixer: Gerät belegt".into());
            }
            self.log.lock().unwrap().push((output, percent));
            Ok(())
        }
    }

    #[test]
    fn unmute_is_retried_when_amixer_fails() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let fail = Arc::new(Mutex::new(0));
        let v = Volume::start(
            Box::new(Flaky {
                log: log.clone(),
                fail: fail.clone(),
            }),
            DEFAULT_VOLUME_LEVELS,
            1,
            None,
        );
        wait_for(&log, (Output::Speaker, 94));
        let gate = v.gate();
        gate.set_muted(true);
        wait_for(&log, (Output::Speaker, 0));
        *fail.lock().unwrap() = 3;
        gate.set_muted(false);
        wait_for(&log, (Output::Speaker, 94));
        assert_eq!(*fail.lock().unwrap(), 0);
    }

    #[test]
    fn volume_applies_level_mute_and_restore() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let v = Volume::start(
            Box::new(Recorder(log.clone())),
            DEFAULT_VOLUME_LEVELS,
            1,
            None,
        );
        wait_for(&log, (Output::Speaker, 94));
        v.set_level(2);
        wait_for(&log, (Output::Speaker, 98));
        let gate = v.gate();
        gate.set_muted(true);
        wait_for(&log, (Output::Speaker, 0));
        // Stufe ändern, während stumm: bleibt stumm, danach neue Stufe
        v.set_level(0);
        gate.set_muted(false);
        wait_for(&log, (Output::Speaker, 88));
        assert_eq!(v.state().level, 0);
    }

    #[test]
    fn sleep_book_uses_level_one_fades_out_and_restores_the_chosen_level() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let v = Volume::start(
            Box::new(Recorder(log.clone())),
            DEFAULT_VOLUME_LEVELS,
            2,
            None,
        );
        wait_for(&log, (Output::Speaker, 98));
        let gate = v.gate();
        // Laden: stumm, Stufe 1 setzen, dann an → 88 % (Stufe 1), nie 98 %
        gate.set_muted(true);
        gate.set_sleep_volume(Some(6));
        wait_for(&log, (Output::Speaker, 0));
        gate.set_muted(false);
        wait_for(&log, (Output::Speaker, 88));
        let mut fade = Vec::new();
        for n in (0..=5).rev() {
            gate.set_sleep_volume(Some(n));
            let want = v.state().target();
            wait_for(&log, want);
            fade.push(want.1);
        }
        assert_eq!(
            fade,
            [84, 80, 76, 72, 69, 0],
            "≈ 24 dB in 6 Stufen, dann stumm"
        );
        gate.set_sleep_volume(None);
        wait_for(&log, (Output::Speaker, 98));
        assert_eq!(v.state().level, 2, "gewählte Stufe unverändert");
        // Bluetooth: zwischen Stufe 1 (20 %) und 5 %
        // nie unter 40 % am Lautsprecher, Spanne 19 %
        assert_eq!(fade_floor(Output::Speaker, 88), 69);
        assert_eq!(fade_floor(Output::Speaker, 50), 40);
        assert_eq!(fade_floor(Output::Speaker, 30), 30);
        // Bluetooth (kubisch): 20 % → 8 %, nie unter 5 %
        assert_eq!(fade_floor(Output::Bluetooth, 20), 8);
        assert_eq!(fade_floor(Output::Bluetooth, 10), 5);
        let bt: Vec<u8> = (0..=6).rev().map(|n| fade_percent(20, 8, n)).collect();
        assert_eq!(bt, [20, 17, 15, 12, 10, 8, 0]);
        // Neustart in der Nacht: von Anfang an still
        let log2 = Arc::new(Mutex::new(Vec::new()));
        let _v2 = Volume::start(
            Box::new(Recorder(log2.clone())),
            DEFAULT_VOLUME_LEVELS,
            1,
            Some(0),
        );
        wait_for(&log2, (Output::Speaker, 0));
        assert_eq!(log2.lock().unwrap().as_slice(), [(Output::Speaker, 0)]);
    }
}
