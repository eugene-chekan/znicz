//! Saved M3U playlists: pick one to play or add, or write the queue out. `o`
//! opens a playlist's rows in the same modal, to delete, move and play them.

use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, List, ListItem, Paragraph};

use crate::app::{App, Modal, PlaylistPrompt};
use crate::format;
use crate::hit::ListHit;
use crate::theme;
use crate::views::{self, queue};

/// The footer of the open view, also its bottom border hint.
const VIEW_HINT: &str = "Enter play · d delete · Alt-↑↓ move · Esc back";

pub fn render_modal(frame: &mut Frame, list: Rect, app: &mut App) {
    let popup = crate::layout::list_modal_rect(list);
    app.hits.overlay = Some(popup);
    frame.render_widget(Clear, popup);
    render(frame, popup, app);
}

pub fn render(frame: &mut Frame, area: Rect, app: &mut App) {
    if app.playlist_view.is_some() {
        return render_view(frame, area, app);
    }
    app.hits.close = views::close_button_rect(area);
    let focused = app.modal == Modal::Playlists;
    let prompting = app.playlist_prompt.is_some();
    let hint = if prompting {
        "← → move · Enter confirm · Esc cancel"
    } else {
        "Enter play · o open · a add · n new · e edit · c copy · d delete · Esc close"
    };
    let block =
        views::pane_block("Playlists", focused, Some(hint.to_string())).title(views::close_title());
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let (prompt_area, list_area) = if prompting {
        let parts = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(1), Constraint::Min(1)])
            .split(inner);
        (Some(parts[0]), parts[1])
    } else {
        (None, inner)
    };

    if let (Some(rect), Some(prompt)) = (prompt_area, &app.playlist_prompt) {
        let (prefix, edit) = match prompt {
            PlaylistPrompt::Save(edit) => ("save: ", edit),
            PlaylistPrompt::Rename(edit) => ("rename: ", edit),
            PlaylistPrompt::Copy(edit) => ("copy: ", edit),
        };
        frame.render_widget(Paragraph::new(views::prompt_line(prefix, edit)), rect);
    }

    if app.playlists.is_empty() {
        let hint = views::placeholder("(empty)  —  n to save the queue");
        frame.render_widget(Paragraph::new(hint), list_area);
        return;
    }

    let width = list_area.width as usize;
    let items: Vec<ListItem> = app
        .playlists
        .iter()
        .map(|name| {
            let label = format::truncate(name, width);
            ListItem::new(Line::from(Span::styled(label, theme::text())))
        })
        .collect();

    let list = List::new(items).highlight_style(views::highlight(focused));

    app.playlist_list_state
        .select(app.playlist_cursor.selected(app.playlists.len()));
    frame.render_stateful_widget(list, list_area, &mut app.playlist_list_state);
    app.hits.overlay_list = Some(ListHit {
        inner: list_area,
        offset: app.playlist_list_state.offset(),
        len: app.playlists.len(),
    });
}

/// The rows of the open view. A row whose file is missing is dimmed and says so.
fn render_view(frame: &mut Frame, area: Rect, app: &mut App) {
    app.hits.close = views::close_button_rect(area);
    let focused = app.modal == Modal::Playlists;
    let Some(view) = app.playlist_view.as_mut() else {
        return;
    };
    let block = views::pane_block(&view.name, focused, Some(VIEW_HINT.to_string()))
        .title(views::close_title());
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let entries = view.doc.entries();
    let len = entries.len();
    if len == 0 {
        frame.render_widget(Paragraph::new(views::placeholder("(no rows)")), inner);
        return;
    }

    let width = inner.width as usize;
    let items: Vec<ListItem> = entries
        .iter()
        .enumerate()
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

    view.list_state.select(view.cursor.selected(len));
    let list = List::new(items).highlight_style(views::highlight(focused));
    frame.render_stateful_widget(list, inner, &mut view.list_state);
    let offset = view.list_state.offset();
    app.hits.overlay_list = Some(ListHit { inner, offset, len });
}
