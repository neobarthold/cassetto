//! Eltern-App: Web-Server im cassetto-core-Prozess (Konzept Abschnitt 3).
//!
//! - Eigener Thread mit eigener Tokio-Runtime (`current_thread`), axum.
//!   Stürzt der Server ab (Panic) oder kann er den Port nicht öffnen, startet
//!   ein Aufpasser ihn nach kurzer Pause neu; die App läuft weiter.
//! - Port 80 im Dienst (`AmbientCapabilities=CAP_NET_BIND_SERVICE`), sonst
//!   8080 (Mac, Start von Hand); klappt 80 nicht, weicht er auf 8080 aus.
//! - Eigene SQLite-Verbindung; Änderungen an der Bibliothek meldet er der
//!   Oberfläche über [`WebEvent`] (Raster neu laden, Toast, Kopplungscode).
//! - Oberfläche: handgeschriebenes HTML/CSS/JS ohne Build-Schritt, in die
//!   Programmdatei eingebaut (`assets/`, siehe [`assets`]).
//! - Suche/Import über [`cassetto_catalog::CatalogProvider`] (Spotify oder
//!   Beispielkatalog), täglicher Abgleich „Neue Folgen automatisch“.
//! - Einschlafhörbücher (`/api/sleep`): Liste nur für den Abend, Album von
//!   Spotify als Auftrag wie ein Figuren-Import ([`ImportRequest::sleep`]).
//!   Kein eigenes Ereignis ans Gerät: Die Startseite ändert sich dadurch
//!   nicht, und das Gerät liest die Liste beim Öffnen von „Gute Nacht“.
//! - Import an der Spotify-Grenze (oder ohne Netz nach einem Warten bzw.
//!   Neustart): Der Auftrag wartet ([`JobState::Waiting`], ohne
//!   `catalog_lock`) bis `retry_at` und startet dann von selbst neu; ab dem
//!   zweiten Warten mit Backoff, höchstens 10 Versuche und 48 h. Laufende
//!   und wartende Aufträge stehen in `<App-Daten>/pending-imports.json`
//!   ([`WebConfig::pending_file`], samt Versuchen und Wartebeginn) und
//!   werden nach einem Neustart wieder eingereiht.
//! - Phase 4: Einrichtungsseite für ein neues WLAN (Captive Portal auf
//!   10.42.0.1, solange der Hotspot „Cassetto-Setup“ läuft) und WLAN-/
//!   Bluetooth-Status für die Seite „Gerät“ (über [`cassetto_system`]).

pub mod api;
pub mod assets;
pub mod lamps;
pub mod pairing;
pub mod security;
pub mod server;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use cassetto_catalog::CatalogProvider;
use cassetto_catalog::import::ImportProgress;
use cassetto_common::paths::Paths;
use cassetto_library::settings::WakePatch;
use cassetto_library::wake::LocalTime;
use cassetto_library::{Library, Settings};

/// Ereignisse an die Oberfläche des Geräts.
#[derive(Debug, Clone, PartialEq)]
pub enum WebEvent {
    /// Bibliothek geändert: Raster neu laden; optional Toast („Neu: Paw Patrol“)
    LibraryChanged { toast: Option<String> },
    /// Kopplungscode groß anzeigen (`Some`) bzw. ausblenden (`None`)
    PairingCode(Option<String>),
    /// Einstellungen geändert (Auto-Pause, Weiterhören, Lautstärkestufen)
    SettingsChanged(Settings),
    /// Aufstehlicht: nur die in der Eltern-App geänderten Felder (das Gerät
    /// übernimmt sie, ohne eigene neuere Werte zu überschreiben)
    WakeChanged(WakePatch),
    /// „10 s am Cassetto zeigen“: Aufstehlicht einmal ablaufen lassen
    WakePreview,
    /// „Jetzt starten“ mit Hörbuch: Einschlafhörbuch `episode` starten, Stopp
    /// nach `stop` Minuten (0 = am Ende des Hörbuchs). Kommt immer nach dem
    /// `WakeChanged` mit dem Start, damit das Gerät den Morgen schon als
    /// gestartet kennt.
    SleepStart { episode: i64, stop: u32 },
    /// „Hörbuch jetzt stoppen“: mit Ausblenden, das Rot läuft weiter
    SleepStop,
    /// „Jetzt aktualisieren“: Der Updater startet gleich (Sockellicht)
    UpdateRequested,
    /// „Herunterfahren“: logind hat angenommen, das Gerät geht gleich aus
    PowerOff,
}

/// Lokale Uhr des Aufstehlichts; `None` = Uhrzeit nicht synchronisiert.
pub type WakeClock = Arc<dyn Fn() -> Option<LocalTime> + Send + Sync>;

pub type EventSink = Arc<dyn Fn(WebEvent) + Send + Sync>;

/// Verbindung der App zu Spotify Soloist (Phase 5), für „Gerät“.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
pub struct SpotifyLink {
    /// WebSocket zu Soloist steht (Soloist läuft)
    pub connected: bool,
    /// ein Spotify-Konto hat „Cassetto“ gewählt
    pub logged_in: bool,
    /// Cassetto ist gerade das aktive Spotify-Gerät
    pub active: bool,
}

/// Sockellicht: eingebaut, und warum es gerade nicht leuchten kann.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LightLink {
    pub available: bool,
    pub problem: Option<String>,
}

/// Liest den aktuellen Zustand des Sockellichts.
pub type LightProbe = Arc<dyn Fn() -> LightLink + Send + Sync>;

/// Liest den aktuellen Zustand (aus dem Soloist-Client der App).
pub type SpotifyProbe = Arc<dyn Fn() -> SpotifyLink + Send + Sync>;
/// Öffnet eine weitere Verbindung zur Bibliothek (Import-Threads).
pub type Opener = Arc<dyn Fn() -> Option<Library> + Send + Sync>;

#[derive(Debug, Clone)]
pub struct WebConfig {
    pub port: u16,
    /// wenn `port` nicht geht (z. B. 80 ohne Berechtigung)
    pub fallback_port: Option<u16>,
    /// `<app>/covers`
    pub covers_dir: PathBuf,
    /// Gerätepfade (Update-Status, Update-Anforderung)
    pub paths: Paths,
    /// eigene Version
    pub version: String,
    /// Anzeigename im Kopf der App
    pub cassetto_name: String,
    /// Takt des Abgleichs „Neue Folgen automatisch“
    pub sync_every: Duration,
    /// erster Abgleich nach dem Start
    pub sync_first: Duration,
    /// laufende und wartende Importe (übersteht Neustarts); ohne: nur im
    /// Speicher
    pub pending_file: Option<PathBuf>,
    /// Nachtlichter (Karte und Gegenstelle, siehe [`lamps`]). Aus, solange es
    /// keine gebaute Lampe gibt.
    pub lamps: bool,
}

impl WebConfig {
    pub fn new(port: u16, covers_dir: PathBuf, version: &str) -> Self {
        Self {
            port,
            fallback_port: (port != 8080).then_some(8080),
            covers_dir,
            paths: Paths::default(),
            version: version.to_owned(),
            cassetto_name: "Cassetto".into(),
            sync_every: Duration::from_secs(3600),
            sync_first: Duration::from_secs(120),
            pending_file: None,
            lamps: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum JobState {
    Running,
    /// Spotify-Grenze: wartet bis `retry_at`, startet dann von selbst
    Waiting,
    Done,
    Failed,
}

impl JobState {
    /// läuft oder wartet (zählt für `MAX_IMPORTS` und doppelte Aufträge)
    pub fn active(&self) -> bool {
        matches!(self, JobState::Running | JobState::Waiting)
    }
}

/// Ein Import-Auftrag, wie er gespeichert wird (`pending-imports.json`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ImportRequest {
    /// Künstler-ID; bei einem Einschlafhörbuch (`sleep`) die Album-ID
    pub artist_id: String,
    pub name: String,
    /// Einschlafhörbuch: nur dieses eine Album in die versteckte Figur
    /// „Einschlafen“ und hinten an die Liste (statt einer ganzen Figur)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sleep: bool,
    #[serde(default)]
    pub auto_follow: bool,
    #[serde(default = "yes")]
    pub skip_music: bool,
    #[serde(default)]
    pub selected: Option<Vec<String>>,
    /// ausdrücklich abgewählte Alben („Auswählen“); fehlt (ältere
    /// Eltern-App): alle nicht gewählten gelten als abgewählt
    #[serde(default)]
    pub deselected: Option<Vec<String>>,
    /// Bild des Künstlers aus der Suche (wird das Bild der Figur; geladen
    /// nur von Spotifys CDN, sonst fragt der Cassetto Spotify selbst)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_url: Option<String>,
    /// begonnene Versuche (auch über Neustarts; ein Auftrag, der den Cassetto
    /// jedes Mal abstürzen lässt, endet so irgendwann)
    #[serde(default)]
    pub attempts: u32,
    /// Unix-Zeit des ersten Wartens (48-h-Grenze, übersteht Neustarts)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting_since: Option<u64>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Job {
    pub id: u64,
    pub state: JobState,
    pub name: String,
    /// Künstler-ID bzw. Album-ID (Einschlafhörbuch)
    pub artist_id: String,
    /// Einschlafhörbuch (Liste der Einschlafhörbücher, nicht die Figuren)
    pub sleep: bool,
    /// Einschlafhörbuch fertig: die Folge in der Liste
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episode_id: Option<i64>,
    /// Einschlafhörbuch fertig: neu geholt (`false`: stand schon in der Liste
    /// oder ist eine Folge einer Figur)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub added: Option<bool>,
    /// Einschlafhörbuch fertig: Folge dieser Figur aufgenommen
    #[serde(skip_serializing_if = "Option::is_none")]
    pub figure: Option<String>,
    #[serde(flatten)]
    pub progress: ImportProgress,
    pub message: Option<String>,
    pub character_id: Option<i64>,
    /// Spotify-Grenze erreicht: ab dieser Unix-Zeit wieder möglich
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_at: Option<u64>,
    /// gesetzt = abbrechen (Import vor dem nächsten Album, Warten sofort)
    #[serde(skip)]
    cancel: Arc<AtomicBool>,
}

/// Warum ein neuer Import-Auftrag nicht angenommen wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// dieselbe Figur läuft oder wartet schon
    Queued,
    /// schon `MAX_IMPORTS` Aufträge
    Busy,
}

/// Ende des Wartens auf die Spotify-Grenze.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wake {
    Ready,
    Cancelled,
    Shutdown,
}

/// Unix-Uhr und Schlafen der wartenden Importe (Tests ersetzen beides).
pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;
pub type Sleeper = Arc<dyn Fn(Duration) + Send + Sync>;

/// Wartende Importe schlafen höchstens so lange am Stück (Abbrechen,
/// Herunterfahren wirken spätestens danach).
pub const WAIT_STEP: Duration = Duration::from_secs(30);

/// Gemeinsamer Zustand aller Anfragen.
pub struct Shared {
    pub cfg: WebConfig,
    db: Mutex<Library>,
    opener: Opener,
    events: EventSink,
    provider: Arc<dyn CatalogProvider>,
    pairing: Mutex<pairing::Pairing>,
    jobs: Mutex<BTreeMap<u64, Job>>,
    next_job: AtomicU64,
    /// Import und Abgleich nacheinander (nie zwei gleichzeitig an der Bibliothek)
    catalog_lock: Mutex<()>,
    started: Instant,
    /// nur Tests: verschiebt die monotone Uhr der Kopplung
    time_shift_ms: AtomicU64,
    /// WLAN/Bluetooth (Einrichtungsseite, Status); ohne: Seite und Status leer
    system: OnceLock<cassetto_system::SystemHandle>,
    /// Soloist-Verbindung (nur mit `source = "soloist"`)
    spotify: OnceLock<SpotifyProbe>,
    /// Sockellicht (ohne: nicht eingebaut)
    light: OnceLock<LightProbe>,
    /// Uhr und Schlafen der wartenden Importe (ohne: Systemuhr)
    clock: OnceLock<(Clock, Sleeper)>,
    /// Uhr des Aufstehlichts (ohne: Systemuhr nur mit Synchronisation)
    wake_clock: OnceLock<WakeClock>,
    /// Nachtlichter: wer gerade verbunden ist, und ihre Uhr (ohne: Systemuhr nur
    /// mit Synchronisation)
    lamps: lamps::Live,
    lamp_clock: OnceLock<lamps::LampClock>,
    /// Programm endet: wartende Importe hören auf (bleiben gespeichert)
    stopping: AtomicBool,
    /// Einstellungen am Gerät offen (dann keine Vorschau des Aufstehlichts)
    device_settings_open: AtomicBool,
    /// laufende und wartende Importe je Auftrag (wie in `pending_file`)
    pending: Mutex<BTreeMap<u64, ImportRequest>>,
}

/// Erste Auftragsnummer: Unix-Zeit in Millisekunden.
fn first_job_id() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_millis() as u64)
        .max(1)
}

/// Mutex trotz Panic in einem anderen Handler weiterbenutzen.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    pub fn new(
        cfg: WebConfig,
        opener: Opener,
        provider: Arc<dyn CatalogProvider>,
        events: EventSink,
    ) -> Option<Arc<Self>> {
        let db = opener()?;
        // Nicht im Notbetrieb (leere Ersatz-Bibliothek im Speicher: sie hielte
        // jedes Cover für verwaist) und nicht schreibgeschützt
        if db.is_emergency() {
            log::warn!("Eltern-App im Notbetrieb: Cover-Ordner wird nicht aufgeräumt");
        } else if !db.is_read_only() {
            cassetto_catalog::import::cleanup_aborted(&db, &cfg.covers_dir);
        }
        Some(Arc::new(Self {
            cfg,
            db: Mutex::new(db),
            opener,
            events,
            provider,
            pairing: Mutex::new(pairing::Pairing::default()),
            jobs: Mutex::new(BTreeMap::new()),
            // eindeutig auch über Neustarts (Eltern-App fragt alte Nummern ab)
            next_job: AtomicU64::new(first_job_id()),
            catalog_lock: Mutex::new(()),
            started: Instant::now(),
            time_shift_ms: AtomicU64::new(0),
            system: OnceLock::new(),
            spotify: OnceLock::new(),
            light: OnceLock::new(),
            clock: OnceLock::new(),
            wake_clock: OnceLock::new(),
            lamps: lamps::Live::default(),
            lamp_clock: OnceLock::new(),
            stopping: AtomicBool::new(false),
            device_settings_open: AtomicBool::new(false),
            pending: Mutex::new(BTreeMap::new()),
        }))
    }

    /// Sockellicht anbinden (einmal, vor dem Start des Servers).
    pub fn set_light(&self, p: LightProbe) {
        let _ = self.light.set(p);
    }

    pub(crate) fn light(&self) -> LightLink {
        self.light.get().map(|p| p()).unwrap_or_default()
    }

    /// WLAN/Bluetooth anbinden (einmal, vor dem Start des Servers).
    pub fn set_system(&self, h: cassetto_system::SystemHandle) {
        let _ = self.system.set(h);
    }

    pub fn system(&self) -> Option<&cassetto_system::SystemHandle> {
        self.system.get()
    }

    /// Uhr des Aufstehlichts ersetzen (Tests).
    pub fn set_wake_clock(&self, clock: WakeClock) {
        let _ = self.wake_clock.set(clock);
    }

    /// Gerät meldet: Einstellungen (auch Lichtlabor) offen bzw. geschlossen.
    pub fn set_device_settings_open(&self, open: bool) {
        self.device_settings_open.store(open, Ordering::SeqCst);
    }

    pub fn device_settings_open(&self) -> bool {
        self.device_settings_open.load(Ordering::SeqCst)
    }

    /// Lokale Zeit fürs Aufstehlicht; `None` = nicht synchronisiert.
    pub fn wake_now(&self) -> Option<LocalTime> {
        match self.wake_clock.get() {
            Some(c) => c(),
            None => cassetto_library::wake::now_if_synced(),
        }
    }

    /// Soloist-Zustand anbinden (einmal, vor dem Start des Servers).
    pub fn set_spotify(&self, probe: SpotifyProbe) {
        let _ = self.spotify.set(probe);
    }

    pub fn spotify(&self) -> Option<SpotifyLink> {
        self.spotify.get().map(|p| p())
    }

    /// Kopplungscode vom Gerät aus anzeigen (Einstellungen am Gerät,
    /// „Eltern-App verbinden“). Gilt noch ein Code, wird er erneut gezeigt.
    /// Fehler: Wartezeit nach zu vielen Fehlversuchen (Text).
    pub fn show_pairing_code(&self) -> Result<(), String> {
        let r = lock(&self.pairing).start(self.mono(), pairing::random_code);
        match r {
            pairing::StartResult::New(code) | pairing::StartResult::Same(code, _) => {
                log::info!("Kopplung: Code vom Gerät aus angezeigt");
                self.emit(WebEvent::PairingCode(Some(code)));
                Ok(())
            }
            pairing::StartResult::Wait(d) => Err(api::wait_text(d)),
        }
    }

    fn db(&self) -> MutexGuard<'_, Library> {
        lock(&self.db)
    }

    fn emit(&self, e: WebEvent) {
        (self.events)(e);
    }

    /// Monotone Zeit seit Start (Kopplung).
    fn mono(&self) -> Duration {
        self.started.elapsed() + Duration::from_millis(self.time_shift_ms.load(Ordering::SeqCst))
    }

    #[cfg(test)]
    fn advance(&self, d: Duration) {
        self.time_shift_ms
            .fetch_add(d.as_millis() as u64, Ordering::SeqCst);
    }

    /// Uhr und Schlafen der wartenden Importe ersetzen (Tests; einmal, vor
    /// dem ersten Import).
    pub fn set_clock(&self, now: Clock, sleep: Sleeper) {
        let _ = self.clock.set((now, sleep));
    }

    /// Unix-Zeit (Sekunden)
    pub(crate) fn now(&self) -> u64 {
        match self.clock.get() {
            Some((now, _)) => now(),
            None => cassetto_library::unix_now().max(0) as u64,
        }
    }

    fn sleep(&self, d: Duration) {
        match self.clock.get() {
            Some((_, sleep)) => sleep(d),
            None => std::thread::sleep(d),
        }
    }

    /// Programm endet: wartende Importe beenden (sie bleiben in
    /// `pending_file` und laufen nach dem Neustart weiter).
    pub fn shutdown(&self) {
        self.stopping.store(true, Ordering::SeqCst);
    }

    /// Bis `until` (Unix-Zeit) warten, in Schritten von höchstens
    /// [`WAIT_STEP`]; früher zurück bei Abbruch oder Programmende.
    pub(crate) fn wait_until(&self, until: u64, cancel: &AtomicBool) -> Wake {
        loop {
            if cancel.load(Ordering::SeqCst) {
                return Wake::Cancelled;
            }
            if self.stopping.load(Ordering::SeqCst) {
                return Wake::Shutdown;
            }
            let now = self.now();
            if now >= until {
                return Wake::Ready;
            }
            self.sleep(Duration::from_secs(until - now).min(WAIT_STEP));
        }
    }

    /// Laufende und wartende Aufträge (Figuren-Liste der Eltern-App).
    pub fn active_job_list(&self) -> Vec<Job> {
        lock(&self.jobs)
            .values()
            .filter(|j| j.state.active())
            .cloned()
            .collect()
    }

    /// Neuen Auftrag anlegen, wenn für diese Figur (bzw. dieses
    /// Einschlafhörbuch) keiner läuft oder wartet und höchstens `max - 1`
    /// andere aktiv sind.
    fn new_job(
        &self,
        name: &str,
        artist_id: &str,
        sleep: bool,
        max: usize,
    ) -> Result<(u64, Arc<AtomicBool>), Refused> {
        let mut jobs = lock(&self.jobs);
        let active: Vec<&Job> = jobs.values().filter(|j| j.state.active()).collect();
        if active
            .iter()
            .any(|j| j.artist_id == artist_id && j.sleep == sleep)
        {
            return Err(Refused::Queued);
        }
        if active.len() >= max {
            return Err(Refused::Busy);
        }
        let id = self.next_job.fetch_add(1, Ordering::SeqCst);
        let cancel = Arc::new(AtomicBool::new(false));
        jobs.insert(
            id,
            Job {
                id,
                state: JobState::Running,
                name: name.to_owned(),
                artist_id: artist_id.to_owned(),
                sleep,
                episode_id: None,
                added: None,
                figure: None,
                progress: ImportProgress::default(),
                message: None,
                character_id: None,
                retry_at: None,
                cancel: cancel.clone(),
            },
        );
        // die letzten 32 behalten (laufende und wartende immer)
        while jobs.len() > 32 {
            let Some(old) = jobs.values().find(|j| !j.state.active()).map(|j| j.id) else {
                break;
            };
            jobs.remove(&old);
        }
        Ok((id, cancel))
    }

    fn update_job(&self, id: u64, f: impl FnOnce(&mut Job)) {
        if let Some(j) = lock(&self.jobs).get_mut(&id) {
            f(j);
        }
    }

    /// Wartender Auftrag startet neu: `false`, wenn er inzwischen
    /// abgebrochen wurde (unter derselben Sperre wie [`Self::cancel_job`]).
    pub(crate) fn resume_job(&self, id: u64) -> bool {
        let mut jobs = lock(&self.jobs);
        let Some(j) = jobs.get_mut(&id) else {
            return false;
        };
        if j.cancel.load(Ordering::SeqCst) || j.state != JobState::Waiting {
            return false;
        }
        j.state = JobState::Running;
        j.retry_at = None;
        j.message = None;
        true
    }

    /// Auftrag abbrechen. Wartende enden sofort, laufende vor dem nächsten
    /// Album. `None`: unbekannt; `Some(false)`: schon fertig.
    pub fn cancel_job(&self, id: u64) -> Option<bool> {
        {
            let mut jobs = lock(&self.jobs);
            let j = jobs.get_mut(&id)?;
            if !j.state.active() {
                return Some(false);
            }
            j.cancel.store(true, Ordering::SeqCst);
            if j.state == JobState::Waiting {
                j.state = JobState::Failed;
                j.message = Some(cassetto_catalog::import::ImportError::Cancelled.to_string());
                j.retry_at = None;
            }
        }
        log::info!("Import-Auftrag {id} abgebrochen");
        self.pending_remove(id);
        Some(true)
    }

    // ------------------------------------------------ gespeicherte Aufträge

    pub(crate) fn pending_add(&self, id: u64, req: &ImportRequest) {
        let mut p = lock(&self.pending);
        p.insert(id, req.clone());
        self.save_pending(&p);
    }

    /// Gespeicherten Auftrag aktualisieren (Versuche, Wartebeginn); nicht,
    /// wenn er inzwischen abgebrochen wurde.
    pub(crate) fn pending_update(&self, id: u64, req: &ImportRequest) {
        let mut p = lock(&self.pending);
        if let Some(r) = p.get_mut(&id) {
            *r = req.clone();
            self.save_pending(&p);
        }
    }

    pub(crate) fn pending_remove(&self, id: u64) {
        let mut p = lock(&self.pending);
        if p.remove(&id).is_some() {
            self.save_pending(&p);
        }
    }

    fn save_pending(&self, p: &BTreeMap<u64, ImportRequest>) {
        let Some(path) = &self.cfg.pending_file else {
            return;
        };
        let list: Vec<&ImportRequest> = p.values().collect();
        let r = serde_json::to_vec_pretty(&list)
            .map_err(std::io::Error::other)
            .and_then(|b| {
                let tmp = path.with_extension("json.tmp");
                std::fs::write(&tmp, b)?;
                std::fs::rename(&tmp, path)
            });
        if let Err(e) = r {
            log::warn!("{}: {e}", path.display());
        }
    }

    /// Nach dem Start: gespeicherte Aufträge (Neustart während eines
    /// Imports oder während des Wartens) wieder einreihen.
    pub fn resume_pending(self: &Arc<Self>) {
        let Some(path) = &self.cfg.pending_file else {
            return;
        };
        let list: Vec<ImportRequest> = match std::fs::read(path) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|e| {
                log::warn!("{}: unlesbar ({e}), ignoriert", path.display());
                Vec::new()
            }),
            Err(_) => return,
        };
        if self.db().is_read_only() {
            return;
        }
        // alte Liste ersetzen (neue Auftragsnummern)
        self.save_pending(&lock(&self.pending));
        for req in list.into_iter().take(api::MAX_IMPORTS) {
            if !api::valid_request(&req) {
                log::warn!("Gespeicherter Import ungültig, übersprungen");
                continue;
            }
            // Einschlafhörbuch: Der Import erkennt selbst, ob es schon da ist
            let there = !req.sleep
                && self
                    .db()
                    .character_by_source(&self.provider.artist_ref(&req.artist_id))
                    .ok()
                    .flatten()
                    .is_some();
            if there {
                log::info!("Gespeicherter Import {}: schon auf Cassetto", req.name);
                continue;
            }
            if req.attempts >= api::MAX_ATTEMPTS {
                log::warn!(
                    "Gespeicherter Import {}: schon {} Versuche, aufgegeben",
                    req.name,
                    req.attempts
                );
                continue;
            }
            log::info!("Gespeicherter Import {} wird fortgesetzt", req.name);
            if let Err(e) = api::spawn_import(self, req, true) {
                log::warn!("Gespeicherter Import nicht startbar: {e:?}");
            }
        }
    }

    pub fn job(&self, id: u64) -> Option<Job> {
        lock(&self.jobs).get(&id).cloned()
    }

    /// Abgleich „Neue Folgen automatisch“ für alle fälligen Figuren, danach
    /// fehlende Figurenbilder nachladen (blockierend). Fehlt der Zugang oder
    /// das Netz: nichts, nächster Versuch beim nächsten Takt.
    pub fn run_sync(&self) {
        let _g = lock(&self.catalog_lock);
        let Some(mut lib) = (self.opener)() else {
            return;
        };
        if lib.is_read_only() {
            return;
        }
        let now = cassetto_library::unix_now();
        let report = cassetto_catalog::import::sync_all(
            &mut lib,
            &*self.provider,
            &self.cfg.covers_dir,
            now,
        );
        if let Some(e) = &report.aborted {
            log::info!("Abgleich abgebrochen: {e}");
        }
        if report.failed > 0 {
            log::warn!("Abgleich: {} Figur(en) übersprungen", report.failed);
        }
        let images = cassetto_catalog::import::backfill_images(
            &lib,
            &*self.provider,
            &self.cfg.covers_dir,
            now,
        );
        if let Some(e) = &images.aborted {
            log::info!("Figurenbilder: Nachladen abgebrochen ({e})");
        }
        if report.changed.is_empty() {
            log::debug!("Abgleich: nichts Neues");
            if images.added > 0 {
                // Kacheln auf dem Gerät mit Bild neu aufbauen
                self.emit(WebEvent::LibraryChanged { toast: None });
            }
            return;
        }
        let names: Vec<&str> = report.changed.values().map(|(n, _)| n.as_str()).collect();
        log::info!("Abgleich: neue Folgen für {}", names.join(", "));
        self.emit(WebEvent::LibraryChanged {
            toast: Some(match names.as_slice() {
                [one] => format!("Neue Folge: {one}"),
                _ => "Neue Folgen".into(),
            }),
        });
    }
}

/// Startet den Web-Server im eigenen Thread. Panics oder Fehler beim Öffnen
/// des Ports beenden nie die App: Der Aufpasser startet ihn neu (Pause
/// 2 s, 4 s, … höchstens 60 s).
pub fn spawn(shared: Arc<Shared>) -> std::io::Result<std::thread::JoinHandle<()>> {
    shared.resume_pending();
    std::thread::Builder::new()
        .name("web".into())
        .spawn(move || {
            let mut failures = 0u32;
            loop {
                let s = shared.clone();
                let started = Instant::now();
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(s)));
                match result {
                    Ok(Ok(())) => log::warn!("Web-Server beendet, starte neu"),
                    Ok(Err(e)) => log::error!("Web-Server: {e}"),
                    Err(_) => log::error!("Web-Server: Panic, starte neu"),
                }
                if started.elapsed() > Duration::from_secs(300) {
                    failures = 0;
                }
                failures += 1;
                let wait = Duration::from_secs((1u64 << failures.min(6)).min(60));
                std::thread::sleep(wait);
            }
        })
}

async fn bind(port: u16) -> std::io::Result<tokio::net::TcpListener> {
    // IPv6 mit IPv4 (cassetto.local löst oft zuerst per IPv6 auf), sonst nur IPv4
    match tokio::net::TcpListener::bind(("::", port)).await {
        Ok(l) => Ok(l),
        Err(_) => tokio::net::TcpListener::bind(("0.0.0.0", port)).await,
    }
}

fn run(shared: Arc<Shared>) -> std::io::Result<()> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()?;
    rt.block_on(async move {
        let listener = match bind(shared.cfg.port).await {
            Ok(l) => l,
            Err(e) => match shared.cfg.fallback_port {
                Some(p) => {
                    log::warn!("Port {} nicht verfügbar ({e}), nehme {p}", shared.cfg.port);
                    bind(p).await?
                }
                None => return Err(e),
            },
        };
        log::info!(
            "Eltern-App: http://{} (Port {})",
            "cassetto.local",
            listener.local_addr().map(|a| a.port()).unwrap_or(0)
        );
        // Abgleich „Neue Folgen automatisch“
        let s = shared.clone();
        tokio::spawn(async move {
            tokio::time::sleep(s.cfg.sync_first).await;
            loop {
                let t = s.clone();
                if tokio::task::spawn_blocking(move || t.run_sync())
                    .await
                    .is_err()
                {
                    log::error!("Abgleich: Panic");
                }
                tokio::time::sleep(s.cfg.sync_every).await;
            }
        });
        // Abgelaufene Kopplungscodes blendet das Gerät selbst aus (eigener
        // Timer, `CODE_TTL`); hier läuft dafür kein Takt (keine Aufwachvorgänge
        // im Leerlauf). Der Server prüft den Ablauf beim nächsten Versuch.
        // Adresse des Gegenübers: Einrichtungs-API nur aus dem Hotspot-Netz
        server::serve(listener, api::router(shared), server::Limits::default()).await;
        Ok(())
    })
}
