//! Localhost player socket. The player process hosts; TUI and MCP are clients.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::error::{Result, ZniczError};
use crate::library_host::{LibraryHost, LibraryOp, LibraryStatus};
use crate::player::commands::Command;
use crate::player::engine::{PlayerHandle, PlayerOps};
use crate::player::state::{PlaybackStatus, PlayerState, Queue};
use crate::session::SessionPersister;
use crate::spotify_host::{SpotifyErrorKind, SpotifyOp, SpotifyReply, SpotifyState};

const CONNECT_TIMEOUT: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientRole {
    Ui,
    Agent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Advertise {
    port: u16,
    token: String,
    /// The player's `CARGO_PKG_VERSION`; absent in adverts written before it existed.
    #[serde(default)]
    version: Option<String>,
}

/// Names one change request so a resend after a lost reply is answered from
/// memory instead of being applied twice. `client` is random per [`IpcClient`];
/// `seq` counts that client's requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct RequestId {
    client: u64,
    seq: u64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum IpcRequest {
    Hello {
        token: String,
        role: ClientRole,
    },
    State {
        token: String,
        /// The revision of the queue the client holds; the reply omits the
        /// queue when it still matches.
        #[serde(default)]
        queue_revision: Option<u64>,
    },
    Command {
        token: String,
        command: Command,
        /// Absent from older clients; those requests are never deduplicated.
        #[serde(default)]
        id: Option<RequestId>,
    },
    Shutdown {
        token: String,
    },
    Library {
        token: String,
        op: LibraryOp,
        #[serde(default)]
        id: Option<RequestId>,
    },
    /// A Spotify op. Change ops (`!op.is_read()`) carry an id, as `Library` does.
    Spotify {
        token: String,
        op: SpotifyOp,
        #[serde(default)]
        id: Option<RequestId>,
    },
    /// The Spotify snapshot, for `SpotifyHost::try_state`.
    SpotifyStatus {
        token: String,
    },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum IpcResponse {
    Ok {
        state: Box<PlayerState>,
        /// The library writer's status, when this player hosts one.
        #[serde(default)]
        library: Option<Box<LibraryStatus>>,
        /// The queue revision the player reported; set by State replies.
        #[serde(default)]
        queue_revision: Option<u64>,
        /// True when the reply left the queue out because the client already
        /// holds `queue_revision`.
        #[serde(default)]
        queue_unchanged: bool,
    },
    /// The answer to a `Spotify` request.
    Spotify { reply: SpotifyReply },
    /// The answer to a `SpotifyStatus` request.
    SpotifyStatus { state: Box<SpotifyState> },
    Err {
        message: String,
        /// The Spotify error kind, set only for a failed Spotify request. Older
        /// players do not send it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        spotify_kind: Option<SpotifyErrorKind>,
    },
}

struct Shared {
    player: PlayerHandle,
    token: String,
    ui_count: AtomicUsize,
    stop: Arc<AtomicBool>,
    idle: Duration,
    advertise: PathBuf,
    persist: Mutex<Option<SessionPersister>>,
    library: Option<Arc<dyn LibraryHost>>,
    spotify: Option<Arc<dyn crate::spotify_host::SpotifyHost>>,
    /// Command and Library change requests.
    recent: Mutex<RecentOutcomes<()>>,
    /// Spotify change requests. Kept apart from `recent`: a Spotify call can
    /// take about 40 s, and it must not hold up Command or Library requests.
    recent_spotify: Mutex<RecentOutcomes<SpotifyReply, SpotifyFailure>>,
}

impl Shared {
    fn ok(&self) -> IpcResponse {
        IpcResponse::Ok {
            state: Box::new(self.player.state()),
            library: self.library.as_ref().map(|host| Box::new(host.status())),
            queue_revision: None,
            queue_unchanged: false,
        }
    }

    /// Run a Command or Library change request once per id (see [`run_once`]).
    fn apply_once(&self, id: Option<RequestId>, apply: impl FnOnce() -> Result<()>) -> IpcResponse {
        match run_once(&self.recent, id, apply, |e| e.to_string()) {
            Ok(()) => self.ok(),
            Err(message) => IpcResponse::Err {
                message,
                spotify_kind: None,
            },
        }
    }
}

/// What a player without a Spotify service answers Spotify requests with.
pub const NO_SPOTIFY: &str = "no Spotify service in this player";

/// A reply of a kind the request did not ask for.
const UNEXPECTED_REPLY: &str = "unexpected reply from the player";

/// A Spotify failure from the player. Without a kind (an older player sends
/// none), the kind is worked out from the text.
fn spotify_failure(message: String, kind: Option<SpotifyErrorKind>) -> ZniczError {
    let kind = kind.unwrap_or(if message == NO_SPOTIFY {
        SpotifyErrorKind::NoService
    } else {
        SpotifyErrorKind::Other
    });
    ZniczError::Spotify { kind, message }
}

fn unexpected_spotify() -> ZniczError {
    spotify_failure(UNEXPECTED_REPLY.into(), None)
}

/// How many clients' last outcomes the player remembers.
const RECENT_CLIENTS: usize = 64;

/// The last change request's outcome per client, oldest client first. `E` is
/// what a failed request stores: the text for Command and Library, a
/// [`SpotifyFailure`] for Spotify, which keeps the kind.
struct RecentOutcomes<T, E = String> {
    entries: std::collections::VecDeque<(RequestId, std::result::Result<T, E>)>,
}

impl<T, E> Default for RecentOutcomes<T, E> {
    fn default() -> Self {
        Self {
            entries: std::collections::VecDeque::new(),
        }
    }
}

impl<T: Clone, E: Clone> RecentOutcomes<T, E> {
    fn get(&self, id: RequestId) -> Option<std::result::Result<T, E>> {
        self.entries
            .iter()
            .find(|(seen, _)| *seen == id)
            .map(|(_, outcome)| outcome.clone())
    }

    fn record(&mut self, id: RequestId, outcome: std::result::Result<T, E>) {
        self.entries.retain(|(seen, _)| seen.client != id.client);
        self.entries.push_back((id, outcome));
        if self.entries.len() > RECENT_CLIENTS {
            self.entries.pop_front();
        }
    }
}

/// Run one change request once per id. A resend of the last id from the same
/// client gets the stored outcome instead of running `apply` again. A request
/// without an id always runs. `stored` turns a failure into what is kept.
///
/// The lock is held while `apply` runs, so a resend that arrives while the
/// first attempt is still running waits for it rather than racing it.
fn run_once<T: Clone, E: Clone>(
    recent: &Mutex<RecentOutcomes<T, E>>,
    id: Option<RequestId>,
    apply: impl FnOnce() -> Result<T>,
    stored: impl Fn(&ZniczError) -> E,
) -> std::result::Result<T, E> {
    let Some(id) = id else {
        return apply().map_err(|e| stored(&e));
    };
    let mut recent = recent
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(outcome) = recent.get(id) {
        return outcome;
    }
    let outcome = apply().map_err(|e| stored(&e));
    recent.record(id, outcome.clone());
    outcome
}

/// A failed Spotify request as the player keeps it: its kind and its text.
#[derive(Debug, Clone)]
struct SpotifyFailure {
    kind: Option<SpotifyErrorKind>,
    message: String,
}

impl SpotifyFailure {
    fn of(error: &ZniczError) -> Self {
        match error {
            ZniczError::Spotify { kind, message } => Self {
                kind: Some(*kind),
                message: message.clone(),
            },
            other => Self {
                kind: None,
                message: other.to_string(),
            },
        }
    }

    fn response(self) -> IpcResponse {
        IpcResponse::Err {
            message: self.message,
            spotify_kind: self.kind,
        }
    }
}

/// The reply for a player that has no Spotify service.
fn no_spotify() -> IpcResponse {
    IpcResponse::Err {
        message: NO_SPOTIFY.into(),
        spotify_kind: Some(SpotifyErrorKind::NoService),
    }
}

fn random_u64() -> u64 {
    use std::hash::{BuildHasher, Hasher, RandomState};
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u64(std::process::id() as u64);
    hasher.finish()
}

fn random_token() -> String {
    use std::hash::{BuildHasher, Hasher, RandomState};
    let mut a = RandomState::new().build_hasher();
    a.write_u64(std::process::id() as u64);
    a.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(1),
    );
    let mut b = RandomState::new().build_hasher();
    b.write_u64(a.finish());
    format!("{:016x}{:016x}", a.finish(), b.finish())
}

fn write_json_line(stream: &mut impl Write, value: &impl Serialize) -> Result<()> {
    let mut line =
        serde_json::to_string(value).map_err(|e| ZniczError::Player(format!("ipc json: {e}")))?;
    line.push('\n');
    stream
        .write_all(line.as_bytes())
        .map_err(|e| ZniczError::Player(format!("ipc write: {e}")))?;
    stream
        .flush()
        .map_err(|e| ZniczError::Player(format!("ipc write: {e}")))?;
    Ok(())
}

fn read_json_line<T: for<'de> Deserialize<'de>>(
    reader: &mut BufReader<impl std::io::Read>,
) -> Result<T> {
    let mut line = String::new();
    reader
        .read_line(&mut line)
        .map_err(|e| ZniczError::Player(format!("ipc read: {e}")))?;
    if line.is_empty() {
        return Err(ZniczError::Player("ipc empty".into()));
    }
    serde_json::from_str(line.trim()).map_err(|e| ZniczError::Player(format!("ipc json: {e}")))
}

fn load_advertise(path: &Path) -> Result<Advertise> {
    let text =
        fs::read_to_string(path).map_err(|e| ZniczError::Player(format!("ipc advertise: {e}")))?;
    toml::from_str(&text).map_err(|e| ZniczError::Player(format!("ipc advertise: {e}")))
}

fn save_advertise(path: &Path, advertise: &Advertise) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let text = toml::to_string_pretty(advertise)
        .map_err(|e| ZniczError::Player(format!("ipc advertise: {e}")))?;
    fs::write(path, text)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

/// Player-side listener. Removes the advertise file on stop or drop.
pub struct IpcServer {
    advertise: PathBuf,
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl IpcServer {
    pub fn start(player: PlayerHandle, advertise: impl Into<PathBuf>) -> Result<Self> {
        Self::start_with_idle(player, advertise, Duration::ZERO)
    }

    pub fn start_with_idle(
        player: PlayerHandle,
        advertise: impl Into<PathBuf>,
        idle: Duration,
    ) -> Result<Self> {
        Self::start_inner(player, advertise, idle, None, None, None)
    }

    pub fn start_with_session(
        player: PlayerHandle,
        advertise: impl Into<PathBuf>,
        idle: Duration,
        session_path: impl Into<PathBuf>,
        debounce: Duration,
    ) -> Result<Self> {
        Self::start_with_session_and_library(
            player,
            advertise,
            idle,
            session_path,
            debounce,
            None,
            None,
        )
    }

    /// A server whose clients can also write the library through `host`.
    pub fn start_with_library(
        player: PlayerHandle,
        advertise: impl Into<PathBuf>,
        idle: Duration,
        host: Arc<dyn LibraryHost>,
    ) -> Result<Self> {
        Self::start_inner(player, advertise, idle, None, Some(host), None)
    }

    /// A server whose clients can control Spotify through `host` (tests).
    #[cfg(test)]
    pub fn start_with_spotify(
        player: PlayerHandle,
        advertise: impl Into<PathBuf>,
        idle: Duration,
        host: Arc<dyn crate::spotify_host::SpotifyHost>,
    ) -> Result<Self> {
        Self::start_inner(player, advertise, idle, None, None, Some(host))
    }

    /// The `znicz player` setup: session persistence, an optional library
    /// writer and an optional Spotify host.
    pub fn start_with_session_and_library(
        player: PlayerHandle,
        advertise: impl Into<PathBuf>,
        idle: Duration,
        session_path: impl Into<PathBuf>,
        debounce: Duration,
        host: Option<Arc<dyn LibraryHost>>,
        spotify: Option<Arc<dyn crate::spotify_host::SpotifyHost>>,
    ) -> Result<Self> {
        let mut persister = SessionPersister::new(session_path, debounce);
        persister.sync_from_player(&player);
        Self::start_inner(player, advertise, idle, Some(persister), host, spotify)
    }

    fn start_inner(
        player: PlayerHandle,
        advertise: impl Into<PathBuf>,
        idle: Duration,
        persist: Option<SessionPersister>,
        library: Option<Arc<dyn LibraryHost>>,
        spotify: Option<Arc<dyn crate::spotify_host::SpotifyHost>>,
    ) -> Result<Self> {
        let advertise = advertise.into();
        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|e| ZniczError::Player(format!("ipc bind: {e}")))?;
        let addr = listener
            .local_addr()
            .map_err(|e| ZniczError::Player(format!("ipc bind: {e}")))?;
        let token = random_token();
        save_advertise(
            &advertise,
            &Advertise {
                port: addr.port(),
                token: token.clone(),
                version: Some(env!("CARGO_PKG_VERSION").to_string()),
            },
        )?;

        let stop = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Shared {
            player,
            token,
            ui_count: AtomicUsize::new(0),
            stop: stop.clone(),
            idle,
            advertise: advertise.clone(),
            persist: Mutex::new(persist),
            library,
            spotify,
            recent: Mutex::default(),
            recent_spotify: Mutex::default(),
        });
        let join = match thread::Builder::new()
            .name("znicz-ipc".into())
            .spawn(move || serve_loop(listener, shared))
        {
            Ok(join) => join,
            Err(e) => {
                let _ = fs::remove_file(&advertise);
                return Err(ZniczError::Player(format!("ipc thread: {e}")));
            }
        };

        Ok(Self {
            advertise,
            addr,
            stop,
            join: Some(join),
        })
    }

    pub fn wait(&mut self) {
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }

    pub fn stop_flag(&self) -> Arc<AtomicBool> {
        self.stop.clone()
    }
}

fn serve_loop(listener: TcpListener, shared: Arc<Shared>) {
    listener.set_nonblocking(true).ok();
    let mut idle_since: Option<Instant> = None;
    while !shared.stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _)) => {
                let session = shared.clone();
                let _ = thread::Builder::new()
                    .name("znicz-ipc-conn".into())
                    .spawn(move || handle_session(stream, session));
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(_) => {
                thread::sleep(Duration::from_millis(20));
                continue;
            }
        }

        persist_tick(&shared);

        if should_idle_exit(&shared, &mut idle_since) {
            persist_flush(&shared);
            shared.stop.store(true, Ordering::SeqCst);
            let _ = fs::remove_file(&shared.advertise);
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    persist_flush(&shared);
}

fn persist_tick(shared: &Shared) {
    let Ok(mut guard) = shared.persist.lock() else {
        return;
    };
    let Some(persister) = guard.as_mut() else {
        return;
    };
    if let Err(e) = persister.tick(&shared.player) {
        tracing::warn!(error = %e, "session.toml");
    }
}

fn persist_flush(shared: &Shared) {
    let Ok(mut guard) = shared.persist.lock() else {
        return;
    };
    let Some(persister) = guard.as_mut() else {
        return;
    };
    if let Err(e) = persister.flush(&shared.player) {
        tracing::warn!(error = %e, "session.toml");
    }
}

fn should_idle_exit(shared: &Shared, idle_since: &mut Option<Instant>) -> bool {
    if shared.idle.is_zero() {
        *idle_since = None;
        return false;
    }
    let stopped = shared.player.state().status == PlaybackStatus::Stopped;
    let no_ui = shared.ui_count.load(Ordering::SeqCst) == 0;
    // Only ask the library and Spotify when nothing else keeps the player up.
    let scanning = || {
        shared
            .library
            .as_ref()
            .is_some_and(|host| host.status().busy())
    };
    // Soloist playing, pairing or being installed keeps the player up too.
    let spotify_busy = || {
        shared.spotify.as_ref().is_some_and(|host| {
            let state = host.state();
            state.is_playing() || state.status.is_busy()
        })
    };
    if stopped && no_ui && !scanning() && !spotify_busy() {
        let since = idle_since.get_or_insert_with(Instant::now);
        since.elapsed() >= shared.idle
    } else {
        *idle_since = None;
        false
    }
}

fn handle_session(stream: TcpStream, shared: Arc<Shared>) {
    let _ = stream.set_nonblocking(false);
    let mut writer = match stream.try_clone() {
        Ok(w) => w,
        Err(_) => return,
    };
    let mut reader = BufReader::new(stream);
    let hello: IpcRequest = match read_json_line(&mut reader) {
        Ok(h) => h,
        Err(_) => return,
    };
    let IpcRequest::Hello { token, role } = hello else {
        let _ = write_json_line(
            &mut writer,
            &IpcResponse::Err {
                message: "ipc hello required".into(),
                spotify_kind: None,
            },
        );
        return;
    };
    if token != shared.token {
        let _ = write_json_line(
            &mut writer,
            &IpcResponse::Err {
                message: "ipc token mismatch".into(),
                spotify_kind: None,
            },
        );
        return;
    }
    let _ = write_json_line(&mut writer, &shared.ok());
    let is_ui = role == ClientRole::Ui;
    if is_ui {
        shared.ui_count.fetch_add(1, Ordering::SeqCst);
    }
    loop {
        if shared.stop.load(Ordering::SeqCst) {
            break;
        }
        let req: IpcRequest = match read_json_line(&mut reader) {
            Ok(r) => r,
            Err(_) => break,
        };
        let req_token = match &req {
            IpcRequest::Hello { token, .. }
            | IpcRequest::State { token, .. }
            | IpcRequest::Command { token, .. }
            | IpcRequest::Shutdown { token }
            | IpcRequest::Library { token, .. }
            | IpcRequest::Spotify { token, .. }
            | IpcRequest::SpotifyStatus { token } => token.clone(),
        };
        if req_token != shared.token {
            let _ = write_json_line(
                &mut writer,
                &IpcResponse::Err {
                    message: "ipc token mismatch".into(),
                    spotify_kind: None,
                },
            );
            continue;
        }
        match req {
            IpcRequest::Hello { .. } => {
                let _ = write_json_line(
                    &mut writer,
                    &IpcResponse::Err {
                        message: "ipc already hello".into(),
                        spotify_kind: None,
                    },
                );
            }
            IpcRequest::State { queue_revision, .. } => {
                let mut state = shared.player.state();
                let current = state.queue.revision();
                let unchanged = queue_revision == Some(current);
                if unchanged {
                    state.queue = Queue::default();
                }
                let response = IpcResponse::Ok {
                    state: Box::new(state),
                    library: shared.library.as_ref().map(|host| Box::new(host.status())),
                    queue_revision: Some(current),
                    queue_unchanged: unchanged,
                };
                let _ = write_json_line(&mut writer, &response);
            }
            IpcRequest::Command { command, id, .. } => {
                let response = shared.apply_once(id, || shared.player.send_blocking(command));
                let _ = write_json_line(&mut writer, &response);
            }
            IpcRequest::Library { op, id, .. } => {
                let response = match &shared.library {
                    None => IpcResponse::Err {
                        message: "no music library configured".into(),
                        spotify_kind: None,
                    },
                    Some(host) => shared.apply_once(id, || host.apply(op)),
                };
                let _ = write_json_line(&mut writer, &response);
            }
            IpcRequest::Spotify { op, id, .. } => {
                let response = match &shared.spotify {
                    None => no_spotify(),
                    Some(host) => match run_once(
                        &shared.recent_spotify,
                        id,
                        || host.apply(op),
                        SpotifyFailure::of,
                    ) {
                        Ok(reply) => IpcResponse::Spotify { reply },
                        Err(failure) => failure.response(),
                    },
                };
                let _ = write_json_line(&mut writer, &response);
            }
            IpcRequest::SpotifyStatus { .. } => {
                let response = match &shared.spotify {
                    None => no_spotify(),
                    Some(host) => match host.try_state() {
                        Ok(state) => IpcResponse::SpotifyStatus {
                            state: Box::new(state),
                        },
                        Err(e) => SpotifyFailure::of(&e).response(),
                    },
                };
                let _ = write_json_line(&mut writer, &response);
            }
            IpcRequest::Shutdown { .. } => {
                persist_flush(&shared);
                let _ = write_json_line(&mut writer, &shared.ok());
                shared.stop.store(true, Ordering::SeqCst);
                let _ = fs::remove_file(&shared.advertise);
                break;
            }
        }
    }
    if is_ui {
        shared.ui_count.fetch_sub(1, Ordering::SeqCst);
    }
}

/// An old player drops the connection on a request it does not know; say so.
fn outdated_player_hint(e: impl std::fmt::Display) -> ZniczError {
    ZniczError::Library(format!(
        "{e} (the running player may be an older version; run `znicz player stop` and try again)"
    ))
}

/// A failed rpc, and whether a connection was open when it failed.
struct RpcFailure {
    error: ZniczError,
    /// The request was sent (or tried) on an open connection. Errors from
    /// (re)opening the connection, such as "connection refused", are not.
    mid_request: bool,
    /// The reply did not come within the read timeout.
    timed_out: bool,
    /// The peer closed the connection on a sent request.
    peer_closed: bool,
}

impl RpcFailure {
    fn connect(error: ZniczError) -> Self {
        Self {
            error,
            mid_request: false,
            timed_out: false,
            peer_closed: false,
        }
    }

    /// A request that was sent on an open connection and failed there.
    fn sent(error: RpcError) -> Self {
        let (error, timed_out, peer_closed) = match error {
            RpcError::TimedOut => (ZniczError::Player(TIMED_OUT.into()), true, false),
            RpcError::Closed(error) => (error, false, true),
            RpcError::Decode(error) | RpcError::Io(error) => (error, false, false),
        };
        Self {
            error,
            mid_request: true,
            timed_out,
            peer_closed,
        }
    }

    /// The outdated-player hint only fits a request that died on an open
    /// connection; a player that is simply not running stays a plain error.
    /// Command and Library requests still use this.
    fn into_error(self) -> ZniczError {
        if self.mid_request {
            outdated_player_hint(self.error)
        } else {
            self.error
        }
    }

    /// A Spotify request that failed. A timeout or a player that is not
    /// reachable is a network error. A connection the peer closed mid-request
    /// means an older player, which does not know Spotify requests. A reply
    /// that cannot be read, or another I/O failure, keeps its own error text.
    fn into_spotify_error(self) -> ZniczError {
        if self.timed_out {
            return ZniczError::Spotify {
                kind: SpotifyErrorKind::Network,
                message: TIMED_OUT.to_string(),
            };
        }
        if self.peer_closed {
            return ZniczError::Spotify {
                kind: SpotifyErrorKind::OutdatedPlayer,
                message: "the player is an older version without Spotify support; run `znicz player stop`, then try again".to_string(),
            };
        }
        if self.mid_request {
            return ZniczError::Spotify {
                kind: SpotifyErrorKind::Other,
                message: self.error.to_string(),
            };
        }
        ZniczError::Spotify {
            kind: SpotifyErrorKind::Network,
            message: self.error.to_string(),
        }
    }
}

/// Map a command rpc outcome: a request that dies on an open connection gets
/// the outdated-player hint, the player's own errors pass through verbatim.
fn command_result(response: std::result::Result<IpcResponse, RpcFailure>) -> Result<()> {
    match response.map_err(RpcFailure::into_error)? {
        IpcResponse::Ok { .. } => Ok(()),
        IpcResponse::Err { message, .. } => Err(ZniczError::Player(message)),
        IpcResponse::Spotify { .. } | IpcResponse::SpotifyStatus { .. } => {
            Err(ZniczError::Player(UNEXPECTED_REPLY.into()))
        }
    }
}

impl LibraryHost for IpcClient {
    fn apply(&self, op: LibraryOp) -> Result<()> {
        let id = self.next_request_id();
        match self
            .rpc_detailed(|live| IpcRequest::Library {
                token: live.token.clone(),
                op: op.clone(),
                id: Some(id),
            })
            .map_err(RpcFailure::into_error)?
        {
            IpcResponse::Ok { .. } => Ok(()),
            IpcResponse::Err { message, .. } => Err(ZniczError::Library(message)),
            IpcResponse::Spotify { .. } | IpcResponse::SpotifyStatus { .. } => {
                Err(ZniczError::Library(UNEXPECTED_REPLY.into()))
            }
        }
    }

    /// Fresh from the player; default when it hosts no library or is unreachable.
    fn status(&self) -> LibraryStatus {
        self.try_status().unwrap_or_default()
    }

    fn try_status(&self) -> Result<LibraryStatus> {
        // Sends the cached queue revision so the reply skips the queue, and
        // keeps the cache coherent with the player like `state()` does.
        self.rpc_live(
            |live| IpcRequest::State {
                token: live.token.clone(),
                queue_revision: live.queue_cache.as_ref().map(Queue::revision),
            },
            |live, response| match response {
                IpcResponse::Ok {
                    mut state,
                    library,
                    queue_revision,
                    queue_unchanged,
                } => {
                    sync_queue(live, &mut state.queue, queue_revision, queue_unchanged);
                    Ok(library.map(|status| *status).unwrap_or_default())
                }
                IpcResponse::Err { message, .. } => Err(ZniczError::Library(message)),
                IpcResponse::Spotify { .. } | IpcResponse::SpotifyStatus { .. } => {
                    Err(ZniczError::Library(UNEXPECTED_REPLY.into()))
                }
            },
        )
        .map_err(|f| f.error)?
    }
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(200));
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
        let _ = fs::remove_file(&self.advertise);
    }
}

/// Client for one advertise file. Re-reads that file if the host restarts.
#[derive(Clone)]
pub struct IpcClient {
    inner: Arc<IpcInner>,
}

struct Live {
    writer: TcpStream,
    reader: BufReader<TcpStream>,
    token: String,
    version: Option<String>,
    /// The last queue this connection received, with its revision. It lives
    /// here so a reconnect (a new player, whose revisions restart) drops it.
    queue_cache: Option<Queue>,
}

impl Live {
    /// Shut the socket both ways. A reply still in flight on it is then never
    /// read, and any later write fails, so the next request reconnects.
    fn close(&mut self) {
        let _ = self.writer.shutdown(std::net::Shutdown::Both);
    }
}

type EnsureFn = Arc<dyn Fn() -> Result<()> + Send + Sync>;

struct IpcInner {
    advertise: PathBuf,
    role: ClientRole,
    live: Mutex<Live>,
    ensure: Option<EnsureFn>,
    /// Names this client in [`RequestId`]s; random so restarts and other
    /// processes do not collide.
    client: u64,
    next_seq: std::sync::atomic::AtomicU64,
    /// The version from the advert last read. Kept outside `live` so reading
    /// it never waits on an in-flight request.
    version: Mutex<Option<String>>,
}

fn open_stream(advertise_path: &Path, role: ClientRole) -> Result<Live> {
    let advertise = load_advertise(advertise_path)?;
    let addr = SocketAddr::from(([127, 0, 0, 1], advertise.port));
    let stream = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)
        .map_err(|e| ZniczError::Player(format!("ipc connect: {e}")))?;
    stream.set_read_timeout(Some(Duration::from_secs(30))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(5))).ok();
    let reader_stream = stream
        .try_clone()
        .map_err(|e| ZniczError::Player(format!("ipc connect: {e}")))?;
    let mut writer = stream;
    let mut reader = BufReader::new(reader_stream);
    write_json_line(
        &mut writer,
        &IpcRequest::Hello {
            token: advertise.token.clone(),
            role,
        },
    )?;
    match read_json_line::<IpcResponse>(&mut reader)? {
        IpcResponse::Ok { .. } => {}
        IpcResponse::Err { message, .. } => return Err(ZniczError::Player(message)),
        IpcResponse::Spotify { .. } | IpcResponse::SpotifyStatus { .. } => {
            return Err(ZniczError::Player(UNEXPECTED_REPLY.into()));
        }
    }
    Ok(Live {
        writer,
        reader,
        token: advertise.token,
        version: advertise.version,
        queue_cache: None,
    })
}

fn open_live(advertise_path: &Path, role: ClientRole, ensure: Option<&EnsureFn>) -> Result<Live> {
    match open_stream(advertise_path, role) {
        Ok(live) => Ok(live),
        Err(first) => {
            let Some(ensure) = ensure else {
                return Err(first);
            };
            ensure()?;
            open_stream(advertise_path, role)
        }
    }
}

/// Why a request on an open connection failed.
enum RpcError {
    /// No reply within the read timeout.
    TimedOut,
    /// The peer closed the connection (end of stream, reset, or a broken
    /// pipe). An older player drops the connection on a request it does not
    /// know, so this is the one case that may mean an older player.
    Closed(ZniczError),
    /// A reply that is not a valid message.
    Decode(ZniczError),
    /// Any other I/O failure.
    Io(ZniczError),
}

impl RpcError {
    /// As a plain error, for callers that do not retry or label timeouts.
    fn into_player_error(self) -> ZniczError {
        match self {
            Self::TimedOut => ZniczError::Player(TIMED_OUT.into()),
            Self::Closed(error) | Self::Decode(error) | Self::Io(error) => error,
        }
    }
}

/// Classify an I/O failure on an open connection by its kind.
fn transport_error(what: &str, e: std::io::Error) -> RpcError {
    use std::io::ErrorKind;
    if is_timeout(e.kind()) {
        return RpcError::TimedOut;
    }
    let error = ZniczError::Player(format!("{what}: {e}"));
    match e.kind() {
        ErrorKind::UnexpectedEof
        | ErrorKind::ConnectionReset
        | ErrorKind::ConnectionAborted
        | ErrorKind::BrokenPipe => RpcError::Closed(error),
        // Read errors on a reply that is not UTF-8 are a decode failure.
        ErrorKind::InvalidData => RpcError::Decode(error),
        _ => RpcError::Io(error),
    }
}

/// The text of a request that got no reply in time.
const TIMED_OUT: &str = "the player did not answer in time";

/// A read timeout shows as `WouldBlock` on Unix and `TimedOut` on Windows.
fn is_timeout(kind: std::io::ErrorKind) -> bool {
    matches!(
        kind,
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
    )
}

fn rpc_on(live: &mut Live, request: &IpcRequest) -> std::result::Result<IpcResponse, RpcError> {
    let mut out = serde_json::to_string(request)
        .map_err(|e| RpcError::Io(ZniczError::Player(format!("ipc json: {e}"))))?;
    out.push('\n');
    live.writer
        .write_all(out.as_bytes())
        .and_then(|()| live.writer.flush())
        .map_err(|e| transport_error("ipc write", e))?;
    let mut line = String::new();
    live.reader
        .read_line(&mut line)
        .map_err(|e| transport_error("ipc read", e))?;
    if line.is_empty() {
        return Err(RpcError::Closed(ZniczError::Player("ipc empty".into())));
    }
    if !line.ends_with('\n') {
        // The player began its reply, so it handled the request; this is not an old player.
        return Err(RpcError::Io(ZniczError::Player(
            "ipc read: the player closed the connection mid-reply".into(),
        )));
    }
    serde_json::from_str(line.trim())
        .map_err(|e| RpcError::Decode(ZniczError::Player(format!("ipc json: {e}"))))
}

impl IpcClient {
    pub fn connect(path: impl AsRef<Path>, role: ClientRole) -> Result<Self> {
        Self::connect_inner(path.as_ref().to_path_buf(), role, None)
    }

    pub fn connect_with_ensure(
        path: impl AsRef<Path>,
        role: ClientRole,
        ensure: impl Fn() -> Result<()> + Send + Sync + 'static,
    ) -> Result<Self> {
        Self::connect_inner(path.as_ref().to_path_buf(), role, Some(Arc::new(ensure)))
    }

    fn connect_inner(
        advertise: PathBuf,
        role: ClientRole,
        ensure: Option<EnsureFn>,
    ) -> Result<Self> {
        let live = open_live(&advertise, role, ensure.as_ref())?;
        let version = live.version.clone();
        Ok(Self {
            inner: Arc::new(IpcInner {
                advertise,
                role,
                version: Mutex::new(version),
                live: Mutex::new(live),
                ensure,
                client: random_u64(),
                next_seq: std::sync::atomic::AtomicU64::new(1),
            }),
        })
    }

    /// The player's version from its advert, if it advertises one.
    pub fn player_version(&self) -> Option<String> {
        self.inner
            .version
            .lock()
            .ok()
            .and_then(|version| version.clone())
    }

    /// A fresh id for one change request; a resend of it reuses the same id.
    fn next_request_id(&self) -> RequestId {
        RequestId {
            client: self.inner.client,
            seq: self.inner.next_seq.fetch_add(1, Ordering::Relaxed),
        }
    }

    fn lock_live(&self) -> Result<std::sync::MutexGuard<'_, Live>> {
        self.inner
            .live
            .lock()
            .map_err(|_| ZniczError::Player("ipc lock".into()))
    }

    fn rpc_detailed(
        &self,
        make: impl Fn(&Live) -> IpcRequest,
    ) -> std::result::Result<IpcResponse, RpcFailure> {
        self.rpc_live(make, |_, response| response)
    }

    /// Send one request and hand the reply to `finish`, all under the same
    /// lock. A request that needs the connection's state (such as a cached
    /// queue revision) must be built and finished on the same [`Live`]. A
    /// reconnect replaces the `Live`, so the retry is built from the new one.
    fn rpc_live<T>(
        &self,
        make: impl Fn(&Live) -> IpcRequest,
        finish: impl FnOnce(&mut Live, IpcResponse) -> T,
    ) -> std::result::Result<T, RpcFailure> {
        let mut live = self.lock_live().map_err(RpcFailure::connect)?;
        let request = make(&live);
        let response = match rpc_on(&mut live, &request) {
            Ok(response) => response,
            Err(_) => {
                // The failed connection may still hold a late reply. Close it
                // before reconnecting, so that reply is never read as the
                // answer to a later request.
                live.close();
                *live = open_live(
                    &self.inner.advertise,
                    self.inner.role,
                    self.inner.ensure.as_ref(),
                )
                .map_err(RpcFailure::connect)?;
                if let Ok(mut version) = self.inner.version.lock() {
                    *version = live.version.clone();
                }
                let request = make(&live);
                match rpc_on(&mut live, &request) {
                    Ok(response) => response,
                    Err(error) => {
                        live.close();
                        return Err(RpcFailure::sent(error));
                    }
                }
            }
        };
        Ok(finish(&mut live, response))
    }

    #[cfg(test)]
    fn rpc_raw(&self, request: IpcRequest) -> Result<IpcResponse> {
        let mut live = self.lock_live()?;
        rpc_on(&mut live, &request).map_err(RpcError::into_player_error)
    }

    pub fn shutdown(&self) -> Result<()> {
        let mut live = self.lock_live()?;
        let token = live.token.clone();
        let reply = rpc_on(&mut live, &IpcRequest::Shutdown { token }).map_err(|error| {
            live.close();
            error.into_player_error()
        })?;
        match reply {
            IpcResponse::Ok { .. } => Ok(()),
            IpcResponse::Err { message, .. } => Err(ZniczError::Player(message)),
            IpcResponse::Spotify { .. } | IpcResponse::SpotifyStatus { .. } => {
                Err(ZniczError::Player(UNEXPECTED_REPLY.into()))
            }
        }
    }

    pub fn send_blocking(&self, command: Command) -> Result<()> {
        let id = self.next_request_id();
        command_result(self.rpc_detailed(|live| IpcRequest::Command {
            token: live.token.clone(),
            command: command.clone(),
            id: Some(id),
        }))
    }

    pub fn state(&self) -> Result<PlayerState> {
        self.rpc_live(
            |live| IpcRequest::State {
                token: live.token.clone(),
                queue_revision: live.queue_cache.as_ref().map(Queue::revision),
            },
            finish_state,
        )
        .map_err(|f| f.error)?
    }
}

/// Fill in the queue of a State reply from the connection's cache, and keep
/// the cache current. Runs under the lock that sent the request.
fn sync_queue(
    live: &mut Live,
    queue: &mut Queue,
    queue_revision: Option<u64>,
    queue_unchanged: bool,
) {
    match (queue_revision, queue_unchanged) {
        (_, true) => match live.queue_cache.clone() {
            Some(cache) => *queue = cache,
            None => {
                // Only sent when the request carried a revision, so a cache
                // should exist. Keep the empty queue and say so.
                tracing::warn!("ipc: player omitted the queue without a cached copy");
            }
        },
        (Some(revision), false) => {
            queue.set_revision(revision);
            live.queue_cache = Some(queue.clone());
        }
        // An older player reports no revision; never cache its queue.
        (None, false) => live.queue_cache = None,
    }
}

fn finish_state(live: &mut Live, response: IpcResponse) -> Result<PlayerState> {
    match response {
        IpcResponse::Ok {
            mut state,
            queue_revision,
            queue_unchanged,
            ..
        } => {
            sync_queue(live, &mut state.queue, queue_revision, queue_unchanged);
            Ok(*state)
        }
        IpcResponse::Err { message, .. } => Err(ZniczError::Player(message)),
        IpcResponse::Spotify { .. } | IpcResponse::SpotifyStatus { .. } => {
            Err(ZniczError::Player(UNEXPECTED_REPLY.into()))
        }
    }
}

impl crate::spotify_host::SpotifyHost for IpcClient {
    fn apply(&self, op: SpotifyOp) -> Result<SpotifyReply> {
        // Reads carry no id; change ops do, so a resend is answered from memory.
        let id = (!op.is_read()).then(|| self.next_request_id());
        match self
            .rpc_detailed(|live| IpcRequest::Spotify {
                token: live.token.clone(),
                op: op.clone(),
                id,
            })
            .map_err(RpcFailure::into_spotify_error)?
        {
            IpcResponse::Spotify { reply } => Ok(reply),
            IpcResponse::Err {
                message,
                spotify_kind,
            } => Err(spotify_failure(message, spotify_kind)),
            _ => Err(unexpected_spotify()),
        }
    }

    /// The player's snapshot; the default when it is unreachable or has no
    /// Spotify service. `try_state` says which.
    fn state(&self) -> SpotifyState {
        crate::spotify_host::SpotifyHost::try_state(self).unwrap_or_default()
    }

    fn try_state(&self) -> Result<SpotifyState> {
        match self
            .rpc_detailed(|live| IpcRequest::SpotifyStatus {
                token: live.token.clone(),
            })
            .map_err(RpcFailure::into_spotify_error)?
        {
            IpcResponse::SpotifyStatus { state } => Ok(*state),
            IpcResponse::Err {
                message,
                spotify_kind,
            } => Err(spotify_failure(message, spotify_kind)),
            _ => Err(unexpected_spotify()),
        }
    }
}

impl PlayerOps for IpcClient {
    fn send_blocking(&self, command: Command) -> Result<()> {
        IpcClient::send_blocking(self, command)
    }

    fn state(&self) -> PlayerState {
        IpcClient::state(self).unwrap_or_else(|e| {
            tracing::warn!("ipc state: {e}");
            PlayerState::default()
        })
    }
}

/// Snapshot from the player host, if it is up.
pub fn try_state(path: &Path) -> Result<PlayerState> {
    IpcClient::connect(path, ClientRole::Agent)?.state()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::engine::{AudioConfig, spawn_player};

    #[test]
    fn command_transport_errors_get_the_hint_and_player_errors_stay_verbatim() {
        let transport = command_result(Err(RpcFailure {
            error: ZniczError::Player("broken pipe".into()),
            mid_request: true,
            timed_out: false,
            peer_closed: true,
        }))
        .unwrap_err()
        .to_string();
        assert!(transport.contains("broken pipe"), "{transport}");
        assert!(transport.contains("znicz player stop"), "{transport}");

        let connect = command_result(Err(RpcFailure {
            error: ZniczError::Player("ipc connect: connection refused".into()),
            mid_request: false,
            timed_out: false,
            peer_closed: false,
        }))
        .unwrap_err()
        .to_string();
        assert!(connect.contains("connection refused"), "{connect}");
        assert!(!connect.contains("znicz player stop"), "{connect}");

        let player = command_result(Ok(IpcResponse::Err {
            message: "queue index out of range".into(),
            spotify_kind: None,
        }))
        .unwrap_err()
        .to_string();
        assert!(player.contains("queue index out of range"), "{player}");
        assert!(!player.contains("znicz player stop"), "{player}");
    }

    #[test]
    fn a_transport_failure_suggests_restarting_the_player() {
        let msg = outdated_player_hint("connection reset").to_string();
        assert!(msg.contains("connection reset"), "{msg}");
        assert!(msg.contains("older version"), "{msg}");
        assert!(msg.contains("znicz player stop"), "{msg}");
    }

    #[test]
    fn a_timeout_is_a_network_error_not_the_outdated_player_hint() {
        let failure = RpcFailure::sent(RpcError::TimedOut);
        match failure.into_spotify_error() {
            ZniczError::Spotify { kind, message } => {
                assert_eq!(kind, SpotifyErrorKind::Network);
                assert_eq!(message, "the player did not answer in time");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_dropped_connection_is_an_outdated_player() {
        let failure = RpcFailure::sent(RpcError::Closed(ZniczError::Player("ipc empty".into())));
        match failure.into_spotify_error() {
            ZniczError::Spotify { kind, message } => {
                assert_eq!(kind, SpotifyErrorKind::OutdatedPlayer);
                assert!(message.contains("older version"), "{message}");
                assert!(message.contains("znicz player stop"), "{message}");
            }
            other => panic!("{other:?}"),
        }
    }

    /// A client over a real socket, and the peer end the test answers on.
    fn live_with_peer() -> (Live, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let stream = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (peer, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_millis(500)))
            .unwrap();
        let live = Live {
            writer: stream.try_clone().unwrap(),
            reader: BufReader::new(stream),
            token: "t".into(),
            version: None,
            queue_cache: None,
        };
        (live, peer)
    }

    fn spotify_status_request() -> IpcRequest {
        IpcRequest::SpotifyStatus { token: "t".into() }
    }

    fn spotify_kind_and_message(failure: RpcFailure) -> (SpotifyErrorKind, String) {
        match failure.into_spotify_error() {
            ZniczError::Spotify { kind, message } => (kind, message),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_garbled_reply_to_a_spotify_request_is_other_with_the_decode_text() {
        let (mut live, mut peer) = live_with_peer();
        peer.write_all(b"this is not json\n").unwrap();
        let error = rpc_on(&mut live, &spotify_status_request())
            .expect_err("a reply that is not JSON is an error");
        assert!(matches!(error, RpcError::Decode(_)), "not a decode error");
        let (kind, message) = spotify_kind_and_message(RpcFailure::sent(error));
        assert_eq!(kind, SpotifyErrorKind::Other);
        assert!(message.contains("ipc json"), "{message}");
        assert!(!message.contains("older version"), "{message}");
    }

    #[test]
    fn an_eof_on_a_real_connection_is_closed_and_an_outdated_player() {
        let (mut live, peer) = live_with_peer();
        drop(peer);
        let error =
            rpc_on(&mut live, &spotify_status_request()).expect_err("a closed peer is an error");
        assert!(matches!(error, RpcError::Closed(_)), "not a closed error");
        let (kind, _) = spotify_kind_and_message(RpcFailure::sent(error));
        assert_eq!(kind, SpotifyErrorKind::OutdatedPlayer);
    }

    #[test]
    fn a_reply_cut_off_before_its_newline_is_an_io_error_not_an_outdated_player() {
        let (mut live, peer) = live_with_peer();
        // Act like a player: read the whole request, then write half a reply and
        // close. Closing with the request still unread would make Windows reset
        // the connection instead of delivering the half reply.
        let player = std::thread::spawn(move || {
            let mut request = String::new();
            BufReader::new(peer.try_clone().unwrap())
                .read_line(&mut request)
                .unwrap();
            let mut peer = peer;
            peer.write_all(b"{\"Ok\":").unwrap();
            peer.shutdown(std::net::Shutdown::Write).unwrap();
            peer
        });
        let error = rpc_on(&mut live, &spotify_status_request())
            .expect_err("a truncated reply is an error");
        drop(player.join().unwrap());
        assert!(matches!(error, RpcError::Io(_)), "not an io error");
        let (kind, message) = spotify_kind_and_message(RpcFailure::sent(error));
        assert_eq!(kind, SpotifyErrorKind::Other);
        assert!(!message.contains("older version"), "{message}");
    }

    #[test]
    fn a_closed_connection_never_reads_a_late_reply() {
        let (mut live, mut peer) = live_with_peer();
        peer.write_all(b"{\"Ok\":{}}\n").unwrap();
        live.close();
        assert!(rpc_on(&mut live, &spotify_status_request()).is_err());
    }

    #[test]
    fn a_timeout_on_a_real_connection_is_a_network_error() {
        let (mut live, _peer) = live_with_peer();
        let error =
            rpc_on(&mut live, &spotify_status_request()).expect_err("a silent peer times out");
        let (kind, message) = spotify_kind_and_message(RpcFailure::sent(error));
        assert_eq!(kind, SpotifyErrorKind::Network);
        assert_eq!(message, TIMED_OUT);
    }

    #[test]
    fn a_player_that_is_not_reachable_is_a_network_error() {
        let failure =
            RpcFailure::connect(ZniczError::Player("ipc connect: connection refused".into()));
        match failure.into_spotify_error() {
            ZniczError::Spotify { kind, message } => {
                assert_eq!(kind, SpotifyErrorKind::Network);
                assert!(message.contains("connection refused"), "{message}");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_command_timeout_still_gets_the_outdated_player_hint() {
        // Only Spotify requests change; Command and Library keep the hint.
        let text = command_result(Err(RpcFailure::sent(RpcError::TimedOut)))
            .unwrap_err()
            .to_string();
        assert!(text.contains("did not answer in time"), "{text}");
        assert!(text.contains("znicz player stop"), "{text}");
    }

    #[test]
    fn a_silent_player_makes_rpc_on_time_out() {
        // A real socket that never answers, with a short read timeout, so the
        // test does not wait 30 s and no network is involved.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let stream = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (_silent, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_millis(50)))
            .unwrap();
        let mut live = Live {
            writer: stream.try_clone().unwrap(),
            reader: BufReader::new(stream),
            token: "t".into(),
            version: None,
            queue_cache: None,
        };
        let request = IpcRequest::Hello {
            token: "t".into(),
            role: ClientRole::Agent,
        };
        assert!(matches!(
            rpc_on(&mut live, &request),
            Err(RpcError::TimedOut)
        ));
    }

    #[test]
    fn timeouts_are_recognised_by_their_io_kind() {
        assert!(is_timeout(std::io::ErrorKind::WouldBlock));
        assert!(is_timeout(std::io::ErrorKind::TimedOut));
        assert!(!is_timeout(std::io::ErrorKind::ConnectionReset));
    }

    fn advertise_path() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("advertise.toml");
        (dir, path)
    }

    #[test]
    fn an_advert_without_a_version_reads_as_none() {
        let advertise: Advertise = toml::from_str("port = 1\ntoken = \"x\"\n").expect("parse");
        assert_eq!(advertise.version, None);
    }

    #[test]
    fn the_player_advertises_its_version_and_clients_report_it() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let _server = IpcServer::start(player, &path).expect("start ipc");

        let advertise = load_advertise(&path).expect("read advert");
        let expected = env!("CARGO_PKG_VERSION").to_string();
        assert_eq!(advertise.version, Some(expected.clone()));

        let client = IpcClient::connect(&path, ClientRole::Ui).expect("connect");
        assert_eq!(client.player_version(), Some(expected));
    }

    #[test]
    fn client_sees_volume_set_on_the_host() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let _server = IpcServer::start(player.clone(), &path).expect("start ipc");
        let client = IpcClient::connect(&path, ClientRole::Agent).expect("connect");
        client
            .send_blocking(Command::SetVolume(0.4))
            .expect("set volume");
        assert!((client.state().expect("state").volume - 0.4).abs() < 0.001);
        assert!((player.state().volume - 0.4).abs() < 0.001);
    }

    fn queue_files(count: usize) -> Vec<crate::QueueItem> {
        (0..count)
            .map(|i| crate::QueueItem::File {
                path: PathBuf::from(format!("/music/{i}.flac")),
            })
            .collect()
    }

    #[test]
    fn state_skips_an_unchanged_queue() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let _server = IpcServer::start(player.clone(), &path).expect("start ipc");
        let client = IpcClient::connect(&path, ClientRole::Agent).expect("connect");
        client
            .send_blocking(Command::QueueAdd(queue_files(3)))
            .expect("queue add");

        assert_eq!(client.state().expect("first").queue.len(), 3);
        assert_eq!(client.state().expect("second").queue.len(), 3);

        let revision = player.state().queue.revision();
        let cached = client.inner.live.lock().expect("lock").queue_cache.clone();
        assert_eq!(
            cached.map(|queue| queue.revision()),
            Some(revision),
            "the second state call ran through the cache"
        );

        let token = load_advertise(&path).expect("advert").token;
        match client
            .rpc_raw(IpcRequest::State {
                token,
                queue_revision: Some(revision),
            })
            .expect("raw state")
        {
            IpcResponse::Ok {
                state,
                queue_unchanged,
                ..
            } => {
                assert!(queue_unchanged, "the queue is unchanged");
                assert!(state.queue.is_empty(), "the queue is omitted");
            }
            other => panic!("expected ok, got {other:?}"),
        }
    }

    #[test]
    fn a_reconnect_to_a_new_player_drops_the_cached_queue() {
        let (_dir, path) = advertise_path();
        let (player_a, _thread_a) = spawn_player(AudioConfig::default());
        let server_a = IpcServer::start(player_a.clone(), &path).expect("start a");
        let client = IpcClient::connect(&path, ClientRole::Agent).expect("connect");
        client
            .send_blocking(Command::QueueAdd(queue_files(3)))
            .expect("queue a");
        assert_eq!(client.state().expect("fills the cache").queue.len(), 3);
        let revision_a = player_a.state().queue.revision();

        // Break the connection, then put a different player behind the same
        // advertise path. It reaches the same revision with other items.
        client
            .inner
            .live
            .lock()
            .expect("lock")
            .writer
            .shutdown(std::net::Shutdown::Both)
            .expect("shutdown");
        drop(server_a);

        let (player_b, _thread_b) = spawn_player(AudioConfig::default());
        let _server_b = IpcServer::start(player_b.clone(), &path).expect("start b");
        let other: Vec<crate::QueueItem> = (0..3)
            .map(|i| crate::QueueItem::File {
                path: PathBuf::from(format!("/other/{i}.flac")),
            })
            .collect();
        player_b
            .send_blocking(Command::QueueAdd(other.clone()))
            .expect("queue b");
        assert_eq!(player_b.state().queue.revision(), revision_a);

        let state = client.state().expect("state after reconnect");
        assert_eq!(state.queue, other, "the new player's queue, not the cache");
    }

    #[test]
    fn state_sends_the_queue_after_a_change() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let _server = IpcServer::start(player, &path).expect("start ipc");
        let client = IpcClient::connect(&path, ClientRole::Agent).expect("connect");
        client
            .send_blocking(Command::QueueAdd(queue_files(3)))
            .expect("queue add");
        assert_eq!(client.state().expect("first").queue.len(), 3);

        client
            .send_blocking(Command::QueueAdd(queue_files(1)))
            .expect("queue add");
        assert_eq!(client.state().expect("after change").queue.len(), 4);
    }

    #[test]
    fn state_without_a_revision_gets_the_full_queue() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let _server = IpcServer::start(player.clone(), &path).expect("start ipc");
        let client = IpcClient::connect(&path, ClientRole::Agent).expect("connect");
        client
            .send_blocking(Command::QueueAdd(queue_files(3)))
            .expect("queue add");

        let token = load_advertise(&path).expect("advert").token;
        match client
            .rpc_raw(IpcRequest::State {
                token,
                queue_revision: None,
            })
            .expect("raw state")
        {
            IpcResponse::Ok {
                state,
                queue_revision,
                queue_unchanged,
                ..
            } => {
                assert!(!queue_unchanged);
                assert_eq!(queue_revision, Some(player.state().queue.revision()));
                assert_eq!(state.queue.len(), 3);
            }
            other => panic!("expected ok, got {other:?}"),
        }
    }

    #[test]
    fn old_response_without_queue_fields_parses() {
        let state = serde_json::to_value(PlayerState::default()).expect("state json");
        let json = serde_json::json!({ "kind": "ok", "state": state }).to_string();
        match serde_json::from_str::<IpcResponse>(&json).expect("parse") {
            IpcResponse::Ok {
                queue_revision,
                queue_unchanged,
                ..
            } => {
                assert_eq!(queue_revision, None);
                assert!(!queue_unchanged);
            }
            other => panic!("expected ok, got {other:?}"),
        }
    }

    #[test]
    fn old_request_without_queue_revision_parses() {
        let request: IpcRequest =
            serde_json::from_str(r#"{"kind":"state","token":"t"}"#).expect("parse");
        assert!(matches!(
            request,
            IpcRequest::State {
                queue_revision: None,
                ..
            }
        ));
    }

    #[test]
    #[ignore]
    fn perf_ipc_state_2000_queue() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let _server = IpcServer::start(player, &path).expect("start ipc");
        let client = IpcClient::connect(&path, ClientRole::Agent).expect("connect");
        let items: Vec<crate::QueueItem> = (0..2000)
            .map(|i| crate::QueueItem::File {
                path: PathBuf::from(format!("/music/{i}.flac")),
            })
            .collect();
        client
            .send_blocking(Command::QueueAdd(items))
            .expect("queue add");
        assert_eq!(client.state().expect("state").queue.len(), 2000);

        const CALLS: u32 = 100;
        let start = Instant::now();
        for _ in 0..CALLS {
            std::hint::black_box(client.state().expect("state"));
        }
        let mean_us = start.elapsed().as_secs_f64() * 1e6 / f64::from(CALLS);
        println!("PERF perf_ipc_state_2000_queue: {mean_us:.1} µs");
    }

    #[test]
    fn recent_outcomes_keep_the_last_request_per_client_and_cap_the_clients() {
        let mut recent: RecentOutcomes<()> = RecentOutcomes::default();
        let id = |client, seq| RequestId { client, seq };

        recent.record(id(1, 1), Ok(()));
        recent.record(id(1, 2), Err("queue index out of range".into()));
        assert_eq!(recent.get(id(1, 1)), None, "only the last request is kept");
        assert_eq!(
            recent.get(id(1, 2)),
            Some(Err("queue index out of range".into()))
        );

        for client in 2..=RECENT_CLIENTS as u64 + 1 {
            recent.record(id(client, 1), Ok(()));
        }
        assert_eq!(recent.get(id(1, 2)), None, "the oldest client is dropped");
        assert_eq!(recent.get(id(2, 1)), Some(Ok(())));
        assert_eq!(recent.entries.len(), RECENT_CLIENTS);
    }

    fn queue_add(token: &str, id: RequestId) -> IpcRequest {
        IpcRequest::Command {
            token: token.to_string(),
            command: Command::QueueAdd(vec![crate::QueueItem::File {
                path: PathBuf::from("/nowhere/a.flac"),
            }]),
            id: Some(id),
        }
    }

    #[test]
    fn a_resent_command_is_answered_without_applying_it_again() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let _server = IpcServer::start(player.clone(), &path).expect("start ipc");
        let client = IpcClient::connect(&path, ClientRole::Agent).expect("connect");
        let token = load_advertise(&path).expect("advertise").token;
        let id = RequestId { client: 7, seq: 1 };

        for _ in 0..2 {
            let reply = client.rpc_raw(queue_add(&token, id)).expect("rpc");
            assert!(matches!(reply, IpcResponse::Ok { .. }), "{reply:?}");
        }

        assert_eq!(player.state().queue.len(), 1);
    }

    #[test]
    fn a_new_request_id_is_applied() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let _server = IpcServer::start(player.clone(), &path).expect("start ipc");
        let client = IpcClient::connect(&path, ClientRole::Agent).expect("connect");
        let token = load_advertise(&path).expect("advertise").token;

        client
            .rpc_raw(queue_add(&token, RequestId { client: 7, seq: 1 }))
            .expect("first");
        client
            .rpc_raw(queue_add(&token, RequestId { client: 7, seq: 2 }))
            .expect("second");
        client
            .rpc_raw(queue_add(&token, RequestId { client: 8, seq: 1 }))
            .expect("other client");

        assert_eq!(player.state().queue.len(), 3);
    }

    /// A fake player: answers the hello, then hands back the requests it reads.
    fn accept_session(listener: &TcpListener) -> (TcpStream, BufReader<TcpStream>) {
        let (stream, _) = listener.accept().expect("accept");
        let mut writer = stream.try_clone().expect("clone");
        let mut reader = BufReader::new(stream);
        let _hello: IpcRequest = read_json_line(&mut reader).expect("hello");
        write_json_line(&mut writer, &fake_ok()).expect("hello reply");
        (writer, reader)
    }

    fn fake_ok() -> IpcResponse {
        IpcResponse::Ok {
            state: Box::default(),
            library: None,
            queue_revision: None,
            queue_unchanged: false,
        }
    }

    fn request_id(request: IpcRequest) -> Option<RequestId> {
        match request {
            IpcRequest::Command { id, .. } | IpcRequest::Library { id, .. } => id,
            other => panic!("expected a change request, got {other:?}"),
        }
    }

    #[test]
    fn a_resend_after_a_lost_reply_carries_the_same_id() {
        let (_dir, path) = advertise_path();
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let advertise = Advertise {
            port: listener.local_addr().expect("addr").port(),
            token: "t".into(),
            version: None,
        };
        save_advertise(&path, &advertise).expect("advertise");

        let fake = thread::spawn(move || {
            let mut ids = Vec::new();
            // First session: read the request, then drop the connection
            // without replying, as if the reply were lost.
            let (_writer, mut reader) = accept_session(&listener);
            ids.push(request_id(read_json_line(&mut reader).expect("request")));
            drop((_writer, reader));
            // Second session: answer the resend and one more request.
            let (mut writer, mut reader) = accept_session(&listener);
            for _ in 0..2 {
                ids.push(request_id(read_json_line(&mut reader).expect("request")));
                write_json_line(&mut writer, &fake_ok()).expect("reply");
            }
            ids
        });

        let client = IpcClient::connect(&path, ClientRole::Agent).expect("connect");
        client.send_blocking(Command::QueueClear).expect("resent");
        client.send_blocking(Command::QueueClear).expect("next");
        let ids = fake.join().expect("fake player");

        assert!(ids[0].is_some(), "commands carry a request id: {ids:?}");
        assert_eq!(ids[0], ids[1], "the resend reuses the id");
        assert_ne!(ids[1], ids[2], "the next request gets a new id");
    }

    #[test]
    fn missing_advertise_is_an_error() {
        let (_dir, path) = advertise_path();
        assert!(IpcClient::connect(&path, ClientRole::Agent).is_err());
        assert!(try_state(&path).is_err());
    }

    #[test]
    fn wrong_token_does_not_change_the_host() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let _server = IpcServer::start(player.clone(), &path).expect("start ipc");
        let client = IpcClient::connect(&path, ClientRole::Agent).expect("connect");
        {
            let token = String::from("nope");
            let err = client
                .rpc_raw(IpcRequest::Command {
                    token,
                    command: Command::SetVolume(0.2),
                    id: None,
                })
                .expect("rpc");
            match err {
                IpcResponse::Err { message, .. } => assert!(message.contains("token"), "{message}"),
                other => panic!("expected token error, got {other:?}"),
            }
        }
        assert!((player.state().volume - 1.0).abs() < 0.001);
    }

    #[test]
    fn ui_hello_blocks_stopped_idle() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let _server =
            IpcServer::start_with_idle(player, &path, Duration::from_millis(80)).expect("start");
        let _ui = IpcClient::connect(&path, ClientRole::Ui).expect("ui");
        thread::sleep(Duration::from_millis(200));
        IpcClient::connect(&path, ClientRole::Agent).expect("still up");
    }

    #[test]
    fn agent_only_does_not_block_stopped_idle() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let _server =
            IpcServer::start_with_idle(player, &path, Duration::from_millis(80)).expect("start");
        let _agent = IpcClient::connect(&path, ClientRole::Agent).expect("agent");
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(2) {
            if IpcClient::connect(&path, ClientRole::Agent).is_err() {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
        panic!("player should idle-exit with only an agent connected");
    }

    #[test]
    fn playing_does_not_idle_without_ui() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        {
            let arc = player.state_arc();
            let mut state = arc.write().unwrap();
            state.status = PlaybackStatus::Playing;
        }
        let _server =
            IpcServer::start_with_idle(player, &path, Duration::from_millis(80)).expect("start");
        thread::sleep(Duration::from_millis(200));
        IpcClient::connect(&path, ClientRole::Agent).expect("still up while playing");
    }

    #[test]
    fn shutdown_stops_the_server() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let _server = IpcServer::start(player, &path).expect("start");
        let client = IpcClient::connect(&path, ClientRole::Agent).expect("connect");
        client.shutdown().expect("shutdown");
        thread::sleep(Duration::from_millis(150));
        assert!(IpcClient::connect(&path, ClientRole::Agent).is_err());
    }

    fn session_path() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.toml");
        (dir, path)
    }

    #[test]
    fn host_writes_session_after_client_mutes() {
        let (_dir, path) = advertise_path();
        let (_session_dir, session) = session_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let _server = IpcServer::start_with_session(
            player,
            &path,
            Duration::ZERO,
            &session,
            Duration::from_millis(30),
        )
        .expect("start");
        let client = IpcClient::connect(&path, ClientRole::Agent).expect("connect");
        client.send_blocking(Command::SetMuted(true)).expect("mute");
        thread::sleep(Duration::from_millis(20));
        assert!(
            !session.is_file() || !crate::session::load(&session).expect("load").muted,
            "must not write before debounce"
        );
        let start = Instant::now();
        loop {
            if session.is_file() && crate::session::load(&session).expect("load").muted {
                break;
            }
            if start.elapsed() > Duration::from_secs(2) {
                panic!("session.toml should record mute after debounce");
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn state_after_host_exit_is_an_error_not_defaults() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let _server = IpcServer::start(player, &path).expect("start");
        let client = IpcClient::connect(&path, ClientRole::Agent).expect("connect");
        client.shutdown().expect("shutdown");
        thread::sleep(Duration::from_millis(50));
        let err = client
            .state()
            .expect_err("dead socket must not look like a Stopped player");
        let message = err.to_string();
        assert!(
            message.contains("ipc") || message.contains("player"),
            "{message}"
        );
    }

    #[test]
    fn client_follows_a_new_host_on_the_same_advertise() {
        let (_dir, path) = advertise_path();
        let (player_a, _thread_a) = spawn_player(AudioConfig::default());
        player_a
            .send_blocking(Command::SetVolume(0.2))
            .expect("vol a");
        let _server_a = IpcServer::start(player_a, &path).expect("start a");
        let client = IpcClient::connect(&path, ClientRole::Agent).expect("connect");
        client.shutdown().expect("stop a");
        thread::sleep(Duration::from_millis(50));

        let (player_b, _thread_b) = spawn_player(AudioConfig::default());
        player_b
            .send_blocking(Command::SetVolume(0.5))
            .expect("vol b");
        let _server_b = IpcServer::start(player_b, &path).expect("start b");
        let state = client.state().expect("reconnect to the new host");
        assert!((state.volume - 0.5).abs() < 0.001);
    }

    #[test]
    fn ensure_callback_starts_a_host_after_idle_exit() {
        let (_dir, path) = advertise_path();
        let (player_a, _thread_a) = spawn_player(AudioConfig::default());
        player_a
            .send_blocking(Command::SetVolume(0.2))
            .expect("vol a");
        let _server_a = IpcServer::start(player_a, &path).expect("start a");

        let holder: std::sync::Arc<Mutex<Option<IpcServer>>> =
            std::sync::Arc::new(Mutex::new(None));
        let (player_b, _thread_b) = spawn_player(AudioConfig::default());
        player_b
            .send_blocking(Command::SetVolume(0.7))
            .expect("vol b");
        let holder2 = holder.clone();
        let player_b2 = player_b.clone();
        let path2 = path.clone();
        let client = IpcClient::connect_with_ensure(&path, ClientRole::Agent, move || {
            let server = IpcServer::start(player_b2.clone(), &path2)
                .map_err(|e| ZniczError::Player(e.to_string()))?;
            *holder2
                .lock()
                .map_err(|_| ZniczError::Player("lock".into()))? = Some(server);
            Ok(())
        })
        .expect("connect");
        assert!((client.state().expect("state").volume - 0.2).abs() < 0.001);

        client.shutdown().expect("stop a");
        thread::sleep(Duration::from_millis(50));
        let state = client.state().expect("ensure started host b");
        assert!((state.volume - 0.7).abs() < 0.001);
    }

    use crate::library_host::{LibraryHost, LibraryOp, LibraryStatus, ScanProgress};

    #[derive(Default)]
    struct FakeHost {
        ops: Mutex<Vec<LibraryOp>>,
        busy: AtomicBool,
    }

    impl LibraryHost for FakeHost {
        fn apply(&self, op: LibraryOp) -> Result<()> {
            if op == LibraryOp::Prune {
                return Err(ZniczError::Library("refused".into()));
            }
            self.ops.lock().unwrap().push(op);
            Ok(())
        }
        fn status(&self) -> LibraryStatus {
            LibraryStatus {
                scans_finished: self.ops.lock().unwrap().len() as u64,
                scanning: self.busy.load(Ordering::SeqCst).then(ScanProgress::default),
                ..LibraryStatus::default()
            }
        }
    }

    #[test]
    fn library_ops_reach_the_host_and_status_comes_back() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let host = Arc::new(FakeHost::default());
        let _server = IpcServer::start_with_library(player, &path, Duration::ZERO, host.clone())
            .expect("start ipc");
        let client = IpcClient::connect(&path, ClientRole::Agent).expect("connect");

        client
            .apply(LibraryOp::AddFolder {
                path: PathBuf::from("/music"),
            })
            .expect("apply");
        assert_eq!(host.ops.lock().unwrap().len(), 1);
        assert_eq!(client.status().scans_finished, 1);

        let err = client.apply(LibraryOp::Prune).expect_err("host refused");
        assert_eq!(err.to_string(), "refused");
    }

    #[test]
    fn without_a_host_library_requests_fail() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let _server = IpcServer::start(player, &path).expect("start ipc");
        let client = IpcClient::connect(&path, ClientRole::Agent).expect("connect");
        let err = client.apply(LibraryOp::RescanAll).expect_err("no host");
        assert!(err.to_string().contains("no music library"), "{err}");
        assert_eq!(client.status(), LibraryStatus::default());
    }

    #[test]
    fn a_running_scan_holds_off_idle_exit() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let host = Arc::new(FakeHost::default());
        host.busy.store(true, Ordering::SeqCst);
        let _server =
            IpcServer::start_with_library(player, &path, Duration::from_millis(80), host.clone())
                .expect("start ipc");
        thread::sleep(Duration::from_millis(500));
        assert!(path.exists(), "must not idle-exit while scanning");
        host.busy.store(false, Ordering::SeqCst);
        let start = Instant::now();
        while path.exists() && start.elapsed() < Duration::from_secs(3) {
            thread::sleep(Duration::from_millis(50));
        }
        assert!(!path.exists(), "idles out once the scan is done");
    }

    /// Reports Soloist pairing while `pairing` is set, and playing while `playing` is.
    #[derive(Default)]
    struct BusySpotify {
        pairing: AtomicBool,
        playing: AtomicBool,
    }

    impl crate::spotify_host::SpotifyHost for BusySpotify {
        fn apply(&self, _op: SpotifyOp) -> Result<SpotifyReply> {
            Ok(SpotifyReply::Done)
        }

        fn state(&self) -> SpotifyState {
            let status = if self.pairing.load(Ordering::SeqCst) {
                SpotifyStatus::Pairing
            } else {
                SpotifyStatus::Ready
            };
            let playback =
                self.playing
                    .load(Ordering::SeqCst)
                    .then(|| crate::spotify_host::SpotifyPlayback {
                        is_playing: true,
                        ..Default::default()
                    });
            SpotifyState {
                status,
                playback,
                ..SpotifyState::default()
            }
        }
    }

    #[test]
    fn soloist_pairing_or_playing_holds_off_idle_exit() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let host = Arc::new(BusySpotify::default());
        host.pairing.store(true, Ordering::SeqCst);
        let _server =
            IpcServer::start_with_spotify(player, &path, Duration::from_millis(80), host.clone())
                .expect("start ipc");
        thread::sleep(Duration::from_millis(500));
        assert!(path.exists(), "must not idle-exit while pairing");
        host.playing.store(true, Ordering::SeqCst);
        host.pairing.store(false, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(500));
        assert!(path.exists(), "must not idle-exit while Soloist plays");
        host.playing.store(false, Ordering::SeqCst);
        let start = Instant::now();
        while path.exists() && start.elapsed() < Duration::from_secs(3) {
            thread::sleep(Duration::from_millis(50));
        }
        assert!(!path.exists(), "idles out once Soloist is quiet");
    }

    use crate::spotify_host::SpotifyStatus;

    /// Records the ops it is given; refuses `Pair`.
    #[derive(Default)]
    struct FakeSpotify {
        ops: Mutex<Vec<SpotifyOp>>,
    }

    impl crate::spotify_host::SpotifyHost for FakeSpotify {
        fn apply(&self, op: SpotifyOp) -> Result<SpotifyReply> {
            if op == SpotifyOp::Pair {
                return Err(ZniczError::Spotify {
                    kind: SpotifyErrorKind::Other,
                    message: "refused".into(),
                });
            }
            self.ops.lock().unwrap().push(op);
            Ok(SpotifyReply::Done)
        }

        fn state(&self) -> SpotifyState {
            SpotifyState {
                status: SpotifyStatus::Ready,
                ..SpotifyState::default()
            }
        }
    }

    /// Takes 300 ms per call and counts the calls.
    #[derive(Default)]
    struct SlowSpotify {
        calls: AtomicUsize,
    }

    impl crate::spotify_host::SpotifyHost for SlowSpotify {
        fn apply(&self, _op: SpotifyOp) -> Result<SpotifyReply> {
            thread::sleep(Duration::from_millis(300));
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(SpotifyReply::Done)
        }

        fn state(&self) -> SpotifyState {
            SpotifyState::default()
        }
    }

    fn spotify_pause(token: &str, id: Option<RequestId>) -> IpcRequest {
        IpcRequest::Spotify {
            token: token.to_string(),
            op: SpotifyOp::Pause,
            id,
        }
    }

    fn is_done(response: &IpcResponse) -> bool {
        matches!(
            response,
            IpcResponse::Spotify {
                reply: SpotifyReply::Done
            }
        )
    }

    #[test]
    fn a_resent_spotify_change_is_applied_once() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let host = Arc::new(FakeSpotify::default());
        let _server = IpcServer::start_with_spotify(player, &path, Duration::ZERO, host.clone())
            .expect("start ipc");
        let client = IpcClient::connect(&path, ClientRole::Agent).expect("connect");
        let token = load_advertise(&path).expect("advertise").token;
        let id = RequestId { client: 9, seq: 1 };

        for _ in 0..2 {
            let reply = client
                .rpc_raw(spotify_pause(&token, Some(id)))
                .expect("rpc");
            assert!(is_done(&reply), "{reply:?}");
        }

        assert_eq!(host.ops.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_spotify_request_without_an_id_always_runs() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let host = Arc::new(FakeSpotify::default());
        let _server = IpcServer::start_with_spotify(player, &path, Duration::ZERO, host.clone())
            .expect("start ipc");
        let client = IpcClient::connect(&path, ClientRole::Agent).expect("connect");
        let token = load_advertise(&path).expect("advertise").token;

        for _ in 0..2 {
            let reply = client.rpc_raw(spotify_pause(&token, None)).expect("rpc");
            assert!(is_done(&reply), "{reply:?}");
        }

        assert_eq!(host.ops.lock().unwrap().len(), 2);
    }

    #[test]
    fn a_resend_that_arrives_while_the_first_attempt_runs_waits_and_does_not_run_twice() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let host = Arc::new(SlowSpotify::default());
        let _server = IpcServer::start_with_spotify(player, &path, Duration::ZERO, host.clone())
            .expect("start ipc");
        let first = IpcClient::connect(&path, ClientRole::Agent).expect("connect");
        let second = IpcClient::connect(&path, ClientRole::Agent).expect("connect");
        let token = load_advertise(&path).expect("advertise").token;
        let id = RequestId { client: 7, seq: 1 };

        let first_token = token.clone();
        let running = thread::spawn(move || first.rpc_raw(spotify_pause(&first_token, Some(id))));
        // The first attempt is inside the 300 ms call by now.
        thread::sleep(Duration::from_millis(100));
        let reply = second
            .rpc_raw(spotify_pause(&token, Some(id)))
            .expect("rpc");

        assert!(is_done(&reply), "{reply:?}");
        let first_reply = running.join().expect("thread").expect("rpc");
        assert!(is_done(&first_reply), "{first_reply:?}");
        assert_eq!(host.calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn the_spotify_snapshot_comes_back_and_a_missing_host_is_an_error() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let host = Arc::new(FakeSpotify::default());
        let _server =
            IpcServer::start_with_spotify(player, &path, Duration::ZERO, host).expect("start ipc");
        let client = IpcClient::connect(&path, ClientRole::Agent).expect("connect");
        let token = load_advertise(&path).expect("advertise").token;
        match client.rpc_raw(IpcRequest::SpotifyStatus { token }) {
            Ok(IpcResponse::SpotifyStatus { state }) => {
                assert_eq!(state.status, SpotifyStatus::Ready);
            }
            other => panic!("{other:?}"),
        }

        let (_dir2, path2) = advertise_path();
        let (player2, _thread2) = spawn_player(AudioConfig::default());
        let _bare = IpcServer::start(player2, &path2).expect("start ipc");
        let bare = IpcClient::connect(&path2, ClientRole::Agent).expect("connect");
        let token2 = load_advertise(&path2).expect("advertise").token;
        for request in [
            spotify_pause(&token2, None),
            IpcRequest::SpotifyStatus {
                token: token2.clone(),
            },
        ] {
            match bare.rpc_raw(request) {
                Ok(IpcResponse::Err { message, .. }) => assert_eq!(message, NO_SPOTIFY),
                other => panic!("{other:?}"),
            }
        }
    }

    #[test]
    fn spotify_ops_reach_the_host_and_errors_come_back_as_text() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let host = Arc::new(FakeSpotify::default());
        let _server = IpcServer::start_with_spotify(player, &path, Duration::ZERO, host.clone())
            .expect("start ipc");
        let client = IpcClient::connect(&path, ClientRole::Agent).expect("connect");

        let reply =
            crate::spotify_host::SpotifyHost::apply(&client, SpotifyOp::Pause).expect("apply");
        assert_eq!(reply, SpotifyReply::Done);
        assert_eq!(host.ops.lock().unwrap().len(), 1);

        let err = crate::spotify_host::SpotifyHost::apply(&client, SpotifyOp::Pair)
            .expect_err("host refused");
        assert!(matches!(err, ZniczError::Spotify { .. }), "{err:?}");
        assert_eq!(err.to_string(), "refused");
    }

    /// Refuses every op as a stopped Soloist would, and counts the calls.
    #[derive(Default)]
    struct KindSpotify {
        calls: Mutex<usize>,
    }

    impl crate::spotify_host::SpotifyHost for KindSpotify {
        fn apply(&self, _op: SpotifyOp) -> Result<SpotifyReply> {
            *self.calls.lock().unwrap() += 1;
            Err(ZniczError::Spotify {
                kind: SpotifyErrorKind::NotReady,
                message: "Soloist is not ready".into(),
            })
        }

        fn state(&self) -> SpotifyState {
            SpotifyState::default()
        }
    }

    #[test]
    fn the_kind_survives_ipc_and_a_resend() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let host = Arc::new(KindSpotify::default());
        let _server = IpcServer::start_with_spotify(player, &path, Duration::ZERO, host.clone())
            .expect("start ipc");
        let client = IpcClient::connect(&path, ClientRole::Agent).expect("connect");
        let token = load_advertise(&path).expect("advertise").token;
        let id = RequestId { client: 9, seq: 1 };
        let request = || IpcRequest::Spotify {
            token: token.clone(),
            op: SpotifyOp::Pause,
            id: Some(id),
        };

        for _ in 0..2 {
            match client.rpc_raw(request()).expect("reply") {
                IpcResponse::Err {
                    message,
                    spotify_kind,
                } => {
                    assert_eq!(message, "Soloist is not ready");
                    assert_eq!(spotify_kind, Some(SpotifyErrorKind::NotReady));
                }
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(
            *host.calls.lock().unwrap(),
            1,
            "the resend is answered from memory"
        );
    }

    /// What an older client's `IpcResponse::Err` looked like: no `spotify_kind`.
    #[derive(Deserialize)]
    #[serde(tag = "kind", rename_all = "snake_case")]
    enum OldResponse {
        Err { message: String },
    }

    #[test]
    fn err_replies_stay_compatible_with_older_players_and_clients() {
        // A newer client reads an older player's reply: no kind.
        let old: IpcResponse = serde_json::from_str(r#"{"kind":"err","message":"boom"}"#).unwrap();
        assert!(matches!(
            old,
            IpcResponse::Err {
                spotify_kind: None,
                ..
            }
        ));

        // Without a kind nothing extra is written, so Command and Library
        // errors are byte-for-byte what they were.
        let plain = serde_json::to_string(&IpcResponse::Err {
            message: "boom".into(),
            spotify_kind: None,
        })
        .unwrap();
        assert_eq!(plain, r#"{"kind":"err","message":"boom"}"#);

        // An older client reads a newer player's Spotify error: the extra
        // field is ignored.
        let with_kind = serde_json::to_string(&IpcResponse::Err {
            message: "Soloist is not ready".into(),
            spotify_kind: Some(SpotifyErrorKind::NotReady),
        })
        .unwrap();
        assert!(
            with_kind.contains(r#""spotify_kind":"not_ready""#),
            "{with_kind}"
        );
        let OldResponse::Err { message } = serde_json::from_str(&with_kind).unwrap();
        assert_eq!(message, "Soloist is not ready");
    }

    #[test]
    fn the_client_reads_the_snapshot_and_reports_a_player_without_spotify() {
        let (_dir, path) = advertise_path();
        let (player, _thread) = spawn_player(AudioConfig::default());
        let host = Arc::new(FakeSpotify::default());
        let _server =
            IpcServer::start_with_spotify(player, &path, Duration::ZERO, host).expect("start ipc");
        let client = IpcClient::connect(&path, ClientRole::Agent).expect("connect");
        let state = crate::spotify_host::SpotifyHost::try_state(&client).expect("state");
        assert_eq!(state.status, SpotifyStatus::Ready);

        let (_dir2, path2) = advertise_path();
        let (player2, _thread2) = spawn_player(AudioConfig::default());
        let _bare = IpcServer::start(player2, &path2).expect("start ipc");
        let bare = IpcClient::connect(&path2, ClientRole::Agent).expect("connect");
        let err =
            crate::spotify_host::SpotifyHost::apply(&bare, SpotifyOp::Pause).expect_err("no host");
        assert_eq!(err.to_string(), NO_SPOTIFY);
        assert!(crate::spotify_host::SpotifyHost::try_state(&bare).is_err());
        // `state` never fails: it falls back to the default.
        assert_eq!(
            crate::spotify_host::SpotifyHost::state(&bare),
            SpotifyState::default()
        );
    }
}
