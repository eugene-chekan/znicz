//! The pages in the main area: how each one opens, closes and keeps its place.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use znicz_core::{
    AudioConfig, Command, PlayerHandle, QueueItem, Station, save_stations, spawn_player,
};
use znicz_tui::app::{Page, View};
use znicz_tui::settings::{self, Row, Tab};
use znicz_tui::views::sidebar::SidebarEntry;
use znicz_tui::{App, ConfigFile, Focus, Modal, RadioPrompt, theme, views};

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

/// Show a Settings section the way a user does: Shift-Tab to the sidebar, `j`/`k`
/// to the section, then Tab back to the rows.
fn show_section(app: &mut App, tab: Tab) {
    press(app, KeyCode::BackTab);
    let position = |t: Tab| Tab::ALL.iter().position(|x| *x == t).unwrap();
    let (from, to) = (position(app.settings_tab), position(tab));
    for _ in from..to {
        press_char(app, 'j');
    }
    for _ in to..from {
        press_char(app, 'k');
    }
    press(app, KeyCode::Tab);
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
fn two_opens_the_playlists_page_and_two_again_keeps_it_open() {
    let (mut app, _dir) = fixture();
    press_char(&mut app, '2');
    assert_eq!(app.page, Page::Playlists);
    press_char(&mut app, '2');
    assert_eq!(app.page, Page::Playlists, "a digit never closes its page");
    assert_eq!(app.modal, Modal::None);
}

#[test]
fn pressing_r_on_the_playlists_page_switches_to_radio() {
    let (mut app, _dir) = fixture();
    press_char(&mut app, '2');
    press_char(&mut app, '3');
    assert_eq!(app.page, Page::Radio);
}

#[test]
fn esc_returns_to_the_library_from_each_page() {
    for (key, page) in [
        ('2', Page::Playlists),
        ('3', Page::Radio),
        ('5', Page::Devices),
        ('6', Page::Messages),
        ('7', Page::Settings),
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
    press_char(&mut app, '3');
    press_char(&mut app, 'N');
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
    press_char(&mut app, '3');
    assert_eq!(app.focus, Focus::Library);
    assert!(!app.queue_open);
    assert_eq!(app.page, Page::Radio);
}

#[test]
fn opening_a_page_from_stage_shows_it_in_browse() {
    let (mut app, _dir) = fixture();
    press_char(&mut app, 'i');
    assert_eq!(app.view, View::Stage);
    press_char(&mut app, '2');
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
    press_char(&mut app, '3');
    app.station_cursor.set(2, 3);
    press_char(&mut app, '1');
    assert_eq!(app.page, Page::Library);
    press_char(&mut app, '3');
    assert_eq!(app.station_cursor.selected(3), Some(2));
}

#[test]
fn opening_messages_puts_the_cursor_on_the_newest_row_as_today() {
    let mut app = new_app();
    for i in 0..3 {
        app.toasts.info(format!("m{i}"));
    }
    press_char(&mut app, '6');
    press_char(&mut app, 'j');
    press_char(&mut app, 'j');
    assert_eq!(app.message_cursor.selected(3), Some(2));
    press(&mut app, KeyCode::Esc);
    press_char(&mut app, '6');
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
    press_char(&mut app, '6');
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
    press_char(&mut app, '6');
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
    press_char(&mut app, '6');
    assert!(app.toasts.unread_alerts().is_none());
    assert_eq!(messages_count(&app), None);
}

#[test]
fn the_devices_page_is_a_page_not_a_popup() {
    let mut app = new_app();
    draw_buffer(&mut app, 120, 40);
    press_char(&mut app, '5');
    draw_buffer(&mut app, 120, 40);
    assert_eq!(app.page, Page::Devices);
    assert_eq!(app.modal, Modal::None);
    assert!(app.hits.overlay.is_none());
}

/// A playlist file in the fixture's folder, so the Playlists page has a row to open.
fn write_playlist(app: &App, name: &str) {
    std::fs::create_dir_all(&app.playlists_dir).unwrap();
    std::fs::write(
        app.playlists_dir.join(format!("{name}.m3u")),
        "#EXTM3U\n/music/alpha.flac\n",
    )
    .unwrap();
}

#[test]
fn every_page_draws_at_tiny_sizes() {
    type Open = fn(&mut App);
    let scenarios: [(&str, Open); 9] = [
        ("messages", |app| press_char(app, '6')),
        ("devices", |app| press_char(app, '5')),
        ("playlists", |app| press_char(app, '2')),
        ("playlist view", |app| {
            press_char(app, '2');
            press_char(app, 'l');
        }),
        ("save prompt", |app| {
            press_char(app, '2');
            press_char(app, 'N');
        }),
        ("rename prompt", |app| {
            press_char(app, '2');
            press_char(app, 'R');
        }),
        ("radio", |app| press_char(app, '3')),
        ("station form", |app| {
            press_char(app, '3');
            press_char(app, 'N');
        }),
        ("copy prompt", |app| {
            press_char(app, '3');
            press_char(app, 'c');
        }),
    ];
    for (name, open) in scenarios {
        for (width, height) in [(0u16, 0u16), (1, 1), (10, 3), (47, 13), (48, 14)] {
            let (mut app, dir) = fixture();
            write_playlist(&app, "evening");
            save_stations(&dir.path().join("stations.toml"), &[station("one")]).unwrap();
            app.player
                .send_blocking(znicz_core::Command::QueueAdd(vec![
                    znicz_core::QueueItem::file("/music/alpha.flac"),
                ]))
                .expect("queue add");
            app.toasts.info("a message");
            open(&mut app);
            draw_buffer(&mut app, width, height);
            let frame = Rect::new(0, 0, width, height);
            if let Some(rows) = app.hits.page_list {
                assert!(
                    rows.inner.x + rows.inner.width <= frame.width
                        && rows.inner.y + rows.inner.height <= frame.height,
                    "{name}: the rows {:?} lie outside {width}x{height}",
                    rows.inner
                );
            }
            if let Some(popup) = app.hits.overlay {
                assert!(
                    popup.right() <= frame.width && popup.bottom() <= frame.height,
                    "{name}: the popup {popup:?} lies outside {width}x{height}"
                );
            }
        }
    }
}

#[test]
fn the_playlists_page_title_is_the_breadcrumb() {
    let (mut app, _dir) = fixture();
    write_playlist(&app, "evening");
    press_char(&mut app, '2');
    let buf = draw_buffer(&mut app, 120, 40);
    let top = row_text(&buf, 0);
    let column = column_of(&top, "Playlists").expect("the top edge names the page");
    assert!(
        column >= 20,
        "the title sits over the main area, at {column}"
    );
    assert!(
        app.hits.overlay.is_none(),
        "a page draws no popup box: {top}"
    );
}

#[test]
fn an_open_playlist_breadcrumb_reads_playlists_then_the_name() {
    let (mut app, _dir) = fixture();
    write_playlist(&app, "evening");
    press_char(&mut app, '2');
    press_char(&mut app, 'l');
    let buf = draw_buffer(&mut app, 120, 40);
    assert!(
        row_text(&buf, 0).contains("Playlists › evening"),
        "{:?}",
        row_text(&buf, 0)
    );
}

#[test]
fn a_long_breadcrumb_is_cut_before_the_top_right_corner() {
    let (mut app, _dir) = fixture();
    write_playlist(&app, &"x".repeat(60));
    press_char(&mut app, '2');
    press_char(&mut app, 'l');
    let buf = draw_buffer(&mut app, 80, 24);
    let top = row_text(&buf, 0);
    assert_eq!(buf[(79, 0)].symbol(), "╮", "the corner stays: {top:?}");
    assert_ne!(
        buf[(78, 0)].symbol(),
        "x",
        "the breadcrumb stops short of the corner: {top:?}"
    );
    assert!(top.contains("Playlists › xxx"), "{top:?}");
}

/// A playlist of `rows` tracks, `t0` to `t{rows-1}`, with no library behind it.
fn write_long_playlist(app: &App, name: &str, rows: usize) {
    std::fs::create_dir_all(&app.playlists_dir).unwrap();
    let body: String = (0..rows).map(|i| format!("/music/t{i}.flac\n")).collect();
    std::fs::write(
        app.playlists_dir.join(format!("{name}.m3u")),
        format!("#EXTM3U\n{body}"),
    )
    .unwrap();
}

#[test]
fn a_long_playlist_scrolls_with_its_cursor_and_clicks_land_on_the_rows_drawn() {
    let (mut app, _dir) = fixture();
    write_long_playlist(&app, "long", 200);
    press_char(&mut app, '2');
    press_char(&mut app, 'l');
    for _ in 0..150 {
        press(&mut app, KeyCode::Down);
    }
    let buf = draw_buffer(&mut app, 120, 20);
    let rows: Vec<String> = (0..buf.area.height).map(|y| row_text(&buf, y)).collect();
    assert!(
        rows.iter().any(|row| row.contains("t150")),
        "the cursor's row is drawn: {rows:?}"
    );
    assert!(
        !rows.iter().any(|row| row.contains("t0.")),
        "the top of the playlist scrolled away"
    );
    let hit = app.hits.page_list.expect("the playlist records its rows");
    assert_eq!(hit.len, 200);
    assert!(hit.offset > 0, "the window moved down with the cursor");
    // A click on the first drawn row takes that row, which is the window's first.
    app.on_mouse(click(hit.inner.x + 1, hit.inner.y));
    assert_eq!(app.page, Page::Playlists);
}

#[test]
fn esc_on_an_open_playlist_returns_to_the_list_then_to_the_library() {
    let (mut app, _dir) = fixture();
    write_playlist(&app, "evening");
    press_char(&mut app, '2');
    press_char(&mut app, 'l');
    press(&mut app, KeyCode::Esc);
    let buf = draw_buffer(&mut app, 120, 40);
    assert!(
        !row_text(&buf, 0).contains("›"),
        "back to the list: {:?}",
        row_text(&buf, 0)
    );
    assert_eq!(app.page, Page::Playlists);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.page, Page::Library);
}

#[test]
fn the_save_prompt_is_a_popup_over_the_playlists_page() {
    let (mut app, _dir) = fixture();
    app.player
        .send_blocking(znicz_core::Command::QueueAdd(vec![
            znicz_core::QueueItem::file("/music/alpha.flac"),
        ]))
        .expect("queue add");
    press_char(&mut app, '2');
    press_char(&mut app, 'N');
    let buf = draw_buffer(&mut app, 120, 40);
    let popup = app.hits.overlay.expect("the prompt records its box");
    assert_eq!(app.page, Page::Playlists);
    assert_eq!(app.modal, Modal::None);
    assert!(
        row_text(&buf, popup.y).contains("save"),
        "the popup's top edge says save: {:?}",
        row_text(&buf, popup.y)
    );
}

#[test]
fn stage_over_the_messages_page_leaves_its_keys_inert() {
    let mut app = new_app();
    app.toasts.info("kept");
    press_char(&mut app, '6');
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
    press_char(&mut app, '5');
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
    press_char(&mut app, '6');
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

fn click(column: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    }
}

#[test]
fn the_radio_page_title_is_radio_with_the_station_count() {
    let (mut app, dir) = fixture();
    save_stations(
        &dir.path().join("stations.toml"),
        &[station("one"), station("two"), station("three")],
    )
    .unwrap();
    press_char(&mut app, '3');
    let buf = draw_buffer(&mut app, 120, 40);
    let top = row_text(&buf, 0);
    let column = column_of(&top, "Radio").expect("the top edge names the page");
    assert!(
        column >= 20,
        "the title sits over the main area, at {column}"
    );
    assert!(top.contains("3 stations"), "{top:?}");
    assert!(app.hits.overlay.is_none(), "a page draws no popup box");
}

#[test]
fn the_station_form_is_a_popup_over_the_radio_page() {
    let (mut app, _dir) = fixture();
    press_char(&mut app, '3');
    press_char(&mut app, 'N');
    let buf = draw_buffer(&mut app, 120, 40);
    let popup = app.hits.overlay.expect("the form records its box");
    assert_eq!(app.page, Page::Radio);
    assert_eq!(app.modal, Modal::None);
    assert!(
        row_text(&buf, popup.y).contains("New station"),
        "the popup's top edge says New station: {:?}",
        row_text(&buf, popup.y)
    );
}

#[test]
fn a_click_outside_the_station_form_cancels_it_and_keeps_the_page() {
    let (mut app, _dir) = fixture();
    press_char(&mut app, '3');
    press_char(&mut app, 'N');
    draw_buffer(&mut app, 120, 40);
    app.on_mouse(click(0, 0));
    assert!(app.radio_prompt.is_none());
    assert_eq!(app.page, Page::Radio);
}

#[test]
fn stage_over_the_playlists_page_leaves_its_keys_inert() {
    let (mut app, _dir) = fixture();
    write_playlist(&app, "evening");
    press_char(&mut app, '2');
    assert_eq!(app.playlists, vec!["evening".to_string()]);
    press_char(&mut app, 'i');
    assert_eq!(app.view, View::Stage);
    press_char(&mut app, 'd');
    assert_eq!(
        app.playlists,
        vec!["evening".to_string()],
        "d does nothing on the hidden page"
    );
    assert!(app.playlists_dir.join("evening.m3u").exists());
    press_char(&mut app, 'i');
    assert_eq!(app.view, View::Browse);
    assert_eq!(app.page, Page::Playlists);
    let buf = draw_buffer(&mut app, 120, 40);
    assert!(
        column_of(&row_text(&buf, 0), "Playlists").is_some(),
        "the page is drawn again"
    );
}

#[test]
fn stage_over_the_radio_page_leaves_its_keys_inert() {
    let (mut app, dir) = fixture();
    save_stations(
        &dir.path().join("stations.toml"),
        &[station("one"), station("two")],
    )
    .unwrap();
    press_char(&mut app, '3');
    assert_eq!(app.stations.len(), 2);
    press_char(&mut app, 'i');
    assert_eq!(app.view, View::Stage);
    press_char(&mut app, 'd');
    assert_eq!(app.stations.len(), 2, "d does nothing on the hidden page");
    press_char(&mut app, 'i');
    assert_eq!(app.view, View::Browse);
    assert_eq!(app.page, Page::Radio);
    let buf = draw_buffer(&mut app, 120, 40);
    assert!(
        column_of(&row_text(&buf, 0), "Radio").is_some(),
        "the page is drawn again"
    );
}

#[test]
fn the_settings_page_title_is_the_breadcrumb_with_the_section() {
    let (mut app, _dir) = fixture();
    press_char(&mut app, '7');
    show_section(&mut app, Tab::Audio);
    let buf = draw_buffer(&mut app, 120, 40);
    let top = row_text(&buf, 0);
    assert!(top.contains("Settings › Audio"), "{top:?}");
    assert!(app.hits.overlay.is_none(), "a page draws no popup box");
}

#[test]
fn the_explanation_strip_is_the_bottom_of_the_settings_page() {
    let (mut app, _dir) = fixture();
    press_char(&mut app, '7');
    let buf = draw_buffer(&mut app, 120, 40);
    let explanation = settings::rows(Tab::Display, &[])[0].explanation();
    let head: String = explanation.chars().take(20).collect();
    // The strip is the page's last one or two rows above the bottom edge (y = 39).
    let strip: Vec<String> = [37, 38].iter().map(|&y| row_text(&buf, y)).collect();
    assert!(
        strip.iter().any(|row| row.contains(&head)),
        "the strip holds the explanation {head:?}: {strip:?}"
    );
}

#[test]
fn the_explanation_strip_has_a_blank_cell_inside_each_divider() {
    let (mut app, _dir) = fixture();
    press_char(&mut app, '7');
    let buf = draw_buffer(&mut app, 120, 40);
    let rows = app.hits.page_list.expect("the rows are drawn").inner;
    // The strip is the row under the list. Its text sits between the two dividers, with
    // one blank cell beside each of them.
    let strip_y = rows.bottom();
    let explanation = settings::rows(Tab::Display, &[])[0].explanation();
    let head: String = explanation.chars().take(20).collect();
    assert!(
        row_text(&buf, strip_y).contains(&head),
        "the strip holds {head:?}: {:?}",
        row_text(&buf, strip_y)
    );
    assert_eq!(buf[(rows.x - 2, strip_y)].symbol(), "│", "the left divider");
    assert_eq!(
        buf[(rows.x - 1, strip_y)].symbol(),
        " ",
        "blank after the left divider"
    );
    assert_eq!(
        buf[(rows.right(), strip_y)].symbol(),
        " ",
        "blank before the right divider"
    );
    assert_eq!(
        buf[(rows.right() + 1, strip_y)].symbol(),
        "│",
        "the right divider"
    );
}

#[test]
fn settings_values_keep_a_blank_cell_before_the_right_divider() {
    let (mut app, _dir) = fixture();
    press_char(&mut app, '7');
    show_section(&mut app, Tab::Display);
    let buf = draw_buffer(&mut app, 120, 40);
    let rows = app.hits.page_list.expect("the rows are drawn").inner;
    for y in rows.y..rows.bottom() {
        let text = row_text(&buf, y);
        assert!(!text.contains("on│"), "{text:?}");
        assert_eq!(buf[(rows.right(), y)].symbol(), " ", "{text:?}");
    }
}

#[test]
fn the_settings_rows_keep_their_room_at_48_by_14() {
    let (mut app, _dir) = fixture();
    press_char(&mut app, '7');
    let buf = draw_buffer(&mut app, 48, 14);
    let rows = app.hits.page_list.expect("the rows are drawn").inner;
    assert!(rows.width > 0 && rows.height > 0, "{rows:?}");
    assert!(
        (rows.x..rows.right()).any(|x| buf[(x, rows.y)].symbol() != " "),
        "the first row has text at 48x14: {:?}",
        row_text(&buf, rows.y)
    );
}

#[test]
fn the_six_sections_are_listed_under_settings_in_the_sidebar_at_80x24() {
    let (mut app, _dir) = fixture();
    press_char(&mut app, '7');
    let buf = draw_buffer(&mut app, 80, 24);
    let settings_row = app
        .hits
        .sidebar
        .iter()
        .find(|(_, entry)| *entry == SidebarEntry::Settings)
        .map(|(rect, _)| *rect)
        .expect("Settings is listed");
    let sections: Vec<(Rect, Tab)> = app
        .hits
        .sidebar
        .iter()
        .filter_map(|(rect, entry)| match entry {
            SidebarEntry::Section(tab) => Some((*rect, *tab)),
            _ => None,
        })
        .collect();
    let tabs: Vec<Tab> = sections.iter().map(|(_, tab)| *tab).collect();
    assert_eq!(tabs, Tab::ALL.to_vec(), "the six sections, in order");
    for (rect, tab) in &sections {
        assert!(rect.y > settings_row.y, "{tab:?} lies below Settings");
        let label = tab.label();
        let text: String = (rect.x + 3..rect.x + 3 + label.len() as u16)
            .map(|x| buf[(x, rect.y)].symbol().to_string())
            .collect();
        assert_eq!(text, label, "{tab:?} is drawn at x + 3, unnumbered");
    }
}

#[test]
fn the_slider_prompt_is_a_popup_over_the_settings_page() {
    let (mut app, _dir) = fixture();
    press_char(&mut app, '7');
    show_section(&mut app, Tab::Playback);
    press(&mut app, KeyCode::Enter);
    let buf = draw_buffer(&mut app, 120, 40);
    let popup = app.hits.overlay.expect("the prompt records its box");
    let label = Row::FadePlay.label();
    assert!(
        row_text(&buf, popup.y).contains(&label),
        "the popup's top edge says {label}: {:?}",
        row_text(&buf, popup.y)
    );
    assert_eq!(app.page, Page::Settings);
    assert_eq!(app.modal, Modal::None);
}

#[test]
fn a_settings_page_with_all_six_sections_draws_at_every_size() {
    let (mut app, _dir) = fixture();
    press_char(&mut app, '7');
    for tab in Tab::ALL {
        show_section(&mut app, tab);
        for (width, height) in [(0u16, 0u16), (1, 1), (10, 3), (47, 13), (48, 14), (80, 24)] {
            draw_buffer(&mut app, width, height);
            let frame = Rect::new(0, 0, width, height);
            if let Some(rows) = app.hits.page_list {
                assert!(
                    rows.inner.right() <= frame.width && rows.inner.bottom() <= frame.height,
                    "the rows {:?} lie outside {width}x{height}",
                    rows.inner
                );
            }
        }
    }
}

#[test]
fn stage_over_the_settings_page_leaves_its_keys_inert() {
    let (mut app, _dir) = fixture();
    press_char(&mut app, '7');
    let before = app.tui.show_cover;
    press_char(&mut app, 'i');
    assert_eq!(app.view, View::Stage);
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(
        app.tui.show_cover, before,
        "Space does nothing on the hidden page"
    );
    press_char(&mut app, 'i');
    assert_eq!(app.view, View::Browse);
    assert_eq!(app.page, Page::Settings);
    let buf = draw_buffer(&mut app, 120, 40);
    assert!(
        column_of(&row_text(&buf, 0), "Settings").is_some(),
        "the page is drawn again"
    );
}

#[test]
fn the_config_path_is_the_settings_pages_top_right_note() {
    let (app, dir) = fixture();
    let mut app = app.with_config_file(ConfigFile::new(dir.path().join("config.toml")));
    press_char(&mut app, '7');
    let buf = draw_buffer(&mut app, 120, 40);
    let top = row_text(&buf, 0);
    assert!(top.contains("Settings › Display"), "{top:?}");
    assert!(
        top.contains("config.toml"),
        "the path's tail is in the top edge: {top:?}"
    );
}

#[test]
fn the_explanation_takes_two_rows_on_a_tall_settings_page() {
    let (mut app, _dir) = fixture();
    press_char(&mut app, '7');
    show_section(&mut app, Tab::Playback);
    press_char(&mut app, 'G');
    draw_buffer(&mut app, 80, 24);
    let rows = app.hits.page_list.expect("the rows are drawn").inner;
    let words: Vec<String> = (rows.bottom()..rows.bottom() + 2)
        .flat_map(|y| {
            let buf = draw_buffer(&mut app, 80, 24);
            (rows.x..rows.right())
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
                .split_whitespace()
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .collect();
    // Two rows, each a full line of the explanation: the second is not blank, and the words
    // the two rows hold are the explanation's own, in order, until the last one is cut.
    let explanation = znicz_tui::settings::Row::Crossfade.explanation();
    let expected: Vec<&str> = explanation.split_whitespace().collect();
    let got: Vec<&str> = words.iter().map(String::as_str).collect();
    assert!(got.len() > expected.len() / 2, "{got:?}");
    let shared = got.len().min(expected.len()) - 1;
    assert_eq!(
        got[..shared],
        expected[..shared],
        "the rows hold the explanation's start"
    );
    let second = (rows.bottom() + 1..=rows.bottom() + 1)
        .map(|y| {
            let buf = draw_buffer(&mut app, 80, 24);
            (rows.x..rows.right())
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .next()
        .unwrap_or_default();
    assert!(!second.trim().is_empty(), "the second row is drawn");
}

#[test]
fn a_click_on_a_row_selects_it_and_never_plays() {
    let (mut app, dir) = fixture();
    save_stations(
        &dir.path().join("stations.toml"),
        &[station("one"), station("two"), station("three")],
    )
    .unwrap();
    press_char(&mut app, '3');
    draw(&mut app, 120, 40);
    let rows = app
        .hits
        .page_list
        .expect("the station rows are drawn")
        .inner;
    let status = app.state().status;
    app.on_mouse(click(rows.x + 1, rows.y + 2));
    assert_eq!(app.station_cursor.selected(3), Some(2));
    assert_eq!(app.state().status, status);
    assert!(app.state().current_track.is_none());
}

/// Queues three files without playing them.
fn queue_three(app: &mut App) {
    let items: Vec<QueueItem> = (0..3)
        .map(|i| QueueItem::file(format!("/music/q{i}.flac")))
        .collect();
    app.player
        .send_blocking(Command::QueueAdd(items))
        .expect("queue add");
}

/// An app whose library holds three tracks, in a fresh temporary folder.
fn library_fixture() -> (App, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mut library = znicz_library::Library::open_in_memory().expect("open library");
    for (path, title) in [
        ("/music/a1.flac", "So What"),
        ("/music/a2.flac", "Freddie Freeloader"),
        ("/music/a3.flac", "Blue in Green"),
    ] {
        library
            .upsert_track_for_test(
                std::path::Path::new(path),
                title,
                Some("Miles".into()),
                Some("Kind of Blue".into()),
                None,
            )
            .expect("insert track");
    }
    let mut app = App::with_library(player(), Some(library));
    app.stations_path = dir.path().join("stations.toml");
    app.playlists_dir = dir.path().join("playlists");
    (app, dir)
}

#[test]
fn bracket_and_tab_work_on_a_page_wide_and_narrow() {
    for (width, height) in [(120, 40), (80, 24)] {
        let wide = width >= 120;
        for (page_key, page) in [
            ('2', Page::Playlists),
            ('3', Page::Radio),
            ('5', Page::Devices),
            ('6', Page::Messages),
        ] {
            let (mut app, _dir) = fixture();
            draw(&mut app, width, height);
            press_char(&mut app, page_key);
            draw(&mut app, width, height);
            let at = format!("on {page:?} at {width}x{height}");
            press(&mut app, KeyCode::Char(']'));
            assert!(app.queue_open, "] {at} opens the queue");
            assert_eq!(app.focus, Focus::Queue, "] {at} focuses the queue");
            assert_eq!(app.page, page, "] {at} keeps the page");
            press(&mut app, KeyCode::Char(']'));
            assert!(!app.queue_open, "] {at} closes the queue");
            assert_eq!(app.focus, Focus::Library, "] {at} returns to the main area");
            press(&mut app, KeyCode::Tab);
            let next = if wide { Focus::Queue } else { Focus::Sidebar };
            assert_eq!(app.focus, next, "Tab {at}");
            assert_eq!(app.page, page, "Tab {at} keeps the page");
            press(&mut app, KeyCode::BackTab);
            assert_eq!(
                app.focus,
                Focus::Library,
                "BackTab {at} returns to the page"
            );
        }
        // Settings has the same keys: `]` opens the queue and Tab moves focus.
        let (mut app, _dir) = fixture();
        draw(&mut app, width, height);
        press_char(&mut app, '7');
        draw(&mut app, width, height);
        press(&mut app, KeyCode::Char(']'));
        assert!(
            app.queue_open,
            "] opens the queue on Settings at {width}x{height}"
        );
        assert_eq!(app.focus, Focus::Queue);
        assert_eq!(app.page, Page::Settings);
        press(&mut app, KeyCode::Char(']'));
        assert_eq!(app.focus, Focus::Library);
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.focus, if wide { Focus::Queue } else { Focus::Sidebar });
        assert_eq!(app.page, Page::Settings);
    }
}

#[test]
fn bracket_on_the_devices_page_reaches_the_queue() {
    let (mut app, _dir) = fixture();
    press_char(&mut app, '5');
    assert_eq!(app.page, Page::Devices);
    press_char(&mut app, ']');
    assert!(app.queue_open, "narrow: ] opens the drawer over Devices");
    assert_eq!(app.focus, Focus::Queue);
    assert_eq!(app.page, Page::Devices);

    let (mut app, _dir) = fixture();
    draw(&mut app, 120, 40);
    press_char(&mut app, '5');
    draw(&mut app, 120, 40);
    press_char(&mut app, ']');
    assert_eq!(app.focus, Focus::Queue, "wide: ] focuses the panel queue");
    assert!(app.queue_open);
    assert_eq!(app.page, Page::Devices);
}

#[test]
fn queue_keys_act_on_the_queue_from_a_page() {
    for page_key in ['2', '3', '6'] {
        let (mut app, _dir) = fixture();
        queue_three(&mut app);
        press_char(&mut app, page_key);
        let page = app.page;
        press_char(&mut app, ']');
        assert_eq!(app.focus, Focus::Queue, "{page:?}: ] focuses the queue");
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Delete);
        assert_eq!(
            app.state().queue.len(),
            2,
            "{page:?}: Del removes the selected row"
        );
        assert_eq!(app.page, page, "{page:?}: the page stays");
    }
}

#[test]
fn the_queue_marks_work_from_a_page() {
    // `x` marks the queue row under the cursor and Shift-↑/↓ extend marks: from Messages
    // and Devices alike, the queue's marks act on the queue, so `d` removes the marked rows.
    for page_key in ['6', '5'] {
        let (mut app, _dir) = fixture();
        queue_three(&mut app);
        press_char(&mut app, page_key);
        let page = app.page;
        press_char(&mut app, ']');
        assert_eq!(app.focus, Focus::Queue, "{page:?}: ] focuses the queue");
        for key in ['x', 'j', 'x'] {
            press_char(&mut app, key);
        }
        press_char(&mut app, 'd');
        assert_eq!(
            app.state().queue.len(),
            1,
            "{page:?}: x marks two queue rows and d removes both"
        );
        assert_eq!(app.page, page, "{page:?}: the page stays");
    }
}

#[test]
fn a_click_on_a_queue_row_focuses_it_on_a_page() {
    let (mut app, dir) = fixture();
    save_stations(
        &dir.path().join("stations.toml"),
        &[station("one"), station("two"), station("three")],
    )
    .unwrap();
    queue_three(&mut app);
    press_char(&mut app, '3');
    draw(&mut app, 120, 40);
    let queue = app.hits.queue.expect("the panel shows the queue");
    let station_before = app.station_cursor.selected(3);
    app.on_mouse(click(queue.inner.x + 1, queue.inner.y + 2));
    assert_eq!(
        app.focus,
        Focus::Queue,
        "a queue row click focuses the queue"
    );
    assert_eq!(app.queue_cursor.selected(3), Some(2));
    assert_eq!(app.station_cursor.selected(3), station_before);
    assert_eq!(app.page, Page::Radio);
}

#[test]
fn esc_with_the_queue_focused_leaves_an_open_playlist_alone() {
    for (width, height) in [(80, 24), (120, 40)] {
        let (mut app, _dir) = fixture();
        write_playlist(&app, "evening");
        draw(&mut app, width, height);
        press_char(&mut app, '2');
        press_char(&mut app, 'l');
        assert!(row_text(&draw_buffer(&mut app, width, height), 0).contains('›'));
        press_char(&mut app, ']');
        assert_eq!(app.focus, Focus::Queue, "at {width}x{height}");
        press(&mut app, KeyCode::Esc);
        let at = format!("at {width}x{height}");
        assert!(!app.queue_open, "Esc closes the queue {at}");
        assert_eq!(app.focus, Focus::Library, "Esc returns focus {at}");
        let buf = draw_buffer(&mut app, width, height);
        assert!(
            row_text(&buf, 0).contains("Playlists › evening"),
            "Esc leaves the playlist open {at}: {:?}",
            row_text(&buf, 0)
        );
        assert_eq!(app.page, Page::Playlists, "{at}");
    }
}

#[test]
fn a_click_on_a_narrow_drawer_row_over_a_page_does_not_reach_the_page_row() {
    let (mut app, _dir) = fixture();
    for name in ["alpha", "beta", "gamma"] {
        write_playlist(&app, name);
    }
    queue_three(&mut app);
    press_char(&mut app, '2');
    press_char(&mut app, ']');
    draw(&mut app, 80, 24);
    let queue = app.hits.queue.expect("the drawer shows the queue");
    // The drawer's first row sits over the page's second row, "beta".
    app.on_mouse(click(queue.inner.x + 1, queue.inner.y));
    assert_eq!(app.focus, Focus::Queue, "the drawer row focuses the queue");
    assert_eq!(app.queue_cursor.selected(3), Some(0));
    let buf = draw_buffer(&mut app, 80, 24);
    assert!(
        !row_text(&buf, 0).contains('›'),
        "the page row under the drawer (beta) did not open: {:?}",
        row_text(&buf, 0)
    );
    assert_eq!(app.page, Page::Playlists);
}

#[test]
fn playback_keys_work_over_every_page() {
    // Space reaches playback on Playlists, Radio, Devices, Messages and Settings. An empty queue
    // makes playback say so, which shows the key got through without an audio device.
    for page_key in ['2', '3', '5', '6', '7'] {
        let (mut app, _dir) = fixture();
        press_char(&mut app, page_key);
        let page = app.page;
        press_char(&mut app, ' ');
        let text = app
            .toasts
            .current()
            .map(|t| t.text.clone())
            .unwrap_or_default();
        assert!(
            text.contains("queue is empty"),
            "Space reaches playback on {page:?}: {text:?}"
        );
        assert_eq!(app.page, page, "the page stays open");
    }
    // `n` skips a track on every page: Playlists and Radio take it too, since new is `N` now.
    for page_key in ['2', '3', '5', '6', '7'] {
        let (mut app, _dir) = fixture();
        queue_three(&mut app);
        press_char(&mut app, page_key);
        let page = app.page;
        press_char(&mut app, 'n');
        assert_eq!(app.state().queue_position, 1, "n skips a track on {page:?}");
        assert_eq!(app.page, page, "the page stays open");
    }
}

#[test]
fn library_keys_do_nothing_on_a_page() {
    for page_key in ['3', '5', '6', '7'] {
        let (mut app, _dir) = library_fixture();
        press_char(&mut app, page_key);
        let page = app.page;
        press_char(&mut app, '/');
        assert!(!app.library.is_typing(), "/ opens no search on {page:?}");
        // `/` opens the page's own filter (Task 8); Esc closes that prompt before the keys below.
        assert!(app.page_filter.is_some(), "/ filters {page:?}");
        press(&mut app, KeyCode::Esc);
        press_char(&mut app, 'A');
        assert!(app.state().queue.is_empty(), "A queues nothing on {page:?}");
        press_char(&mut app, 'F');
        assert!(
            app.folder_prompt.is_none(),
            "F opens no folder prompt on {page:?}"
        );
        press_char(&mut app, 'U');
        assert!(
            app.toasts.current().is_none(),
            "U starts no rescan on {page:?}"
        );
        assert_eq!(app.page, page);
    }
}

// --- `/` filters a page's rows (Task 8, D33) ---

fn type_text(app: &mut App, text: &str) {
    for c in text.chars() {
        press_char(app, c);
    }
}

/// The screen's rows at a size tall enough for a short list.
fn screen_rows(app: &mut App) -> Vec<String> {
    let buf = draw_buffer(app, 120, 30);
    (0..buf.area.height).map(|y| row_text(&buf, y)).collect()
}

#[test]
fn slash_filters_the_playlists_page_and_enter_keeps_it() {
    let (mut app, _dir) = fixture();
    write_playlist(&app, "rock");
    write_playlist(&app, "rockabilly");
    write_playlist(&app, "jazz");
    press_char(&mut app, '2');
    press_char(&mut app, '/');
    type_text(&mut app, "rock");
    let rows = screen_rows(&mut app);
    assert!(rows.iter().any(|r| r.contains("rockabilly")), "{rows:?}");
    assert!(!rows.iter().any(|r| r.contains("jazz")), "{rows:?}");
    press(&mut app, KeyCode::Enter);
    let rows = screen_rows(&mut app);
    assert!(!rows.iter().any(|r| r.contains("jazz")), "Enter keeps it");
    assert_eq!(app.page, Page::Playlists);
}

#[test]
fn esc_clears_a_page_filter_then_returns_to_the_library() {
    let (mut app, _dir) = fixture();
    write_playlist(&app, "rock");
    write_playlist(&app, "jazz");
    press_char(&mut app, '2');
    press_char(&mut app, '/');
    type_text(&mut app, "rock");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Esc);
    let rows = screen_rows(&mut app);
    assert!(
        rows.iter().any(|r| r.contains("jazz")),
        "Esc clears the filter"
    );
    assert_eq!(app.page, Page::Playlists, "the first Esc keeps the page");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.page, Page::Library, "the second Esc closes the page");
}

#[test]
fn slash_on_an_empty_page_shows_the_prompt_row_under_the_placeholder() {
    // Radio, Playlists and Messages have no rows here. Their placeholder must not hide
    // the filter row: `/` opens a prompt the user can see.
    for (page_key, placeholder) in [('2', "(empty)"), ('3', "(empty)"), ('6', "No messages")] {
        let (mut app, _dir) = fixture();
        press_char(&mut app, page_key);
        press_char(&mut app, '/');
        let buf = draw_buffer(&mut app, 120, 30);
        let rows: Vec<String> = (0..buf.area.height).map(|y| row_text(&buf, y)).collect();
        // The page's main area starts where the placeholder is drawn.
        let column = rows
            .iter()
            .find_map(|row| column_of(row, placeholder))
            .unwrap_or_else(|| panic!("{page_key}: the placeholder is drawn"));
        assert!(
            rows.iter().any(|row| row
                .chars()
                .skip(column)
                .collect::<String>()
                .starts_with("/ ")),
            "{page_key}: the filter prompt is drawn under the placeholder"
        );
    }
}

#[test]
fn slash_esc_then_q_quits_from_an_empty_radio() {
    // The prompt is visible, so Esc closes it and `q` is the global quit, not filter text.
    let (mut app, _dir) = fixture();
    press_char(&mut app, '3');
    press_char(&mut app, '/');
    press(&mut app, KeyCode::Esc);
    press_char(&mut app, 'q');
    assert!(
        app.should_quit,
        "q quits once the empty page's prompt is closed"
    );
}

fn press_ctrl(app: &mut App, c: char) {
    app.on_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL));
}

#[test]
fn ctrl_r_on_playlists_picks_up_a_playlist_saved_on_disk() {
    let (mut app, _dir) = fixture();
    press_char(&mut app, '2');
    assert!(app.playlists.is_empty());
    write_playlist(&app, "late");
    press_ctrl(&mut app, 'r');
    assert_eq!(app.playlists.len(), 1, "Ctrl-r re-reads the saved list");
}

#[test]
fn ctrl_r_in_an_open_playlist_re_reads_its_rows() {
    let (mut app, _dir) = fixture();
    write_long_playlist(&app, "mix", 2);
    press_char(&mut app, '2');
    press_char(&mut app, 'l');
    assert!(
        screen_rows(&mut app)[0].contains("Playlists › mix"),
        "l opens the playlist"
    );
    write_long_playlist(&app, "mix", 5);
    press_ctrl(&mut app, 'r');
    let rows = screen_rows(&mut app);
    assert!(
        rows.iter().any(|row| row.contains("t4")),
        "Ctrl-r shows the rows the file now holds"
    );
}

/// The cell where `text` is first drawn, scanning the rows from the top.
fn cell_of<'a>(buf: &'a Buffer, text: &str) -> Option<&'a ratatui::buffer::Cell> {
    (0..buf.area.height).find_map(|y| {
        let x = column_of(&row_text(buf, y), text)?;
        Some(&buf[(u16::try_from(x).ok()?, y)])
    })
}

#[test]
fn a_page_draws_its_row_and_title_focused_only_while_the_page_holds_the_keys() {
    // The focused style (the solid bar on the row, the accent title) moves with the focus:
    // with the queue focused, the page is idle.
    for page_key in ['2', '3'] {
        let (mut app, dir) = fixture();
        let (name, title) = if page_key == '2' {
            write_playlist(&app, "mix");
            ("mix", "Playlists")
        } else {
            save_stations(&dir.path().join("stations.toml"), &[station("mix")]).unwrap();
            ("mix", "Radio")
        };
        press_char(&mut app, page_key);
        let buf = draw_buffer(&mut app, 120, 30);
        let row = cell_of(&buf, name).expect("the row is drawn");
        let heading = cell_of(&buf, title).expect("the title is drawn");
        assert_eq!(
            row.bg,
            theme::selected().bg.unwrap(),
            "{title}: the page's row is the focused bar"
        );
        assert_eq!(
            heading.fg,
            theme::title().fg.unwrap(),
            "{title}: the accent title"
        );

        press_char(&mut app, ']');
        assert_eq!(app.focus, Focus::Queue);
        let buf = draw_buffer(&mut app, 120, 30);
        let row = cell_of(&buf, name).expect("the row is drawn");
        let heading = cell_of(&buf, title).expect("the title is drawn");
        assert_ne!(
            row.bg,
            theme::selected().bg.unwrap(),
            "{title}: the queue has focus, not the row"
        );
        assert_ne!(
            heading.fg,
            theme::title().fg.unwrap(),
            "{title}: the title is not the accent"
        );
    }
}

#[test]
fn renaming_under_a_filter_keeps_the_cursor_on_the_renamed_playlist() {
    // Shown under `c`: c1, c2, c3. Renamed to c15, it sorts before c2 in the saved list, so its
    // index there is 1 while its shown row is 0.
    let (mut app, _dir) = fixture();
    for name in ["a1", "c1", "c2", "c3"] {
        write_playlist(&app, name);
    }
    press_char(&mut app, '2');
    press_char(&mut app, '/');
    type_text(&mut app, "c");
    press(&mut app, KeyCode::Enter); // keeps the filter
    press_char(&mut app, 'R');
    press(&mut app, KeyCode::Backspace);
    press(&mut app, KeyCode::Backspace);
    type_text(&mut app, "c15");
    press(&mut app, KeyCode::Enter);
    let buf = draw_buffer(&mut app, 120, 30);
    let renamed = cell_of(&buf, "c15").expect("the renamed playlist is drawn");
    assert_eq!(
        renamed.bg,
        theme::selected().bg.unwrap(),
        "the cursor is on the renamed playlist, not its neighbour"
    );
}

#[test]
fn a_station_renamed_under_a_filter_leaves_the_shown_rows_it_no_longer_matches() {
    // A rename keeps the station count, so the kept rows must be rebuilt from the new name.
    let (mut app, dir) = fixture();
    save_stations(
        &dir.path().join("stations.toml"),
        &[station("c1"), station("c2")],
    )
    .unwrap();
    press_char(&mut app, '3');
    press_char(&mut app, '/');
    type_text(&mut app, "c");
    press(&mut app, KeyCode::Enter); // keeps the filter
    press_char(&mut app, 'R');
    press(&mut app, KeyCode::Home);
    press(&mut app, KeyCode::Delete);
    press(&mut app, KeyCode::Delete);
    type_text(&mut app, "x1");
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Enter);
    let text: String = screen_rows(&mut app).concat();
    assert!(
        !text.contains("x1"),
        "x1 does not match c, so it is not shown"
    );
    assert!(text.contains("c2"), "c2 still matches and is shown");
}

#[test]
fn a_click_on_the_empty_queue_drawer_does_not_reach_the_page_row_under_it() {
    // At 110 columns the open drawer is an overlay over the page's right side. Its blank
    // part, with the queue empty, is the queue's: the page row under the click keeps its cursor.
    let (mut app, _dir) = fixture();
    for name in ["a", "b", "c"] {
        write_playlist(&app, name);
    }
    press_char(&mut app, '2');
    press_char(&mut app, ']');
    draw(&mut app, 110, 24);
    let rows = app.hits.page_list.expect("the page's rows are drawn");
    let column = rows.inner.x + rows.inner.width - 1;
    let row = rows.inner.y + 1;
    app.on_mouse(click(column, row));
    assert_eq!(
        app.playlist_cursor.selected(3),
        Some(0),
        "the click landed on the drawer, not on the second playlist"
    );
    assert_eq!(app.focus, Focus::Queue);
}

#[test]
fn a_click_while_the_filter_prompt_is_open_keeps_the_filter_then_acts() {
    // Enter keeps the typed filter; a click does the same, then moves focus to the queue.
    let (mut app, dir) = fixture();
    save_stations(
        &dir.path().join("stations.toml"),
        &[station("one"), station("two"), station("three")],
    )
    .unwrap();
    queue_three(&mut app);
    press_char(&mut app, '3');
    press_char(&mut app, '/');
    type_text(&mut app, "t");
    draw(&mut app, 120, 40);
    let queue = app.hits.queue.expect("the panel shows the queue");
    app.on_mouse(click(queue.inner.x + 1, queue.inner.y + 2));
    assert_eq!(
        app.focus,
        Focus::Queue,
        "the click moves focus to the queue"
    );
    let filter = app.page_filter.as_ref().expect("the typed filter is kept");
    assert!(!filter.editing, "the prompt closed, as Enter closes it");
    assert_eq!(filter.query.as_str(), "t");
}

#[test]
fn enter_on_a_filtered_station_plays_that_station() {
    let (mut app, dir) = fixture();
    save_stations(
        &dir.path().join("stations.toml"),
        &[station("one"), station("two"), station("three")],
    )
    .unwrap();
    press_char(&mut app, '3');
    press_char(&mut app, '/');
    type_text(&mut app, "thr");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    // The filtered row is the station that plays: its stream is the queue's one item.
    let state = app.state();
    let queued: Vec<&QueueItem> = state.queue.iter().collect();
    assert_eq!(
        queued,
        vec![&QueueItem::stream("three", "https://example.com/three")]
    );
}

#[test]
fn a_filter_in_settings_keeps_only_the_shown_sections_matching_rows() {
    let (mut app, _dir) = fixture();
    press_char(&mut app, '7');
    show_section(&mut app, Tab::Display);
    press_char(&mut app, '/');
    type_text(&mut app, "cover");
    press(&mut app, KeyCode::Enter);
    let rows = screen_rows(&mut app);
    assert!(rows.iter().any(|r| r.contains("Cover size")), "{rows:?}");
    assert!(
        !rows.iter().any(|r| r.contains("Scroll long titles")),
        "{rows:?}"
    );
    assert!(
        !rows.iter().any(|r| r.contains("Crossfade")),
        "other sections stay out"
    );
}

#[test]
fn d_on_a_filtered_playlist_row_deletes_that_row_not_the_unfiltered_index() {
    let (mut app, _dir) = fixture();
    write_playlist(&app, "alpha");
    write_playlist(&app, "beta");
    write_playlist(&app, "gamma");
    press_char(&mut app, '2');
    press_char(&mut app, '/');
    type_text(&mut app, "gam");
    press(&mut app, KeyCode::Enter);
    press_char(&mut app, 'd');
    assert!(
        !app.playlists_dir.join("gamma.m3u").exists(),
        "the filtered row is deleted"
    );
    assert!(app.playlists_dir.join("alpha.m3u").exists());
    assert!(app.playlists_dir.join("beta.m3u").exists());
}

#[test]
fn a_filtered_list_builds_only_the_visible_rows_in_immediate_mode() {
    let (mut app, _dir) = fixture();
    for i in 0..200 {
        write_playlist(&app, &format!("item-{i:03}"));
    }
    press_char(&mut app, '2');
    press_char(&mut app, '/');
    type_text(&mut app, "item-1");
    press(&mut app, KeyCode::Enter);
    let rows = screen_rows(&mut app);
    let hit = app.hits.page_list.expect("the filtered rows are recorded");
    assert_eq!(hit.len, 100, "the kept rows, not the whole list");
    assert!(rows.iter().any(|r| r.contains("item-100")), "{rows:?}");
    assert!(
        !rows.iter().any(|r| r.contains("item-150")),
        "only the window is drawn"
    );
}

#[test]
fn switching_pages_drops_a_kept_filter() {
    let (mut app, _dir) = fixture();
    write_playlist(&app, "rock");
    write_playlist(&app, "jazz");
    press_char(&mut app, '2');
    press_char(&mut app, '/');
    type_text(&mut app, "rock");
    press(&mut app, KeyCode::Enter);
    press_char(&mut app, '2');
    press_char(&mut app, '6');
    press_char(&mut app, '2');
    let rows = screen_rows(&mut app);
    assert!(
        rows.iter().any(|r| r.contains("jazz")),
        "the filter is gone: {rows:?}"
    );
}

/// A saved playlist whose rows are the given files.
fn write_playlist_rows(app: &App, name: &str, files: &[&str]) {
    std::fs::create_dir_all(&app.playlists_dir).unwrap();
    let body: String = files.iter().map(|f| format!("/music/{f}.flac\n")).collect();
    std::fs::write(
        app.playlists_dir.join(format!("{name}.m3u")),
        format!("#EXTM3U\n{body}"),
    )
    .unwrap();
}

#[test]
fn enter_in_a_filtered_open_playlist_plays_the_kept_row() {
    let (mut app, dir) = fixture();
    let music = dir.path().join("music");
    std::fs::create_dir_all(&music).unwrap();
    let files: Vec<String> = ["one", "two", "three"]
        .iter()
        .map(|name| {
            let path = music.join(format!("{name}.flac"));
            std::fs::write(&path, b"not audio").unwrap();
            path.display().to_string()
        })
        .collect();
    std::fs::create_dir_all(&app.playlists_dir).unwrap();
    std::fs::write(
        app.playlists_dir.join("mix.m3u"),
        format!("#EXTM3U\n{}\n", files.join("\n")),
    )
    .unwrap();
    press_char(&mut app, '2');
    press_char(&mut app, 'l');
    press_char(&mut app, '/');
    type_text(&mut app, "two");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    let state = app.state();
    assert_eq!(state.queue_position, 1, "the kept row is the one played");
}

#[test]
fn d_in_a_filtered_open_playlist_deletes_the_kept_row_only() {
    let (mut app, _dir) = fixture();
    write_playlist_rows(&app, "mix", &["one", "two", "three"]);
    press_char(&mut app, '2');
    press_char(&mut app, 'l');
    press_char(&mut app, '/');
    type_text(&mut app, "thr");
    press(&mut app, KeyCode::Enter);
    press_char(&mut app, 'd');
    let saved = std::fs::read_to_string(app.playlists_dir.join("mix.m3u")).unwrap();
    assert!(!saved.contains("three"), "{saved}");
    assert!(saved.contains("one") && saved.contains("two"), "{saved}");
}

/// A saved playlist whose rows are real (unplayable) files in the fixture's folder, so the
/// rows are present and queue. Returns the file paths in row order.
fn write_real_playlist(
    app: &App,
    dir: &tempfile::TempDir,
    name: &str,
    rows: &[&str],
) -> Vec<String> {
    let music = dir.path().join("music");
    std::fs::create_dir_all(&music).unwrap();
    let files: Vec<String> = rows
        .iter()
        .map(|row| {
            let path = music.join(format!("{row}.flac"));
            std::fs::write(&path, b"not audio").unwrap();
            path.display().to_string()
        })
        .collect();
    std::fs::create_dir_all(&app.playlists_dir).unwrap();
    std::fs::write(
        app.playlists_dir.join(format!("{name}.m3u")),
        format!("#EXTM3U\n{}\n", files.join("\n")),
    )
    .unwrap();
    files
}

/// Opens the playlist `mix` (rows one, two, three) and keeps a filter over it.
fn filtered_mix(text: &str) -> (App, tempfile::TempDir) {
    let (mut app, dir) = fixture();
    write_real_playlist(&app, &dir, "mix", &["one", "two", "three"]);
    press_char(&mut app, '2');
    press_char(&mut app, 'l');
    press_char(&mut app, '/');
    type_text(&mut app, text);
    press(&mut app, KeyCode::Enter);
    (app, dir)
}

#[test]
fn esc_clears_a_kept_filter_in_an_open_playlist_before_the_view_closes() {
    let (mut app, _dir) = fixture();
    let dir_copy = tempfile::tempdir().unwrap();
    write_real_playlist(&app, &dir_copy, "mix", &["one", "two", "three"]);
    press_char(&mut app, '2');
    press_char(&mut app, 'l');
    press_char(&mut app, '/');
    type_text(&mut app, "two");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Esc);
    assert!(app.page_filter.is_none(), "the first Esc clears the filter");
    let rows = screen_rows(&mut app);
    assert!(
        rows.iter().any(|r| r.contains("one")),
        "the view is still open: {rows:?}"
    );
    assert!(
        rows.iter().any(|r| r.contains("three")),
        "every row shows again: {rows:?}"
    );
    press(&mut app, KeyCode::Esc);
    let rows = screen_rows(&mut app);
    assert!(
        !rows.iter().any(|r| r.contains("one")),
        "the second Esc closes the view: {rows:?}"
    );
    assert!(
        rows.iter().any(|r| r.contains("mix")),
        "the list shows: {rows:?}"
    );
}

#[test]
fn h_clears_a_kept_filter_in_an_open_playlist_before_the_view_closes() {
    let (mut app, _dir) = filtered_mix("two");
    press_char(&mut app, 'h');
    assert!(app.page_filter.is_none(), "h clears the kept filter first");
    let rows = screen_rows(&mut app);
    assert!(
        rows.iter().any(|r| r.contains("one")),
        "the view is still open: {rows:?}"
    );
    press_char(&mut app, 'h');
    let rows = screen_rows(&mut app);
    assert!(
        !rows.iter().any(|r| r.contains("one")),
        "h again closes the view: {rows:?}"
    );
}

#[test]
fn d_on_marks_deletes_only_the_marked_rows_the_filter_shows() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _keep) = fixture();
    write_real_playlist(&app, &dir, "mix", &["one", "two", "three"]);
    press_char(&mut app, '2');
    press_char(&mut app, 'l');
    press_char(&mut app, 'x'); // mark one
    press_char(&mut app, 'j');
    press_char(&mut app, 'j');
    press_char(&mut app, 'x'); // mark three
    press_char(&mut app, '/');
    type_text(&mut app, "thr"); // shows only three
    press(&mut app, KeyCode::Enter);
    press_char(&mut app, 'd');
    let saved = std::fs::read_to_string(app.playlists_dir.join("mix.m3u")).unwrap();
    assert!(
        !saved.contains("three"),
        "the shown marked row is deleted: {saved}"
    );
    assert!(
        saved.contains("one"),
        "the hidden marked row stays: {saved}"
    );
}

#[test]
fn a_on_marks_queues_only_the_marked_rows_the_filter_shows() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _keep) = fixture();
    write_real_playlist(&app, &dir, "mix", &["one", "two", "three"]);
    press_char(&mut app, '2');
    press_char(&mut app, 'l');
    press_char(&mut app, 'x'); // mark one
    press_char(&mut app, 'j');
    press_char(&mut app, 'j');
    press_char(&mut app, 'x'); // mark three
    press_char(&mut app, '/');
    type_text(&mut app, "one"); // shows only one
    press(&mut app, KeyCode::Enter);
    press_char(&mut app, 'a');
    let queued = app.state().queue;
    assert_eq!(
        queued.len(),
        1,
        "only the shown marked row queues: {queued:?}"
    );
    assert!(
        format!("{:?}", queued[0]).contains("one.flac"),
        "{queued:?}"
    );
}

#[test]
fn capital_a_under_a_filter_queues_only_the_shown_rows() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _keep) = fixture();
    write_real_playlist(&app, &dir, "mix", &["one", "two", "three"]);
    press_char(&mut app, '2');
    press_char(&mut app, 'l');
    press_char(&mut app, '/');
    type_text(&mut app, "t"); // shows two and three
    press(&mut app, KeyCode::Enter);
    press_char(&mut app, 'A');
    let queued = format!("{:?}", app.state().queue);
    assert!(
        queued.contains("two.flac") && queued.contains("three.flac"),
        "{queued}"
    );
    assert!(
        !queued.contains("one.flac"),
        "the hidden row is not queued: {queued}"
    );
}

#[test]
fn clearing_the_filter_shows_a_hidden_marked_row_still_marked() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _keep) = fixture();
    write_real_playlist(&app, &dir, "mix", &["one", "two", "three"]);
    press_char(&mut app, '2');
    press_char(&mut app, 'l');
    press_char(&mut app, 'x'); // mark one
    press_char(&mut app, '/');
    type_text(&mut app, "two"); // hides one
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Esc); // clears the filter
    let rows = screen_rows(&mut app);
    assert!(
        rows.iter().any(|r| r.contains("one") && r.contains('●')),
        "one is shown again, still marked: {rows:?}"
    );
}
