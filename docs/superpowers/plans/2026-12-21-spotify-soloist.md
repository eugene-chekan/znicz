# Spotify through Soloist: plan

Design: [2026-12-21-spotify-soloist-design.md](../specs/2026-12-21-spotify-soloist-design.md)

- [x] Write the design.
- [x] `znicz-core`: replace `spotify_host.rs` with the Soloist state, ops and
      config; trim the error kinds; keep the IPC `Spotify` / `SpotifyStatus`
      requests; keep the player up while Soloist plays, pairs or installs.
- [x] `znicz-spotify`: delete the Web API modules; add `paths`, `key`,
      `install`, `events`, `ws`, `launch`, `service`; unit tests for each.
- [x] `znicz`: new `[spotify]` section, `znicz spotify status | install | key | pair`,
      the pause rule against the new service.
- [x] `znicz-mcp`: only `spotify_status`; skills text.
- [x] `znicz-tui`: remove Spotify mode, browse, the Spotify page and sidebar
      entry, the Connect devices page and the Spotify queue; renumber the digits;
      Now Playing and Stage from Soloist while Spotify is in front; transport
      keys; the new Settings → Spotify tab.
- [x] Wiki, README, CHANGELOG, version 0.26.0, third-party licences.
- [x] `cargo fmt`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace`.
- [x] Push and open a draft PR.
