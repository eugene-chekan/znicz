---
name: spotify
description: "Spotify in znicz: Znicz runs Spotify Soloist, a Spotify Connect device the user picks in a Spotify app. Use spotify_status for what Spotify plays and whether it is set up. Use for any request that names Spotify. Requests that do not name Spotify are for the local library."
---

# Spotify

Znicz runs **Spotify Soloist**, Spotify's own headless player, inside the Znicz player. It shows up as a device (by default `Znicz`) in every Spotify app on the user's account. The user picks it on their phone or computer, and the audio plays where Znicz runs. Znicz does not browse or search Spotify: Spotify is driven from a Spotify app.

## Status

Call `spotify_status`. It returns:

| Field | Meaning |
|-------|---------|
| `state` | `no_key`, `not_installed`, `unsupported`, `installing`, `pairing`, `starting`, `ready`, `expired` or `failed` |
| `summary` | One line for the user, such as `ready: “Znicz” is in your Spotify devices` |
| `key_set` | Whether a Soloist API key is saved |
| `installed` | Whether a Soloist binary was found |
| `device_name` | How Znicz shows up in Spotify's device list |
| `playing` | The track (`title`, `artists`, `album`), `is_playing`, `progress_ms`, `duration_ms` and `volume_percent`, or `null` |
| `last_error` | The last error text |

`znicz://spotify/now-playing` holds the same snapshot in its raw shape.

## Setting it up

You cannot set Spotify up from here. Tell the user what the state asks for:

| state | What the user does |
|-------|--------------------|
| `no_key` | Make a Soloist API key on Spotify's developer dashboard (https://developer.spotify.com/dashboard, *Soloist API Key* page), with the Premium account. Paste it in Znicz under Settings → Spotify, or run `znicz spotify key`. |
| `not_installed`, `expired` | Install Soloist under Settings → Spotify, or run `znicz spotify install`. Builds expire after 90 days. |
| `unsupported` | Spotify publishes no Soloist build for this system (for example an Intel Mac). |
| `pairing` | Open Spotify on a phone or computer on the same network, open the devices list, and pick the device named `device_name`. |
| `failed` | Show `summary`. If it says the device is not signed in, the user pairs again: Settings → Spotify → Status, or `znicz spotify pair`. |

## Playing

To play Spotify, the user picks the device in a Spotify app. While Spotify plays, Znicz's own playback is paused, and starting Znicz playback pauses Spotify. The usual Znicz playback tools act on the local player, not on Spotify.

## Errors

A failed call returns its message and a `kind` in the error data: `not_ready`, `no_key`, `bad_key`, `not_installed`, `unsupported`, `io`, `network`, `no_service`, `outdated_player` or `other`. For `outdated_player`, ask the user to run `znicz player stop` and try again. Otherwise show the message.
