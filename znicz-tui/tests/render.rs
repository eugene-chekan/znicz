//! Rendering tests against an in-memory terminal.
//!
//! A TUI fails in two ways the type system cannot catch: it panics because a
//! width calculation went negative, or it silently draws nothing useful. These
//! tests draw real frames at awkward sizes and read the result back.

use std::path::PathBuf;
use std::time::Duration;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use znicz_core::{AudioConfig, Command, PlayerHandle, spawn_player};
use znicz_tui::app::Page;
use znicz_tui::help_state::HelpState;
use znicz_tui::keys::Context;
use znicz_tui::line_edit::LineEdit;
use znicz_tui::settings::Tab;
use znicz_tui::{App, Focus, Modal, PlaylistPrompt, RadioPrompt, StationField, views};

/// Sizes worth checking: a default terminal, a wide one, a cramped one, and a
/// window small enough that panes have to be dropped.
const SIZES: &[(u16, u16)] = &[
    (80, 24),
    (120, 40),
    (200, 60),
    (60, 18),
    (40, 12),
    (30, 8),
    (20, 5),
    (10, 3),
];

fn player() -> PlayerHandle {
    let (player, _thread) = spawn_player(AudioConfig::default());
    // The thread handle is dropped on purpose: the engine outlives the test.
    player
}

fn draw(app: &mut App, width: u16, height: u16) -> String {
    let state = app.state();
    draw_with(app, &state, width, height)
}

fn draw_with(app: &mut App, state: &znicz_core::PlayerState, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test terminal");
    terminal
        .draw(|frame| views::render(frame, app, state))
        .expect("draw");
    dump(&terminal)
}

fn playing_state() -> znicz_core::PlayerState {
    use znicz_core::{OutputInfo, PlaybackStatus, PlayerState, TrackInfo, TrackTags};

    PlayerState {
        status: PlaybackStatus::Playing,
        current_track: Some(TrackInfo {
            path: Some(PathBuf::from("/music/sour-times.flac")),
            url: None,
            icy_stream_url: None,
            title: "Sour Times".into(),
            codec: "FLAC".into(),
            sample_rate: 96_000,
            channels: 2,
            bits_per_sample: Some(24),
            bitrate_kbps: Some(2882),
            duration: Some(Duration::from_secs(251)),
            tags: TrackTags {
                title: Some("Sour Times".into()),
                artist: Some("Portishead".into()),
                album: Some("Dummy".into()),
                ..TrackTags::default()
            },
        }),
        device_name: Some("Topping E30 II".into()),
        output: Some(OutputInfo {
            sample_rate: 96_000,
            channels: 2,
            sample_format: "f32".into(),
            bit_perfect: true,
        }),
        ..PlayerState::default()
    }
}

/// The rendered screen as text, one line per terminal row.
fn dump(terminal: &Terminal<TestBackend>) -> String {
    let buffer = terminal.backend().buffer();
    let area = buffer.area();
    let mut out = String::new();
    for y in 0..area.height {
        for x in 0..area.width {
            if let Some(cell) = buffer.cell((x, y)) {
                out.push_str(cell.symbol());
            }
        }
        out.push('\n');
    }
    out
}

/// Show a Settings section the way a user does: Shift-Tab to the sidebar, `j`/`k`
/// to the section, then Tab back to the rows.
fn show_section(app: &mut App, tab: Tab) {
    let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
    app.on_key(key(KeyCode::BackTab));
    let position = |t: Tab| Tab::ALL.iter().position(|x| *x == t).unwrap();
    let (from, to) = (position(app.settings_tab), position(tab));
    for _ in from..to {
        app.on_key(key(KeyCode::Char('j')));
    }
    for _ in to..from {
        app.on_key(key(KeyCode::Char('k')));
    }
    app.on_key(key(KeyCode::Tab));
}

#[test]
fn browse_has_no_cover_even_when_show_cover_is_on() {
    let mut app = App::with_library(player(), None);
    app.tui.show_cover = true;
    draw(&mut app, 80, 24);
    assert_eq!(
        app.list_height, 19,
        "24 - top edge - bar divider - 2 transport - bottom edge"
    );
}

#[test]
fn the_cover_slot_is_fully_painted_when_nothing_is_playing() {
    use ratatui::style::Color;

    let mut app = App::with_library(player(), None);
    app.tui.show_cover = true;
    app.view = znicz_tui::View::Stage;
    let mut terminal = ratatui::Terminal::new(TestBackend::new(80, 24)).expect("test terminal");
    let state = app.state();
    terminal
        .draw(|frame| views::render(frame, &mut app, &state))
        .expect("draw");
    let buf = terminal.backend().buffer();
    // Stage's area is the body above the message row (1,1,78,21); its cover sits under the
    // `Now playing` title row, so the cover's area is the rest of it.
    let cover = znicz_tui::layout::stage_layout(
        ratatui::layout::Rect::new(1, 2, 78, 20),
        10,
        20,
        true,
        znicz_tui::CoverSize::P100,
    )
    .cover
    .expect("a cover in the Stage body");
    let mut painted = 0u16;
    for y in cover.y..cover.y + cover.height {
        for x in cover.x..cover.x + cover.width {
            let cell = buf.cell((x, y)).expect("cell");
            if cell.bg != Color::Reset || cell.symbol() != " " {
                painted += 1;
            }
        }
    }
    assert_eq!(
        painted,
        cover.width * cover.height,
        "every cover cell must be painted so a previous Kitty image cannot remain"
    );
}

#[test]
fn show_cover_false_uses_three_text_rows() {
    let mut app = App::with_library(player(), None);
    app.tui.show_cover = false;
    let screen = draw(&mut app, 90, 24);
    assert!(screen.contains("Nothing playing"), "{screen}");
    assert_eq!(app.list_height, 19);
}

#[test]
fn a_short_window_keeps_the_list_instead_of_the_cover() {
    let mut app = App::with_library(player(), None);
    app.tui.show_cover = true;
    draw(&mut app, 48, 14);
    assert_eq!(
        app.list_height, 10,
        "14 rows - top edge - bar divider - 1 transport - bottom edge"
    );
}

#[test]
fn every_view_draws_at_every_size() {
    for &(width, height) in SIZES {
        let mut app = App::with_library(player(), None);
        let screen = draw(&mut app, width, height);
        assert_eq!(
            screen.lines().count(),
            height as usize,
            "library at {width}x{height} should fill the window"
        );
    }

    for &(width, height) in SIZES {
        let mut app = App::with_library(player(), None);
        app.player
            .send_blocking(Command::QueueAdd(vec![
                znicz_core::QueueItem::file("/music/one.flac"),
                znicz_core::QueueItem::file("/music/two.flac"),
            ]))
            .expect("queue add");
        app.queue_open = true;
        app.focus = Focus::Queue;
        let screen = draw(&mut app, width, height);
        assert_eq!(
            screen.lines().count(),
            height as usize,
            "queue at {width}x{height} should fill the window"
        );
    }

    for &(width, height) in SIZES {
        let mut app = App::with_library(player(), None);
        app.page = Page::Devices;
        let screen = draw(&mut app, width, height);
        assert_eq!(
            screen.lines().count(),
            height as usize,
            "devices at {width}x{height} should fill the window"
        );
    }

    for &(width, height) in SIZES {
        let mut app = App::with_library(player(), None);
        app.page = Page::Playlists;
        let screen = draw(&mut app, width, height);
        assert_eq!(
            screen.lines().count(),
            height as usize,
            "playlists at {width}x{height} should fill the window"
        );
    }

    for &(width, height) in SIZES {
        let mut app = App::with_library(player(), None);
        app.page = Page::Radio;
        app.stations = vec![znicz_core::Station {
            name: "Example FM".into(),
            url: "https://example.com/stream".into(),
            art: None,
            cover_search: true,
        }];
        let screen = draw(&mut app, width, height);
        assert_eq!(
            screen.lines().count(),
            height as usize,
            "radio at {width}x{height} should fill the window"
        );
    }
}

#[test]
fn the_settings_page_draws_at_every_size() {
    let mut app = App::with_library(player(), None);
    app.library_status.folders = vec![PathBuf::from("/music/a")];
    app.on_key(KeyEvent::new(KeyCode::Char('7'), KeyModifiers::NONE));
    // Last row of the Display tab, so the list has to scroll to show the cursor.
    app.on_key(KeyEvent::new(KeyCode::Char('G'), KeyModifiers::NONE));

    for &(width, height) in SIZES {
        let screen = draw(&mut app, width, height);
        assert_eq!(screen.lines().count(), height as usize);
    }

    let screen = draw(&mut app, 100, 30);
    assert!(screen.contains("Settings › Display"), "{screen}");
    assert!(screen.contains("Icons"), "{screen}");
    assert!(screen.contains("Symbols used for icons"), "{screen}");

    // The General tab's only row, so it is drawn at every size too.
    show_section(&mut app, Tab::General);
    for &(width, height) in SIZES {
        let screen = draw(&mut app, width, height);
        assert_eq!(screen.lines().count(), height as usize);
    }
    let screen = draw(&mut app, 100, 30);
    assert!(screen.contains("Check for updates daily"), "{screen}");
    assert!(screen.contains("Ask GitHub once a day"), "{screen}");
}

#[test]
fn the_preview_small_window_is_a_page_frame_at_48_by_14() {
    let mut app = App::with_library(player(), None);
    app.on_key(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE));
    let screen = draw(&mut app, 48, 14);
    let top = screen.lines().next().expect("a top edge");
    assert!(top.starts_with('╭'), "{top:?}");
    assert!(top.ends_with('╮'), "{top:?}");
    assert!(
        top.contains("Playlists"),
        "the breadcrumb is in the top edge: {top:?}"
    );
    let bottom = screen.lines().last().expect("a bottom edge");
    assert!(
        bottom.starts_with('╰') && bottom.ends_with('╯'),
        "{bottom:?}"
    );
}

#[test]
fn the_slider_rows_and_their_prompt_draw_at_every_size() {
    let mut app = App::with_library(player(), None);
    app.on_key(KeyEvent::new(KeyCode::Char('7'), KeyModifiers::NONE));
    show_section(&mut app, Tab::Playback);
    // The Playback tab: fade bars, then Crossfade's bar and prompt.
    for &(width, height) in SIZES {
        let screen = draw(&mut app, width, height);
        assert_eq!(screen.lines().count(), height as usize);
    }

    app.on_key(KeyEvent::new(KeyCode::Char('G'), KeyModifiers::NONE));
    app.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    for &(width, height) in SIZES {
        let screen = draw(&mut app, width, height);
        assert_eq!(screen.lines().count(), height as usize);
    }
    let screen = draw(&mut app, 100, 30);
    assert!(screen.contains("Crossfade (0–12 s): 0█"), "{screen}");
}

#[test]
fn the_help_overlay_draws_at_every_size() {
    let mut app = App::with_library(player(), None);
    app.modal = Modal::Help;

    for &(width, height) in SIZES {
        let screen = draw(&mut app, width, height);
        assert_eq!(screen.lines().count(), height as usize);
    }

    let screen = draw(&mut app, 100, 40);
    assert!(screen.contains("Keys · Library"), "{screen}");
    assert!(screen.contains("add a music folder"), "{screen}");
    assert!(screen.contains("Queue"), "the tab row is drawn:\n{screen}");
}

#[test]
fn the_help_overlay_shows_the_close_hint_and_the_footer_the_version() {
    let mut app = App::with_library(player(), None);
    app.modal = Modal::Help;
    let screen = draw(&mut app, 120, 40);
    let version = format!("v{}", env!("CARGO_PKG_VERSION"));
    let (body, footer) = screen
        .trim_end_matches('\n')
        .rsplit_once('\n')
        .expect("a footer row");
    assert!(
        footer.contains(&version),
        "version missing from footer:\n{screen}"
    );
    assert!(
        !body.contains(&format!("znicz {}", env!("CARGO_PKG_VERSION"))),
        "help still shows the version:\n{screen}"
    );
    assert!(
        screen.contains("/ filter · Esc close"),
        "close hint missing"
    );
    assert!(!screen.contains("any key closes"), "{screen}");
}

#[test]
fn help_opened_from_the_queue_shows_the_queue_tab() {
    let mut app = App::with_library(player(), None);
    app.help = HelpState::open(Context::Queue);
    app.modal = Modal::Help;
    let screen = draw(&mut app, 100, 40);
    assert!(screen.contains("Keys · Queue"), "{screen}");
    assert!(screen.contains("remove marked rows"), "{screen}");
    assert!(
        !screen.contains("play / pause"),
        "Playback is on the Everywhere tab, not this one:\n{screen}"
    );
}

#[test]
fn a_help_filter_shows_matching_rows_from_every_tab() {
    let mut app = App::with_library(player(), None);
    app.modal = Modal::Help;
    app.help.query = LineEdit::from_text("playlist");
    let screen = draw(&mut app, 100, 40);
    let shared = screen
        .lines()
        .find(|line| line.contains("add to a playlist"))
        .unwrap_or_else(|| panic!("no shared playlist row:\n{screen}"));
    assert!(
        shared.contains("Everywhere"),
        "the row names its tab: {shared}"
    );
    let own = screen
        .lines()
        .find(|line| line.contains("open the playlist's rows"))
        .unwrap_or_else(|| panic!("no Playlists row:\n{screen}"));
    assert!(own.contains("Playlists"), "the row names its tab: {own}");
    assert!(
        screen.contains("/ playlist"),
        "the kept filter shows:\n{screen}"
    );
    assert!(!screen.contains("play / pause"), "{screen}");
}

#[test]
fn a_help_filter_with_no_match_says_so() {
    let mut app = App::with_library(player(), None);
    app.modal = Modal::Help;
    app.help.query = LineEdit::from_text("zzzz");
    let screen = draw(&mut app, 100, 40);
    assert!(screen.contains("no keys match"), "{screen}");
}

#[test]
fn the_footer_inside_help_offers_filter_and_close_only() {
    let mut app = App::with_library(player(), None);
    app.modal = Modal::Help;
    let screen = draw(&mut app, 100, 24);
    let row = screen.lines().last().expect("footer row");
    assert!(row.contains("/ filter · Esc close"), "{row}");
    assert!(!row.contains("? more"), "{row}");
}

#[test]
fn the_stage_signal_panel_shows_the_device_sample_format() {
    let mut app = App::with_library(player(), None);
    app.view = znicz_tui::View::Stage;

    let playing = draw_with(&mut app, &playing_state(), 90, 24);
    assert!(playing.contains("Signal"), "{playing}");
    assert!(
        playing.contains("f32"),
        "sample format belongs here:\n{playing}"
    );
}

#[test]
fn a_fresh_screen_is_the_library_with_no_tab_bar() {
    let mut app = App::with_library(player(), None);
    let screen = draw(&mut app, 90, 24);
    assert!(screen.contains("Library"), "{screen}");
    assert!(
        !screen.contains("1 Queue"),
        "tab bar must be gone:\n{screen}"
    );
}

#[test]
fn the_queue_drawer_covers_the_right_on_a_narrow_screen() {
    let mut app = App::with_library(player(), None);
    app.queue_open = true;
    app.focus = Focus::Queue;
    let screen = draw(&mut app, 80, 24);
    assert!(screen.contains("Queue"), "{screen}");
    assert!(
        screen.contains("Library"),
        "library stays underneath:\n{screen}"
    );
}

#[test]
fn a_narrow_screen_opens_the_queue_as_a_sheet() {
    let mut app = App::with_library(player(), None);
    app.queue_open = true;
    app.focus = Focus::Queue;
    let screen = draw(&mut app, 60, 20);
    assert!(screen.contains("Queue"), "{screen}");
}

#[test]
fn transport_sits_at_the_bottom_and_drops_the_signal_line_when_short() {
    let mut app = App::with_library(player(), None);
    // Two bar rows at 24 rows: the transport on row 21, the signal path on row 22,
    // the bottom edge on row 23.
    let tall = draw(&mut app, 90, 24);
    let lines: Vec<&str> = tall.lines().collect();
    assert!(lines[21].contains("Nothing playing"), "{tall}");
    assert!(
        lines[22].starts_with('│') && lines[22].contains('—'),
        "{tall}"
    );
    assert!(lines[23].starts_with("╰─"), "{tall}");
    // One bar row at 16 rows: the divider on row 13, the transport alone on row 14.
    let short = draw(&mut app, 90, 16);
    assert_eq!(short.lines().count(), 16);
    let lines: Vec<&str> = short.lines().collect();
    assert!(lines[13].starts_with('├'), "{short}");
    assert!(lines[14].contains("Nothing playing"), "{short}");
    assert!(
        !short.lines().any(|line| line.starts_with("│—")),
        "no signal row when short:\n{short}"
    );
}

#[test]
fn a_success_message_has_its_mark() {
    let mut app = App::with_library(player(), None);
    app.toasts.success("queue cleared");
    let screen = draw(&mut app, 90, 24);
    assert!(screen.contains("queue cleared"), "{screen}");
    assert!(
        screen.contains('●'),
        "success should carry a level mark:\n{screen}"
    );
}

#[test]
fn a_playlist_error_toast_shows_the_whole_message() {
    let mut app = App::with_library(player(), None);
    app.toasts
        .error("player error: playlist had no playable files");
    let screen = draw(&mut app, 90, 24);
    assert!(
        screen.contains("playlist had no playable files"),
        "the full reason must be visible, not cut off:\n{screen}"
    );
    assert!(
        !screen.contains("playabl…"),
        "must not ellipsize this message:\n{screen}"
    );
}

#[test]
fn a_message_sits_in_the_transport_not_over_the_list() {
    let mut app = App::with_library(player(), None);
    app.toasts.error("could not open device");
    let screen = draw(&mut app, 90, 24);
    let lines: Vec<&str> = screen.lines().collect();
    let row = lines
        .iter()
        .position(|line| line.contains("x could not open device"))
        .expect("message row");
    // The bar's second row at 24 rows: the signal path row, under the transport.
    assert_eq!(
        row, 22,
        "message must sit on the bar's second row:\n{screen}"
    );
    assert!(lines[lines.len() - 1].contains("search"), "hints remain");
}

#[test]
fn unread_alerts_show_once_the_message_expires() {
    let mut app = App::with_library(player(), None);
    app.toasts.warn("stream dropped");
    app.toasts.expire_live_for_test();
    let screen = draw(&mut app, 90, 24);
    assert!(screen.contains("▲ 1 unread · 6"), "{screen}");
}

#[test]
fn an_idle_player_says_so_rather_than_showing_blanks() {
    let mut app = App::with_library(player(), None);
    let screen = draw(&mut app, 90, 24);

    assert!(screen.contains("Nothing playing"));
    assert!(
        screen.contains("Library"),
        "the library should be the default home"
    );
    assert!(
        !screen.contains("1 Queue"),
        "the tab bar should not be shown"
    );
    assert!(
        !screen.contains("Queue is empty"),
        "the queue drawer should be closed on a fresh app"
    );
}

#[test]
fn queue_rows_show_tags_once_they_are_known() {
    let mut app = App::with_library(player(), None);
    let path = PathBuf::from("/music/kashmir.flac");

    app.meta.insert(
        path.clone(),
        znicz_tui::meta::Entry {
            title: "Kashmir".into(),
            artist: Some("Led Zeppelin".into()),
            album: Some("Physical Graffiti".into()),
            duration: Some(Duration::from_secs(508)),
        },
    );
    app.player
        .send_blocking(Command::QueueAdd(vec![znicz_core::QueueItem::file(path)]))
        .expect("queue add");
    app.queue_open = true;
    app.focus = Focus::Queue;

    let screen = draw(&mut app, 90, 24);
    assert!(
        screen.contains("Led Zeppelin — Kashmir"),
        "the queue should read as music, not as file names:\n{screen}"
    );
    assert!(screen.contains("8:28"), "track length should be shown");
}

#[test]
fn a_queue_row_without_tags_falls_back_to_the_file_name() {
    let mut app = App::with_library(player(), None);
    app.player
        .send_blocking(Command::QueueAdd(vec![znicz_core::QueueItem::file(
            "/music/04 - mystery.flac",
        )]))
        .expect("queue add");
    app.queue_open = true;
    app.focus = Focus::Queue;

    let screen = draw(&mut app, 90, 24);
    assert!(
        screen.contains("04 - mystery"),
        "a row must never be blank while tags are loading:\n{screen}"
    );
}

#[test]
fn the_library_pane_explains_how_to_fill_it() {
    let mut app = App::with_library(player(), None);

    let screen = draw(&mut app, 90, 24);
    assert!(
        screen.contains("scan"),
        "an empty library should point at the scan command:\n{screen}"
    );
}

#[test]
fn the_search_prompt_shows_what_is_being_typed() {
    let mut app = App::with_library(player(), None);
    app.library.begin_search();
    for c in "zeppelin".chars() {
        app.library.push_char(c);
    }

    let screen = draw(&mut app, 90, 24);
    assert!(screen.contains("search:"), "the prompt should be visible");
    assert!(
        screen.contains("zeppelin"),
        "typed text should be echoed:\n{screen}"
    );
}

#[test]
fn the_search_prompt_draws_the_caret_in_the_middle() {
    let mut app = App::with_library(player(), None);
    app.library.begin_search();
    for c in "zeppelin".chars() {
        app.library.push_char(c);
    }
    if let Some(edit) = app.library.prompt_mut() {
        edit.home();
        edit.right();
    }

    let screen = draw(&mut app, 90, 24);
    assert!(
        screen.contains("z█eppelin"),
        "the search caret should sit at the cursor:\n{screen}"
    );
}

#[test]
fn the_focused_view_is_the_one_shown() {
    let mut app = App::with_library(player(), None);

    app.page = Page::Devices;
    let screen = draw(&mut app, 90, 24);
    assert!(screen.contains("Devices"));

    app.page = Page::Library;
    let screen = draw(&mut app, 90, 24);
    assert!(screen.contains("Library"));

    app.page = Page::Playlists;
    app.playlists = vec!["evening".into(), "weekend-jazz".into()];
    let screen = draw(&mut app, 90, 24);
    assert!(screen.contains("Playlists"), "{screen}");
    assert!(screen.contains("evening"), "{screen}");

    app.page = Page::Radio;
    app.stations = vec![znicz_core::Station {
        name: "Example FM".into(),
        url: "https://example.com/stream".into(),
        art: None,
        cover_search: true,
    }];
    let screen = draw(&mut app, 90, 24);
    assert!(screen.contains("Radio"), "{screen}");
    assert!(screen.contains("Example FM"), "{screen}");
}

#[test]
fn the_radio_add_prompt_draws_the_caret_in_the_middle() {
    let mut app = App::with_library(player(), None);
    app.page = Page::Radio;
    let mut edit = LineEdit::from_text("Example");
    edit.home();
    edit.right();
    edit.right();
    app.radio_prompt = Some(RadioPrompt::Form {
        name: edit,
        url: LineEdit::new(),
        art: LineEdit::new(),
        field: StationField::Name,
        original: None,
    });

    let screen = draw(&mut app, 90, 24);
    assert!(
        screen.contains("Ex█ample"),
        "the caret should sit at the cursor, not only at the end:\n{screen}"
    );
    // The caret cell lies inside the form popup, which is drawn over the page.
    let popup = app.hits.overlay.expect("the form records its popup");
    let (row, line) = screen
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains("Ex█ample"))
        .expect("the caret line");
    let column = line.chars().position(|c| c == '█').expect("the caret cell") as u16;
    let row = row as u16;
    assert!(
        popup.x <= column && column < popup.right(),
        "caret column {column} lies outside the popup {popup:?}"
    );
    assert!(
        popup.y <= row && row < popup.bottom(),
        "caret row {row} lies outside the popup {popup:?}"
    );
}

#[test]
fn the_playlist_save_prompt_draws_the_caret_in_the_middle() {
    let mut app = App::with_library(player(), None);
    app.page = Page::Playlists;
    let mut edit = LineEdit::from_text("songs");
    edit.home();
    edit.right();
    app.playlist_prompt = Some(PlaylistPrompt::Save(edit));

    let screen = draw(&mut app, 90, 24);
    assert!(
        screen.contains("s█ongs"),
        "the save caret should sit at the cursor, not only at the end:\n{screen}"
    );
}

#[test]
fn a_very_long_title_is_cut_rather_than_wrapped() {
    let mut app = App::with_library(player(), None);
    let path = PathBuf::from("/music/long.flac");
    app.meta.insert(
        path.clone(),
        znicz_tui::meta::Entry {
            title: "A".repeat(400),
            artist: Some("B".repeat(400)),
            album: None,
            duration: None,
        },
    );
    app.player
        .send_blocking(Command::QueueAdd(vec![znicz_core::QueueItem::file(path)]))
        .expect("queue add");
    app.queue_open = true;
    app.focus = Focus::Queue;

    let screen = draw(&mut app, 60, 20);
    for line in screen.lines() {
        assert!(
            line.chars().count() <= 60,
            "a long title must not push past the window: {} chars",
            line.chars().count()
        );
    }
}

/// The hints in the bottom edge, without the frame's corners, dashes and the blank
/// cell beside each corner.
fn footer(screen: &str) -> &str {
    let row = screen.lines().last().expect("a footer row");
    row.trim_start_matches("╰─ ").trim_end_matches(" ─╯")
}

#[test]
fn the_footer_keeps_more_and_drops_low_priority_hints_when_narrow() {
    let mut app = App::with_library(player(), None);

    let version = format!("? more · v{}", env!("CARGO_PKG_VERSION"));
    let wide = draw(&mut app, 120, 24);
    let row = footer(&wide);
    assert!(row.starts_with("Space pause · / search"), "{row}");
    assert!(row.contains("6 messages"), "{row}");
    assert!(row.trim_end().ends_with(&version), "{row}");

    let narrow = draw(&mut app, 40, 12);
    let row = footer(&narrow);
    assert!(row.starts_with("Space pause"), "{row}");
    assert!(!row.contains("R radio"), "{row}");
    assert!(row.trim_end().ends_with(&version), "{row}");
}

#[test]
fn the_tree_footer_offers_expand_with_l_and_pause_with_space() {
    let mut app = App::with_library(player(), None);
    app.library
        .set_preferred_layout(znicz_tui::LibraryLayout::Tree);
    let screen = draw(&mut app, 100, 24);
    let row = footer(&screen);
    assert!(row.contains("l expand"), "{row}");
    assert!(row.contains("Space pause"), "{row}");
    assert!(!row.contains("o expand"), "{row}");
}

#[test]
fn the_queue_footer_lists_queue_keys() {
    let mut app = App::with_library(player(), None);
    app.queue_open = true;
    app.focus = Focus::Queue;
    let screen = draw(&mut app, 100, 24);
    let row = footer(&screen);
    assert!(row.contains("d remove"), "{row}");
    assert!(row.contains("] close"), "{row}");
    assert!(row.contains("J jump"), "{row}");
}

#[test]
fn a_typing_prompt_footer_says_save_and_cancel() {
    let mut app = App::with_library(player(), None);
    app.page = Page::Playlists;
    app.playlist_prompt = Some(PlaylistPrompt::Save(LineEdit::from_text("x")));
    let screen = draw(&mut app, 100, 24);
    let row = footer(&screen);
    assert!(row.contains("Enter save · Esc cancel"), "{row}");
}

#[test]
fn a_prompt_footer_has_no_more_hint() {
    let mut app = App::with_library(player(), None);
    app.page = Page::Playlists;
    app.playlist_prompt = Some(PlaylistPrompt::Save(LineEdit::from_text("x")));
    let screen = draw(&mut app, 100, 24);
    let row = footer(&screen);
    assert!(!row.contains("? more"), "{row}");
}

#[test]
fn the_footer_while_typing_a_help_filter_offers_keep_and_clear() {
    let mut app = App::with_library(player(), None);
    app.modal = Modal::Help;
    app.help.editing = true;
    let screen = draw(&mut app, 100, 24);
    let row = footer(&screen);
    assert!(row.contains("Enter keep · Esc clear"), "{row}");
    assert!(!row.contains("Esc close"), "{row}");
}

/// Rows from the bar's divider to the bottom of the screen.
fn below_list(screen: &str, list_height: u16) -> Vec<String> {
    screen
        .lines()
        .skip(usize::from(list_height))
        .map(str::to_string)
        .collect()
}

#[test]
fn no_modal_covers_the_transport_or_footer() {
    let modals = [Modal::Help, Modal::DefaultDevice];
    for &(width, height) in &[(80u16, 24u16), (120, 40), (60, 18), (40, 12)] {
        let mut app = App::with_library(player(), None);
        let plain = draw(&mut app, width, height);
        // Below the list and its bar divider: the transport and the bottom edge.
        let expected = below_list(&plain, app.list_height + 1);
        for modal in modals {
            app.modal = modal;
            let screen = draw(&mut app, width, height);
            let rows = below_list(&screen, app.list_height + 1);
            // The footer row legitimately changes hints per modal; compare the
            // transport rows only.
            let transport = rows.len() - 1;
            assert_eq!(
                rows[..transport],
                expected[..transport],
                "{modal:?} at {width}x{height} covered the transport:\n{screen}"
            );
        }
        for page in [Page::Playlists, Page::Radio, Page::Devices, Page::Messages] {
            app.page = page;
            let screen = draw(&mut app, width, height);
            let rows = below_list(&screen, app.list_height + 1);
            let transport = rows.len() - 1;
            assert_eq!(
                rows[..transport],
                expected[..transport],
                "{page:?} at {width}x{height} covered the transport:\n{screen}"
            );
        }
    }
}

#[test]
fn the_messages_list_shows_history_newest_first() {
    let mut app = App::with_library(player(), None);
    app.toasts.info("added 4 tracks");
    app.toasts.error("device refused 96 kHz");
    app.page = Page::Messages;
    let screen = draw(&mut app, 100, 30);
    assert!(screen.contains("Messages"), "{screen}");
    let error = screen.find("device refused 96 kHz").expect("error row");
    let info = screen.find("added 4 tracks").expect("info row");
    assert!(error < info, "newest first:\n{screen}");
    assert!(screen.contains(" 0s"), "age column:\n{screen}");
}

#[test]
fn an_empty_messages_list_says_so() {
    let mut app = App::with_library(player(), None);
    app.page = Page::Messages;
    let screen = draw(&mut app, 100, 30);
    assert!(screen.contains("No messages yet"), "{screen}");
}

#[test]
fn the_footer_counts_unread_alerts() {
    let mut app = App::with_library(player(), None);
    app.toasts.warn("stream dropped");
    app.toasts.error("device refused");
    // The bottom edge's blank cell beside the hints takes two columns (one on each
    // side), so the footer needs two more than before to keep this hint.
    let screen = draw(&mut app, 122, 24);
    let row = screen.lines().last().unwrap();
    assert!(row.contains("6 messages (2)"), "{row}");
}

#[test]
fn the_help_border_says_keep_and_clear_while_filtering() {
    let mut app = App::with_library(player(), None);
    app.modal = Modal::Help;
    app.help.editing = true;
    let screen = draw(&mut app, 100, 40);
    let border = screen
        .lines()
        .find(|line| line.contains("Enter keep"))
        .expect("help bottom border");
    assert!(border.contains("Enter keep · Esc clear"), "{border}");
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

fn buffer(app: &mut App, width: u16, height: u16) -> ratatui::buffer::Buffer {
    let state = app.state();
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("terminal");
    terminal
        .draw(|frame| views::render(frame, app, &state))
        .expect("draw");
    terminal.backend().buffer().clone()
}

#[test]
fn the_focused_selection_is_accent_and_others_stay_grey() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::style::Color;

    let mut app = library_app();
    // First artist row: inside the Artists column, under its header row (row 1).
    let artists = buffer(&mut app, 120, 30);
    assert_eq!(artists[(22, 2)].bg, Color::Cyan, "focused column");

    app.on_key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE));
    let albums = buffer(&mut app, 120, 30);
    assert_eq!(
        albums[(22, 2)].bg,
        Color::DarkGray,
        "artist stays visible, grey"
    );
}

#[test]
fn the_library_behind_help_keeps_a_grey_selection() {
    use ratatui::style::Color;

    let mut app = library_app();
    app.modal = Modal::Help;
    // Help is at most 64 wide and centred, so column 2 of the first row is clear of it.
    let screen = buffer(&mut app, 140, 30);
    assert_eq!(screen[(22, 2)].bg, Color::DarkGray, "behind a modal: grey");
}

#[test]
fn column_titles_name_their_parent() {
    let mut app = library_app();
    let screen = draw(&mut app, 120, 30);
    assert!(screen.contains("Albums · Miles"), "{screen}");
    assert!(screen.contains("Tracks · Kind of Blue"), "{screen}");
}

#[test]
fn the_tree_title_follows_the_cursor() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let mut app = library_app();
    app.tui.library_layout = znicz_tui::LibraryLayout::Tree;
    app.on_key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE)); // expand Miles
    app.on_key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE)); // album row
    let screen = draw(&mut app, 120, 30);
    assert!(
        screen.contains("Library › Miles › Kind of Blue"),
        "{screen}"
    );
}

#[test]
fn paging_titles_show_the_path() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let mut app = library_app();
    draw(&mut app, 50, 30); // narrow: single-column paging
    app.on_key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE));
    let screen = draw(&mut app, 50, 30);
    assert!(screen.contains("Library › Miles"), "{screen}");
}

#[test]
fn the_library_marks_the_playing_track_album_and_artist() {
    let mut app = library_app();
    // Wide enough for the artist's name, its mark and its track count in one row.
    let screen = draw_with(&mut app, &playing_state(), 200, 30);
    assert!(screen.contains("Portishead ♪"), "{screen}");
    // Select Portishead so its albums and tracks show.
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    app.on_key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
    let screen = draw_with(&mut app, &playing_state(), 200, 30);
    assert!(screen.contains("Dummy ♪"), "{screen}");
    // Under Portishead the track drops the repeated artist; the marker stays on its row.
    assert!(
        screen
            .lines()
            .any(|l| l.contains("Sour Times") && l.contains('▶') && !l.contains("— Portishead")),
        "{screen}"
    );
    assert!(!screen.contains("Miles ♪"), "{screen}");
}
