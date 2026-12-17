//! `/` on a page filters the page's rows (D33). A row is kept when its shown label
//! holds the typed text, case-insensitively. The kept rows are a list of underlying
//! indices, built when the text or the list changes, never per frame. The page's cursor
//! and its window count the kept rows, so a shown index maps to its underlying row
//! through `underlying_row`. Lives beside `app.rs` as a second `impl App`.

use std::time::Instant;

use crossterm::event::KeyEvent;

use super::{App, Focus, Modal, Page};
use crate::keymap::{self, Action};
use crate::keys::Context;
use crate::line_edit::LineEdit;
use crate::settings::Tab;
use crate::views::{devices, queue};

/// The list a page's filter works on. A list change (another playlist, another section)
/// is a different list, so the filter is dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterScope {
    Playlists,
    PlaylistView,
    Radio,
    Devices,
    Messages,
    Settings(Tab),
}

/// What tells that a list changed since its kept rows were built: its length, and for
/// Messages, which fill in by themselves, the newest message's time (the history is
/// capped, so a new message can leave the length as it was).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SourceStamp {
    len: usize,
    newest: Option<Instant>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageFilter {
    pub scope: FilterScope,
    pub query: LineEdit,
    /// The prompt is open and takes every key as text. Closed, the filter stays kept.
    pub editing: bool,
    /// Underlying indices of the kept rows, in list order.
    pub matches: Vec<usize>,
    /// The list's stamp when `matches` was built (see `source_stamp`).
    source_stamp: SourceStamp,
    /// The text `matches` was built for: a key that types rebuilds them.
    built_for: String,
}

/// The shown length of a list: the kept rows while `filter` keeps `scope`'s list, else
/// `underlying`. Takes the filter itself, so a renderer can hold a list borrow too.
pub(crate) fn shown_len_in(
    filter: Option<&PageFilter>,
    scope: FilterScope,
    underlying: usize,
) -> usize {
    match filter.filter(|f| f.scope == scope) {
        Some(filter) => filter.matches.len(),
        None => underlying,
    }
}

/// The underlying row of shown row `shown` of `scope`, given the filter.
pub(crate) fn underlying_in(
    filter: Option<&PageFilter>,
    scope: FilterScope,
    shown: usize,
) -> Option<usize> {
    match filter.filter(|f| f.scope == scope) {
        Some(filter) => filter.matches.get(shown).copied(),
        None => Some(shown),
    }
}

impl App {
    /// The list the open page shows, if it has one that `/` can filter. Spotify's
    /// pages and the Stage show none.
    pub(crate) fn list_scope(&self) -> Option<FilterScope> {
        if self.in_spotify_mode() {
            return None;
        }
        match self.shown_page() {
            Page::Playlists if self.playlist_view.is_some() => Some(FilterScope::PlaylistView),
            Page::Playlists => Some(FilterScope::Playlists),
            Page::Radio => Some(FilterScope::Radio),
            Page::Devices => Some(FilterScope::Devices),
            Page::Messages => Some(FilterScope::Messages),
            Page::Settings => Some(FilterScope::Settings(self.settings_tab)),
            Page::Library => None,
        }
    }

    fn filter_for(&self, scope: FilterScope) -> Option<&PageFilter> {
        self.page_filter.as_ref().filter(|f| f.scope == scope)
    }

    /// How many rows the list's cursor moves over: the kept rows while the list is filtered.
    pub(crate) fn shown_len(&self, scope: FilterScope, underlying: usize) -> usize {
        shown_len_in(self.page_filter.as_ref(), scope, underlying)
    }

    /// The underlying row that shown row `shown` of `scope` is, or `None` past the end.
    pub(crate) fn underlying_row(&self, scope: FilterScope, shown: usize) -> Option<usize> {
        underlying_in(self.page_filter.as_ref(), scope, shown)
    }

    /// The underlying rows `scope`'s list shows, in list order: the kept rows while the
    /// filter keeps the list, else all `len` rows.
    pub(crate) fn shown_rows(&self, scope: FilterScope, len: usize) -> Vec<usize> {
        match self.filter_for(scope) {
            Some(filter) => filter.matches.clone(),
            None => (0..len).collect(),
        }
    }

    /// Esc's and `h`'s first step in a list: a kept filter is cleared and nothing else
    /// happens. Returns whether there was one. Not while a popup is open or the
    /// sidebar has focus.
    pub(crate) fn clear_kept_page_filter(&mut self) -> bool {
        if self.modal != Modal::None || self.focus != Focus::Library || self.page_filter.is_none() {
            return false;
        }
        self.drop_page_filter();
        true
    }

    /// The shown row of underlying row `row` of `scope`, or `None` when the filter hides it.
    pub(crate) fn shown_row(&self, scope: FilterScope, row: usize) -> Option<usize> {
        match self.filter_for(scope) {
            Some(filter) => filter.matches.iter().position(|&m| m == row),
            None => Some(row),
        }
    }

    /// The Radio page's shown station count.
    pub(crate) fn station_rows(&self) -> usize {
        self.shown_len(FilterScope::Radio, self.stations.len())
    }

    /// The Messages page's shown row count.
    pub(crate) fn message_rows(&self) -> usize {
        self.shown_len(FilterScope::Messages, self.toasts.history_len())
    }

    /// The Settings page's shown row count: the open section's kept rows.
    pub(crate) fn settings_row_count(&self) -> usize {
        self.shown_len(
            FilterScope::Settings(self.settings_tab),
            self.settings_rows.len(),
        )
    }

    /// The Settings row under the cursor, as an index into `settings_rows`.
    pub(crate) fn settings_row_index(&self) -> Option<usize> {
        self.underlying_row(
            FilterScope::Settings(self.settings_tab),
            self.settings_cursor,
        )
    }

    /// The underlying row under the cursor of the Devices page (not the chooser).
    pub(crate) fn device_index(&self) -> Option<usize> {
        let len = self.shown_len(FilterScope::Devices, self.devices.len());
        self.device_cursor
            .selected(len)
            .and_then(|shown| self.underlying_row(FilterScope::Devices, shown))
    }

    /// The stamp of `scope`'s list now. Cheap: no labels are built.
    fn source_stamp(&self, scope: FilterScope) -> SourceStamp {
        let (len, newest) = match scope {
            FilterScope::Playlists => (self.playlists.len(), None),
            FilterScope::PlaylistView => (
                self.playlist_view
                    .as_ref()
                    .map_or(0, |view| view.doc.entries().len()),
                None,
            ),
            FilterScope::Radio => (self.stations.len(), None),
            FilterScope::Devices => (self.devices.len(), None),
            FilterScope::Messages => (
                self.toasts.history_len(),
                self.toasts.history().next().map(|e| e.at),
            ),
            FilterScope::Settings(_) => (self.settings_rows.len(), None),
        };
        SourceStamp { len, newest }
    }

    /// The shown label of every row of `scope`'s list, in list order.
    fn scope_labels(&self, scope: FilterScope) -> Vec<String> {
        match scope {
            FilterScope::Playlists => self.playlists.clone(),
            FilterScope::PlaylistView => {
                self.playlist_view.as_ref().map_or_else(Vec::new, |view| {
                    view.doc
                        .entries()
                        .iter()
                        .map(|entry| match &entry.item {
                            Some(item) => queue::item_title(&self.meta, item),
                            None => entry.label(),
                        })
                        .collect()
                })
            }
            FilterScope::Radio => self.stations.iter().map(|s| s.name.clone()).collect(),
            FilterScope::Devices => self.devices.iter().map(devices::device_label).collect(),
            FilterScope::Messages => self.toasts.history().map(|e| e.text.clone()).collect(),
            FilterScope::Settings(_) => self.settings_rows.iter().map(|r| r.label()).collect(),
        }
    }

    /// Builds the kept rows from the typed text. Run when the text or the list changes.
    pub(crate) fn refresh_page_filter(&mut self) {
        let Some(filter) = self.page_filter.as_ref() else {
            return;
        };
        let scope = filter.scope;
        let needle = filter.query.as_str().to_lowercase();
        let labels = self.scope_labels(scope);
        let matches: Vec<usize> = labels
            .iter()
            .enumerate()
            .filter(|(_, label)| label.to_lowercase().contains(&needle))
            .map(|(index, _)| index)
            .collect();
        let stamp = self.source_stamp(scope);
        if let Some(filter) = self.page_filter.as_mut() {
            filter.matches = matches;
            filter.source_stamp = stamp;
            filter.built_for = filter.query.as_str().to_string();
        }
    }

    /// The kept rows are rebuilt only when the text, or the list's stamp, moved since they
    /// were built, so a drawn frame or a key that changes nothing costs a comparison or two.
    /// A list edit that keeps its length refreshes the filter where it happens.
    pub(crate) fn refresh_page_filter_if_stale(&mut self) {
        let Some(filter) = self.page_filter.as_ref() else {
            return;
        };
        let stale = filter.source_stamp != self.source_stamp(filter.scope)
            || filter.built_for != filter.query.as_str();
        if stale {
            self.refresh_page_filter();
        }
    }

    /// After each key or click: a filter whose list is no longer shown is dropped, and
    /// the others are brought up to date with the list.
    pub(crate) fn sync_page_filter(&mut self) {
        let Some(scope) = self.page_filter.as_ref().map(|f| f.scope) else {
            return;
        };
        if self.list_scope() != Some(scope) {
            self.page_filter = None;
            return;
        }
        self.refresh_page_filter_if_stale();
    }

    /// Drops the page's filter: a page opens, closes or is replaced.
    pub(crate) fn drop_page_filter(&mut self) {
        self.page_filter = None;
    }

    /// `/`: opens the prompt on the open page's rows. A kept filter reopens with its text.
    pub(crate) fn open_page_filter(&mut self) {
        let Some(scope) = self.list_scope() else {
            return;
        };
        if self.spotify_login.is_some() {
            return;
        }
        match self.page_filter.as_mut() {
            Some(filter) if filter.scope == scope => filter.editing = true,
            _ => {
                self.page_filter = Some(PageFilter {
                    scope,
                    query: LineEdit::new(),
                    editing: true,
                    matches: Vec::new(),
                    source_stamp: SourceStamp {
                        len: 0,
                        newest: None,
                    },
                    built_for: String::new(),
                });
                self.refresh_page_filter();
                self.cursor_to_first_row(scope);
            }
        }
    }

    /// The cursor goes to the first kept row.
    fn cursor_to_first_row(&mut self, scope: FilterScope) {
        match scope {
            FilterScope::Playlists => self.playlist_cursor.first(),
            FilterScope::PlaylistView => {
                if let Some(view) = self.playlist_view.as_mut() {
                    view.cursor.first();
                }
            }
            FilterScope::Radio => self.station_cursor.first(),
            FilterScope::Devices => self.device_cursor.first(),
            FilterScope::Messages => {
                self.message_cursor.first();
                self.message_h_offset = 0;
            }
            FilterScope::Settings(_) => self.set_settings_cursor(0),
        }
    }

    /// Enter's step: an empty filter is dropped, and a typed one is kept and its prompt closed.
    /// A click while the prompt is open does the same before it acts (M7).
    pub(crate) fn keep_page_filter(&mut self) {
        let empty = self
            .page_filter
            .as_ref()
            .is_none_or(|f| f.query.as_str().is_empty());
        if empty {
            self.page_filter = None;
        } else if let Some(filter) = self.page_filter.as_mut() {
            filter.editing = false;
        }
    }

    /// Keys while the prompt is open: every key is text, except Enter (keep the filter,
    /// or drop it when no text is typed) and Esc (clear it). Ctrl-c still quits.
    pub(crate) fn on_page_filter_key(&mut self, key: KeyEvent) {
        match keymap::action_for(Context::PageFilter, key) {
            Some(Action::KeepFilter) => self.keep_page_filter(),
            Some(Action::ClearFilter) => self.page_filter = None,
            Some(Action::Quit) => self.should_quit = true,
            _ => {
                let Some(filter) = self.page_filter.as_mut() else {
                    return;
                };
                let scope = filter.scope;
                let before = filter.query.as_str().to_owned();
                filter.query.on_key(key);
                if filter.query.as_str() != before {
                    self.refresh_page_filter();
                    self.cursor_to_first_row(scope);
                }
            }
        }
    }

    /// True while the prompt is open over a page with nothing on top of it.
    pub(crate) fn page_filter_takes_keys(&self) -> bool {
        self.modal == Modal::None && self.page_filter.as_ref().is_some_and(|f| f.editing)
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    use super::*;
    use crate::app::test_app;

    fn press(app: &mut App, code: KeyCode) {
        app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    /// Radio with four named stations, the cursor on the first.
    fn radio() -> App {
        let mut app = test_app();
        app.page = Page::Radio;
        app.stations = ["Alpha", "bravo", "ALPHA two", "delta"]
            .iter()
            .map(|name| znicz_core::Station {
                name: (*name).into(),
                url: format!("https://example.com/{name}"),
                art: None,
                cover_search: true,
            })
            .collect();
        app
    }

    fn typed(app: &mut App, text: &str) {
        for c in text.chars() {
            press(app, KeyCode::Char(c));
        }
    }

    #[test]
    fn the_match_ignores_case_and_keeps_the_list_order() {
        let mut app = radio();
        press(&mut app, KeyCode::Char('/'));
        typed(&mut app, "ALPha");
        let filter = app.page_filter.as_ref().expect("the prompt is open");
        assert_eq!(filter.matches, vec![0, 2]);
        assert_eq!(app.station_rows(), 2);
    }

    #[test]
    fn the_cursor_moves_to_the_first_kept_row_and_j_walks_the_kept_rows() {
        let mut app = radio();
        press(&mut app, KeyCode::Char('/'));
        typed(&mut app, "alpha");
        assert_eq!(
            app.selected_station().map(|s| s.name.as_str()),
            Some("Alpha")
        );
        press(&mut app, KeyCode::Enter);
        // Once kept, `j` moves over the two kept rows and wraps.
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(
            app.selected_station().map(|s| s.name.as_str()),
            Some("ALPHA two")
        );
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(
            app.selected_station().map(|s| s.name.as_str()),
            Some("Alpha")
        );
        // Reopened, the kept text is there to edit; typing again moves the cursor to the
        // first match of the new text.
        press(&mut app, KeyCode::Char('/'));
        for _ in 0..5 {
            press(&mut app, KeyCode::Backspace);
        }
        typed(&mut app, "d");
        assert_eq!(
            app.selected_station().map(|s| s.name.as_str()),
            Some("delta")
        );
    }

    #[test]
    fn enter_keeps_the_filter_and_esc_clears_it_first() {
        let mut app = radio();
        press(&mut app, KeyCode::Char('/'));
        typed(&mut app, "bra");
        press(&mut app, KeyCode::Enter);
        let filter = app.page_filter.as_ref().expect("Enter keeps it");
        assert!(!filter.editing);
        assert_eq!(app.station_rows(), 1);
        press(&mut app, KeyCode::Esc);
        assert!(
            app.page_filter.is_none(),
            "the first Esc clears the kept filter"
        );
        assert_eq!(app.page, Page::Radio, "the page stays open");
    }

    #[test]
    fn a_page_switch_drops_the_filter() {
        let mut app = radio();
        press(&mut app, KeyCode::Char('/'));
        typed(&mut app, "alpha");
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('6'));
        assert!(app.page_filter.is_none());
    }

    #[test]
    fn a_new_message_is_filtered_on_the_next_frame_even_with_a_full_history() {
        let mut app = test_app();
        app.page = Page::Messages;
        for i in 0..50 {
            app.toasts.info(format!("old {i}"));
        }
        press(&mut app, KeyCode::Char('/'));
        typed(&mut app, "new");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.message_rows(), 0);
        // The history stays at fifty, so only the newest message's time shows the change.
        app.toasts.info("new one");
        app.refresh_page_filter_if_stale();
        assert_eq!(app.message_rows(), 1);
    }

    #[test]
    fn a_list_change_is_filtered_again_on_the_next_key() {
        let mut app = radio();
        press(&mut app, KeyCode::Char('/'));
        typed(&mut app, "alpha");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.station_rows(), 2);
        app.stations.remove(0);
        press(&mut app, KeyCode::Char('k'));
        assert_eq!(
            app.station_rows(),
            1,
            "the removed row is gone from the kept rows"
        );
    }
}
