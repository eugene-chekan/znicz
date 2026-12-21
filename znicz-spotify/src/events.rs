//! Soloist's WebSocket messages, turned into the playback snapshot.
//!
//! Every message is a JSON object with a `type`. The ones Znicz reads:
//!
//! | `type` | Fields |
//! | --- | --- |
//! | `auth_state` | `logged_in` |
//! | `playback_state` | `status`, `item`, `position`, `volume` |
//! | `track_changed` | `item` |
//! | `playback_changed` | `status`: `playing`, `paused`, `buffering` or `idle` |
//! | `position_sync` | `position` |
//! | `volume_changed` | `volume` |
//! | `error` | `message` |
//!
//! `position` is `{position_ms, timestamp_ms, speed}`: the position at a Unix
//! time, moving at `speed` (0 while paused). Anything else is ignored, so a
//! newer Soloist with more messages still works.

use serde_json::Value;
use znicz_core::{SpotifyPlayback, SpotifyTrack};

/// What a message changed besides the playback snapshot.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Effects {
    /// `Some` when Soloist said whether it is signed in.
    pub logged_in: Option<bool>,
    /// Soloist moved into playing from not playing.
    pub started: bool,
    /// An error Soloist reported, to show to the user.
    pub error: Option<String>,
}

/// Apply one message to `playback`. `now_ms` is Unix milliseconds, used when
/// a position comes without its timestamp.
pub(crate) fn apply(playback: &mut SpotifyPlayback, text: &str, now_ms: u64) -> Effects {
    let mut effects = Effects::default();
    let Ok(message) = serde_json::from_str::<Value>(text) else {
        tracing::debug!(text, "Soloist sent something that is not JSON");
        return effects;
    };
    let was_playing = playback.is_playing;
    match message["type"].as_str().unwrap_or_default() {
        "auth_state" => effects.logged_in = message["logged_in"].as_bool(),
        "playback_state" => {
            playback.item = track(&message["item"]);
            set_position(playback, &message["position"], now_ms);
            set_volume(playback, &message["volume"]);
            set_status(playback, &message["status"]);
        }
        "track_changed" => playback.item = track(&message["item"]),
        "playback_changed" => set_status(playback, &message["status"]),
        "position_sync" => set_position(playback, &message["position"], now_ms),
        "volume_changed" => set_volume(playback, &message["volume"]),
        "error" => {
            effects.error = Some(
                message["message"]
                    .as_str()
                    .unwrap_or("Soloist reported an error")
                    .to_string(),
            );
        }
        _ => {}
    }
    effects.started = playback.is_playing && !was_playing;
    effects
}

/// `playing`, `paused` and `idle` decide; `buffering` keeps what was there.
/// `idle` means nothing is loaded any more.
fn set_status(playback: &mut SpotifyPlayback, status: &Value) {
    match status.as_str().unwrap_or_default() {
        "playing" => playback.is_playing = true,
        "paused" => playback.is_playing = false,
        "idle" => {
            playback.is_playing = false;
            playback.item = None;
            playback.progress_ms = 0;
        }
        _ => {}
    }
}

fn set_position(playback: &mut SpotifyPlayback, position: &Value, now_ms: u64) {
    let Some(position_ms) = position["position_ms"].as_u64() else {
        return;
    };
    let read_at = position["timestamp_ms"].as_u64().unwrap_or(now_ms);
    // A timestamp from the future is taken as now, so the bar never runs backwards.
    let read_at = read_at.min(now_ms);
    playback.progress_ms = position_ms;
    playback.read_at_ms = read_at;
    if let Some(speed) = position["speed"].as_f64() {
        playback.is_playing = speed > 0.0;
    }
}

fn set_volume(playback: &mut SpotifyPlayback, volume: &Value) {
    if let Some(volume) = volume.as_u64() {
        playback.volume_percent = Some(volume.min(100) as u8);
    }
}

/// The track in an `item`, or `None` for an empty or missing one.
fn track(item: &Value) -> Option<SpotifyTrack> {
    let uri = item["uri"].as_str().filter(|uri| !uri.is_empty())?;
    let decorations = &item["decorations"];
    let name = |entity: &Value| {
        entity["entity"]["decorations"]["identity"]["name"]
            .as_str()
            .map(str::to_string)
    };
    let artists = decorations["creators"]
        .as_array()
        .map(|creators| creators.iter().filter_map(name).collect())
        .unwrap_or_default();
    Some(SpotifyTrack {
        uri: uri.to_string(),
        title: decorations["identity"]["name"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
        artists,
        album: name(&decorations["parent"]).unwrap_or_default(),
        duration_ms: decorations["playback"]["duration_ms"]
            .as_u64()
            .unwrap_or_default(),
        image_url: cover(&decorations["visual_identity"]["cover"]),
    })
}

/// The cover URL, preferring the larger sizes a terminal can still use.
fn cover(covers: &Value) -> Option<String> {
    let covers = covers.as_array()?;
    ["large", "default", "xlarge", "small"]
        .iter()
        .find_map(|size| covers.iter().find(|c| c["size"] == *size))
        .or_else(|| covers.first())
        .and_then(|c| c["url"].as_str())
        .map(str::to_string)
}

/// A command for Soloist.
pub(crate) fn command(name: &str) -> Value {
    serde_json::json!({ "type": "command", "command": name })
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATE: &str = r#"{"type":"playback_state","status":"paused",
      "item":{"uri":"spotify:track:x","entity_type":"track","decorations":{
        "identity":{"name":"So What"},
        "creators":[{"entity":{"decorations":{"identity":{"name":"Miles Davis"}}}},
                    {"entity":{"decorations":{"identity":{"name":"John Coltrane"}}}}],
        "parent":{"entity":{"decorations":{"identity":{"name":"Kind of Blue"}}}},
        "playback":{"duration_ms":545000},
        "visual_identity":{"cover":[{"size":"small","url":"https://i/s"},{"size":"large","url":"https://i/l"}]}}},
      "position":{"position_ms":45000,"timestamp_ms":1000,"speed":0.0},"volume":65}"#;

    #[test]
    fn a_playback_state_fills_the_whole_snapshot() {
        let mut playback = SpotifyPlayback::default();
        let effects = apply(&mut playback, STATE, 2_000);
        assert_eq!(effects, Effects::default());
        let item = playback.item.as_ref().expect("a track");
        assert_eq!(item.title, "So What");
        assert_eq!(item.artist_line(), "Miles Davis, John Coltrane");
        assert_eq!(item.album, "Kind of Blue");
        assert_eq!(item.duration_ms, 545_000);
        assert_eq!(item.image_url.as_deref(), Some("https://i/l"));
        assert_eq!(playback.progress_ms, 45_000);
        assert_eq!(playback.read_at_ms, 1_000);
        assert_eq!(playback.volume_percent, Some(65));
        assert!(!playback.is_playing);
    }

    #[test]
    fn starting_to_play_is_reported_once() {
        let mut playback = SpotifyPlayback::default();
        apply(&mut playback, STATE, 2_000);
        let playing = r#"{"type":"playback_changed","status":"playing"}"#;
        assert!(apply(&mut playback, playing, 3_000).started);
        assert!(playback.is_playing);
        assert!(
            !apply(&mut playback, playing, 3_000).started,
            "already playing"
        );
        let buffering = r#"{"type":"playback_changed","status":"buffering"}"#;
        apply(&mut playback, buffering, 3_000);
        assert!(playback.is_playing, "buffering keeps the state");
        apply(
            &mut playback,
            r#"{"type":"playback_changed","status":"paused"}"#,
            3_000,
        );
        assert!(!playback.is_playing);
    }

    #[test]
    fn a_position_sync_moves_the_anchor_and_its_speed_says_playing() {
        let mut playback = SpotifyPlayback::default();
        let sync = r#"{"type":"position_sync","position":{"position_ms":1000,"timestamp_ms":500,"speed":1.0}}"#;
        assert!(apply(&mut playback, sync, 600).started);
        assert_eq!((playback.progress_ms, playback.read_at_ms), (1_000, 500));
        let no_stamp = r#"{"type":"position_sync","position":{"position_ms":7}}"#;
        apply(&mut playback, no_stamp, 900);
        assert_eq!((playback.progress_ms, playback.read_at_ms), (7, 900));
    }

    #[test]
    fn idle_and_empty_items_clear_the_track() {
        let mut playback = SpotifyPlayback::default();
        apply(&mut playback, STATE, 2_000);
        apply(
            &mut playback,
            r#"{"type":"track_changed","item":{"uri":""}}"#,
            2_000,
        );
        assert_eq!(playback.item, None);
        apply(&mut playback, STATE, 2_000);
        apply(
            &mut playback,
            r#"{"type":"playback_changed","status":"idle"}"#,
            2_000,
        );
        assert_eq!(playback.item, None);
        assert!(!playback.is_playing);
    }

    #[test]
    fn sign_in_errors_and_noise_are_told_apart() {
        let mut playback = SpotifyPlayback::default();
        let auth = apply(
            &mut playback,
            r#"{"type":"auth_state","logged_in":true}"#,
            0,
        );
        assert_eq!(auth.logged_in, Some(true));
        let error = apply(&mut playback, r#"{"type":"error","message":"bad key"}"#, 0);
        assert_eq!(error.error.as_deref(), Some("bad key"));
        let volume = apply(
            &mut playback,
            r#"{"type":"volume_changed","volume":250}"#,
            0,
        );
        assert_eq!(volume, Effects::default());
        assert_eq!(playback.volume_percent, Some(100), "capped");
        assert_eq!(apply(&mut playback, "not json", 0), Effects::default());
        assert_eq!(
            apply(&mut playback, r#"{"type":"from_the_future"}"#, 0),
            Effects::default()
        );
    }

    #[test]
    fn a_track_without_a_large_cover_takes_what_there_is() {
        let item = serde_json::json!({"uri":"spotify:track:y","decorations":{
            "visual_identity":{"cover":[{"size":"tiny","url":"https://i/t"}]}}});
        let track = track(&item).unwrap();
        assert_eq!(track.image_url.as_deref(), Some("https://i/t"));
        assert_eq!(track.title, "");
        assert!(track.artists.is_empty());
    }

    #[test]
    fn commands_have_the_command_type() {
        let pause = command("pause");
        assert_eq!(pause["type"], "command");
        assert_eq!(pause["command"], "pause");
    }
}
