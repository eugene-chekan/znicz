//! The one rounded frame: its border, the title in the top edge, the hints in
//! the bottom edge, and the borderless library in the main area.

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use znicz_core::{AudioConfig, PlayerHandle, spawn_player};
use znicz_tui::app::View;
use znicz_tui::{App, Focus, Modal, views};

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
    // The wide shape at one to three rows is the case that once panicked: its
    // dividers and title rows sit below a zero-height body.
    let sizes = [
        (1, 1),
        (10, 3),
        (47, 13),
        (48, 14),
        (69, 9),
        (119, 2),
        (120, 1),
        (120, 2),
        (120, 3),
        (121, 1),
        (160, 1),
    ];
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

        // The wide panel's own queue, with a playing track and a message.
        let mut app = library_app();
        app.queue_open = true;
        app.focus = Focus::Queue;
        let state = queued_and_playing(&mut app, &["q1", "q2"], "So What");
        app.toasts.info("hello");
        draw_state(&mut app, &state, width, height);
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

/// Draws `app` with `state` (the engine's state, with a playing track set on it).
fn draw_state(app: &mut App, state: &znicz_core::PlayerState, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test terminal");
    terminal
        .draw(|frame| views::render(frame, app, state))
        .expect("draw");
    terminal.backend().buffer().clone()
}

fn press(app: &mut App, code: crossterm::event::KeyCode) {
    app.on_key(crossterm::event::KeyEvent::new(
        code,
        crossterm::event::KeyModifiers::NONE,
    ));
}

/// Queues `names` as files, then returns the engine's state with `title` playing.
fn queued_and_playing(app: &mut App, names: &[&str], title: &str) -> znicz_core::PlayerState {
    use znicz_core::{Command, PlaybackStatus, QueueItem, TrackInfo};
    let items: Vec<QueueItem> = names
        .iter()
        .map(|name| QueueItem::file(format!("/music/{name}.flac")))
        .collect();
    app.player
        .send_blocking(Command::QueueAdd(items))
        .expect("queue add");
    let mut state = app.state();
    state.status = PlaybackStatus::Playing;
    state.current_track = Some(TrackInfo {
        path: Some(std::path::PathBuf::from("/music/so-what.flac")),
        url: None,
        icy_stream_url: None,
        title: title.into(),
        codec: "FLAC".into(),
        sample_rate: 44_100,
        channels: 2,
        bits_per_sample: Some(16),
        bitrate_kbps: None,
        duration: Some(std::time::Duration::from_secs(561)),
        tags: Default::default(),
    });
    state
}

#[test]
fn the_wide_panel_shows_the_now_playing_text_and_the_whole_queue() {
    let mut app = library_app();
    let state = queued_and_playing(&mut app, &["q1", "q2", "q3", "q4"], "So What");
    let buf = draw_state(&mut app, &state, 120, 40);
    // Under the cover (19 rows) and the five text rows, the queue divider comes next.
    let top = 1 + panel_cover_rows_at_120x40();
    let title = column_of(&buf, top, "So What").expect("the title under the cover");
    assert!(title >= 81, "the title sits in the panel, at {title}");
    let divider = column_of(&buf, top + 5, "Queue · 4").expect("the queue divider");
    assert!(divider >= 81, "the divider sits in the panel, at {divider}");
    for (row, name) in (top + 6..).zip(["q1", "q2", "q3", "q4"]) {
        assert!(
            column_of(&buf, row, name).is_some_and(|x| x >= 81),
            "{name} in the panel's queue on row {row}: {:?}",
            row_text(&buf, row)
        );
    }
}

#[test]
fn bracket_moves_focus_between_the_library_and_the_panel_queue_in_wide() {
    let mut app = library_app();
    draw(&mut app, 120, 40);
    press(&mut app, crossterm::event::KeyCode::Char(']'));
    assert_eq!(app.focus, Focus::Queue);
    assert!(app.queue_open);
    let buf = draw(&mut app, 120, 40);
    assert!(
        column_of(&buf, 1, "Artists").is_some_and(|x| (20..80).contains(&x)),
        "the library keeps its columns under the panel: {:?}",
        row_text(&buf, 1)
    );

    press(&mut app, crossterm::event::KeyCode::Char(']'));
    assert_eq!(app.focus, Focus::Library);
    assert!(!app.queue_open);
}

#[test]
fn bracket_opens_the_drawer_in_narrow() {
    let mut app = library_app();
    press(&mut app, crossterm::event::KeyCode::Char(']'));
    assert!(app.queue_open);
    let buf = draw(&mut app, 80, 24);
    assert!(
        all_text(&buf).contains("tracks"),
        "the drawer's summary is drawn over main"
    );
}

#[test]
fn resize_wide_to_narrow_with_queue_focus_opens_the_drawer() {
    let mut app = library_app();
    draw(&mut app, 120, 40);
    press(&mut app, crossterm::event::KeyCode::Char(']'));
    draw(&mut app, 80, 24);
    assert!(app.queue_open);
    assert_eq!(app.focus, Focus::Queue);
}

#[test]
fn resize_narrow_to_wide_keeps_queue_focus() {
    let mut app = library_app();
    press(&mut app, crossterm::event::KeyCode::Char(']'));
    draw(&mut app, 80, 24);
    let buf = draw(&mut app, 120, 40);
    assert_eq!(app.focus, Focus::Queue);
    assert!(app.queue_open);
    assert!(
        column_of(&buf, 1, "Artists").is_some_and(|x| (20..80).contains(&x)),
        "no drawer over the library at 120 columns"
    );
}

#[test]
fn a_long_title_in_the_panel_is_cut_at_the_panel_edge() {
    let mut app = library_app();
    let title = "x".repeat(200);
    let state = queued_and_playing(&mut app, &["q1"], &title);
    let buf = draw_state(&mut app, &state, 120, 40);
    // The title is the first text row, under the cover.
    let title_row = 1 + panel_cover_rows_at_120x40();
    assert_eq!(
        buf[(119, title_row)].symbol(),
        "│",
        "the frame's right border"
    );
    assert_eq!(
        buf[(118, title_row)].symbol(),
        "…",
        "the cut title ends in the panel's last column"
    );
}

#[test]
fn tab_away_from_the_panel_queue_in_wide_goes_to_the_sidebar() {
    let mut app = library_app();
    draw(&mut app, 120, 40);
    press(&mut app, crossterm::event::KeyCode::Char(']'));
    press(&mut app, crossterm::event::KeyCode::Tab);
    let buf = draw(&mut app, 120, 40);
    assert_eq!(app.focus, Focus::Sidebar);
    assert!(!app.queue_open);
    assert!(
        column_of(&buf, 1, "Artists").is_some_and(|x| (20..80).contains(&x)),
        "the library kept its three columns"
    );
}

#[test]
fn tab_in_wide_moves_focus_to_the_panel_queue() {
    let mut app = library_app();
    app.tui.library_layout = znicz_tui::LibraryLayout::Tree;
    draw(&mut app, 120, 40);
    press(&mut app, crossterm::event::KeyCode::Tab);
    draw(&mut app, 120, 40);
    assert_eq!(
        app.focus,
        Focus::Queue,
        "Tab from main reaches the panel's queue"
    );
    assert!(app.queue_open);

    press(&mut app, crossterm::event::KeyCode::Tab);
    draw(&mut app, 120, 40);
    assert_eq!(app.focus, Focus::Sidebar);
    assert!(
        !app.queue_open,
        "leaving the panel's queue closes it in wide"
    );

    press(&mut app, crossterm::event::KeyCode::Tab);
    draw(&mut app, 120, 40);
    assert_eq!(app.focus, Focus::Library);
    assert!(!app.queue_open);
}

#[test]
fn the_latest_message_is_right_aligned_on_the_last_panel_queue_row() {
    let mut app = library_app();
    let state = queued_and_playing(&mut app, &["q1", "q2"], "So What");
    app.toasts.info("hello");
    let buf = draw_state(&mut app, &state, 120, 40);
    // The last body row of the frame is 38: the bottom edge is row 39.
    let row = row_text(&buf, 38);
    let start = column_of(&buf, 38, "hello").expect("the message on the last queue row");
    let end = start + "hello".chars().count() as u16 - 1;
    assert_eq!(
        end, 118,
        "the text ends at the panel's last column: {row:?}"
    );
    assert!(start >= 81, "the message stays inside the panel");
    assert_eq!(
        buf[(119, 38)].symbol(),
        "│",
        "the frame border is untouched"
    );
}

#[test]
fn the_narrow_bar_has_two_rows_title_and_signal_path_above_the_bottom_edge() {
    let mut app = library_app();
    let state = queued_and_playing(&mut app, &["q1", "q2"], "So What");
    app.toasts.info("hello");
    let buf = draw_state(&mut app, &state, 80, 24);
    // The bar is rows 21 and 22; the bottom edge is row 23.
    assert!(
        row_text(&buf, 21).contains("So What"),
        "{}",
        row_text(&buf, 21)
    );
    assert!(
        row_text(&buf, 21).contains("100%"),
        "{}",
        row_text(&buf, 21)
    );
    let row = row_text(&buf, 22);
    let start = column_of(&buf, 22, "hello").expect("the message on the signal row");
    assert_eq!(
        start + 4,
        77,
        "the message ends one cell inside the bar: {row:?}"
    );
}

#[test]
fn the_narrow_bar_is_one_row_below_compact_height() {
    let mut app = library_app();
    let state = queued_and_playing(&mut app, &["q1", "q2"], "So What");
    let buf = draw_state(&mut app, &state, 48, 14);
    // The bar is row 12 alone; the bottom edge is row 13.
    let row = row_text(&buf, 12);
    assert!(row.contains("So What"), "{row:?}");
    assert!(row.contains("9:21"), "{row:?}");
    assert!(!all_text(&buf).contains("bit perfect"), "no signal row");
}

#[test]
fn there_is_no_bar_in_the_wide_shape() {
    let mut app = library_app();
    let state = queued_and_playing(&mut app, &["q1", "q2"], "So What");
    let buf = draw_state(&mut app, &state, 120, 40);
    for y in 37..=38 {
        for x in 1..=78 {
            assert_ne!(buf[(x, y)].symbol(), "━", "seek glyph at ({x}, {y})");
        }
    }
}

#[test]
fn the_bottom_edge_has_a_blank_cell_beside_the_hints_and_the_right_end() {
    let mut app = library_app();
    let buf = draw(&mut app, 80, 24);
    let edge = 23;
    assert_eq!(buf[(0, edge)].symbol(), "╰");
    assert_eq!(buf[(2, edge)].symbol(), " ", "one blank after ╰─");
    assert_eq!(buf[(3, edge)].symbol(), "S", "the first hint starts there");
    assert_eq!(buf[(77, edge)].symbol(), " ", "one blank before ─╯");
    assert_eq!(buf[(78, edge)].symbol(), "─");
    assert_eq!(buf[(79, edge)].symbol(), "╯");
}

#[test]
fn the_sidebar_leaves_a_blank_cell_after_the_border_and_before_the_divider() {
    let mut app = library_app();
    let buf = draw(&mut app, 80, 24);
    // The Library row: its label starts one cell after the frame's border, its
    // count ends one cell before the sidebar's divider at column 19.
    let row = (1..10)
        .find(|&y| column_of(&buf, y, "Library") == Some(2))
        .expect("the Library row");
    assert_eq!(buf[(18, row)].symbol(), " ", "{:?}", row_text(&buf, row));
    assert_eq!(buf[(17, row)].symbol(), "3", "{:?}", row_text(&buf, row));
    assert_eq!(buf[(19, row)].symbol(), "│", "{:?}", row_text(&buf, row));
}

#[test]
fn the_wide_panel_is_named_in_the_top_edge_over_its_column() {
    let mut app = library_app();
    let buf = draw(&mut app, 120, 40);
    let title = column_of(&buf, 0, "Now playing").expect("Now playing in the top edge");
    assert!(title >= 81, "over the panel's column, at {title}");
    assert_eq!(
        buf[(80, 0)].symbol(),
        "┬",
        "the panel's divider joins the edge"
    );
    assert_eq!(buf[(119, 0)].symbol(), "╮");
}

#[test]
fn the_panel_queue_divider_row_joins_the_panel_divider_and_the_frame_border() {
    let mut app = library_app();
    let state = queued_and_playing(&mut app, &["q1", "q2", "q3", "q4"], "So What");
    let buf = draw_state(&mut app, &state, 120, 40);
    let row = (0..40)
        .find(|&y| column_of(&buf, y, "Queue · 4").is_some_and(|x| x >= 81))
        .expect("the queue divider row");
    assert_eq!(buf[(80, row)].symbol(), "├", "{:?}", row_text(&buf, row));
    assert_eq!(buf[(119, row)].symbol(), "┤", "{:?}", row_text(&buf, row));
    assert_eq!(buf[(81, row)].symbol(), "─", "one dash, then the title");
}

#[test]
fn the_panel_text_keeps_a_blank_cell_after_its_divider() {
    let mut app = library_app();
    let state = queued_and_playing(&mut app, &["q1", "q2"], "So What");
    let buf = draw_state(&mut app, &state, 120, 40);
    let row = (0..40)
        .find(|&y| column_of(&buf, y, "So What").is_some_and(|x| x >= 81))
        .expect("the panel's title row");
    assert_eq!(buf[(80, row)].symbol(), "│", "the divider");
    assert_eq!(buf[(81, row)].symbol(), " ", "{:?}", row_text(&buf, row));
    // The playing marker takes the column after the blank, and the title follows it.
    assert_eq!(buf[(82, row)].symbol(), "▶", "{:?}", row_text(&buf, row));
    assert_eq!(column_of(&buf, row, "So What"), Some(84));
}

#[test]
fn stage_names_itself_in_the_top_edge_and_its_body_starts_below_it() {
    let mut app = library_app();
    app.view = View::Stage;
    let buf = draw(&mut app, 120, 40);
    assert!(
        row_text(&buf, 0).starts_with("╭─ Now playing ─"),
        "{:?}",
        row_text(&buf, 0)
    );
    assert_eq!(buf[(0, 1)].symbol(), "│", "the body starts under the edge");
}

#[test]
fn stage_with_the_queue_titles_the_column_in_the_top_edge_after_a_junction() {
    let mut app = library_app();
    app.view = View::Stage;
    app.queue_open = true;
    app.focus = Focus::Queue;
    let state = queued_and_playing(&mut app, &["q1", "q2", "q3", "q4"], "So What");
    let buf = draw_state(&mut app, &state, 120, 40);
    assert_eq!(buf[(80, 0)].symbol(), "┬", "the junction in the top edge");
    let queue = column_of(&buf, 0, "Queue · 4").expect("the queue title in the top edge");
    assert!(queue >= 81, "over the column, at {queue}");
    assert!(
        column_of(&buf, 1, "q1").is_some_and(|x| x >= 82),
        "the queue rows start under the edge: {:?}",
        row_text(&buf, 1)
    );
    assert!(
        !all_text(&buf).contains("─ Queue · 4 ─") || row_text(&buf, 0).contains("Queue · 4"),
        "one title, in the edge"
    );
}

/// The panel's signal row: the row under the now-playing text that shows the file's format.
fn panel_signal_row(buf: &Buffer) -> String {
    (0..buf.area.height)
        .find(|&y| column_of(buf, y, "FLAC").is_some_and(|x| x >= 81))
        .map(|y| {
            (81..119)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect()
        })
        .expect("the panel's signal row shows the format")
}

/// `state` with an open output at 96 kHz, bit perfect or resampled.
fn with_output(state: &mut znicz_core::PlayerState, bit_perfect: bool) {
    state.output = Some(znicz_core::OutputInfo {
        sample_rate: 96_000,
        channels: 2,
        sample_format: "S24".into(),
        bit_perfect,
    });
}

#[test]
fn the_wide_panel_signal_row_keeps_the_bit_perfect_badge() {
    let mut app = library_app();
    let mut state = queued_and_playing(&mut app, &["q1", "q2"], "So What");
    state.current_track.as_mut().unwrap().sample_rate = 96_000;
    with_output(&mut state, true);
    let buf = draw_state(&mut app, &state, 120, 40);
    let row = panel_signal_row(&buf);
    assert!(
        row.contains("bit perfect"),
        "the badge is in the panel: {row:?}"
    );
}

#[test]
fn the_wide_panel_signal_row_keeps_the_resampled_badge() {
    let mut app = library_app();
    let mut state = queued_and_playing(&mut app, &["q1", "q2"], "So What");
    state.current_track.as_mut().unwrap().sample_rate = 96_000;
    with_output(&mut state, false);
    let buf = draw_state(&mut app, &state, 120, 40);
    let row = panel_signal_row(&buf);
    assert!(
        row.contains("resampled"),
        "the badge is in the panel: {row:?}"
    );
}

/// The wide panel's cover rows: the cover is square at the panel's text width (37 columns),
/// 10x20 cells, so 18 rows of 20 px are 36 cells of 10 px wide.
fn panel_cover_rows_at_120x40() -> u16 {
    znicz_tui::layout::panel_cover_rows(37, 38, 10, 20)
}

/// Whether a cell has anything drawn in it: a symbol other than blank, or a background.
fn painted(buf: &Buffer, x: u16, y: u16) -> bool {
    let cell = &buf[(x, y)];
    cell.symbol() != " " || cell.bg != ratatui::style::Color::Reset
}

#[test]
fn the_wide_browse_panel_draws_the_cover_when_show_cover_is_on() {
    let mut app = library_app();
    app.tui.show_cover = true;
    let state = queued_and_playing(&mut app, &["q1", "q2"], "So What");
    let buf = draw_state(&mut app, &state, 120, 40);
    let rows = panel_cover_rows_at_120x40();
    assert_eq!(rows, 18, "the square at the 37 text columns");
    // The cover fills the panel's top rows, so the text starts below it.
    let title_row = 1 + rows;
    assert!(
        column_of(&buf, title_row, "So What").is_some_and(|x| x >= 81),
        "the title moves below the cover to row {title_row}: {:?}",
        row_text(&buf, title_row)
    );
    let painted_cover = (1..title_row)
        .flat_map(|y| (81..119).map(move |x| (x, y)))
        .filter(|&(x, y)| painted(&buf, x, y))
        .count();
    // Two cells wide per row at 10x20 cells: 36 columns of the 37-column text width.
    assert_eq!(
        painted_cover,
        (rows as usize) * 36,
        "every cell of the square cover is painted"
    );
}

#[test]
fn show_cover_off_keeps_the_panel_text_only() {
    let mut app = library_app();
    app.tui.show_cover = false;
    let state = queued_and_playing(&mut app, &["q1", "q2"], "So What");
    let buf = draw_state(&mut app, &state, 120, 40);
    assert!(
        column_of(&buf, 1, "So What").is_some_and(|x| x >= 81),
        "the title stays on the panel's first row: {:?}",
        row_text(&buf, 1)
    );
    assert!(
        column_of(&buf, 6, "Queue · 2").is_some_and(|x| x >= 81),
        "the queue divider stays on row 6: {:?}",
        row_text(&buf, 6)
    );
}

#[test]
fn the_narrow_browse_has_no_cover() {
    let mut app = library_app();
    app.tui.show_cover = true;
    let state = queued_and_playing(&mut app, &["q1", "q2"], "So What");
    let with_cover_on = draw_state(&mut app, &state, 80, 24);

    let mut app = library_app();
    app.tui.show_cover = false;
    let state = queued_and_playing(&mut app, &["q1", "q2"], "So What");
    let with_cover_off = draw_state(&mut app, &state, 80, 24);

    assert_eq!(
        all_text(&with_cover_on),
        all_text(&with_cover_off),
        "80 columns has no panel, so show_cover changes nothing"
    );
}

/// The row `y` of a popup's box as text, cut to the popup's columns.
fn popup_row(buf: &Buffer, popup: ratatui::layout::Rect, y: u16) -> String {
    (popup.x..popup.right())
        .map(|x| buf[(x, y)].symbol().to_string())
        .collect()
}

#[test]
fn every_popup_draws_inside_the_main_area_with_its_title_in_the_top_edge() {
    let modals = [
        (Modal::Help, "Keys"),
        (Modal::DefaultDevice, "Default output device"),
        (Modal::Update, "Update"),
        (Modal::SpotifyDevices, "Spotify Connect"),
    ];
    for (modal, title) in modals {
        let mut app = library_app();
        app.modal = modal;
        let buf = draw(&mut app, 120, 40);
        let popup = app.hits.overlay.expect("the popup records its box");
        let main = znicz_tui::layout::frame_layout(
            ratatui::layout::Rect::new(0, 0, 120, 40),
            znicz_tui::layout::FrameInput {
                stage: false,
                queue_open: app.queue_open,
                cover_rows: 0,
            },
        )
        .main;
        assert!(
            popup.x >= main.x && popup.right() <= main.right(),
            "{modal:?}: {popup:?} is outside the main area {main:?}"
        );
        assert!(
            popup.y >= main.y && popup.bottom() <= main.bottom(),
            "{modal:?}: {popup:?} is outside the main area {main:?}"
        );
        assert!(
            popup_row(&buf, popup, popup.y).contains(title),
            "{modal:?}: the top edge names the popup: {:?}",
            popup_row(&buf, popup, popup.y)
        );
    }
}

#[test]
fn the_popup_bottom_edge_shows_its_hints() {
    let mut app = library_app();
    app.modal = Modal::Help;
    let buf = draw(&mut app, 80, 24);
    let popup = app.hits.overlay.expect("the help box");
    let edge = popup_row(&buf, popup, popup.bottom() - 1);
    assert!(edge.contains("Esc close"), "{edge:?}");
}

#[test]
fn a_popup_names_itself_and_sets_its_hints_off_like_the_frame_does() {
    let mut app = library_app();
    app.modal = Modal::DefaultDevice;
    let buf = draw(&mut app, 120, 40);
    let popup = app.hits.overlay.expect("the default output box");
    let top = popup_row(&buf, popup, popup.y);
    assert!(
        top.starts_with("╭─ Default output device ─"),
        "the frame's `╭─ znicz ─` look: {top:?}"
    );
    let edge = popup_row(&buf, popup, popup.bottom() - 1);
    assert!(edge.starts_with("╰─ "), "a blank after ╰─: {edge:?}");
    assert!(edge.ends_with(" ─╯"), "a blank before ─╯: {edge:?}");
}

#[test]
fn a_lone_version_in_the_frame_edge_keeps_a_gap_from_the_hints_while_a_popup_is_open() {
    let mut app = library_app();
    app.modal = Modal::Help;
    let buf = draw(&mut app, 80, 24);
    let bottom = row_text(&buf, 23);
    assert!(bottom.contains("Esc close"), "{bottom:?}");
    assert!(
        !bottom.contains("close─"),
        "a blank after the hints: {bottom:?}"
    );
    let v = env!("CARGO_PKG_VERSION");
    assert!(
        !bottom.contains(&format!("─v{v}")),
        "a gap before the version: {bottom:?}"
    );
    assert!(bottom.ends_with(&format!("v{v} ─╯")), "{bottom:?}");
}

#[test]
fn the_popup_box_is_rounded_and_has_the_x_close_in_its_top_edge() {
    let mut app = library_app();
    app.modal = Modal::DefaultDevice;
    let buf = draw(&mut app, 80, 24);
    let popup = app.hits.overlay.expect("the default output box");
    assert_eq!(buf[(popup.x, popup.y)].symbol(), "╭");
    assert_eq!(buf[(popup.right() - 1, popup.y)].symbol(), "╮");
    let close = app.hits.close.expect("a close hit");
    assert_eq!((close.x, close.y), (popup.right() - 2, popup.y));
    assert_eq!(buf[(close.x, close.y)].symbol(), "X");
}

#[test]
fn the_panel_cover_stays_drawn_beside_a_page() {
    let mut app = library_app();
    app.tui.show_cover = true;
    let state = queued_and_playing(&mut app, &["q1", "q2"], "So What");
    let rows = panel_cover_rows_at_120x40();
    let painted_cover = |buf: &Buffer| {
        (1..1 + rows)
            .flat_map(|y| (81..119).map(move |x| (x, y)))
            .filter(|&(x, y)| painted(buf, x, y))
            .count()
    };
    let full = (rows as usize) * 36;
    let buf = draw_state(&mut app, &state, 120, 40);
    assert_eq!(
        painted_cover(&buf),
        full,
        "the cover is drawn before a page"
    );
    press(&mut app, crossterm::event::KeyCode::Char('R'));
    let buf = draw_state(&mut app, &state, 120, 40);
    assert_eq!(app.page, znicz_tui::app::Page::Radio);
    assert_eq!(
        painted_cover(&buf),
        full,
        "a page open over the wide panel leaves the whole cover drawn"
    );
    press(&mut app, crossterm::event::KeyCode::Esc);
    let buf = draw_state(&mut app, &state, 120, 40);
    assert_eq!(app.page, znicz_tui::app::Page::Library);
    assert_eq!(
        painted_cover(&buf),
        full,
        "closing the page repaints the cover"
    );
}
