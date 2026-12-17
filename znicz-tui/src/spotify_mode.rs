//! The Spotify mode rules as pure functions: the seek and volume arithmetic, the
//! mute plan, the labels and the error plan. No IO. Which key does what is the key
//! table's (`keymap.rs`); `keeps_global` is the one key list left here, and `app`
//! still reads it as a guard.

use crossterm::event::{KeyCode, KeyEvent};

use crate::keymap::Action;
use znicz_core::{
    RepeatMode, SpotifyErrorKind, SpotifyOp, SpotifyRepeat, SpotifyState, ZniczError,
};

pub const SEEK_SMALL_SECS: i64 = 5;
pub const SEEK_LARGE_SECS: i64 = 30;
pub const VOLUME_STEP_PERCENT: i16 = 1;
/// The percent `m` restores to when no volume was remembered.
pub const UNMUTE_DEFAULT_PERCENT: u8 = 50;
pub const NOT_IN_MODE: &str = "not in Spotify mode";
pub const NOT_LOGGED_IN: &str = "Spotify: log in under Settings → Spotify (7)";
/// The toast when the login is lost while Spotify mode is on; the mode is left.
pub const LOGGED_OUT: &str = "Spotify: logged out; O again after logging in";
pub const NO_STOP: &str = "Spotify has no stop: Space pauses";
pub const NOTHING_PLAYING: &str = "Nothing is playing on Spotify";
pub const ONE_TRACK_AT_A_TIME: &str = "Spotify's queue takes one track at a time";
pub const NO_VOLUME: &str = "Spotify does not report this device's volume";
/// The toast when a request has no connection to Spotify in this session.
pub const NO_LANE: &str = "Spotify is not connected in this session";
/// The message row when a change or a read did not answer in time.
pub const NETWORK_TEXT: &str =
    "Spotify did not answer: the change may still happen; the next status read shows the truth";
/// Whether a key keeps its global meaning in Spotify mode: the digits `1`–`7`, `?`, `q`,
/// `v`, `i`, `O`, and Tab. A digit leaves the mode and opens its entry, except `5` (the
/// Connect devices page, which keeps the mode) and `4` (back to the browser from that page).
pub fn keeps_global(key: KeyEvent) -> bool {
    matches!(
        key.code,
        KeyCode::Char('1'..='7' | 'q' | '?' | 'v' | 'i' | 'O') | KeyCode::Tab | KeyCode::BackTab
    )
}

/// The actions that drive Spotify's playback in the mode: play or pause, the track
/// steps, seek, volume, mute, repeat, shuffle and the refused stop.
pub fn is_transport(action: Action) -> bool {
    matches!(
        action,
        Action::PlayPause
            | Action::NextTrack
            | Action::PreviousTrack
            | Action::SeekBackward5
            | Action::SeekForward5
            | Action::SeekBackward30
            | Action::SeekForward30
            | Action::VolumeDown
            | Action::VolumeUp
            | Action::Mute
            | Action::CycleRepeat
            | Action::ToggleShuffle
            | Action::Stop
    )
}

/// The seek target, clamped to `[0, duration]`. A zero duration is unknown: the
/// target is clamped at zero only.
pub fn seek_target(progress_ms: u64, delta_secs: i64, duration_ms: u64) -> u64 {
    let target = progress_ms as i64 + delta_secs * 1_000;
    if duration_ms == 0 {
        return target.max(0) as u64;
    }
    target.clamp(0, duration_ms as i64) as u64
}

/// `percent + delta`, clamped to 0..=100.
pub fn percent_after(percent: u8, delta: i16) -> u8 {
    (i16::from(percent) + delta).clamp(0, 100) as u8
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MuteAction {
    /// Remember `remember` and set volume 0.
    Mute { remember: u8 },
    /// Set volume to this percent and forget the remembered one.
    Unmute(u8),
    /// Nothing to do: the device reports no volume, so there is nothing to mute or restore.
    Nothing,
}

/// Decide `m`. `volume` is the device's percent (`None` when unknown); `restore` is the remembered percent.
pub fn mute_action(volume: Option<u8>, restore: Option<u8>) -> MuteAction {
    match (volume, restore) {
        (Some(percent), _) if percent > 0 => MuteAction::Mute { remember: percent },
        (Some(0), Some(percent)) | (None, Some(percent)) => MuteAction::Unmute(percent),
        (Some(0), None) => MuteAction::Unmute(UNMUTE_DEFAULT_PERCENT),
        _ => MuteAction::Nothing,
    }
}

/// Unix time in milliseconds: the clock the seek reads, to place the playhead.
pub fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

pub fn repeat_mode(repeat: SpotifyRepeat) -> RepeatMode {
    match repeat {
        SpotifyRepeat::Off => RepeatMode::Off,
        SpotifyRepeat::Context => RepeatMode::All,
        SpotifyRepeat::Track => RepeatMode::One,
    }
}

/// `♫ Spotify: <title> — <artist> · O to switch`, when something plays with an item.
pub fn now_playing_line(state: &SpotifyState) -> Option<String> {
    let playback = state.playback.as_ref()?;
    if !playback.is_playing {
        return None;
    }
    let item = playback.item.as_ref()?;
    let artist = item.artist_line();
    if artist.is_empty() {
        Some(format!("♫ Spotify: {} · O to switch", item.title))
    } else {
        Some(format!(
            "♫ Spotify: {} — {} · O to switch",
            item.title, artist
        ))
    }
}

/// The message row text for an error of a change or a read, and whether it stops polling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorPlan {
    pub text: String,
    pub stops_polling: bool,
    pub reread: bool,
}

pub fn error_plan(kind: SpotifyErrorKind, message: &str) -> ErrorPlan {
    match kind {
        SpotifyErrorKind::Network => ErrorPlan {
            text: NETWORK_TEXT.to_string(),
            stops_polling: false,
            reread: true,
        },
        SpotifyErrorKind::OutdatedPlayer | SpotifyErrorKind::NoService => ErrorPlan {
            text: message.to_string(),
            stops_polling: true,
            reread: false,
        },
        _ => ErrorPlan {
            text: message.to_string(),
            stops_polling: false,
            reread: false,
        },
    }
}

/// The plan for any error of a Spotify call: a Spotify error by its kind, any other by its text.
pub fn error_plan_for(error: &ZniczError) -> ErrorPlan {
    match error {
        ZniczError::Spotify { kind, message } => error_plan(*kind, message),
        other => ErrorPlan {
            text: other.to_string(),
            stops_polling: false,
            reread: false,
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lane {
    Transport,
    Browse,
}

/// Transport ops go to the transport lane; everything else to the browse lane.
pub fn lane(op: &SpotifyOp) -> Lane {
    match op {
        SpotifyOp::Play { .. }
        | SpotifyOp::Pause
        | SpotifyOp::Next
        | SpotifyOp::Previous
        | SpotifyOp::Seek { .. }
        | SpotifyOp::SetVolume { .. }
        | SpotifyOp::SetRepeat { .. }
        | SpotifyOp::SetShuffle { .. }
        | SpotifyOp::QueueAdd { .. }
        | SpotifyOp::Transfer { .. } => Lane::Transport,
        _ => Lane::Browse,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use znicz_core::{SpotifyLogin, SpotifyPlayback, SpotifyTrack};

    #[test]
    fn seek_target_clamps_to_zero_and_duration() {
        assert_eq!(seek_target(2_000, -5, 180_000), 0);
        assert_eq!(seek_target(178_000, 30, 180_000), 180_000);
        assert_eq!(
            seek_target(10_000, 5, 0),
            15_000,
            "no duration: clamped only at zero"
        );
        assert_eq!(
            seek_target(10_000, -30, 0),
            0,
            "no duration: still not below zero"
        );
        assert_eq!(seek_target(10_000, 5, 180_000), 15_000);
    }

    #[test]
    fn volume_steps_one_percent_and_clamps() {
        assert_eq!(percent_after(100, 1), 100);
        assert_eq!(percent_after(0, -1), 0);
        assert_eq!(percent_after(40, 1), 41);
    }

    #[test]
    fn mute_remembers_the_volume_and_restores_it() {
        assert_eq!(
            mute_action(Some(40), None),
            MuteAction::Mute { remember: 40 }
        );
        assert_eq!(mute_action(Some(0), Some(40)), MuteAction::Unmute(40));
        assert_eq!(
            mute_action(Some(0), None),
            MuteAction::Unmute(UNMUTE_DEFAULT_PERCENT),
            "a silent device with nothing remembered comes back at 50 %"
        );
        assert_eq!(mute_action(Some(0), Some(0)), MuteAction::Unmute(0));
    }

    #[test]
    fn mute_with_unknown_volume_does_nothing() {
        assert_eq!(mute_action(None, None), MuteAction::Nothing);
        assert_eq!(mute_action(None, Some(30)), MuteAction::Unmute(30));
    }

    #[test]
    fn repeat_maps_to_znicz_labels() {
        assert_eq!(repeat_mode(SpotifyRepeat::Off), RepeatMode::Off);
        assert_eq!(repeat_mode(SpotifyRepeat::Context), RepeatMode::All);
        assert_eq!(repeat_mode(SpotifyRepeat::Track), RepeatMode::One);
    }

    fn state_playing(title: &str, artists: &[&str], is_playing: bool) -> SpotifyState {
        let item = SpotifyTrack {
            uri: "spotify:track:1".into(),
            title: title.into(),
            artists: artists.iter().map(|a| a.to_string()).collect(),
            ..SpotifyTrack::default()
        };
        SpotifyState {
            login: SpotifyLogin::LoggedIn,
            account: None,
            playback: Some(SpotifyPlayback {
                item: Some(item),
                unsupported: false,
                is_playing,
                progress_ms: 0,
                read_at_ms: 0,
                repeat: SpotifyRepeat::Off,
                shuffle: false,
                device: None,
                context_uri: None,
            }),
            devices: Vec::new(),
            last_error: None,
        }
    }

    #[test]
    fn the_now_playing_line_needs_a_playing_track() {
        let playing = state_playing("So What", &["Miles Davis"], true);
        assert_eq!(
            now_playing_line(&playing).as_deref(),
            Some("♫ Spotify: So What — Miles Davis · O to switch")
        );
        let paused = state_playing("So What", &["Miles Davis"], false);
        assert_eq!(now_playing_line(&paused), None);
        assert_eq!(now_playing_line(&SpotifyState::default()), None);
    }

    #[test]
    fn a_network_error_says_it_may_still_happen_and_rereads() {
        let plan = error_plan(SpotifyErrorKind::Network, "timed out");
        assert!(plan.reread && !plan.stops_polling);
        assert!(plan.text.contains("may still happen"));
    }

    #[test]
    fn an_old_player_stops_polling_and_says_why() {
        assert!(error_plan(SpotifyErrorKind::OutdatedPlayer, "old").stops_polling);
        assert!(error_plan(SpotifyErrorKind::NoService, "none").stops_polling);
    }

    #[test]
    fn a_device_error_keeps_its_message_and_does_not_stop_polling() {
        let plan = error_plan(SpotifyErrorKind::NoActiveDevice, "Pick a device with ,");
        assert_eq!(plan.text, "Pick a device with ,");
        assert!(!plan.stops_polling && !plan.reread);
    }

    #[test]
    fn transport_ops_are_on_the_transport_lane() {
        assert_eq!(lane(&SpotifyOp::Pause), Lane::Transport);
        assert_eq!(
            lane(&SpotifyOp::Transfer {
                device_id: "d".into(),
                play: true
            }),
            Lane::Transport
        );
        assert_eq!(
            lane(&SpotifyOp::Search {
                query: "x".into(),
                kinds: vec![],
                offset: 0,
                limit: 10
            }),
            Lane::Browse
        );
        assert_eq!(lane(&SpotifyOp::Devices), Lane::Browse);
    }
}
