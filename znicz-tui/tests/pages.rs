//! The pages in the main area: how each one opens, closes and keeps its place.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use znicz_core::{AudioConfig, PlayerHandle, Station, save_stations, spawn_player};
use znicz_tui::app::{Page, View};
use znicz_tui::{App, Focus, Modal, RadioPrompt, views};

fn player() -> PlayerHandle {
    let (player, _thread) = spawn_player(AudioConfig::default());
    player
}

fn new_app() -> App {
    App::with_library(player(), None)
}

/// An app whose station and playlist files live in a fresh temporary folder.
fn fixture() -> (App, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = new_app();
    app.stations_path = dir.path().join("stations.toml");
    app.playlists_dir = dir.path().join("playlists");
    (app, dir)
}

fn press(app: &mut App, code: KeyCode) {
    app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn press_char(app: &mut App, c: char) {
    press(app, KeyCode::Char(c));
}

fn draw(app: &mut App, width: u16, height: u16) {
    let state = app.state();
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test terminal");
    terminal
        .draw(|frame| views::render(frame, app, &state))
        .expect("draw");
}

fn station(name: &str) -> Station {
    Station {
        name: name.into(),
        url: format!("https://example.com/{name}"),
        art: None,
        cover_search: true,
    }
}

#[test]
fn pressing_p_opens_the_playlists_page_and_pressing_it_again_returns_to_the_library() {
    let (mut app, _dir) = fixture();
    press_char(&mut app, 'P');
    assert_eq!(app.page, Page::Playlists);
    press_char(&mut app, 'P');
    assert_eq!(app.page, Page::Library);
    assert_eq!(app.modal, Modal::None);
}

#[test]
fn pressing_r_on_the_playlists_page_switches_to_radio() {
    let (mut app, _dir) = fixture();
    press_char(&mut app, 'P');
    press_char(&mut app, 'R');
    assert_eq!(app.page, Page::Radio);
}

#[test]
fn esc_returns_to_the_library_from_each_page() {
    for (key, page) in [
        ('P', Page::Playlists),
        ('R', Page::Radio),
        (',', Page::Devices),
        ('M', Page::Messages),
        ('S', Page::Settings),
    ] {
        let (mut app, _dir) = fixture();
        press_char(&mut app, key);
        assert_eq!(app.page, page, "{key} opens {page:?}");
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.page, Page::Library, "Esc leaves {page:?}");
        assert_eq!(app.modal, Modal::None, "Esc leaves {page:?}");
    }
}

#[test]
fn esc_closes_a_radio_station_prompt_first_and_keeps_the_page() {
    let (mut app, _dir) = fixture();
    press_char(&mut app, 'R');
    press_char(&mut app, 'n');
    assert!(matches!(app.radio_prompt, Some(RadioPrompt::Form { .. })));
    press(&mut app, KeyCode::Esc);
    assert!(app.radio_prompt.is_none());
    assert_eq!(app.page, Page::Radio);
}

#[test]
fn opening_a_page_moves_focus_to_the_main_area() {
    let (mut app, _dir) = fixture();
    draw(&mut app, 80, 24);
    press_char(&mut app, ']');
    assert!(app.queue_open);
    assert_eq!(app.focus, Focus::Queue);
    press_char(&mut app, 'R');
    assert_eq!(app.focus, Focus::Library);
    assert!(!app.queue_open);
    assert_eq!(app.page, Page::Radio);
}

#[test]
fn opening_a_page_from_stage_shows_it_in_browse() {
    let (mut app, _dir) = fixture();
    press_char(&mut app, 'i');
    assert_eq!(app.view, View::Stage);
    press_char(&mut app, 'P');
    assert_eq!(app.view, View::Browse);
    assert_eq!(app.page, Page::Playlists);
}

#[test]
fn a_page_keeps_its_cursor_across_visits() {
    let (mut app, dir) = fixture();
    save_stations(
        &dir.path().join("stations.toml"),
        &[station("one"), station("two"), station("three")],
    )
    .unwrap();
    press_char(&mut app, 'R');
    app.station_cursor.set(2, 3);
    press_char(&mut app, 'P');
    press_char(&mut app, 'P');
    assert_eq!(app.page, Page::Library);
    press_char(&mut app, 'R');
    assert_eq!(app.station_cursor.selected(3), Some(2));
}

#[test]
fn opening_messages_puts_the_cursor_on_the_newest_row_as_today() {
    let mut app = new_app();
    for i in 0..3 {
        app.toasts.info(format!("m{i}"));
    }
    press_char(&mut app, 'M');
    press_char(&mut app, 'j');
    press_char(&mut app, 'j');
    assert_eq!(app.message_cursor.selected(3), Some(2));
    press(&mut app, KeyCode::Esc);
    press_char(&mut app, 'M');
    assert_eq!(app.message_cursor.selected(3), Some(0));
}

/// Draws one frame and returns its buffer.
fn draw_buffer(app: &mut App, width: u16, height: u16) -> Buffer {
    let state = app.state();
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test terminal");
    terminal
        .draw(|frame| views::render(frame, app, &state))
        .expect("draw");
    terminal.backend().buffer().clone()
}

fn row_text(buf: &Buffer, y: u16) -> String {
    (0..buf.area.width)
        .map(|x| buf[(x, y)].symbol().to_string())
        .collect()
}

/// The column (in characters) where `text` starts in `row`.
fn column_of(row: &str, text: &str) -> Option<usize> {
    row.find(text).map(|byte| row[..byte].chars().count())
}

#[test]
fn the_messages_page_has_no_popup_box_and_its_title_in_the_top_edge() {
    let mut app = new_app();
    press_char(&mut app, 'M');
    let buf = draw_buffer(&mut app, 120, 40);
    let column = column_of(&row_text(&buf, 0), "Messages").expect("the top edge names the page");
    assert!(
        column >= 20,
        "the title sits over the main area, at {column}"
    );
    assert!(app.hits.overlay.is_none(), "a page draws no popup box");
    assert!(app.hits.close.is_none(), "a page has no close X");
}

#[test]
fn the_messages_page_hints_stay_in_the_bottom_edge() {
    let mut app = new_app();
    press_char(&mut app, 'M');
    let buf = draw_buffer(&mut app, 120, 40);
    assert!(
        row_text(&buf, 39).contains("Esc close"),
        "{:?}",
        row_text(&buf, 39)
    );
}

#[test]
fn opening_messages_marks_them_read_and_the_sidebar_count_clears() {
    let mut app = new_app();
    app.toasts.warn("stream dropped");
    assert!(app.toasts.unread_alerts().is_some());
    let messages_count = |app: &App| {
        views::sidebar::sidebar_entries(app)
            .into_iter()
            .find(|(_, label, _)| label == "Messages")
            .and_then(|(_, _, count)| count)
    };
    assert_eq!(messages_count(&app).as_deref(), Some("1"));
    press_char(&mut app, 'M');
    assert!(app.toasts.unread_alerts().is_none());
    assert_eq!(messages_count(&app), None);
}

#[test]
fn the_devices_page_is_a_page_not_a_popup() {
    let mut app = new_app();
    draw_buffer(&mut app, 120, 40);
    press_char(&mut app, ',');
    draw_buffer(&mut app, 120, 40);
    assert_eq!(app.page, Page::Devices);
    assert_eq!(app.modal, Modal::None);
    assert!(app.hits.overlay.is_none());
}

#[test]
fn every_page_draws_at_tiny_sizes() {
    for key in ['M', ','] {
        for (width, height) in [(0u16, 0u16), (1, 1), (10, 3), (47, 13), (48, 14)] {
            let mut app = new_app();
            app.toasts.info("a message");
            press_char(&mut app, key);
            draw_buffer(&mut app, width, height);
            let frame = Rect::new(0, 0, width, height);
            if let Some(rows) = app.hits.page_list {
                assert!(
                    rows.inner.x + rows.inner.width <= frame.width
                        && rows.inner.y + rows.inner.height <= frame.height,
                    "{key}: the rows {:?} lie outside {width}x{height}",
                    rows.inner
                );
            }
        }
    }
}

#[test]
fn stage_over_the_messages_page_leaves_its_keys_inert() {
    let mut app = new_app();
    app.toasts.info("kept");
    press_char(&mut app, 'M');
    press_char(&mut app, 'i');
    assert_eq!(app.view, View::Stage);
    press_char(&mut app, 'C');
    assert_eq!(
        app.toasts.history_len(),
        1,
        "C does nothing on the hidden page"
    );
    press_char(&mut app, 'i');
    assert_eq!(app.view, View::Browse);
    assert_eq!(app.page, Page::Messages);
    let buf = draw_buffer(&mut app, 120, 40);
    assert!(
        column_of(&row_text(&buf, 0), "Messages").is_some(),
        "the page is drawn again"
    );
}

#[test]
fn stage_over_the_devices_page_does_not_switch_output() {
    let mut app = new_app();
    app.devices = vec![znicz_core::AudioDeviceInfo {
        id: "b".into(),
        name: "B".into(),
        is_default: false,
    }];
    press_char(&mut app, ',');
    press_char(&mut app, 'i');
    assert_eq!(app.view, View::Stage);
    let before = app.player.state().device_id.clone();
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.player.state().device_id,
        before,
        "Enter does not switch output"
    );
    assert!(
        app.toasts
            .current()
            .is_none_or(|t| !t.text.contains("output")),
        "no output toast from the hidden page"
    );
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.view, View::Browse);
    assert_eq!(app.page, Page::Devices);
}

#[test]
fn the_queue_opened_in_stage_closes_when_the_page_is_shown_again() {
    let mut app = new_app();
    draw_buffer(&mut app, 80, 24);
    press_char(&mut app, 'M');
    press_char(&mut app, 'i');
    press_char(&mut app, ']');
    assert!(app.queue_open);
    assert_eq!(app.focus, Focus::Queue);
    press_char(&mut app, 'i');
    assert_eq!(app.view, View::Browse);
    assert_eq!(app.page, Page::Messages);
    draw_buffer(&mut app, 80, 24);
    assert_eq!(app.focus, Focus::Library);
    assert!(!app.queue_open);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.page, Page::Library);
}
