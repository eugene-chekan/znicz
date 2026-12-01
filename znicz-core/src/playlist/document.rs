//! A saved playlist as a document: every row is kept as written, so editing
//! one row never drops another line from the file.

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Result, ZniczError};
use crate::player::state::{QueueItem, is_http_url};

/// One location row of a playlist file, with the lines written before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Lines before the row, in file order: comments, blank lines and any
    /// `#EXTINF` line (also kept in `extinf`).
    pub comments: Vec<String>,
    /// The last `#EXTINF` line before the row, as written. A read-only copy of
    /// the line that is also in `comments`, kept for [`Entry::label`]. Saving
    /// writes `comments`, so changing this field does not change the file.
    pub extinf: Option<String>,
    /// The row as written, without its line ending.
    pub location: String,
    /// What the row plays, or `None` when it is missing or not playable here.
    pub item: Option<QueueItem>,
}

impl Entry {
    /// Remove and return the lines above the row's own `#EXTINF` (the last
    /// one): comments and blank lines that belong to the file around it.
    /// Everything from that `#EXTINF` down belongs to the row, including
    /// per-row directives between it and the location (`#EXTVLCOPT:`,
    /// `#KODIPROP:`, `#EXTGRP:`). A row without `#EXTINF` owns no lines.
    fn take_notes(&mut self) -> Vec<String> {
        let own = self
            .extinf
            .as_ref()
            .and_then(|extinf| self.comments.iter().rposition(|line| line == extinf))
            .unwrap_or(self.comments.len());
        let row_lines = self.comments.split_off(own);
        std::mem::replace(&mut self.comments, row_lines)
    }

    /// The `#EXTINF` title, else the location's file name, else the location.
    pub fn label(&self) -> String {
        if let Some(title) = self
            .extinf
            .as_deref()
            .and_then(|e| extinf_title(e.trim()))
            .flatten()
        {
            return title;
        }
        let location = self.location.trim();
        Path::new(location)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| location.to_string())
    }
}

fn extinf_title(line: &str) -> Option<Option<String>> {
    let rest = line.strip_prefix("#EXTINF:")?;
    Some(match rest.split_once(',') {
        Some((_, title)) => {
            let title = title.trim();
            if title.is_empty() {
                None
            } else {
                Some(title.to_string())
            }
        }
        None => None,
    })
}

/// The rows and lines of a playlist body, read the same way for [`parse`]
/// and [`Document::load`].
pub(super) struct Body {
    header: Vec<String>,
    entries: Vec<Entry>,
    trailing: Vec<String>,
}

impl Body {
    pub(super) fn into_entries(self) -> Vec<Entry> {
        self.entries
    }
}

/// Split `text` into rows and the lines around them. Every line is kept as
/// written; trimming is only for reading. `base_dir` resolves relative paths.
pub(super) fn read_body(text: &str, base_dir: &Path) -> Body {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut body = Body {
        header: Vec::new(),
        entries: Vec::new(),
        trailing: Vec::new(),
    };
    let mut pending: Vec<String> = Vec::new();
    let mut pending_extinf: Option<String> = None;
    for raw in text.lines() {
        let line = raw.trim();
        // The header is the first line that is not blank, with or without
        // attributes (`#EXTM3U x-tvg-url=…`); blank lines before it go with it.
        if body.header.is_empty()
            && body.entries.is_empty()
            && pending.iter().all(|l| l.trim().is_empty())
            && is_header(line)
        {
            pending.push(raw.to_string());
            body.header = std::mem::take(&mut pending);
            continue;
        }
        if line.is_empty() || line.starts_with('#') {
            if extinf_title(line).is_some() {
                pending_extinf = Some(raw.to_string());
            }
            pending.push(raw.to_string());
            continue;
        }
        let extinf = pending_extinf.take();
        let item = resolve(line, extinf.as_deref(), base_dir);
        body.entries.push(Entry {
            comments: std::mem::take(&mut pending),
            extinf,
            location: raw.to_string(),
            item,
        });
    }
    body.trailing = pending;
    body
}

fn is_header(line: &str) -> bool {
    line.strip_prefix("#EXTM3U")
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
}

fn resolve(line: &str, extinf: Option<&str>, base_dir: &Path) -> Option<QueueItem> {
    if is_http_url(line) {
        let name = extinf
            .and_then(|e| extinf_title(e.trim()))
            .flatten()
            .unwrap_or_else(|| line.to_string());
        return Some(QueueItem::stream(name, line));
    }
    if line.contains("://") {
        return None;
    }
    let path = PathBuf::from(line);
    let path = if path.is_absolute() {
        path
    } else {
        base_dir.join(path)
    };
    path.is_file().then(|| QueueItem::file(path))
}

/// A saved playlist file. Edits change rows; [`Document::save`] writes every
/// other line back as it was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    path: PathBuf,
    /// The `#EXTM3U` line and any blank lines before it, as written.
    header: Vec<String>,
    entries: Vec<Entry>,
    /// Lines after the last row, as written.
    trailing: Vec<String>,
    /// The file started with a byte order mark; it is written back.
    bom: bool,
    /// `\r\n` when the file used Windows line endings, else `\n`.
    newline: &'static str,
    /// The file ends with a line break (or is empty). Without one, the last
    /// line is saved without one too.
    final_newline: bool,
    /// The file's text as last read or written; `None` before the first save
    /// of a new playlist. Lets an editor notice a change made elsewhere.
    on_disk: Option<String>,
}

impl Document {
    pub fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)?;
        let base = path.parent().unwrap_or_else(|| Path::new("."));
        let body = read_body(&text, base);
        Ok(Self {
            path: path.to_path_buf(),
            header: body.header,
            entries: body.entries,
            trailing: body.trailing,
            bom: text.starts_with('\u{feff}'),
            newline: if text.contains("\r\n") { "\r\n" } else { "\n" },
            final_newline: text.is_empty() || text.ends_with('\n'),
            on_disk: Some(text),
        })
    }

    fn empty(path: PathBuf) -> Self {
        Self {
            path,
            header: Vec::new(),
            entries: Vec::new(),
            trailing: Vec::new(),
            bom: false,
            newline: "\n",
            final_newline: true,
            on_disk: None,
        }
    }

    /// The file on disk is not what this document last read or wrote: another
    /// program (the CLI, MCP, a text editor) changed, created or deleted it.
    pub fn changed_on_disk(&self) -> bool {
        match (&self.on_disk, fs::read_to_string(&self.path)) {
            (Some(known), Ok(now)) => *known != now,
            (None, Ok(_)) | (Some(_), Err(_)) => true,
            (None, Err(_)) => false,
        }
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Drop row `index`. Out of range: nothing happens.
    ///
    /// Comments and blank lines above the row belong to the file, not the row:
    /// they stay where they were, above the row that takes its place (or at
    /// the end of the file).
    pub fn remove(&mut self, index: usize) {
        self.take_row(index);
    }

    /// Move row `from` so it sits at `to` (remove, then insert). Out of range:
    /// nothing happens.
    pub fn move_row(&mut self, from: usize, to: usize) {
        let len = self.entries.len();
        if from >= len || to >= len || from == to {
            return;
        }
        // Comments and blank lines belong to positions in the file, not to
        // rows: lift them off, move the bare row, and put them back where
        // they were. Moving a row up and down again restores the file.
        let notes: Vec<Vec<String>> = self.entries.iter_mut().map(Entry::take_notes).collect();
        let entry = self.entries.remove(from);
        self.entries.insert(to, entry);
        for (entry, mut lines) in self.entries.iter_mut().zip(notes) {
            lines.append(&mut entry.comments);
            entry.comments = lines;
        }
    }

    /// Take row `index` out with only its own `#EXTINF` line; the other lines
    /// above it stay in place.
    fn take_row(&mut self, index: usize) -> Option<Entry> {
        if index >= self.entries.len() {
            return None;
        }
        let mut entry = self.entries.remove(index);
        let notes = entry.take_notes();
        match self.entries.get_mut(index) {
            Some(next) => {
                let mut lines = notes;
                lines.append(&mut next.comments);
                next.comments = lines;
            }
            None => {
                let mut lines = notes;
                lines.append(&mut self.trailing);
                self.trailing = lines;
            }
        }
        Some(entry)
    }

    /// Add rows at the end, as absolute paths and `#EXTINF` names for streams.
    pub fn append(&mut self, items: &[QueueItem]) {
        for item in items {
            self.entries.push(match item {
                QueueItem::File { path } => Entry {
                    comments: Vec::new(),
                    extinf: None,
                    location: super::file_location(path),
                    item: Some(item.clone()),
                },
                QueueItem::Stream { name, url } => {
                    // A line break in a name would split the row in two.
                    let name = name.replace(['\r', '\n'], " ");
                    let extinf = (name != *url).then(|| format!("#EXTINF:-1,{name}"));
                    Entry {
                        comments: extinf.iter().cloned().collect(),
                        extinf,
                        location: url.clone(),
                        item: Some(item.clone()),
                    }
                }
            });
        }
    }

    /// Write the file, through a temporary file in the same folder.
    pub fn save(&mut self) -> Result<()> {
        let mut out = String::new();
        if self.bom {
            out.push('\u{feff}');
        }
        let lines = self
            .header
            .iter()
            .chain(
                self.entries
                    .iter()
                    .flat_map(|e| e.comments.iter().chain(std::iter::once(&e.location))),
            )
            .chain(self.trailing.iter());
        for line in lines {
            out.push_str(line);
            out.push_str(self.newline);
        }

        if !self.final_newline && out.ends_with(self.newline) {
            out.truncate(out.len() - self.newline.len());
        }
        crate::fs_util::write_atomically(&self.path, &out)?;
        self.on_disk = Some(out);
        Ok(())
    }
}

/// The path or URL a row is written with.
fn row_location(item: &QueueItem) -> String {
    match item {
        QueueItem::File { path } => path.to_string_lossy().into_owned(),
        QueueItem::Stream { url, .. } => url.clone(),
    }
}

/// One `playlist add` input as a row: an http(s) URL becomes a stream, an
/// existing file becomes its absolute path. Anything else is refused, and the
/// message names the input.
pub fn checked_item(input: &str) -> std::result::Result<QueueItem, String> {
    // A line break would split the row into several playlist lines.
    if input.contains(['\n', '\r']) {
        return Err(format!("{input:?} contains a line break"));
    }
    if is_http_url(input) {
        return Ok(QueueItem::stream(input, input));
    }
    let path = Path::new(input);
    if !path.is_file() {
        return Err(format!("{input} is not an existing file or an http(s) URL"));
    }
    std::path::absolute(path)
        .map(QueueItem::file)
        .map_err(|e| format!("{input}: {e}"))
}

/// Append `items` to the saved playlist `name` in `dir`, and return how many
/// were added. A name with no file is an error unless `create` is set.
pub fn append_to_saved(dir: &Path, name: &str, items: &[QueueItem], create: bool) -> Result<usize> {
    // A line break in a path or URL would split the row into broken lines.
    // Stream names are cleaned in `append`; these are refused, before anything
    // is written.
    if let Some(bad) = items
        .iter()
        .map(row_location)
        .find(|l| l.contains(['\n', '\r']))
    {
        return Err(ZniczError::Playlist(format!(
            "{bad:?} contains a line break and cannot be a playlist row"
        )));
    }
    let mut doc = match super::saved_path(dir, name) {
        Some(path) => Document::load(&path)?,
        None if create => {
            // `saved_path` may not match a name the sanitiser maps onto an
            // existing file; append to that file rather than replace it.
            let path = dir.join(super::sanitize_stem(name)?);
            if path.is_file() {
                Document::load(&path)?
            } else {
                Document::empty(path)
            }
        }
        None => return Err(ZniczError::Playlist(format!("no playlist named {name}"))),
    };
    doc.append(items);
    doc.save()?;
    Ok(items.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn dir_with(files: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for f in files {
            fs::write(dir.path().join(f), b"x").unwrap();
        }
        dir
    }

    const BODY: &str = "#EXTM3U\n# side A\nsong a.flac\n#EXTINF:-1,Jazz FM\nhttp://radio/jazz\ngone.flac\nftp://nope/x.mp3\n# end\n";

    #[test]
    fn an_untouched_file_saves_byte_for_byte() {
        let dir = dir_with(&["song a.flac"]);
        let path = dir.path().join("mix.m3u");
        fs::write(&path, BODY).unwrap();
        let mut doc = Document::load(&path).unwrap();
        doc.save().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), BODY);
    }

    #[test]
    fn every_row_is_kept_and_missing_ones_say_so() {
        let dir = dir_with(&["song a.flac"]);
        let path = dir.path().join("mix.m3u");
        fs::write(&path, BODY).unwrap();
        let doc = Document::load(&path).unwrap();
        let rows: Vec<(&str, bool)> = doc
            .entries()
            .iter()
            .map(|e| (e.location.as_str(), e.item.is_some()))
            .collect();
        assert_eq!(
            rows,
            vec![
                ("song a.flac", true),
                ("http://radio/jazz", true),
                ("gone.flac", false),
                ("ftp://nope/x.mp3", false),
            ]
        );
        assert_eq!(doc.entries()[0].comments, vec!["# side A".to_string()]);
        assert_eq!(
            doc.entries()[1].extinf.as_deref(),
            Some("#EXTINF:-1,Jazz FM")
        );
    }

    #[test]
    fn remove_and_move_keep_the_other_lines() {
        let dir = dir_with(&["song a.flac"]);
        let path = dir.path().join("mix.m3u");
        fs::write(&path, BODY).unwrap();
        let mut doc = Document::load(&path).unwrap();
        doc.move_row(2, 0); // gone.flac first
        doc.remove(3); // ftp row
        doc.save().unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "#EXTM3U\n# side A\ngone.flac\nsong a.flac\n#EXTINF:-1,Jazz FM\nhttp://radio/jazz\n# end\n"
        );
    }

    #[test]
    fn appended_rows_are_absolute_and_streams_keep_their_name() {
        let dir = dir_with(&["new.flac"]);
        let path = dir.path().join("mix.m3u");
        fs::write(&path, "").unwrap();
        let mut doc = Document::load(&path).unwrap();
        let file = dir.path().join("new.flac");
        doc.append(&[
            crate::QueueItem::file(file.clone()),
            crate::QueueItem::stream("Jazz FM", "http://radio/jazz"),
        ]);
        doc.save().unwrap();
        let text = fs::read_to_string(&path).unwrap();
        let location = std::path::absolute(&file).unwrap();
        assert!(text.contains(&*location.to_string_lossy()), "{text}");
        assert!(!text.contains(r"\\?\"), "no verbatim prefix: {text}");
        assert!(text.contains("#EXTINF:-1,Jazz FM\nhttp://radio/jazz\n"));
        assert_eq!(Document::load(&path).unwrap().entries().len(), 2);
    }

    #[test]
    fn windows_line_endings_and_a_bom_are_kept() {
        let dir = dir_with(&["song a.flac"]);
        let path = dir.path().join("mix.m3u");
        let body = "\u{feff}#EXTM3U\r\n# side A\r\nsong a.flac\r\n";
        fs::write(&path, body).unwrap();
        let mut doc = Document::load(&path).unwrap();
        assert_eq!(doc.entries()[0].location, "song a.flac");
        doc.save().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), body);
    }

    #[test]
    fn deleting_a_row_keeps_the_comments_above_it() {
        let dir = dir_with(&["a.flac", "b.flac"]);
        let path = dir.path().join("mix.m3u");
        fs::write(&path, "#EXTM3U\n# side A\n\na.flac\n# side B\nb.flac\n").unwrap();
        let mut doc = Document::load(&path).unwrap();
        doc.remove(0);
        doc.save().unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "#EXTM3U\n# side A\n\n# side B\nb.flac\n"
        );
        let mut doc = Document::load(&path).unwrap();
        doc.remove(0);
        doc.save().unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "#EXTM3U\n# side A\n\n# side B\n"
        );
    }

    #[test]
    fn a_row_takes_only_its_own_extinf_when_it_moves() {
        let dir = dir_with(&["a.flac"]);
        let path = dir.path().join("mix.m3u");
        fs::write(
            &path,
            "# note\n#EXTINF:-1,Jazz FM\nhttp://radio/jazz\na.flac\n",
        )
        .unwrap();
        let mut doc = Document::load(&path).unwrap();
        doc.move_row(0, 1);
        doc.save().unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "# note\na.flac\n#EXTINF:-1,Jazz FM\nhttp://radio/jazz\n"
        );
    }

    #[test]
    fn moving_a_row_and_back_restores_the_file() {
        let dir = dir_with(&["a.flac", "b.flac", "d.flac"]);
        let path = dir.path().join("mix.m3u");
        let body = "#EXTM3U\na.flac\n# side B\n#EXTINF:-1,Bee\nb.flac\n\nd.flac\n# end\n";
        fs::write(&path, body).unwrap();
        for (there, back) in [((1, 0), (0, 1)), ((0, 2), (2, 0)), ((2, 1), (1, 2))] {
            let mut doc = Document::load(&path).unwrap();
            doc.move_row(there.0, there.1);
            doc.save().unwrap();
            let mut doc = Document::load(&path).unwrap();
            doc.move_row(back.0, back.1);
            doc.save().unwrap();
            assert_eq!(
                fs::read_to_string(&path).unwrap(),
                body,
                "{there:?} then {back:?}"
            );
        }
    }

    #[test]
    fn directives_after_extinf_stay_with_their_row() {
        let dir = dir_with(&["a.flac", "b.flac"]);
        let path = dir.path().join("mix.m3u");
        let body = "#EXTM3U\n# streams\n#EXTINF:-1,X\n#EXTVLCOPT:http-user-agent=foo\nhttp://x\na.flac\nb.flac\n";
        fs::write(&path, body).unwrap();

        // Moving two other rows leaves the directive block as written.
        let mut doc = Document::load(&path).unwrap();
        doc.move_row(1, 2);
        doc.save().unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "#EXTM3U\n# streams\n#EXTINF:-1,X\n#EXTVLCOPT:http-user-agent=foo\nhttp://x\nb.flac\na.flac\n"
        );

        // Moving the stream takes its directive; the comment stays put.
        let mut doc = Document::load(&path).unwrap();
        doc.move_row(0, 2);
        doc.save().unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "#EXTM3U\n# streams\nb.flac\na.flac\n#EXTINF:-1,X\n#EXTVLCOPT:http-user-agent=foo\nhttp://x\n"
        );

        // Deleting it takes the directive too.
        let mut doc = Document::load(&path).unwrap();
        doc.remove(2);
        doc.save().unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "#EXTM3U\n# streams\nb.flac\na.flac\n"
        );
    }

    #[test]
    fn a_path_with_a_line_break_is_refused_and_nothing_is_written() {
        let dir = dir_with(&[]);
        let item = crate::QueueItem::file(dir.path().join("two\nlines.flac"));
        let err = append_to_saved(dir.path(), "evening", &[item], true).unwrap_err();
        assert!(err.to_string().contains("line break"), "{err}");
        assert!(!dir.path().join("evening.m3u").exists());
    }

    #[test]
    fn swapping_two_rows_writes_the_same_file_from_either_side() {
        let dir = dir_with(&["a.flac", "b.flac"]);
        let path = dir.path().join("mix.m3u");
        let body = "a.flac\n# side B\nb.flac\n";
        fs::write(&path, body).unwrap();
        let mut up = Document::load(&path).unwrap();
        up.move_row(1, 0);
        let mut down = Document::load(&path).unwrap();
        down.move_row(0, 1);
        assert_eq!(up.entries(), down.entries());
    }

    #[test]
    fn the_header_may_follow_blank_lines_and_carry_attributes() {
        let dir = dir_with(&["a.flac", "b.flac"]);
        let path = dir.path().join("mix.m3u");
        let body = "\n#EXTM3U x-tvg-url=\"x\"\na.flac\nb.flac\n";
        fs::write(&path, body).unwrap();
        let mut doc = Document::load(&path).unwrap();
        doc.move_row(0, 1);
        doc.save().unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "\n#EXTM3U x-tvg-url=\"x\"\nb.flac\na.flac\n"
        );
    }

    #[test]
    fn a_line_break_in_an_added_item_is_refused() {
        let err = checked_item("http://radio/a\nhttp://radio/b").unwrap_err();
        assert!(err.contains("line break"), "{err}");
    }

    #[test]
    fn a_change_made_elsewhere_is_noticed() {
        let dir = dir_with(&["a.flac"]);
        let path = dir.path().join("mix.m3u");
        fs::write(&path, "a.flac\n").unwrap();
        let mut doc = Document::load(&path).unwrap();
        assert!(!doc.changed_on_disk());
        fs::write(&path, "a.flac\na.flac\n").unwrap();
        assert!(doc.changed_on_disk());
        doc.save().unwrap();
        assert!(!doc.changed_on_disk(), "its own save is not a change");
    }

    #[test]
    fn saving_leaves_no_temp_file() {
        let dir = dir_with(&[]);
        let path = dir.path().join("mix.m3u");
        fs::write(&path, "#EXTM3U\n").unwrap();
        Document::load(&path).unwrap().save().unwrap();
        let names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from("mix.m3u")]);
    }

    #[test]
    fn checked_item_takes_urls_and_existing_files_only() {
        assert_eq!(
            checked_item("https://example.com/live").unwrap(),
            crate::QueueItem::stream("https://example.com/live", "https://example.com/live")
        );
        // The crate's own Cargo.toml exists relative to the test's working dir.
        let item = checked_item("Cargo.toml").unwrap();
        let path = item.as_path().expect("a file row").to_path_buf();
        assert!(path.is_absolute(), "{path:?}");
        assert!(path.ends_with("Cargo.toml"), "{path:?}");

        let missing = checked_item("gone.flac").unwrap_err();
        assert!(missing.contains("gone.flac"), "{missing}");
        let ftp = checked_item("ftp://example.com/x.mp3").unwrap_err();
        assert!(ftp.contains("ftp://example.com/x.mp3"), "{ftp}");
        let dir = dir_with(&[]);
        let folder = dir.path().to_string_lossy().into_owned();
        let err = checked_item(&folder).unwrap_err();
        assert!(err.contains(&folder), "{err}");
    }

    #[test]
    fn append_to_saved_needs_create_for_a_new_name() {
        let dir = dir_with(&["a.flac"]);
        let item = crate::QueueItem::file(dir.path().join("a.flac"));
        let err =
            append_to_saved(dir.path(), "evening", std::slice::from_ref(&item), false).unwrap_err();
        assert!(err.to_string().contains("evening"), "{err}");
        assert_eq!(
            append_to_saved(dir.path(), "evening", std::slice::from_ref(&item), true).unwrap(),
            1
        );
        assert_eq!(
            append_to_saved(dir.path(), "evening", &[item], false).unwrap(),
            1
        );
        let doc = Document::load(&dir.path().join("evening.m3u")).unwrap();
        assert_eq!(doc.entries().len(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn saving_through_a_symlink_keeps_the_link_and_the_mode() {
        use std::os::unix::fs::PermissionsExt;
        let dir = dir_with(&["song a.flac"]);
        let real_dir = dir.path().join("real");
        fs::create_dir(&real_dir).unwrap();
        let target = real_dir.join("mix.m3u");
        fs::write(&target, "#EXTM3U\n").unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).unwrap();
        let link = dir.path().join("mix.m3u");
        std::os::unix::fs::symlink(&target, &link).unwrap();

        let mut doc = Document::load(&link).unwrap();
        doc.append(&[crate::QueueItem::file(dir.path().join("song a.flac"))]);
        doc.save().unwrap();

        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(
            fs::metadata(&target).unwrap().permissions().mode() & 0o777,
            0o640
        );
        assert_eq!(Document::load(&target).unwrap().entries().len(), 1);
        let names: Vec<_> = fs::read_dir(&real_dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, vec!["mix.m3u".to_string()]);
    }

    #[test]
    fn a_file_without_a_final_newline_is_saved_without_one() {
        let dir = dir_with(&["song a.flac"]);
        let path = dir.path().join("mix.m3u");
        fs::write(&path, "#EXTM3U\nsong a.flac").unwrap();
        let mut doc = Document::load(&path).unwrap();
        assert!(!doc.final_newline);
        doc.save().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "#EXTM3U\nsong a.flac");
    }

    #[test]
    fn appending_to_a_file_without_a_final_newline_keeps_it_unterminated() {
        let dir = dir_with(&["song a.flac", "new.flac"]);
        let path = dir.path().join("mix.m3u");
        fs::write(&path, "song a.flac").unwrap();
        let mut doc = Document::load(&path).unwrap();
        doc.append(&[crate::QueueItem::file(dir.path().join("new.flac"))]);
        doc.save().unwrap();
        let text = fs::read_to_string(&path).unwrap();
        let rows: Vec<&str> = text.lines().collect();
        assert_eq!(rows.len(), 2, "{text:?}");
        assert_eq!(rows[0], "song a.flac");
        assert!(rows[1].ends_with("new.flac"), "{text:?}");
        assert!(!text.ends_with('\n'), "{text:?}");
    }

    #[test]
    fn an_empty_file_gets_a_final_newline_once_a_row_is_added() {
        let dir = dir_with(&["song a.flac"]);
        let path = dir.path().join("mix.m3u");
        fs::write(&path, "").unwrap();
        let mut doc = Document::load(&path).unwrap();
        assert!(doc.final_newline);
        doc.append(&[crate::QueueItem::file(dir.path().join("song a.flac"))]);
        doc.save().unwrap();
        assert!(fs::read_to_string(&path).unwrap().ends_with('\n'));
    }

    #[test]
    fn blank_lines_round_trip() {
        let dir = dir_with(&["song a.flac"]);
        let path = dir.path().join("mix.m3u");
        let text = "#EXTM3U\n\n# first\n#EXTINF:-1,Jazz FM\nhttp://radio/jazz\n\nsong a.flac\n\n";
        fs::write(&path, text).unwrap();
        let mut doc = Document::load(&path).unwrap();
        assert_eq!(doc.entries().len(), 2);
        doc.save().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
    }
}
