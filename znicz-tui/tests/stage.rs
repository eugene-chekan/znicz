//! The Stage view: toggling, keys, and drawing.

use std::path::PathBuf;
use std::time::Duration;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use znicz_core::{
    AudioConfig, OutputInfo, PlaybackStatus, PlayerState, TrackInfo, TrackTags, spawn_player,
};
use znicz_tui::{App, View, views};

fn app() -> App {
    let (player, _thread) = spawn_player(AudioConfig::default());
    App::with_library(player, None)
}

fn press(app: &mut App, c: char) {
    app.on_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
}

fn draw_with(app: &mut App, state: &PlayerState, w: u16, h: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    terminal.draw(|f| views::render(f, app, state)).unwrap();
    let buf = terminal.backend().buffer();
    let mut out = String::new();
    for y in 0..buf.area().height {
        for x in 0..buf.area().width {
            out.push_str(buf[(x, y)].symbol());
        }
        out.push('\n');
    }
    out
}

fn playing() -> PlayerState {
    PlayerState {
        status: PlaybackStatus::Playing,
        current_track: Some(TrackInfo {
            path: Some(PathBuf::from("/music/sour-times.flac")),
            url: None,
            icy_stream_url: None,
            title: "Sour Times".into(),
            codec: "FLAC".into(),
            sample_rate: 96_000,
            channels: 2,
            bits_per_sample: Some(24),
            bitrate_kbps: Some(2882),
            duration: Some(Duration::from_secs(251)),
            tags: TrackTags {
                artist: Some("Portishead".into()),
                album: Some("Dummy".into()),
                ..TrackTags::default()
            },
        }),
        device_name: Some("Topping E30 II".into()),
        output: Some(OutputInfo {
            sample_rate: 96_000,
            channels: 2,
            sample_format: "f32".into(),
            bit_perfect: true,
        }),
        ..PlayerState::default()
    }
}

#[test]
fn v_toggles_stage() {
    let mut app = app();
    press(&mut app, 'v');
    assert_eq!(app.view, View::Stage);
    press(&mut app, 'v');
    assert_eq!(app.view, View::Browse);
}

#[test]
fn esc_closes_the_drawer_first_then_leaves_stage() {
    let mut app = app();
    press(&mut app, 'v');
    press(&mut app, ']');
    assert!(app.queue_open);
    app.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(!app.queue_open);
    assert_eq!(app.view, View::Stage);
    app.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert_eq!(app.view, View::Browse);
}

#[test]
fn library_keys_do_nothing_on_stage() {
    let mut app = app();
    press(&mut app, 'v');
    press(&mut app, '/');
    assert!(!app.library.is_typing());
    press(&mut app, 'F');
    assert!(app.folder_prompt.is_none());
}

#[test]
fn stage_draws_details_and_the_signal_panel() {
    let mut app = app();
    app.view = View::Stage;
    let screen = draw_with(&mut app, &playing(), 120, 40);
    for want in [
        "Sour Times",
        "Portishead",
        "Signal",
        "bit perfect",
        "Topping E30 II",
    ] {
        assert!(screen.contains(want), "missing {want:?}:\n{screen}");
    }
    assert!(
        !screen.contains("Library"),
        "no library pane on stage:\n{screen}"
    );
}

#[test]
fn stage_draws_at_every_size() {
    let mut app = app();
    app.view = View::Stage;
    for &(w, h) in &[
        (80u16, 24u16),
        (120, 40),
        (48, 14),
        (60, 18),
        (40, 12),
        (30, 8),
        (20, 5),
        (10, 3),
    ] {
        let screen = draw_with(&mut app, &playing(), w, h);
        assert_eq!(screen.lines().count(), usize::from(h));
    }
}

fn app_with_library_rows() -> App {
    let mut library = znicz_library::Library::open_in_memory().expect("open library");
    for (path, title, artist, album) in [
        ("/music/a1.flac", "So What", "Miles", "Kind of Blue"),
        ("/music/b1.flac", "Roads", "Portishead", "Dummy"),
    ] {
        library
            .upsert_track_for_test(
                std::path::Path::new(path),
                title,
                Some(artist.into()),
                Some(album.into()),
                None,
            )
            .expect("insert track");
    }
    let (player, _thread) = spawn_player(AudioConfig::default());
    App::with_library(player, Some(library))
}

#[test]
fn tab_on_stage_does_not_move_the_hidden_library_columns() {
    let mut app = app_with_library_rows();
    let before = app.library.column_focus();
    press(&mut app, 'v');
    press(&mut app, ']');
    app.on_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    assert_eq!(app.library.column_focus(), before);
    assert!(app.queue_open);
}

#[test]
fn alt_arrow_on_stage_does_not_pan_the_hidden_library() {
    let mut app = app_with_library_rows();
    press(&mut app, 'v');
    app.on_key(KeyEvent::new(KeyCode::Right, KeyModifiers::ALT));
    assert_eq!(app.library.h_offset(), 0);
}

#[test]
fn i_toggles_stage_too() {
    let mut app = app();
    press(&mut app, 'i');
    assert_eq!(app.view, View::Stage);
    press(&mut app, 'i');
    assert_eq!(app.view, View::Browse);
}

#[test]
fn the_stage_footer_offers_browse() {
    let mut app = app();
    app.view = View::Stage;
    let screen = draw_with(&mut app, &playing(), 100, 30);
    let footer = screen.lines().last().unwrap();
    assert!(footer.contains("v browse"), "{footer}");
    assert!(footer.contains("Space pause"), "{footer}");
}

#[test]
fn the_queue_sheet_covers_the_whole_stage_area() {
    let mut app = app();
    app.view = View::Stage;
    app.queue_open = true;
    let screen = draw_with(&mut app, &playing(), 60, 24);
    // Stage spans rows 1..21: below the top edge, above the message row (22) and the bottom edge.
    let last_stage_row = screen.lines().nth(21).unwrap();
    // The drawer is a popup box now: its bottom-left corner is rounded.
    assert!(last_stage_row.contains('╰'), "{screen}");
}

#[test]
fn tab_keeps_focus_on_the_queue_while_on_stage() {
    let mut app = app();
    app.view = View::Stage;
    draw_with(&mut app, &playing(), 120, 40);
    press(&mut app, ']');
    assert!(app.queue_open, "] opens a closed drawer");
    let focus = app.focus;
    draw_with(&mut app, &playing(), 120, 40);
    app.on_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    assert!(app.queue_open);
    assert_eq!(app.focus, focus, "Tab: no swap to the hidden library");
    app.on_key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::NONE));
    assert_eq!(app.focus, focus, "BackTab: no swap to the hidden library");
}

#[test]
fn ctrl_r_does_not_reload_the_hidden_library_on_stage() {
    let mut app = app();
    app.view = View::Stage;
    app.on_key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL));
    assert!(app.toasts.current().is_none());
}

#[test]
fn clicking_the_right_edge_on_stage_does_not_open_the_queue() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let mut app = app();
    app.view = View::Stage;
    draw_with(&mut app, &playing(), 120, 40);
    app.on_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 119,
        row: 5,
        modifiers: KeyModifiers::NONE,
    });
    assert!(!app.queue_open);
}

fn queued_and_playing(app: &mut App, names: &[&str]) -> PlayerState {
    use znicz_core::{Command, QueueItem};
    let items: Vec<QueueItem> = names
        .iter()
        .map(|name| QueueItem::file(format!("/music/{name}.flac")))
        .collect();
    app.player
        .send_blocking(Command::QueueAdd(items))
        .expect("queue add");
    let mut state = app.state();
    let playing = playing();
    state.status = playing.status;
    state.current_track = playing.current_track;
    state.output = playing.output;
    state.device_name = playing.device_name;
    state
}

fn column_of(screen: &str, y: usize, text: &str) -> Option<usize> {
    let row = screen.lines().nth(y)?;
    let byte = row.find(text)?;
    Some(row[..byte].chars().count())
}

#[test]
fn stage_at_120x40_has_no_sidebar_and_no_main_area() {
    let mut app = app_with_library_rows();
    press(&mut app, 'v');
    let screen = draw_with(&mut app, &playing(), 120, 40);
    assert!(!screen.contains("Library"), "{screen}");
    assert!(!screen.contains("znicz"), "{screen}");
    // The title is in the top edge, row 0: the corner, one dash, a space, then the text.
    let title = column_of(&screen, 0, "Now playing").expect("the Stage title in the top edge");
    assert_eq!(title, 3, "{screen}");
}

#[test]
fn stage_with_the_queue_shows_it_in_the_right_part() {
    let mut app = app();
    press(&mut app, 'v');
    press(&mut app, ']');
    let state = queued_and_playing(&mut app, &["q1", "q2", "q3", "q4"]);
    let screen = draw_with(&mut app, &state, 120, 40);
    let queue = column_of(&screen, 0, "Queue · 4").expect("the queue title in the top edge");
    assert!(queue >= 81, "the queue is in the right part, at {queue}");
    // The body starts under the top edge, so the details are on row 1.
    let details = column_of(&screen, 1, "Sour Times").expect("the Stage details");
    assert!(details < 80, "the Stage details stay left, at {details}");
}

#[test]
fn stage_at_48x14_is_the_panel_with_a_message_row() {
    let mut app = app();
    app.toasts.info("saved the queue");
    press(&mut app, 'v');
    let screen = draw_with(&mut app, &playing(), 48, 14);
    let message = screen.lines().nth(12).expect("row 12");
    assert!(message.contains("saved the queue"), "{screen}");
    let footer = screen.lines().nth(13).expect("row 13");
    assert!(footer.contains("Space pause"), "{screen}");
}
