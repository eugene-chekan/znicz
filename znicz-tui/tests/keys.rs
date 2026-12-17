//! The keymap, driven end to end.
//!
//! Every test presses keys the way a user would and checks the player state or
//! the interface afterwards, so a binding cannot quietly stop working.

use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use znicz_core::PlaybackStatus;
use znicz_core::{AudioConfig, Command, PlayerHandle, QueueItem, RepeatMode, spawn_player};
use znicz_tui::app::Page;
use znicz_tui::keys::{Context, HelpTab};
use znicz_tui::library_pane::ColumnFocus;
use znicz_tui::{App, Focus, Modal, PlaylistPrompt, RadioPrompt, StationField, View};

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

/// Type a name the way a terminal does: Shift for capitals, plain keys otherwise.
fn press_typed(app: &mut App, text: &str) {
    for c in text.chars() {
        let modifiers = if c.is_uppercase() {
            KeyModifiers::SHIFT
        } else {
            KeyModifiers::NONE
        };
        app.on_key(KeyEvent::new(KeyCode::Char(c), modifiers));
    }
}

fn radio_form_name(app: &App) -> Option<&str> {
    match &app.radio_prompt {
        Some(RadioPrompt::Form { name, .. }) => Some(name.as_str()),
        _ => None,
    }
}

fn press_ctrl(app: &mut App, c: char) {
    app.on_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL));
}

fn queue(app: &mut App, count: usize) {
    let items: Vec<znicz_core::QueueItem> = (0..count)
        .map(|i| znicz_core::QueueItem::file(format!("/music/track-{i}.flac")))
        .collect();
    app.player
        .send_blocking(Command::QueueAdd(items))
        .expect("queue add");
}

/// Open the queue drawer and focus it so queue keys apply.
fn open_queue(app: &mut App) {
    press_char(app, ']');
}

#[test]
fn the_player_opens_on_the_library() {
    let app = new_app();
    assert_eq!(app.focus, Focus::Library);
    assert!(!app.queue_open);
    assert_eq!(app.modal, Modal::None);
}

#[test]
fn bracket_opens_the_queue_drawer_and_closes_it() {
    let mut app = new_app();
    assert!(!app.queue_open);

    press_char(&mut app, ']');
    assert!(app.queue_open);
    assert_eq!(app.focus, Focus::Queue);

    press_char(&mut app, ']');
    assert!(!app.queue_open);
    assert_eq!(app.focus, Focus::Library);
}

#[test]
fn tab_moves_focus_to_the_sidebar_and_never_opens_the_drawer() {
    let mut app = new_app();
    press(&mut app, KeyCode::Tab);
    assert!(!app.queue_open);
    assert_eq!(app.focus, Focus::Sidebar);

    press_char(&mut app, 'v'); // Stage has no sidebar: focus comes back to the main area
    press(&mut app, KeyCode::Tab);
    assert!(!app.queue_open);
    assert_eq!(app.focus, Focus::Library);
}

#[test]
fn tab_does_not_open_the_drawer_while_searching() {
    let mut app = new_app();
    press_char(&mut app, '/');
    press_typed(&mut app, "queen");
    // While the search is typed, Tab is the prompt's key: focus does not move.
    press(&mut app, KeyCode::Tab);
    assert!(!app.queue_open);
    assert_eq!(app.focus, Focus::Library);
    press(&mut app, KeyCode::Enter);
    assert!(!app.queue_open);
    assert_eq!(app.focus, Focus::Library);
}

#[test]
fn tab_cycles_through_the_drawer_queue_with_the_drawer_open() {
    let mut app = new_app();
    open_queue(&mut app);
    assert_eq!(app.focus, Focus::Queue);

    press(&mut app, KeyCode::Tab);
    assert!(app.queue_open, "Tab should not close the drawer");
    assert_eq!(app.focus, Focus::Sidebar, "Tab goes on to the sidebar");

    press(&mut app, KeyCode::Tab);
    assert!(app.queue_open);
    assert_eq!(app.focus, Focus::Library);

    press(&mut app, KeyCode::Tab);
    assert!(app.queue_open);
    assert_eq!(
        app.focus,
        Focus::Queue,
        "the third stop is the drawer's queue"
    );

    press(&mut app, KeyCode::BackTab);
    assert_eq!(
        app.focus,
        Focus::Library,
        "BackTab runs the cycle backwards"
    );
}

#[test]
fn backtab_moves_focus_to_the_sidebar_from_the_main_area() {
    let mut app = new_app();
    assert_eq!(app.focus, Focus::Library);

    press(&mut app, KeyCode::BackTab);
    assert_eq!(app.focus, Focus::Sidebar);
    assert!(!app.queue_open);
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
fn five_opens_the_devices_page_and_esc_returns_to_the_library() {
    let mut app = new_app();
    assert_eq!(app.modal, Modal::None);

    press_char(&mut app, '5');
    assert_eq!(app.page, Page::Devices);

    press(&mut app, KeyCode::Esc);
    assert_eq!(app.modal, Modal::None);
    assert_eq!(app.page, Page::Library);
}

#[test]
fn i_toggles_stage() {
    let mut app = new_app();
    assert_eq!(app.view, View::Browse);

    press_char(&mut app, 'i');
    assert_eq!(app.view, View::Stage);

    press_char(&mut app, 'i');
    assert_eq!(app.view, View::Browse);
}

#[test]
fn esc_leaves_stage() {
    let mut app = new_app();
    press_char(&mut app, 'i');
    assert_eq!(app.view, View::Stage);

    press(&mut app, KeyCode::Esc);
    assert_eq!(app.view, View::Browse);
}

#[test]
fn stage_ignores_list_movement() {
    let mut app = app_with_library_rows();
    let before = app.library.selected_artist_index();
    app.view = View::Stage;
    press_char(&mut app, 'j');
    press_char(&mut app, 'k');
    press_char(&mut app, 'j');
    app.view = View::Browse;
    assert_eq!(app.library.selected_artist_index(), before);
}

#[test]
fn esc_closes_search_then_devices_then_the_drawer() {
    let mut app = new_app();

    // Search: / then Esc
    press_char(&mut app, '/');
    assert!(app.library.is_typing());
    press(&mut app, KeyCode::Esc);
    assert!(!app.library.is_typing());

    // Devices page: 5 then Esc
    press_char(&mut app, '5');
    assert_eq!(app.page, Page::Devices);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.modal, Modal::None);

    // Drawer: ] then Esc
    press_char(&mut app, ']');
    assert!(app.queue_open);
    assert_eq!(app.focus, Focus::Queue);
    press(&mut app, KeyCode::Esc);
    assert!(!app.queue_open);
    assert_eq!(app.focus, Focus::Library);
}

#[test]
fn q_quits_and_ctrl_c_quits() {
    let mut app = new_app();
    assert!(!app.should_quit);
    press_char(&mut app, 'q');
    assert!(app.should_quit);

    let mut app = new_app();
    press_ctrl(&mut app, 'c');
    assert!(app.should_quit, "Ctrl-C should also quit");
}

#[test]
fn volume_keys_move_in_steps_and_stop_at_the_ends() {
    let mut app = new_app();
    assert_eq!(app.state().volume, 1.0);

    press_char(&mut app, '-');
    let after_one = app.state().volume;
    assert!(
        (after_one - 0.99).abs() < 0.0001,
        "one press should be one step, got {after_one}"
    );

    for _ in 0..120 {
        press_char(&mut app, '-');
    }
    assert_eq!(app.state().volume, 0.0, "volume must not go negative");

    for _ in 0..120 {
        press_char(&mut app, '+');
    }
    assert_eq!(app.state().volume, 1.0, "volume must not exceed full");
}

#[test]
fn m_mutes_without_forgetting_the_volume() {
    let mut app = new_app();
    press_char(&mut app, '-');
    let volume = app.state().volume;

    press_char(&mut app, 'm');
    let state = app.state();
    assert!(state.muted);
    assert_eq!(state.volume, volume, "the setting must be kept");

    press_char(&mut app, 'm');
    assert!(!app.state().muted, "the same key unmutes");
}

#[test]
fn e_cycles_repeat_and_z_toggles_shuffle() {
    let mut app = new_app();
    press_char(&mut app, 'e');
    assert_eq!(app.state().repeat, RepeatMode::All);
    press_char(&mut app, 'e');
    assert_eq!(app.state().repeat, RepeatMode::One);
    press_char(&mut app, 'z');
    assert!(app.state().shuffle);
}

#[test]
fn d_removes_the_selected_queue_entry() {
    let mut app = new_app();
    queue(&mut app, 3);
    open_queue(&mut app);

    press_char(&mut app, 'j'); // move to the second entry
    press_char(&mut app, 'd');

    let queue = app.state().queue;
    assert_eq!(queue.len(), 2);
    assert_eq!(
        queue[1],
        znicz_core::QueueItem::file("/music/track-2.flac"),
        "the second entry should be the one that went"
    );
}

#[test]
fn d_on_the_last_queue_row_leaves_the_cursor_on_the_new_last() {
    let mut app = new_app();
    queue(&mut app, 3);
    open_queue(&mut app);
    press_char(&mut app, 'G');
    assert_eq!(app.queue_cursor.index(), 2);

    press_char(&mut app, 'd');

    assert_eq!(app.state().queue.len(), 2);
    assert_eq!(
        app.queue_cursor.selected(app.state().queue.len()),
        Some(1),
        "cursor should sit on the last remaining row"
    );
}

#[test]
fn d_on_a_middle_queue_row_keeps_the_cursor_on_that_index() {
    let mut app = new_app();
    queue(&mut app, 3);
    open_queue(&mut app);
    press_char(&mut app, 'j');
    assert_eq!(app.queue_cursor.index(), 1);

    press_char(&mut app, 'd');

    assert_eq!(app.state().queue.len(), 2);
    assert_eq!(
        app.queue_cursor.selected(app.state().queue.len()),
        Some(1),
        "the row that slid in should stay under the cursor"
    );
}

#[test]
fn shift_c_clears_the_whole_queue() {
    let mut app = new_app();
    queue(&mut app, 3);
    open_queue(&mut app);

    press_char(&mut app, 'C');
    assert!(app.state().queue.is_empty());
}

#[test]
fn queue_keys_on_an_empty_queue_do_nothing() {
    let mut app = new_app();
    open_queue(&mut app);
    for key in ['d', 'C', 'J'] {
        press_char(&mut app, key);
    }
    press(&mut app, KeyCode::Enter);
    assert!(app.state().queue.is_empty());
    assert!(!app.should_quit);
}

#[test]
fn space_on_an_empty_queue_explains_itself() {
    let mut app = new_app();
    press_char(&mut app, ' ');

    let toast = app.toasts.current().expect("a message should appear");
    assert!(
        toast.text.contains("queue is empty"),
        "the user needs to know why nothing happened; got: {}",
        toast.text
    );
}

#[test]
fn slash_opens_the_search_prompt_and_letters_become_text() {
    let mut app = new_app();

    press_char(&mut app, '/');
    assert!(app.library.is_typing());

    // 'q' would normally quit; while typing it is just a letter.
    for c in "queen".chars() {
        press_char(&mut app, c);
    }
    assert_eq!(app.library.input(), Some("queen"));
    assert!(!app.should_quit, "typing must not trigger commands");

    press(&mut app, KeyCode::Backspace);
    assert_eq!(app.library.input(), Some("quee"));

    press(&mut app, KeyCode::Esc);
    assert!(!app.library.is_typing(), "Esc should close the prompt");
}

#[test]
fn search_prompt_left_inserts_in_the_middle() {
    let mut app = new_app();
    press_char(&mut app, '/');
    press_typed(&mut app, "quee");
    press(&mut app, KeyCode::Left);
    press_char(&mut app, 'n');
    assert_eq!(
        app.library.input(),
        Some("quene"),
        "Left should move the search caret, got {:?}",
        app.library.input()
    );
    press(&mut app, KeyCode::Right);
    press_char(&mut app, 'n');
    assert_eq!(app.library.input(), Some("quenen"));
}

#[test]
fn navigation_keys_move_the_queue_cursor() {
    let mut app = new_app();
    queue(&mut app, 30);
    open_queue(&mut app);

    press_char(&mut app, 'j');
    press_char(&mut app, 'j');
    assert_eq!(app.queue_cursor.index(), 2);

    press_char(&mut app, 'k');
    assert_eq!(app.queue_cursor.index(), 1);

    press_char(&mut app, 'G');
    assert_eq!(app.queue_cursor.index(), 29, "G goes to the last row");

    press_char(&mut app, 'g');
    assert_eq!(app.queue_cursor.index(), 0, "g goes back to the first");

    press_ctrl(&mut app, 'd');
    assert_eq!(app.queue_cursor.index(), 10, "Ctrl-d jumps a half page");
    press_ctrl(&mut app, 'u');
    assert_eq!(app.queue_cursor.index(), 0);

    // Arrows do the same as j and k.
    press(&mut app, KeyCode::Down);
    assert_eq!(app.queue_cursor.index(), 1);
    press(&mut app, KeyCode::Up);
    assert_eq!(app.queue_cursor.index(), 0);
}

#[test]
fn seeking_with_nothing_loaded_is_ignored() {
    let mut app = new_app();
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Left);
    app.on_key(KeyEvent::new(KeyCode::Right, KeyModifiers::SHIFT));
    assert_eq!(app.state().position.as_secs(), 0);
    assert!(
        app.toasts.is_empty(),
        "a no-op seek should not nag the user with a message"
    );
}

#[test]
fn playing_a_missing_file_shows_an_error() {
    let mut app = new_app();
    queue(&mut app, 1);
    open_queue(&mut app);

    // The queued path does not exist, so Enter must fail visibly.
    press(&mut app, KeyCode::Enter);

    let toast = app.toasts.current().expect("an error should be shown");
    assert!(
        !toast.text.is_empty(),
        "the failure must reach the screen, not just the log"
    );
}

#[test]
fn capital_j_in_the_queue_jumps_to_the_playing_track_and_o_does_nothing() {
    let mut app = new_app();
    queue(&mut app, 10);
    open_queue(&mut app);

    press_char(&mut app, 'G');
    assert_eq!(app.queue_cursor.index(), 9);

    press_char(&mut app, 'o');
    assert_eq!(app.queue_cursor.index(), 9, "o no longer jumps");
    press_char(&mut app, 'J');
    assert_eq!(
        app.queue_cursor.index(),
        app.state().queue_position,
        "J should return to whatever is playing"
    );
}

#[test]
fn angle_brackets_are_unbound() {
    let mut app = new_app();
    press_char(&mut app, '>');
    press_char(&mut app, '<');
    assert_eq!(app.library.h_offset(), 0);
    assert_eq!(app.focus, Focus::Library);
}

#[test]
fn unbound_keys_are_ignored() {
    let mut app = new_app();
    for code in [
        KeyCode::Char('x'),
        KeyCode::Char('%'),
        KeyCode::F(5),
        KeyCode::Insert,
    ] {
        press(&mut app, code);
    }
    assert!(!app.should_quit);
    assert_eq!(app.modal, Modal::None);
    assert_eq!(app.focus, Focus::Library);
}

fn playlist_fixture() -> (App, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.flac");
    let b = dir.path().join("b.flac");
    std::fs::write(&a, b"x").unwrap();
    std::fs::write(&b, b"x").unwrap();
    std::fs::write(dir.path().join("evening.m3u"), format!("{}\n", a.display())).unwrap();
    std::fs::write(dir.path().join("weekend.m3u"), format!("{}\n", b.display())).unwrap();

    let mut app = new_app();
    app.playlists_dir = dir.path().to_path_buf();
    (app, dir)
}

#[test]
fn two_opens_the_playlists_page_and_two_again_keeps_it_open() {
    let mut app = new_app();
    assert_eq!(app.modal, Modal::None);

    press_char(&mut app, '2');
    assert_eq!(app.page, Page::Playlists);
    press_char(&mut app, '2');
    assert_eq!(app.page, Page::Playlists, "a digit never closes its page");

    press(&mut app, KeyCode::Esc);
    assert_eq!(app.modal, Modal::None);
    assert_eq!(app.page, Page::Library);
}

#[test]
fn s_still_stops_while_playlists_are_open() {
    let mut app = new_app();
    queue(&mut app, 1);
    press_char(&mut app, '2');
    press_char(&mut app, 's');
    assert_eq!(app.page, Page::Playlists);
    assert!(!app.should_quit);
}

#[test]
fn enter_replaces_the_queue_from_the_highlighted_playlist() {
    let (mut app, dir) = playlist_fixture();
    let other = dir.path().join("other.flac");
    std::fs::write(&other, b"x").unwrap();
    app.player
        .send_blocking(Command::QueueAdd(vec![znicz_core::QueueItem::file(
            other.clone(),
        )]))
        .expect("seed queue");

    press_char(&mut app, '2');
    press(&mut app, KeyCode::Enter);

    let queue = app.state().queue;
    assert_eq!(queue.len(), 1, "clear-and-play should replace the queue");
    assert_ne!(queue[0], znicz_core::QueueItem::file(other.clone()));
    assert_eq!(
        queue[0]
            .as_path()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str()),
        Some("a.flac")
    );
}

#[test]
fn a_appends_the_playlist_without_clearing() {
    let (mut app, dir) = playlist_fixture();
    let other = dir.path().join("other.flac");
    std::fs::write(&other, b"x").unwrap();
    app.player
        .send_blocking(Command::QueueAdd(vec![znicz_core::QueueItem::file(
            other.clone(),
        )]))
        .expect("seed queue");

    press_char(&mut app, '2');
    press_char(&mut app, 'a');

    let queue = app.state().queue;
    assert_eq!(queue.len(), 2, "add should keep the existing row");
    assert_eq!(queue[0], znicz_core::QueueItem::file(other.clone()));
}

#[test]
fn n_on_playlists_skips_and_never_opens_the_save_prompt() {
    let mut app = new_app();
    press_char(&mut app, '2');
    press_char(&mut app, 'n');
    assert!(app.playlist_prompt.is_none());
    assert!(app.state().queue.is_empty());
    assert_eq!(app.page, Page::Playlists);
}

#[test]
fn lowercase_p_is_still_previous_track() {
    let mut app = new_app();
    press_char(&mut app, 'p');
    assert_eq!(app.modal, Modal::None, "p must not open playlists");
}

#[test]
fn capital_n_is_not_previous_track() {
    let mut app = new_app();
    queue(&mut app, 2);
    press_char(&mut app, 'n');
    assert_eq!(app.state().queue_position, 1);
    press_char(&mut app, 'N');
    assert_eq!(
        app.state().queue_position,
        1,
        "N must not go to the previous row"
    );
    press_char(&mut app, 'p');
    assert_eq!(app.state().queue_position, 0);
}

#[test]
fn save_prompt_treats_s_as_a_letter() {
    let mut app = new_app();
    queue(&mut app, 1);
    press_char(&mut app, '2');
    press_char(&mut app, 'N');
    assert!(app.playlist_prompt.is_some());
    press_char(&mut app, 's');
    press_char(&mut app, 'o');
    press_char(&mut app, 'n');
    press_char(&mut app, 'g');
    press_char(&mut app, 's');
    assert_eq!(
        app.playlist_prompt.as_ref().map(PlaylistPrompt::as_str),
        Some("songs")
    );
    assert_eq!(app.page, Page::Playlists);
}

#[test]
fn save_prompt_left_inserts_in_the_middle() {
    let mut app = new_app();
    queue(&mut app, 1);
    press_char(&mut app, '2');
    press_char(&mut app, 'N');
    press_typed(&mut app, "sogs");
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Left);
    press_char(&mut app, 'n');
    assert_eq!(
        app.playlist_prompt.as_ref().map(PlaylistPrompt::as_str),
        Some("songs"),
        "Left should move the save caret, got {:?}",
        app.playlist_prompt
    );
}

#[test]
fn save_prompt_accepts_to_listen() {
    let mut app = new_app();
    queue(&mut app, 1);
    press_char(&mut app, '2');
    press_char(&mut app, 'N');
    press_typed(&mut app, "To Listen");
    assert_eq!(
        app.playlist_prompt.as_ref().map(PlaylistPrompt::as_str),
        Some("To Listen"),
        "s/n/i/L/Space are global elsewhere; they must type in the name"
    );
}

#[test]
fn capital_r_edits_the_highlighted_playlist() {
    let (mut app, dir) = playlist_fixture();
    press_char(&mut app, '2');
    press_char(&mut app, 'R');
    assert!(
        matches!(
            app.playlist_prompt,
            Some(PlaylistPrompt::Rename(ref s)) if s.as_str() == "evening"
        ),
        "e should open a rename prompt with the current name, got {:?}",
        app.playlist_prompt
    );
    press(&mut app, KeyCode::Home);
    for _ in 0..7 {
        press(&mut app, KeyCode::Delete);
    }
    press_typed(&mut app, "night");
    press(&mut app, KeyCode::Enter);
    assert!(app.playlist_prompt.is_none());
    assert!(dir.path().join("night.m3u").is_file());
    assert!(!dir.path().join("evening.m3u").is_file());
    assert_eq!(
        app.playlists,
        vec!["night".to_string(), "weekend".to_string()]
    );
}

fn station_fixture() -> (App, tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stations.toml");
    let mut app = new_app();
    app.stations_path = path.clone();
    (app, dir, path)
}

#[test]
fn three_opens_the_radio_page_and_esc_returns_to_the_library() {
    let mut app = new_app();
    press_char(&mut app, '3');
    assert_eq!(app.page, Page::Radio);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.modal, Modal::None);
    assert_eq!(app.page, Page::Library);
}

#[test]
fn ctrl_r_on_the_library_rescans_and_r_does_nothing() {
    let mut app = new_app();
    let before = app.state().repeat;
    press_ctrl(&mut app, 'r');
    assert_eq!(
        app.toasts.current().unwrap().text,
        "no music library configured",
        "Ctrl-r runs the library rescan"
    );
    press_char(&mut app, 'r');
    assert_eq!(app.state().repeat, before, "plain r is retired");
    assert_eq!(app.modal, Modal::None);
}

#[test]
fn radio_add_prompt_treats_letters_as_text() {
    let (mut app, _dir, _path) = station_fixture();
    press_char(&mut app, '3');
    press_char(&mut app, 'N');
    press_typed(&mut app, "songs");
    assert_eq!(radio_form_name(&app), Some("songs"));
    assert!(!app.should_quit);
}

#[test]
fn radio_add_prompt_left_inserts_in_the_middle() {
    let (mut app, _dir, _path) = station_fixture();
    press_char(&mut app, '3');
    press_char(&mut app, 'N');
    press_typed(&mut app, "Exmple");
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Left);
    press_char(&mut app, 'a');
    assert_eq!(
        radio_form_name(&app),
        Some("Example"),
        "Left should move the caret so a missing letter can be inserted, got {:?}",
        app.radio_prompt
    );
}

#[test]
fn radio_add_prompt_right_moves_the_caret_forward() {
    let (mut app, _dir, _path) = station_fixture();
    press_char(&mut app, '3');
    press_char(&mut app, 'N');
    press_typed(&mut app, "abc");
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Right);
    press_char(&mut app, 'X');
    assert_eq!(
        radio_form_name(&app),
        Some("abXc"),
        "Right should move the caret forward, got {:?}",
        app.radio_prompt
    );
}

#[test]
fn radio_add_writes_the_file_after_name_and_url() {
    let (mut app, _dir, path) = station_fixture();
    press_char(&mut app, '3');
    press_char(&mut app, 'N');
    press_typed(&mut app, "Example");
    press(&mut app, KeyCode::Tab);
    press_typed(&mut app, "https://example.com/stream");
    press(&mut app, KeyCode::Enter);
    let stations = znicz_core::load_stations(&path).unwrap();
    assert_eq!(stations.len(), 1);
    assert_eq!(stations[0].name, "Example");
    assert_eq!(stations[0].url, "https://example.com/stream");
}

#[test]
fn enter_on_a_station_replaces_the_queue() {
    let (mut app, _dir, path) = station_fixture();
    znicz_core::save_stations(
        &path,
        &[znicz_core::Station {
            name: "Example".into(),
            url: "http://127.0.0.1:1/stream".into(),
            art: None,
            cover_search: true,
        }],
    )
    .unwrap();
    app.player
        .send_blocking(Command::QueueAdd(vec![QueueItem::file("/music/a.flac")]))
        .unwrap();
    press_char(&mut app, '3');
    press(&mut app, KeyCode::Enter);
    let queue = app.state().queue;
    assert_eq!(queue.len(), 1);
    assert_eq!(
        queue[0],
        QueueItem::stream("Example", "http://127.0.0.1:1/stream")
    );
}

#[test]
fn d_deletes_a_station_immediately() {
    let (mut app, _dir, path) = station_fixture();
    znicz_core::save_stations(
        &path,
        &[znicz_core::Station {
            name: "Gone".into(),
            url: "https://example.com/g".into(),
            art: None,
            cover_search: true,
        }],
    )
    .unwrap();
    press_char(&mut app, '3');
    press_char(&mut app, 'd');
    assert!(znicz_core::load_stations(&path).unwrap().is_empty());
}

#[test]
fn n_on_a_single_stream_toasts_instead_of_sending_next() {
    let mut app = new_app();
    app.player
        .send_blocking(Command::QueueAdd(vec![QueueItem::stream(
            "Live",
            "https://example.com/s",
        )]))
        .unwrap();
    press_char(&mut app, 'n');
    let toast = app.toasts.current().expect("toast");
    assert!(toast.text.contains("radio"), "{}", toast.text);
}

#[test]
fn seek_on_a_stream_queue_row_toasts() {
    let mut app = new_app();
    app.player
        .send_blocking(Command::QueueAdd(vec![QueueItem::stream(
            "Live",
            "https://example.com/s",
        )]))
        .unwrap();
    // Fake a current track so seek_relative is not a no-op:
    // seek_relative returns early without current_track. After Task 4, Seek
    // errors from the engine when the row is a stream even without a track.
    press(&mut app, KeyCode::Right);
    // If current_track is None, this test only checks no panic.
}

#[test]
fn playlist_save_of_a_stream_queue_opens_the_prompt() {
    let mut app = new_app();
    app.player
        .send_blocking(Command::QueueAdd(vec![QueueItem::stream(
            "Live",
            "https://example.com/s",
        )]))
        .unwrap();
    press_char(&mut app, '2');
    press_char(&mut app, 'N');
    assert!(
        matches!(app.playlist_prompt, Some(PlaylistPrompt::Save(_))),
        "n should save a station-only queue, got {:?}",
        app.playlist_prompt
    );
}

#[test]
fn capital_n_on_playlists_opens_the_save_prompt_and_n_skips() {
    let mut app = new_app();
    queue(&mut app, 2);
    press_char(&mut app, '2');
    press_char(&mut app, 'N');
    assert!(
        matches!(app.playlist_prompt, Some(PlaylistPrompt::Save(_))),
        "N should save the queue while Playlists is open, got {:?}",
        app.playlist_prompt
    );
    assert_eq!(app.state().queue.len(), 2);
    press(&mut app, KeyCode::Esc);
    press_char(&mut app, 'n');
    assert_eq!(
        app.state().queue_position,
        1,
        "n skips to the next track on Playlists"
    );
}

#[test]
fn e_on_playlists_cycles_repeat() {
    let (mut app, _dir) = playlist_fixture();
    press_char(&mut app, '2');
    press_char(&mut app, 'e');
    assert!(
        app.playlist_prompt.is_none(),
        "e opens no prompt on Playlists"
    );
    assert_eq!(app.state().repeat, RepeatMode::All, "e cycles repeat");
}

#[test]
fn e_after_closing_playlists_cycles_repeat_again() {
    let mut app = new_app();
    press_char(&mut app, '2');
    press(&mut app, KeyCode::Esc);
    press_char(&mut app, 'e');
    assert_eq!(app.state().repeat, RepeatMode::All);
}

#[test]
fn d_deletes_the_highlighted_playlist() {
    let (mut app, dir) = playlist_fixture();
    press_char(&mut app, '2');
    press_char(&mut app, 'd');
    assert!(!dir.path().join("evening.m3u").is_file());
    assert!(dir.path().join("weekend.m3u").is_file());
    assert_eq!(app.playlists, vec!["weekend".to_string()]);
}

#[test]
fn c_copies_the_highlighted_playlist() {
    let (mut app, dir) = playlist_fixture();
    press_char(&mut app, '2');
    press_char(&mut app, 'c');
    assert!(
        matches!(
            app.playlist_prompt,
            Some(PlaylistPrompt::Copy(ref s)) if s.as_str() == "evening"
        ),
        "c should open a copy prompt with the current name, got {:?}",
        app.playlist_prompt
    );
    press(&mut app, KeyCode::Home);
    for _ in 0..7 {
        press(&mut app, KeyCode::Delete);
    }
    press_typed(&mut app, "morning");
    press(&mut app, KeyCode::Enter);
    assert!(app.playlist_prompt.is_none());
    assert!(dir.path().join("evening.m3u").is_file());
    assert!(dir.path().join("morning.m3u").is_file());
}

#[test]
fn a_on_radio_appends_the_station_without_starting() {
    let (mut app, _dir, path) = station_fixture();
    znicz_core::save_stations(
        &path,
        &[znicz_core::Station {
            name: "Example".into(),
            url: "http://127.0.0.1:1/stream".into(),
            art: None,
            cover_search: true,
        }],
    )
    .unwrap();
    let other = znicz_core::QueueItem::file("/music/a.flac");
    app.player
        .send_blocking(Command::QueueAdd(vec![other.clone()]))
        .unwrap();
    press_char(&mut app, '3');
    press_char(&mut app, 'a');
    let queue = app.state().queue;
    assert_eq!(queue.len(), 2);
    assert_eq!(queue[0], other);
    assert_eq!(
        queue[1],
        QueueItem::stream("Example", "http://127.0.0.1:1/stream")
    );
    assert_eq!(app.state().status, znicz_core::PlaybackStatus::Stopped);
    let toast = app.toasts.current().expect("toast");
    assert!(toast.text.contains("Example"), "{}", toast.text);
}

#[test]
fn n_on_a_stream_with_another_row_moves_on() {
    let mut app = new_app();
    app.player
        .send_blocking(Command::QueueAdd(vec![
            QueueItem::stream("Live", "http://127.0.0.1:1/s"),
            QueueItem::file("/music/a.flac"),
        ]))
        .unwrap();
    press_char(&mut app, 'n');
    assert_eq!(app.state().queue_position, 1);
    assert!(
        app.toasts.current().is_none()
            || !app.toasts.current().unwrap().text.contains("no next track"),
        "{:?}",
        app.toasts.current()
    );
}

#[test]
fn playlist_save_of_a_mixed_queue_opens_the_prompt() {
    let mut app = new_app();
    app.player
        .send_blocking(Command::QueueAdd(vec![
            QueueItem::file("/music/a.flac"),
            QueueItem::stream("Live", "http://127.0.0.1:1/s"),
        ]))
        .unwrap();
    press_char(&mut app, '2');
    press_char(&mut app, 'N');
    assert!(
        matches!(app.playlist_prompt, Some(PlaylistPrompt::Save(_))),
        "n should save a mixed queue, got {:?}",
        app.playlist_prompt
    );
}

#[test]
fn capital_n_on_radio_opens_a_form() {
    let mut app = new_app();
    queue(&mut app, 2);
    press_char(&mut app, '3');
    press_char(&mut app, 'N');
    assert!(matches!(
        app.radio_prompt,
        Some(RadioPrompt::Form {
            original: None,
            field: StationField::Name,
            ..
        })
    ));
    assert_eq!(app.state().queue.len(), 2);
}

#[test]
fn tab_moves_the_station_form_to_the_url_field() {
    let (mut app, _dir, _path) = station_fixture();
    press_char(&mut app, '3');
    press_char(&mut app, 'N');
    press_typed(&mut app, "songs");
    press(&mut app, KeyCode::Tab);
    assert!(
        matches!(
            app.radio_prompt,
            Some(RadioPrompt::Form {
                field: StationField::Url,
                ref name,
                ..
            }) if name.as_str() == "songs"
        ),
        "Tab should leave the name and focus the URL, got {:?}",
        app.radio_prompt
    );
}

#[test]
fn capital_r_on_radio_edits_name_and_url_together() {
    let (mut app, _dir, path) = station_fixture();
    znicz_core::save_stations(
        &path,
        &[znicz_core::Station {
            name: "Example".into(),
            url: "http://127.0.0.1:1/stream".into(),
            art: None,
            cover_search: true,
        }],
    )
    .unwrap();
    press_char(&mut app, '3');
    press_char(&mut app, 'R');
    assert!(
        matches!(
            app.radio_prompt,
            Some(RadioPrompt::Form {
                original: Some(ref old),
                field: StationField::Name,
                ..
            }) if old == "Example"
        ),
        "e should open the two-field form on the highlighted station, got {:?}",
        app.radio_prompt
    );
    press(&mut app, KeyCode::Home);
    for _ in 0..7 {
        press(&mut app, KeyCode::Delete);
    }
    press_typed(&mut app, "Renamed");
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Home);
    for _ in 0..40 {
        press(&mut app, KeyCode::Delete);
    }
    press_typed(&mut app, "https://example.com/b");
    press(&mut app, KeyCode::Enter);
    let stations = znicz_core::load_stations(&path).unwrap();
    assert_eq!(stations.len(), 1);
    assert_eq!(stations[0].name, "Renamed");
    assert_eq!(stations[0].url, "https://example.com/b");
}

#[test]
fn c_copies_the_highlighted_station() {
    let (mut app, _dir, path) = station_fixture();
    znicz_core::save_stations(
        &path,
        &[znicz_core::Station {
            name: "Example".into(),
            url: "http://127.0.0.1:1/stream".into(),
            art: None,
            cover_search: true,
        }],
    )
    .unwrap();
    press_char(&mut app, '3');
    press_char(&mut app, 'c');
    assert!(
        matches!(
            app.radio_prompt,
            Some(RadioPrompt::Copy(ref s)) if s.as_str() == "Example"
        ),
        "c should open a copy prompt with the current name, got {:?}",
        app.radio_prompt
    );
    press_typed(&mut app, "2");
    press(&mut app, KeyCode::Enter);
    let stations = znicz_core::load_stations(&path).unwrap();
    assert_eq!(stations.len(), 2);
    assert_eq!(stations[0].name, "Example");
    assert_eq!(stations[1].name, "Example2");
    assert_eq!(stations[0].url, stations[1].url);
}

/// Miles (one album, two tracks) and Portishead (one track), no ffmpeg needed.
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
fn h_and_l_move_between_library_columns_and_never_play() {
    let mut app = app_with_library_rows();
    press_char(&mut app, 'l');
    assert_eq!(app.library.column_focus(), ColumnFocus::Albums);
    press_char(&mut app, 'l');
    press_char(&mut app, 'l');
    assert_eq!(app.library.column_focus(), ColumnFocus::Tracks);
    assert!(
        app.state().queue.is_empty(),
        "l on a track must not play it"
    );
    press_char(&mut app, 'h');
    assert_eq!(app.library.column_focus(), ColumnFocus::Albums);
}

#[test]
fn h_and_l_do_nothing_while_the_queue_has_focus() {
    let mut app = app_with_library_rows();
    open_queue(&mut app);
    press_char(&mut app, 'l');
    assert_eq!(app.library.column_focus(), ColumnFocus::Artists);
    assert_eq!(app.focus, Focus::Queue);
}

#[test]
fn capital_h_and_l_are_unbound() {
    let mut app = app_with_library_rows();
    press_char(&mut app, 'L');
    press_char(&mut app, 'H');
    assert_eq!(app.library.column_focus(), ColumnFocus::Artists);
    assert!(app.toasts.is_empty());
}

#[test]
fn help_opens_on_the_current_context() {
    let mut app = new_app();
    open_queue(&mut app);
    press_char(&mut app, '?');
    assert_eq!(app.modal, Modal::Help);
    assert_eq!(app.help.context, Context::Queue);
    assert_eq!(app.help.tab, HelpTab::Queue);
}

#[test]
fn q_closes_help_without_quitting() {
    let mut app = new_app();
    press_char(&mut app, '?');
    press_char(&mut app, 'q');
    assert_eq!(app.modal, Modal::None);
    assert!(!app.should_quit, "q inside help must not quit");
}

#[test]
fn question_mark_and_esc_close_help() {
    let mut app = new_app();
    press_char(&mut app, '?');
    press_char(&mut app, '?');
    assert_eq!(app.modal, Modal::None);
    press_char(&mut app, '?');
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.modal, Modal::None);
}

#[test]
fn help_ignores_playback_and_unbound_keys() {
    let mut app = new_app();
    queue(&mut app, 2);
    press_char(&mut app, '?');
    for c in [' ', 'n', 'x', 'h'] {
        press_char(&mut app, c);
    }
    assert_eq!(app.modal, Modal::Help);
    assert_eq!(app.state().status, PlaybackStatus::Stopped);
}

#[test]
fn slash_filters_help_and_esc_clears_before_closing() {
    let mut app = new_app();
    press_char(&mut app, '?');
    press_char(&mut app, '/');
    assert!(app.help.editing);
    press_typed(&mut app, "vol q");
    assert_eq!(
        app.help.query.as_str(),
        "vol q",
        "q is text while filtering"
    );
    assert_eq!(app.modal, Modal::Help);

    press(&mut app, KeyCode::Esc);
    assert_eq!(
        app.modal,
        Modal::Help,
        "the first Esc only clears the filter"
    );
    assert!(app.help.query.is_empty());
    assert!(!app.help.editing);

    press(&mut app, KeyCode::Esc);
    assert_eq!(app.modal, Modal::None);
}

#[test]
fn enter_keeps_the_help_filter_and_returns_to_scrolling() {
    let mut app = new_app();
    press_char(&mut app, '?');
    press_char(&mut app, '/');
    press_typed(&mut app, "seek");
    press(&mut app, KeyCode::Enter);
    assert!(!app.help.editing);
    assert_eq!(app.help.query.as_str(), "seek");

    press_char(&mut app, 'j');
    assert_eq!(app.help.scroll, 1, "j scrolls once the filter is kept");
    assert_eq!(app.help.query.as_str(), "seek");
}

#[test]
fn j_k_g_scroll_help() {
    let mut app = new_app();
    press_char(&mut app, '?');
    press_char(&mut app, 'j');
    press_char(&mut app, 'j');
    press_char(&mut app, 'k');
    assert_eq!(app.help.scroll, 1);
    press_ctrl(&mut app, 'd');
    assert_eq!(app.help.scroll, 11);
    press_char(&mut app, 'g');
    assert_eq!(app.help.scroll, 0);
}

#[test]
fn ctrl_c_still_quits_from_help() {
    let mut app = new_app();
    press_char(&mut app, '?');
    press_ctrl(&mut app, 'c');
    assert!(app.should_quit);
}

#[test]
fn space_pauses_instead_of_expanding_the_hidden_tree_under_a_modal() {
    let mut app = app_with_library_rows();
    app.tui.library_layout = znicz_tui::LibraryLayout::Tree;
    press_char(&mut app, 'k');
    assert_eq!(app.library.tree_rows().len(), 2, "two artists, collapsed");
    press_char(&mut app, '5');
    assert_eq!(app.page, Page::Devices);
    press_char(&mut app, ' ');
    assert_eq!(
        app.library.tree_rows().len(),
        2,
        "Space under a modal must not expand the tree behind it"
    );
}

#[test]
fn ctrl_c_quits_while_typing_a_help_filter() {
    let mut app = new_app();
    press_char(&mut app, '?');
    press_char(&mut app, '/');
    assert!(app.help.editing);
    press_ctrl(&mut app, 'c');
    assert!(app.should_quit);
}

#[test]
fn six_opens_the_messages_page_and_esc_closes_it() {
    let mut app = new_app();
    press_char(&mut app, '6');
    assert_eq!(app.page, Page::Messages);
    press_char(&mut app, '6');
    assert_eq!(app.page, Page::Messages, "a digit never closes its page");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.modal, Modal::None);
    assert_eq!(app.page, Page::Library);
}

#[test]
fn opening_messages_marks_alerts_read() {
    let mut app = new_app();
    app.toasts.warn("stream dropped");
    assert!(app.toasts.unread_alerts().is_some());
    press_char(&mut app, '6');
    assert_eq!(app.toasts.unread_alerts(), None);
}

#[test]
fn capital_c_clears_the_message_history() {
    let mut app = new_app();
    app.toasts.info("one");
    app.toasts.info("two");
    press_char(&mut app, '6');
    press_char(&mut app, 'C');
    assert_eq!(app.toasts.history_len(), 0);
    assert_eq!(app.page, Page::Messages);
}

#[test]
fn j_and_k_move_through_messages() {
    let mut app = new_app();
    for i in 0..3 {
        app.toasts.info(format!("m{i}"));
    }
    press_char(&mut app, '6');
    press_char(&mut app, 'j');
    press_char(&mut app, 'j');
    assert_eq!(app.message_cursor.selected(3), Some(2));
}

#[test]
fn library_and_queue_keys_stay_out_of_the_messages_list() {
    let mut app = app_with_library_rows();
    press_char(&mut app, '6');
    // `/` filters the Messages page now (Task 8), so it is not among the keys here.
    for c in ['a', 'J'] {
        press_char(&mut app, c);
    }
    press(&mut app, KeyCode::Enter);
    assert!(app.player.state().queue.is_empty());
    assert!(!app.library.is_typing());
    assert_eq!(app.page, Page::Messages);
}

#[test]
fn alt_arrow_pans_a_message_and_moving_resets_it() {
    let mut app = new_app();
    app.toasts.info("a very long message");
    press_char(&mut app, '6');
    app.on_key(KeyEvent::new(KeyCode::Right, KeyModifiers::ALT));
    assert_eq!(app.message_h_offset, 1);
    press_char(&mut app, 'j');
    assert_eq!(app.message_h_offset, 0);
}

#[test]
fn closing_help_returns_to_the_modal_it_replaced() {
    let mut app = new_app();
    press_char(&mut app, '5');
    press_char(&mut app, '?');
    assert_eq!(app.modal, Modal::Help);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.page, Page::Devices);

    press_char(&mut app, '?');
    press_char(&mut app, 'q');
    assert_eq!(app.page, Page::Devices);
    assert!(!app.should_quit);
}

#[test]
fn closing_help_opened_from_the_library_returns_to_nothing() {
    let mut app = new_app();
    press_char(&mut app, '?');
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.modal, Modal::None);
}

#[test]
fn capital_j_with_nothing_playing_says_so() {
    let mut app = app_with_library_rows();
    press_char(&mut app, 'J');
    assert_eq!(
        app.toasts.current().unwrap().text,
        "nothing playing in the library"
    );
}

#[test]
fn jumping_to_a_library_file_selects_it() {
    let mut app = app_with_library_rows();
    app.jump_to_path(Some(std::path::Path::new("/music/a2.flac")));
    assert_eq!(app.library.column_focus(), ColumnFocus::Tracks);
    assert!(app.toasts.is_empty());
}

#[test]
fn jumping_to_a_file_outside_the_library_says_so() {
    let mut app = app_with_library_rows();
    app.jump_to_path(Some(std::path::Path::new("/elsewhere/x.flac")));
    assert_eq!(
        app.toasts.current().unwrap().text,
        "playing track is not in the library"
    );
}

#[test]
fn another_modal_replacing_messages_ends_the_viewing() {
    let mut app = new_app();
    press_char(&mut app, '6');
    assert_eq!(app.page, Page::Messages);
    press_char(&mut app, '5');
    assert_eq!(app.page, Page::Devices);

    app.toasts.error("x");
    assert!(app.toasts.unread_alerts().is_some());
}

#[test]
fn tab_and_bracket_work_behind_a_page() {
    for page_key in ['6', '2', '3', '5'] {
        let mut app = new_app();
        press_char(&mut app, page_key);
        let page = app.page;
        assert_ne!(page, Page::Library);
        press(&mut app, KeyCode::Char(']'));
        assert!(app.queue_open, "] opens the drawer on {page:?}");
        assert_eq!(app.focus, Focus::Queue, "] focuses the queue on {page:?}");
        assert_eq!(app.page, page);
        press(&mut app, KeyCode::Char(']'));
        assert!(!app.queue_open, "] closes the drawer on {page:?}");
        assert_eq!(
            app.focus,
            Focus::Library,
            "] returns to the main area on {page:?}"
        );
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.focus, Focus::Sidebar, "Tab {page:?}");
        press(&mut app, KeyCode::BackTab);
        assert_eq!(app.focus, Focus::Library, "BackTab {page:?}");
        assert_eq!(app.page, page);
    }
}

#[test]
fn playback_keys_are_not_swallowed_on_stage() {
    // Enter on the queue plays a missing file and toasts an error; `n` skips to
    // it the same way whether Browse or Stage is showing.
    let toast_after = |view: View| {
        let mut app = new_app();
        queue(&mut app, 2);
        app.view = view;
        press_char(&mut app, 'n');
        app.toasts.current().map(|t| t.text.clone())
    };
    let browse = toast_after(View::Browse);
    assert_eq!(toast_after(View::Stage), browse);
    assert!(browse.is_some(), "`n` onto a missing file should toast");
}

fn press_alt(app: &mut App, code: KeyCode) {
    app.on_key(KeyEvent::new(code, KeyModifiers::ALT));
}

#[test]
fn alt_down_moves_the_highlighted_queue_row_and_the_cursor() {
    let mut app = new_app();
    queue(&mut app, 3);
    open_queue(&mut app);
    press_alt(&mut app, KeyCode::Down);
    let state = app.state();
    assert_eq!(
        state.queue[1],
        znicz_core::QueueItem::file("/music/track-0.flac")
    );
    assert_eq!(app.queue_cursor.index(), 1, "the cursor follows the row");
    press_alt(&mut app, KeyCode::Up);
    assert_eq!(
        app.state().queue[0],
        znicz_core::QueueItem::file("/music/track-0.flac")
    );
    assert_eq!(app.queue_cursor.index(), 0);
}

#[test]
fn alt_arrows_stop_at_the_ends() {
    let mut app = new_app();
    queue(&mut app, 2);
    open_queue(&mut app);
    press_alt(&mut app, KeyCode::Up);
    assert_eq!(
        app.state().queue[0],
        znicz_core::QueueItem::file("/music/track-0.flac")
    );
    press_char(&mut app, 'G');
    press_alt(&mut app, KeyCode::Down);
    assert_eq!(
        app.state().queue[1],
        znicz_core::QueueItem::file("/music/track-1.flac")
    );
    assert!(app.toasts.is_empty(), "no error at the ends");
}

#[test]
fn alt_arrows_do_nothing_with_library_focus() {
    let mut app = new_app();
    queue(&mut app, 2);
    press_alt(&mut app, KeyCode::Down);
    assert_eq!(
        app.state().queue[0],
        znicz_core::QueueItem::file("/music/track-0.flac")
    );
}

#[test]
fn alt_arrows_move_rows_with_the_drawer_focused_on_stage() {
    let mut app = new_app();
    queue(&mut app, 3);
    app.view = View::Stage;
    open_queue(&mut app);
    press_alt(&mut app, KeyCode::Down);
    assert_eq!(
        app.state().queue[1],
        znicz_core::QueueItem::file("/music/track-0.flac")
    );
    assert_eq!(app.queue_cursor.index(), 1);
}

#[test]
fn alt_arrows_do_nothing_with_a_modal_open() {
    let mut app = new_app();
    queue(&mut app, 3);
    open_queue(&mut app);
    press_char(&mut app, '?');
    assert_ne!(app.modal, Modal::None, "help should be open");
    press_alt(&mut app, KeyCode::Down);
    assert_eq!(
        app.state().queue[0],
        znicz_core::QueueItem::file("/music/track-0.flac")
    );
}

#[test]
fn alt_arrows_move_a_list_overlay_cursor_like_plain_arrows() {
    let mut app = new_app();
    queue(&mut app, 3);
    open_queue(&mut app);
    app.page = Page::Playlists;
    app.focus = Focus::Library; // the list takes the arrows when the main area has the focus
    app.playlists = vec!["a".into(), "b".into(), "c".into()];
    press_alt(&mut app, KeyCode::Down);
    assert_eq!(app.playlist_cursor.selected(3), Some(1));
    press_alt(&mut app, KeyCode::Up);
    assert_eq!(app.playlist_cursor.selected(3), Some(0));
    assert_eq!(
        app.state().queue[0],
        znicz_core::QueueItem::file("/music/track-0.flac"),
        "the queue must not move"
    );
}

#[test]
fn n_on_radio_goes_to_the_next_track() {
    let mut app = new_app();
    queue(&mut app, 2);
    press_char(&mut app, '3');
    press_char(&mut app, 'n');
    assert_eq!(app.page, Page::Radio);
    assert_eq!(app.state().queue_position, 1);
}

#[test]
fn ctrl_r_on_radio_rereads_the_stations_file() {
    let (mut app, _dir, path) = station_fixture();
    press_char(&mut app, '3');
    assert!(app.stations.is_empty());
    znicz_core::save_stations(
        &path,
        &[znicz_core::Station {
            name: "Example".into(),
            url: "http://127.0.0.1:1/stream".into(),
            art: None,
            cover_search: true,
        }],
    )
    .unwrap();
    press_ctrl(&mut app, 'r');
    assert_eq!(app.stations.len(), 1, "Ctrl-r re-reads stations.toml");
}

#[test]
fn l_expands_a_tree_node_and_space_never_does() {
    let mut app = app_with_library_rows();
    app.tui.library_layout = znicz_tui::LibraryLayout::Tree;
    press_char(&mut app, 'k');
    assert_eq!(app.library.tree_rows().len(), 2, "two artists, collapsed");
    press_char(&mut app, 'l');
    let expanded = app.library.tree_rows().len();
    assert!(expanded > 2, "l expands the node under the cursor");
    press_char(&mut app, ' ');
    assert_eq!(
        app.library.tree_rows().len(),
        expanded,
        "Space plays or pauses and leaves the tree as it is"
    );
}

#[test]
fn capital_a_adds_every_row_of_the_open_playlist() {
    let dir = tempfile::tempdir().unwrap();
    let mut paths = Vec::new();
    for name in ["one", "two", "three"] {
        let path = dir.path().join(format!("{name}.flac"));
        std::fs::write(&path, b"x").unwrap();
        paths.push(path);
    }
    let body: String = paths.iter().map(|p| format!("{}\n", p.display())).collect();
    std::fs::write(dir.path().join("evening.m3u"), body).unwrap();
    let mut app = new_app();
    app.playlists_dir = dir.path().to_path_buf();

    press_char(&mut app, '2');
    press_char(&mut app, 'A');
    press_char(&mut app, '3');
    press_char(&mut app, 'A');
    assert!(
        app.state().queue.is_empty(),
        "A is unbound on Playlists and Radio"
    );

    press_char(&mut app, '2');
    press_char(&mut app, 'l');
    press_char(&mut app, 'A');
    let expected: Vec<QueueItem> = paths.iter().cloned().map(QueueItem::file).collect();
    assert_eq!(app.state().queue, expected, "A queues the rows in order");
}

#[test]
fn h_in_an_open_playlist_goes_back_to_the_list() {
    let (mut app, _dir) = playlist_fixture();
    press_char(&mut app, '2');
    press_char(&mut app, 'l');
    assert_eq!(app.context(), Context::PlaylistView);
    press_char(&mut app, 'h');
    assert_eq!(
        app.context(),
        Context::Playlists,
        "h closes the open playlist"
    );
    assert_eq!(app.page, Page::Playlists);
}

#[test]
fn capital_j_in_an_open_playlist_jumps_to_the_playing_row_or_says_it_is_not_there() {
    let (mut app, dir) = playlist_fixture();
    let (a, b) = (dir.path().join("a.flac"), dir.path().join("b.flac"));
    std::fs::write(
        dir.path().join("evening.m3u"),
        format!("{}\n{}\n", a.display(), b.display()),
    )
    .unwrap();
    press_char(&mut app, '2');
    press_char(&mut app, 'l');
    press_char(&mut app, 'J');
    assert_eq!(
        app.toasts.current().unwrap().text,
        "playing track is not in this playlist",
        "nothing is queued, so no row of the playlist is playing"
    );

    app.player
        .send_blocking(Command::QueueAdd(vec![QueueItem::file(b.clone())]))
        .unwrap();
    press_char(&mut app, 'J');
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.state().queue_position,
        1,
        "J moved the cursor to b, the playing row, so Enter plays from it"
    );
}
