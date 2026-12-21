//! Modified keys act only where their exact combination is bound.
//!
//! Each test presses a key on a real `App` and checks what it did, and what it
//! did not do, so the rule cannot quietly come back: a modified key never does
//! what the plain key does, unless the table binds that combination.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use znicz_core::{
    AudioConfig, Command, LibraryHost, LibraryOp, QueueItem, spawn_player, wait_for_library,
};
use znicz_library::{Library, LibraryService};
use znicz_tui::app::Page;
use znicz_tui::{App, Focus, Modal};

fn new_app() -> App {
    let (player, _thread) = spawn_player(AudioConfig::default());
    App::with_library(player, None)
}

fn press(app: &mut App, code: KeyCode) {
    app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn press_char(app: &mut App, c: char) {
    press(app, KeyCode::Char(c));
}

fn press_alt(app: &mut App, code: KeyCode) {
    app.on_key(KeyEvent::new(code, KeyModifiers::ALT));
}

fn press_shift(app: &mut App, code: KeyCode) {
    app.on_key(KeyEvent::new(code, KeyModifiers::SHIFT));
}

fn queue(app: &mut App, count: usize) {
    let items: Vec<QueueItem> = (0..count)
        .map(|i| QueueItem::file(format!("/music/track-{i}.flac")))
        .collect();
    app.player
        .send_blocking(Command::QueueAdd(items))
        .expect("queue add");
}

/// Open the queue drawer, which focuses the queue.
fn open_queue(app: &mut App) {
    press_char(app, ']');
    assert_eq!(app.focus, Focus::Queue);
}

#[test]
fn c_and_del_leave_the_queue_alone_behind_radio() {
    // Radio is open over a focused queue: its keys are not the queue's.
    let mut app = new_app();
    queue(&mut app, 3);
    open_queue(&mut app);
    press_char(&mut app, '3');
    assert_eq!(app.page, Page::Radio);

    press_char(&mut app, 'C');
    assert_eq!(
        app.state().queue.len(),
        3,
        "C must not clear the hidden queue"
    );

    press(&mut app, KeyCode::Delete);
    assert_eq!(
        app.state().queue.len(),
        3,
        "Del must not remove a hidden row"
    );
}

#[test]
fn slash_a_f_and_u_do_nothing_behind_playlists() {
    // Library focus with the Playlists popup open: the library behind it is hidden.
    let mut app = new_app();
    press_char(&mut app, '2');
    assert_eq!(app.page, Page::Playlists);
    assert!(app.toasts.is_empty(), "opening Playlists should not toast");

    press_char(&mut app, '/');
    assert!(!app.library.is_typing(), "/ must not open a search prompt");
    assert_eq!(app.page, Page::Playlists, "the popup stays open");
    // `/` opens the page's own filter; Esc closes that prompt before the keys below.
    assert!(app.page_filter.is_some(), "/ filters the playlists");
    press(&mut app, KeyCode::Esc);

    press_char(&mut app, 'A');
    assert!(
        app.state().queue.is_empty(),
        "A must not queue the hidden library"
    );

    press_char(&mut app, 'F');
    assert!(
        app.folder_prompt.is_none(),
        "F must not open the folder prompt"
    );

    press_char(&mut app, 'U');
    assert!(
        app.toasts.is_empty(),
        "U must not start a rescan (it toasts when it reaches the library)"
    );
    assert_eq!(app.page, Page::Playlists);
}

#[test]
fn alt_q_in_the_library_does_not_quit() {
    let mut app = new_app();
    press_alt(&mut app, KeyCode::Char('q'));
    assert!(!app.should_quit, "Alt-q is not Quit");
    assert_eq!(app.modal, Modal::None);
    assert_eq!(app.focus, Focus::Library);
}

#[test]
fn arrows_in_settings_seek_and_leave_the_values_alone() {
    // Settings has a switch on its first row (Display: show cover). The arrows
    // seek, as on every other page, so they never switch it; h does.
    let mut app = new_app();
    press_char(&mut app, '6');
    assert_eq!(app.page, Page::Settings);
    assert!(app.tui.show_cover, "show cover starts on");

    press(&mut app, KeyCode::Left);
    assert!(app.tui.show_cover, "Left leaves show cover on");
    press(&mut app, KeyCode::Right);
    assert!(app.tui.show_cover, "Right leaves show cover on");
    press_shift(&mut app, KeyCode::Right);
    assert!(app.tui.show_cover, "Shift-Right leaves show cover on");
    press_alt(&mut app, KeyCode::Right);
    assert!(app.tui.show_cover, "Alt-Right leaves show cover on");
    assert_eq!(app.page, Page::Settings, "Settings stays open");

    press_char(&mut app, 'h');
    assert!(!app.tui.show_cover, "h switches show cover off");
}

/// A library with one music folder, scanned, and a Settings modal on its
/// Library tab with the folder row under the cursor.
fn settings_with_a_folder() -> (App, Arc<LibraryService>, PathBuf, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let db = root.join("library.db");
    let service = Arc::new(LibraryService::open(&db).unwrap());
    let music = root.join("music");
    std::fs::create_dir_all(&music).unwrap();
    service
        .apply(LibraryOp::AddFolder {
            path: music.clone(),
        })
        .unwrap();
    wait_for_library(&*service, 1, Some(Duration::from_secs(10)), |_| {}).expect("scan");

    let (player, _thread) = spawn_player(AudioConfig::default());
    let mut app = App::with_library(player, Some(Library::open(&db).unwrap()));
    app.library_host = Some(service.clone());
    app.library_poll_every = Duration::ZERO;
    app.poll_library();
    assert_eq!(app.library_status.folders, vec![music.clone()]);
    // The folder holds no indexed track, so the first-run folder prompt opens.
    // Esc dismisses it for the session, as a user would.
    assert!(
        app.folder_prompt.is_some(),
        "an empty library asks for a folder"
    );
    press(&mut app, KeyCode::Esc);
    assert!(app.folder_prompt.is_none());

    press_char(&mut app, '6');
    // The Library section, from the sidebar: Shift-Tab, three `j`, then Tab back to the rows.
    press(&mut app, KeyCode::BackTab);
    for _ in 0..3 {
        press_char(&mut app, 'j');
    }
    press(&mut app, KeyCode::Tab);
    press_char(&mut app, 'd'); // ask to remove the folder under the cursor
    (app, service, music, dir)
}

#[test]
fn alt_enter_still_confirms_a_folder_removal() {
    let (mut app, service, _music, _dir) = settings_with_a_folder();
    assert_eq!(app.page, Page::Settings);

    press_alt(&mut app, KeyCode::Enter);

    wait_for_library(&*service, 2, Some(Duration::from_secs(10)), |_| {}).expect("remove");
    app.poll_library();
    assert!(
        app.library_status.folders.is_empty(),
        "Alt-Enter confirms the removal, as Enter does"
    );
}
