//! Simulierte Quelle: spielt „stumm“ in Echtzeit. Die Position läuft mit der
//! Uhr, Kapitel wechseln an ihren Grenzen, am Ende der letzten Kapitels hält
//! sie an (`Ended`). Ein Start dauert `load_delay` (wie bei Spotify, damit
//! „lädt“ sichtbar wird). `speed` > 1 lässt die Zeit schneller laufen
//! (Test-Abläufe auf dem Gerät).

use std::sync::Arc;

use super::{MusicSource, PlayRequest, SourceState, SourceStatus};
use crate::clock::Clock;

pub struct FakeSource {
    clock: Arc<dyn Clock>,
    load_delay_ms: u64,
    speed: f64,
    loaded: Option<Loaded>,
}

struct Loaded {
    durations: Vec<u64>,
    state: SourceState,
    /// Position in der Folge (ms ab Anfang) zum Zeitpunkt `anchor_mono`
    anchor_abs: u64,
    anchor_mono: u64,
    /// nur in `Loading`: ab dann spielt es
    ready_at: u64,
    /// in `Loading` pausiert: nach dem Laden pausiert bleiben
    paused_while_loading: bool,
}

impl Loaded {
    fn total(&self) -> u64 {
        self.durations.iter().sum()
    }

    fn offset(&self, track: usize) -> u64 {
        self.durations[..track.min(self.durations.len())]
            .iter()
            .sum()
    }

    fn locate(&self, abs: u64) -> (usize, u64) {
        let mut start = 0;
        for (i, d) in self.durations.iter().enumerate() {
            if abs < start + d {
                return (i, abs - start);
            }
            start += d;
        }
        let last = self.durations.len().saturating_sub(1);
        (last, self.durations.last().copied().unwrap_or(0))
    }
}

impl FakeSource {
    pub fn new(clock: Arc<dyn Clock>, load_delay_ms: u64, speed: f64) -> Self {
        Self {
            clock,
            load_delay_ms,
            speed: speed.max(0.01),
            loaded: None,
        }
    }

    /// Bringt den Zustand auf „jetzt“ (Laden fertig, Position, Ende).
    fn advance(&mut self) {
        let now = self.clock.mono_ms();
        let speed = self.speed;
        let Some(l) = self.loaded.as_mut() else {
            return;
        };
        if l.state == SourceState::Loading && now >= l.ready_at {
            l.anchor_mono = l.ready_at;
            l.state = if l.paused_while_loading {
                SourceState::Paused
            } else {
                SourceState::Playing
            };
        }
        if l.state == SourceState::Playing {
            let abs = l.anchor_abs + ((now.saturating_sub(l.anchor_mono)) as f64 * speed) as u64;
            l.anchor_abs = abs.min(l.total());
            l.anchor_mono = now;
            if abs >= l.total() {
                l.state = SourceState::Ended;
            }
        }
    }
}

impl MusicSource for FakeSource {
    fn kind(&self) -> &'static str {
        "fake"
    }

    fn load(&mut self, req: PlayRequest) {
        let now = self.clock.mono_ms();
        let mut durations: Vec<u64> = req.tracks.iter().map(|t| t.duration_ms.max(1)).collect();
        if durations.is_empty() {
            // Unbekannte Kapitel: eine Folge aus einem Kapitel à 45 min
            durations.push(45 * 60_000);
        }
        let mut l = Loaded {
            durations,
            state: SourceState::Loading,
            anchor_abs: 0,
            anchor_mono: now,
            ready_at: now + self.load_delay_ms,
            paused_while_loading: false,
        };
        let track = req.track_index.min(l.durations.len() - 1);
        l.anchor_abs = (l.offset(track) + req.position_ms).min(l.total());
        log::info!(
            "fake: lade {} ab Kapitel {} bei {} s",
            req.context_uri,
            track + 1,
            req.position_ms / 1000
        );
        self.loaded = Some(l);
        self.advance();
    }

    fn pause(&mut self) {
        self.advance();
        if let Some(l) = self.loaded.as_mut() {
            match l.state {
                SourceState::Playing => l.state = SourceState::Paused,
                SourceState::Loading => l.paused_while_loading = true,
                _ => {}
            }
        }
    }

    fn resume(&mut self) {
        self.advance();
        let now = self.clock.mono_ms();
        if let Some(l) = self.loaded.as_mut() {
            match l.state {
                SourceState::Paused => {
                    l.state = SourceState::Playing;
                    l.anchor_mono = now;
                }
                SourceState::Loading => l.paused_while_loading = false,
                _ => {}
            }
        }
    }

    fn seek(&mut self, track_index: usize, position_ms: u64) {
        self.advance();
        let now = self.clock.mono_ms();
        if let Some(l) = self.loaded.as_mut() {
            let track = track_index.min(l.durations.len() - 1);
            l.anchor_abs = (l.offset(track) + position_ms).min(l.total());
            l.anchor_mono = now;
            if l.state == SourceState::Ended {
                l.state = SourceState::Paused;
            }
        }
    }

    fn stop(&mut self) {
        self.loaded = None;
    }

    fn status(&mut self) -> SourceStatus {
        self.advance();
        let Some(l) = self.loaded.as_ref() else {
            return SourceStatus::idle();
        };
        let (track_index, position_ms) = l.locate(l.anchor_abs);
        SourceStatus {
            pending: false,
            state: l.state,
            track_index,
            position_ms,
            problem: None,
            hold_mute: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::ManualClock;
    use crate::source::TrackRef;

    fn req(durations: &[u64], track: usize, pos: u64) -> PlayRequest {
        PlayRequest {
            context_uri: "sample:x:1".into(),
            tracks: durations
                .iter()
                .enumerate()
                .map(|(i, d)| TrackRef {
                    uri: format!("t{i}"),
                    duration_ms: *d,
                })
                .collect(),
            track_index: track,
            position_ms: pos,
        }
    }

    #[test]
    fn loads_then_plays_in_real_time_across_chapters() {
        let clock = Arc::new(ManualClock::new(0));
        let mut s = FakeSource::new(clock.clone(), 500, 1.0);
        s.load(req(&[10_000, 10_000], 0, 9_000));
        assert_eq!(s.status().state, SourceState::Loading);
        clock.advance(500);
        let st = s.status();
        assert_eq!(
            (st.state, st.track_index, st.position_ms),
            (SourceState::Playing, 0, 9_000)
        );
        clock.advance(1_500);
        let st = s.status();
        assert_eq!((st.track_index, st.position_ms), (1, 500));
        s.pause();
        clock.advance(5_000);
        assert_eq!(s.status().position_ms, 500);
        s.resume();
        clock.advance(10_000);
        let st = s.status();
        assert_eq!(st.state, SourceState::Ended);
        assert_eq!((st.track_index, st.position_ms), (1, 10_000));
    }

    #[test]
    fn seek_and_speed() {
        let clock = Arc::new(ManualClock::new(0));
        let mut s = FakeSource::new(clock.clone(), 0, 10.0);
        s.load(req(&[60_000, 60_000, 60_000], 0, 0));
        clock.advance(1_000);
        assert_eq!(s.status().position_ms, 10_000);
        s.seek(2, 5_000);
        let st = s.status();
        assert_eq!((st.track_index, st.position_ms), (2, 5_000));
        s.stop();
        assert_eq!(s.status().state, SourceState::Idle);
    }
}
