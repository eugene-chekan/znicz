//! Help as tabs: `?` opens on the tab of its area, Tab and `h`/`l` switch,
//! `/` filters every tab, and a click on a drawn tab name shows that tab.

use std::collections::HashSet;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use znicz_core::{AudioConfig, PlayerHandle, spawn_player};
use znicz_tui::keys::{Context, HelpTab, filter_help, help_tab_of, tab_sections};
use znicz_tui::line_edit::LineEdit;
use znicz_tui::{App, Modal, views};

fn player() -> PlayerHandle {
    let (player, _thread) = spawn_player(AudioConfig::default());
    player
}

fn new_app() -> App {
    App::with_library(player(), None)
}

fn press(app: &mut App, code: KeyCode) {
    app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn press_char(app: &mut App, c: char) {
    press(app, KeyCode::Char(c));
}

fn draw(app: &mut App, width: u16, height: u16) -> String {
    let state = app.state();
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test terminal");
    terminal
        .draw(|frame| views::render(frame, app, &state))
        .expect("draw");
    let buffer = terminal.backend().buffer();
    let mut out = String::new();
    for y in 0..height {
        for x in 0..width {
            out.push_str(buffer[(x, y)].symbol());
        }
        out.push('\n');
    }
    out
}

fn left_click(column: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    }
}

#[test]
fn help_opens_on_the_tab_of_the_area_it_was_pressed_in() {
    // In Queue (drawer open): the Queue tab.
    let mut app = new_app();
    press_char(&mut app, ']');
    press_char(&mut app, '?');
    assert_eq!(app.modal, Modal::Help);
    assert_eq!(app.help.tab, HelpTab::Queue);
    press(&mut app, KeyCode::Esc);

    // On the Playlists page: the Playlists tab.
    press_char(&mut app, '2');
    press_char(&mut app, '?');
    assert_eq!(app.help.tab, HelpTab::Playlists);
}

#[test]
fn help_opens_on_everywhere_from_the_sidebar() {
    let mut app = new_app();
    press(&mut app, KeyCode::BackTab);
    press_char(&mut app, '?');
    assert_eq!(app.modal, Modal::Help);
    assert_eq!(app.help.tab, HelpTab::Everywhere);
}

#[test]
fn tab_and_l_switch_help_tabs_and_h_goes_back() {
    let mut app = new_app();
    press_char(&mut app, '?');
    assert_eq!(app.help.tab, HelpTab::Library);

    press(&mut app, KeyCode::Tab);
    assert_eq!(app.help.tab, HelpTab::Queue, "Tab: next tab");
    press_char(&mut app, 'h');
    assert_eq!(app.help.tab, HelpTab::Library, "h: previous tab");
    press_char(&mut app, 'l');
    assert_eq!(app.help.tab, HelpTab::Queue, "l: next tab");
    press(&mut app, KeyCode::BackTab);
    assert_eq!(app.help.tab, HelpTab::Library, "Shift-Tab: previous tab");
    assert_eq!(app.modal, Modal::Help, "switching tabs keeps help open");
}

#[test]
fn a_filter_lists_matches_from_every_tab_and_each_match_is_listed_once() {
    let rows = filter_help("play");

    let mut seen = HashSet::new();
    for row in &rows {
        assert!(
            seen.insert((row.binding.keys, row.binding.action)),
            "{:?} / {:?} is listed twice",
            row.binding.keys,
            row.binding.action
        );
    }

    let enter_play: Vec<&_> = rows
        .iter()
        .filter(|r| r.binding.keys == "Enter" && r.binding.action.contains("play"))
        .collect();
    assert_eq!(enter_play.len(), 1, "one Enter play row");
    assert_eq!(enter_play[0].tab, HelpTab::Everywhere);
    let queue_rows = filter_help("queue");
    assert!(
        queue_rows.iter().any(|r| r.tab == HelpTab::Everywhere),
        "the shared add row matches"
    );
    let remove_rows = filter_help("remove");
    assert!(
        remove_rows.iter().any(|r| r.tab == HelpTab::Queue),
        "the Queue tab's own rows match too"
    );
}

#[test]
fn a_filter_row_names_its_tab() {
    let mut app = new_app();
    app.modal = Modal::Help;
    app.help.query = LineEdit::from_text("playlist");
    let screen = draw(&mut app, 100, 40);
    let row = screen
        .lines()
        .find(|line| line.contains("add to a playlist"))
        .unwrap_or_else(|| panic!("no playlist row:\n{screen}"));
    assert!(
        row.contains("Everywhere"),
        "the tab name sits on the row: {row}"
    );
}

#[test]
fn a_click_on_a_drawn_tab_name_shows_that_tab() {
    let mut app = new_app();
    press_char(&mut app, '?');
    draw(&mut app, 100, 40);
    let (rect, _) = app
        .hits
        .help_tabs
        .iter()
        .copied()
        .find(|(_, tab)| *tab == HelpTab::Queue)
        .expect("the Queue tab name is drawn");
    app.on_mouse(left_click(rect.x, rect.y));
    assert_eq!(app.help.tab, HelpTab::Queue);
}

#[test]
fn the_tab_row_at_48_columns_keeps_the_current_tab_drawn() {
    let mut app = new_app();
    app.modal = Modal::Help;
    app.help.tab = HelpTab::Stage;
    let screen = draw(&mut app, 48, 14);
    assert!(screen.contains("Stage"), "{screen}");
    assert!(screen.contains('‹'), "cut names show a marker:\n{screen}");
    assert!(
        app.hits
            .help_tabs
            .iter()
            .any(|(_, tab)| *tab == HelpTab::Stage),
        "the current tab is clickable"
    );
    assert!(
        !app.hits
            .help_tabs
            .iter()
            .any(|(_, tab)| *tab == HelpTab::Everywhere),
        "a cut name is not clickable"
    );
}

#[test]
fn every_context_opens_on_a_tab_that_exists() {
    for context in [Context::Sidebar, Context::Prompt, Context::SpotifyDevices] {
        assert!(
            !tab_sections(help_tab_of(context)).is_empty(),
            "{context:?}"
        );
    }
}

#[test]
fn everywhere_lists_page_keys_and_capital_a_once_each() {
    // PgDn / PgUp are the page keys of every list, so Everywhere lists them once, and `A`,
    // which Library and the open playlist share, is listed once, on Everywhere.
    let rows = filter_help("");
    let listed = |keys: &str| {
        rows.iter()
            .filter(|r| r.binding.keys == keys)
            .map(|r| r.tab)
            .collect::<Vec<_>>()
    };
    assert_eq!(listed("PgDn / PgUp"), vec![HelpTab::Everywhere]);
    assert_eq!(listed("A"), vec![HelpTab::Everywhere]);
}

#[test]
fn no_binding_repeats_across_the_tabs() {
    let rows = filter_help("");

    let mut seen = HashSet::new();
    for row in &rows {
        assert!(
            seen.insert((row.binding.keys, row.binding.action)),
            "{:?} / {:?} is listed on {:?} and again on another tab",
            row.binding.keys,
            row.binding.action,
            row.tab
        );
    }

    for row in rows.iter().filter(|r| r.tab != HelpTab::Everywhere) {
        let on_everywhere = rows.iter().any(|e| {
            e.tab == HelpTab::Everywhere
                && e.binding.keys == row.binding.keys
                && e.binding.action == row.binding.action
        });
        assert!(
            !on_everywhere,
            "{:?} / {:?} is on {:?} and on Everywhere",
            row.binding.keys, row.binding.action, row.tab
        );
    }
}
