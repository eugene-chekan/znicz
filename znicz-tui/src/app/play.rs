//! Playing a list from the library or a playlist: `Enter` replaces the queue and starts it.

use znicz_core::{Command, QueueItem};

use super::{App, entry_from_track};
use crate::library_pane::PlayList;

impl App {
    /// Replace the queue with `items` and start at `start`. `label` names what started, in the toast.
    pub(crate) fn play_items(&mut self, items: Vec<QueueItem>, start: usize, label: &str) {
        if items.is_empty() {
            self.toasts.warn("nothing to play");
            return;
        }
        let played = self
            .player
            .send_blocking(Command::ReplaceQueue {
                items,
                position: start,
            })
            .and_then(|()| self.player.send_blocking(Command::QueuePlayIndex(start)));
        match played {
            Ok(()) => self.toasts.success(format!("playing {label}")),
            Err(e) => self.toasts.error(e.to_string()),
        }
    }

    /// Play a library list: its tracks are queued with their tags, and playback starts at `list.start`.
    pub(crate) fn play_tracks(&mut self, list: PlayList) {
        // Tags come from the database, so the queue reads properly at once.
        for track in &list.tracks {
            self.meta
                .insert(track.path.clone(), entry_from_track(track));
        }
        let items = list
            .tracks
            .iter()
            .map(|track| QueueItem::file(track.path.clone()))
            .collect();
        self.play_items(items, list.start, &list.label);
    }
}
