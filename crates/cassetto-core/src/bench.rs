//! Benchmark-Modus (`CASSETTO_BENCH=1`): fester Ablauf ohne Touch, misst je Phase
//! Frame-Zeiten, „Aktion → erstes Bild“, CPU-Zeit und Speicher, schreibt eine
//! Zusammenfassung ins Log und beendet das Programm.
//!
//! Ohne die Umgebungsvariable ist das Modul inaktiv: `on_render` und
//! `record_decode` kehren sofort zurück, es läuft kein Timer.
//!
//! Optional `CASSETTO_SNAPSHOT_DIR=<ordner>`: am Ende jeder Phase ein PNG des
//! Fensters (`Window::take_snapshot`). Das Aufnehmen liegt außerhalb der
//! Messfenster.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use slint::{ComponentHandle, RenderingState, Timer, TimerMode};

use crate::App;
use crate::covers::CoverSize;

/// Figur mit den meisten Folgen (Benjamin Blümchen, 156).
const BENCH_FIGURE: usize = 2;
/// Wie oft die Figuren-Liste im Benchmark wiederholt wird, damit die
/// Startseite überhaupt scrollen kann (7 Figuren passen auf einen Bildschirm).
pub const HOME_REPEAT: usize = 3;

pub fn enabled() -> bool {
    std::env::var_os("CASSETTO_BENCH").is_some_and(|v| v != "0")
}

/// Eine Phase: Aktion beim Start, davon `anim` lang Animation (Messfenster für
/// Frame-Abstände), danach Ruhe bis `total`.
struct Phase {
    name: &'static str,
    action: fn(&App),
    anim: Duration,
    total: Duration,
    snapshot: Option<&'static str>,
}

const fn ms(v: u64) -> Duration {
    Duration::from_millis(v)
}

fn phases() -> Vec<Phase> {
    vec![
        Phase {
            name: "home_idle",
            action: |_| {},
            anim: ms(0),
            total: ms(2000),
            snapshot: Some("1-home"),
        },
        Phase {
            name: "home_scroll_end",
            action: |a| a.ui().invoke_bench_scroll_home(1.0, 2500),
            anim: ms(2500),
            total: ms(2800),
            snapshot: Some("2-home-end"),
        },
        Phase {
            name: "home_scroll_back",
            action: |a| a.ui().invoke_bench_scroll_home(0.0, 2500),
            anim: ms(2500),
            total: ms(2800),
            snapshot: None,
        },
        Phase {
            name: "figure_open",
            action: |a| a.open_figure(BENCH_FIGURE),
            anim: ms(0),
            total: ms(2000),
            snapshot: Some("3-figure"),
        },
        Phase {
            name: "episodes_scroll_end",
            action: |a| a.ui().invoke_bench_scroll_episodes(1.0, 6000),
            anim: ms(6000),
            total: ms(7500),
            snapshot: Some("4-episodes-end"),
        },
        Phase {
            name: "episodes_scroll_back",
            action: |a| a.ui().invoke_bench_scroll_episodes(0.0, 6000),
            anim: ms(6000),
            total: ms(7500),
            snapshot: None,
        },
        Phase {
            name: "jump_100",
            action: |a| a.ui().invoke_jump_to(100),
            anim: ms(420),
            total: ms(2000),
            snapshot: Some("5-jump-100"),
        },
        Phase {
            name: "player_open",
            action: |a| a.open_episode(101),
            anim: ms(0),
            total: ms(2000),
            snapshot: Some("6-player"),
        },
        Phase {
            name: "player_back",
            action: |a| a.player_back(),
            anim: ms(0),
            total: ms(2000),
            snapshot: Some("7-back"),
        },
    ]
}

#[derive(Default)]
struct PhaseStats {
    name: &'static str,
    started: Option<Instant>,
    anim_end: Option<Instant>,
    wall: Duration,
    /// Dauer der Aktion selbst (Rust-Code, z. B. Model setzen)
    action: Duration,
    /// Aktion → erstes AfterRendering
    first_frame: Option<Duration>,
    frames: u32,
    anim_frames: u32,
    /// Abstände zwischen aufeinanderfolgenden Frames im Animationsfenster
    intervals: Vec<f64>,
    /// BeforeRendering → AfterRendering
    render: Vec<f64>,
    cpu_ms: Option<f64>,
    rss_kb: Option<u64>,
}

#[derive(Default)]
struct DecodeAgg {
    count: u32,
    total: Duration,
    max: Duration,
}

#[derive(Default)]
struct Recorder {
    first_frame_seen: bool,
    start_ms: Option<f64>,
    since_exec_ms: Option<f64>,
    current: Option<PhaseStats>,
    done: Vec<PhaseStats>,
    before: Option<Instant>,
    last_after: Option<Instant>,
    cpu_at_start: Option<f64>,
    decode: [DecodeAgg; 3],
    rss_idle_kb: Option<u64>,
    snapshot_dir: Option<PathBuf>,
    poll: Option<Timer>,
}

thread_local! {
    static REC: RefCell<Option<Recorder>> = const { RefCell::new(None) };
}

fn with_rec<R>(f: impl FnOnce(&mut Recorder) -> R) -> Option<R> {
    REC.with(|r| r.borrow_mut().as_mut().map(f))
}

/// Vom Rendering-Notifier in main.rs für jeden Zustand aufgerufen.
pub fn on_render(state: &RenderingState, started: Instant) {
    let now = Instant::now();
    with_rec(|r| match state {
        RenderingState::BeforeRendering => r.before = Some(now),
        RenderingState::AfterRendering => {
            if !r.first_frame_seen {
                r.first_frame_seen = true;
                r.start_ms = Some(ms_f(now - started));
                r.since_exec_ms = process_age_ms();
            }
            let render = r.before.take().map(|b| ms_f(now - b));
            let last = r.last_after.replace(now);
            let Some(p) = r.current.as_mut() else {
                return;
            };
            let Some(t0) = p.started else { return };
            p.frames += 1;
            if p.first_frame.is_none() {
                p.first_frame = Some(now - t0);
            }
            if let Some(d) = render {
                p.render.push(d);
            }
            if let Some(end) = p.anim_end
                && now <= end
            {
                p.anim_frames += 1;
                if let Some(last) = last
                    && last >= t0
                {
                    p.intervals.push(ms_f(now - last));
                }
            }
        }
        _ => {}
    });
}

/// Vom UI-Thread für jedes dekodierte Cover aufgerufen.
pub fn record_decode(size: CoverSize, d: Duration) {
    with_rec(|r| {
        let a = &mut r.decode[size_index(size)];
        a.count += 1;
        a.total += d;
        a.max = a.max.max(d);
    });
}

fn size_index(size: CoverSize) -> usize {
    match size {
        CoverSize::Episode => 0,
        CoverSize::Figure => 1,
        CoverSize::Player => 2,
    }
}

/// Startet den Ablauf, sobald der erste Frame gezeichnet ist.
pub fn start(app: &Rc<App>) {
    let snapshot_dir = std::env::var_os("CASSETTO_SNAPSHOT_DIR").map(PathBuf::from);
    if let Some(dir) = &snapshot_dir
        && let Err(e) = std::fs::create_dir_all(dir)
    {
        log::warn!(
            "BENCH Snapshot-Ordner {} nicht anlegbar: {e}",
            dir.display()
        );
    }
    let (name, count) = app.figure_name(BENCH_FIGURE);
    log::info!(
        "BENCH aktiv: {} Phasen, Figur {name} ({count} Folgen), Startseite mit {}× Figuren{}",
        phases().len(),
        HOME_REPEAT,
        snapshot_dir
            .as_ref()
            .map(|d| format!(", Snapshots nach {}", d.display()))
            .unwrap_or_default()
    );
    REC.with(|r| {
        *r.borrow_mut() = Some(Recorder {
            snapshot_dir,
            ..Default::default()
        })
    });

    let poll = Timer::default();
    let app = Rc::downgrade(app);
    poll.start(TimerMode::Repeated, ms(20), move || {
        if with_rec(|r| r.first_frame_seen) != Some(true) {
            return;
        }
        // Timer aus dem eigenen Callback heraus nicht droppen, nur stoppen.
        with_rec(|r| {
            if let Some(t) = &r.poll {
                t.stop();
            }
        });
        // kurz warten, damit nachlaufende Start-Frames (Cover) nicht in Phase 1 fallen
        let app = app.clone();
        Timer::single_shot(ms(300), move || run_phase(app, 0));
    });
    with_rec(|r| r.poll = Some(poll));
}

fn run_phase(app: Weak<App>, i: usize) {
    let Some(a) = app.upgrade() else { return };
    let list = phases();
    let Some(p) = list.get(i) else {
        finish();
        return;
    };
    let cpu = cpu_ms();
    with_rec(|r| {
        if r.cpu_at_start.is_none() {
            r.cpu_at_start = cpu;
        }
        let now = Instant::now();
        r.current = Some(PhaseStats {
            name: p.name,
            started: Some(now),
            anim_end: (p.anim > Duration::ZERO).then(|| now + p.anim),
            cpu_ms: cpu,
            ..Default::default()
        });
    });
    let t0 = Instant::now();
    (p.action)(&a);
    let action = t0.elapsed();
    // Kein request_redraw() mehr: Die Scroll-/Sprung-Animationen starten ihre
    // Zeit einen Frame vor jetzt (figure.slint `jump-to`), damit der erste
    // Schritt schon zeichnet. Der Benchmark prüft so mit, dass ein Sprung ohne
    // vorherigen Frame (ohne Touch) startet.
    with_rec(|r| {
        if let Some(c) = r.current.as_mut() {
            c.action = action;
        }
    });

    let total = p.total;
    let snapshot = p.snapshot;
    drop(a);
    Timer::single_shot(total, move || {
        let rss = rss_kb();
        let cpu = cpu_ms();
        with_rec(|r| {
            if let Some(mut c) = r.current.take() {
                c.wall = c.started.map(|s| s.elapsed()).unwrap_or_default();
                c.cpu_ms = match (cpu, c.cpu_ms) {
                    (Some(end), Some(start)) => Some(end - start),
                    _ => None,
                };
                c.rss_kb = rss.map(|(cur, _)| cur);
                if c.name == "home_idle" {
                    r.rss_idle_kb = c.rss_kb;
                }
                log_phase(&c);
                r.done.push(c);
            }
        });
        if let Some(name) = snapshot
            && let Some(app) = app.upgrade()
        {
            take_snapshot(&app, name);
        }
        run_phase(app, i + 1);
    });
}

fn take_snapshot(app: &App, name: &str) {
    let Some(dir) = with_rec(|r| r.snapshot_dir.clone()).flatten() else {
        return;
    };
    let t0 = Instant::now();
    match app.ui().window().take_snapshot() {
        Ok(buf) => {
            let path = dir.join(format!("{name}.png"));
            let img =
                image::RgbaImage::from_raw(buf.width(), buf.height(), buf.as_bytes().to_vec());
            match img.map(|i| i.save(&path)) {
                Some(Ok(())) => log::info!(
                    "BENCH Snapshot {} ({}×{}, {:.0} ms)",
                    path.display(),
                    buf.width(),
                    buf.height(),
                    ms_f(t0.elapsed())
                ),
                Some(Err(e)) => {
                    log::warn!("BENCH Snapshot {} nicht speicherbar: {e}", path.display())
                }
                None => log::warn!("BENCH Snapshot: Puffergröße passt nicht"),
            }
        }
        Err(e) => log::warn!("BENCH Snapshot nicht möglich: {e}"),
    }
}

fn finish() {
    let rss = rss_kb();
    let cpu_total = cpu_ms();
    with_rec(|r| {
        log::info!("BENCH ===== Zusammenfassung =====");
        log::info!(
            "BENCH start first_frame_ms={} since_exec_ms={}",
            fmt_opt(r.start_ms, 0),
            fmt_opt(r.since_exec_ms, 0)
        );
        for p in &r.done {
            log_phase(p);
        }
        for size in CoverSize::ALL {
            let a = &r.decode[size_index(size)];
            if a.count > 0 {
                log::info!(
                    "BENCH decode size={} n={} mean_ms={:.2} max_ms={:.2}",
                    size.px(),
                    a.count,
                    ms_f(a.total) / a.count as f64,
                    ms_f(a.max)
                );
            } else {
                log::info!("BENCH decode size={} n=0", size.px());
            }
        }
        let bench_wall: f64 = r.done.iter().map(|p| ms_f(p.wall)).sum();
        log::info!(
            "BENCH memory rss_idle_mb={} rss_end_mb={} rss_peak_mb={} cpu_bench={}",
            fmt_opt(r.rss_idle_kb.map(kb_mb), 1),
            fmt_opt(rss.map(|(c, _)| kb_mb(c)), 1),
            fmt_opt(rss.map(|(_, p)| kb_mb(p)), 1),
            match (cpu_total, r.cpu_at_start) {
                (Some(e), Some(s)) if bench_wall > 0.0 =>
                    format!("{:.0}%", (e - s) / bench_wall * 100.0),
                _ => "n/a".into(),
            }
        );
    });
    slint::quit_event_loop().ok();
}

fn log_phase(p: &PhaseStats) {
    let wall = ms_f(p.wall);
    let anim = if p.anim_end.is_some() {
        let mut v = p.intervals.clone();
        let fps = if v.is_empty() {
            0.0
        } else {
            1000.0 / (v.iter().sum::<f64>() / v.len() as f64)
        };
        format!(
            " anim_frames={} fps={:.1} interval_ms p50={:.1} p95={:.1} max={:.1}",
            p.anim_frames,
            fps,
            pct(&mut v, 0.50),
            pct(&mut v, 0.95),
            v.last().copied().unwrap_or(0.0)
        )
    } else {
        String::new()
    };
    let mut r = p.render.clone();
    log::info!(
        "BENCH phase={} wall_ms={:.0} action_ms={:.2} first_frame_ms={} frames={}{} render_ms p50={:.1} p95={:.1} max={:.1} cpu={} rss_mb={}",
        p.name,
        wall,
        ms_f(p.action),
        fmt_opt(p.first_frame.map(ms_f), 1),
        p.frames,
        anim,
        pct(&mut r, 0.50),
        pct(&mut r, 0.95),
        r.last().copied().unwrap_or(0.0),
        match p.cpu_ms {
            Some(c) if wall > 0.0 => format!("{:.0}%", c / wall * 100.0),
            _ => "n/a".into(),
        },
        fmt_opt(p.rss_kb.map(kb_mb), 1),
    );
}

/// Sortiert `v` und gibt das Quantil `q` zurück (0, wenn leer).
fn pct(v: &mut [f64], q: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * q).round() as usize]
}

fn ms_f(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn kb_mb(kb: u64) -> f64 {
    kb as f64 / 1024.0
}

fn fmt_opt(v: Option<f64>, digits: usize) -> String {
    v.map_or_else(|| "n/a".into(), |v| format!("{v:.digits$}"))
}

/// (VmRSS, VmHWM) in kB aus /proc/self/status; None außerhalb von Linux.
fn rss_kb() -> Option<(u64, u64)> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    let field = |name: &str| {
        s.lines()
            .find(|l| l.starts_with(name))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse().ok())
    };
    Some((field("VmRSS:")?, field("VmHWM:")?))
}

/// Felder aus /proc/self/stat nach dem Programmnamen (der Klammern enthalten kann).
fn proc_stat_fields() -> Option<Vec<String>> {
    let s = std::fs::read_to_string("/proc/self/stat").ok()?;
    let rest = &s[s.rfind(')')? + 2..];
    Some(rest.split_whitespace().map(String::from).collect())
}

/// Clock-Ticks je Sekunde; unter Linux praktisch immer 100.
const CLK_TCK: f64 = 100.0;

/// utime + stime des ganzen Prozesses (alle Threads) in ms.
fn cpu_ms() -> Option<f64> {
    let f = proc_stat_fields()?;
    // Feld 14/15 der Gesamtzeile = Index 11/12 nach "pid (comm) "
    let ut: f64 = f.get(11)?.parse().ok()?;
    let st: f64 = f.get(12)?.parse().ok()?;
    Some((ut + st) / CLK_TCK * 1000.0)
}

/// Zeit seit exec() des Prozesses in ms (10-ms-Auflösung), aus starttime und /proc/uptime.
fn process_age_ms() -> Option<f64> {
    let f = proc_stat_fields()?;
    let start_ticks: f64 = f.get(19)?.parse().ok()?;
    let up: f64 = std::fs::read_to_string("/proc/uptime")
        .ok()?
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    Some((up - start_ticks / CLK_TCK) * 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles() {
        let mut v = vec![5.0, 1.0, 3.0, 2.0, 4.0];
        assert_eq!(pct(&mut v, 0.5), 3.0);
        assert_eq!(pct(&mut v, 0.95), 5.0);
        assert_eq!(pct(&mut [], 0.5), 0.0);
    }

    #[test]
    fn inactive_without_recorder() {
        // Ohne start() darf nichts passieren.
        on_render(&RenderingState::AfterRendering, Instant::now());
        record_decode(CoverSize::Episode, Duration::from_millis(1));
        assert!(with_rec(|_| ()).is_none());
    }
}
