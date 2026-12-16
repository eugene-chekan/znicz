//! Keyboard focus on the sidebar: Tab moves it there, `j`/`k` move its cursor and
//! open each entry, Enter and `l` give the main area focus back, and the Settings
//! sections are sidebar entries rather than digits.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use znicz_core::{AudioConfig, PlayerHandle, spawn_player};
use znicz_tui::app::Page;
use znicz_tui::keys::Context;
use znicz_tui::library_pane::ColumnFocus;
use znicz_tui::settings::Tab;
use znicz_tui::{App, Focus, views};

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

/// An app drawn once at `width` × `height`, so its frame shape is known.
fn app_drawn_at(width: u16, height: u16) -> App {
    let mut app = new_app();
    let state = app.state();
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test terminal");
    terminal
        .draw(|frame| views::render(frame, &mut app, &state))
        .expect("draw");
    app
}

/// Show Playlists the way a user does: Shift-Tab to the sidebar, `j` onto it, Enter back to the rows.
fn open_playlists(app: &mut App) {
    press(app, KeyCode::BackTab);
    press_char(app, 'j');
    press(app, KeyCode::Enter);
    assert_eq!(app.page, Page::Playlists);
}

/// Three library tracks in two albums, the same fixture as `tests/keys.rs`.
fn app_with_library_rows() -> App {
    let mut library = znicz_library::Library::open_in_memory().expect("open library");
    for (path, title, artist, album) in [
        ("/music/a1.flac", "So What", "Miles", "Kind of Blue"),
        (
            "/music/a2.flac",
            "Freddie Freeloader",
            "Miles",
            "Kind of Blue",
        ),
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
    App::with_library(player(), Some(library))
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
    press_char(&mut app, '7'); // opens Settings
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
    press_char(&mut app, '7');
    press_char(&mut app, '3');
    assert_eq!(
        app.page,
        Page::Radio,
        "a digit opens its page, not a section"
    );
    assert_eq!(app.settings_tab, Tab::Display);
}

#[test]
fn up_on_the_first_settings_row_does_nothing() {
    let mut app = new_app();
    press_char(&mut app, '7');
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
    press_char(&mut app, '7');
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

#[test]
fn tab_cycle_skips_the_queue_when_the_narrow_drawer_is_closed() {
    let mut app = new_app(); // no draw: the shape is narrow
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.focus, Focus::Sidebar);
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.focus, Focus::Library);
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.focus, Focus::Sidebar);
    assert!(!app.queue_open);
}

#[test]
fn tab_cycle_visits_the_queue_when_the_narrow_drawer_is_open() {
    let mut app = new_app();
    press_char(&mut app, ']'); // drawer open, queue focused
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.focus, Focus::Sidebar);
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.focus, Focus::Library);
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.focus, Focus::Queue);
}

#[test]
fn tab_in_the_wide_shape_goes_from_main_to_the_panel_queue() {
    let mut app = app_drawn_at(120, 40);
    press(&mut app, KeyCode::Tab); // main → queue (the panel)
    assert_eq!(app.focus, Focus::Queue);
    press(&mut app, KeyCode::Tab); // queue → sidebar
    assert_eq!(app.focus, Focus::Sidebar);
    press(&mut app, KeyCode::Tab); // sidebar → main
    assert_eq!(app.focus, Focus::Library);
}

#[test]
fn bracket_on_a_page_opens_the_drawer_in_narrow_and_focuses_the_panel_in_wide() {
    let mut narrow = new_app();
    open_playlists(&mut narrow);
    press_char(&mut narrow, ']');
    assert!(narrow.queue_open, "narrow: the drawer opens over the page");
    assert_eq!(narrow.focus, Focus::Queue);
    assert_eq!(narrow.page, Page::Playlists);

    let mut wide = app_drawn_at(120, 40);
    open_playlists(&mut wide);
    press_char(&mut wide, ']');
    assert!(wide.queue_open, "wide: the panel shows the queue");
    assert_eq!(wide.focus, Focus::Queue);
    assert_eq!(wide.page, Page::Playlists);
}

#[test]
fn tab_does_not_cycle_library_columns() {
    // h and l move columns; Tab leaves the column where it is and changes area.
    let mut app = app_with_library_rows();
    press_char(&mut app, 'l');
    assert_eq!(app.library.column_focus(), ColumnFocus::Albums);
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.library.column_focus(), ColumnFocus::Albums);
    assert_eq!(app.focus, Focus::Sidebar);
}

#[test]
fn digits_open_their_sidebar_entries() {
    // 1 Library, 2 Playlists, 3 Radio, 5 Devices, 6 Messages, 7 Settings
    for (digit, page) in [
        ('2', Page::Playlists),
        ('3', Page::Radio),
        ('5', Page::Devices),
        ('6', Page::Messages),
        ('7', Page::Settings),
        ('1', Page::Library),
    ] {
        let mut app = new_app();
        press_char(&mut app, digit);
        assert_eq!(app.page, page, "digit {digit}");
        assert_eq!(
            app.focus,
            Focus::Library,
            "digit {digit} moves focus to the main area"
        );
    }
}

#[test]
fn a_digit_for_the_open_page_keeps_it_open() {
    let mut app = new_app();
    press_char(&mut app, '2');
    press_char(&mut app, '2');
    assert_eq!(app.page, Page::Playlists);
}

#[test]
fn seven_opens_settings_on_the_section_last_used() {
    let mut app = new_app();
    press_char(&mut app, '7');
    press(&mut app, KeyCode::BackTab); // the sidebar cursor starts on the shown section
    for _ in 0..3 {
        press_char(&mut app, 'j');
    }
    press(&mut app, KeyCode::Tab); // into the rows
    press_char(&mut app, '7'); // Settings is open: nothing changes
    assert_eq!(app.settings_tab, Tab::Library);
    assert_eq!(app.page, Page::Settings);
    press(&mut app, KeyCode::Esc); // Esc on a page returns to the Library
    assert_eq!(app.page, Page::Library);
    press_char(&mut app, '7'); // closed: it reopens on the last section
    assert_eq!(app.settings_tab, Tab::Library);
    assert_eq!(app.page, Page::Settings);
}
