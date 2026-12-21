# Spotify (`znicz-spotify`)

Spotify is a connection in Znicz, not a second app inside it. The player runs
**Spotify Soloist**, Spotify's own headless Spotify Connect player, as a child
process. Soloist shows up as a device (default name `Znicz`) in every Spotify
app. Pick it on your phone or computer, and Soloist plays the audio on the
machine that runs Znicz. Spotify decodes the audio; Znicz does not touch it.
Now Playing shows the Spotify track while Spotify owns playback.

There is no Spotify page, browser or search in Znicz. You choose what to play
in a Spotify app.

Before 0.26.0 Znicz drove Spotify through the Web API (OAuth login, browse,
Spotify mode `O`, a Connect devices page). That is gone; see
[Upgrading from the Web API version](#upgrading-from-the-web-api-version).

## What you need

- **A Soloist API key** from your own Spotify developer account: on
  <https://developer.spotify.com/dashboard>, the *Soloist API Key* page. It
  starts with `spak_`. Znicz never ships a key.
- **Spotify Premium** on the account that pairs Soloist (Spotify's rule).
- **The Soloist binary.** Znicz downloads it on demand from Spotify's CDN.
  Builds exist for Linux (x86_64, arm64, arm32), macOS on Apple Silicon and
  Windows x86_64. There is no build for Intel Macs; there Znicz reports
  `no Soloist build for this system`.

## Setting it up

1. Save the key: Settings → Spotify → *API key*, or `znicz spotify key`
   (reads the key from stdin).
2. Install Soloist: Settings → Spotify → *Soloist*, or `znicz spotify install`.
3. Pair: once the key and the binary are there, Znicz starts Soloist in
   pairing mode. Open Spotify on a phone or computer **on the same network**,
   open the devices list and pick `Znicz`. Soloist stores the login and Znicz
   restarts it normally. The status then reads `ready: “Znicz” is in your
   Spotify devices`.

To pair with another account, use *Status* in Settings (it asks first) or
`znicz spotify pair`: Soloist forgets the pairing and waits to be picked again.

**Builds expire.** Spotify builds stop working 90 days after they are made, and
an expired build exits with code 10. Znicz then shows `the Soloist build
expired; install it again`. Installing again fetches the current build.

**The key is visible to other local users.** Soloist takes the key on its
command line (`-k`), so anyone who can list processes on the same computer can
read it. On a shared machine, keep that in mind.

## The crate

| Module | Job |
| --- | --- |
| `paths` | Where the binary, the pairing, the cache, the log and the key file live |
| `key` | Clean and check a pasted key (`spak_` prefix); read and write the owner-only key file; mask it for display |
| `install` | The download URL for this platform; download, unpack, move into place |
| `events` | Soloist's WebSocket JSON → `SpotifyPlayback` (pure, tested on fixtures) |
| `ws` | A blocking `tungstenite` connection: commands out, events in |
| `launch` | Spawn and stop Soloist; read `ws.port`; map exit codes (10 = expired) |
| `service` | `SpotifyService`: the supervisor thread, the `SpotifyState` snapshot, `SpotifyHost` |
| `error` | `SpotifyError` and its `SpotifyErrorKind` |

The shared types (`SpotifyOp`, `SpotifyReply`, `SpotifyState`, `SpotifyStatus`,
…) and the `SpotifyHost` trait live in `znicz-core` (`spotify_host.rs`), like
`LibraryHost`, so core does not depend on this crate.

## Files

| What | Where (Linux; macOS and Windows use their data and cache folders) |
| --- | --- |
| Znicz's copy of the binary | `~/.local/share/znicz/soloist/bin/soloist` |
| The pairing (this computer's Soloist login) | `~/.local/share/znicz/soloist/data/` (owner-only) |
| The API key | `~/.local/share/znicz/soloist/api_key` (owner-only), or `$SOLOIST_API_KEY` |
| Soloist's cache | `~/.cache/znicz/soloist/` |
| Soloist's log | `~/.cache/znicz/soloist.log` (owner-only) |

`[spotify] soloist_path` points at a Soloist binary of your own. Otherwise Znicz
uses its own copy, then `soloist` on `PATH`. `ZNICZ_SOLOIST_HOME` moves the data
part and `ZNICZ_SOLOIST_CACHE` the cache part (for tests and odd setups).

The key is not kept in `config.toml`.

Soloist takes its key only as a command-line flag (`-k`); it reads no
environment variable or key file for it. So while Soloist runs, other user
accounts on the same computer can see the key in the process list (`ps`,
`/proc/<pid>/cmdline`). On a computer you share, mount `/proc` with
`hidepid=2` (Linux) to hide other users' processes, or use a key you can
regenerate on the developer dashboard.

## Configuration

```toml
[spotify]
device_name = "Znicz"   # how Soloist shows up in Spotify apps
soloist_path = ""       # a Soloist binary of your own; empty = Znicz's copy, then PATH
```

## Where it runs

The **player process** (`znicz player`) hosts the `SpotifyService`, the same way
it hosts the library service. With no data folder it is not built: the player
logs a warning, and every `znicz spotify` command prints `Spotify is
unavailable: …` and exits 1.

The TUI, MCP and `znicz spotify` reach it over IPC. Ops are `Spotify { op }`;
the snapshot is `SpotifyStatus`. A player without a Spotify service answers
`no Spotify service in this player`.

The player does not exit for idleness while Soloist installs, pairs or starts.

## The service

A supervisor thread works out what to run from the key, the binary and the
pairing:

| Status | When | What runs |
| --- | --- | --- |
| `no_key` | No key | nothing |
| `not_installed` | Key, no binary | nothing |
| `unsupported` | No Soloist build for this system | nothing |
| `installing` | An install was asked for | the download |
| `pairing` | Key and binary, no pairing yet | `soloist -p` |
| `starting` | Paired | Soloist with `-w 127.0.0.1:0`, waiting for the socket and the sign-in |
| `ready` | Signed in | Soloist, events flowing |
| `expired` | Soloist exited with code 10 | nothing until an install |
| `failed` (reason) | Anything else | retried after 5 s, at most 3 times in a row |

Soloist runs with `-n <device name> -k <key> -D <data> -C <cache>`. With
`-w 127.0.0.1:0` it picks a free port for its WebSocket and writes it to
`ws.port` in the data folder; the service waits up to 20 s for it, then up to
10 s for the sign-in. The socket listens on `127.0.0.1` only.

A key, device name or binary change restarts Soloist.

Ops (`SpotifyOp`):

| Op | Does |
| --- | --- |
| `Configure { config }` | Take a new `[spotify]` (device name, binary path) |
| `SetKey { key }` | Save the key, or remove it when empty. A key without the `spak_` prefix is refused (`bad_key`); Soloist rejects a wrong key itself, which shows as `failed` |
| `Install` | Download Soloist, or a newer build |
| `Pair` | Forget the pairing and pair again |
| `Play`, `Pause`, `Next`, `Previous` | Transport |
| `Seek { position_ms }` | Seek |
| `SetVolume { volume }` | Soloist's volume, 0.0–1.0 |

Every op answers at once. `Install` and `Pair` only start the work, which the
status then reports. Transport ops refuse with `not_ready` unless the status is
`ready`.

The state (`SpotifyState`) holds the status, whether a key is set, the binary
in use, the device name, the playback (track, playing or paused, position,
volume) and the last error.

### What Soloist is known to do

Spotify's documentation site was not reachable when this was written. The
protocol was taken from Spotify's published builds and an open-source client
that drives them, and the code comments mark each fact as checked or assumed.
`skip_prev` (for `Previous`) is assumed.

- Events are JSON with a `type`: `auth_state`, `playback_state`,
  `track_changed`, `playback_changed` (`playing`, `paused`, `buffering`,
  `idle`), `position_sync`, `volume_changed`, `command_result` and `error`.
- Commands are `{"type":"command","command":<name>, …}`: `play`, `pause`,
  `seek` (`position_ms`), `set_volume` (`volume` 0–100), `skip_next`,
  `skip_prev`.

## The pause rule

Znicz and Spotify never play together. The player enforces this, so the TUI,
CLI and MCP behave the same.

- **Spotify starts** (Soloist moves into playing, from a Spotify app or a
  Znicz key): the service pauses the engine, if it plays. A Stopped engine is
  left alone.
- **Znicz starts:** the player samples the engine every 250 ms. A start is a
  move into `Playing` from a status that was not `Playing` on either of the two
  previous samples, so a track change (a one-sample gap) does not count. On a
  start the watcher asks Soloist to pause if it plays. That only queues a
  message on the local WebSocket, so the watcher makes the call itself.
- If Znicz is already playing when the player starts, Spotify is not paused.

The two directions cannot loop. Spotify starting only moves the engine out of
`Playing`, and the watcher acts only on a move *into* `Playing`. A pause of
Soloist is not a start.

## Commands

```
znicz spotify status         # the connection, key, binary, device name, what plays, last error
znicz spotify install        # download Soloist, or a newer build; waits for the download
znicz spotify key            # read a key from stdin and save it
znicz spotify key --clear    # remove the saved key
znicz spotify pair           # forget the pairing and pair again
```

Each command sends `[spotify]` first, so a changed device name takes effect
without a restart, and starts the player if it is not running. `key` prints
where to make a key before it reads one.

## Front ends

- **TUI:** Now Playing shows the Spotify track while Spotify is in front, and
  the transport keys act on Soloist then. Settings → Spotify has the Soloist,
  API key, device name and status rows. See [TUI: Spotify](TUI.md#spotify).
- **MCP:** `spotify_status` alone (see [MCP](MCP.md)). Spotify is driven from
  a Spotify app.

## Errors

`SpotifyError` maps to a `SpotifyErrorKind`. The core error is
`ZniczError::Spotify { kind, message }`, and its text is the message. Over IPC
the kind is sent as `spotify_kind` next to the message. The kinds are
`no_key`, `bad_key`, `not_installed`, `unsupported`, `not_ready`, `io`,
`network`, `no_service`, `outdated_player` and `other`. An unknown kind from a
newer player reads as `other`.

- A player that does not answer within the 30 s read timeout is `network`. A
  player that is not reachable at all is `network` too.
- A connection the player closes mid-request is `outdated_player`: the player
  is an older version that does not know these requests. The text says to run
  `znicz player stop` and try again.
- `no_service` is a player without a Spotify service (no data folder).

## Upgrading from the Web API version

- The old `[spotify]` keys (`client_id`, `redirect_port`, `device`,
  `open_browser`) are ignored, with a warning in the log.
- `spotify_token.json` is no longer read. You can delete it.
- The Spotify app you registered for the Web API is not needed; the Soloist
  key is made on the same dashboard.
