//! The output device picker.
//!
//! Worth its own page in a player that cares about the signal path: the device
//! decides whether the file's own sample rate can be used at all. Settings opens the
//! same list as a popup to choose the default output, with System default first.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, Paragraph};
use znicz_core::PlayerState;

use crate::app::App;
use crate::format;
use crate::hit::ListHit;
use crate::theme;
use crate::views::{self, MainTitle, pages};

const DEFAULT_TITLE: &str = "Default output device";
const DEFAULT_HINT: &str = "Enter choose · Esc back";
const SYSTEM_DEFAULT: &str = "System default";
const NO_DEVICES: &str = "No output devices found. Press r to look again.";

/// The Devices page in the main area. Its title names the open stream.
pub fn render_page(frame: &mut Frame, main: Rect, app: &mut App, state: &PlayerState) -> MainTitle {
    let title = MainTitle {
        text: pages::device_title(pages::open_format(state).as_deref()),
        right: None,
        focused: true,
    };
    // The chooser always has its System default row, so only this page can be empty.
    if app.devices.is_empty() {
        frame.render_widget(Paragraph::new(views::placeholder(NO_DEVICES)), main);
        return title;
    }
    let items = device_items(app, state, false, usize::from(main.width));
    let len = items.len();
    let list = List::new(items).highlight_style(views::highlight(true));
    app.device_list_state
        .select(app.device_cursor.selected(len));
    frame.render_stateful_widget(list, main, &mut app.device_list_state);
    app.hits.page_list = Some(ListHit {
        inner: main,
        offset: app.device_list_state.offset(),
        len,
    });
    title
}

/// The default-output chooser: a popup over Settings. Row 0 is System default.
pub fn render_default_popup(frame: &mut Frame, popup: Rect, app: &mut App, state: &PlayerState) {
    let items = device_items(app, state, true, views::inner_width(popup));
    let len = items.len();
    let inner = views::draw_popup(frame, popup, DEFAULT_TITLE, DEFAULT_HINT);
    let list = List::new(items).highlight_style(views::highlight(true));
    app.device_list_state
        .select(app.device_cursor.selected(len));
    frame.render_stateful_widget(list, inner, &mut app.device_list_state);
    app.hits.overlay_list = Some(ListHit {
        inner,
        offset: app.device_list_state.offset(),
        len,
    });
}

/// One row per device, `▶` on the one in use. For the default-output chooser the rows
/// are System default first, and the one in use is the saved default.
fn device_items(
    app: &App,
    state: &PlayerState,
    default_chooser: bool,
    width: usize,
) -> Vec<ListItem<'static>> {
    let mut rows: Vec<(bool, String)> = Vec::new();
    if default_chooser {
        rows.push((app.default_device.is_none(), SYSTEM_DEFAULT.to_string()));
    }
    for device in &app.devices {
        let in_use = if default_chooser {
            app.default_device.as_deref() == Some(device.id.as_str())
        } else {
            state.device_id.as_deref() == Some(device.id.as_str())
                || (state.device_id.is_none() && device.is_default)
        };
        let tag = if device.is_default { " (default)" } else { "" };
        rows.push((in_use, format!("{}{tag}", device.name)));
    }
    rows.into_iter()
        .map(|(in_use, text)| {
            let marker = if in_use { "▶ " } else { "  " };
            let label = format::truncate(&text, width.saturating_sub(4));
            ListItem::new(Line::from(vec![
                Span::styled(marker, theme::playing()),
                Span::styled(
                    label,
                    if in_use {
                        theme::playing()
                    } else {
                        theme::text()
                    },
                ),
            ]))
        })
        .collect()
}
