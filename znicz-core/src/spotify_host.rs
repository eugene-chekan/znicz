//! What the Spotify connection offers to clients: the operations, the snapshot
//! they read back, and the trait both the in-process service and the IPC
//! client implement. The Soloist code lives in `znicz-spotify`.
//!
//! Znicz runs Spotify Soloist, Spotify's headless Spotify Connect player, as a
//! child of the player process. A Spotify app picks it as a device; Znicz shows
//! what it plays and sends it the transport keys.

use serde::{Deserialize, Serialize};

use crate::error::Result;

/// The device name Soloist shows in Spotify apps unless `[spotify] device_name` says otherwise.
pub const DEFAULT_DEVICE_NAME: &str = "Znicz";

/// Where the connection stands.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", content = "reason", rename_all = "snake_case")]
pub enum SpotifyStatus {
    /// No Soloist API key is set.
    #[default]
    NoKey,
    /// A key is set, but Soloist is not installed.
    NotInstalled,
    /// Spotify publishes no Soloist build for this system.
    Unsupported,
    /// Soloist is being downloaded.
    Installing,
    /// Soloist waits for a Spotify app on the same network to pick it.
    Pairing,
    /// Soloist is starting and signing in.
    Starting,
    /// Soloist is signed in and shows up as a device.
    Ready,
    /// The Soloist build is too old to run (Spotify builds last 90 days).
    Expired,
    /// Soloist failed; the reason is shown to the user.
    Failed(String),
}

impl SpotifyStatus {
    /// A short line for status rows and the CLI.
    pub fn describe(&self, device_name: &str) -> String {
        match self {
            Self::NoKey => "no API key".into(),
            Self::NotInstalled => "Soloist is not installed".into(),
            Self::Unsupported => "no Soloist build for this system".into(),
            Self::Installing => "installing Soloist…".into(),
            Self::Pairing => {
                format!("pairing: pick “{device_name}” in a Spotify app on the same network")
            }
            Self::Starting => "starting…".into(),
            Self::Ready => format!("ready: “{device_name}” is in your Spotify devices"),
            Self::Expired => "the Soloist build expired; install it again".into(),
            Self::Failed(reason) => format!("failed: {reason}"),
        }
    }

    /// Whether Soloist runs, or is being set up, so the player must stay up.
    pub fn is_busy(&self) -> bool {
        matches!(self, Self::Installing | Self::Pairing | Self::Starting)
    }
}

/// The track Soloist has loaded.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotifyTrack {
    pub uri: String,
    pub title: String,
    pub artists: Vec<String>,
    pub album: String,
    pub duration_ms: u64,
    /// The album art, a large size when Spotify offers one.
    pub image_url: Option<String>,
}

impl SpotifyTrack {
    pub fn artist_line(&self) -> String {
        self.artists.join(", ")
    }
}

/// What Soloist plays, as read at `read_at_ms`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotifyPlayback {
    /// `None` while Soloist has nothing loaded.
    pub item: Option<SpotifyTrack>,
    pub is_playing: bool,
    pub progress_ms: u64,
    /// Unix time in milliseconds when `progress_ms` was right.
    pub read_at_ms: u64,
    /// Soloist's volume, 0–100.
    pub volume_percent: Option<u8>,
}

impl SpotifyPlayback {
    /// The position at `now_ms`, moved on from the last read while playing
    /// and capped at the track length.
    pub fn progress_at(&self, now_ms: u64) -> u64 {
        if !self.is_playing {
            return self.progress_ms;
        }
        let moved = self.progress_ms + now_ms.saturating_sub(self.read_at_ms);
        match &self.item {
            Some(track) if track.duration_ms > 0 => moved.min(track.duration_ms),
            _ => moved,
        }
    }
}

/// Everything a front end can see about Spotify.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotifyState {
    pub status: SpotifyStatus,
    /// Whether an API key is set.
    pub key_set: bool,
    /// The Soloist binary in use, when one was found.
    pub binary: Option<String>,
    /// How Soloist shows up in Spotify apps.
    pub device_name: String,
    /// `None` until Soloist reports playback.
    pub playback: Option<SpotifyPlayback>,
    pub last_error: Option<String>,
}

impl SpotifyState {
    pub fn is_playing(&self) -> bool {
        self.playback.as_ref().is_some_and(|p| p.is_playing)
    }

    /// The loaded track, if any.
    pub fn track(&self) -> Option<&SpotifyTrack> {
        self.playback.as_ref().and_then(|p| p.item.as_ref())
    }
}

/// What went wrong with a Spotify request, so that agents and front ends can
/// act on it. The names are the `kind` in the MCP tool errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpotifyErrorKind {
    /// No API key is set.
    NoKey,
    /// The key does not look like a Soloist key.
    BadKey,
    /// Soloist is not installed, or has expired.
    NotInstalled,
    /// No Soloist build exists for this system.
    Unsupported,
    /// Soloist is not running and signed in yet.
    NotReady,
    /// The download or a file operation failed.
    Io,
    /// The player did not answer.
    Network,
    /// The running player has no Spotify service.
    NoService,
    /// The player is an older version that does not know these requests.
    OutdatedPlayer,
    /// Anything else, including a kind from a newer player.
    #[serde(other)]
    Other,
}

/// The player-side settings, from `[spotify]` in `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotifyConfig {
    /// How Soloist shows up in Spotify apps.
    pub device_name: String,
    /// A Soloist binary of the user's own. Empty: Znicz's copy, then `PATH`.
    #[serde(default)]
    pub soloist_path: String,
}

impl Default for SpotifyConfig {
    fn default() -> Self {
        Self {
            device_name: DEFAULT_DEVICE_NAME.into(),
            soloist_path: String::new(),
        }
    }
}

/// A request to the Spotify service. Every op answers at once: `Install` and
/// `Pair` only start the work, and the state reports how it goes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SpotifyOp {
    /// New settings; Soloist restarts when they change what it runs with.
    Configure {
        config: SpotifyConfig,
    },
    /// Save the Soloist API key (cleaned and checked first). Empty removes it.
    SetKey {
        key: String,
    },
    /// Download Soloist, or a newer build, then start it.
    Install,
    /// Forget this computer's pairing and pair again.
    Pair,
    /// Resume playback.
    Play,
    Pause,
    Next,
    Previous,
    Seek {
        position_ms: u64,
    },
    /// 0.0–1.0, like the local volume.
    SetVolume {
        volume: f32,
    },
}

impl SpotifyOp {
    /// Whether this op only reads. Reads need no change id over IPC. None do today.
    pub fn is_read(&self) -> bool {
        false
    }

    /// Whether the op drives playback, so it needs a running Soloist.
    pub fn is_transport(&self) -> bool {
        matches!(
            self,
            Self::Play
                | Self::Pause
                | Self::Next
                | Self::Previous
                | Self::Seek { .. }
                | Self::SetVolume { .. }
        )
    }
}

/// The answer to a `SpotifyOp`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reply", rename_all = "snake_case")]
pub enum SpotifyReply {
    Done,
}

/// Implemented by the in-process `SpotifyService` and by the IPC client.
pub trait SpotifyHost: Send + Sync {
    fn apply(&self, op: SpotifyOp) -> Result<SpotifyReply>;
    fn state(&self) -> SpotifyState;

    /// Like `state`, but reports a host that cannot be reached.
    fn try_state(&self) -> Result<SpotifyState> {
        Ok(self.state())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed(SpotifyState);

    impl SpotifyHost for Fixed {
        fn apply(&self, _op: SpotifyOp) -> Result<SpotifyReply> {
            Ok(SpotifyReply::Done)
        }
        fn state(&self) -> SpotifyState {
            self.0.clone()
        }
    }

    #[test]
    fn try_state_returns_the_state() {
        let state = SpotifyState {
            last_error: Some("busy".into()),
            ..SpotifyState::default()
        };
        let host = Fixed(state.clone());
        assert_eq!(host.try_state().unwrap(), state);
    }

    fn track(duration_ms: u64) -> SpotifyTrack {
        SpotifyTrack {
            duration_ms,
            ..SpotifyTrack::default()
        }
    }

    #[test]
    fn progress_moves_on_while_playing_and_stops_at_the_end() {
        let playback = SpotifyPlayback {
            item: Some(track(10_000)),
            is_playing: true,
            progress_ms: 4_000,
            read_at_ms: 1_000,
            volume_percent: None,
        };
        assert_eq!(playback.progress_at(3_500), 6_500);
        assert_eq!(playback.progress_at(60_000), 10_000);
        assert_eq!(playback.progress_at(500), 4_000, "a clock behind the read");
    }

    #[test]
    fn progress_holds_while_paused() {
        let playback = SpotifyPlayback {
            item: Some(track(10_000)),
            is_playing: false,
            progress_ms: 4_000,
            read_at_ms: 1_000,
            volume_percent: None,
        };
        assert_eq!(playback.progress_at(9_000), 4_000);
    }

    #[test]
    fn transport_ops_are_told_apart() {
        assert!(SpotifyOp::Pause.is_transport());
        assert!(SpotifyOp::Seek { position_ms: 1 }.is_transport());
        assert!(!SpotifyOp::Install.is_transport());
        assert!(!SpotifyOp::SetKey { key: String::new() }.is_transport());
    }

    #[test]
    fn busy_states_keep_the_player_up() {
        assert!(SpotifyStatus::Pairing.is_busy());
        assert!(SpotifyStatus::Installing.is_busy());
        assert!(!SpotifyStatus::Ready.is_busy());
        assert!(!SpotifyStatus::Failed("x".into()).is_busy());
    }

    #[test]
    fn status_lines_name_the_device() {
        assert_eq!(
            SpotifyStatus::Pairing.describe("Kitchen"),
            "pairing: pick “Kitchen” in a Spotify app on the same network"
        );
        assert_eq!(
            SpotifyStatus::Failed("no".into()).describe("x"),
            "failed: no"
        );
    }

    #[test]
    fn ops_and_states_round_trip_as_json() {
        let op = SpotifyOp::SetKey {
            key: "spak_x".into(),
        };
        let text = serde_json::to_string(&op).unwrap();
        assert!(text.contains(r#""op":"set_key""#), "{text}");
        assert_eq!(serde_json::from_str::<SpotifyOp>(&text).unwrap(), op);

        let state = SpotifyState {
            status: SpotifyStatus::Failed("nope".into()),
            device_name: "Znicz".into(),
            ..SpotifyState::default()
        };
        let text = serde_json::to_string(&state).unwrap();
        assert!(text.contains(r#""state":"failed""#), "{text}");
        assert_eq!(serde_json::from_str::<SpotifyState>(&text).unwrap(), state);
    }

    #[test]
    fn an_unknown_error_kind_reads_as_other() {
        let kind: SpotifyErrorKind = serde_json::from_str(r#""from_the_future""#).unwrap();
        assert_eq!(kind, SpotifyErrorKind::Other);
    }

    #[test]
    fn the_config_defaults_to_the_znicz_device() {
        let config: SpotifyConfig = serde_json::from_str(r#"{"device_name":"Znicz"}"#).unwrap();
        assert_eq!(config, SpotifyConfig::default());
    }
}
