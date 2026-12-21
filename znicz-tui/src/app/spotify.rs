//! Spotify Soloist in the TUI: the status poll, which player Now Playing shows,
//! the transport keys while Soloist is in front, and what the Settings →
//! Spotify rows do. A further `impl App` beside `app.rs`.
//!
//! Soloist plays on its own; Znicz only shows it and steers it. The player
//! pauses one engine when the other starts, so at most one of them plays.

use std::time::{Duration, Instant};

use znicz_core::{
    DEFAULT_DEVICE_NAME, PlaybackStatus, PlayerState, SpotifyErrorKind, SpotifyOp, SpotifyState,
    SpotifyStatus, ZniczError,
};

use super::App;
use super::settings_ui::SliderPrompt;
use crate::keymap::Action;
use crate::line_edit::LineEdit;
use crate::settings::{Row, SpotifyView, Tab};
use crate::spotify_worker::{Done, SpotifyAsk};

pub const SEEK_SMALL_SECS: i64 = 5;
pub const SEEK_LARGE_SECS: i64 = 30;
pub const VOLUME_STEP_PERCENT: i16 = 1;
/// The percent `m` restores to when no volume was remembered.
pub const UNMUTE_DEFAULT_PERCENT: u8 = 50;

/// How often the status is read while Soloist is in front, is being set up, or
/// the Spotify tab shows it.
const FAST_POLL: Duration = Duration::from_millis(500);
/// How often it is read otherwise, to notice playback started from a Spotify app.
const SLOW_POLL: Duration = Duration::from_secs(3);

pub const NO_VOLUME: &str = "Soloist has not reported its volume yet";
pub const NO_LANE: &str = "Spotify is not connected in this session";
pub const NOT_THERE: &str = "repeat and shuffle for Spotify are in the Spotify app";

/// A question over the Settings page that waits for Enter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SpotifyConfirm {
    /// Pair again, though Soloist is signed in.
    Pair,
}

/// Unix time in milliseconds: the clock the seek reads, to place the playhead.
pub fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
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

/// Which player Now Playing shows after a status read and a look at the engine.
/// Soloist comes to the front when it plays, and leaves it when the engine
/// plays or Soloist has nothing loaded. Otherwise the last one stays.
pub fn front_after(was_front: bool, spotify: &SpotifyState, engine: PlaybackStatus) -> bool {
    if spotify.track().is_none() {
        return false;
    }
    if spotify.is_playing() {
        return true;
    }
    if engine == PlaybackStatus::Playing {
        return false;
    }
    was_front
}

impl App {
    /// Whether Now Playing and the transport keys are Soloist's.
    pub(crate) fn spotify_in_front(&self) -> bool {
        self.spotify_front
    }

    /// What the Settings → Spotify rows show.
    pub(crate) fn spotify_view(&self) -> SpotifyView {
        SpotifyView {
            state: self.spotify_state.clone(),
            device_name: self.spotify.device_name.clone(),
            unavailable: self.spotify_unavailable.clone(),
        }
    }

    /// Send a Settings request (install, key, pairing, the device name) to the
    /// settings lane. Toasts and returns false when that lane is not running.
    pub(crate) fn ask_spotify(&mut self, tag: SpotifyAsk, op: SpotifyOp) -> bool {
        let sent = self
            .spotify_worker
            .as_ref()
            .is_some_and(|worker| worker.send(tag, op));
        if !sent {
            self.toasts.warn(NO_LANE);
        }
        sent
    }

    /// Send a transport op to its own lane, so a slow Settings request never
    /// holds up Pause. Toasts and returns false when that lane is not running.
    fn send_transport(&mut self, op: SpotifyOp) -> bool {
        let sent = self
            .spotify_transport
            .as_ref()
            .is_some_and(|worker| worker.send(SpotifyAsk::Transport, op));
        if !sent {
            self.toasts.warn(NO_LANE);
        }
        // The next read shows what Soloist made of it.
        self.spotify_polled_at = None;
        sent
    }

    /// How often the status is read. None when the player does not answer Spotify.
    pub(crate) fn spotify_poll_every(&self) -> Option<Duration> {
        if self.spotify_unavailable.is_some() || self.spotify_main.is_none() {
            return None;
        }
        let watched = self.spotify_front
            || self.spotify_state.status.is_busy()
            || (self.settings_page_open() && self.settings_tab == Tab::Spotify);
        Some(if watched { FAST_POLL } else { SLOW_POLL })
    }

    /// Each tick: take the lanes' replies, then read the status when it is due.
    pub(crate) fn poll_spotify(&mut self) {
        let mut replies = Vec::new();
        for lane in [&self.spotify_worker, &self.spotify_transport] {
            while let Some(done) = lane.as_ref().and_then(|w| w.try_recv()) {
                replies.push(done);
            }
        }
        for done in replies {
            self.on_spotify_done(done);
        }
        let Some(every) = self.spotify_poll_every() else {
            return;
        };
        if self
            .spotify_polled_at
            .is_some_and(|at| at.elapsed() < every)
        {
            return;
        }
        self.spotify_polled_at = Some(Instant::now());
        let Some(host) = self.spotify_main.clone() else {
            return;
        };
        match host.try_state() {
            Ok(state) => self.on_spotify_state(state),
            Err(ZniczError::Spotify {
                kind: SpotifyErrorKind::NoService | SpotifyErrorKind::OutdatedPlayer,
                message,
            }) => {
                self.spotify_unavailable = Some(message);
                self.spotify_front = false;
            }
            // The next read shows the truth; do not log every 500 ms at warn.
            Err(e) => tracing::debug!("spotify status: {e}"),
        }
    }

    /// A status read. A state change worth knowing about is toasted once.
    pub(crate) fn on_spotify_state(&mut self, state: SpotifyState) {
        let before = std::mem::replace(&mut self.spotify_state, state);
        let now = &self.spotify_state.status;
        if *now == before.status {
            return;
        }
        match now {
            SpotifyStatus::Ready => self.toasts.success(format!(
                "Spotify: “{}” is in your Spotify devices",
                self.spotify_state.device_name
            )),
            SpotifyStatus::Expired => self
                .toasts
                .warn("Spotify: the Soloist build expired; install it again in Settings → Spotify"),
            SpotifyStatus::Failed(reason) => self.toasts.error(format!("Spotify: {reason}")),
            _ => {}
        }
    }

    /// Bring Soloist to the front, or send it back, from the last status read and
    /// the engine's state. Called once a frame with the state the frame draws.
    pub(crate) fn update_spotify_front(&mut self, engine: &PlayerState) {
        let front = front_after(self.spotify_front, &self.spotify_state, engine.status);
        if front != self.spotify_front {
            self.spotify_front = front;
            self.spotify_mute_restore = None;
            // The Stage's cover and title change with the player shown.
            self.cover_draw_key = None;
        }
    }

    /// A lane's reply, by what asked for it.
    fn on_spotify_done(&mut self, done: Done<SpotifyAsk>) {
        match (done.tag, done.result) {
            (SpotifyAsk::Transport, Err(error)) => {
                self.toasts.error(error.to_string());
                self.spotify_polled_at = None;
            }
            (SpotifyAsk::SetKey { cleared: true }, Ok(_)) => {
                self.toasts.info("Spotify: API key removed");
            }
            (SpotifyAsk::SetKey { cleared: false }, Ok(_)) => {
                self.toasts.success("Spotify: API key saved");
            }
            (SpotifyAsk::Pair, Ok(_)) => self
                .toasts
                .info("Spotify: pick the device in a Spotify app on the same network"),
            (_, Err(error)) => self.toasts.error(error.to_string()),
            (_, Ok(_)) => {}
        }
        // Whatever happened, the rows show it at the next read.
        self.spotify_polled_at = None;
    }

    /// A transport action while Soloist is in front. False for an action that is
    /// not transport, so the key keeps its Znicz meaning.
    pub(crate) fn spotify_transport_key(&mut self, action: Action) -> bool {
        match action {
            Action::PlayPause => {
                let op = if self.spotify_state.is_playing() {
                    SpotifyOp::Pause
                } else {
                    SpotifyOp::Play
                };
                self.send_transport(op);
            }
            // Soloist has no stop: `s` pauses it.
            Action::Stop => {
                self.send_transport(SpotifyOp::Pause);
            }
            Action::NextTrack => {
                self.send_transport(SpotifyOp::Next);
            }
            Action::PreviousTrack => {
                self.send_transport(SpotifyOp::Previous);
            }
            Action::SeekBackward5 => self.spotify_seek(-SEEK_SMALL_SECS),
            Action::SeekForward5 => self.spotify_seek(SEEK_SMALL_SECS),
            Action::SeekBackward30 => self.spotify_seek(-SEEK_LARGE_SECS),
            Action::SeekForward30 => self.spotify_seek(SEEK_LARGE_SECS),
            Action::VolumeDown => self.spotify_volume_step(-VOLUME_STEP_PERCENT),
            Action::VolumeUp => self.spotify_volume_step(VOLUME_STEP_PERCENT),
            Action::Mute => self.spotify_mute(),
            Action::CycleRepeat | Action::ToggleShuffle => self.toasts.info(NOT_THERE),
            _ => return false,
        }
        true
    }

    /// Seek by `secs` from the playhead, clamped to the track.
    fn spotify_seek(&mut self, secs: i64) {
        let Some(playback) = self.spotify_state.playback.as_ref() else {
            return;
        };
        let duration = playback.item.as_ref().map_or(0, |t| t.duration_ms);
        let position_ms = seek_target(playback.progress_at(now_unix_ms()), secs, duration);
        if self.send_transport(SpotifyOp::Seek { position_ms })
            && let Some(playback) = self.spotify_state.playback.as_mut()
        {
            // The next press builds on this one, not on the last read.
            playback.progress_ms = position_ms;
            playback.read_at_ms = now_unix_ms();
        }
    }

    /// Move Soloist's volume by `delta` percent points.
    fn spotify_volume_step(&mut self, delta: i16) {
        match self.spotify_volume_percent() {
            Some(percent) => {
                self.spotify_send_volume_percent(percent_after(percent, delta));
                self.spotify_mute_restore = None;
            }
            None => self.toasts.info(NO_VOLUME),
        }
    }

    /// `m`: silence Soloist and remember its volume, or bring that volume back.
    fn spotify_mute(&mut self) {
        let volume = self.spotify_volume_percent();
        match (volume, self.spotify_mute_restore) {
            (Some(percent), _) if percent > 0 => {
                if self.spotify_send_volume_percent(0) {
                    self.spotify_mute_restore = Some(percent);
                }
            }
            (Some(_) | None, Some(percent)) => {
                if self.spotify_send_volume_percent(percent) {
                    self.spotify_mute_restore = None;
                }
            }
            (Some(_), None) => {
                self.spotify_send_volume_percent(UNMUTE_DEFAULT_PERCENT);
            }
            (None, None) => self.toasts.info(NO_VOLUME),
        }
    }

    fn spotify_volume_percent(&self) -> Option<u8> {
        self.spotify_state.playback.as_ref()?.volume_percent
    }

    /// Set Soloist to `percent`. Once sent, the state has it too, so the next
    /// press builds on it; the next read overwrites it.
    fn spotify_send_volume_percent(&mut self, percent: u8) -> bool {
        let sent = self.send_transport(SpotifyOp::SetVolume {
            volume: f32::from(percent) / 100.0,
        });
        if sent && let Some(playback) = self.spotify_state.playback.as_mut() {
            playback.volume_percent = Some(percent);
        }
        sent
    }

    /// Enter on a Spotify row in Settings.
    pub(crate) fn spotify_row_enter(&mut self, row: &Row) {
        if self.spotify_unavailable.is_some() {
            return;
        }
        match row {
            Row::Soloist => {
                if !matches!(
                    self.spotify_state.status,
                    SpotifyStatus::Installing | SpotifyStatus::Unsupported
                ) && self.ask_spotify(SpotifyAsk::Install, SpotifyOp::Install)
                {
                    self.toasts.info("Spotify: downloading Soloist…");
                }
            }
            Row::ApiKey => self.open_spotify_prompt(row, String::new()),
            Row::DeviceName => {
                let name = self.spotify.device_name.clone();
                self.open_spotify_prompt(row, name);
            }
            Row::SpotifyStatus => {
                let state = &self.spotify_state;
                if !state.key_set || state.binary.is_none() {
                    return;
                }
                match state.status {
                    SpotifyStatus::Pairing | SpotifyStatus::Installing => {}
                    // A signed-in Soloist forgets its account: ask first.
                    SpotifyStatus::Ready => self.spotify_confirm = Some(SpotifyConfirm::Pair),
                    _ => self.pair_spotify(),
                }
            }
            _ => {}
        }
    }

    fn open_spotify_prompt(&mut self, row: &Row, text: String) {
        self.settings_prompt = Some(SliderPrompt {
            row: row.clone(),
            text: LineEdit::from_text(text),
            error: None,
        });
    }

    fn pair_spotify(&mut self) {
        self.ask_spotify(SpotifyAsk::Pair, SpotifyOp::Pair);
    }

    /// Enter on the question over the page.
    pub(crate) fn confirm_spotify(&mut self) {
        match self.spotify_confirm.take() {
            Some(SpotifyConfirm::Pair) => self.pair_spotify(),
            None => {}
        }
    }

    /// Enter in the API key or device name prompt. A refused value keeps the
    /// prompt open with what it must be.
    pub(crate) fn submit_spotify_prompt(&mut self) {
        let Some(prompt) = self.settings_prompt.as_mut() else {
            return;
        };
        let text = prompt.text.as_str().trim().to_string();
        match prompt.row {
            Row::ApiKey => {
                if !text.is_empty() && znicz_spotify::key::clean_key(&text).is_err() {
                    prompt.error = crate::settings::prompt_range(&Row::ApiKey);
                    return;
                }
                self.settings_prompt = None;
                let cleared = text.is_empty();
                // The key goes to the player, which keeps it in its own file; it is never
                // written to config.toml.
                self.ask_spotify(
                    SpotifyAsk::SetKey { cleared },
                    SpotifyOp::SetKey { key: text },
                );
            }
            Row::DeviceName => {
                self.settings_prompt = None;
                let name = if text.is_empty() {
                    DEFAULT_DEVICE_NAME.to_string()
                } else {
                    text
                };
                self.change_with(&Row::DeviceName, |app| {
                    let changed = app.spotify.device_name != name;
                    app.spotify.device_name = name;
                    changed
                });
            }
            _ => self.settings_prompt = None,
        }
    }

    /// After the device name was saved: the player gets it, and Soloist starts again under it.
    pub(crate) fn send_spotify_config(&mut self) {
        let config = self.spotify.clone();
        self.ask_spotify(SpotifyAsk::Configure, SpotifyOp::Configure { config });
    }
}

#[cfg(test)]
pub(crate) mod tests;
