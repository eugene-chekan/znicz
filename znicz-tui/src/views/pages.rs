//! The pages in the main area: each draws its rows in the main area, with its title in
//! the top edge and no popup box. This module picks the open page.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::widgets::Paragraph;
use znicz_core::PlayerState;

use crate::app::{App, Page};
use crate::format;
use crate::views::{self, MainTitle, devices, messages, playlists, radio, settings};

/// The `/` filter's prefix on the bottom edge: the same as Help's filter row.
const FILTER_PREFIX: &str = "/ ";

/// Draws the open page in `main` and returns its title. Library and Spotify never reach
/// it: the caller draws them.
pub(crate) fn render_page(
    frame: &mut Frame,
    main: Rect,
    app: &mut App,
    state: &PlayerState,
) -> MainTitle {
    // A list whose length moved since its filter was built is filtered again.
    app.refresh_page_filter_if_stale();
    match app.page {
        Page::Playlists => playlists::render_page(frame, main, app),
        Page::Radio => radio::render_page(frame, main, app),
        Page::Messages => messages::render_page(frame, main, app),
        Page::Devices => devices::render_page(frame, main, app, state),
        Page::Settings => settings::render_page(frame, main, app),
        Page::Library => unreachable!("the caller draws the library and Spotify"),
    }
}

/// Splits off the bottom row of a page's area for the `/` filter, while a filter is kept.
/// Returns the rows above it, and the filter row when there is one.
pub(crate) fn split_filter_row(app: &App, area: Rect) -> (Rect, Option<Rect>) {
    if app.page_filter.is_none() || area.height < 2 {
        return (area, None);
    }
    let rows = Rect {
        height: area.height - 1,
        ..area
    };
    let filter = Rect {
        y: area.y + area.height - 1,
        height: 1,
        ..area
    };
    (rows, Some(filter))
}

/// Draws the `/` filter row: the typed text, with its caret while the prompt is open.
pub(crate) fn draw_filter_row(frame: &mut Frame, row: Rect, app: &App) {
    let Some(filter) = app.page_filter.as_ref() else {
        return;
    };
    let line = if filter.editing {
        views::prompt_line(FILTER_PREFIX, &filter.query)
    } else {
        views::prompt_line_idle(FILTER_PREFIX, filter.query.as_str())
    };
    frame.render_widget(Paragraph::new(line), row);
}

/// The Devices page's title: `Devices`, and the stream it has open when there is one.
pub(crate) fn device_title(format: Option<&str>) -> String {
    match format {
        None => "Devices".to_string(),
        Some(format) => format!("Devices — open: {format}"),
    }
}

/// The open stream's sample rate, channels and format, such as `96 kHz stereo f32`.
pub(crate) fn open_format(state: &PlayerState) -> Option<String> {
    state.output.as_ref().map(|output| {
        format!(
            "{} {} {}",
            format::khz(output.sample_rate),
            format::channel_name(output.channels),
            output.sample_format
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_title_names_the_open_stream_only_when_there_is_one() {
        assert_eq!(device_title(None), "Devices");
        assert_eq!(
            device_title(Some("96 kHz stereo f32")),
            "Devices — open: 96 kHz stereo f32"
        );
    }
}
