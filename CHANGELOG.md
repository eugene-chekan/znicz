# Changelog

## 0.26.1 - 2026-12-21

- Soloist's log (`soloist.log`) and its data folder, which holds the Spotify
  login once paired, are now readable only by you. A log or folder left open
  by 0.26.0 is tightened the next time Soloist starts.
- The wiki notes that Soloist takes its API key only on its command line, so
  other user accounts on the same computer can see it while Soloist runs.

## 0.26.0 - 2026-12-21

Spotify is now a connection through **Spotify Soloist**, Spotify's own headless
Spotify Connect player, in place of the Web API integration.

- The player runs Soloist as a child process. This computer shows up as a device
  (default name `Znicz`) in every Spotify app; pick it there, and Spotify plays
  through Znicz's machine.
- Znicz downloads Soloist on demand from Spotify (Linux x86_64, arm64 and arm32,
  Apple Silicon Macs, Windows x86_64). Builds stop working after 90 days;
  installing again fetches the latest one.
- You set your own Soloist API key (`spak_…`) from your Spotify developer
  account. It is kept in an owner-only file, never in `config.toml`. Pairing
  needs Premium.
- Now Playing (the bar, the wide panel and Stage) shows the Spotify track,
  cover, position and volume while Spotify is in front. Then `Space`, `n` / `p`,
  the seek arrows, `+` / `-` and `m` act on Spotify; every other key keeps its
  meaning.
- Settings → Spotify has four rows: Soloist (install or update), API key (typed
  as dots), Device name and Status (pair, or pair again after a question).
- `znicz spotify` is `status`, `install`, `key` (from stdin, `--clear` to
  remove) and `pair`.
- MCP keeps `spotify_status` and the `znicz://spotify/now-playing` resource.
  Every other Spotify tool is gone.
- The pause rule stays: Spotify starting pauses Znicz, and Znicz starting pauses
  Spotify.
- Removed: the Spotify login, browse and search, Spotify mode (`O`), the Spotify
  sidebar entry, the Connect devices page and the Spotify queue. The digits are
  now `1` Library, `2` Playlists, `3` Radio, `4` Devices, `5` Messages and `6`
  Settings.
- The old `[spotify]` keys (`client_id`, `redirect_port`, `device`,
  `open_browser`) are ignored with a warning, and `spotify_token.json` is no
  longer read. The new keys are `device_name` and `soloist_path`.

## 0.25.0 - 2026-12-17

- The digits open the sidebar's entries from any area: `1` Library, `2` Playlists,
  `3` Radio, `4` Spotify, `5` Devices, `6` Messages and `7` Settings. `7` opens
  Settings on the section you used last. A digit for the page already shown keeps
  it open.
- The sidebar takes keyboard focus. `Shift-Tab` moves to it, `j` and `k` move
  through its entries and show each page as the cursor lands, and `Enter`, `l` or
  `Esc` return to the main area. `Tab` and `Shift-Tab` cycle the sidebar, the main
  area and the queue.
- Below 70 columns, a focused sidebar slides over the page. A click outside the
  sidebar moves focus off it. A page chosen from the sidebar, by a digit, by `Esc`
  or by a click, closes a full-width queue drawer, so focus never lands on a page
  you cannot see.
- Only the area with focus draws its selection bar and accent title, so a page is
  plain while the queue or the sidebar has focus.
- `Enter` on a row replaces the queue with the list the row belongs to, and plays
  from that row. A track plays its album or playlist from that track, an album
  plays from its first track, and an artist plays all of its albums in browse
  order. The toast names what started. `Enter` on the playing track starts it again.
- `l` opens a playlist's rows, a tree node or a search hit, and `h` goes back.
  `J` jumps to the playing track. `N` creates a playlist or a station, and `R`
  renames or edits it. `Ctrl-r` reloads the list in front: the library rescans,
  devices rescan, stations and playlists are read again, and Spotify's list reloads.
- `n` is next track and `e` is repeat, on every page.
- `/` filters the rows of Playlists, an open playlist, Radio, Devices, Messages and
  Settings. `Enter` keeps the filter and `Esc` clears it, and a click keeps it too.
  The prompt shows on an empty page. While a filter is kept, marks, `d`, `a` and `A`
  act only on the rows shown, and a renamed or copied playlist stays selected.
- In an open playlist, `A` adds every row to the queue.
- `Tab` no longer cycles the library's columns. `h` and `l` move between them.
- `]` opens the queue on every page, as the drawer or as the panel's queue. Its
  marks (`x`, `X`, Shift-↑/↓) and `L` work from every page too. A click on the
  drawer, its blank rows included, no longer selects the page row under it.
- Settings: `Space` plays or pauses, and the arrows seek (5 s, or 30 s with
  `Shift`). Values change with `h`, `l` and `Enter`. A pending Spotify question is
  answered with `Enter` or `Esc`.
- Settings' six sections are listed under Settings in the sidebar. The tab bar is
  gone, and `Up` on the first row does nothing.
- Help opens on the tab of the area you are in. Its tabs are Everywhere and one for
  each area, and each key is listed once. `Tab`, `Shift-Tab`, `h` and `l` switch
  tabs, and `/` searches every tab.
- Spotify mode refuses `s` with "Spotify has no stop: Space pauses". Its devices are
  a page on `5`, which keeps the mode, and `Ctrl-r` there reloads the device list.
  `4` or `Esc` on that page returns to the browser, and the playback keys (Space,
  `n`, seek, volume) drive Spotify there too. `O` leaves the mode and returns to the
  page you had open before it. Without a login, `4`, `Enter` or a click on Spotify
  opens Settings on its section.
- Retired keys, and what replaces them:
  - `P` is now `2` (Playlists), and `R` is now `3` (Radio). `R` renames or edits.
  - `M` is now `6`. `Esc` closes Messages.
  - `S` is now `7`.
  - `,` is now `5` (Devices).
  - `o` is now `l` to open, and `J` to jump to the playing track.
  - `Space` no longer expands a tree node. Use `l` to expand and `h` to collapse.
  - `r` is now `Ctrl-r` (reload), and `U` is now `Ctrl-r` (rescan the library).
  - `n` no longer creates and `e` no longer edits. Use `N` and `R`.
  - `1`–`6` no longer switch Settings sections. They, and `7`, open pages, and the
    sections are in the sidebar.

## 0.24.0 - 2026-12-16

- Playlists, the open playlist, Radio, Devices, Messages and Settings open in
  the main area as pages, not popups. The breadcrumb names the place
  (`Playlists › evening`, `Settings › Audio`), and Devices names the open stream.
- Settings' six sections are listed under Settings in the sidebar, and a click
  on one shows it. The tab bar is gone. `1`–`6` and `Tab` still switch sections.
- The sidebar highlights the page you are on. In Spotify mode it highlights
  Spotify, and leaving the mode returns the highlight.
- Prompts, confirmations, Help, the playlist picker, Update, Spotify's device
  list and the default output chooser are still popups. The station form and
  the playlist name prompt are drawn over their page.
- `Esc` on a page returns to the Library, after first closing a prompt. Opening
  a page moves focus to the main area.
- On a page the queue is left as it was behind the popups: `]`, Tab and BackTab
  do nothing there, and opening a page closes the narrow queue drawer, which does
  not come back on Esc. The queue is reached from the Library for now. Keys
  otherwise unchanged.
- Opening a page from Stage shows the page in Browse, and so does its own key
  (`P`, `R`, `M` or `S`) while Stage covers it. Pressing `P`, `R`, `M` or `S` in
  Spotify mode leaves Spotify mode and shows the page.
- A page open under Stage or Spotify mode stays open but hidden: its keys and
  clicks do nothing, and it comes back when Stage closes or Spotify mode is left.
- A sidebar click on Spotify keeps the open page, and leaving the mode returns to
  it. Any other sidebar entry leaves Spotify mode. Clicking the open page keeps
  it open.
- Settings shows the config file's path at the right of its title, its
  explanation strip is two rows when the window is tall enough, and the Spotify
  login's paste prompt keeps the popup's bottom row.
- The default output chooser (Settings › Audio) is a popup over Settings, and
  returns to it.
- Opening Settings from Stage shows it in Browse, so changing cover settings no
  longer previews live on Stage. The Stage cover takes them when you go back.

## 0.23.0 - 2026-12-16

- New frame. The screen has a sidebar on the left, from 70 columns wide, that
  opens Library, Playlists, Radio, Spotify, Devices, Messages and Settings with
  the mouse, with counts beside the entries it has. The sidebar takes no keys;
  the keys for each place are the same as before.
- At 120 columns and wider, the now-playing panel sits on the right: the cover
  (when covers are on), the title, artist and album, the seek bar, volume and
  toggles, the signal path, and under them the whole queue. `]` focuses the
  panel's queue. `Tab` keeps its old meaning, so it still cycles library
  columns and does not move into the panel; `]` is the way there.
- Narrower windows keep the library and the queue drawer (`]`), and the
  now-playing bar at the bottom takes two rows: the transport, then the signal
  path with the latest message. Below 20 rows it is one row. The bar has no
  cover.
- Stage is the player panel enlarged to the whole frame. In the wide shape `]`
  opens the queue as a column on its right, beside Stage.
- Popups share one look: a rounded box inside the main area, with the title on
  its top edge, `X` at the top right and the hints below. The sidebar and the
  bar stay visible in Browse while a popup is open. At 80 columns the popups use the main
  area, and the Settings tab bar fits it.
- Spotify mode uses the same frame, with Spotify's queue in the panel or drawer.
  The queue is still read-only there.
- No key changes.

## 0.22.0 - 2026-12-16

- Internal: the keys come from one table, which drives key handling, the
  footer hints and the help screen. No new keys; the hints and the help are
  unchanged.
- Modified keys match exactly. The rule: a key pressed with Alt, or with Shift
  on a key that is not a letter, now acts only where that exact combination is
  bound; elsewhere it does nothing. Shift with a letter still types the capital
  letter, as before. Ctrl keys are unchanged except as listed below.
  - The combinations that still act: Shift-←/→ seek 30s; Alt-←/→ scroll a long
    title; Alt-↑/↓ move a queue or playlist row; Shift-↑/↓ extend the marking;
    Shift-Tab goes back (a column, a form field, a Settings tab). In Settings,
    Shift and Alt with ←/→ change a value or switch tabs like the plain arrows,
    and a pending confirmation (folder removal, a Spotify question) still
    accepts Enter with any modifier.
  - Examples of what stopped: Alt-, no longer opens Devices, Alt-- no longer
    lowers the volume, Alt-1..6 no longer switch Settings tabs, Alt-Enter and
    Alt-Esc no longer confirm or close anything, Shift/Alt-↑/↓ no longer scroll
    Help or move in the L picker, Ctrl-Enter and Ctrl-Esc no longer submit or
    cancel the library search.
  - Help: Ctrl-Alt-d and Ctrl-Alt-u no longer page. In the help filter,
    Ctrl-Enter does nothing.
  - Spotify mode: Shift-←/→ still seek 30s.
- Keys no longer act on a list hidden behind a popup. With the queue focused
  and the Radio or Playlists popup open, C, o and Del do not touch the hidden
  queue. With library focus (the default) and the Playlists popup, a playlist's
  rows, or the Radio popup open, plain `/`, `A`, `F` and `U` (and `o` in tree
  layout behind Radio) do nothing; they used to act on the library behind the
  popup. In the Spotify device list, Ctrl-d and Ctrl-u do not page the library
  behind it.

## 0.21.0 - 2026-11-30

- Playlist view: `o` on a saved playlist in the `P` overlay opens its rows.
  `d` (or Del) deletes the row, `Alt-↑` / `Alt-↓` moves it, Enter replaces the
  queue and plays from it, `a` queues it without playing, and Esc goes back to
  the list. A row whose file is missing stays in the playlist and shows as
  `missing`; Enter and `a` skip it.
- `L` adds the selection to a saved playlist, from the library, the queue or
  the playlist view. The picker lists the saved playlists and `+ New playlist…`,
  which asks for a name and creates the file with the selection.
- Marking: `x` marks a row (an album or artist row marks its tracks), Shift-↑ /
  Shift-↓ mark while moving, `X` drops every mark, and Esc drops the marks
  before it does anything else. `a`, `L` and `d` act on the marked rows: in the
  library, `a` and `L` use the order they were marked; in the queue and the
  playlist view, list order. `d` on marked queue rows is one queue change.
- `znicz playlist add NAME PATH_OR_URL… [--create]` appends files or http(s)
  URLs. Every path is checked first: a path that is not an existing file, or a
  URL that is not http(s), stops the command before anything is written.
  `--create` makes a playlist that does not exist yet.
- MCP: `add_to_playlist` appends file paths and stream URLs to a saved playlist
  (`create: true` makes a new one), with the same path checks. `playlist_tracks`
  lists a playlist's rows with their location, title and whether each is missing.
- Saved playlists are rewritten without losing rows. Edits keep comments,
  `#EXTINF` lines, relative paths, missing rows, CRLF line endings, the BOM and
  the final newline, and the file is replaced atomically (symlinks and
  permissions are kept). Deleting or moving a row leaves the comments above it
  in place. The playlist view reloads instead of editing when the file was
  changed elsewhere (the CLI, MCP, a text editor) since it was read.
- Marking and `L` act on Znicz's own library and queue; they do nothing in
  Spotify mode.

## 0.20.0 - 2026-11-27

- Spotify control through the Web API. You bring your own Spotify developer
  app and its client ID (Development Mode is enough). Playback control needs
  Spotify Premium. Browsing and search work without it.
- `znicz spotify login`, `logout` and `status`. Login over SSH works by pasting
  the address you were sent to, or by forwarding the port with `ssh -L`.
- Settings → Spotify (tab 6) sets the client ID, the redirect port, when a
  browser opens and the playback device, and has a login panel.
- Spotify mode on `O`: browse playlists, liked songs and albums, search, play
  in context, use the transport keys, queue tracks, and pick a Spotify Connect
  device with `,`. `O` again returns.
- The Stage and the transport show what Spotify plays, with its cover and the
  signal rows (source, device, Spotify Connect path).
- Znicz and Spotify pause each other. Starting Spotify pauses Znicz, and
  starting a local track in Znicz pauses Spotify.
- MCP: `spotify_*` tools, a `znicz://spotify/now-playing` resource and a bundled
  skill.
- Spotify's 2026 Development Mode limits apply. Tracks of a playlist are listed
  only for playlists you own or collaborate on, artist top tracks are not
  available, and search returns at most 10 results per type.
- Settings keeps the comments in `config.toml` when it saves.

## 0.19.0 - 2026-11-22

- Crossfade: when one track follows another on its own, the two overlap for
  the set time with an equal-power curve (`[audio.fade] crossfade_ms`,
  Settings → Playback; off by default, up to 12 s). Repeat-one crossfades
  into itself. Radio, a change of sample rate or channels, a current track of
  unknown length, or a next track shorter than twice the crossfade join as
  before. Manual changes keep their fades.
- Gapless playback also loops a repeat-one track without reopening the stream.
- Settings → Playback rows are sliders: `h` / `l` step (50 ms for fades,
  0.5 s for crossfade). Enter or Space types an exact value (`150`, `0.2s`,
  `3.5`).

## 0.18.0 - 2026-11-18

- Fades: play and resume fade in; pause, stop, Next/Previous, choosing a new
  track, removing the playing row and switching the output device fade out
  first. Times are set in `[audio.fade]` (milliseconds, 0 = off) and in
  Settings → Playback, where a change applies at once. Defaults: in 150 ms,
  pause 150 ms, stop 300 ms, track change 150 ms, mute 500 ms. Automatic track
  changes and gapless joins do not fade. Steady playback stays bit-perfect.
- Settings has tabs: Display, Audio, Playback, Library, General. `Tab` /
  `Shift-Tab` or `1`–`5` switch tabs; `↑` on the first row moves to the tab
  bar, where `←` / `→` switch.

## 0.17.1 - 2026-11-15

- Radio covers are found for titles with a bracketed note after the song name,
  such as a composer (`Lover Man (Ramirez)`), `(Live)` or `[2011 Remaster]`:
  the artist / title search tries again without it.

## 0.17.0 - 2026-11-14

- Gapless playback: consecutive local tracks with the same sample rate and
  channel count play into the same output stream, with no silence or click
  between them. The title, cover and seek bar switch when the next track is
  heard. A format change, radio and repeat-one keep the old stop-and-reopen.
- AAC (M4A) files are trimmed of encoder delay and padding (`iTunSMPB`), as
  MP3 and Ogg Vorbis already were.

## 0.16.0 - 2026-11-13

- Settings (`S`): display and audio options, the default output device, music
  folders (add, rescan, remove) and the update check. Each change is saved to
  `config.toml` in place, so your comments stay.
- Cover size on the Stage: 100, 75, 50 or 25 percent (`[tui] cover_size`).
- `config.toml` is written with the defaults on first start. `znicz config path`
  prints where it is; `znicz config init [--force]` writes the defaults again
  (the old file is kept as `config.toml.bak`).
- A `config.toml` that does not parse is reported with its line and column, and
  Znicz runs on the defaults.
- Removing a music folder (`d` in Settings) forgets it and deletes its tracks
  from the library. The files stay.
- The footer always shows the running version (`? more · v0.16.0`), and
  `v0.16.0 → 0.17.0 available` while an update is known. Help no longer shows
  the version.
- On the Stage, cover changes made while Settings (or another modal) is open
  show when it closes, so the cover never draws over the modal. Cover protocol
  offers only what the terminal supports.
- The seek bar moves in half-cell steps (`━━━╾───`), twice as smoothly.
- README: a Nerd Font icons guide for `icons = "nerd"`.

## 0.15.0 - 2026-11-12

- The TUI no longer receives the whole queue from the player on every frame;
  the player sends it only when it changed. Long queues stay responsive.
- The queue and library lists draw only the rows on screen.
- Moving through artists no longer rereads the whole library; album lookups
  use case-insensitive indexes (older databases are migrated on open).

## 0.14.2 - 2026-11-12

- The footer keeps saying a new release is available (`? more · 0.14.2 available`) after the toast fades.
- Updating from a PowerShell 7 terminal on Windows works: the installer no
  longer inherits PowerShell 7's module path, which made Windows PowerShell
  fail with "Microsoft.PowerShell.Security could not be loaded".

## 0.14.1 - 2026-11-12

- `u` in Help checks for updates right away when none is known.
- Release notes in the Update window no longer start with a "Release Notes" heading.

## 0.14.0 - 2026-11-11

- The TUI checks GitHub for a new release once a day and says so in a toast.
  Help shows `znicz 0.13.4 → 0.14.0`; `u` in Help opens the release notes and
  installs the update, then offers to restart Znicz (and the player, resuming
  where it was). `[updates] check = false` turns the check off
  ([#83](https://github.com/eugene-chekan/znicz/issues/83)).
- `znicz update` installs the latest release; `znicz update --check` only
  reports it.
- The player writes its version into `ipc.toml`; a TUI newer than the player
  says the player updates when it next restarts.

## 0.13.4 - 2026-11-11

- Closing a drawer or modal on Stage no longer blinks: the repaint happens in
  one synchronized update and the cover is not re-encoded (except for Kitty).
- An autostarted player no longer lingers as a zombie under `znicz mcp`.
- Tests clean up their temporary files
  ([#79](https://github.com/eugene-chekan/znicz/issues/79)).
- Edition 2024.

## 0.13.3 - 2026-11-11

- AudioAddict covers match titles whose apostrophe the stream sends as a
  backtick (`` 90`s Love ``).

## 0.13.2 - 2026-11-11

- RadioTunes / DI.FM covers follow the song instead of showing the previous
  one.

## 0.13.1 - 2026-11-11

- Release builds and installers for Linux (x86-64, ARM64) and Windows.
