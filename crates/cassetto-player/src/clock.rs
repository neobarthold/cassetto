//! Zeitquelle, damit Player und simulierte Quelle in Tests ohne Warten laufen.

use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::time::Instant;

pub trait Clock: Send + Sync {
    /// Monotone Zeit in ms (beliebiger Nullpunkt).
    fn mono_ms(&self) -> u64;
    /// Wanduhr in Unix-Sekunden (für `updated_at` im Hörstand).
    fn unix_s(&self) -> i64;
}

pub struct SystemClock {
    start: Instant,
}

impl Default for SystemClock {
    fn default() -> Self {
        Self {
            start: Instant::now(),
        }
    }
}

impl Clock for SystemClock {
    fn mono_ms(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }
    fn unix_s(&self) -> i64 {
        cassetto_library::unix_now()
    }
}

/// Von Hand vorgestellte Uhr für Tests.
pub struct ManualClock {
    mono: AtomicU64,
    unix: AtomicI64,
}

impl ManualClock {
    pub fn new(unix_s: i64) -> Self {
        Self {
            mono: AtomicU64::new(1_000_000),
            unix: AtomicI64::new(unix_s),
        }
    }

    pub fn advance(&self, ms: u64) {
        let before = self.mono.fetch_add(ms, Ordering::SeqCst);
        // Wanduhr in ganzen Sekunden mitführen
        let secs = (before + ms) / 1000 - before / 1000;
        self.unix.fetch_add(secs as i64, Ordering::SeqCst);
    }

    pub fn set_unix(&self, unix_s: i64) {
        self.unix.store(unix_s, Ordering::SeqCst);
    }
}

impl Clock for ManualClock {
    fn mono_ms(&self) -> u64 {
        self.mono.load(Ordering::SeqCst)
    }
    fn unix_s(&self) -> i64 {
        self.unix.load(Ordering::SeqCst)
    }
}
