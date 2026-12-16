# TUI Key Table Implementation Plan (step 1 of 4)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** One key table in `znicz-tui/src/keymap.rs` is the single source for what each key does in each context, its footer hint and its help text. Dispatch matches on `Action` values from the table, and the footer hints and the help screen are generated from it. No visible change: every key, hint label and help row stays as it is today.

**Architecture:** `keymap.rs` holds `Action` (one variant per distinct thing a key does), `Entry` rows (contexts, key, action, optional footer label, optional help row and its section) as static data, and `action_for(context, key)`. `keys.rs` keeps its public functions (`context_hints`, `more_hint`, `help_sections`, `filter_sections`, `context_title`) and derives their output from the table. Handlers in `app.rs` and `app/*` look the key up for their own context and match on the returned `Action`; guards that depend on state stay in the handler. Text prompts keep `LineEdit` for typed keys and use the table only for their control keys.

**Tech Stack:** Rust 2024 edition, ratatui 0.30, crossterm 0.28, `std::sync::LazyLock`, cargo test.

**Spec:** [`docs/superpowers/specs/2026-12-15-tui-redesign-design.md`](../specs/2026-12-15-tui-redesign-design.md), sections "The key table" and "Delivery: four steps" item 1. Steps 2 to 4 (the frame, pages, new keys, Enter's queue rule, tabbed help, the sidebar) are NOT in this plan.

**Commands used throughout:**

- Area tests: `cargo test -p znicz-tui --lib keymap`, `cargo test -p znicz-tui --test keys`, `--test mouse`, `--test render`, `--test keymap_snapshot`
- Full check (last task): `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`

---

## Global Constraints

- **Branch gate:** every implementer starts by running `git branch --show-current` and stops unless it prints `feat/tui-key-table`.
- **No visible change:** every key in `wiki/Architecture/TUI.md` and the README keeps its meaning. Footer hint labels and help rows keep their text byte-for-byte.
- **Existing tests:** `znicz-tui/tests/keys.rs`, `znicz-tui/tests/mouse.rs` and `znicz-tui/tests/render.rs` pass unchanged. Do not edit those three files. Unit tests inside `keys.rs` and `src/spotify_mode.rs` that name the old tables may be ported to the table, keeping their names and assertions.
- **One key set:** no legacy flags, no second table. The table holds today's keys only (step 4 changes them).
- **Text entry:** while a text prompt or filter is open (search, folder prompt, playlist name prompt, station form, Settings value prompt, help filter, Spotify search), typed keys are text handled by `LineEdit` as today. Only the prompt's control keys (Enter, Esc, Tab where used) are table entries.
- **Dispatch order is kept:** `App::handle_key` runs the same layers in the same order. A handler returns `false` when `action_for` gives `None` or its guard fails, so the next layer sees the key as it does today.
- **Matching rule:** `action_for` compares `KeyCode` and modifiers exactly, except that `SHIFT` is ignored for `KeyCode::Char` on both sides (terminals send `G` with or without SHIFT).
- **Colours, config, rendering:** unchanged. No new `[tui]` keys. No change to `footer_hits.rs` geometry or `views/`, except the type changes listed in Task 2.
- **Immediate mode:** the table is static data. `context_hints` is cached, so no per-frame allocation proportional to list size.
- **Commits:** one commit per task, on `feat/tui-key-table`, with the message ending in the line `Co-Authored-By: Claude Haiku 5.5 <noreply@anthropic.com>`.
- **Do not push or open a PR** until the last task is done and the full check passes.

## Review Focus

These are the inputs most likely to break for a person using znicz that the spec implies but no task would otherwise test. Each line names its test, which lives in the owning task.

1. Typed letters in a text prompt are text, never actions (`s`, `n`, `e`, `q`, `?`, Space in search "To Listen"). Test `search_takes_action_letters_as_text` (Task 4), repeated for the station form (Task 7) and the Settings value prompt (Task 9).
2. Uppercase letters arrive with or without SHIFT on some terminals, so `G` and `J` must match either way. Test `uppercase_letters_match_with_or_without_shift` (Task 3).
3. Plain arrows, Alt arrows and Shift arrows are three different keys: `←` seeks 5 s, `Alt-←` pans titles, `Shift-←` seeks 30 s. Test `arrows_plain_alt_and_shift_are_distinct` (Task 3).
4. A key with no entry in a context returns `None` and falls through to the next handler, so nothing is swallowed. Test `an_unmapped_key_returns_none` (Task 3) and `update_only_closes` (Task 8).
5. Clicking a footer hint sends a key that does what its label says in that context. Test `every_hint_key_maps_to_an_action_in_its_context` (Task 2).

---

## File Structure

- Create: `znicz-tui/src/keymap.rs` (the table, `Action`, `Entry`, `Group`, `action_for`, unit tests). If it passes about 800 lines, move the table data into `znicz-tui/src/keymap/table.rs` and keep `keymap` as the module path (Task 2 decides).
- Create: `znicz-tui/tests/keymap_snapshot.rs` and `znicz-tui/tests/fixtures/keys_today.txt` (the characterization, Task 1).
- Modify: `znicz-tui/src/lib.rs` (add `pub mod keymap;`), `znicz-tui/src/keys.rs` (derive from the table), `znicz-tui/src/app.rs` (dispatch), `znicz-tui/src/app/marking.rs`, `znicz-tui/src/app/playlist_picker.rs`, `znicz-tui/src/app/playlist_view.rs`, `znicz-tui/src/app/settings_ui.rs`, `znicz-tui/src/app/settings_ui/spotify.rs`, `znicz-tui/src/app/spotify_browse_ui.rs`, `znicz-tui/src/app/spotify_mode.rs`, `znicz-tui/src/app/spotify_ui.rs`, `znicz-tui/src/spotify_mode.rs` (remove `SpotifyKey` and `key_action` in Task 10), `znicz-tui/src/views/help.rs` (`Section.bindings` type change in Task 2).
- Modify at the end: `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `wiki/Architecture/TUI.md`.

---

### Task 1: Characterization snapshot of today's hints and help

Written before any refactor. It records what `keys.rs` returns today for every context, so Task 2 can prove the derivation identical.

**Files:**
- Create: `znicz-tui/tests/keymap_snapshot.rs`
- Create: `znicz-tui/tests/fixtures/keys_today.txt` (generated once, from the code before any change)

**Interfaces:**
- Consumes: `znicz_tui::keys::{Context, context_hints, more_hint, help_sections, filter_sections, context_title}` (today's signatures).
- Produces: the fixture format below, used unchanged by Task 2 onward.

- [x] **Step 1: Write the snapshot test**

`ALL_CONTEXTS` lists all 26 `Context` variants in declaration order. `dump()` returns one block per context, in that order:

```text
== <Context Debug name>
title: <context_title or "none">
hints: <label> | <KeyCode Debug> | <KeyModifiers Debug>; <label> | ...   (or "none")
more: <more_hint label, or "none">
help: <section title> [dim]              (one line per section, in help_sections order)
  <keys> | <action>                      (one line per binding)
filter "o": <section titles after filter_sections(help_sections(ctx), "o")>
filter "": <same count as help_sections>
```

The test reads the fixture with `std::fs::read_to_string` at runtime and asserts `dump() == fixture`. When the environment variable `ZNICZ_WRITE_KEYS_SNAPSHOT` is set, it writes the dump to the fixture path instead and passes. The variable exists only to generate the fixture.

```rust
#[test]
fn keys_match_the_snapshot_taken_before_the_key_table() {
    let expected = std::fs::read_to_string(FIXTURE).expect("fixture missing");
    assert_eq!(dump(), expected);
}
```

- [x] **Step 2: Run the test to verify it fails**

Run: `cargo test -p znicz-tui --test keymap_snapshot`
Expected: FAIL with "fixture missing".

- [x] **Step 3: Generate the fixture from the unchanged code**

Run: `ZNICZ_WRITE_KEYS_SNAPSHOT=1 cargo test -p znicz-tui --test keymap_snapshot`
Then read `znicz-tui/tests/fixtures/keys_today.txt` and check it has 26 `==` blocks, and that the `Library` block lists `Space pause` first among its hints.

- [x] **Step 4: Run the test to verify it passes**

Run: `cargo test -p znicz-tui --test keymap_snapshot`
Expected: PASS.

- [x] **Step 5: Commit**

```bash
git add znicz-tui/tests/keymap_snapshot.rs znicz-tui/tests/fixtures/keys_today.txt
git commit -m "test(tui): snapshot today's footer hints and help for every context

Co-Authored-By: Claude Haiku 5.5 <noreply@anthropic.com>"
```

---

### Task 2: The table, and footer and help derived from it

Moves every hint and help row into the table, with the complete `Action` enum, and makes `keys.rs` derive its functions from the table. Dispatch does not change yet. The snapshot from Task 1 must still pass unchanged.

**Files:**
- Create: `znicz-tui/src/keymap.rs`
- Modify: `znicz-tui/src/lib.rs`, `znicz-tui/src/keys.rs`, `znicz-tui/src/views/help.rs`, `znicz-tui/src/views/status.rs` (only if a caller breaks)

**Interfaces:**

Produces (`keymap.rs`):

```rust
use crate::keys::{Binding, Context};
use crossterm::event::KeyEvent;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action { /* full list below */ }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group { Playback, Navigation, Area(&'static str) }   // Area carries the help section title

pub struct Entry {
    pub contexts: &'static [Context], // where the key acts and where its footer hint shows
    pub key: KeyEvent,                // hints use NONE modifiers
    pub action: Action,
    pub hint: Option<&'static str>,   // footer label; the hint's key is `key`
    pub help: Option<(Group, Binding)>, // help row, on exactly one entry per row
}

pub const TABLE: &[Entry];
pub const KEY_CONTEXTS: &[Context];   // contexts where keys are actions
pub const TEXT_CONTEXTS: &[Context];  // Search, FolderPrompt, Prompt, StationPrompt, SettingsPrompt, HelpFilter, SpotifySearch
pub fn action_for(context: Context, key: KeyEvent) -> Option<Action>;
```

`Action` variants, grouped by the task that first dispatches them (all are declared here):

- Everywhere: `Quit`, `OpenHelp`, `ToggleDevices`, `ToggleStage`, `OpenPlaylists`, `OpenRadio`, `OpenSettings`, `OpenMessages`, `ToggleSpotifyMode`, `ToggleQueue`, `FocusNext`, `FocusPrevious`, `Back`, `Close`, `PlayPause`, `Stop`, `NextTrack`, `PreviousTrack`, `SeekBackward5`, `SeekForward5`, `SeekBackward30`, `SeekForward30`, `VolumeUp`, `VolumeDown`, `Mute`, `CycleRepeat`, `ToggleShuffle`, `ReloadList`, `PanTitleLeft`, `PanTitleRight`, `MoveDown`, `MoveUp`, `PageDown`, `PageUp`, `HalfPageDown`, `HalfPageUp`, `First`, `Last`, `ColumnLeft`, `ColumnRight`, `MoveRowUp`, `MoveRowDown`, `Mark`, `ExtendMarkUp`, `ExtendMarkDown`, `DropMarks`, `AddToQueue`, `AddAllToQueue`, `AddToPlaylist`, `JumpToPlaying`, `Remove`, `Clear`, `Confirm`, `Cancel`, `CompleteFolder`, `NextField`
- Library: `Activate`, `LibrarySearch`, `Expand`, `AddFolder`, `RescanLibrary`, `SearchSubmit`, `SearchCancel`
- Queue: `QueueRemove`, `QueueClear`, `QueuePlayRow`
- Playlists: `PlaylistPlay`, `PlaylistOpen`, `PlaylistNew`, `PlaylistRename`, `PlaylistCopy`, `PlaylistDelete`, `PlaylistRowPlay`, `PlaylistRowDelete`
- Radio: `RadioPlay`, `RadioNew`, `RadioEdit`, `RadioCopy`, `RadioDelete`, `RadioReload`
- Devices, messages, help, update: `UseDevice`, `RescanDevices`, `ClearMessages`, `FilterHelp`, `KeepFilter`, `ClearFilter`, `CloseHelp`, `CheckUpdates`
- Settings: `SettingsChange`, `SettingsPrevious`, `SettingsNext`, `SettingsRemoveFolder`, `NextTab`, `PreviousTab`, `GoToTab(u8)`, `FocusTabs`, `LoginCopy`, `LoginPaste`, `LoginCancel`
- Spotify: `SpotifyActivate`, `SpotifyOpen`, `SpotifyBack`, `SpotifySearch`, `SpotifyQueueAdd`, `SpotifyQueueToggle`, `SpotifyDevices`, `SpotifyStopRefused`, `LibraryOnlyRefused`, `SpotifyLeave`, `SpotifyPageDown`, `SpotifyPageUp`

Naming rule for later additions: name the thing the key does in its owning context; reuse a shared variant when the behaviour is the same in every context.

Produces (`keys.rs`, same names as today, new bodies):

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding { pub keys: &'static str, pub action: &'static str } // now also Copy
pub struct Section { pub title: &'static str, pub bindings: Vec<Binding>, pub dim: bool }
pub fn context_hints(context: Context) -> &'static [Hint];  // cached in a LazyLock<HashMap<Context, Vec<Hint>>>; Context gains Hash
pub fn more_hint(context: Context) -> Option<Hint>;          // Some(MORE) iff action_for(context, '?') == Some(Action::OpenHelp)
pub fn context_title(context: Context) -> Option<&'static str>;
pub fn help_sections(context: Context) -> Vec<Section>;
pub fn filter_sections(sections: Vec<Section>, query: &str) -> Vec<Section>;
pub const MORE: Hint;   // kept
```

Derivation rules (these make the snapshot pass):

- `context_hints(c)` = the entries whose `contexts` contain `c` and whose `hint` is `Some`, in table order, each as `Hint { label, key }`. Order the table so every context's hints come out in today's footer order. If one shared key needs different positions in two contexts, split it into one entry per context, with the same action.
- `help_sections(c)` = the sections for `context_title(c)` first, then `Playback`, then `Navigation`, then the other area sections dim in today's `CONTEXT_SECTIONS` order. A row belongs to the section named by its `Group`. Rows keep table order. Help rows do not depend on `contexts`.
- `context_title` is unchanged.

- [x] **Step 1: Write the failing tests**

In `keymap.rs` `#[cfg(test)] mod tests`:

```rust
#[test]
fn every_hint_key_maps_to_an_action_in_its_context() {
    for &c in KEY_CONTEXTS {
        for h in context_hints(c) {
            assert!(action_for(c, h.key).is_some(), "{c:?} hint {}", h.label);
        }
    }
}

#[test]
fn hint_keys_have_no_modifiers() {
    assert!(TABLE.iter().filter(|e| e.hint.is_some()).all(|e| e.key.modifiers == KeyModifiers::NONE));
}

#[test]
fn each_help_row_is_on_exactly_one_entry() {
    // every (group, row) pair appears once in TABLE
}
```

In `tests/keymap_snapshot.rs`, the Task 1 test stays unchanged and must pass after this task.

- [x] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p znicz-tui --lib keymap`
Expected: FAIL to compile, because `keymap` does not exist yet.

- [x] **Step 3: Create `keymap.rs` with `Action`, `Group`, `Entry`, `TABLE`, `KEY_CONTEXTS`, `TEXT_CONTEXTS`, `action_for`**

Add `pub mod keymap;` to `lib.rs`. Put every hint and help row from the current `keys.rs` (the `Hint` consts, `context_hints`, `GLOBAL`, `NAVIGATION`, `QUEUE`, `LIBRARY`, `DEVICES`, `PLAYLISTS`, `PLAYLIST_VIEW`, `RADIO`, `SETTINGS`, `STAGE`, `SPOTIFY`, `MESSAGES`, `HELP`) into `TABLE` as entries. Copy the help text exactly. Entries without a hint or help row are dispatch-only; add them in the area tasks. `action_for` picks the first entry whose `contexts` contain `context` and whose key matches under the Matching rule.

Where a footer hint key is already the key of a help row, put the hint and the help row on the same entry.

- [x] **Step 4: Derive `keys.rs` from `TABLE`**

Change `Binding` (add `Copy`), `Section.bindings` to `Vec<Binding>`, and `Context` (add `Hash`). Replace the bodies of `context_hints`, `more_hint`, `help_sections`. Delete `GLOBAL`, `NAVIGATION`, `QUEUE`, `LIBRARY`, `DEVICES`, `PLAYLISTS`, `PLAYLIST_VIEW`, `RADIO`, `SETTINGS`, `STAGE`, `SPOTIFY`, `MESSAGES`, `HELP`, `CONTEXT_SECTIONS`, and the old `Hint` consts that are now table data. Keep `pub const MORE` and `MESSAGES_OPEN` if `views/status.rs` uses them. Port the unit tests that name the old tables to `TABLE` with the same names and assertions. Update `views/help.rs` lines that iterate `section.bindings` (a `&Binding` becomes a `Binding`).

- [x] **Step 5: Run the tests to verify they pass**

Run: `cargo test -p znicz-tui --lib keymap && cargo test -p znicz-tui --test keymap_snapshot && cargo test -p znicz-tui --test render && cargo test -p znicz-tui --test keys`
Expected: PASS, with the snapshot unchanged.

- [x] **Step 6: Commit**

```bash
git add znicz-tui/src/keymap.rs znicz-tui/src/lib.rs znicz-tui/src/keys.rs znicz-tui/src/views/help.rs znicz-tui/src/views/status.rs
git commit -m "refactor(tui): derive footer hints and help from one key table

Co-Authored-By: Claude Haiku 5.5 <noreply@anthropic.com>"
```

---

### Task 3: Dispatch for playback and navigation

Moves the global handler (`on_global_key`, `on_control_key`, the `Esc` route in `handle_key`, the `j`/`k`/paging/`g`/`G` keys in `on_global_key`) onto `action_for`.

**Files:**
- Modify: `znicz-tui/src/keymap.rs` (entries and tests), `znicz-tui/src/app.rs` (`handle_key`, `on_global_key`, `on_control_key`, `on_esc` entry)

**Interfaces:**
- Consumes: `keymap::action_for`, `Action` from Task 2.
- Produces: `fn on_global_key(&mut self, key: KeyEvent) -> bool` now matches `keymap::action_for(self.context(), key)`. `on_control_key` takes the whole `KeyEvent` and also looks up `self.context()`: `Ctrl-c` (`Quit`) is an entry in every context of `KEY_CONTEXTS` (text prompts keep taking Ctrl keys as today, since they run before `on_control_key`), `Ctrl-d` / `Ctrl-u` (`HalfPageDown` / `HalfPageUp`) in each context where they page today (help and the Spotify browser keep their own handling, migrated in Tasks 8 and 10).

- [x] **Step 1: Write the failing tests**

In `keymap.rs` tests:

```rust
fn press(code: KeyCode) -> KeyEvent { KeyEvent::new(code, KeyModifiers::NONE) }
fn shift(code: KeyCode) -> KeyEvent { KeyEvent::new(code, KeyModifiers::SHIFT) }
fn alt(code: KeyCode) -> KeyEvent { KeyEvent::new(code, KeyModifiers::ALT) }

#[test]
fn playback_keys_act_in_library_tree_queue_and_stage() {
    for c in [Context::Library, Context::LibraryTree, Context::Queue, Context::Stage] {
        assert_eq!(action_for(c, press(KeyCode::Char(' '))), Some(Action::PlayPause));
        assert_eq!(action_for(c, press(KeyCode::Char('n'))), Some(Action::NextTrack));
    }
}

#[test]
fn arrows_plain_alt_and_shift_are_distinct() {
    assert_eq!(action_for(Context::Library, press(KeyCode::Left)), Some(Action::SeekBackward5));
    assert_eq!(action_for(Context::Library, shift(KeyCode::Left)), Some(Action::SeekBackward30));
    assert_eq!(action_for(Context::Library, alt(KeyCode::Left)), Some(Action::PanTitleLeft));
}

#[test]
fn uppercase_letters_match_with_or_without_shift() {
    assert_eq!(action_for(Context::Library, press(KeyCode::Char('G'))), Some(Action::Last));
    assert_eq!(action_for(Context::Library, shift(KeyCode::Char('G'))), Some(Action::Last));
}

#[test]
fn ctrl_c_quits_in_every_key_context_but_not_in_text() {
    let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
    for &c in KEY_CONTEXTS {
        assert_eq!(action_for(c, ctrl_c), Some(Action::Quit), "{c:?}");
    }
    assert_eq!(action_for(Context::Search, ctrl_c), None);
}

#[test]
fn an_unmapped_key_returns_none() {
    assert_eq!(action_for(Context::Update, press(KeyCode::Char('z'))), None);
}
```

- [x] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p znicz-tui --lib keymap`
Expected: FAIL (the playback and navigation entries are missing from `TABLE`).

- [x] **Step 3: Add the dispatch-only entries for these keys**

Add entries for every key `on_global_key`, `on_control_key` and the `Esc` route handle today, in every context where the handler runs today (`KEY_CONTEXTS` minus the contexts that intercept keys before the global handler, which the tests confirm). Keep the handler's `key.modifiers` checks as the guards.

- [x] **Step 4: Switch the handlers to the table**

In `on_global_key`, replace `match key.code` with `match keymap::action_for(self.context(), key)`. Each arm keeps today's body and guard. An arm whose guard fails returns `false`. The `KeyCode::Right | KeyCode::Left` arm becomes two `Action`s chosen by the table (plain, then Shift). `on_control_key` follows the Interfaces line above.

- [x] **Step 5: Run the tests to verify they pass**

Run: `cargo test -p znicz-tui --lib keymap && cargo test -p znicz-tui --test keys && cargo test -p znicz-tui --test keymap_snapshot`
Expected: PASS.

- [x] **Step 6: Commit**

```bash
git add znicz-tui/src/keymap.rs znicz-tui/src/app.rs
git commit -m "refactor(tui): dispatch playback and navigation keys from the table

Co-Authored-By: Claude Haiku 5.5 <noreply@anthropic.com>"
```

---

### Task 4: Dispatch for library, search and tree

**Files:**
- Modify: `znicz-tui/src/keymap.rs`, `znicz-tui/src/app.rs` (`on_library_key`, `on_search_key`, `on_folder_key`, `library_horizontal` callers)

**Interfaces:**
- Consumes: `action_for`, `Action::{Activate, LibrarySearch, Expand, AddToQueue, AddAllToQueue, Mark, ExtendMarkUp, ExtendMarkDown, DropMarks, AddToPlaylist, JumpToPlaying, AddFolder, RescanLibrary, SearchSubmit, SearchCancel, CompleteFolder, Confirm, Cancel}`.
- Produces: `Action::Expand` for `o` in `Context::LibraryTree`; `Action::Activate` for `Enter` in `Context::Library` and `Context::LibraryTree`.

- [x] **Step 1: Write the failing tests**

```rust
#[test]
fn library_enter_activates_and_o_expands_only_in_the_tree() {
    assert_eq!(action_for(Context::Library, press(KeyCode::Enter)), Some(Action::Activate));
    assert_eq!(action_for(Context::LibraryTree, press(KeyCode::Char('o'))), Some(Action::Expand));
    assert_eq!(action_for(Context::Library, press(KeyCode::Char('o'))), None);
}

#[test]
fn search_takes_action_letters_as_text() {
    assert_eq!(action_for(Context::Search, press(KeyCode::Char('n'))), None);
    assert_eq!(action_for(Context::Search, press(KeyCode::Char(' '))), None);
    assert_eq!(action_for(Context::Search, press(KeyCode::Enter)), Some(Action::SearchSubmit));
    assert_eq!(action_for(Context::Search, press(KeyCode::Esc)), Some(Action::SearchCancel));
}
```

Note: `Search` is a text context, so `action_for` for a typed letter returns `None` (only table entries exist for its control keys).

- [x] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p znicz-tui --lib keymap`
Expected: FAIL.

- [x] **Step 3: Add the entries** for the library keys (`/`, `Enter`, `o` in tree, `Tab`/`Shift-Tab` columns, `a`, `A`, `x`, `Shift-↑/↓`, `X`, `L`, `J`, `F`, `U`, `Esc`) and the search and folder prompt control keys (`Enter`, `Esc`, `Tab`).

- [x] **Step 4: Switch `on_library_key`, `on_search_key`, `on_folder_key` to `action_for`** with their current bodies and guards. `on_search_key` still calls `LineEdit` for every key that is not a table entry.

- [x] **Step 5: Run the tests to verify they pass**

Run: `cargo test -p znicz-tui --lib keymap && cargo test -p znicz-tui --test keys && cargo test -p znicz-tui --test library_browse && cargo test -p znicz-tui --test keymap_snapshot`
Expected: PASS.

- [x] **Step 6: Commit**

```bash
git add znicz-tui/src/keymap.rs znicz-tui/src/app.rs
git commit -m "refactor(tui): dispatch library, search and tree keys from the table

Co-Authored-By: Claude Haiku 5.5 <noreply@anthropic.com>"
```

---

### Task 5: Dispatch for queue and marking

**Files:**
- Modify: `znicz-tui/src/keymap.rs`, `znicz-tui/src/app.rs` (`on_queue_key`), `znicz-tui/src/app/marking.rs`

**Interfaces:**
- Consumes: `Action::{QueuePlayRow, QueueRemove, QueueClear, JumpToPlaying, MoveRowUp, MoveRowDown, Mark, ExtendMarkUp, ExtendMarkDown, DropMarks, AddToPlaylist}`.
- Produces: `fn on_marking_key(&mut self, key: KeyEvent) -> bool` matches `action_for(self.context(), key)` for the marking actions. Esc drops marks before it does anything else, as today.

- [x] **Step 1: Write the failing tests**

```rust
#[test]
fn queue_keys_act_on_rows() {
    assert_eq!(action_for(Context::Queue, press(KeyCode::Enter)), Some(Action::QueuePlayRow));
    assert_eq!(action_for(Context::Queue, press(KeyCode::Char('d'))), Some(Action::QueueRemove));
    assert_eq!(action_for(Context::Queue, press(KeyCode::Delete)), Some(Action::QueueRemove));
    assert_eq!(action_for(Context::Queue, press(KeyCode::Char('C'))), Some(Action::QueueClear));
    assert_eq!(action_for(Context::Queue, press(KeyCode::Char('o'))), Some(Action::JumpToPlaying));
    assert_eq!(action_for(Context::Queue, alt(KeyCode::Up)), Some(Action::MoveRowUp));
}

#[test]
fn shift_arrows_extend_marks_and_x_toggles() {
    assert_eq!(action_for(Context::Queue, shift(KeyCode::Up)), Some(Action::ExtendMarkUp));
    assert_eq!(action_for(Context::Queue, press(KeyCode::Char('x'))), Some(Action::Mark));
    assert_eq!(action_for(Context::Queue, press(KeyCode::Char('X'))), Some(Action::DropMarks));
}
```

- [x] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p znicz-tui --lib keymap`
Expected: FAIL.

- [x] **Step 3: Add the entries** for the queue and marking keys, in `Context::Queue` and `Context::Library` where the marking handler runs today.

- [x] **Step 4: Switch `on_queue_key` and `on_marking_key` to `action_for`**, keeping bodies and guards (`queue_reorder_active()` for Alt arrows stays a guard).

- [x] **Step 5: Run the tests to verify they pass**

Run: `cargo test -p znicz-tui --lib keymap && cargo test -p znicz-tui --test keys && cargo test -p znicz-tui --test library_visible_rows && cargo test -p znicz-tui --test keymap_snapshot`
Expected: PASS.

- [x] **Step 6: Commit**

```bash
git add znicz-tui/src/keymap.rs znicz-tui/src/app.rs znicz-tui/src/app/marking.rs
git commit -m "refactor(tui): dispatch queue and marking keys from the table

Co-Authored-By: Claude Haiku 5.5 <noreply@anthropic.com>"
```

---

### Task 6: Dispatch for playlists, the playlist view and the L picker

**Files:**
- Modify: `znicz-tui/src/keymap.rs`, `znicz-tui/src/app.rs` (`on_playlists_key`, `on_playlist_input_key`), `znicz-tui/src/app/playlist_view.rs`, `znicz-tui/src/app/playlist_picker.rs`

**Interfaces:**
- Consumes: `Action::{PlaylistPlay, PlaylistOpen, PlaylistNew, PlaylistRename, PlaylistCopy, PlaylistDelete, PlaylistRowPlay, PlaylistRowDelete, AddToQueue, AddToPlaylist, MoveRowUp, MoveRowDown, Mark, ExtendMarkUp, ExtendMarkDown, DropMarks, Confirm, Cancel, Close, Back}`.
- Produces: `Context::PlaylistView` and `Context::PlaylistPicker` lookups for `Enter`, `a`, `L`, `d`, `Alt-↑/↓`, `x`, `Shift-↑/↓`, `X`, `Esc`.

- [x] **Step 1: Write the failing tests**

```rust
#[test]
fn playlists_o_opens_rows_and_n_e_c_d_manage() {
    assert_eq!(action_for(Context::Playlists, press(KeyCode::Char('o'))), Some(Action::PlaylistOpen));
    assert_eq!(action_for(Context::Playlists, press(KeyCode::Char('n'))), Some(Action::PlaylistNew));
    assert_eq!(action_for(Context::Playlists, press(KeyCode::Char('e'))), Some(Action::PlaylistRename));
    assert_eq!(action_for(Context::Playlists, press(KeyCode::Char('c'))), Some(Action::PlaylistCopy));
    assert_eq!(action_for(Context::Playlists, press(KeyCode::Char('d'))), Some(Action::PlaylistDelete));
}

#[test]
fn playlist_view_enter_plays_its_row_and_d_deletes_it() {
    assert_eq!(action_for(Context::PlaylistView, press(KeyCode::Enter)), Some(Action::PlaylistRowPlay));
    assert_eq!(action_for(Context::PlaylistView, press(KeyCode::Char('d'))), Some(Action::PlaylistRowDelete));
}

#[test]
fn picker_enter_confirms_and_esc_cancels() {
    assert_eq!(action_for(Context::PlaylistPicker, press(KeyCode::Enter)), Some(Action::Confirm));
    assert_eq!(action_for(Context::PlaylistPicker, press(KeyCode::Esc)), Some(Action::Cancel));
}
```

- [x] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p znicz-tui --lib keymap`
Expected: FAIL.

- [x] **Step 3: Add the entries** for the playlists, playlist view, picker, and the Playlists-name prompt (`Context::Prompt`: `Enter` Confirm, `Esc` Cancel).

- [x] **Step 4: Switch the handlers to `action_for`**, keeping bodies and guards (the playlist view's "Esc drops marks, else back" stays a guard on `DropMarks`/`Back`).

- [x] **Step 5: Run the tests to verify they pass**

Run: `cargo test -p znicz-tui --lib keymap && cargo test -p znicz-tui --test keys && cargo test -p znicz-tui --test render && cargo test -p znicz-tui --test keymap_snapshot`
Expected: PASS.

- [x] **Step 6: Commit**

```bash
git add znicz-tui/src/keymap.rs znicz-tui/src/app.rs znicz-tui/src/app/playlist_view.rs znicz-tui/src/app/playlist_picker.rs
git commit -m "refactor(tui): dispatch playlist, playlist view and picker keys from the table

Co-Authored-By: Claude Haiku 5.5 <noreply@anthropic.com>"
```

---

### Task 7: Dispatch for radio and its prompts

**Files:**
- Modify: `znicz-tui/src/keymap.rs`, `znicz-tui/src/app.rs` (`on_radio_key`, `on_radio_input_key`)

**Interfaces:**
- Consumes: `Action::{RadioPlay, AddToQueue, RadioNew, RadioEdit, RadioCopy, RadioDelete, RadioReload, Confirm, Cancel, NextField, Close}`.
- Produces: `Context::Radio` and `Context::StationPrompt` lookups. The station form's typed keys stay `LineEdit`'s.

- [x] **Step 1: Write the failing tests**

```rust
#[test]
fn radio_n_is_a_new_station_and_r_reloads() {
    assert_eq!(action_for(Context::Radio, press(KeyCode::Char('n'))), Some(Action::RadioNew));
    assert_eq!(action_for(Context::Radio, press(KeyCode::Char('r'))), Some(Action::RadioReload));
}

#[test]
fn station_prompt_types_action_letters_as_text() {
    assert_eq!(action_for(Context::StationPrompt, press(KeyCode::Char('n'))), None);
    assert_eq!(action_for(Context::StationPrompt, press(KeyCode::Char('d'))), None);
    assert_eq!(action_for(Context::StationPrompt, press(KeyCode::Tab)), Some(Action::NextField));
    assert_eq!(action_for(Context::StationPrompt, press(KeyCode::Enter)), Some(Action::Confirm));
}
```

- [x] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p znicz-tui --lib keymap`
Expected: FAIL.

- [x] **Step 3: Add the entries** for the radio keys and the station form's control keys.

- [x] **Step 4: Switch `on_radio_key` and `on_radio_input_key` to `action_for`**, keeping bodies.

- [x] **Step 5: Run the tests to verify they pass**

Run: `cargo test -p znicz-tui --lib keymap && cargo test -p znicz-tui --test keys && cargo test -p znicz-tui --test keymap_snapshot`
Expected: PASS.

- [x] **Step 6: Commit**

```bash
git add znicz-tui/src/keymap.rs znicz-tui/src/app.rs
git commit -m "refactor(tui): dispatch radio and station prompt keys from the table

Co-Authored-By: Claude Haiku 5.5 <noreply@anthropic.com>"
```

---

### Task 8: Dispatch for devices, messages, update and help

**Files:**
- Modify: `znicz-tui/src/keymap.rs`, `znicz-tui/src/app.rs` (`on_help_key`, `on_update_key`, the Devices and Messages branches of `handle_key`), `znicz-tui/src/help_state.rs` only if the filter needs a small change

**Interfaces:**
- Consumes: `Action::{UseDevice, RescanDevices, ClearMessages, OpenMessages, Close, CloseHelp, FilterHelp, KeepFilter, ClearFilter, CheckUpdates}`.
- Produces: `Context::Devices`, `Context::Messages`, `Context::Update`, `Context::Help`, `Context::HelpFilter` lookups.

- [x] **Step 1: Write the failing tests**

```rust
#[test]
fn devices_enter_uses_and_r_rescans() {
    assert_eq!(action_for(Context::Devices, press(KeyCode::Enter)), Some(Action::UseDevice));
    assert_eq!(action_for(Context::Devices, press(KeyCode::Char('r'))), Some(Action::RescanDevices));
}

#[test]
fn help_u_checks_updates_and_slash_filters() {
    assert_eq!(action_for(Context::Help, press(KeyCode::Char('u'))), Some(Action::CheckUpdates));
    assert_eq!(action_for(Context::Help, press(KeyCode::Char('/'))), Some(Action::FilterHelp));
    assert_eq!(action_for(Context::Help, press(KeyCode::Char('?'))), Some(Action::CloseHelp));
}

#[test]
fn help_filter_keeps_typed_text() {
    assert_eq!(action_for(Context::HelpFilter, press(KeyCode::Char('u'))), None);
    assert_eq!(action_for(Context::HelpFilter, press(KeyCode::Enter)), Some(Action::KeepFilter));
    assert_eq!(action_for(Context::HelpFilter, press(KeyCode::Esc)), Some(Action::ClearFilter));
}

#[test]
fn update_only_closes() {
    assert_eq!(action_for(Context::Update, press(KeyCode::Esc)), Some(Action::Close));
    assert_eq!(action_for(Context::Update, press(KeyCode::Char('z'))), None);
}

#[test]
fn messages_c_clears() {
    assert_eq!(action_for(Context::Messages, press(KeyCode::Char('C'))), Some(Action::ClearMessages));
}
```

- [x] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p znicz-tui --lib keymap`
Expected: FAIL.

- [x] **Step 3: Add the entries** for these contexts, including the help rows `u check for updates`, `this help`, and `Esc / M close`.

- [x] **Step 4: Switch `on_help_key`, `on_update_key` and the Devices and Messages branches to `action_for`**, keeping bodies.

- [x] **Step 5: Run the tests to verify they pass**

Run: `cargo test -p znicz-tui --lib keymap && cargo test -p znicz-tui --test keys && cargo test -p znicz-tui --test render && cargo test -p znicz-tui --test keymap_snapshot`
Expected: PASS.

- [x] **Step 6: Commit**

```bash
git add znicz-tui/src/keymap.rs znicz-tui/src/app.rs
git commit -m "refactor(tui): dispatch devices, messages, update and help keys from the table

Co-Authored-By: Claude Haiku 5.5 <noreply@anthropic.com>"
```

---

### Task 9: Dispatch for Settings, its Spotify tab and the login panel

**Files:**
- Modify: `znicz-tui/src/keymap.rs`, `znicz-tui/src/app/settings_ui.rs`, `znicz-tui/src/app/settings_ui/spotify.rs`, `znicz-tui/src/app/spotify_ui.rs` (login panel)

**Interfaces:**
- Consumes: `Action::{SettingsChange, SettingsPrevious, SettingsNext, SettingsRemoveFolder, NextTab, PreviousTab, GoToTab(n), FocusTabs, LoginCopy, LoginPaste, LoginCancel, Confirm, Cancel, Close}`.
- Produces: `Context::Settings`, `SettingsTabs`, `SettingsPrompt`, `SettingsLogin` lookups.

Handler rule: `Enter` on a slider row is one action, `SettingsChange`. The handler checks whether the row is a slider and opens the value prompt instead of changing it. The table does not split the key.

- [x] **Step 1: Write the failing tests**

```rust
#[test]
fn settings_enter_changes_and_digits_go_to_a_tab() {
    assert_eq!(action_for(Context::Settings, press(KeyCode::Enter)), Some(Action::SettingsChange));
    assert_eq!(action_for(Context::Settings, press(KeyCode::Char('3'))), Some(Action::GoToTab(3)));
}

#[test]
fn login_c_copies_the_url() {
    assert_eq!(action_for(Context::SettingsLogin, press(KeyCode::Char('c'))), Some(Action::LoginCopy));
    assert_eq!(action_for(Context::SettingsLogin, press(KeyCode::Enter)), Some(Action::LoginPaste));
    assert_eq!(action_for(Context::SettingsLogin, press(KeyCode::Esc)), Some(Action::LoginCancel));
}

#[test]
fn settings_prompt_types_action_letters_as_text() {
    assert_eq!(action_for(Context::SettingsPrompt, press(KeyCode::Char('d'))), None);
    assert_eq!(action_for(Context::SettingsPrompt, press(KeyCode::Char('3'))), None);
    assert_eq!(action_for(Context::SettingsPrompt, press(KeyCode::Enter)), Some(Action::Confirm));
}
```

- [x] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p znicz-tui --lib keymap`
Expected: FAIL.

- [x] **Step 3: Add the entries** for the Settings contexts, the six `GoToTab(1..=6)` entries, `Up` as `FocusTabs` in `Settings`, and the help rows `Enter / Space change`, `Enter on a slider type a value`, `h / l choose`, and the login rows.

- [x] **Step 4: Switch `on_settings_key`, the Settings tab bar keys and the login panel keys to `action_for`**, keeping bodies. The slider branch stays in the handler.

- [x] **Step 5: Run the tests to verify they pass**

Run: `cargo test -p znicz-tui --lib keymap && cargo test -p znicz-tui --test keys && cargo test -p znicz-tui --test render && cargo test -p znicz-tui --test mouse && cargo test -p znicz-tui --test keymap_snapshot`
Expected: PASS.

- [x] **Step 6: Commit**

```bash
git add znicz-tui/src/keymap.rs znicz-tui/src/app/settings_ui.rs znicz-tui/src/app/settings_ui/spotify.rs znicz-tui/src/app/spotify_ui.rs
git commit -m "refactor(tui): dispatch Settings and login panel keys from the table

Co-Authored-By: Claude Haiku 5.5 <noreply@anthropic.com>"
```

---

### Task 10: Dispatch for Spotify mode

Replaces `spotify_mode::key_action` and its `SpotifyKey` enum with `Action` values. The transport keys keep their arithmetic in `spotify_mode.rs`, and the handler converts an `Action` into the same seconds, percent points, or command as `SpotifyKey` does today.

**Files:**
- Modify: `znicz-tui/src/keymap.rs`, `znicz-tui/src/spotify_mode.rs` (remove `SpotifyKey` and `key_action`; port its unit tests), `znicz-tui/src/app/spotify_mode.rs`, `znicz-tui/src/app/spotify_browse_ui.rs`, `znicz-tui/src/app/spotify_ui.rs`

**Interfaces:**
- Consumes: `Action::{SpotifyActivate, SpotifyOpen, SpotifyBack, SpotifySearch, SpotifyQueueAdd, SpotifyQueueToggle, SpotifyDevices, SpotifyStopRefused, LibraryOnlyRefused, SpotifyLeave, SpotifyPageDown, SpotifyPageUp, PlayPause, NextTrack, PreviousTrack, SeekBackward5, SeekForward5, SeekBackward30, SeekForward30, VolumeUp, VolumeDown, Mute, CycleRepeat, ToggleShuffle, ToggleStage, ReloadList, Confirm, Cancel}`.
- Produces: `fn spotify_action(&self, key: KeyEvent) -> Option<Action>` on `App`, which is `action_for(Context::SpotifyBrowse | SpotifyStage | SpotifyQueue | SpotifyDevices | SpotifySearch, key)` for the current Spotify context. Mapping for the transport from the old `SpotifyKey`: `Seek(±n)` becomes `SeekBackward5` / `SeekForward5` / `SeekBackward30` / `SeekForward30`, `Volume(±n)` becomes `VolumeUp` / `VolumeDown` (the step size stays in `spotify_mode.rs`).

- [x] **Step 1: Write the failing tests**

```rust
#[test]
fn spotify_browse_keys() {
    let c = Context::SpotifyBrowse;
    assert_eq!(action_for(c, press(KeyCode::Enter)), Some(Action::SpotifyActivate));
    assert_eq!(action_for(c, press(KeyCode::Char('l'))), Some(Action::SpotifyOpen));
    assert_eq!(action_for(c, press(KeyCode::Char('h'))), Some(Action::SpotifyBack));
    assert_eq!(action_for(c, press(KeyCode::Char('a'))), Some(Action::SpotifyQueueAdd));
    assert_eq!(action_for(c, press(KeyCode::Char('s'))), Some(Action::SpotifyStopRefused));
    assert_eq!(action_for(c, shift(KeyCode::Char('A'))), Some(Action::LibraryOnlyRefused));
    assert_eq!(action_for(c, press(KeyCode::Char('O'))), Some(Action::SpotifyLeave));
}

#[test]
fn spotify_transport_keys_are_the_shared_ones() {
    assert_eq!(action_for(Context::SpotifyBrowse, press(KeyCode::Char(' '))), Some(Action::PlayPause));
    assert_eq!(action_for(Context::SpotifyBrowse, press(KeyCode::Char('m'))), Some(Action::Mute));
}

#[test]
fn spotify_search_takes_text() {
    assert_eq!(action_for(Context::SpotifySearch, press(KeyCode::Char('s'))), None);
    assert_eq!(action_for(Context::SpotifySearch, press(KeyCode::Enter)), Some(Action::Confirm));
}
```

- [x] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p znicz-tui --lib keymap`
Expected: FAIL.

- [x] **Step 3: Add the entries** for the Spotify contexts (the help rows of `SPOTIFY` move here, including `s no stop in Spotify: a toast; Space pauses` and `A / L / F / U / J`).

- [x] **Step 4: Port the `key_action` unit tests** in `src/spotify_mode.rs` to `keymap.rs` tests with the same assertions, then delete `SpotifyKey` and `key_action`. Switch `app/spotify_mode.rs`, `app/spotify_browse_ui.rs` and `app/spotify_ui.rs` to `spotify_action`.

- [x] **Step 5: Run the tests to verify they pass**

Run: `cargo test -p znicz-tui --lib && cargo test -p znicz-tui --test keys && cargo test -p znicz-tui --test stage && cargo test -p znicz-tui --test keymap_snapshot`
Expected: PASS.

- [x] **Step 6: Commit**

```bash
git add znicz-tui/src/keymap.rs znicz-tui/src/spotify_mode.rs znicz-tui/src/app/spotify_mode.rs znicz-tui/src/app/spotify_browse_ui.rs znicz-tui/src/app/spotify_ui.rs
git commit -m "refactor(tui): dispatch Spotify mode keys from the table

Co-Authored-By: Claude Haiku 5.5 <noreply@anthropic.com>"
```

---

### Task 11: Clash tests, version bump, wiki, changelog, full check

**Files:**
- Modify: `znicz-tui/src/keymap.rs` (clash tests and `CLASH_ALLOW_LIST`), `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `wiki/Architecture/TUI.md`

**Interfaces:**
- Produces: `pub const CLASH_ALLOW_LIST: &[(Context, KeyCode)]` in `keymap.rs`, with a doc comment: "Today's intentional clashes. Step 4 of the TUI redesign empties this list." Each entry has a comment with today's two meanings (for example `(Context::Playlists, Char('n'))`: NextTrack in the global table, PlaylistNew in the playlists overlay).

- [x] **Step 1: Write the failing tests**

```rust
#[test]
fn no_key_has_two_actions_in_one_context() {
    // for each c in KEY_CONTEXTS and each key k bound in c, the set of actions for (c, k) has
    // one element, unless (c, k.code) is in CLASH_ALLOW_LIST. Assert with the context, key and both actions in the message.
}

#[test]
fn a_shared_key_means_its_shared_action_everywhere_it_is_bound() {
    // SHARED_KEYS: Space, s, n, p, Left, Right, +, -, m, e, z, a, /, Enter.
    // for each shared key and each context where it is bound, the action equals the shared action,
    // unless (context, code) is in CLASH_ALLOW_LIST.
}
```

Also add `shared_keys_appear_in_the_allow_list_only_when_they_clash` to check that each allow-list entry matches a real clash (a stale entry fails).

- [x] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p znicz-tui --lib keymap`
Expected: FAIL, listing each clash that is not yet allow-listed.

- [x] **Step 3: Fill `CLASH_ALLOW_LIST`** with exactly the clashes the failures list, each with a comment. Re-run until both tests pass.

- [x] **Step 4: Version and changelog**

In `/home/eugene/projects/znicz/Cargo.toml`, change `[workspace.package] version` from `0.21.0` to `0.22.0`. Run `cargo update -w`. Add a `## 0.22.0 - 2026-12-15` section above `## 0.21.0` in `CHANGELOG.md` with one bullet: "Internal: one key table drives key handling, the footer hints and the help screen. No key or screen changed."

- [x] **Step 5: Wiki**

In `wiki/Architecture/TUI.md`:
- Under "## Keys, footer, and help", add a paragraph: `keymap.rs` holds the key table (contexts, key, action, footer label, help row). Dispatch, the footer hints and the help screen all read it. A test fails when a key has two actions in one context and when a shared key means something else, except the allow-listed clashes in `CLASH_ALLOW_LIST`.
- In the "## Modules" table, add a row for `keymap.rs`, and change the `keys.rs` row to "help sections, footer hints and context titles, derived from `keymap.rs`".
- Also change the sentence "`keys.rs` holds the bindings as data" under "## Modules" to say that the table is in `keymap.rs`.

- [x] **Step 6: Full check**

Run: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`
Expected: all pass. Fix any `examples/preview.rs` break caused by the `Section.bindings` type change.

- [x] **Step 7: Commit**

```bash
git add znicz-tui/src/keymap.rs Cargo.toml Cargo.lock CHANGELOG.md wiki/Architecture/TUI.md
git commit -m "feat(tui): clash tests for the key table; bump to 0.22.0

Co-Authored-By: Claude Haiku 5.5 <noreply@anthropic.com>"
```

- [ ] **Step 8: Hand off**

Push `feat/tui-key-table` and open a PR against `main` (per `.cursor/rules/finish-with-pr.mdc`), with a body that lists the eleven tasks and ends with `🤖 Generated with [Claude Code](https://claude.com/claude-code)`.
