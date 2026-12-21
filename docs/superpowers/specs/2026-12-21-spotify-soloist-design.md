# Spotify through Soloist

**Version:** 0.26.0 (replaces the Web API integration of 0.20–0.25).

## Goal

Make Spotify a plain connection, not a second app inside Znicz. Znicz runs
**Spotify Soloist**, Spotify's own headless Spotify Connect player, as a child
of `znicz player`. Soloist shows up as a device (default name `Znicz`) in every
Spotify app. You pick it on your phone or computer, and the audio plays on the
machine that runs Znicz. Now Playing shows the Spotify track while Spotify owns
playback.

What the user needs:

- **A Soloist API key** from their own Spotify developer account
  (developer.spotify.com → dashboard → *Soloist API Key*). It starts with
  `spak_`. Znicz never ships a key.
- **Spotify Premium** on the account that pairs Soloist (Spotify's rule).
- **The Soloist binary.** Znicz downloads it on demand from Spotify's CDN.

## Out of scope (removed)

The Web API client, OAuth PKCE login, the redirect listener, the token file,
browse and search, Spotify mode (`O`), the Spotify sidebar entry and page, the
Spotify Connect devices page, the Spotify queue drawer, and every MCP Spotify
tool except `spotify_status`.

## Architecture

```
TUI Settings → Spotify ─┐
TUI transport keys ─────┼─ IPC Spotify { op } ─> znicz player ─> SpotifyService ─> soloist (child)
MCP spotify_status ─────┤                             │                  ▲ ws://127.0.0.1:<port>
znicz spotify CLI ──────┘                             └─ pause rule      └ events
```

### `znicz-spotify` (rewritten)

| Module | Job |
| --- | --- |
| `paths` | Where the binary, its data (the pairing), its cache, its log and the key file live |
| `key` | Clean and check a pasted key; read and write the owner-only key file |
| `install` | The download URL for this platform; download, unpack with `tar`, move into place |
| `events` | Soloist's WebSocket JSON → `SpotifyPlayback` (pure, tested on fixtures) |
| `ws` | A blocking `tungstenite` connection: commands out, events in |
| `launch` | Spawn Soloist (`-n -k -D -C -w 127.0.0.1:0`, `-p` to pair), read `ws.port`, map exit codes |
| `service` | `SpotifyService`: a supervisor thread, the `SpotifyState` snapshot, `SpotifyHost` |

### Soloist facts the code relies on

Taken from Spotify's published builds and an open-source client that drives
them. Spotify's documentation site was not reachable while this was written, so
these are marked as *checked* or *assumed* in the code comments.

- Builds: `https://soloist-builds.spotifycdn.com/soloist_release_<target>.tar.gz`
  with `<target>` `x86_64`, `arm64`, `arm32` (Linux), `osx_arm64` (macOS), and
  `windows_x86_64.zip` (Windows). There is no Intel Mac build. The archive holds
  `soloist` (`soloist.exe`).
- Builds expire 90 days after they are built and then exit with code **10**.
- Flags: `-n <device name>`, `-k <api key>`, `-D <data dir>`, `-C <cache dir>`,
  `-w <host:port>` (WebSocket; port `0` picks one and writes `ws.port` into the
  data dir), `-p` (pair: wait for a Spotify app on the same network to pick the
  device, store the login in the data dir, exit 0).
- WebSocket messages are JSON with a `type`. Events: `auth_state`
  (`logged_in`), `playback_state` (`status`, `item`, `position`, `volume`),
  `track_changed` (`item`), `playback_changed` (`status`: `playing`, `paused`,
  `buffering`, `idle`), `position_sync` (`position`), `volume_changed`,
  `command_result`, `error` (`message`). `position` is `{position_ms,
  timestamp_ms, speed}`. An `item` has `uri` and `decorations` with
  `identity.name`, `creators[].entity.decorations.identity.name`,
  `parent.entity.decorations.identity.name`, `playback.duration_ms` and
  `visual_identity.cover[] {size, url}`.
- Commands: `{"type":"command","command":<name>, …}` with `play`, `pause`,
  `seek` (`position_ms`), `set_volume` (`volume` 0–100), `skip_next`, and
  (assumed) `skip_prev`.

### Files

| What | Where (Linux; macOS and Windows use their data and cache folders) |
| --- | --- |
| Binary | `~/.local/share/znicz/soloist/bin/soloist` |
| Pairing (this computer's Soloist identity) | `~/.local/share/znicz/soloist/data/` |
| Key | `~/.local/share/znicz/soloist/api_key` (owner-only) or `$SOLOIST_API_KEY` |
| Cache | `~/.cache/znicz/soloist/` |
| Soloist's log | `~/.cache/znicz/soloist.log` |

`[spotify] soloist_path` overrides the binary. Otherwise Znicz uses its own
copy, then `soloist` on `PATH`.

## The service

The player always builds the service (when a data folder exists). A supervisor
thread works out what to do from the key, the binary and the pairing:

| State (`SpotifyStatus`) | When | What runs |
| --- | --- | --- |
| `no_key` | No key | nothing |
| `not_installed` | Key, no binary | nothing |
| `unsupported` | No Soloist build for this system | nothing |
| `installing` | `Install` was asked | the download |
| `pairing` | Key and binary, data folder empty | `soloist -p` |
| `starting` | Paired | `soloist -w 127.0.0.1:0`, waiting for the socket and `logged_in` |
| `ready` | Signed in | Soloist, events flowing |
| `expired` | Soloist exited with code 10 | nothing until `Install` |
| `failed` (reason) | Anything else | retried after 5 s, at most 3 times in a row |

Ops (`SpotifyOp`): `Configure { config }`, `SetKey { key }` (empty clears),
`Install`, `Pair` (forget the pairing and pair again), `Play`, `Pause`, `Next`,
`Previous`, `Seek { position_ms }`, `SetVolume { volume }`. Every op answers at
once; `Install` and `Pair` only start the work, which the state then reports.
Transport ops refuse with `not_ready` unless the state is `ready`.

A key, a device name or a binary change restarts Soloist. The key is checked
for the `spak_` prefix before it is saved; Soloist itself rejects a wrong one,
which shows as `failed`.

Soloist takes the key on its command line, so other users of the same computer
can see it in the process list. The wiki says so.

### The pause rule (kept)

Znicz and Spotify never play together.

- **Spotify starts:** an event moves Soloist into `playing` (from the phone, or
  from a Znicz key). The service calls `on_start_playback`, which pauses the
  engine if it plays.
- **Znicz starts:** the existing watcher sees the engine start, and the service
  sends `pause` if Soloist plays. The call is a local WebSocket write, so it no
  longer needs its own worker thread.

### Idle exit

The player stays up while Soloist plays, pairs, or installs, as it does for a
library scan.

## Front ends

### TUI

- **Now Playing** (the transport bar, the wide panel and Stage) shows the
  Spotify track while Spotify is in front: Soloist has a track, and it is
  playing, or Znicz's engine is not playing and Spotify was the last of the two
  to start. Title, artists, album, cover, the seek bar and Soloist's volume. The
  Signal panel reads `source spotify`, `device <device name>`, `path Spotify
  Soloist`.
- **Keys while Spotify is in front:** `Space` plays or pauses, next and previous
  skip, the seek arrows seek, and the volume keys set Soloist's volume. Every
  other key keeps its Znicz meaning. Local playback (`Enter` on a track) starts
  Znicz, which pauses Spotify by the rule.
- **Settings → Spotify** (tab 6) has four rows: *Soloist* (installed, not
  installed, expired; `Enter` installs or updates), *API key* (`set` or `not
  set`; `Enter` opens a prompt that draws the key as dots, empty clears), *Device name* (`Enter`
  opens a prompt), and *Status* (what the service reports; `Enter` asks, then
  pairs again).
- The sidebar loses its Spotify entry, so the digits are `1` Library, `2`
  Playlists, `3` Radio, `4` Devices, `5` Messages, `6` Settings.

### CLI

```
znicz spotify status    # state, binary, device name, what plays
znicz spotify install   # download Soloist, or a newer build
znicz spotify key       # read a key from stdin and save it; --clear removes it
znicz spotify pair      # forget the pairing and pair again
```

### MCP

`spotify_status` alone, plus the `znicz://spotify/now-playing` resource: the
state, the device name, and the track with position. Playback is still driven by the usual Znicz tools for local music;
Spotify is driven from a Spotify app.

## Configuration

```toml
[spotify]
device_name = "Znicz"   # how Soloist shows up in Spotify apps
soloist_path = ""       # a Soloist binary of your own; empty = Znicz's copy, then PATH
```

The old keys (`client_id`, `redirect_port`, `device`, `open_browser`) are
ignored with a warning, and the old `spotify_token.json` is no longer read.
