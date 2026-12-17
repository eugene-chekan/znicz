//! The Settings page: the active section's rows, and a strip explaining the row under the
//! cursor as the page's last row. The value prompts, the removal and Spotify questions and
//! the login panel are popups over the page.

use std::path::Path;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use crate::app::{App, Focus, LoginPanel, SpotifyConfirm, SpotifyPaste};
use crate::app::{FilterScope, underlying_in};
use crate::folder_complete;
use crate::format;
use crate::hit::ListHit;
use crate::line_edit::LineEdit;
use crate::settings::{self, Row, Values, hint_text, value_text};
use crate::spotify_rows;
use crate::theme;
use crate::views::{self, MainTitle, window::visible_window};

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
    let title = MainTitle {
        text: views::breadcrumb(
            &["Settings", app.settings_tab.label()],
            views::title_width(main),
        ),
        right: config_path_label(app, usize::from(main.width) / 2),
        focused: true,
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
    // A login panel covers the rows, so they take no clicks or wheel.
    if app.spotify_login.is_none() {
        app.hits.page_list = Some(ListHit {
            inner: list_area,
            offset: window.start,
            len,
        });
    }
    let app: &App = app;
    if let Some(row) = filter_row {
        views::pages::draw_filter_row(frame, row, app);
    }

    // With the sidebar focused the rows show no cursor. Only the rows on screen are built;
    // each is read through the `/` filter's map from its shown row.
    let rows_focused = app.focus != Focus::Sidebar;
    let values = values(app);
    let width = usize::from(list_area.width);
    let scope = FilterScope::Settings(app.settings_tab);
    let lines: Vec<Line> = window
        .clone()
        .filter_map(|shown| {
            let row = underlying_in(app.page_filter.as_ref(), scope, shown)
                .and_then(|index| app.settings_rows.get(index))?;
            let selected = rows_focused && shown == cursor;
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
            SpotifyConfirm::Logout => spotify_rows::LOGOUT_QUESTION,
            SpotifyConfirm::ClientId(_) => spotify_rows::CLIENT_ID_QUESTION,
        };
        let inner = views::draw_popup(frame, popup, "Spotify", "");
        frame.render_widget(Paragraph::new(question).wrap(Wrap { trim: false }), inner);
    } else {
        return;
    }
    app.hits.overlay = Some(popup);
    app.hits.close = views::close_button_rect(popup);
}

/// The Spotify login panel as a popup over the Settings page: the URL and its wait line,
/// then the paste prompt when an address is being typed. Sets the overlay and its close
/// control; the X cancels the login.
pub fn render_login_popup(frame: &mut Frame, main: Rect, app: &mut App) {
    let Some(panel) = &app.spotify_login else {
        return;
    };
    let popup = crate::layout::popup_rect(main);
    let hints = if panel.paste.is_some() {
        "Enter save · Esc cancel"
    } else {
        "c copy · Enter paste · Esc cancel the login"
    };
    let inner = views::draw_popup(frame, popup, "Spotify login", hints);
    // The paste prompt keeps the popup's bottom row; the body above it clips, never the prompt.
    let prompt_rows = u16::from(panel.paste.is_some() && inner.height > 0);
    let body = Rect {
        height: inner.height - prompt_rows,
        ..inner
    };
    // The URL is one long word: the paragraph breaks it at the width.
    frame.render_widget(
        Paragraph::new(login_panel_body(panel)).wrap(Wrap { trim: false }),
        body,
    );
    if let Some(paste) = panel.paste.as_ref().filter(|_| prompt_rows == 1) {
        let row = Rect {
            y: inner.bottom() - 1,
            height: 1,
            ..inner
        };
        frame.render_widget(Paragraph::new(paste_prompt_line(paste)), row);
    }
    app.hits.overlay = Some(popup);
    app.hits.close = views::close_button_rect(popup);
}

/// The strip while a slider's typed value is open: the label with its range,
/// then the text with its caret, then why the last Enter was refused.
fn slider_prompt_line(row: &Row, text: &LineEdit, error: Option<&str>) -> Line<'static> {
    let range = settings::prompt_range(row).unwrap_or_default();
    let mut line = views::prompt_line(&format!("{} ({range}): ", row.label()), text);
    if let Some(range) = error {
        line.spans
            .push(Span::styled(format!("  must be {range}"), theme::warn()));
    }
    line
}

/// The strip while a pasted address is typed: the prompt, then why Spotify
/// refused the last one.
fn paste_prompt_line(paste: &SpotifyPaste) -> Line<'static> {
    let mut line = views::prompt_line("Address: ", &paste.text);
    if let Some(reason) = &paste.error {
        line.spans
            .push(Span::styled(format!("  {reason}"), theme::warn()));
    }
    line
}

/// The login panel's body in the list area: the URL with its keys, the wait
/// line, and the notice when the browser did not open.
fn login_panel_body(panel: &LoginPanel) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> =
        spotify_rows::login_panel_lines(&panel.url, panel.listening)
            .into_iter()
            .map(|line| Line::from(Span::styled(line, theme::text())))
            .collect();
    if let Some(notice) = &panel.notice {
        lines.push(Line::from(Span::styled(notice.clone(), theme::warn())));
    }
    lines
}

/// The dim strip text: the explanation of the row under the cursor (or why it
/// cannot be changed yet).
fn strip_explanation(app: &App, values: &Values) -> String {
    match app
        .settings_row_index()
        .and_then(|i| app.settings_rows.get(i))
    {
        Some(row) if settings::dimmed(row, values) => spotify_rows::CLIENT_FIRST.into(),
        Some(row)
            if values.spotify.player_differs
                && matches!(row, Row::RedirectPort | Row::PlaybackDevice) =>
        {
            spotify_rows::NOT_APPLIED.into()
        }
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
    // A row that needs a client ID first is drawn dim.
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
    fn the_login_panel_is_a_popup_titled_spotify_login_over_the_page() {
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;

        let (player, _thread) = znicz_core::spawn_player(znicz_core::AudioConfig::default());
        let mut app = App::new(player);
        app.page = crate::app::Page::Settings;
        app.spotify_login = Some(LoginPanel {
            url: "https://accounts.example.com/authorize?state=abc".into(),
            listening: true,
            paste: None,
            notice: None,
        });
        let state = app.state();
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).expect("terminal");
        terminal
            .draw(|frame| crate::views::render(frame, &mut app, &state))
            .expect("draw");
        let popup = app.hits.overlay.expect("the login panel records its box");
        let top: String = (popup.x..popup.right())
            .map(|x| {
                terminal.backend().buffer()[(x, popup.y)]
                    .symbol()
                    .to_string()
            })
            .collect();
        assert!(top.contains("Spotify login"), "{top:?}");
        assert_eq!(app.page, crate::app::Page::Settings);
    }

    #[test]
    fn a_long_login_url_keeps_the_paste_prompt_and_its_caret_inside_the_popup() {
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;

        let (player, _thread) = znicz_core::spawn_player(znicz_core::AudioConfig::default());
        let mut app = App::new(player);
        app.page = crate::app::Page::Settings;
        let url = format!("https://accounts.example.com/authorize?{}", "x".repeat(300));
        app.spotify_login = Some(LoginPanel {
            url,
            listening: true,
            paste: Some(SpotifyPaste {
                text: LineEdit::from_text("https://"),
                error: None,
            }),
            notice: None,
        });
        let state = app.state();
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).expect("terminal");
        terminal
            .draw(|frame| crate::views::render(frame, &mut app, &state))
            .expect("draw");
        let popup = app.hits.overlay.expect("the login panel records its box");
        let buf = terminal.backend().buffer();
        let inside: String = (popup.y..popup.bottom())
            .flat_map(|y| (popup.x..popup.right()).map(move |x| buf[(x, y)].symbol().to_string()))
            .collect();
        assert!(
            inside.contains("Address:"),
            "the prompt is inside the popup"
        );
        assert!(inside.contains('█'), "the caret is inside the popup");
    }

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
    fn wrap_of_nothing_is_empty() {
        assert!(wrap("", 10, 2).is_empty());
    }
}
