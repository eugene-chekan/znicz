//! Starting and stopping the Soloist process.
//!
//! The flags Znicz uses: `-n` the device name, `-k` the API key, `-D` the data
//! folder (the pairing), `-C` the cache folder, `-w 127.0.0.1:0` the WebSocket
//! on a free port (Soloist writes the port to `ws.port` in the data folder),
//! and `-p` to pair: Soloist waits for a Spotify app on the same network to
//! pick it, stores the login in the data folder, and exits 0.
//!
//! Soloist takes the key only as `-k`, so other local users can see it in the
//! process list while it runs. The log and the data folder are owner-only.
//!
//! Exit code 10 means the build expired (Spotify builds last 90 days).
//!
//! The service talks to a [`Launcher`] so its tests can stand in a fake Soloist.

use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
#[cfg(unix)]
use std::time::{Duration, Instant};

use crate::error::{Result, SpotifyError};
use crate::paths::{Paths, ensure_dir, ensure_private_dir};

/// Soloist's exit code for an expired build.
const EXPIRED_CODE: i32 = 10;

/// How long a stop waits for Soloist to give up its device before killing it.
#[cfg(unix)]
const STOP_GRACE: Duration = Duration::from_secs(3);

/// What to start Soloist with.
#[derive(Debug, Clone)]
pub(crate) struct LaunchRequest {
    pub binary: PathBuf,
    pub key: String,
    pub device_name: String,
    pub paths: Paths,
}

/// How a Soloist process ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Exit {
    Done,
    Expired,
    Failed(String),
}

/// A started Soloist.
pub(crate) trait Running: Send {
    /// `Some` once the process has ended.
    fn try_exit(&mut self) -> Option<Exit>;
    /// Ask it to stop, wait a moment, then kill it.
    fn stop(&mut self);
}

pub(crate) trait Launcher: Send + Sync {
    /// Start a pairing (`-p`).
    fn pair(&self, request: &LaunchRequest) -> Result<Box<dyn Running>>;
    /// Start Soloist with its WebSocket.
    fn run(&self, request: &LaunchRequest) -> Result<Box<dyn Running>>;
    /// The WebSocket address of a started run, once Soloist has written it.
    fn ws_addr(&self, request: &LaunchRequest) -> Option<String>;
}

/// The real thing.
pub(crate) struct Soloist;

impl Soloist {
    fn command(request: &LaunchRequest) -> Result<Command> {
        let paths = &request.paths;
        // The data folder holds the Spotify login once paired.
        ensure_private_dir(&paths.data_dir())?;
        ensure_dir(&paths.cache_dir())?;
        ensure_dir(&paths.cache_root)?;
        let log_path = paths.log_file();
        let log = open_private(&log_path)
            .map_err(|e| SpotifyError::io(log_path.display().to_string(), e))?;
        let log_err = log
            .try_clone()
            .map_err(|e| SpotifyError::io(log_path.display().to_string(), e))?;
        let mut command = Command::new(&request.binary);
        command
            .arg("-n")
            .arg(&request.device_name)
            .arg("-k")
            .arg(&request.key)
            .arg("-D")
            .arg(paths.data_dir())
            .arg("-C")
            .arg(paths.cache_dir())
            .stdin(Stdio::null())
            .stdout(log)
            .stderr(log_err);
        detach(&mut command);
        Ok(command)
    }

    fn spawn(request: &LaunchRequest, mut command: Command) -> Result<Box<dyn Running>> {
        let child = command
            .spawn()
            .map_err(|e| SpotifyError::io(format!("start {}", request.binary.display()), e))?;
        Ok(Box::new(Process {
            child,
            log: request.paths.log_file(),
        }))
    }
}

impl Launcher for Soloist {
    fn pair(&self, request: &LaunchRequest) -> Result<Box<dyn Running>> {
        let mut command = Self::command(request)?;
        command.arg("-p");
        Self::spawn(request, command)
    }

    fn run(&self, request: &LaunchRequest) -> Result<Box<dyn Running>> {
        let _ = fs::remove_file(request.paths.port_file());
        let _ = fs::remove_file(request.paths.addr_file());
        let mut command = Self::command(request)?;
        command.args(["-w", "127.0.0.1:0"]);
        Self::spawn(request, command)
    }

    fn ws_addr(&self, request: &LaunchRequest) -> Option<String> {
        let port = fs::read_to_string(request.paths.port_file()).ok()?;
        let host = fs::read_to_string(request.paths.addr_file()).unwrap_or_default();
        ws_addr_from(&port, &host)
    }
}

/// Create or truncate `path`, readable only by its owner where the system
/// allows. An existing file keeps its mode on open, so it is tightened too.
fn open_private(path: &std::path::Path) -> std::io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        options.mode(0o600);
        let file = options.open(path)?;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
        Ok(file)
    }
    #[cfg(not(unix))]
    options.open(path)
}

/// The address from the contents of `ws.port` and `ws.addr`. `ws.addr` may
/// hold a bare host or `host:port`; it is optional.
pub(crate) fn ws_addr_from(port: &str, host: &str) -> Option<String> {
    let port: u16 = port.trim().parse().ok().filter(|p| *p != 0)?;
    let host = host.trim();
    let has_port = host
        .rsplit_once(':')
        .is_some_and(|(_, p)| p.parse::<u16>().is_ok());
    Some(match host {
        "" | "0.0.0.0" => format!("127.0.0.1:{port}"),
        _ if has_port => host.to_string(),
        _ => format!("{host}:{port}"),
    })
}

/// Soloist in its own process group, so a Ctrl-C in the terminal that started
/// the player does not cut it off mid-song. On Linux it also ends with the
/// player, should the player die without stopping it.
fn detach(command: &mut Command) {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    #[cfg(target_os = "linux")]
    // SAFETY: prctl is async-signal-safe and touches only the new process.
    unsafe {
        std::os::unix::process::CommandExt::pre_exec(command, || {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        });
    }
    #[cfg(not(unix))]
    let _ = command;
}

struct Process {
    child: Child,
    log: PathBuf,
}

impl Running for Process {
    fn try_exit(&mut self) -> Option<Exit> {
        let status = self.child.try_wait().ok()??;
        Some(match status.code() {
            Some(0) => Exit::Done,
            Some(EXPIRED_CODE) => Exit::Expired,
            _ => Exit::Failed(format!(
                "Soloist stopped ({status}); its log is {}",
                self.log.display()
            )),
        })
    }

    fn stop(&mut self) {
        if self.child.try_wait().ok().flatten().is_some() {
            return;
        }
        #[cfg(unix)]
        {
            // SIGTERM lets Soloist give up its Connect device cleanly.
            if let Ok(pid) = i32::try_from(self.child.id()) {
                // SAFETY: a plain signal to our own child.
                unsafe {
                    libc::kill(pid, libc::SIGTERM);
                }
            }
            let deadline = Instant::now() + STOP_GRACE;
            while Instant::now() < deadline {
                if self.child.try_wait().ok().flatten().is_some() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_socket_address_comes_from_the_port_file() {
        assert_eq!(ws_addr_from("4242\n", ""), Some("127.0.0.1:4242".into()));
        assert_eq!(
            ws_addr_from("4242", "127.0.0.1\n"),
            Some("127.0.0.1:4242".into())
        );
        assert_eq!(
            ws_addr_from("4242", "127.0.0.1:5000"),
            Some("127.0.0.1:5000".into())
        );
        assert_eq!(
            ws_addr_from("4242", "0.0.0.0"),
            Some("127.0.0.1:4242".into())
        );
        assert_eq!(ws_addr_from("", ""), None);
        assert_eq!(ws_addr_from("0", ""), None);
        assert_eq!(ws_addr_from("port", ""), None);
    }

    #[cfg(unix)]
    fn script(dir: &std::path::Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("fake-soloist");
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[cfg(unix)]
    fn request(dir: &std::path::Path, binary: PathBuf) -> LaunchRequest {
        LaunchRequest {
            binary,
            key: "spak_k".into(),
            device_name: "Znicz Test".into(),
            paths: Paths::new(dir.join("soloist"), dir.join("cache")),
        }
    }

    #[cfg(unix)]
    fn wait_exit(running: &mut dyn Running) -> Exit {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(exit) = running.try_exit() {
                return exit;
            }
            assert!(Instant::now() < deadline, "did not exit");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[cfg(unix)]
    #[test]
    fn soloist_gets_its_flags_and_its_exit_codes_are_read() {
        let dir = tempfile::tempdir().unwrap();
        // Writes its arguments into the log (stdout), then exits 10 when pairing.
        let binary = script(
            dir.path(),
            r#"printf '%s\n' "$@"; [ "$9" = "-p" ] && exit 10; exit 3"#,
        );
        let request = request(dir.path(), binary);
        let mut pairing = Soloist.pair(&request).expect("spawn");
        assert_eq!(wait_exit(pairing.as_mut()), Exit::Expired);
        let log = fs::read_to_string(request.paths.log_file()).unwrap();
        let args: Vec<&str> = log.lines().collect();
        assert_eq!(args[..4], ["-n", "Znicz Test", "-k", "spak_k"]);
        assert_eq!(args[4], "-D");
        assert_eq!(args[8], "-p");

        let mut run = Soloist.run(&request).expect("spawn");
        match wait_exit(run.as_mut()) {
            Exit::Failed(reason) => assert!(reason.contains("soloist.log"), "{reason}"),
            other => panic!("{other:?}"),
        }
        let log = fs::read_to_string(request.paths.log_file()).unwrap();
        assert!(log.contains("-w\n127.0.0.1:0"), "{log}");
    }

    #[cfg(unix)]
    #[test]
    fn the_log_and_the_data_folder_are_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let binary = script(dir.path(), "exit 3");
        let request = request(dir.path(), binary);
        // A log and a data folder left open by an older version are tightened.
        ensure_dir(&request.paths.cache_root).unwrap();
        fs::write(request.paths.log_file(), "old\n").unwrap();
        fs::set_permissions(request.paths.log_file(), fs::Permissions::from_mode(0o644)).unwrap();
        ensure_dir(&request.paths.data_dir()).unwrap();
        fs::set_permissions(request.paths.data_dir(), fs::Permissions::from_mode(0o755)).unwrap();

        let mut run = Soloist.run(&request).expect("spawn");
        wait_exit(run.as_mut());
        let mode = |path: PathBuf| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(request.paths.log_file()), 0o600);
        assert_eq!(mode(request.paths.data_dir()), 0o700);
    }

    #[cfg(unix)]
    #[test]
    fn a_stop_ends_a_running_soloist() {
        let dir = tempfile::tempdir().unwrap();
        let binary = script(dir.path(), "exec sleep 30");
        let request = request(dir.path(), binary);
        let mut run = Soloist.run(&request).expect("spawn");
        assert_eq!(run.try_exit(), None);
        let started = Instant::now();
        run.stop();
        assert!(run.try_exit().is_some());
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
