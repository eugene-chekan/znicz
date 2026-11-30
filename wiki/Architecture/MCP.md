# MCP server (`znicz-mcp`)

**MCP** (Model Context Protocol) is a standard so an AI app can talk to a local tool.

Znicz speaks MCP on **stdio** (stdin/stdout). The host starts:

```bash
znicz mcp
```

That command **autostarts** `znicz player` if needed, then keeps an IPC client
(`role=agent`) for the life of the MCP host. The TCP session is not forever:
if the player process exits (idle, crash, rebuild, `znicz player stop`), the
next tool call re-reads `ipc.toml`, autostarts the player if needed, and
Hellos again. A dead socket is an MCP error, not a fake Stopped snapshot.
It does not open the DAC itself and does not write `session.toml`. The player
process owns the engine and writes the session file after queue or transport
extras settle, and on exit.

Advertise file: `ipc.toml` (`port` and a token, Unix mode `0600`) at
`$XDG_RUNTIME_DIR/znicz/ipc.toml` or `{temp}/znicz/ipc.toml`. Override with
`ZNICZ_IPC_PATH`. `player.lock` sits beside it (it stores the daemon PID) so two
autostarts cannot spawn two engines. If the daemon dies without cleaning up,
the next TUI or MCP start treats a lock whose PID is gone as stale, removes
`ipc.toml` when nothing is listening, and spawns a new player. SIGTERM/SIGINT
on the daemon take the same cleanup path as a graceful IPC shutdown.

The host then sends JSON-RPC messages.

We use the Rust SDK [`rmcp`](https://crates.io/crates/rmcp).

## Four surfaces

| Surface | Job |
|---------|-----|
| **Tools** | Actions: `play`, `pause`, `seek`, `list_devices`, … |
| **Resources** | Read-only snapshots: `znicz://now-playing`, `znicz://stations`, `skill://…` |
| **Prompts** | Ready-made instructions for the model |
| **Skills** | Longer how-to files (`SKILL.md`) the model loads when needed |

Tools use the same `Command`s as the TUI. They talk to **`znicz player`**, not
to the TUI ([#27](https://github.com/eugene-chekan/znicz/issues/27)).
`session.toml` is the restart snapshot (Stopped); it is not the live bus.

Library read tools (`search_library`, `get_track`, `browse_album`,
`list_albums`, `library_stats`) read [`znicz-library`](Library.md) directly.
Writes go through the player's [library service](Library.md#the-library-service):

- `scan_library { path, wait? }` queues a scan. By default it waits and returns
  the usual JSON report; `wait: false` returns `{"queued":true}` at once. It
  runs off the async runtime, so the server stays responsive during a scan.
- `library_prune` removes rows whose file is gone and returns `{"removed":N}`.
- `library_status` returns the service's `LibraryStatus`: remembered `folders`,
  the running job's `scanning` progress (folder, seen, added, updated), `queued`
  and `running`, the `last` finished job's summary, and `scans_finished`.

Playlist tools (`list_playlists`,
`import_playlist`, `save_playlist`, `play_playlist`, `rename_playlist`,
`copy_playlist`, `remove_playlist`) load, write, rename, copy, and delete M3U
files. `playlist_tracks` lists a saved playlist's rows as
`{location, title, missing}` and does not change the file; see [Formats and metadata](../Domain/Formats-and-Metadata.md#playlists-phase-3).
Playlists may contain http(s) stream rows; `save_playlist` writes those URLs
(and `#EXTINF` when named). `queue_add` takes file paths and `http(s)` URLs
in the same `paths` list (a URL becomes a stream row; the name is the URL).
`add_to_playlist` appends to a saved playlist (`create: true` makes a missing
one), and keeps the file's other lines as the TUI's edits do (see
[Formats and metadata](../Domain/Formats-and-Metadata.md#playlists-phase-3)). Each path must be an http(s) URL or an existing file, stored as an
absolute path; anything else, an empty `paths` list, or an unknown name without
`create` is refused as invalid params and nothing is written.
`queue_remove` drops one row by 0-based index (same engine command as TUI
`d`). `queue_move` takes 0-based `from` and `to` and moves one row (TUI
`Alt-↑` / `Alt-↓`); the playing track keeps playing and an out-of-range index
is an error.

Radio tools talk to `stations.toml`: `list_stations`, `add_radio_station`,
`play_station` (clears the queue and starts the stream by default; `append: true` adds without starting), `rename_radio_station`,
`set_station_url`, `set_station_art`, `copy_radio_station`, `remove_radio_station`. Resource
`znicz://stations` is the same list. Serialised player state marks each queue
row with `kind`: `file` or `stream`.

## Tools wait for the player

A tool that changes something must report what actually happened. Sending a
command and immediately reading state gives the **previous** snapshot, because
the player thread has not run yet — that was [Issue #1](../Issues.md).

So mutating tools use `send_blocking`, which waits until the engine
has applied the command and returns the engine's own result:

- the returned state shows the change
- a real failure (missing file, unusable device) becomes an MCP error instead of
  a silent stale snapshot

The TUI uses `send_blocking` too: the frame after a keypress must show the new
volume, and a failure must become a toast instead of vanishing into the log.

`stop` sets playback to Stopped. It does not exit the player process. Use
`znicz player stop` for that. If the MCP host exits, only the agent socket
drops.

## Skills (SEP-2640 style)

Bundled under `znicz-mcp/skills/`:

- `audiophile-playback`
- `library-management`
- `playlist-curation`
- `radio-streaming`
- `mcp-control`
- `spotify`

They are also MCP resources (`skill://name/SKILL.md`) and listed by the `skills_list` tool.

## Spotify tools

The `spotify_*` tools control Spotify through the player (see [Spotify](Spotify.md)).
`znicz mcp` opens a **second** IPC connection for them. A Spotify call can take
about 40 s, and sharing one connection would hold up the player tools. Each
Spotify tool runs on a blocking thread, as library scans do. Status
(`spotify_status`) and the now-playing resource read over the main (player)
connection, so they answer at once even while a slow Spotify call is running.

| Group | Tools |
| --- | --- |
| Account | `spotify_status`, `spotify_login_begin`, `spotify_login_complete`, `spotify_logout` |
| Browse | `spotify_search`, `spotify_playlists`, `spotify_liked_songs`, `spotify_albums`, `spotify_tracks`, `spotify_artist_albums` |
| Playback | `spotify_play`, `spotify_pause`, `spotify_next`, `spotify_previous`, `spotify_seek`, `spotify_set_volume`, `spotify_set_repeat`, `spotify_set_shuffle`, `spotify_queue_add` |
| Devices | `spotify_devices`, `spotify_transfer` |

The client ID cannot be set from MCP, and no tool opens a browser:
`spotify_login_begin` returns the URL, and the agent gives it to the user. The
user either lets the browser redirect to the player, or pastes the address the
browser lands on into `spotify_login_complete`.

**Errors** are MCP tool errors with the message, and a `kind` in the error's
`data`, for example `{"kind": "premium_required"}`. The kinds are
`not_configured`, `not_logged_in`, `login_expired`, `wrong_address`,
`premium_required`, `no_active_device`, `rate_limited`, `unavailable`, `network`,
`no_service`, `outdated_player` and `other`. The bundled `spotify` skill says what
to do for each.

**Resource:** `znicz://spotify/now-playing` is the Spotify snapshot as JSON: login,
account, playback, devices and the last error. Reading it does not mark Spotify
as in use; only the tools do.

## Cursor

[`.cursor/mcp.json`](../../.cursor/mcp.json) points at `znicz mcp`. Put `znicz` on your `PATH` or change `command` to the full binary path.

## Extra reading

- [MCP specification](https://modelcontextprotocol.io/)
- [Agent Skills](https://agentskills.io/)
- [rmcp docs](https://crates.io/crates/rmcp)
