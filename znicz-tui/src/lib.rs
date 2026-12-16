//! The Znicz terminal interface.
//!
//! Layout: library home with an overlay queue drawer, a transport cover slot at
//! the bottom (including the signal path on tall terminals), and hint lines.
//! Player state is read fresh every frame from the engine (local in tests, or
//! `znicz player` over IPC in production), so the interface owns no copy of it.

pub mod app;
pub mod config_file;
pub mod cover;
pub mod cursor;
pub mod folder_complete;
pub mod footer_hits;
pub mod format;
pub mod help_state;
pub mod hit;
pub mod keymap;
pub mod keys;
pub mod layout;
pub mod library_pane;
pub mod line_edit;
pub mod marks;
pub mod marquee;
pub mod meta;
pub mod osc52;
pub mod playing;
pub mod scan_status;
pub mod settings;
pub mod spotify_browse;
pub mod spotify_mode;
pub mod spotify_rows;
pub mod spotify_worker;
pub mod stage_model;
pub mod theme;
pub mod toast;
pub mod tui_config;
pub mod update;
pub mod views;

pub use app::{
    App, Focus, Modal, PlaylistPrompt, RadioPrompt, Resume, RunOutcome, StationField, View,
};
pub use config_file::{ConfigFile, ConfigProblem};
pub use settings::SettingsValues;
pub use tui_config::{CoverProtocol, CoverSize, IconSet, LibraryLayout, TuiConfig};
pub use update::{Release, Updates};
