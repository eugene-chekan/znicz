//! The keymap, written down once.
//!
//! One table holds every key that has a footer hint or a help row. The footer
//! hints and the help overlay are derived from it (see `keys.rs`), and
//! `action_for` finds the action a key sends in a context. Dispatch still
//! lives in `app`; later steps move it onto this table.

use crate::keys::{Binding, Context};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// What a key does, named for the thing it does in its owning context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    // Everywhere
    Quit,
    OpenHelp,
    ToggleStage,
    OpenLibrary,
    OpenPlaylists,
    OpenRadio,
    OpenSpotify,
    OpenDevices,
    OpenMessages,
    OpenSettings,
    ToggleSpotifyMode,
    ToggleQueue,
    FocusNext,
    FocusPrevious,
    Back,
    Close,
    PlayPause,
    Stop,
    NextTrack,
    PreviousTrack,
    SeekBackward5,
    SeekForward5,
    SeekBackward30,
    SeekForward30,
    VolumeUp,
    VolumeDown,
    Mute,
    CycleRepeat,
    ToggleShuffle,
    ReloadList,
    PanTitleLeft,
    PanTitleRight,
    MoveDown,
    MoveUp,
    PageDown,
    PageUp,
    HalfPageDown,
    HalfPageUp,
    First,
    Last,
    ColumnLeft,
    ColumnRight,
    MoveRowUp,
    MoveRowDown,
    Mark,
    ExtendMarkUp,
    ExtendMarkDown,
    DropMarks,
    AddToQueue,
    AddAllToQueue,
    AddToPlaylist,
    JumpToPlaying,
    Remove,
    Clear,
    Confirm,
    Cancel,
    CompleteFolder,
    NextField,
    PreviousField,
    // Library
    Activate,
    LibrarySearch,
    AddFolder,
    RescanLibrary,
    SearchSubmit,
    SearchCancel,
    // Queue
    QueueRemove,
    QueueClear,
    QueuePlayRow,
    // Playlists
    PlaylistPlay,
    PlaylistOpen,
    PlaylistNew,
    PlaylistRename,
    PlaylistCopy,
    PlaylistDelete,
    PlaylistRowPlay,
    PlaylistRowDelete,
    // Radio
    RadioPlay,
    RadioNew,
    RadioEdit,
    RadioCopy,
    RadioDelete,
    RadioReload,
    // Devices, messages, help, update
    UseDevice,
    RescanDevices,
    ClearMessages,
    FilterHelp,
    KeepFilter,
    ClearFilter,
    CloseHelp,
    CheckUpdates,
    // Settings
    SettingsChange,
    SettingsPrevious,
    SettingsNext,
    SettingsRemoveFolder,
    LoginCopy,
    LoginPaste,
    LoginCancel,
    // Sidebar
    SidebarOpen,
    // Spotify
    SpotifyActivate,
    SpotifyOpen,
    SpotifyBack,
    SpotifySearch,
    SpotifyQueueAdd,
    SpotifyQueueToggle,
    LibraryOnlyRefused,
    SpotifyLeave,
    SpotifyPageDown,
    SpotifyPageUp,
}

/// Where a help row is drawn: a section of the overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Playback,
    Navigation,
    /// An area's section; the title is the help section title.
    Area(&'static str),
}

/// One key: what it does, and the footer hint and help row it shows.
///
/// `contexts` are where the key acts today, and only there. The footer hint
/// shows in every context of an entry that has a hint. A key that acts in more
/// contexts than its hint shows in gets a second, dispatch-only entry (same
/// action, no hint, no help) for the rest.
#[derive(Debug)]
pub struct Entry {
    /// Where the key acts.
    pub contexts: &'static [Context],
    /// The key a hint sends. Hints use NONE modifiers, except `Alt-↑↓ move`.
    pub key: KeyEvent,
    pub action: Action,
    /// Footer label, shown in every context of this entry.
    pub hint: Option<&'static str>,
    /// Help row, on exactly one entry per row.
    pub help: Option<(Group, Binding)>,
}

const fn ent(
    contexts: &'static [Context],
    key: KeyEvent,
    action: Action,
    hint: Option<&'static str>,
    help: Option<(Group, Binding)>,
) -> Entry {
    Entry {
        contexts,
        key,
        action,
        hint,
        help,
    }
}

const fn ch(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
}

const fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

const fn with(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
    KeyEvent::new(code, modifiers)
}

const fn row(group: Group, keys: &'static str, action: &'static str) -> Option<(Group, Binding)> {
    Some((group, Binding { keys, action }))
}

const PLAYBACK_G: Group = Group::Playback;
// Digits and the sidebar's switching rows. Task 9 gives them their own tab.
const SWITCH_G: Group = Group::Playback;
const NAV_G: Group = Group::Navigation;
const LIBRARY_G: Group = Group::Area("Library");
const QUEUE_G: Group = Group::Area("Queue");
const PLAYLISTS_G: Group = Group::Area("Playlists");
const PLAYVIEW_G: Group = Group::Area("Playlist view");
const RADIO_G: Group = Group::Area("Radio");
const DEVICES_G: Group = Group::Area("Devices");
const SETTINGS_G: Group = Group::Area("Settings");
const STAGE_G: Group = Group::Area("Stage");
const MESSAGES_G: Group = Group::Area("Messages");
const HELP_G: Group = Group::Area("Help");
const SPOTIFY_G: Group = Group::Area("Spotify");

/// Every context where keys are actions (the rest take typed text).
pub const KEY_CONTEXTS: &[Context] = &[
    Context::Library,
    Context::LibraryTree,
    Context::Queue,
    Context::Devices,
    Context::Settings,
    Context::Sidebar,
    Context::SettingsLogin,
    Context::Stage,
    Context::Playlists,
    Context::PlaylistView,
    Context::PlaylistPicker,
    Context::Radio,
    Context::Messages,
    Context::Update,
    Context::Help,
    Context::SpotifyBrowse,
    Context::SpotifyStage,
    Context::SpotifyQueue,
    Context::SpotifyDevices,
];

/// Contexts where a prompt or filter takes typed keys; only its control keys are entries.
pub const TEXT_CONTEXTS: &[Context] = &[
    Context::Search,
    Context::FolderPrompt,
    Context::Prompt,
    Context::StationPrompt,
    Context::SettingsPrompt,
    Context::HelpFilter,
    Context::SpotifySearch,
];

/// Ctrl-c quits here: every key context, and the Settings value prompt, whose
/// typed keys are text but which takes Ctrl keys (they reach `on_control_key`).
const CTRL_C_CONTEXTS: &[Context] = &[
    Context::Library,
    Context::LibraryTree,
    Context::Queue,
    Context::Devices,
    Context::Settings,
    Context::Sidebar,
    Context::SettingsLogin,
    Context::SettingsPrompt,
    Context::Stage,
    Context::Playlists,
    Context::PlaylistView,
    Context::PlaylistPicker,
    Context::Radio,
    Context::Messages,
    Context::Update,
    Context::Help,
    Context::SpotifyBrowse,
    Context::SpotifyStage,
    Context::SpotifyQueue,
    Context::SpotifyDevices,
];

// Context sets. Each one lists where a key acts today, so an entry never
// claims a context whose handler ignores the key.
const LIB: &[Context] = &[Context::Library, Context::LibraryTree];
const TREE: &[Context] = &[Context::LibraryTree];
const SPACE_HINT: &[Context] = &[
    Context::Library,
    Context::LibraryTree,
    Context::Stage,
    Context::SpotifyBrowse,
    Context::SpotifyStage,
];
const STAGE_BOTH: &[Context] = &[Context::Stage, Context::SpotifyStage];
const SPOTIFY_NO_DEVICES: &[Context] = &[
    Context::SpotifyBrowse,
    Context::SpotifyStage,
    Context::SpotifyQueue,
];
/// Where the global keys act: every key context whose handler passes an
/// unlisted key on. Help, Update and the playlist picker return early. The
/// Settings login panel passes them on too: `?` opens help there today.
const GLOBAL: &[Context] = &[
    Context::Library,
    Context::LibraryTree,
    Context::Queue,
    Context::Devices,
    Context::Settings,
    Context::Sidebar,
    Context::SettingsLogin,
    Context::Stage,
    Context::Playlists,
    Context::PlaylistView,
    Context::Radio,
    Context::Messages,
    Context::SpotifyBrowse,
    Context::SpotifyStage,
    Context::SpotifyQueue,
    Context::SpotifyDevices,
];
/// Shift Left/Right seek here. Settings and its tab bar take them as the plain
/// arrows, so they are left out. The Spotify device list does nothing with them.
const GLOBAL_ARROWS: &[Context] = &[
    Context::Library,
    Context::LibraryTree,
    Context::Queue,
    Context::Devices,
    Context::SettingsLogin,
    Context::Stage,
    Context::Playlists,
    Context::PlaylistView,
    Context::Radio,
    Context::Messages,
    Context::SpotifyBrowse,
    Context::SpotifyStage,
    Context::SpotifyQueue,
];
/// Alt Left/Right pan the titles here. Spotify takes no Alt arrows, so it is left out.
const PAN_ARROWS: &[Context] = &[
    Context::Library,
    Context::LibraryTree,
    Context::Queue,
    Context::Devices,
    Context::SettingsLogin,
    Context::Stage,
    Context::Playlists,
    Context::PlaylistView,
    Context::Radio,
    Context::Messages,
];
/// Global playback keys (`p`, the volume keys, `m`, `z`) without the Spotify device
/// list, which takes none of them.
const GLOBAL_NO_SPOTIFY_DEVICES: &[Context] = &[
    Context::Library,
    Context::LibraryTree,
    Context::Queue,
    Context::Devices,
    Context::Settings,
    Context::Sidebar,
    Context::SettingsLogin,
    Context::Stage,
    Context::Playlists,
    Context::PlaylistView,
    Context::Radio,
    Context::Messages,
    Context::SpotifyBrowse,
    Context::SpotifyStage,
    Context::SpotifyQueue,
];
/// Global keys without the Spotify contexts (Spotify has its own `,`, `s`, `]`).
const NO_SPOTIFY: &[Context] = &[
    Context::Library,
    Context::LibraryTree,
    Context::Queue,
    Context::Devices,
    Context::Settings,
    Context::Sidebar,
    Context::SettingsLogin,
    Context::Stage,
    Context::Playlists,
    Context::PlaylistView,
    Context::Radio,
    Context::Messages,
];
/// Where Tab and Shift-Tab move focus between the sidebar and the main area. Stage has
/// no sidebar, and Spotify's stage, queue and device list take no Tab.
const TAB_FOCUS: &[Context] = &[
    Context::Library,
    Context::LibraryTree,
    Context::Queue,
    Context::Devices,
    Context::Settings,
    Context::Sidebar,
    Context::Playlists,
    Context::PlaylistView,
    Context::Radio,
    Context::Messages,
    Context::SpotifyBrowse,
    Context::SpotifyQueue,
    Context::SpotifyDevices,
];
/// Plain Left/Right seek here. Settings takes them for its rows.
/// The Spotify device list takes neither.
const NO_SETTINGS_ROWS: &[Context] = &[
    Context::Library,
    Context::LibraryTree,
    Context::Queue,
    Context::Devices,
    Context::SettingsLogin,
    Context::Stage,
    Context::Playlists,
    Context::PlaylistView,
    Context::Radio,
    Context::Messages,
    Context::SpotifyBrowse,
    Context::SpotifyStage,
    Context::SpotifyQueue,
];
/// Where `e` cycles repeat: every context that takes the playback keys, the playlist
/// and radio lists included. The Spotify device list takes no `e`.
const REPEAT_CONTEXTS: &[Context] = &[
    Context::Library,
    Context::LibraryTree,
    Context::Queue,
    Context::Devices,
    Context::Settings,
    Context::Sidebar,
    Context::SettingsLogin,
    Context::Stage,
    Context::Playlists,
    Context::PlaylistView,
    Context::Radio,
    Context::Messages,
    Context::SpotifyBrowse,
    Context::SpotifyStage,
    Context::SpotifyQueue,
];
/// Global keys without the Spotify browser, queue and devices (`]` is Spotify's queue there).
/// Spotify's transport takes `]` in its stage, and its device list takes every key.
const NO_BROWSE_QUEUE: &[Context] = &[
    Context::Library,
    Context::LibraryTree,
    Context::Queue,
    Context::Devices,
    Context::Settings,
    Context::Sidebar,
    Context::SettingsLogin,
    Context::Stage,
    Context::Playlists,
    Context::PlaylistView,
    Context::Radio,
    Context::Messages,
];
/// Dispatch-only: `Space` plays or pauses where its hint is not shown. The login
/// panel passes it on, so it reaches the playback keys.
const SPACE_DISPATCH: &[Context] = &[
    Context::Sidebar,
    Context::Queue,
    Context::Devices,
    Context::Playlists,
    Context::PlaylistView,
    Context::Radio,
    Context::Messages,
    Context::SettingsLogin,
];
/// Dispatch-only: `n` skips where its hint is not shown. Every list page takes it, the
/// playlist and radio lists included, since their new and edit keys are `N` and `R`.
const NEXT_DISPATCH: &[Context] = &[
    Context::Library,
    Context::LibraryTree,
    Context::Queue,
    Context::Devices,
    Context::Settings,
    Context::Sidebar,
    Context::SettingsLogin,
    Context::Messages,
    Context::Playlists,
    Context::PlaylistView,
    Context::Radio,
];
/// `j`, `k`, `g`, `G`, Up and Down: the list panes, the sidebar, help (which scrolls
/// with them), Spotify's browser, and Settings. The Spotify device list has its own
/// `j`, `k`, Up and Down entries.
const NAV_HELP: &[Context] = &[
    Context::Library,
    Context::LibraryTree,
    Context::Queue,
    Context::Sidebar,
    Context::Playlists,
    Context::PlaylistView,
    Context::PlaylistPicker,
    Context::Radio,
    Context::Devices,
    Context::Messages,
    Context::Settings,
    Context::SettingsLogin,
    Context::Help,
    Context::SpotifyBrowse,
];
/// Alt-↑ and Alt-↓ move the cursor where the queue and the playlist view do not take them.
const STEP_ALT: &[Context] = &[
    Context::Library,
    Context::LibraryTree,
    Context::Playlists,
    Context::Radio,
    Context::Devices,
    Context::Messages,
    Context::Settings,
    Context::SettingsLogin,
];
/// Shift-↑ and Shift-↓ move the cursor where marking does not take them (marking takes
/// them in the library and the queue, and the playlist view takes them).
const STEP_SHIFT: &[Context] = &[
    Context::Playlists,
    Context::Radio,
    Context::Devices,
    Context::Messages,
    Context::Settings,
    Context::SettingsLogin,
];
/// PgUp and PgDn page the lists, Settings, the login panel, help and the Update
/// modal's scroll. Spotify's browser pages on its own.
const NAV_PAGE: &[Context] = &[
    Context::Library,
    Context::LibraryTree,
    Context::Queue,
    Context::Devices,
    Context::Settings,
    Context::SettingsLogin,
    Context::Playlists,
    Context::PlaylistView,
    Context::Radio,
    Context::Messages,
    Context::Help,
    Context::Update,
];
/// Dispatch-only: `v` toggles the stage where its hint is not shown.
const TOGGLE_STAGE_DISPATCH: &[Context] = &[
    Context::Library,
    Context::LibraryTree,
    Context::Queue,
    Context::Devices,
    Context::Settings,
    Context::Sidebar,
    Context::SettingsLogin,
    Context::Playlists,
    Context::PlaylistView,
    Context::Radio,
    Context::Messages,
    Context::SpotifyBrowse,
    Context::SpotifyQueue,
    Context::SpotifyDevices,
];
/// `h` and `l` move between columns and levels in the library, the queue and Messages.
/// The playlist and radio lists have their own `l` and `h`; Spotify's browser takes
/// them for its own, and its queue and device list do nothing with them.
const NAV_LIST: &[Context] = &[
    Context::Library,
    Context::LibraryTree,
    Context::Queue,
    Context::Messages,
];
/// Ctrl-d and Ctrl-u page the lists, Settings (its cursor), the Spotify browser,
/// and help, which scrolls half a page. The Spotify queue drawer blocks paging, and
/// the Spotify device list would page the library behind its popup, so it is left out.
const NAV_CTRL: &[Context] = &[
    Context::Library,
    Context::LibraryTree,
    Context::Queue,
    Context::Devices,
    Context::Settings,
    Context::SettingsLogin,
    Context::SettingsPrompt,
    Context::Playlists,
    Context::PlaylistView,
    Context::Radio,
    Context::Messages,
    Context::SpotifyBrowse,
    Context::Help,
];

/// Update's scroll keys (j, k, the arrows) in the steps that scroll. Its
/// Enter and Esc depend on the step, so the handler keeps those guards.
const UPDATE_SCROLL: &[Context] = &[Context::Update];

/// The table. Hints and help rows are listed in the order they must appear:
/// a context's footer hints in table order, an area's help rows in table order.
/// Playback rows follow the old global order. Keep the layout: one entry per line.
#[rustfmt::skip]
pub const TABLE: &[Entry] = &[
    // Dispatch-only: the same key and action as a hint entry below, for the
    // contexts where that hint is not shown. No hint, no help row.
    ent(SPACE_DISPATCH, ch(' '), Action::PlayPause, None, None),
    ent(NEXT_DISPATCH, ch('n'), Action::NextTrack, None, None),
    ent(TOGGLE_STAGE_DISPATCH, ch('v'), Action::ToggleStage, None, None),
    // Digits open their sidebar entries in every context. `1` carries the help row for all seven.
    ent(GLOBAL, ch('2'), Action::OpenPlaylists, None, None),
    ent(GLOBAL, ch('3'), Action::OpenRadio, None, None),
    ent(GLOBAL, ch('4'), Action::OpenSpotify, None, None),
    ent(GLOBAL, ch('5'), Action::OpenDevices, None, None),
    ent(GLOBAL, ch('6'), Action::OpenMessages, None, None),
    ent(GLOBAL, ch('7'), Action::OpenSettings, None, None),
    ent(GLOBAL, ch('i'), Action::ToggleStage, None, None),
    ent(&[Context::Library, Context::LibraryTree, Context::Queue, Context::Stage], ch('O'), Action::ToggleSpotifyMode, None, None),
    ent(GLOBAL_NO_SPOTIFY_DEVICES, ch('='), Action::VolumeUp, None, None),
    ent(GLOBAL_NO_SPOTIFY_DEVICES, ch('-'), Action::VolumeDown, None, None),
    ent(GLOBAL_NO_SPOTIFY_DEVICES, ch('_'), Action::VolumeDown, None, None),
    ent(NO_SETTINGS_ROWS, key(KeyCode::Left), Action::SeekBackward5, None, None),
    ent(GLOBAL_ARROWS, with(KeyCode::Left, KeyModifiers::SHIFT), Action::SeekBackward30, None, None),
    ent(PAN_ARROWS, with(KeyCode::Right, KeyModifiers::ALT), Action::PanTitleRight, None, None),
    ent(NAV_HELP, ch('G'), Action::Last, None, None),
    ent(NAV_HELP, key(KeyCode::Home), Action::First, None, None),
    ent(NAV_HELP, key(KeyCode::End), Action::Last, None, None),
    ent(NAV_HELP, key(KeyCode::Up), Action::MoveUp, None, None),
    ent(NAV_HELP, key(KeyCode::Down), Action::MoveDown, None, None),
    ent(STEP_ALT, with(KeyCode::Up, KeyModifiers::ALT), Action::MoveUp, None, None),
    ent(STEP_ALT, with(KeyCode::Down, KeyModifiers::ALT), Action::MoveDown, None, None),
    ent(STEP_SHIFT, with(KeyCode::Up, KeyModifiers::SHIFT), Action::MoveUp, None, None),
    ent(STEP_SHIFT, with(KeyCode::Down, KeyModifiers::SHIFT), Action::MoveDown, None, None),
    ent(NAV_PAGE, key(KeyCode::PageUp), Action::PageUp, None, None),
    ent(NAV_PAGE, key(KeyCode::PageDown), Action::PageDown, None, None),
    ent(&[Context::Queue], with(KeyCode::Down, KeyModifiers::ALT), Action::MoveRowDown, None, None),
    // Esc: `on_esc` decides what it does; these say where Esc is taken.
    ent(&[Context::Queue], key(KeyCode::Esc), Action::Back, None, None),
    ent(&[Context::SpotifyBrowse], key(KeyCode::Esc), Action::SpotifyBack, None, None),
    ent(&[Context::SpotifyStage, Context::SpotifyQueue], key(KeyCode::Esc), Action::Back, None, None),
    ent(CTRL_C_CONTEXTS, with(KeyCode::Char('c'), KeyModifiers::CONTROL), Action::Quit, None, None),
    ent(NAV_CTRL, with(KeyCode::Char('u'), KeyModifiers::CONTROL), Action::HalfPageUp, None, None),
    // Playback and Library
    ent(SPACE_HINT, ch(' '), Action::PlayPause, Some("Space pause"), row(PLAYBACK_G, "Space", "play / pause")),
    ent(LIB, ch('/'), Action::LibrarySearch, Some("/ search"), row(LIBRARY_G, "/", "search the library")),
    ent(LIB, key(KeyCode::Enter), Action::Activate, None, row(LIBRARY_G, "Enter", "replace the queue and play from here")),
    ent(LIB, ch('a'), Action::AddToQueue, Some("a add"), row(LIBRARY_G, "a", "add marked tracks, or the selection")),
    ent(TREE, ch('l'), Action::ColumnRight, Some("l expand"), None),
    // Same key and action as the Playback `]` row; split so this hint sits before `P` in the footer.
    ent(LIB, ch(']'), Action::ToggleQueue, Some("] queue"), None),
    ent(NO_SPOTIFY, ch('s'), Action::Stop, None, row(PLAYBACK_G, "s", "stop")),
    ent(STAGE_BOTH, ch('n'), Action::NextTrack, Some("n next"), row(PLAYBACK_G, "n", "next track")),
    ent(GLOBAL_NO_SPOTIFY_DEVICES, ch('p'), Action::PreviousTrack, None, row(PLAYBACK_G, "p", "previous track")),
    ent(LIB, ch('A'), Action::AddAllToQueue, None, row(LIBRARY_G, "A", "add everything listed")),
    ent(LIB, ch('x'), Action::Mark, None, row(LIBRARY_G, "x", "mark / unmark the track or album")),
    ent(LIB, with(KeyCode::Up, KeyModifiers::SHIFT), Action::ExtendMarkUp, None, row(LIBRARY_G, "Shift-↑ / Shift-↓", "mark while moving")),
    // Dispatch-only: Shift-↓ marks too; its help row is the Shift-↑ one above.
    ent(LIB, with(KeyCode::Down, KeyModifiers::SHIFT), Action::ExtendMarkDown, None, None),
    ent(LIB, ch('X'), Action::DropMarks, None, row(LIBRARY_G, "X", "drop all marks")),
    ent(LIB, ch('L'), Action::AddToPlaylist, None, row(LIBRARY_G, "L", "add to a playlist")),
    ent(LIB, ch('J'), Action::JumpToPlaying, None, row(LIBRARY_G, "J", "jump to the playing track")),
    ent(LIB, ch('F'), Action::AddFolder, Some("F add folder"), row(LIBRARY_G, "F", "add a music folder")),
    ent(LIB, with(KeyCode::Char('r'), KeyModifiers::CONTROL), Action::RescanLibrary, None, row(LIBRARY_G, "Ctrl-r", "rescan music folders")),
    ent(LIB, key(KeyCode::Esc), Action::Back, None, row(LIBRARY_G, "Esc", "drop marks, or back one browse level")),
    ent(NO_SETTINGS_ROWS, key(KeyCode::Right), Action::SeekForward5, None, row(PLAYBACK_G, "→ / ←", "seek 5s")),
    ent(GLOBAL_ARROWS, with(KeyCode::Right, KeyModifiers::SHIFT), Action::SeekForward30, None, row(PLAYBACK_G, "Shift-→ / Shift-←", "seek 30s")),
    ent(GLOBAL_NO_SPOTIFY_DEVICES, ch('+'), Action::VolumeUp, None, row(PLAYBACK_G, "+ / -", "volume up / down")),
    ent(GLOBAL_NO_SPOTIFY_DEVICES, ch('m'), Action::Mute, None, row(PLAYBACK_G, "m", "mute")),
    ent(REPEAT_CONTEXTS, ch('e'), Action::CycleRepeat, None, row(PLAYBACK_G, "e", "repeat: off, all, one")),
    ent(GLOBAL_NO_SPOTIFY_DEVICES, ch('z'), Action::ToggleShuffle, None, row(PLAYBACK_G, "z", "shuffle")),
    ent(NO_BROWSE_QUEUE, ch(']'), Action::ToggleQueue, None, row(PLAYBACK_G, "]", "open / close queue")),
    ent(TAB_FOCUS, key(KeyCode::Tab), Action::FocusNext, None, row(PLAYBACK_G, "Tab", "next area: sidebar, main, queue")),
    ent(TAB_FOCUS, with(KeyCode::BackTab, KeyModifiers::SHIFT), Action::FocusPrevious, None, row(PLAYBACK_G, "Shift-Tab", "previous area")),
    // Some terminals send BackTab without the Shift flag.
    ent(TAB_FOCUS, key(KeyCode::BackTab), Action::FocusPrevious, None, None),
    ent(PAN_ARROWS, with(KeyCode::Left, KeyModifiers::ALT), Action::PanTitleLeft, None, row(PLAYBACK_G, "Alt-← / Alt-→", "pan titles")),
    ent(STAGE_BOTH, ch('v'), Action::ToggleStage, Some("v browse"), row(PLAYBACK_G, "v / i", "now playing (stage)")),
    // Same key and action as the Playback `]` row; split so this hint sits after `v`.
    ent(&[Context::Stage], ch(']'), Action::ToggleQueue, Some("] queue"), None),
    ent(&[Context::Stage], key(KeyCode::Esc), Action::Back, None, row(STAGE_G, "v / i / Esc", "back to browse")),
    ent(GLOBAL, ch('1'), Action::OpenLibrary, None, row(SWITCH_G, "1–7", "go to a sidebar entry")),
    ent(LIB, ch('6'), Action::OpenMessages, Some("6 messages"), None),
    ent(GLOBAL, ch('?'), Action::OpenHelp, None, row(PLAYBACK_G, "?", "this help")),
    ent(GLOBAL, ch('q'), Action::Quit, None, row(PLAYBACK_G, "q", "quit TUI")),
    // Queue
    ent(&[Context::Queue], key(KeyCode::Enter), Action::QueuePlayRow, Some("Enter play"), row(QUEUE_G, "Enter", "play the selected track")),
    ent(&[Context::Queue], ch('d'), Action::QueueRemove, Some("d remove"), row(QUEUE_G, "d / Del", "remove marked rows, or the selected")),
    // Dispatch-only: Del removes too; its help row is the `d / Del` one above.
    ent(&[Context::Queue], key(KeyCode::Delete), Action::QueueRemove, None, None),
    ent(&[Context::Queue], ch('C'), Action::QueueClear, None, row(QUEUE_G, "C", "clear the queue")),
    ent(&[Context::Queue], ch('J'), Action::JumpToPlaying, Some("J jump"), row(QUEUE_G, "J", "jump to the playing track")),
    // Same key and action as the `C` help row above; split so this hint sits after `J`.
    ent(&[Context::Queue], ch('C'), Action::QueueClear, Some("C clear"), None),
    ent(&[Context::Queue], ch(']'), Action::ToggleQueue, Some("] close"), None),
    ent(&[Context::Queue], with(KeyCode::Up, KeyModifiers::ALT), Action::MoveRowUp, None, row(QUEUE_G, "Alt-↑ / Alt-↓", "move the row up / down")),
    ent(&[Context::Queue], ch('x'), Action::Mark, None, row(QUEUE_G, "x", "mark / unmark the row")),
    ent(&[Context::Queue], with(KeyCode::Up, KeyModifiers::SHIFT), Action::ExtendMarkUp, None, row(QUEUE_G, "Shift-↑ / Shift-↓", "mark while moving")),
    // Dispatch-only: Shift-↓ marks too; its help row is the Shift-↑ one above.
    ent(&[Context::Queue], with(KeyCode::Down, KeyModifiers::SHIFT), Action::ExtendMarkDown, None, None),
    ent(&[Context::Queue], ch('X'), Action::DropMarks, None, row(QUEUE_G, "X", "drop all marks")),
    ent(&[Context::Queue], ch('L'), Action::AddToPlaylist, None, row(QUEUE_G, "L", "add to a playlist")),
    // Devices
    ent(&[Context::Devices], key(KeyCode::Enter), Action::UseDevice, Some("Enter select"), row(DEVICES_G, "Enter", "use this output device")),
    ent(&[Context::Devices], with(KeyCode::Char('r'), KeyModifiers::CONTROL), Action::RescanDevices, Some("Ctrl-r rescan"), row(DEVICES_G, "Ctrl-r", "rescan devices")),
    ent(&[Context::Devices], key(KeyCode::Esc), Action::Close, Some("Esc close"), row(DEVICES_G, "Esc", "close")),
    ent(&[Context::SpotifyDevices], key(KeyCode::Enter), Action::UseDevice, Some("Enter select"), None),
    ent(&[Context::SpotifyDevices], key(KeyCode::Esc), Action::Back, Some("Esc back"), None),
    ent(&[Context::SpotifyDevices], with(KeyCode::Char('r'), KeyModifiers::CONTROL), Action::ReloadList, None, row(SPOTIFY_G, "Ctrl-r", "reload the device list")),
    // The sidebar: Enter and `l` open the entry and focus the main area; `j`/`k` move the
    // cursor and open each entry as it lands (Spotify's entry waits for Enter, `l` or `4`).
    ent(&[Context::Sidebar], key(KeyCode::Enter), Action::SidebarOpen, Some("Enter open"), row(NAV_G, "Enter / l", "open the sidebar entry")),
    ent(&[Context::Sidebar], ch('l'), Action::SidebarOpen, None, None),
    ent(&[Context::Sidebar], ch('j'), Action::MoveDown, Some("j/k move"), None),
    ent(&[Context::Sidebar], key(KeyCode::Down), Action::MoveDown, None, None),
    ent(&[Context::Sidebar], ch('k'), Action::MoveUp, None, None),
    ent(&[Context::Sidebar], key(KeyCode::Up), Action::MoveUp, None, None),
    ent(&[Context::Sidebar], key(KeyCode::Esc), Action::Back, Some("Esc back"), row(NAV_G, "Esc", "back to the main area")),
    // g, Home, G and End take the sidebar's ends; they must not reach the main area's cursor.
    ent(&[Context::Sidebar], ch('g'), Action::First, None, None),
    ent(&[Context::Sidebar], key(KeyCode::Home), Action::First, None, None),
    ent(&[Context::Sidebar], ch('G'), Action::Last, None, None),
    ent(&[Context::Sidebar], key(KeyCode::End), Action::Last, None, None),
    // Settings
    // Stands for `Enter / Space`; the table holds Enter only.
    ent(&[Context::Settings], key(KeyCode::Enter), Action::SettingsChange, Some("Enter change"), row(SETTINGS_G, "Enter / Space", "change")),
    // Guarded: the slider's Enter, for the row that takes a typed value.
    ent(&[Context::Settings], key(KeyCode::Enter), Action::SettingsChange, None, row(SETTINGS_G, "Enter on a slider", "type a value")),
    // Dispatch-only: Space changes a row too.
    ent(&[Context::Settings], ch(' '), Action::SettingsChange, None, None),
    ent(&[Context::Settings], ch('h'), Action::SettingsPrevious, Some("h/l choose"), row(SETTINGS_G, "h / l", "choose")),
    // Dispatch-only: the arrows choose too; the h / l help row covers them.
    ent(&[Context::Settings], key(KeyCode::Left), Action::SettingsPrevious, None, None),
    ent(&[Context::Settings], ch('l'), Action::SettingsNext, None, None),
    ent(&[Context::Settings], key(KeyCode::Right), Action::SettingsNext, None, None),
    // Dispatch-only: Shift and Alt arrows change a row as the plain arrows do.
    ent(&[Context::Settings], with(KeyCode::Left, KeyModifiers::SHIFT), Action::SettingsPrevious, None, None),
    ent(&[Context::Settings], with(KeyCode::Left, KeyModifiers::ALT), Action::SettingsPrevious, None, None),
    ent(&[Context::Settings], with(KeyCode::Right, KeyModifiers::SHIFT), Action::SettingsNext, None, None),
    ent(&[Context::Settings], with(KeyCode::Right, KeyModifiers::ALT), Action::SettingsNext, None, None),
    ent(&[Context::Settings], ch('d'), Action::SettingsRemoveFolder, None, row(SETTINGS_G, "d", "remove folder")),
    ent(&[Context::SettingsLogin], ch('c'), Action::LoginCopy, Some("c copy URL"), row(SETTINGS_G, "Login: c", "copy the login URL")),
    ent(&[Context::SettingsLogin], key(KeyCode::Enter), Action::LoginPaste, Some("Enter paste"), row(SETTINGS_G, "Login: Enter", "paste the redirect address")),
    ent(&[Context::SettingsLogin], key(KeyCode::Esc), Action::LoginCancel, Some("Esc cancel"), row(SETTINGS_G, "Login: Esc", "cancel the login")),
    ent(&[Context::Settings], key(KeyCode::Esc), Action::Close, Some("Esc close"), row(SETTINGS_G, "Esc", "close")),
    // Playlists
    ent(&[Context::Playlists], key(KeyCode::Enter), Action::PlaylistPlay, Some("Enter play"), row(PLAYLISTS_G, "Enter", "clear the queue and play")),
    ent(&[Context::Playlists], ch('l'), Action::PlaylistOpen, None, row(PLAYLISTS_G, "l", "open the playlist's rows")),
    ent(&[Context::Playlists], ch('a'), Action::AddToQueue, Some("a add"), row(PLAYLISTS_G, "a", "add to the queue")),
    ent(&[Context::Playlists], ch('N'), Action::PlaylistNew, Some("N new"), row(PLAYLISTS_G, "N", "new (save the queue)")),
    ent(&[Context::Playlists], ch('R'), Action::PlaylistRename, Some("R edit"), row(PLAYLISTS_G, "R", "edit name")),
    ent(&[Context::Playlists], ch('c'), Action::PlaylistCopy, None, row(PLAYLISTS_G, "c", "copy")),
    ent(&[Context::Playlists], ch('d'), Action::PlaylistDelete, Some("d delete"), row(PLAYLISTS_G, "d", "delete")),
    ent(&[Context::Playlists], key(KeyCode::Esc), Action::Close, Some("Esc close"), row(PLAYLISTS_G, "Esc", "close")),
    // Radio
    ent(&[Context::Radio], key(KeyCode::Enter), Action::RadioPlay, Some("Enter play"), row(RADIO_G, "Enter", "clear the queue and play")),
    ent(&[Context::Radio], ch('a'), Action::AddToQueue, Some("a add"), row(RADIO_G, "a", "add to the queue")),
    ent(&[Context::Radio], ch('N'), Action::RadioNew, Some("N new"), row(RADIO_G, "N", "new station")),
    ent(&[Context::Radio], ch('R'), Action::RadioEdit, Some("R edit"), row(RADIO_G, "R", "edit name, URL, and art")),
    ent(&[Context::Radio], ch('c'), Action::RadioCopy, None, row(RADIO_G, "c", "copy")),
    ent(&[Context::Radio], ch('d'), Action::RadioDelete, Some("d delete"), row(RADIO_G, "d", "delete")),
    ent(&[Context::Radio], with(KeyCode::Char('r'), KeyModifiers::CONTROL), Action::RadioReload, None, row(RADIO_G, "Ctrl-r", "reload stations.toml")),
    ent(&[Context::Radio], key(KeyCode::Esc), Action::Close, Some("Esc close"), row(RADIO_G, "Esc", "close")),
    // Playlist view
    ent(&[Context::PlaylistView], key(KeyCode::Enter), Action::PlaylistRowPlay, Some("Enter play"), row(PLAYVIEW_G, "Enter", "clear the queue and play from here")),
    ent(&[Context::PlaylistView], ch('a'), Action::AddToQueue, None, row(PLAYVIEW_G, "a", "add the row or marks to the queue")),
    ent(&[Context::PlaylistView], ch('L'), Action::AddToPlaylist, None, row(PLAYVIEW_G, "L", "add the row or marks to a playlist")),
    ent(&[Context::PlaylistView], ch('J'), Action::JumpToPlaying, Some("J jump"), row(PLAYVIEW_G, "J", "jump to the playing track")),
    ent(&[Context::PlaylistView], ch('h'), Action::Back, None, None),
    ent(&[Context::PlaylistView], ch('A'), Action::AddAllToQueue, None, row(PLAYVIEW_G, "A", "add every row to the queue")),
    ent(&[Context::PlaylistView], ch('d'), Action::PlaylistRowDelete, Some("d delete"), row(PLAYVIEW_G, "d / Del", "delete the row or marks")),
    // Dispatch-only: Del deletes too; its help row is the `d / Del` one above.
    ent(&[Context::PlaylistView], key(KeyCode::Delete), Action::PlaylistRowDelete, None, None),
    ent(&[Context::PlaylistView], with(KeyCode::Down, KeyModifiers::ALT), Action::MoveRowDown, Some("Alt-↑↓ move"), row(PLAYVIEW_G, "Alt-↑↓", "move the row up / down")),
    // Dispatch-only: Alt-↑ moves up too; its help row is the Alt-↑↓ one above.
    ent(&[Context::PlaylistView], with(KeyCode::Up, KeyModifiers::ALT), Action::MoveRowUp, None, None),
    ent(&[Context::PlaylistView], ch('x'), Action::Mark, None, row(PLAYVIEW_G, "x", "mark / unmark the row")),
    ent(&[Context::PlaylistView], with(KeyCode::Up, KeyModifiers::SHIFT), Action::ExtendMarkUp, None, row(PLAYVIEW_G, "Shift-↑ / Shift-↓", "mark while moving")),
    // Dispatch-only: Shift-↓ marks too; its help row is the Shift-↑ one above.
    ent(&[Context::PlaylistView], with(KeyCode::Down, KeyModifiers::SHIFT), Action::ExtendMarkDown, None, None),
    ent(&[Context::PlaylistView], ch('X'), Action::DropMarks, None, row(PLAYVIEW_G, "X", "drop all marks")),
    ent(&[Context::PlaylistView], key(KeyCode::Esc), Action::Back, Some("Esc back"), row(PLAYVIEW_G, "Esc", "drop marks, else back to the list")),
    // Messages
    ent(&[Context::Messages], ch('C'), Action::ClearMessages, Some("C clear"), row(MESSAGES_G, "C", "clear the history")),
    ent(&[Context::Messages], key(KeyCode::Esc), Action::Close, Some("Esc close"), row(MESSAGES_G, "Esc", "close")),
    // Update and help. Update's Enter is a confirm; its step decides what it does.
    ent(&[Context::Update], key(KeyCode::Enter), Action::Confirm, None, None),
    ent(UPDATE_SCROLL, ch('j'), Action::MoveDown, None, None),
    ent(UPDATE_SCROLL, key(KeyCode::Down), Action::MoveDown, None, None),
    ent(UPDATE_SCROLL, ch('k'), Action::MoveUp, None, None),
    ent(UPDATE_SCROLL, key(KeyCode::Up), Action::MoveUp, None, None),
    ent(&[Context::Update], key(KeyCode::Esc), Action::Close, Some("Esc close"), None),
    ent(&[Context::Help], ch('/'), Action::FilterHelp, Some("/ filter"), None),
    ent(&[Context::Help], key(KeyCode::Esc), Action::CloseHelp, Some("Esc close"), None),
    // Dispatch-only: `?` closes help too. Its help row (under Playback) opens it.
    ent(&[Context::Help], ch('?'), Action::CloseHelp, None, None),
    ent(&[Context::Help], ch('q'), Action::CloseHelp, None, None),
    ent(&[Context::Update], ch('q'), Action::Close, None, None),
    ent(&[Context::Help], ch('u'), Action::CheckUpdates, None, row(HELP_G, "u", "check for updates")),
    // Text prompts: typed keys are text, only the control keys are entries
    ent(&[Context::Search], key(KeyCode::Enter), Action::SearchSubmit, Some("Enter search"), None),
    ent(&[Context::FolderPrompt], key(KeyCode::Tab), Action::CompleteFolder, Some("Tab complete"), None),
    ent(&[Context::FolderPrompt], key(KeyCode::Enter), Action::Confirm, Some("Enter scan"), None),
    ent(&[Context::Prompt, Context::StationPrompt, Context::SettingsPrompt], key(KeyCode::Enter), Action::Confirm, Some("Enter save"), None),
    ent(&[Context::PlaylistPicker], key(KeyCode::Enter), Action::Confirm, Some("Enter add"), None),
    ent(&[Context::HelpFilter], key(KeyCode::Enter), Action::KeepFilter, Some("Enter keep"), None),
    ent(&[Context::HelpFilter], key(KeyCode::Esc), Action::ClearFilter, Some("Esc clear"), None),
    ent(&[Context::SpotifySearch], key(KeyCode::Enter), Action::Confirm, Some("Enter search"), None),
    ent(&[Context::Search], key(KeyCode::Esc), Action::SearchCancel, Some("Esc cancel"), None),
    ent(&[Context::FolderPrompt, Context::PlaylistPicker, Context::Prompt, Context::StationPrompt, Context::SettingsPrompt, Context::SpotifySearch], key(KeyCode::Esc), Action::Cancel, Some("Esc cancel"), None),
    ent(&[Context::StationPrompt], key(KeyCode::Tab), Action::NextField, Some("Tab next field"), None),
    // Dispatch-only: Down and Up cycle the station form's fields too.
    ent(&[Context::StationPrompt], key(KeyCode::Down), Action::NextField, None, None),
    ent(&[Context::StationPrompt], key(KeyCode::Up), Action::PreviousField, None, None),
    // Some terminals send BackTab without the Shift flag; others with it.
    ent(&[Context::StationPrompt], key(KeyCode::BackTab), Action::PreviousField, None, None),
    ent(&[Context::StationPrompt], with(KeyCode::BackTab, KeyModifiers::SHIFT), Action::PreviousField, None, None),
    // Spotify
    ent(&[Context::SpotifyBrowse], key(KeyCode::Enter), Action::SpotifyActivate, None, row(SPOTIFY_G, "Enter", "play the highlighted item")),
    ent(&[Context::SpotifyBrowse], ch('l'), Action::SpotifyOpen, None, row(SPOTIFY_G, "l", "open the highlighted item")),
    ent(&[Context::SpotifyBrowse], ch('h'), Action::SpotifyBack, None, row(SPOTIFY_G, "h / Esc", "back one browser level")),
    ent(&[Context::SpotifyBrowse], with(KeyCode::Char('r'), KeyModifiers::CONTROL), Action::ReloadList, None, row(SPOTIFY_G, "Ctrl-r", "reload the list")),
    ent(&[Context::SpotifyBrowse], ch('/'), Action::SpotifySearch, Some("/ search"), row(SPOTIFY_G, "/", "search Spotify")),
    // Same key and action as the `Enter` help row above; split so this hint sits after `/`.
    ent(&[Context::SpotifyBrowse], key(KeyCode::Enter), Action::SpotifyActivate, Some("Enter play"), None),
    ent(&[Context::SpotifyBrowse], ch('a'), Action::SpotifyQueueAdd, Some("a add"), row(SPOTIFY_G, "a", "add the track to Spotify's queue")),
    ent(&[Context::SpotifyBrowse], ch(']'), Action::SpotifyQueueToggle, Some("] queue"), row(SPOTIFY_G, "]", "Spotify's queue: open / close")),
    // Dispatch-only: the stage and the queue drawer add the highlighted track too.
    ent(&[Context::SpotifyStage, Context::SpotifyQueue], ch('a'), Action::SpotifyQueueAdd, None, None),
    ent(&[Context::SpotifyBrowse], key(KeyCode::PageDown), Action::SpotifyPageDown, None, row(SPOTIFY_G, "PgDn / PgUp", "page down / up")),
    // Dispatch-only: PgUp pages up; its help row is the PgDn one above.
    ent(&[Context::SpotifyBrowse], key(KeyCode::PageUp), Action::SpotifyPageUp, None, None),
    ent(SPOTIFY_NO_DEVICES, key(KeyCode::Char(' ')), Action::PlayPause, None, row(SPOTIFY_G, "Space", "pause / resume")),
    ent(SPOTIFY_NO_DEVICES, ch('n'), Action::NextTrack, None, row(SPOTIFY_G, "n / p", "next / previous track")),
    ent(SPOTIFY_NO_DEVICES, key(KeyCode::Right), Action::SeekForward5, None, row(SPOTIFY_G, "← / →", "seek 5s back / forward")),
    ent(SPOTIFY_NO_DEVICES, with(KeyCode::Right, KeyModifiers::SHIFT), Action::SeekForward30, None, row(SPOTIFY_G, "Shift-← / Shift-→", "seek 30s back / forward")),
    ent(SPOTIFY_NO_DEVICES, ch('+'), Action::VolumeUp, None, row(SPOTIFY_G, "+ / -", "volume up / down 1%")),
    ent(SPOTIFY_NO_DEVICES, ch('m'), Action::Mute, None, row(SPOTIFY_G, "m", "mute / restore (50% if none was saved)")),
    ent(SPOTIFY_NO_DEVICES, ch('e'), Action::CycleRepeat, None, row(SPOTIFY_G, "e", "repeat: off, all, one")),
    ent(SPOTIFY_NO_DEVICES, ch('z'), Action::ToggleShuffle, None, row(SPOTIFY_G, "z", "shuffle")),
    ent(SPOTIFY_NO_DEVICES, ch('s'), Action::Stop, None, row(SPOTIFY_G, "s", "stop: refused in Spotify, a toast")),
    // Stands for `A / L / F / J`; only A carries the help row, and the others are dispatch-only.
    ent(SPOTIFY_NO_DEVICES, ch('A'), Action::LibraryOnlyRefused, None, row(SPOTIFY_G, "A / L / F / J", "not in Spotify mode: a toast")),
    ent(SPOTIFY_NO_DEVICES, ch('L'), Action::LibraryOnlyRefused, None, None),
    ent(SPOTIFY_NO_DEVICES, ch('F'), Action::LibraryOnlyRefused, None, None),
    ent(SPOTIFY_NO_DEVICES, ch('J'), Action::LibraryOnlyRefused, None, None),
    ent(&[Context::SpotifyStage], ch(']'), Action::SpotifyQueueToggle, None, None),
    ent(&[Context::SpotifyQueue], ch(']'), Action::SpotifyQueueToggle, Some("] close"), None),
    ent(&[Context::SpotifyBrowse, Context::SpotifyStage], ch('v'), Action::ToggleStage, None, row(SPOTIFY_G, "v / i", "now playing (stage) / browse")),
    ent(SPOTIFY_NO_DEVICES, ch('O'), Action::SpotifyLeave, Some("O znicz"), row(SPOTIFY_G, "O", "leave Spotify mode")),
    // Dispatch-only: the Connect devices page's own moves and its `O`; their help rows are the `j / ↓` and `k / ↑` ones below.
    ent(&[Context::SpotifyDevices], ch('j'), Action::MoveDown, None, None),
    ent(&[Context::SpotifyDevices], ch('k'), Action::MoveUp, None, None),
    ent(&[Context::SpotifyDevices], key(KeyCode::Down), Action::MoveDown, None, None),
    ent(&[Context::SpotifyDevices], key(KeyCode::Up), Action::MoveUp, None, None),
    ent(&[Context::SpotifyDevices], ch('O'), Action::SpotifyLeave, None, None),
    // Navigation, shared by the list panes
    ent(NAV_HELP, ch('j'), Action::MoveDown, None, row(NAV_G, "j / ↓", "down")),
    ent(NAV_HELP, ch('k'), Action::MoveUp, None, row(NAV_G, "k / ↑", "up")),
    ent(NAV_LIST, ch('h'), Action::ColumnLeft, None, row(NAV_G, "h / l", "left / right: column, level, back / into")),
    ent(NAV_LIST, ch('l'), Action::ColumnRight, None, None),
    // Stands for `Ctrl-d / Ctrl-u`; only Ctrl-d is in the table.
    ent(NAV_CTRL, with(KeyCode::Char('d'), KeyModifiers::CONTROL), Action::HalfPageDown, None, row(NAV_G, "Ctrl-d / Ctrl-u", "half page down / up")),
    ent(NAV_HELP, ch('g'), Action::First, None, row(NAV_G, "g / G", "first / last row")),
];

/// Today's intentional clashes. Step 4 of the TUI redesign empties this list.
///
/// A `(context, key)` pair here is allowed to have more than one action in that
/// context, or to mean something other than the shared action of its key. Every
/// entry needs a comment saying why its two meanings agree or never meet.
/// Entries are keyed on `KeyCode` alone, so `(Settings, Left)` also covers
/// Shift-← and Alt-← in that context.
pub const CLASH_ALLOW_LIST: &[(Context, KeyCode)] = &[
    // Settings: Space and ←/→ change the value; playback is not bound here.
    (Context::Settings, KeyCode::Char(' ')),
    (Context::Settings, KeyCode::Left),
    (Context::Settings, KeyCode::Right),
];

/// The action a key sends in a context, from the first table entry that
/// matches. SHIFT is ignored for `KeyCode::Char` on both sides, since terminals
/// send `G` with or without it. Every other key must match exactly.
pub fn action_for(context: Context, key: KeyEvent) -> Option<Action> {
    TABLE
        .iter()
        .find(|e| e.contexts.contains(&context) && same_key(e.key, key))
        .map(|e| e.action)
}

fn same_key(table: KeyEvent, pressed: KeyEvent) -> bool {
    if table.code != pressed.code {
        return false;
    }
    match table.code {
        KeyCode::Char(_) => without_shift(table.modifiers) == without_shift(pressed.modifiers),
        _ => table.modifiers == pressed.modifiers,
    }
}

fn without_shift(modifiers: KeyModifiers) -> KeyModifiers {
    modifiers & !KeyModifiers::SHIFT
}

/// The help rows of one group, in table order.
pub fn help_rows(group: Group) -> Vec<Binding> {
    TABLE
        .iter()
        .filter_map(|e| match e.help {
            Some((g, binding)) if g == group => Some(binding),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::{Context, context_hints};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn every_hint_key_maps_to_an_action_in_its_context() {
        for &c in KEY_CONTEXTS {
            for h in context_hints(c) {
                assert!(action_for(c, h.key).is_some(), "{c:?} hint {}", h.label);
            }
        }
    }

    #[test]
    fn hint_keys_have_no_modifiers_but_the_alt_move_hint() {
        // `Alt-↑↓ move` (Alt-↓) and `Ctrl-r rescan` are the hints that send a modifier.
        assert!(TABLE.iter().filter(|e| e.hint.is_some()).all(|e| {
            e.key.modifiers == KeyModifiers::NONE
                || (e.key.code == KeyCode::Down && e.key.modifiers == KeyModifiers::ALT)
                || (e.key.code == KeyCode::Char('r') && e.key.modifiers == KeyModifiers::CONTROL)
        }));
    }

    #[test]
    fn each_help_row_is_on_exactly_one_entry() {
        let rows: Vec<(Group, Binding)> = TABLE.iter().filter_map(|e| e.help).collect();
        for (group, binding) in &rows {
            let copies = rows
                .iter()
                .filter(|(g, b)| g == group && b == binding)
                .count();
            assert_eq!(
                copies, 1,
                "{group:?} row {:?} / {:?} is on {copies} entries",
                binding.keys, binding.action
            );
        }
    }

    fn shift(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::SHIFT)
    }

    fn alt(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::ALT)
    }

    #[test]
    fn playback_keys_act_in_library_tree_queue_and_stage() {
        for c in [
            Context::Library,
            Context::LibraryTree,
            Context::Queue,
            Context::Stage,
        ] {
            assert_eq!(
                action_for(c, press(KeyCode::Char(' '))),
                Some(Action::PlayPause),
                "{c:?}"
            );
            assert_eq!(
                action_for(c, press(KeyCode::Char('n'))),
                Some(Action::NextTrack),
                "{c:?}"
            );
        }
    }

    #[test]
    fn arrows_plain_alt_and_shift_are_distinct() {
        assert_eq!(
            action_for(Context::Library, press(KeyCode::Left)),
            Some(Action::SeekBackward5)
        );
        assert_eq!(
            action_for(Context::Library, shift(KeyCode::Left)),
            Some(Action::SeekBackward30)
        );
        assert_eq!(
            action_for(Context::Library, alt(KeyCode::Left)),
            Some(Action::PanTitleLeft)
        );
    }

    #[test]
    fn uppercase_letters_match_with_or_without_shift() {
        assert_eq!(
            action_for(Context::Library, press(KeyCode::Char('G'))),
            Some(Action::Last)
        );
        assert_eq!(
            action_for(Context::Library, shift(KeyCode::Char('G'))),
            Some(Action::Last)
        );
    }

    #[test]
    fn ctrl_c_quits_in_every_key_context_but_not_in_text() {
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        for &c in KEY_CONTEXTS {
            assert_eq!(action_for(c, ctrl_c), Some(Action::Quit), "{c:?}");
        }
        assert_eq!(action_for(Context::Search, ctrl_c), None);
    }

    #[test]
    fn an_unmapped_key_returns_none() {
        assert_eq!(action_for(Context::Update, press(KeyCode::Char('z'))), None);
    }

    #[test]
    fn esc_is_an_entry_in_every_context_that_takes_it() {
        // Help, Update and the playlist picker take Esc in their own handlers.
        for &c in KEY_CONTEXTS.iter().chain(&[Context::SettingsPrompt]) {
            if matches!(c, Context::Help | Context::Update | Context::PlaylistPicker) {
                continue;
            }
            assert!(
                action_for(c, press(KeyCode::Esc)).is_some(),
                "{c:?} has no Esc entry"
            );
        }
    }

    #[test]
    fn key_contexts_list_each_context_once() {
        for (i, c) in KEY_CONTEXTS.iter().enumerate() {
            assert!(!KEY_CONTEXTS[..i].contains(c), "{c:?} is listed twice");
        }
    }

    #[test]
    fn action_for_ignores_shift_on_letters_only() {
        let shift = |code| KeyEvent::new(code, KeyModifiers::SHIFT);
        assert_eq!(
            action_for(Context::Library, shift(KeyCode::Char('A'))),
            Some(Action::AddAllToQueue)
        );
        assert_eq!(
            action_for(Context::Library, press(KeyCode::Char('A'))),
            Some(Action::AddAllToQueue)
        );
        assert_eq!(
            action_for(Context::Library, shift(KeyCode::Up)),
            Some(Action::ExtendMarkUp)
        );
        // Shift matters for arrows: plain Up moves, Shift-Up marks.
        assert_eq!(
            action_for(Context::Library, press(KeyCode::Up)),
            Some(Action::MoveUp)
        );
    }

    #[test]
    fn entries_that_share_a_key_in_a_context_agree_on_the_action() {
        for &c in KEY_CONTEXTS.iter().chain(TEXT_CONTEXTS) {
            for e in TABLE.iter().filter(|e| e.contexts.contains(&c)) {
                let action = action_for(c, e.key);
                assert_eq!(
                    action,
                    Some(e.action),
                    "{c:?}: {:?} is {:?} on one entry and {action:?} first",
                    e.key.code,
                    e.action
                );
            }
        }
    }

    #[test]
    fn keys_act_only_where_their_handler_runs() {
        // Help's `q` closes help: a table entry like Esc and `?`.
        assert_eq!(
            action_for(Context::Help, press(KeyCode::Char('q'))),
            Some(Action::CloseHelp)
        );
        // The playlist picker ignores everything but its own keys.
        assert_eq!(
            action_for(Context::PlaylistPicker, press(KeyCode::Char('7'))),
            None
        );
        // Update's modal takes no global keys.
        assert_eq!(action_for(Context::Update, press(KeyCode::Char('+'))), None);
        // Space plays in the queue, where its footer hint is not shown.
        assert_eq!(
            action_for(Context::Queue, press(KeyCode::Char(' '))),
            Some(Action::PlayPause)
        );
        // Up on the first settings row moves the cursor; the handler takes the tab bar from there.
        assert_eq!(
            action_for(Context::Settings, press(KeyCode::Up)),
            Some(Action::MoveUp)
        );
    }

    #[test]
    fn library_enter_plays_the_row() {
        assert_eq!(
            action_for(Context::Library, press(KeyCode::Enter)),
            Some(Action::Activate)
        );
        assert_eq!(
            action_for(Context::LibraryTree, press(KeyCode::Enter)),
            Some(Action::Activate)
        );
    }

    #[test]
    fn l_expands_in_the_tree_and_o_does_nothing() {
        assert_eq!(
            action_for(Context::LibraryTree, press(KeyCode::Char('l'))),
            Some(Action::ColumnRight)
        );
        assert_eq!(
            action_for(Context::LibraryTree, press(KeyCode::Char('o'))),
            None
        );
        assert_eq!(
            action_for(Context::Library, press(KeyCode::Char('o'))),
            None
        );
    }

    #[test]
    fn library_marking_keys_are_table_entries() {
        assert_eq!(
            action_for(Context::Library, press(KeyCode::Char('x'))),
            Some(Action::Mark)
        );
        assert_eq!(
            action_for(Context::Library, shift(KeyCode::Up)),
            Some(Action::ExtendMarkUp)
        );
        assert_eq!(
            action_for(Context::Library, shift(KeyCode::Down)),
            Some(Action::ExtendMarkDown)
        );
        assert_eq!(
            action_for(Context::Library, press(KeyCode::Char('X'))),
            Some(Action::DropMarks)
        );
    }

    #[test]
    fn search_takes_action_letters_as_text() {
        assert_eq!(action_for(Context::Search, press(KeyCode::Char('n'))), None);
        assert_eq!(action_for(Context::Search, press(KeyCode::Char(' '))), None);
        assert_eq!(
            action_for(Context::Search, press(KeyCode::Enter)),
            Some(Action::SearchSubmit)
        );
        assert_eq!(
            action_for(Context::Search, press(KeyCode::Esc)),
            Some(Action::SearchCancel)
        );
    }

    #[test]
    fn folder_prompt_control_keys_are_table_entries() {
        assert_eq!(
            action_for(Context::FolderPrompt, press(KeyCode::Enter)),
            Some(Action::Confirm)
        );
        assert_eq!(
            action_for(Context::FolderPrompt, press(KeyCode::Tab)),
            Some(Action::CompleteFolder)
        );
        assert_eq!(
            action_for(Context::FolderPrompt, press(KeyCode::Esc)),
            Some(Action::Cancel)
        );
        assert_eq!(
            action_for(Context::FolderPrompt, press(KeyCode::Char('n'))),
            None
        );
    }

    #[test]
    fn queue_keys_act_on_rows() {
        assert_eq!(
            action_for(Context::Queue, press(KeyCode::Enter)),
            Some(Action::QueuePlayRow)
        );
        assert_eq!(
            action_for(Context::Queue, press(KeyCode::Char('d'))),
            Some(Action::QueueRemove)
        );
        assert_eq!(
            action_for(Context::Queue, press(KeyCode::Delete)),
            Some(Action::QueueRemove)
        );
        assert_eq!(
            action_for(Context::Queue, press(KeyCode::Char('C'))),
            Some(Action::QueueClear)
        );
        assert_eq!(
            action_for(Context::Queue, press(KeyCode::Char('J'))),
            Some(Action::JumpToPlaying)
        );
        assert_eq!(
            action_for(Context::Queue, alt(KeyCode::Up)),
            Some(Action::MoveRowUp)
        );
    }

    #[test]
    fn playlists_l_opens_rows_and_capital_n_r_c_d_manage() {
        assert_eq!(
            action_for(Context::Playlists, press(KeyCode::Char('l'))),
            Some(Action::PlaylistOpen)
        );
        assert_eq!(
            action_for(Context::Playlists, press(KeyCode::Char('N'))),
            Some(Action::PlaylistNew)
        );
        assert_eq!(
            action_for(Context::Playlists, press(KeyCode::Char('R'))),
            Some(Action::PlaylistRename)
        );
        assert_eq!(
            action_for(Context::Playlists, press(KeyCode::Char('n'))),
            Some(Action::NextTrack)
        );
        assert_eq!(
            action_for(Context::Playlists, press(KeyCode::Char('e'))),
            Some(Action::CycleRepeat)
        );
        assert_eq!(
            action_for(Context::Playlists, press(KeyCode::Char('c'))),
            Some(Action::PlaylistCopy)
        );
        assert_eq!(
            action_for(Context::Playlists, press(KeyCode::Char('d'))),
            Some(Action::PlaylistDelete)
        );
    }

    #[test]
    fn playlist_view_enter_plays_its_row_and_d_deletes_it() {
        assert_eq!(
            action_for(Context::PlaylistView, press(KeyCode::Enter)),
            Some(Action::PlaylistRowPlay)
        );
        assert_eq!(
            action_for(Context::PlaylistView, press(KeyCode::Char('d'))),
            Some(Action::PlaylistRowDelete)
        );
    }

    #[test]
    fn playlist_view_keys_it_acts_on_are_all_table_entries() {
        // Del, Alt-↑ and Shift-↓ act in the view, where their hints are not shown.
        assert_eq!(
            action_for(Context::PlaylistView, press(KeyCode::Delete)),
            Some(Action::PlaylistRowDelete)
        );
        assert_eq!(
            action_for(Context::PlaylistView, alt(KeyCode::Up)),
            Some(Action::MoveRowUp)
        );
        assert_eq!(
            action_for(Context::PlaylistView, alt(KeyCode::Down)),
            Some(Action::MoveRowDown)
        );
        assert_eq!(
            action_for(Context::PlaylistView, shift(KeyCode::Down)),
            Some(Action::ExtendMarkDown)
        );
        assert_eq!(
            action_for(Context::PlaylistView, shift(KeyCode::Up)),
            Some(Action::ExtendMarkUp)
        );
        assert_eq!(
            action_for(Context::PlaylistView, press(KeyCode::Char('x'))),
            Some(Action::Mark)
        );
        assert_eq!(
            action_for(Context::PlaylistView, press(KeyCode::Char('X'))),
            Some(Action::DropMarks)
        );
        assert_eq!(
            action_for(Context::PlaylistView, press(KeyCode::Char('a'))),
            Some(Action::AddToQueue)
        );
        assert_eq!(
            action_for(Context::PlaylistView, press(KeyCode::Char('L'))),
            Some(Action::AddToPlaylist)
        );
        assert_eq!(
            action_for(Context::PlaylistView, press(KeyCode::Esc)),
            Some(Action::Back)
        );
    }

    #[test]
    fn picker_enter_confirms_and_esc_cancels() {
        assert_eq!(
            action_for(Context::PlaylistPicker, press(KeyCode::Enter)),
            Some(Action::Confirm)
        );
        assert_eq!(
            action_for(Context::PlaylistPicker, press(KeyCode::Esc)),
            Some(Action::Cancel)
        );
        assert_eq!(
            action_for(Context::PlaylistPicker, press(KeyCode::Down)),
            Some(Action::MoveDown)
        );
        assert_eq!(
            action_for(Context::PlaylistPicker, press(KeyCode::End)),
            Some(Action::Last)
        );
        // The name prompt is Prompt: Enter creates, Esc closes it.
        assert_eq!(
            action_for(Context::Prompt, press(KeyCode::Enter)),
            Some(Action::Confirm)
        );
        assert_eq!(
            action_for(Context::Prompt, press(KeyCode::Esc)),
            Some(Action::Cancel)
        );
        assert_eq!(action_for(Context::Prompt, press(KeyCode::Char('n'))), None);
    }

    #[test]
    fn radio_capital_n_is_a_new_station_and_ctrl_r_reloads() {
        assert_eq!(
            action_for(Context::Radio, press(KeyCode::Char('N'))),
            Some(Action::RadioNew)
        );
        assert_eq!(
            action_for(Context::Radio, ctrl('r')),
            Some(Action::RadioReload)
        );
        assert_eq!(
            action_for(Context::Radio, press(KeyCode::Char('r'))),
            None,
            "plain r is retired"
        );
        assert_eq!(
            action_for(Context::Radio, press(KeyCode::Char('n'))),
            Some(Action::NextTrack)
        );
    }

    #[test]
    fn radio_list_keys_are_table_entries() {
        let keys = [
            (KeyCode::Enter, Action::RadioPlay),
            (KeyCode::Char('a'), Action::AddToQueue),
            (KeyCode::Char('N'), Action::RadioNew),
            (KeyCode::Char('R'), Action::RadioEdit),
            (KeyCode::Char('c'), Action::RadioCopy),
            (KeyCode::Char('d'), Action::RadioDelete),
        ];
        for (code, action) in keys {
            assert_eq!(action_for(Context::Radio, press(code)), Some(action));
        }
    }

    #[test]
    fn station_prompt_types_action_letters_as_text() {
        assert_eq!(
            action_for(Context::StationPrompt, press(KeyCode::Char('n'))),
            None
        );
        assert_eq!(
            action_for(Context::StationPrompt, press(KeyCode::Char('d'))),
            None
        );
        assert_eq!(
            action_for(Context::StationPrompt, press(KeyCode::Tab)),
            Some(Action::NextField)
        );
        assert_eq!(
            action_for(Context::StationPrompt, press(KeyCode::Enter)),
            Some(Action::Confirm)
        );
    }

    #[test]
    fn station_prompt_cycles_fields_both_ways_and_cancels_on_esc() {
        assert_eq!(
            action_for(Context::StationPrompt, press(KeyCode::Down)),
            Some(Action::NextField)
        );
        assert_eq!(
            action_for(Context::StationPrompt, press(KeyCode::Up)),
            Some(Action::PreviousField)
        );
        assert_eq!(
            action_for(Context::StationPrompt, press(KeyCode::BackTab)),
            Some(Action::PreviousField)
        );
        assert_eq!(
            action_for(Context::StationPrompt, shift(KeyCode::BackTab)),
            Some(Action::PreviousField)
        );
        assert_eq!(
            action_for(Context::StationPrompt, press(KeyCode::Esc)),
            Some(Action::Cancel)
        );
    }

    #[test]
    fn shift_arrows_extend_marks_and_x_toggles() {
        assert_eq!(
            action_for(Context::Queue, shift(KeyCode::Up)),
            Some(Action::ExtendMarkUp)
        );
        assert_eq!(
            action_for(Context::Queue, shift(KeyCode::Down)),
            Some(Action::ExtendMarkDown)
        );
        assert_eq!(
            action_for(Context::Queue, press(KeyCode::Char('x'))),
            Some(Action::Mark)
        );
        assert_eq!(
            action_for(Context::Queue, press(KeyCode::Char('X'))),
            Some(Action::DropMarks)
        );
    }

    #[test]
    fn devices_enter_uses_and_ctrl_r_rescans() {
        assert_eq!(
            action_for(Context::Devices, press(KeyCode::Enter)),
            Some(Action::UseDevice)
        );
        assert_eq!(
            action_for(Context::Devices, ctrl('r')),
            Some(Action::RescanDevices)
        );
        assert_eq!(
            action_for(Context::Devices, press(KeyCode::Char('r'))),
            None
        );
    }

    #[test]
    fn help_u_checks_updates_and_slash_filters() {
        assert_eq!(
            action_for(Context::Help, press(KeyCode::Char('u'))),
            Some(Action::CheckUpdates)
        );
        assert_eq!(
            action_for(Context::Help, press(KeyCode::Char('/'))),
            Some(Action::FilterHelp)
        );
        assert_eq!(
            action_for(Context::Help, press(KeyCode::Char('?'))),
            Some(Action::CloseHelp)
        );
    }

    #[test]
    fn help_filter_keeps_typed_text() {
        assert_eq!(
            action_for(Context::HelpFilter, press(KeyCode::Char('u'))),
            None
        );
        assert_eq!(
            action_for(Context::HelpFilter, press(KeyCode::Enter)),
            Some(Action::KeepFilter)
        );
        assert_eq!(
            action_for(Context::HelpFilter, press(KeyCode::Esc)),
            Some(Action::ClearFilter)
        );
    }

    #[test]
    fn update_only_closes() {
        assert_eq!(
            action_for(Context::Update, press(KeyCode::Esc)),
            Some(Action::Close)
        );
        assert_eq!(action_for(Context::Update, press(KeyCode::Char('z'))), None);
    }

    #[test]
    fn messages_c_clears() {
        assert_eq!(
            action_for(Context::Messages, shift(KeyCode::Char('C'))),
            Some(Action::ClearMessages)
        );
    }

    #[test]
    fn update_enter_confirms_and_scrolls_with_j_k_and_arrows() {
        assert_eq!(
            action_for(Context::Update, press(KeyCode::Enter)),
            Some(Action::Confirm)
        );
        assert_eq!(
            action_for(Context::Update, press(KeyCode::Char('j'))),
            Some(Action::MoveDown)
        );
        assert_eq!(
            action_for(Context::Update, press(KeyCode::Up)),
            Some(Action::MoveUp)
        );
        assert_eq!(action_for(Context::Update, press(KeyCode::Char('g'))), None);
    }

    #[test]
    fn help_and_update_q_close_and_ctrl_c_quits() {
        assert_eq!(
            action_for(Context::Update, press(KeyCode::Char('q'))),
            Some(Action::Close)
        );
        assert_eq!(
            action_for(Context::Help, press(KeyCode::Char('q'))),
            Some(Action::CloseHelp)
        );
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(action_for(Context::Help, ctrl_c), Some(Action::Quit));
        assert_eq!(action_for(Context::Update, ctrl_c), Some(Action::Quit));
    }

    #[test]
    fn help_pages_with_the_page_keys() {
        assert_eq!(
            action_for(Context::Help, press(KeyCode::PageDown)),
            Some(Action::PageDown)
        );
        assert_eq!(
            action_for(Context::Help, press(KeyCode::PageUp)),
            Some(Action::PageUp)
        );
    }

    #[test]
    fn devices_has_no_entry_for_keys_that_do_nothing_there() {
        // h and l do nothing on the Devices page; Tab moves focus to the sidebar.
        for code in [KeyCode::Char('h'), KeyCode::Char('l')] {
            assert_eq!(action_for(Context::Devices, press(code)), None, "{code:?}");
        }
        assert_eq!(
            action_for(Context::Devices, press(KeyCode::Tab)),
            Some(Action::FocusNext)
        );
        assert_eq!(
            action_for(Context::Devices, press(KeyCode::Char('j'))),
            Some(Action::MoveDown)
        );
    }

    #[test]
    fn settings_enter_changes_the_row() {
        assert_eq!(
            action_for(Context::Settings, press(KeyCode::Enter)),
            Some(Action::SettingsChange)
        );
        // Digits open their pages from Settings too; they never switch its sections.
        assert_eq!(
            action_for(Context::Settings, press(KeyCode::Char('3'))),
            Some(Action::OpenRadio)
        );
    }

    #[test]
    fn login_c_copies_the_url() {
        assert_eq!(
            action_for(Context::SettingsLogin, press(KeyCode::Char('c'))),
            Some(Action::LoginCopy)
        );
        assert_eq!(
            action_for(Context::SettingsLogin, press(KeyCode::Enter)),
            Some(Action::LoginPaste)
        );
        assert_eq!(
            action_for(Context::SettingsLogin, press(KeyCode::Esc)),
            Some(Action::LoginCancel)
        );
    }

    #[test]
    fn settings_prompt_types_action_letters_as_text() {
        assert_eq!(
            action_for(Context::SettingsPrompt, press(KeyCode::Char('d'))),
            None
        );
        assert_eq!(
            action_for(Context::SettingsPrompt, press(KeyCode::Char('3'))),
            None
        );
        assert_eq!(
            action_for(Context::SettingsPrompt, press(KeyCode::Enter)),
            Some(Action::Confirm)
        );
    }

    #[test]
    fn settings_arrows_with_shift_or_alt_act_as_the_plain_arrows() {
        for context in [Context::Settings] {
            for (plain, shifted, alted) in [
                (KeyCode::Right, shift(KeyCode::Right), alt(KeyCode::Right)),
                (KeyCode::Left, shift(KeyCode::Left), alt(KeyCode::Left)),
            ] {
                let expected = action_for(context, press(plain));
                assert!(expected.is_some(), "{context:?} {plain:?} has an action");
                assert_eq!(
                    action_for(context, shifted),
                    expected,
                    "{context:?} shift {plain:?}"
                );
                assert_eq!(
                    action_for(context, alted),
                    expected,
                    "{context:?} alt {plain:?}"
                );
                for seek_or_pan in [
                    Action::SeekForward30,
                    Action::SeekBackward30,
                    Action::PanTitleRight,
                    Action::PanTitleLeft,
                ] {
                    assert_ne!(expected, Some(seek_or_pan));
                }
            }
        }
    }

    #[test]
    fn settings_rows_and_sidebar_keys_come_from_the_table() {
        // Rows: Space, the arrows and h/l change a value; Up and k move between rows.
        assert_eq!(
            action_for(Context::Settings, press(KeyCode::Char(' '))),
            Some(Action::SettingsChange)
        );
        assert_eq!(
            action_for(Context::Settings, press(KeyCode::Left)),
            Some(Action::SettingsPrevious)
        );
        assert_eq!(
            action_for(Context::Settings, press(KeyCode::Right)),
            Some(Action::SettingsNext)
        );
        assert_eq!(
            action_for(Context::Settings, press(KeyCode::Char('l'))),
            Some(Action::SettingsNext)
        );
        assert_eq!(
            action_for(Context::Settings, press(KeyCode::Up)),
            Some(Action::MoveUp)
        );
        assert_eq!(
            action_for(Context::Settings, press(KeyCode::Char('d'))),
            Some(Action::SettingsRemoveFolder)
        );
        // Tab and Shift-Tab move focus; some terminals send BackTab with SHIFT, some without.
        assert_eq!(
            action_for(Context::Settings, press(KeyCode::Tab)),
            Some(Action::FocusNext)
        );
        assert_eq!(
            action_for(Context::Settings, press(KeyCode::BackTab)),
            Some(Action::FocusPrevious)
        );
        assert_eq!(
            action_for(Context::Settings, shift(KeyCode::BackTab)),
            Some(Action::FocusPrevious)
        );
        // The sidebar: j and k move its cursor, Enter and l open the entry, Esc gives focus back.
        assert_eq!(
            action_for(Context::Sidebar, press(KeyCode::Char('j'))),
            Some(Action::MoveDown)
        );
        assert_eq!(
            action_for(Context::Sidebar, press(KeyCode::Down)),
            Some(Action::MoveDown)
        );
        assert_eq!(
            action_for(Context::Sidebar, press(KeyCode::Char('k'))),
            Some(Action::MoveUp)
        );
        assert_eq!(
            action_for(Context::Sidebar, press(KeyCode::Up)),
            Some(Action::MoveUp)
        );
        assert_eq!(
            action_for(Context::Sidebar, press(KeyCode::Enter)),
            Some(Action::SidebarOpen)
        );
        assert_eq!(
            action_for(Context::Sidebar, press(KeyCode::Char('l'))),
            Some(Action::SidebarOpen)
        );
        assert_eq!(
            action_for(Context::Sidebar, press(KeyCode::Esc)),
            Some(Action::Back)
        );
        assert_eq!(
            action_for(Context::Sidebar, press(KeyCode::Tab)),
            Some(Action::FocusNext)
        );
        assert_eq!(
            action_for(Context::Sidebar, shift(KeyCode::BackTab)),
            Some(Action::FocusPrevious)
        );
        // Digits open their sidebar entries from the sidebar too.
        assert_eq!(
            action_for(Context::Sidebar, press(KeyCode::Char('6'))),
            Some(Action::OpenMessages)
        );
    }

    fn ctrl(c: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
    }

    const SPOTIFY_PLAYING: [Context; 3] = [
        Context::SpotifyBrowse,
        Context::SpotifyStage,
        Context::SpotifyQueue,
    ];

    #[test]
    fn spotify_browse_keys() {
        let c = Context::SpotifyBrowse;
        assert_eq!(
            action_for(c, press(KeyCode::Enter)),
            Some(Action::SpotifyActivate)
        );
        assert_eq!(
            action_for(c, press(KeyCode::Char('l'))),
            Some(Action::SpotifyOpen)
        );
        assert_eq!(
            action_for(c, press(KeyCode::Char('h'))),
            Some(Action::SpotifyBack)
        );
        assert_eq!(
            action_for(c, press(KeyCode::Char('a'))),
            Some(Action::SpotifyQueueAdd)
        );
        assert_eq!(
            action_for(c, press(KeyCode::Char('s'))),
            Some(Action::Stop),
            "s is Stop, refused by the transport"
        );
        assert_eq!(
            action_for(c, shift(KeyCode::Char('A'))),
            Some(Action::LibraryOnlyRefused)
        );
        assert_eq!(
            action_for(c, press(KeyCode::Char('O'))),
            Some(Action::SpotifyLeave)
        );
    }

    #[test]
    fn spotify_transport_keys_are_the_shared_ones() {
        assert_eq!(
            action_for(Context::SpotifyBrowse, press(KeyCode::Char(' '))),
            Some(Action::PlayPause)
        );
        assert_eq!(
            action_for(Context::SpotifyBrowse, press(KeyCode::Char('m'))),
            Some(Action::Mute)
        );
    }

    #[test]
    fn spotify_search_takes_text() {
        assert_eq!(
            action_for(Context::SpotifySearch, press(KeyCode::Char('s'))),
            None
        );
        assert_eq!(
            action_for(Context::SpotifySearch, press(KeyCode::Enter)),
            Some(Action::Confirm)
        );
    }

    #[test]
    fn spotify_space_and_arrows_are_spotifys_and_alt_arrows_are_not() {
        let c = Context::SpotifyBrowse;
        assert_eq!(
            action_for(c, press(KeyCode::Char(' '))),
            Some(Action::PlayPause)
        );
        assert_eq!(
            action_for(c, press(KeyCode::Right)),
            Some(Action::SeekForward5)
        );
        assert_eq!(
            action_for(c, shift(KeyCode::Left)),
            Some(Action::SeekBackward30)
        );
        assert_eq!(action_for(c, alt(KeyCode::Right)), None);
        assert_eq!(
            action_for(c, press(KeyCode::Down)),
            Some(Action::MoveDown),
            "navigation is the browser's"
        );
        assert_eq!(
            action_for(c, press(KeyCode::Enter)),
            Some(Action::SpotifyActivate),
            "Enter is the browser's"
        );
    }

    #[test]
    fn spotify_library_only_keys_are_named_and_digits_leave_the_mode() {
        assert_eq!(
            action_for(Context::SpotifyBrowse, press(KeyCode::Char('A'))),
            Some(Action::LibraryOnlyRefused)
        );
        assert_eq!(
            action_for(Context::SpotifyBrowse, press(KeyCode::Char('2'))),
            Some(Action::OpenPlaylists),
            "2 opens the playlists page, leaving the mode"
        );
    }

    #[test]
    fn spotify_letter_and_symbol_keys_map_to_their_actions() {
        let c = Context::SpotifyBrowse;
        assert_eq!(
            action_for(c, ctrl('d')),
            Some(Action::HalfPageDown),
            "Ctrl is the browser's paging"
        );
        assert_eq!(
            action_for(c, press(KeyCode::Char('+'))),
            Some(Action::VolumeUp)
        );
        assert_eq!(
            action_for(c, press(KeyCode::Char('='))),
            Some(Action::VolumeUp)
        );
        assert_eq!(
            action_for(c, press(KeyCode::Char('_'))),
            Some(Action::VolumeDown)
        );
        assert_eq!(
            action_for(c, press(KeyCode::Char('e'))),
            Some(Action::CycleRepeat)
        );
        assert_eq!(
            action_for(c, ctrl('r')),
            Some(Action::ReloadList),
            "Spotify's list reloads with Ctrl-r"
        );
        assert_eq!(action_for(c, press(KeyCode::Char('r'))), None);
        assert_eq!(
            action_for(c, press(KeyCode::Char(']'))),
            Some(Action::SpotifyQueueToggle)
        );
        assert_eq!(action_for(c, press(KeyCode::Char('s'))), Some(Action::Stop));
    }

    #[test]
    fn spotify_browser_moves_and_pages_with_the_list_keys() {
        let c = Context::SpotifyBrowse;
        for (code, action) in [
            (KeyCode::Char('j'), Action::MoveDown),
            (KeyCode::Down, Action::MoveDown),
            (KeyCode::Char('k'), Action::MoveUp),
            (KeyCode::Up, Action::MoveUp),
            (KeyCode::Char('g'), Action::First),
            (KeyCode::Home, Action::First),
            (KeyCode::Char('G'), Action::Last),
            (KeyCode::End, Action::Last),
            (KeyCode::PageDown, Action::SpotifyPageDown),
            (KeyCode::PageUp, Action::SpotifyPageUp),
            (KeyCode::Char('l'), Action::SpotifyOpen),
            (KeyCode::Char('/'), Action::SpotifySearch),
        ] {
            assert_eq!(action_for(c, press(code)), Some(action), "{code:?}");
        }
        assert_eq!(
            action_for(c, press(KeyCode::Tab)),
            Some(Action::FocusNext),
            "Tab moves focus to the sidebar"
        );
        assert_eq!(
            action_for(c, press(KeyCode::BackTab)),
            Some(Action::FocusPrevious)
        );
    }

    #[test]
    fn spotify_stage_and_queue_add_the_track_and_toggle_the_drawer() {
        for c in [Context::SpotifyStage, Context::SpotifyQueue] {
            assert_eq!(
                action_for(c, press(KeyCode::Char('a'))),
                Some(Action::SpotifyQueueAdd),
                "{c:?}"
            );
        }
        assert_eq!(
            action_for(Context::SpotifyStage, press(KeyCode::Char(']'))),
            Some(Action::SpotifyQueueToggle)
        );
        assert_eq!(
            action_for(Context::SpotifyQueue, press(KeyCode::Char(']'))),
            Some(Action::SpotifyQueueToggle)
        );
    }

    #[test]
    fn spotify_library_only_keys_refuse_in_every_playing_context() {
        for c in SPOTIFY_PLAYING {
            for letter in ['A', 'L', 'F', 'J'] {
                assert_eq!(
                    action_for(c, press(KeyCode::Char(letter))),
                    Some(Action::LibraryOnlyRefused),
                    "{c:?} {letter}"
                );
            }
        }
    }

    #[test]
    fn spotify_transport_keys_act_in_browse_stage_and_queue_but_not_the_devices_list() {
        for c in SPOTIFY_PLAYING {
            assert_eq!(
                action_for(c, press(KeyCode::Char('n'))),
                Some(Action::NextTrack),
                "{c:?}"
            );
            assert_eq!(
                action_for(c, press(KeyCode::Char('p'))),
                Some(Action::PreviousTrack),
                "{c:?}"
            );
            assert_eq!(
                action_for(c, press(KeyCode::Char('z'))),
                Some(Action::ToggleShuffle),
                "{c:?}"
            );
            assert_eq!(
                action_for(c, press(KeyCode::Char('m'))),
                Some(Action::Mute),
                "{c:?}"
            );
            assert_eq!(
                action_for(c, press(KeyCode::Char(','))),
                None,
                "{c:?}: , does nothing"
            );
            assert_eq!(
                action_for(c, press(KeyCode::Left)),
                Some(Action::SeekBackward5),
                "{c:?}"
            );
            assert_eq!(
                action_for(c, press(KeyCode::Right)),
                Some(Action::SeekForward5),
                "{c:?}"
            );
            assert_eq!(
                action_for(c, shift(KeyCode::Left)),
                Some(Action::SeekBackward30),
                "{c:?}"
            );
            assert_eq!(
                action_for(c, shift(KeyCode::Right)),
                Some(Action::SeekForward30),
                "{c:?}"
            );
        }
        let devices = Context::SpotifyDevices;
        for code in [
            KeyCode::Char(' '),
            KeyCode::Char('n'),
            KeyCode::Char('p'),
            KeyCode::Char('+'),
            KeyCode::Char('='),
            KeyCode::Char('-'),
            KeyCode::Char('_'),
            KeyCode::Char('m'),
            KeyCode::Char('e'),
            KeyCode::Char('z'),
            KeyCode::Char('s'),
            KeyCode::Char('a'),
            KeyCode::Char('A'),
            KeyCode::Char('L'),
            KeyCode::Char(']'),
            KeyCode::Char(','),
            KeyCode::Char('r'),
            KeyCode::Char('/'),
            KeyCode::Char('g'),
            KeyCode::Char('G'),
            KeyCode::Char('h'),
            KeyCode::Char('l'),
            KeyCode::Left,
            KeyCode::Right,
            KeyCode::PageDown,
            KeyCode::PageUp,
        ] {
            assert_eq!(
                action_for(devices, press(code)),
                None,
                "{code:?} in the device list"
            );
        }
        assert_eq!(action_for(devices, shift(KeyCode::Right)), None);
        assert_eq!(action_for(devices, shift(KeyCode::Left)), None);
    }

    #[test]
    fn spotify_devices_page_moves_picks_and_closes_with_its_own_keys() {
        let c = Context::SpotifyDevices;
        assert_eq!(
            action_for(c, press(KeyCode::Char('j'))),
            Some(Action::MoveDown)
        );
        assert_eq!(action_for(c, press(KeyCode::Down)), Some(Action::MoveDown));
        assert_eq!(
            action_for(c, press(KeyCode::Char('k'))),
            Some(Action::MoveUp)
        );
        assert_eq!(action_for(c, press(KeyCode::Up)), Some(Action::MoveUp));
        assert_eq!(
            action_for(c, press(KeyCode::Enter)),
            Some(Action::UseDevice)
        );
        assert_eq!(action_for(c, press(KeyCode::Char(','))), None);
        assert_eq!(action_for(c, press(KeyCode::Esc)), Some(Action::Back));
        assert_eq!(
            action_for(c, press(KeyCode::Char('O'))),
            Some(Action::SpotifyLeave),
            "O leaves the mode from the Connect devices page"
        );
    }

    #[test]
    fn the_devices_list_does_not_page_the_library_behind_it() {
        assert_eq!(action_for(Context::SpotifyDevices, ctrl('d')), None);
        assert_eq!(action_for(Context::SpotifyDevices, ctrl('u')), None);
    }

    #[test]
    fn spotify_alt_arrows_are_inert() {
        for c in SPOTIFY_PLAYING {
            assert_eq!(action_for(c, alt(KeyCode::Left)), None, "{c:?} Alt-Left");
            assert_eq!(action_for(c, alt(KeyCode::Right)), None, "{c:?} Alt-Right");
        }
    }

    #[test]
    fn spotify_stage_takes_no_tab_keys() {
        assert_eq!(action_for(Context::SpotifyStage, press(KeyCode::Tab)), None);
        assert_eq!(
            action_for(Context::SpotifyStage, shift(KeyCode::BackTab)),
            None
        );
    }

    /// The queue and the Connect devices page are the main area in Spotify mode, so
    /// Tab moves between them and the sidebar, and Shift-Tab the other way (D13).
    #[test]
    fn spotify_queue_and_devices_page_take_the_area_keys_only() {
        for c in [Context::SpotifyQueue, Context::SpotifyDevices] {
            assert_eq!(
                action_for(c, press(KeyCode::Tab)),
                Some(Action::FocusNext),
                "{c:?}"
            );
            assert_eq!(
                action_for(c, shift(KeyCode::BackTab)),
                Some(Action::FocusPrevious),
                "{c:?}"
            );
        }
    }

    #[test]
    fn comma_does_nothing_in_any_context() {
        for &c in KEY_CONTEXTS {
            assert_eq!(action_for(c, press(KeyCode::Char(','))), None, "{c:?}");
        }
    }

    #[test]
    fn s_is_stop_in_every_spotify_context_that_plays() {
        for c in SPOTIFY_PLAYING {
            assert_eq!(
                action_for(c, press(KeyCode::Char('s'))),
                Some(Action::Stop),
                "{c:?}"
            );
        }
    }

    #[test]
    fn spotify_stage_and_queue_do_nothing_on_r_or_slash() {
        for c in [Context::SpotifyStage, Context::SpotifyQueue] {
            assert_eq!(action_for(c, press(KeyCode::Char('r'))), None, "{c:?}");
            assert_eq!(action_for(c, press(KeyCode::Char('/'))), None, "{c:?}");
        }
    }

    /// Keys whose meaning is the same wherever they are bound: the playback keys.
    const SHARED_KEYS: &[(KeyEvent, Action)] = &[
        (ch(' '), Action::PlayPause),
        (ch('s'), Action::Stop),
        (ch('n'), Action::NextTrack),
        (ch('p'), Action::PreviousTrack),
        (key(KeyCode::Left), Action::SeekBackward5),
        (key(KeyCode::Right), Action::SeekForward5),
        (
            with(KeyCode::Left, KeyModifiers::SHIFT),
            Action::SeekBackward30,
        ),
        (
            with(KeyCode::Right, KeyModifiers::SHIFT),
            Action::SeekForward30,
        ),
        (ch('+'), Action::VolumeUp),
        (ch('-'), Action::VolumeDown),
        (ch('m'), Action::Mute),
        (ch('e'), Action::CycleRepeat),
        (ch('z'), Action::ToggleShuffle),
    ];

    /// The distinct actions the table gives `key` in `c`, in table order.
    fn actions_in(c: Context, key: KeyEvent) -> Vec<Action> {
        let mut found = Vec::new();
        for e in TABLE
            .iter()
            .filter(|e| e.contexts.contains(&c) && same_key(e.key, key))
        {
            if !found.contains(&e.action) {
                found.push(e.action);
            }
        }
        found
    }

    /// Keys with two actions in one context: (context, key code, description).
    fn two_action_clashes() -> Vec<(Context, KeyCode, String)> {
        let mut clashes = Vec::new();
        for &c in KEY_CONTEXTS {
            for e in TABLE.iter().filter(|e| e.contexts.contains(&c)) {
                let actions = actions_in(c, e.key);
                if actions.len() > 1 {
                    clashes.push((
                        c,
                        e.key.code,
                        format!("{c:?}: {:?} is {actions:?}", e.key.code),
                    ));
                }
            }
        }
        clashes
    }

    /// Entries that bind a shared key to another action than its shared one.
    fn shared_key_clashes() -> Vec<(Context, KeyCode, String)> {
        let mut clashes = Vec::new();
        for &c in KEY_CONTEXTS {
            for e in TABLE.iter().filter(|e| e.contexts.contains(&c)) {
                for &(shared, want) in SHARED_KEYS {
                    if same_key(e.key, shared) && e.action != want {
                        clashes.push((
                            c,
                            e.key.code,
                            format!(
                                "{c:?}: {:?} is {:?}, its shared action is {want:?}",
                                e.key.code, e.action
                            ),
                        ));
                    }
                }
            }
        }
        clashes
    }

    #[test]
    fn no_key_has_two_actions_in_one_context() {
        let failures: Vec<String> = two_action_clashes()
            .into_iter()
            .filter(|(c, code, _)| !CLASH_ALLOW_LIST.contains(&(*c, *code)))
            .map(|(_, _, msg)| msg)
            .collect();
        assert!(
            failures.is_empty(),
            "two actions for one key:\n{}",
            failures.join("\n")
        );
    }

    #[test]
    fn a_shared_key_means_its_shared_action_everywhere_it_is_bound() {
        let failures: Vec<String> = shared_key_clashes()
            .into_iter()
            .filter(|(c, code, _)| !CLASH_ALLOW_LIST.contains(&(*c, *code)))
            .map(|(_, _, msg)| msg)
            .collect();
        assert!(
            failures.is_empty(),
            "shared key with another meaning:\n{}",
            failures.join("\n")
        );
    }

    #[test]
    fn shared_keys_appear_in_the_allow_list_only_when_they_clash() {
        let clashes: Vec<(Context, KeyCode, String)> = two_action_clashes()
            .into_iter()
            .chain(shared_key_clashes())
            .collect();
        for &(c, code) in CLASH_ALLOW_LIST {
            assert!(
                clashes.iter().any(|(cc, cd, _)| *cc == c && *cd == code),
                "{c:?} {code:?} is allow-listed but does not clash"
            );
        }
    }

    #[test]
    fn n_is_next_track_and_e_is_repeat_on_every_list_page() {
        let pages = [
            Context::Library,
            Context::LibraryTree,
            Context::Queue,
            Context::Devices,
            Context::Settings,
            Context::Sidebar,
            Context::Messages,
            Context::Playlists,
            Context::PlaylistView,
            Context::Radio,
        ];
        for c in pages {
            assert_eq!(
                action_for(c, press(KeyCode::Char('n'))),
                Some(Action::NextTrack),
                "n in {c:?}"
            );
            assert_eq!(
                action_for(c, press(KeyCode::Char('e'))),
                Some(Action::CycleRepeat),
                "e in {c:?}"
            );
        }
    }

    #[test]
    fn space_plays_or_pauses_in_the_tree() {
        assert_eq!(
            action_for(Context::LibraryTree, press(KeyCode::Char(' '))),
            Some(Action::PlayPause)
        );
    }

    #[test]
    fn ctrl_r_reloads_each_list_and_plain_r_does_nothing() {
        let reloads = [
            (Context::Library, Action::RescanLibrary),
            (Context::LibraryTree, Action::RescanLibrary),
            (Context::Devices, Action::RescanDevices),
            (Context::Radio, Action::RadioReload),
            (Context::SpotifyBrowse, Action::ReloadList),
        ];
        for (c, action) in reloads {
            assert_eq!(action_for(c, ctrl('r')), Some(action), "Ctrl-r in {c:?}");
            assert_eq!(action_for(c, press(KeyCode::Char('r'))), None, "r in {c:?}");
        }
        assert_eq!(action_for(Context::Stage, ctrl('r')), None);
        assert_eq!(action_for(Context::Playlists, ctrl('r')), None);
        assert_eq!(action_for(Context::Queue, ctrl('r')), None);
    }

    #[test]
    fn capital_j_jumps_in_the_queue_and_the_open_playlist() {
        assert_eq!(
            action_for(Context::Queue, press(KeyCode::Char('J'))),
            Some(Action::JumpToPlaying)
        );
        assert_eq!(
            action_for(Context::PlaylistView, press(KeyCode::Char('J'))),
            Some(Action::JumpToPlaying)
        );
        assert_eq!(action_for(Context::Queue, press(KeyCode::Char('o'))), None);
        assert_eq!(
            action_for(Context::PlaylistView, press(KeyCode::Char('o'))),
            None
        );
    }

    #[test]
    fn in_the_open_playlist_h_goes_back_and_a_queues_every_row() {
        assert_eq!(
            action_for(Context::PlaylistView, press(KeyCode::Char('h'))),
            Some(Action::Back)
        );
        assert_eq!(
            action_for(Context::PlaylistView, press(KeyCode::Char('l'))),
            None
        );
        assert_eq!(
            action_for(Context::PlaylistView, press(KeyCode::Char('A'))),
            Some(Action::AddAllToQueue)
        );
        assert_eq!(
            action_for(Context::Playlists, press(KeyCode::Char('A'))),
            None
        );
        assert_eq!(action_for(Context::Radio, press(KeyCode::Char('A'))), None);
    }
}
