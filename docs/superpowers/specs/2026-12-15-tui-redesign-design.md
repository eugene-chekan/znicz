# TUI redesign: one app, one look, one set of keys

**Date:** 2026-12-15
**Status:** Draft, waiting for approval
**Crates:** `znicz-tui` (the `wiki/` and the preview example change too)
**Delivery:** four pull requests, each one released, each with its own minor version bump and wiki update

## Why

The TUI feels like separate tools stuck together. Each source of music has its
own container: the library is the main screen, playlists (`P`) and radio (`R`)
are popups, a single playlist is a list inside a popup, and Spotify (`O`) is a
mode that takes over the app. Keys disagree from screen to screen (`n` is
"next track" and "new", `e` is "repeat" and "edit", `o` means expand, jump or
open). Even "play" does three different things: `Enter` on a library track
plays it outside the queue, `Enter` on a playlist or station clears the queue
and plays, and `Enter` in Spotify plays in the album's or playlist's context.
Visually, boxes are drawn inside boxes, popups put their key hints in the
bottom border in a different way each time, the transport is three loose text
rows, and Stage uses a design of its own.

The goal: znicz feels like **one app**, where each key means the same thing
everywhere and every screen is drawn the same way.

## Goals

- One layout that holds every source of music in the same main area.
- One visual style across every screen, Stage included.
- One key set: a key means the same thing in every list where it applies.
- `Enter` means the same thing everywhere it plays something.
- Tabbed help that follows the new structure.
- The layout leaves room for Spotify as a source later.

## Non-goals

- Spotify features. Making Spotify work like the native app (more control,
  or znicz playing Spotify audio itself) is a separate project, planned after
  this one. Here, Spotify mode is only redrawn in the new frame (see
  [Spotify mode](#spotify-mode)).
- More visual styles. Only style 1 ships now. The shaded and the
  "headings and air" styles from brainstorming may come later as a setting,
  so drawing code must not hard-code style 1 everywhere (see [Style](#style)).
- Changes to the player, the library, IPC or MCP, except whatever small core
  support `Enter`'s new queue rule needs (see [Play](#play-enter)).
- A different colour palette. Colours stay the terminal's 16 named colours from
  `theme.rs`.

## Anti-goals (failure even if it works)

- A key that means one thing in one list and another thing in a similar list.
- A popup used for something that is not an interruption.
- Two places that draw the same kind of thing (a list, a title, key hints)
  differently.
- Intermediate releases that are broken to use. Every step ships usable.

## Approaches considered

| | Approach | Trade-off |
|---|---|---|
| **A (picked)** | **Step by step.** First a single key table, then the new frame, then popups become pages, then the new keys and help tabs. | Normal-sized PRs, usable between steps; between steps 2 and 4 the app looks new but keeps the old keys. Keys change once, together. |
| B | One big release from a long-lived branch. | No half-finished state, but one huge PR and painful merges against `main`. |
| C | Keys first inside today's popups, then the look. | Fixes keys soonest, but `P`/`R`/`S` must survive until the sidebar exists, so some keys are learned twice, and the old layout gets polished just before it goes. |

The user picked A.

## The layout (decided)

Two shapes, chosen by window width.

### Wide window

```
╭─ znicz ──────────┬─ Library › Miles Davis ─────────────────┬─ Now playing ─────────────────╮
│                  │ ▾ Kind of Blue (1959)                   │         ▄▄▄▄▄▄▄▄▄▄▄▄          │
│ Library   2 341  │     1. So What                ▶   9:22  │        █▓▒░ KIND OF ░▒▓█      │
│ Playlists     7  │     2. Freddie Freeloader         9:46  │        █▓▒░  BLUE   ░▒▓█      │
│ Radio         3  │     3. Blue in Green              5:37  │         ▀▀▀▀▀▀▀▀▀▀▀▀          │
│ ───────────────  │     4. All Blues                 11:33  │ So What                       │
│ Devices          │ ▸ Sketches of Spain (1960)              │ Miles Davis · Kind of Blue    │
│ Messages      2  │ ▸ E.S.P. (1965)                         │ ━━━━━━━╾──────────  3:12/9:22 │
│ Settings         │                                         │ ◢ ████▁▁ 70%  repeat all  ⤮   │
│                  │                                         │ FLAC 24/96 → 96k ● bit perfect│
│                  │                                         ├─ Queue · 4 · 35:28 ───────────┤
│                  │                                         │ ▶ So What                9:22 │
│                  │                                         │   Freddie Freeloader     9:46 │
│                  │                                         │                ● added 4 tracks│
╰─ Enter play · a add · l open · / search · Tab pane ────────┴─────────────────────── ? keys ─╯
```

- **Sidebar** (left): the sources (Library, Playlists, Radio, Spotify), a
  divider, then Devices, Messages and Settings. The open entry is highlighted.
  **Spotify is always listed** (my call, so the `1`–`7` numbers never shift):
  without a login it is dim, and opening it opens Settings on the Spotify
  section instead of a page (D7).
- **Counts** are dim on the right, only where they are already known without
  extra work per frame: the library's track count from the library status,
  the number of playlists and stations from their loaded lists, and the
  number of messages since Messages was last opened. A count that is not
  cheap is left out (builder's call).
- **Main area** (middle): whatever the sidebar entry opens. The frame's top
  edge above it carries a breadcrumb title (`Library › Miles Davis`,
  `Playlists › evening`).
- **Player panel** (right): the cover, title, artist · album, the seek bar
  with times, volume with repeat and shuffle, and the signal path. Under a
  divider titled `Queue · N · total`, the **whole queue** (the playing row
  marked `▶`), scrollable. New messages show briefly in the panel's
  bottom-right corner.
- **Bottom edge** of the frame: the key hints for the focused area on the left,
  `? keys` on the right (and the `N available` update note as today).
- There is no separate transport bar and no queue drawer in this shape.

### Narrow window

```
╭─ znicz ──────────┬─ Library › Miles Davis ────────────────────────────╮
│ Library   2 341  │ ▾ Kind of Blue (1959)                              │
│ …                │ …                                                  │
├──────────────────┴────────────────────────────────────────────────────┤
│ ▶ So What  Miles Davis   ━━━━━╾─────── 3:12 / 9:22  ◢ ████▁▁ 70%  …    │
│   FLAC 24-bit 96 kHz stereo → 96 kHz stereo  ● bit perfect  ● added 4 │
╰─ Enter play · a add · l open · / search · ] queue ─────────── ? keys ─╯
```

- The player panel folds into a **two-row now-playing bar** above the bottom
  edge: row 1 is title, artist, seek, volume and toggles; row 2 is the signal
  path with the latest message right-aligned.
- `]` slides the queue in from the right over the main area, as the drawer
  does today (overlay or full-width sheet by width, as `layout::drawer`
  decides now).
- Below the existing `COMPACT_HEIGHT` the bar drops to one row (the signal
  path goes, the message shares row 1's right end), as the transport does now.

**Breakpoint (builder's call on the exact number):** the wide shape needs the
main area to stay at least `MIN_COLUMNS_STRIP` wide for the three-column
library, so it applies when `width ≥ sidebar + MIN_COLUMNS_STRIP + borders +
panel`, about 120 columns with a ~19-column sidebar and a ~40-column panel.

**Very narrow windows (my call):** below about 70 columns the sidebar hides.
`1`–`7` still switch entries, and moving focus to the sidebar (`Shift-Tab`
from the main area) shows it as an overlay over the main area's left edge until
focus leaves it.

**Resizing keeps focus where it can (my call):**

- Wide → narrow with the queue focused: the queue drawer opens, keeping focus.
- Narrow → wide with the drawer open: the drawer is gone (the queue is in the
  panel) and focus stays on the queue.
- Falling below the sidebar width with the sidebar focused: the sidebar shows
  as the overlay, keeping focus.

### Stage

`v` (or `i`) hides the sidebar and the main area: the player panel fills the
frame, with the large cover and the Stage's current content (`StageModel`:
title block, seek, volume, toggles, the signal table) drawn in the same style
as the panel. It is the same panel made bigger, not a separate design. With
the queue open on Stage (`]`), the queue shows in the right part of the frame
as in the wide shape. `v`, `i` or `Esc` go back, as today.

## Style (decided: style 1)

- **One rounded frame** (`╭╮╰╯`) around the whole screen. Areas are separated
  by thin dividers (`│`, `─`) with proper junctions (`┬ ┴ ├ ┤`). No box is
  drawn inside another box.
- **Titles live in the dividers:** `─ Library › Miles Davis ─`,
  `─ Now playing ─`, `─ Queue · 4 · 35:28 ─`. The title of the focused area is
  in the accent style (`theme::title`); others are dim headers.
- **Key hints live in the frame's bottom edge**, always in the same place,
  for whatever has focus. `? keys` is right-aligned there. Hints are still
  clickable.
- **Selection:** the solid accent bar (`theme::selected`) in the focused list,
  the grey bar (`theme::selected_idle`) elsewhere, as today. The sidebar's open
  entry uses the idle bar when the sidebar is not focused.
- **Popups** (help, prompts, confirmations, the `L` playlist picker, the update
  notice): one look — a small centred rounded box with
  its title in the top edge and its own hints in its bottom edge, drawn the
  same way by one shared function. While a popup is open, the frame's bottom
  edge shows the popup's hints too (the single source; see [Keys](#the-key-table)).
- **Colours:** unchanged; every colour and style still comes from `theme.rs`.
- **Room for more styles:** borders, junctions, title and hint placement, and
  the selection treatment are produced by one style module (for example a
  `Style`/`Chrome` value with the box set and the drawing helpers) that every
  view goes through. Adding the shaded or headings style later should mean a
  new value there plus a `[tui] style` setting, not edits in each view. No
  setting is added now.

## Pages instead of popups

Every sidebar entry opens a **page** in the main area. Pages are lists drawn
the same way and driven by the same keys.

| Entry | Page |
|---|---|
| Library | Today's library (columns, tree, or single-column paging by `library_layout` and width), search included |
| Playlists | The saved playlists. `l` opens one: its rows replace the list, the breadcrumb reads `Playlists › name`, `h`/`Esc` goes back |
| Radio | The stations. The station form (name, URL, art) stays a popup prompt |
| Spotify | Today's Spotify browser (see below); without a login, `4`, `Enter` or a click opens Settings on the Spotify section (no page of its own, D7) |
| Devices | The output devices; `Enter` uses one. The open stream (`open: 96 kHz stereo f32`) shows in the page title |
| Messages | The message history; `C` clears it |
| Settings | The settings rows. The six sections (Display, Audio, Playback, Library, General, Spotify) show as **sub-entries under Settings in the sidebar** while Settings is open (my call, replacing the tab bar so that `Tab` and `1`–`7` keep their shared meaning). `7` opens Settings on the section last used. With the sidebar focused, `j`/`k` move through the sub-entries like any sidebar entry, and the section shows at once; `Tab` (or `l`/`Enter`) moves focus into its rows. The sub-entries are not numbered. The explanation strip stays at the page's bottom. The login panel stays a popup |

- The **library is the default page** at start.
- Opening a page keeps the other pages' cursor and scroll for the session
  (my call), so going Library → Radio → Library returns to the same row.
- Popups remain only for **interruptions**: help, typed prompts (search,
  folder, playlist name, station form, settings values), confirmations, the
  `L` picker, the update notice and the Spotify login panel. Spotify's devices
  are the Devices page in Spotify mode (D16).
- `X` close buttons on pages go away (pages are not closed, you switch away).
  Popups keep their `X`.

## Play (`Enter`)

**Decided:** `Enter` **replaces the queue and plays.**

The rule: `Enter` on a row replaces the queue with **the list the row belongs
to**, starting at that row, and plays.

| Row | Queue becomes | Starts at |
|---|---|---|
| A track under an album (tree, track column, paging) | That album's tracks | That track |
| A track in a flat list (search hits, all tracks) | The listed tracks | That track |
| An album | The album | Its first track |
| An artist (my call) | The artist's albums in browse order (year, then name) | The first track |
| A playlist | The playlist (as today) | Its first row |
| A row of an open playlist | That playlist (as today) | That row |
| A station | The station (as today) | — |
| A queue row | Unchanged | That row (`QueuePlayIndex`, as today) |
| A Spotify row | Spotify's context, as today | — |

- Search results: `Enter` plays (by the rule above); `l` does what `Enter`
  does today on an artist or album, landing in browse at it.
- `Enter` on the track that is already playing follows the same rule: the
  queue is replaced and the track starts again from the beginning.
- Queue size is not capped: playing an artist with a thousand tracks queues a
  thousand tracks. The queue already draws only its visible rows.
- Not a play action: `Enter` on a device uses it; in Settings it changes the
  row; in Messages it does nothing.
- The core has `QueueClear`, `QueueAdd` and `QueuePlayIndex`; the playlist path
  (`apply_to_player`) already replaces and plays. If a replace is not atomic
  enough (a flash of an empty queue, two session writes), the builder may add
  a `QueueReplace { items, start }` command to core, its IPC and MCP parity
  being in scope only as far as the TUI needs it.
- The toast says what started: `playing Kind of Blue`, `playing evening`.

## The key set

A key means one thing wherever it applies. Playback keys never mean anything
else. Text prompts take every key as text, as today.

| What | Keys |
|---|---|
| Move in a list | `j`/`k`, `↓`/`↑`, `g`/`G`, `Ctrl-d`/`Ctrl-u`, PgDn/PgUp, the wheel |
| Open / back | `l` open (drill in, expand a tree node, open a playlist, land from search); `h` back (collapse, parent, up one level); `Esc` back, after it first drops marks or closes a prompt |
| Switch area | `Tab` / `Shift-Tab`: sidebar → main → queue (wide), or sidebar → main (narrow; the queue joins the cycle while its drawer is open). In the three-column library, `h`/`l` still move between columns |
| Go to a sidebar entry | `1` Library, `2` Playlists, `3` Radio, `4` Spotify, `5` Devices, `6` Messages, `7` Settings, fixed |
| Play | `Enter` (see [Play](#play-enter)) |
| Add to the queue | `a` the marks or the row; `A` everything listed |
| Add to a playlist | `L` |
| Mark | `x` toggle, `Shift-↑`/`Shift-↓` mark while moving, `X` drop all marks |
| Search / filter the current page | `/` |
| Jump to the playing track | `J` (library, queue, an open playlist) |
| Reload the current page | `Ctrl-r` (library rescan, device rescan, re-read stations, Spotify list reload) |
| Create / rename / copy / delete | `N` / `R` / `c` / `d` (playlists, stations, an open playlist's rows, queue rows for `d`) |
| Move a row | `Alt-↑` / `Alt-↓` (queue, open playlist) |
| Clear a whole list | `C` (queue, messages) |
| Queue | `]`: narrow — open/close the drawer; wide — move focus to the queue and back |
| Stage | `v` / `i` |
| Help | `?` |
| Pan long titles | `Alt-←` / `Alt-→` |
| Quit | `q` |
| Playback | `Space` play/pause, `s` stop, `n`/`p` next/previous, `←`/`→` seek 5 s, `Shift-←`/`Shift-→` 30 s, `+`/`-` volume, `m` mute, `e` repeat, `z` shuffle |

**Retired:** `P`, `R` (as radio), `M`, `S`, `,` (popups became pages);
`n` as "new" and `e` as "edit" (now `N`, `R`); `o` (expand / jump / open:
now `l` and `J`); `Space` as tree expand (always play/pause); `r` and `U`
(now `Ctrl-r`); `1`–`6` as settings tabs.

**Kept as page-specific extras** (listed in that page's help tab): `F` add a
music folder (library), `c`/`Enter`/`Esc` in the Spotify login panel, `u` in
help (check for updates).

**Spotify mode:** its browser follows the shared keys (`Enter` play, `l` open,
`h`/`Esc` back, `/` search, `a` add to Spotify's queue, `Ctrl-r` reload,
`]` Spotify's queue, playback keys drive Spotify). `,` for Spotify's devices
becomes the Devices sidebar entry showing Spotify Connect devices while the
mode is on. `O` stays as the way in and out.

### The key table

Today what a key does lives in `app.rs` and `app/*`, while hints and help live
separately in `keys.rs`. Step 1 makes **one table** the single source: for
each context, the key, its action, its short hint and its help text. The key
handling, the bottom-edge hints and the help screen all read it. A test fails
when a key is bound to two different actions in the same context, and when a
shared key (playback, `Enter`, `a`, `/`, …) means something else in some
context. Contexts are today's `keys::Context` values, adjusted as pages
replace popups.

**How the table is used (my call):** each entry maps a key in a context to an
`Action` value. Key handling looks the key up and then matches on the
`Action`, so handlers stop matching on raw `KeyCode`s. Step 1 moves **all**
dispatch onto the table, context by context, keeping today's keys exactly;
behaviour tests (`tests/keys.rs`) must pass unchanged. The table holds one
key set at a time, with no legacy flags: step 4 edits the entries to the new
keys. Step 1 is therefore the largest refactor of the four; the builder may
split its plan into several reviewable commits, but it ships as one PR.

## Help (`?`)

- A popup with **tabs** across its top: **Everywhere** first (moving, open and
  back, switching areas, play, add, mark, search, playback, `?`, `q`), then
  one tab per area with only its extras: Library, Queue, Playlists, Radio,
  Spotify, Devices, Messages, Settings and Stage.
- `?` opens on the tab of the area it was pressed in.
- Tabs switch with `Tab`/`Shift-Tab`, `h`/`l`, or a click on the tab.
  `j`/`k`, `Ctrl-d`/`Ctrl-u`, `g`/`G` and the wheel scroll.
- `/` filters **across all tabs**: the list shows every match, each with its
  tab name dim on the right. Each binding lives in exactly one tab (shared
  keys only in Everywhere, extras only in their area), so a match is listed
  once. `Enter` keeps the filter, `Esc` clears it, a
  second `Esc`, `?` or `q` closes help (as today).
- Generated from the key table, so it cannot drift from the real keys.

## Spotify mode

Not redesigned now. While the mode is on:

- Entering the mode (`O`, or `4` / a click on the Spotify entry) opens the
  Spotify entry in the sidebar; leaving it (`O` again, or choosing another
  entry) returns the highlight to the page that was open before.
- The main area is today's Spotify browser; the player panel shows what
  Spotify plays and Spotify's queue (read-only, as today); the bar does the
  same in the narrow shape.
- Keys follow the shared set as listed above.

## Mouse

- A click on a sidebar entry opens it. A click on a row selects it (never
  plays), as today. A click on a tab (help, and Settings sections in the
  sidebar) shows it. Hints in the bottom edge stay clickable.
- A click in the player panel's queue selects that row and focuses the queue.
- Clicking the main area's right edge to open the drawer applies only in the
  narrow shape.

## Delivery: four steps

Each step is one PR on its own branch, with a minor version bump in
`[workspace.package] version` and the `wiki/` updated in the same change
(`wiki/Architecture/TUI.md` above all; `README.md` where keys are listed).

1. **The key table.** No visible change. One table drives dispatch, the
   footer hints and help. The clash tests are in place, with today's keys
   (allow-listed where today's keys clash on purpose, to be removed in step 4).
2. **The new frame.** Sidebar, player panel, the narrow bar, Stage as the
   enlarged panel, style 1, the style module. The main area still shows only
   the Library, and the sidebar highlights Library. Today's popups still open
   with today's keys, drawn with the shared popup look inside the main area.
   The sidebar is a **launcher** in this step: clicking an entry opens its
   popup (Spotify toggles the mode), and it never takes keyboard focus. `Tab`,
   `]` and the digits keep today's meanings; in the wide shape `]` moves focus
   between the library and the panel's queue (the drawer's job today).
3. **Popups become pages.** Playlists, the playlist view, Radio, Devices,
   Messages and Settings move into the main area; Settings sections move into
   the sidebar, and the sidebar highlights the open page. Keys are still
   today's: `P`/`R`/`M`/`S`/`,` open their pages, `Esc` on a page returns to
   the Library (as closing the popup did), and a sidebar click opens a page.
   Keyboard focus on the sidebar and the `Tab` cycle arrive in step 4.
4. **The new keys.** The shared key set, `Enter`'s queue rule, retiring the
   old keys, tabbed help, and the clash-test allow-list emptied.

## Constraints

- **Cover images.** Kitty and Sixel images are drawn outside ratatui's cell
  diff. Today only Stage draws a cover, with `stage_frozen` and
  `needs_full_redraw` handling popups and the drawer over it. The player panel
  shows a cover in Browse too, so the same freeze and repaint rules must cover
  the panel: a popup over the panel freezes its cover as Stage does now, and
  the cover is repainted when the popup closes. With `show_cover = false` the
  panel has no image area and the text moves up. The narrow shape has no
  cover, as today's Browse. `cover_size` keeps applying to Stage only; the
  panel's cover is sized to the panel's width (builder's call on the exact
  height).
- **Small terminals.** The narrow shape must still work at the current
  minimum the TUI supports (the preview's 48×14 case): sidebar hidden, a
  one-row bar.
- **Immediate mode.** Lists keep building rows only for what is on screen
  (`views::window::visible_window`); the sidebar and panel must not add
  per-frame work proportional to the library or queue size.
- **Tests.** `tests/render.rs`, `tests/keys.rs`, `tests/mouse.rs` and
  `tests/stage.rs` change with each step. `examples/preview.rs` gains the new
  pages and both shapes, and is the quick visual check.
- **Mouse hit-testing** (`hit.rs`, `footer_hits.rs`) follows the new geometry.
- **Config:** no new `[tui]` keys. `library_layout`, `show_cover`,
  `cover_size`, `cover_protocol`, `marquee` and `icons` keep their meaning.

## Left to the builder

- The exact breakpoint widths, the sidebar and panel widths, and how the panel
  splits its height between the now-playing block and the queue.
- How the style module is shaped, as long as views do not draw borders,
  titles, hints or selection themselves.
- Whether `Enter`'s replace needs a new core command.
- The order of work inside each step.

## Calls made in brainstorming (for the user to check)

- Settings sections as sidebar sub-entries instead of a tab bar.
- Pages keep their cursor for the session.
- `Enter` on an artist plays all of the artist's albums.
- `]` in the wide shape moves focus to the queue (there is no drawer to open).
- Below about 70 columns the sidebar hides and shows as an overlay when focused.
- The Spotify entry is always in the sidebar (dim without a login), so `1`–`7`
  never shift; choosing another entry leaves the mode.
- Steps 2 and 3 keep today's keys; the sidebar is mouse-only until step 4.
- Step 1 moves all key handling onto the table in one PR, with no legacy flags.
- `Enter` on the playing track restarts it; queue size is not capped.
