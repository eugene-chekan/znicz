//! The application: what is on screen, and what the keys do.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{BeginSynchronizedUpdate, EndSynchronizedUpdate};
use ratatui::layout::Rect;
use ratatui_image::picker::ProtocolType;
use znicz_core::{
    AudioDeviceInfo, AudioOutput, Command, FadeTimes, IpcClient, LibraryHost, LibraryOp,
    LibraryStatus, PlaybackStatus, PlayerEvent, PlayerHandle, PlayerOps, PlayerState, QueueItem,
    RepeatMode, SpotifyConfig, SpotifyHost, SpotifyState, list_saved, load_path, sanitize_stem,
    saved_path, skipped_notice, write_path,
};
use znicz_library::{Library, Track};
use znicz_spotify::browser::OpenBrowser;

use crate::config_file::{ConfigFile, ConfigProblem};
use crate::cover::CoverCache;
use crate::cursor::Cursor;
use crate::help_state::{HELP_PAGE, HelpState};
use crate::hit::HitMap;
use crate::keymap::{self, Action};
use crate::keys::{self, Context};
use crate::layout;
use crate::library_pane::{ColumnFocus, EffectiveLayout, Item, LibraryPane, Mode};
use crate::line_edit::LineEdit;
use crate::marks::Marks;
use crate::meta::{Entry, MetaCache};
use crate::settings::{Row, SettingsValues, Tab};
use crate::toast::Toasts;
use crate::tui_config::{CoverProtocol, TuiConfig};
use crate::views::queue;
use crate::views::sidebar::SidebarEntry;

mod marking;
mod page_filter;
pub(crate) use page_filter::underlying_in;
pub use page_filter::{FilterScope, PageFilter};
mod pages;
mod play;
mod playlist_picker;
mod playlist_view;
mod settings_ui;
mod sidebar_keys;
mod spotify_browse_ui;
mod spotify_mode;
mod spotify_ui;
use crate::spotify_browse::SpotifyBrowser;
use crate::spotify_worker::{SpotifyAsk, SpotifyWorker};
use crate::update::{Release, Updates};
use crate::views;
pub use pages::Page;
pub(crate) use spotify_ui::{LoginPanel, SpotifyConfirm, SpotifyPaste};

/// GitHub Windows runners expose WASAPI, but enumerating devices from tests
/// crashes the process. Production (no `CI`) still lists devices at start.
fn load_output_devices() -> Vec<AudioDeviceInfo> {
    if std::env::var_os("CI").is_some() {
        return Vec::new();
    }
    AudioOutput::list_devices().unwrap_or_default()
}

/// The picker for a configured cover protocol, and the protocol the terminal
/// query reported. The query runs only for auto, kitty and sixel, so the second
/// value is `None` otherwise. It is read before a forced protocol replaces it.
fn make_picker(protocol: CoverProtocol) -> (ratatui_image::picker::Picker, Option<ProtocolType>) {
    use ratatui_image::picker::Picker;
    use ratatui_image::picker::cap_parser::QueryStdioOptions;

    let (mut picker, queried) = match protocol {
        CoverProtocol::Halfblocks | CoverProtocol::Off => (Picker::halfblocks(), None),
        CoverProtocol::Auto | CoverProtocol::Kitty | CoverProtocol::Sixel => {
            // Also ask for the background colour so the cover slot can match it.
            let picker = Picker::from_query_stdio_with_options(QueryStdioOptions {
                terminal_background_color_osc: true,
                ..QueryStdioOptions::default()
            })
            .unwrap_or_else(|_| Picker::halfblocks());
            let queried = picker.protocol_type();
            (picker, Some(queried))
        }
    };
    match protocol {
        CoverProtocol::Kitty => picker.set_protocol_type(ProtocolType::Kitty),
        CoverProtocol::Sixel => picker.set_protocol_type(ProtocolType::Sixel),
        CoverProtocol::Halfblocks | CoverProtocol::Off => {
            picker.set_protocol_type(ProtocolType::Halfblocks)
        }
        CoverProtocol::Auto => {}
    }
    (picker, queried)
}

/// Longest wait between redraws while nothing happens. Fast enough for a
/// smooth seek bar, slow enough to stay near zero CPU.
const TICK_RATE: Duration = Duration::from_millis(200);

/// Seek step for arrows, and for Shift + arrows.
const SEEK_SMALL: i64 = 5;
const SEEK_LARGE: i64 = 30;
const VOLUME_STEP: f32 = 0.01;

/// Local tests and preview keep an in-process engine. Production talks to
/// `znicz player` over IPC.
pub enum Engine {
    Local(PlayerHandle),
    Remote(IpcClient),
}

impl Engine {
    pub fn send_blocking(&self, command: Command) -> znicz_core::Result<()> {
        PlayerOps::send_blocking(self, command)
    }

    pub fn state(&self) -> PlayerState {
        PlayerOps::state(self)
    }

    pub fn drain_events(&self) -> Vec<PlayerEvent> {
        PlayerOps::drain_events(self)
    }

    /// The player's version, when it advertises one (remote players only).
    pub fn player_version(&self) -> Option<String> {
        match self {
            Self::Local(_) => None,
            Self::Remote(player) => player.player_version(),
        }
    }

    /// Ask a remote player process to exit. The local engine has no process.
    pub fn shutdown_player(&self) -> znicz_core::Result<()> {
        match self {
            Self::Local(_) => Ok(()),
            Self::Remote(player) => player.shutdown(),
        }
    }
}

impl PlayerOps for Engine {
    fn send_blocking(&self, command: Command) -> znicz_core::Result<()> {
        match self {
            Self::Local(player) => player.send_blocking(command),
            Self::Remote(player) => player.send_blocking(command),
        }
    }

    fn state(&self) -> PlayerState {
        match self {
            Self::Local(player) => player.state(),
            Self::Remote(player) => player.state().unwrap_or_else(|e| {
                tracing::warn!("ipc state: {e}");
                PlayerState::default()
            }),
        }
    }

    fn drain_events(&self) -> Vec<PlayerEvent> {
        match self {
            Self::Local(player) => player.drain_events(),
            Self::Remote(_) => Vec::new(),
        }
    }
}

/// What fills the screen above the footer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum View {
    /// Library, queue drawer, transport.
    #[default]
    Browse,
    /// Full-screen now playing.
    Stage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// The main area: the library, or the open page.
    Library,
    Queue,
    /// The sidebar's entries, moved with `j`/`k`.
    Sidebar,
}

/// An action that takes a string from the app: the clipboard writer or the browser opener.
pub(crate) type TextAction = Box<dyn Fn(&str) -> std::io::Result<()> + Send>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modal {
    None,
    Help,
    /// Settings' Default output device chooser; row 0 is System default.
    DefaultDevice,
    /// Choose a saved playlist to append the selection to; see `playlist_picker`.
    PlaylistPicker,
    Update,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StationField {
    Name,
    Url,
    Art,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RadioPrompt {
    /// New station (`original` is None) or edit of that name.
    Form {
        name: LineEdit,
        url: LineEdit,
        art: LineEdit,
        field: StationField,
        original: Option<String>,
    },
    Copy(LineEdit),
}

impl RadioPrompt {
    fn new_station() -> Self {
        Self::Form {
            name: LineEdit::new(),
            url: LineEdit::new(),
            art: LineEdit::new(),
            field: StationField::Name,
            original: None,
        }
    }

    fn edit_station(station: &znicz_core::Station) -> Self {
        Self::Form {
            name: LineEdit::from_text(station.name.clone()),
            url: LineEdit::from_text(station.url.clone()),
            art: LineEdit::from_text(
                station
                    .art
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
            ),
            field: StationField::Name,
            original: Some(station.name.clone()),
        }
    }

    fn buffer_mut(&mut self) -> &mut LineEdit {
        match self {
            Self::Form {
                name,
                url,
                art,
                field,
                ..
            } => match field {
                StationField::Name => name,
                StationField::Url => url,
                StationField::Art => art,
            },
            Self::Copy(s) => s,
        }
    }

    fn cycle_field(&mut self, forward: bool) {
        if let Self::Form { field, .. } = self {
            *field = match (*field, forward) {
                (StationField::Name, true) => StationField::Url,
                (StationField::Url, true) => StationField::Art,
                (StationField::Art, true) => StationField::Name,
                (StationField::Name, false) => StationField::Art,
                (StationField::Url, false) => StationField::Name,
                (StationField::Art, false) => StationField::Url,
            };
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaylistPrompt {
    Save(LineEdit),
    Rename(LineEdit),
    Copy(LineEdit),
}

impl PlaylistPrompt {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Save(s) | Self::Rename(s) | Self::Copy(s) => s.as_str(),
        }
    }

    fn buffer_mut(&mut self) -> &mut LineEdit {
        match self {
            Self::Save(s) | Self::Rename(s) | Self::Copy(s) => s,
        }
    }
}

impl Modal {
    pub(crate) fn blocks_list_focus(self) -> bool {
        matches!(
            self,
            Self::Help | Self::DefaultDevice | Self::PlaylistPicker | Self::Update
        )
    }
}

/// How the TUI ended: quit, or start the (updated) binary again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunOutcome {
    Quit,
    /// Start the (updated) binary again; `resume` replays where the player was.
    Restart {
        resume: Option<Resume>,
    },
}

/// Where to pick playback up after a restart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resume {
    pub index: usize,
    pub seconds: u64,
}

/// Where the Update modal is in offering, installing, and restarting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UpdateStep {
    Offer,
    NotInstallable,
    Installing,
    Failed(String),
    Done,
    PlayerPlaying,
}

/// Whether restarting should ask about the player: it has a queue and is not stopped.
pub(crate) fn restart_asks_about_player(status: PlaybackStatus, queue_len: usize) -> bool {
    queue_len > 0 && status != PlaybackStatus::Stopped
}

pub struct App {
    pub player: Engine,
    pub focus: Focus,
    pub queue_open: bool,
    pub view: View,
    pub(crate) transport_marquee: crate::marquee::Marquee,
    pub(crate) stage_marquee: crate::marquee::Marquee,
    pub modal: Modal,
    /// The page open in the main area; `Library` when none is.
    pub page: Page,
    pub help: HelpState,
    pub list_width: u16,
    pub list_height: u16,
    /// The queue's stats, kept while the queue and the tags are unchanged.
    pub(crate) queue_stats: queue::StatsCache,
    /// The shape the last frame was drawn in; `None` before the first frame.
    pub(crate) frame_shape: Option<layout::FrameShape>,
    pub title_slot: usize,
    pub queue_h_offset: usize,
    pub queue_title_slot: usize,
    pub queue_cursor: Cursor,
    pub library: LibraryPane,
    /// Library tracks marked with `x`, keyed by path, in the order they were marked.
    pub(crate) library_marks: Marks<PathBuf>,
    /// Queue rows marked with `x`, keyed by queue index.
    pub(crate) queue_marks: Marks<usize>,
    /// The queue revision `queue_marks` were made at; a new revision clears them.
    pub(crate) queue_marks_revision: u64,
    pub hits: HitMap,
    /// The cover settings the Stage and the wide panel show while an overlay covers the
    /// cover: changes (Settings, a new stream cover) wait until it closes, because a
    /// cover drawn again would paint over the overlay.
    pub(crate) stage_frozen: Option<TuiConfig>,
    /// Whether the last frame drew a cover (Stage's, or the wide panel's), so a closing
    /// overlay knows an image needs a full repaint.
    pub(crate) cover_on_screen_last_frame: bool,
    pub devices: Vec<AudioDeviceInfo>,
    pub device_cursor: Cursor,
    pub playlists_dir: PathBuf,
    pub playlists: Vec<String>,
    pub playlist_cursor: Cursor,
    pub playlist_prompt: Option<PlaylistPrompt>,
    /// The open `L` picker, with the items it will append.
    pub(crate) playlist_picker: Option<playlist_picker::PlaylistPicker>,
    /// The playlist the last `L` added to; the next picker opens on it.
    pub(crate) last_playlist: Option<String>,
    /// The rows of the playlist `l` opened, while the Playlists page shows them.
    pub(crate) playlist_view: Option<playlist_view::PlaylistView>,
    /// `/` on a page: the typed text and the rows it keeps. Dropped when the list changes.
    pub page_filter: Option<PageFilter>,
    pub(crate) picker_list_state: ratatui::widgets::ListState,
    pub stations_path: PathBuf,
    pub stations: Vec<znicz_core::Station>,
    pub station_cursor: Cursor,
    pub message_cursor: Cursor,
    pub message_h_offset: usize,
    pub radio_prompt: Option<RadioPrompt>,
    pub meta: MetaCache,
    pub toasts: Toasts,
    pub tui: TuiConfig,
    /// The config file the settings write to; `None` when there is no file.
    pub config_file: Option<ConfigFile>,
    /// Why the config file was not used (it is broken or unreadable), reported at start.
    pub config_problem: Option<ConfigProblem>,
    /// The notice that a broken config file now parses was shown this run.
    pub(crate) config_fixed_told: bool,
    /// The Settings tab shown. Its rows are rebuilt when the page opens (folders come from the library status).
    pub settings_tab: Tab,
    pub(crate) settings_rows: Vec<Row>,
    /// Index into `settings_rows`.
    pub settings_cursor: usize,
    /// The sidebar entry the keyboard cursor is on while the sidebar has focus.
    pub(crate) sidebar_cursor: SidebarEntry,
    /// First row on screen in the Settings list, kept between frames.
    pub(crate) settings_scroll: usize,
    /// `[audio] bit_perfect`, as the config file has it.
    pub bit_perfect: bool,
    /// `[updates] check`, as the config file has it.
    pub check_for_updates: bool,
    /// `[audio] device`; `None` is the system default.
    pub default_device: Option<String>,
    /// `[audio.fade]`, as the config file has it.
    pub fades: FadeTimes,
    /// `[audio] bit_perfect` as the player started with it.
    pub(crate) bit_perfect_at_start: bool,
    /// The cover protocol as the TUI started with it.
    pub(crate) cover_protocol_at_start: CoverProtocol,
    /// The protocol the start-up terminal query picked; `None` when no query ran.
    pub(crate) queried_protocol: Option<ProtocolType>,
    /// The protocols the start-up terminal query reported; `None` when no query ran.
    pub(crate) protocol_support: Option<crate::settings::ProtocolSupport>,
    /// The "apply to this run only" toast has been shown.
    run_only_warned: bool,
    /// A folder removal waiting for Enter in Settings: the folder and its track count.
    pub(crate) settings_confirm: Option<(PathBuf, Option<usize>)>,
    /// A slider row's typed value, open in the Settings strip.
    pub(crate) settings_prompt: Option<settings_ui::SliderPrompt>,
    /// The folder prompt was opened from Settings, so closing it returns there.
    folder_prompt_from_settings: bool,
    /// `[spotify]` as the TUI has it. The player's copy is sent with `Configure`.
    pub(crate) spotify: SpotifyConfig,
    /// `[spotify] open_browser`; the TUI reads it, the player does not.
    pub(crate) open_browser: OpenBrowser,
    /// The status host: the main connection, which answers at once.
    pub(crate) spotify_main: Option<Arc<dyn SpotifyHost>>,
    /// The browse lane: a second connection, for Settings' slow calls and the
    /// browser's lists. Never on the UI thread.
    pub(crate) spotify_worker: Option<SpotifyWorker<SpotifyAsk>>,
    /// The transport lane: a third connection, so Pause is answered while a
    /// browse call is still blocked.
    pub(crate) spotify_transport: Option<SpotifyWorker<SpotifyAsk>>,
    /// The last status poll.
    pub(crate) spotify_state: SpotifyState,
    /// A device list has arrived for the current client ID. The list itself is `spotify_state.devices`.
    pub(crate) spotify_devices_known: bool,
    /// The player does not answer Spotify requests; polling has stopped.
    pub(crate) spotify_unavailable: Option<String>,
    /// When the status was last polled.
    pub(crate) spotify_polled_at: Option<Instant>,
    /// Spotify mode: `O` made the keys, the footer and the status poll Spotify's.
    pub(crate) spotify_mode: bool,
    /// The page open when the mode was entered: leaving the mode with `O` returns to it.
    pub(crate) spotify_return_page: Page,
    /// The percent `m` took the device to 0 from; `m` again restores it. None when nothing is muted.
    pub(crate) spotify_mute_restore: Option<u8>,
    /// Spotify's queue for the drawer: the playing track and the ones after it.
    pub(crate) spotify_queue: Option<(
        Option<znicz_core::SpotifyTrack>,
        Vec<znicz_core::SpotifyTrack>,
    )>,
    /// Why the last queue read failed, shown in the drawer in place of the rows.
    /// Cleared by the next successful read.
    pub(crate) spotify_queue_error: Option<String>,
    /// A `Queue` request is with the worker; its reply clears this.
    pub(crate) spotify_queue_requested: bool,
    /// When the last `Queue` request was sent, for the 3 s refresh while the drawer is open.
    pub(crate) spotify_queue_asked_at: Option<Instant>,
    /// The browser's levels, cursors and request ids. Reset when the mode ends.
    pub(crate) spotify_browser: SpotifyBrowser,
    /// The search prompt, while it is open.
    pub(crate) spotify_search: Option<LineEdit>,
    /// The login panel, while a login runs.
    pub(crate) spotify_login: Option<LoginPanel>,
    /// A question in the Settings strip that waits for Enter.
    pub(crate) spotify_confirm: Option<SpotifyConfirm>,
    /// The player refused the file's client ID as another one and keeps its
    /// own. Set by that refusal; cleared by any successful `Configure`.
    pub(crate) spotify_player_differs: bool,
    /// A `BeginLogin` is with the worker; its reply (or error) clears this.
    pub(crate) spotify_login_requested: bool,
    /// A `Devices` request is with the worker; its reply (or error) clears this.
    pub(crate) spotify_devices_requested: bool,
    /// The cursor of the Spotify Connect device list (`5` in Spotify mode).
    pub(crate) spotify_devices_cursor: Cursor,
    /// The first browser row on screen. Kept by the drawing, so the window scrolls with the cursor.
    pub(crate) spotify_row_offset: usize,
    /// The client ID when the pending `Devices` request was sent.
    pub(crate) spotify_devices_client_id: String,
    /// Writes the clipboard sequence to the terminal. Tests replace it.
    pub(crate) clipboard: TextAction,
    /// Opens the login page in a browser. Tests replace it.
    pub(crate) browser: TextAction,
    pub covers: CoverCache,
    pub picker: Option<ratatui_image::picker::Picker>,
    pub(crate) cover_image: Option<ratatui_image::protocol::StatefulProtocol>,
    pub(crate) cover_draw_key: Option<(String, u16, u16)>,
    /// The last stream cover shown and its stream URL, drawn while the next
    /// title's cover is still loading.
    pub(crate) last_stream_cover: Option<(String, crate::cover::CoverReady)>,
    pub(crate) playing: Option<crate::playing::PlayingRef>,
    pub(crate) library_list_state: ratatui::widgets::ListState,
    pub(crate) queue_list_state: ratatui::widgets::ListState,
    pub(crate) device_list_state: ratatui::widgets::ListState,
    pub(crate) playlist_list_state: ratatui::widgets::ListState,
    pub(crate) station_list_state: ratatui::widgets::ListState,
    pub(crate) messages_list_state: ratatui::widgets::ListState,
    /// Where library writes go: the player over IPC, or an in-process service in tests.
    pub library_host: Option<Arc<dyn LibraryHost>>,
    /// The writer's status as of the last frame.
    pub library_status: LibraryStatus,
    /// The folder prompt, while it is open.
    pub folder_prompt: Option<LineEdit>,
    /// The first-run prompt was dismissed; do not offer it again this session.
    pub(crate) first_run_dismissed: bool,
    /// `scans_finished` at the last poll, to notice finished jobs.
    scans_seen: Option<u64>,
    /// The least time between two status reads.
    pub library_poll_every: Duration,
    last_library_poll: Option<Instant>,
    pub should_quit: bool,
    /// Where the newer release comes from; `None` disables the check.
    pub updates: Option<Arc<dyn Updates>>,
    /// The newer release, once the check has found one.
    pub update: Option<Release>,
    /// The background check's answer, until it arrives.
    update_check: Option<std::sync::mpsc::Receiver<Option<Release>>>,
    /// The answer to `u` in Help when no update is known, until it arrives.
    manual_check: Option<std::sync::mpsc::Receiver<Result<Option<Release>, String>>>,
    /// The Update modal's current step.
    pub(crate) update_step: UpdateStep,
    /// How far the release notes are scrolled.
    pub(crate) update_scroll: usize,
    /// The install's result, until the install thread reports it.
    install_rx: Option<std::sync::mpsc::Receiver<Result<(), String>>>,
    /// How to update by hand when this copy cannot install; read once per opening.
    pub(crate) update_hint: String,
    /// How the TUI ends; `Restart` once an update asks for it.
    pub outcome: RunOutcome,
}

fn point_in(rect: Rect, column: u16, row: u16) -> bool {
    rect.contains(ratatui::layout::Position { x: column, y: row })
}

struct MouseCapture;

impl MouseCapture {
    fn enable() -> Self {
        let _ = crossterm::execute!(std::io::stdout(), EnableMouseCapture);
        Self
    }
}

impl Drop for MouseCapture {
    fn drop(&mut self) {
        let _ = crossterm::execute!(std::io::stdout(), DisableMouseCapture);
    }
}

impl App {
    /// The cover settings the Stage draws with: frozen while an overlay
    /// covers the cover, otherwise the current ones.
    pub(crate) fn shown_tui(&self) -> TuiConfig {
        self.stage_frozen.unwrap_or(self.tui)
    }

    /// Read the library writer's status: reload and report finished jobs, and
    /// offer the first-run prompt. Called once per frame.
    pub fn poll_library(&mut self) {
        let Some(host) = self.library_host.clone() else {
            return;
        };
        if self
            .last_library_poll
            .is_some_and(|at| at.elapsed() < self.library_poll_every)
        {
            return;
        }
        self.last_library_poll = Some(Instant::now());
        // An unreachable host is not a status: keep what we knew.
        let Ok(status) = host.try_status() else {
            return;
        };
        if self
            .scans_seen
            .is_some_and(|seen| seen != status.scans_finished)
        {
            if should_reload(&status, self.library.mode()) {
                self.library.reload_browse();
                self.playing = None;
            }
            if let Some(last) = &status.last {
                let home = dirs::home_dir();
                let (level, text) = crate::scan_status::finish_message(last, home.as_deref());
                match level {
                    crate::toast::Level::Error => self.toasts.error(text),
                    crate::toast::Level::Warn => self.toasts.warn(text),
                    crate::toast::Level::Success => self.toasts.success(text),
                    crate::toast::Level::Info => self.toasts.info(text),
                }
            }
        }
        self.scans_seen = Some(status.scans_finished);
        self.library_status = status;
        if self.settings_page_open() {
            self.refresh_settings_rows();
        }
        if self.wants_first_run_prompt() {
            self.open_folder_prompt();
        }
    }

    fn wants_first_run_prompt(&self) -> bool {
        self.view == View::Browse
            && !self.first_run_dismissed
            && self.folder_prompt.is_none()
            && self.modal == Modal::None
            && !self.settings_page_open()
            && self.playlist_prompt.is_none()
            && self.radio_prompt.is_none()
            && !self.library.is_typing()
            && !self.library_status.busy()
            && self.library.has_no_music()
    }

    fn open_folder_prompt(&mut self) {
        if self.library_host.is_none() {
            self.toasts.error("no music library configured");
            return;
        }
        self.folder_prompt = Some(LineEdit::from_text(default_folder_text()));
    }

    fn on_folder_key(&mut self, key: KeyEvent) {
        match keymap::action_for(self.context(), key) {
            Some(Action::Cancel) => {
                self.folder_prompt = None;
                self.first_run_dismissed = true;
                self.folder_prompt_closed();
            }
            Some(Action::Confirm) => self.submit_folder(),
            Some(Action::CompleteFolder) => self.complete_folder(),
            _ => {
                if let Some(edit) = self.folder_prompt.as_mut() {
                    edit.on_key(key);
                }
            }
        }
    }

    fn submit_folder(&mut self) {
        let Some(typed) = self
            .folder_prompt
            .as_ref()
            .map(|e| e.as_str().trim().to_string())
        else {
            return;
        };
        let home = dirs::home_dir().unwrap_or_default();
        let path = crate::folder_complete::expand(&typed, &home);
        if !path.is_dir() {
            self.toasts.error(format!("not a folder: {typed}"));
            return;
        }
        let Some(host) = self.library_host.clone() else {
            self.toasts.error("no music library configured");
            return;
        };
        match host.apply(LibraryOp::AddFolder { path }) {
            Ok(()) => {
                self.folder_prompt = None;
                self.first_run_dismissed = true;
                self.toasts.info(format!("scanning {typed}"));
                self.folder_prompt_closed();
            }
            Err(e) => self.toasts.error(e.to_string()),
        }
    }

    fn complete_folder(&mut self) {
        let Some(edit) = self.folder_prompt.as_mut() else {
            return;
        };
        let home = dirs::home_dir().unwrap_or_default();
        let done = crate::folder_complete::complete(edit.as_str(), &home);
        *edit = LineEdit::from_text(done.text);
        if done.matches.len() > 1 {
            let mut shown: Vec<&str> = done.matches.iter().take(5).map(String::as_str).collect();
            if done.matches.len() > 5 {
                shown.push("…");
            }
            self.toasts.info(shown.join(" · "));
        }
    }

    fn rescan_folders(&mut self) {
        let Some(host) = self.library_host.clone() else {
            self.toasts.error("no music library configured");
            return;
        };
        let count = self.library_status.folders.len();
        if count == 0 {
            self.toasts
                .info("no music folders yet — press F to add one");
            return;
        }
        match host.apply(LibraryOp::RescanAll) {
            Ok(()) => self.toasts.info(match count {
                1 => "rescanning 1 folder".to_string(),
                n => format!("rescanning {n} folders"),
            }),
            Err(e) => self.toasts.error(e.to_string()),
        }
    }

    /// Re-resolve what is playing when the current file changes.
    pub fn refresh_playing(&mut self, state: &PlayerState) {
        let info = state.current_track.as_ref();
        let path = info.and_then(|t| t.path.as_ref());
        if self.playing.as_ref().map(|p| &p.path) == path {
            return;
        }
        self.playing = info.and_then(|info| {
            let path = info.path.as_ref()?;
            self.library
                .locate(path)
                .map(|track| crate::playing::PlayingRef::from_track(&track))
                .or_else(|| crate::playing::PlayingRef::from_info(info))
        });
    }

    pub fn new(player: PlayerHandle) -> Self {
        Self::with_library(player, None)
    }

    pub fn with_library(player: PlayerHandle, library: Option<Library>) -> Self {
        Self::with_engine(Engine::Local(player), library)
    }

    pub fn with_remote(player: IpcClient, library: Option<Library>) -> Self {
        let host: Arc<dyn LibraryHost> = Arc::new(player.clone());
        let status: Arc<dyn SpotifyHost> = Arc::new(player.clone());
        let mut app = Self::with_engine(Engine::Remote(player), library);
        app.library_host = Some(host);
        app.spotify_main = Some(status);
        app
    }

    /// Start the browse lane's worker. Spotify requests that can be slow run
    /// there, never on the UI thread.
    pub fn with_spotify_worker(mut self, host: Arc<dyn SpotifyHost>) -> std::io::Result<Self> {
        self.spotify_worker = Some(SpotifyWorker::spawn(host)?);
        Ok(self)
    }

    /// Start the transport lane's worker, on its own connection.
    pub fn with_spotify_transport(mut self, host: Arc<dyn SpotifyHost>) -> std::io::Result<Self> {
        self.spotify_transport = Some(SpotifyWorker::spawn(host)?);
        Ok(self)
    }

    /// Check for a newer release when the TUI runs, and let the user update.
    pub fn with_updates(mut self, updates: Arc<dyn Updates>) -> Self {
        self.updates = Some(updates);
        self
    }

    /// The config file to show and edit in Settings.
    pub fn with_config_file(mut self, file: ConfigFile) -> Self {
        self.config_file = Some(file);
        self
    }

    /// Why the config file was not used; shown as an error toast when the TUI starts.
    pub fn with_config_problem(mut self, problem: ConfigProblem) -> Self {
        self.config_problem = Some(problem);
        self
    }

    /// The config values Settings shows that the TUI does not own.
    pub fn with_settings_values(mut self, values: SettingsValues) -> Self {
        self.bit_perfect = values.bit_perfect;
        self.bit_perfect_at_start = values.bit_perfect;
        self.check_for_updates = values.update_check;
        self.default_device = values.default_device;
        self.fades = values.fades;
        self.spotify = values.spotify;
        self.open_browser = values.open_browser;
        self
    }

    /// Tell the user the config file did not load; the app runs on the defaults.
    pub(crate) fn announce_config_problem(&mut self) {
        if let Some(problem) = &self.config_problem {
            self.toasts.error(problem.toast_text());
        }
    }

    fn with_engine(player: Engine, library: Option<Library>) -> Self {
        Self {
            player,
            focus: Focus::Library,
            queue_open: false,
            view: View::Browse,
            transport_marquee: Default::default(),
            stage_marquee: Default::default(),
            modal: Modal::None,
            page: Page::Library,
            help: HelpState::default(),
            list_width: 100,
            list_height: 0,
            queue_stats: Default::default(),
            frame_shape: None,
            title_slot: 0,
            queue_h_offset: 0,
            queue_title_slot: 0,
            queue_cursor: Cursor::new(),
            library: LibraryPane::new(library),
            library_marks: Marks::default(),
            queue_marks: Marks::default(),
            queue_marks_revision: 0,
            hits: HitMap::default(),
            stage_frozen: None,
            cover_on_screen_last_frame: false,
            devices: load_output_devices(),
            device_cursor: Cursor::new(),
            playlists_dir: znicz_library::default_playlists_dir()
                .unwrap_or_else(|| temp_fallback("znicz-playlists")),
            playlists: Vec::new(),
            playlist_cursor: Cursor::new(),
            playlist_prompt: None,
            playlist_picker: None,
            last_playlist: None,
            playlist_view: None,
            page_filter: None,
            picker_list_state: ratatui::widgets::ListState::default(),
            stations_path: znicz_library::default_stations_path()
                .unwrap_or_else(|| temp_fallback("znicz-stations.toml")),
            stations: Vec::new(),
            station_cursor: Cursor::new(),
            message_cursor: Cursor::new(),
            message_h_offset: 0,
            radio_prompt: None,
            meta: MetaCache::new(),
            toasts: Toasts::new(),
            tui: TuiConfig::default(),
            config_file: None,
            config_problem: None,
            config_fixed_told: false,
            settings_tab: Tab::Display,
            settings_rows: Vec::new(),
            settings_cursor: 0,
            sidebar_cursor: SidebarEntry::Library,
            settings_scroll: 0,
            bit_perfect: true,
            check_for_updates: true,
            default_device: None,
            fades: FadeTimes::default(),
            bit_perfect_at_start: true,
            cover_protocol_at_start: TuiConfig::default().cover_protocol,
            queried_protocol: None,
            protocol_support: None,
            run_only_warned: false,
            settings_confirm: None,
            settings_prompt: None,
            folder_prompt_from_settings: false,
            spotify: SpotifyConfig::default(),
            open_browser: OpenBrowser::default(),
            spotify_main: None,
            spotify_worker: None,
            spotify_transport: None,
            spotify_state: SpotifyState::default(),
            spotify_devices_known: false,
            spotify_unavailable: None,
            spotify_polled_at: None,
            spotify_mode: false,
            spotify_return_page: Page::Library,
            spotify_mute_restore: None,
            spotify_queue: None,
            spotify_queue_error: None,
            spotify_queue_requested: false,
            spotify_queue_asked_at: None,
            spotify_browser: SpotifyBrowser::new(),
            spotify_search: None,
            spotify_login: None,
            spotify_confirm: None,
            spotify_player_differs: false,
            spotify_login_requested: false,
            spotify_devices_requested: false,
            spotify_devices_cursor: Cursor::new(),
            spotify_row_offset: 0,
            spotify_devices_client_id: String::new(),
            clipboard: Box::new(crate::osc52::copy),
            browser: Box::new(znicz_spotify::browser::open),
            covers: CoverCache::new(),
            picker: Some(ratatui_image::picker::Picker::halfblocks()),
            cover_image: None,
            cover_draw_key: None,
            last_stream_cover: None,
            playing: None,
            library_list_state: ratatui::widgets::ListState::default(),
            queue_list_state: ratatui::widgets::ListState::default(),
            device_list_state: ratatui::widgets::ListState::default(),
            playlist_list_state: ratatui::widgets::ListState::default(),
            station_list_state: ratatui::widgets::ListState::default(),
            messages_list_state: ratatui::widgets::ListState::default(),
            library_host: None,
            library_status: LibraryStatus::default(),
            folder_prompt: None,
            first_run_dismissed: false,
            scans_seen: None,
            library_poll_every: Duration::from_millis(500),
            last_library_poll: None,
            should_quit: false,
            updates: None,
            update: None,
            update_check: None,
            manual_check: None,
            update_step: UpdateStep::Offer,
            update_scroll: 0,
            install_rx: None,
            update_hint: String::new(),
            outcome: RunOutcome::Quit,
        }
    }

    pub fn run(&mut self) -> color_eyre::Result<RunOutcome> {
        let mut terminal = ratatui::init();
        let _mouse = MouseCapture::enable();
        let (picker, queried) = make_picker(self.tui.cover_protocol);
        self.picker = Some(picker);
        self.queried_protocol = queried;
        self.protocol_support = queried.and(self.picker.as_ref()).map(|picker| {
            use ratatui_image::picker::Capability;
            let caps = picker.capabilities();
            crate::settings::ProtocolSupport {
                kitty: caps.contains(&Capability::Kitty),
                sixel: caps.contains(&Capability::Sixel),
            }
        });
        self.cover_protocol_at_start = self.tui.cover_protocol;
        tracing::info!(
            protocol = ?self.picker.as_ref().map(|p| p.protocol_type()),
            "cover renderer"
        );
        self.spawn_update_check();
        self.announce_config_problem();
        let result = self.run_loop(&mut terminal);
        ratatui::restore();
        result?;
        Ok(self.outcome.clone())
    }

    /// Ask for the newer release on a background thread; `poll_updates` reads it.
    fn spawn_update_check(&mut self) {
        let Some(updates) = self.updates.clone() else {
            return;
        };
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(updates.latest());
        });
        self.update_check = Some(rx);
    }

    /// Take the background check's answer when it has arrived.
    pub(crate) fn poll_updates(&mut self) {
        let Some(rx) = &self.update_check else {
            return;
        };
        match rx.try_recv() {
            Ok(Some(release)) => {
                self.update_check = None;
                self.on_update_found(release);
            }
            Ok(None) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.update_check = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
    }

    /// Remember a newer release, and announce it once per version.
    pub(crate) fn on_update_found(&mut self, release: Release) {
        let version = release.version.clone();
        self.update = Some(release);
        let Some(updates) = self.updates.clone() else {
            return;
        };
        if updates.notified().as_deref() != Some(version.as_str()) {
            self.toasts
                .info(format!("Znicz {version} is available · ? then u to update"));
            updates.set_notified(&version);
        }
    }

    /// Run the update check now, on this thread (tests).
    #[cfg(test)]
    pub(crate) fn check_updates_now(&mut self) {
        let Some(updates) = self.updates.clone() else {
            return;
        };
        if let Some(release) = updates.latest() {
            self.on_update_found(release);
        }
    }

    /// `u` in Help: open the known update, or else check for one right away.
    pub(crate) fn update_or_check(&mut self) {
        if self.update.is_some() {
            self.open_update();
            return;
        }
        let Some(updates) = self.updates.clone() else {
            self.toasts.warn("Updates are not available in this build");
            return;
        };
        if self.manual_check.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(updates.check_now());
        });
        self.manual_check = Some(rx);
        self.toasts.info("Checking for updates…");
    }

    /// Take the answer to `u` in Help when it has arrived.
    pub(crate) fn poll_manual_check(&mut self) {
        let Some(rx) = &self.manual_check else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.manual_check = None;
                self.toasts.error("Update check failed");
                return;
            }
        };
        self.manual_check = None;
        match result {
            Ok(Some(release)) => {
                let version = release.version.clone();
                if let Some(updates) = &self.updates {
                    updates.set_notified(&version);
                }
                self.update = Some(release);
                if matches!(self.modal, Modal::None | Modal::Help) {
                    self.open_update();
                } else {
                    self.toasts
                        .info(format!("Znicz {version} is available · ? then u to update"));
                }
            }
            Ok(None) => {
                self.toasts
                    .success(format!("Znicz {} is up to date", env!("CARGO_PKG_VERSION")));
            }
            Err(error) => {
                self.toasts.error(format!("Update check failed: {error}"));
            }
        }
    }

    /// Opened from Help with `u`. A running install, or a finished one, keeps its
    /// step: the modal may have been closed while it worked.
    pub(crate) fn open_update(&mut self) {
        let keeps_step = self.install_rx.is_some() || self.update_step == UpdateStep::Done;
        if !keeps_step {
            let installable = self.updates.as_ref().is_some_and(|u| u.can_install());
            self.update_step = if installable {
                UpdateStep::Offer
            } else {
                UpdateStep::NotInstallable
            };
        }
        self.update_hint = self.updates.as_ref().map(|u| u.hint()).unwrap_or_default();
        self.update_scroll = 0;
        self.modal = Modal::Update;
    }

    /// Take the install's result when the install thread has reported it.
    pub(crate) fn poll_install(&mut self) {
        let Some(rx) = &self.install_rx else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                Err("the install stopped unexpectedly".to_string())
            }
        };
        self.install_rx = None;
        // With the modal closed nothing on screen would show the result, so say it in a toast.
        let modal_open = self.modal == Modal::Update;
        self.update_step = match result {
            Ok(()) => {
                if !modal_open {
                    let version = self.update.as_ref().map_or("", |r| r.version.as_str());
                    self.toasts
                        .info(format!("Znicz {version} installed · ? then u to restart"));
                }
                UpdateStep::Done
            }
            Err(error) => {
                if !modal_open {
                    self.toasts.error(format!("Update failed: {error}"));
                }
                UpdateStep::Failed(error)
            }
        };
    }

    /// Install the offered release on a background thread.
    fn start_install(&mut self) {
        let (Some(updates), Some(release)) = (self.updates.clone(), self.update.clone()) else {
            self.close_modal();
            return;
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let version = release.version;
        std::thread::spawn(move || {
            let _ = tx.send(updates.install(&version));
        });
        self.install_rx = Some(rx);
        self.update_step = UpdateStep::Installing;
    }

    /// Leave the TUI so the caller restarts the binary.
    fn leave_for_restart(&mut self, resume: Option<Resume>, stop_player: bool) {
        if stop_player {
            if let Err(e) = self.player.shutdown_player() {
                tracing::warn!("player shutdown before restart: {e}");
            }
        }
        self.outcome = RunOutcome::Restart { resume };
        self.should_quit = true;
    }

    /// The page the keys and clicks reach. Stage covers the main area, so a page open
    /// under it is hidden and takes nothing until Stage closes. In Spotify mode the main
    /// area is Spotify's browser, which is `Library` here, except on the Devices page: that
    /// page shows Spotify Connect's devices (D35). Any other page is hidden under the mode.
    pub(crate) fn shown_page(&self) -> Page {
        if self.view == View::Stage {
            Page::Library
        } else if self.in_spotify_mode() {
            if self.page == Page::Devices {
                Page::Devices
            } else {
                Page::Library
            }
        } else {
            self.page
        }
    }

    /// A page takes the main area again (Stage or Spotify mode has closed): it takes the
    /// focus, and the queue and the narrow drawer close, as `open_page` leaves them.
    /// Settings' rows are rebuilt, since the library's folders may have changed while
    /// the page was covered (the poll only refreshes them while the page is shown).
    pub(crate) fn page_shown_again(&mut self) {
        if self.page != Page::Library && self.shown_page() == self.page {
            self.close_queue();
            self.mirror_wide_focus();
            if self.page == Page::Settings {
                self.refresh_settings_rows();
            }
        }
    }

    /// What is drawn over the view. In the wide shape the queue is a column (the panel, or
    /// Stage's right column) that covers nothing, so focusing it is not an overlay closing.
    pub(crate) fn overlays(&self) -> Overlays {
        Overlays {
            modal: self.modal != Modal::None,
            drawer: self.drawer_over_main(),
        }
    }

    fn run_loop(&mut self, terminal: &mut ratatui::DefaultTerminal) -> color_eyre::Result<()> {
        let mut repaint = false;
        loop {
            self.poll_player_events();
            self.poll_updates();
            self.poll_manual_check();
            self.poll_install();
            self.poll_spotify();
            self.request_more_rows();
            self.toasts.tick();

            let state = self.player.state();
            if repaint {
                repaint = false;
                // Clear and redraw as one update, so the terminal never shows
                // the blank screen in between (ignored where unsupported).
                execute!(terminal.backend_mut(), BeginSynchronizedUpdate)?;
                terminal.clear()?;
                let drawn = terminal
                    .draw(|frame| views::render(frame, self, &state))
                    .map(|_| ());
                execute!(terminal.backend_mut(), EndSynchronizedUpdate)?;
                drawn?;
            } else {
                terminal.draw(|frame| views::render(frame, self, &state))?;
            }

            // Wake up for input, or on the tick to move the seek bar along.
            if event::poll(TICK_RATE)? {
                let overlays_before = self.overlays();
                // Handle everything already queued before drawing again,
                // so held keys do not lag a frame behind.
                loop {
                    match event::read()? {
                        Event::Key(key) if key.kind == KeyEventKind::Press => self.on_key(key),
                        Event::Mouse(mouse) => self.on_mouse(mouse),
                        _ => {}
                    }
                    if !event::poll(Duration::ZERO)? {
                        break;
                    }
                }
                let overlays_after = self.overlays();
                if needs_full_redraw(
                    self.cover_on_screen_last_frame,
                    overlays_before,
                    overlays_after,
                ) {
                    if cover_needs_retransmit(self.picker.as_ref().map(|p| p.protocol_type())) {
                        self.cover_draw_key = None;
                    }
                    repaint = true;
                }
            }

            if self.should_quit {
                break;
            }
        }
        Ok(())
    }

    /// Turn player events into something the user can actually see.
    fn poll_player_events(&mut self) {
        for event in self.player.drain_events() {
            match event {
                PlayerEvent::Error(message) => {
                    tracing::error!("player error: {message}");
                    self.toasts.error(message);
                }
                PlayerEvent::TrackStarted(track) => {
                    // Seed the cache so the queue row is right immediately.
                    if let Some(path) = track.path.clone() {
                        self.meta.insert(
                            path,
                            Entry {
                                title: track.title.clone(),
                                artist: track.artist().map(str::to_string),
                                album: track.album().map(str::to_string),
                                duration: track.duration,
                            },
                        );
                    }
                }
                _ => {}
            }
        }
    }

    // --- mouse handling ---

    pub fn on_mouse(&mut self, mouse: MouseEvent) {
        // A click while the filter prompt is open keeps the typed filter, as Enter does, and
        // then acts on the click (ruling).
        if matches!(mouse.kind, MouseEventKind::Down(_))
            && self.page_filter.as_ref().is_some_and(|f| f.editing)
        {
            self.keep_page_filter();
        }
        self.handle_mouse(mouse);
        // Motion moves no list, so it cannot change what a filter keeps.
        if !matches!(mouse.kind, MouseEventKind::Moved | MouseEventKind::Drag(_)) {
            self.sync_page_filter();
        }
        self.drop_removal_outside_settings();
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) {
        self.library.set_preferred_layout(self.tui.library_layout);
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => self.on_left_click(mouse.column, mouse.row),
            MouseEventKind::ScrollUp => self.on_wheel(-1),
            MouseEventKind::ScrollDown => self.on_wheel(1),
            _ => {}
        }
    }

    fn on_wheel(&mut self, delta: isize) {
        if self.library.is_typing()
            || self.folder_prompt.is_some()
            || self.settings_prompt.is_some()
            || self.playlist_prompt.is_some()
            || self.radio_prompt.is_some()
        {
            return;
        }
        match self.modal {
            Modal::DefaultDevice => {
                let len = self.device_rows();
                self.device_cursor.step(delta, len);
            }
            Modal::PlaylistPicker => self.step_playlist_picker(delta),
            Modal::Help => self.help.scroll_by(delta),
            Modal::Update => {
                self.update_scroll = self.update_scroll.saturating_add_signed(delta);
            }
            // The open Spotify drawer is read-only: the wheel moves nothing.
            Modal::None if self.spotify_drawer_blocks_moves() => {}
            Modal::None if self.queue_takes_moves() => {
                let len = self.player.state().queue.len();
                self.queue_cursor.step(delta, len);
            }
            Modal::None if self.in_spotify_browser() => self.spotify_browser.step(delta),
            Modal::None if self.spotify_devices_page() => {
                let len = self.spotify_state.devices.len();
                self.spotify_devices_cursor.step(delta, len);
            }
            Modal::None if self.shown_page() == Page::Settings => self.settings_move(delta),
            Modal::None if self.shown_page() == Page::Radio => {
                self.station_cursor.step(delta, self.station_rows());
            }
            Modal::None if self.shown_page() == Page::Playlists => {
                let len = self.playlists_rows();
                self.playlists_cursor_mut().step(delta, len);
            }
            Modal::None if self.shown_page() == Page::Devices => {
                let len = self.device_rows();
                self.device_cursor.step(delta, len);
            }
            Modal::None if self.shown_page() == Page::Messages => {
                self.message_cursor.step(delta, self.message_rows());
                self.message_h_offset = 0;
            }
            // A page has no list under the wheel but its own; the library stays put.
            Modal::None if self.shown_page() != Page::Library => {}
            Modal::None => match self.focus {
                Focus::Library if self.view == View::Browse => {
                    self.library.step(delta, self.library_strip())
                }
                Focus::Library | Focus::Sidebar | Focus::Queue => {}
            },
        }
    }

    fn on_left_click(&mut self, column: u16, row: u16) {
        if self.modal == Modal::Help
            && let Some(&(_, tab)) = self
                .hits
                .help_tabs
                .iter()
                .find(|(rect, _)| point_in(*rect, column, row))
        {
            self.help.tab = tab;
            self.help.scroll = 0;
            return;
        }
        if let Some(hit) = self
            .hits
            .footer_hints
            .iter()
            .find(|h| point_in(h.rect, column, row))
        {
            let key = hit.key;
            self.on_key(key);
            return;
        }
        if self.folder_prompt.is_some() {
            return;
        }
        // A slider prompt takes no clicks but its own X (which cancels only the prompt)
        // and the sidebar's rows.
        // The sidebar still opens its entries, which drop the typed value.
        if self.settings_prompt.is_some() {
            if self.hits.close.is_some_and(|r| point_in(r, column, row)) {
                self.settings_prompt = None;
                return;
            }
            if self.sidebar_entry_at(column, row).is_none() {
                return;
            }
        }
        if self.library.is_typing() {
            let on_prompt = self
                .hits
                .search_prompt
                .is_some_and(|r| point_in(r, column, row));
            if !on_prompt {
                self.library.cancel_search();
                self.toasts.info("search cancelled");
            }
            return;
        }
        if self.hits.close.is_some_and(|r| point_in(r, column, row)) {
            // An install cannot be abandoned half-way; its close waits for the result.
            if self.modal == Modal::Update && self.update_step == UpdateStep::Installing {
                return;
            }
            if self.modal != Modal::None {
                self.close_modal();
            } else if self.playlist_prompt.is_some() {
                // The prompt's own close control cancels it; the page stays open.
                self.playlist_prompt = None;
            } else if self.radio_prompt.is_some() {
                self.radio_prompt = None;
            } else if self.spotify_login.is_some() {
                // The panel's X cancels the login; the page stays open.
                self.close_login_panel();
            } else if self.settings_confirm.is_some() {
                self.settings_confirm = None;
            } else if self.spotify_confirm.is_some() {
                self.spotify_confirm = None;
            } else if self.queue_open {
                self.close_queue();
            }
            return;
        }
        if self.playlist_prompt.is_some() || self.radio_prompt.is_some() {
            let inside = self.hits.overlay.is_some_and(|r| point_in(r, column, row));
            if !inside {
                self.playlist_prompt = None;
                self.radio_prompt = None;
            }
            return;
        }
        // A Settings question is a popup over its page: a click in its box takes
        // nothing, so the rows under it keep their cursor and the question stays. Its X
        // cancels it (above).
        if (self.settings_confirm.is_some() || self.spotify_confirm.is_some())
            && self.hits.overlay.is_some_and(|r| point_in(r, column, row))
        {
            return;
        }
        // The sidebar opens its entries even with a popup up, unless the popup covers
        // the click. An install cannot be left half-way.
        let installing = self.modal == Modal::Update && self.update_step == UpdateStep::Installing;
        let over_popup = self.modal != Modal::None
            && self.hits.overlay.is_some_and(|r| point_in(r, column, row));
        if !installing
            && !over_popup
            && let Some(entry) = self.sidebar_entry_at(column, row)
        {
            // A click opens the entry and moves focus to the main area (the sidebar gives it up).
            self.open_sidebar_entry(entry);
            self.focus_main();
            return;
        }
        // A click in the sidebar's column, or on the overlay, that opens no entry does nothing.
        if !installing
            && !over_popup
            && self
                .hits
                .sidebar_area
                .is_some_and(|r| point_in(r, column, row))
        {
            return;
        }
        if self.modal != Modal::None {
            self.on_overlay_click(column, row);
            return;
        }
        // A click on the main area takes the focus back from a focused sidebar, which hides
        // a focused overlay (D11). A sheet drawer covers main, so the queue it shows takes
        // the focus instead: focus never lands on a main area the user cannot see (D25).
        if self.focus == Focus::Sidebar {
            self.focus = if self.sheet_covers_main() {
                Focus::Queue
            } else {
                Focus::Library
            };
        }

        // A page takes the clicks in the main area: its rows. The queue is reachable from
        // every page, and a narrow drawer draws over the page's rows, so a click on the
        // drawer's rows is the queue's, and a click on its blank part does nothing.
        if self.shown_page() != Page::Library && !self.in_spotify_mode() {
            let on_queue_row = self
                .hits
                .queue
                .and_then(|hit| hit.row_at(column, row))
                .is_some();
            if !on_queue_row {
                // The whole drawer, its border and blank rows included, is the queue's.
                let in_drawer = self
                    .hits
                    .drawer
                    .is_some_and(|rect| point_in(rect, column, row));
                if !in_drawer
                    && let Some(index) = self.hits.page_list.and_then(|hit| hit.row_at(column, row))
                {
                    self.focus = Focus::Library;
                    self.on_page_row_click(index);
                }
                return;
            }
        }

        // The Connect devices page's rows select and take focus, as the browser's do.
        if self.spotify_devices_page()
            && self.modal == Modal::None
            && !self.drawer_over_main()
            && let Some(index) = self.hits.page_list.and_then(|hit| hit.row_at(column, row))
        {
            let len = self.spotify_state.devices.len();
            self.spotify_devices_cursor.set(index, len);
            self.focus = Focus::Library;
            return;
        }

        // The browser's rows select and take focus, as a library click does; Enter or
        // `l` plays or opens. The wide panel's queue does not block them.
        if self.spotify_browser_clickable() && self.spotify_row_clicked(column, row) {
            self.focus = Focus::Library;
            self.mirror_wide_focus();
            return;
        }

        // The queue's rows: the drawer's, or the panel's in the wide shape.
        if let Some(hit) = self.hits.queue
            && let Some(index) = hit.row_at(column, row)
        {
            let len = self.player.state().queue.len();
            self.queue_cursor.set(index, len);
            self.focus = Focus::Queue;
            self.queue_open = true;
            return;
        }

        if self.drawer_over_main() {
            let list = Rect::new(0, 0, self.list_width, self.list_height);
            if matches!(layout::drawer(list, true), layout::Drawer::Overlay(_)) {
                self.library_click_at(column, row);
            }
            return;
        }

        if self
            .hits
            .queue_toggle
            .is_some_and(|r| point_in(r, column, row))
        {
            self.open_queue();
            return;
        }

        self.library_click_at(column, row);
        self.mirror_wide_focus();
    }

    /// A digit opens its sidebar entry and gives the main area focus. A digit never
    /// closes: the page already shown, with nothing over it, is kept as it is (D9).
    /// Stage, Spotify mode and a popup do not count as shown, so the digit opens over them.
    fn open_digit(&mut self, entry: SidebarEntry) {
        let shown = self.view == View::Browse
            && self.modal == Modal::None
            && !self.in_spotify_mode()
            && views::sidebar::current_entry(self) == entry;
        if !shown {
            self.open_sidebar_entry(entry);
        }
        self.focus_main();
    }

    /// Opens a sidebar entry from a click. Every entry replaces any popup that is open.
    pub(crate) fn open_sidebar_entry(&mut self, entry: SidebarEntry) {
        match entry {
            SidebarEntry::Library => self.open_page(Page::Library),
            SidebarEntry::Spotify => {
                // Spotify mode covers the page without closing it, so the page is back
                // when the mode is left. The entry returns to the browser; the mode stays (D35).
                self.close_popups();
                self.drop_settings_prompts();
                if self.in_spotify_mode() {
                    self.close_page();
                } else if views::sidebar::spotify_logged_in(self) {
                    self.toggle_spotify_mode();
                } else {
                    self.settings_tab = Tab::Spotify;
                    self.open_page(Page::Settings);
                }
            }
            SidebarEntry::Playlists => self.open_page(Page::Playlists),
            SidebarEntry::Radio => self.open_page(Page::Radio),
            // In Spotify mode the Devices page lists Spotify Connect's devices, and the mode stays (D35).
            SidebarEntry::Devices if self.in_spotify_mode() => {
                self.close_popups();
                self.drop_settings_prompts();
                self.close_queue();
                self.view = View::Browse;
                self.page = Page::Devices;
                self.show_connect_devices();
            }
            SidebarEntry::Devices => self.open_page(Page::Devices),
            SidebarEntry::Messages => self.open_page(Page::Messages),
            SidebarEntry::Settings => self.open_page(Page::Settings),
            SidebarEntry::Section(tab) => {
                self.close_popups();
                self.open_section(tab);
            }
        }
    }

    /// The sidebar row drawn under the point, if any.
    pub(crate) fn sidebar_entry_at(&self, column: u16, row: u16) -> Option<SidebarEntry> {
        self.hits
            .sidebar
            .iter()
            .find(|(rect, _)| point_in(*rect, column, row))
            .map(|(_, entry)| *entry)
    }

    fn library_click_at(&mut self, column: u16, row: u16) -> bool {
        let strip = self.library_strip();
        for (col, hit) in [
            (ColumnFocus::Artists, self.hits.library_artists),
            (ColumnFocus::Albums, self.hits.library_albums),
            (ColumnFocus::Tracks, self.hits.library_tracks),
        ] {
            if let Some(hit) = hit {
                if let Some(index) = hit.row_at(column, row) {
                    self.library.set_column_index(col, index);
                    self.focus = Focus::Library;
                    return true;
                }
            }
        }
        if let Some(hit) = self.hits.library {
            if let Some(index) = hit.row_at(column, row) {
                self.library.set_index(index, strip);
                self.focus = Focus::Library;
                return true;
            }
        }
        false
    }

    fn on_overlay_click(&mut self, column: u16, row: u16) {
        if let Some(hit) = self.hits.overlay_list {
            if let Some(index) = hit.row_at(column, row) {
                match self.modal {
                    Modal::DefaultDevice => {
                        let len = self.device_rows();
                        self.device_cursor.set(index, len);
                    }
                    Modal::PlaylistPicker => self.set_playlist_picker_cursor(index),
                    _ => {}
                }
            }
        }
    }

    // --- key handling ---

    /// Handle one keypress.
    ///
    /// Public so the bindings can be driven from tests without a real terminal.
    pub fn on_key(&mut self, key: KeyEvent) {
        self.drop_stale_queue_marks();
        self.handle_key(key);
        self.sync_page_filter();
        self.drop_removal_outside_settings();
    }

    fn handle_key(&mut self, key: KeyEvent) {
        self.library.set_preferred_layout(self.tui.library_layout);
        if self.modal == Modal::Help {
            self.on_help_key(key);
            return;
        }
        if self.modal == Modal::Update {
            self.on_update_key(key);
            return;
        }
        if self.modal == Modal::PlaylistPicker {
            self.on_playlist_picker_key(key);
            return;
        }

        // Search, playlist save, and radio prompts are plain text. They must run
        // before global keys, or `s` (stop) turns "To Listen" into "To Liten".
        if self.library.is_typing() {
            self.on_search_key(key);
            return;
        }

        if self.folder_prompt.is_some() {
            self.on_folder_key(key);
            return;
        }

        if self.playlist_prompt.is_some() {
            self.on_playlist_input_key(key);
            return;
        }

        if self.radio_prompt.is_some() {
            self.on_radio_input_key(key);
            return;
        }

        // A page's `/` prompt is typed text too: every key goes to it.
        if self.page_filter_takes_keys() {
            self.on_page_filter_key(key);
            return;
        }

        // The Spotify search prompt is typed text too: it takes every key.
        if self.in_spotify_mode() && self.spotify_search.is_some() {
            self.on_spotify_search_key(key);
            return;
        }

        if key.modifiers.contains(KeyModifiers::CONTROL) {
            self.on_control_key(key);
            return;
        }

        // Esc goes to `on_esc` wherever the table takes it; `on_esc` picks the effect.
        if key.code == KeyCode::Esc && keymap::action_for(self.context(), key).is_some() {
            self.on_esc();
            return;
        }

        // The sidebar takes its keys (`j`, `k`, Enter, `l`, Esc) before any page or
        // Spotify key. The keys it does not take fall through to the global map.
        if self.focus == Focus::Sidebar && self.modal == Modal::None && self.on_sidebar_key(key) {
            return;
        }

        // In Spotify mode's browser the browser takes its keys. Of the rest, only
        // the global keys (`q`, `7`, `2`, ...) keep their meaning; Znicz's playback
        // and library keys stay out until the transport keys take their Spotify meanings.
        if self.in_spotify_browser()
            && self.focus == Focus::Library
            && self.spotify_browser_key(key)
        {
            return;
        }
        // The Connect devices page owns its keys in Spotify mode: its rows move and
        // transfer; the keys that are not its own are swallowed below.
        if self.spotify_devices_page()
            && self.modal == Modal::None
            && self.focus == Focus::Library
            && self.on_spotify_devices_key(key)
        {
            return;
        }
        // Spotify's transport keys take Space, the arrows, `m` and the rest before the
        // Znicz keys see them, in the browser and in the Stage alike.
        if self.in_spotify_mode()
            && self.modal == Modal::None
            && let Some(action) = self.spotify_action(key)
            && self.spotify_transport_key(action)
        {
            return;
        }
        // In Spotify mode, with or without the browser, no other key reaches the
        // Znicz queue or engine: the Spotify queue drawer is read-only.
        if self.in_spotify_mode()
            && self.modal == Modal::None
            && !crate::spotify_mode::keeps_global(key)
        {
            return;
        }

        // `/` filters the rows of the open page; the page's own keys then work on the kept rows.
        if self.modal == Modal::None
            && self.focus == Focus::Library
            && keymap::action_for(self.context(), key) == Some(Action::PageFilter)
        {
            self.open_page_filter();
            return;
        }

        if self.settings_page_open() && self.focus == Focus::Library && self.on_settings_key(key) {
            return;
        }

        // The Playlists page takes its own keys before the global map, so `n` and `e`
        // keep their playback meanings there.
        if self.modal == Modal::None
            && self.shown_page() == Page::Playlists
            && self.focus == Focus::Library
            && self.on_playlists_key(key)
        {
            return;
        }
        if self.modal == Modal::None
            && self.shown_page() == Page::Radio
            && self.focus == Focus::Library
            && self.on_radio_key(key)
        {
            return;
        }

        // The pages in the main area take their own keys: Messages' `C`, Devices' Enter.
        if self.modal == Modal::None
            && self.shown_page() == Page::Messages
            && self.on_messages_key(key)
        {
            return;
        }
        if self.modal == Modal::None
            && self.shown_page() == Page::Devices
            && self.focus == Focus::Library
            && self.on_devices_key(key)
        {
            return;
        }

        if self.on_marking_key(key) || self.on_add_to_playlist_key(key) {
            return;
        }

        if self.on_global_key(key) {
            return;
        }

        if self.modal == Modal::DefaultDevice {
            self.on_default_device_key(key);
            return;
        }

        // Settings and the other pages have no library keys: the library's keys stay out
        // while the main area shows a page. The queue's keys work from any page.
        if self.focus == Focus::Library && self.settings_page_open() {
            return;
        }
        if self.focus == Focus::Library && self.shown_page() != Page::Library {
            return;
        }

        if self.view == View::Stage && self.focus == Focus::Library {
            return;
        }

        match self.focus {
            Focus::Queue => self.on_queue_key(key),
            Focus::Library => self.on_library_key(key),
            Focus::Sidebar => {}
        }
    }

    fn toggle_stage(&mut self) {
        self.view = match self.view {
            View::Browse => View::Stage,
            View::Stage => View::Browse,
        };
        // Stage has no sidebar to keep focus on.
        if self.view == View::Stage && self.focus == Focus::Sidebar {
            self.focus = Focus::Library;
        }
        self.stage_marquee = Default::default();
        self.transport_marquee = Default::default();
        self.page_shown_again();
    }

    fn on_esc(&mut self) {
        // Esc on the sidebar gives focus back to the main area.
        if self.focus == Focus::Sidebar {
            self.focus_main();
            return;
        }
        // Esc on the Connect devices page goes back to the Spotify browser, the mode kept (D35).
        if self.spotify_devices_page() && self.focus == Focus::Library {
            self.close_page();
            return;
        }
        // The login panel's Esc: a paste prompt closes back to the panel,
        // otherwise the login is cancelled. Settings stays open.
        if self.settings_page_open() && self.spotify_login.is_some() {
            self.esc_spotify_panel();
            return;
        }
        // In Spotify mode's browser, Esc closes the search prompt, then the queue
        // drawer, else goes back one level. At the top level it does nothing.
        if self.spotify_mode && self.modal == Modal::None && self.view == View::Browse {
            if self.spotify_search.is_some() {
                self.spotify_search = None;
            } else if self.queue_open {
                self.close_queue();
            } else {
                self.spotify_browser.back();
            }
            return;
        }
        // A kept filter goes first: Esc clears it, and the next Esc does what it does today.
        // A Settings question or value prompt over the page is cancelled first, below.
        let settings_question = self.settings_page_open()
            && (self.settings_prompt.is_some()
                || self.settings_confirm.is_some()
                || self.spotify_confirm.is_some());
        if !settings_question && self.clear_kept_page_filter() {
            return;
        }
        // Esc first drops the focused list's marks; a second Esc goes back as before.
        if self.shown_page() == Page::Playlists
            && self.focus == Focus::Library
            && self.on_playlist_view_esc()
        {
            return;
        }
        if self.clear_marks_on_esc() {
            return;
        }
        // Esc cancels the typed value and leaves Settings open.
        if self.settings_page_open() && self.settings_prompt.is_some() {
            self.settings_prompt = None;
            return;
        }
        if self.settings_page_open() && self.settings_confirm.is_some() {
            self.settings_confirm = None;
            return;
        }
        if self.settings_page_open() && self.spotify_confirm.is_some() {
            self.spotify_confirm = None;
            return;
        }
        if matches!(self.modal, Modal::DefaultDevice | Modal::Update) {
            self.close_modal();
        } else if self.shown_page() != Page::Library && self.focus == Focus::Library {
            self.close_page();
        } else if self.queue_open && (self.focus == Focus::Queue || self.view == View::Stage) {
            self.close_queue();
        } else if self.view == View::Stage {
            self.view = View::Browse;
            self.page_shown_again();
        } else {
            self.library.back();
        }
    }

    /// Open help on whatever the user is looking at now.
    fn open_help(&mut self) {
        let return_to = self.modal;
        self.help = HelpState::open(self.context());
        self.help.return_to = return_to;
        self.modal = Modal::Help;
    }

    /// Shows the next or previous help tab, wrapping, and scrolls it to the top.
    fn move_help_tab(&mut self, step: isize) {
        let tabs = keys::HELP_TABS;
        let at = tabs.iter().position(|&t| t == self.help.tab).unwrap_or(0);
        let next = (at as isize + step).rem_euclid(tabs.len() as isize) as usize;
        self.help.tab = tabs[next];
        self.help.scroll = 0;
    }

    /// Keys while help is open: scroll, filter, close. Everything else is inert.
    fn on_help_key(&mut self, key: KeyEvent) {
        // Ctrl-c quits here even while the filter is typed; the filter's own
        // entries are only Enter and Esc.
        if keymap::action_for(Context::Help, key) == Some(Action::Quit) {
            self.should_quit = true;
            return;
        }
        if self.help.editing {
            match keymap::action_for(Context::HelpFilter, key) {
                Some(Action::ClearFilter) => {
                    self.help.query = LineEdit::new();
                    self.help.editing = false;
                    self.help.scroll = 0;
                }
                Some(Action::KeepFilter) => self.help.editing = false,
                _ => {
                    if self.help.query.on_key(key) {
                        self.help.scroll = 0;
                    }
                }
            }
            return;
        }

        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match keymap::action_for(Context::Help, key) {
                Some(Action::HalfPageDown) => self.help.scroll_by(HELP_PAGE),
                Some(Action::HalfPageUp) => self.help.scroll_by(-HELP_PAGE),
                _ => {}
            }
            return;
        }

        match keymap::action_for(Context::Help, key) {
            Some(Action::CloseHelp) => self.close_modal(),
            Some(Action::FilterHelp) => self.help.editing = true,
            Some(Action::HelpNextTab) => self.move_help_tab(1),
            Some(Action::HelpPreviousTab) => self.move_help_tab(-1),
            Some(Action::MoveDown) => self.help.scroll_by(1),
            Some(Action::MoveUp) => self.help.scroll_by(-1),
            Some(Action::PageDown) => self.help.scroll_by(HELP_PAGE),
            Some(Action::PageUp) => self.help.scroll_by(-HELP_PAGE),
            // Clamped to the last page when help is drawn.
            Some(Action::First) => self.help.scroll = 0,
            Some(Action::Last) => self.help.scroll = usize::MAX,
            Some(Action::CheckUpdates) => self.update_or_check(),
            _ => {}
        }
    }

    /// Keys while the Update modal is open. Each step decides what Enter and
    /// Esc do; the table says only which keys the modal takes.
    fn on_update_key(&mut self, key: KeyEvent) {
        let action = keymap::action_for(Context::Update, key);
        if action == Some(Action::Quit) {
            // Quitting mid-install could leave a half-written copy; the install ends on its own.
            if self.update_step != UpdateStep::Installing {
                self.should_quit = true;
            }
            return;
        }
        match self.update_step {
            UpdateStep::Installing => {}
            UpdateStep::Done => match action {
                Some(Action::Confirm) => {
                    let state = self.player.state();
                    if restart_asks_about_player(state.status, state.queue.len()) {
                        self.update_step = UpdateStep::PlayerPlaying;
                    } else {
                        self.leave_for_restart(None, true);
                    }
                }
                // Only Esc closes here: `q` is inert in this step.
                Some(Action::Close) if key.code == KeyCode::Esc => {
                    self.update = None;
                    self.close_modal();
                }
                _ => {}
            },
            UpdateStep::PlayerPlaying => match action {
                Some(Action::Confirm) => {
                    let state = self.player.state();
                    let seconds = match state.queue.get(state.queue_position) {
                        Some(QueueItem::File { .. }) => state.position.as_secs(),
                        _ => 0,
                    };
                    let resume = Resume {
                        index: state.queue_position,
                        seconds,
                    };
                    self.leave_for_restart(Some(resume), true);
                }
                // Only Esc leaves without resuming here: `q` is inert in this step.
                Some(Action::Close) if key.code == KeyCode::Esc => {
                    self.leave_for_restart(None, false);
                }
                _ => {}
            },
            UpdateStep::Offer | UpdateStep::NotInstallable | UpdateStep::Failed(_) => {
                let scroll = match action {
                    Some(Action::MoveDown) => Some(1),
                    Some(Action::MoveUp) => Some(-1),
                    Some(Action::PageDown) => Some(HELP_PAGE),
                    Some(Action::PageUp) => Some(-HELP_PAGE),
                    _ => None,
                };
                if let Some(delta) = scroll {
                    self.update_scroll = self.update_scroll.saturating_add_signed(delta);
                    return;
                }
                match action {
                    Some(Action::Confirm) if self.update_step == UpdateStep::Offer => {
                        self.start_install();
                    }
                    Some(Action::Confirm | Action::Close) => self.close_modal(),
                    _ => {}
                }
            }
        }
    }

    fn on_search_key(&mut self, key: KeyEvent) {
        match keymap::action_for(self.context(), key) {
            Some(Action::SearchCancel) => {
                self.library.cancel_search();
                self.toasts.info("search cancelled");
            }
            Some(Action::SearchSubmit) => {
                let message = self.library.submit_search();
                self.toasts.info(message);
            }
            _ => {
                if let Some(input) = self.library.prompt_mut() {
                    input.on_key(key);
                }
            }
        }
    }

    /// Control keys: Quit, the paging keys, and Ctrl-r, which reloads the page shown.
    /// Each reload is the one its page's list takes; the context already limits Ctrl-r
    /// to the library, Devices, Radio and the Spotify browser.
    fn on_control_key(&mut self, key: KeyEvent) {
        match keymap::action_for(self.context(), key) {
            Some(Action::Quit) => self.should_quit = true,
            Some(Action::HalfPageDown) => self.page(HALF_PAGE),
            Some(Action::HalfPageUp) => self.page(-HALF_PAGE),
            Some(Action::RescanLibrary) => self.rescan_folders(),
            Some(Action::ReloadList) => self.spotify_reload(),
            Some(Action::RescanDevices) => self.reload_devices(),
            Some(Action::RadioReload) => self.reload_stations(),
            Some(Action::ReloadPlaylists) => self.reload_playlists_page(),
            _ => {}
        }
    }

    /// Returns true when the key was a global one and needs no focus handling.
    fn on_global_key(&mut self, key: KeyEvent) -> bool {
        if self.library.is_typing()
            || self.folder_prompt.is_some()
            || self.playlist_prompt.is_some()
            || self.radio_prompt.is_some()
        {
            return false;
        }
        let Some(action) = keymap::action_for(self.context(), key) else {
            return false;
        };
        match action {
            Action::Quit => self.should_quit = true,
            Action::OpenHelp => self.open_help(),
            Action::ToggleStage => self.toggle_stage(),
            // Digits open their sidebar entries. `4` enters Spotify mode only when it is off.
            Action::OpenLibrary => self.open_digit(SidebarEntry::Library),
            Action::OpenPlaylists => self.open_digit(SidebarEntry::Playlists),
            Action::OpenRadio => self.open_digit(SidebarEntry::Radio),
            Action::OpenSpotify if !self.in_spotify_mode() => {
                self.open_digit(SidebarEntry::Spotify)
            }
            // In the mode `4` returns from the Connect devices page; on the browser it does nothing.
            Action::OpenSpotify => {
                if self.spotify_devices_page() {
                    self.close_page();
                }
            }
            Action::OpenDevices => self.open_digit(SidebarEntry::Devices),
            Action::OpenMessages => self.open_digit(SidebarEntry::Messages),
            Action::OpenSettings => self.open_digit(SidebarEntry::Settings),
            Action::ToggleSpotifyMode | Action::SpotifyLeave if self.modal == Modal::None => {
                self.toggle_spotify_mode();
            }

            // `]` opens or closes the queue on any page; a popup takes the key first.
            Action::ToggleQueue if self.modal.blocks_list_focus() => {}
            Action::ToggleQueue => {
                if self.queue_open {
                    self.close_queue();
                } else {
                    self.open_queue();
                }
            }

            // Tab and Shift-Tab move focus round the areas. Behind a popup they do nothing;
            // Stage has no areas, so the cycle does nothing there.
            Action::FocusNext | Action::FocusPrevious if self.modal.blocks_list_focus() => {}
            Action::FocusNext => self.cycle_focus(true),
            Action::FocusPrevious => self.cycle_focus(false),

            Action::PlayPause => self.toggle_pause(),
            Action::Stop => self.apply(Command::Stop, None),
            Action::NextTrack => self.skip_track(false),
            Action::PreviousTrack => self.skip_track(true),

            // Alt-↑/↓ belong to the queue drawer only; elsewhere they move the cursor.
            Action::MoveRowUp if self.queue_reorder_active() => self.move_queue_row(-1),
            Action::MoveRowDown if self.queue_reorder_active() => self.move_queue_row(1),
            Action::MoveRowUp => self.step(-1),
            Action::MoveRowDown => self.step(1),
            Action::PanTitleLeft => self.pan_titles(-1),
            Action::PanTitleRight => self.pan_titles(1),
            Action::SeekBackward5 => self.seek_relative(-SEEK_SMALL),
            Action::SeekForward5 => self.seek_relative(SEEK_SMALL),
            Action::SeekBackward30 => self.seek_relative(-SEEK_LARGE),
            Action::SeekForward30 => self.seek_relative(SEEK_LARGE),
            Action::ColumnRight => self.library_horizontal(true),
            Action::ColumnLeft => self.library_horizontal(false),

            Action::VolumeUp => self.adjust_volume(VOLUME_STEP),
            Action::VolumeDown => self.adjust_volume(-VOLUME_STEP),
            Action::Mute => self.toggle_mute(),
            Action::CycleRepeat => self.cycle_repeat(),
            Action::ToggleShuffle => self.toggle_shuffle(),

            Action::MoveDown => self.step(1),
            Action::MoveUp => self.step(-1),
            Action::PageDown => self.page(HALF_PAGE * 2),
            Action::PageUp => self.page(-HALF_PAGE * 2),
            Action::First => self.go_first(),
            Action::Last => self.go_last(),

            _ => return false,
        }
        true
    }

    /// Tab (`forward`) and Shift-Tab move focus round the areas: sidebar → main → queue
    /// → sidebar. The queue is a stop only where it can be seen: the wide panel, or the
    /// narrow drawer while it is open. Otherwise the cycle is sidebar → main → sidebar.
    /// Stage has no areas, so the cycle does nothing there.
    fn cycle_focus(&mut self, forward: bool) {
        if self.view == View::Stage {
            return;
        }
        // Spotify's queue is read-only and reached with `]`, not by Tab (D13). Focused
        // there anyway, it still sits in the cycle's place: Tab from it goes to the sidebar.
        let queue_is_a_stop = !self.in_spotify_mode()
            && (self.frame_shape == Some(layout::FrameShape::Wide) || self.queue_open);
        // A full-width sheet drawer covers main, so main is not a stop while it is open (D13).
        let main_is_a_stop = !self.sheet_covers_main();
        let order = [Focus::Sidebar, Focus::Library, Focus::Queue];
        let is_stop = |focus: Focus| match focus {
            Focus::Sidebar => true,
            Focus::Library => main_is_a_stop,
            Focus::Queue => queue_is_a_stop,
        };
        let step = |from: usize| {
            if forward {
                (from + 1) % order.len()
            } else {
                (from + order.len() - 1) % order.len()
            }
        };
        let here = order.iter().position(|f| *f == self.focus).unwrap_or(0);
        // The sidebar is always a stop, so this ends within the three areas.
        let mut next = step(here);
        while !is_stop(order[next]) {
            next = step(next);
        }
        // Spotify's queue is not a stop, so leaving it closes its drawer: the browser is back.
        if self.in_spotify_mode() && self.focus == Focus::Queue {
            self.queue_open = false;
        }
        match order[next] {
            Focus::Sidebar => self.focus_sidebar(),
            area => self.focus = area,
        }
        // In the wide shape the panel's queue is open exactly while it has focus.
        self.mirror_wide_focus();
        if self.focus == Focus::Queue {
            self.queue_open = true;
        }
    }

    /// The queue's stats for `state`, from the cache while the queue revision and the
    /// tags are the same as when they were computed.
    pub(crate) fn queue_stats(&mut self, state: &PlayerState) -> queue::QueueStats {
        let key = (state.queue.revision(), self.meta.generation());
        let mut cache = std::mem::take(&mut self.queue_stats);
        let stats = cache.get(key, || queue::stats(self, &state.queue));
        self.queue_stats = cache;
        stats
    }

    /// Applies the frame shape's rules to `queue_open`, before the frame is drawn.
    /// Wide: the panel always shows the queue, so the queue is open exactly while it has focus.
    /// Narrow: coming from Wide, the drawer opens only when the queue has focus. Resizing keeps focus.
    pub(crate) fn apply_shape(&mut self, shape: layout::FrameShape) {
        let previous = self.frame_shape.replace(shape);
        match shape {
            layout::FrameShape::Wide => self.mirror_wide_focus(),
            layout::FrameShape::Narrow if previous == Some(layout::FrameShape::Wide) => {
                self.queue_open = self.focus == Focus::Queue;
            }
            layout::FrameShape::Narrow => {}
        }
    }

    /// In the wide shape `queue_open` follows the focus: the queue is open while it has focus.
    fn mirror_wide_focus(&mut self) {
        if self.frame_shape == Some(layout::FrameShape::Wide) {
            self.queue_open = self.focus == Focus::Queue;
        }
    }

    /// Whether a focused sidebar draws as an overlay over main in Browse (Stage has no sidebar).
    pub(crate) fn sidebar_overlay(&self) -> bool {
        self.focus == Focus::Sidebar && self.view == View::Browse
    }

    /// Whether the queue drawer sits over the main area. Only the narrow shape draws it;
    /// the wide shape's queue is the panel.
    pub(crate) fn drawer_over_main(&self) -> bool {
        self.queue_open && self.frame_shape != Some(layout::FrameShape::Wide)
    }

    /// Whether a full-width sheet drawer covers main: the narrow shape with the queue open
    /// at a width where the drawer takes the whole list (D13).
    fn sheet_covers_main(&self) -> bool {
        self.frame_shape == Some(layout::FrameShape::Narrow)
            && self.queue_open
            && layout::is_sheet(self.list_width, true)
    }

    /// Gives the main area focus. A sheet drawer covers main, so it closes first: focus
    /// never lands on a main area the user cannot see (D25).
    pub(crate) fn focus_main(&mut self) {
        if self.sheet_covers_main() {
            self.close_queue();
        } else {
            self.focus = Focus::Library;
        }
    }

    fn open_queue(&mut self) {
        self.queue_open = true;
        self.focus = Focus::Queue;
    }

    fn close_queue(&mut self) {
        self.queue_open = false;
        self.focus = Focus::Library;
        self.library.clamp_pan(
            self.title_slot(),
            self.library_strip(),
            self.playing.as_ref(),
        );
    }

    /// What the footer and help describe right now.
    pub fn context(&self) -> Context {
        if self.library.is_typing() {
            return Context::Search;
        }
        if self.page_filter_takes_keys() {
            return Context::PageFilter;
        }
        if self.folder_prompt.is_some() {
            return Context::FolderPrompt;
        }
        match &self.radio_prompt {
            Some(RadioPrompt::Form { .. }) => return Context::StationPrompt,
            Some(RadioPrompt::Copy(_)) => return Context::Prompt,
            None => {}
        }
        if self.playlist_prompt.is_some() {
            return Context::Prompt;
        }
        match self.modal {
            Modal::Help if self.help.editing => Context::HelpFilter,
            Modal::Help => Context::Help,
            Modal::DefaultDevice => Context::Devices,
            Modal::None
                if self.settings_page_open()
                    && self
                        .spotify_login
                        .as_ref()
                        .is_some_and(|p| p.paste.is_some()) =>
            {
                Context::SettingsPrompt
            }
            Modal::None if self.settings_page_open() && self.spotify_login.is_some() => {
                Context::SettingsLogin
            }
            Modal::None if self.settings_page_open() && self.settings_prompt.is_some() => {
                Context::SettingsPrompt
            }
            Modal::None if self.focus == Focus::Sidebar && self.view == View::Browse => {
                Context::Sidebar
            }
            // The queue's keys hold on any page, as they do on the library.
            Modal::None if self.focus == Focus::Queue && self.queue_open && !self.spotify_mode => {
                Context::Queue
            }
            Modal::None if self.settings_page_open() => Context::Settings,
            Modal::PlaylistPicker if self.picker_naming() => Context::Prompt,
            Modal::PlaylistPicker => Context::PlaylistPicker,
            Modal::Update => Context::Update,
            Modal::None if self.spotify_mode && self.view == View::Stage => Context::SpotifyStage,
            Modal::None if self.spotify_mode && self.spotify_search.is_some() => {
                Context::SpotifySearch
            }
            Modal::None if self.spotify_mode && self.queue_open => Context::SpotifyQueue,
            Modal::None if self.spotify_devices_page() => Context::SpotifyDevices,
            Modal::None if self.spotify_mode => Context::SpotifyBrowse,
            Modal::None if self.shown_page() == Page::Playlists && self.playlist_view.is_some() => {
                Context::PlaylistView
            }
            Modal::None if self.shown_page() == Page::Playlists => Context::Playlists,
            Modal::None if self.shown_page() == Page::Messages => Context::Messages,
            Modal::None if self.shown_page() == Page::Devices => Context::Devices,
            Modal::None if self.shown_page() == Page::Radio => Context::Radio,
            Modal::None
                if self.view == View::Stage && !(self.queue_open && self.focus == Focus::Queue) =>
            {
                Context::Stage
            }
            Modal::None => match self.focus {
                Focus::Queue => Context::Queue,
                Focus::Sidebar => Context::Sidebar,
                Focus::Library
                    if self.library.effective_layout(self.library_strip())
                        == EffectiveLayout::Tree =>
                {
                    Context::LibraryTree
                }
                Focus::Library => Context::Library,
            },
        }
    }

    fn library_strip(&self) -> usize {
        let list = Rect::new(0, 0, self.list_width.max(2), self.list_height.max(3));
        layout::strip_inner(list, self.drawer_over_main())
    }

    fn title_slot(&self) -> usize {
        self.title_slot
    }

    /// The Messages page is about to close: tidy what it leaves behind.
    fn leave_messages(&mut self) {
        if self.page == Page::Messages {
            self.toasts.clear_fresh();
        }
    }

    /// Close the popup that is open. The page under it stays open.
    fn close_modal(&mut self) {
        self.settings_confirm = None;
        self.spotify_confirm = None;
        if self.modal == Modal::PlaylistPicker {
            self.close_playlist_picker();
            return;
        }
        if self.modal == Modal::Help {
            self.modal = self.help.return_to;
            return;
        }
        // The default-output chooser goes back to Settings, not to whatever is behind it.
        if self.modal == Modal::DefaultDevice {
            self.modal = Modal::None;
            return;
        }
        self.modal = Modal::None;
    }

    /// Closes every popup in the stack, Help and the pickers included, and ends at no popup
    /// and on the Library page.
    pub(crate) fn close_all_modals(&mut self) {
        self.close_popups();
        self.leave_messages();
        self.page = Page::Library;
    }

    /// Closes every popup in the stack, leaving the open page as it is.
    pub(crate) fn close_popups(&mut self) {
        // Each close moves one level down the stack; the bound stops a loop if one ever does not.
        for _ in 0..4 {
            if self.modal == Modal::None {
                break;
            }
            self.close_modal();
        }
        self.modal = Modal::None;
        self.help.return_to = Modal::None;
    }

    /// Drops a typed slider value and any pending Settings or Spotify question: they were
    /// about the row shown, and a page or section that takes its place must not get them.
    pub(crate) fn drop_settings_prompts(&mut self) {
        self.settings_prompt = None;
        self.settings_confirm = None;
        self.spotify_confirm = None;
    }

    /// Keys the Messages list owns. Returns false for anything else.
    fn on_messages_key(&mut self, key: KeyEvent) -> bool {
        if keymap::action_for(self.context(), key) != Some(Action::ClearMessages) {
            return false;
        }
        // No message here: it would land in the history just cleared.
        self.toasts.clear_history();
        self.message_cursor.first();
        self.message_h_offset = 0;
        true
    }

    fn reload_playlists(&mut self) {
        self.playlists = list_saved(&self.playlists_dir);
        self.playlist_cursor.clamp(self.playlists.len());
        self.refresh_page_filter();
    }

    /// Ctrl-r on Playlists: re-reads the saved list and, when a playlist is open, its rows.
    /// A kept filter re-applies to the rows that come back.
    fn reload_playlists_page(&mut self) {
        self.reload_playlists();
        self.reload_playlist_view();
    }

    fn reload_stations(&mut self) {
        match znicz_core::load_stations(&self.stations_path) {
            Ok(stations) => {
                self.stations = stations;
                self.station_cursor.clamp(self.stations.len());
                self.refresh_page_filter();
            }
            Err(e) => self.toasts.error(e.to_string()),
        }
    }

    /// Rescan the output devices, for the Devices page and the default-output chooser.
    fn reload_devices(&mut self) {
        self.devices = load_output_devices();
        let len = self.device_rows();
        self.device_cursor.clamp(len);
        self.refresh_page_filter();
        self.toasts
            .info(format!("{} devices found", self.devices.len()));
    }

    fn on_playlists_key(&mut self, key: KeyEvent) -> bool {
        if self.playlist_view.is_some() {
            return self.on_playlist_view_key(key);
        }
        match keymap::action_for(self.context(), key) {
            Some(Action::PlaylistOpen) => self.open_playlist_view(),
            Some(Action::PlaylistPlay) => self.play_selected_playlist(false),
            Some(Action::AddToQueue) => self.play_selected_playlist(true),
            Some(Action::PlaylistNew) => self.begin_playlist_save(),
            Some(Action::PlaylistRename) => self.begin_playlist_rename(),
            Some(Action::PlaylistCopy) => self.begin_playlist_copy(),
            Some(Action::PlaylistDelete) => self.delete_selected_playlist(),
            _ => return false,
        }
        true
    }

    fn on_radio_key(&mut self, key: KeyEvent) -> bool {
        match keymap::action_for(self.context(), key) {
            Some(Action::RadioPlay) => self.play_selected_station(),
            Some(Action::AddToQueue) => self.queue_selected_station(),
            Some(Action::RadioNew) => {
                self.radio_prompt = Some(RadioPrompt::new_station());
            }
            Some(Action::RadioEdit) => self.begin_station_edit(),
            Some(Action::RadioCopy) => self.begin_station_copy(),
            Some(Action::RadioDelete) => self.delete_selected_station(),
            _ => return false,
        }
        true
    }

    fn on_radio_input_key(&mut self, key: KeyEvent) {
        // The station form is StationPrompt; the copy prompt is Prompt. Its
        // typed keys are LineEdit's, and its Tab and arrows do nothing.
        match keymap::action_for(self.context(), key) {
            Some(Action::Cancel) => self.radio_prompt = None,
            Some(Action::Confirm) => self.confirm_radio_prompt(),
            Some(Action::NextField) => {
                if let Some(prompt) = self.radio_prompt.as_mut() {
                    prompt.cycle_field(true);
                }
            }
            Some(Action::PreviousField) => {
                if let Some(prompt) = self.radio_prompt.as_mut() {
                    prompt.cycle_field(false);
                }
            }
            _ => {
                if let Some(prompt) = self.radio_prompt.as_mut() {
                    prompt.buffer_mut().on_key(key);
                }
            }
        }
    }

    fn selected_station(&self) -> Option<&znicz_core::Station> {
        let shown = self.station_cursor.selected(self.station_rows())?;
        let index = self.underlying_row(page_filter::FilterScope::Radio, shown)?;
        self.stations.get(index)
    }

    fn selected_station_name(&self) -> Option<String> {
        self.selected_station().map(|s| s.name.clone())
    }

    fn play_selected_station(&mut self) {
        let Some(station) = self.selected_station().cloned() else {
            self.toasts.info("no stations");
            return;
        };
        match znicz_core::play_station(&self.player, &station, false) {
            Ok(()) => self.toasts.success(format!("playing {}", station.name)),
            Err(e) => self.toasts.error(e.to_string()),
        }
    }

    fn queue_selected_station(&mut self) {
        let Some(station) = self.selected_station().cloned() else {
            self.toasts.info("no stations");
            return;
        };
        match znicz_core::play_station(&self.player, &station, true) {
            Ok(()) => self.toasts.success(format!("added {}", station.name)),
            Err(e) => self.toasts.error(e.to_string()),
        }
    }

    fn begin_station_edit(&mut self) {
        let Some(station) = self.selected_station().cloned() else {
            self.toasts.info("no stations");
            return;
        };
        self.radio_prompt = Some(RadioPrompt::edit_station(&station));
    }

    fn begin_station_copy(&mut self) {
        let Some(name) = self.selected_station_name() else {
            self.toasts.info("no stations");
            return;
        };
        self.radio_prompt = Some(RadioPrompt::Copy(LineEdit::from_text(name)));
    }

    fn delete_selected_station(&mut self) {
        let Some(name) = self.selected_station_name() else {
            self.toasts.info("no stations");
            return;
        };
        if let Err(e) = znicz_core::remove_station(&mut self.stations, &name) {
            self.toasts.error(e.to_string());
            return;
        }
        self.persist_stations();
    }

    fn persist_stations(&mut self) {
        match znicz_core::save_stations(&self.stations_path, &self.stations) {
            Ok(()) => {
                self.station_cursor.clamp(self.stations.len());
                // A rename keeps the count, so the kept rows are built again here.
                self.refresh_page_filter();
            }
            Err(e) => self.toasts.error(e.to_string()),
        }
    }

    fn confirm_radio_prompt(&mut self) {
        match self.radio_prompt.take() {
            Some(RadioPrompt::Form {
                name,
                url,
                art,
                field,
                original,
            }) => {
                let result = match original.as_deref() {
                    None => znicz_core::add_station(&mut self.stations, &name, &url),
                    Some(old) => znicz_core::update_station(&mut self.stations, old, &name, &url),
                };
                if let Err(e) = result {
                    self.toasts.error(e.to_string());
                    self.radio_prompt = Some(RadioPrompt::Form {
                        name,
                        url,
                        art,
                        field,
                        original,
                    });
                    return;
                }
                let station_name = match znicz_core::validate_name(&name) {
                    Ok(n) => n,
                    Err(e) => {
                        self.toasts.error(e.to_string());
                        self.radio_prompt = Some(RadioPrompt::Form {
                            name,
                            url,
                            art,
                            field,
                            original,
                        });
                        return;
                    }
                };
                let art_arg = {
                    let trimmed = art.as_str().trim();
                    if trimmed.is_empty() {
                        None
                    } else {
                        Some(trimmed)
                    }
                };
                if let Err(e) =
                    znicz_core::set_station_art(&mut self.stations, &station_name, art_arg)
                {
                    self.toasts.error(e.to_string());
                    self.persist_stations();
                    self.radio_prompt = Some(RadioPrompt::Form {
                        name,
                        url,
                        art,
                        field,
                        original: Some(station_name),
                    });
                    return;
                }
                self.persist_stations();
            }
            Some(RadioPrompt::Copy(new_name)) => {
                let Some(old_name) = self.selected_station_name() else {
                    self.toasts.info("no stations");
                    return;
                };
                if let Err(e) = znicz_core::copy_station(&mut self.stations, &old_name, &new_name) {
                    self.toasts.error(e.to_string());
                    self.radio_prompt = Some(RadioPrompt::Copy(new_name));
                    return;
                }
                self.persist_stations();
            }
            None => {}
        }
    }

    fn on_playlist_input_key(&mut self, key: KeyEvent) {
        match keymap::action_for(Context::Prompt, key) {
            Some(Action::Cancel) => self.playlist_prompt = None,
            Some(Action::Confirm) => self.confirm_playlist_prompt(),
            _ => {
                if let Some(input) = self.playlist_prompt.as_mut() {
                    input.buffer_mut().on_key(key);
                }
            }
        }
    }

    fn selected_playlist_name(&self) -> Option<String> {
        let shown = self.playlist_cursor.selected(self.playlists_rows())?;
        let index = self.underlying_row(page_filter::FilterScope::Playlists, shown)?;
        self.playlists.get(index).cloned()
    }

    fn play_selected_playlist(&mut self, append: bool) {
        let Some(name) = self.selected_playlist_name() else {
            return;
        };
        let Some(path) = saved_path(&self.playlists_dir, &name) else {
            self.toasts.error(format!("no playlist named {name}"));
            return;
        };
        let result = match load_path(&path) {
            Ok(result) => result,
            Err(e) => {
                self.toasts.error(e.to_string());
                return;
            }
        };
        let skipped = skipped_notice(&result);
        if append {
            if result.items.is_empty() {
                self.toasts.error("playlist had no playable files");
                return;
            }
            let added = match result.items.len() {
                1 => "1 track".to_string(),
                n => format!("{n} tracks"),
            };
            self.apply(
                Command::QueueAdd(result.items),
                Some(format!("added {added} from {name}")),
            );
        } else {
            self.play_items(result.items, 0, &name);
        }
        // The skipped-rows notice replaces the success toast, as it always has.
        if let Some(message) = skipped {
            self.toasts.warn(message);
        }
    }

    fn begin_playlist_save(&mut self) {
        let queue = self.player.state().queue;
        if queue.is_empty() {
            self.toasts.warn("queue is empty");
            return;
        }
        self.playlist_prompt = Some(PlaylistPrompt::Save(LineEdit::new()));
    }

    fn begin_playlist_rename(&mut self) {
        let Some(name) = self.selected_playlist_name() else {
            self.toasts.info("no playlists");
            return;
        };
        self.playlist_prompt = Some(PlaylistPrompt::Rename(LineEdit::from_text(name)));
    }

    fn begin_playlist_copy(&mut self) {
        let Some(name) = self.selected_playlist_name() else {
            self.toasts.info("no playlists");
            return;
        };
        self.playlist_prompt = Some(PlaylistPrompt::Copy(LineEdit::from_text(name)));
    }

    fn delete_selected_playlist(&mut self) {
        let Some(name) = self.selected_playlist_name() else {
            self.toasts.info("no playlists");
            return;
        };
        if let Err(e) = znicz_core::remove_saved(&self.playlists_dir, &name) {
            self.toasts.error(e.to_string());
            return;
        }
        self.toasts.success(format!("deleted {name}"));
        self.reload_playlists();
    }

    fn confirm_playlist_prompt(&mut self) {
        match self.playlist_prompt.take() {
            Some(PlaylistPrompt::Save(raw)) => self.confirm_playlist_save(raw),
            Some(PlaylistPrompt::Rename(raw)) => self.confirm_playlist_rename(raw),
            Some(PlaylistPrompt::Copy(raw)) => self.confirm_playlist_copy(raw),
            None => {}
        }
    }

    fn confirm_playlist_save(&mut self, raw: LineEdit) {
        let name = match sanitize_stem(&raw) {
            Ok(name) => name,
            Err(e) => {
                self.toasts.error(e.to_string());
                self.playlist_prompt = Some(PlaylistPrompt::Save(raw));
                return;
            }
        };
        let path = self.playlists_dir.join(&name);
        let queue = self.player.state().queue;
        match write_path(&path, &queue) {
            Ok(()) => {
                let stem = playlist_stem(&name);
                self.toasts.success(format!("saved {stem}"));
                self.reload_playlists();
            }
            Err(e) => self.toasts.error(e.to_string()),
        }
    }

    /// After a save, rename or copy: re-reads the list and puts the cursor on `name`. The
    /// cursor is a shown row, so under a kept filter it is the row `name` has in the shown list.
    fn cursor_to_saved_playlist(&mut self, name: &str) {
        self.reload_playlists();
        let Some(index) = self.playlists.iter().position(|n| n == name) else {
            return;
        };
        if let Some(shown) = self.shown_row(page_filter::FilterScope::Playlists, index) {
            self.playlist_cursor.set(shown, self.playlists_rows());
        }
    }

    fn confirm_playlist_rename(&mut self, raw: LineEdit) {
        let Some(old_name) = self.selected_playlist_name() else {
            self.toasts.info("no playlists");
            return;
        };
        match znicz_core::rename_saved(&self.playlists_dir, &old_name, &raw) {
            Ok(new_name) => {
                self.toasts.success(format!("renamed {new_name}"));
                self.cursor_to_saved_playlist(&new_name);
            }
            Err(e) => {
                self.toasts.error(e.to_string());
                self.playlist_prompt = Some(PlaylistPrompt::Rename(raw));
            }
        }
    }

    fn confirm_playlist_copy(&mut self, raw: LineEdit) {
        let Some(old_name) = self.selected_playlist_name() else {
            self.toasts.info("no playlists");
            return;
        };
        match znicz_core::copy_saved(&self.playlists_dir, &old_name, &raw) {
            Ok(new_name) => {
                self.toasts.success(format!("copied {new_name}"));
                self.cursor_to_saved_playlist(&new_name);
            }
            Err(e) => {
                self.toasts.error(e.to_string());
                self.playlist_prompt = Some(PlaylistPrompt::Copy(raw));
            }
        }
    }

    fn on_queue_key(&mut self, key: KeyEvent) {
        let state = self.player.state();
        match keymap::action_for(self.context(), key) {
            Some(Action::QueuePlayRow) => {
                if let Some(index) = self.queue_cursor.selected(state.queue.len()) {
                    self.apply(Command::QueuePlayIndex(index), None);
                }
            }
            Some(Action::QueueRemove) => {
                if self.remove_marked_rows() {
                    return;
                }
                if let Some(index) = self.queue_cursor.selected(state.queue.len()) {
                    self.apply(
                        Command::QueueRemove(index),
                        Some("removed from queue".into()),
                    );
                    let len = self.player.state().queue.len();
                    self.queue_cursor.clamp(len);
                }
            }
            Some(Action::QueueClear) => {
                self.apply(Command::QueueClear, Some("queue cleared".into()));
                self.queue_cursor.first();
            }
            Some(Action::JumpToPlaying) => {
                self.queue_cursor
                    .set(state.queue_position, state.queue.len());
            }
            _ => {}
        }
    }

    fn on_library_key(&mut self, key: KeyEvent) {
        let strip = self.library_strip();
        match keymap::action_for(self.context(), key) {
            Some(Action::LibrarySearch) => self.library.begin_search(),
            Some(Action::Activate) => self.library_enter(),
            Some(Action::AddToQueue) => {
                let tracks = match self.take_marked_tracks() {
                    Some(tracks) => tracks,
                    None => self.library.selected_tracks(strip),
                };
                self.enqueue(tracks);
            }
            Some(Action::AddAllToQueue) => {
                let tracks = self.library.listed_tracks(strip);
                self.enqueue(tracks);
            }
            Some(Action::JumpToPlaying) => self.jump_to_playing(),
            Some(Action::AddFolder) => self.open_folder_prompt(),
            _ => {}
        }
    }

    /// `h` / `l`: move left or right in the library. Ignored anywhere else.
    /// In search, `l` on an artist or album hit lands in browse at it; `Enter` plays it instead.
    fn library_horizontal(&mut self, forward: bool) {
        if self.view != View::Browse
            || self.focus != Focus::Library
            || self.modal != Modal::None
            || self.shown_page() != Page::Library
        {
            return;
        }
        let strip = self.library_strip();
        if forward && matches!(self.library.mode(), Mode::Search(_)) {
            match self.library.selected(strip) {
                Some(Item::Artist(artist)) => {
                    let name = artist.name.clone();
                    self.library.focus_artist(&name);
                }
                Some(Item::Album(album)) => {
                    let (name, album_artist) = (album.album.clone(), album.album_artist.clone());
                    self.library.focus_album(&name, album_artist.as_deref());
                }
                _ => {}
            }
            return;
        }
        self.library.move_horizontal(forward, strip);
    }

    /// `J`: select the playing track in the library.
    fn jump_to_playing(&mut self) {
        if self.modal != Modal::None || self.shown_page() != Page::Library {
            return;
        }
        let path = self.player.state().current_track.and_then(|t| t.path);
        self.jump_to_path(path.as_deref());
    }

    /// Select `path` in the library, or say why not. `None`: nothing (or a stream) plays.
    pub fn jump_to_path(&mut self, path: Option<&Path>) {
        let Some(path) = path else {
            self.toasts.info("nothing playing in the library");
            return;
        };
        let strip = self.library_strip();
        let found = match self.library.locate(path) {
            Some(track) => self.library.reveal(&track, strip),
            None => false,
        };
        if !found {
            self.toasts.info("playing track is not in the library");
        }
    }

    /// Keys the Devices page owns: Enter switches the output. Returns false for anything else.
    fn on_devices_key(&mut self, key: KeyEvent) -> bool {
        if keymap::action_for(Context::Devices, key) != Some(Action::UseDevice) {
            return false;
        }
        let selected = self
            .device_index()
            .and_then(|i| self.devices.get(i))
            .map(|d| (d.id.clone(), d.name.clone()));
        if let Some((id, name)) = selected {
            self.apply(Command::SetDevice(id), Some(format!("output: {name}")));
        }
        true
    }

    /// Enter in Settings' default-output chooser: row 0 is System default, the rest follow the device list.
    fn on_default_device_key(&mut self, key: KeyEvent) {
        if keymap::action_for(Context::Devices, key) != Some(Action::UseDevice) {
            return;
        }
        let device = match self.device_cursor.selected(self.device_rows()) {
            None => return,
            Some(0) => None,
            Some(i) => match self.devices.get(i - 1) {
                Some(d) => Some((d.id.clone(), d.name.clone())),
                None => return,
            },
        };
        self.choose_default_device(device);
    }

    /// Rows in the device list: the devices, plus System default while the default-output
    /// chooser is open. The Devices page's rows are its kept rows while `/` filters them.
    pub(crate) fn device_rows(&self) -> usize {
        if self.modal == Modal::DefaultDevice {
            return self.devices.len() + 1;
        }
        self.shown_len(page_filter::FilterScope::Devices, self.devices.len())
    }

    /// Enter in the library: replace the queue with the row's list and play from the row (spec, Play).
    fn library_enter(&mut self) {
        let strip = self.library_strip();
        if let Some(list) = self.library.play_selection(strip) {
            self.play_tracks(list);
        }
    }

    fn enqueue(&mut self, tracks: Vec<Track>) {
        if tracks.is_empty() {
            self.toasts.warn("nothing to add");
            return;
        }

        let count = tracks.len();
        let items: Vec<znicz_core::QueueItem> = tracks
            .iter()
            .map(|t| znicz_core::QueueItem::file(t.path.clone()))
            .collect();
        // Tags come from the database, so the queue reads properly at once.
        for track in &tracks {
            self.meta
                .insert(track.path.clone(), entry_from_track(track));
        }

        self.apply(
            Command::QueueAdd(items),
            Some(match count {
                1 => "added 1 track".to_string(),
                n => format!("added {n} tracks"),
            }),
        );
    }

    // --- list movement, applied to whichever list has focus ---

    /// With the Spotify queue drawer open in Spotify mode, no list moves: the
    /// drawer is read-only and the Znicz lists sit behind it.
    fn spotify_drawer_blocks_moves(&self) -> bool {
        self.spotify_mode && self.modal == Modal::None && self.queue_open
    }

    /// The queue takes the cursor keys and the wheel while it has focus and is shown,
    /// on any page as on the library.
    fn queue_takes_moves(&self) -> bool {
        self.modal == Modal::None && self.focus == Focus::Queue && self.queue_open
    }

    /// Rows in the list the movement keys reach: a page's or popup's list first. The queue
    /// and the library move only on the Library page.
    fn list_len(&self) -> usize {
        if self.modal == Modal::None && self.shown_page() == Page::Radio {
            self.station_rows()
        } else if self.settings_page_open() {
            self.settings_row_count()
        } else if self.shown_page() == Page::Playlists {
            self.playlists_rows()
        } else if self.modal == Modal::DefaultDevice || self.shown_page() == Page::Devices {
            self.device_rows()
        } else if self.shown_page() == Page::Messages {
            self.message_rows()
        } else if self.shown_page() != Page::Library {
            0
        } else if self.focus == Focus::Queue && self.queue_open {
            self.player.state().queue.len()
        } else {
            self.library.len(self.library_strip())
        }
    }

    fn step(&mut self, delta: isize) {
        if self.spotify_drawer_blocks_moves() {
            return;
        }
        if self.queue_takes_moves() {
            let len = self.player.state().queue.len();
            self.queue_cursor.step(delta, len);
            self.queue_h_offset = 0;
            return;
        }
        if self.settings_page_open() {
            self.settings_move(delta);
            return;
        }
        let len = self.list_len();
        if self.modal == Modal::None && self.shown_page() == Page::Radio {
            self.station_cursor.step(delta, len);
        } else if self.shown_page() == Page::Playlists {
            self.playlists_cursor_mut().step(delta, len);
        } else if self.modal == Modal::DefaultDevice || self.shown_page() == Page::Devices {
            self.device_cursor.step(delta, len);
        } else if self.shown_page() == Page::Messages {
            self.message_cursor.step(delta, len);
            self.message_h_offset = 0;
        } else if self.shown_page() == Page::Library
            && self.focus == Focus::Queue
            && self.queue_open
        {
            self.queue_cursor.step(delta, len);
            self.queue_h_offset = 0;
        } else if self.shown_page() == Page::Library && self.in_spotify_browser() {
            self.spotify_browser.step(delta);
        } else if self.shown_page() == Page::Library && self.view == View::Browse {
            self.library.step(delta, self.library_strip());
        }
    }

    fn page(&mut self, delta: isize) {
        if self.spotify_drawer_blocks_moves() {
            return;
        }
        if self.queue_takes_moves() {
            let len = self.player.state().queue.len();
            self.queue_cursor.page(delta, len);
            self.queue_h_offset = 0;
            return;
        }
        if self.settings_page_open() {
            self.settings_move(delta);
            return;
        }
        let len = self.list_len();
        if self.modal == Modal::None && self.shown_page() == Page::Radio {
            self.station_cursor.page(delta, len);
        } else if self.shown_page() == Page::Playlists {
            self.playlists_cursor_mut().page(delta, len);
        } else if self.modal == Modal::DefaultDevice || self.shown_page() == Page::Devices {
            self.device_cursor.page(delta, len);
        } else if self.shown_page() == Page::Messages {
            self.message_cursor.page(delta, len);
            self.message_h_offset = 0;
        } else if self.shown_page() == Page::Library
            && self.focus == Focus::Queue
            && self.queue_open
        {
            self.queue_cursor.page(delta, len);
            self.queue_h_offset = 0;
        } else if self.shown_page() == Page::Library && self.in_spotify_browser() {
            self.spotify_browser.step(delta);
        } else if self.shown_page() == Page::Library && self.view == View::Browse {
            self.library.page(delta, self.library_strip());
        }
    }

    fn go_first(&mut self) {
        if self.spotify_drawer_blocks_moves() {
            return;
        }
        if self.settings_page_open() {
            self.set_settings_cursor(0);
            return;
        }
        if self.modal == Modal::None && self.shown_page() == Page::Radio {
            self.station_cursor.first();
        } else if self.shown_page() == Page::Playlists {
            self.playlists_cursor_mut().first();
        } else if self.modal == Modal::DefaultDevice || self.shown_page() == Page::Devices {
            self.device_cursor.first();
        } else if self.shown_page() == Page::Messages {
            self.message_cursor.first();
            self.message_h_offset = 0;
        } else if self.shown_page() == Page::Library
            && self.focus == Focus::Queue
            && self.queue_open
        {
            self.queue_cursor.first();
            self.queue_h_offset = 0;
        } else if self.shown_page() == Page::Library && self.in_spotify_browser() {
            self.spotify_browser.first();
        } else if self.shown_page() == Page::Library && self.view == View::Browse {
            self.library.first(self.library_strip());
        }
    }

    fn go_last(&mut self) {
        if self.spotify_drawer_blocks_moves() {
            return;
        }
        if self.settings_page_open() {
            self.set_settings_cursor(self.settings_row_count().saturating_sub(1));
            return;
        }
        let len = self.list_len();
        if self.modal == Modal::None && self.shown_page() == Page::Radio {
            self.station_cursor.last(len);
        } else if self.shown_page() == Page::Playlists {
            self.playlists_cursor_mut().last(len);
        } else if self.modal == Modal::DefaultDevice || self.shown_page() == Page::Devices {
            self.device_cursor.last(len);
        } else if self.shown_page() == Page::Messages {
            self.message_cursor.last(len);
            self.message_h_offset = 0;
        } else if self.shown_page() == Page::Library
            && self.focus == Focus::Queue
            && self.queue_open
        {
            self.queue_cursor.last(len);
            self.queue_h_offset = 0;
        } else if self.shown_page() == Page::Library && self.in_spotify_browser() {
            self.spotify_browser.last();
        } else if self.shown_page() == Page::Library && self.view == View::Browse {
            self.library.last(self.library_strip());
        }
    }

    // --- playback actions ---

    /// Send a command, wait for the engine, and report the outcome on screen.
    ///
    /// Waiting matters here: the very next frame reads the player state, so a
    /// fire-and-forget send would draw the old volume or the old track.
    fn apply(&mut self, command: Command, success: Option<String>) {
        match self.player.send_blocking(command) {
            Ok(()) => {
                if let Some(message) = success {
                    self.toasts.success(message);
                }
            }
            Err(e) => self.toasts.error(e.to_string()),
        }
    }

    fn toggle_pause(&mut self) {
        let state = self.player.state();
        match state.status {
            PlaybackStatus::Playing => self.apply(Command::Pause, None),
            PlaybackStatus::Paused => self.apply(Command::Resume, None),
            // Nothing loaded: start whatever the queue points at.
            PlaybackStatus::Stopped => {
                if state.queue.is_empty() {
                    self.toasts
                        .warn("queue is empty — add tracks from the library");
                } else {
                    self.apply(Command::QueuePlayIndex(state.queue_position), None);
                }
            }
        }
    }

    fn adjust_volume(&mut self, delta: f32) {
        let state = self.player.state();
        let volume = (((state.volume + delta) * 100.0).round() / 100.0).clamp(0.0, 1.0);
        self.apply(Command::SetVolume(volume), None);
    }

    fn toggle_mute(&mut self) {
        let muted = !self.player.state().muted;
        self.apply(
            Command::SetMuted(muted),
            Some(if muted {
                "muted".into()
            } else {
                "unmuted".into()
            }),
        );
    }

    fn cycle_repeat(&mut self) {
        let mode = self.player.state().repeat.next();
        self.apply(
            Command::SetRepeat(mode),
            Some(format!("repeat {}", mode.label())),
        );
    }

    fn toggle_shuffle(&mut self) {
        let shuffle = !self.player.state().shuffle;
        self.apply(
            Command::SetShuffle(shuffle),
            Some(if shuffle {
                "shuffle on".into()
            } else {
                "shuffle off".into()
            }),
        );
    }

    /// `Alt-↑` / `Alt-↓`: move the highlighted queue row; the cursor follows it.
    fn queue_reorder_active(&self) -> bool {
        self.modal == Modal::None && self.queue_open && self.focus == Focus::Queue
    }

    fn move_queue_row(&mut self, delta: isize) {
        if !self.queue_reorder_active() {
            return;
        }
        let len = self.player.state().queue.len();
        let Some(from) = self.queue_cursor.selected(len) else {
            return;
        };
        let to = from as isize + delta;
        if to < 0 || to as usize >= len {
            return;
        }
        let to = to as usize;
        match self.player.send_blocking(Command::QueueMove { from, to }) {
            Ok(()) => {
                self.queue_cursor.set(to, len);
                self.queue_h_offset = 0;
            }
            Err(e) => self.toasts.error(e.to_string()),
        }
    }

    fn pan_titles(&mut self, dir: isize) {
        if self.queue_takes_moves() {
            self.pan_queue(dir);
            return;
        }
        if self.modal == Modal::None && self.shown_page() == Page::Messages {
            let next = self.message_h_offset as isize + dir;
            // Clamped to the text when drawn.
            self.message_h_offset = next.max(0) as usize;
            return;
        }
        // A page open with nothing over it pans only its own titles, never the library's.
        if self.modal == Modal::None && self.shown_page() != Page::Library {
            return;
        }
        if self.focus == Focus::Queue && self.queue_open {
            self.pan_queue(dir);
        } else if self.view == View::Browse {
            self.library.pan(
                dir,
                self.title_slot(),
                self.library_strip(),
                self.playing.as_ref(),
            );
        }
    }

    fn pan_queue(&mut self, dir: isize) {
        let state = self.player.state();
        let max = self
            .selected_queue_middle(&state)
            .saturating_sub(self.queue_title_slot) as isize;
        let next = self.queue_h_offset as isize + dir;
        self.queue_h_offset = next.clamp(0, max.max(0)) as usize;
    }

    pub fn queue_offset_for(&self, index: usize, len: usize) -> usize {
        if self.queue_cursor.selected(len) == Some(index) {
            self.queue_h_offset
        } else {
            0
        }
    }

    fn queue_label_len(&self, item: &znicz_core::QueueItem) -> usize {
        views::queue::item_title(&self.meta, item).chars().count()
    }

    fn selected_queue_middle(&self, state: &PlayerState) -> usize {
        let Some(index) = self.queue_cursor.selected(state.queue.len()) else {
            return 0;
        };
        state
            .queue
            .get(index)
            .map(|item| self.queue_label_len(item))
            .unwrap_or(0)
    }

    pub(crate) fn clamp_queue_pan(&mut self, state: &PlayerState) {
        let max = self
            .selected_queue_middle(state)
            .saturating_sub(self.queue_title_slot);
        self.queue_h_offset = self.queue_h_offset.min(max);
    }

    fn skip_track(&mut self, previous: bool) {
        let queue = self.player.state().queue;
        if queue.len() == 1 && queue[0].is_stream() {
            self.toasts.info(if previous {
                "radio has no previous track"
            } else {
                "radio has no next track"
            });
            return;
        }
        self.apply(
            if previous {
                Command::PreviousTrack
            } else {
                Command::NextTrack
            },
            None,
        );
    }

    fn queue_row_is_stream(&self) -> bool {
        let state = self.player.state();
        state
            .queue
            .get(state.queue_position)
            .is_some_and(|item| item.is_stream())
    }

    fn seek_relative(&mut self, seconds: i64) {
        let state = self.player.state();
        if state.current_track.is_none() && !self.queue_row_is_stream() {
            return;
        }
        let target = state.position.as_secs() as i64 + seconds;
        self.apply(
            Command::Seek(Duration::from_secs(target.max(0) as u64)),
            None,
        );
    }

    pub fn state(&self) -> PlayerState {
        self.player.state()
    }
}

/// Rows moved by Ctrl-d / Ctrl-u. A fixed step keeps the jump predictable
/// regardless of window size.
const HALF_PAGE: isize = 10;

fn entry_from_track(track: &Track) -> Entry {
    Entry {
        title: track.title.clone(),
        artist: track.artist.clone(),
        album: track.album.clone(),
        duration: track.duration_secs.map(Duration::from_secs_f64),
    }
}

/// Which overlays sit over the main view this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Overlays {
    pub(crate) modal: bool,
    pub(crate) drawer: bool,
}

/// Kitty and Sixel images bypass ratatui's cell diff, so on a frame with a cover any
/// overlay that goes away leaves its cells painted over the cover until a full repaint.
pub(crate) fn needs_full_redraw(cover_on_screen: bool, before: Overlays, after: Overlays) -> bool {
    let modal_closed = before.modal && !after.modal;
    let drawer_closed = before.drawer && !after.drawer;
    cover_on_screen && (modal_closed || drawer_closed)
}

/// After a full clear, Sixel and iTerm2 covers are re-sent from the encoded
/// data ratatui-image keeps in the image cell, so they need no new encode.
/// Kitty transmits an image once and only places it afterwards: encode it
/// again so it is transmitted again.
pub(crate) fn cover_needs_retransmit(protocol: Option<ProtocolType>) -> bool {
    matches!(protocol, Some(ProtocolType::Kitty))
}

/// Label for the repeat indicator in the status bar.
pub fn repeat_label(mode: RepeatMode) -> &'static str {
    match mode {
        RepeatMode::Off => "repeat off",
        RepeatMode::All => "repeat all",
        RepeatMode::One => "repeat one",
    }
}

/// A finished job reloads the browse lists only once the queue is drained and
/// the user is not looking at search results.
fn should_reload(status: &LibraryStatus, mode: &Mode) -> bool {
    !status.busy() && !matches!(mode, Mode::Search(_))
}

/// The folder prompt's starting text: the platform music folder, else home.
fn default_folder_text() -> String {
    let home = dirs::home_dir();
    match (dirs::audio_dir(), home.as_deref()) {
        (Some(music), Some(home)) if music.is_dir() => crate::folder_complete::tilde(&music, home),
        (Some(music), None) if music.is_dir() => music.display().to_string(),
        _ => "~/".to_string(),
    }
}

/// The name without its `.m3u` / `.m3u8` suffix, for messages.
fn playlist_stem(name: &str) -> &str {
    name.strip_suffix(".m3u8")
        .or_else(|| name.strip_suffix(".m3u"))
        .unwrap_or(name)
}

/// Where to keep data when the user data directory cannot be found: the
/// temp dir, which the system may empty, so say so in the log.
fn temp_fallback(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(name);
    tracing::warn!(path = %path.display(), "no user data directory; using a temporary path");
    path
}

/// An `App` with no library and a silent player, for view tests that draw a
/// frame. The player thread opens no output until something plays.
#[cfg(test)]
pub(crate) fn test_app() -> App {
    let (player, _thread) = znicz_core::spawn_player(znicz_core::AudioConfig::default());
    App::with_library(player, None)
}

#[cfg(test)]
mod tests {
    use znicz_core::LibraryStatus;

    #[test]
    fn reload_waits_for_the_last_job_and_leaves_search_alone() {
        let idle = LibraryStatus::default();
        let queued = LibraryStatus {
            queued: 1,
            ..LibraryStatus::default()
        };
        assert!(super::should_reload(&idle, &super::Mode::Browse));
        assert!(!super::should_reload(&queued, &super::Mode::Browse));
        assert!(!super::should_reload(
            &idle,
            &super::Mode::Search("x".into())
        ));
    }

    use super::*;

    #[test]
    fn closing_a_modal_or_the_drawer_over_the_stage_forces_a_repaint() {
        let none = Overlays {
            modal: false,
            drawer: false,
        };
        let modal = Overlays {
            modal: true,
            drawer: false,
        };
        let drawer = Overlays {
            modal: false,
            drawer: true,
        };
        let both = Overlays {
            modal: true,
            drawer: true,
        };
        assert!(needs_full_redraw(true, modal, none));
        assert!(needs_full_redraw(true, drawer, none));
        assert!(
            needs_full_redraw(true, both, drawer),
            "modal closes, drawer stays"
        );
        assert!(
            needs_full_redraw(true, both, modal),
            "drawer closes, modal stays"
        );
        assert!(!needs_full_redraw(false, both, none), "no cover on screen");
        assert!(!needs_full_redraw(true, none, both));
        assert!(!needs_full_redraw(true, both, both));
        assert!(!needs_full_redraw(true, drawer, both));
    }

    /// Draws one 120x40 frame of `app`, so the cover state is what the app shows.
    fn draw_frame(app: &mut App) {
        let state = app.state();
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 40)).expect("terminal");
        terminal
            .draw(|frame| crate::views::render(frame, app, &state))
            .expect("draw");
    }

    #[test]
    fn a_focus_switch_in_the_wide_panel_does_not_repaint_the_cover() {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let mut app = crate::app::test_app();
        app.tui.show_cover = true;
        draw_frame(&mut app);
        assert!(app.cover_on_screen_last_frame, "the panel draws its cover");

        // Library to the panel queue: a focus change, not a drawer.
        let before = app.overlays();
        app.on_key(KeyEvent::new(KeyCode::Char(']'), KeyModifiers::NONE));
        draw_frame(&mut app);
        assert_eq!(app.focus, crate::app::Focus::Queue);
        assert!(!needs_full_redraw(
            app.cover_on_screen_last_frame,
            before,
            app.overlays()
        ));

        // Back to the library: the drawer never covered the cover, so no repaint.
        let before = app.overlays();
        app.on_key(KeyEvent::new(KeyCode::Char(']'), KeyModifiers::NONE));
        draw_frame(&mut app);
        assert_eq!(app.focus, crate::app::Focus::Library);
        assert!(!needs_full_redraw(
            app.cover_on_screen_last_frame,
            before,
            app.overlays()
        ));
    }

    #[test]
    fn only_a_drawn_queue_drawer_counts_as_an_overlay() {
        let mut app = crate::app::test_app();
        app.queue_open = true;
        app.frame_shape = Some(layout::FrameShape::Wide);
        app.view = View::Browse;
        assert!(!app.overlays().drawer, "the wide panel is not a drawer");
        app.view = View::Stage;
        assert!(
            !app.overlays().drawer,
            "Stage's wide queue is a column, not a drawer"
        );
        app.view = View::Browse;
        app.frame_shape = Some(layout::FrameShape::Narrow);
        assert!(
            app.overlays().drawer,
            "the narrow drawer covers the main area"
        );
        app.queue_open = false;
        assert!(!app.overlays().drawer);
    }

    #[test]
    fn only_kitty_covers_are_encoded_again_after_a_repaint() {
        assert!(cover_needs_retransmit(Some(ProtocolType::Kitty)));
        assert!(!cover_needs_retransmit(Some(ProtocolType::Sixel)));
        assert!(!cover_needs_retransmit(Some(ProtocolType::Iterm2)));
        assert!(!cover_needs_retransmit(Some(ProtocolType::Halfblocks)));
        assert!(!cover_needs_retransmit(None));
    }

    #[test]
    fn toggling_the_view_restarts_both_marquees() {
        let (player, _thread) = znicz_core::spawn_player(znicz_core::AudioConfig::default());
        let mut app = App::with_library(player, None);
        let t0 = std::time::Instant::now();
        let text = "a long title that scrolls";
        app.stage_marquee.offset(text, 5, t0);
        app.transport_marquee.offset(text, 5, t0);
        let later = t0 + std::time::Duration::from_millis(4_000);
        assert!(app.stage_marquee.offset(text, 5, later) > 0);
        app.toggle_stage();
        app.toggle_stage();
        assert_eq!(app.stage_marquee.offset(text, 5, later), 0);
        assert_eq!(app.transport_marquee.offset(text, 5, later), 0);
    }

    #[test]
    fn arrows_seek_five_seconds_and_shift_arrows_thirty() {
        let plain = |code| KeyEvent::new(code, KeyModifiers::NONE);
        let shifted = |code| KeyEvent::new(code, KeyModifiers::SHIFT);
        let action = |key| keymap::action_for(Context::Library, key);
        assert_eq!(action(plain(KeyCode::Right)), Some(Action::SeekForward5));
        assert_eq!(action(plain(KeyCode::Left)), Some(Action::SeekBackward5));
        assert_eq!(action(shifted(KeyCode::Right)), Some(Action::SeekForward30));
        assert_eq!(action(shifted(KeyCode::Left)), Some(Action::SeekBackward30));
        assert_ne!(
            action(plain(KeyCode::Char('l'))),
            Some(Action::SeekForward5)
        );
    }

    #[test]
    fn repeat_labels_stay_readable() {
        assert_eq!(repeat_label(RepeatMode::Off), "repeat off");
        assert_eq!(repeat_label(RepeatMode::One), "repeat one");
        assert_eq!(repeat_label(RepeatMode::All), "repeat all");
    }

    #[test]
    fn a_library_track_carries_its_tags_into_the_queue() {
        let track = Track {
            id: 1,
            path: PathBuf::from("/music/a.flac"),
            title: "Kashmir".into(),
            artist: Some("Led Zeppelin".into()),
            album: Some("Physical Graffiti".into()),
            album_artist: None,
            genre: None,
            year: None,
            track_number: None,
            disc_number: None,
            codec: None,
            sample_rate: None,
            channels: None,
            bits_per_sample: None,
            duration_secs: Some(508.0),
        };

        let entry = entry_from_track(&track);
        assert_eq!(entry.label(), "Led Zeppelin — Kashmir");
        assert_eq!(entry.duration, Some(Duration::from_secs(508)));
    }

    fn test_player() -> PlayerHandle {
        let (player, _thread) = znicz_core::spawn_player(znicz_core::AudioConfig::default());
        player
    }

    fn long_album() -> znicz_library::AlbumSummary {
        znicz_library::AlbumSummary {
            album: "x".repeat(50),
            album_artist: None,
            year: None,
            track_count: 1,
            total_secs: Some(125.0),
        }
    }

    fn dummy_track(title: &str) -> Track {
        Track {
            id: 1,
            path: PathBuf::from("/music/dummy.flac"),
            title: title.into(),
            artist: Some("Artist".into()),
            album: Some("Album".into()),
            album_artist: None,
            genre: None,
            year: None,
            track_number: Some(1),
            disc_number: None,
            codec: None,
            sample_rate: None,
            channels: None,
            bits_per_sample: None,
            duration_secs: Some(120.0),
        }
    }

    #[test]
    fn radio_form_tab_cycles_name_url_art() {
        let mut prompt = RadioPrompt::new_station();
        assert!(matches!(
            prompt,
            RadioPrompt::Form {
                field: StationField::Name,
                ..
            }
        ));
        prompt.cycle_field(true);
        assert!(matches!(
            prompt,
            RadioPrompt::Form {
                field: StationField::Url,
                ..
            }
        ));
        prompt.cycle_field(true);
        assert!(matches!(
            prompt,
            RadioPrompt::Form {
                field: StationField::Art,
                ..
            }
        ));
        prompt.cycle_field(true);
        assert!(matches!(
            prompt,
            RadioPrompt::Form {
                field: StationField::Name,
                ..
            }
        ));
    }

    #[test]
    fn alt_arrows_pan_and_angle_brackets_do_nothing() {
        let mut app = App::with_library(test_player(), None);
        app.library.inject_albums_for_test(vec![long_album()]);
        app.title_slot = 20;

        app.on_key(KeyEvent::new(KeyCode::Char('>'), KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Char('<'), KeyModifiers::ALT));
        assert_eq!(app.library.h_offset(), 0, "< and > should not pan or bind");

        app.on_key(KeyEvent::new(KeyCode::Right, KeyModifiers::ALT));
        assert_eq!(app.library.h_offset(), 1, "Alt+→ should pan titles");

        app.on_key(KeyEvent::new(KeyCode::Left, KeyModifiers::ALT));
        assert_eq!(app.library.h_offset(), 0, "Alt+← should pan back");
    }

    #[test]
    fn adding_to_an_empty_queue_does_not_start_playback() {
        let mut app = App::with_library(test_player(), None);
        app.library
            .inject_tracks_for_test(vec![dummy_track("Quiet Add")]);
        app.on_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));

        let state = app.player.state();
        assert_eq!(state.queue.len(), 1, "the track should be queued");
        assert_eq!(
            state.status,
            PlaybackStatus::Stopped,
            "adding must not start playback"
        );
    }

    use crate::update::{Release, Updates};
    use std::sync::Mutex;

    /// A fake updater: a fixed release, a recorded install, a notified marker,
    /// and the answer `check_now` gives (counting its calls).
    pub(crate) struct FakeUpdates {
        pub(crate) release: Option<Release>,
        pub(crate) installable: bool,
        pub(crate) install_result: Mutex<Result<(), String>>,
        pub(crate) installs: Mutex<Vec<String>>,
        pub(crate) notified: Mutex<Option<String>>,
        pub(crate) check_result: Mutex<Result<Option<Release>, String>>,
        pub(crate) checks: Mutex<usize>,
    }

    fn fake_release(version: &str) -> Release {
        Release {
            version: version.into(),
            notes: "Notes".into(),
            url: "https://example.test/release".into(),
        }
    }

    impl FakeUpdates {
        pub(crate) fn offering(version: &str) -> Self {
            Self {
                release: Some(fake_release(version)),
                ..Self::checking(Ok(None))
            }
        }

        /// No release known from the daily check; `check_now` answers `result`.
        pub(crate) fn checking(result: Result<Option<Release>, String>) -> Self {
            Self {
                release: None,
                installable: true,
                install_result: Mutex::new(Ok(())),
                installs: Mutex::new(Vec::new()),
                notified: Mutex::new(None),
                check_result: Mutex::new(result),
                checks: Mutex::new(0),
            }
        }
    }

    impl Updates for FakeUpdates {
        fn latest(&self) -> Option<Release> {
            self.release.clone()
        }

        fn can_install(&self) -> bool {
            self.installable
        }

        fn install(&self, version: &str) -> Result<(), String> {
            self.installs.lock().unwrap().push(version.to_string());
            self.install_result.lock().unwrap().clone()
        }

        fn hint(&self) -> String {
            "rebuild it".into()
        }

        fn notified(&self) -> Option<String> {
            self.notified.lock().unwrap().clone()
        }

        fn set_notified(&self, version: &str) {
            *self.notified.lock().unwrap() = Some(version.to_string());
        }

        fn check_now(&self) -> Result<Option<Release>, String> {
            *self.checks.lock().unwrap() += 1;
            self.check_result.lock().unwrap().clone()
        }
    }

    fn toast_texts(app: &App) -> Vec<String> {
        app.toasts.recent().iter().map(|t| t.text.clone()).collect()
    }

    #[test]
    fn a_broken_config_file_is_reported_as_an_error_toast_at_start() {
        let problem = ConfigProblem::Parse {
            line: 2,
            column: 5,
            message: "expected a value".into(),
        };
        let mut app = App::with_library(test_player(), None).with_config_problem(problem);
        assert!(
            toast_texts(&app).is_empty(),
            "nothing is shown before start"
        );

        app.announce_config_problem();

        let toast = app.toasts.recent().last().expect("a toast");
        assert_eq!(
            toast.text,
            "config.toml has an error (line 2, column 5): expected a value. Using the defaults."
        );
        assert_eq!(toast.level, crate::toast::Level::Error);
    }

    #[test]
    fn an_unreadable_config_file_is_reported_at_start() {
        let problem = ConfigProblem::Unreadable {
            message: "permission denied".into(),
        };
        let mut app = App::with_library(test_player(), None).with_config_problem(problem);
        app.announce_config_problem();
        assert_eq!(
            toast_texts(&app),
            ["config.toml could not be read: permission denied. Using the defaults."]
        );
    }

    #[test]
    fn a_good_config_file_shows_no_toast() {
        let mut app = App::with_library(test_player(), None);
        app.announce_config_problem();
        assert!(toast_texts(&app).is_empty());
    }

    #[test]
    fn a_new_release_is_announced_once_and_remembered() {
        let fake = Arc::new(FakeUpdates::offering("9.9.9"));
        let mut app = App::with_library(test_player(), None).with_updates(fake.clone());
        app.check_updates_now();
        assert!(app.update.is_some());
        assert!(
            toast_texts(&app)
                .iter()
                .any(|t| t.contains("9.9.9 is available"))
        );
        assert_eq!(fake.notified(), Some("9.9.9".into()));
    }

    #[test]
    fn a_release_already_announced_stays_quiet() {
        let fake = FakeUpdates::offering("9.9.9");
        *fake.notified.lock().unwrap() = Some("9.9.9".into());
        let fake = Arc::new(fake);
        let mut app = App::with_library(test_player(), None).with_updates(fake.clone());
        app.check_updates_now();
        assert!(app.update.is_some(), "the update is still known");
        assert!(!toast_texts(&app).iter().any(|t| t.contains("is available")));
    }

    #[test]
    fn u_in_help_opens_the_update_modal_only_when_one_is_known() {
        let mut app = App::with_library(test_player(), None)
            .with_updates(Arc::new(FakeUpdates::offering("9.9.9")));
        app.check_updates_now();
        app.on_key(KeyEvent::new(KeyCode::Char('?'), KeyModifiers::NONE));
        assert_eq!(app.modal, Modal::Help);
        app.on_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::NONE));
        assert_eq!(app.modal, Modal::Update);
        app.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(app.modal, Modal::None, "Esc closes the update modal");
    }

    #[test]
    fn u_in_help_does_nothing_without_an_update() {
        let mut app = App::with_library(test_player(), None);
        app.on_key(KeyEvent::new(KeyCode::Char('?'), KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::NONE));
        assert_eq!(app.modal, Modal::Help);
    }

    /// Poll the manual check until it reports, for at most two seconds.
    fn wait_for_manual_check(app: &mut App) {
        let deadline = Instant::now() + Duration::from_secs(2);
        while app.manual_check.is_some() && Instant::now() < deadline {
            app.poll_manual_check();
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn u_in_help_checks_now_when_no_update_is_known() {
        let fake = Arc::new(FakeUpdates::checking(Ok(Some(fake_release("9.9.9")))));
        let mut app = App::with_library(test_player(), None).with_updates(fake.clone());
        press(&mut app, KeyCode::Char('?'));
        press(&mut app, KeyCode::Char('u'));
        assert!(
            toast_texts(&app)
                .iter()
                .any(|t| t == "Checking for updates…")
        );
        wait_for_manual_check(&mut app);
        assert_eq!(app.modal, Modal::Update);
        assert_eq!(
            app.update.as_ref().map(|r| r.version.as_str()),
            Some("9.9.9")
        );
    }

    #[test]
    fn a_manual_check_that_finds_nothing_says_up_to_date() {
        let fake = Arc::new(FakeUpdates::checking(Ok(None)));
        let mut app = App::with_library(test_player(), None).with_updates(fake);
        press(&mut app, KeyCode::Char('?'));
        press(&mut app, KeyCode::Char('u'));
        wait_for_manual_check(&mut app);
        assert!(app.update.is_none());
        assert!(
            toast_texts(&app)
                .iter()
                .any(|t| t.contains("is up to date"))
        );
    }

    #[test]
    fn a_failed_manual_check_shows_the_error() {
        let fake = Arc::new(FakeUpdates::checking(Err("offline".into())));
        let mut app = App::with_library(test_player(), None).with_updates(fake);
        press(&mut app, KeyCode::Char('?'));
        press(&mut app, KeyCode::Char('u'));
        wait_for_manual_check(&mut app);
        assert!(toast_texts(&app).iter().any(|t| t.contains("offline")));
    }

    #[test]
    fn a_second_u_while_checking_starts_no_second_check() {
        let fake = Arc::new(FakeUpdates::checking(Ok(None)));
        let mut app = App::with_library(test_player(), None).with_updates(fake.clone());
        press(&mut app, KeyCode::Char('?'));
        press(&mut app, KeyCode::Char('u'));
        press(&mut app, KeyCode::Char('u'));
        wait_for_manual_check(&mut app);
        assert_eq!(*fake.checks.lock().unwrap(), 1);
    }

    #[test]
    fn u_with_a_known_update_opens_it_without_checking() {
        let fake = Arc::new(FakeUpdates::offering("9.9.9"));
        let mut app = App::with_library(test_player(), None).with_updates(fake.clone());
        app.check_updates_now();
        press(&mut app, KeyCode::Char('?'));
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(app.modal, Modal::Update);
        assert_eq!(*fake.checks.lock().unwrap(), 0);
    }

    fn app_offering(fake: Arc<FakeUpdates>) -> App {
        let mut app = App::with_library(test_player(), None).with_updates(fake);
        app.check_updates_now();
        app
    }

    fn press(app: &mut App, code: KeyCode) {
        app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    /// Poll the install until it leaves `Installing`, for at most two seconds.
    fn wait_for_install(app: &mut App) {
        let deadline = Instant::now() + Duration::from_secs(2);
        while app.update_step == UpdateStep::Installing && Instant::now() < deadline {
            app.poll_install();
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn rendered(app: &mut App) -> String {
        let state = app.player.state();
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
        terminal
            .draw(|frame| views::render(frame, app, &state))
            .unwrap();
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect()
    }

    #[test]
    fn queue_stats_are_computed_once_while_the_queue_and_the_tags_are_unchanged() {
        let mut app = App::with_library(test_player(), None);
        // Tags stored up front, so the tag worker never changes the generation mid-test.
        let tags = |title: &str| crate::meta::Entry {
            title: title.into(),
            artist: None,
            album: None,
            duration: None,
        };
        app.meta.insert(PathBuf::from("/music/a.flac"), tags("A"));
        app.meta.insert(PathBuf::from("/music/b.flac"), tags("B"));
        let mut state = app.state();
        state
            .queue
            .items_mut()
            .push(QueueItem::file("/music/a.flac"));

        // Two frames with the same queue and no new tags: one computation.
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 40)).unwrap();
        for _ in 0..2 {
            terminal
                .draw(|frame| views::render(frame, &mut app, &state))
                .unwrap();
        }
        assert_eq!(app.queue_stats.computed, 1);

        // A changed queue (a new revision) is computed again.
        state
            .queue
            .items_mut()
            .push(QueueItem::file("/music/b.flac"));
        app.queue_stats(&state);
        assert_eq!(app.queue_stats.computed, 2);

        // Tags arriving (a stored entry) change the generation, so they are computed again.
        app.meta.insert(PathBuf::from("/music/c.flac"), tags("C"));
        app.queue_stats(&state);
        assert_eq!(app.queue_stats.computed, 3);
    }

    /// The screen as one string per row, for checking what a frame shows.
    fn screen_rows(app: &mut App) -> Vec<String> {
        let state = app.player.state();
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
        terminal
            .draw(|frame| views::render(frame, app, &state))
            .unwrap();
        let buffer = terminal.backend().buffer();
        let width = buffer.area.width as usize;
        buffer
            .content()
            .chunks(width)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect())
            .collect()
    }

    #[test]
    fn a_long_queue_draws_the_rows_around_the_cursor() {
        let mut app = App::with_library(test_player(), None);
        let items: Vec<QueueItem> = (0..200)
            .map(|i| QueueItem::File {
                path: PathBuf::from(format!("/music/track-{i:03}.flac")),
            })
            .collect();
        app.player
            .send_blocking(Command::QueueAdd(items))
            .expect("queue add");
        press(&mut app, KeyCode::Char(']'));

        app.queue_cursor.set(150, 200);
        let rows = screen_rows(&mut app);
        assert!(
            rows.iter()
                .any(|r| r.contains("track-150") && r.contains("151")),
            "the selected track shows its row number 151"
        );
        assert!(
            !rows.iter().any(|r| r.contains("track-000")),
            "the first row has scrolled out of view"
        );

        app.queue_cursor.set(0, 200);
        let rows = screen_rows(&mut app);
        assert!(
            rows.iter()
                .any(|r| r.contains("track-000") && r.contains("  1 ")),
            "back at the top, row 1 is drawn first"
        );
        assert!(!rows.iter().any(|r| r.contains("track-150")));
    }

    #[test]
    #[ignore]
    fn perf_queue_render_2000() {
        let mut app = App::with_library(test_player(), None);
        let items: Vec<QueueItem> = (0..2000)
            .map(|i| QueueItem::File {
                path: PathBuf::from(format!("/music/{i}.flac")),
            })
            .collect();
        app.player
            .send_blocking(Command::QueueAdd(items))
            .expect("queue add");
        press(&mut app, KeyCode::Char(']'));
        assert!(app.queue_open, "] should open the queue drawer");

        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 40)).unwrap();
        let state = app.player.state();
        assert_eq!(state.queue.len(), 2000);

        const FRAMES: u32 = 100;
        let start = Instant::now();
        for _ in 0..FRAMES {
            terminal
                .draw(|frame| views::render(frame, &mut app, &state))
                .unwrap();
        }
        let mean_us = start.elapsed().as_secs_f64() * 1e6 / f64::from(FRAMES);
        println!("PERF perf_queue_render_2000: {mean_us:.1} µs");
    }

    #[test]
    fn enter_installs_the_offered_version_and_then_asks_to_restart() {
        let fake = Arc::new(FakeUpdates::offering("9.9.9"));
        let mut app = app_offering(fake.clone());
        app.open_update();
        assert_eq!(app.update_step, UpdateStep::Offer);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.update_step, UpdateStep::Installing);
        wait_for_install(&mut app);
        assert_eq!(app.update_step, UpdateStep::Done);
        assert_eq!(fake.installs.lock().unwrap().as_slice(), ["9.9.9"]);
    }

    #[test]
    fn a_failed_install_shows_the_error() {
        let fake = FakeUpdates::offering("9.9.9");
        *fake.install_result.lock().unwrap() = Err("boom".into());
        let mut app = app_offering(Arc::new(fake));
        app.open_update();
        press(&mut app, KeyCode::Enter);
        wait_for_install(&mut app);
        assert_eq!(app.update_step, UpdateStep::Failed("boom".into()));
        assert!(rendered(&mut app).contains("boom"));
    }

    #[test]
    fn a_copy_that_cannot_install_closes_on_enter_without_installing() {
        let mut fake = FakeUpdates::offering("9.9.9");
        fake.installable = false;
        let fake = Arc::new(fake);
        let mut app = app_offering(fake.clone());
        app.open_update();
        assert_eq!(app.update_step, UpdateStep::NotInstallable);
        let text = rendered(&mut app);
        assert!(text.contains("rebuild it"));
        assert!(text.contains("not installed by the Znicz installer"));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.modal, Modal::None);
        assert!(fake.installs.lock().unwrap().is_empty());
    }

    #[test]
    fn enter_after_done_restarts_when_the_player_is_idle() {
        let mut app = app_offering(Arc::new(FakeUpdates::offering("9.9.9")));
        app.open_update();
        app.update_step = UpdateStep::Done;
        press(&mut app, KeyCode::Enter);
        assert!(app.should_quit);
        assert_eq!(app.outcome, RunOutcome::Restart { resume: None });
    }

    #[test]
    fn esc_after_done_closes_the_modal_and_forgets_the_update() {
        let mut app = app_offering(Arc::new(FakeUpdates::offering("9.9.9")));
        app.open_update();
        app.update_step = UpdateStep::Done;
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.modal, Modal::None);
        assert!(app.update.is_none());
        assert!(!app.should_quit);
    }

    #[test]
    fn restart_asks_about_the_player_only_when_it_has_a_queue_and_is_not_stopped() {
        use PlaybackStatus::*;
        assert!(!restart_asks_about_player(Stopped, 0));
        assert!(!restart_asks_about_player(Stopped, 3));
        assert!(!restart_asks_about_player(Playing, 0));
        assert!(restart_asks_about_player(Playing, 3));
        assert!(restart_asks_about_player(Paused, 3));
    }

    #[test]
    fn enter_while_the_player_plays_restarts_it_with_resume() {
        let mut app = app_offering(Arc::new(FakeUpdates::offering("9.9.9")));
        app.open_update();
        app.update_step = UpdateStep::PlayerPlaying;
        let index = app.player.state().queue_position;
        press(&mut app, KeyCode::Enter);
        assert!(app.should_quit);
        assert!(matches!(
            app.outcome,
            RunOutcome::Restart { resume: Some(Resume { index: i, .. }) } if i == index
        ));
    }

    #[test]
    fn esc_while_the_player_plays_restarts_without_touching_it() {
        let mut app = app_offering(Arc::new(FakeUpdates::offering("9.9.9")));
        app.open_update();
        app.update_step = UpdateStep::PlayerPlaying;
        press(&mut app, KeyCode::Esc);
        assert!(app.should_quit);
        assert_eq!(app.outcome, RunOutcome::Restart { resume: None });
    }

    #[test]
    fn the_update_title_names_the_version() {
        let mut app = app_offering(Arc::new(FakeUpdates::offering("9.9.9")));
        app.open_update();
        assert!(rendered(&mut app).contains("Update to 9.9.9"));
    }

    fn click(app: &mut App, column: u16, row: u16) {
        app.on_mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        });
    }

    #[test]
    fn the_close_button_keeps_an_install_running_modal_open() {
        let mut app = app_offering(Arc::new(FakeUpdates::offering("9.9.9")));
        app.open_update();
        app.hits.close = Some(Rect::new(10, 10, 3, 1));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.update_step, UpdateStep::Installing);
        click(&mut app, 11, 10);
        assert_eq!(app.modal, Modal::Update);
        assert_eq!(app.update_step, UpdateStep::Installing);
    }

    #[test]
    fn the_close_button_still_closes_the_update_modal_when_not_installing() {
        let mut app = app_offering(Arc::new(FakeUpdates::offering("9.9.9")));
        app.open_update();
        app.hits.close = Some(Rect::new(10, 10, 3, 1));
        click(&mut app, 11, 10);
        assert_eq!(app.modal, Modal::None);
    }

    #[test]
    fn reopening_the_update_modal_keeps_a_running_install_and_a_done_one() {
        let mut app = app_offering(Arc::new(FakeUpdates::offering("9.9.9")));
        app.open_update();
        press(&mut app, KeyCode::Enter);
        app.modal = Modal::None;
        app.open_update();
        assert_eq!(app.update_step, UpdateStep::Installing);

        app.update_step = UpdateStep::Done;
        app.modal = Modal::None;
        app.open_update();
        assert_eq!(app.update_step, UpdateStep::Done);
    }

    #[test]
    fn an_install_that_ends_with_the_modal_closed_is_announced_in_a_toast() {
        let mut app = app_offering(Arc::new(FakeUpdates::offering("9.9.9")));
        app.open_update();
        press(&mut app, KeyCode::Enter);
        app.modal = Modal::None;
        wait_for_install(&mut app);
        assert!(
            toast_texts(&app)
                .iter()
                .any(|t| t == "Znicz 9.9.9 installed · ? then u to restart"),
            "{:?}",
            toast_texts(&app)
        );
    }

    #[test]
    fn a_failed_install_with_the_modal_closed_shows_an_error_toast() {
        let fake = FakeUpdates::offering("9.9.9");
        *fake.install_result.lock().unwrap() = Err("boom".into());
        let mut app = app_offering(Arc::new(fake));
        app.open_update();
        press(&mut app, KeyCode::Enter);
        app.modal = Modal::None;
        wait_for_install(&mut app);
        assert!(
            toast_texts(&app).iter().any(|t| t == "Update failed: boom"),
            "{:?}",
            toast_texts(&app)
        );
    }

    #[test]
    fn ctrl_c_does_not_quit_while_an_install_runs() {
        let mut app = app_offering(Arc::new(FakeUpdates::offering("9.9.9")));
        app.open_update();
        press(&mut app, KeyCode::Enter);
        app.on_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert!(!app.should_quit);
        assert_eq!(app.update_step, UpdateStep::Installing);
    }

    #[test]
    fn ctrl_c_still_quits_from_the_update_modal_when_idle() {
        let mut app = app_offering(Arc::new(FakeUpdates::offering("9.9.9")));
        app.open_update();
        app.on_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert!(app.should_quit);
    }

    #[test]
    fn the_hint_is_read_once_when_the_modal_opens() {
        let mut fake = FakeUpdates::offering("9.9.9");
        fake.installable = false;
        let mut app = app_offering(Arc::new(fake));
        assert!(app.update_hint.is_empty());
        app.open_update();
        assert_eq!(app.update_step, UpdateStep::NotInstallable);
        assert_eq!(app.update_hint, "rebuild it");
    }

    #[test]
    fn the_wheel_scrolls_the_update_notes() {
        let mut app = app_offering(Arc::new(FakeUpdates::offering("9.9.9")));
        app.open_update();
        app.on_mouse(MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: 0,
            row: 0,
            modifiers: KeyModifiers::NONE,
        });
        assert_eq!(app.update_scroll, 1);
    }
}
