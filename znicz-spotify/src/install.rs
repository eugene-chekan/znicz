//! Download Soloist from Spotify's CDN and put it where Znicz runs it from.
//!
//! Spotify publishes Linux x86_64, arm64 and arm32 builds, an Apple Silicon
//! build and a Windows x86_64 build; there is none for Intel Macs. A build
//! expires 90 days after Spotify made it, so `install` is also the update.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::error::{Result, SpotifyError};
use crate::paths::{EXE, Paths, ensure_dir};

const BASE: &str = "https://soloist-builds.spotifycdn.com/";

/// The build archive for a target, by Rust's `target_os` and `target_arch`.
pub fn archive_for(os: &str, arch: &str) -> Option<&'static str> {
    Some(match (os, arch) {
        ("linux", "x86_64") => "soloist_release_x86_64.tar.gz",
        ("linux", "aarch64") => "soloist_release_arm64.tar.gz",
        ("linux", "arm") => "soloist_release_arm32.tar.gz",
        ("macos", "aarch64") => "soloist_release_osx_arm64.tar.gz",
        // ARM Windows runs the x86_64 build through emulation.
        ("windows", "x86_64" | "aarch64") => "soloist_release_windows_x86_64.zip",
        _ => return None,
    })
}

/// The download for this system, or `None` when Spotify publishes none.
pub fn download_url() -> Option<String> {
    archive_for(std::env::consts::OS, std::env::consts::ARCH).map(|name| format!("{BASE}{name}"))
}

/// Download Soloist and install it as `paths.installed_binary()`. Returns the
/// installed path.
pub fn install(paths: &Paths) -> Result<PathBuf> {
    let url = download_url().ok_or(SpotifyError::Unsupported)?;
    install_from(paths, &url)
}

/// `install` from `url` (tests point it at a local server).
pub(crate) fn install_from(paths: &Paths, url: &str) -> Result<PathBuf> {
    let staging = paths.staging_dir();
    let _ = fs::remove_dir_all(&staging);
    ensure_dir(&staging)?;
    let result = download(url, &staging).and_then(|archive| {
        unpack(&archive, &staging)?;
        let found = find_file(&staging, EXE).ok_or_else(|| {
            SpotifyError::Soloist(format!("the download has no {EXE} in it ({url})"))
        })?;
        put_in_place(&found, paths)
    });
    let _ = fs::remove_dir_all(&staging);
    result
}

fn download(url: &str, staging: &Path) -> Result<PathBuf> {
    let failed = |reason: String| SpotifyError::Download {
        url: url.to_string(),
        reason,
    };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(600)))
        .build()
        .into();
    let response = agent.get(url).call().map_err(|e| failed(e.to_string()))?;
    let name = url
        .rsplit('/')
        .next()
        .filter(|n| !n.is_empty())
        .unwrap_or("soloist.tar.gz");
    let archive = staging.join(name);
    let mut out = fs::File::create(&archive)
        .map_err(|e| SpotifyError::io(archive.display().to_string(), e))?;
    std::io::copy(&mut response.into_body().into_reader(), &mut out)
        .map_err(|e| failed(e.to_string()))?;
    Ok(archive)
}

/// Unpack with the system's `tar`: GNU tar and bsdtar read gzip, and the
/// `tar.exe` of Windows 10 and later reads zip as well.
fn unpack(archive: &Path, into: &Path) -> Result<()> {
    let status = Command::new("tar")
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(into)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| SpotifyError::io("run tar", e))?;
    if status.status.success() {
        Ok(())
    } else {
        Err(SpotifyError::Soloist(format!(
            "could not unpack {}: {}",
            archive.display(),
            String::from_utf8_lossy(&status.stderr).trim()
        )))
    }
}

fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_file(&path, name) {
                return Some(found);
            }
        } else if path.file_name().is_some_and(|n| n == name) {
            return Some(path);
        }
    }
    None
}

/// Move the new binary over the old one. Windows cannot replace a running
/// `.exe` but can rename it, so the old one moves aside first.
fn put_in_place(found: &Path, paths: &Paths) -> Result<PathBuf> {
    let bin_dir = paths.bin_dir();
    ensure_dir(&bin_dir)?;
    let target = paths.installed_binary();
    let context = || target.display().to_string();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(found, fs::Permissions::from_mode(0o755))
            .map_err(|e| SpotifyError::io(context(), e))?;
    }
    if cfg!(windows) && target.exists() {
        let old = target.with_extension("old");
        let _ = fs::remove_file(&old);
        fs::rename(&target, &old).map_err(|e| SpotifyError::io(context(), e))?;
    }
    if fs::rename(found, &target).is_err() {
        // Another disk: copy, then the staging folder goes.
        fs::copy(found, &target).map_err(|e| SpotifyError::io(context(), e))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&target, fs::Permissions::from_mode(0o755))
                .map_err(|e| SpotifyError::io(context(), e))?;
        }
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn every_published_build_has_a_target() {
        assert_eq!(
            archive_for("linux", "x86_64"),
            Some("soloist_release_x86_64.tar.gz")
        );
        assert_eq!(
            archive_for("linux", "aarch64"),
            Some("soloist_release_arm64.tar.gz")
        );
        assert_eq!(
            archive_for("macos", "aarch64"),
            Some("soloist_release_osx_arm64.tar.gz")
        );
        assert_eq!(
            archive_for("windows", "x86_64"),
            Some("soloist_release_windows_x86_64.zip")
        );
        assert_eq!(archive_for("macos", "x86_64"), None, "no Intel Mac build");
        assert_eq!(archive_for("freebsd", "x86_64"), None);
    }

    /// Serves `body` once over plain HTTP and returns the URL.
    fn serve_once(body: Vec<u8>, name: &str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(&body).unwrap();
        });
        format!("http://127.0.0.1:{port}/{name}")
    }

    /// A tar.gz holding `release/soloist`, made with the system's tar.
    #[cfg(unix)]
    fn archive_with_binary(dir: &Path) -> Vec<u8> {
        let src = dir.join("src");
        fs::create_dir_all(src.join("release")).unwrap();
        fs::write(src.join("release").join(EXE), "#!/bin/sh\necho soloist\n").unwrap();
        let archive = dir.join("a.tar.gz");
        let ok = Command::new("tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(&src)
            .arg("release")
            .status()
            .unwrap()
            .success();
        assert!(ok);
        fs::read(archive).unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn an_install_unpacks_the_binary_into_place_and_cleans_up() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path().join("soloist"), dir.path().join("cache"));
        let url = serve_once(
            archive_with_binary(dir.path()),
            "soloist_release_x86_64.tar.gz",
        );
        let installed = install_from(&paths, &url).expect("install");
        assert_eq!(installed, paths.installed_binary());
        let mode = fs::metadata(&installed).unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111, "executable");
        assert!(!paths.staging_dir().exists());
    }

    #[test]
    fn an_archive_without_the_binary_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path().join("soloist"), dir.path().join("cache"));
        let url = serve_once(b"not an archive".to_vec(), "x.tar.gz");
        let err = install_from(&paths, &url).expect_err("refused");
        assert!(matches!(err, SpotifyError::Soloist(_)), "{err:?}");
        assert!(!paths.installed_binary().exists());
        assert!(!paths.staging_dir().exists());
    }

    #[test]
    fn a_failed_download_names_the_url() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path().join("soloist"), dir.path().join("cache"));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let url = format!("http://127.0.0.1:{port}/x.tar.gz");
        let err = install_from(&paths, &url).expect_err("refused");
        assert!(err.to_string().contains(&url), "{err}");
    }
}
