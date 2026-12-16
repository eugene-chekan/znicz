//! Saved M3U playlists, as a page in the main area: the list of names, or the rows of
//! the one `o` opened. The save, rename and copy prompt is a popup over the page.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph};

use crate::app::{App, PlaylistPrompt};
use crate::format;
use crate::hit::ListHit;
use crate::theme;
use crate::views::window::visible_window;
use crate::views::{self, MainTitle, queue};

/// Draws the Playlists page in `main` and returns its title: the open playlist's rows
/// under `Playlists › name`, else the saved list under `Playlists`.
pub fn render_page(frame: &mut Frame, main: Rect, app: &mut App) -> MainTitle {
    let Some(view) = app.playlist_view.as_mut() else {
        return render_list(frame, main, app);
    };
    let title = MainTitle {
        text: views::breadcrumb(&["Playlists", view.name.as_str()], views::title_width(main)),
        right: None,
        focused: true,
    };

    let entries = view.doc.entries();
    let len = entries.len();
    if len == 0 {
        frame.render_widget(Paragraph::new(views::placeholder("(no rows)")), main);
        return title;
    }

    // Only the rows on screen are built, as the Library and Radio lists do.
    let selected = view.cursor.selected(len);
    let window = visible_window(
        len,
        selected,
        view.list_state.offset(),
        usize::from(main.height),
    );
    let width = main.width as usize;
    let items: Vec<ListItem> = entries[window.clone()]
        .iter()
        .enumerate()
        .map(|(shown, entry)| {
            let row = window.start + shown;
            let mark = if view.marks.is_marked(&row) {
                "● "
            } else {
                "  "
            };
            let (label, style, suffix) = match &entry.item {
                Some(item) => (queue::item_title(&app.meta, item), theme::text(), ""),
                None => (entry.label(), theme::dim(), " missing"),
            };
            let room = width.saturating_sub(mark.chars().count() + suffix.chars().count());
            let mut spans = vec![
                Span::styled(mark, theme::playing()),
                Span::styled(format::truncate(&label, room), style),
            ];
            if !suffix.is_empty() {
                spans.push(Span::styled(suffix, theme::dim()));
            }
            ListItem::new(Line::from(spans))
        })
        .collect();

    let list = List::new(items).highlight_style(views::highlight(true));
    // The visible rows are the list's first rows, so the selection is relative to the window.
    let mut list_state = ListState::default();
    list_state.select(
        selected
            .filter(|s| window.contains(s))
            .map(|s| s - window.start),
    );
    frame.render_stateful_widget(list, main, &mut list_state);
    // `select(None)` resets the offset, so select before setting it.
    view.list_state.select(selected);
    *view.list_state.offset_mut() = window.start;
    app.hits.page_list = Some(ListHit {
        inner: main,
        offset: window.start,
        len,
    });
    title
}

/// The saved list of names, the page's rows when no playlist is open.
fn render_list(frame: &mut Frame, main: Rect, app: &mut App) -> MainTitle {
    let title = MainTitle {
        text: "Playlists".to_string(),
        right: None,
        focused: true,
    };
    if app.playlists.is_empty() {
        let hint = views::placeholder("(empty)  —  n to save the queue");
        frame.render_widget(Paragraph::new(hint), main);
        return title;
    }

    // Only the names on screen are built, as the playlist rows are.
    let len = app.playlists.len();
    let selected = app.playlist_cursor.selected(len);
    let window = visible_window(
        len,
        selected,
        app.playlist_list_state.offset(),
        usize::from(main.height),
    );
    let width = main.width as usize;
    let items: Vec<ListItem> = app.playlists[window.clone()]
        .iter()
        .map(|name| {
            let label = format::truncate(name, width);
            ListItem::new(Line::from(Span::styled(label, theme::text())))
        })
        .collect();

    let list = List::new(items).highlight_style(views::highlight(true));
    let mut list_state = ListState::default();
    list_state.select(
        selected
            .filter(|s| window.contains(s))
            .map(|s| s - window.start),
    );
    frame.render_stateful_widget(list, main, &mut list_state);
    // `select(None)` resets the offset, so select before setting it.
    app.playlist_list_state.select(selected);
    *app.playlist_list_state.offset_mut() = window.start;
    app.hits.page_list = Some(ListHit {
        inner: main,
        offset: window.start,
        len,
    });
    title
}

/// The save, rename or copy prompt as a popup over the Playlists page. Sets the overlay
/// and its close control, so a click outside the popup cancels the prompt.
pub fn render_prompt_popup(frame: &mut Frame, main: Rect, app: &mut App) {
    let Some(prompt) = &app.playlist_prompt else {
        return;
    };
    let (title, prefix, edit) = match prompt {
        PlaylistPrompt::Save(edit) => ("save", "save: ", edit),
        PlaylistPrompt::Rename(edit) => ("rename", "rename: ", edit),
        PlaylistPrompt::Copy(edit) => ("copy", "copy: ", edit),
    };
    let popup = crate::layout::popup_rect(main);
    let inner = views::draw_popup(frame, popup, title, "← → move · Enter confirm · Esc cancel");
    frame.render_widget(Paragraph::new(views::prompt_line(prefix, edit)), inner);
    app.hits.overlay = Some(popup);
    app.hits.close = views::close_button_rect(popup);
}
