//! The Playlists page's playlist view: `l` opens a saved playlist's rows,
//! where `d` deletes, Alt-↑/↓ moves, Enter plays, `a` queues and `L` adds to
//! another playlist. Marks work as in the library and the queue. Lives beside
//! `app.rs` as a second `impl App`.

use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::widgets::ListState;
use znicz_core::{Command, Document, QueueItem, saved_path};

use super::marking::mark_keys;
use super::page_filter::FilterScope;
use super::playlist_picker::MarkOrigin;
use super::{App, Modal};
use crate::cursor::Cursor;
use crate::footer_hits::FooterLabel;
use crate::keymap::{self, Action};
use crate::marks::Marks;

/// The playlist the Playlists page is showing the rows of.
pub(crate) struct PlaylistView {
    /// The name as the list shows it: the title of the view.
    pub(crate) name: String,
    /// The file the rows are saved to.
    pub(crate) path: PathBuf,
    /// The rows as the file holds them. Edits change this and then save it.
    pub(crate) doc: Document,
    pub(crate) cursor: Cursor,
    /// Row indices (into `doc`). Every edit clears them.
    pub(crate) marks: Marks<usize>,
    pub(crate) list_state: ListState,
}

impl App {
    /// The cursor the Playlists page moves: the view's rows while a view is
    /// open, else the list of names.
    pub(crate) fn playlists_cursor_mut(&mut self) -> &mut Cursor {
        match self.playlist_view.as_mut() {
            Some(view) => &mut view.cursor,
            None => &mut self.playlist_cursor,
        }
    }

    /// How many rows the Playlists page's cursor moves over: the kept rows while `/`
    /// filters the view or the list.
    pub(crate) fn playlists_rows(&self) -> usize {
        match &self.playlist_view {
            Some(view) => self.shown_len(FilterScope::PlaylistView, view.doc.entries().len()),
            None => self.shown_len(FilterScope::Playlists, self.playlists.len()),
        }
    }

    /// The underlying row under the open view's cursor.
    pub(crate) fn view_cursor_row(&self) -> Option<usize> {
        let view = self.playlist_view.as_ref()?;
        let len = self.shown_len(FilterScope::PlaylistView, view.doc.entries().len());
        let shown = view.cursor.selected(len)?;
        self.underlying_row(FilterScope::PlaylistView, shown)
    }

    /// `l` on the list of names: opens the highlighted playlist's rows.
    pub(super) fn open_playlist_view(&mut self) {
        let Some(name) = self.selected_playlist_name() else {
            return;
        };
        let Some(path) = saved_path(&self.playlists_dir, &name) else {
            self.toasts.error(format!("no playlist named {name}"));
            return;
        };
        match Document::load(&path) {
            Ok(doc) => {
                self.playlist_view = Some(PlaylistView {
                    name,
                    path,
                    doc,
                    cursor: Cursor::new(),
                    marks: Marks::default(),
                    list_state: ListState::default(),
                });
            }
            Err(e) => self.toasts.error(e.to_string()),
        }
    }

    /// Keys while the view is open. Returns whether `key` was one of them;
    /// movement keys fall through to the page's usual cursor.
    pub(super) fn on_playlist_view_key(&mut self, key: KeyEvent) -> bool {
        let Some(action) = keymap::action_for(self.context(), key) else {
            return false;
        };
        match action {
            Action::PlaylistRowPlay => self.play_view_row(),
            Action::AddToQueue => self.queue_view_rows(),
            Action::AddAllToQueue => self.queue_all_view_rows(),
            Action::JumpToPlaying => self.jump_view_to_playing(),
            // `h` is Esc here: it clears a kept filter first, then drops the marks, else closes the view.
            Action::Back => {
                if !self.clear_kept_page_filter() {
                    self.on_playlist_view_esc();
                }
            }
            Action::AddToPlaylist => self.picker_from_view(),
            Action::PlaylistRowDelete => self.delete_view_rows(),
            Action::MoveRowUp => self.move_view_row(-1),
            Action::MoveRowDown => self.move_view_row(1),
            Action::Mark => self.mark_view_row(true),
            Action::DropMarks => self.clear_view_marks(),
            Action::ExtendMarkUp => self.run_view_marks(-1),
            Action::ExtendMarkDown => self.run_view_marks(1),
            _ => return false,
        }
        true
    }

    /// Esc while the view is open: drops its marks, else closes the view.
    /// Always handles Esc, so the page itself is not closed by it.
    pub(super) fn on_playlist_view_esc(&mut self) -> bool {
        let Some(view) = self.playlist_view.as_mut() else {
            return false;
        };
        if view.marks.is_empty() {
            self.playlist_view = None;
        } else {
            view.marks.clear();
        }
        true
    }

    /// The rows an action acts on: the marked rows in list order, else the
    /// cursor's row. Empty when the playlist has no rows.
    fn view_selection(&self) -> Vec<usize> {
        let Some(view) = self.playlist_view.as_ref() else {
            return Vec::new();
        };
        let len = view.doc.entries().len();
        if !view.marks.is_empty() {
            // Only the marked rows the filter shows: a hidden mark waits until it is shown.
            let shown = self.shown_rows(FilterScope::PlaylistView, len);
            return view.marks.in_list_order(&shown);
        }
        self.view_cursor_row().into_iter().collect()
    }

    /// The present rows among `rows`, as queue items in the order given.
    fn present_items(&self, rows: &[usize]) -> Vec<QueueItem> {
        let Some(view) = self.playlist_view.as_ref() else {
            return Vec::new();
        };
        let entries = view.doc.entries();
        rows.iter()
            .filter_map(|&row| entries.get(row)?.item.clone())
            .collect()
    }

    /// Enter: the queue becomes the playlist's present rows, playing from the
    /// cursor's row. A missing row plays nothing.
    fn play_view_row(&mut self) {
        let Some(row) = self.view_cursor_row() else {
            return;
        };
        let Some(view) = self.playlist_view.as_ref() else {
            return;
        };
        let entries = view.doc.entries();
        if entries[row].item.is_none() {
            self.toasts.warn("missing file");
            return;
        }
        let items: Vec<QueueItem> = entries.iter().filter_map(|e| e.item.clone()).collect();
        let position = entries[..row].iter().filter(|e| e.item.is_some()).count();
        let name = view.name.clone();
        let played = self
            .player
            .send_blocking(Command::ReplaceQueue { items, position })
            .and_then(|()| self.player.send_blocking(Command::QueuePlayIndex(position)));
        match played {
            Ok(()) => self.toasts.success(format!("playing {name}")),
            Err(e) => self.toasts.error(e.to_string()),
        }
    }

    /// `J`: the cursor moves to the playing row, or says it is not in this playlist.
    fn jump_view_to_playing(&mut self) {
        let state = self.player.state();
        let playing = state.queue.get(state.queue_position);
        let Some(view) = self.playlist_view.as_ref() else {
            return;
        };
        let entries = view.doc.entries();
        let row = playing.and_then(|item| {
            entries
                .iter()
                .position(|entry| entry.item.as_ref() == Some(item))
        });
        let Some(row) = row else {
            self.toasts.info("playing track is not in this playlist");
            return;
        };
        // A row the kept rows hide is shown by dropping the filter, so the jump lands.
        if self.shown_row(FilterScope::PlaylistView, row).is_none() {
            self.drop_page_filter();
        }
        let shown = self.shown_row(FilterScope::PlaylistView, row);
        let len = self.playlists_rows();
        if let (Some(shown), Some(view)) = (shown, self.playlist_view.as_mut()) {
            view.cursor.set(shown, len);
        }
    }

    /// `A`: appends every present row of the open playlist to the queue, marks or not.
    fn queue_all_view_rows(&mut self) {
        let Some(view) = self.playlist_view.as_ref() else {
            return;
        };
        // Every row the list shows: all of them, or the kept rows while `/` filters it.
        let rows = self.shown_rows(FilterScope::PlaylistView, view.doc.entries().len());
        if rows.is_empty() {
            return;
        }
        self.queue_rows(&rows);
    }

    /// `a`: appends the selection's present rows to the queue, without playing.
    fn queue_view_rows(&mut self) {
        let rows = self.view_selection();
        self.queue_rows(&rows);
    }

    /// Appends the present rows among `rows` to the queue, in the order given.
    fn queue_rows(&mut self, rows: &[usize]) {
        let items = self.present_items(rows);
        if items.is_empty() {
            self.toasts.warn("missing file");
            return;
        }
        let added = match items.len() {
            1 => "1 track".to_string(),
            n => format!("{n} tracks"),
        };
        let name = self
            .playlist_view
            .as_ref()
            .map(|view| view.name.clone())
            .unwrap_or_default();
        match self.player.send_blocking(Command::QueueAdd(items)) {
            Ok(()) => {
                self.toasts.success(format!("added {added} from {name}"));
                if let Some(view) = self.playlist_view.as_mut() {
                    view.marks.clear();
                }
            }
            Err(e) => self.toasts.error(e.to_string()),
        }
    }

    /// `L`: the picker, with the selection's present rows. Returns to this view.
    fn picker_from_view(&mut self) {
        let rows = self.view_selection();
        let items = self.present_items(&rows);
        if items.is_empty() {
            self.toasts.warn("missing file");
            return;
        }
        self.open_playlist_picker(items, Some(MarkOrigin::PlaylistView), Modal::None);
    }

    /// `d`: deletes the selection's rows and saves at once.
    fn delete_view_rows(&mut self) {
        if !self.playlist_view_is_current() {
            return;
        }
        let mut rows = self.view_selection();
        if rows.is_empty() {
            return;
        }
        // Remove from the bottom up so the earlier indices stay right.
        rows.sort_unstable();
        let count = rows.len();
        if let Some(view) = self.playlist_view.as_mut() {
            for row in rows.into_iter().rev() {
                view.doc.remove(row);
            }
        }
        let message = match count {
            1 => "deleted 1 row".to_string(),
            n => format!("deleted {n} rows"),
        };
        self.save_playlist_view(Some(message));
    }

    /// Alt-↑/↓: moves the cursor's row by `delta` and saves at once. The cursor
    /// goes with the row. At either end, nothing happens.
    fn move_view_row(&mut self, delta: isize) {
        if !self.playlist_view_is_current() {
            return;
        }
        // The move is in the saved order, so a neighbour the filter hides still counts.
        let Some(from) = self.view_cursor_row() else {
            return;
        };
        let Some(view) = self.playlist_view.as_mut() else {
            return;
        };
        let len = view.doc.entries().len();
        let Some(to) = from.checked_add_signed(delta).filter(|to| *to < len) else {
            return;
        };
        view.doc.move_row(from, to);
        self.save_playlist_view(None);
        // The row moved: the kept rows are built again and the cursor follows the row.
        self.refresh_page_filter();
        let shown_len = self.playlists_rows();
        if let (Some(shown), Some(view)) = (
            self.shown_row(FilterScope::PlaylistView, to),
            self.playlist_view.as_mut(),
        ) {
            view.cursor.set(shown, shown_len);
        }
    }

    /// Before an edit: true when the file is as the view last read or wrote
    /// it. Changed elsewhere (the CLI, MCP, a text editor), the view reloads
    /// and the edit is not made, since its rows may no longer be the same.
    fn playlist_view_is_current(&mut self) -> bool {
        let changed = self
            .playlist_view
            .as_ref()
            .is_some_and(|view| view.doc.changed_on_disk());
        if changed {
            self.reload_playlist_view();
            self.toasts.warn("playlist changed elsewhere; reloaded");
        }
        !changed
    }

    /// Writes the document. A failed write toasts the error and reloads the
    /// file, so the view shows what is on disk. Every edit clears the marks.
    fn save_playlist_view(&mut self, success: Option<String>) {
        let Some(view) = self.playlist_view.as_mut() else {
            return;
        };
        view.marks.clear();
        match view.doc.save() {
            Ok(()) => {
                if let Some(message) = success {
                    self.toasts.success(message);
                }
            }
            Err(e) => {
                self.toasts.error(e.to_string());
                self.reload_playlist_view();
            }
        }
    }

    /// Re-reads the open view's file (after an edit fails, or after `L` adds to
    /// it from elsewhere). If the file cannot be read, the view closes.
    pub(crate) fn reload_playlist_view(&mut self) {
        let Some(view) = self.playlist_view.as_ref() else {
            return;
        };
        match Document::load(&view.path) {
            Ok(doc) => {
                if let Some(view) = self.playlist_view.as_mut() {
                    view.doc = doc;
                    view.marks.clear();
                    let len = view.doc.entries().len();
                    view.cursor.clamp(len);
                }
                self.refresh_page_filter();
            }
            Err(e) => {
                self.toasts.error(e.to_string());
                self.playlist_view = None;
            }
        }
    }

    /// `x` on the cursor's row (`toggle`), or Shift-↑/↓ moving with marks.
    fn mark_view_row(&mut self, toggle: bool) {
        let Some(row) = self.view_cursor_row() else {
            return;
        };
        if let Some(view) = self.playlist_view.as_mut() {
            mark_keys(&mut view.marks, vec![row], toggle);
        }
    }

    /// Shift-↑/↓: marks where the cursor is, moves, and marks where it lands.
    fn run_view_marks(&mut self, delta: isize) {
        self.mark_view_row(false);
        self.step(delta);
        self.mark_view_row(false);
    }

    /// `X`: drops every mark in the view.
    fn clear_view_marks(&mut self) {
        if let Some(view) = self.playlist_view.as_mut() {
            view.marks.clear();
        }
    }

    /// The footer's `N marked · X clear`, while the view has marks.
    pub(crate) fn playlist_view_marks_footer(&self) -> Option<FooterLabel> {
        let count = self.playlist_view.as_ref()?.marks.len();
        (count > 0).then(|| FooterLabel {
            text: format!("{count} marked · X clear"),
            key: KeyEvent::new(KeyCode::Char('X'), KeyModifiers::NONE),
            badge: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::buffer::Buffer;
    use znicz_core::{Command, PlaybackStatus, QueueItem};
    use znicz_library::Library;

    use crate::app::{App, Modal, Page};
    use crate::theme;
    use crate::toast::Level;

    fn test_player() -> znicz_core::PlayerHandle {
        let (player, _thread) = znicz_core::spawn_player(znicz_core::AudioConfig::default());
        player
    }

    /// A real (empty-ish) file under `root/music`, returned as an absolute path.
    fn track(root: &Path, title: &str) -> String {
        let music = root.join("music");
        fs::create_dir_all(&music).unwrap();
        let path = music.join(format!("{title}.flac"));
        fs::write(&path, b"x").unwrap();
        path.to_string_lossy().into_owned()
    }

    /// Writes `root/playlists/<file>` with `#EXTM3U` and `body` after it.
    fn write_playlist(root: &Path, file: &str, body: &str) {
        let dir = root.join("playlists");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(file), format!("#EXTM3U\n{body}")).unwrap();
    }

    fn playlist_text(root: &Path, file: &str) -> String {
        fs::read_to_string(root.join("playlists").join(file)).unwrap()
    }

    /// An app whose saved playlists live in `root/playlists`.
    fn app_in(root: &Path) -> App {
        let library = Library::open_in_memory().unwrap();
        let mut app = App::with_library(test_player(), Some(library));
        app.list_width = 100;
        app.list_height = 28;
        app.playlists_dir = root.join("playlists");
        app
    }

    fn press(app: &mut App, code: KeyCode) {
        app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    fn shift(app: &mut App, code: KeyCode) {
        app.on_key(KeyEvent::new(code, KeyModifiers::SHIFT));
    }

    fn alt(app: &mut App, code: KeyCode) {
        app.on_key(KeyEvent::new(code, KeyModifiers::ALT));
    }

    /// `2` then `l` on the first playlist, the usual way in.
    fn open_view(app: &mut App) {
        press(app, KeyCode::Char('2'));
        press(app, KeyCode::Char('l'));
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
        let buffer = draw(app);
        buffer
            .content()
            .chunks(buffer.area.width as usize)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn draw(app: &mut App) -> Buffer {
        let state = app.player.state();
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
        terminal
            .draw(|frame| crate::views::render(frame, app, &state))
            .unwrap();
        terminal.backend().buffer().clone()
    }

    /// Character column of `needle` in `line`, counting characters not bytes.
    fn column_of(line: &str, needle: &str) -> Option<usize> {
        let at = line.find(needle)?;
        Some(line[..at].chars().count())
    }

    #[test]
    fn l_opens_the_highlighted_playlist_and_esc_steps_back_then_closes() {
        let root = tempfile::tempdir().unwrap();
        let alpha = track(root.path(), "alpha");
        write_playlist(root.path(), "evening.m3u", &format!("{alpha}\n"));
        let mut app = app_in(root.path());

        open_view(&mut app);
        let shown = screen(&mut app);
        assert_eq!(app.page, Page::Playlists);
        assert!(shown.contains("evening"), "title shows the name:\n{shown}");
        assert!(shown.contains("alpha"), "rows are listed:\n{shown}");

        press(&mut app, KeyCode::Esc);
        let list = screen(&mut app);
        assert_eq!(app.page, Page::Playlists, "first Esc stays on the page");
        assert!(
            !list.contains("alpha"),
            "back to the list of names:\n{list}"
        );

        press(&mut app, KeyCode::Esc);
        assert_eq!(app.page, Page::Library, "second Esc returns to the Library");
    }

    #[test]
    fn d_deletes_the_row_and_leaves_every_other_line_as_written() {
        let root = tempfile::tempdir().unwrap();
        let a = track(root.path(), "alpha");
        let b = track(root.path(), "beta");
        write_playlist(
            root.path(),
            "evening.m3u",
            &format!("# side A\n{a}\n#EXTINF:-1,Jazz FM\nhttp://radio/jazz\n{b}\n# end\n"),
        );
        let mut app = app_in(root.path());

        open_view(&mut app);
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('d'));

        // The stream row is the second row: one `j` from the first.
        assert_eq!(
            playlist_text(root.path(), "evening.m3u"),
            format!("#EXTM3U\n# side A\n{a}\n{b}\n# end\n")
        );
    }

    #[test]
    fn an_edit_after_a_change_elsewhere_reloads_instead() {
        let root = tempfile::tempdir().unwrap();
        let a = track(root.path(), "alpha");
        let b = track(root.path(), "beta");
        write_playlist(root.path(), "evening.m3u", &format!("{a}\n"));
        let mut app = app_in(root.path());
        open_view(&mut app);

        // The CLI appends while the view is open.
        write_playlist(root.path(), "evening.m3u", &format!("{a}\n{b}\n"));
        press(&mut app, KeyCode::Char('d'));

        assert_eq!(
            playlist_text(root.path(), "evening.m3u"),
            format!("#EXTM3U\n{a}\n{b}\n"),
            "nothing deleted, the appended row kept"
        );
        assert_eq!(
            toast(&app).map(|t| t.0),
            Some("playlist changed elsewhere; reloaded".to_string())
        );
        let shown = screen(&mut app);
        assert!(
            shown.contains("beta"),
            "the view shows the new row:\n{shown}"
        );
    }

    #[test]
    fn alt_down_moves_the_row_and_the_file_order_changes() {
        let root = tempfile::tempdir().unwrap();
        let a = track(root.path(), "alpha");
        let b = track(root.path(), "beta");
        let c = track(root.path(), "gamma");
        write_playlist(
            root.path(),
            "evening.m3u",
            &format!("{a}\n{b}\n{c}\n# end\n"),
        );
        let mut app = app_in(root.path());

        open_view(&mut app);
        alt(&mut app, KeyCode::Down);

        assert_eq!(
            playlist_text(root.path(), "evening.m3u"),
            format!("#EXTM3U\n{b}\n{a}\n{c}\n# end\n")
        );
    }

    #[test]
    fn a_missing_row_says_missing_and_is_dimmed() {
        let root = tempfile::tempdir().unwrap();
        let alpha = track(root.path(), "alpha");
        write_playlist(
            root.path(),
            "evening.m3u",
            &format!("/nowhere/gone.flac\n{alpha}\n"),
        );
        let mut app = app_in(root.path());

        open_view(&mut app);
        press(&mut app, KeyCode::Char('j'));
        let buffer = draw(&mut app);
        let width = buffer.area.width as usize;
        let text = screen(&mut app);
        let (row, line) = text
            .lines()
            .enumerate()
            .find(|(_, line)| line.contains("gone"))
            .unwrap_or_else(|| panic!("no gone row:\n{text}"));
        assert!(line.contains("missing"), "{line:?}");
        let col = column_of(line, "gone").unwrap();
        let cell = &buffer.content()[row * width + col];
        assert_eq!(Some(cell.fg), theme::dim().fg, "the missing row is dimmed");
    }

    #[test]
    fn enter_replaces_the_queue_and_plays_from_the_row_among_present_rows() {
        let root = tempfile::tempdir().unwrap();
        let alpha = track(root.path(), "alpha");
        let beta = track(root.path(), "beta");
        write_playlist(
            root.path(),
            "evening.m3u",
            &format!("/nowhere/gone.flac\n{alpha}\n{beta}\n"),
        );
        let mut app = app_in(root.path());

        open_view(&mut app);
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Enter);

        assert_eq!(
            queued_paths(&app),
            vec![PathBuf::from(&alpha), PathBuf::from(&beta)],
            "only the present rows are queued"
        );
        assert_eq!(
            app.player.state().queue_position,
            1,
            "beta is the second present row"
        );
    }

    #[test]
    fn enter_on_a_missing_row_toasts_and_changes_nothing() {
        let root = tempfile::tempdir().unwrap();
        let alpha = track(root.path(), "alpha");
        write_playlist(
            root.path(),
            "evening.m3u",
            &format!("/nowhere/gone.flac\n{alpha}\n"),
        );
        let mut app = app_in(root.path());

        open_view(&mut app);
        press(&mut app, KeyCode::Enter);

        assert_eq!(toast(&app).map(|t| t.0), Some("missing file".to_string()));
        assert!(queued_paths(&app).is_empty(), "the queue is untouched");
    }

    #[test]
    fn a_adds_the_row_to_the_queue_without_playing() {
        let root = tempfile::tempdir().unwrap();
        let alpha = track(root.path(), "alpha");
        let beta = track(root.path(), "beta");
        write_playlist(root.path(), "evening.m3u", &format!("{alpha}\n{beta}\n"));
        let mut app = app_in(root.path());

        open_view(&mut app);
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('a'));

        assert_eq!(queued_paths(&app), vec![PathBuf::from(&beta)]);
        assert_eq!(app.player.state().status, PlaybackStatus::Stopped);
    }

    #[test]
    fn x_then_shift_down_marks_rows_and_d_deletes_them_all() {
        let root = tempfile::tempdir().unwrap();
        let a = track(root.path(), "alpha");
        let b = track(root.path(), "beta");
        let c = track(root.path(), "gamma");
        write_playlist(root.path(), "evening.m3u", &format!("{a}\n{b}\n{c}\n"));
        let mut app = app_in(root.path());

        open_view(&mut app);
        press(&mut app, KeyCode::Char('x'));
        shift(&mut app, KeyCode::Down);
        assert!(screen(&mut app).contains("2 marked · X clear"));
        press(&mut app, KeyCode::Char('d'));

        assert_eq!(
            playlist_text(root.path(), "evening.m3u"),
            format!("#EXTM3U\n{c}\n")
        );
        assert!(
            !screen(&mut app).contains("marked"),
            "the edit clears the marks"
        );
    }

    #[test]
    fn a_with_marks_queues_them_in_list_order() {
        let root = tempfile::tempdir().unwrap();
        let a = track(root.path(), "alpha");
        let b = track(root.path(), "beta");
        let c = track(root.path(), "gamma");
        write_playlist(root.path(), "evening.m3u", &format!("{a}\n{b}\n{c}\n"));
        let mut app = app_in(root.path());

        open_view(&mut app);
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('x'));
        press(&mut app, KeyCode::Char('k'));
        press(&mut app, KeyCode::Char('k'));
        press(&mut app, KeyCode::Char('x'));
        press(&mut app, KeyCode::Char('a'));

        assert_eq!(
            queued_paths(&app),
            vec![PathBuf::from(&a), PathBuf::from(&c)],
            "marked rows in list order, not mark order"
        );
    }

    #[test]
    fn l_adds_the_row_to_another_playlist_and_the_view_stays_open() {
        let root = tempfile::tempdir().unwrap();
        let alpha = track(root.path(), "alpha");
        write_playlist(root.path(), "evening.m3u", &format!("{alpha}\n"));
        write_playlist(root.path(), "morning.m3u", "");
        let mut app = app_in(root.path());

        open_view(&mut app);
        press(&mut app, KeyCode::Char('L'));
        assert_eq!(app.modal, Modal::PlaylistPicker);
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Enter);

        assert_eq!(app.page, Page::Playlists, "back to the view");
        assert_eq!(app.modal, Modal::None, "the picker returns to no popup");
        assert!(screen(&mut app).contains("alpha"), "the view is still open");
        assert_eq!(
            fs::read_to_string(root.path().join("playlists/morning.m3u")).unwrap(),
            format!("#EXTM3U\n{alpha}\n")
        );
    }

    #[test]
    fn esc_clears_marks_then_closes_the_view_then_the_page() {
        let root = tempfile::tempdir().unwrap();
        let alpha = track(root.path(), "alpha");
        let beta = track(root.path(), "beta");
        write_playlist(root.path(), "evening.m3u", &format!("{alpha}\n{beta}\n"));
        let mut app = app_in(root.path());

        open_view(&mut app);
        press(&mut app, KeyCode::Char('x'));
        press(&mut app, KeyCode::Esc);
        assert!(
            !screen(&mut app).contains("marked"),
            "first Esc drops the marks"
        );
        assert!(screen(&mut app).contains("alpha"), "and keeps the view");

        press(&mut app, KeyCode::Esc);
        assert!(
            !screen(&mut app).contains("alpha"),
            "second Esc closes the view"
        );
        assert_eq!(app.page, Page::Playlists);

        press(&mut app, KeyCode::Esc);
        assert_eq!(app.page, Page::Library, "third Esc returns to the Library");
    }

    #[cfg(unix)]
    #[test]
    fn a_read_only_folder_toasts_the_error_and_the_view_shows_the_file_as_it_is() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let alpha = track(root.path(), "alpha");
        let beta = track(root.path(), "beta");
        write_playlist(root.path(), "evening.m3u", &format!("{alpha}\n{beta}\n"));
        let folder = root.path().join("playlists");
        let before = playlist_text(root.path(), "evening.m3u");
        let mut app = app_in(root.path());

        open_view(&mut app);
        // A read-only folder: the save cannot write its temporary file.
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
        press(&mut app, KeyCode::Char('d'));
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();

        assert_eq!(toast(&app).map(|t| t.1), Some(Level::Error));
        let shown = screen(&mut app);
        assert!(
            shown.contains("alpha"),
            "the view reloaded from disk:\n{shown}"
        );
        assert!(shown.contains("beta"), "{shown}");
        assert_eq!(playlist_text(root.path(), "evening.m3u"), before);
    }

    #[test]
    fn l_d_and_alt_arrows_leave_playback_alone() {
        let root = tempfile::tempdir().unwrap();
        let alpha = track(root.path(), "alpha");
        let beta = track(root.path(), "beta");
        let gamma = track(root.path(), "gamma");
        write_playlist(
            root.path(),
            "evening.m3u",
            &format!("{alpha}\n{beta}\n{gamma}\n"),
        );
        let mut app = app_in(root.path());
        app.player
            .send_blocking(Command::QueueAdd(vec![QueueItem::file(PathBuf::from(
                &gamma,
            ))]))
            .unwrap();
        let before = queued_paths(&app);
        let status = app.player.state().status;

        open_view(&mut app);
        press(&mut app, KeyCode::Char('j'));
        alt(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char('d'));

        assert_eq!(queued_paths(&app), before, "the queue is untouched");
        assert_eq!(app.player.state().status, status, "playback is untouched");
    }
}
