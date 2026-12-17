//! `L`: append the selection to a saved playlist. A picker lists the saved
//! playlists and `+ New playlist…`; the selection is the marked rows, or the
//! highlighted row. Lives beside `app.rs` as a second `impl App`.

use crossterm::event::{KeyEvent, KeyModifiers};
use znicz_core::{QueueItem, append_to_saved, sanitize_stem};

use super::{App, Focus, Modal, playlist_stem};
use crate::cursor::Cursor;
use crate::keymap::{self, Action};
use crate::keys::Context;
use crate::line_edit::LineEdit;

/// Which marks a successful add clears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MarkOrigin {
    Library,
    Queue,
    PlaylistView,
}

/// The open picker: what it will append, and where Esc goes back to.
#[derive(Debug)]
pub(crate) struct PlaylistPicker {
    pub(crate) items: Vec<QueueItem>,
    /// The marks the items came from, cleared after a successful add.
    pub(crate) origin: Option<MarkOrigin>,
    /// Rows are the saved playlists, then `+ New playlist…`.
    pub(crate) cursor: Cursor,
    pub(crate) return_to: Modal,
    /// The new playlist's name, while the name prompt is open.
    pub(crate) naming: Option<LineEdit>,
}

impl App {
    /// `L` on the library or the queue, while the focused list is on screen.
    /// Returns whether `key` was `L`.
    pub(super) fn on_add_to_playlist_key(&mut self, key: KeyEvent) -> bool {
        let is_l = keymap::action_for(self.context(), key) == Some(Action::AddToPlaylist);
        if !is_l || !self.marking_list_visible() {
            return false;
        }
        let (items, origin) = if self.focus == Focus::Queue {
            self.queue_selection()
        } else {
            self.library_selection()
        };
        self.open_playlist_picker(items, origin, self.modal);
        true
    }

    /// Opens the picker over `return_to` to append `items`. An empty selection
    /// says so and does not open. The cursor starts on the playlist `L` used last.
    pub(crate) fn open_playlist_picker(
        &mut self,
        items: Vec<QueueItem>,
        origin: Option<MarkOrigin>,
        return_to: Modal,
    ) {
        if items.is_empty() {
            self.toasts.warn("nothing to add");
            return;
        }
        self.reload_playlists();
        let rows = self.picker_rows();
        let start = self
            .last_playlist
            .as_ref()
            .and_then(|name| self.playlists.iter().position(|saved| saved == name))
            .unwrap_or(0);
        let mut cursor = Cursor::new();
        cursor.set(start, rows);
        self.playlist_picker = Some(PlaylistPicker {
            items,
            origin,
            cursor,
            return_to,
            naming: None,
        });
        self.modal = Modal::PlaylistPicker;
    }

    /// The saved playlists, then `+ New playlist…`.
    pub(crate) fn picker_rows(&self) -> usize {
        self.playlists.len() + 1
    }

    /// The library selection: the marked tracks in the order marked, else the
    /// highlighted row (an album or artist means all its tracks).
    fn library_selection(&self) -> (Vec<QueueItem>, Option<MarkOrigin>) {
        if !self.library_marks.is_empty() {
            let items = self
                .library_marks
                .in_marked_order()
                .iter()
                .filter_map(|path| self.library.locate(path))
                .map(|track| QueueItem::file(track.path))
                .collect();
            return (items, Some(MarkOrigin::Library));
        }
        let strip = self.library_strip();
        let items = self
            .library
            .selected_tracks(strip)
            .into_iter()
            .map(|track| QueueItem::file(track.path))
            .collect();
        (items, None)
    }

    /// The queue selection: the marked rows in list order, else the highlighted
    /// row. Streams are rows too.
    fn queue_selection(&mut self) -> (Vec<QueueItem>, Option<MarkOrigin>) {
        let state = self.player.state();
        self.sync_queue_marks(state.queue.revision());
        let queue = state.queue.to_vec();
        if !self.queue_marks.is_empty() {
            let mut indices = self.queue_marks.in_marked_order().to_vec();
            indices.sort_unstable();
            let items = indices
                .into_iter()
                .filter_map(|index| queue.get(index).cloned())
                .collect();
            return (items, Some(MarkOrigin::Queue));
        }
        let items = self
            .queue_cursor
            .selected(queue.len())
            .and_then(|index| queue.get(index).cloned())
            .into_iter()
            .collect();
        (items, None)
    }

    /// Keys while the picker is open. Anything else is ignored, so the list
    /// behind it does not move.
    pub(super) fn on_playlist_picker_key(&mut self, key: KeyEvent) {
        // Ctrl-c quits here, also while the name prompt is open.
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            if keymap::action_for(Context::PlaylistPicker, key) == Some(Action::Quit) {
                self.should_quit = true;
            }
            return;
        }
        if self.picker_naming() {
            self.on_picker_name_key(key);
            return;
        }
        match keymap::action_for(Context::PlaylistPicker, key) {
            Some(Action::Cancel) => self.close_playlist_picker(),
            Some(Action::Confirm) => self.choose_picker_row(),
            Some(Action::MoveUp) => self.step_playlist_picker(-1),
            Some(Action::MoveDown) => self.step_playlist_picker(1),
            Some(Action::First) => self.set_playlist_picker_cursor(0),
            Some(Action::Last) => {
                let last = self.picker_rows().saturating_sub(1);
                self.set_playlist_picker_cursor(last);
            }
            _ => {}
        }
    }

    /// Whether the picker's name prompt is open.
    pub(crate) fn picker_naming(&self) -> bool {
        self.playlist_picker
            .as_ref()
            .is_some_and(|picker| picker.naming.is_some())
    }

    /// Moves the picker's cursor by `delta` rows (keys and the wheel).
    pub(crate) fn step_playlist_picker(&mut self, delta: isize) {
        let rows = self.picker_rows();
        if let Some(picker) = self.playlist_picker.as_mut() {
            picker.cursor.step(delta, rows);
        }
    }

    /// Puts the picker's cursor on row `index` (a click).
    pub(crate) fn set_playlist_picker_cursor(&mut self, index: usize) {
        let rows = self.picker_rows();
        if let Some(picker) = self.playlist_picker.as_mut() {
            picker.cursor.set(index, rows);
        }
    }

    /// Enter on a saved playlist appends to it; Enter on `+ New playlist…` opens the name prompt.
    fn choose_picker_row(&mut self) {
        let rows = self.picker_rows();
        let Some(index) = self
            .playlist_picker
            .as_ref()
            .and_then(|picker| picker.cursor.selected(rows))
        else {
            return;
        };
        match self.playlists.get(index).cloned() {
            Some(name) => self.add_to_playlist(&name, false),
            None => {
                if let Some(picker) = self.playlist_picker.as_mut() {
                    picker.naming = Some(LineEdit::new());
                }
            }
        }
    }

    /// Keys in the name prompt: typing, Enter creates, Esc only closes the prompt.
    fn on_picker_name_key(&mut self, key: KeyEvent) {
        match keymap::action_for(Context::Prompt, key) {
            Some(Action::Cancel) => {
                if let Some(picker) = self.playlist_picker.as_mut() {
                    picker.naming = None;
                }
            }
            Some(Action::Confirm) => self.create_playlist_from_name(),
            _ => {
                if let Some(edit) = self
                    .playlist_picker
                    .as_mut()
                    .and_then(|picker| picker.naming.as_mut())
                {
                    edit.on_key(key);
                }
            }
        }
    }

    /// Enter in the name prompt: the same name rules as Playlists `N`.
    fn create_playlist_from_name(&mut self) {
        let Some(raw) = self
            .playlist_picker
            .as_ref()
            .and_then(|picker| picker.naming.as_ref())
            .map(|edit| edit.as_str().trim().to_string())
        else {
            return;
        };
        if let Err(e) = sanitize_stem(&raw) {
            self.toasts.error(e.to_string());
            return;
        }
        self.add_to_playlist(&raw, true);
    }

    /// Appends the picker's items to `name`. Success toasts, clears the marks
    /// the items came from, and closes the picker. Failure toasts and keeps it open.
    fn add_to_playlist(&mut self, name: &str, create: bool) {
        let Some(picker) = self.playlist_picker.as_ref() else {
            return;
        };
        let result = append_to_saved(&self.playlists_dir, name, &picker.items, create);
        let origin = picker.origin;
        match result {
            Ok(count) => {
                let stem = playlist_stem(name);
                let noun = if count == 1 { "track" } else { "tracks" };
                self.toasts
                    .success(format!("added {count} {noun} to {stem}"));
                self.last_playlist = Some(stem.to_string());
                match origin {
                    Some(MarkOrigin::Library) => self.library_marks.clear(),
                    Some(MarkOrigin::Queue) => self.queue_marks.clear(),
                    Some(MarkOrigin::PlaylistView) => {
                        if let Some(view) = self.playlist_view.as_mut() {
                            view.marks.clear();
                        }
                    }
                    None => {}
                }
                self.close_playlist_picker();
                self.reload_playlists();
                // The view may be the playlist that just grew.
                self.reload_playlist_view();
            }
            Err(e) => self.toasts.error(e.to_string()),
        }
    }

    /// Closes the picker and returns to the modal it was opened from. Nothing is added.
    pub(crate) fn close_playlist_picker(&mut self) {
        if let Some(picker) = self.playlist_picker.take() {
            self.modal = picker.return_to;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use znicz_core::{Command, Document, QueueItem};
    use znicz_library::Library;

    use crate::app::{App, Modal};
    use crate::library_pane::ColumnFocus;
    use crate::toast::Level;

    fn test_player() -> znicz_core::PlayerHandle {
        let (player, _thread) = znicz_core::spawn_player(znicz_core::AudioConfig::default());
        player
    }

    fn track_path(title: &str) -> PathBuf {
        PathBuf::from(format!("/music/{title}.flac"))
    }

    /// How a track's path is written into a playlist: absolute, as
    /// `playlist::file_location` writes it (on Windows `/music/a.flac`
    /// becomes `D:\\music\\a.flac`).
    fn written(title: &str) -> String {
        std::path::absolute(format!("/music/{title}.flac"))
            .unwrap()
            .to_string_lossy()
            .into_owned()
    }

    /// Miles: "Kind of Blue" (a, b, c) and "Sketches" (d, e). Saved playlists go to `dir`.
    fn app_with_albums(dir: &Path) -> App {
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
        app.playlists_dir = dir.to_path_buf();
        app
    }

    /// The albums app with the queue drawer open and `items` queued.
    fn queue_app(dir: &Path, items: Vec<QueueItem>) -> App {
        let mut app = app_with_albums(dir);
        app.player
            .send_blocking(Command::QueueAdd(items))
            .expect("queue add");
        press(&mut app, KeyCode::Char(']'));
        app
    }

    fn press(app: &mut App, code: KeyCode) {
        app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    fn type_text(app: &mut App, text: &str) {
        for c in text.chars() {
            press(app, KeyCode::Char(c));
        }
    }

    fn write_playlist(dir: &Path, file: &str) {
        fs::write(dir.join(file), "#EXTM3U\n").unwrap();
    }

    /// The rows of a saved playlist file, as written.
    fn saved_locations(dir: &Path, file: &str) -> Vec<String> {
        Document::load(&dir.join(file))
            .unwrap()
            .entries()
            .iter()
            .map(|entry| entry.location.clone())
            .collect()
    }

    fn library_marks(app: &App) -> Vec<PathBuf> {
        app.library_marks.in_marked_order().to_vec()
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

    fn toast(app: &App) -> Option<(String, Level)> {
        app.toasts
            .current()
            .map(|toast| (toast.text.clone(), toast.level))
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

    /// A library with `evening` and `morning` saved, and the tracks column focused.
    fn library_with_playlists() -> (tempfile::TempDir, App) {
        let dir = tempfile::tempdir().unwrap();
        write_playlist(dir.path(), "evening.m3u");
        write_playlist(dir.path(), "morning.m3u");
        let mut app = app_with_albums(dir.path());
        app.library.focus_column(ColumnFocus::Tracks);
        (dir, app)
    }

    #[test]
    fn l_on_a_library_track_lists_the_playlists_and_a_new_row() {
        let (_dir, mut app) = library_with_playlists();
        press(&mut app, KeyCode::Char('L'));
        assert_eq!(app.modal, Modal::PlaylistPicker);
        let screen = screen(&mut app);
        assert!(screen.contains("Add to playlist"), "{screen}");
        assert!(screen.contains("evening"), "{screen}");
        assert!(screen.contains("morning"), "{screen}");
        assert!(screen.contains("+ New playlist…"), "{screen}");
    }

    #[test]
    fn enter_appends_the_track_to_the_playlist_closes_and_toasts() {
        let (dir, mut app) = library_with_playlists();
        press(&mut app, KeyCode::Char('L'));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.modal, Modal::None);
        assert_eq!(
            saved_locations(dir.path(), "evening.m3u"),
            vec![written("a")]
        );
        assert_eq!(
            toast(&app),
            Some(("added 1 track to evening".into(), Level::Success))
        );
        assert!(queued_paths(&app).is_empty(), "the queue is unchanged");
    }

    #[test]
    fn marked_tracks_are_added_in_the_order_marked_and_the_marks_clear() {
        let (dir, mut app) = library_with_playlists();
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char('x'));
        press(&mut app, KeyCode::Up);
        press(&mut app, KeyCode::Up);
        press(&mut app, KeyCode::Char('x'));
        assert_eq!(library_marks(&app), vec![track_path("c"), track_path("a")]);
        press(&mut app, KeyCode::Char('L'));
        press(&mut app, KeyCode::Enter);
        assert_eq!(
            saved_locations(dir.path(), "evening.m3u"),
            vec![written("c"), written("a")]
        );
        assert!(library_marks(&app).is_empty());
        assert_eq!(
            toast(&app),
            Some(("added 2 tracks to evening".into(), Level::Success))
        );
    }

    #[test]
    fn a_library_album_row_adds_all_its_tracks() {
        let (dir, mut app) = library_with_playlists();
        app.library.focus_column(ColumnFocus::Albums);
        press(&mut app, KeyCode::Char('L'));
        press(&mut app, KeyCode::Enter);
        assert_eq!(
            saved_locations(dir.path(), "evening.m3u"),
            vec![written("a"), written("b"), written("c")]
        );
    }

    #[test]
    fn the_cursor_starts_on_the_playlist_used_last_in_this_run() {
        let (_dir, mut app) = library_with_playlists();
        press(&mut app, KeyCode::Char('L'));
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('L'));
        let picker = app.playlist_picker.as_ref().expect("picker open");
        assert_eq!(picker.cursor.selected(3), Some(1), "morning");
    }

    #[test]
    fn new_playlist_asks_for_a_name_and_enter_creates_it_with_the_selection() {
        let (dir, mut app) = library_with_playlists();
        press(&mut app, KeyCode::Char('L'));
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Enter);
        assert!(
            app.playlist_picker
                .as_ref()
                .is_some_and(|p| p.naming.is_some()),
            "the name prompt opens"
        );
        type_text(&mut app, "night");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.modal, Modal::None);
        assert_eq!(saved_locations(dir.path(), "night.m3u"), vec![written("a")]);
        assert!(app.playlists.contains(&"night".to_string()));
        assert_eq!(
            toast(&app),
            Some(("added 1 track to night".into(), Level::Success))
        );
    }

    #[test]
    fn a_bad_new_playlist_name_keeps_the_prompt_open_and_writes_nothing() {
        let (dir, mut app) = library_with_playlists();
        press(&mut app, KeyCode::Char('L'));
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Enter);
        type_text(&mut app, "a/b");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.modal, Modal::PlaylistPicker);
        assert!(
            app.playlist_picker
                .as_ref()
                .is_some_and(|p| p.naming.is_some())
        );
        assert_eq!(toast(&app).map(|t| t.1), Some(Level::Error));
        assert!(!dir.path().join("a").exists());
    }

    #[test]
    fn esc_closes_the_picker_adds_nothing_and_keeps_the_marks() {
        let (dir, mut app) = library_with_playlists();
        press(&mut app, KeyCode::Char('x'));
        press(&mut app, KeyCode::Char('L'));
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.modal, Modal::None);
        assert_eq!(library_marks(&app), vec![track_path("a")]);
        assert!(saved_locations(dir.path(), "evening.m3u").is_empty());
        assert!(saved_locations(dir.path(), "morning.m3u").is_empty());
    }

    #[test]
    fn esc_in_the_name_prompt_closes_only_the_prompt() {
        let (_dir, mut app) = library_with_playlists();
        press(&mut app, KeyCode::Char('L'));
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.modal, Modal::PlaylistPicker);
        assert!(
            app.playlist_picker
                .as_ref()
                .is_some_and(|p| p.naming.is_none())
        );
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.modal, Modal::None);
    }

    // Read-only folders are a Unix permission; Windows has no equivalent here.
    #[cfg(unix)]
    #[test]
    fn a_failed_add_toasts_the_error_and_keeps_the_marks() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, mut app) = library_with_playlists();
        press(&mut app, KeyCode::Char('x'));
        // A read-only folder: the save cannot write its temporary file.
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o555)).unwrap();
        press(&mut app, KeyCode::Char('L'));
        press(&mut app, KeyCode::Enter);
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(app.modal, Modal::PlaylistPicker);
        assert_eq!(library_marks(&app), vec![track_path("a")]);
        assert_eq!(toast(&app).map(|t| t.1), Some(Level::Error));
    }

    #[test]
    fn from_the_queue_l_adds_the_highlighted_row_streams_included() {
        let dir = tempfile::tempdir().unwrap();
        write_playlist(dir.path(), "evening.m3u");
        let items = vec![
            QueueItem::file(track_path("a")),
            QueueItem::stream("Jazz FM", "http://radio/jazz"),
            QueueItem::file(track_path("b")),
        ];
        let mut app = queue_app(dir.path(), items);
        app.queue_cursor.set(1, 3);
        press(&mut app, KeyCode::Char('L'));
        press(&mut app, KeyCode::Enter);
        assert_eq!(
            saved_locations(dir.path(), "evening.m3u"),
            vec!["http://radio/jazz"]
        );
        assert_eq!(app.player.state().queue.len(), 3, "the queue is unchanged");
    }

    #[test]
    fn from_the_queue_marked_rows_are_added_in_list_order() {
        let dir = tempfile::tempdir().unwrap();
        write_playlist(dir.path(), "evening.m3u");
        let items = ["a", "b", "c"]
            .iter()
            .map(|t| QueueItem::file(track_path(t)))
            .collect();
        let mut app = queue_app(dir.path(), items);
        // Marked 2 then 0: the list order is 0 then 2.
        app.queue_cursor.set(2, 3);
        press(&mut app, KeyCode::Char('x'));
        app.queue_cursor.set(0, 3);
        press(&mut app, KeyCode::Char('x'));
        press(&mut app, KeyCode::Char('L'));
        press(&mut app, KeyCode::Enter);
        assert_eq!(
            saved_locations(dir.path(), "evening.m3u"),
            vec![written("a"), written("c")]
        );
        assert!(app.queue_marks.is_empty());
        assert_eq!(app.player.state().queue.len(), 3);
    }
}
