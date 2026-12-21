//! Where Soloist and what belongs to it live.
//!
//! | What | Where |
//! | --- | --- |
//! | Znicz's copy of the binary | `<data>/znicz/soloist/bin/soloist` |
//! | This computer's pairing | `<data>/znicz/soloist/data/` |
//! | The API key | `<data>/znicz/soloist/api_key` |
//! | Soloist's cache | `<cache>/znicz/soloist/` |
//! | Soloist's log | `<cache>/znicz/soloist.log` |
//!
//! `ZNICZ_SOLOIST_HOME` moves the data part and `ZNICZ_SOLOIST_CACHE` the cache
//! part, for tests and odd setups.

use std::fs;
use std::path::{Path, PathBuf};

/// The executable's file name.
pub const EXE: &str = if cfg!(windows) {
    "soloist.exe"
} else {
    "soloist"
};

/// Files Soloist writes into its data folder for us, which are not its pairing.
const OUR_FILES: [&str; 2] = ["ws.port", "ws.addr"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// `<data>/znicz/soloist`.
    pub root: PathBuf,
    /// `<cache>/znicz`.
    pub cache_root: PathBuf,
}

impl Paths {
    pub fn new(root: PathBuf, cache_root: PathBuf) -> Self {
        Self { root, cache_root }
    }

    /// The platform folders, or `None` when the system names no data folder.
    pub fn from_env() -> Option<Self> {
        let root = match std::env::var_os("ZNICZ_SOLOIST_HOME").filter(|v| !v.is_empty()) {
            Some(dir) => PathBuf::from(dir),
            None => dirs::data_dir()?.join("znicz").join("soloist"),
        };
        let cache_root = match std::env::var_os("ZNICZ_SOLOIST_CACHE").filter(|v| !v.is_empty()) {
            Some(dir) => PathBuf::from(dir),
            None => dirs::cache_dir()
                .map(|dir| dir.join("znicz"))
                .unwrap_or_else(|| root.join("cache")),
        };
        Some(Self::new(root, cache_root))
    }

    pub fn bin_dir(&self) -> PathBuf {
        self.root.join("bin")
    }

    /// Znicz's own copy of Soloist.
    pub fn installed_binary(&self) -> PathBuf {
        self.bin_dir().join(EXE)
    }

    /// Soloist's data folder (`-D`): the pairing, and the WebSocket port file.
    pub fn data_dir(&self) -> PathBuf {
        self.root.join("data")
    }

    /// Soloist's cache folder (`-C`).
    pub fn cache_dir(&self) -> PathBuf {
        self.cache_root.join("soloist")
    }

    pub fn log_file(&self) -> PathBuf {
        self.cache_root.join("soloist.log")
    }

    pub fn key_file(&self) -> PathBuf {
        self.root.join("api_key")
    }

    /// Where a download is unpacked before the binary moves into place.
    pub fn staging_dir(&self) -> PathBuf {
        self.root.join("staging")
    }

    /// Exists while a pairing runs; removed once it succeeds. Soloist writes
    /// into its data folder as soon as pairing starts, so a pairing cut short
    /// would otherwise look finished.
    pub fn pairing_marker(&self) -> PathBuf {
        self.root.join("pairing")
    }

    /// The file Soloist writes its WebSocket port into, when asked for port 0.
    pub fn port_file(&self) -> PathBuf {
        self.data_dir().join("ws.port")
    }

    /// The file Soloist writes its WebSocket host into, next to the port.
    pub fn addr_file(&self) -> PathBuf {
        self.data_dir().join("ws.addr")
    }

    /// Whether Soloist has a finished pairing on this computer.
    pub fn is_paired(&self) -> bool {
        if self.pairing_marker().exists() {
            return false;
        }
        fs::read_dir(self.data_dir()).is_ok_and(|entries| {
            entries.flatten().any(|entry| {
                let name = entry.file_name();
                !OUR_FILES.iter().any(|ours| name == *ours)
            })
        })
    }

    /// Forget the pairing: Soloist pairs again on its next start.
    pub fn forget_pairing(&self) -> std::io::Result<()> {
        match fs::remove_dir_all(self.data_dir()) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// The binary to run: `configured` when set, else Znicz's copy, else
    /// `soloist` on `PATH`. `None` when none of them exists.
    pub fn find_binary(&self, configured: &str) -> Option<PathBuf> {
        let configured = configured.trim();
        if !configured.is_empty() {
            let path = PathBuf::from(configured);
            return path.is_file().then_some(path);
        }
        let own = self.installed_binary();
        if own.is_file() {
            return Some(own);
        }
        on_path(EXE)
    }
}

fn on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

/// Create `dir` and its parents, with the error naming it.
pub(crate) fn ensure_dir(dir: &Path) -> crate::Result<()> {
    fs::create_dir_all(dir).map_err(|e| crate::SpotifyError::io(dir.display().to_string(), e))
}

/// [`ensure_dir`], then make the folder readable only by its owner where the
/// system allows. A folder left open by an older version is tightened too.
pub(crate) fn ensure_private_dir(dir: &Path) -> crate::Result<()> {
    ensure_dir(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
            .map_err(|e| crate::SpotifyError::io(dir.display().to_string(), e))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(dir: &Path) -> Paths {
        Paths::new(dir.join("soloist"), dir.join("cache"))
    }

    #[test]
    fn pairing_needs_soloist_files_and_no_marker() {
        let dir = tempfile::tempdir().unwrap();
        let p = paths(dir.path());
        assert!(!p.is_paired(), "no data folder");
        fs::create_dir_all(p.data_dir()).unwrap();
        assert!(!p.is_paired(), "an empty data folder");
        fs::write(p.port_file(), "4242").unwrap();
        assert!(!p.is_paired(), "only our port file");
        fs::write(p.data_dir().join("credentials"), "x").unwrap();
        assert!(p.is_paired());
        fs::write(p.pairing_marker(), "").unwrap();
        assert!(!p.is_paired(), "a pairing cut short");
        fs::remove_file(p.pairing_marker()).unwrap();
        p.forget_pairing().unwrap();
        assert!(!p.is_paired());
        p.forget_pairing().unwrap();
    }

    #[test]
    fn a_configured_binary_wins_and_must_exist() {
        let dir = tempfile::tempdir().unwrap();
        let p = paths(dir.path());
        fs::create_dir_all(p.bin_dir()).unwrap();
        fs::write(p.installed_binary(), "").unwrap();
        assert_eq!(p.find_binary(""), Some(p.installed_binary()));

        let mine = dir.path().join("my-soloist");
        assert_eq!(p.find_binary(mine.to_str().unwrap()), None);
        fs::write(&mine, "").unwrap();
        assert_eq!(p.find_binary(mine.to_str().unwrap()), Some(mine));
    }

    #[test]
    fn the_layout_keeps_data_and_cache_apart() {
        let p = Paths::new(PathBuf::from("/d/znicz/soloist"), PathBuf::from("/c/znicz"));
        assert_eq!(
            p.installed_binary(),
            PathBuf::from("/d/znicz/soloist/bin").join(EXE)
        );
        assert_eq!(p.data_dir(), PathBuf::from("/d/znicz/soloist/data"));
        assert_eq!(p.key_file(), PathBuf::from("/d/znicz/soloist/api_key"));
        assert_eq!(p.cache_dir(), PathBuf::from("/c/znicz/soloist"));
        assert_eq!(p.log_file(), PathBuf::from("/c/znicz/soloist.log"));
    }
}
