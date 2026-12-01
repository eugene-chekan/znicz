# Playlist editing and multi-select (#18, #19)

**Version:** 0.21.0. Closes #18 and #19.

## Goal

1. Open a saved playlist and see, delete and reorder its rows without
   touching the queue (#18).
2. Send library tracks or queue rows to a saved playlist without changing the
   queue or playback (#19), for one row or many.
3. Mark several rows (in the library and the queue) so `L`, `a` and the
   queue's `d` act on all of them.

## Playlist files keep what they hold

Today `playlist::parse` turns a file into queue items and skips what it cannot
play (a missing file, a non-http URL). Rewriting from that would lose those
rows for good (a track on an unmounted drive) and turn relative paths into
absolute ones.

`playlist::Document` (in `znicz-core/src/playlist/document.rs`; `playlist.rs`
becomes `playlist/mod.rs`) keeps every row as written:

- `Entry { comments: Vec<String>, extinf: Option<String>, location: String,
  item: Option<QueueItem> }`. `location` is the path or URL exactly as in the
  file; `item` is what it resolves to now (`None` for a missing file or an
  unsupported URL); `comments` are the `#…` lines (other than `#EXTINF`) right
  above it. The `#EXTM3U` header and trailing comments are kept on the
  document.
- `Document::load(path)`, `entries()`, `remove(i)`, `move_row(from, to)`,
  `append(items)` (new rows: absolute paths for files, `#EXTINF:-1,Name` and
  the URL for streams, as `write_text` does today; duplicates allowed), and
  `save()`.
- `save()` writes the rows back in order with their comments, `#EXTINF` and
  `location` unchanged, so an untouched row is byte-for-byte the same line. It
  writes atomically (a temp file in the same folder, then rename).
- `append_to_saved(dir, name, items, create: bool) -> Result<usize>`: the one
  entry point for #19 (TUI, CLI, MCP). An unknown name is an error unless
  `create`.
- `LoadResult` / `parse` stay for loading into the queue; `parse` uses the
  document and keeps playable items, so both read the same way.

## TUI

### Playlist view (#18)

In the Playlists overlay, `o` opens the highlighted playlist's rows in the same
modal (title: the playlist name). Esc returns to the list of names.

| Key | Action |
|---|---|
| `j` / `k`, arrows, `g` / `G`, `Ctrl-d` / `Ctrl-u` | Move |
| `x`, Shift-↑ / Shift-↓ | Mark (as below) |
| `X` | Drop every mark |
| `d` | Delete the row, or the marked rows; saved at once |
| `Alt-↑` / `Alt-↓` | Move the row; saved at once |
| Enter | Replace the queue with the playlist and play from this row |
| `a` | Add the row, or the marked rows, to the queue |
| `L` | Add the row, or the marked rows, to another playlist |
| Esc | Clear marks, else back to the list |

- Rows show the title as the queue does (tags, the stream name, else the file
  name). A missing row is dimmed with `missing`; it can be deleted and moved,
  and is skipped by Enter and `a`.
- Playback is untouched unless Enter or `a`.
- A write that fails shows an error toast and reloads the file, so the view
  shows what is on disk.

### Add to a playlist (#19)

`L` in the library, the queue, or the playlist view opens a picker: the
playlist names and `+ New playlist…` (which prompts for a name, as `n` does).
The cursor starts on the playlist used last in this run. Enter appends the
selection and toasts `added 12 tracks to evening`; Esc cancels. The queue and
playback do not change. The selection is the marked rows, or the highlighted
row; in the library an album or artist row means all its tracks (as `a`).

### Marking

- `x` toggles a mark on the highlighted row. Shift-↑ / Shift-↓ move the cursor
  and mark the rows passed over, from the row where the run started.
- Marked rows show `●` before the row; while any are marked the footer shows
  `12 marked · X clear`.
- `X` (Shift-x) drops every mark in the focused list (in the library, all
  marked tracks, wherever they are).
- Library: marks are kept by track while browsing, so tracks from several
  albums can be collected. Marking an album or artist row marks all its
  tracks. Works in the columns and tree layouts.
- Queue: marks are kept by row; any change to the queue (a new revision)
  clears them.
- Playlist view: marks are kept by row; any edit clears them.
- With marks, `a`, `L` and (queue, playlist view) `d` act on the marked rows
  (library: in the order they were marked, since they can come from several
  albums; queue and playlist view: in list order); then the marks clear.
- In the library the `●` shows on track rows. An album or artist row has no
  mark of its own: marking it marks its tracks. Without marks they act on
  the highlighted row as today.
- Esc also clears the marks before anything else it would do (going back,
  closing).

`znicz-tui/src/marks.rs`: `Marks<K>` (keys in insertion order) with `toggle`,
`mark_all(keys)` (Shift-↑/↓ marks the row it leaves and the row it reaches),
`clear`, `is_marked`, `len`, `in_marked_order()` and `in_list_order(list)`.
Pure, unit-tested.

## Core: removing several queue rows

`Command::QueueRemoveMany(Vec<usize>)`: removes the rows in one revision bump.
If the playing row is among them, playback moves on as `QueueRemove` does for
the playing row (the first remaining row after it, or stop), once.

## CLI and MCP

- `znicz playlist add <name> <path…>`: appends files and http(s) URLs to an
  existing playlist (`--create` makes it when missing).
- MCP `add_to_playlist { name, paths, create? }`: the same; returns how many
  rows were added.
- MCP `playlist_tracks { name }`: the rows, each with its location, title, and
  `missing: true` when it does not resolve.
- MCP `queue_remove` keeps taking one index; no MCP change for marks.

Editing a playlist's rows (delete, move) stays in the TUI for now.

## Errors

- A playlist that cannot be read: toast, the view does not open.
- A write that fails: toast, the view reloads from disk.
- `add_to_playlist` / `znicz playlist add` with an unknown name and no create:
  an error naming the playlist.

## Testing

- `document.rs`: round trip of a file with `#EXTM3U`, comments, `#EXTINF`,
  relative paths, a missing file and an unsupported URL (byte-for-byte);
  remove, move, append; an atomic save leaves no temp file; `append_to_saved`
  with and without create.
- `marks.rs`: toggle, extend both ways, in-order output, clear.
- TUI: `X` drops every mark in the focused list (library marks across albums
  too) and the footer hint appears and goes with the marks.
- Engine: `QueueRemoveMany` with and without the playing row; one revision.
- TUI: `o` and Esc in the overlay; delete and move save the file; Enter plays
  from the row; missing rows dimmed and skipped; `L` picker (last used, new
  playlist, cancel); marks in the library (album row, across albums), the
  queue (`d`, cleared on a queue change) and the playlist view; Esc order.
- CLI and MCP: add (existing, missing without and with create) and
  `playlist_tracks`.

## Docs and release

- Wiki: `Architecture/TUI.md` (Playlists view, `L`, marking, keys),
  `Architecture/MCP.md` (two tools), `Architecture/Library.md` if it covers
  playlists, README (CLI and keys).
- CHANGELOG, version 0.21.0, third-party licences.
