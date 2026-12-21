//! Spotify through Spotify Soloist, Spotify's own headless Spotify Connect
//! player. The player process runs Soloist as a child; a Spotify app picks it
//! as a device, and Soloist reports what it plays over a local WebSocket.
//!
//! Spotify decodes and plays the audio; Znicz downloads Soloist, keeps the
//! user's API key, starts and stops it, shows what it plays and sends it the
//! transport keys.

mod error;
mod events;
pub mod install;
pub mod key;
mod launch;
pub mod paths;
mod service;
mod ws;

pub use error::{Result, SpotifyError};
pub use paths::Paths;
pub use service::{ServiceOptions, SpotifyService};
