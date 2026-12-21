//! The pause rule between Znicz and Spotify, run by the player process.
//!
//! - Spotify starts (Soloist moves into playing, from a Spotify app or a Znicz
//!   key): the service's `on_start_playback` pauses the engine, if it plays.
//! - Znicz starts: a watcher sees the engine start playing and asks Soloist to
//!   pause. That only queues a message on a local WebSocket, so the watcher
//!   makes the call itself.
//!
//! The two cannot loop. The first only moves the engine away from `Playing`,
//! and the watcher acts only on a start; a pause of Soloist is not a start.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use znicz_core::{Command, PlaybackStatus, PlayerHandle, SpotifyConfig};
use znicz_spotify::{Paths, ServiceOptions, SpotifyService};

/// How often the watcher samples the engine.
const SAMPLE: Duration = Duration::from_millis(250);

/// The engine's status right now.
fn status(player: &PlayerHandle) -> PlaybackStatus {
    player
        .state_arc()
        .read()
        .map(|s| s.status)
        .unwrap_or_else(|e| e.into_inner().status)
}

/// The watcher's sample history. It reports whether the newest sample is a
/// start: a move into `Playing` from a status that was not `Playing` on either
/// of the two samples before it. So a one-sample `Stopped` gap between two
/// `Playing` samples (a track change) does not count, and a start that the
/// previous sample already counted is not counted again.
pub(crate) struct StartDetector {
    before: PlaybackStatus,
    prev: PlaybackStatus,
}

impl StartDetector {
    /// `initial` is the first sample, taken when the watcher starts.
    pub(crate) fn new(initial: PlaybackStatus) -> Self {
        Self {
            before: initial,
            prev: initial,
        }
    }

    /// Record the next sample and say whether it is a start.
    pub(crate) fn observe(&mut self, now: PlaybackStatus) -> bool {
        let start = now == PlaybackStatus::Playing
            && self.prev != PlaybackStatus::Playing
            && self.before != PlaybackStatus::Playing;
        self.before = self.prev;
        self.prev = now;
        start
    }
}

/// Pause the engine, but only while it plays. `Pause` on a Stopped engine
/// sets its status to `Paused`, which would misreport a stopped player.
///
/// Called on the Spotify service's thread. It only queues the command: it does
/// not wait for the engine.
pub fn pause_engine_if_playing(player: &PlayerHandle) {
    if status(player) != PlaybackStatus::Playing {
        return;
    }
    if let Err(e) = player.send(Command::Pause) {
        tracing::warn!(error = %e, "could not pause Znicz for Spotify");
    }
}

/// Build the player's Spotify service. `None` only when the system names no
/// data folder; with no key or no Soloist the service still runs and says so.
pub fn start_service(config: SpotifyConfig, player: &PlayerHandle) -> Option<Arc<SpotifyService>> {
    let Some(paths) = Paths::from_env() else {
        tracing::warn!("no data folder for Soloist: Spotify is unavailable");
        return None;
    };
    // A clone of the player handle is cheap and owns nothing of the service,
    // so the service and the player do not keep each other alive.
    let engine = player.clone();
    let options = ServiceOptions {
        paths,
        on_start_playback: Box::new(move || pause_engine_if_playing(&engine)),
    };
    Some(Arc::new(SpotifyService::start(config, options)))
}

/// Watch the engine until `stop` is set. Each start pauses Soloist, if it plays.
pub fn spawn_pause_watcher(
    player: PlayerHandle,
    spotify: Arc<SpotifyService>,
    stop: Arc<AtomicBool>,
) -> std::io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name("znicz-spotify-pause".into())
        .spawn(move || {
            let mut detector = StartDetector::new(status(&player));
            while !stop.load(Ordering::SeqCst) {
                thread::sleep(SAMPLE);
                if detector.observe(status(&player)) {
                    spotify.pause_if_playing();
                }
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use znicz_core::PlaybackStatus::{Paused, Playing, Stopped};

    /// Feed `samples` after `initial` (the watcher's first sample) and collect
    /// what each one reports.
    fn observe_all(initial: PlaybackStatus, samples: &[PlaybackStatus]) -> Vec<bool> {
        let mut detector = StartDetector::new(initial);
        samples.iter().map(|&now| detector.observe(now)).collect()
    }

    #[test]
    fn an_engine_that_starts_out_playing_does_not_trigger() {
        assert_eq!(observe_all(Playing, &[Playing, Playing]), [false, false]);
    }

    #[test]
    fn stopped_stopped_playing_triggers_on_the_playing_sample() {
        assert_eq!(observe_all(Stopped, &[Stopped, Playing]), [false, true]);
        assert_eq!(observe_all(Paused, &[Paused, Playing]), [false, true]);
    }

    #[test]
    fn a_track_change_gap_does_not_trigger() {
        // Playing, Stopped (the one-sample gap), Playing.
        assert_eq!(observe_all(Playing, &[Stopped, Playing]), [false, false]);
    }

    #[test]
    fn a_start_is_counted_once() {
        // Stopped, then Playing twice: only the first Playing is a start.
        assert_eq!(observe_all(Stopped, &[Playing, Playing]), [true, false]);
    }

    #[test]
    fn a_pause_by_the_engine_is_not_a_start() {
        assert_eq!(observe_all(Playing, &[Playing, Paused]), [false, false]);
    }

    #[test]
    fn pausing_for_spotify_leaves_a_stopped_engine_stopped() {
        let (player, _thread) = znicz_core::spawn_player(znicz_core::AudioConfig::default());
        pause_engine_if_playing(&player);
        // A state-neutral command, sent after the pause would have been: its
        // answer means the engine has processed everything sent before it.
        let _ = player.send_blocking(znicz_core::Command::SetMuted(false));
        assert_eq!(player.state().status, Stopped);
    }
}
