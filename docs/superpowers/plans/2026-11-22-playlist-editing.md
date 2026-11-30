# Playlist Editing and Multi-select Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** View, delete and reorder rows of a saved playlist; send library tracks, queue rows or playlist rows to a saved playlist; mark several rows so `a`, `L` and `d` act on all of them (#18, #19, v0.20.0).

**Architecture:** A `playlist::Document` in core keeps every M3U row as written, so edits never lose rows. A pure `Marks<K>` in the TUI backs marking in three lists. New TUI code goes into `app/` submodules (`marking.rs`, `playlist_view.rs`, `playlist_picker.rs`) beside the existing `app/settings_ui.rs`, so `app.rs` (3700 lines) does not grow much.

**Tech Stack:** Rust 2024, ratatui, rmcp, clap.

Spec: `docs/superpowers/specs/2026-11-22-playlist-editing-design.md` — read it before your task.

Branch: `feat/playlist-editing`. **Every task starts with `git branch --show-current`; it must print `feat/playlist-editing`. Stop if not.**

Commit messages end with a blank line and `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Before each commit: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, and the tests named in the task. **Never push; never chain a commit with a push.**

---

### Task 1: `playlist::Document` (core)

**Files:** Move `znicz-core/src/playlist.rs` to `znicz-core/src/playlist/mod.rs` (`git mv`); create `znicz-core/src/playlist/document.rs`; `mod.rs` gets `mod document; pub use document::{Document, Entry, append_to_saved};`.

- [x] **Step 1: Tests first** (in `document.rs`), bodies `todo!()`:

```rust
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
        let doc = Document::load(&path).unwrap();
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
        assert_eq!(doc.entries()[1].extinf.as_deref(), Some("#EXTINF:-1,Jazz FM"));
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
            "#EXTM3U\ngone.flac\n# side A\nsong a.flac\n#EXTINF:-1,Jazz FM\nhttp://radio/jazz\n# end\n"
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
        assert!(text.contains(&file.canonicalize().unwrap().to_string_lossy().to_string()));
        assert!(text.contains("#EXTINF:-1,Jazz FM\nhttp://radio/jazz\n"));
        assert_eq!(Document::load(&path).unwrap().entries().len(), 2);
    }

    #[test]
    fn saving_leaves_no_temp_file() {
        let dir = dir_with(&[]);
        let path = dir.path().join("mix.m3u");
        fs::write(&path, "#EXTM3U\n").unwrap();
        Document::load(&path).unwrap().save().unwrap();
        let names: Vec<_> = fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, vec![std::ffi::OsString::from("mix.m3u")]);
    }

    #[test]
    fn append_to_saved_needs_create_for_a_new_name() {
        let dir = dir_with(&["a.flac"]);
        let item = crate::QueueItem::file(dir.path().join("a.flac"));
        let err = append_to_saved(dir.path(), "evening", &[item.clone()], false).unwrap_err();
        assert!(err.to_string().contains("evening"), "{err}");
        assert_eq!(append_to_saved(dir.path(), "evening", &[item.clone()], true).unwrap(), 1);
        assert_eq!(append_to_saved(dir.path(), "evening", &[item], false).unwrap(), 1);
        let doc = Document::load(&dir.path().join("evening.m3u")).unwrap();
        assert_eq!(doc.entries().len(), 2);
    }
}
```

  Check the real constructors (`QueueItem::file`, `QueueItem::stream`), how `saved_path` / `sanitize_stem` name files (`.m3u` vs `.m3u8`), and use them; adjust the tests' file names to what `saved_path` produces.

- [x] **Step 2: Implement.**
  - `pub struct Entry { pub comments: Vec<String>, pub extinf: Option<String>, pub location: String, pub item: Option<QueueItem> }` and `pub fn label(&self) -> String` (the `#EXTINF` title, else the location's file name, else the location).
  - `pub struct Document { path: PathBuf, header: Option<String>, entries: Vec<Entry>, trailing: Vec<String> }`.
  - `load(path)`: read (strip a BOM), go line by line keeping each line's text as written (only trailing `\r`/whitespace trimmed for parsing; store the trimmed text). `#EXTM3U` as the first non-blank line → `header`. Other `#EXTINF:` → pending extinf; other `#` lines → pending comments; blank lines dropped; any other line → an `Entry` with the pending comments/extinf and `item` resolved exactly as `parse` does today (http(s) → stream with the EXTINF name; other `://` → None; a path relative to the file's folder → `Some(file)` when it is a file, else None). Comments after the last entry → `trailing`.
  - `save()`: write `header`, then for each entry its comments, extinf and location, then `trailing`, each followed by `\n`, to `path.with_extension("tmp-<pid>")`-like temp file in the same folder, then `fs::rename` over `path`. Create the folder if missing.
  - `remove(i)`, `move_row(from, to)` (same semantics as the queue's move: remove then insert at `to`), `append(&[QueueItem])` (file: canonical absolute path when it resolves, else as given; stream: `extinf = Some(format!("#EXTINF:-1,{name}"))` when the name differs from the URL).
  - `append_to_saved(dir, name, items, create) -> Result<usize>`: resolve with `saved_path`; when missing and not `create`, `Err(ZniczError::Playlist(format!("no playlist named {name}")))` (use whichever error variant the module uses); when creating, the path comes from `sanitize_stem` + the module's extension. Load (or empty document), append, save, return `items.len()`.
  - Make `parse` build on the same line reader (keep its public behaviour and tests).

- [x] **Step 3: Run** `cargo test -p znicz-core playlist` — all old and new tests pass. **Commit** `feat(core): playlist documents keep every row as written (#18)`.

---

### Task 2: `QueueRemoveMany` (core)

**Files:** `znicz-core/src/player/commands.rs`, `player/engine.rs`, `player/fade.rs`, any exhaustive `match` on `Command` (MCP/IPC) — add arms.

- [x] **Step 1: Tests first** in `engine.rs` tests (no device needed; use the existing `player()` and `files()` helpers):

```rust
    #[test]
    fn removing_several_rows_is_one_revision() {
        let player = player();
        player.send_blocking(Command::QueueAdd(files(&["a", "b", "c", "d"]))).expect("add");
        let before = revision(&player);
        player.send_blocking(Command::QueueRemoveMany(vec![3, 0, 2])).expect("remove");
        assert_eq!(player.state().queue, files(&["b"]));
        assert_eq!(revision(&player), before + 1);
    }

    #[test]
    fn rows_past_the_end_are_ignored() {
        let player = player();
        player.send_blocking(Command::QueueAdd(files(&["a", "b"]))).expect("add");
        player.send_blocking(Command::QueueRemoveMany(vec![1, 9])).expect("remove");
        assert_eq!(player.state().queue, files(&["a"]));
    }
```

  And in `fade.rs`: `QueueRemoveMany(vec![0, 2])` fades out over `track` when it contains `playback.position` (2) while audible, else `None`.

- [x] **Step 2: Implement.** `Command::QueueRemoveMany(Vec<usize>)`. Engine: sort, dedupe, drop indices past the end; remove from the highest down in one `items_mut()` borrow (one revision); `queue_position` drops by the number of removed rows below it; if the playing row (status not Stopped) was removed, the new position is the count of kept rows before it, and then do exactly what `remove_from_queue` does after removing the playing row (stop, then play that index with fade-in if it exists, else set the position to the last row). Factor that shared tail out of `remove_from_queue` so both use it. Emit `QueueChanged` once.
- [x] **Step 3: Run** `cargo test --workspace`. **Commit** `feat(core): remove several queue rows at once (#18)`.

---

### Task 3: CLI and MCP

**Files:** `znicz/src/main.rs` (the `PlaylistCmd` enum and its handler), `znicz-mcp/src/server.rs`.

- [x] **Step 1: Tests first.**
  - MCP (follow the existing `playlist_server()` harness tests): `add_to_playlist` with an existing name adds rows and returns the count; an unknown name without `create` is an error that names it; with `create: true` it makes the file; `playlist_tracks` lists `location`, `title` and `missing` for each row (a missing file is `missing: true`).
  - CLI: if `main.rs` has tests for subcommand parsing, add `znicz playlist add evening a.flac --create` parsing; otherwise test the handler function you extract (`fn playlist_add(dir, name, paths, create) -> Result<usize>` calling `append_to_saved`).
- [x] **Step 2: Implement.**
  - `PlaylistCmd::Add { name: String, paths: Vec<String>, #[arg(long)] create: bool }` — doc comment "Append files or http(s) URLs to a saved playlist". Items via `QueueItem::file_or_http_url` (as MCP `queue_add` does). Print `added N rows to NAME`.
  - MCP `add_to_playlist` (`AddToPlaylistParams { name, paths, create: Option<bool> }`) and `playlist_tracks` (`PlaylistNameParams` — reuse an existing params struct if one has just `name`). Descriptions in the style of the neighbours. JSON for `playlist_tracks`: `[{ "location": …, "title": …, "missing": bool }]`.
- [x] **Step 3: Run** `cargo test --workspace`. **Commit** `feat: add to a playlist from the CLI and MCP; list a playlist's rows (#19)`.

---

### Task 4: `Marks` (TUI)

**Files:** Create `znicz-tui/src/marks.rs`; `lib.rs` (or wherever modules are declared) `mod marks;`.

- [x] **Step 1: Tests and type, bodies `todo!()`:**

```rust
//! Marked rows in a list: what `a`, `L` and `d` act on when there are any.

use std::hash::Hash;

/// Marked keys, in the order they were marked.
#[derive(Debug, Clone, Default)]
pub struct Marks<K> {
    keys: Vec<K>,
}

impl<K: Clone + Eq + Hash> Marks<K> {
    pub fn toggle(&mut self, key: K) { todo!() }
    /// Mark every key (already marked ones stay marked, in place).
    pub fn mark_all(&mut self, keys: impl IntoIterator<Item = K>) { todo!() }
    pub fn clear(&mut self) { todo!() }
    pub fn is_marked(&self, key: &K) -> bool { todo!() }
    pub fn len(&self) -> usize { todo!() }
    pub fn is_empty(&self) -> bool { todo!() }
    /// In the order they were marked.
    pub fn in_marked_order(&self) -> &[K] { todo!() }
    /// The marked keys among `list`, in list order.
    pub fn in_list_order(&self, list: &[K]) -> Vec<K> { todo!() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_marks_and_unmarks() {
        let mut marks = Marks::default();
        marks.toggle(3);
        assert!(marks.is_marked(&3));
        marks.toggle(3);
        assert!(marks.is_empty());
    }

    #[test]
    fn mark_all_keeps_existing_marks_once() {
        let mut marks = Marks::default();
        marks.toggle(2);
        marks.mark_all([1, 2, 3]);
        assert_eq!(marks.in_marked_order(), &[2, 1, 3]);
        assert_eq!(marks.len(), 3);
    }

    #[test]
    fn list_order_follows_the_list() {
        let mut marks = Marks::default();
        marks.mark_all(["c", "a"]);
        assert_eq!(marks.in_list_order(&["a", "b", "c"]), vec!["a", "c"]);
    }

    #[test]
    fn clear_drops_everything() {
        let mut marks = Marks::default();
        marks.mark_all([1, 2]);
        marks.clear();
        assert_eq!(marks.len(), 0);
    }
}
```

- [x] **Step 2: Implement** (a `Vec` is fine; marks are few). **Run** `cargo test -p znicz-tui marks`. **Commit** `feat(tui): marks for multi-select (#18)`.

---

### Task 5: Marking in the library and the queue

**Files:** Create `znicz-tui/src/app/marking.rs` (a second `impl App`, as `app/settings_ui.rs`); modify `app.rs` (fields, key routing, Esc order, footer context), `views/library.rs` and `views/queue.rs` (the `●`), `keys.rs` (bindings, hints).

State on `App`: `library_marks: Marks<PathBuf>` (track paths), `queue_marks: Marks<usize>`, `queue_marks_revision: u64` (the queue revision the marks belong to).

- [x] **Step 1: Tests first** (in `app/marking.rs` tests; build an App with a library the way other app tests do — read `app.rs` tests and `settings_ui.rs` tests for helpers):
  - `x` on a track marks it; `x` again unmarks.
  - `x` on an album row (columns layout, album column focused) marks all its tracks.
  - Shift-↓ twice from track 1 marks tracks 1–3 and leaves the cursor on track 3.
  - Marks survive moving to another album; marking there adds to them.
  - `a` with marks enqueues the marked tracks in the order marked, then the marks are empty; `a` without marks enqueues the highlighted selection (unchanged).
  - `X` clears all library marks; Esc with marks clears them and does not go back a level; a second Esc goes back.
  - Queue: `x` and Shift-↓ mark rows; `d` with marks sends `QueueRemoveMany` (check the queue afterwards); a queue change made elsewhere (e.g. `QueueAdd` from the test) clears the queue marks on the next key or draw; `X` clears.
  - The footer shows `N marked · X clear` while marks exist (render the screen with the existing test helpers and search the last line).
  - Rendering: a marked library track row and a marked queue row show `●`.
- [x] **Step 2: Implement.**
  - Keys, in `on_library_key` / `on_queue_key` (or a `marking.rs` handler they call first): `x`, `X`, and `KeyCode::Up`/`Down` with `KeyModifiers::SHIFT` (mark the current row's keys, move one row, mark the new row's keys). Library keys for a row = `selected_tracks(strip)` paths. Make sure Shift-↑/↓ are not already used (grep `SHIFT`); Shift-←/→ are seek and stay.
  - Esc: in `on_esc`, before everything else that applies to the focused list, clear its marks if any and return.
  - Queue marks: compare the queue revision on access; when it changed, clear.
  - `a` (library) and `d` (queue) use the marks as the spec says. `L` is Task 6.
  - `●` drawing: library track rows (columns and tree) and queue rows get a one-cell `●` in the cursor/marker gutter (look at how the playing `♪` marker and the cursor are drawn and fit `●` in without shifting columns; if there is no free cell, prefix the title).
  - Footer: when the focused list has marks, the hints line starts with `N marked · X clear` (add a `Context` or a prefix in `views/status.rs` — choose the smallest change that the footer layout tests accept).
  - `keys.rs`: LIBRARY and QUEUE tables get `x` "mark / unmark", `Shift-↑ / Shift-↓` "mark while moving", `X` "drop all marks".
- [x] **Step 3: Run** `cargo test -p znicz-tui`, clippy. **Commit** `feat(tui): mark several tracks or queue rows (#18)`.

---

### Task 6: `L` — add to a playlist (picker)

**Files:** Create `znicz-tui/src/app/playlist_picker.rs` and `znicz-tui/src/views/playlist_picker.rs`; modify `app.rs` (a `Modal::PlaylistPicker`, routing), `views/mod.rs`, `keys.rs`.

- [x] **Step 1: Tests first:**
  - `L` on a library track opens the picker listing the saved playlists plus `+ New playlist…`; Enter on `evening` appends the track to `evening.m3u` (check with `Document::load`), toasts `added 1 track to evening`, closes, and the queue is unchanged.
  - With marks, `L` adds the marked tracks (order marked) and clears the marks.
  - The picker's cursor starts on the playlist used last in this run.
  - `+ New playlist…` asks for a name (same prompt and sanitising as Playlists `n`); Enter creates the file with the selection.
  - Esc closes the picker and adds nothing; marks are kept.
  - From the queue, `L` adds the highlighted (or marked, list order) rows, streams included.
- [x] **Step 2: Implement.**
  - `App.picker: Option<PlaylistPicker { items: Vec<QueueItem>, cursor: Cursor, return_to: Modal, naming: Option<LineEdit> }>` and `last_playlist: Option<String>`.
  - Opening collects the items first (marks or highlighted), so the picker does not depend on the list behind it.
  - Enter → `append_to_saved(&self.playlists_dir, name, &items, create)`; on Ok toast (`1 track` / `N tracks`), set `last_playlist`, clear the marks the items came from, refresh `self.playlists`; on Err toast the error. Close, back to `return_to`.
  - Drawing: a small centred modal (follow `views/playlists.rs`), title `Add to playlist`, footer hints `Enter add · Esc cancel` (a new `Context::PlaylistPicker`, add to the contexts test list).
  - `keys.rs`: LIBRARY and QUEUE get `L` "add to a playlist".
- [x] **Step 3: Run** `cargo test -p znicz-tui`. **Commit** `feat(tui): L adds tracks to a saved playlist (#19)`.

---

### Task 7: The playlist view

**Files:** Create `znicz-tui/src/app/playlist_view.rs`; modify `app.rs` (state, routing in the Playlists modal, Esc), `views/playlists.rs` (draw the rows when a view is open), `keys.rs`.

- [x] **Step 1: Tests first** (write two or three playlist files in the test's playlists dir):
  - In the Playlists overlay, `o` opens the highlighted playlist: the screen shows its rows and the title shows its name; Esc returns to the list of names; a second Esc closes the overlay.
  - `d` deletes the row and the file no longer has it; `Alt-↓` moves it and the file order changes; both keep untouched lines byte-for-byte (compare the file text).
  - A missing row shows `missing` and is dimmed; Enter on a present row replaces the queue with the playlist's present rows and plays from that row (`QueuePlayIndex` of its index among present rows); `a` adds the row to the queue without playing.
  - Marks: `x` / Shift-↓ / `X` / Esc as in Task 5; `d` with marks removes them all; `a` and `L` act on them (list order).
  - A file that cannot be written (make it read-only in the test, `#[cfg(unix)]`) → an error toast and the view shows the file's contents.
  - The playback state is unchanged after `o`, `d` and `Alt-↓`.
- [x] **Step 2: Implement.**
  - `App.playlist_view: Option<PlaylistView { name: String, doc: Document, cursor: Cursor, marks: Marks<usize> }>`.
  - `on_playlists_key`: when a view is open, route to `on_playlist_view_key` first (keys in the spec table); otherwise `o` opens one (`Document::load`; on Err toast and stay).
  - Every edit: change `doc`, `doc.save()`; on Err toast and reload `doc` from disk; clear `marks`; clamp the cursor.
  - Enter: `ReplaceQueue { items: present items, position }` then `QueuePlayIndex(position)` (as Playlists Enter does for a whole file — reuse that code path).
  - Rows: label via the same title lookup the queue uses (`app.meta` for files, the stream name); missing rows: `label` + dim `missing`.
  - `L` in the view opens the picker with `return_to` the view.
  - `keys.rs`: a `PLAYLIST_VIEW` bindings table for Help and a footer context (`Enter play · d delete · Alt-↑↓ move · Esc back`).
- [x] **Step 3: Run** `cargo test -p znicz-tui`. **Commit** `feat(tui): open a saved playlist, delete and move its rows (#18)`.

---

### Task 8: Docs, version, release prep

**Files:** `Cargo.toml` (0.20.0), `Cargo.lock`, `THIRD-PARTY-LICENSES.html` (`scripts/third-party-licenses.sh`), `CHANGELOG.md`, `README.md` (keys, `znicz playlist add`), wiki: `Architecture/TUI.md` (Playlists: the view and its keys; Library and Queue: marking and `L`; the picker), `Architecture/MCP.md` (`add_to_playlist`, `playlist_tracks`), `Architecture/Core-Engine.md` (`QueueRemoveMany`), and any page describing the playlist file handling (grep `m3u` in `wiki/`).

- [x] **Step 1:** Version bump, `cargo build --workspace`, licences script.
- [x] **Step 2:** CHANGELOG entry `## 0.20.0 - <today>`: the playlist view (`o`; `d`, `Alt-↑/↓`, Enter, `a`; missing rows kept), `L` and the picker, marking (`x`, Shift-↑/↓, `X`, Esc; `a`/`L`/`d` act on marks), `znicz playlist add`, the two MCP tools, and that saved playlists are now rewritten without losing rows.
- [x] **Step 3:** Wiki and README: read each page first; describe what was built (check against the code).
- [x] **Step 4:** `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`. **Commit** `chore: release 0.20.0 (playlist editing, multi-select)`.
