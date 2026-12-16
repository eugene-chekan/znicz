//! Keyboard focus on the sidebar: Tab moves it there, `j`/`k` move its cursor and
//! open each entry, Enter and `l` give the main area focus back, and the Settings
//! sections are sidebar entries rather than digits.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use znicz_core::{AudioConfig, PlayerHandle, spawn_player};
use znicz_tui::app::Page;
use znicz_tui::keys::Context;
use znicz_tui::settings::Tab;
use znicz_tui::{App, Focus};

fn player() -> PlayerHandle {
    let (player, _thread) = spawn_player(AudioConfig::default());
    player
}

fn new_app() -> App {
    App::with_library(player(), None)
}

/// Press a plain key.
fn press(app: &mut App, code: KeyCode) {
    app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn press_char(app: &mut App, c: char) {
    press(app, KeyCode::Char(c));
}

#[test]
fn shift_tab_from_the_main_area_focuses_the_sidebar() {
    let mut app = new_app();
    press(&mut app, KeyCode::BackTab);
    assert_eq!(app.focus, Focus::Sidebar);
    assert_eq!(app.context(), Context::Sidebar);
}

#[test]
fn j_and_k_move_the_sidebar_cursor_and_show_each_page() {
    let mut app = new_app();
    press(&mut app, KeyCode::BackTab);
    press_char(&mut app, 'j'); // Playlists
    assert_eq!(app.page, Page::Playlists);
    assert_eq!(
        app.focus,
        Focus::Sidebar,
        "the cursor keeps the sidebar focused"
    );
    press_char(&mut app, 'k');
    assert_eq!(app.page, Page::Library);
}

#[test]
fn enter_on_a_sidebar_entry_opens_it_and_moves_focus_to_the_main_area() {
    let mut app = new_app();
    press(&mut app, KeyCode::BackTab);
    press_char(&mut app, 'j');
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.page, Page::Playlists);
    assert_eq!(app.focus, Focus::Library);
}

#[test]
fn esc_on_the_sidebar_returns_focus_to_the_main_area() {
    let mut app = new_app();
    press(&mut app, KeyCode::BackTab);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.focus, Focus::Library);
}

#[test]
fn settings_sections_are_moved_to_by_the_sidebar_not_by_digits() {
    let mut app = new_app();
    press_char(&mut app, 'S'); // retired in Task 3; here it still opens Settings
    press(&mut app, KeyCode::BackTab); // the cursor starts on the shown section
    assert_eq!(app.settings_tab, Tab::Display);
    for _ in 0..3 {
        press_char(&mut app, 'j');
    }
    assert_eq!(app.settings_tab, Tab::Library);
    press(&mut app, KeyCode::Tab); // into the rows
    assert_eq!(app.focus, Focus::Library);
}

#[test]
fn digits_do_not_switch_settings_sections_any_more() {
    let mut app = new_app();
    press_char(&mut app, 'S');
    press_char(&mut app, '4');
    assert_eq!(app.settings_tab, Tab::Display);
}

#[test]
fn up_on_the_first_settings_row_does_nothing() {
    let mut app = new_app();
    press_char(&mut app, 'S');
    press(&mut app, KeyCode::Up);
    assert_eq!(app.page, Page::Settings);
    assert_eq!(app.focus, Focus::Library);
    assert_eq!(app.settings_tab, Tab::Display);
}

#[test]
fn spotify_is_not_entered_by_the_cursor_only() {
    // The cursor can rest on Spotify; Enter, `l` or `4` are what enter the mode.
    let mut app = new_app();
    press(&mut app, KeyCode::BackTab);
    for _ in 0..3 {
        press_char(&mut app, 'j'); // Playlists, Radio, then Spotify
    }
    assert_eq!(app.page, Page::Radio, "landing on Spotify opens nothing");
    assert_eq!(app.focus, Focus::Sidebar);
}

#[test]
fn g_and_capital_g_move_the_sidebar_cursor_to_the_ends() {
    let mut app = new_app();
    press(&mut app, KeyCode::BackTab);
    // G lands on the last entry, Settings, which opens its page as `j` would.
    press_char(&mut app, 'G');
    assert_eq!(app.page, Page::Settings);
    assert_eq!(
        app.focus,
        Focus::Sidebar,
        "the cursor keeps the sidebar focused"
    );
    // g lands back on the first entry, Library.
    press_char(&mut app, 'g');
    assert_eq!(app.page, Page::Library);
    assert_eq!(app.focus, Focus::Sidebar);
}

#[test]
fn page_keys_on_the_sidebar_leave_the_settings_cursor_alone() {
    let mut app = new_app();
    press_char(&mut app, 'S');
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.settings_cursor, 2);
    press(&mut app, KeyCode::BackTab);
    press(&mut app, KeyCode::PageDown);
    press(&mut app, KeyCode::PageUp);
    press_ctrl(&mut app, 'd');
    press_ctrl(&mut app, 'u');
    assert_eq!(
        app.settings_cursor, 2,
        "no main-area cursor moves while the sidebar has focus"
    );
    assert_eq!(app.settings_tab, Tab::Display);
    assert_eq!(app.focus, Focus::Sidebar);
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.settings_cursor, 2);
}

fn press_ctrl(app: &mut App, c: char) {
    app.on_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL));
}
