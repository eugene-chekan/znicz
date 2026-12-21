//! The service against a fake Soloist: a launcher whose "process" is a flag,
//! and whose WebSocket is a real local server that plays a script.

use std::fs;
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use tungstenite::Message;
use znicz_core::{SpotifyConfig, SpotifyHost, SpotifyOp, SpotifyStatus, ZniczError};

use super::{ServiceOptions, SpotifyService};
use crate::launch::{Exit, LaunchRequest, Launcher, Running};
use crate::paths::Paths;

const PLAYING: &str = r#"{"type":"playback_state","status":"playing",
  "item":{"uri":"spotify:track:1","decorations":{"identity":{"name":"So What"},
    "creators":[{"entity":{"decorations":{"identity":{"name":"Miles Davis"}}}}],
    "playback":{"duration_ms":545000}}},
  "position":{"position_ms":1000,"speed":1.0},"volume":40}"#;

/// What the fake does, shared with the test.
#[derive(Default)]
struct Script {
    /// How a pairing ends; it also writes a pairing file when `Done`.
    pair_exit: Mutex<Option<Exit>>,
    /// How a run ends, once set.
    run_exit: Mutex<Option<Exit>>,
    /// Sent by the fake's socket after it connects.
    messages: Mutex<Vec<String>>,
    pairs: AtomicUsize,
    runs: AtomicUsize,
    /// The key and name of the last start.
    last: Mutex<Option<(String, String)>>,
    addr: Mutex<Option<String>>,
    commands: Mutex<Option<Sender<String>>>,
}

struct Fake(Arc<Script>);

struct FakeRunning {
    exit: Arc<Mutex<Option<Exit>>>,
    stopped: Arc<AtomicBool>,
}

impl Running for FakeRunning {
    fn try_exit(&mut self) -> Option<Exit> {
        if self.stopped.load(Ordering::SeqCst) {
            return Some(Exit::Done);
        }
        self.exit.lock().unwrap().clone()
    }
    fn stop(&mut self) {
        self.stopped.store(true, Ordering::SeqCst);
    }
}

impl Launcher for Fake {
    fn pair(&self, request: &LaunchRequest) -> crate::Result<Box<dyn Running>> {
        self.0.pairs.fetch_add(1, Ordering::SeqCst);
        *self.0.last.lock().unwrap() = Some((request.key.clone(), request.device_name.clone()));
        let exit = self.0.pair_exit.lock().unwrap().clone();
        if exit == Some(Exit::Done) {
            fs::create_dir_all(request.paths.data_dir()).unwrap();
            fs::write(request.paths.data_dir().join("credentials"), "x").unwrap();
        }
        Ok(Box::new(FakeRunning {
            exit: Arc::new(Mutex::new(exit)),
            stopped: Arc::new(AtomicBool::new(false)),
        }))
    }

    fn run(&self, request: &LaunchRequest) -> crate::Result<Box<dyn Running>> {
        self.0.runs.fetch_add(1, Ordering::SeqCst);
        *self.0.last.lock().unwrap() = Some((request.key.clone(), request.device_name.clone()));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        *self.0.addr.lock().unwrap() = Some(listener.local_addr().unwrap().to_string());
        let messages = self.0.messages.lock().unwrap().clone();
        let commands = self.0.commands.lock().unwrap().clone();
        let stopped = Arc::new(AtomicBool::new(false));
        let server_stopped = stopped.clone();
        thread::spawn(move || {
            let Ok((stream, _)) = listener.accept() else {
                return;
            };
            stream
                .set_read_timeout(Some(Duration::from_millis(50)))
                .unwrap();
            let Ok(mut ws) = tungstenite::accept(stream) else {
                return;
            };
            for message in messages {
                if ws.send(Message::text(message)).is_err() {
                    return;
                }
            }
            while !server_stopped.load(Ordering::SeqCst) {
                match ws.read() {
                    Ok(Message::Text(text)) => {
                        if let Some(tx) = &commands {
                            let _ = tx.send(text.as_str().to_string());
                        }
                    }
                    Ok(Message::Close(_)) => return,
                    Ok(_) => {}
                    Err(tungstenite::Error::Io(_)) => {}
                    Err(_) => return,
                }
            }
        });
        let exit = Arc::new(Mutex::new(None));
        let script = self.0.clone();
        let watched = exit.clone();
        // A run ends when the script says so.
        thread::spawn(move || {
            loop {
                if let Some(e) = script.run_exit.lock().unwrap().clone() {
                    *watched.lock().unwrap() = Some(e);
                    return;
                }
                thread::sleep(Duration::from_millis(20));
            }
        });
        Ok(Box::new(FakeRunning { exit, stopped }))
    }

    fn ws_addr(&self, _request: &LaunchRequest) -> Option<String> {
        self.0.addr.lock().unwrap().clone()
    }
}

struct Setup {
    _dir: tempfile::TempDir,
    paths: Paths,
    script: Arc<Script>,
    starts: Arc<AtomicUsize>,
    commands: Receiver<String>,
}

fn setup() -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path().join("soloist"), dir.path().join("cache"));
    let script = Arc::new(Script::default());
    *script.pair_exit.lock().unwrap() = Some(Exit::Done);
    *script.messages.lock().unwrap() = vec![
        r#"{"type":"auth_state","logged_in":true}"#.into(),
        PLAYING.into(),
    ];
    let (tx, commands) = mpsc::channel();
    *script.commands.lock().unwrap() = Some(tx);
    Setup {
        _dir: dir,
        paths,
        script,
        starts: Arc::new(AtomicUsize::new(0)),
        commands,
    }
}

fn start(setup: &Setup) -> SpotifyService {
    let starts = setup.starts.clone();
    SpotifyService::start_with(
        SpotifyConfig::default(),
        ServiceOptions {
            paths: setup.paths.clone(),
            on_start_playback: Box::new(move || {
                starts.fetch_add(1, Ordering::SeqCst);
            }),
        },
        Box::new(Fake(setup.script.clone())),
        Some("http://127.0.0.1:9/none.tar.gz".into()),
        Duration::from_millis(50),
    )
}

fn install_binary(paths: &Paths) {
    fs::create_dir_all(paths.bin_dir()).unwrap();
    fs::write(paths.installed_binary(), "").unwrap();
}

fn wait_for(
    service: &SpotifyService,
    what: &str,
    check: impl Fn(&znicz_core::SpotifyState) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let state = service.state();
        if check(&state) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "waited for {what}; state: {state:?}"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

fn no_env_key() -> bool {
    std::env::var_os(crate::key::KEY_ENV).is_none()
}

#[test]
fn a_key_and_a_binary_lead_through_pairing_to_ready() {
    if !no_env_key() {
        return;
    }
    let setup = setup();
    let service = start(&setup);
    wait_for(&service, "no key", |s| s.status == SpotifyStatus::NoKey);

    service
        .apply(SpotifyOp::SetKey {
            key: " spak_test\n".into(),
        })
        .expect("key");
    wait_for(&service, "not installed", |s| {
        s.status == SpotifyStatus::NotInstalled && s.key_set
    });

    install_binary(&setup.paths);
    // The idle check finds the binary on its own; a Configure wakes it sooner.
    service
        .apply(SpotifyOp::Configure {
            config: SpotifyConfig {
                device_name: "Den".into(),
                soloist_path: String::new(),
            },
        })
        .expect("configure");
    wait_for(&service, "ready", |s| s.status == SpotifyStatus::Ready);
    assert_eq!(setup.script.pairs.load(Ordering::SeqCst), 1);
    assert!(setup.paths.is_paired());
    assert_eq!(
        *setup.script.last.lock().unwrap(),
        Some(("spak_test".to_string(), "Den".to_string()))
    );

    wait_for(&service, "the track", |s| {
        s.track().is_some_and(|t| t.title == "So What") && s.is_playing()
    });
    let state = service.state();
    assert_eq!(state.device_name, "Den");
    assert_eq!(state.playback.unwrap().volume_percent, Some(40));
    assert_eq!(
        setup.starts.load(Ordering::SeqCst),
        1,
        "the pause rule ran once"
    );
}

#[test]
fn transport_ops_reach_soloist_as_commands() {
    if !no_env_key() {
        return;
    }
    let setup = setup();
    install_binary(&setup.paths);
    crate::key::write_key(&setup.paths.key_file(), "spak_test").unwrap();
    let service = start(&setup);
    wait_for(&service, "ready", |s| s.status == SpotifyStatus::Ready);

    for op in [
        SpotifyOp::Pause,
        SpotifyOp::Seek {
            position_ms: 30_000,
        },
        SpotifyOp::SetVolume { volume: 0.25 },
        SpotifyOp::Next,
    ] {
        service.apply(op).expect("sent");
    }
    let got: Vec<serde_json::Value> = (0..4)
        .map(|_| {
            let text = setup
                .commands
                .recv_timeout(Duration::from_secs(3))
                .expect("a command");
            serde_json::from_str(&text).unwrap()
        })
        .collect();
    assert_eq!(got[0]["command"], "pause");
    assert_eq!(
        (got[1]["command"].clone(), got[1]["position_ms"].clone()),
        ("seek".into(), 30_000.into())
    );
    assert_eq!(
        (got[2]["command"].clone(), got[2]["volume"].clone()),
        ("set_volume".into(), 25.into())
    );
    assert_eq!(got[3]["command"], "skip_next");

    service.pause_if_playing();
    let text = setup
        .commands
        .recv_timeout(Duration::from_secs(3))
        .expect("pause");
    assert!(text.contains("pause"), "{text}");
}

#[test]
fn transport_ops_are_refused_until_ready() {
    if !no_env_key() {
        return;
    }
    let setup = setup();
    let service = start(&setup);
    wait_for(&service, "no key", |s| s.status == SpotifyStatus::NoKey);
    match service.apply(SpotifyOp::Pause) {
        Err(ZniczError::Spotify { kind, message }) => {
            assert_eq!(kind, znicz_core::SpotifyErrorKind::NotReady);
            assert!(message.contains("no API key"), "{message}");
        }
        other => panic!("{other:?}"),
    }
    assert!(service.state().last_error.is_some());
}

#[test]
fn a_bad_key_is_refused_and_the_old_one_kept() {
    if !no_env_key() {
        return;
    }
    let setup = setup();
    crate::key::write_key(&setup.paths.key_file(), "spak_old").unwrap();
    let service = start(&setup);
    match service.apply(SpotifyOp::SetKey {
        key: "not a key".into(),
    }) {
        Err(ZniczError::Spotify { kind, .. }) => {
            assert_eq!(kind, znicz_core::SpotifyErrorKind::BadKey);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        crate::key::read_key(&setup.paths.key_file()).as_deref(),
        Some("spak_old")
    );
    service
        .apply(SpotifyOp::SetKey { key: String::new() })
        .expect("cleared");
    wait_for(&service, "no key", |s| !s.key_set);
}

#[test]
fn an_expired_build_waits_for_an_install() {
    if !no_env_key() {
        return;
    }
    let setup = setup();
    install_binary(&setup.paths);
    crate::key::write_key(&setup.paths.key_file(), "spak_test").unwrap();
    *setup.script.pair_exit.lock().unwrap() = Some(Exit::Expired);
    let service = start(&setup);
    wait_for(&service, "expired", |s| s.status == SpotifyStatus::Expired);
    thread::sleep(Duration::from_millis(200));
    assert_eq!(
        setup.script.pairs.load(Ordering::SeqCst),
        1,
        "not started again"
    );

    // The install fails (nothing serves the URL): the error is kept.
    service.apply(SpotifyOp::Install).expect("asked");
    wait_for(&service, "the install error", |s| {
        s.last_error
            .as_deref()
            .is_some_and(|e| e.starts_with("install:"))
    });
}

#[test]
fn failures_are_retried_a_few_times_then_wait_for_the_user() {
    if !no_env_key() {
        return;
    }
    let setup = setup();
    install_binary(&setup.paths);
    crate::key::write_key(&setup.paths.key_file(), "spak_test").unwrap();
    *setup.script.pair_exit.lock().unwrap() = Some(Exit::Failed("bad key".into()));
    let service = start(&setup);
    wait_for(&service, "three tries", |s| {
        matches!(&s.status, SpotifyStatus::Failed(r) if r == "bad key")
            && setup.script.pairs.load(Ordering::SeqCst) >= 3
    });
    thread::sleep(Duration::from_millis(300));
    assert_eq!(setup.script.pairs.load(Ordering::SeqCst), 3, "gave up");

    *setup.script.pair_exit.lock().unwrap() = Some(Exit::Done);
    service.apply(SpotifyOp::Pair).expect("pair again");
    wait_for(&service, "ready", |s| s.status == SpotifyStatus::Ready);
}

#[test]
fn pair_forgets_the_pairing_and_pairs_again() {
    if !no_env_key() {
        return;
    }
    let setup = setup();
    install_binary(&setup.paths);
    crate::key::write_key(&setup.paths.key_file(), "spak_test").unwrap();
    let service = start(&setup);
    wait_for(&service, "ready", |s| s.status == SpotifyStatus::Ready);
    assert_eq!(setup.script.pairs.load(Ordering::SeqCst), 1);
    service.apply(SpotifyOp::Pair).expect("pair");
    wait_for(&service, "paired again", |_| {
        setup.script.pairs.load(Ordering::SeqCst) == 2
    });
    wait_for(&service, "ready again", |s| {
        s.status == SpotifyStatus::Ready
    });
    assert!(setup.script.runs.load(Ordering::SeqCst) >= 2);
}
