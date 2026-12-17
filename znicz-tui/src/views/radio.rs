//! Saved radio stations, as a page in the main area: pick one to play, or add, edit,
//! copy, and delete. The station form and the copy prompt are popups over the page.

use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph};

use crate::app::{App, FilterScope, RadioPrompt, StationField, underlying_in};
use crate::format;
use crate::hit::ListHit;
use crate::theme;
use crate::views::window::visible_window;
use crate::views::{self, MainTitle};

/// Draws the Radio page in `main` and returns its title, `Radio` with the station count.
pub fn render_page(frame: &mut Frame, main: Rect, app: &mut App) -> MainTitle {
    let focused = views::main_focused(app);
    let title = MainTitle {
        text: "Radio".to_string(),
        right: Some(format!("{} stations", app.stations.len())),
        focused,
    };
    // The filter row comes before the placeholder, so a `/` on an empty page is seen.
    let (main, filter_row) = views::pages::split_filter_row(app, main);
    if let Some(row) = filter_row {
        views::pages::draw_filter_row(frame, row, app);
    }
    if app.stations.is_empty() {
        let hint = views::placeholder("(empty)  —  N to add a station");
        frame.render_widget(Paragraph::new(hint), main);
        return title;
    }

    // Only the rows on screen are built, as the Library and Playlists lists do.
    let len = app.shown_len(FilterScope::Radio, app.stations.len());
    let selected = app.station_cursor.selected(len);
    let window = visible_window(
        len,
        selected,
        app.station_list_state.offset(),
        usize::from(main.height),
    );
    let width = main.width as usize;
    let items: Vec<ListItem> = window
        .clone()
        .filter_map(|shown| underlying_in(app.page_filter.as_ref(), FilterScope::Radio, shown))
        .filter_map(|row| app.stations.get(row))
        .map(|station| {
            let label = format::truncate(&station.name, width);
            ListItem::new(Line::from(Span::styled(label, theme::text())))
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
    app.station_list_state.select(selected);
    *app.station_list_state.offset_mut() = window.start;
    app.hits.page_list = Some(ListHit {
        inner: main,
        offset: window.start,
        len,
    });
    title
}

/// The station form as a popup over the Radio page: three fields, with the one being
/// typed in carrying the caret. Sets the overlay and its close control.
pub fn render_form_popup(frame: &mut Frame, main: Rect, app: &mut App) {
    let Some(RadioPrompt::Form {
        name,
        url,
        art,
        field,
        original,
    }) = &app.radio_prompt
    else {
        return;
    };
    let title = if original.is_some() {
        "Edit station"
    } else {
        "New station"
    };
    let popup = crate::layout::popup_rect(main);
    let inner = views::draw_popup(
        frame,
        popup,
        title,
        "Tab field · ← → move · Enter confirm · Esc cancel",
    );
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .split(inner);
    let name_line = if *field == StationField::Name {
        views::prompt_line("name: ", name)
    } else {
        views::prompt_line_idle("name: ", name.as_str())
    };
    let url_line = if *field == StationField::Url {
        views::prompt_line("url: ", url)
    } else {
        views::prompt_line_idle("url: ", url.as_str())
    };
    let art_line = if *field == StationField::Art {
        views::prompt_line("art: ", art)
    } else {
        views::prompt_line_idle("art: ", art.as_str())
    };
    frame.render_widget(Paragraph::new(name_line), rows[0]);
    frame.render_widget(Paragraph::new(url_line), rows[1]);
    frame.render_widget(Paragraph::new(art_line), rows[2]);
    app.hits.overlay = Some(popup);
    app.hits.close = views::close_button_rect(popup);
}

/// The copy prompt as a popup over the Radio page. Sets the overlay and its close control.
pub fn render_copy_popup(frame: &mut Frame, main: Rect, app: &mut App) {
    let Some(RadioPrompt::Copy(edit)) = &app.radio_prompt else {
        return;
    };
    let popup = crate::layout::popup_rect(main);
    let inner = views::draw_popup(
        frame,
        popup,
        "copy station",
        "← → move · Enter confirm · Esc cancel",
    );
    frame.render_widget(Paragraph::new(views::prompt_line("copy: ", edit)), inner);
    app.hits.overlay = Some(popup);
    app.hits.close = views::close_button_rect(popup);
}
