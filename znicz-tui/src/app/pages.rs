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
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn app() -> App {
        let (player, _thread) = znicz_core::spawn_player(znicz_core::AudioConfig::default());
        App::with_library(player, None)
    }

    fn press(app: &mut App, code: KeyCode) {
        app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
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
        press(&mut app, KeyCode::Char('6'));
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
        press(&mut app, KeyCode::Char('6'));
        app.open_section(Tab::Audio);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.modal, Modal::DefaultDevice);
        assert_eq!(app.page, Page::Settings);
        press(&mut app, KeyCode::Char('6'));
        assert_eq!(app.page, Page::Settings);
        assert_eq!(app.modal, Modal::None);
    }

    #[test]
    fn comma_in_the_default_output_chooser_opens_the_devices_page() {
        let mut app = app();
        press(&mut app, KeyCode::Char('6'));
        app.open_section(Tab::Audio);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('4'));
        assert_eq!(app.page, Page::Devices);
        assert_eq!(app.modal, Modal::None);
    }

    #[test]
    fn opening_settings_keeps_the_section_last_used() {
        let mut app = app();
        press(&mut app, KeyCode::Char('6'));
        app.open_section(Tab::Audio);
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('6'));
        assert_eq!(app.page, Page::Settings);
        assert_eq!(app.settings_tab, Tab::Audio);
    }

    #[test]
    fn esc_closes_a_settings_value_prompt_first_and_keeps_the_settings_page() {
        let mut app = app();
        press(&mut app, KeyCode::Char('6'));
        app.open_section(Tab::Playback);
        press(&mut app, KeyCode::Enter);
        assert!(app.settings_prompt.is_some());
        press(&mut app, KeyCode::Esc);
        assert!(app.settings_prompt.is_none());
        assert_eq!(app.page, Page::Settings);
    }

    #[test]
    fn a_digit_over_the_default_output_chooser_opens_its_page() {
        let mut app = app();
        press(&mut app, KeyCode::Char('6'));
        app.open_section(Tab::Audio);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.modal, Modal::DefaultDevice);
        press(&mut app, KeyCode::Char('2'));
        assert_eq!(app.page, Page::Playlists);
        assert_eq!(app.modal, Modal::None);
    }
}
