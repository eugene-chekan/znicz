//! File helpers shared by the config file and the saved playlists.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Write `text` next to `path`, then rename it over `path`. Creates the parent
/// directory when it is missing.
///
/// When `path` is a symlink (a dotfiles link, say), the write goes to the
/// resolved target so the link is kept rather than replaced by a regular file.
/// An existing file keeps its permissions.
pub fn write_atomically(path: &Path, text: &str) -> io::Result<()> {
    let is_link = std::fs::symlink_metadata(path).is_ok_and(|m| m.is_symlink());
    let target = if is_link {
        std::fs::canonicalize(path)?
    } else {
        path.to_path_buf()
    };
    if let Some(dir) = target.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = temp_path_for(&target);
    let result = (|| {
        use std::io::Write;
        let mut file = std::fs::File::create(&tmp)?;
        // Keep the user's mode, and set it before the text is written so a
        // private file is never readable by others, even briefly.
        if let Ok(meta) = std::fs::metadata(&target) {
            std::fs::set_permissions(&tmp, meta.permissions())?;
        }
        file.write_all(text.as_bytes())?;
        // On disk before the rename, so a crash cannot leave a short file.
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, &target)
    })();
    result.inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// A temp path beside `target`, unique within this process and across
/// processes: `.{name}.{pid}.{seq}.tmp`.
fn temp_path_for(target: &Path) -> PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let name = target
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    target.with_file_name(format!(".{name}.{}.{seq}.tmp", std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn writes_the_text_and_leaves_no_temp_file() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("config.toml");
        write_atomically(&path, "[tui]\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[tui]\n");
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, vec!["config.toml".to_string()]);
    }

    #[test]
    fn creates_the_parent_directory() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("sub").join("config.toml");
        write_atomically(&path, "x").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "x");
    }

    #[test]
    fn temp_paths_differ_within_one_process() {
        let target = Path::new("/music/mix.m3u");
        let first = temp_path_for(target);
        let second = temp_path_for(target);
        assert_ne!(first, second);
        assert_eq!(first.parent(), target.parent());
    }

    #[test]
    fn repeated_writes_in_one_process_all_land() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("mix.m3u");
        for n in 0..20 {
            write_atomically(&path, &format!("{n}\n")).unwrap();
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "19\n");
    }

    #[cfg(unix)]
    #[test]
    fn writes_through_a_symlink_keep_the_link() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("real.toml");
        std::fs::write(&target, "old").unwrap();
        let link = dir.path().join("link.toml");
        std::os::unix::fs::symlink(&target, &link).unwrap();

        write_atomically(&link, "new").unwrap();

        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "new");
    }

    #[cfg(unix)]
    #[test]
    fn writes_keep_the_file_mode() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "old").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();

        write_atomically(&path, "new").unwrap();

        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
