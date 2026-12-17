//! The Messages list: every recent message, newest first, with its age.

use std::time::{Duration, Instant};

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph};

use crate::app::{App, FilterScope, underlying_in};
use crate::format;
use crate::hit::ListHit;
use crate::theme;
use crate::toast::Entry;
use crate::views::window::visible_window;
use crate::views::{self, MainTitle};

/// Mark, space, three-column age, two spaces.
const PREFIX: usize = 7;

/// The Messages page in the main area: its title in the top edge, its rows below.
pub fn render_page(frame: &mut Frame, main: Rect, app: &mut App) -> MainTitle {
    let focused = views::main_focused(app);
    let title = MainTitle {
        text: "Messages".to_string(),
        right: None,
        focused,
    };
    // The filter row comes before the placeholder, so a `/` on an empty page is seen.
    let (main, filter_row) = views::pages::split_filter_row(app, main);
    if let Some(row) = filter_row {
        views::pages::draw_filter_row(frame, row, app);
    }
    if app.toasts.history_len() == 0 {
        let empty = views::placeholder("No messages yet");
        frame.render_widget(Paragraph::new(empty), main);
        return title;
    }

    let text_w = usize::from(main.width).saturating_sub(PREFIX);
    let len = app.message_rows();
    let selected = app.message_cursor.selected(len);
    // The cursor's message is the one a `/` filter keeps at that shown row.
    let selected_row = selected
        .and_then(|shown| underlying_in(app.page_filter.as_ref(), FilterScope::Messages, shown));
    let entries: Vec<&Entry> = app.toasts.history().collect();
    let longest = selected_row
        .and_then(|i| entries.get(i))
        .map_or(0, |e| e.text.chars().count());
    app.message_h_offset = app.message_h_offset.min(longest.saturating_sub(text_w));

    // Only the rows on screen are built, as the other lists do.
    let window = visible_window(
        len,
        selected,
        app.messages_list_state.offset(),
        usize::from(main.height),
    );
    let now = Instant::now();
    let items: Vec<ListItem> = window
        .clone()
        .filter_map(|shown| underlying_in(app.page_filter.as_ref(), FilterScope::Messages, shown))
        .filter_map(|row| entries.get(row).map(|entry| (row, *entry)))
        .map(|(row, entry)| {
            let offset = if Some(row) == selected_row {
                app.message_h_offset
            } else {
                0
            };
            message_row(entry, now, text_w, offset)
        })
        .collect();

    let list_widget = List::new(items).highlight_style(views::highlight(focused));
    let mut list_state = ListState::default();
    list_state.select(
        selected
            .filter(|s| window.contains(s))
            .map(|s| s - window.start),
    );
    frame.render_stateful_widget(list_widget, main, &mut list_state);
    // `select(None)` resets the offset, so select before setting it.
    app.messages_list_state.select(selected);
    *app.messages_list_state.offset_mut() = window.start;
    app.hits.page_list = Some(ListHit {
        inner: main,
        offset: window.start,
        len,
    });
    title
}

fn message_row(entry: &Entry, now: Instant, text_w: usize, offset: usize) -> ListItem<'static> {
    let (mark, style) = views::level_mark(entry.level);
    let age = short_age(now.saturating_duration_since(entry.at));
    let text_style = if entry.fresh {
        theme::strong()
    } else {
        theme::text()
    };
    ListItem::new(Line::from(vec![
        Span::styled(format!("{mark} "), style),
        Span::styled(format!("{age:>3}  "), theme::dim()),
        Span::styled(format::pan(&entry.text, offset, text_w), text_style),
    ]))
}

/// `12s`, `3m`, `2h`: seconds under a minute, minutes under an hour, then hours.
pub(crate) fn short_age(age: Duration) -> String {
    let secs = age.as_secs();
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else {
        format!("{}h", secs / 3600)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ages_use_the_largest_whole_unit() {
        assert_eq!(short_age(Duration::from_secs(5)), "5s");
        assert_eq!(short_age(Duration::from_secs(59)), "59s");
        assert_eq!(short_age(Duration::from_secs(180)), "3m");
        assert_eq!(short_age(Duration::from_secs(7300)), "2h");
    }
}
