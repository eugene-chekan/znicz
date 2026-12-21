//! `znicz spotify status | install | key | pair`. Each command autostarts the
//! player like the other CLI commands, then talks to it over IPC: the player
//! runs Soloist, so the player is what installs it and keeps its key. The
//! wording is pure functions here; `run` is the thin IO wrapper.

use std::io::{BufRead, Write};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use clap::Subcommand;
use color_eyre::eyre::eyre;
use znicz_core::{
    IpcClient, SpotifyConfig, SpotifyErrorKind, SpotifyHost, SpotifyOp, SpotifyState,
    SpotifyStatus, ZniczError,
};

/// How long `install` waits for the download.
const INSTALL_WAIT: Duration = Duration::from_secs(600);
/// How often `install` and `pair` look at the player.
const POLL: Duration = Duration::from_millis(500);

#[derive(Debug, Subcommand)]
pub enum SpotifyCmd {
    /// Show the connection, the device name and what is playing
    Status,
    /// Download Spotify Soloist, or a newer build
    Install,
    /// Save your Soloist API key (read from stdin), or remove it with --clear
    Key {
        #[arg(long, help = "Remove the saved key")]
        clear: bool,
    },
    /// Forget this computer's pairing and pair again
    Pair,
}

/// Run one `znicz spotify` command against the player. `config` is `[spotify]`,
/// sent first so a changed device name takes effect without a restart.
pub fn run(
    command: SpotifyCmd,
    config: SpotifyConfig,
    connect: impl FnOnce() -> color_eyre::Result<IpcClient>,
) -> color_eyre::Result<()> {
    let host = connect()?;
    host.apply(SpotifyOp::Configure { config })
        .map_err(host_error)?;
    match command {
        SpotifyCmd::Status => {
            let state = host.try_state().map_err(host_error)?;
            for line in status_lines(&state, now_ms()) {
                println!("{line}");
            }
            Ok(())
        }
        SpotifyCmd::Install => {
            println!("Downloading Spotify Soloist…");
            host.apply(SpotifyOp::Install).map_err(host_error)?;
            // The player starts the download on its own thread: wait for it to
            // begin, then for it to end.
            wait_while(&host, Duration::from_secs(5), |s| {
                s.status != SpotifyStatus::Installing && !install_failed(s)
            })?;
            let state = wait_while(&host, INSTALL_WAIT, |s| {
                s.status == SpotifyStatus::Installing
            })?;
            match install_outcome(&state) {
                Ok(line) => {
                    println!("{line}");
                    Ok(())
                }
                Err(line) => Err(eyre!(line)),
            }
        }
        SpotifyCmd::Key { clear: true } => {
            host.apply(SpotifyOp::SetKey { key: String::new() })
                .map_err(host_error)?;
            println!("Removed the Soloist API key.");
            Ok(())
        }
        SpotifyCmd::Key { clear: false } => {
            print!("{KEY_PROMPT}");
            let _ = std::io::stdout().flush();
            let mut line = String::new();
            std::io::stdin().lock().read_line(&mut line)?;
            host.apply(SpotifyOp::SetKey { key: line })
                .map_err(host_error)?;
            println!("Saved. Znicz starts Soloist with it.");
            Ok(())
        }
        SpotifyCmd::Pair => {
            host.apply(SpotifyOp::Pair).map_err(host_error)?;
            let state = wait_while(&host, Duration::from_secs(3), |s| {
                s.status != SpotifyStatus::Pairing
            })?;
            println!("{}", pair_line(&state));
            Ok(())
        }
    }
}

/// What `key` asks for.
pub const KEY_PROMPT: &str = "Make a key on Spotify's developer dashboard (https://developer.spotify.com/dashboard), \
on its Soloist API Key page, with the account that has Premium.\nPaste the key (starts with spak_): ";

/// Read the state until `busy` is false or `budget` runs out.
fn wait_while(
    host: &IpcClient,
    budget: Duration,
    busy: impl Fn(&SpotifyState) -> bool,
) -> color_eyre::Result<SpotifyState> {
    let started = Instant::now();
    loop {
        let state = host.try_state().map_err(host_error)?;
        if !busy(&state) || started.elapsed() > budget {
            return Ok(state);
        }
        std::thread::sleep(POLL);
    }
}

/// The service's `last_error` prefix for a failed install.
const INSTALL_ERROR: &str = "install:";

fn install_failed(state: &SpotifyState) -> bool {
    state
        .last_error
        .as_deref()
        .is_some_and(|e| e.starts_with(INSTALL_ERROR))
}

/// How an install ended, for the line `install` prints.
pub fn install_outcome(state: &SpotifyState) -> Result<String, String> {
    if let Some(error) = state
        .last_error
        .as_deref()
        .and_then(|e| e.strip_prefix(INSTALL_ERROR))
    {
        return Err(format!("Soloist was not installed: {}", error.trim()));
    }
    match (&state.status, &state.binary) {
        (SpotifyStatus::Installing, _) => Err("The download is still running.".into()),
        (_, Some(binary)) => Ok(format!("Installed {binary}")),
        _ => Err("Soloist was not installed.".into()),
    }
}

/// The line after `pair`.
pub fn pair_line(state: &SpotifyState) -> String {
    match state.status {
        SpotifyStatus::Pairing => format!(
            "Pairing: open Spotify on a phone or computer on the same network, open the devices list and pick “{}”.",
            state.device_name
        ),
        _ => format!("Spotify: {}", state.status.describe(&state.device_name)),
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The line for a player that has no Spotify service, or `None` for any
/// other error.
pub fn unavailable_message(error: &ZniczError) -> Option<&'static str> {
    matches!(
        error,
        ZniczError::Spotify {
            kind: SpotifyErrorKind::NoService,
            ..
        }
    )
    .then_some("Spotify is unavailable: this player has no Spotify service (no data folder?)")
}

/// An IPC error as the command's error: the no-service case gets its own line.
fn host_error(error: ZniczError) -> color_eyre::Report {
    match unavailable_message(&error) {
        Some(line) => eyre!(line),
        None => eyre!("{error}"),
    }
}

/// `m:ss`.
pub fn clock(ms: u64) -> String {
    let secs = ms / 1000;
    format!("{}:{:02}", secs / 60, secs % 60)
}

pub fn status_lines(state: &SpotifyState, now_ms: u64) -> Vec<String> {
    let mut lines = vec![
        format!("Spotify: {}", state.status.describe(&state.device_name)),
        format!(
            "API key: {}",
            if state.key_set {
                "set"
            } else {
                "not set (znicz spotify key)"
            }
        ),
        format!(
            "Soloist: {}",
            state
                .binary
                .as_deref()
                .unwrap_or("not installed (znicz spotify install)")
        ),
        format!("Device name: {}", state.device_name),
    ];
    lines.push(format!("Playing: {}", playing_text(state, now_ms)));
    if let Some(error) = &state.last_error {
        lines.push(format!("Last error: {error}"));
    }
    lines
}

fn playing_text(state: &SpotifyState, now_ms: u64) -> String {
    let Some(playback) = &state.playback else {
        return "nothing".into();
    };
    let Some(track) = &playback.item else {
        return "nothing".into();
    };
    let artists = track.artist_line();
    let who = if artists.is_empty() {
        track.title.clone()
    } else {
        format!("{} — {artists}", track.title)
    };
    format!(
        "{who} ({} / {}){}",
        clock(playback.progress_at(now_ms)),
        clock(track.duration_ms),
        if playback.is_playing { "" } else { ", paused" }
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use znicz_core::{SpotifyPlayback, SpotifyTrack};

    fn ready() -> SpotifyState {
        SpotifyState {
            status: SpotifyStatus::Ready,
            key_set: true,
            binary: Some("/home/me/.local/share/znicz/soloist/bin/soloist".into()),
            device_name: "Znicz".into(),
            playback: None,
            last_error: None,
        }
    }

    #[test]
    fn the_clock_reads_minutes_and_seconds() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(545_000), "9:05");
    }

    #[test]
    fn status_of_a_fresh_player_says_what_is_missing() {
        let lines = status_lines(&SpotifyState::default(), 0);
        assert_eq!(lines[0], "Spotify: no API key");
        assert_eq!(lines[1], "API key: not set (znicz spotify key)");
        assert_eq!(lines[2], "Soloist: not installed (znicz spotify install)");
        assert_eq!(lines[4], "Playing: nothing");
    }

    #[test]
    fn status_shows_the_track_and_whether_it_is_paused() {
        let mut state = ready();
        state.playback = Some(SpotifyPlayback {
            item: Some(SpotifyTrack {
                title: "So What".into(),
                artists: vec!["Miles Davis".into()],
                duration_ms: 545_000,
                ..SpotifyTrack::default()
            }),
            is_playing: false,
            progress_ms: 61_000,
            read_at_ms: 0,
            volume_percent: Some(50),
        });
        state.last_error = Some("bad key".into());
        let lines = status_lines(&state, 99_000);
        assert_eq!(
            lines[0],
            "Spotify: ready: “Znicz” is in your Spotify devices"
        );
        assert_eq!(
            lines[4],
            "Playing: So What — Miles Davis (1:01 / 9:05), paused"
        );
        assert_eq!(lines[5], "Last error: bad key");
    }

    #[test]
    fn an_install_reports_the_binary_or_the_error() {
        assert_eq!(
            install_outcome(&ready()),
            Ok("Installed /home/me/.local/share/znicz/soloist/bin/soloist".into())
        );
        let mut failed = ready();
        failed.last_error = Some("install: download of x failed: 404".into());
        assert_eq!(
            install_outcome(&failed),
            Err("Soloist was not installed: download of x failed: 404".into())
        );
        let none = SpotifyState::default();
        assert!(install_outcome(&none).is_err());
    }

    #[test]
    fn pairing_says_where_to_pick_the_device() {
        let mut state = ready();
        state.status = SpotifyStatus::Pairing;
        state.device_name = "Den".into();
        assert!(
            pair_line(&state).contains("pick “Den”"),
            "{}",
            pair_line(&state)
        );
        assert_eq!(
            pair_line(&ready()),
            "Spotify: ready: “Znicz” is in your Spotify devices"
        );
    }

    #[test]
    fn a_player_without_a_spotify_service_gets_a_clear_line() {
        let error = ZniczError::Spotify {
            kind: SpotifyErrorKind::NoService,
            message: "no Spotify service in this player".into(),
        };
        assert!(unavailable_message(&error).is_some());
        let other = ZniczError::Spotify {
            kind: SpotifyErrorKind::Other,
            message: "x".into(),
        };
        assert_eq!(unavailable_message(&other), None);
    }
}
