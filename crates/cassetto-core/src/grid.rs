//! Reine Rechenlogik für das Folgen-Raster: welche Kacheln im Ladefenster
//! liegen, in welchem Slot des virtualisierten Models sie stehen und welche
//! Marken die Sprungleiste zeigt.
//!
//! Die Geometrie muss zu `ui/figure.slint` passen (Rand 44, Kachel 236,
//! Abstand 20, vorne 2 Spalten für "Weiterhören", 2 Reihen).

use std::ops::Range;

#[derive(Debug, Clone, Copy)]
pub struct GridGeometry {
    /// Linker Rand vor der ersten Spalte.
    pub edge: f32,
    pub tile: f32,
    pub gap: f32,
    /// Spalten vor der ersten Folge (die große "Weiterhören"-Kachel).
    pub lead_columns: u32,
    pub rows: u32,
}

pub const EPISODE_GRID: GridGeometry = GridGeometry {
    edge: 44.0,
    tile: 236.0,
    gap: 20.0,
    lead_columns: 2,
    rows: 2,
};

/// Bildschirmbreite des Geräts.
pub const SCREEN_WIDTH: f32 = 1280.0;

/// Feste Zeilenzahl des Folgen-Models in Slint. Statt aller Folgen (bis 156
/// Kacheln, alle beim Öffnen instanziiert) stehen nur die Kacheln des
/// Ladefensters im Model; Folge `i` liegt immer in Slot `i % SLOTS`. Beim
/// Wischen ändern sich so nur die Slots der Kacheln, die ins Fenster kommen
/// oder es verlassen; Slint legt dafür keine Elemente neu an.
/// Das Ladefenster umfasst höchstens 32 Kacheln (siehe Test
/// `window_size_stays_bounded`): 3 Bildschirmbreiten + eine Kachel =
/// 4076 px ≤ 16 Spalten à 256 px, 2 Reihen.
pub const SLOTS: usize = 32;

/// Slot einer Folge (0-basiert) im virtualisierten Model.
pub fn slot_of(index: usize) -> usize {
    index % SLOTS
}

/// Was sich beim Wechsel des Fensters von `old` auf `new` an den Slots ändert:
/// `(slot, Some(index))` = Slot zeigt jetzt Folge `index`,
/// `(slot, None)` = Slot wird leer. Slots, die gleich bleiben, fehlen.
/// Beide Fenster dürfen höchstens `SLOTS` lang sein.
pub fn slot_changes(old: Range<usize>, new: Range<usize>) -> Vec<(usize, Option<usize>)> {
    debug_assert!(old.len() <= SLOTS && new.len() <= SLOTS);
    let mut changes: Vec<(usize, Option<usize>)> = new
        .clone()
        .filter(|i| !old.contains(i))
        .map(|i| (slot_of(i), Some(i)))
        .collect();
    for i in old.filter(|i| !new.contains(i)) {
        let slot = slot_of(i);
        if !changes.iter().any(|&(s, _)| s == slot) {
            changes.push((slot, None));
        }
    }
    changes
}

impl GridGeometry {
    fn step(&self) -> f32 {
        self.tile + self.gap
    }

    /// Indizes (0-basiert) der Folgen, deren Kachel den Bereich
    /// `[scroll_x - viewport, scroll_x + 2 * viewport)` schneidet, also die
    /// sichtbaren Kacheln plus je eine Bildschirmbreite links und rechts.
    pub fn load_window(&self, scroll_x: f32, viewport: f32, count: usize) -> Range<usize> {
        let lo = scroll_x - viewport;
        let hi = scroll_x + 2.0 * viewport;
        let step = self.step();
        let lead = self.lead_columns as f32;
        let rows = self.rows as usize;
        let columns = count.div_ceil(rows);

        // Spalte c liegt bei edge + (lead + c) * step und ist `tile` breit.
        // Sichtbar, wenn x + tile > lo und x < hi.
        let first = ((lo - self.tile - self.edge) / step - lead).floor() + 1.0;
        let last_excl = ((hi - self.edge) / step - lead).ceil();
        let first = first.max(0.0) as usize;
        let last_excl = (last_excl.max(0.0) as usize).min(columns);
        if first >= last_excl {
            return 0..0;
        }
        (first * rows)..(last_excl * rows).min(count)
    }
}

/// Marken der Sprungleiste je Folgenzahl, wie `openChar` im Prototyp:
/// über 120 Folgen in 50er-, über 50 in 25er-, über 20 in 10er-Schritten.
/// Bis 20 Folgen gibt es keine Sprungleiste (nur die Marke 1).
pub fn jump_marks(count: u32) -> Vec<u32> {
    let step = match count {
        c if c > 120 => 50,
        c if c > 50 => 25,
        c if c > 20 => 10,
        _ => 0,
    };
    let mut marks = vec![1];
    if step > 0 {
        marks.extend((step..=count).step_by(step as usize));
    }
    marks
}

#[cfg(test)]
mod tests {
    use super::*;

    const G: GridGeometry = EPISODE_GRID;

    #[test]
    fn window_at_start_covers_two_screens_to_the_right() {
        // Spalte 7 liegt bei 44 + 9*256 = 2348 < 2560, Spalte 8 bei 2604.
        assert_eq!(G.load_window(0.0, SCREEN_WIDTH, 150), 0..16);
    }

    #[test]
    fn window_in_the_middle_includes_one_screen_left() {
        // scroll 2560: lo = 1280, hi = 5120
        // erste Spalte: 44 + (2+c)*256 + 236 > 1280 → c > 1.91 → 2
        // letzte: 44 + (2+c)*256 < 5120 → c < 17.83 → bis 17
        assert_eq!(G.load_window(2560.0, SCREEN_WIDTH, 150), 4..36);
    }

    #[test]
    fn window_is_clamped_to_count() {
        assert_eq!(G.load_window(0.0, SCREEN_WIDTH, 5), 0..5);
        assert_eq!(G.load_window(0.0, SCREEN_WIDTH, 0), 0..0);
        // Weit hinter dem Ende: nichts mehr sichtbar.
        assert_eq!(G.load_window(100_000.0, SCREEN_WIDTH, 12), 0..0);
    }

    #[test]
    fn window_near_end_reaches_last_episode() {
        // 156 Folgen = 78 Spalten; am Ende gescrollt
        let content = 2.0 * G.edge + (2 + 78) as f32 * 256.0 - G.gap + 24.0;
        let w = G.load_window(content - SCREEN_WIDTH, SCREEN_WIDTH, 156);
        assert_eq!(w.end, 156);
        assert!(w.start > 100);
    }

    #[test]
    fn window_size_stays_bounded() {
        for x in (0..40_000).step_by(97) {
            let w = G.load_window(x as f32, SCREEN_WIDTH, 156);
            assert!(w.len() <= 32, "Fenster bei {x}: {w:?}");
        }
    }

    #[test]
    fn slots_are_unique_within_any_window() {
        for x in (0..40_000).step_by(37) {
            let w = G.load_window(x as f32, SCREEN_WIDTH, 156);
            let mut seen = [false; SLOTS];
            for i in w {
                assert!(!seen[slot_of(i)], "Slot doppelt bei x = {x}");
                seen[slot_of(i)] = true;
            }
        }
    }

    /// Spielt Fensterwechsel auf einem Slot-Array nach und prüft, dass danach
    /// genau die Folgen des neuen Fensters in ihren Slots stehen.
    fn apply(slots: &mut [Option<usize>; SLOTS], old: Range<usize>, new: Range<usize>) {
        for (slot, idx) in slot_changes(old, new.clone()) {
            slots[slot] = idx;
        }
        for (slot, v) in slots.iter().enumerate() {
            match v {
                Some(i) => assert!(new.contains(i) && slot_of(*i) == slot),
                None => assert!(!new.clone().any(|i| slot_of(i) == slot)),
            }
        }
    }

    #[test]
    fn slot_changes_track_scrolling_and_jumps() {
        let mut slots = [None; SLOTS];
        let mut old = 0..0;
        // gleichmäßig wischen, zurück, dann große Sprünge
        let xs = (0..20_000)
            .step_by(113)
            .chain((0..20_000).rev().step_by(211))
            .chain([0, 12_000, 300, 19_500, 0]);
        for x in xs {
            let new = G.load_window(x as f32, SCREEN_WIDTH, 156);
            apply(&mut slots, old, new.clone());
            old = new;
        }
    }

    #[test]
    fn slot_changes_minimal_when_shifting_one_column() {
        // Fenster 4..36 → 6..38: zwei Folgen kommen dazu und belegen genau die
        // Slots der zwei, die gehen (4 und 5 ↔ 36 und 37).
        let c = slot_changes(4..36, 6..38);
        assert_eq!(c.len(), 2);
        assert!(c.contains(&(slot_of(36), Some(36))));
        assert!(c.contains(&(slot_of(37), Some(37))));
        // Fenster wird kürzer (Ende der Liste): frei werdende Slots werden geleert
        let c = slot_changes(120..152, 124..156);
        assert_eq!(c.len(), 4);
        let c = slot_changes(140..156, 144..156);
        assert_eq!(
            c,
            vec![
                (slot_of(140), None),
                (slot_of(141), None),
                (slot_of(142), None),
                (slot_of(143), None)
            ]
        );
        assert!(slot_changes(0..16, 0..16).is_empty());
    }

    #[test]
    fn jump_marks_per_count() {
        assert_eq!(jump_marks(92), [1, 25, 50, 75]);
        assert_eq!(jump_marks(148), [1, 50, 100]);
        assert_eq!(jump_marks(156), [1, 50, 100, 150]);
        assert_eq!(jump_marks(64), [1, 25, 50]);
        assert_eq!(jump_marks(104), [1, 25, 50, 75, 100]);
        assert_eq!(jump_marks(38), [1, 10, 20, 30]);
        assert_eq!(jump_marks(12), [1]);
        assert_eq!(jump_marks(20), [1]);
        assert_eq!(jump_marks(21), [1, 10, 20]);
        assert_eq!(jump_marks(50), [1, 10, 20, 30, 40, 50]);
        assert_eq!(jump_marks(120), [1, 25, 50, 75, 100]);
    }
}
