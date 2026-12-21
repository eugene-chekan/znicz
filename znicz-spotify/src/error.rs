//! Errors of the Spotify connection, and how they map to the core kinds.

use thiserror::Error;
use znicz_core::{SpotifyErrorKind, ZniczError};

pub type Result<T> = std::result::Result<T, SpotifyError>;

#[derive(Debug, Error)]
pub enum SpotifyError {
    #[error("no Soloist API key: set one in Settings → Spotify, or with `znicz spotify key`")]
    NoKey,
    #[error("{0}")]
    BadKey(&'static str),
    #[error(
        "Soloist is not installed: install it in Settings → Spotify, or with `znicz spotify install`"
    )]
    NotInstalled,
    #[error("Spotify publishes no Soloist build for this system")]
    Unsupported,
    #[error("Soloist is not ready ({0})")]
    NotReady(String),
    #[error("{context}: {source}")]
    Io {
        context: String,
        #[source]
        source: std::io::Error,
    },
    #[error("download of {url} failed: {reason}")]
    Download { url: String, reason: String },
    #[error("{0}")]
    Soloist(String),
}

impl SpotifyError {
    pub(crate) fn io(context: impl Into<String>, source: std::io::Error) -> Self {
        Self::Io {
            context: context.into(),
            source,
        }
    }

    pub fn kind(&self) -> SpotifyErrorKind {
        match self {
            Self::NoKey => SpotifyErrorKind::NoKey,
            Self::BadKey(_) => SpotifyErrorKind::BadKey,
            Self::NotInstalled => SpotifyErrorKind::NotInstalled,
            Self::Unsupported => SpotifyErrorKind::Unsupported,
            Self::NotReady(_) => SpotifyErrorKind::NotReady,
            Self::Io { .. } | Self::Download { .. } => SpotifyErrorKind::Io,
            Self::Soloist(_) => SpotifyErrorKind::Other,
        }
    }
}

impl From<SpotifyError> for ZniczError {
    fn from(e: SpotifyError) -> Self {
        ZniczError::Spotify {
            kind: e.kind(),
            message: e.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_keep_their_kind_through_the_core_error() {
        let e: ZniczError = SpotifyError::NotReady("starting".into()).into();
        match e {
            ZniczError::Spotify { kind, message } => {
                assert_eq!(kind, SpotifyErrorKind::NotReady);
                assert_eq!(message, "Soloist is not ready (starting)");
            }
            other => panic!("{other:?}"),
        }
    }
}
