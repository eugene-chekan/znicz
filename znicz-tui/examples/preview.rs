//! Print the interface to stdout instead of taking over the terminal.
//!
//! Useful for checking the layout without a sound card or a music library:
//!
//! ```text
//! cargo run -p znicz-tui --example preview
//! cargo run -p znicz-tui --example preview -- 120 40
//! ```

use std::path::PathBuf;
use std::time::Duration;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use znicz_core::{
    AudioConfig, Command, OutputInfo, PlaybackStatus, PlayerState, TrackInfo, TrackTags,
    spawn_player,
};
use znicz_tui::app::Page;
use znicz_tui::meta::Entry;
use znicz_tui::{App, Focus, Modal, views};

fn main() {
    let mut args = std::env::args().skip(1);
    let width: u16 = args.next().and_then(|a| a.parse().ok()).unwrap_or(96);
    let height: u16 = args.next().and_then(|a| a.parse().ok()).unwrap_or(28);

    let (player, _thread) = spawn_player(AudioConfig::default());
    let mut app = App::with_library(player, None);

    let queue = demo_queue();
    app.player
        .send_blocking(Command::QueueAdd(
            queue
                .iter()
                .map(|(p, _)| znicz_core::QueueItem::file(p.clone()))
                .collect(),
        ))
        .expect("queue add");
    for (path, entry) in &queue {
        app.meta.insert(path.clone(), entry.clone());
    }

    // The saved playlists live in a scratch folder, so the frames do not show the user's.
    let playlists = std::env::temp_dir().join("znicz-preview-playlists");
    let _ = std::fs::remove_dir_all(&playlists);
    std::fs::create_dir_all(&playlists).expect("playlist folder");
    let items: Vec<znicz_core::QueueItem> = queue
        .iter()
        .map(|(p, _)| znicz_core::QueueItem::file(p.clone()))
        .collect();
    znicz_core::append_to_saved(&playlists, "evening", &items, true).expect("evening");
    znicz_core::append_to_saved(&playlists, "weekend-jazz", &items[..1], true).expect("jazz");
    app.playlists_dir = playlists.clone();

    app.queue_open = false;
    app.focus = Focus::Library;
    // The wide shape: sidebar, library and the now-playing panel with the whole queue.
    // The cover is off here so the panel shows its text alone.
    app.tui.show_cover = false;
    show(
        "Wide 120×40 — sidebar, library, panel (cover off)",
        &mut app,
        &playing_state(&queue, true),
        120,
        40,
    );
    app.tui.show_cover = true;

    // Stage in the wide shape: the queue is a column on the right, beside Stage.
    app.view = znicz_tui::View::Stage;
    app.focus = Focus::Queue;
    show(
        "Stage, wide 120×40 — the queue as a right column",
        &mut app,
        &playing_state(&queue, true),
        120,
        40,
    );
    app.view = znicz_tui::View::Browse;
    library(&mut app);

    // The narrow shape: the sidebar stays and the bar takes two rows.
    show(
        "Narrow 80×24 — sidebar and two-row bar",
        &mut app,
        &playing_state(&queue, true),
        80,
        24,
    );

    show(
        "Library home",
        &mut app,
        &PlayerState::default(),
        width,
        height,
    );

    app.queue_open = true;
    app.focus = Focus::Queue;
    app.toasts.success("added 4 tracks");
    show(
        "Queue drawer — bit perfect",
        &mut app,
        &playing_state(&queue, true),
        width,
        height,
    );

    app.toasts.error("device refused 96 kHz, resampling");
    show(
        "Queue drawer — resampled, with an error message",
        &mut app,
        &playing_state(&queue, false),
        width,
        height,
    );
    app.queue_open = false;
    library(&mut app);

    // Playlists: the list of names, then the open playlist's rows.
    app.page = Page::Playlists;
    app.playlists = znicz_core::list_saved(&playlists);
    show(
        "Playlists, wide 120×40 — the page in the main area",
        &mut app,
        &playing_state(&queue, true),
        120,
        40,
    );
    press(&mut app, KeyCode::Char('l'));
    show(
        "Playlist view, wide 120×40 — evening's rows, breadcrumb Playlists › evening",
        &mut app,
        &playing_state(&queue, true),
        120,
        40,
    );
    press(&mut app, KeyCode::Esc);
    library(&mut app);

    // Radio: the station form is a popup drawn over the page.
    app.page = Page::Radio;
    app.stations = vec![znicz_core::Station {
        name: "Example FM".into(),
        url: "https://example.com/stream".into(),
        art: None,
        cover_search: true,
    }];
    press(&mut app, KeyCode::Char('N'));
    show(
        "Radio, wide 120×40 — the station form over the page",
        &mut app,
        &playing_state(&queue, true),
        120,
        40,
    );
    press(&mut app, KeyCode::Esc);
    library(&mut app);

    // Devices: the open stream names the page in its title.
    app.page = Page::Devices;
    show(
        "Devices, wide 120×40 — the open stream in the title",
        &mut app,
        &playing_state(&queue, true),
        120,
        40,
    );
    library(&mut app);

    // Messages: the toast history on a page.
    app.toasts.error("device refused 96 kHz, resampling");
    app.page = Page::Messages;
    show(
        "Messages, 80×24",
        &mut app,
        &playing_state(&queue, true),
        80,
        24,
    );
    library(&mut app);

    // Settings: 7 opens it on the section last used. Shift-Tab takes focus to the
    // sidebar, where j opens the next section, Audio, and Enter returns focus to the rows.
    press(&mut app, KeyCode::Char('7'));
    press(&mut app, KeyCode::BackTab);
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Enter);
    show(
        "Settings › Audio, wide 120×40 — sections listed under Settings in the sidebar",
        &mut app,
        &playing_state(&queue, true),
        120,
        40,
    );
    show(
        "Settings › Audio, 80×24",
        &mut app,
        &playing_state(&queue, true),
        80,
        24,
    );
    // Enter on the Default output row opens the chooser, a popup over the page.
    press(&mut app, KeyCode::Enter);
    show(
        "Default output chooser, 80×24 — a popup over Settings",
        &mut app,
        &playing_state(&queue, true),
        80,
        24,
    );
    press(&mut app, KeyCode::Esc);
    library(&mut app);

    press(&mut app, KeyCode::Char('?'));
    show(
        "Help overlay",
        &mut app,
        &playing_state(&queue, true),
        width,
        height,
    );
    press(&mut app, KeyCode::Esc);

    app.focus = Focus::Library;
    app.view = znicz_tui::View::Stage;
    show(
        "Stage",
        &mut app,
        &playing_state(&queue, true),
        width,
        height,
    );
    app.view = znicz_tui::View::Browse;
    library(&mut app);

    // The small window shows a page: its frame, breadcrumb and rows at 48×14.
    press(&mut app, KeyCode::Char('2'));
    show(
        "Small window (48×14) — Playlists",
        &mut app,
        &playing_state(&queue, true),
        48,
        14,
    );
}

/// Sends `code` to the app as a key press, as the terminal would.
fn press(app: &mut App, code: KeyCode) {
    app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
}

/// The main area back on the Library: no page and no popup.
fn library(app: &mut App) {
    app.page = Page::Library;
    app.modal = Modal::None;
    app.focus = Focus::Library;
}

fn show(label: &str, app: &mut App, state: &PlayerState, width: u16, height: u16) {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("terminal");
    terminal
        .draw(|frame| views::render(frame, app, state))
        .expect("draw");

    println!("\n{label}");
    println!("┌{}┐", "─".repeat(width as usize));
    let buffer = terminal.backend().buffer();
    for y in 0..buffer.area().height {
        let mut line = String::new();
        for x in 0..buffer.area().width {
            if let Some(cell) = buffer.cell((x, y)) {
                line.push_str(cell.symbol());
            }
        }
        println!("│{line}│");
    }
    println!("└{}┘", "─".repeat(width as usize));
}

fn demo_queue() -> Vec<(PathBuf, Entry)> {
    [
        ("Kashmir", "Led Zeppelin", "Physical Graffiti", 508),
        (
            "In My Time of Dying",
            "Led Zeppelin",
            "Physical Graffiti",
            664,
        ),
        ("Ten Years Gone", "Led Zeppelin", "Physical Graffiti", 393),
        ("The Rain Song", "Led Zeppelin", "Houses of the Holy", 458),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (title, artist, album, secs))| {
        (
            PathBuf::from(format!("/music/{i}-{title}.flac")),
            Entry {
                title: title.to_string(),
                artist: Some(artist.to_string()),
                album: Some(album.to_string()),
                duration: Some(Duration::from_secs(secs)),
            },
        )
    })
    .collect()
}

fn playing_state(queue: &[(PathBuf, Entry)], bit_perfect: bool) -> PlayerState {
    let (path, entry) = &queue[1];

    PlayerState {
        status: PlaybackStatus::Playing,
        current_track: Some(TrackInfo {
            path: Some(path.clone()),
            url: None,
            icy_stream_url: None,
            title: entry.title.clone(),
            codec: "FLAC".to_string(),
            sample_rate: 96_000,
            channels: 2,
            bits_per_sample: Some(24),
            bitrate_kbps: Some(2882),
            duration: entry.duration,
            tags: TrackTags {
                title: Some(entry.title.clone()),
                artist: entry.artist.clone(),
                album: entry.album.clone(),
                ..TrackTags::default()
            },
        }),
        position: Duration::from_secs(212),
        volume: 0.7,
        muted: false,
        device_id: None,
        device_name: Some("Topping E30 II".to_string()),
        output: Some(OutputInfo {
            sample_rate: if bit_perfect { 96_000 } else { 48_000 },
            channels: 2,
            sample_format: "f32".to_string(),
            bit_perfect,
        }),
        queue: queue
            .iter()
            .map(|(p, _)| znicz_core::QueueItem::file(p.clone()))
            .collect::<Vec<_>>()
            .into(),
        queue_position: 1,
        repeat: znicz_core::RepeatMode::All,
        shuffle: true,
    }
}
