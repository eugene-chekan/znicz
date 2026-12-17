//! The sidebar launcher: its entries, counts, drawing and mouse-only opening.

use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;
use znicz_core::{AudioConfig, PlayerHandle, Station, spawn_player};
use znicz_library::ArtistSummary;
use znicz_tui::app::Page;
use znicz_tui::views::sidebar::{self, SidebarEntry};
use znicz_tui::{App, Focus, Modal, views};

fn player() -> PlayerHandle {
    let (player, _thread) = spawn_player(AudioConfig::default());
    player
}

fn new_app() -> App {
    App::with_library(player(), None)
}

fn left_click(column: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    }
}

fn draw(app: &mut App, width: u16, height: u16) {
    let state = app.state();
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test terminal");
    terminal
        .draw(|frame| views::render(frame, app, &state))
        .expect("draw");
}

fn labels(app: &App) -> Vec<String> {
    sidebar::sidebar_entries(app)
        .into_iter()
        .map(|(_, label, _)| label)
        .collect()
}

fn count_of(app: &App, entry: SidebarEntry) -> Option<String> {
    sidebar::sidebar_entries(app)
        .into_iter()
        .find(|(e, _, _)| *e == entry)
        .and_then(|(_, _, count)| count)
}

/// The row a drawn entry occupies.
fn row_of(app: &App, entry: SidebarEntry) -> Rect {
    app.hits
        .sidebar
        .iter()
        .find(|(_, e)| *e == entry)
        .map(|(rect, _)| *rect)
        .unwrap_or_else(|| panic!("{entry:?} is not drawn"))
}

fn click_entry(app: &mut App, entry: SidebarEntry) {
    let rect = row_of(app, entry);
    app.on_mouse(left_click(rect.x + 1, rect.y));
}

#[test]
fn the_sidebar_lists_the_sources_then_devices_messages_and_settings() {
    let app = new_app();
    assert_eq!(
        labels(&app),
        [
            "Library",
            "Playlists",
            "Radio",
            "Spotify",
            "Devices",
            "Messages",
            "Settings"
        ]
    );
}

#[test]
fn counts_show_only_numbers_that_are_already_known() {
    let mut app = new_app();
    app.playlists = (0..7).map(|i| format!("list {i}")).collect();
    app.stations = (0..3)
        .map(|i| Station {
            name: format!("station {i}"),
            url: format!("http://example.test/{i}"),
            art: None,
            cover_search: true,
        })
        .collect();
    app.library.inject_artists_for_test(vec![
        ArtistSummary {
            name: "Miles".into(),
            track_count: 4,
        },
        ArtistSummary {
            name: "Portishead".into(),
            track_count: 3,
        },
    ]);

    assert_eq!(
        count_of(&app, SidebarEntry::Playlists).as_deref(),
        Some("7")
    );
    assert_eq!(count_of(&app, SidebarEntry::Radio).as_deref(), Some("3"));
    assert_eq!(count_of(&app, SidebarEntry::Library).as_deref(), Some("7"));
    assert_eq!(count_of(&app, SidebarEntry::Devices), None);
    assert_eq!(count_of(&app, SidebarEntry::Settings), None);
}

#[test]
fn a_click_on_playlists_opens_the_playlists_page() {
    let mut app = new_app();
    draw(&mut app, 80, 24);
    click_entry(&mut app, SidebarEntry::Playlists);
    assert_eq!(app.page, Page::Playlists);
    assert_eq!(app.modal, Modal::None);
    assert_eq!(app.focus, Focus::Library);
}

#[test]
fn a_click_on_library_closes_any_popup() {
    let mut app = new_app();
    app.page = Page::Settings;
    app.modal = Modal::Help;
    draw(&mut app, 80, 24);
    click_entry(&mut app, SidebarEntry::Library);
    assert_eq!(app.modal, Modal::None);
    assert_eq!(app.page, Page::Library);
}

#[test]
fn a_click_on_a_blank_row_does_nothing() {
    let mut app = new_app();
    draw(&mut app, 80, 24);
    let divider = row_of(&app, SidebarEntry::Spotify).y + 1;
    let below_settings = row_of(&app, SidebarEntry::Settings).y + 1;
    app.on_mouse(left_click(2, divider));
    app.on_mouse(left_click(2, below_settings));
    assert_eq!(app.modal, Modal::None);
    assert_eq!(app.hits.sidebar.len(), 7);
}

#[test]
fn the_sidebar_is_not_drawn_below_70_columns() {
    let mut app = new_app();
    draw(&mut app, 69, 20);
    assert!(app.hits.sidebar.is_empty());

    draw(&mut app, 70, 20);
    assert_eq!(app.hits.sidebar.len(), 7);
}

#[test]
fn a_sidebar_click_outside_an_open_popup_opens_its_entry() {
    let mut app = new_app();
    app.page = Page::Settings;
    app.modal = Modal::Help;
    draw(&mut app, 80, 24);
    let overlay = app.hits.overlay.expect("the help popup is drawn");
    let (rect, _) = app
        .hits
        .sidebar
        .iter()
        .find(|(rect, _)| !overlay.contains(ratatui::layout::Position::new(rect.x + 1, rect.y)))
        .copied()
        .expect("some sidebar row lies outside the popup");

    app.on_mouse(left_click(rect.x + 1, rect.y));

    let (_, entry) = app
        .hits
        .sidebar
        .iter()
        .find(|(r, _)| *r == rect)
        .copied()
        .expect("the row is still drawn");
    assert_eq!(app.modal, Modal::None, "the click opened {entry:?}");
    assert_eq!(app.focus, Focus::Library, "the click gives main the focus");
}

#[test]
fn a_popup_at_80x24_stays_in_the_main_area_clear_of_the_sidebar() {
    let mut app = new_app();
    app.page = Page::Settings;
    app.modal = Modal::Help;
    draw(&mut app, 80, 24);
    let overlay = app.hits.overlay.expect("the help popup is drawn");
    // The popup takes the main area; the sidebar rows keep their columns.
    for (rect, entry) in app.hits.sidebar.clone() {
        assert!(
            !overlay.contains(ratatui::layout::Position::new(rect.x, rect.y)),
            "{entry:?} is under the popup: {overlay:?}"
        );
    }
    assert!(
        overlay.x >= 20,
        "the popup starts right of the sidebar: {overlay:?}"
    );
}
