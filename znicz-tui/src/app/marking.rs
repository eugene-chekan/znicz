//! Marking rows in the library and the queue: `x` marks, Shift-↑/↓ marks while
//! moving, `X` drops every mark. `a` (library) and `d` (queue) act on the marks
//! when there are any. Lives beside `app.rs` as a second `impl App`.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use znicz_core::Command;
use znicz_library::Track;

use super::{App, Focus, Modal, Page, View};
use crate::footer_hits::FooterLabel;
use crate::keymap::{self, Action};
use crate::marks::Marks;

/// Marks `keys`. With `toggle`, `x` on keys that are all marked unmarks them
/// (an album row unmarks its tracks); Shift-moves only ever add.
pub(super) fn mark_keys<K: Clone + PartialEq>(marks: &mut Marks<K>, keys: Vec<K>, toggle: bool) {
    if toggle && !keys.is_empty() && keys.iter().all(|key| marks.is_marked(key)) {
        for key in keys {
            marks.toggle(key);
        }
    } else {
        marks.mark_all(keys);
    }
}

impl App {
    /// The focused list is on screen and takes keys, so its marks apply. The queue is on
    /// screen while it has focus, on any page; the library's rows only on the Library page.
    pub(super) fn marking_list_visible(&self) -> bool {
        // Spotify mode shows Spotify's browser and queue, not Znicz's lists.
        if self.spotify_mode
            || self.modal != Modal::None
            || self.library.is_typing()
            || self.folder_prompt.is_some()
        {
            return false;
        }
        (self.focus == Focus::Queue && self.queue_open)
            || (self.focus == Focus::Library
                && self.view == View::Browse
                && self.shown_page() == Page::Library)
    }

    /// Queue marks belong to one queue revision: a new one drops them.
    pub(crate) fn sync_queue_marks(&mut self, revision: u64) {
        if self.queue_marks_revision != revision {
            self.queue_marks.clear();
            self.queue_marks_revision = revision;
        }
    }

    /// Drops queue marks made at an older revision before a key is handled. Free
    /// while nothing is marked, so most keys never read the queue for it.
    pub(crate) fn drop_stale_queue_marks(&mut self) {
        if !self.queue_marks.is_empty() {
            let revision = self.player.state().queue.revision();
            self.sync_queue_marks(revision);
        }
    }

    /// `x`, `X` and Shift-↑/↓ while a list is on screen. Returns whether `key` was one of them.
    pub(super) fn on_marking_key(&mut self, key: KeyEvent) -> bool {
        if !self.marking_list_visible() {
            return false;
        }
        // Shift-↑/↓ run the marks; Alt- or Ctrl- chords are other commands.
        let delta = match keymap::action_for(self.context(), key) {
            Some(Action::ExtendMarkUp) => -1,
            Some(Action::ExtendMarkDown) => 1,
            Some(Action::Mark) => {
                self.mark_row(true);
                return true;
            }
            Some(Action::DropMarks) => {
                self.clear_focused_marks_now();
                return true;
            }
            _ => return false,
        };
        // The run: mark where the cursor is, move, mark where it lands.
        self.mark_row(false);
        self.step(delta);
        self.mark_row(false);
        true
    }

    /// Marks the row under the cursor; the library row's tracks when it is an album or artist.
    fn mark_row(&mut self, toggle: bool) {
        if self.focus == Focus::Queue {
            let state = self.player.state();
            self.sync_queue_marks(state.queue.revision());
            if let Some(index) = self.queue_cursor.selected(state.queue.len()) {
                mark_keys(&mut self.queue_marks, vec![index], toggle);
            }
        } else {
            let strip = self.library_strip();
            let paths = self
                .library
                .selected_tracks(strip)
                .into_iter()
                .map(|track| track.path)
                .collect();
            mark_keys(&mut self.library_marks, paths, toggle);
        }
    }

    /// `X`: drops every mark in the focused list.
    fn clear_focused_marks_now(&mut self) {
        if self.focus == Focus::Queue {
            self.queue_marks.clear();
        } else {
            self.library_marks.clear();
        }
    }

    /// Esc: clears the focused list's marks. Returns whether there were any, so Esc
    /// stops there.
    pub(super) fn clear_marks_on_esc(&mut self) -> bool {
        if !self.marking_list_visible() {
            return false;
        }
        if self.focus == Focus::Queue {
            let state = self.player.state();
            self.sync_queue_marks(state.queue.revision());
        }
        let had_marks = match self.focus {
            Focus::Queue => !self.queue_marks.is_empty(),
            Focus::Library | Focus::Sidebar => !self.library_marks.is_empty(),
        };
        self.clear_focused_marks_now();
        had_marks
    }

    /// `a` in the library with marks: the marked tracks in the order they were
    /// marked. The marks clear. `None` when nothing is marked.
    pub(super) fn take_marked_tracks(&mut self) -> Option<Vec<Track>> {
        if self.library_marks.is_empty() {
            return None;
        }
        let paths = self.library_marks.in_marked_order().to_vec();
        self.library_marks.clear();
        Some(
            paths
                .iter()
                .filter_map(|path| self.library.locate(path))
                .collect(),
        )
    }

    /// `d` in the queue with marks: removes the marked rows in one revision. Returns
    /// false when nothing is marked, so the caller removes the row under the cursor.
    pub(super) fn remove_marked_rows(&mut self) -> bool {
        let state = self.player.state();
        self.sync_queue_marks(state.queue.revision());
        if self.queue_marks.is_empty() {
            return false;
        }
        let mut indices = self.queue_marks.in_marked_order().to_vec();
        indices.sort_unstable();
        let count = indices.len();
        self.queue_marks.clear();
        let message = match count {
            1 => "removed from queue".to_string(),
            n => format!("removed {n} from queue"),
        };
        self.apply(Command::QueueRemoveMany(indices), Some(message));
        let len = self.player.state().queue.len();
        self.queue_cursor.clamp(len);
        true
    }

    /// The footer's `N marked · X clear`, while the focused list has marks.
    pub(crate) fn marks_footer(&self) -> Option<FooterLabel> {
        // The open playlist's own marks, unless the queue has focus: its marks are the queue's.
        if self.modal == Modal::None
            && self.shown_page() == Page::Playlists
            && self.focus != Focus::Queue
        {
            return self.playlist_view_marks_footer();
        }
        if !self.marking_list_visible() {
            return None;
        }
        let count = match self.focus {
            Focus::Queue => self.queue_marks.len(),
            Focus::Library | Focus::Sidebar => self.library_marks.len(),
        };
        (count > 0).then(|| FooterLabel {
            text: format!("{count} marked · X clear"),
            key: KeyEvent::new(KeyCode::Char('X'), KeyModifiers::NONE),
            badge: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use znicz_core::{Command, QueueItem};
    use znicz_library::Library;

    use crate::app::{App, Page, View};
    use crate::library_pane::ColumnFocus;

    fn test_player() -> znicz_core::PlayerHandle {
        let (player, _thread) = znicz_core::spawn_player(znicz_core::AudioConfig::default());
        player
    }

    fn track_path(title: &str) -> PathBuf {
        PathBuf::from(format!("/music/{title}.flac"))
    }

    /// Miles: "Kind of Blue" (a, b, c) and "Sketches" (d, e).
    fn app_with_albums() -> App {
        let mut library = Library::open_in_memory().unwrap();
        for (title, album) in [
            ("a", "Kind of Blue"),
            ("b", "Kind of Blue"),
            ("c", "Kind of Blue"),
            ("d", "Sketches"),
            ("e", "Sketches"),
        ] {
            library
                .upsert_track_for_test(
                    Path::new(&format!("/music/{title}.flac")),
                    title,
                    Some("Miles".into()),
                    Some(album.into()),
                    None,
                )
                .unwrap();
        }
        let mut app = App::with_library(test_player(), Some(library));
        app.list_width = 100;
        app.list_height = 28;
        app
    }

    /// The albums app with the queue drawer open and `titles` queued.
    fn queue_app(titles: &[&str]) -> App {
        let mut app = app_with_albums();
        let items = titles
            .iter()
            .map(|title| QueueItem::file(track_path(title)))
            .collect();
        app.player.send_blocking(Command::QueueAdd(items)).unwrap();
        press(&mut app, KeyCode::Char(']'));
        app
    }

    fn press(app: &mut App, code: KeyCode) {
        app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    fn shift(app: &mut App, code: KeyCode) {
        app.on_key(KeyEvent::new(code, KeyModifiers::SHIFT));
    }

    fn library_marks(app: &App) -> Vec<PathBuf> {
        app.library_marks.in_marked_order().to_vec()
    }

    fn queue_marks(app: &App) -> Vec<usize> {
        app.queue_marks.in_marked_order().to_vec()
    }

    fn queued_paths(app: &App) -> Vec<PathBuf> {
        app.player
            .state()
            .queue
            .to_vec()
            .iter()
            .filter_map(|item| item.as_path().map(Path::to_path_buf))
            .collect()
    }

    /// The whole screen as text, one line per row.
    fn screen(app: &mut App) -> String {
        let state = app.player.state();
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
        terminal
            .draw(|frame| crate::views::render(frame, app, &state))
            .unwrap();
        let buffer = terminal.backend().buffer();
        let width = buffer.area.width as usize;
        buffer
            .content()
            .chunks(width)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn queue_marks_work_in_stage_over_a_page() {
        let mut app = queue_app(&["a", "b", "c"]);
        press(&mut app, KeyCode::Char('3'));
        press(&mut app, KeyCode::Char('i'));
        assert_eq!(app.view, View::Stage);
        assert_eq!(app.page, Page::Radio, "the page is hidden under Stage");
        press(&mut app, KeyCode::Char(']'));
        press(&mut app, KeyCode::Char('x'));
        assert_eq!(queue_marks(&app), vec![0]);
        press(&mut app, KeyCode::Char('L'));
        assert!(
            app.playlist_picker.is_some(),
            "L opens the picker for the marked queue row"
        );
    }

    #[test]
    fn x_marks_a_track_and_x_again_unmarks_it() {
        let mut app = app_with_albums();
        app.library.focus_column(ColumnFocus::Tracks);
        press(&mut app, KeyCode::Char('x'));
        assert_eq!(library_marks(&app), vec![track_path("a")]);
        press(&mut app, KeyCode::Char('x'));
        assert!(app.library_marks.is_empty());
    }

    #[test]
    fn spotify_mode_leaves_znicz_marks_alone() {
        let mut app = app_with_albums();
        app.library.focus_column(ColumnFocus::Tracks);
        app.spotify_mode = true;
        assert!(!app.marking_list_visible());
        app.spotify_mode = false;
        assert!(app.marking_list_visible());
    }

    #[test]
    fn x_on_an_album_marks_all_its_tracks() {
        let mut app = app_with_albums();
        app.library.focus_column(ColumnFocus::Albums);
        press(&mut app, KeyCode::Char('x'));
        let mut marked = library_marks(&app);
        marked.sort();
        assert_eq!(
            marked,
            vec![track_path("a"), track_path("b"), track_path("c")]
        );
    }

    #[test]
    fn shift_down_twice_marks_three_tracks_and_stops_on_the_third() {
        let mut app = app_with_albums();
        app.library.focus_column(ColumnFocus::Tracks);
        shift(&mut app, KeyCode::Down);
        shift(&mut app, KeyCode::Down);
        assert_eq!(
            library_marks(&app),
            vec![track_path("a"), track_path("b"), track_path("c")]
        );
        assert_eq!(app.library.selected_track_index(), Some(2));
    }

    #[test]
    fn marks_survive_moving_to_another_album_and_marking_there_adds_to_them() {
        let mut app = app_with_albums();
        app.library.focus_column(ColumnFocus::Tracks);
        press(&mut app, KeyCode::Char('x'));
        app.library.focus_column(ColumnFocus::Albums);
        press(&mut app, KeyCode::Down);
        app.library.focus_column(ColumnFocus::Tracks);
        press(&mut app, KeyCode::Char('x'));
        assert_eq!(library_marks(&app), vec![track_path("a"), track_path("d")]);
    }

    #[test]
    fn a_with_marks_queues_them_in_the_order_marked_and_clears_them() {
        let mut app = app_with_albums();
        app.library.focus_column(ColumnFocus::Tracks);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char('x'));
        press(&mut app, KeyCode::Up);
        press(&mut app, KeyCode::Up);
        press(&mut app, KeyCode::Char('x'));
        press(&mut app, KeyCode::Char('a'));
        assert_eq!(queued_paths(&app), vec![track_path("c"), track_path("a")]);
        assert!(app.library_marks.is_empty());
    }

    #[test]
    fn a_without_marks_queues_the_highlighted_track() {
        let mut app = app_with_albums();
        app.library.focus_column(ColumnFocus::Tracks);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char('a'));
        assert_eq!(queued_paths(&app), vec![track_path("b")]);
    }

    #[test]
    fn capital_x_clears_every_library_mark() {
        let mut app = app_with_albums();
        app.library.focus_column(ColumnFocus::Tracks);
        press(&mut app, KeyCode::Char('x'));
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char('x'));
        press(&mut app, KeyCode::Char('X'));
        assert!(app.library_marks.is_empty());
    }

    #[test]
    fn esc_with_library_marks_clears_them_and_keeps_the_level() {
        let mut app = app_with_albums();
        app.library.focus_column(ColumnFocus::Albums);
        press(&mut app, KeyCode::Char('x'));
        press(&mut app, KeyCode::Esc);
        assert!(app.library_marks.is_empty());
        assert_eq!(app.library.column_focus(), ColumnFocus::Albums);
    }

    #[test]
    fn queue_x_and_shift_down_mark_rows() {
        let mut app = queue_app(&["a", "b", "c"]);
        press(&mut app, KeyCode::Char('x'));
        shift(&mut app, KeyCode::Down);
        assert_eq!(queue_marks(&app), vec![0, 1]);
        assert_eq!(app.queue_cursor.selected(3), Some(1));
    }

    #[test]
    fn d_with_queue_marks_removes_them_in_one_go() {
        let mut app = queue_app(&["a", "b", "c"]);
        press(&mut app, KeyCode::Char('x'));
        shift(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char('d'));
        assert_eq!(queued_paths(&app), vec![track_path("c")]);
        assert!(app.queue_marks.is_empty());
    }

    #[test]
    fn a_queue_change_made_elsewhere_clears_the_queue_marks_on_the_next_key() {
        let mut app = queue_app(&["a", "b"]);
        press(&mut app, KeyCode::Char('x'));
        app.player
            .send_blocking(Command::QueueAdd(vec![QueueItem::file(track_path("c"))]))
            .unwrap();
        press(&mut app, KeyCode::Down);
        assert!(app.queue_marks.is_empty());
    }

    #[test]
    fn a_queue_change_made_elsewhere_clears_the_queue_marks_on_the_next_draw() {
        let mut app = queue_app(&["a", "b"]);
        press(&mut app, KeyCode::Char('x'));
        app.player
            .send_blocking(Command::QueueAdd(vec![QueueItem::file(track_path("c"))]))
            .unwrap();
        screen(&mut app);
        assert!(app.queue_marks.is_empty());
    }

    #[test]
    fn capital_x_clears_the_queue_marks() {
        let mut app = queue_app(&["a", "b"]);
        press(&mut app, KeyCode::Char('x'));
        press(&mut app, KeyCode::Char('X'));
        assert!(app.queue_marks.is_empty());
    }

    #[test]
    fn modified_keys_do_not_mark_clear_or_move_the_run() {
        let mut app = queue_app(&["a", "b", "c"]);
        press(&mut app, KeyCode::Char('x'));
        app.on_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::ALT));
        assert_eq!(queue_marks(&app), vec![0], "Alt-x must not toggle a mark");
        app.on_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::CONTROL));
        assert_eq!(queue_marks(&app), vec![0], "Ctrl-x must not toggle a mark");
        app.on_key(KeyEvent::new(KeyCode::Char('X'), KeyModifiers::ALT));
        assert_eq!(queue_marks(&app), vec![0], "Alt-X must not clear marks");
        app.on_key(KeyEvent::new(
            KeyCode::Down,
            KeyModifiers::ALT | KeyModifiers::SHIFT,
        ));
        assert_eq!(queue_marks(&app), vec![0], "Alt-Shift-Down must not run");
    }

    #[test]
    fn esc_with_queue_marks_clears_them_and_a_second_esc_closes_the_queue() {
        let mut app = queue_app(&["a", "b"]);
        press(&mut app, KeyCode::Char('x'));
        press(&mut app, KeyCode::Esc);
        assert!(app.queue_marks.is_empty());
        assert!(app.queue_open, "the first Esc only clears the marks");
        press(&mut app, KeyCode::Esc);
        assert!(!app.queue_open);
    }

    #[test]
    fn the_footer_says_how_many_rows_are_marked() {
        let mut app = app_with_albums();
        app.library.focus_column(ColumnFocus::Tracks);
        press(&mut app, KeyCode::Char('x'));
        assert!(screen(&mut app).contains("1 marked · X clear"));
    }

    #[test]
    fn a_marked_library_track_shows_a_dot() {
        let mut app = app_with_albums();
        app.library.focus_column(ColumnFocus::Tracks);
        assert!(!screen(&mut app).contains('●'));
        press(&mut app, KeyCode::Char('x'));
        assert!(screen(&mut app).contains('●'));
    }

    #[test]
    fn a_marked_queue_row_shows_a_dot() {
        let mut app = queue_app(&["a", "b"]);
        press(&mut app, KeyCode::Char('x'));
        assert!(screen(&mut app).contains('●'));
    }

    #[test]
    fn a_marked_playing_queue_row_shows_the_dot_and_the_status_symbol() {
        let mut app = queue_app(&["a", "b"]);
        press(&mut app, KeyCode::Char('x'));
        let state = app.player.state();
        assert_eq!(state.queue_position, 0);
        let symbol = match state.status {
            znicz_core::PlaybackStatus::Playing => "▶",
            znicz_core::PlaybackStatus::Paused => "❚❚",
            znicz_core::PlaybackStatus::Stopped => "■",
        };
        let screen = screen(&mut app);
        let row = screen
            .lines()
            .find(|line| line.contains('●'))
            .unwrap_or_else(|| panic!("no marked row:\n{screen}"));
        // Gutter holds the status symbol, then the dot sits right before the title.
        assert!(row.contains(&format!("{symbol} ● a")), "{row:?}");
    }
}
