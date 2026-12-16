//! The pages in the main area: each draws its rows in the main area, with its title in
//! the top edge and no popup box. This module picks the open page.

use ratatui::Frame;
use ratatui::layout::Rect;
use znicz_core::PlayerState;

use crate::app::{App, Page};
use crate::format;
use crate::views::{MainTitle, devices, messages, playlists, radio};

/// Draws the open page in `main` and returns its title. Library and Spotify never reach
/// it: the caller draws them, and Settings draws over the library as a popup page.
pub(crate) fn render_page(
    frame: &mut Frame,
    main: Rect,
    app: &mut App,
    state: &PlayerState,
) -> MainTitle {
    match app.page {
        Page::Playlists => playlists::render_page(frame, main, app),
        Page::Radio => radio::render_page(frame, main, app),
        Page::Messages => messages::render_page(frame, main, app),
        Page::Devices => devices::render_page(frame, main, app, state),
        Page::Library | Page::Settings => {
            unreachable!("the caller draws the library, Spotify and the popup pages")
        }
    }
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
