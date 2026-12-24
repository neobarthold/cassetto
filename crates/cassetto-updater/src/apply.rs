//! Abläufe des Updaters: prüfen und installieren, Probestart, Bestätigen,
//! Rückfall, Prüfung beim Booten.
//!
//! Zustände eines Updates (`update-state.json`, Feld `trial`):
//!
//! ```text
//!   keine trial ──check-and-apply──► trial (current = neu, previous = alt)
//!                                      │
//!        ┌─────────── gesund ──────────┤──────── nicht gesund / Zeit um ───────┐
//!        ▼                             │                                       ▼
//!   bestätigt: trial weg,              │ Neustart/Stromausfall           rolled-back: current = alt,
//!   alt bleibt als Reserve             └──► boot-check ──────────────►   Daten zurück, neu in `failed`
//!
//!   Migration verlangt Neustart: trial.reboot_pending = true → Neustart →
//!   boot-check startet den Probestart im neuen Boot → cassetto-trial.service
//!   bewertet ihn (gesund → bestätigt, sonst Rückfall).
//! ```
//!
//! Reihenfolge beim Installieren (jeder Schritt erst, wenn der vorige auf der
//! Karte ist, siehe [`fsutil::sync_all`]):
//!
//! ```text
//!   laden, prüfen, entpacken (+sync) → App stoppen → App-Daten sichern (+sync)
//!   → Migrationen (+sync je Migration) → trial speichern → umschalten
//! ```

use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use cassetto_common::paths::{self, Paths};
use cassetto_common::status::{self, Trial, UpdateResult, UpdateState, UpdateStatus};
use minisign_verify::PublicKey;
use semver::Version;

use crate::archive;
use crate::config::Channel;
use crate::fsutil;
use crate::log;
use crate::migrate;
use crate::source::{self, Release, Source, SourceError};
use crate::system::{System, UnitState};
use crate::verify::{self, Manifest};

/// Größenlimits beim Laden
const MAX_MANIFEST: u64 = 64 * 1024;
const MAX_SIG: u64 = 8 * 1024;
const MAX_TARBALL: u64 = 256 * 1024 * 1024;

/// So viel muss nach der Datensicherung noch frei sein
const SPACE_RESERVE: u64 = 64 * 1024 * 1024;

/// Units des Update-Wegs. Vor dem Bestätigen müssen sie geladen und nicht
/// maskiert sein (eine leere Unit-Datei gilt bei systemd als maskiert).
pub const UPDATE_UNITS: &[&str] = &[
    "cassetto-update.timer",
    "cassetto-update.service",
    // „Jetzt aktualisieren“ aus der Eltern-App (ab 0.3.0, Migration 0005)
    "cassetto-update.path",
    "cassetto-boot-check.service",
    "cassetto-trial.service",
];

#[derive(Debug, Clone)]
pub struct Timing {
    /// Probestart: so lange darf die neue Version brauchen, bis sie gesund ist
    pub health_timeout: Duration,
    /// So lange muss sie danach gesund bleiben, ohne Neustart (länger als
    /// `WatchdogSec=30` in cassetto.service, damit ein Hänger auffällt)
    pub settle: Duration,
    /// Obergrenze für den ganzen Probestart
    pub max_total: Duration,
    pub poll: Duration,
    /// boot-check: ein unbestätigter Probestart aus diesem Boot, der älter
    /// ist, gilt als abgebrochen
    pub trial_max_age: u64,
    /// Netz nach dem Booten noch nicht da: so oft erneut versuchen …
    pub net_retries: u32,
    /// … mit dieser Pause
    pub net_retry_pause: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            health_timeout: Duration::from_secs(90),
            settle: Duration::from_secs(60),
            max_total: Duration::from_secs(180),
            poll: Duration::from_secs(1),
            trial_max_age: 300,
            net_retries: 6,
            net_retry_pause: Duration::from_secs(10),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Healthy,
    Unhealthy(String),
}

/// Bewertet den Probestart anhand wiederholter Beobachtungen.
///
/// Gesund: `cassetto.service` ist `active` (die App hat `READY=1` gemeldet,
/// nachdem der erste Frame gezeichnet war) und `/run/cassetto/healthy` enthält
/// die erwartete Version, und das bleibt `settle` lang so, ohne dass
/// `NRestarts` sich ändert.
/// Nicht gesund: Dienst `failed`; vor „gesund“ mindestens 2 automatische
/// Neustarts (Absturzschleife) oder `timeout` abgelaufen; nach „gesund“ jeder
/// Neustart (später Absturz, Watchdog) und jedes Verlassen des gesunden
/// Zustands; `max_total` abgelaufen.
pub struct HealthWatch {
    timeout: Duration,
    settle: Duration,
    max_total: Duration,
    base_restarts: u32,
    /// Seit wann gesund, mit `NRestarts` zu diesem Zeitpunkt
    healthy_since: Option<(Duration, u32)>,
}

impl HealthWatch {
    pub fn new(timing: &Timing, base_restarts: u32) -> Self {
        Self {
            timeout: timing.health_timeout,
            settle: timing.settle,
            max_total: timing.max_total,
            base_restarts,
            healthy_since: None,
        }
    }

    pub fn observe(
        &mut self,
        elapsed: Duration,
        unit: &UnitState,
        reported: Option<&str>,
        expected: &str,
    ) -> Option<Verdict> {
        let restarts = unit.n_restarts.saturating_sub(self.base_restarts);
        if unit.active == "failed" {
            return Some(Verdict::Unhealthy(format!(
                "Dienst ist abgestürzt ({restarts} Neustarts)"
            )));
        }
        let healthy = unit.active == "active" && reported == Some(expected);
        if let Some((since, r0)) = self.healthy_since {
            let after = elapsed.saturating_sub(since).as_secs();
            if unit.n_restarts != r0 {
                return Some(Verdict::Unhealthy(format!(
                    "nach {after} s gesund neu gestartet (Absturz oder Watchdog)"
                )));
            }
            if !healthy {
                return Some(Verdict::Unhealthy(format!(
                    "nach {after} s gesund nicht mehr gesund (Dienst {}/{})",
                    unit.active, unit.sub
                )));
            }
            if elapsed.saturating_sub(since) >= self.settle {
                return Some(Verdict::Healthy);
            }
            if elapsed >= self.max_total {
                return Some(Verdict::Unhealthy(format!(
                    "Probestart nach {} s nicht abgeschlossen",
                    self.max_total.as_secs()
                )));
            }
            return None;
        }
        if restarts >= 2 {
            return Some(Verdict::Unhealthy(format!(
                "Absturzschleife ({restarts} Neustarts)"
            )));
        }
        if healthy {
            self.healthy_since = Some((elapsed, unit.n_restarts));
            return (self.settle.is_zero()).then_some(Verdict::Healthy);
        }
        if elapsed >= self.timeout {
            let what = if unit.active == "active" {
                match reported {
                    Some(v) => format!("meldet Version {v}"),
                    None => "hat keinen ersten Frame gemeldet".into(),
                }
            } else {
                format!("Dienst {}/{}", unit.active, unit.sub)
            };
            return Some(Verdict::Unhealthy(format!(
                "nach {} s nicht gesund ({what})",
                self.timeout.as_secs()
            )));
        }
        None
    }
}

pub struct Updater<'a> {
    pub paths: Paths,
    pub sys: &'a dyn System,
    pub key: PublicKey,
    pub timing: Timing,
    /// Version dieses Updaters (für `min_updater_version`)
    pub own_version: Version,
}

/// Fehler beim Vorbereiten einer Release
enum Prep {
    Offline(String),
    Failed(String),
}

impl From<SourceError> for Prep {
    fn from(e: SourceError) -> Self {
        match e {
            SourceError::Offline(m) => Prep::Offline(m),
            SourceError::Other(m) => Prep::Failed(m),
        }
    }
}

impl From<String> for Prep {
    fn from(e: String) -> Self {
        Prep::Failed(e)
    }
}

/// Ergebnis von `install`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installed {
    /// Version ist schon aktiv, nichts geändert
    Unchanged,
    /// eingerichtet; `true`: eine Migration verlangt einen Neustart
    Done { reboot: bool },
}

/// Ergebnis von `restore`
#[derive(Debug, Clone, PartialEq, Eq)]
enum Restore {
    Done,
    /// keine Sicherung vorhanden, Daten bleiben
    NoBackup,
    /// zu wenig Platz für die Kopie, Daten bleiben (Grund)
    NoSpace(String),
}

/// Muss die App gestartet werden? Nur wenn sie ganz aus ist (`inactive`)
/// oder aufgegeben hat (`failed`); startet, stoppt oder läuft sie, oder ist
/// der Zustand unbekannt, nichts tun.
pub fn app_is_down(u: &UnitState) -> bool {
    matches!(u.active.as_str(), "inactive" | "failed")
}

impl Updater<'_> {
    // ------------------------------------------------------------ Hilfen

    /// App starten, wenn kein Probestart offen ist und `cassetto.service` nicht
    /// läuft (Updater zwischen „App stoppen“ und „Umschalten“ gestorben,
    /// Stoppen gescheitert …). `true`: gestartet.
    fn ensure_app_with(&self, state: &UpdateState) -> bool {
        if let Some(t) = &state.trial {
            log!(
                "ensure-app: Probestart von {} offen, App bleibt, wie sie ist",
                t.version
            );
            return false;
        }
        let u = self.sys.app_state();
        if !app_is_down(&u) {
            return false;
        }
        log!(
            "cassetto.service ist {}/{}, starte die App",
            u.active,
            u.sub
        );
        if let Err(e) = self.sys.start_app() {
            log!("Warnung: App starten: {e}");
        }
        true
    }

    /// `ensure-app` (ExecStopPost von cassetto-update.service): siehe
    /// [`Self::ensure_app_with`].
    pub fn ensure_app(&self) -> bool {
        self.ensure_app_with(&self.load_state())
    }

    pub fn current_version(&self) -> Option<String> {
        fsutil::link_version(&self.paths.current())
    }

    fn load_state(&self) -> UpdateState {
        match status::read_json(&self.paths.state_file()) {
            Ok(s) => s.unwrap_or_default(),
            Err(e) => {
                log!("update-state.json unlesbar ({e}), beginne neu");
                UpdateState::default()
            }
        }
    }

    fn save_state(&self, s: &UpdateState) {
        if let Err(e) = status::write_json(&self.paths.state_file(), s) {
            log!("FEHLER: update-state.json schreiben: {e}");
        }
    }

    /// Schreibt `update-status.json` und gibt das Ergebnis zurück.
    fn finish(&self, result: UpdateResult, message: impl Into<String>) -> UpdateResult {
        let message = message.into();
        let prev: Option<UpdateStatus> =
            status::read_json(&self.paths.status_file()).ok().flatten();
        let s = UpdateStatus::next(
            prev.as_ref(),
            self.sys.now(),
            result,
            message.clone(),
            self.current_version().unwrap_or_default(),
        );
        log!("Ergebnis: {result:?}: {message}");
        if let Err(e) = status::write_json(&self.paths.status_file(), &s) {
            log!("FEHLER: update-status.json schreiben: {e}");
        }
        result
    }

    /// Exklusiver Lauf (flock). `None`: ein anderer Lauf ist aktiv.
    pub fn lock(&self) -> Result<Option<std::fs::File>, String> {
        std::fs::create_dir_all(&self.paths.run_updater)
            .map_err(|e| format!("{}: {e}", self.paths.run_updater.display()))?;
        let f = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.paths.lock_file())
            .map_err(|e| format!("Lock: {e}"))?;
        match f.try_lock() {
            Ok(()) => Ok(Some(f)),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(std::fs::TryLockError::Error(e)) => Err(format!("Lock: {e}")),
        }
    }

    /// Wie [`Self::lock`], wartet aber höchstens `timeout` auf einen anderen Lauf.
    pub fn lock_wait(&self, timeout: Duration) -> Result<std::fs::File, String> {
        let t0 = self.sys.mono();
        let mut said = false;
        loop {
            if let Some(f) = self.lock()? {
                return Ok(f);
            }
            if self.sys.mono().saturating_sub(t0) >= timeout {
                return Err(format!(
                    "ein anderer Lauf des Updaters ist nach {} s noch aktiv",
                    timeout.as_secs()
                ));
            }
            if !said {
                log!(
                    "Ein anderer Lauf ist aktiv, warte (höchstens {} s) …",
                    timeout.as_secs()
                );
                said = true;
            }
            self.sys.sleep(Duration::from_secs(1));
        }
    }

    fn reported_version(&self) -> Option<String> {
        std::fs::read_to_string(self.paths.healthy_file())
            .ok()
            .map(|s| s.trim().to_owned())
    }

    fn wait_healthy(&self, expected: &str, base_restarts: u32) -> Verdict {
        let mut watch = HealthWatch::new(&self.timing, base_restarts);
        let t0 = self.sys.mono();
        loop {
            let unit = self.sys.app_state();
            let reported = self.reported_version();
            let elapsed = self.sys.mono().saturating_sub(t0);
            if let Some(v) = watch.observe(elapsed, &unit, reported.as_deref(), expected) {
                return v;
            }
            self.sys.sleep(self.timing.poll);
        }
    }

    /// Update-Weg der neuen Version: Ihr Updater startet und nennt die
    /// richtige Version, die Units sind geladen und nicht maskiert/leer.
    fn check_update_path(&self, version: &str) -> Result<(), String> {
        let bin = self.paths.release(version).join("bin/cassetto-updater");
        let out = self.sys.program_version(&bin)?;
        if out.split_whitespace().last() != Some(version) {
            return Err(format!(
                "Updater der neuen Version meldet {out:?} statt {version}"
            ));
        }
        for unit in UPDATE_UNITS {
            let (load, file) = self.sys.unit_file_state(unit);
            if load != "loaded" || file.is_empty() || file.starts_with("masked") || file == "bad" {
                return Err(format!("{unit}: LoadState={load}, UnitFileState={file}"));
            }
        }
        Ok(())
    }

    fn rel_link(version: &str) -> PathBuf {
        Path::new("releases").join(version)
    }

    // ------------------------------------------------------------ Daten sichern

    /// Platz für `need` Bytes plus [`SPACE_RESERVE`] in `data/`?
    fn check_space(&self, need: u64, what: &str) -> Result<(), String> {
        let free = self.sys.free_space(&self.paths.data)?;
        if free < need.saturating_add(SPACE_RESERVE) {
            return Err(format!(
                "zu wenig Platz für {what} ({} MB nötig, {} MB frei)",
                (need + SPACE_RESERVE) / 1_000_000,
                free / 1_000_000
            ));
        }
        Ok(())
    }

    /// Prüft, ob die Sicherung der App-Daten Platz hat. Eine vorhandene
    /// Sicherung derselben Version zählt nicht als frei: Sie wird erst
    /// ersetzt, wenn die neue (`.partial`) fertig ist, beide liegen also
    /// gleichzeitig auf der Karte.
    fn check_backup_space(&self) -> Result<(), String> {
        let need = fsutil::tree_size(&self.paths.app_data(), paths::BACKUP_EXCLUDE)?;
        self.check_space(need, "die Datensicherung")
    }

    /// Sichert die App-Daten (`app/`, ohne große Medien, siehe
    /// [`paths::BACKUP_EXCLUDE`]) nach `backup-<version>/app/`. Erst in einen
    /// Hilfsordner, `sync`, dann umbenennen: Eine Sicherung unter dem
    /// richtigen Namen ist immer vollständig.
    fn backup(&self, version: &str) -> Result<(), String> {
        let dst = self.paths.backup(version);
        let partial = self.paths.data.join(format!("backup-{version}.partial"));
        fsutil::remove(&partial)?;
        // Sicherung nur für root (700), schon beim Anlegen
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&partial)
            .map_err(|e| format!("{}: {e}", partial.display()))?;
        let app = self.paths.app_data();
        if app.is_dir() {
            fsutil::copy_tree(&app, &partial.join("app"), paths::BACKUP_EXCLUDE)?;
        }
        fsutil::sync_all();
        fsutil::remove(&dst)?;
        std::fs::rename(&partial, &dst).map_err(|e| format!("{}: {e}", dst.display()))?;
        fsutil::sync_dir(&self.paths.data);
        Ok(())
    }

    fn restore_tmp(&self) -> PathBuf {
        self.paths.data.join("app.restore")
    }

    /// Räumt die Reste eines unterbrochenen oder gescheiterten Zurückspielens
    /// auf, ohne Medien zu verlieren: einen halben Tausch ohne RENAME_EXCHANGE
    /// zu Ende führen, Medienordner ([`paths::BACKUP_EXCLUDE`]), die schon
    /// nach `app.restore/` gewandert waren, zurück nach `app/` (+ `sync`),
    /// erst dann `app.restore/` löschen.
    fn recover_restore(&self) -> Result<(), String> {
        let app = self.paths.app_data();
        let tmp = self.restore_tmp();
        fsutil::finish_exchange(&tmp, &app)?;
        if !fsutil::present(&tmp) {
            return Ok(());
        }
        let media: Vec<&str> = paths::BACKUP_EXCLUDE
            .iter()
            .copied()
            .filter(|n| fsutil::present(&tmp.join(n)))
            .collect();
        if !media.is_empty() {
            if fsutil::present(&app) {
                log!("Medien aus unterbrochenem Zurückspielen zurück nach app/: {media:?}");
                for name in &media {
                    fsutil::move_missing(&tmp.join(name), &app.join(name))?;
                }
            } else {
                // kein app/ (kommt im Ablauf nicht vor): dann wird der Hilfsordner
                // mit den Medien zu app/, statt die Medien zu löschen
                log!("app/ fehlt, nehme {} samt Medien", tmp.display());
                std::fs::rename(&tmp, &app).map_err(|e| format!("{}: {e}", app.display()))?;
            }
            fsutil::sync_all();
        }
        fsutil::remove(&tmp)
    }

    /// Spielt `backup-<version>/app/` zurück: Kopie in einen Hilfsordner,
    /// ausgenommene Medien aus dem aktuellen `app/` hinüber, `sync`, dann
    /// beide Ordner tauschen ([`fsutil::exchange`]). Nach einem Stromausfall
    /// ist `app/` alt oder neu, nie halb; Medien liegen dann in `app/` oder
    /// `app.restore/`, und [`Self::recover_restore`] (am Anfang jedes
    /// Zurückspielens und beim Aufräumen) holt sie zurück. Scheitert ein
    /// Schritt, ebenso.
    fn restore(&self, version: &str) -> Result<Restore, String> {
        self.recover_restore()?;
        let src = self.paths.backup(version).join("app");
        if !src.is_dir() {
            log!("Keine Datensicherung für {version}, Daten bleiben wie sie sind");
            return Ok(Restore::NoBackup);
        }
        let need = fsutil::tree_size(&src, &[])?;
        if let Err(e) = self.check_space(need, "das Zurückspielen der Daten") {
            return Ok(Restore::NoSpace(e));
        }
        if let Err(e) = self.restore_steps(&src) {
            if let Err(e2) = self.recover_restore() {
                log!("FEHLER: Aufräumen nach gescheitertem Zurückspielen: {e2}");
            }
            return Err(e);
        }
        if let Err(e) = fsutil::remove(&self.restore_tmp()) {
            // Daten sind zurück; der Rest wird beim nächsten Mal entfernt
            log!("Warnung: {e}");
        }
        Ok(Restore::Done)
    }

    fn restore_steps(&self, src: &Path) -> Result<(), String> {
        let app = self.paths.app_data();
        let tmp = self.restore_tmp();
        fsutil::copy_tree(src, &tmp, &[])?;
        fsutil::checkpoint("restore:copied")?;
        for name in paths::BACKUP_EXCLUDE {
            let (from, to) = (app.join(name), tmp.join(name));
            if fsutil::present(&from) && !fsutil::present(&to) {
                std::fs::rename(&from, &to).map_err(|e| format!("{}: {e}", from.display()))?;
                fsutil::checkpoint("restore:moved")?;
            }
        }
        fsutil::sync_all();
        fsutil::checkpoint("restore:synced")?;
        if fsutil::present(&app) {
            fsutil::exchange(&tmp, &app)?;
            fsutil::checkpoint("restore:exchanged")?;
        } else {
            std::fs::rename(&tmp, &app).map_err(|e| format!("{}: {e}", app.display()))?;
            fsutil::sync_dir(&self.paths.data);
        }
        Ok(())
    }

    // ------------------------------------------------------------ Laden + Prüfen

    /// Lädt Manifest und Tarball einer Release, prüft Signaturen und
    /// Prüfsumme und entpackt nach `releases/<version>`.
    fn prepare(
        &self,
        src: &dyn Source,
        rel: &Release,
        channel: Channel,
        replace_active: bool,
    ) -> Result<String, Prep> {
        let version = rel.version.to_string();
        let dl = self.paths.downloads().join(&version);
        fsutil::remove(&dl)?;
        std::fs::create_dir_all(&dl).map_err(|e| format!("{}: {e}", dl.display()))?;
        let result = self.prepare_in(src, rel, &version, &dl, channel, replace_active);
        let _ = fsutil::remove(&self.paths.downloads());
        result
    }

    fn prepare_in(
        &self,
        src: &dyn Source,
        rel: &Release,
        version: &str,
        dl: &Path,
        channel: Channel,
        replace_active: bool,
    ) -> Result<String, Prep> {
        let need = |name: &str| {
            rel.asset(name)
                .ok_or_else(|| Prep::Failed(format!("Release {} ohne {name}", rel.tag)))
        };
        let man_sig_name = format!("{}.minisig", source::MANIFEST);
        src.download(
            need(source::MANIFEST)?,
            &dl.join(source::MANIFEST),
            MAX_MANIFEST,
        )?;
        src.download(need(&man_sig_name)?, &dl.join(&man_sig_name), MAX_SIG)?;
        let sig = std::fs::read_to_string(dl.join(&man_sig_name)).map_err(|e| e.to_string())?;
        verify::verify_file(&self.key, &dl.join(source::MANIFEST), &sig)?;
        let manifest =
            Manifest::parse(&std::fs::read(dl.join(source::MANIFEST)).map_err(|e| e.to_string())?)?;
        self.check_manifest(&manifest, version, channel)?;

        let tar_sig_name = format!("{}.minisig", manifest.tarball);
        let tar_path = dl.join(&manifest.tarball);
        let limit = manifest.size.min(MAX_TARBALL);
        log!("Lade {} ({} kB) …", manifest.tarball, manifest.size / 1024);
        src.download(need(&manifest.tarball)?, &tar_path, limit)?;
        src.download(need(&tar_sig_name)?, &dl.join(&tar_sig_name), MAX_SIG)?;
        let sig = std::fs::read_to_string(dl.join(&tar_sig_name)).map_err(|e| e.to_string())?;
        verify::verify_file(&self.key, &tar_path, &sig)?;
        let sha = verify::sha256_file(&tar_path)?;
        if !sha.eq_ignore_ascii_case(&manifest.sha256) {
            return Err(Prep::Failed(format!(
                "Prüfsumme passt nicht ({sha} statt {})",
                manifest.sha256
            )));
        }
        log!("Signaturen und Prüfsumme ok");
        self.unpack(&tar_path, version, replace_active)?;
        Ok(version.to_owned())
    }

    /// Prüft das signierte Manifest: Version, Mindestversion des Updaters,
    /// Kanal (`stable` nimmt keine Vorabversion, egal wie GitHub sie markiert).
    fn check_manifest(&self, m: &Manifest, version: &str, channel: Channel) -> Result<(), String> {
        if m.version != version {
            return Err(format!(
                "Manifest nennt Version {}, Release ist {version}",
                m.version
            ));
        }
        let v = cassetto_common::parse_version(&m.version).map_err(|e| e.to_string())?;
        if channel == Channel::Stable && (m.prerelease || !v.pre.is_empty()) {
            return Err(format!("{version} ist eine Vorabversion, Kanal ist stable"));
        }
        let min =
            cassetto_common::parse_version(&m.min_updater_version).map_err(|e| e.to_string())?;
        if self.own_version < min {
            return Err(format!(
                "Updater {} zu alt für {version} (braucht {min})",
                self.own_version
            ));
        }
        Ok(())
    }

    /// Entpackt nach `releases/<version>.partial`, prüft, `sync`, benennt um.
    /// `replace_active`: Ist die Version aktiv (`install --force`), wird der
    /// Ordner atomar getauscht statt verweigert.
    fn unpack(&self, tarball: &Path, version: &str, replace_active: bool) -> Result<(), String> {
        let dest = self.paths.release(version);
        let active = self.current_version().as_deref() == Some(version);
        if active && !replace_active {
            return Err(format!("{version} ist schon aktiv"));
        }
        let partial = self.paths.releases().join(format!("{version}.partial"));
        // unterbrochener Tausch ohne RENAME_EXCHANGE (install --force)
        fsutil::finish_exchange(&partial, &dest)?;
        fsutil::remove(&partial)?;
        archive::extract(tarball, &partial, archive::MAX_UNPACKED)?;
        archive::validate_release(&partial, version)?;
        // extract hat schon sync gemacht: Inhalt ist auf der Karte
        if active && dest.is_dir() {
            fsutil::exchange(&partial, &dest)?;
            fsutil::remove(&partial)?;
        } else {
            fsutil::remove(&dest)?;
            std::fs::rename(&partial, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
            fsutil::sync_dir(&self.paths.releases());
        }
        Ok(())
    }

    fn list_with_retry(&self, src: &dyn Source) -> Result<Vec<Release>, SourceError> {
        let mut attempt = 0;
        loop {
            match src.list() {
                Err(SourceError::Offline(m)) if attempt < self.timing.net_retries => {
                    attempt += 1;
                    log!(
                        "{} nicht erreichbar ({m}), Versuch {attempt}/{} in {} s",
                        src.describe(),
                        self.timing.net_retries,
                        self.timing.net_retry_pause.as_secs()
                    );
                    self.sys.sleep(self.timing.net_retry_pause);
                }
                r => return r,
            }
        }
    }

    // ------------------------------------------------------------ Befehle

    /// `check-and-apply`: neueste passende Release suchen, installieren,
    /// Probestart, bestätigen oder zurückfallen.
    pub fn check_and_apply(&self, src: &dyn Source, channel: Channel) -> UpdateResult {
        let mut state = self.load_state();
        if let Some(t) = state.trial.clone() {
            log!("Offener Probestart von {} gefunden", t.version);
            if let Some(r) = self.resolve_trial(&mut state, t, false) {
                return r;
            }
            if state.trial.is_some() {
                // läuft noch (wartet auf Neustart)
                return UpdateResult::UpToDate;
            }
            // verworfen (H1): normal weiter
        } else {
            // Reste eines früheren Laufs: Medien zurück, App wieder an
            if let Err(e) = self.recover_restore() {
                log!("Warnung: {e}");
            }
            self.ensure_app_with(&state);
        }
        let Some(current) = self.current_version() else {
            return self.finish(UpdateResult::Failed, "Keine aktive Version installiert");
        };
        let cur_v = match cassetto_common::parse_version(&current) {
            Ok(v) => v,
            Err(e) => return self.finish(UpdateResult::Failed, format!("Version {current}: {e}")),
        };
        log!(
            "Aktiv: {current}, Kanal {channel:?}, Quelle {}",
            src.describe()
        );
        let releases = match self.list_with_retry(src) {
            Ok(r) => r,
            Err(SourceError::Offline(m)) => return self.finish(UpdateResult::NoInternet, m),
            Err(SourceError::Other(m)) => return self.finish(UpdateResult::Failed, m),
        };
        let Some(rel) = source::select(&releases, channel) else {
            return self.finish(UpdateResult::UpToDate, "Keine Release im Kanal gefunden");
        };
        if rel.version <= cur_v {
            return self.finish(UpdateResult::UpToDate, format!("{current} ist aktuell"));
        }
        let version = rel.version.to_string();
        if state.failed.contains(&version) {
            return self.finish(
                UpdateResult::UpToDate,
                format!("{version} übersprungen: Probestart war gescheitert"),
            );
        }
        log!("Neue Version {version} (Tag {})", rel.tag);
        match self.prepare(src, rel, channel, false) {
            Ok(_) => {}
            Err(Prep::Offline(m)) => return self.finish(UpdateResult::NoInternet, m),
            Err(Prep::Failed(m)) => {
                return self.finish(UpdateResult::Failed, format!("{version}: {m}"));
            }
        }
        self.start_trial(&mut state, &current, &version)
    }

    /// Release `new` ist entpackt. App stoppen, Daten sichern, Migrationen,
    /// umschalten, Probestart.
    fn start_trial(&self, state: &mut UpdateState, old: &str, new: &str) -> UpdateResult {
        let release_dir = self.paths.release(new);
        // Kein Probestart offen: App wieder an, falls sie aus ist (läuft sie
        // noch, weil das Stoppen gescheitert ist, bleibt sie unberührt)
        let abort = |why: String| {
            let _ = fsutil::remove(&release_dir);
            self.ensure_app_with(state);
            self.finish(UpdateResult::Failed, format!("{new}: {why}"))
        };
        if let Err(e) = self.check_backup_space() {
            let _ = fsutil::remove(&release_dir);
            return self.finish(UpdateResult::Failed, format!("{new}: {e}"));
        }
        // Nie im laufenden Betrieb sichern
        if let Err(e) = self.sys.stop_app() {
            return abort(format!("App stoppen: {e}"));
        }
        if let Err(e) = self.backup(old) {
            return abort(format!("Daten sichern: {e}"));
        }
        let outcome = match migrate::run_pending(&self.paths, &release_dir, new, self.sys.now()) {
            Ok(o) => o,
            Err(e) => return abort(e),
        };
        let trial = Trial {
            version: new.to_owned(),
            previous: old.to_owned(),
            started_at: self.sys.now(),
            boot_id: self.sys.boot_id(),
            reboot_pending: outcome.reboot_required,
            previous_before: fsutil::link_version(&self.paths.previous()),
        };
        state.trial = Some(trial.clone());
        self.save_state(state);
        let switched = fsutil::switch_symlink(&self.paths.previous(), &Self::rel_link(old))
            .and_then(|_| fsutil::switch_symlink(&self.paths.current(), &Self::rel_link(new)));
        if let Err(e) = switched {
            // current zeigt noch auf alt (rename ist atomar)
            self.discard_trial(state, &trial);
            let _ = self.sys.start_app();
            return self.finish(UpdateResult::Failed, format!("Umschalten: {e}"));
        }
        if let Err(e) = self.sys.daemon_reload() {
            log!("Warnung: {e}");
        }
        if trial.reboot_pending {
            log!("Probestart von {new} nach Neustart (Migration verlangt Neustart)");
            match self.sys.reboot() {
                Ok(()) => return UpdateResult::Ok,
                Err(e) => {
                    log!("Neustart fehlgeschlagen ({e}), Rückfall");
                    return self.rollback(state, &trial, format!("Neustart: {e}"), true);
                }
            }
        }
        self.sys.restart_companions();
        log!("Probestart {new} (vorher {old})");
        let base = self.sys.app_state().n_restarts;
        if let Err(e) = self.sys.start_app() {
            return self.rollback(state, &trial, e, true);
        }
        self.evaluate(state, &trial, base)
    }

    /// Auf Gesundheit warten, Update-Weg prüfen, dann bestätigen oder
    /// zurückfallen.
    fn evaluate(&self, state: &mut UpdateState, trial: &Trial, base: u32) -> UpdateResult {
        match self.wait_healthy(&trial.version, base) {
            Verdict::Healthy => match self.check_update_path(&trial.version) {
                Ok(()) => self.confirm(state, trial),
                Err(e) => self.rollback(
                    state,
                    trial,
                    format!("Update-Weg der neuen Version kaputt: {e}"),
                    true,
                ),
            },
            Verdict::Unhealthy(why) => self.rollback(state, trial, why, true),
        }
    }

    fn confirm(&self, state: &mut UpdateState, trial: &Trial) -> UpdateResult {
        if state.failed.contains(&trial.version) {
            // Rückfall war schon beschlossen: nie bestätigen
            return self.rollback(
                state,
                trial,
                "Version ist verworfen, Rückfall wird fortgesetzt".into(),
                true,
            );
        }
        let new_v = cassetto_common::parse_version(&trial.version).ok();
        state.trial = None;
        // Gescheiterte Versionen, die nicht mehr neuer sind, vergessen
        state
            .failed
            .retain(|f| match (cassetto_common::parse_version(f).ok(), &new_v) {
                (Some(f), Some(n)) => f > *n,
                _ => false,
            });
        self.save_state(state);
        self.cleanup(&[&trial.version, &trial.previous]);
        self.finish(
            UpdateResult::Ok,
            format!(
                "{} installiert und gestartet (vorher {})",
                trial.version, trial.previous
            ),
        )
    }

    /// `previous` wieder auf die Reserve vor dem Probestart; gibt es die
    /// nicht (mehr) oder ist sie die aktive Version, kein `previous`-Link.
    fn restore_previous_link(&self, trial: &Trial) {
        let current = self.current_version();
        let target = trial
            .previous_before
            .as_deref()
            .filter(|p| Some(*p) != current.as_deref() && self.paths.release(p).is_dir());
        let r = match target {
            Some(p) => fsutil::switch_symlink(&self.paths.previous(), &Self::rel_link(p)),
            None => fsutil::remove(&self.paths.previous()).map(|_| {
                if let Some(d) = self.paths.previous().parent() {
                    fsutil::sync_dir(d);
                }
            }),
        };
        if let Err(e) = r {
            log!("Warnung: previous: {e}");
        }
    }

    /// Probestart, der nie umgeschaltet hat (H1: `current` ist nicht die
    /// neue Version): ohne `failed`-Eintrag verwerfen, `previous` wie vorher.
    fn discard_trial(&self, state: &mut UpdateState, trial: &Trial) {
        log!(
            "Probestart von {} verworfen: aktiv ist {}",
            trial.version,
            self.current_version().unwrap_or_default()
        );
        self.restore_previous_link(trial);
        state.trial = None;
        self.save_state(state);
        if self.current_version().as_deref() != Some(&trial.version) {
            let _ = fsutil::remove(&self.paths.release(&trial.version));
        }
    }

    /// Zurück auf `trial.previous`: Daten, Symlinks, Dienst.
    ///
    /// Der Probestart wird erst geschlossen, wenn die Daten zurückgespielt
    /// sind und `current` umgeschaltet ist; scheitert das, bleibt er offen und
    /// der nächste Lauf (oder `boot-check`) versucht es erneut. Fehlt die
    /// Reserve, gibt es nichts zum Zurückfallen: Probestart schließen
    /// (`failed`), damit eine neuere Release installiert werden kann.
    fn rollback(
        &self,
        state: &mut UpdateState,
        trial: &Trial,
        why: String,
        restart: bool,
    ) -> UpdateResult {
        log!(
            "Rückfall von {} auf {}: {why}",
            trial.version,
            trial.previous
        );
        // Sofort vermerken: Wird der Rückfall unterbrochen (Stromausfall,
        // Fehler), setzt der nächste Lauf ihn fort, statt die Version erneut
        // zu bewerten und womöglich zu bestätigen; ist `current` schon
        // zurück, wird der Probestart verworfen, und die Version wird trotzdem
        // nicht wieder installiert.
        if !state.failed.contains(&trial.version) {
            state.failed.push(trial.version.clone());
            self.save_state(state);
        }
        if !self.paths.release(&trial.previous).is_dir() {
            self.restore_previous_link(trial);
            state.trial = None;
            self.save_state(state);
            return self.finish(
                UpdateResult::Failed,
                format!(
                    "{} nicht gesund ({why}), aber Reserve {} fehlt: {} bleibt aktiv",
                    trial.version, trial.previous, trial.version
                ),
            );
        }
        if restart && let Err(e) = self.sys.stop_app() {
            log!("Warnung: App stoppen: {e}");
        }
        let reopen = |msg: String| {
            if restart && let Err(e) = self.sys.start_app() {
                log!("Warnung: App starten: {e}");
            }
            self.finish(
                UpdateResult::Failed,
                format!(
                    "Rückfall von {} gescheitert: {msg}; nächster Versuch beim nächsten Lauf",
                    trial.version
                ),
            )
        };
        let data_note = match self.restore(&trial.previous) {
            Ok(Restore::Done | Restore::NoBackup) => None,
            Ok(Restore::NoSpace(e)) => {
                log!("Daten nicht zurückgespielt: {e}");
                Some(format!("; Daten von {} bleiben ({e})", trial.version))
            }
            Err(e) => return reopen(format!("Daten zurückspielen: {e}")),
        };
        if let Err(e) =
            fsutil::switch_symlink(&self.paths.current(), &Self::rel_link(&trial.previous))
        {
            return reopen(format!("Umschalten: {e}"));
        }
        self.restore_previous_link(trial);
        state.trial = None;
        self.save_state(state);
        let _ = fsutil::remove(&self.paths.release(&trial.version));
        if let Err(e) = self.sys.daemon_reload() {
            log!("Warnung: {e}");
        }
        self.sys.restart_companions();
        let mut msg = format!(
            "{} zurückgenommen ({why}), {} läuft wieder{}",
            trial.version,
            trial.previous,
            data_note.as_deref().unwrap_or("")
        );
        if restart {
            let base = self.sys.app_state().n_restarts;
            match self.sys.start_app() {
                Ok(()) => {
                    if let Verdict::Unhealthy(w) = self.wait_healthy(&trial.previous, base) {
                        msg = format!(
                            "{} zurückgenommen ({why}); auch {} meldet sich nicht: {w}{}",
                            trial.version,
                            trial.previous,
                            data_note.as_deref().unwrap_or("")
                        );
                    }
                }
                Err(e) => msg = format!("{msg}; Start fehlgeschlagen: {e}"),
            }
        }
        self.finish(UpdateResult::RolledBack, msg)
    }

    /// Nur aktive Version und Reserve behalten (Releases und Sicherungen).
    fn cleanup(&self, keep: &[&str]) {
        if let Ok(rd) = std::fs::read_dir(self.paths.releases()) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if !keep.contains(&name.as_str()) {
                    log!("Entferne alte Release {name}");
                    let _ = fsutil::remove(&e.path());
                }
            }
        }
        // Sicherung nur für die Reserve (keep[1..])
        if let Ok(rd) = std::fs::read_dir(&self.paths.data) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if let Some(v) = name.strip_prefix("backup-")
                    && !keep[1..].contains(&v)
                {
                    let _ = fsutil::remove(&e.path());
                }
            }
        }
        if let Err(e) = self.recover_restore() {
            log!("Warnung: {e}");
        }
        let _ = fsutil::remove(&self.paths.downloads());
    }

    /// Offener Probestart gefunden. `at_boot`: Aufruf aus `boot-check`, vor
    /// dem Start der App. `None`: kein Ergebnis (Probestart läuft weiter oder
    /// wurde verworfen, dann ist `state.trial` leer).
    fn resolve_trial(
        &self,
        state: &mut UpdateState,
        mut t: Trial,
        at_boot: bool,
    ) -> Option<UpdateResult> {
        if self.current_version().as_deref() != Some(&t.version) {
            // Unterbrochen, bevor current umgeschaltet war (oder Rückfall
            // schon umgeschaltet): nichts zu bewerten
            self.discard_trial(state, &t);
            return None;
        }
        if state.failed.contains(&t.version) {
            // Rückfall war beschlossen und wurde unterbrochen: fortsetzen,
            // nie neu bewerten
            return Some(self.rollback(
                state,
                &t,
                "unterbrochenen Rückfall fortgesetzt".into(),
                !at_boot,
            ));
        }
        let boot = self.sys.boot_id();
        if t.boot_id != boot {
            if t.reboot_pending {
                log!("Neustart für {} erfolgt, Probestart beginnt", t.version);
                t.reboot_pending = false;
                t.boot_id = boot;
                t.started_at = self.sys.now();
                state.trial = Some(t.clone());
                self.save_state(state);
                if at_boot {
                    // cassetto.service startet gleich; cassetto-trial.service bewertet
                    return None;
                }
                let base = self.sys.app_state().n_restarts;
                let _ = self.sys.start_app();
                return Some(self.evaluate(state, &t, base));
            }
            return Some(self.rollback(
                state,
                &t,
                "Neustart oder Stromausfall während des Probestarts".into(),
                !at_boot,
            ));
        }
        if t.reboot_pending {
            log!("Probestart von {} wartet auf einen Neustart", t.version);
            return None;
        }
        if at_boot {
            let age = self.sys.now().saturating_sub(t.started_at);
            if age > self.timing.trial_max_age {
                return Some(self.rollback(
                    state,
                    &t,
                    format!("Probestart nach {age} s nicht bestätigt"),
                    true,
                ));
            }
            return None;
        }
        // NRestarts zählt seit dem Boot (auch Neustarts vor dem Probestart)
        let base = self.sys.app_state().n_restarts;
        Some(self.evaluate(state, &t, base))
    }

    /// `boot-check`: läuft vor cassetto.service. Rollt einen Probestart zurück,
    /// den ein Neustart oder Stromausfall unterbrochen hat.
    pub fn boot_check(&self) -> Option<UpdateResult> {
        let mut state = self.load_state();
        let t = state.trial.clone()?;
        self.resolve_trial(&mut state, t, true)
    }

    /// `finish-trial`: läuft nach cassetto.service beim Booten und bewertet einen
    /// Probestart, der nach einem Neustart begonnen hat.
    pub fn finish_trial(&self) -> Option<UpdateResult> {
        let mut state = self.load_state();
        let t = state.trial.clone()?;
        self.resolve_trial(&mut state, t, false)
    }

    /// `install`: Release aus einem Ordner (manifest.json, Tarball,
    /// Signaturen) prüfen, entpacken, Migrationen ausführen und aktivieren –
    /// ohne Probestart (frisches Gerät, nichts zum Zurückfallen).
    /// Ist die Version schon aktiv: nichts zu tun, außer mit `force`.
    pub fn install(&self, dir: &Path, force: bool) -> Result<Installed, String> {
        let manifest = Manifest::parse(
            &std::fs::read(dir.join(source::MANIFEST))
                .map_err(|e| format!("{}: {e}", dir.display()))?,
        )?;
        let version = manifest.version.clone();
        let old = self.current_version();
        if old.as_deref() == Some(version.as_str()) && !force {
            log!("{version} ist schon aktiv, nichts zu tun (erzwingen: --force)");
            return Ok(Installed::Unchanged);
        }
        let local = source::LocalDir {
            root: dir.parent().unwrap_or(Path::new("/")).to_path_buf(),
        };
        let rel = Release {
            tag: format!("v{version}"),
            version: cassetto_common::parse_version(&version).map_err(|e| e.to_string())?,
            prerelease: manifest.prerelease,
            assets: std::fs::read_dir(dir)
                .map_err(|e| e.to_string())?
                .flatten()
                .map(|e| source::Asset {
                    name: e.file_name().to_string_lossy().into_owned(),
                    url: e.path().to_string_lossy().into_owned(),
                    size: e.metadata().map(|m| m.len()).unwrap_or(0),
                })
                .collect(),
        };
        for d in [
            self.paths.releases(),
            self.paths.data.clone(),
            self.paths.run_updater.clone(),
        ] {
            std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        // Kanal: Wer von Hand einrichtet, wählt die Release selbst
        match self.prepare(&local, &rel, Channel::Beta, force) {
            Ok(_) => {}
            Err(Prep::Offline(m) | Prep::Failed(m)) => return Err(m),
        }
        let release_dir = self.paths.release(&version);
        let outcome = migrate::run_pending(&self.paths, &release_dir, &version, self.sys.now())
            .inspect_err(|_| {
                if old.as_deref() != Some(version.as_str()) {
                    let _ = fsutil::remove(&release_dir);
                }
            })?;
        if let Some(old) = old.as_deref().filter(|o| *o != version) {
            fsutil::switch_symlink(&self.paths.previous(), &Self::rel_link(old))?;
        }
        fsutil::switch_symlink(&self.paths.current(), &Self::rel_link(&version))?;
        let mut state = self.load_state();
        state.trial = None;
        state.failed.clear();
        self.save_state(&state);
        if let Err(e) = self.sys.daemon_reload() {
            log!("Warnung: {e}");
        }
        self.sys.restart_companions();
        self.finish(UpdateResult::Ok, format!("{version} eingerichtet"));
        Ok(Installed::Done {
            reboot: outcome.reboot_required,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn timing() -> Timing {
        Timing {
            health_timeout: Duration::from_secs(90),
            settle: Duration::from_secs(60),
            max_total: Duration::from_secs(180),
            poll: Duration::from_secs(1),
            trial_max_age: 300,
            net_retries: 0,
            net_retry_pause: Duration::ZERO,
        }
    }

    fn unit(active: &str, restarts: u32) -> UnitState {
        UnitState {
            active: active.into(),
            sub: "x".into(),
            n_restarts: restarts,
        }
    }

    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn health_watch_settles_after_60s() {
        let mut w = HealthWatch::new(&timing(), 0);
        assert_eq!(w.observe(s(0), &unit("activating", 0), None, "0.1.1"), None);
        assert_eq!(
            w.observe(s(5), &unit("active", 0), Some("0.1.1"), "0.1.1"),
            None
        );
        assert_eq!(
            w.observe(s(64), &unit("active", 0), Some("0.1.1"), "0.1.1"),
            None
        );
        assert_eq!(
            w.observe(s(65), &unit("active", 0), Some("0.1.1"), "0.1.1"),
            Some(Verdict::Healthy)
        );
    }

    #[test]
    fn health_watch_wrong_version_times_out() {
        let mut w = HealthWatch::new(&timing(), 0);
        assert_eq!(
            w.observe(s(30), &unit("active", 0), Some("0.1.0"), "0.1.1"),
            None
        );
        assert!(matches!(
            w.observe(s(90), &unit("active", 0), Some("0.1.0"), "0.1.1"),
            Some(Verdict::Unhealthy(_))
        ));
    }

    #[test]
    fn health_watch_timeout_only_until_healthy() {
        // gesund nach 80 s: die 90-s-Grenze gilt dann nicht mehr
        let mut w = HealthWatch::new(&timing(), 0);
        assert_eq!(w.observe(s(80), &unit("active", 0), Some("v"), "v"), None);
        assert_eq!(w.observe(s(120), &unit("active", 0), Some("v"), "v"), None);
        assert_eq!(
            w.observe(s(140), &unit("active", 0), Some("v"), "v"),
            Some(Verdict::Healthy)
        );
    }

    #[test]
    fn health_watch_crash_loop_and_failed() {
        let mut w = HealthWatch::new(&timing(), 3);
        assert_eq!(w.observe(s(1), &unit("activating", 4), None, "v"), None);
        assert!(matches!(
            w.observe(s(2), &unit("activating", 5), None, "v"),
            Some(Verdict::Unhealthy(m)) if m.contains("Absturzschleife")
        ));
        let mut w = HealthWatch::new(&timing(), 0);
        assert!(matches!(
            w.observe(s(1), &unit("failed", 0), None, "v"),
            Some(Verdict::Unhealthy(_))
        ));
    }

    #[test]
    fn health_watch_restart_after_healthy_is_unhealthy() {
        // ein Absturz vor „gesund“ ist erlaubt …
        let mut w = HealthWatch::new(&timing(), 0);
        assert_eq!(w.observe(s(3), &unit("activating", 1), None, "v"), None);
        assert_eq!(w.observe(s(8), &unit("active", 1), Some("v"), "v"), None);
        // … danach nicht: Absturz 20 s nach dem ersten Frame
        assert!(matches!(
            w.observe(s(28), &unit("active", 2), Some("v"), "v"),
            Some(Verdict::Unhealthy(m)) if m.contains("neu gestartet")
        ));
        // Hänger: Watchdog startet neu, App ist kurz „activating“
        let mut w = HealthWatch::new(&timing(), 0);
        assert_eq!(w.observe(s(5), &unit("active", 0), Some("v"), "v"), None);
        assert!(matches!(
            w.observe(s(40), &unit("activating", 0), None, "v"),
            Some(Verdict::Unhealthy(m)) if m.contains("nicht mehr gesund")
        ));
    }

    #[test]
    fn health_watch_total_limit() {
        let t = Timing {
            settle: s(200),
            ..timing()
        };
        let mut w = HealthWatch::new(&t, 0);
        assert_eq!(w.observe(s(10), &unit("active", 0), Some("v"), "v"), None);
        assert!(matches!(
            w.observe(s(180), &unit("active", 0), Some("v"), "v"),
            Some(Verdict::Unhealthy(m)) if m.contains("180 s")
        ));
    }

    // ---------------------------------------------------------- Abläufe

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Behave {
        Good,
        CrashLoop,
        /// gesund, stürzt aber nach so vielen Sekunden ab (systemd startet neu)
        CrashAfter(u64),
    }

    /// Simuliertes Gerät: Verhalten der App je Version.
    struct Fake {
        paths: Paths,
        behave: fn(&str) -> Behave,
        now: RefCell<u64>,
        mono: RefCell<Duration>,
        boot: RefCell<String>,
        running: RefCell<Option<(String, Duration)>>,
        restarts: RefCell<u32>,
        calls: RefCell<Vec<String>>,
        /// `--version` des Updaters dieser Versionen scheitert
        broken_updater: RefCell<Vec<String>>,
        /// diese Unit ist maskiert
        masked_unit: RefCell<Option<String>>,
        /// freier Platz (sonst der echte)
        free: RefCell<Option<u64>>,
        /// `systemctl stop` scheitert
        stop_fails: RefCell<bool>,
    }

    impl Fake {
        fn new(paths: &Paths, behave: fn(&str) -> Behave) -> Self {
            Self {
                paths: paths.clone(),
                behave,
                now: RefCell::new(1_000),
                mono: RefCell::new(Duration::ZERO),
                boot: RefCell::new("boot-1".into()),
                running: RefCell::new(None),
                restarts: RefCell::new(0),
                calls: RefCell::new(vec![]),
                broken_updater: RefCell::new(vec![]),
                masked_unit: RefCell::new(None),
                free: RefCell::new(None),
                stop_fails: RefCell::new(false),
            }
        }
        fn called(&self, c: &str) -> bool {
            self.calls.borrow().iter().any(|x| x == c)
        }
    }

    impl System for Fake {
        fn now(&self) -> u64 {
            *self.now.borrow()
        }
        fn mono(&self) -> Duration {
            *self.mono.borrow()
        }
        fn sleep(&self, d: Duration) {
            *self.mono.borrow_mut() += d;
            *self.now.borrow_mut() += d.as_secs();
        }
        fn boot_id(&self) -> String {
            self.boot.borrow().clone()
        }
        fn daemon_reload(&self) -> Result<(), String> {
            self.calls.borrow_mut().push("reload".into());
            Ok(())
        }
        fn restart_companions(&self) {
            self.calls.borrow_mut().push("companions".into());
        }
        fn stop_app(&self) -> Result<(), String> {
            self.calls.borrow_mut().push("stop".into());
            if *self.stop_fails.borrow() {
                return Err("systemctl stop cassetto.service fehlgeschlagen".into());
            }
            *self.running.borrow_mut() = None;
            let _ = std::fs::remove_file(self.paths.healthy_file());
            Ok(())
        }
        fn start_app(&self) -> Result<(), String> {
            self.calls.borrow_mut().push("start".into());
            let v = fsutil::link_version(&self.paths.current()).unwrap();
            let _ = std::fs::remove_file(self.paths.healthy_file());
            if (self.behave)(&v) != Behave::CrashLoop {
                std::fs::create_dir_all(&self.paths.run_app).unwrap();
                std::fs::write(self.paths.healthy_file(), &v).unwrap();
            }
            *self.running.borrow_mut() = Some((v, self.mono()));
            Ok(())
        }
        fn app_state(&self) -> UnitState {
            let running = self.running.borrow().clone();
            match running {
                Some((v, since)) => match (self.behave)(&v) {
                    Behave::Good => unit("active", *self.restarts.borrow()),
                    Behave::CrashLoop => {
                        *self.restarts.borrow_mut() += 1;
                        unit("activating", *self.restarts.borrow())
                    }
                    Behave::CrashAfter(secs) => {
                        if self.mono().saturating_sub(since) >= s(secs) {
                            // abgestürzt, systemd hat neu gestartet
                            *self.restarts.borrow_mut() += 1;
                            *self.running.borrow_mut() = Some((v, self.mono()));
                        }
                        unit("active", *self.restarts.borrow())
                    }
                },
                None => unit("inactive", *self.restarts.borrow()),
            }
        }
        fn reboot(&self) -> Result<(), String> {
            self.calls.borrow_mut().push("reboot".into());
            Ok(())
        }
        fn unit_file_state(&self, u: &str) -> (String, String) {
            if self.masked_unit.borrow().as_deref() == Some(u) {
                ("masked".into(), "masked".into())
            } else {
                ("loaded".into(), "enabled".into())
            }
        }
        fn program_version(&self, bin: &Path) -> Result<String, String> {
            // …/releases/<v>/bin/cassetto-updater
            let v = bin
                .parent()
                .and_then(|p| p.parent())
                .and_then(|p| p.file_name())
                .unwrap()
                .to_string_lossy()
                .into_owned();
            if self.broken_updater.borrow().contains(&v) {
                return Err(format!("{} --version endet mit 1", bin.display()));
            }
            Ok(format!("cassetto-updater {v}"))
        }
        fn free_space(&self, p: &Path) -> Result<u64, String> {
            match *self.free.borrow() {
                Some(f) => Ok(f),
                None => fsutil::free_space(p),
            }
        }
    }

    fn setup(name: &str) -> (PathBuf, Paths) {
        let root =
            std::env::temp_dir().join(format!("cassetto-apply-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = Paths::under(&root);
        for d in [
            paths.releases(),
            paths.data.clone(),
            paths.run_updater.clone(),
        ] {
            std::fs::create_dir_all(d).unwrap();
        }
        (root, paths)
    }

    fn fake_release(paths: &Paths, v: &str) {
        let d = paths.release(v);
        std::fs::create_dir_all(d.join("bin")).unwrap();
        std::fs::write(d.join("VERSION"), v).unwrap();
    }

    fn add_migration(paths: &Paths, v: &str, file: &str, body: &str) {
        let d = paths.release(v).join("migrations");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(file), body).unwrap();
    }

    fn updater<'a>(paths: &Paths, sys: &'a Fake) -> Updater<'a> {
        Updater {
            paths: paths.clone(),
            sys,
            key: verify::release_key(),
            timing: timing(),
            own_version: Version::new(0, 1, 0),
        }
    }

    fn read_status(paths: &Paths) -> UpdateStatus {
        status::read_json(&paths.status_file()).unwrap().unwrap()
    }

    fn read_state(paths: &Paths) -> UpdateState {
        status::read_json(&paths.state_file())
            .unwrap()
            .unwrap_or_default()
    }

    /// 0.1.0 aktiv (Reserve 0.0.9), 0.1.1 entpackt, App-Daten vorhanden.
    fn installed(name: &str, behave: fn(&str) -> Behave) -> (PathBuf, Paths, Fake) {
        let (root, paths) = setup(name);
        fake_release(&paths, "0.1.0");
        fake_release(&paths, "0.1.1");
        fake_release(&paths, "0.0.9");
        fsutil::switch_symlink(&paths.current(), Path::new("releases/0.1.0")).unwrap();
        fsutil::switch_symlink(&paths.previous(), Path::new("releases/0.0.9")).unwrap();
        std::fs::create_dir_all(paths.app_data().join("covers")).unwrap();
        std::fs::write(paths.app_data().join("library.db"), b"alt").unwrap();
        std::fs::write(paths.app_data().join("covers/a.jpg"), b"bild").unwrap();
        std::fs::create_dir_all(paths.backup("0.0.9")).unwrap();
        let sys = Fake::new(&paths, behave);
        (root, paths, sys)
    }

    fn good(_: &str) -> Behave {
        Behave::Good
    }

    fn trial(v: &str, prev: &str) -> Trial {
        Trial {
            version: v.into(),
            previous: prev.into(),
            started_at: 1_000,
            boot_id: "boot-1".into(),
            reboot_pending: false,
            previous_before: Some("0.0.9".into()),
        }
    }

    #[test]
    fn trial_confirmed_when_healthy() {
        let (root, paths, sys) = installed("ok", good);
        let up = updater(&paths, &sys);
        let mut st = UpdateState {
            trial: None,
            failed: vec!["0.1.1-rc.1".into(), "0.2.0".into()],
        };
        let t0 = sys.mono();
        let r = up.start_trial(&mut st, "0.1.0", "0.1.1");
        assert_eq!(r, UpdateResult::Ok);
        assert!(sys.mono() - t0 >= s(60), "erst nach 60 s gesund bestätigt");
        assert_eq!(up.current_version().as_deref(), Some("0.1.1"));
        assert_eq!(
            fsutil::link_version(&paths.previous()).as_deref(),
            Some("0.1.0")
        );
        let state = read_state(&paths);
        assert_eq!(state.trial, None);
        assert_eq!(state.failed, vec!["0.2.0"]);
        let st = read_status(&paths);
        assert_eq!(st.result, UpdateResult::Ok);
        assert_eq!(st.current, "0.1.1");
        assert_eq!(st.last_ok, st.time);
        // aufgeräumt: nur aktive + Reserve, Sicherung nur der Reserve, ohne Medien
        assert!(!paths.release("0.0.9").exists());
        assert!(paths.backup("0.1.0").join("app/library.db").exists());
        assert!(!paths.backup("0.1.0").join("app/covers").exists());
        assert!(!paths.backup("0.0.9").exists());
        assert!(sys.called("reload"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn order_stop_backup_migrate_switch() {
        // W4: Migration sieht gestoppte App, fertige Sicherung, altes current
        let (root, paths, sys) = installed("order", good);
        let log = root.join("mig.log");
        add_migration(
            &paths,
            "0.1.1",
            "0001-check.sh",
            &format!(
                "set -e\n[ ! -e '{healthy}' ] || {{ echo app-laeuft >> '{log}'; exit 1; }}\n\
                 [ -f '{bak}' ] || {{ echo keine-sicherung >> '{log}'; exit 1; }}\n\
                 [ \"$(readlink '{cur}')\" = releases/0.1.0 ] || {{ echo schon-umgeschaltet >> '{log}'; exit 1; }}\n\
                 [ -z \"${{CASSETTO_DATA_DIR:-}}\" ] || exit 1\n\
                 echo ok >> '{log}'\n",
                healthy = paths.healthy_file().display(),
                bak = paths.backup("0.1.0").join("app/library.db").display(),
                cur = paths.current().display(),
                log = log.display(),
            ),
        );
        // App läuft vorher
        sys.start_app().unwrap();
        assert!(paths.healthy_file().exists());
        let up = updater(&paths, &sys);
        let r = up.start_trial(&mut UpdateState::default(), "0.1.0", "0.1.1");
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "ok\n");
        assert_eq!(r, UpdateResult::Ok);
        let calls = sys.calls.borrow().clone();
        let stop = calls.iter().position(|c| c == "stop").unwrap();
        let reload = calls.iter().position(|c| c == "reload").unwrap();
        assert!(stop < reload);
        // H4: Soloist (Skript aus current/system) nach dem Umschalten neu
        let comp = calls.iter().position(|c| c == "companions").unwrap();
        assert!(reload < comp);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failed_migration_restarts_old_app() {
        let (root, paths, sys) = installed("migfail", good);
        add_migration(&paths, "0.1.1", "0001-x.sh", "exit 4\n");
        let up = updater(&paths, &sys);
        let r = up.start_trial(&mut UpdateState::default(), "0.1.0", "0.1.1");
        assert_eq!(r, UpdateResult::Failed);
        assert_eq!(up.current_version().as_deref(), Some("0.1.0"));
        assert!(!paths.release("0.1.1").exists());
        assert_eq!(read_state(&paths).trial, None);
        assert_eq!(sys.running.borrow().as_ref().unwrap().0, "0.1.0");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn trial_rolled_back_when_crashing() {
        let (root, paths, sys) = installed("crash", |v| {
            if v == "0.1.1" {
                Behave::CrashLoop
            } else {
                Behave::Good
            }
        });
        let up = updater(&paths, &sys);
        let mut st = UpdateState::default();
        let r = up.start_trial(&mut st, "0.1.0", "0.1.1");
        assert_eq!(r, UpdateResult::RolledBack);
        assert_eq!(up.current_version().as_deref(), Some("0.1.0"));
        // previous zeigt wieder auf die Reserve vor dem Probestart
        assert_eq!(
            fsutil::link_version(&paths.previous()).as_deref(),
            Some("0.0.9")
        );
        let state = read_state(&paths);
        assert_eq!(state.trial, None);
        assert_eq!(state.failed, vec!["0.1.1"]);
        assert!(!paths.release("0.1.1").exists());
        let s = read_status(&paths);
        assert_eq!(s.result, UpdateResult::RolledBack);
        assert!(s.message.contains("Absturzschleife"), "{}", s.message);
        assert!(s.message.contains("0.1.0 läuft wieder"), "{}", s.message);
        assert_eq!(s.current, "0.1.0");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn late_crash_rolled_back_not_confirmed() {
        let (root, paths, sys) = installed("late", |v| {
            if v == "0.1.1" {
                Behave::CrashAfter(20)
            } else {
                Behave::Good
            }
        });
        let up = updater(&paths, &sys);
        let r = up.start_trial(&mut UpdateState::default(), "0.1.0", "0.1.1");
        assert_eq!(r, UpdateResult::RolledBack);
        assert!(
            read_status(&paths).message.contains("neu gestartet"),
            "{}",
            read_status(&paths).message
        );
        assert_eq!(up.current_version().as_deref(), Some("0.1.0"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn broken_updater_or_masked_unit_rolls_back() {
        let (root, paths, sys) = installed("brokenupd", good);
        sys.broken_updater.borrow_mut().push("0.1.1".into());
        let up = updater(&paths, &sys);
        let r = up.start_trial(&mut UpdateState::default(), "0.1.0", "0.1.1");
        assert_eq!(r, UpdateResult::RolledBack);
        assert!(read_status(&paths).message.contains("Update-Weg"));
        assert_eq!(up.current_version().as_deref(), Some("0.1.0"));
        std::fs::remove_dir_all(root).unwrap();

        let (root, paths, sys) = installed("masked", good);
        *sys.masked_unit.borrow_mut() = Some("cassetto-update.timer".into());
        let up = updater(&paths, &sys);
        let r = up.start_trial(&mut UpdateState::default(), "0.1.0", "0.1.1");
        assert_eq!(r, UpdateResult::RolledBack);
        assert!(
            read_status(&paths)
                .message
                .contains("cassetto-update.timer")
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rollback_restores_data_keeps_media() {
        let (root, paths, sys) = installed("data", good);
        let up = updater(&paths, &sys);
        up.backup("0.1.0").unwrap();
        fsutil::switch_symlink(&paths.current(), Path::new("releases/0.1.1")).unwrap();
        std::fs::write(paths.app_data().join("library.db"), b"neu-kaputt").unwrap();
        std::fs::write(paths.app_data().join("extra"), b"x").unwrap();
        std::fs::write(paths.app_data().join("covers/b.jpg"), b"neu").unwrap();
        let t = trial("0.1.1", "0.1.0");
        let mut st = UpdateState {
            trial: Some(t.clone()),
            failed: vec![],
        };
        up.rollback(&mut st, &t, "Test".into(), false);
        let app = paths.app_data();
        assert_eq!(std::fs::read(app.join("library.db")).unwrap(), b"alt");
        assert!(!app.join("extra").exists());
        // Medien sind nicht gesichert und bleiben, wie sie sind
        assert!(app.join("covers/a.jpg").exists());
        assert!(app.join("covers/b.jpg").exists());
        assert!(!paths.data.join("app.restore").exists());
        // Status-Dateien bleiben
        assert!(paths.status_file().exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn restore_failure_keeps_trial_open() {
        let (root, paths, sys) = installed("restorefail", good);
        let up = updater(&paths, &sys);
        up.backup("0.1.0").unwrap();
        fsutil::switch_symlink(&paths.current(), Path::new("releases/0.1.1")).unwrap();
        // Sicherung unlesbar: Kopieren scheitert
        let bak = paths.backup("0.1.0").join("app");
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&bak, std::fs::Permissions::from_mode(0o000)).unwrap();
        let t = trial("0.1.1", "0.1.0");
        let mut st = UpdateState {
            trial: Some(t.clone()),
            failed: vec![],
        };
        status::write_json(&paths.state_file(), &st).unwrap();
        let r = up.rollback(&mut st, &t, "Test".into(), false);
        std::fs::set_permissions(&bak, std::fs::Permissions::from_mode(0o755)).unwrap();
        if r == UpdateResult::RolledBack {
            // als root lässt sich alles lesen; dann ist der Test sinnlos
            std::fs::remove_dir_all(root).unwrap();
            return;
        }
        assert_eq!(r, UpdateResult::Failed);
        assert_eq!(up.current_version().as_deref(), Some("0.1.1"));
        assert_eq!(read_state(&paths).trial, Some(t));
        // Rückfall ist beschlossen: der nächste Lauf setzt ihn fort, statt
        // die Version neu zu bewerten
        assert_eq!(read_state(&paths).failed, vec!["0.1.1"]);
        assert!(!paths.data.join("app.restore").exists());
        assert_eq!(up.finish_trial(), Some(UpdateResult::RolledBack));
        assert_eq!(up.current_version().as_deref(), Some("0.1.0"));
        assert_eq!(read_state(&paths).trial, None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn missing_reserve_closes_trial() {
        // W3: Reserve fehlt → Probestart schließen, neue Version bleibt
        let (root, paths, sys) = installed("noreserve", |v| {
            if v == "0.1.1" {
                Behave::CrashLoop
            } else {
                Behave::Good
            }
        });
        let up = updater(&paths, &sys);
        fsutil::switch_symlink(&paths.current(), Path::new("releases/0.1.1")).unwrap();
        // wie nach dem Umschalten: previous zeigt auf die (jetzt fehlende) Reserve
        fsutil::switch_symlink(&paths.previous(), Path::new("releases/0.1.0")).unwrap();
        fsutil::remove(&paths.release("0.1.0")).unwrap();
        let t = trial("0.1.1", "0.1.0");
        let mut st = UpdateState {
            trial: Some(t.clone()),
            failed: vec![],
        };
        status::write_json(&paths.state_file(), &st).unwrap();
        let r = up.rollback(&mut st, &t, "Test".into(), true);
        assert_eq!(r, UpdateResult::Failed);
        let state = read_state(&paths);
        assert_eq!(state.trial, None);
        assert_eq!(state.failed, vec!["0.1.1"]);
        assert_eq!(up.current_version().as_deref(), Some("0.1.1"));
        assert!(read_status(&paths).message.contains("Reserve 0.1.0 fehlt"));
        // W6: previous zeigt nicht ins Leere, sondern wieder auf 0.0.9
        assert_eq!(
            fsutil::link_version(&paths.previous()).as_deref(),
            Some("0.0.9")
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn trial_without_switch_discarded_without_failed() {
        // H1: Stromausfall nach trial speichern, vor dem Umschalten
        let (root, paths, sys) = installed("discard", good);
        fsutil::switch_symlink(&paths.previous(), Path::new("releases/0.1.0")).unwrap();
        status::write_json(
            &paths.state_file(),
            &UpdateState {
                trial: Some(trial("0.1.1", "0.1.0")),
                failed: vec![],
            },
        )
        .unwrap();
        *sys.boot.borrow_mut() = "boot-2".into();
        let up = updater(&paths, &sys);
        assert_eq!(up.boot_check(), None);
        let state = read_state(&paths);
        assert_eq!(state.trial, None);
        assert!(state.failed.is_empty());
        assert_eq!(up.current_version().as_deref(), Some("0.1.0"));
        assert_eq!(
            fsutil::link_version(&paths.previous()).as_deref(),
            Some("0.0.9")
        );
        assert!(!paths.release("0.1.1").exists());
        assert!(!sys.called("stop"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failed_version_not_reinstalled() {
        let (root, paths, sys) = installed("skip", good);
        // Quelle mit 0.1.1 (Inhalt egal: wird gar nicht erst geladen)
        let src_dir = root.join("src");
        std::fs::create_dir_all(src_dir.join("v0.1.1")).unwrap();
        status::write_json(
            &paths.state_file(),
            &UpdateState {
                trial: None,
                failed: vec!["0.1.1".into()],
            },
        )
        .unwrap();
        let up = updater(&paths, &sys);
        let r = up.check_and_apply(&source::LocalDir { root: src_dir }, Channel::Stable);
        assert_eq!(r, UpdateResult::UpToDate);
        assert!(read_status(&paths).message.contains("übersprungen"));
        assert_eq!(up.current_version().as_deref(), Some("0.1.0"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unsigned_release_fails_without_switching() {
        let (root, paths, sys) = installed("unsigned", good);
        let src_dir = root.join("src");
        let rd = src_dir.join("v0.2.0");
        std::fs::create_dir_all(&rd).unwrap();
        std::fs::write(rd.join("manifest.json"), b"{}").unwrap();
        std::fs::write(
            rd.join("manifest.json.minisig"),
            std::fs::read(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/data.txt.minisig"
            ))
            .unwrap(),
        )
        .unwrap();
        let up = updater(&paths, &sys);
        let r = up.check_and_apply(&source::LocalDir { root: src_dir }, Channel::Stable);
        assert_eq!(r, UpdateResult::Failed);
        assert_eq!(up.current_version().as_deref(), Some("0.1.0"));
        assert!(!paths.release("0.2.0").exists());
        assert!(!sys.called("stop"));
        std::fs::remove_dir_all(root).unwrap();
    }

    fn manifest(v: &str, pre: bool) -> Manifest {
        Manifest {
            version: v.into(),
            tarball: format!("cassetto-{v}-aarch64.tar.zst"),
            sha256: "0".repeat(64),
            size: 1,
            min_updater_version: "0.1.0".into(),
            channel: None,
            prerelease: pre,
        }
    }

    #[test]
    fn channel_checked_on_signed_manifest() {
        // H2
        let (root, paths, sys) = installed("channel", good);
        let up = updater(&paths, &sys);
        assert!(
            up.check_manifest(&manifest("0.2.0", false), "0.2.0", Channel::Stable)
                .is_ok()
        );
        assert!(
            up.check_manifest(&manifest("0.2.0", true), "0.2.0", Channel::Stable)
                .unwrap_err()
                .contains("Vorabversion")
        );
        assert!(
            up.check_manifest(
                &manifest("0.2.0-rc.1", false),
                "0.2.0-rc.1",
                Channel::Stable
            )
            .is_err()
        );
        assert!(
            up.check_manifest(&manifest("0.2.0-rc.1", true), "0.2.0-rc.1", Channel::Beta)
                .is_ok()
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn no_internet_status() {
        struct Offline;
        impl Source for Offline {
            fn describe(&self) -> String {
                "offline".into()
            }
            fn list(&self) -> Result<Vec<Release>, SourceError> {
                Err(SourceError::Offline("DNS".into()))
            }
            fn download(&self, _: &source::Asset, _: &Path, _: u64) -> Result<(), SourceError> {
                unreachable!()
            }
        }
        let (root, paths, sys) = installed("offline", good);
        let up = updater(&paths, &sys);
        assert_eq!(
            up.check_and_apply(&Offline, Channel::Stable),
            UpdateResult::NoInternet
        );
        assert_eq!(read_status(&paths).last_ok, 0);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn power_loss_during_trial_rolls_back_at_boot() {
        let (root, paths, sys) = installed("power", good);
        let up = updater(&paths, &sys);
        up.backup("0.1.0").unwrap();
        fsutil::switch_symlink(&paths.current(), Path::new("releases/0.1.1")).unwrap();
        status::write_json(
            &paths.state_file(),
            &UpdateState {
                trial: Some(trial("0.1.1", "0.1.0")),
                failed: vec![],
            },
        )
        .unwrap();
        *sys.boot.borrow_mut() = "boot-2".into();
        assert_eq!(up.boot_check(), Some(UpdateResult::RolledBack));
        assert_eq!(up.current_version().as_deref(), Some("0.1.0"));
        assert!(
            !sys.called("start"),
            "boot-check startet die App nicht selbst"
        );
        assert_eq!(read_state(&paths).failed, vec!["0.1.1"]);
        // zweiter Aufruf: nichts mehr zu tun
        assert_eq!(up.boot_check(), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn same_boot_young_trial_left_alone_old_one_rolled_back() {
        let (root, paths, sys) = installed("age", good);
        let up = updater(&paths, &sys);
        fsutil::switch_symlink(&paths.current(), Path::new("releases/0.1.1")).unwrap();
        status::write_json(
            &paths.state_file(),
            &UpdateState {
                trial: Some(trial("0.1.1", "0.1.0")),
                failed: vec![],
            },
        )
        .unwrap();
        *sys.now.borrow_mut() = 1_200;
        assert_eq!(up.boot_check(), None);
        *sys.now.borrow_mut() = 1_400;
        assert_eq!(up.boot_check(), Some(UpdateResult::RolledBack));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reboot_required_trial_flow() {
        let (root, paths, sys) = installed("reboot", good);
        add_migration(
            &paths,
            "0.1.1",
            "0001-reboot.sh",
            "touch \"$CASSETTO_REBOOT_MARKER\"\n",
        );
        let up = updater(&paths, &sys);
        let mut st = UpdateState::default();
        // 1. Migration verlangt Neustart: umschalten, neu starten, kein Status
        let r = up.start_trial(&mut st, "0.1.0", "0.1.1");
        assert_eq!(r, UpdateResult::Ok);
        assert!(sys.called("reboot"));
        assert!(!sys.called("start"));
        assert!(read_state(&paths).trial.unwrap().reboot_pending);
        assert!(!paths.status_file().exists());
        // 2. Neuer Boot: boot-check startet den Probestart, rollt nicht zurück
        *sys.boot.borrow_mut() = "boot-2".into();
        assert_eq!(up.boot_check(), None);
        let t = read_state(&paths).trial.unwrap();
        assert!(!t.reboot_pending);
        assert_eq!(t.boot_id, "boot-2");
        assert_eq!(up.current_version().as_deref(), Some("0.1.1"));
        // 3. cassetto.service läuft (systemd startet es), finish-trial bestätigt
        sys.start_app().unwrap();
        assert_eq!(up.finish_trial(), Some(UpdateResult::Ok));
        assert_eq!(read_state(&paths).trial, None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn power_loss_after_reboot_before_confirm_rolls_back() {
        let (root, paths, sys) = installed("reboot2", good);
        add_migration(
            &paths,
            "0.1.1",
            "0001-reboot.sh",
            "touch \"$CASSETTO_REBOOT_MARKER\"\n",
        );
        let up = updater(&paths, &sys);
        let mut st = UpdateState::default();
        up.start_trial(&mut st, "0.1.0", "0.1.1");
        *sys.boot.borrow_mut() = "boot-2".into();
        assert_eq!(up.boot_check(), None);
        // Strom weg, bevor finish-trial bestätigt hat
        *sys.boot.borrow_mut() = "boot-3".into();
        assert_eq!(up.boot_check(), Some(UpdateResult::RolledBack));
        assert_eq!(up.current_version().as_deref(), Some("0.1.0"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn finish_trial_without_trial_does_nothing() {
        let (root, paths, sys) = installed("none", good);
        let up = updater(&paths, &sys);
        assert_eq!(up.finish_trial(), None);
        assert_eq!(up.boot_check(), None);
        assert!(!paths.status_file().exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn install_same_version_does_nothing() {
        // H7: 0.1.0 aktiv, install mit Manifest 0.1.0 → nichts zu tun
        let (root, paths, sys) = installed("install-same", good);
        let dir = root.join("rel");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("manifest.json"),
            serde_json::json!({
                "version": "0.1.0",
                "tarball": "cassetto-0.1.0-aarch64.tar.zst",
                "sha256": "0".repeat(64),
                "size": 1,
                "min_updater_version": "0.1.0",
            })
            .to_string(),
        )
        .unwrap();
        let up = updater(&paths, &sys);
        assert_eq!(up.install(&dir, false), Ok(Installed::Unchanged));
        assert!(!paths.status_file().exists());
        assert!(paths.release("0.1.0").exists());
        // mit --force: wird wirklich installiert (hier: scheitert an der
        // fehlenden Signatur, aktive Version bleibt unberührt)
        assert!(up.install(&dir, true).is_err());
        assert_eq!(up.current_version().as_deref(), Some("0.1.0"));
        assert!(paths.release("0.1.0").join("VERSION").exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn lock_is_exclusive_and_wait_times_out() {
        let (root, paths, sys) = installed("lock", good);
        let up = updater(&paths, &sys);
        let l1 = up.lock().unwrap();
        assert!(l1.is_some());
        assert!(up.lock().unwrap().is_none());
        let t0 = sys.mono();
        assert!(up.lock_wait(s(30)).is_err());
        assert!(sys.mono() - t0 >= s(30));
        drop(l1);
        assert!(up.lock().unwrap().is_some());
        assert!(up.lock_wait(s(30)).is_ok());
        std::fs::remove_dir_all(root).unwrap();
    }

    // ---------------------------------------------------------- Delta-Review

    /// 0.1.1 im Probestart, nicht gesund: Sicherung von 0.1.0 da, Daten und
    /// Medien (covers, media) seither geändert, Probestart gespeichert.
    fn trial_with_media(name: &str) -> (PathBuf, Paths, Fake, Trial) {
        let (root, paths, sys) = installed(name, good);
        let up = updater(&paths, &sys);
        up.backup("0.1.0").unwrap();
        fsutil::switch_symlink(&paths.previous(), Path::new("releases/0.1.0")).unwrap();
        fsutil::switch_symlink(&paths.current(), Path::new("releases/0.1.1")).unwrap();
        let app = paths.app_data();
        std::fs::write(app.join("library.db"), b"neu-kaputt").unwrap();
        std::fs::write(app.join("covers/b.jpg"), b"neu").unwrap();
        std::fs::create_dir_all(app.join("media")).unwrap();
        std::fs::write(app.join("media/lied.mp3"), b"musik").unwrap();
        let t = trial("0.1.1", "0.1.0");
        status::write_json(
            &paths.state_file(),
            &UpdateState {
                trial: Some(t.clone()),
                failed: vec![],
            },
        )
        .unwrap();
        (root, paths, sys, t)
    }

    fn assert_media_in_app(paths: &Paths, ctx: &str) {
        let app = paths.app_data();
        for f in ["covers/a.jpg", "covers/b.jpg", "media/lied.mp3"] {
            assert!(app.join(f).exists(), "{ctx}: {f} fehlt in app/");
        }
    }

    fn no_leftovers(paths: &Paths, ctx: &str) {
        for n in ["app.restore", ".app.old"] {
            assert!(!paths.data.join(n).exists(), "{ctx}: {n} liegt noch da");
        }
    }

    #[test]
    fn restore_interrupted_anywhere_keeps_media() {
        // W-a: Stromausfall an jeder Stelle des Zurückspielens, mit und ohne
        // RENAME_EXCHANGE; der nächste Lauf setzt den Rückfall fort
        let points = [
            "restore:copied",
            "restore:moved",
            "restore:synced",
            "exchange",
            "exchange:1",
            "exchange:2",
            "restore:exchanged",
        ];
        for no_rx in [false, true] {
            for point in points {
                let ctx = format!("{point}, ohne RENAME_EXCHANGE: {no_rx}");
                let (root, paths, sys, t) =
                    trial_with_media(&format!("int-{}-{no_rx}", point.replace(':', "-")));
                let up = updater(&paths, &sys);
                fsutil::fault::NO_RENAME_EXCHANGE.set(no_rx);
                fsutil::fault::CRASH_AT.set(Some(point));
                let mut st = read_state(&paths);
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    up.rollback(&mut st, &t, "Test".into(), true)
                }));
                fsutil::fault::CRASH_AT.set(None);
                let crashed = r.is_err();
                // exchange:1/2 gibt es nur im Fallback (unter Linux mit
                // RENAME_EXCHANGE nicht)
                let fallback = no_rx || !cfg!(target_os = "linux");
                assert_eq!(
                    crashed,
                    fallback || !point.starts_with("exchange:"),
                    "{ctx}"
                );
                if crashed {
                    // Neustart: Probestart offen, Version schon verworfen
                    let state = read_state(&paths);
                    assert_eq!(state.trial, Some(t.clone()), "{ctx}");
                    assert_eq!(state.failed, vec!["0.1.1"], "{ctx}");
                    *sys.boot.borrow_mut() = "boot-2".into();
                    assert_eq!(up.boot_check(), Some(UpdateResult::RolledBack), "{ctx}");
                    *sys.boot.borrow_mut() = "boot-1".into();
                } else {
                    assert_eq!(r.unwrap(), UpdateResult::RolledBack, "{ctx}");
                }
                fsutil::fault::NO_RENAME_EXCHANGE.set(false);
                assert_eq!(up.current_version().as_deref(), Some("0.1.0"), "{ctx}");
                assert_eq!(
                    std::fs::read(paths.app_data().join("library.db")).unwrap(),
                    b"alt",
                    "{ctx}"
                );
                assert_media_in_app(&paths, &ctx);
                no_leftovers(&paths, &ctx);
                assert_eq!(read_state(&paths).trial, None, "{ctx}");
                std::fs::remove_dir_all(root).unwrap();
            }
        }
    }

    #[test]
    fn restore_error_moves_media_back() {
        // W-a: exchange scheitert (z. B. EINVAL) → Medien zurück, app/ unverändert
        for point in ["exchange", "restore:moved"] {
            let (root, paths, sys, t) = trial_with_media(&format!("err-{}", &point[..4]));
            let up = updater(&paths, &sys);
            fsutil::fault::FAIL_AT.set(Some(point));
            let mut st = read_state(&paths);
            let r = up.rollback(&mut st, &t, "Test".into(), true);
            fsutil::fault::FAIL_AT.set(None);
            assert_eq!(r, UpdateResult::Failed, "{point}");
            assert!(read_status(&paths).message.contains("simulierter Fehler"));
            assert_media_in_app(&paths, point);
            no_leftovers(&paths, point);
            assert_eq!(
                std::fs::read(paths.app_data().join("library.db")).unwrap(),
                b"neu-kaputt"
            );
            assert_eq!(up.current_version().as_deref(), Some("0.1.1"));
            // nächster Lauf: Rückfall klappt
            assert_eq!(up.finish_trial(), Some(UpdateResult::RolledBack));
            assert_media_in_app(&paths, point);
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn cleanup_recovers_media_from_restore_leftover() {
        // W-a: app.restore mit Medien (unterbrochener Rückfall), dann
        // Bestätigung/Aufräumen: Medien nicht löschen
        let (root, paths, sys) = installed("cleanup-media", good);
        let tmp = paths.data.join("app.restore");
        std::fs::create_dir_all(tmp.join("media")).unwrap();
        std::fs::write(tmp.join("media/lied.mp3"), b"musik").unwrap();
        std::fs::write(tmp.join("library.db"), b"kopie").unwrap();
        // covers gibt es in beiden: zusammenführen, app/ gewinnt
        std::fs::create_dir_all(tmp.join("covers")).unwrap();
        std::fs::write(tmp.join("covers/a.jpg"), b"anders").unwrap();
        std::fs::write(tmp.join("covers/c.jpg"), b"c").unwrap();
        let up = updater(&paths, &sys);
        up.cleanup(&["0.1.0", "0.0.9"]);
        let app = paths.app_data();
        assert_eq!(std::fs::read(app.join("media/lied.mp3")).unwrap(), b"musik");
        assert_eq!(std::fs::read(app.join("covers/a.jpg")).unwrap(), b"bild");
        assert!(app.join("covers/c.jpg").exists());
        assert_eq!(std::fs::read(app.join("library.db")).unwrap(), b"alt");
        assert!(!tmp.exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn backup_space_does_not_count_old_backup() {
        let (root, paths, sys) = installed("space", good);
        // alte Sicherung derselben Version, groß
        std::fs::create_dir_all(paths.backup("0.1.0").join("app")).unwrap();
        std::fs::write(paths.backup("0.1.0").join("app/big"), vec![0u8; 4096]).unwrap();
        let need = fsutil::tree_size(&paths.app_data(), paths::BACKUP_EXCLUDE).unwrap();
        let up = updater(&paths, &sys);
        *sys.free.borrow_mut() = Some(need + SPACE_RESERVE - 1);
        assert!(
            up.check_backup_space()
                .unwrap_err()
                .contains("zu wenig Platz")
        );
        *sys.free.borrow_mut() = Some(need + SPACE_RESERVE);
        assert!(up.check_backup_space().is_ok());
        // start_trial bricht ohne Platz ab, bevor die App gestoppt wird
        *sys.free.borrow_mut() = Some(0);
        let r = up.start_trial(&mut UpdateState::default(), "0.1.0", "0.1.1");
        assert_eq!(r, UpdateResult::Failed);
        assert!(!sys.called("stop"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn no_space_for_restore_rolls_back_without_data() {
        // W3: Rückfall ohne Datenrestore statt ewig offenem Probestart
        let (root, paths, sys, t) = trial_with_media("restore-space");
        let up = updater(&paths, &sys);
        *sys.free.borrow_mut() = Some(SPACE_RESERVE);
        let mut st = read_state(&paths);
        let r = up.rollback(&mut st, &t, "Test".into(), true);
        assert_eq!(r, UpdateResult::RolledBack);
        assert_eq!(up.current_version().as_deref(), Some("0.1.0"));
        assert_eq!(read_state(&paths).trial, None);
        assert_eq!(
            std::fs::read(paths.app_data().join("library.db")).unwrap(),
            b"neu-kaputt"
        );
        assert_media_in_app(&paths, "kein Platz");
        no_leftovers(&paths, "kein Platz");
        let m = read_status(&paths).message;
        assert!(m.contains("Daten von 0.1.1 bleiben"), "{m}");
        assert!(m.contains("zu wenig Platz"), "{m}");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failed_version_in_open_trial_is_never_confirmed() {
        // W4: Stromausfall nach dem failed-Vermerk, vor dem Umschalten
        let (root, paths, sys, t) = trial_with_media("failed-trial");
        let mut st = UpdateState {
            trial: Some(t.clone()),
            failed: vec!["0.1.1".into()],
        };
        status::write_json(&paths.state_file(), &st).unwrap();
        sys.start_app().unwrap(); // 0.1.1 wäre gesund
        let up = updater(&paths, &sys);
        assert_eq!(up.finish_trial(), Some(UpdateResult::RolledBack));
        assert_eq!(up.current_version().as_deref(), Some("0.1.0"));
        let m = read_status(&paths).message;
        assert!(m.contains("unterbrochenen Rückfall"), "{m}");
        // confirm direkt: verweigert, Rückfall statt Bestätigung
        let (root2, paths2, sys2, t2) = trial_with_media("failed-confirm");
        let up2 = updater(&paths2, &sys2);
        st.trial = Some(t2.clone());
        assert_eq!(up2.confirm(&mut st, &t2), UpdateResult::RolledBack);
        assert_eq!(up2.current_version().as_deref(), Some("0.1.0"));
        std::fs::remove_dir_all(root).unwrap();
        std::fs::remove_dir_all(root2).unwrap();
    }

    #[test]
    fn evaluate_uses_current_restarts_as_base() {
        // W5: NRestarts zählt seit dem Boot; 5 alte Neustarts sind keine
        // Absturzschleife der neuen Version
        let (root, paths, sys, _) = trial_with_media("nrestarts");
        *sys.restarts.borrow_mut() = 5;
        sys.start_app().unwrap();
        let up = updater(&paths, &sys);
        assert_eq!(up.finish_trial(), Some(UpdateResult::Ok));
        std::fs::remove_dir_all(root).unwrap();

        // dasselbe für den Probestart nach dem Neustart (reboot_pending)
        let (root, paths, sys, mut t) = trial_with_media("nrestarts-reboot");
        t.reboot_pending = true;
        status::write_json(
            &paths.state_file(),
            &UpdateState {
                trial: Some(t),
                failed: vec![],
            },
        )
        .unwrap();
        *sys.boot.borrow_mut() = "boot-2".into();
        *sys.restarts.borrow_mut() = 3;
        let up = updater(&paths, &sys);
        assert_eq!(up.finish_trial(), Some(UpdateResult::Ok));
        assert!(sys.called("start"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn stop_failure_aborts_without_backup() {
        // W7: App lässt sich nicht stoppen → abbrechen, App läuft weiter
        let (root, paths, sys) = installed("stopfail", good);
        sys.start_app().unwrap();
        sys.calls.borrow_mut().clear();
        *sys.stop_fails.borrow_mut() = true;
        let up = updater(&paths, &sys);
        let r = up.start_trial(&mut UpdateState::default(), "0.1.0", "0.1.1");
        assert_eq!(r, UpdateResult::Failed);
        let m = read_status(&paths).message;
        assert!(m.contains("App stoppen"), "{m}");
        assert!(
            !paths.backup("0.1.0").exists(),
            "keine Sicherung im Betrieb"
        );
        assert!(!paths.release("0.1.1").exists());
        assert_eq!(up.current_version().as_deref(), Some("0.1.0"));
        assert_eq!(read_state(&paths).trial, None);
        // lief weiter, wurde nicht neu gestartet
        assert!(!sys.called("start"));
        assert_eq!(sys.running.borrow().as_ref().unwrap().0, "0.1.0");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn ensure_app_logic() {
        // W-c
        for (active, down) in [
            ("inactive", true),
            ("failed", true),
            ("active", false),
            ("activating", false),
            ("deactivating", false),
            ("reloading", false),
            ("", false),
        ] {
            assert_eq!(app_is_down(&unit(active, 0)), down, "{active:?}");
        }
        let (root, paths, sys) = installed("ensure", good);
        let up = updater(&paths, &sys);
        // App aus, kein Probestart → starten
        assert!(up.ensure_app());
        assert_eq!(sys.running.borrow().as_ref().unwrap().0, "0.1.0");
        // läuft schon → nichts
        sys.calls.borrow_mut().clear();
        assert!(!up.ensure_app());
        assert!(!sys.called("start"));
        // Probestart offen → nie starten
        sys.stop_app().unwrap();
        status::write_json(
            &paths.state_file(),
            &UpdateState {
                trial: Some(trial("0.1.1", "0.1.0")),
                failed: vec![],
            },
        )
        .unwrap();
        sys.calls.borrow_mut().clear();
        assert!(!up.ensure_app());
        assert!(!sys.called("start"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn check_and_apply_restarts_app_left_stopped() {
        // W-c: früherer Lauf starb zwischen „App stoppen“ und „Umschalten“
        // (Sicherung da, kein Probestart): nächster Lauf startet die App
        // zuerst, auch ohne Internet
        struct Offline;
        impl Source for Offline {
            fn describe(&self) -> String {
                "offline".into()
            }
            fn list(&self) -> Result<Vec<Release>, SourceError> {
                Err(SourceError::Offline("DNS".into()))
            }
            fn download(&self, _: &source::Asset, _: &Path, _: u64) -> Result<(), SourceError> {
                unreachable!()
            }
        }
        let (root, paths, sys) = installed("left-stopped", good);
        let up = updater(&paths, &sys);
        up.backup("0.1.0").unwrap();
        assert!(sys.running.borrow().is_none());
        assert_eq!(
            up.check_and_apply(&Offline, Channel::Stable),
            UpdateResult::NoInternet
        );
        assert_eq!(sys.running.borrow().as_ref().unwrap().0, "0.1.0");
        std::fs::remove_dir_all(root).unwrap();
    }
}
