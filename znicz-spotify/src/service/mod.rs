//! The Spotify service the player process hosts.
//!
//! A supervisor thread decides what to run from the key, the binary and the
//! pairing: nothing, a download, a pairing, or Soloist itself, whose WebSocket
//! it then reads. `SpotifyHost::apply` changes the inputs and wakes it, or
//! sends Soloist a command. Every op answers at once.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use znicz_core::{
    SpotifyConfig, SpotifyHost, SpotifyOp, SpotifyPlayback, SpotifyReply, SpotifyState,
    SpotifyStatus,
};

use crate::error::{Result, SpotifyError};
use crate::events;
use crate::launch::{Exit, LaunchRequest, Launcher, Running, Soloist};
use crate::paths::Paths;
use crate::ws::{Conn, Read};
use crate::{install, key};

#[cfg(test)]
mod tests;

/// How long Soloist gets to open its WebSocket.
const SOCKET_BUDGET: Duration = Duration::from_secs(20);
/// After this long without `logged_in`, the state says the pairing is not working.
const SIGN_IN_BUDGET: Duration = Duration::from_secs(10);
/// How long a failed Soloist waits before it is started again.
pub(crate) const RETRY_AFTER: Duration = Duration::from_secs(5);
/// Failures in a row after which the service waits for the user.
const MAX_RETRIES: u32 = 3;
/// How often an idle supervisor looks at the key and the binary again.
const IDLE_CHECK: Duration = Duration::from_secs(5);

pub struct ServiceOptions {
    pub paths: Paths,
    /// Called on the supervisor thread when Soloist moves into playing, from a
    /// Spotify app or a Znicz key, so the player can pause its own engine. It
    /// must not block for long, and it must not call back into the service.
    pub on_start_playback: Box<dyn Fn() + Send + Sync>,
}

/// What the user asked the supervisor for, besides what the files say.
#[derive(Default)]
struct Requests {
    install: bool,
    pair: bool,
    /// Set by `wake`; the supervisor clears it when it looks.
    woken: bool,
}

struct Shared {
    paths: Paths,
    launcher: Box<dyn Launcher>,
    /// Where `Install` downloads from; `None`: Spotify's build for this system.
    download_url: Option<String>,
    config: Mutex<SpotifyConfig>,
    state: Mutex<SpotifyState>,
    requests: Mutex<Requests>,
    wake: Condvar,
    /// Bumped by anything that must restart Soloist (a key, a name, a pairing).
    generation: AtomicU64,
    /// The open WebSocket while Soloist runs.
    conn: Mutex<Option<Arc<Conn>>>,
    /// The last run exited as expired; cleared by `Install`.
    expired: AtomicBool,
    stop: AtomicBool,
    on_start_playback: Box<dyn Fn() + Send + Sync>,
    retry_after: Duration,
}

pub struct SpotifyService {
    shared: Arc<Shared>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl SpotifyService {
    pub fn start(config: SpotifyConfig, options: ServiceOptions) -> Self {
        Self::start_with(
            config,
            options,
            Box::new(Soloist),
            install::download_url(),
            RETRY_AFTER,
        )
    }

    pub(crate) fn start_with(
        config: SpotifyConfig,
        options: ServiceOptions,
        launcher: Box<dyn Launcher>,
        download_url: Option<String>,
        retry_after: Duration,
    ) -> Self {
        let state = SpotifyState {
            device_name: config.device_name.clone(),
            ..SpotifyState::default()
        };
        let shared = Arc::new(Shared {
            paths: options.paths,
            launcher,
            download_url,
            config: Mutex::new(config),
            state: Mutex::new(state),
            requests: Mutex::new(Requests::default()),
            wake: Condvar::new(),
            generation: AtomicU64::new(0),
            conn: Mutex::new(None),
            expired: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            on_start_playback: options.on_start_playback,
            retry_after,
        });
        let worker_shared = shared.clone();
        let worker = thread::Builder::new()
            .name("spotify".into())
            .spawn(move || worker_shared.supervise())
            .expect("spawn the Spotify thread");
        Self {
            shared,
            worker: Mutex::new(Some(worker)),
        }
    }

    /// Stop Soloist and the supervisor, and wait for both. The player calls
    /// this before it exits, since other threads may still hold the service.
    pub fn shutdown(&self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.shared.wake();
        let worker = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(worker) = worker {
            let _ = worker.join();
        }
    }

    /// Pause Soloist if it plays: the pause rule's half for a Znicz start.
    pub fn pause_if_playing(&self) {
        if self.shared.state().is_playing()
            && let Err(e) = self.shared.command(&SpotifyOp::Pause)
        {
            tracing::debug!(error = %e, "could not pause Soloist for Znicz");
        }
    }
}

impl Drop for SpotifyService {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl SpotifyHost for SpotifyService {
    fn apply(&self, op: SpotifyOp) -> znicz_core::Result<SpotifyReply> {
        let result = self.shared.apply(op);
        if let Err(e) = &result {
            self.shared.lock_state().last_error = Some(e.to_string());
        }
        Ok(result?)
    }

    fn state(&self) -> SpotifyState {
        self.shared.state()
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default()
}

/// What the supervisor found it should do next.
enum Next {
    Wait,
    Install,
    Pair(LaunchRequest),
    Run(LaunchRequest),
}

impl Shared {
    fn lock_state(&self) -> std::sync::MutexGuard<'_, SpotifyState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn state(&self) -> SpotifyState {
        self.lock_state().clone()
    }

    fn set_status(&self, status: SpotifyStatus) {
        let mut state = self.lock_state();
        if state.status != status {
            tracing::info!(?status, "Spotify");
            state.status = status;
        }
    }

    fn wake(&self) {
        self.requests
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .woken = true;
        self.wake.notify_all();
    }

    /// Restart Soloist with what the files and the settings say now.
    fn restart(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.wake();
    }

    fn stopping(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    fn apply(&self, op: SpotifyOp) -> Result<SpotifyReply> {
        match op {
            SpotifyOp::Configure { config } => {
                let changed = {
                    let mut current = self.config.lock().unwrap_or_else(|e| e.into_inner());
                    let changed = *current != config;
                    *current = config.clone();
                    changed
                };
                self.lock_state().device_name = config.device_name;
                if changed {
                    // Another binary may not be the expired one.
                    self.expired.store(false, Ordering::SeqCst);
                    self.restart();
                }
            }
            SpotifyOp::SetKey { key: text } => {
                let file = self.paths.key_file();
                if text.trim().is_empty() {
                    key::remove_key(&file)?;
                } else {
                    key::write_key(&file, &text)?;
                }
                self.lock_state().last_error = None;
                self.restart();
            }
            SpotifyOp::Install => {
                if self.download_url.is_none() {
                    return Err(SpotifyError::Unsupported);
                }
                self.requests
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .install = true;
                self.lock_state().last_error = None;
                self.restart();
            }
            SpotifyOp::Pair => {
                self.requests.lock().unwrap_or_else(|e| e.into_inner()).pair = true;
                self.restart();
            }
            transport => self.command(&transport)?,
        }
        Ok(SpotifyReply::Done)
    }

    /// Send a transport op to Soloist.
    fn command(&self, op: &SpotifyOp) -> Result<()> {
        let status = self.lock_state().status.clone();
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let (Some(conn), SpotifyStatus::Ready) = (conn, &status) else {
            let device_name = self.lock_state().device_name.clone();
            return Err(SpotifyError::NotReady(status.describe(&device_name)));
        };
        let message = match op {
            SpotifyOp::Play => events::command("play"),
            SpotifyOp::Pause => events::command("pause"),
            SpotifyOp::Next => events::command("skip_next"),
            // Assumed from `skip_next`; Spotify's reference was not reachable.
            SpotifyOp::Previous => events::command("skip_prev"),
            SpotifyOp::Seek { position_ms } => {
                let mut message = events::command("seek");
                message["position_ms"] = (*position_ms).into();
                message
            }
            SpotifyOp::SetVolume { volume } => {
                let mut message = events::command("set_volume");
                let percent = (volume.clamp(0.0, 1.0) * 100.0).round() as u64;
                message["volume"] = percent.into();
                message
            }
            other => {
                return Err(SpotifyError::Soloist(format!(
                    "not a playback op: {other:?}"
                )));
            }
        };
        conn.send(&message)
    }

    /// The supervisor's loop: work out the next step, take it, repeat.
    fn supervise(&self) {
        let mut failures = 0u32;
        // The generation at which the service stopped retrying; a restart clears it.
        let mut gave_up: Option<u64> = None;
        while !self.stopping() {
            let generation = self.generation.load(Ordering::SeqCst);
            if gave_up.is_some_and(|g| g != generation) {
                gave_up = None;
                failures = 0;
            }
            let exit = match self.next_step(gave_up.is_some()) {
                Next::Wait => {
                    self.wait(IDLE_CHECK);
                    continue;
                }
                Next::Install => {
                    self.install();
                    continue;
                }
                Next::Pair(request) => self.pair(&request),
                Next::Run(request) => self.run(&request),
            };
            match exit {
                Some(Exit::Failed(reason)) => {
                    tracing::warn!(reason, "Soloist");
                    failures += 1;
                    {
                        let mut state = self.lock_state();
                        state.status = SpotifyStatus::Failed(reason.clone());
                        state.last_error = Some(reason);
                    }
                    if failures >= MAX_RETRIES {
                        gave_up = Some(generation);
                    } else {
                        self.wait(self.retry_after);
                    }
                }
                Some(Exit::Expired) => {
                    self.expired.store(true, Ordering::SeqCst);
                    self.set_status(SpotifyStatus::Expired);
                }
                // Soloist quit on its own, or Znicz restarted it on purpose.
                Some(Exit::Done) | None => failures = 0,
            }
        }
    }

    /// What to do now. `gave_up`: too many failures in a row, so wait for the user.
    fn next_step(&self, gave_up: bool) -> Next {
        let (install, pair) = {
            let mut requests = self.requests.lock().unwrap_or_else(|e| e.into_inner());
            (
                std::mem::take(&mut requests.install),
                std::mem::take(&mut requests.pair),
            )
        };
        if install {
            return Next::Install;
        }
        if pair && let Err(e) = self.paths.forget_pairing() {
            self.lock_state().last_error = Some(format!("could not forget the pairing: {e}"));
        }
        let config = self
            .config
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let key = key::read_key(&self.paths.key_file());
        let binary = self.paths.find_binary(&config.soloist_path);
        {
            let mut state = self.lock_state();
            state.key_set = key.is_some();
            state.binary = binary.as_ref().map(|b| b.display().to_string());
        }
        let Some(key) = key else {
            self.set_status(SpotifyStatus::NoKey);
            return Next::Wait;
        };
        let Some(binary) = binary else {
            self.set_status(if self.download_url.is_some() {
                SpotifyStatus::NotInstalled
            } else {
                SpotifyStatus::Unsupported
            });
            return Next::Wait;
        };
        if self.expired.load(Ordering::SeqCst) {
            self.set_status(SpotifyStatus::Expired);
            return Next::Wait;
        }
        if gave_up {
            return Next::Wait;
        }
        let request = LaunchRequest {
            binary,
            key,
            device_name: config.device_name,
            paths: self.paths.clone(),
        };
        if self.paths.is_paired() {
            Next::Run(request)
        } else {
            Next::Pair(request)
        }
    }

    /// Sleep until woken, the timeout passes, or the service stops.
    fn wait(&self, timeout: Duration) {
        let requests = self.requests.lock().unwrap_or_else(|e| e.into_inner());
        let (mut requests, _) = self
            .wake
            .wait_timeout_while(requests, timeout, |r| !r.woken && !self.stopping())
            .unwrap_or_else(|e| e.into_inner());
        requests.woken = false;
    }

    /// Download Soloist. A failure is kept in `last_error`; the next step
    /// then shows `not_installed`, or runs the binary that was there before.
    fn install(&self) {
        self.set_status(SpotifyStatus::Installing);
        let result = match &self.download_url {
            Some(url) => install::install_from(&self.paths, url),
            None => Err(SpotifyError::Unsupported),
        };
        match result {
            Ok(path) => {
                tracing::info!(path = %path.display(), "installed Soloist");
                self.expired.store(false, Ordering::SeqCst);
                self.lock_state().last_error = None;
            }
            Err(e) => {
                tracing::warn!(error = %e, "Soloist install");
                self.lock_state().last_error = Some(format!("install: {e}"));
            }
        }
    }

    /// Pair; returns how the pairing ended, or `None` when it was cut short.
    fn pair(&self, request: &LaunchRequest) -> Option<Exit> {
        let marker = self.paths.pairing_marker();
        if let Err(e) = crate::paths::ensure_dir(&self.paths.root)
            .and_then(|()| std::fs::write(&marker, "").map_err(|e| SpotifyError::io("pairing", e)))
        {
            return Some(Exit::Failed(e.to_string()));
        }
        self.set_status(SpotifyStatus::Pairing);
        let mut running = match self.launcher.pair(request) {
            Ok(running) => running,
            Err(e) => return Some(Exit::Failed(e.to_string())),
        };
        let generation = self.generation.load(Ordering::SeqCst);
        let exit = loop {
            if let Some(exit) = running.try_exit() {
                break Some(exit);
            }
            if self.stopping() || self.generation.load(Ordering::SeqCst) != generation {
                running.stop();
                break None;
            }
            self.wait(Duration::from_millis(200));
        };
        if exit == Some(Exit::Done) {
            let _ = std::fs::remove_file(&marker);
            tracing::info!("Soloist paired");
        }
        exit
    }

    /// Run Soloist until it exits or is restarted; returns how it ended, or
    /// `None` when Znicz stopped it.
    fn run(&self, request: &LaunchRequest) -> Option<Exit> {
        self.set_status(SpotifyStatus::Starting);
        let generation = self.generation.load(Ordering::SeqCst);
        let mut running = match self.launcher.run(request) {
            Ok(running) => running,
            Err(e) => return Some(Exit::Failed(e.to_string())),
        };
        let cut_short = || self.stopping() || self.generation.load(Ordering::SeqCst) != generation;

        // The socket: Soloist writes its port once it listens.
        let started = Instant::now();
        let conn = loop {
            if let Some(exit) = running.try_exit() {
                return Some(exit);
            }
            if cut_short() {
                running.stop();
                return None;
            }
            if let Some(addr) = self.launcher.ws_addr(request) {
                match Conn::connect(&addr, Duration::from_secs(2)) {
                    Ok(conn) => break Arc::new(conn),
                    Err(e) if started.elapsed() > SOCKET_BUDGET => {
                        running.stop();
                        return Some(Exit::Failed(e.to_string()));
                    }
                    Err(_) => {}
                }
            } else if started.elapsed() > SOCKET_BUDGET {
                running.stop();
                return Some(Exit::Failed(
                    "Soloist did not open its WebSocket in 20 s".into(),
                ));
            }
            thread::sleep(Duration::from_millis(50));
        };
        *self.conn.lock().unwrap_or_else(|e| e.into_inner()) = Some(conn.clone());

        let exit = self.read_events(&conn, running.as_mut(), &cut_short);
        conn.close();
        *self.conn.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.lock_state().playback = None;
        match exit {
            Some(exit) => Some(exit),
            None => {
                running.stop();
                match running.try_exit() {
                    // Cut short on purpose: how it ended does not matter.
                    _ if cut_short() => None,
                    Some(Exit::Done) | None => {
                        Some(Exit::Failed("Soloist closed its connection".into()))
                    }
                    other => other,
                }
            }
        }
    }

    /// Read Soloist's messages into the state. Returns the exit when the
    /// process ended, `None` when the connection closed or Znicz cut it short.
    fn read_events(
        &self,
        conn: &Conn,
        running: &mut dyn Running,
        cut_short: &dyn Fn() -> bool,
    ) -> Option<Exit> {
        let started = Instant::now();
        let mut signed_in = false;
        let mut playback = SpotifyPlayback::default();
        loop {
            if let Some(exit) = running.try_exit() {
                return Some(exit);
            }
            if cut_short() {
                return None;
            }
            match conn.read() {
                Read::Closed => return None,
                Read::Idle => {}
                Read::Text(text) => {
                    let effects = events::apply(&mut playback, &text, now_ms());
                    {
                        let mut state = self.lock_state();
                        state.playback = Some(playback.clone());
                        if let Some(error) = effects.error {
                            state.last_error = Some(error);
                        }
                    }
                    match effects.logged_in {
                        Some(true) => {
                            signed_in = true;
                            self.set_status(SpotifyStatus::Ready);
                        }
                        Some(false) if signed_in => {
                            signed_in = false;
                            self.set_status(SpotifyStatus::Starting);
                        }
                        _ => {}
                    }
                    if effects.started {
                        (self.on_start_playback)();
                    }
                }
            }
            if !signed_in
                && started.elapsed() > SIGN_IN_BUDGET
                && self.lock_state().status == SpotifyStatus::Starting
            {
                self.set_status(SpotifyStatus::Failed(
                    "Soloist is not signed in: pair again, or check the API key".into(),
                ));
            }
        }
    }
}
