//! The output device picker.
//!
//! Worth its own page in a player that cares about the signal path: the device
//! decides whether the file's own sample rate can be used at all. Settings opens the
//! same list as a popup to choose the default output, with System default first.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph};
use znicz_core::{AudioDeviceInfo, PlayerState};

use crate::app::{App, FilterScope, underlying_in};
use crate::format;
use crate::hit::ListHit;
use crate::theme;
use crate::views::window::visible_window;
use crate::views::{self, MainTitle, pages};

const DEFAULT_TITLE: &str = "Default output device";
const DEFAULT_HINT: &str = "Enter choose · Esc back";
const SYSTEM_DEFAULT: &str = "System default";
const NO_DEVICES: &str = "No output devices found. Press Ctrl-r to look again.";

/// The Devices page in the main area. Its title names the open stream.
pub fn render_page(frame: &mut Frame, main: Rect, app: &mut App, state: &PlayerState) -> MainTitle {
    let focused = views::main_focused(app);
    let title = MainTitle {
        text: pages::device_title(pages::open_format(state).as_deref()),
        right: None,
        focused,
    };
    // The filter row comes before the placeholder, so a `/` on an empty page is seen.
    let (main, filter_row) = views::pages::split_filter_row(app, main);
    if let Some(row) = filter_row {
        views::pages::draw_filter_row(frame, row, app);
    }
    // The chooser always has its System default row, so only this page can be empty.
    if app.devices.is_empty() {
        frame.render_widget(Paragraph::new(views::placeholder(NO_DEVICES)), main);
        return title;
    }

    // Only the rows on screen are built, as the other lists do.
    let len = app.device_rows();
    let selected = app.device_cursor.selected(len);
    let window = visible_window(
        len,
        selected,
        app.device_list_state.offset(),
        usize::from(main.height),
    );
    let kept = window
        .clone()
        .filter_map(|shown| underlying_in(app.page_filter.as_ref(), FilterScope::Devices, shown));
    let items: Vec<ListItem> = kept
        .filter_map(|row| app.devices.get(row).map(|device| (row, device)))
        .map(|(_, device)| {
            let in_use = device_in_use(app, state, device, false);
            device_row(in_use, &device_label(device), usize::from(main.width))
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
    app.device_list_state.select(selected);
    *app.device_list_state.offset_mut() = window.start;
    app.hits.page_list = Some(ListHit {
        inner: main,
        offset: window.start,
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

/// The name a device row shows, with its `(default)` tag. The `/` filter matches this text.
pub(crate) fn device_label(device: &AudioDeviceInfo) -> String {
    let tag = if device.is_default { " (default)" } else { "" };
    format!("{}{tag}", device.name)
}

/// Whether a device's row is the one in use: the output the stream is on, or on the
/// chooser, the saved default.
fn device_in_use(
    app: &App,
    state: &PlayerState,
    device: &AudioDeviceInfo,
    default_chooser: bool,
) -> bool {
    if default_chooser {
        app.default_device.as_deref() == Some(device.id.as_str())
    } else {
        state.device_id.as_deref() == Some(device.id.as_str())
            || (state.device_id.is_none() && device.is_default)
    }
}

/// One row, `▶` on the one in use.
fn device_row(in_use: bool, text: &str, width: usize) -> ListItem<'static> {
    let marker = if in_use { "▶ " } else { "  " };
    let label = format::truncate(text, width.saturating_sub(4));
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
        rows.push((
            device_in_use(app, state, device, default_chooser),
            device_label(device),
        ));
    }
    rows.into_iter()
        .map(|(in_use, text)| device_row(in_use, &text, width))
        .collect()
}
