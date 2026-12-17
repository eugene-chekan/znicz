//! `Enter` on a library row replaces the queue with the list the row belongs to, and plays from it.
//!
//! The success toast names what started, but playback needs a decodable file and an audio
//! device, which these fixtures do not have. So the toast text is checked where the list is
//! built (`library_pane` unit tests), and these tests check the queue the player holds.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use znicz_core::{AudioConfig, Command, PlayerHandle, QueueItem, spawn_player};
use znicz_tui::library_pane::ColumnFocus;
use znicz_tui::{App, Modal};

fn player() -> PlayerHandle {
    let (player, _thread) = spawn_player(AudioConfig::default());
    player
}

fn press(app: &mut App, code: KeyCode) {
    app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn press_char(app: &mut App, c: char) {
    press(app, KeyCode::Char(c));
}

/// Type a search the way a terminal does, one key per character.
fn press_typed(app: &mut App, text: &str) {
    for c in text.chars() {
        press_char(app, c);
    }
}

/// Kind of Blue (So What, Freddie Freeloader) and Dummy (Roads). The album's tracks are
/// listed by title, so Freddie Freeloader comes first and So What second.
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

fn stream_item() -> QueueItem {
    QueueItem::stream("Example", "http://127.0.0.1:1/stream")
}

/// Seed the queue with one stream, which a play must replace.
fn queue_a_stream(app: &mut App) {
    app.player
        .send_blocking(Command::QueueAdd(vec![stream_item()]))
        .expect("queue add");
}

#[test]
fn enter_on_a_track_replaces_the_queue_with_its_album_from_that_track() {
    let mut app = app_with_library_rows();
    queue_a_stream(&mut app);
    press_char(&mut app, 'l'); // albums
    press_char(&mut app, 'l'); // tracks
    press_char(&mut app, 'j'); // So What, the second track of Kind of Blue
    press(&mut app, KeyCode::Enter);

    let state = app.state();
    assert_eq!(state.queue.len(), 2, "the album replaces the stream");
    assert_eq!(state.queue_position, 1, "play starts at the chosen track");
    assert_eq!(state.queue[1], QueueItem::file("/music/a1.flac"));
    assert!(!state.queue.contains(&stream_item()), "the stream is gone");
}

#[test]
fn enter_on_an_album_plays_its_first_track_with_the_album_queued() {
    let mut app = app_with_library_rows();
    queue_a_stream(&mut app);
    press_char(&mut app, 'l'); // albums: Kind of Blue is under Miles
    press(&mut app, KeyCode::Enter);

    let state = app.state();
    assert_eq!(state.queue.len(), 2);
    assert_eq!(state.queue_position, 0);
    assert_eq!(state.queue[0], QueueItem::file("/music/a2.flac"));
}

#[test]
fn enter_on_an_artist_queues_its_albums_in_browse_order_from_the_first_track() {
    let mut app = app_with_library_rows();
    queue_a_stream(&mut app);
    // The artists column opens on Miles, the first artist by name.
    assert_eq!(app.library.column_focus(), ColumnFocus::Artists);
    press(&mut app, KeyCode::Enter);

    let state = app.state();
    assert_eq!(state.queue.len(), 2, "every track of Miles, and no more");
    assert_eq!(state.queue_position, 0);
    assert_eq!(state.queue[0], QueueItem::file("/music/a2.flac"));
    assert_eq!(state.queue[1], QueueItem::file("/music/a1.flac"));
}

#[test]
fn enter_in_a_search_plays_the_listed_tracks_from_the_hit() {
    let mut app = app_with_library_rows();
    queue_a_stream(&mut app);
    press_char(&mut app, '/');
    press_typed(&mut app, "Free");
    press(&mut app, KeyCode::Enter); // submit the search
    press(&mut app, KeyCode::Enter); // play the hit

    let state = app.state();
    assert_eq!(state.queue.len(), 1, "the one track hit is the list");
    assert_eq!(state.queue_position, 0);
    assert_eq!(state.queue[0], QueueItem::file("/music/a2.flac"));
}

#[test]
fn l_on_a_search_artist_lands_in_browse_and_plays_nothing() {
    let mut app = app_with_library_rows();
    press_char(&mut app, '/');
    press_typed(&mut app, "Miles");
    press(&mut app, KeyCode::Enter); // submit the search
    assert!(
        matches!(
            app.library.search_hits().first(),
            Some(znicz_library::SearchHit::Artist(_))
        ),
        "the first hit for Miles is the artist"
    );

    press_char(&mut app, 'l');
    assert_eq!(app.library.mode(), &znicz_tui::library_pane::Mode::Browse);
    assert_eq!(app.library.column_focus(), ColumnFocus::Albums);
    assert!(app.state().queue.is_empty(), "landing plays nothing");
    assert_eq!(app.modal, Modal::None);
}

#[test]
fn enter_on_the_playing_track_replaces_the_queue_and_starts_it_again() {
    let mut app = app_with_library_rows();
    press_char(&mut app, 'l'); // albums
    press_char(&mut app, 'l'); // tracks: Freddie Freeloader, the first
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.state().queue.len(), 2);

    // Something else is queued after the album, then Enter on the same track again.
    queue_a_stream(&mut app);
    assert_eq!(app.state().queue.len(), 3);
    press(&mut app, KeyCode::Enter);

    let state = app.state();
    assert_eq!(state.queue.len(), 2, "the album replaces the queue again");
    assert_eq!(state.queue_position, 0, "and starts from its first track");
}
