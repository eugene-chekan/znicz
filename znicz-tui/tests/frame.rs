//! The one rounded frame: its border, the title in the top edge, the hints in
//! the bottom edge, and the borderless library in the main area.

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use znicz_core::{AudioConfig, PlayerHandle, spawn_player};
use znicz_tui::app::View;
use znicz_tui::{App, Focus, views};

fn player() -> PlayerHandle {
    let (player, _thread) = spawn_player(AudioConfig::default());
    // The thread handle is dropped on purpose: the engine outlives the test.
    player
}

fn draw(app: &mut App, width: u16, height: u16) -> Buffer {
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

/// The column where `text` starts on row `y`, counting cells rather than bytes.
fn column_of(buf: &Buffer, y: u16, text: &str) -> Option<u16> {
    let row = row_text(buf, y);
    let byte = row.find(text)?;
    Some(row[..byte].chars().count() as u16)
}

fn all_text(buf: &Buffer) -> String {
    (0..buf.area.height).map(|y| row_text(buf, y)).collect()
}

fn library_app() -> App {
    let mut library = znicz_library::Library::open_in_memory().expect("open library");
    for (path, title, artist, album) in [
        ("/music/a1.flac", "So What", "Miles", "Kind of Blue"),
        (
            "/music/a2.flac",
            "Freddie Freeloader",
            "Miles",
            "Kind of Blue",
        ),
        (
            "/music/sour-times.flac",
            "Sour Times",
            "Portishead",
            "Dummy",
        ),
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
fn the_frame_is_one_rounded_border_with_the_hints_in_its_bottom_edge() {
    let mut app = App::with_library(player(), None);
    let buf = draw(&mut app, 80, 24);
    assert_eq!(buf[(0, 0)].symbol(), "╭");
    assert_eq!(buf[(79, 0)].symbol(), "╮");
    assert_eq!(buf[(0, 23)].symbol(), "╰");
    assert_eq!(buf[(79, 23)].symbol(), "╯");
    let bottom = row_text(&buf, 23);
    let hints = bottom.find("? ").expect("a hint in the bottom edge");
    assert!(
        bottom[..hints].chars().count() >= 60,
        "the hints sit right of column 60: {bottom:?}"
    );
}

#[test]
fn the_library_is_borderless_and_the_breadcrumb_is_in_the_top_edge() {
    let mut app = library_app();
    let buf = draw(&mut app, 80, 24);
    assert!(
        row_text(&buf, 0).contains("Library"),
        "{:?}",
        row_text(&buf, 0)
    );
    let text = all_text(&buf);
    assert!(!text.contains('┌'), "no box corner in the main area");
    assert!(!text.contains('┐'), "no box corner in the main area");
}

#[test]
fn the_top_edge_names_znicz_over_the_sidebar_and_the_breadcrumb_over_main() {
    let mut app = library_app();
    let buf = draw(&mut app, 80, 24);
    let znicz = column_of(&buf, 0, "znicz").expect("znicz in the top edge");
    assert!(znicz < 19, "znicz over the sidebar, at {znicz}");
    let library = column_of(&buf, 0, "Library").expect("Library in the top edge");
    assert!(library >= 20, "Library over main, at {library}");

    let mut app = library_app();
    let buf = draw(&mut app, 48, 14);
    assert!(row_text(&buf, 0).contains("Library"));
    assert!(!row_text(&buf, 0).contains("znicz"), "no sidebar, no znicz");
}

#[test]
fn the_library_shows_three_columns_at_120_wide() {
    let mut app = library_app();
    let buf = draw(&mut app, 120, 40);
    for title in ["Artists", "Albums · Miles", "Tracks · Kind of Blue"] {
        let column = column_of(&buf, 1, title)
            .unwrap_or_else(|| panic!("{title} on row 1: {:?}", row_text(&buf, 1)));
        assert!((20..80).contains(&column), "{title} in main, at {column}");
    }

    let mut app = library_app();
    let buf = draw(&mut app, 119, 40);
    for title in ["Artists", "Albums · Miles", "Tracks · Kind of Blue"] {
        let column = column_of(&buf, 1, title)
            .unwrap_or_else(|| panic!("{title} on row 1: {:?}", row_text(&buf, 1)));
        assert!((20..118).contains(&column), "{title} in main, at {column}");
    }
}

#[test]
fn every_view_draws_at_tiny_sizes() {
    let sizes = [(1, 1), (10, 3), (47, 13), (48, 14), (69, 9), (119, 2)];
    for (width, height) in sizes {
        let mut app = library_app();
        draw(&mut app, width, height);

        let mut app = library_app();
        app.view = View::Stage;
        draw(&mut app, width, height);

        let mut app = library_app();
        app.queue_open = true;
        app.view = View::Stage;
        draw(&mut app, width, height);
    }
}

#[test]
fn a_drawn_bottom_edge_hint_is_clickable_at_48x14() {
    let mut app = App::with_library(player(), None);
    draw(&mut app, 48, 14);
    let edge = Rect::new(0, 13, 48, 1);
    let text_area = views::chrome::edge_text_area(edge);
    assert!(!app.hits.footer_hints.is_empty(), "a hint is clickable");
    for hit in &app.hits.footer_hints {
        assert_eq!(hit.rect.y, 13, "{hit:?}");
        assert!(
            hit.rect.x >= text_area.x && hit.rect.right() <= text_area.right(),
            "{hit:?} inside {text_area:?}"
        );
    }
}

#[test]
fn the_top_edge_line_has_the_frame_style_over_the_sidebar_and_the_main_area() {
    let mut app = App::with_library(player(), None);
    // Focus elsewhere, so the main title is the unfocused one.
    app.focus = Focus::Queue;
    let buf = draw(&mut app, 80, 24);
    // Over the sidebar column (after its title) and over the main area's title row.
    let sidebar = buf[(9, 0)].clone();
    let main = buf[(70, 0)].clone();
    assert_eq!(sidebar.symbol(), "─");
    assert_eq!(main.symbol(), "─");
    assert_eq!(sidebar.fg, main.fg);
    assert_eq!(
        sidebar.fg,
        buf[(0, 23)].fg,
        "the frame's own edges share the style"
    );
}
