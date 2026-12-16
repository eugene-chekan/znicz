//! The pages in the main area: Playlists, Radio, Devices, Messages and Settings.
//! One page is open at a time. Opening a page replaces whatever was open, and
//! closing it returns to the Library.

use super::{App, DevicesMode, Modal, View};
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

/// The legacy `Modal` a page opens with while the old popups still draw. Tasks 2
/// to 5 remove each page's `Modal` variant; this function goes with the last one.
fn bridged_modal(page: Page) -> Modal {
    match page {
        Page::Library => Modal::None,
        Page::Playlists => Modal::Playlists,
        Page::Radio => Modal::Radio,
        Page::Devices => Modal::Devices,
        Page::Messages => Modal::Messages,
        Page::Settings => Modal::Settings,
    }
}

impl App {
    /// A page's key: open `page`, or close it if it is the page open now.
    pub(crate) fn toggle_page(&mut self, page: Page) {
        if self.page == page {
            self.close_page();
        } else {
            self.open_page(page);
        }
    }

    /// Open `page` in the main area, replacing whatever is open. The page takes the
    /// main area: Stage is left, the queue drawer closes and focus returns to the library.
    pub(crate) fn open_page(&mut self, page: Page) {
        // Messages is tidied while it is still on screen, before the close below.
        if self.page == Page::Messages {
            self.leave_messages();
        }
        self.close_all_modals();
        if self.in_spotify_mode() {
            self.leave_spotify_mode();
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
            Page::Devices => self.devices_mode = DevicesMode::Switch,
            Page::Messages => {
                self.toasts.mark_read();
                self.message_cursor.first();
                self.message_h_offset = 0;
            }
            Page::Settings => {
                self.settings_on_tab_bar = false;
                self.settings_rows =
                    settings::rows(self.settings_tab, &self.library_status.folders);
                self.set_settings_cursor(0);
                self.settings_scroll = 0;
                if self.settings_tab == Tab::Spotify {
                    self.on_spotify_tab_shown();
                }
            }
        }
        self.modal = bridged_modal(page);
    }

    /// Close the open page and its prompts, and return to the Library.
    pub(crate) fn close_page(&mut self) {
        self.leave_messages();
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
    fn bridged_modal_is_none_for_the_library() {
        assert_eq!(bridged_modal(Page::Library), Modal::None);
    }

    #[test]
    fn opening_settings_keeps_the_section_last_used() {
        let mut app = app();
        press(&mut app, KeyCode::Char('S'));
        press(&mut app, KeyCode::Char('2'));
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('S'));
        assert_eq!(app.page, Page::Settings);
        assert_eq!(app.settings_tab, Tab::Audio);
    }

    #[test]
    fn esc_closes_a_settings_value_prompt_first_and_keeps_the_settings_page() {
        let mut app = app();
        press(&mut app, KeyCode::Char('S'));
        press(&mut app, KeyCode::Char('3'));
        press(&mut app, KeyCode::Enter);
        assert!(app.settings_prompt.is_some());
        press(&mut app, KeyCode::Esc);
        assert!(app.settings_prompt.is_none());
        assert_eq!(app.page, Page::Settings);
    }
}
