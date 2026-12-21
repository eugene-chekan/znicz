//! The Settings page: the active section's rows, and a strip explaining the row under the
//! cursor as the page's last row. The value prompts and the removal and Spotify questions
//! are popups over the page.

use std::path::Path;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use crate::app::{App, SpotifyConfirm};
use crate::app::{FilterScope, underlying_in};
use crate::folder_complete;
use crate::format;
use crate::hit::ListHit;
use crate::line_edit::LineEdit;
use crate::settings::{self, Row, Values, hint_text, value_text};
use crate::theme;
use crate::views::{self, MainTitle, window::visible_window};

/// The strip for Status before Soloist can run.
const SET_UP_FIRST: &str = "Set the API key and install Soloist first.";

/// The question before pairing a Soloist that is already signed in.
const PAIR_QUESTION: &str = "Pair again? Soloist forgets its Spotify account and waits for a Spotify app on the same network to pick it. Enter pairs · Esc keeps the account.";

/// Below this height the explanation takes one row instead of two.
const TWO_LINE_STRIP_MIN_HEIGHT: u16 = 8;

/// Columns the row's label is indented by.
const INDENT: &str = "    ";

/// Cells in a slider row's bar, and the fewest worth drawing.
const BAR_CELLS: usize = 16;
const MIN_BAR_CELLS: usize = 4;
/// Columns between the label, the bar and the value.
const BAR_GAP: usize = 2;

/// Draws the Settings page in `main` and returns its title, `Settings › <section>`. The
/// explanation is the page's last row; the rows fill the rest and are windowed.
pub fn render_page(frame: &mut Frame, main: Rect, app: &mut App) -> MainTitle {
    let focused = views::main_focused(app);
    let title = MainTitle {
        text: views::breadcrumb(
            &["Settings", app.settings_tab.label()],
            views::title_width(main),
        ),
        right: config_path_label(app, usize::from(main.width) / 2),
        focused,
    };
    // One blank cell beside each divider, unless the page is too narrow to keep its rows.
    let body = if main.width > 2 {
        Rect {
            x: main.x + 1,
            width: main.width - 2,
            ..main
        }
    } else {
        main
    };
    let strip_lines: u16 = if body.height < TWO_LINE_STRIP_MIN_HEIGHT {
        1
    } else {
        2
    };
    let list_area = Rect {
        height: body.height.saturating_sub(strip_lines),
        ..body
    };
    let strip = Rect {
        y: body.y + list_area.height,
        height: body.height.min(strip_lines),
        ..body
    };

    // The `/` filter row takes the bottom row of the list area, while a filter is kept.
    let (list_area, filter_row) = views::pages::split_filter_row(app, list_area);
    let cursor = app.settings_cursor;
    let len = app.settings_row_count();
    let window = visible_window(
        len,
        Some(cursor),
        app.settings_scroll,
        usize::from(list_area.height),
    );
    app.settings_scroll = window.start;
    app.hits.page_list = Some(ListHit {
        inner: list_area,
        offset: window.start,
        len,
    });
    let app: &App = app;
    if let Some(row) = filter_row {
        views::pages::draw_filter_row(frame, row, app);
    }

    // Without the main area's focus the rows show no cursor. Only the rows on screen are built;
    // each is read through the `/` filter's map from its shown row.
    let values = values(app);
    let width = usize::from(list_area.width);
    let scope = FilterScope::Settings(app.settings_tab);
    let lines: Vec<Line> = window
        .clone()
        .filter_map(|shown| {
            let row = underlying_in(app.page_filter.as_ref(), scope, shown)
                .and_then(|index| app.settings_rows.get(index))?;
            let selected = focused && shown == cursor;
            Some(row_line(row, &values, selected, width))
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), list_area);

    let explanation = strip_explanation(app, &values);
    let text: Vec<Line> = wrap(
        &explanation,
        usize::from(strip.width),
        usize::from(strip_lines),
    )
    .into_iter()
    .map(|line| Line::from(Span::styled(line, theme::dim())))
    .collect();
    frame.render_widget(Paragraph::new(text), strip);
    title
}

/// The slider's typed value, or the folder or Spotify question, as a popup over the
/// Settings page. Sets the overlay and its close control, so an X cancels only the popup.
pub fn render_prompt_popup(frame: &mut Frame, main: Rect, app: &mut App) {
    let popup = crate::layout::popup_rect(main);
    if let Some(prompt) = &app.settings_prompt {
        let inner = views::draw_popup(frame, popup, &prompt.row.label(), "Enter save · Esc cancel");
        let line = slider_prompt_line(&prompt.row, &prompt.text, prompt.error.as_deref());
        frame.render_widget(Paragraph::new(line), inner);
    } else if let Some((path, tracks)) = &app.settings_confirm {
        let inner = views::draw_popup(frame, popup, "Remove folder", "");
        let question = removal_question(path, *tracks);
        frame.render_widget(Paragraph::new(question).wrap(Wrap { trim: false }), inner);
    } else if let Some(confirm) = &app.spotify_confirm {
        let question = match confirm {
            SpotifyConfirm::Pair => PAIR_QUESTION,
        };
        let inner = views::draw_popup(frame, popup, "Spotify", "");
        frame.render_widget(Paragraph::new(question).wrap(Wrap { trim: false }), inner);
    } else {
        return;
    }
    app.hits.overlay = Some(popup);
    app.hits.close = views::close_button_rect(popup);
}

/// The strip while a slider's typed value is open: the label with its range,
/// then the text with its caret, then why the last Enter was refused.
fn slider_prompt_line(row: &Row, text: &LineEdit, error: Option<&str>) -> Line<'static> {
    let range = settings::prompt_range(row).unwrap_or_default();
    // The API key is a secret: the strip shows a dot per character.
    let masked;
    let text = if *row == Row::ApiKey {
        masked = text.masked('•');
        &masked
    } else {
        text
    };
    let mut line = views::prompt_line(&format!("{} ({range}): ", row.label()), text);
    if let Some(range) = error {
        line.spans
            .push(Span::styled(format!("  must be {range}"), theme::warn()));
    }
    line
}

/// The dim strip text: the explanation of the row under the cursor (or why it
/// cannot be changed yet).
fn strip_explanation(app: &App, values: &Values) -> String {
    match app
        .settings_row_index()
        .and_then(|i| app.settings_rows.get(i))
    {
        Some(row) if settings::dimmed(row, values) => match &values.spotify.unavailable {
            Some(why) => why.clone(),
            None => SET_UP_FIRST.into(),
        },
        Some(row) => row.explanation().into(),
        None => String::new(),
    }
}

/// What the rows display, read from the app.
fn values(app: &App) -> Values<'_> {
    Values {
        tui: &app.tui,
        default_device: app.default_device.as_deref().map(|id| {
            app.devices
                .iter()
                .find(|device| device.id == id)
                .map_or(id, |device| device.name.as_str())
        }),
        bit_perfect: app.bit_perfect,
        update_check: app.check_for_updates,
        protocol_needs_restart: app.protocol_needs_restart(),
        protocol_unsupported: !crate::settings::protocol_supported(
            app.tui.cover_protocol,
            app.protocol_support,
        ),
        stage_shows: app.stage_frozen.as_ref(),
        bit_perfect_changed: app.bit_perfect_changed(),
        fades: app.fades,
        spotify: app.spotify_view(),
    }
}

/// One row: the label with its value and hint flush right. A slider row has its
/// bar between the label and the value, as wide as fits.
fn row_line(row: &Row, values: &Values, selected: bool, width: usize) -> Line<'static> {
    // A row that cannot be used yet is drawn dim.
    let body = if settings::dimmed(row, values) {
        theme::dim()
    } else {
        theme::text()
    };
    let mut tail = vec![Span::styled(value_text(row, values), body)];
    if let Some(hint) = hint_text(row, values) {
        tail.push(Span::styled(format!("  {hint}"), theme::dim()));
    }
    let tail_width: usize = tail.iter().map(|span| span.content.chars().count()).sum();
    let label = format!("{INDENT}{}", row.label());
    let label_width = label.chars().count();

    let bar = settings::slider_fraction(row, &values.fades).zip(bar_cells(
        width,
        label_width,
        tail_width,
    ));
    let mut spans = match bar {
        Some((fraction, cells)) => {
            let (done, todo) = format::progress_bar(fraction, cells);
            // `bar_cells` leaves at least BAR_GAP columns before the value.
            let pad = width - label_width - BAR_GAP - cells - tail_width;
            vec![
                Span::styled(format!("{label}{}", " ".repeat(BAR_GAP)), body),
                Span::styled(done, theme::text()),
                Span::styled(todo, theme::dim()),
                Span::styled(" ".repeat(pad), theme::text()),
            ]
        }
        None => {
            let head = format::truncate(&label, width.saturating_sub(tail_width + 1));
            let gap = width.saturating_sub(head.chars().count() + tail_width);
            vec![Span::styled(format!("{head}{}", " ".repeat(gap)), body)]
        }
    };
    spans.extend(tail);
    let line = Line::from(spans);
    if selected {
        line.style(views::highlight(true))
    } else {
        line
    }
}

/// The cells a slider's bar gets beside a label and a value of these widths: as
/// many as fit with a gap on each side, at most `BAR_CELLS`. `None` when fewer
/// than `MIN_BAR_CELLS` fit.
fn bar_cells(width: usize, label: usize, tail: usize) -> Option<usize> {
    let spare = width.checked_sub(label + tail + 2 * BAR_GAP)?;
    let cells = spare.min(BAR_CELLS);
    (cells >= MIN_BAR_CELLS).then_some(cells)
}

/// The config file's path for the top edge: `~` for home, cut from the left to `room` columns.
fn config_path_label(app: &App, room: usize) -> Option<String> {
    let file = app.config_file.as_ref()?;
    let path = match dirs::home_dir() {
        Some(home) => folder_complete::tilde(file.path(), &home),
        None => file.path().display().to_string(),
    };
    Some(cut_left(&path, room))
}

/// The question a folder removal asks. The keys come first, so they stay
/// visible when a one-line strip cuts the end. The count is left out when the
/// library could not be read.
fn removal_question(path: &Path, tracks: Option<usize>) -> String {
    let shown = match dirs::home_dir() {
        Some(home) => folder_complete::tilde(path, &home),
        None => path.display().to_string(),
    };
    let tracks = match tracks {
        Some(count) => format::tracks_label(count),
        None => "tracks".to_string(),
    };
    format!("Enter remove · Esc keep — Remove {shown} and its {tracks} from the library?")
}

/// Keep the end of `text` that fits in `max` columns, marked with a leading `…`.
fn cut_left(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let kept: String = text.chars().skip(count - (max - 1)).collect();
    format!("…{kept}")
}

/// Word-wrap `text` to `width` columns and at most `max_lines` lines. Whatever
/// does not fit ends the last line with `…`.
fn wrap(text: &str, width: usize, max_lines: usize) -> Vec<String> {
    let max_lines = max_lines.max(1);
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    if lines.len() > max_lines {
        let rest = lines.split_off(max_lines - 1).join(" ");
        lines.push(rest);
    }
    lines
        .iter()
        .map(|line| format::truncate(line, width))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_breaks_at_words_and_keeps_the_text_whole_when_it_fits() {
        assert_eq!(wrap("one two three", 20, 2), ["one two three"]);
        assert_eq!(wrap("one two three", 7, 2), ["one two", "three"]);
    }

    #[test]
    fn wrap_stops_at_the_line_limit_with_an_ellipsis() {
        let lines = wrap("one two three four five six", 7, 2);
        assert_eq!(lines, ["one two", "three …"]);
        assert_eq!(wrap("one two three four", 9, 1), ["one two …"]);
    }

    #[test]
    fn cut_left_keeps_the_end_of_a_long_path() {
        assert_eq!(cut_left("~/Music", 20), "~/Music");
        assert_eq!(cut_left("~/Music/Archive/config.toml", 12), "…config.toml");
        assert_eq!(cut_left("abc", 0), "");
    }

    #[test]
    fn the_api_key_prompt_shows_dots_and_other_prompts_show_the_text() {
        let text = |line: Line<'static>| -> String {
            line.spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect()
        };
        let key = text(slider_prompt_line(
            &Row::ApiKey,
            &LineEdit::from_text("spak_x"),
            None,
        ));
        assert!(key.ends_with("••••••█"), "{key}");
        assert!(!key.contains("spak_x"), "{key}");
        let name = text(slider_prompt_line(
            &Row::DeviceName,
            &LineEdit::from_text("Kitchen"),
            None,
        ));
        assert!(name.ends_with("Kitchen█"), "{name}");
    }

    #[test]
    fn wrap_of_nothing_is_empty() {
        assert!(wrap("", 10, 2).is_empty());
    }
}
