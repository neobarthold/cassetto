//! Speicher der Lampe, der auch ohne Strom hält: abwechselnd in mehrere Plätze.
//! Fällt beim Schreiben der Strom aus, ist der vorige Stand noch da.
//!
//! Ein Platz: Kennwort (4), Zähler (4), Länge (4), frei (4), Prüfsumme (16), Inhalt.
//! Es gilt der höchste Zähler mit richtiger Prüfsumme.

use alloc::vec;
use alloc::vec::Vec;

use sha2::{Digest, Sha256};

/// Größe eines Platzes
pub const SLOT: u32 = 8 * 1024;
/// So viel wird auf einmal gelöscht
pub const SECTOR: u32 = 4096;
const MAGIC: [u8; 4] = *b"CNL1";
const HEAD: usize = 32;
/// größter Inhalt
pub const DATA_MAX: usize = SLOT as usize - HEAD;

/// Zugriff auf den Bereich, Adressen ab seinem Anfang. Gelöscht ist alles `0xFF`.
pub trait Flash {
    type Error;
    fn read(&mut self, at: u32, to: &mut [u8]) -> Result<(), Self::Error>;
    fn erase(&mut self, from: u32, to: u32) -> Result<(), Self::Error>;
    /// `at` und Länge: Vielfache von 4
    fn write(&mut self, at: u32, data: &[u8]) -> Result<(), Self::Error>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failed<E> {
    TooLong,
    Flash(E),
    /// Gelesen wurde etwas anderes als geschrieben
    Mismatch,
}

pub struct Store {
    slots: u32,
    /// zuletzt benutzter Platz
    slot: u32,
    counter: u32,
}

impl Store {
    /// `size`: Größe des Bereichs. Dazu der neueste gültige Inhalt; `None`: noch
    /// nie etwas gespeichert.
    pub fn open<F: Flash>(flash: &mut F, size: u32) -> (Self, Option<Vec<u8>>) {
        let slots = size / SLOT;
        let mut store = Self {
            slots,
            slot: slots.saturating_sub(1),
            counter: 0,
        };
        let mut newest = None;
        for slot in 0..slots {
            if let Some((counter, data)) = read(flash, slot * SLOT)
                && (newest.is_none() || counter > store.counter)
            {
                (store.slot, store.counter) = (slot, counter);
                newest = Some(data);
            }
        }
        (store, newest)
    }

    pub fn save<F: Flash>(&mut self, flash: &mut F, data: &[u8]) -> Result<(), Failed<F::Error>> {
        let image = pack(self.counter + 1, data).ok_or(Failed::TooLong)?;
        // zählt auch nach einem Fehler: nie zwei Plätze mit derselben Nummer
        self.counter += 1;
        // auch nach einem Fehler weiterrücken: Der Platz könnte kaputt sein. Den
        // gültigen trifft es nie zuerst, er kommt als letzter wieder dran.
        self.slot = (self.slot + 1) % self.slots.max(1);
        let at = self.slot * SLOT;
        let end = at + (image.len() as u32).next_multiple_of(SECTOR);
        flash.erase(at, end).map_err(Failed::Flash)?;
        // der Kopf zuletzt: Vorher zählt der Platz nicht
        flash
            .write(at + HEAD as u32, &image[HEAD..])
            .map_err(Failed::Flash)?;
        flash.write(at, &image[..HEAD]).map_err(Failed::Flash)?;
        match read(flash, at) {
            Some((_, d)) if d == data => Ok(()),
            _ => Err(Failed::Mismatch),
        }
    }
}

fn digest(head: &[u8], data: &[u8]) -> [u8; 16] {
    let d = Sha256::new()
        .chain_update(head)
        .chain_update(data)
        .finalize();
    core::array::from_fn(|i| d[i])
}

/// Fertiger Platz mit diesem Inhalt. `None`: zu lang
pub fn pack(counter: u32, data: &[u8]) -> Option<Vec<u8>> {
    if data.len() > DATA_MAX {
        return None;
    }
    let mut out = vec![0xFF; (HEAD + data.len()).next_multiple_of(4)];
    out[..4].copy_from_slice(&MAGIC);
    out[4..8].copy_from_slice(&counter.to_le_bytes());
    out[8..12].copy_from_slice(&(data.len() as u32).to_le_bytes());
    let sum = digest(&out[..16], data);
    out[16..HEAD].copy_from_slice(&sum);
    out[HEAD..HEAD + data.len()].copy_from_slice(data);
    Some(out)
}

/// Zähler und Inhalt des Platzes ab `at`; `None`: leer oder beschädigt
pub fn read<F: Flash>(flash: &mut F, at: u32) -> Option<(u32, Vec<u8>)> {
    let mut head = [0; HEAD];
    flash.read(at, &mut head).ok()?;
    let word = |i: usize| u32::from_le_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]);
    let (counter, length) = (word(4), word(8) as usize);
    if head[..4] != MAGIC || length > DATA_MAX {
        return None;
    }
    let mut data = vec![0; length];
    flash.read(at + HEAD as u32, &mut data).ok()?;
    (digest(&head[..16], &data)[..] == head[16..]).then_some((counter, data))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: u32 = 4 * SLOT;

    /// Speicher im Kopf, dem nach `power` Bytes oder Löschungen der Strom ausgeht
    struct Chip {
        bytes: Vec<u8>,
        power: usize,
        erased: Vec<u32>,
        /// Byte, das sich nicht mehr beschreiben lässt
        stuck: Option<usize>,
        /// Lesen klappt gerade nicht
        blind: bool,
    }

    impl Chip {
        fn new() -> Self {
            Self {
                bytes: vec![0xFF; SIZE as usize],
                power: usize::MAX,
                erased: vec![0; (SIZE / SECTOR) as usize],
                stuck: None,
                blind: false,
            }
        }
    }

    impl Flash for Chip {
        type Error = ();

        fn read(&mut self, at: u32, to: &mut [u8]) -> Result<(), ()> {
            let at = at as usize;
            to.copy_from_slice(self.bytes.get(at..at + to.len()).ok_or(())?);
            if self.blind { Err(()) } else { Ok(()) }
        }

        fn erase(&mut self, from: u32, to: u32) -> Result<(), ()> {
            assert!(from.is_multiple_of(SECTOR) && to.is_multiple_of(SECTOR) && from < to);
            for s in from / SECTOR..to / SECTOR {
                self.power = self.power.checked_sub(1).ok_or(())?;
                self.erased[s as usize] += 1;
                let at = (s * SECTOR) as usize;
                self.bytes[at..at + SECTOR as usize].fill(0xFF);
            }
            Ok(())
        }

        fn write(&mut self, at: u32, data: &[u8]) -> Result<(), ()> {
            assert!(at.is_multiple_of(4) && data.len().is_multiple_of(4));
            for (i, d) in data.iter().enumerate() {
                self.power = self.power.checked_sub(1).ok_or(())?;
                // Flash kann nur Bits löschen
                if self.stuck != Some(at as usize + i) {
                    self.bytes[at as usize + i] &= d;
                }
            }
            Ok(())
        }
    }

    fn newest(chip: &mut Chip) -> Option<Vec<u8>> {
        Store::open(chip, SIZE).1
    }

    #[test]
    fn keeps_the_newest_and_uses_every_slot() {
        let mut chip = Chip::new();
        assert_eq!(newest(&mut chip), None);
        for i in 0..40_u8 {
            // jedes Mal wie nach einem Neustart
            let (mut s, before) = Store::open(&mut chip, SIZE);
            assert_eq!(before, i.checked_sub(1).map(|v| vec![v; 100 + v as usize]));
            s.save(&mut chip, &vec![i; 100 + i as usize]).unwrap();
        }
        // nur so viel löschen wie nötig, reihum
        assert_eq!(chip.erased, [10, 0, 10, 0, 10, 0, 10, 0]);
    }

    #[test]
    fn a_power_cut_at_any_moment_keeps_the_old_or_the_new() {
        let (old, new) = (vec![1; 90], vec![2; 5000]);
        let mut base = Chip::new();
        let mut s = Store::open(&mut base, SIZE).0;
        for _ in 0..6 {
            s.save(&mut base, &old).unwrap();
        }
        let mut seen = [0, 0];
        for power in 0..5100 {
            let mut chip = Chip {
                bytes: base.bytes.clone(),
                power,
                ..Chip::new()
            };
            let done = Store::open(&mut chip, SIZE).0.save(&mut chip, &new);
            chip.power = usize::MAX;
            let after = newest(&mut chip).unwrap();
            assert_eq!(after == new, done.is_ok(), "{power}");
            assert!(after == new || after == old, "{power}");
            seen[usize::from(after == new)] += 1;
            // und danach geht es normal weiter
            Store::open(&mut chip, SIZE)
                .0
                .save(&mut chip, b"weiter")
                .unwrap();
            assert_eq!(newest(&mut chip).unwrap(), b"weiter");
        }
        assert!(seen[0] > 5000 && seen[1] > 50, "{seen:?}");
    }

    #[test]
    fn damage_and_oversize_are_noticed() {
        let mut chip = Chip::new();
        let mut s = Store::open(&mut chip, SIZE).0;
        s.save(&mut chip, b"alt").unwrap();
        s.save(&mut chip, b"neu").unwrap();
        chip.bytes[SLOT as usize + HEAD] ^= 1;
        assert_eq!(newest(&mut chip).unwrap(), b"alt");
        assert_eq!(
            s.save(&mut chip, &[0; DATA_MAX + 1]),
            Err(Failed::TooLong),
            "ohne etwas zu löschen"
        );
        s.save(&mut chip, &[7; DATA_MAX]).unwrap();
        assert_eq!(newest(&mut chip).unwrap(), [7; DATA_MAX]);
        // eine kaputte Stelle fällt beim Speichern auf, der alte Stand bleibt, und
        // der nächste Versuch nimmt den nächsten Platz
        chip.stuck = Some(3 * SLOT as usize + HEAD + 40);
        assert_eq!(s.save(&mut chip, &[8; 100]), Err(Failed::Mismatch));
        assert_eq!(newest(&mut chip).unwrap(), [7; DATA_MAX]);
        s.save(&mut chip, &[8; 100]).unwrap();
        assert_eq!(newest(&mut chip).unwrap(), [8; 100]);
        // geschrieben, aber nicht zurückgelesen: Danach zählt trotzdem der neuere
        chip.blind = true;
        assert_eq!(s.save(&mut chip, b"9"), Err(Failed::Mismatch));
        chip.blind = false;
        s.save(&mut chip, b"10").unwrap();
        assert_eq!(newest(&mut chip).unwrap(), b"10");
    }
}
