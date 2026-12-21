//! The `spotify_status` tool's JSON, and Spotify errors as tool errors.

use std::time::{SystemTime, UNIX_EPOCH};

use rmcp::ErrorData as McpError;
use serde_json::json;
use znicz_core::{SpotifyState, SpotifyStatus, ZniczError};

/// A Spotify failure as a tool error. The kind goes in the error's `data`, so
/// agents can branch on it; the message is the text the user would see.
pub fn error_of(error: ZniczError) -> McpError {
    match error {
        ZniczError::Spotify { kind, message } => {
            McpError::internal_error(message, Some(json!({ "kind": kind })))
        }
        other => McpError::internal_error(other.to_string(), None),
    }
}

/// Unix time in milliseconds, for the playback position.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The state's name, as `SpotifyStatus` serializes its tag.
fn state_label(status: &SpotifyStatus) -> &'static str {
    match status {
        SpotifyStatus::NoKey => "no_key",
        SpotifyStatus::NotInstalled => "not_installed",
        SpotifyStatus::Unsupported => "unsupported",
        SpotifyStatus::Installing => "installing",
        SpotifyStatus::Pairing => "pairing",
        SpotifyStatus::Starting => "starting",
        SpotifyStatus::Ready => "ready",
        SpotifyStatus::Expired => "expired",
        SpotifyStatus::Failed(_) => "failed",
    }
}

/// The `spotify_status` result. The position moves on from the last report
/// while playing, as the TUI shows it.
pub fn status_json(state: &SpotifyState, now_ms: u64) -> serde_json::Value {
    let playing = state.playback.as_ref().and_then(|p| {
        let track = p.item.as_ref()?;
        Some(json!({
            "title": track.title,
            "artists": track.artists,
            "album": track.album,
            "is_playing": p.is_playing,
            "progress_ms": p.progress_at(now_ms),
            "duration_ms": track.duration_ms,
            "volume_percent": p.volume_percent,
        }))
    });
    json!({
        "state": state_label(&state.status),
        "summary": state.status.describe(&state.device_name),
        "key_set": state.key_set,
        "installed": state.binary.is_some(),
        "device_name": state.device_name,
        "playing": playing,
        "last_error": state.last_error,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use znicz_core::{SpotifyErrorKind, SpotifyPlayback, SpotifyTrack};

    #[test]
    fn the_labels_match_the_serialized_tags() {
        for status in [
            SpotifyStatus::NoKey,
            SpotifyStatus::NotInstalled,
            SpotifyStatus::Unsupported,
            SpotifyStatus::Installing,
            SpotifyStatus::Pairing,
            SpotifyStatus::Starting,
            SpotifyStatus::Ready,
            SpotifyStatus::Expired,
            SpotifyStatus::Failed("x".into()),
        ] {
            let tagged = serde_json::to_value(&status).unwrap();
            assert_eq!(tagged["state"], state_label(&status));
        }
    }

    #[test]
    fn a_fresh_player_has_nothing_playing() {
        let json = status_json(&SpotifyState::default(), 0);
        assert_eq!(json["state"], "no_key");
        assert_eq!(json["summary"], "no API key");
        assert_eq!(json["installed"], false);
        assert!(json["playing"].is_null());
    }

    #[test]
    fn the_position_moves_on_while_playing() {
        let state = SpotifyState {
            status: SpotifyStatus::Ready,
            playback: Some(SpotifyPlayback {
                item: Some(SpotifyTrack {
                    title: "So What".into(),
                    duration_ms: 545_000,
                    ..SpotifyTrack::default()
                }),
                is_playing: true,
                progress_ms: 1_000,
                read_at_ms: 10_000,
                volume_percent: None,
            }),
            ..SpotifyState::default()
        };
        let json = status_json(&state, 12_500);
        assert_eq!(json["playing"]["progress_ms"], 3_500);
        assert_eq!(json["playing"]["is_playing"], true);
    }

    #[test]
    fn errors_carry_their_kind() {
        let error = error_of(ZniczError::Spotify {
            kind: SpotifyErrorKind::NotReady,
            message: "Soloist is not ready (no API key)".into(),
        });
        assert_eq!(error.message, "Soloist is not ready (no API key)");
        assert_eq!(error.data.unwrap()["kind"], "not_ready");
    }
}
