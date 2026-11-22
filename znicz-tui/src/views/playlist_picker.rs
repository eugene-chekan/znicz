//! The `L` picker: the saved playlists and `+ New playlist…`, in a small box
//! over the list. Its name prompt, when open, sits on the first row.

use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, List, ListItem, Paragraph};

use crate::app::App;
use crate::format;
use crate::hit::ListHit;
use crate::theme;
use crate::views;

const NEW_PLAYLIST: &str = "+ New playlist…";

pub fn render_modal(frame: &mut Frame, list: Rect, app: &mut App) {
    let popup = crate::layout::list_modal_rect(list);
    app.hits.overlay = Some(popup);
    frame.render_widget(Clear, popup);
    render(frame, popup, app);
}

pub fn render(frame: &mut Frame, area: Rect, app: &mut App) {
    app.hits.close = views::close_button_rect(area);
    let rows = app.picker_rows();
    // Read the picker first: the drawing below needs `app` mutably.
    let Some((prompt, cursor)) = app.playlist_picker.as_ref().map(|picker| {
        (
            picker
                .naming
                .as_ref()
                .map(|edit| views::prompt_line("save: ", edit)),
            picker.cursor.selected(rows),
        )
    }) else {
        return;
    };
    let hint = if prompt.is_some() {
        "Enter save · Esc cancel"
    } else {
        "Enter add · Esc cancel"
    };
    let block = views::pane_block("Add to playlist", true, Some(hint.to_string()))
        .title(views::close_title());
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let (prompt_area, list_area) = if prompt.is_some() {
        let parts = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(1), Constraint::Min(1)])
            .split(inner);
        (Some(parts[0]), parts[1])
    } else {
        (None, inner)
    };
    if let (Some(rect), Some(line)) = (prompt_area, prompt) {
        frame.render_widget(Paragraph::new(line), rect);
    }

    let width = list_area.width as usize;
    let saved = app.playlists.len();
    let items: Vec<ListItem> = app
        .playlists
        .iter()
        .map(|name| (format::truncate(name, width), theme::text()))
        .chain(std::iter::once((
            format::truncate(NEW_PLAYLIST, width),
            theme::dim(),
        )))
        .map(|(label, style)| ListItem::new(Line::from(Span::styled(label, style))))
        .collect();

    let list = List::new(items).highlight_style(views::highlight(true));
    app.picker_list_state.select(cursor);
    frame.render_stateful_widget(list, list_area, &mut app.picker_list_state);
    app.hits.overlay_list = Some(ListHit {
        inner: list_area,
        offset: app.picker_list_state.offset(),
        len: saved + 1,
    });
}
