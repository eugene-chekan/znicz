//! Drawing. Each pane lives in its own module; this one lays out the frame.

pub mod chrome;
mod devices;
mod help;
mod library;
mod messages;
mod now_playing;
mod panel;
mod playlist_picker;
mod playlists;
pub(crate) mod queue;
mod radio;
mod settings;
pub mod sidebar;
mod spotify;

pub mod stage;
mod status;
mod update;
pub mod window;

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use znicz_core::PlayerState;

use crate::app::{App, Modal};
use crate::format;
use crate::hit::HitMap;
use crate::layout::FrameInput;
use crate::line_edit::LineEdit;
use crate::theme;
use crate::toast::Level;
use chrome::{Chrome, junction_glyph};

/// What a main-area view puts in the top edge: its title, a note on the right, and focus.
pub(crate) struct MainTitle {
    pub text: String,
    pub right: Option<String>,
    pub focused: bool,
}

pub fn render(frame: &mut Frame, app: &mut App, state: &PlayerState) {
    app.hits = HitMap::default();
    app.refresh_playing(state);
    app.sync_queue_marks(state.queue.revision());
    app.poll_library();
    let area = frame.area();
    let stage = app.view == crate::app::View::Stage;
    // The shape's rules fix `queue_open` before the layout that depends on it.
    app.apply_shape(crate::layout::shape_for(area));
    let layout = crate::layout::frame_layout(
        area,
        FrameInput {
            stage,
            queue_open: app.queue_open,
            cover_rows: 0,
        },
    );
    let compact = area.height < crate::layout::COMPACT_HEIGHT;

    // The list region: the main area in Browse, the Stage area in Stage.
    let list = if stage {
        layout.stage.unwrap_or_default()
    } else {
        layout.main
    };
    app.list_width = list.width;
    app.list_height = list.height;
    if !stage {
        // The narrow frame's right border opens the drawer; the wide panel is always there.
        app.hits.queue_toggle =
            (layout.shape == crate::layout::FrameShape::Narrow && area.width > 0).then(|| Rect {
                x: area.right() - 1,
                y: list.y,
                width: 1,
                height: list.height,
            });
        let lib_w = crate::layout::strip_width(list, app.drawer_over_main());
        app.hits.library_pane = Some(Rect {
            x: list.x,
            y: list.y,
            width: lib_w,
            height: list.height,
        });
    }

    // Modals cover the frame's interior above the bar (or the Stage message row), full width.
    let interior_bottom = layout
        .bar_divider
        .map(|bar| bar.y)
        .or(layout.message_row.map(|row| row.y))
        .unwrap_or(area.bottom().saturating_sub(1));
    let modal_region = Rect {
        x: area.x.saturating_add(1),
        y: area.y.saturating_add(1),
        width: area.width.saturating_sub(2),
        height: interior_bottom.saturating_sub(area.y.saturating_add(1)),
    };

    chrome::draw_frame(frame.buffer_mut(), area, &Chrome::STYLE1);
    draw_dividers(frame.buffer_mut(), area, &layout);
    if let Some(sidebar) = layout.sidebar {
        let row = Rect {
            x: sidebar.x,
            y: area.y,
            width: sidebar.width.saturating_sub(1),
            height: 1,
        };
        chrome::edge_divider_title(frame.buffer_mut(), row, "znicz", false);
        // The column minus its divider; the divider is drawn with the other dividers.
        let inner = Rect {
            width: sidebar.width.saturating_sub(1),
            ..sidebar
        };
        sidebar::render(frame, inner, app);
    }

    let main_title = if stage {
        // Stage keeps the cover it showed before a queue or a modal covered it.
        let covered = app.modal != Modal::None
            || match crate::layout::drawer(list, app.queue_open) {
                crate::layout::Drawer::Overlay(rect) | crate::layout::Drawer::Sheet(rect) => {
                    stage::stage_layout_for(list, app, app.shown_tui())
                        .cover
                        .is_some_and(|cover| cover.intersects(rect))
                }
                crate::layout::Drawer::Closed => false,
            };
        app.stage_frozen = match (covered, app.stage_frozen) {
            (true, Some(frozen)) => Some(frozen),
            (true, None) => Some(app.tui),
            (false, _) => None,
        };
        let model = stage::model_for(app, state);
        stage::render(frame, list, app, &model);
        if let Some(message_row) = layout.message_row {
            let scanning = app.library_status.scanning.clone();
            frame.render_widget(
                Paragraph::new(now_playing::message_line(
                    &app.toasts,
                    scanning.as_ref(),
                    now_playing::spotify_message(app).as_deref(),
                    usize::from(message_row.width),
                )),
                message_row,
            );
        }
        None
    } else {
        app.stage_frozen = None;
        app.title_slot = library::title_slot(
            &app.library,
            crate::layout::strip_inner(list, app.drawer_over_main()),
        );
        app.library.clamp_pan(
            app.title_slot,
            crate::layout::strip_inner(list, app.drawer_over_main()),
            app.playing.as_ref(),
        );

        let title = if app.in_spotify_mode() {
            spotify::render_browser(frame, list, app)
        } else {
            library::render(frame, list, app)
        };
        if let Some(bar) = layout.bar {
            let transport = panel::transport_model(app, state);
            now_playing::render_transport(frame, bar, app, &transport, !compact);
        }
        if layout.shape == crate::layout::FrameShape::Wide {
            panel::render(frame, &layout, app, state);
        }
        Some(title)
    };
    if let Some(title) = main_title {
        draw_main_title(frame.buffer_mut(), layout.top_edge, list, &title);
    }

    // The drawer is drawn over the main area in the narrow shape; Stage keeps its own queue
    // drawer at every width.
    let drawer_here = stage || layout.shape == crate::layout::FrameShape::Narrow;
    match crate::layout::drawer(list, app.queue_open) {
        crate::layout::Drawer::Overlay(rect) | crate::layout::Drawer::Sheet(rect)
            if drawer_here =>
        {
            frame.render_widget(Clear, rect);
            if app.in_spotify_mode() {
                spotify::render_queue(frame, rect, app);
            } else {
                let stats = queue::stats(app, &state.queue);
                app.queue_title_slot =
                    queue::title_slot(&stats, state.queue.len(), crate::views::inner_width(rect));
                app.clamp_queue_pan(state);
                queue::render(frame, rect, app, state, &stats);
            }
        }
        _ => {}
    }

    status::render_footer(frame, chrome::edge_text_area(layout.bottom_edge), app);

    match app.modal {
        Modal::Help => help::render(frame, modal_region, app),
        Modal::Devices => devices::render_modal(frame, modal_region, app, state),
        Modal::Playlists => playlists::render_modal(frame, modal_region, app),
        Modal::PlaylistPicker => playlist_picker::render_modal(frame, modal_region, app),
        Modal::Radio => radio::render_modal(frame, modal_region, app),
        Modal::Messages => messages::render_modal(frame, modal_region, app),
        Modal::Update => update::render_modal(frame, modal_region, app),
        Modal::Settings => settings::render(frame, modal_region, app),
        Modal::SpotifyDevices => spotify::render_devices(frame, modal_region, app),
        Modal::None => {}
    }
}

/// The main area's title in the top edge, over the main area's columns.
fn draw_main_title(buf: &mut Buffer, top: Rect, main: Rect, title: &MainTitle) {
    if top.height == 0 || main.width == 0 {
        return;
    }
    let row = Rect {
        x: main.x,
        y: top.y,
        width: main.width,
        height: 1,
    };
    chrome::edge_pane(buf, row, &title.text, title.focused, title.right.as_deref());
}

/// The inner dividers: the sidebar's and the panel's vertical lines, and the bar's
/// horizontal line. Each joins the edges and lines it meets.
fn draw_dividers(buf: &mut Buffer, area: Rect, layout: &crate::layout::FrameLayout) {
    let chrome = Chrome::STYLE1;
    let style = theme::border_active();
    let set = &chrome.set;
    if let Some(bar) = layout.bar_divider {
        buf.set_string(
            bar.x,
            bar.y,
            set.horizontal.repeat(usize::from(bar.width)),
            style,
        );
        let left = junction_glyph(&chrome, true, true, false, true);
        let right = junction_glyph(&chrome, true, true, true, false);
        buf.set_string(area.x, bar.y, left, style);
        buf.set_string(area.right().saturating_sub(1), bar.y, right, style);
    }
    let columns = [
        layout
            .sidebar
            .map(|s| s.right().saturating_sub(1))
            .zip(layout.sidebar),
        layout.panel.map(|p| p.x).zip(layout.panel),
    ];
    for (x, rows) in columns.into_iter().flatten() {
        for y in rows.y..rows.bottom() {
            buf.set_string(x, y, set.vertical, style);
        }
        // Joins the top edge above, and the line below when the column ends on one.
        if rows.y == layout.top_edge.bottom() {
            let glyph = junction_glyph(&chrome, false, true, true, true);
            buf.set_string(x, layout.top_edge.y, glyph, style);
        }
        let closed_below = rows.bottom() == layout.bottom_edge.y
            || layout.bar_divider.is_some_and(|bar| bar.y == rows.bottom());
        if closed_below {
            let glyph = junction_glyph(&chrome, true, false, true, true);
            buf.set_string(x, rows.bottom(), glyph, style);
        }
    }
}

pub(crate) fn level_mark(level: Level) -> (&'static str, Style) {
    match level {
        Level::Info => ("●", theme::info()),
        Level::Success => ("●", theme::good()),
        Level::Warn => ("▲", theme::warn()),
        Level::Error => ("x", theme::bad()),
    }
}

/// Top-right cell for the close control (`X`), inside the border row.
pub(crate) fn close_button_rect(area: Rect) -> Option<Rect> {
    if area.width < 3 || area.height < 1 {
        return None;
    }
    Some(Rect {
        x: area.x + area.width - 2,
        y: area.y,
        width: 1,
        height: 1,
    })
}

pub(crate) fn close_title() -> Line<'static> {
    // Single "X", right-aligned into the titles strip (inside the borders). That
    // lands on `area.x + width - 2`, matching `close_button_rect`. A padded
    // " X " put the glyph one cell left of the hit.
    Line::from(Span::styled("X", theme::key())).right_aligned()
}

/// Border for a pane, highlighted when it has focus.
pub(crate) fn pane_block(title: &str, focused: bool, right: Option<String>) -> Block<'static> {
    let style = if focused {
        theme::border_active()
    } else {
        theme::border_idle()
    };

    let mut block = Block::default()
        .borders(Borders::ALL)
        .border_style(style)
        .title(Span::styled(
            format!(" {title} "),
            if focused {
                theme::title()
            } else {
                theme::dim()
            },
        ));

    if let Some(right) = right {
        block = block.title_bottom(
            Line::from(Span::styled(format!(" {right} "), theme::dim())).right_aligned(),
        );
    }
    block
}

/// A one-line prompt: prefix, typed text, and a block caret at the cursor.
pub(crate) fn prompt_line(prefix: &str, edit: &LineEdit) -> Line<'static> {
    let (before, after) = edit.split_at_cursor();
    Line::from(vec![
        Span::styled(prefix.to_string(), theme::key()),
        Span::styled(before.to_string(), theme::strong()),
        Span::styled("█", theme::progress()),
        Span::styled(after.to_string(), theme::strong()),
    ])
}

/// The same prompt row without a caret, for the unfocused field of a two-line form.
pub(crate) fn prompt_line_idle(prefix: &str, text: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(prefix.to_string(), theme::dim()),
        Span::styled(text.to_string(), theme::strong()),
    ])
}

/// A row that fills a pane which has nothing to show.
pub(crate) fn placeholder(text: &str) -> Line<'static> {
    Line::from(Span::styled(text.to_string(), theme::dim()))
}

/// Width available inside a bordered pane.
pub(crate) fn inner_width(area: Rect) -> usize {
    area.width.saturating_sub(2) as usize
}

/// Highlight for the selected row: accent when the list has focus, grey otherwise.
pub(crate) fn highlight(focused: bool) -> Style {
    if focused {
        theme::selected()
    } else {
        theme::selected_idle()
    }
}

const CRUMB_SEPARATOR: &str = " › ";

/// `Library › Artist › Album`, fitted to `width` characters.
///
/// Middle segments shrink first, then the last; the first is never shortened.
pub(crate) fn breadcrumb(parts: &[&str], width: usize) -> String {
    let mut parts: Vec<String> = parts.iter().map(|p| p.to_string()).collect();
    let joined = |parts: &[String]| parts.join(CRUMB_SEPARATOR);
    let len = parts.len();
    if len > 1 {
        for i in (1..len - 1).chain(std::iter::once(len - 1)) {
            let over = joined(&parts).chars().count().saturating_sub(width);
            if over == 0 {
                break;
            }
            let keep = parts[i].chars().count().saturating_sub(over).max(1);
            parts[i] = format::truncate(&parts[i], keep);
        }
    }
    format::truncate(&joined(&parts), width)
}

/// Room for a pane title: the width minus corners and the padding spaces.
pub(crate) fn title_width(area: Rect) -> usize {
    usize::from(area.width).saturating_sub(4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_breadcrumb_is_joined_whole() {
        assert_eq!(
            breadcrumb(&["Library", "Miles", "Kind of Blue"], 40),
            "Library › Miles › Kind of Blue"
        );
    }

    #[test]
    fn middle_segments_shrink_before_the_last() {
        let crumb = breadcrumb(&["Library", "Miles Davis Quintet", "Kind of Blue"], 30);
        assert_eq!(crumb.chars().count(), 30);
        assert!(crumb.starts_with("Library › "), "{crumb}");
        assert!(crumb.ends_with(" › Kind of Blue"), "{crumb}");
    }

    #[test]
    fn library_is_never_shortened() {
        let crumb = breadcrumb(&["Library", "Miles", "Kind of Blue"], 16);
        assert!(crumb.starts_with("Library"), "{crumb}");
        assert!(crumb.chars().count() <= 16, "{crumb}");
    }
}
