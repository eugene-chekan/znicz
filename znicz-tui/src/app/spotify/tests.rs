use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crossterm::event::KeyCode;
use znicz_core::{
    SpotifyConfig, SpotifyHost, SpotifyPlayback, SpotifyReply, SpotifyTrack, ZniczError,
};

use super::*;
use crate::app::settings_ui::tests::{
    press, saved, screen_rows, select, settings_app, toast_texts, type_text,
};
use crate::app::{Page, SettingsValues};
use crate::spotify_worker::SpotifyWorker;

/// Records each op and answers with `state`; `fail` makes every op fail.
#[derive(Default)]
pub(crate) struct FakeHost {
    pub seen: Mutex<Vec<SpotifyOp>>,
    pub state: Mutex<SpotifyState>,
    pub fail: Mutex<Option<(SpotifyErrorKind, String)>>,
}

impl SpotifyHost for FakeHost {
    fn apply(&self, op: SpotifyOp) -> znicz_core::Result<SpotifyReply> {
        self.seen.lock().unwrap().push(op);
        match self.fail.lock().unwrap().clone() {
            Some((kind, message)) => Err(ZniczError::Spotify { kind, message }),
            None => Ok(SpotifyReply::Done),
        }
    }
    fn state(&self) -> SpotifyState {
        self.state.lock().unwrap().clone()
    }
}

/// Soloist signed in with `So What` loaded, 83 s in at `read_at_ms`.
fn ready(is_playing: bool) -> SpotifyState {
    SpotifyState {
        status: SpotifyStatus::Ready,
        key_set: true,
        binary: Some("/x/soloist".into()),
        device_name: "Znicz".into(),
        playback: Some(SpotifyPlayback {
            item: Some(SpotifyTrack {
                uri: "spotify:track:1".into(),
                title: "So What".into(),
                artists: vec!["Miles Davis".into()],
                album: "Kind of Blue".into(),
                duration_ms: 562_000,
                image_url: None,
            }),
            is_playing,
            progress_ms: 83_000,
            read_at_ms: now_unix_ms(),
            volume_percent: Some(60),
        }),
        last_error: None,
    }
}

/// An app with both lanes and the status host on `host`, in a temp config dir.
fn app_with(dir: &tempfile::TempDir, host: &Arc<FakeHost>) -> App {
    let mut app = settings_app(dir).with_settings_values(SettingsValues {
        spotify: SpotifyConfig::default(),
        ..SettingsValues::default()
    });
    app.spotify_main = Some(host.clone());
    app.spotify_worker = Some(SpotifyWorker::spawn(host.clone()).unwrap());
    app.spotify_transport = Some(SpotifyWorker::spawn(host.clone()).unwrap());
    app
}

/// Wait until the host has seen `count` ops, then return them.
fn ops(host: &FakeHost, count: usize) -> Vec<SpotifyOp> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let seen = host.seen.lock().unwrap().clone();
        if seen.len() >= count {
            return seen;
        }
        assert!(Instant::now() < deadline, "only {seen:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Soloist in front, as a status read and a frame put it there.
fn in_front(app: &mut App, state: SpotifyState) {
    app.on_spotify_state(state);
    app.update_spotify_front(&znicz_core::PlayerState::default());
    assert!(app.spotify_in_front());
}

#[test]
fn soloist_comes_to_the_front_when_it_plays_and_leaves_when_the_engine_plays() {
    let paused = ready(false);
    let playing = ready(true);
    assert!(front_after(false, &playing, PlaybackStatus::Stopped));
    // Paused, the last one in front stays.
    assert!(front_after(true, &paused, PlaybackStatus::Paused));
    assert!(!front_after(false, &paused, PlaybackStatus::Paused));
    // The engine playing sends a paused Soloist back.
    assert!(!front_after(true, &paused, PlaybackStatus::Playing));
    // Nothing loaded: Soloist has nothing to show.
    assert!(!front_after(
        true,
        &SpotifyState::default(),
        PlaybackStatus::Stopped
    ));
}

#[test]
fn space_steers_soloist_only_while_it_is_in_front() {
    let dir = tempfile::tempdir().unwrap();
    let host = Arc::new(FakeHost::default());
    let mut app = app_with(&dir, &host);
    app.on_spotify_state(ready(false));
    app.update_spotify_front(&znicz_core::PlayerState::default());
    assert!(
        !app.spotify_in_front(),
        "a paused Soloist does not take the front"
    );
    press(&mut app, KeyCode::Char(' '));
    std::thread::sleep(Duration::from_millis(50));
    assert!(host.seen.lock().unwrap().is_empty(), "Space was Znicz's");

    in_front(&mut app, ready(true));
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(ops(&host, 1), [SpotifyOp::Pause]);
    app.spotify_state = ready(false);
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Char('p'));
    press(&mut app, KeyCode::Char('s'));
    assert_eq!(
        ops(&host, 5)[1..],
        [
            SpotifyOp::Play,
            SpotifyOp::Next,
            SpotifyOp::Previous,
            SpotifyOp::Pause
        ]
    );
}

#[test]
fn the_seek_arrows_and_volume_keys_act_on_soloist() {
    let dir = tempfile::tempdir().unwrap();
    let host = Arc::new(FakeHost::default());
    let mut app = app_with(&dir, &host);
    let mut paused = ready(true);
    paused.playback.as_mut().unwrap().is_playing = false;
    in_front(&mut app, ready(true));
    app.spotify_state = paused;
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Char('+'));
    let seen = ops(&host, 2);
    assert_eq!(
        seen[0],
        SpotifyOp::Seek {
            position_ms: 88_000
        }
    );
    assert_eq!(seen[1], SpotifyOp::SetVolume { volume: 0.61 });
    // The next press builds on the last one sent.
    press(&mut app, KeyCode::Right);
    assert_eq!(
        ops(&host, 3)[2],
        SpotifyOp::Seek {
            position_ms: 93_000
        }
    );
}

#[test]
fn m_silences_soloist_and_brings_its_volume_back() {
    let dir = tempfile::tempdir().unwrap();
    let host = Arc::new(FakeHost::default());
    let mut app = app_with(&dir, &host);
    in_front(&mut app, ready(true));
    press(&mut app, KeyCode::Char('m'));
    press(&mut app, KeyCode::Char('m'));
    assert_eq!(
        ops(&host, 2),
        [
            SpotifyOp::SetVolume { volume: 0.0 },
            SpotifyOp::SetVolume { volume: 0.6 }
        ]
    );
}

#[test]
fn repeat_and_shuffle_say_where_they_are_and_send_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let host = Arc::new(FakeHost::default());
    let mut app = app_with(&dir, &host);
    in_front(&mut app, ready(true));
    press(&mut app, KeyCode::Char('e'));
    assert!(toast_texts(&app).iter().any(|t| t == NOT_THERE));
    std::thread::sleep(Duration::from_millis(50));
    assert!(host.seen.lock().unwrap().is_empty());
}

#[test]
fn now_playing_shows_soloist_while_it_is_in_front() {
    let dir = tempfile::tempdir().unwrap();
    let host = Arc::new(FakeHost::default());
    let mut app = app_with(&dir, &host);
    in_front(&mut app, ready(true));
    let screen = screen_rows(&mut app).join("\n");
    assert!(screen.contains("So What"), "{screen}");
    assert!(screen.contains("Miles Davis"), "{screen}");
}

#[test]
fn the_poll_reads_fast_while_soloist_is_in_front_and_stops_for_an_old_player() {
    let dir = tempfile::tempdir().unwrap();
    let host = Arc::new(FakeHost::default());
    let mut app = app_with(&dir, &host);
    assert_eq!(app.spotify_poll_every(), Some(SLOW_POLL));
    in_front(&mut app, ready(true));
    assert_eq!(app.spotify_poll_every(), Some(FAST_POLL));
    app.spotify_unavailable = Some("the player is too old".into());
    assert_eq!(app.spotify_poll_every(), None);
}

#[test]
fn the_poll_takes_the_hosts_state_and_says_once_when_soloist_is_ready() {
    let dir = tempfile::tempdir().unwrap();
    let host = Arc::new(FakeHost::default());
    *host.state.lock().unwrap() = ready(false);
    let mut app = app_with(&dir, &host);
    app.poll_spotify();
    assert_eq!(app.spotify_state.status, SpotifyStatus::Ready);
    app.spotify_polled_at = None;
    app.poll_spotify();
    let ready_toasts = toast_texts(&app)
        .iter()
        .filter(|t| t.contains("is in your Spotify devices"))
        .count();
    assert_eq!(ready_toasts, 1);
}

#[test]
fn enter_on_soloist_installs_it() {
    let dir = tempfile::tempdir().unwrap();
    let host = Arc::new(FakeHost::default());
    let mut app = app_with(&dir, &host);
    press(&mut app, KeyCode::Char('6'));
    assert_eq!(app.page, Page::Settings);
    select(&mut app, Row::Soloist);
    press(&mut app, KeyCode::Enter);
    assert_eq!(ops(&host, 1), [SpotifyOp::Install]);
}

#[test]
fn a_key_that_is_not_a_soloist_key_keeps_the_prompt_open() {
    let dir = tempfile::tempdir().unwrap();
    let host = Arc::new(FakeHost::default());
    let mut app = app_with(&dir, &host);
    press(&mut app, KeyCode::Char('6'));
    select(&mut app, Row::ApiKey);
    press(&mut app, KeyCode::Enter);
    type_text(&mut app, "not a key");
    press(&mut app, KeyCode::Enter);
    let prompt = app.settings_prompt.as_ref().expect("the prompt stays");
    assert!(prompt.error.as_deref().unwrap().contains("spak_"));
    std::thread::sleep(Duration::from_millis(50));
    assert!(host.seen.lock().unwrap().is_empty());
}

#[test]
fn a_key_goes_to_the_player_and_never_to_the_config_file() {
    let dir = tempfile::tempdir().unwrap();
    let host = Arc::new(FakeHost::default());
    let mut app = app_with(&dir, &host);
    press(&mut app, KeyCode::Char('6'));
    select(&mut app, Row::ApiKey);
    press(&mut app, KeyCode::Enter);
    type_text(&mut app, " spak_abc-123 ");
    press(&mut app, KeyCode::Enter);
    assert!(app.settings_prompt.is_none());
    assert_eq!(
        ops(&host, 1),
        [SpotifyOp::SetKey {
            key: "spak_abc-123".into()
        }]
    );
    assert!(!dir.path().join("config.toml").exists());
    // Empty removes it.
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert_eq!(ops(&host, 2)[1], SpotifyOp::SetKey { key: String::new() });
}

#[test]
fn the_device_name_is_saved_and_sent() {
    let dir = tempfile::tempdir().unwrap();
    let host = Arc::new(FakeHost::default());
    let mut app = app_with(&dir, &host);
    press(&mut app, KeyCode::Char('6'));
    select(&mut app, Row::DeviceName);
    press(&mut app, KeyCode::Enter);
    for _ in 0.."Znicz".len() {
        press(&mut app, KeyCode::Backspace);
    }
    type_text(&mut app, "Den");
    press(&mut app, KeyCode::Enter);
    assert_eq!(saved(&dir)["spotify"]["device_name"].as_str(), Some("Den"));
    let seen = ops(&host, 1);
    assert!(
        matches!(&seen[0], SpotifyOp::Configure { config } if config.device_name == "Den"),
        "{seen:?}"
    );
}

#[test]
fn pairing_a_signed_in_soloist_asks_first() {
    let dir = tempfile::tempdir().unwrap();
    let host = Arc::new(FakeHost::default());
    let mut app = app_with(&dir, &host);
    app.on_spotify_state(ready(false));
    press(&mut app, KeyCode::Char('6'));
    select(&mut app, Row::SpotifyStatus);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.spotify_confirm, Some(SpotifyConfirm::Pair));
    std::thread::sleep(Duration::from_millis(50));
    assert!(host.seen.lock().unwrap().is_empty());
    press(&mut app, KeyCode::Enter);
    assert_eq!(ops(&host, 1), [SpotifyOp::Pair]);
}

#[test]
fn pairing_waits_for_a_key_and_soloist() {
    let dir = tempfile::tempdir().unwrap();
    let host = Arc::new(FakeHost::default());
    let mut app = app_with(&dir, &host);
    press(&mut app, KeyCode::Char('6'));
    select(&mut app, Row::SpotifyStatus);
    press(&mut app, KeyCode::Enter);
    std::thread::sleep(Duration::from_millis(50));
    assert!(host.seen.lock().unwrap().is_empty());
    // With both, a Soloist that is not signed in pairs at once.
    app.on_spotify_state(SpotifyState {
        status: SpotifyStatus::Failed("not signed in".into()),
        key_set: true,
        binary: Some("/x/soloist".into()),
        ..SpotifyState::default()
    });
    press(&mut app, KeyCode::Enter);
    assert_eq!(ops(&host, 1), [SpotifyOp::Pair]);
}

#[test]
fn a_refused_transport_op_is_a_toast() {
    let dir = tempfile::tempdir().unwrap();
    let host = Arc::new(FakeHost::default());
    *host.fail.lock().unwrap() = Some((SpotifyErrorKind::NotReady, "Soloist is not ready".into()));
    let mut app = app_with(&dir, &host);
    in_front(&mut app, ready(true));
    press(&mut app, KeyCode::Char(' '));
    ops(&host, 1);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !toast_texts(&app).iter().any(|t| t.contains("not ready")) {
        assert!(Instant::now() < deadline, "{:?}", toast_texts(&app));
        app.poll_spotify();
        std::thread::sleep(Duration::from_millis(5));
    }
}
