//! Nachtlicht: Einstellungen und Plan. Was leuchtet wann, für die nächsten 48 h
//! ([`steps`]), aus denselben Aufstehzeiten wie das Display ([`crate::wake`]).
//! Ausführen tut ihn die Lampe selbst (`cassetto_light::lamp`).
//!
//! Von oben nach unten, das Erste zählt:
//!
//! | Lage | Licht |
//! |---|---|
//! | von Hand geschaltet, bis zum nächsten Wechsel | aus bzw. eigenes Licht |
//! | Nacht | Rot 10 %, ruhig; „Rot in der Nacht“ aus: dunkel |
//! | Übergang ab der Aufstehzeit | Rot (oder Dunkel) blendet zu Grün |
//! | Aufstehen | Grün 40 %, atmet |
//! | eigenes Licht nach Zeitplan | wie eingestellt |
//! | sonst | aus |
//!
//! - Die **Nacht** beginnt zur festen Uhrzeit [`LampSettings::night`], früher,
//!   wenn am Display schon Rot ist („Jetzt starten“, „Rot vorher“). So heißt Rot
//!   überall dasselbe. Anders als das Sockellicht bleibt sie auch beim
//!   Einschlafhörbuch rot. Sie beginnt nie vor dem Ende von Grün.
//! - **„Heute aus“** streicht Rot und Grün dieses Morgens. Das eigene Licht endet
//!   trotzdem mit dem Beginn der Nacht und kommt erst am nächsten Abend wieder.
//!   War es nach „Jetzt starten“ schon früher rot, bleibt es an diesem Abend ganz
//!   weg ([`Inputs::no_own`]).
//! - **Zeitumstellung:** Fehlt eine Uhrzeit, zählt der erste Moment danach. Gibt es
//!   sie doppelt, beginnt die Nacht beim ersten Mal und Grün beim zweiten: nie zu
//!   früh grün.

use cassetto_light::plan::{Fade, HOURS, Kind, Look, Plan, Step};
use cassetto_light::scene::Effect;
use serde::{Deserialize, Serialize};

use crate::settings::WakeSettings;
use crate::wake::{self, Date, LocalTime, Twice, Zone, fade_secs, to_unix};

/// Rot in der Nacht und Grün am Morgen in Prozent, wie „Mittel“ am Sockellicht
pub const NIGHT_LEVEL: u32 = 10;
pub const MORNING_LEVEL: u32 = 40;
/// Grün atmet langsam
const MORNING_BREATH_S: u32 = 6;
const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];

/// Tempo des eigenen Lichts: Sekunden je Durchgang
pub const SECONDS_RANGE: (u32, u32) = (2, 30);
/// So oft gibt es auch ohne Änderung einen neuen Plan (Sekunden)
const RENEW_S: i64 = 3600;

/// Einstellungen einer Lampe (Eltern-App). Uhrzeiten in Minuten seit
/// Mitternacht.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LampSettings {
    /// folgt dem Aufstehlicht: Nacht und Grün
    pub follow: bool,
    /// Rot in der Nacht; aus: dunkel, Grün kommt trotzdem
    pub red: bool,
    /// Beginn der Nacht
    pub night: u32,
    /// eigenes Licht nach Zeitplan
    pub own: bool,
    pub own_from: u32,
    /// Ende des eigenen Lichts, nur ohne `follow` (sonst endet es mit dem Beginn
    /// der Nacht). Gleich `own_from`: rund um die Uhr
    pub own_until: u32,
    pub look: Look,
}

impl Default for LampSettings {
    fn default() -> Self {
        Self {
            follow: true,
            red: true,
            night: 19 * 60 + 30,
            own: true,
            own_from: 18 * 60 + 30,
            own_until: 22 * 60,
            look: Look {
                effect: Effect::Still,
                // warmes Weiß
                colors: vec![[0xff, 0xac, 0x5a]],
                level: 40,
                seconds: 6,
            },
        }
    }
}

/// Von Hand geschaltet: gilt bis zum nächsten Wechsel im Plan (Übergang und Grün
/// zählen als ein Licht), danach nie wieder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manual {
    /// `true`: eigenes Licht, `false`: aus
    pub on: bool,
    /// Zeitpunkt (Unix)
    pub at: i64,
    /// was laut Plan dran war
    pub kind: Kind,
    /// dieser Wechsel, wie ihn der letzte Plan kannte; `None`: keiner in Sicht
    pub until: Option<i64>,
}

impl Manual {
    fn holds(&self, now: i64) -> bool {
        self.at <= now && self.until.is_none_or(|u| now < u)
    }
}

/// Alles, wovon der Plan abhängt.
#[derive(Debug, Clone, Copy)]
pub struct Inputs<'a> {
    pub wake: &'a WakeSettings,
    pub lamp: &'a LampSettings,
    pub manual: Option<Manual>,
    /// Vor diesem Morgen bleibt das eigene Licht abends weg: „Heute aus“ hat ein
    /// Rot beendet, und deswegen soll kein anderes Licht anspringen. Gilt nur,
    /// solange genau dieser Morgen aus ist (siehe [`settle`]).
    pub no_own: Option<Date>,
}

impl Inputs<'_> {
    /// Text, der sich genau dann ändert, wenn sich der Plan ändern kann
    pub fn signature(&self) -> String {
        format!(
            "{:?} {:?} {:?} {:?}",
            self.wake, self.lamp, self.manual, self.no_own
        )
    }
}

/// Nacht und Morgen eines Tages (Unix-Zeiten)
struct Night {
    morning: Date,
    from: i64,
    wake: i64,
    /// Ende des Übergangs
    green: i64,
    end: i64,
    /// Aufstehlicht an und nicht „Heute aus“
    active: bool,
}

fn at(zone: Zone, day: Date, minute: u32, twice: Twice) -> Option<i64> {
    to_unix(zone, LocalTime::new(day, minute * 60), twice)
}

/// Ende von Grün an diesem Morgen
fn green_end(zone: Zone, morning: Date, i: &Inputs) -> Option<i64> {
    let (_, wake_s, end_s) = wake::window(i.wake, morning);
    let wake = at(zone, morning, (wake_s / 60) as u32, Twice::Second)?;
    Some(wake + end_s - wake_s)
}

fn night(zone: Zone, morning: Date, i: &Inputs) -> Option<Night> {
    let (red, wake_s, end_s) = wake::window(i.wake, morning);
    let wake_min = (wake_s / 60) as u32;
    let evening = morning.add_days(if i.lamp.night < wake_min { 0 } else { -1 });
    let fixed = at(zone, evening, i.lamp.night, Twice::First)?.max(green_end(
        zone,
        morning.add_days(-1),
        i,
    )?);
    let display = to_unix(zone, LocalTime::new(morning, 0).add_secs(red), Twice::First)?;
    let wake = at(zone, morning, wake_min, Twice::Second)?;
    Some(Night {
        morning,
        // auch bei „Heute aus“: Das eigene Licht wird dadurch nicht länger
        from: if i.wake.enabled {
            fixed.min(display)
        } else {
            fixed
        },
        wake,
        green: wake + fade_secs(((end_s - wake_s) / 60) as u32) as i64,
        end: wake + end_s - wake_s,
        active: i.wake.enabled && i.wake.skip != Some(morning),
    })
}

/// Plan ohne „von Hand“: Wechsel von kurz vor `now` bis `until`, und ob der erste
/// Schritt wirklich dort begonnen hat (`false`: Es war im ganzen Fenster nichts
/// anderes dran, etwa ohne jeden Zeitplan).
fn base(zone: Zone, now: i64, until: i64, i: &Inputs) -> Option<(Vec<Step>, bool)> {
    let today = zone(now)?.date;
    let l = i.lamp;
    let nights: Vec<Night> = if l.follow {
        (-1..=3)
            .map(|k| night(zone, today.add_days(k), i))
            .collect::<Option<_>>()?
    } else {
        Vec::new()
    };
    let mut own: Vec<(i64, i64)> = Vec::new();
    for k in -2..=2 {
        if !l.own {
            break;
        }
        let day = today.add_days(k);
        let from = at(zone, day, l.own_from, Twice::First)?;
        if l.follow {
            // beginnt nie mitten in der Nacht und endet mit der nächsten
            if nights.iter().any(|n| (n.from..n.end).contains(&from)) {
                continue;
            }
            if let Some(n) = nights.iter().find(|n| n.from > from)
                && (i.no_own != Some(n.morning) || i.wake.skip != i.no_own)
            {
                own.push((from, n.from));
            }
        } else if l.own_until == l.own_from {
            own.push((i64::MIN, i64::MAX));
        } else {
            let end = day.add_days(i64::from(l.own_until < l.own_from));
            own.push((from, at(zone, end, l.own_until, Twice::First)?));
        }
    }
    let kind_at = |t: i64| {
        let mut on = nights.iter().filter(|n| n.active);
        if on.clone().any(|n| (n.from..n.wake).contains(&t)) {
            return if l.red { Kind::Red } else { Kind::Dark };
        }
        if let Some(n) = on.find(|n| (n.wake..n.end).contains(&t)) {
            return if t < n.green { Kind::Rise } else { Kind::Green };
        }
        if own.iter().any(|(a, b)| (*a..*b).contains(&t)) {
            return Kind::Own;
        }
        Kind::Off
    };
    let mut times: Vec<i64> = nights
        .iter()
        .flat_map(|n| [n.from, n.wake, n.green, n.end])
        .chain(own.iter().flat_map(|(a, b)| [*a, *b]))
        .filter(|t| (now - 4 * 86_400..until).contains(t))
        .collect();
    // vor dem ersten Wechsel gilt der Zustand davor
    times.push(times.iter().copied().min().unwrap_or(now).min(now) - 1);
    times.sort_unstable();
    times.dedup();
    let mut steps: Vec<Step> = Vec::new();
    for t in times {
        let kind = kind_at(t);
        if steps.last().is_none_or(|s| s.kind != kind) {
            steps.push(step(t, kind, i));
        }
    }
    let first = steps.iter().rposition(|s| s.at <= now)?;
    // beim Grün gehört der Übergang davor dazu (siehe `block`)
    let known = first > 0;
    let first = first - usize::from(steps[first].kind == Kind::Green && known);
    Some((steps.split_off(first), known))
}

fn step(at: i64, kind: Kind, i: &Inputs) -> Step {
    let red = Look::still(RED, NIGHT_LEVEL);
    let green = Look::still(GREEN, MORNING_LEVEL);
    let mut s = Step::dark(at, kind);
    match kind {
        Kind::Off | Kind::Dark => {}
        Kind::Red => s.look = Some(red),
        Kind::Rise => {
            s.look = Some(green);
            s.fade = Some(Fade {
                from: i.lamp.red.then_some(red),
                seconds: fade_secs(i.wake.green_minutes),
            });
        }
        Kind::Green => {
            s.look = Some(Look {
                effect: Effect::Pulse,
                seconds: MORNING_BREATH_S,
                ..green
            })
        }
        Kind::Own => s.look = Some(i.lamp.look.clone()),
    }
    s
}

/// Übergang und Grün zählen als ein Licht.
fn block(kind: Kind) -> Kind {
    if kind == Kind::Rise {
        Kind::Green
    } else {
        kind
    }
}

/// Der Plan in Schritten, dazu ob gerade von Hand geschaltet ist.
#[derive(Debug, Clone, PartialEq)]
pub struct Timeline {
    /// Der erste Schritt gilt schon.
    pub steps: Vec<Step>,
    /// gültiges „von Hand“
    pub manual: Option<Manual>,
    /// was ohne „von Hand“ dran wäre
    pub planned: Kind,
    /// so lange; `None`: kein Wechsel in Sicht
    pub until: Option<i64>,
}

impl Timeline {
    pub fn now(&self) -> &Step {
        &self.steps[0]
    }

    pub fn next(&self) -> Option<&Step> {
        self.steps.get(1)
    }
}

/// Was leuchtet von `now` bis 48 h später? `None`: Zeitzone unbekannt.
pub fn timeline(zone: Zone, now: i64, i: &Inputs) -> Option<Timeline> {
    let (mut steps, known) = base(zone, now, now + HOURS * 3600, i)?;
    let cur = steps.iter().rposition(|s| s.at <= now)?;
    let kind = steps[cur].kind;
    let end = steps.iter().position(|s| block(s.kind) != block(kind));
    let until = end.map(|e| steps[e].at);
    let manual = i
        .manual
        .filter(|m| m.holds(now) && block(m.kind) == block(kind) && (!known || steps[0].at <= m.at))
        // der Plan kann sich inzwischen verschoben haben
        .map(|m| Manual { until, ..m });
    if let Some(m) = manual {
        // dieses Licht ist bis zu seinem Ende ersetzt
        let s = if m.on {
            step(m.at, Kind::Own, i)
        } else {
            Step::dark(m.at, Kind::Off)
        };
        steps.splice(..end.unwrap_or(steps.len()), [s]);
        // danach kommt nie noch einmal dasselbe
        if steps.get(1).is_some_and(|n| n.kind == steps[0].kind) {
            steps.remove(1);
        }
    } else {
        steps.drain(..cur);
    }
    Some(Timeline {
        steps,
        manual,
        planned: kind,
        until,
    })
}

/// Plan mit Nummer und Ablauf
pub fn plan(revision: u64, now: i64, steps: Vec<Step>) -> Plan {
    Plan {
        revision,
        created: now,
        expires: now + HOURS * 3600,
        steps,
    }
}

/// Gilt `plan` für dieselben Eingaben noch gut genug? Er wird jede Stunde
/// erneuert, damit die Lampe bei einem Ausfall immer fast 48 h Vorrat hat.
pub fn is_fresh(plan: &Plan, now: i64) -> bool {
    (plan.created..plan.created + RENEW_S).contains(&now)
}

/// Wohin schaltet der Knopf in der Eltern-App? `None`: geht gerade nicht (in
/// der Nacht ohne Rot bleibt es dunkel).
pub fn switch_to(t: &Timeline) -> Option<bool> {
    match (t.manual, t.now().kind) {
        (Some(m), _) => Some(!m.on),
        (None, Kind::Dark) => None,
        (None, k) => Some(!k.is_lit()),
    }
}

/// Einschalten geht nicht: Nacht ohne Rot
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaysDark;

/// Neues „von Hand“, wenn jetzt nach `on` geschaltet wird.
pub fn switch(t: &Timeline, on: bool, now: i64) -> Result<Option<Manual>, StaysDark> {
    match switch_to(t) {
        // schon so
        Some(to) if to != on => Ok(t.manual),
        // zurück zum Plan
        Some(_) if t.manual.is_some() => Ok(None),
        Some(_) => Ok(Some(Manual {
            on,
            at: now,
            kind: t.planned,
            until: t.until,
        })),
        None if on => Err(StaysDark),
        None => Ok(None),
    }
}

/// Wie [`timeline`], und bringt vorher in `i` auf den Stand von `now`, was gemerkt
/// ist: Abgelaufenes „von Hand“ fällt weg, und [`Inputs::no_own`] entsteht, wenn
/// „Heute aus“ gerade ein Rot beendet hat. `before`: voriger Plan.
pub fn settle(zone: Zone, now: i64, i: &mut Inputs, before: Option<&Plan>) -> Option<Timeline> {
    let night = |k: Kind| matches!(k, Kind::Red | Kind::Dark);
    let was_night = before
        .filter(|p| now < p.expires)
        .and_then(|p| p.step(now as f64))
        .is_some_and(|s| night(s.kind))
        // oder das Rot war nur von Hand aus
        || i.manual.is_some_and(|m| m.holds(now) && night(m.kind));
    if was_night && i.wake.skip == Some(wake::current_morning(&zone(now)?, i.wake)) {
        i.no_own = i.wake.skip;
    } else if i.no_own != i.wake.skip {
        i.no_own = None;
    }
    let t = timeline(zone, now, i)?;
    i.manual = t.manual;
    Some(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wake::zones::{at, berlin};

    fn wake_on() -> WakeSettings {
        WakeSettings {
            enabled: true,
            ..WakeSettings::default() // 07:00, Wochenende 08:00, Grün 1 h
        }
    }

    /// Schritte als „Fr 19:30 rot“, ab `now`
    fn show(t: &Timeline) -> Vec<String> {
        t.steps
            .iter()
            .map(|s| {
                let l = berlin(s.at).unwrap();
                let day = wake::day_label(l.date);
                format!(
                    "{} {} {}",
                    &day[..2],
                    wake::hm(l.minute()),
                    serde_json::to_value(s.kind).unwrap().as_str().unwrap()
                )
            })
            .collect()
    }

    fn run(now: &str, w: &WakeSettings, l: &LampSettings, m: Option<Manual>) -> Timeline {
        let i = Inputs {
            wake: w,
            lamp: l,
            manual: m,
            no_own: None,
        };
        let now = at(now, Twice::First);
        let t = timeline(&berlin, now, &i).unwrap();
        // jeder Plan ist für die Lampe brauchbar
        plan(1, now, t.steps.clone()).check().unwrap();
        t
    }

    // 2026-12-24 ist ein Donnerstag
    #[test]
    fn two_ordinary_days() {
        let t = run(
            "2026-12-24T12:00",
            &wake_on(),
            &LampSettings::default(),
            None,
        );
        assert_eq!(
            show(&t),
            [
                "Do 08:00 aus",
                "Do 18:30 eigen",
                "Do 19:30 rot",
                "Fr 07:00 uebergang",
                "Fr 07:05 gruen",
                "Fr 08:00 aus",
                "Fr 18:30 eigen",
                "Fr 19:30 rot",
                // Samstag: Wochenendzeit
                "Sa 08:00 uebergang",
                "Sa 08:05 gruen",
                "Sa 09:00 aus",
            ]
        );
        assert_eq!(t.steps[2].look, Some(Look::still([255, 0, 0], 10)));
        let green = t.steps[4].look.as_ref().unwrap();
        assert_eq!((green.effect, green.level), (Effect::Pulse, 40));
        assert_eq!(t.steps[3].fade.as_ref().unwrap().seconds, 300);
    }

    #[test]
    fn a_plan_made_during_the_rise_keeps_its_beginning() {
        let t = run(
            "2026-12-24T07:02",
            &wake_on(),
            &LampSettings::default(),
            None,
        );
        assert_eq!(show(&t)[..2], ["Do 07:00 uebergang", "Do 07:05 gruen"]);
        let half = t
            .now()
            .progress(at("2026-12-24T07:02:30", Twice::First) as f64);
        assert_eq!(half, 0.5);
        let t = run(
            "2026-12-24T07:30",
            &wake_on(),
            &LampSettings::default(),
            None,
        );
        assert_eq!(show(&t)[..2], ["Do 07:05 gruen", "Do 08:00 aus"]);
        // mitten in der Nacht
        let t = run(
            "2026-12-24T02:00",
            &wake_on(),
            &LampSettings::default(),
            None,
        );
        assert_eq!(show(&t)[..2], ["Mi 19:30 rot", "Do 07:00 uebergang"]);
    }

    #[test]
    fn without_red_the_night_stays_dark_and_green_comes() {
        let l = LampSettings {
            red: false,
            ..LampSettings::default()
        };
        let t = run("2026-12-24T12:00", &wake_on(), &l, None);
        assert_eq!(
            show(&t)[1..5],
            [
                "Do 18:30 eigen",
                "Do 19:30 dunkel",
                "Fr 07:00 uebergang",
                "Fr 07:05 gruen"
            ]
        );
        assert_eq!(t.steps[3].fade.as_ref().unwrap().from, None);
    }

    #[test]
    fn heute_aus_drops_red_and_green_but_own_light_stays_off() {
        let w = WakeSettings {
            skip: Date::parse("2026-12-25"),
            ..wake_on()
        };
        let t = run("2026-12-24T12:00", &w, &LampSettings::default(), None);
        assert_eq!(
            show(&t)[..6],
            [
                "Do 08:00 aus",
                "Do 18:30 eigen",
                "Do 19:30 aus",
                "Fr 18:30 eigen",
                "Fr 19:30 rot",
                "Sa 08:00 uebergang",
            ]
        );
        // erst nachts gedrückt: Rot geht aus und bleibt aus
        let t = run("2026-12-24T22:00", &w, &LampSettings::default(), None);
        assert_eq!(show(&t)[..2], ["Do 19:30 aus", "Fr 18:30 eigen"]);
    }

    #[test]
    fn red_starts_with_the_display_if_that_is_earlier() {
        // „Jetzt starten“ um 19:00 für Freitag
        let w = WakeSettings {
            start: Date::parse("2026-12-25"),
            ..wake_on()
        };
        let t = run("2026-12-24T19:00", &w, &LampSettings::default(), None);
        assert_eq!(show(&t)[..2], ["Do 17:00 rot", "Fr 07:00 uebergang"]);
        // „Rot vorher“ 3 h, Nacht erst ab 05:00
        let w = WakeSettings {
            red_minutes: 180,
            ..wake_on()
        };
        let l = LampSettings {
            night: 5 * 60,
            own: false,
            ..LampSettings::default()
        };
        let t = run("2026-12-24T12:00", &w, &l, None);
        assert_eq!(show(&t)[1..3], ["Fr 04:00 rot", "Fr 07:00 uebergang"]);
        // Nacht nach Mitternacht gehört zum selben Tag
        let l = LampSettings { night: 30, ..l };
        let t = run("2026-12-24T12:00", &wake_on(), &l, None);
        assert_eq!(show(&t)[1], "Fr 00:30 rot");
    }

    #[test]
    fn own_light_without_the_wake_light() {
        // Aufstehlicht aus: nur eigenes Licht, bis die Nacht beginnt
        let off = WakeSettings::default();
        let t = run("2026-12-24T12:00", &off, &LampSettings::default(), None);
        assert_eq!(
            show(&t)[1..],
            [
                "Do 18:30 eigen",
                "Do 19:30 aus",
                "Fr 18:30 eigen",
                "Fr 19:30 aus"
            ]
        );
        // folgt nicht: eigenes Ende, auch über Mitternacht
        let mut l = LampSettings {
            follow: false,
            own_until: 6 * 60,
            ..LampSettings::default()
        };
        let t = run("2026-12-25T02:00", &wake_on(), &l, None);
        assert_eq!(
            show(&t)[..3],
            ["Do 18:30 eigen", "Fr 06:00 aus", "Fr 18:30 eigen"]
        );
        // rund um die Uhr
        l.own_until = l.own_from;
        let t = run("2026-12-25T02:00", &wake_on(), &l, None);
        assert_eq!((t.steps.len(), t.now().kind), (1, Kind::Own));
        // gar nichts
        l.own = false;
        let t = run("2026-12-25T02:00", &wake_on(), &l, None);
        assert_eq!((t.steps.len(), t.now().kind), (1, Kind::Off));
    }

    #[test]
    fn own_light_never_starts_in_the_night() {
        let l = LampSettings {
            own_from: 20 * 60, // Nacht ab 19:30
            ..LampSettings::default()
        };
        for w in [wake_on(), WakeSettings::default()] {
            let t = run("2026-12-24T12:00", &w, &l, None);
            assert!(t.steps.iter().all(|s| s.kind != Kind::Own), "{w:?}");
        }
        // genau zum Ende von Grün geht
        let l = LampSettings {
            own_from: 8 * 60,
            ..l
        };
        let t = run("2026-12-24T12:00", &wake_on(), &l, None);
        assert_eq!(show(&t)[..2], ["Do 08:00 eigen", "Do 19:30 rot"]);
    }

    #[test]
    fn off_by_hand_lasts_until_the_next_change() {
        let (w, l) = (wake_on(), LampSettings::default());
        let press = |now: &str, before: Option<Manual>, on: bool| {
            let t = run(now, &w, &l, before);
            switch(&t, on, at(now, Twice::First))
        };
        // abends eigenes Licht aus: nachts trotzdem Rot
        let m = press("2026-12-24T18:45", None, false).unwrap();
        let t = run("2026-12-24T18:50", &w, &l, m);
        assert_eq!(show(&t)[..2], ["Do 18:45 aus", "Do 19:30 rot"]);
        assert_eq!((t.manual, switch_to(&t)), (m, Some(true)));
        let t = run("2026-12-24T19:31", &w, &l, m);
        assert_eq!((t.now().kind, t.manual), (Kind::Red, None));
        // wieder an: zurück zum Plan
        assert_eq!(press("2026-12-24T18:50", m, true), Ok(None));
        // nachts Rot aus: morgens trotzdem Grün
        let m = press("2026-12-24T22:00", None, false).unwrap();
        let t = run("2026-12-25T03:00", &w, &l, m);
        assert_eq!(show(&t)[..2], ["Do 22:00 aus", "Fr 07:00 uebergang"]);
        // am nächsten Abend gilt es nicht mehr
        assert_eq!(run("2026-12-25T22:00", &w, &l, m).now().kind, Kind::Red);
        // im Übergang aus: Grün kommt fünf Minuten später nicht zurück
        let m = press("2026-12-25T07:02", None, false).unwrap();
        for now in ["2026-12-25T07:03", "2026-12-25T07:30"] {
            let t = run(now, &w, &l, m);
            assert_eq!(show(&t)[..2], ["Fr 07:02 aus", "Fr 18:30 eigen"], "{now}");
        }
        // „Jetzt starten“ gewinnt gegen ein früheres Aus
        let m = press("2026-12-24T18:45", None, false).unwrap();
        let started = WakeSettings {
            start: Date::parse("2026-12-25"),
            ..w
        };
        assert_eq!(
            run("2026-12-24T18:50", &started, &l, m).now().kind,
            Kind::Red
        );
    }

    #[test]
    fn on_by_hand_during_the_day() {
        let (w, l) = (wake_on(), LampSettings::default());
        let t = run("2026-12-24T14:00", &w, &l, None);
        assert_eq!(switch_to(&t), Some(true));
        let m = switch(&t, true, at("2026-12-24T14:00", Twice::First)).unwrap();
        let t = run("2026-12-24T15:00", &w, &l, m);
        // geht ohne Bruch in das eigene Licht nach Zeitplan über
        assert_eq!(show(&t)[..2], ["Do 14:00 eigen", "Do 19:30 rot"]);
        assert_eq!(switch(&t, false, 0), Ok(None));
        // dunkle Nacht: geht nicht
        let l = LampSettings { red: false, ..l };
        let t = run("2026-12-24T22:00", &w, &l, None);
        assert_eq!((switch_to(&t), switch(&t, true, 0)), (None, Err(StaysDark)));
        assert_eq!(switch(&t, false, 0), Ok(None));
    }

    #[test]
    fn by_hand_stays_without_any_change_in_the_plan() {
        // weder Aufstehlicht noch Zeitplan: an, bis jemand ausschaltet
        let w = wake_on();
        let mut l = LampSettings {
            follow: false,
            own: false,
            ..LampSettings::default()
        };
        let press = at("2026-12-24T20:00", Twice::First);
        let t = run("2026-12-24T20:00", &w, &l, None);
        let m = switch(&t, true, press).unwrap();
        for now in [
            "2026-12-24T20:00:02",
            "2026-12-24T23:00",
            "2026-12-28T12:00",
        ] {
            let t = run(now, &w, &l, m);
            assert_eq!(
                (t.now().kind, t.manual, t.steps.len()),
                (Kind::Own, m, 1),
                "{now}"
            );
            assert_eq!(switch_to(&t), Some(false));
        }
        // rund um die Uhr eigenes Licht: aus bleibt aus
        l.own = true;
        l.own_until = l.own_from;
        let t = run("2026-12-24T20:00", &w, &l, None);
        let m = switch(&t, false, press).unwrap();
        for now in ["2026-12-25T18:31", "2026-12-27T00:30", "2026-12-31T12:00"] {
            let t = run(now, &w, &l, m);
            assert_eq!(
                (t.now().kind, t.manual, t.steps.len()),
                (Kind::Off, m, 1),
                "{now}"
            );
        }
    }

    #[test]
    fn a_silly_night_never_eats_the_green() {
        // Tippfehler 07:30 statt 19:30, Aufstehen um 07:00
        for night in [7 * 60, 7 * 60 + 30] {
            let l = LampSettings {
                night,
                ..LampSettings::default()
            };
            let t = run("2026-12-23T12:00", &wake_on(), &l, None);
            assert_eq!(
                show(&t)[..4],
                [
                    "Mi 08:00 rot",
                    "Do 07:00 uebergang",
                    "Do 07:05 gruen",
                    "Do 08:00 rot"
                ]
            );
        }
    }

    #[test]
    fn spring_night_is_an_hour_shorter() {
        // Sonntag 28.03.2027, Aufstehen am Wochenende um 02:30 gibt es nicht
        let l = LampSettings::default();
        let t = run("2027-03-27T12:00", &wake_on(), &l, None);
        let red = &t.steps[2];
        let rise = &t.steps[3];
        assert_eq!((red.kind, rise.kind), (Kind::Red, Kind::Rise));
        assert_eq!(rise.at - red.at, (12 * 60 + 30 - 60) * 60);
        let w = WakeSettings {
            weekend_time: 150,
            ..wake_on()
        };
        let t = run("2027-03-27T12:00", &w, &l, None);
        assert_eq!(show(&t)[3..5], ["So 03:00 uebergang", "So 03:05 gruen"]);
    }

    #[test]
    fn autumn_night_never_turns_green_too_early() {
        let l = LampSettings::default();
        // Sonntag 31.10.2027: 02:30 gibt es zweimal, Grün beim zweiten
        let w = WakeSettings {
            weekend_time: 150,
            ..wake_on()
        };
        let t = run("2027-10-30T12:00", &w, &l, None);
        assert_eq!(
            t.steps[3].at,
            at("2027-10-31T02:30", Twice::Second),
            "{:?}",
            show(&t)
        );
        // zwischen den beiden 02:30 ist noch Rot
        let i = Inputs {
            wake: &w,
            lamp: &l,
            manual: None,
            no_own: None,
        };
        let between = at("2027-10-31T02:45", Twice::First);
        let t = timeline(&berlin, between, &i).unwrap();
        assert_eq!(t.now().kind, Kind::Red);
        // Nacht ab 02:30: beim ersten Mal
        let l = LampSettings {
            night: 150,
            own: false,
            ..l
        };
        let t = run("2027-10-30T12:00", &wake_on(), &l, None);
        assert_eq!(t.steps[1].at, at("2027-10-31T02:30", Twice::First));
        // gewöhnliche Nacht: eine Stunde länger
        let t = run(
            "2027-10-30T12:00",
            &wake_on(),
            &LampSettings::default(),
            None,
        );
        assert_eq!(t.steps[3].at - t.steps[2].at, (12 * 60 + 30 + 60) * 60);
    }

    /// Alle fünf Minuten zweier Jahre: Lampe und Display zeigen nie Verschiedenes,
    /// solange am Display etwas leuchtet.
    #[test]
    fn lamp_and_display_agree_all_year() {
        let w = WakeSettings {
            red_minutes: 60,
            ..wake_on()
        };
        let l = LampSettings::default();
        let i = Inputs {
            wake: &w,
            lamp: &l,
            manual: None,
            no_own: None,
        };
        let start = at("2027-01-01T00:00", Twice::First);
        // alle 40 h ein neuer Plan, 40 h lang ausgeführt
        for p in 0..450 {
            let now = start + p * 40 * 3600;
            let t = timeline(&berlin, now, &i).unwrap();
            let plan = plan(1, now, t.steps);
            plan.check().unwrap();
            for m in 0..40 * 12 {
                let u = now + m * 300 + 7;
                let kind = plan.step(u as f64).unwrap().kind;
                let local = berlin(u).unwrap();
                match wake::wake_state(&local, &w) {
                    wake::WakeState::Red => assert_eq!(kind, Kind::Red, "{local}"),
                    wake::WakeState::Fade(_) => assert_eq!(kind, Kind::Rise, "{local}"),
                    wake::WakeState::Green => assert_eq!(kind, Kind::Green, "{local}"),
                    wake::WakeState::Off => {
                        assert!(!matches!(kind, Kind::Rise | Kind::Green), "{local}")
                    }
                }
            }
        }
    }

    /// Die Lampe hat wenig Arbeitsspeicher und liest nur kurze Antworten.
    #[test]
    fn the_longest_plan_fits_into_the_lamp() {
        use cassetto_light::http::ANSWER_MAX;
        use cassetto_light::link::Reply;

        let mut l = LampSettings::default();
        l.look.colors = vec![[255; 3]; crate::light::COLORS_MAX];
        l.look.effect = Effect::Rainbow;
        (l.look.level, l.look.seconds) = (100, 30);
        let mut w = wake_on();
        w.red_minutes = 60;
        let longest = (0..24)
            .map(|h| {
                let now = format!("2026-12-24T{h:02}:00");
                let t = run(&now, &w, &l, None);
                let now = at(&now, Twice::First);
                let reply = Reply {
                    ticket: "f".repeat(64),
                    now: Some(now as f64 + 0.123_456),
                    plan: Some(plan(u64::MAX, now, t.steps)),
                    forget: true,
                };
                serde_json::to_vec(&reply).unwrap().len()
            })
            .max()
            .unwrap();
        assert!(longest * 2 < ANSWER_MAX, "{longest} von {ANSWER_MAX}");
    }

    #[test]
    fn plans_are_renewed_every_hour() {
        let p = plan(1, 1000, vec![Step::dark(0, Kind::Off)]);
        assert!(is_fresh(&p, 1000) && is_fresh(&p, 4599));
        assert!(!is_fresh(&p, 4600));
        assert!(!is_fresh(&p, 999), "Uhr zurückgestellt");
    }

    #[test]
    fn settings_survive_missing_fields() {
        let s: LampSettings = serde_json::from_str(r#"{"red":false}"#).unwrap();
        assert!(!s.red && s.follow && s.night == 1170);
        let text = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<LampSettings>(&text).unwrap(), s);
    }
}
