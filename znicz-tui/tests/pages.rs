//! The pages in the main area: how each one opens, closes and keeps its place.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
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
