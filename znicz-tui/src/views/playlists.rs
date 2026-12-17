//! Saved M3U playlists, as a page in the main area: the list of names, or the rows of
//! the one `l` opened. The save, rename and copy prompt is a popup over the page.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph};

use crate::app::{App, FilterScope, PlaylistPrompt, underlying_in};
use crate::format;
use crate::hit::ListHit;
use crate::theme;
use crate::views::window::visible_window;
use crate::views::{self, MainTitle, queue};

/// Draws the Playlists page in `main` and returns its title: the open playlist's rows
/// under `Playlists › name`, else the saved list under `Playlists`.
pub fn render_page(frame: &mut Frame, main: Rect, app: &mut App) -> MainTitle {
    let Some(name) = app.playlist_view.as_ref().map(|view| view.name.clone()) else {
        return render_list(frame, main, app);
    };
    let focused = views::main_focused(app);
    let title = MainTitle {
        text: views::breadcrumb(&["Playlists", name.as_str()], views::title_width(main)),
        right: None,
        focused,
    };
    let (main, filter_row) = views::pages::split_filter_row(app, main);
    if let Some(row) = filter_row {
        views::pages::draw_filter_row(frame, row, app);
    }

    let underlying = app
        .playlist_view
        .as_ref()
        .map_or(0, |view| view.doc.entries().len());
    if underlying == 0 {
        frame.render_widget(Paragraph::new(views::placeholder("(no rows)")), main);
        return title;
    }

    // Only the rows on screen are built, as the Library and Radio lists do. A row is
    // drawn from its underlying index, so the marks and the file's rows stay put.
    let len = app.shown_len(FilterScope::PlaylistView, underlying);
    let filter = app.page_filter.as_ref();
    let Some(view) = app.playlist_view.as_mut() else {
        return title;
    };
    let selected = view.cursor.selected(len);
    let window = visible_window(
        len,
        selected,
        view.list_state.offset(),
        usize::from(main.height),
    );
    let width = main.width as usize;
    let entries = view.doc.entries();
    let items: Vec<ListItem> = window
        .clone()
        .filter_map(|shown| underlying_in(filter, FilterScope::PlaylistView, shown))
        .filter_map(|row| Some((row, entries.get(row)?)))
        .map(|(row, entry)| {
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

    let list = List::new(items).highlight_style(views::highlight(focused));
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
    let focused = views::main_focused(app);
    let title = MainTitle {
        text: "Playlists".to_string(),
        right: None,
        focused,
    };
    // The filter row comes before the placeholder, so a `/` on an empty page is seen.
    let (main, filter_row) = views::pages::split_filter_row(app, main);
    if let Some(row) = filter_row {
        views::pages::draw_filter_row(frame, row, app);
    }
    if app.playlists.is_empty() {
        let hint = views::placeholder("(empty)  —  N to save the queue");
        frame.render_widget(Paragraph::new(hint), main);
        return title;
    }

    // Only the names on screen are built, as the playlist rows are.
    let len = app.shown_len(FilterScope::Playlists, app.playlists.len());
    let selected = app.playlist_cursor.selected(len);
    let window = visible_window(
        len,
        selected,
        app.playlist_list_state.offset(),
        usize::from(main.height),
    );
    let width = main.width as usize;
    let items: Vec<ListItem> = window
        .clone()
        .filter_map(|shown| underlying_in(app.page_filter.as_ref(), FilterScope::Playlists, shown))
        .filter_map(|row| app.playlists.get(row))
        .map(|name| {
            let label = format::truncate(name, width);
            ListItem::new(Line::from(Span::styled(label, theme::text())))
        })
        .collect();

    let list = List::new(items).highlight_style(views::highlight(focused));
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
