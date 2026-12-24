//! WLAN-Wächter: bringt den Cassetto zurück in ein bekanntes Netz.
//!
//! Wissen aus der alten Mello (`wifi_keeper.py`): NetworkManager gibt nach
//! einigen gescheiterten Versuchen von selbst auf (ein Router, der nach einem
//! Stromausfall langsam hochfährt, reicht dafür). Bis jemand erneut fragt,
//! bleibt der Cassetto offline, auch wenn das Netz längst wieder da ist. Deshalb:
//! offline länger als [`OFFLINE_GRACE`] → ausdrücklich verbinden lassen,
//! [`QUICK_TRIES`] Versuche am Stück (auf manchen Geräten kommt nur etwa jeder
//! zweite durch), danach alle [`RETRY_EVERY`] eine neue Runde. Während der
//! Einrichtung (Hotspot) hält der Wächter still.

use std::time::Duration;

/// so oft schaut der WLAN-Thread nach der Verbindung
pub const CHECK_EVERY: Duration = Duration::from_secs(15);
/// so lange darf NetworkManager es selbst versuchen
pub const OFFLINE_GRACE: Duration = Duration::from_secs(20);
/// Abstand zwischen zwei eigenen Runden (ab Ende der vorigen)
pub const RETRY_EVERY: Duration = Duration::from_secs(30);
/// Versuche je Runde
pub const QUICK_TRIES: u32 = 3;
/// Wartezeit je Versuch (NetworkManagers eigene Grenze liegt ähnlich)
pub const JOIN_WAIT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeeperAction {
    Nothing,
    /// eine Runde Verbindungsversuche starten
    Rejoin,
    /// Verbindung ist zurück (nach `offline_ms`)
    Restored {
        offline_ms: u64,
        rounds: u32,
    },
}

#[derive(Debug, Default)]
pub struct Keeper {
    offline_since: Option<u64>,
    /// Ende der letzten eigenen Runde
    last_round: Option<u64>,
    rounds: u32,
}

impl Keeper {
    /// Ein Blick auf die Verbindung (`now` in ms, monoton).
    /// `busy`: Einrichtung läuft (Hotspot), `has_saved`: es gibt bekannte Netze.
    pub fn check(&mut self, now: u64, online: bool, busy: bool, has_saved: bool) -> KeeperAction {
        if online {
            let Some(since) = self.offline_since.take() else {
                return KeeperAction::Nothing;
            };
            let rounds = std::mem::take(&mut self.rounds);
            self.last_round = None;
            return KeeperAction::Restored {
                offline_ms: now.saturating_sub(since),
                rounds,
            };
        }
        let since = *self.offline_since.get_or_insert(now);
        if busy || !has_saved {
            return KeeperAction::Nothing;
        }
        if now.saturating_sub(since) < OFFLINE_GRACE.as_millis() as u64 {
            return KeeperAction::Nothing;
        }
        if let Some(t) = self.last_round
            && now.saturating_sub(t) < RETRY_EVERY.as_millis() as u64
        {
            return KeeperAction::Nothing;
        }
        self.rounds += 1;
        KeeperAction::Rejoin
    }

    /// Runde zu Ende (zählt für den Abstand zur nächsten).
    pub fn round_done(&mut self, now: u64) {
        self.last_round = Some(now);
    }

    pub fn offline(&self) -> bool {
        self.offline_since.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_grace_then_retries_every_30s() {
        let mut k = Keeper::default();
        assert_eq!(k.check(0, true, false, true), KeeperAction::Nothing);
        assert_eq!(k.check(1_000, false, false, true), KeeperAction::Nothing);
        assert_eq!(k.check(15_000, false, false, true), KeeperAction::Nothing);
        assert_eq!(k.check(21_000, false, false, true), KeeperAction::Rejoin);
        k.round_done(60_000);
        assert_eq!(k.check(75_000, false, false, true), KeeperAction::Nothing);
        assert_eq!(k.check(90_000, false, false, true), KeeperAction::Rejoin);
        k.round_done(91_000);
        assert_eq!(
            k.check(100_000, true, false, true),
            KeeperAction::Restored {
                offline_ms: 99_000,
                rounds: 2
            }
        );
        assert!(!k.offline());
        assert_eq!(k.check(101_000, true, false, true), KeeperAction::Nothing);
    }

    #[test]
    fn quiet_during_setup_and_without_known_networks() {
        let mut k = Keeper::default();
        assert_eq!(k.check(0, false, true, true), KeeperAction::Nothing);
        assert_eq!(k.check(60_000, false, true, true), KeeperAction::Nothing);
        assert_eq!(k.check(61_000, false, false, false), KeeperAction::Nothing);
        // Einrichtung vorbei, lange offline: sofort eine Runde
        assert_eq!(k.check(62_000, false, false, true), KeeperAction::Rejoin);
    }
}
