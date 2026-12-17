//! The sidebar launcher: the left column lists the sources and other entries with
//! their counts. A click opens one; Tab moves keyboard focus here, where `j`/`k`
//! move the cursor and open each entry.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use znicz_core::SpotifyLogin;

use crate::app::{App, Focus, Page};
use crate::settings::Tab;
use crate::theme;
use crate::views::chrome;

/// One row the sidebar can open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarEntry {
    Library,
    Spotify,
    Playlists,
    Radio,
    Devices,
    Messages,
    Settings,
    /// One of the Settings sections, listed under Settings while the page is open.
    Section(Tab),
}

/// The entries in display order, each with its label and its count when one is known.
/// The divider row between Spotify and Devices is not an entry.
pub fn sidebar_entries(app: &App) -> Vec<(SidebarEntry, String, Option<String>)> {
    let tracks = app.library.track_total();
    let alerts = app
        .toasts
        .unread_alerts()
        .map(|(count, _)| count.to_string());
    let mut entries = vec![
        (
            SidebarEntry::Library,
            "Library".into(),
            Some(tracks.to_string()),
        ),
        (
            SidebarEntry::Playlists,
            "Playlists".into(),
            Some(app.playlists.len().to_string()),
        ),
        (
            SidebarEntry::Radio,
            "Radio".into(),
            Some(app.stations.len().to_string()),
        ),
        (SidebarEntry::Spotify, "Spotify".into(), None),
        (SidebarEntry::Devices, "Devices".into(), None),
        (SidebarEntry::Messages, "Messages".into(), alerts),
        (SidebarEntry::Settings, "Settings".into(), None),
    ];
    if app.shown_page() == Page::Settings {
        entries.extend(
            Tab::ALL
                .into_iter()
                .map(|tab| (SidebarEntry::Section(tab), tab.label().into(), None)),
        );
    }
    entries
}

/// The entry that shows as the current place: Spotify in Spotify mode (Devices while the
/// Connect devices page shows in it), otherwise the entry of the open page (Library when
/// no page is open).
pub(crate) fn current_entry(app: &App) -> SidebarEntry {
    if app.in_spotify_mode() {
        return if app.spotify_devices_page() {
            SidebarEntry::Devices
        } else {
            SidebarEntry::Spotify
        };
    }
    match app.page {
        Page::Library => SidebarEntry::Library,
        Page::Playlists => SidebarEntry::Playlists,
        Page::Radio => SidebarEntry::Radio,
        Page::Devices => SidebarEntry::Devices,
        Page::Messages => SidebarEntry::Messages,
        Page::Settings => SidebarEntry::Settings,
    }
}

/// The highlight of a row: the cursor's row gets the solid bar while the sidebar has
/// focus. The current entry, and the Settings section that is shown, get the idle bar.
fn row_style(app: &App, entry: SidebarEntry, current: SidebarEntry, dim: bool) -> Style {
    if app.focus == Focus::Sidebar && entry == app.sidebar_cursor {
        return chrome::selection_style(true);
    }
    match entry {
        SidebarEntry::Section(tab) if tab == app.settings_tab => chrome::selection_style(false),
        _ if entry == current => chrome::selection_style(false),
        _ if dim => theme::dim(),
        _ => Style::default(),
    }
}

/// Spotify without a login has nothing to play, so its row is dim.
pub(crate) fn spotify_logged_in(app: &App) -> bool {
    app.spotify_state.login == SpotifyLogin::LoggedIn
}

/// Draws the entries into `area`, one row each, with a blank row above Library and a
/// divider above Devices. Each drawn row is recorded in `app.hits.sidebar`.
pub fn render(frame: &mut Frame, area: Rect, app: &mut App) {
    let current = current_entry(app);
    let logged_in = spotify_logged_in(app);
    let mut y = area.y.saturating_add(1);
    for (entry, label, count) in sidebar_entries(app) {
        if entry == SidebarEntry::Devices {
            if y >= area.bottom() {
                return;
            }
            let divider = Rect {
                x: area.x,
                y,
                width: area.width,
                height: 1,
            };
            let line = chrome::Chrome::STYLE1
                .set
                .horizontal
                .repeat(usize::from(divider.width));
            frame
                .buffer_mut()
                .set_string(divider.x, divider.y, line, theme::border_active());
            y += 1;
        }
        if y >= area.bottom() {
            return;
        }
        let row = Rect {
            x: area.x,
            y,
            width: area.width,
            height: 1,
        };
        let selected = entry == current;
        let dim = entry == SidebarEntry::Spotify && !logged_in;
        let style = row_style(app, entry, current, dim);
        // A section is indented two columns more than the entries above it.
        let indent = if matches!(entry, SidebarEntry::Section(_)) {
            2
        } else {
            0
        };
        let buf = frame.buffer_mut();
        buf.set_style(row, style);
        // One blank column after the frame's border, and one before the divider.
        buf.set_string(row.x + 1 + indent, row.y, &label, style);
        if let Some(count) = count {
            let width = count.chars().count() as u16;
            if width + 2 <= row.width {
                let count_style = if selected { style } else { theme::dim() };
                buf.set_string(row.right() - 1 - width, row.y, count, count_style);
            }
        }
        app.hits.sidebar.push((row, entry));
        y += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{App, Modal};
    use znicz_core::{AudioConfig, spawn_player};

    fn app() -> App {
        let (player, _thread) = spawn_player(AudioConfig::default());
        App::with_library(player, None)
    }

    fn logged_in(app: &mut App) {
        app.spotify_state.login = SpotifyLogin::LoggedIn;
    }

    #[test]
    fn the_current_entry_is_library_unless_spotify_mode_is_on() {
        let mut app = app();
        assert_eq!(current_entry(&app), SidebarEntry::Library);
        logged_in(&mut app);
        app.toggle_spotify_mode();
        assert_eq!(current_entry(&app), SidebarEntry::Spotify);
    }

    #[test]
    fn the_sidebar_highlights_spotify_while_the_mode_is_on() {
        let mut app = app();
        logged_in(&mut app);
        app.toggle_spotify_mode();
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        let state = app.player.state();
        terminal
            .draw(|frame| crate::views::render(frame, &mut app, &state))
            .unwrap();
        let bg_of = |entry: SidebarEntry| {
            let (row, _) = app
                .hits
                .sidebar
                .iter()
                .find(|(_, e)| *e == entry)
                .expect("the entry is drawn");
            terminal.backend().buffer()[(row.x + 1, row.y)].bg
        };
        let idle = theme::selected_idle()
            .bg
            .expect("the highlight has a background");
        assert_eq!(Some(bg_of(SidebarEntry::Spotify)), Some(idle));
        assert_ne!(bg_of(SidebarEntry::Library), idle);
    }

    #[test]
    fn the_six_sections_are_listed_under_settings_while_settings_is_the_page() {
        let mut app = app();
        assert_eq!(sidebar_entries(&app).len(), 7);
        app.page = crate::app::Page::Settings;
        let sections: Vec<SidebarEntry> = sidebar_entries(&app)
            .into_iter()
            .map(|(entry, _, _)| entry)
            .skip(7)
            .collect();
        let expected: Vec<SidebarEntry> = Tab::ALL.into_iter().map(SidebarEntry::Section).collect();
        assert_eq!(sections, expected);
    }

    #[test]
    fn the_sections_are_not_listed_while_spotify_mode_is_on() {
        let mut app = app();
        logged_in(&mut app);
        app.toggle_spotify_mode();
        app.page = crate::app::Page::Settings;
        assert!(app.in_spotify_mode());
        let listed = sidebar_entries(&app)
            .iter()
            .any(|(entry, _, _)| matches!(entry, SidebarEntry::Section(_)));
        assert!(!listed);
    }

    #[test]
    fn a_spotify_click_in_the_mode_keeps_the_mode_and_shows_the_browser() {
        let mut app = app();
        logged_in(&mut app);
        app.open_sidebar_entry(SidebarEntry::Spotify);
        assert!(app.in_spotify_mode());
        app.open_sidebar_entry(SidebarEntry::Devices);
        assert_eq!(app.shown_page(), crate::app::Page::Devices);
        app.open_sidebar_entry(SidebarEntry::Spotify);
        assert!(app.in_spotify_mode(), "the mode is kept (D35)");
        assert_eq!(app.shown_page(), crate::app::Page::Library);
    }

    #[test]
    fn a_spotify_click_without_a_login_opens_settings_on_the_spotify_tab() {
        let mut app = app();
        app.open_sidebar_entry(SidebarEntry::Spotify);
        assert_eq!(app.page, crate::app::Page::Settings);
        assert_eq!(app.settings_tab, Tab::Spotify);
        assert!(!app.in_spotify_mode());
    }

    #[test]
    fn a_library_click_leaves_spotify_mode() {
        let mut app = app();
        logged_in(&mut app);
        app.open_sidebar_entry(SidebarEntry::Spotify);
        app.open_sidebar_entry(SidebarEntry::Library);
        assert!(!app.in_spotify_mode());
    }

    /// Help opened from the Settings page: the stack is the page, then Help.
    fn help_over_settings(app: &mut App) {
        app.page = crate::app::Page::Settings;
        app.help.return_to = Modal::None;
        app.modal = Modal::Help;
    }

    #[test]
    fn a_library_click_with_help_over_settings_closes_everything() {
        let mut app = app();
        help_over_settings(&mut app);
        app.open_sidebar_entry(SidebarEntry::Library);
        assert_eq!(app.modal, Modal::None);
        assert_eq!(app.page, crate::app::Page::Library);
    }

    #[test]
    fn a_settings_click_with_help_over_settings_opens_settings() {
        let mut app = app();
        help_over_settings(&mut app);
        app.open_sidebar_entry(SidebarEntry::Settings);
        assert_eq!(app.modal, Modal::None);
        assert_eq!(app.page, crate::app::Page::Settings);
    }

    /// The default-output picker opened from Settings: it returns to Settings when closed.
    fn default_devices_over_settings(app: &mut App) {
        app.page = crate::app::Page::Settings;
        app.modal = Modal::DefaultDevice;
    }

    #[test]
    fn a_settings_click_with_the_default_device_picker_open_opens_settings() {
        let mut app = app();
        default_devices_over_settings(&mut app);
        app.open_sidebar_entry(SidebarEntry::Settings);
        assert_eq!(app.modal, Modal::None);
        assert_eq!(app.page, crate::app::Page::Settings);
    }

    #[test]
    fn a_library_click_with_the_default_device_picker_open_closes_everything() {
        let mut app = app();
        default_devices_over_settings(&mut app);
        app.open_sidebar_entry(SidebarEntry::Library);
        assert_eq!(app.modal, Modal::None);
    }

    fn press(app: &mut App, code: crossterm::event::KeyCode) {
        app.on_key(crossterm::event::KeyEvent::new(
            code,
            crossterm::event::KeyModifiers::NONE,
        ));
    }

    /// Draws `app` at 120x40 and returns the terminal, so a test can read the highlight.
    fn draw_app(app: &mut App) -> ratatui::Terminal<ratatui::backend::TestBackend> {
        let state = app.player.state();
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 40)).unwrap();
        terminal
            .draw(|frame| crate::views::render(frame, app, &state))
            .unwrap();
        terminal
    }

    /// The row the sidebar drew for `entry`.
    fn drawn_row(app: &App, entry: SidebarEntry) -> ratatui::layout::Rect {
        app.hits
            .sidebar
            .iter()
            .find(|(_, e)| *e == entry)
            .map(|(rect, _)| *rect)
            .unwrap_or_else(|| panic!("{entry:?} is not drawn"))
    }

    /// A left click on the label cell of `entry`'s drawn row.
    fn click_entry(app: &mut App, entry: SidebarEntry) {
        let row = drawn_row(app, entry);
        app.on_mouse(crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
            column: row.x + 1,
            row: row.y,
            modifiers: crossterm::event::KeyModifiers::NONE,
        });
    }

    /// Whether the drawn `entry` has the idle highlight bar.
    fn highlighted(
        app: &App,
        terminal: &ratatui::Terminal<ratatui::backend::TestBackend>,
        entry: SidebarEntry,
    ) -> bool {
        let row = drawn_row(app, entry);
        let bg = terminal.backend().buffer()[(row.x + 1, row.y)].bg;
        Some(bg) == theme::selected_idle().bg
    }

    #[test]
    fn the_current_entry_follows_the_open_page() {
        let mut app = app();
        app.open_page(Page::Radio);
        assert_eq!(current_entry(&app), SidebarEntry::Radio);
        app.open_page(Page::Devices);
        assert_eq!(current_entry(&app), SidebarEntry::Devices);
    }

    #[test]
    fn the_open_page_is_the_highlighted_sidebar_row() {
        let mut app = app();
        app.open_page(Page::Radio);
        let terminal = draw_app(&mut app);
        assert!(highlighted(&app, &terminal, SidebarEntry::Radio));
        assert!(!highlighted(&app, &terminal, SidebarEntry::Library));
    }

    #[test]
    fn a_click_on_a_settings_section_shows_it() {
        let mut app = app();
        app.open_page(Page::Settings);
        draw_app(&mut app);
        click_entry(&mut app, SidebarEntry::Section(Tab::Audio));
        assert_eq!(app.settings_tab, Tab::Audio);
        assert_eq!(app.page, Page::Settings);
        assert_eq!(app.focus, crate::app::Focus::Library);
    }

    #[test]
    fn a_section_click_drops_an_open_value_prompt() {
        let mut app = app();
        // Playback's Crossfade is the slider: Audio's rows are a chooser and a switch.
        press(&mut app, crossterm::event::KeyCode::Char('7'));
        app.open_section(Tab::Playback);
        press(&mut app, crossterm::event::KeyCode::Char('G'));
        press(&mut app, crossterm::event::KeyCode::Enter);
        assert!(app.settings_prompt.is_some());
        draw_app(&mut app);
        click_entry(&mut app, SidebarEntry::Section(Tab::Audio));
        assert!(app.settings_prompt.is_none());
        assert_eq!(app.settings_tab, Tab::Audio);
    }

    #[test]
    fn a_section_highlight_follows_the_section_shown() {
        let mut app = app();
        app.open_page(Page::Settings);
        draw_app(&mut app);
        click_entry(&mut app, SidebarEntry::Section(Tab::Audio));
        let terminal = draw_app(&mut app);
        assert!(highlighted(
            &app,
            &terminal,
            SidebarEntry::Section(Tab::Audio)
        ));
        assert!(!highlighted(
            &app,
            &terminal,
            SidebarEntry::Section(Tab::Playback)
        ));
        assert!(highlighted(&app, &terminal, SidebarEntry::Settings));
    }

    #[test]
    fn opening_settings_from_the_sidebar_shows_the_section_last_used() {
        let mut app = app();
        press(&mut app, crossterm::event::KeyCode::Char('7'));
        app.open_section(Tab::Audio);
        press(&mut app, crossterm::event::KeyCode::Char('2'));
        draw_app(&mut app);
        click_entry(&mut app, SidebarEntry::Settings);
        assert_eq!(app.page, Page::Settings);
        assert_eq!(app.settings_tab, Tab::Audio);
    }

    #[test]
    fn a_page_click_in_spotify_mode_leaves_spotify_mode() {
        let mut app = app();
        logged_in(&mut app);
        draw_app(&mut app);
        click_entry(&mut app, SidebarEntry::Spotify);
        assert!(app.in_spotify_mode());
        draw_app(&mut app);
        click_entry(&mut app, SidebarEntry::Radio);
        assert!(!app.in_spotify_mode());
        assert_eq!(app.page, Page::Radio);
    }

    #[test]
    fn leaving_spotify_mode_returns_the_highlight_to_the_page_that_was_open() {
        let mut app = app();
        logged_in(&mut app);
        app.open_page(Page::Radio);
        draw_app(&mut app);
        click_entry(&mut app, SidebarEntry::Spotify);
        assert_eq!(app.page, Page::Radio, "the click keeps the page");
        let terminal = draw_app(&mut app);
        assert!(highlighted(&app, &terminal, SidebarEntry::Spotify));
        assert!(!highlighted(&app, &terminal, SidebarEntry::Radio));
        app.toggle_spotify_mode();
        assert!(!app.in_spotify_mode());
        assert_eq!(app.page, Page::Radio);
        let terminal = draw_app(&mut app);
        assert!(highlighted(&app, &terminal, SidebarEntry::Radio));
    }

    #[test]
    fn a_click_on_the_open_page_keeps_it_open() {
        let mut app = app();
        app.open_page(Page::Playlists);
        draw_app(&mut app);
        click_entry(&mut app, SidebarEntry::Playlists);
        assert_eq!(app.page, Page::Playlists);
    }
}
