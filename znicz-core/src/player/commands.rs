use std::time::Duration;

use crossbeam_channel::Sender;
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::player::state::QueueItem;

/// A command plus an optional channel to report back on.
///
/// The engine applies the command and then, if an `ack` is present, sends the
/// outcome. Callers that need an accurate answer (the MCP server) wait for that
/// outcome instead of reading state that has not changed yet.
pub struct CommandEnvelope {
    pub command: Command,
    pub ack: Option<Sender<Result<()>>>,
}

impl CommandEnvelope {
    /// Fire and forget. Used by the TUI, which redraws on its own tick.
    pub fn new(command: Command) -> Self {
        Self { command, ack: None }
    }

    pub fn with_ack(command: Command, ack: Sender<Result<()>>) -> Self {
        Self {
            command,
            ack: Some(ack),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    Play(QueueItem),
    Pause,
    Resume,
    Stop,
    Seek(Duration),
    SetVolume(f32),
    SetMuted(bool),
    NextTrack,
    PreviousTrack,
    QueueAdd(Vec<QueueItem>),
    QueueClear,
    /// Start the queue entry at this index.
    QueuePlayIndex(usize),
    /// Drop one queue entry.
    QueueRemove(usize),
    /// Drop several queue entries at once, as one change. Indices past the
    /// end are ignored.
    QueueRemoveMany(Vec<usize>),
    /// Move one queue row to another index (both 0-based, as the queue is
    /// before the move). The playing row stays the playing row.
    QueueMove {
        from: usize,
        to: usize,
    },
    /// Replace the queue and index without starting playback.
    ReplaceQueue {
        items: Vec<QueueItem>,
        position: usize,
    },
    SetRepeat(crate::player::state::RepeatMode),
    SetShuffle(bool),
    SetDevice(String),
    /// New fade times; used at once.
    SetFades(crate::player::fade::FadeTimes),
}

#[derive(Debug, Clone)]
pub enum PlayerEvent {
    /// Boxed because track info with tags is much larger than the other
    /// variants, and every event travels through the same channel.
    TrackStarted(Box<crate::player::state::TrackInfo>),
    PositionTick(Duration),
    TrackEnded,
    QueueChanged,
    Error(String),
    StateChanged,
}
