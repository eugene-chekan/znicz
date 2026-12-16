//! The sidebar's keyboard focus. Tab moves focus here. `j`/`k` move the cursor
//! through the entries and open each one as it lands; Enter and `l` open the entry
//! and give focus to the main area; Esc gives focus back.

use crossterm::event::KeyEvent;

use super::{App, Focus, Page};
use crate::keymap::{self, Action};
use crate::keys::Context;
use crate::views::sidebar::{self, SidebarEntry};

impl App {
    /// Give the sidebar keyboard focus, its cursor on the entry that is shown: the
    /// Settings section while Settings is shown, else the current entry.
    pub(crate) fn focus_sidebar(&mut self) {
        self.sidebar_cursor = match self.shown_page() {
            Page::Settings => SidebarEntry::Section(self.settings_tab),
            _ => sidebar::current_entry(self),
        };
        self.focus = Focus::Sidebar;
    }

    /// The sidebar's keys. Returns false for the keys the global map takes (Tab,
    /// `q`, the playback keys), which run after this.
    pub(crate) fn on_sidebar_key(&mut self, key: KeyEvent) -> bool {
        match keymap::action_for(Context::Sidebar, key) {
            Some(Action::MoveDown) => self.sidebar_step(1),
            Some(Action::MoveUp) => self.sidebar_step(-1),
            Some(Action::SidebarOpen) => {
                self.open_sidebar_entry(self.sidebar_cursor);
                self.focus = Focus::Library;
            }
            Some(Action::Back) => self.focus = Focus::Library,
            _ => return false,
        }
        true
    }

    /// Move the sidebar cursor `delta` entries, stopping at either end, and open the
    /// entry it lands on. Spotify is the exception: the cursor rests on it, and Enter,
    /// `l` or `4` enter the mode.
    fn sidebar_step(&mut self, delta: isize) {
        let entries = sidebar::sidebar_entries(self);
        let index = entries
            .iter()
            .position(|(entry, _, _)| *entry == self.sidebar_cursor)
            .unwrap_or(0);
        let target = index
            .saturating_add_signed(delta)
            .min(entries.len().saturating_sub(1));
        if target != index {
            let entry = entries[target].0;
            self.sidebar_cursor = entry;
            if entry != SidebarEntry::Spotify {
                self.open_sidebar_entry(entry);
            }
        }
        // Opening an entry gives the main area focus; the cursor keeps the sidebar.
        self.focus = Focus::Sidebar;
    }
}
