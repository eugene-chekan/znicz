//! Mouse: select-only clicks, wheel, click-outside, queue toggle.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;
use std::path::PathBuf;
use znicz_core::Command;
use znicz_core::{AudioConfig, PlaybackStatus, PlayerHandle, spawn_player};
use znicz_library::{AlbumSummary, Track};
use znicz_tui::app::Page;
use znicz_tui::hit::{FooterHit, HitMap, ListHit};
use znicz_tui::views;
use znicz_tui::views::sidebar::SidebarEntry;
use znicz_tui::{App, Focus, Modal, PlaylistPrompt};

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

fn wheel(up: bool) -> MouseEvent {
    MouseEvent {
        kind: if up {
            MouseEventKind::ScrollUp
        } else {
            MouseEventKind::ScrollDown
        },
        column: 2,
        row: 2,
        modifiers: KeyModifiers::NONE,
    }
}

fn albums(n: usize) -> Vec<AlbumSummary> {
    (0..n)
        .map(|i| AlbumSummary {
            album: format!("Album {i}"),
            album_artist: Some("Artist".into()),
            year: None,
            track_count: 1,
            total_secs: None,
        })
        .collect()
}

fn queue(app: &mut App, count: usize) {
    let items: Vec<znicz_core::QueueItem> = (0..count)
        .map(|i| znicz_core::QueueItem::file(format!("/music/track-{i}.flac")))
        .collect();
    app.player
        .send_blocking(Command::QueueAdd(items))
        .expect("queue add");
}

fn library_hits(len: usize) -> HitMap {
    HitMap {
        library: Some(ListHit {
            inner: Rect::new(1, 1, 40, 10),
            offset: 0,
            len,
        }),
        library_pane: Some(Rect::new(0, 0, 80, 20)),
        queue_toggle: Some(Rect::new(79, 0, 1, 20)),
        ..HitMap::default()
    }
}

#[test]
fn a_drawn_library_row_is_clickable() {
    let mut app = new_app();
    app.library.inject_albums_for_test(albums(5));
    // Narrow enough that columns fall back to paging (single library hit rect).
    let state = app.player.state();
    let mut terminal = Terminal::new(TestBackend::new(50, 24)).expect("backend");
    terminal
        .draw(|frame| views::render(frame, &mut app, &state))
        .expect("draw");
    let inner = app.hits.library.expect("library hit after draw");
    let col = inner.inner.x + 1;
    let row = inner.inner.y + 2;
    app.on_mouse(left_click(col, row));
    assert_eq!(app.library.selected_index(40), Some(2));
}

#[test]
fn a_library_click_moves_the_cursor_and_does_not_play() {
    let mut app = new_app();
    app.library.inject_albums_for_test(albums(5));
    app.hits = library_hits(5);
    assert_eq!(app.library.selected_index(40), Some(0));

    app.on_mouse(left_click(2, 3));

    assert_eq!(app.library.selected_index(40), Some(2));
    assert_eq!(app.focus, Focus::Library);
    assert_eq!(app.player.state().status, PlaybackStatus::Stopped);
    assert!(!app.library.is_empty(40));
    match app.library.mode() {
        znicz_tui::library_pane::Mode::Browse => {}
        other => panic!("must not open an album, got {other:?}"),
    }
}

#[test]
fn a_click_below_the_last_library_row_does_nothing() {
    let mut app = new_app();
    app.library.inject_albums_for_test(albums(2));
    app.hits = library_hits(2);
    app.on_mouse(left_click(2, 5));
    assert_eq!(app.library.selected_index(40), Some(0));
}

#[test]
fn a_queue_click_selects_the_row_and_focuses_the_queue() {
    let mut app = new_app();
    queue(&mut app, 4);
    app.queue_open = true;
    app.focus = Focus::Library;
    app.hits.queue = Some(ListHit {
        inner: Rect::new(60, 1, 38, 10),
        offset: 0,
        len: 4,
    });
    app.on_mouse(left_click(62, 3));
    assert_eq!(app.queue_cursor.selected(4), Some(2));
    assert_eq!(app.focus, Focus::Queue);
    assert_eq!(app.player.state().queue_position, 0);
}

/// Draws `app` at `width` × `height` so the hit map is the one a frame builds.
fn draw_hits(app: &mut App, width: u16, height: u16) {
    let state = app.player.state();
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("backend");
    terminal
        .draw(|frame| views::render(frame, app, &state))
        .expect("draw");
}

#[test]
fn the_right_border_opens_the_queue_when_it_is_closed() {
    let mut app = new_app();
    draw_hits(&mut app, 80, 24);
    assert!(!app.queue_open);
    app.on_mouse(left_click(79, 4));
    assert!(app.queue_open);
    assert_eq!(app.focus, Focus::Queue);
}

#[test]
fn the_last_column_of_a_library_row_does_not_open_the_queue() {
    let mut app = new_app();
    draw_hits(&mut app, 80, 24);
    let toggle = app.hits.queue_toggle.expect("the frame's right border");
    assert_eq!(toggle.x, 79, "the border, outside the library");
    let strip = app.hits.library_pane.expect("the library pane");
    assert!(
        strip.right() <= toggle.x,
        "{strip:?} stops before the border"
    );
    app.on_mouse(left_click(strip.right() - 1, toggle.y + 1));
    assert!(!app.queue_open, "the library's last cell is the library's");
}

#[test]
fn the_wide_panel_has_no_right_border_toggle() {
    let mut app = new_app();
    draw_hits(&mut app, 120, 40);
    assert_eq!(app.hits.queue_toggle, None);
    app.on_mouse(left_click(119, 4));
    assert!(!app.queue_open);
}

#[test]
fn a_click_on_a_wide_panel_queue_row_selects_it_and_focuses_the_queue() {
    let mut app = new_app();
    queue(&mut app, 4);
    draw_hits(&mut app, 120, 40);
    let inner = app.hits.queue.expect("the panel's queue").inner;
    app.on_mouse(left_click(inner.x + 1, inner.y + 2));
    assert_eq!(app.queue_cursor.selected(4), Some(2));
    assert_eq!(app.focus, Focus::Queue);
    assert!(app.queue_open);
}

#[test]
fn a_library_click_under_an_open_queue_does_not_close_it() {
    let mut app = new_app();
    queue(&mut app, 2);
    app.queue_open = true;
    app.focus = Focus::Queue;
    app.hits = HitMap {
        library: Some(ListHit {
            inner: Rect::new(1, 1, 40, 10),
            offset: 0,
            len: 0,
        }),
        library_pane: Some(Rect::new(0, 0, 50, 20)),
        queue: Some(ListHit {
            inner: Rect::new(51, 1, 28, 10),
            offset: 0,
            len: 2,
        }),
        queue_toggle: Some(Rect::new(49, 0, 1, 20)),
        ..HitMap::default()
    };
    app.on_mouse(left_click(2, 5));
    assert!(app.queue_open);
}

#[test]
fn a_library_row_click_under_an_open_overlay_queue_selects_and_keeps_it_open() {
    let mut app = new_app();
    app.library.inject_albums_for_test(albums(5));
    queue(&mut app, 2);
    app.list_width = 100;
    app.queue_open = true;
    app.focus = Focus::Queue;
    app.hits = HitMap {
        library: Some(ListHit {
            inner: Rect::new(1, 1, 40, 10),
            offset: 0,
            len: 5,
        }),
        library_pane: Some(Rect::new(0, 0, 59, 20)),
        queue: Some(ListHit {
            inner: Rect::new(60, 1, 39, 10),
            offset: 0,
            len: 2,
        }),
        queue_toggle: Some(Rect::new(59, 0, 1, 20)),
        ..HitMap::default()
    };
    app.on_mouse(left_click(2, 3));
    assert_eq!(app.library.selected_index(40), Some(2));
    assert_eq!(app.focus, Focus::Library);
    assert!(app.queue_open);
}

#[test]
fn a_library_click_under_an_open_sheet_queue_does_not_select() {
    let mut app = new_app();
    app.library.inject_albums_for_test(albums(5));
    queue(&mut app, 2);
    app.list_width = 81;
    app.queue_open = true;
    app.focus = Focus::Queue;
    app.hits = HitMap {
        library: Some(ListHit {
            inner: Rect::new(1, 1, 40, 10),
            offset: 0,
            len: 5,
        }),
        queue: Some(ListHit {
            inner: Rect::new(1, 1, 79, 10),
            offset: 0,
            len: 2,
        }),
        ..HitMap::default()
    };
    app.on_mouse(left_click(2, 3));
    assert_eq!(app.library.selected_index(40), Some(0));
    assert_eq!(app.focus, Focus::Queue);
    assert!(app.queue_open);
}

#[test]
fn a_toggle_column_click_does_not_close_an_open_queue() {
    let mut app = new_app();
    app.queue_open = true;
    app.focus = Focus::Queue;
    app.hits.queue_toggle = Some(Rect::new(79, 0, 1, 20));
    app.hits.library_pane = Some(Rect::new(0, 0, 80, 20));
    app.on_mouse(left_click(79, 4));
    assert!(app.queue_open);
}

#[test]
fn a_click_outside_help_does_not_close_it() {
    let mut app = new_app();
    app.modal = Modal::Help;
    app.hits.overlay = Some(Rect::new(10, 4, 60, 16));
    app.on_mouse(left_click(0, 0));
    assert_eq!(app.modal, Modal::Help);
}

#[test]
fn a_click_inside_help_does_not_close_it() {
    let mut app = new_app();
    app.modal = Modal::Help;
    app.hits.overlay = Some(Rect::new(10, 4, 60, 16));
    app.on_mouse(left_click(12, 6));
    assert_eq!(app.modal, Modal::Help);
}

#[test]
fn a_click_outside_the_devices_overlay_does_not_close_it() {
    let mut app = new_app();
    app.on_key(KeyEvent::new(KeyCode::Char('4'), KeyModifiers::NONE));
    app.on_mouse(left_click(0, 0));
    assert_eq!(app.page, Page::Devices);
}

#[test]
fn the_close_hit_covers_the_drawn_x_glyph() {
    let mut app = new_app();
    app.modal = Modal::Help;
    let state = app.player.state();
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).expect("backend");
    terminal
        .draw(|frame| views::render(frame, &mut app, &state))
        .expect("draw");
    let overlay = app.hits.overlay.expect("overlay after draw");
    let close = app.hits.close.expect("close hit after draw");
    let buf = terminal.backend().buffer();
    let y = overlay.y;
    let mut x_cell = None;
    for x in overlay.x..overlay.x + overlay.width {
        if buf[(x, y)].symbol() == "X" {
            x_cell = Some(x);
            break;
        }
    }
    let x_cell = x_cell.expect("drawn X on overlay top border");
    assert!(
        close.contains(ratatui::layout::Position { x: x_cell, y }),
        "close hit {close:?} should cover drawn X at ({x_cell}, {y})"
    );
    app.on_mouse(left_click(x_cell, y));
    assert_eq!(app.modal, Modal::None);
}

#[test]
fn a_drawn_overlay_exposes_a_close_hit() {
    let mut app = new_app();
    app.modal = Modal::Help;
    let state = app.player.state();
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).expect("backend");
    terminal
        .draw(|frame| views::render(frame, &mut app, &state))
        .expect("draw");
    let close = app.hits.close.expect("close hit after draw");
    app.on_mouse(left_click(close.x, close.y));
    assert_eq!(app.modal, Modal::None);
}

#[test]
fn a_drawn_queue_exposes_a_close_hit() {
    let mut app = new_app();
    queue(&mut app, 1);
    app.queue_open = true;
    let state = app.player.state();
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).expect("backend");
    terminal
        .draw(|frame| views::render(frame, &mut app, &state))
        .expect("draw");
    let close = app.hits.close.expect("queue close hit");
    app.on_mouse(left_click(close.x, close.y));
    assert!(!app.queue_open);
}

#[test]
fn a_click_on_close_dismisses_help() {
    let mut app = new_app();
    app.modal = Modal::Help;
    app.hits.overlay = Some(Rect::new(10, 4, 60, 16));
    app.hits.close = Some(Rect::new(68, 4, 1, 1));
    app.on_mouse(left_click(68, 4));
    assert_eq!(app.modal, Modal::None);
}

#[test]
fn a_click_on_close_closes_the_queue_drawer() {
    let mut app = new_app();
    app.queue_open = true;
    app.focus = Focus::Queue;
    app.hits.close = Some(Rect::new(78, 0, 1, 1));
    app.on_mouse(left_click(78, 0));
    assert!(!app.queue_open);
    assert_eq!(app.focus, Focus::Library);
}

#[test]
fn a_devices_row_click_moves_the_cursor_without_applying() {
    let mut app = new_app();
    app.on_key(KeyEvent::new(KeyCode::Char('4'), KeyModifiers::NONE));
    app.devices = vec![
        znicz_core::AudioDeviceInfo {
            id: "a".into(),
            name: "A".into(),
            is_default: true,
        },
        znicz_core::AudioDeviceInfo {
            id: "b".into(),
            name: "B".into(),
            is_default: false,
        },
    ];
    app.hits.page_list = Some(ListHit {
        inner: Rect::new(11, 5, 38, 10),
        offset: 0,
        len: 2,
    });
    let before = app.player.state().device_id.clone();
    app.on_mouse(left_click(12, 6));
    assert_eq!(app.device_cursor.selected(2), Some(1));
    assert_eq!(app.page, Page::Devices);
    assert_eq!(app.modal, Modal::None);
    assert_eq!(app.player.state().device_id, before);
}

#[test]
fn a_click_outside_devices_does_not_close_the_overlay() {
    let mut app = new_app();
    app.on_key(KeyEvent::new(KeyCode::Char('4'), KeyModifiers::NONE));
    app.on_mouse(left_click(0, 0));
    assert_eq!(app.page, Page::Devices);
}

#[test]
fn a_click_outside_search_cancels_the_prompt() {
    let mut app = new_app();
    app.library.inject_albums_for_test(albums(3));
    app.library.begin_search();
    app.hits.search_prompt = Some(Rect::new(0, 0, 80, 1));
    app.hits.library = Some(ListHit {
        inner: Rect::new(1, 2, 40, 10),
        offset: 0,
        len: 3,
    });
    app.on_mouse(left_click(2, 5));
    assert!(!app.library.is_typing());
    assert_eq!(app.library.selected_index(40), Some(0));
}

#[test]
fn a_click_on_the_search_line_does_not_type_or_select() {
    let mut app = new_app();
    app.library.begin_search();
    app.hits.search_prompt = Some(Rect::new(0, 0, 80, 1));
    app.on_mouse(left_click(4, 0));
    assert!(app.library.is_typing());
}

#[test]
fn a_click_on_close_dismisses_a_playlist_prompt_and_keeps_the_page() {
    let mut app = new_app();
    app.page = Page::Playlists;
    app.playlist_prompt = Some(PlaylistPrompt::Save(
        znicz_tui::line_edit::LineEdit::from_text("x"),
    ));
    app.hits.overlay = Some(Rect::new(10, 4, 40, 12));
    app.hits.close = Some(Rect::new(48, 4, 1, 1));
    app.on_mouse(left_click(48, 4));
    assert!(app.playlist_prompt.is_none());
    assert_eq!(app.page, Page::Playlists);
}

#[test]
fn a_footer_esc_hit_dismisses_a_playlist_prompt() {
    let mut app = new_app();
    app.page = Page::Playlists;
    app.playlist_prompt = Some(PlaylistPrompt::Save(
        znicz_tui::line_edit::LineEdit::from_text("x"),
    ));
    app.hits.overlay = Some(Rect::new(10, 4, 40, 12));
    app.hits.footer_hints = vec![FooterHit {
        rect: Rect::new(10, 23, 9, 1),
        key: KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
    }];
    app.on_mouse(left_click(12, 23));
    assert!(app.playlist_prompt.is_none());
    assert_eq!(app.page, Page::Playlists);
}

#[test]
fn a_click_outside_a_playlist_form_cancels_the_form_and_keeps_the_overlay() {
    let mut app = new_app();
    app.page = Page::Playlists;
    app.playlist_prompt = Some(PlaylistPrompt::Save(
        znicz_tui::line_edit::LineEdit::from_text("x"),
    ));
    app.hits.overlay = Some(Rect::new(10, 4, 40, 12));
    app.on_mouse(left_click(0, 0));
    assert!(app.playlist_prompt.is_none());
    assert_eq!(app.page, Page::Playlists);
}

#[test]
fn wheel_down_steps_the_library() {
    let mut app = new_app();
    app.library.inject_albums_for_test(albums(5));
    app.on_mouse(wheel(false));
    assert_eq!(app.library.selected_index(40), Some(1));
}

#[test]
fn wheel_up_wraps_like_k() {
    let mut app = new_app();
    app.library.inject_albums_for_test(albums(5));
    app.on_mouse(wheel(true));
    assert_eq!(app.library.selected_index(40), Some(4));
}

#[test]
fn wheel_steps_a_list_overlay_not_the_library() {
    let mut app = new_app();
    app.library.inject_albums_for_test(albums(5));
    app.page = Page::Playlists;
    app.playlists = vec!["a".into(), "b".into(), "c".into()];
    app.on_mouse(wheel(false));
    assert_eq!(app.playlist_cursor.selected(3), Some(1));
    assert_eq!(app.library.selected_index(40), Some(0));
}

#[test]
fn wheel_is_ignored_while_help_is_open() {
    let mut app = new_app();
    app.library.inject_albums_for_test(albums(5));
    app.modal = Modal::Help;
    app.on_mouse(wheel(false));
    assert_eq!(app.library.selected_index(40), Some(0));
}

#[test]
fn wheel_is_ignored_while_searching() {
    let mut app = new_app();
    app.library.inject_albums_for_test(albums(5));
    app.library.begin_search();
    app.on_mouse(wheel(false));
    assert_eq!(app.library.selected_index(40), Some(0));
}

#[test]
fn a_click_on_the_transport_does_nothing() {
    let mut app = new_app();
    app.library.inject_albums_for_test(albums(3));
    app.hits = library_hits(3);
    app.on_mouse(left_click(10, 22));
    assert_eq!(app.library.selected_index(40), Some(0));
    assert!(!app.queue_open);
    assert_eq!(app.modal, Modal::None);
}

#[test]
fn a_drawn_footer_help_hint_is_clickable() {
    let mut app = new_app();
    let state = app.player.state();
    let mut terminal = Terminal::new(TestBackend::new(100, 24)).expect("backend");
    terminal
        .draw(|frame| views::render(frame, &mut app, &state))
        .expect("draw");
    let help = app
        .hits
        .footer_hints
        .iter()
        .find(|h| h.key.code == KeyCode::Char('?'))
        .expect("? help footer hit")
        .rect;
    app.on_mouse(left_click(help.x, help.y));
    assert_eq!(app.modal, Modal::Help);
}

#[test]
fn a_footer_help_hit_opens_help() {
    let mut app = new_app();
    app.hits.footer_hints = vec![FooterHit {
        rect: Rect::new(70, 23, 7, 1),
        key: KeyEvent::new(KeyCode::Char('?'), KeyModifiers::NONE),
    }];
    app.on_mouse(left_click(72, 23));
    assert_eq!(app.modal, Modal::Help);
}

#[test]
fn a_footer_esc_hit_closes_devices() {
    let mut app = new_app();
    app.on_key(KeyEvent::new(KeyCode::Char('4'), KeyModifiers::NONE));
    app.hits.footer_hints = vec![FooterHit {
        rect: Rect::new(10, 23, 9, 1),
        key: KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
    }];
    app.on_mouse(left_click(12, 23));
    assert_eq!(app.page, Page::Library);
}

fn test_track(title: &str) -> Track {
    Track {
        id: 1,
        path: PathBuf::from("/music/dummy.flac"),
        title: title.into(),
        artist: Some("Artist".into()),
        album: Some("Album".into()),
        album_artist: None,
        genre: None,
        year: None,
        track_number: Some(1),
        disc_number: None,
        codec: None,
        sample_rate: None,
        channels: None,
        bits_per_sample: None,
        duration_secs: Some(120.0),
    }
}

#[test]
fn a_footer_add_hit_queues_the_selected_track() {
    let mut app = new_app();
    app.library
        .inject_tracks_for_test(vec![test_track("Quiet Add")]);
    app.hits.footer_hints = vec![FooterHit {
        rect: Rect::new(11, 23, 5, 1),
        key: KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE),
    }];
    app.on_mouse(left_click(12, 23));
    assert_eq!(app.player.state().queue.len(), 1);
    assert_eq!(
        app.player.state().status,
        znicz_core::PlaybackStatus::Stopped
    );
}

#[test]
fn a_footer_hit_runs_while_an_overlay_is_open() {
    let mut app = new_app();
    app.on_key(KeyEvent::new(KeyCode::Char('4'), KeyModifiers::NONE));
    app.hits.footer_hints = vec![FooterHit {
        rect: Rect::new(0, 23, 7, 1),
        key: KeyEvent::new(KeyCode::Char('?'), KeyModifiers::NONE),
    }];
    app.on_mouse(left_click(2, 23));
    assert_eq!(app.modal, Modal::Help);
}

#[test]
fn a_drawn_footer_add_hint_covers_its_label_and_sends_a() {
    let mut app = new_app();
    let state = app.player.state();
    let mut terminal = Terminal::new(TestBackend::new(100, 24)).expect("backend");
    terminal
        .draw(|frame| views::render(frame, &mut app, &state))
        .expect("draw");
    let add = app
        .hits
        .footer_hints
        .iter()
        .find(|h| h.key.code == KeyCode::Char('a'))
        .expect("a add footer hit");
    assert_eq!(add.rect.width, 5, "the hit covers `a add`");
    assert_eq!(add.rect.y, 23);
}

#[test]
fn wheel_scrolls_help() {
    let mut app = new_app();
    app.modal = Modal::Help;
    app.on_mouse(wheel(false));
    app.on_mouse(wheel(false));
    app.on_mouse(wheel(true));
    assert_eq!(app.help.scroll, 1);
}

#[test]
fn a_footer_enter_hit_submits_a_typing_search() {
    let mut app = new_app();
    app.library.begin_search();
    app.library.push_char('x');
    app.hits.search_prompt = Some(Rect::new(0, 0, 80, 1));
    app.hits.footer_hints = vec![FooterHit {
        rect: Rect::new(0, 23, 12, 1),
        key: KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
    }];
    app.on_mouse(left_click(2, 23));
    assert!(!app.library.is_typing());
    let toast = app.toasts.current().expect("a message should appear");
    assert!(
        toast.text.contains("no library"),
        "the search should be submitted, not cancelled: {}",
        toast.text
    );
}

#[test]
fn a_click_selects_a_message_row_and_the_wheel_moves_it() {
    let mut app = new_app();
    for i in 0..4 {
        app.toasts.info(format!("m{i}"));
    }
    app.on_key(KeyEvent::new(KeyCode::Char('5'), KeyModifiers::NONE));
    app.hits.page_list = Some(ListHit {
        inner: Rect::new(11, 3, 58, 8),
        offset: 0,
        len: 4,
    });
    app.on_mouse(left_click(20, 5));
    assert_eq!(app.message_cursor.selected(4), Some(2));
    app.on_mouse(wheel(false));
    assert_eq!(app.message_cursor.selected(4), Some(3));
}

#[test]
fn the_help_x_returns_to_the_modal_it_replaced() {
    let mut app = new_app();
    app.on_key(KeyEvent::new(KeyCode::Char('4'), KeyModifiers::NONE));
    app.on_key(KeyEvent::new(KeyCode::Char('?'), KeyModifiers::NONE));
    app.hits.close = Some(Rect::new(68, 4, 1, 1));
    app.on_mouse(left_click(68, 4));
    assert_eq!(app.page, Page::Devices, "Help closes back to the page");
    assert_eq!(app.modal, Modal::None);
}

#[test]
fn a_click_on_an_overlay_entry_opens_it_and_leaves_the_overlay() {
    let mut app = new_app();
    app.focus = Focus::Sidebar;
    draw_hits(&mut app, 60, 20);
    let (rect, _) = app
        .hits
        .sidebar
        .iter()
        .find(|(_, entry)| *entry == SidebarEntry::Playlists)
        .copied()
        .expect("Playlists is drawn in the overlay");
    app.on_mouse(left_click(rect.x + 1, rect.y));
    assert_eq!(app.page, Page::Playlists);
    assert_eq!(
        app.focus,
        Focus::Library,
        "D11: the click gives main the focus"
    );
    draw_hits(&mut app, 60, 20);
    assert!(
        app.hits.sidebar.is_empty(),
        "the overlay goes with the focus"
    );
}

#[test]
fn a_click_on_a_blank_overlay_cell_keeps_the_sidebar_focus() {
    let mut app = new_app();
    app.focus = Focus::Sidebar;
    draw_hits(&mut app, 60, 20);
    let below = app.hits.sidebar.last().expect("entries drawn").0.y + 1;
    app.on_mouse(left_click(2, below));
    assert_eq!(app.focus, Focus::Sidebar);
    assert_eq!(app.modal, Modal::None);
}

#[test]
fn a_click_on_a_main_row_moves_focus_out_of_the_overlay() {
    let mut app = library_app_for_mouse();
    app.focus = Focus::Sidebar;
    draw_hits(&mut app, 60, 20);
    let row = app.hits.library.expect("the library rows are drawn").inner;
    app.on_mouse(left_click(30, row.y));
    assert_eq!(app.focus, Focus::Library);
    draw_hits(&mut app, 60, 20);
    assert!(app.hits.sidebar.is_empty(), "the overlay is gone");
}

/// A library app with three tracks, for the mouse tests that need drawn rows.
fn library_app_for_mouse() -> App {
    let mut library = znicz_library::Library::open_in_memory().expect("open library");
    library
        .upsert_track_for_test(
            std::path::Path::new("/music/a1.flac"),
            "So What",
            Some("Miles".into()),
            Some("Kind of Blue".into()),
            None,
        )
        .expect("insert track");
    App::with_library(player(), Some(library))
}
