//! The wide shape's player panel: the now-playing text, then the whole queue
//! under a `Queue · N · total` divider.

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::Paragraph;
use znicz_core::PlayerState;

use crate::app::{App, Focus};
use crate::cover::CoverKey;
use crate::format;
use crate::layout::FrameLayout;
use crate::stage_model::TransportModel;
use crate::views::{chrome, now_playing, queue, spotify, stage};

/// Draws the panel's parts that `layout` gives room to. `cover` is the rect the cover is
/// drawn in, at the top of the now-playing rect, and the cover to draw there (`None` is the logo).
pub fn render(
    frame: &mut Frame,
    layout: &FrameLayout,
    app: &mut App,
    state: &PlayerState,
    cover: Option<(Rect, Option<&CoverKey>)>,
) {
    if let Some(area) = layout.panel_now_playing {
        let text = match cover {
            Some((cover_area, key)) => {
                stage::render_cover(frame, cover_area, app, key);
                Rect {
                    y: area.y + cover_area.height,
                    height: area.height.saturating_sub(cover_area.height),
                    ..area
                }
            }
            None => area,
        };
        let model = transport_model(app, state);
        now_playing::render_now_playing_block(frame, text, app, &model);
    }

    let (Some(title_row), Some(queue_rect)) = (layout.panel_title, layout.panel_queue) else {
        return;
    };
    render_queue_column(
        frame,
        title_row,
        chrome::joined_divider_title,
        queue_rect,
        app,
        state,
    );
    draw_message(frame, queue_rect, app);
}

/// The queue column: its `Queue · N · total` title drawn by `draw_title` on `title_row`, then
/// the queue's rows in `queue_rect`. Spotify mode shows Spotify's queue as `Queue · N` (no
/// total: its rows are only counted, never summed per frame). The wide Browse panel draws
/// the title in its own divider row, and Stage's queue column in the top edge.
pub(crate) fn render_queue_column(
    frame: &mut Frame,
    title_row: Rect,
    draw_title: fn(&mut Buffer, Rect, &str, bool),
    queue_rect: Rect,
    app: &mut App,
    state: &PlayerState,
) {
    let focused = app.focus == Focus::Queue;
    if app.in_spotify_mode() {
        let title = spotify_queue_title(app);
        draw_title(frame.buffer_mut(), title_row, &title, focused);
        spotify::render_queue_rows(frame, queue_rect, app);
        return;
    }
    let stats = app.queue_stats(state);
    let title = queue_title(state.queue.len(), &stats);
    draw_title(frame.buffer_mut(), title_row, &title, focused);
    app.queue_title_slot =
        queue::title_slot(&stats, state.queue.len(), usize::from(queue_rect.width));
    app.clamp_queue_pan(state);
    queue::render_body(frame, queue_rect, app, state, focused);
}

/// The transport the panel and the narrow bar show: Spotify's in Spotify mode, else Znicz's.
pub(crate) fn transport_model(app: &App, state: &PlayerState) -> TransportModel {
    if app.in_spotify_mode() {
        TransportModel::from_spotify(
            &app.spotify_state,
            crate::spotify_mode::now_unix_ms(),
            app.spotify_mute_restore.is_some(),
        )
    } else {
        TransportModel::from_player(state)
    }
}

/// `Queue · N` for Spotify's queue: the playing track and the ones after it. `Queue`
/// alone until the first read answers.
fn spotify_queue_title(app: &App) -> String {
    match &app.spotify_queue {
        Some((current, next)) => {
            format!("Queue · {}", usize::from(current.is_some()) + next.len())
        }
        None => "Queue".to_string(),
    }
}

/// `Queue · N`, with the total length when every entry's length is known.
fn queue_title(len: usize, stats: &queue::QueueStats) -> String {
    match stats.total {
        Some(total) => format!("Queue · {len} · {}", format::duration(total)),
        None => format!("Queue · {len}"),
    }
}

/// The latest message, right-aligned on the last row of the queue, only while one is
/// live. It takes only the columns its text needs; the queue row to its left stays.
fn draw_message(frame: &mut Frame, area: Rect, app: &App) {
    let scanning = app.library_status.scanning.clone();
    let spotify = now_playing::spotify_message(app);
    let live = app.toasts.current().is_some()
        || scanning.is_some()
        || spotify.is_some()
        || app.toasts.unread_alerts().is_some();
    if !live || area.height == 0 || area.width == 0 {
        return;
    }
    // The message line is laid out over the full width; its own padding is spaces at
    // either end, so the text is the part between the first and last visible cell.
    let line = now_playing::message_line(
        &app.toasts,
        scanning.as_ref(),
        spotify.as_deref(),
        usize::from(area.width),
    );
    let text: Vec<char> = line.spans.iter().flat_map(|s| s.content.chars()).collect();
    let lead = text.iter().take_while(|c| c.is_whitespace()).count();
    let used = text
        .iter()
        .rposition(|c| !c.is_whitespace())
        .map_or(0, |last| last + 1);
    if used <= lead {
        return;
    }
    let width = (used - lead) as u16;
    let row = Rect {
        x: area.right() - width,
        y: area.bottom() - 1,
        width,
        height: 1,
    };
    // Scrolling left by `lead` shows exactly the message's columns of the full line.
    let scroll = u16::try_from(lead).unwrap_or(u16::MAX);
    frame.render_widget(Paragraph::new(line).scroll((0, scroll)), row);
}
