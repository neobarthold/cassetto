//! Lichtlabor – Aussehen des Aufstehlichts, in den Einstellungen am Gerät:
//! Form, Farbe, Farbstärke, Größe, Beleuchtungsstufe und Effekt für zwei
//! Zustände („Zu früh“ und „Aufstehen“) einstellen, nachts vom Bett aus.
//! Das Ergebnis ist eine dauerhafte Einstellung (`wake_look` in der Tabelle
//! `settings`, [`cassetto_library::settings::WakeLook`]); sie legt fest, wie das
//! künftige Aufstehlicht aussieht. Jede Änderung schreibt eine Zeile
//! `LICHTLABOR …` ins Log und wird gespeichert (Schieberegler: beim
//! Loslassen bzw. bei −/+, nicht je Zwischenwert). „Standard“ setzt den
//! aktiven Zustand mit zweitem Tippen auf die Vorgabe zurück.
//!
//! Das Display ist ein LCD mit einer Hintergrundbeleuchtung: Schwarz glimmt
//! mit, was nachts taugt, hängt von Pixelfarbe UND Beleuchtungsstufe ab.
//! Farbstärke (1..100 %) und Beleuchtung (1..`max_brightness`, nie 0) sind
//! Schieberegler; die Stufe wirkt sofort
//! ([`crate::power::Backlight::set_level`]), geschrieben wird nur, wenn sich
//! die Zahl ändert. Merken und sicheres Zurückstellen der Stufe (auch nach
//! einem Absturz) teilt sich das Labor mit dem Aufstehlicht
//! ([`crate::dimmer::Dimmer`], `<App-Daten>/backlight-restore`). Ohne
//! Beleuchtung (Mac) wird nichts geschrieben, der Regler läuft dann über
//! 1..31.
//!
//! Solange das Labor offen ist, schläft das Display nicht ein und die
//! Einstellungen schließen nicht von selbst (`main.rs` `sleep_tick`,
//! `settings.rs` `settings_tick`).
//!
//! Oberfläche: `ui/lightlab.slint`.

use std::rc::Rc;
use std::time::Duration;

use cassetto_library::settings::{KEY_WAKE_LOOK, WAKE_STRENGTH, WakeLook, WakeSlot};
use slint::{Color, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};

use crate::dimmer::After;
use crate::{App, LabRow, LabSlot, LabView};

/// Namen der beiden Zustände (Slots)
pub const SLOT_NAMES: [&str; 2] = ["Zu früh", "Aufstehen"];

/// Zeilen der Bedienung, Reihenfolge = [`Param`]
pub const PARAM_NAMES: [&str; 6] = ["Form", "Farbe", "Stärke", "Größe", "Beleuchtung", "Effekt"];

/// Formen; die letzte heißt je Zustand „Mond“ bzw. „Sonne“ ([`shape_name`])
pub const SHAPES: [&str; 6] = [
    "Fläche",
    "Rahmen",
    "Streifen",
    "Verlauf",
    "Punkt",
    "Mond/Sonne",
];
pub const SHAPE_SKY: usize = 5;

pub const COLORS: [(&str, u32); 8] = [
    ("Grün", 0x22E36B),
    ("Mint", 0x2FE0B0),
    ("Gelbgrün", 0xA6E22E),
    ("Gelb", 0xFFC93C),
    ("Orange", 0xFF8A1F),
    ("Rot", 0xFF2D2D),
    ("Rosa", 0xFF5C8A),
    ("Lila", 0xBD65FC),
];

/// Farbstärke in Prozent (RGB × Faktor auf Schwarz)
pub const STRENGTH_MIN: u32 = WAKE_STRENGTH.0;
pub const STRENGTH_MAX: u32 = WAKE_STRENGTH.1;

pub const SIZES: [&str; 3] = ["Klein", "Mittel", "Groß"];

/// Beleuchtung ohne Gerät (Mac) und Bezug der Vorgaben: Touch Display 2 hat
/// `max_brightness` 31. Kleinste Stufe 1: Bei 0 wäre der Bildschirm ganz
/// aus, und niemand käme mehr an die Bedienung.
pub use cassetto_library::settings::{
    WAKE_LEVEL_MIN as LEVEL_MIN, WAKE_LEVEL_REF as LEVEL_REF, clamp_level, rescale_level as rescale,
};

pub const EFFECTS: [&str; 2] = ["Ruhig", "Atmen"];

/// „Ablauf“: so lange „Zu früh“, dann so lange der Übergang
pub const SEQ_FIRST: Duration = Duration::from_secs(8);
pub const SEQ_FADE: Duration = Duration::from_secs(3);
/// Takt des Ablaufs (Beleuchtung schrittweise nachführen)
const SEQ_TICK: Duration = Duration::from_millis(100);

/// Bildschirmhöhe (Verlauf: Anteil der Höhe)
const SCREEN_H: f32 = 720.0;

/// Labor ohne Berührung so lange offen: dann Einstellungen schließen,
/// Beleuchtung zurück (vergessenes Labor bleibt nicht die ganze Nacht dunkel)
pub const IDLE_CLOSE: Duration = Duration::from_secs(45 * 60);

// ---------- Maße der Bedienung (lightlab.slint, demo.rs) ----------

/// Bedienfeld: links oben, Breite
pub const PANEL: (f32, f32, f32) = (100.0, 120.0, 1080.0);
/// Innenabstand links im Feld; Chips und Regler beginnen bei `ROW_X + CHIPS_X`
pub const ROW_X: f32 = 24.0;
pub const CHIPS_X: f32 = 182.0;
const CHIP_H: f32 = 64.0;
/// Regler-Zeilen sind höher: Berührfläche über die ganze Zeile
const SLIDER_H: f32 = 72.0;
const ROW_GAP: f32 = 6.0;
const ROWS_Y: f32 = 14.0;
/// Regler: Spur ab `SLIDER_TRACK.0` (in der Zeile), Breite, Griff
pub const SLIDER_TRACK: (f32, f32, f32) = (262.0, 548.0, 56.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Param {
    Shape = 0,
    Color = 1,
    Strength = 2,
    Size = 3,
    Level = 4,
    Effect = 5,
}

pub const PARAMS: [Param; 6] = [
    Param::Shape,
    Param::Color,
    Param::Strength,
    Param::Size,
    Param::Level,
    Param::Effect,
];

impl Param {
    pub fn from_index(i: i32) -> Option<Self> {
        usize::try_from(i).ok().and_then(|i| PARAMS.get(i).copied())
    }

    /// Schieberegler statt Chips
    pub fn is_slider(self) -> bool {
        matches!(self, Self::Strength | Self::Level)
    }

    /// Anzahl der Chips (Regler: 0)
    pub fn choices(self) -> usize {
        match self {
            Self::Shape => SHAPES.len(),
            Self::Color => COLORS.len(),
            Self::Size => SIZES.len(),
            Self::Effect => EFFECTS.len(),
            Self::Strength | Self::Level => 0,
        }
    }

    /// Breite der Chips dieser Zeile (gleich breit je Zeile, damit
    /// `CASSETTO_DEMO=lightlab` die Stellen ausrechnen kann)
    pub fn chip_width(self) -> f32 {
        match self {
            Self::Shape => 130.0,
            Self::Color => 80.0,
            Self::Size | Self::Effect => 150.0,
            Self::Strength | Self::Level => 0.0,
        }
    }

    /// Lage der Zeile im Bedienfeld: oben, Höhe
    pub fn row_y_h(self) -> (f32, f32) {
        let h = |p: Param| if p.is_slider() { SLIDER_H } else { CHIP_H };
        let y = PARAMS[..self as usize]
            .iter()
            .fold(ROWS_Y, |y, &p| y + h(p) + ROW_GAP);
        (y, h(self))
    }
}

/// Unterkante der letzten Zeile im Feld (Zusammenfassung darunter, y 452)
#[cfg(test)]
fn rows_bottom() -> f32 {
    let (y, h) = Param::Effect.row_y_h();
    y + h
}

/// Werte eines Zustands: Chips als Index in die Tabellen oben, Farbstärke in
/// Prozent, Beleuchtung als Gerätestufe (bezogen auf [`Lab::max`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub shape: usize,
    pub color: usize,
    pub strength: u32,
    pub size: usize,
    pub level: u32,
    pub effect: usize,
}

impl From<WakeSlot> for Slot {
    fn from(s: WakeSlot) -> Self {
        Self {
            shape: s.shape,
            color: s.color,
            strength: s.strength,
            size: s.size,
            level: s.level,
            effect: s.effect,
        }
    }
}

impl From<Slot> for WakeSlot {
    fn from(s: Slot) -> Self {
        Self {
            shape: s.shape,
            color: s.color,
            strength: s.strength,
            size: s.size,
            level: s.level,
            effect: s.effect,
        }
    }
}

impl Slot {
    /// Vorgaben (bezogen auf [`LEVEL_REF`], [`WakeSlot::default_for`]):
    /// „Zu früh“ Mond, Rot, 66 %, Groß, Beleuchtung 7, Ruhig; „Aufstehen“
    /// Verlauf, Grün, 73 %, Mittel, Beleuchtung 10, Atmen.
    pub fn default_for(slot: usize) -> Self {
        WakeSlot::default_for(slot).into()
    }

    pub fn get(&self, p: Param) -> u32 {
        match p {
            Param::Shape => self.shape as u32,
            Param::Color => self.color as u32,
            Param::Strength => self.strength,
            Param::Size => self.size as u32,
            Param::Level => self.level,
            Param::Effect => self.effect as u32,
        }
    }

    /// Wert setzen. Regler werden auf ihren Bereich geklemmt (`max`:
    /// höchste Beleuchtungsstufe), Chips außerhalb der Wahl ignoriert.
    /// `false`: unverändert.
    pub fn set(&mut self, p: Param, v: i64, max: u32) -> bool {
        let v = match p {
            Param::Strength => clamp_strength(v),
            Param::Level => clamp_level(v, max),
            _ if v < 0 || v as usize >= p.choices() => return false,
            _ => v as u32,
        };
        if self.get(p) == v {
            return false;
        }
        match p {
            Param::Shape => self.shape = v as usize,
            Param::Color => self.color = v as usize,
            Param::Strength => self.strength = v,
            Param::Size => self.size = v as usize,
            Param::Level => self.level = v,
            Param::Effect => self.effect = v as usize,
        }
        true
    }

    /// −/+ an einem Regler (je ±1, an den Grenzen bleibt der Wert).
    pub fn nudge(&mut self, p: Param, delta: i64, max: u32) -> bool {
        p.is_slider() && self.set(p, self.get(p) as i64 + delta, max)
    }

    /// Fertige Farbe: Farbe × Stärke auf Schwarz
    pub fn tint(&self) -> (u8, u8, u8) {
        dim(COLORS[self.color].1, self.strength)
    }

    /// Maß der Form in px (siehe [`extent_px`])
    pub fn extent(&self) -> f32 {
        extent_px(self.shape, self.size)
    }
}

pub fn clamp_strength(v: i64) -> u32 {
    v.clamp(STRENGTH_MIN as i64, STRENGTH_MAX as i64) as u32
}

/// Name der Form; die letzte ist im Zustand „Zu früh“ ein Mond, sonst eine
/// Sonne.
pub fn shape_name(slot: usize, shape: usize) -> &'static str {
    match (shape, slot) {
        (SHAPE_SKY, 0) => "Mond",
        (SHAPE_SKY, _) => "Sonne",
        (s, _) => SHAPES[s],
    }
}

/// `0xRRGGBB` × `percent` / 100, gerundet.
pub fn dim(rgb: u32, percent: u32) -> (u8, u8, u8) {
    let f = |c: u32| ((c * percent + 50) / 100).min(255) as u8;
    (f((rgb >> 16) & 0xff), f((rgb >> 8) & 0xff), f(rgb & 0xff))
}

/// Maß der Form je Größe (Klein, Mittel, Groß) in px: Rahmen Breite,
/// Streifen Höhe, Verlauf Höhe (30/55/90 % von 720), Punkt Radius, Mond/Sonne
/// Durchmesser. Fläche: 0 (ganzer Bildschirm).
pub fn extent_px(shape: usize, size: usize) -> f32 {
    let size = size.min(2);
    match shape {
        1 => [24.0, 56.0, 110.0][size],
        2 => [60.0, 130.0, 240.0][size],
        3 => [0.30, 0.55, 0.90][size] * SCREEN_H,
        4 => [120.0, 220.0, 340.0][size],
        SHAPE_SKY => [200.0, 320.0, 460.0][size],
        _ => 0.0,
    }
}

/// Zusammenfassung für Anzeige und Log, z. B. „Zu früh: Verlauf · Rot ·
/// 40 % · Mittel · Beleuchtung 2/31 · Ruhig“. `controllable`: Beleuchtung
/// lässt sich hier steuern.
pub fn summary(slot: usize, s: &Slot, max: u32, controllable: bool) -> String {
    format!(
        "{}: {} · {} · {} % · {} · Beleuchtung {}/{max}{} · {}",
        SLOT_NAMES[slot.min(1)],
        shape_name(slot, s.shape),
        COLORS[s.color].0,
        s.strength,
        SIZES[s.size],
        s.level,
        if controllable {
            ""
        } else {
            " (hier nicht steuerbar)"
        },
        EFFECTS[s.effect],
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// Bedienung sichtbar, Licht des aktiven Zustands dahinter
    #[default]
    Controls = 0,
    /// nur das Licht, Berührung zeigt die Bedienung wieder
    Preview = 1,
    /// „Zu früh“ → Übergang → „Aufstehen“, Berührung beendet
    Sequence = 2,
}

/// Stand des Ablaufs nach `t_ms`: Übergang begonnen (Licht blendet zu
/// „Aufstehen“), Beleuchtungsstufe (in ganzen Stufen von `from` nach `to`),
/// fertig.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeqState {
    pub fading: bool,
    pub level: u32,
    pub done: bool,
}

pub fn sequence_at(t_ms: u64, from: u32, to: u32) -> SeqState {
    let first = SEQ_FIRST.as_millis() as u64;
    let fade = SEQ_FADE.as_millis() as u64;
    if t_ms < first {
        return SeqState {
            fading: false,
            level: from,
            done: false,
        };
    }
    let k = t_ms - first;
    if k >= fade {
        return SeqState {
            fading: true,
            level: to,
            done: true,
        };
    }
    // gerundet (halbe Stufe weg von `from`)
    let (f, t) = (from as i64, to as i64);
    let level = f + ((t - f) * k as i64 * 2 + fade as i64 * (t - f).signum()) / (2 * fade as i64);
    SeqState {
        fading: true,
        level: level as u32,
        done: false,
    }
}

/// Zustand des Labors. Die Werte beider Zustände kommen beim Start aus der
/// Einstellung `wake_look` ([`Lab::from_look`]) und gehen bei jeder Änderung
/// dorthin zurück ([`Lab::look`]); der Rest lebt nur im Speicher.
#[derive(Debug)]
pub struct Lab {
    pub slots: [Slot; 2],
    pub active: usize,
    pub mode: Mode,
    pub open: bool,
    /// Ablauf: Licht blendet zu „Aufstehen“
    pub fading: bool,
    /// Beginn des Ablaufs (ms, `App::mono_ms`)
    pub seq_start: u64,
    /// höchste Beleuchtungsstufe, auf die sich `Slot::level` bezieht
    /// (`max_brightness`; ohne Beleuchtung [`LEVEL_REF`])
    pub max: u32,
    /// Beleuchtung lässt sich steuern (Zurückschreiben gesichert,
    /// [`crate::dimmer::Dimmer`])
    pub controllable: bool,
    /// letzte echte Berührung im Labor (ms, `App::mono_ms`; [`IDLE_CLOSE`])
    pub last_touch: u64,
    /// „Standard“ einmal getippt: Zustand und Zeitpunkt (ms); das zweite
    /// Tippen binnen [`crate::menu::CONFIRM`] setzt zurück
    pub reset_armed: Option<(usize, u64)>,
}

impl Default for Lab {
    fn default() -> Self {
        Self {
            slots: [Slot::default_for(0), Slot::default_for(1)],
            active: 0,
            mode: Mode::Controls,
            open: false,
            fading: false,
            seq_start: 0,
            max: LEVEL_REF,
            controllable: false,
            last_touch: 0,
            reset_armed: None,
        }
    }
}

impl Lab {
    /// Labor mit gespeichertem Aussehen; die Stufen beziehen sich auf dessen
    /// `level_max` (beim Betreten auf das Panel umgerechnet, [`Lab::set_max`]).
    pub fn from_look(look: &WakeLook) -> Self {
        Self {
            slots: look.slots.map(Slot::from),
            max: look.level_max.max(LEVEL_MIN),
            ..Self::default()
        }
    }

    /// Aussehen zum Speichern (Stufen bezogen auf [`Lab::max`]).
    pub fn look(&self) -> WakeLook {
        WakeLook {
            slots: self.slots.map(WakeSlot::from),
            level_max: self.max,
        }
    }

    /// Aktiven Zustand auf die Vorgabe (umgerechnet auf [`Lab::max`])
    /// setzen. `true`: geändert.
    pub fn reset_active(&mut self) -> bool {
        let mut d = Slot::default_for(self.active);
        d.level = rescale(d.level, LEVEL_REF, self.max);
        let changed = self.slots[self.active] != d;
        self.slots[self.active] = d;
        changed
    }

    /// „Standard“ getippt: erstes Tippen fragt nach, zweites (binnen
    /// [`crate::menu::CONFIRM`], im selben Zustand) bestätigt.
    pub fn tap_reset(&mut self, now: u64) -> bool {
        if self.reset_armed(now) {
            self.reset_armed = None;
            true
        } else {
            self.reset_armed = Some((self.active, now));
            false
        }
    }

    pub fn reset_armed(&self, now: u64) -> bool {
        self.reset_armed.is_some_and(|(slot, t)| {
            slot == self.active && now.saturating_sub(t) < crate::menu::CONFIRM.as_millis() as u64
        })
    }

    /// Höchste Stufe des Geräts übernehmen; die Stufen beider Zustände
    /// werden proportional umgerechnet (Vorgaben beziehen sich auf 31).
    pub fn set_max(&mut self, max: u32) {
        let max = max.max(LEVEL_MIN);
        if max == self.max {
            return;
        }
        for s in &mut self.slots {
            s.level = rescale(s.level, self.max, max);
        }
        self.max = max;
    }

    pub fn set(&mut self, p: Param, v: i64) -> bool {
        let (active, max) = (self.active, self.max);
        self.slots[active].set(p, v, max)
    }

    pub fn nudge(&mut self, p: Param, delta: i64) -> bool {
        let (active, max) = (self.active, self.max);
        self.slots[active].nudge(p, delta, max)
    }

    /// Sichtbarer Anteil von „Aufstehen“ (0 = „Zu früh“, 1 = „Aufstehen“)
    pub fn mix(&self) -> f32 {
        match self.mode {
            Mode::Sequence if self.fading => 1.0,
            Mode::Sequence => 0.0,
            _ => self.active as f32,
        }
    }

    pub fn summary_of(&self, slot: usize) -> String {
        summary(slot, &self.slots[slot], self.max, self.controllable)
    }

    pub fn summary(&self) -> String {
        self.summary_of(self.active)
    }

    /// Anzeige rechts neben dem Regler: „7/31“ bzw. „35 %“
    pub fn value_text(&self, p: Param) -> String {
        let s = &self.slots[self.active];
        match p {
            Param::Strength => format!("{} %", s.strength),
            Param::Level => format!("{}/{}", s.level, self.max),
            _ => String::new(),
        }
    }

    /// Bereich eines Reglers
    pub fn range(&self, p: Param) -> (u32, u32) {
        match p {
            Param::Strength => (STRENGTH_MIN, STRENGTH_MAX),
            Param::Level => (LEVEL_MIN, self.max),
            _ => (0, 0),
        }
    }
}

/// Licht eines Zustands für Slint (Lichtlabor und Aufstehlicht).
pub fn slot_view(s: &Slot) -> LabSlot {
    LabSlot {
        shape: s.shape as i32,
        tint: rgb(s.tint()),
        dot: full(s.color),
        extent: s.extent(),
        breathe: s.effect == 1,
    }
}

fn rgb(c: (u8, u8, u8)) -> Color {
    Color::from_rgb_u8(c.0, c.1, c.2)
}

fn full(color: usize) -> Color {
    rgb(dim(COLORS[color].1, 100))
}

/// Zeilen der Bedienung, einmal angelegt: Spätere Änderungen gehen per
/// `set_row_data` in dieselben Models. Ein neues Model würde die Zeilen neu
/// aufbauen, und ein Regler verlöre mitten im Ziehen den Finger.
pub fn new_rows() -> Rc<VecModel<LabRow>> {
    let strings = |v: &[&str]| {
        ModelRc::new(VecModel::from(
            v.iter().map(|s| SharedString::from(*s)).collect::<Vec<_>>(),
        ))
    };
    let rows = PARAMS
        .iter()
        .map(|&p| {
            let (y, h) = p.row_y_h();
            LabRow {
                label: PARAM_NAMES[p as usize].into(),
                chips: match p {
                    Param::Shape => strings(&SHAPES),
                    Param::Size => strings(&SIZES),
                    Param::Effect => strings(&EFFECTS),
                    _ => strings(&[]),
                },
                swatches: ModelRc::new(VecModel::from(if p == Param::Color {
                    (0..COLORS.len()).map(full).collect()
                } else {
                    vec![]
                })),
                chip_w: p.chip_width(),
                y,
                h,
                slider: p.is_slider(),
                ..Default::default()
            }
        })
        .collect::<Vec<_>>();
    Rc::new(VecModel::from(rows))
}

// ---------- Anbindung an die App ----------

impl App {
    pub fn lab_is_open(&self) -> bool {
        self.lab.borrow().open
    }

    /// Echte Berührung im Labor (Display-Schlaf und [`IDLE_CLOSE`]).
    fn lab_touch(&self) {
        self.note_activity();
        self.lab.borrow_mut().last_touch = self.mono_ms();
    }

    /// Labor offen und [`IDLE_CLOSE`] lang nicht berührt?
    pub fn lab_idle(&self) -> bool {
        let lab = self.lab.borrow();
        lab.open && self.mono_ms().saturating_sub(lab.last_touch) >= IDLE_CLOSE.as_millis() as u64
    }

    /// Lichtlabor betreten (Kachel in der Übersicht).
    pub fn lab_enter(&self) {
        {
            let mut lab = self.lab.borrow_mut();
            if lab.open {
                return;
            }
            lab.open = true;
            lab.mode = Mode::Controls;
            lab.fading = false;
            lab.reset_armed = None;
            lab.last_touch = self.mono_ms();
            let bl = self.backlight.borrow();
            if let Some(b) = bl.as_ref() {
                lab.set_max(b.max_level().unwrap_or(LEVEL_REF));
            }
            // Stufe merken und sichern (gemeinsam mit dem Aufstehlicht)
            lab.controllable = self
                .dimmer
                .borrow_mut()
                .begin(
                    "LICHTLABOR",
                    bl.as_ref(),
                    self.backlight_restore_file.as_deref(),
                )
                .is_ok();
            log::info!(
                "LICHTLABOR geöffnet{}",
                if lab.controllable {
                    ""
                } else {
                    " (Beleuchtung hier nicht steuerbar)"
                }
            );
        }
        self.lab_apply_active_level();
        self.lab_refresh();
        self.lab_log();
    }

    /// Labor verlassen (Zurück, Schließen, Programmende): Beleuchtung zurück,
    /// Datei löschen. Ohne offenes Labor nichts.
    pub fn lab_exit(&self, why: &str) {
        self.lab_timer.stop();
        // Regler verschwindet ohne Loslassen (Programmende, Schließen nach
        // langer Pause mit liegendem Finger): gezogenen Wert trotzdem sichern
        self.lab_save();
        {
            let mut lab = self.lab.borrow_mut();
            if !lab.open {
                return;
            }
            lab.open = false;
            lab.mode = Mode::Controls;
            lab.fading = false;
        }
        log::info!("LICHTLABOR verlassen ({why})");
        self.dimmer.borrow_mut().end(
            self.backlight.borrow_mut().as_mut(),
            self.backlight_restore_file.as_deref(),
            After::On,
            why,
        );
    }

    pub fn lab_slot(&self, slot: i32) {
        self.lab_touch();
        let slot = slot.clamp(0, 1) as usize;
        {
            let mut lab = self.lab.borrow_mut();
            if lab.active == slot {
                return;
            }
            lab.active = slot;
        }
        self.lab_apply_active_level();
        self.lab_refresh();
        self.lab_log();
    }

    /// Chip gewählt.
    pub fn lab_pick(&self, param: i32, value: i32) {
        if self.lab_change(param, |lab, p| lab.set(p, value as i64)) {
            self.lab_log();
            self.lab_save();
        }
    }

    /// Regler gezogen: live, aber ohne Logzeile (die kommt beim Loslassen).
    pub fn lab_slide(&self, param: i32, value: i32) {
        self.lab_change(param, |lab, p| p.is_slider() && lab.set(p, value as i64));
    }

    /// Regler losgelassen.
    pub fn lab_slide_end(&self, _param: i32) {
        self.lab_touch();
        self.lab_log();
        self.lab_save();
    }

    /// −/+ neben einem Regler.
    pub fn lab_nudge(&self, param: i32, delta: i32) {
        if self.lab_change(param, |lab, p| lab.nudge(p, delta.signum() as i64)) {
            self.lab_log();
            self.lab_save();
        }
    }

    /// „Standard“: erstes Tippen zeigt „Wirklich?“, zweites (binnen
    /// [`crate::menu::CONFIRM`]) setzt den aktiven Zustand auf die Vorgabe
    /// zurück und speichert.
    pub fn lab_reset(&self) {
        self.lab_touch();
        let now = self.mono_ms();
        if !self.lab.borrow_mut().tap_reset(now) {
            self.lab_refresh();
            Timer::single_shot(crate::menu::CONFIRM + Duration::from_millis(50), || {
                crate::with_app(|a| {
                    if a.lab_is_open() {
                        a.lab_refresh()
                    }
                })
            });
            return;
        }
        let (changed, name) = {
            let mut lab = self.lab.borrow_mut();
            (lab.reset_active(), SLOT_NAMES[lab.active])
        };
        log::info!(
            "LICHTLABOR „{name}“ auf Standard{}",
            if changed { "" } else { " (war schon Standard)" }
        );
        self.lab_apply_active_level();
        self.lab_refresh();
        self.lab_log();
        self.lab_save();
    }

    /// Aussehen als Einstellung `wake_look` speichern, wenn es sich vom
    /// gespeicherten unterscheidet. Gilt sofort für `lib.settings`;
    /// geschrieben über den Wiedergabe-Thread wie `home_layout` (dessen
    /// Verbindung schreibt).
    fn lab_save(&self) {
        let look = self.lab.borrow().look();
        if self.lib.borrow().settings.wake_look == look {
            return;
        }
        self.lib.borrow_mut().settings.wake_look = look;
        self.player
            .send(cassetto_player::player::Command::SaveSetting(
                KEY_WAKE_LOOK.into(),
                look.to_json(),
            ));
        log::info!("LICHTLABOR gespeichert");
    }

    /// Aussehen von außen setzen und speichern (`CASSETTO_DEMO=lightlab` stellt
    /// so den Ausgangszustand wieder her). Stufen werden auf die jetzige
    /// höchste Stufe des Labors umgerechnet.
    pub fn lab_set_look(&self, look: &WakeLook) {
        {
            let mut lab = self.lab.borrow_mut();
            let max = lab.max;
            let mut fresh = Lab::from_look(look);
            fresh.set_max(max);
            lab.slots = fresh.slots;
            lab.reset_armed = None;
        }
        if self.lab_is_open() {
            self.lab_apply_active_level();
            self.lab_refresh();
        }
        self.lab_save();
    }

    /// Wert ändern, Beleuchtung nachführen, Ansicht auffrischen. `true`:
    /// geändert.
    fn lab_change(&self, param: i32, f: impl FnOnce(&mut Lab, Param) -> bool) -> bool {
        self.lab_touch();
        let Some(p) = Param::from_index(param) else {
            return false;
        };
        if !f(&mut self.lab.borrow_mut(), p) {
            return false;
        }
        if p == Param::Level {
            self.lab_apply_active_level();
        }
        self.lab_refresh();
        true
    }

    /// „Vorschau“: Bedienung aus, nur das Licht.
    pub fn lab_preview(&self) {
        self.lab_touch();
        self.lab.borrow_mut().mode = Mode::Preview;
        log::info!("LICHTLABOR Vorschau: {}", self.lab.borrow().summary());
        self.lab_refresh();
    }

    /// „Ablauf“: „Zu früh“ [`SEQ_FIRST`], Übergang [`SEQ_FADE`], dann
    /// „Aufstehen“ bis zur Berührung.
    pub fn lab_run(&self) {
        self.lab_touch();
        let first = {
            let mut lab = self.lab.borrow_mut();
            lab.mode = Mode::Sequence;
            lab.fading = false;
            lab.seq_start = self.mono_ms();
            log::info!(
                "LICHTLABOR Ablauf startet: {} → {}",
                lab.summary_of(0),
                lab.summary_of(1)
            );
            lab.slots[0].level
        };
        self.lab_set_level(first);
        self.lab_refresh();
        self.lab_timer.start(TimerMode::Repeated, SEQ_TICK, || {
            crate::with_app(|a| a.lab_tick())
        });
    }

    fn lab_tick(&self) {
        let (state, fading_before) = {
            let lab = self.lab.borrow();
            if !lab.open || lab.mode != Mode::Sequence {
                drop(lab);
                self.lab_timer.stop();
                return;
            }
            let t = self.mono_ms().saturating_sub(lab.seq_start);
            let (from, to) = (lab.slots[0].level, lab.slots[1].level);
            (sequence_at(t, from, to), lab.fading)
        };
        if state.fading && !fading_before {
            self.lab.borrow_mut().fading = true;
            log::info!("LICHTLABOR Ablauf: Übergang zu „Aufstehen“");
            self.lab_refresh();
        }
        self.lab_set_level(state.level);
        if state.done {
            self.lab_timer.stop();
            log::info!("LICHTLABOR Ablauf: „Aufstehen“ erreicht");
        }
    }

    /// Berührung in Vorschau oder Ablauf: Bedienung wieder zeigen (die
    /// Berührung löst sonst nichts aus).
    pub fn lab_controls(&self) {
        self.lab_touch();
        self.lab_timer.stop();
        let was = {
            let mut lab = self.lab.borrow_mut();
            let was = lab.mode;
            lab.mode = Mode::Controls;
            lab.fading = false;
            was
        };
        if was == Mode::Sequence {
            log::info!("LICHTLABOR Ablauf beendet (Berührung)");
        } else if was == Mode::Preview {
            log::info!("LICHTLABOR Vorschau beendet (Berührung)");
        }
        self.lab_apply_active_level();
        self.lab_refresh();
    }

    fn lab_apply_active_level(&self) {
        let level = {
            let lab = self.lab.borrow();
            lab.slots[lab.active].level
        };
        self.lab_set_level(level);
    }

    /// Beleuchtung setzen, nur bei Änderung der Zahl (nie 0).
    fn lab_set_level(&self, level: u32) {
        if !self.lab.borrow().controllable {
            return;
        }
        self.dimmer
            .borrow_mut()
            .set(self.backlight.borrow_mut().as_mut(), level, false);
    }

    fn lab_log(&self) {
        log::info!("LICHTLABOR {}", self.lab.borrow().summary());
    }

    /// Ansicht auffrischen. Die Zeilen bleiben dieselben Models (siehe
    /// [`new_rows`]), nur ihre Werte ändern sich.
    pub fn lab_refresh(&self) {
        let lab = self.lab.borrow();
        let active = lab.active;
        let s = &lab.slots[active];
        for (i, &p) in PARAMS.iter().enumerate() {
            let Some(mut row) = self.lab_rows.row_data(i) else {
                continue;
            };
            let (min, max) = lab.range(p);
            let (selected, value) = if p.is_slider() {
                (-1, s.get(p) as i32)
            } else {
                (s.get(p) as i32, 0)
            };
            let text = lab.value_text(p);
            if p == Param::Shape {
                // letzte Form: „Mond“ bzw. „Sonne“ je Zustand
                let name = SharedString::from(shape_name(active, SHAPE_SKY));
                if row.chips.row_data(SHAPE_SKY).as_ref() != Some(&name) {
                    row.chips.set_row_data(SHAPE_SKY, name);
                }
            }
            if row.selected != selected
                || row.value != value
                || row.min != min as i32
                || row.max != max as i32
                || row.value_text != text
            {
                row.selected = selected;
                row.value = value;
                row.min = min as i32;
                row.max = max as i32;
                row.value_text = text.into();
                self.lab_rows.set_row_data(i, row);
            }
        }
        let slot_view = |i: usize| slot_view(&lab.slots[i]);
        let view = LabView {
            reset_armed: lab.reset_armed(self.mono_ms()),
            active: active as i32,
            mode: lab.mode as i32,
            mix: lab.mix(),
            fade: lab.mode == Mode::Sequence && lab.fading,
            a: slot_view(0),
            b: slot_view(1),
            rows: ModelRc::from(self.lab_rows.clone()),
            summary: lab.summary().into(),
        };
        drop(lab);
        self.ui().set_lab(view);
    }
}

/// Slint-Callbacks des Lichtlabors anbinden.
pub fn connect(ui: &crate::MainWindow) {
    ui.on_lab_slot(|i| crate::with_app(|a| a.lab_slot(i)));
    ui.on_lab_pick(|p, v| crate::with_app(|a| a.lab_pick(p, v)));
    ui.on_lab_slide(|p, v| crate::with_app(|a| a.lab_slide(p, v)));
    ui.on_lab_slide_end(|p| crate::with_app(|a| a.lab_slide_end(p)));
    ui.on_lab_nudge(|p, d| crate::with_app(|a| a.lab_nudge(p, d)));
    ui.on_lab_preview(|| crate::with_app(|a| a.lab_preview()));
    ui.on_lab_run(|| crate::with_app(|a| a.lab_run()));
    ui.on_lab_controls(|| crate::with_app(|a| a.lab_controls()));
    ui.on_lab_reset(|| crate::with_app(|a| a.lab_reset()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_plan() {
        let lab = Lab::default();
        assert_eq!(
            summary(0, &lab.slots[0], 31, true),
            "Zu früh: Mond · Rot · 66 % · Groß · Beleuchtung 7/31 · Ruhig"
        );
        assert_eq!(
            summary(1, &lab.slots[1], 31, true),
            "Aufstehen: Verlauf · Grün · 73 % · Mittel · Beleuchtung 10/31 · Atmen"
        );
        assert_eq!(
            lab.summary(),
            "Zu früh: Mond · Rot · 66 % · Groß · Beleuchtung 7/31 (hier nicht steuerbar) · Ruhig"
        );
        assert_eq!(
            lab.look(),
            WakeLook::default(),
            "Vorgabe = gespeicherte Vorgabe"
        );
    }

    /// Tabellen hier (Anzeige) und Schlüssel in cassetto-library (gespeichert)
    /// gehören Stelle für Stelle zusammen.
    #[test]
    fn tables_match_the_stored_keys() {
        use cassetto_library::settings::{WAKE_COLORS, WAKE_EFFECTS, WAKE_SHAPES, WAKE_SIZES};
        let key = |s: &str| {
            s.to_lowercase()
                .replace('ä', "ae")
                .replace('ö', "oe")
                .replace('ü', "ue")
                .replace('ß', "ss")
        };
        let mut shapes: Vec<String> = SHAPES.iter().map(|s| key(s)).collect();
        shapes[SHAPE_SKY] = "himmel".into();
        assert_eq!(shapes, WAKE_SHAPES);
        let colors: Vec<String> = COLORS.iter().map(|c| key(c.0)).collect();
        assert_eq!(colors, WAKE_COLORS);
        let sizes: Vec<String> = SIZES.iter().map(|s| key(s)).collect();
        assert_eq!(sizes, WAKE_SIZES);
        let effects: Vec<String> = EFFECTS.iter().map(|s| key(s)).collect();
        assert_eq!(effects, WAKE_EFFECTS);
    }

    #[test]
    fn look_roundtrip_and_reset() {
        let mut lab = Lab {
            active: 1,
            ..Lab::default()
        };
        assert!(lab.set(Param::Color, 3));
        assert!(lab.set(Param::Level, 20));
        let look = lab.look();
        assert_eq!(look.level_max, 31);
        assert_eq!(look.slots[1].color, 3);
        assert_eq!(WakeLook::parse(&look.to_json()), look);
        let again = Lab::from_look(&look);
        assert_eq!(again.slots, lab.slots);
        assert_eq!(
            (again.active, again.mode, again.open),
            (0, Mode::Controls, false)
        );
        // gespeichert auf einem anderen Panel: beim Betreten umgerechnet
        let mut other = Lab::from_look(&WakeLook {
            level_max: 255,
            ..WakeLook::default()
        });
        assert_eq!(other.max, 255);
        other.set_max(31);
        assert_eq!(other.slots[0].level, 1, "7/255 → 1/31");
        // Standard: nur der aktive Zustand, umgerechnet auf max
        assert!(lab.reset_active());
        assert_eq!(lab.slots[1], Slot::default_for(1));
        assert!(!lab.reset_active(), "schon Standard");
        lab.set_max(255);
        lab.active = 0;
        assert!(lab.set(Param::Strength, 5));
        assert!(lab.reset_active());
        assert_eq!(lab.slots[0].level, 58, "7/31 auf 255");
        assert_eq!(lab.slots[0].strength, 66);
    }

    #[test]
    fn reset_needs_a_second_tap() {
        let confirm = crate::menu::CONFIRM.as_millis() as u64;
        let mut lab = Lab::default();
        assert!(!lab.tap_reset(1000));
        assert!(lab.reset_armed(1000 + confirm - 1));
        assert!(lab.tap_reset(1000 + confirm - 1));
        assert!(!lab.reset_armed(1000 + confirm - 1), "verbraucht");
        // zu spät: fragt erneut
        assert!(!lab.tap_reset(10_000));
        assert!(!lab.reset_armed(10_000 + confirm));
        assert!(!lab.tap_reset(10_000 + confirm));
        // anderer Zustand: zählt nicht als zweites Tippen
        lab.active = 1;
        assert!(!lab.reset_armed(10_000 + confirm + 1));
        assert!(!lab.tap_reset(10_000 + confirm + 1));
        assert!(lab.tap_reset(10_000 + confirm + 2));
    }

    #[test]
    fn chips_check_range_and_change() {
        let mut s = Slot::default_for(0);
        assert!(!s.set(Param::Color, 5, 31), "unverändert");
        assert!(s.set(Param::Color, 0, 31));
        assert!(!s.set(Param::Color, 8, 31), "außerhalb");
        assert!(!s.set(Param::Color, -1, 31));
        assert!(!s.set(Param::Effect, 2, 31));
        assert!(!s.nudge(Param::Shape, 1, 31), "−/+ nur an Reglern");
        assert!(
            !s.set(Param::Shape, SHAPE_SKY as i64, 31),
            "Vorgabe ist Mond"
        );
        assert!(s.set(Param::Shape, 0, 31));
        assert!(s.set(Param::Shape, SHAPE_SKY as i64, 31));
        let first = |slot| {
            summary(slot, &s, 31, true)
                .split(" · ")
                .next()
                .unwrap()
                .to_string()
        };
        assert_eq!(first(0), "Zu früh: Mond");
        assert_eq!(first(1), "Aufstehen: Sonne");
        for (i, &p) in PARAMS.iter().enumerate() {
            assert_eq!(Param::from_index(i as i32), Some(p));
            assert_eq!(p.is_slider(), p.choices() == 0);
            // Chips passen in die Zeile (lightlab.slint: 850 px Platz)
            assert!(p.choices() as f32 * (p.chip_width() + 10.0) - 10.0 <= 850.0);
        }
        assert_eq!(Param::from_index(6), None);
        assert_eq!(Param::from_index(-1), None);
    }

    #[test]
    fn sliders_clamp_and_nudge_at_the_limits() {
        let mut s = Slot::default_for(0);
        // Farbstärke 1..100
        assert!(s.set(Param::Strength, 35, 31));
        assert_eq!(s.strength, 35);
        assert!(s.set(Param::Strength, 0, 31));
        assert_eq!(s.strength, 1, "nie 0 %");
        assert!(!s.nudge(Param::Strength, -1, 31), "an der Grenze");
        assert!(s.nudge(Param::Strength, 1, 31));
        assert_eq!(s.strength, 2);
        assert!(s.set(Param::Strength, 250, 31));
        assert_eq!(s.strength, 100);
        assert!(!s.nudge(Param::Strength, 1, 31));
        // Beleuchtung 1..max
        assert!(s.set(Param::Level, 4, 31));
        assert_eq!(s.level, 4);
        assert!(s.set(Param::Level, 0, 31));
        assert_eq!(s.level, 1, "nie 0");
        assert!(!s.nudge(Param::Level, -1, 31));
        assert!(s.set(Param::Level, 99, 31));
        assert_eq!(s.level, 31);
        assert!(!s.nudge(Param::Level, 1, 31));
        assert!(s.nudge(Param::Level, -1, 31));
        assert_eq!(s.level, 30);
        assert!(!s.set(Param::Level, 30, 31), "unverändert");
        assert_eq!(clamp_level(5, 0), 1, "ohne gültiges max");
        assert_eq!(clamp_strength(-7), 1);
    }

    #[test]
    fn lab_values_text_and_range() {
        let mut lab = Lab {
            active: 1,
            ..Lab::default()
        };
        assert_eq!(lab.value_text(Param::Strength), "73 %");
        assert_eq!(lab.value_text(Param::Level), "10/31");
        assert_eq!(lab.range(Param::Level), (1, 31));
        assert!(lab.nudge(Param::Level, 1));
        assert_eq!(lab.value_text(Param::Level), "11/31");
        assert_eq!(lab.slots[0].level, 7, "nur der aktive Zustand");
        assert_eq!(lab.range(Param::Strength), (1, 100));
    }

    #[test]
    fn color_times_strength() {
        assert_eq!(dim(0xFF2D2D, 100), (255, 45, 45));
        assert_eq!(dim(0xFF2D2D, 40), (102, 18, 18));
        assert_eq!(dim(0x22E36B, 10), (3, 23, 11));
        assert_eq!(dim(0x22E36B, 1), (0, 2, 1));
        assert_eq!(dim(0xFFFFFF, 0), (0, 0, 0));
        assert_eq!(Slot::default_for(0).tint(), (168, 30, 30));
    }

    #[test]
    fn extents_per_shape_and_size() {
        assert_eq!(extent_px(0, 2), 0.0);
        assert_eq!(extent_px(1, 0), 24.0);
        assert_eq!(extent_px(2, 2), 240.0);
        assert!((extent_px(3, 1) - 396.0).abs() < 0.01);
        assert_eq!(extent_px(4, 1), 220.0);
        assert_eq!(extent_px(SHAPE_SKY, 2), 460.0);
        assert_eq!(extent_px(4, 9), 340.0, "Größe begrenzt");
    }

    #[test]
    fn levels_rescale_to_another_max_brightness() {
        assert_eq!(rescale(2, 31, 31), 2);
        assert_eq!(rescale(1, 31, 255), 8);
        assert_eq!(rescale(31, 31, 255), 255);
        assert_eq!(rescale(15, 31, 100), 48);
        assert_eq!(rescale(1, 31, 7), 1, "mindestens 1");
        assert_eq!(rescale(31, 31, 7), 7);
        assert_eq!(rescale(40, 31, 31), 31, "höchstens max");
        assert_eq!(rescale(5, 0, 31), 5);
        let mut lab = Lab::default();
        lab.set_max(255);
        assert_eq!((lab.slots[0].level, lab.slots[1].level), (58, 82));
        assert_eq!(lab.range(Param::Level), (1, 255));
        assert_eq!(lab.value_text(Param::Level), "58/255");
        lab.set_max(255);
        assert_eq!(
            lab.slots[0].level, 58,
            "zweites Betreten rechnet nicht erneut"
        );
        lab.set_max(0);
        assert_eq!(lab.max, 1);
        assert_eq!(lab.slots[1].level, 1);
    }

    #[test]
    fn row_layout_fits_the_panel() {
        let mut last = 0.0;
        for &p in &PARAMS {
            let (y, h) = p.row_y_h();
            assert!(y >= last, "{p:?}");
            assert!(h >= if p.is_slider() { 72.0 } else { 64.0 });
            last = y + h;
        }
        assert_eq!(rows_bottom(), last);
        // Zusammenfassung (32) und Rand passen ins Feld (496 hoch)
        assert!(rows_bottom() + 8.0 + 32.0 + 12.0 <= 496.0);
    }

    #[test]
    fn sequence_steps_the_backlight() {
        let first = SEQ_FIRST.as_millis() as u64;
        let fade = SEQ_FADE.as_millis() as u64;
        let s = sequence_at(0, 2, 5);
        assert_eq!((s.fading, s.level, s.done), (false, 2, false));
        assert_eq!(sequence_at(first - 1, 2, 5).level, 2);
        let s = sequence_at(first, 2, 5);
        assert!(s.fading && !s.done);
        assert_eq!(s.level, 2);
        assert_eq!(sequence_at(first + fade / 2, 2, 5).level, 4);
        assert_eq!(sequence_at(first + fade - 1, 2, 5).level, 5);
        let s = sequence_at(first + fade, 2, 5);
        assert_eq!((s.fading, s.level, s.done), (true, 5, true));
        // abwärts und gleich, immer zwischen beiden Stufen
        let mut last = 15;
        for t in (first..=first + fade).step_by(100) {
            let l = sequence_at(t, 15, 3).level;
            assert!((3..=15).contains(&l) && l <= last, "{t}: {l}");
            last = l;
        }
        assert_eq!(last, 3);
        assert_eq!(sequence_at(first + 1000, 4, 4).level, 4);
    }

    #[test]
    fn mix_follows_mode() {
        let mut lab = Lab::default();
        assert_eq!(lab.mix(), 0.0);
        lab.active = 1;
        assert_eq!(lab.mix(), 1.0);
        lab.mode = Mode::Preview;
        assert_eq!(lab.mix(), 1.0);
        lab.mode = Mode::Sequence;
        assert_eq!(lab.mix(), 0.0, "Ablauf beginnt immer mit „Zu früh“");
        lab.fading = true;
        assert_eq!(lab.mix(), 1.0);
    }
}
