//! The Soloist API key: one per Spotify developer account, made on the
//! dashboard's *Soloist API Key* page. It starts with `spak_`.
//!
//! The key is read from `$SOLOIST_API_KEY`, else from the key file, which only
//! its owner can read on Linux and macOS.

use std::fs;
use std::io::Write;
use std::path::Path;

use crate::error::{Result, SpotifyError};

/// Where the user makes a key.
pub const DASHBOARD_URL: &str = "https://developer.spotify.com/dashboard";

/// The environment variable that overrides the key file.
pub const KEY_ENV: &str = "SOLOIST_API_KEY";

const PREFIX: &str = "spak_";

/// A pasted key, trimmed of spaces, line ends and a byte-order mark.
pub fn clean_key(input: &str) -> Result<String> {
    let key = input.trim().trim_start_matches('\u{feff}').trim();
    if key.is_empty() {
        return Err(SpotifyError::BadKey("the key is empty"));
    }
    let well_formed = key.strip_prefix(PREFIX).is_some_and(|rest| {
        !rest.is_empty()
            && rest
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    });
    if well_formed {
        Ok(key.to_string())
    } else {
        Err(SpotifyError::BadKey(
            "that does not look like a Soloist key: it starts with spak_ and has no spaces",
        ))
    }
}

/// The key in use: `$SOLOIST_API_KEY`, else the key file. A value that does
/// not clean up as a key counts as none.
pub fn read_key(file: &Path) -> Option<String> {
    let from_env = std::env::var(KEY_ENV).ok().filter(|v| !v.trim().is_empty());
    let text = from_env.or_else(|| fs::read_to_string(file).ok())?;
    clean_key(&text).ok()
}

/// Write the key file, readable only by its owner where the system allows.
pub fn write_key(file: &Path, key: &str) -> Result<()> {
    let key = clean_key(key)?;
    if let Some(dir) = file.parent() {
        crate::paths::ensure_dir(dir)?;
    }
    let context = || file.display().to_string();
    let tmp = file.with_extension("tmp");
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut out = options
        .open(&tmp)
        .map_err(|e| SpotifyError::io(context(), e))?;
    out.write_all(format!("{key}\n").as_bytes())
        .and_then(|()| out.sync_all())
        .map_err(|e| SpotifyError::io(context(), e))?;
    drop(out);
    fs::rename(&tmp, file).map_err(|e| SpotifyError::io(context(), e))
}

/// Remove the key file. A missing file is fine.
pub fn remove_key(file: &Path) -> Result<()> {
    match fs::remove_file(file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(SpotifyError::io(file.display().to_string(), e))
        }
        _ => Ok(()),
    }
}

/// The key as a front end may show it: the prefix and the last four characters.
pub fn masked(key: &str) -> String {
    let tail: String = key
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{PREFIX}…{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasted_keys_are_cleaned_and_checked() {
        assert_eq!(clean_key("  spak_abc123\r\n").unwrap(), "spak_abc123");
        assert_eq!(clean_key("\u{feff}spak_x-Y_z").unwrap(), "spak_x-Y_z");
        assert!(matches!(clean_key(""), Err(SpotifyError::BadKey(_))));
        assert!(clean_key("spak_").is_err());
        assert!(clean_key("spak_a b").is_err());
        assert!(clean_key("https://developer.spotify.com/dashboard").is_err());
    }

    #[test]
    fn the_key_file_round_trips_and_is_private() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("soloist").join("api_key");
        write_key(&file, " spak_secret\n").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "spak_secret\n");
        if std::env::var_os(KEY_ENV).is_none() {
            assert_eq!(read_key(&file).as_deref(), Some("spak_secret"));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&file).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        assert!(write_key(&file, "nope").is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "spak_secret\n", "kept");
        remove_key(&file).unwrap();
        remove_key(&file).unwrap();
        if std::env::var_os(KEY_ENV).is_none() {
            assert_eq!(read_key(&file), None);
        }
    }

    #[test]
    fn a_masked_key_shows_only_its_end() {
        assert_eq!(masked("spak_0123456789abcd"), "spak_…abcd");
    }
}
