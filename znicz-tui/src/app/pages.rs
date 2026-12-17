//! The pages in the main area: Playlists, Radio, Devices, Messages and Settings.
//! One page is open at a time. Opening a page replaces whatever was open, and
//! closing it returns to the Library.

use super::{App, Modal, View};
use crate::settings::{self, Tab};

/// The page on the main area. `Library` is the main area with no page on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Library,
    Playlists,
    Radio,
    Devices,
    Messages,
    Settings,
}

impl App {
    /// Open `page` in the main area, replacing whatever is open. The page takes the
    /// main area: Stage is left, the queue drawer closes and focus returns to the library.
    pub(crate) fn open_page(&mut self, page: Page) {
        self.close_all_modals();
        self.drop_settings_prompts();
        self.drop_page_filter();
        if self.in_spotify_mode() {
            self.leave_spotify_mode();
        }
        // The login panel is Settings' own: a page that replaces Settings closes it.
        if page != Page::Settings {
            self.close_login_panel();
        }
        self.view = View::Browse;
        self.close_queue();
        self.page = page;
        match page {
            Page::Library => {}
            Page::Playlists => {
                self.playlist_view = None;
                self.reload_playlists();
            }
            Page::Radio => {
                self.playlist_prompt = None;
                self.reload_stations();
            }
            Page::Devices => {}
            Page::Messages => {
                self.toasts.mark_read();
                self.message_cursor.first();
                self.message_h_offset = 0;
            }
            Page::Settings => {
                self.settings_rows =
                    settings::rows(self.settings_tab, &self.library_status.folders);
                self.set_settings_cursor(0);
                self.settings_scroll = 0;
                if self.settings_tab == Tab::Spotify {
                    self.on_spotify_tab_shown();
                }
            }
        }
    }

    /// A Settings section chosen from the sidebar. It shows on the Settings page, which
    /// opens first when it is not open; on the page the section changes as the Tab keys do.
    pub(crate) fn open_section(&mut self, tab: Tab) {
        if self.page == Page::Settings {
            self.switch_settings_tab(tab);
        } else {
            self.settings_tab = tab;
            self.open_page(Page::Settings);
        }
    }

    /// The page's own rows took a click: Playlists moves its cursor to the row, Radio moves
    /// its station cursor, Messages moves its message cursor, Devices moves its device cursor,
    /// and Settings moves its row cursor (a row past the end is not a row).
    pub(crate) fn on_page_row_click(&mut self, index: usize) {
        // The index is a shown row: the rows `/` keeps, when a filter is kept.
        match self.page {
            Page::Playlists => {
                let len = self.playlists_rows();
                self.playlists_cursor_mut().set(index, len);
            }
            Page::Radio => self.station_cursor.set(index, self.station_rows()),
            Page::Messages => {
                self.message_cursor.set(index, self.message_rows());
                self.message_h_offset = 0;
            }
            Page::Devices => {
                let len = self.device_rows();
                self.device_cursor.set(index, len);
            }
            Page::Settings => {
                if index < self.settings_row_count() {
                    self.set_settings_cursor(index);
                }
            }
            Page::Library => {}
        }
    }

    /// Close the open page and its prompts, and return to the Library.
    pub(crate) fn close_page(&mut self) {
        self.leave_messages();
        self.drop_page_filter();
        self.modal = Modal::None;
        self.page = Page::Library;
        self.playlist_prompt = None;
        self.radio_prompt = None;
        self.playlist_view = None;
        self.settings_confirm = None;
        self.spotify_confirm = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Focus;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn app() -> App {
        let (player, _thread) = znicz_core::spawn_player(znicz_core::AudioConfig::default());
        App::with_library(player, None)
    }

    fn press(app: &mut App, code: KeyCode) {
        app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    #[test]
    fn spotify_mode_over_a_page_gives_the_browser_its_keys() {
        use znicz_core::{SpotifyLogin, SpotifyState};
        let mut app = app();
        app.spotify_state = SpotifyState {
            login: SpotifyLogin::LoggedIn,
            ..SpotifyState::default()
        };
        press(&mut app, KeyCode::Char('2'));
        assert_eq!(app.page, Page::Playlists);
        // `O` is bound in Stage and the library, not on a page: enter Spotify mode from Stage.
        press(&mut app, KeyCode::Char('i'));
        press(&mut app, KeyCode::Char('O'));
        assert!(app.in_spotify_mode());
        press(&mut app, KeyCode::Char('i'));
        assert_eq!(
            app.shown_page(),
            Page::Library,
            "Spotify mode covers the page"
        );
        let browser_before = format!("{:?}", app.spotify_browser.level().cursor);
        let devices_before = format!("{:?}", app.device_cursor);
        press(&mut app, KeyCode::Char('j'));
        assert_ne!(
            format!("{:?}", app.spotify_browser.level().cursor),
            browser_before
        );
        assert_eq!(format!("{:?}", app.device_cursor), devices_before);
        // Leaving the mode shows the page again, with the main area focused.
        press(&mut app, KeyCode::Char('O'));
        assert!(!app.in_spotify_mode());
        assert_eq!(app.shown_page(), Page::Playlists);
        assert_eq!(app.focus, Focus::Library);
    }

    #[test]
    fn the_page_key_in_stage_over_its_page_shows_it_in_browse() {
        let mut app = app();
        press(&mut app, KeyCode::Char('2'));
        press(&mut app, KeyCode::Char('i'));
        assert_eq!(app.view, View::Stage);
        assert_eq!(app.shown_page(), Page::Library, "Stage covers the page");
        press(&mut app, KeyCode::Char('2'));
        assert_eq!(app.view, View::Browse);
        assert_eq!(app.page, Page::Playlists);
        assert_eq!(app.shown_page(), Page::Playlists);
    }

    #[test]
    fn the_page_key_in_spotify_mode_over_its_page_leaves_the_mode_and_shows_it() {
        use znicz_core::{SpotifyLogin, SpotifyState};
        let mut app = app();
        app.spotify_state = SpotifyState {
            login: SpotifyLogin::LoggedIn,
            ..SpotifyState::default()
        };
        press(&mut app, KeyCode::Char('2'));
        press(&mut app, KeyCode::Char('i'));
        press(&mut app, KeyCode::Char('O'));
        press(&mut app, KeyCode::Char('i'));
        assert!(app.in_spotify_mode());
        assert_eq!(
            app.page,
            Page::Playlists,
            "the page is hidden under the mode"
        );
        press(&mut app, KeyCode::Char('2'));
        assert!(!app.in_spotify_mode());
        assert_eq!(app.page, Page::Playlists);
        assert_eq!(app.shown_page(), Page::Playlists);
    }

    /// Spotify mode on, with the Connect devices page shown (`4`, then `5`).
    fn connect_devices_app() -> App {
        use znicz_core::{SpotifyLogin, SpotifyState};
        let mut app = app();
        app.spotify_state = SpotifyState {
            login: SpotifyLogin::LoggedIn,
            ..SpotifyState::default()
        };
        press(&mut app, KeyCode::Char('4'));
        press(&mut app, KeyCode::Char('5'));
        assert!(app.in_spotify_mode());
        assert_eq!(app.shown_page(), Page::Devices);
        app
    }

    #[test]
    fn esc_on_the_connect_devices_returns_to_the_spotify_browser() {
        let mut app = connect_devices_app();
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.page, Page::Library);
        assert_eq!(app.shown_page(), Page::Library);
        assert!(app.in_spotify_mode(), "the mode is kept");
    }

    #[test]
    fn four_on_the_connect_devices_returns_to_the_spotify_browser() {
        let mut app = connect_devices_app();
        press(&mut app, KeyCode::Char('4'));
        assert_eq!(app.page, Page::Library);
        assert!(app.in_spotify_mode());
        press(&mut app, KeyCode::Char('4'));
        assert_eq!(app.page, Page::Library, "4 does nothing in the browser");
        assert!(app.in_spotify_mode());
    }

    #[test]
    fn entering_the_mode_from_the_devices_page_shows_the_browser() {
        use crate::views::sidebar::{SidebarEntry, current_entry};
        use znicz_core::{SpotifyLogin, SpotifyState};
        let mut app = app();
        app.spotify_state = SpotifyState {
            login: SpotifyLogin::LoggedIn,
            ..SpotifyState::default()
        };
        press(&mut app, KeyCode::Char('5'));
        assert_eq!(app.page, Page::Devices);
        press(&mut app, KeyCode::Char('4'));
        assert!(app.in_spotify_mode());
        assert_eq!(app.page, Page::Library, "entering shows the browser");
        assert_eq!(app.shown_page(), Page::Library);
        assert_eq!(current_entry(&app), SidebarEntry::Spotify);
    }

    #[test]
    fn two_in_the_mode_leaves_it_and_opens_playlists() {
        let mut app = connect_devices_app();
        press(&mut app, KeyCode::Char('2'));
        assert!(!app.in_spotify_mode());
        assert_eq!(app.page, Page::Playlists);
        assert_eq!(app.shown_page(), Page::Playlists);
    }

    #[test]
    fn leaving_the_mode_from_the_connect_devices_with_o_shows_the_library() {
        let mut app = connect_devices_app();
        press(&mut app, KeyCode::Char('O'));
        assert!(!app.in_spotify_mode());
        assert_eq!(app.page, Page::Library);
        assert_eq!(app.shown_page(), Page::Library);
    }

    #[test]
    fn leaving_the_mode_with_o_returns_to_the_devices_page_it_was_entered_from() {
        use znicz_core::{SpotifyLogin, SpotifyState};
        let mut app = app();
        app.spotify_state = SpotifyState {
            login: SpotifyLogin::LoggedIn,
            ..SpotifyState::default()
        };
        press(&mut app, KeyCode::Char('5'));
        press(&mut app, KeyCode::Char('4'));
        assert!(app.in_spotify_mode());
        assert_eq!(
            app.shown_page(),
            Page::Library,
            "entering shows the browser"
        );
        press(&mut app, KeyCode::Char('O'));
        assert!(!app.in_spotify_mode());
        assert_eq!(
            app.page,
            Page::Devices,
            "O returns to the page open before the mode"
        );
        assert_eq!(app.shown_page(), Page::Devices);
    }

    #[test]
    fn close_all_modals_ends_on_the_library_page() {
        let mut app = app();
        press(&mut app, KeyCode::Char('2'));
        press(&mut app, KeyCode::Char('?'));
        app.close_all_modals();
        assert_eq!(app.page, Page::Library);
        assert_eq!(app.modal, Modal::None);
    }

    #[test]
    fn help_over_a_page_ignores_digits_and_esc_returns_to_the_page() {
        let mut app = app();
        press(&mut app, KeyCode::Char('7'));
        press(&mut app, KeyCode::Char('?'));
        assert_eq!(app.modal, Modal::Help);
        // Help binds no page key: a digit does nothing while Help is open.
        press(&mut app, KeyCode::Char('3'));
        assert_eq!(app.modal, Modal::Help);
        assert_eq!(app.page, Page::Settings);
        // Help closes back to the page, with no popup over it.
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.modal, Modal::None);
        assert_eq!(app.page, Page::Settings);
    }

    #[test]
    fn seven_in_the_default_output_chooser_returns_to_settings() {
        let mut app = app();
        press(&mut app, KeyCode::Char('7'));
        app.open_section(Tab::Audio);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.modal, Modal::DefaultDevice);
        assert_eq!(app.page, Page::Settings);
        press(&mut app, KeyCode::Char('7'));
        assert_eq!(app.page, Page::Settings);
        assert_eq!(app.modal, Modal::None);
    }

    #[test]
    fn comma_in_the_default_output_chooser_opens_the_devices_page() {
        let mut app = app();
        press(&mut app, KeyCode::Char('7'));
        app.open_section(Tab::Audio);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('5'));
        assert_eq!(app.page, Page::Devices);
        assert_eq!(app.modal, Modal::None);
    }

    #[test]
    fn opening_settings_keeps_the_section_last_used() {
        let mut app = app();
        press(&mut app, KeyCode::Char('7'));
        app.open_section(Tab::Audio);
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('7'));
        assert_eq!(app.page, Page::Settings);
        assert_eq!(app.settings_tab, Tab::Audio);
    }

    #[test]
    fn esc_closes_a_settings_value_prompt_first_and_keeps_the_settings_page() {
        let mut app = app();
        press(&mut app, KeyCode::Char('7'));
        app.open_section(Tab::Playback);
        press(&mut app, KeyCode::Enter);
        assert!(app.settings_prompt.is_some());
        press(&mut app, KeyCode::Esc);
        assert!(app.settings_prompt.is_none());
        assert_eq!(app.page, Page::Settings);
    }

    #[test]
    fn four_enters_spotify_mode_once_and_does_nothing_in_it() {
        use znicz_core::{SpotifyLogin, SpotifyState};
        let mut app = app();
        app.spotify_state = SpotifyState {
            login: SpotifyLogin::LoggedIn,
            ..SpotifyState::default()
        };
        press(&mut app, KeyCode::Char('4'));
        assert!(app.in_spotify_mode());
        press(&mut app, KeyCode::Char('4'));
        assert!(app.in_spotify_mode(), "4 does nothing in the mode");
    }

    #[test]
    fn a_digit_over_the_default_output_chooser_opens_its_page() {
        let mut app = app();
        press(&mut app, KeyCode::Char('7'));
        app.open_section(Tab::Audio);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.modal, Modal::DefaultDevice);
        press(&mut app, KeyCode::Char('2'));
        assert_eq!(app.page, Page::Playlists);
        assert_eq!(app.modal, Modal::None);
    }
}
