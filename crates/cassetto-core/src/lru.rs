//! Kleiner LRU-Cache für dekodierte Cover. Bewusst schlicht: bei wenigen
//! Dutzend Einträgen ist ein linearer Suchlauf beim Verdrängen billiger als
//! eine verkettete Liste.

use std::collections::HashMap;
use std::hash::Hash;

pub struct Lru<K, V> {
    capacity: usize,
    tick: u64,
    entries: HashMap<K, (V, u64)>,
}

impl<K: Eq + Hash + Clone, V> Lru<K, V> {
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0);
        Self {
            capacity,
            tick: 0,
            entries: HashMap::with_capacity(capacity + 1),
        }
    }

    fn next_tick(&mut self) -> u64 {
        self.tick += 1;
        self.tick
    }

    /// Liefert den Wert und markiert ihn als zuletzt benutzt.
    pub fn get(&mut self, key: &K) -> Option<&V> {
        let t = self.next_tick();
        self.entries.get_mut(key).map(|e| {
            e.1 = t;
            &e.0
        })
    }

    pub fn contains(&self, key: &K) -> bool {
        self.entries.contains_key(key)
    }

    /// Fügt ein und verdrängt bei Bedarf den am längsten unbenutzten Eintrag.
    /// Gibt den verdrängten Schlüssel zurück.
    pub fn insert(&mut self, key: K, value: V) -> Option<K> {
        let t = self.next_tick();
        self.entries.insert(key, (value, t));
        if self.entries.len() <= self.capacity {
            return None;
        }
        let oldest = self
            .entries
            .iter()
            .min_by_key(|(_, (_, t))| *t)
            .map(|(k, _)| k.clone())?;
        self.entries.remove(&oldest);
        Some(oldest)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Behält nur Einträge, für die `keep` true liefert.
    pub fn retain(&mut self, mut keep: impl FnMut(&K) -> bool) {
        self.entries.retain(|k, _| keep(k));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_least_recently_used() {
        let mut c = Lru::new(2);
        assert_eq!(c.insert(1, "a"), None);
        assert_eq!(c.insert(2, "b"), None);
        assert_eq!(c.insert(3, "c"), Some(1));
        assert!(!c.contains(&1));
        assert_eq!(c.len(), 2);
    }

    #[test]
    fn get_refreshes_entry() {
        let mut c = Lru::new(2);
        c.insert(1, "a");
        c.insert(2, "b");
        assert_eq!(c.get(&1), Some(&"a"));
        assert_eq!(c.insert(3, "c"), Some(2));
        assert!(c.contains(&1));
        assert!(c.contains(&3));
    }

    #[test]
    fn reinsert_replaces_without_eviction() {
        let mut c = Lru::new(2);
        c.insert(1, "a");
        c.insert(2, "b");
        assert_eq!(c.insert(1, "A"), None);
        assert_eq!(c.get(&1), Some(&"A"));
        assert_eq!(c.len(), 2);
        assert_eq!(c.get(&9), None);
    }
}
