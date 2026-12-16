//! The wide shape's player panel: the now-playing text, then the whole queue
//! under a `Queue · N · total` divider.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::widgets::Paragraph;
use znicz_core::PlayerState;

use crate::app::{App, Focus};
use crate::format;
use crate::layout::FrameLayout;
use crate::stage_model::TransportModel;
use crate::views::{chrome, now_playing, queue, spotify};

/// Draws the panel's parts that `layout` gives room to.
pub fn render(frame: &mut Frame, layout: &FrameLayout, app: &mut App, state: &PlayerState) {
    let focused = app.focus == Focus::Queue;
    if let Some(area) = layout.panel_now_playing {
        let model = transport_model(app, state);
        now_playing::render_now_playing_block(frame, area, app, &model);
    }

    let spotify_mode = app.in_spotify_mode();
    let stats = queue::stats(app, &state.queue);
    if let Some(row) = layout.panel_title {
        let title = if spotify_mode {
            "Spotify queue".to_string()
        } else {
            queue_title(state.queue.len(), &stats)
        };
        chrome::divider_title(frame.buffer_mut(), row, &title, focused);
    }

    let Some(area) = layout.panel_queue else {
        return;
    };
    if spotify_mode {
        spotify::render_queue(frame, area, app);
        return;
    }
    app.queue_title_slot = queue::title_slot(&stats, state.queue.len(), usize::from(area.width));
    app.clamp_queue_pan(state);
    queue::render_body(frame, area, app, state, focused);
    draw_message(frame, area, app);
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

/// `Queue · N`, with the total length when every entry's length is known.
fn queue_title(len: usize, stats: &queue::QueueStats) -> String {
    match stats.total {
        Some(total) => format!("Queue · {len} · {}", format::duration(total)),
        None => format!("Queue · {len}"),
    }
}

/// The latest message, on the last row of the queue, only while one is live.
fn draw_message(frame: &mut Frame, area: Rect, app: &App) {
    let scanning = app.library_status.scanning.clone();
    let spotify = now_playing::spotify_message(app);
    let live = app.toasts.current().is_some()
        || scanning.is_some()
        || spotify.is_some()
        || app.toasts.unread_alerts().is_some();
    if !live || area.height == 0 {
        return;
    }
    let line = now_playing::message_line(
        &app.toasts,
        scanning.as_ref(),
        spotify.as_deref(),
        usize::from(area.width),
    );
    let row = Rect {
        y: area.bottom() - 1,
        height: 1,
        ..area
    };
    frame.render_widget(Paragraph::new(line), row);
}
