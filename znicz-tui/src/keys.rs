//! The keymap, written down once.
//!
//! Every key with a footer hint or a help row is in `keymap::TABLE`. This
//! module derives the footer hints, the `?` hint and the help sections from
//! that table, so the two cannot drift.

use crate::keymap::{self, Action, Group};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::HashMap;
use std::sync::LazyLock;

/// One documented binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    pub keys: &'static str,
    pub action: &'static str,
}

/// Where the user is: picks the footer hints and the help tab `?` opens on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Context {
    Library,
    LibraryTree,
    Search,
    FolderPrompt,
    Queue,
    Devices,
    Settings,
    /// The sidebar has keyboard focus, on Browse with no popup: `j`/`k` move its cursor.
    Sidebar,
    /// Settings with a slider's typed value open: keys type, Enter saves.
    SettingsPrompt,
    /// Settings with the Spotify login panel open: `c`, Enter and Esc are the panel's.
    SettingsLogin,
    Stage,
    Playlists,
    /// The rows of one saved playlist, open on the Playlists page (`l`).
    PlaylistView,
    /// The `L` picker of saved playlists.
    PlaylistPicker,
    Radio,
    Messages,
    Update,
    Prompt,
    StationPrompt,
    Help,
    /// Help with its filter row taking keys.
    HelpFilter,
    /// A page's `/` filter prompt, taking keys: text, Enter keeps, Esc clears.
    PageFilter,
    /// Spotify mode, the browser column.
    SpotifyBrowse,
    /// Spotify mode, the search prompt.
    SpotifySearch,
    /// Spotify mode, the Stage.
    SpotifyStage,
    /// Spotify mode, the queue drawer.
    SpotifyQueue,
    /// Spotify mode, the Connect device list.
    SpotifyDevices,
}

/// One clickable footer hint: what it says and the key a click sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hint {
    pub label: &'static str,
    pub key: KeyEvent,
}

/// Opens the Messages list; the footer appends the unread count.
pub const MESSAGES_OPEN: Hint = Hint {
    label: "6 messages",
    key: KeyEvent::new(KeyCode::Char('6'), KeyModifiers::NONE),
};

/// Drawn at the right end of the footer in every context where `?` opens help.
pub const MORE: Hint = Hint {
    label: "? more",
    key: KeyEvent::new(KeyCode::Char('?'), KeyModifiers::NONE),
};

/// Footer hints of every context, in table order, built once.
static HINTS: LazyLock<HashMap<Context, Vec<Hint>>> = LazyLock::new(|| {
    keymap::KEY_CONTEXTS
        .iter()
        .chain(keymap::TEXT_CONTEXTS)
        .map(|&context| {
            let hints = keymap::TABLE
                .iter()
                .filter(|e| e.contexts.contains(&context))
                .filter_map(|e| e.hint.map(|label| Hint { label, key: e.key }))
                .collect();
            (context, hints)
        })
        .collect()
});

/// Footer hints for a context, most important first.
pub fn context_hints(context: Context) -> &'static [Hint] {
    HINTS.get(&context).map_or(&[][..], Vec::as_slice)
}

/// The right-aligned `? more` hint, or `None` where `?` is typed text or does not open help.
pub fn more_hint(context: Context) -> Option<Hint> {
    (keymap::action_for(context, MORE.key) == Some(Action::OpenHelp)).then_some(MORE)
}

/// Title of the section holding this context's own keys, if it has a table.
pub fn context_title(context: Context) -> Option<&'static str> {
    match context {
        Context::Library | Context::LibraryTree | Context::Search => Some("Library"),
        Context::FolderPrompt => None,
        Context::Queue => Some("Queue"),
        Context::Devices => Some("Devices"),
        Context::Settings | Context::SettingsPrompt | Context::SettingsLogin => Some("Settings"),
        Context::Sidebar => None,
        Context::Stage => Some("Stage"),
        Context::Playlists => Some("Playlists"),
        Context::PlaylistView => Some("Playlist view"),
        Context::Radio => Some("Radio"),
        Context::Messages => Some("Messages"),
        Context::Help => Some("Help"),
        Context::SpotifyBrowse
        | Context::SpotifySearch
        | Context::SpotifyStage
        | Context::SpotifyQueue
        | Context::SpotifyDevices => Some("Spotify"),
        Context::Update
        | Context::Prompt
        | Context::StationPrompt
        | Context::HelpFilter
        | Context::PageFilter
        | Context::PlaylistPicker => None,
    }
}

/// A help tab. Everywhere lists the keys shared by every area; each other tab
/// lists one area's own extras, so a binding lives on exactly one tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HelpTab {
    Everywhere,
    Library,
    Queue,
    Playlists,
    Radio,
    Spotify,
    Devices,
    Messages,
    Settings,
    Stage,
}

/// Every help tab, Everywhere first.
pub const HELP_TABS: &[HelpTab] = &[
    HelpTab::Everywhere,
    HelpTab::Library,
    HelpTab::Queue,
    HelpTab::Playlists,
    HelpTab::Radio,
    HelpTab::Spotify,
    HelpTab::Devices,
    HelpTab::Messages,
    HelpTab::Settings,
    HelpTab::Stage,
];

/// The tab `?` opens on. The sidebar, Help itself and the text prompts have no
/// tab of their own, so they open on Everywhere. The Connect devices page is
/// the Devices tab.
pub fn help_tab_of(context: Context) -> HelpTab {
    match context {
        Context::Library | Context::LibraryTree | Context::Search | Context::FolderPrompt => {
            HelpTab::Library
        }
        Context::Queue => HelpTab::Queue,
        Context::Playlists | Context::PlaylistView | Context::PlaylistPicker => HelpTab::Playlists,
        Context::Radio => HelpTab::Radio,
        Context::Devices | Context::SpotifyDevices => HelpTab::Devices,
        Context::Messages => HelpTab::Messages,
        Context::Settings | Context::SettingsPrompt | Context::SettingsLogin => HelpTab::Settings,
        Context::Stage => HelpTab::Stage,
        Context::SpotifyBrowse
        | Context::SpotifySearch
        | Context::SpotifyStage
        | Context::SpotifyQueue => HelpTab::Spotify,
        Context::Sidebar
        | Context::Update
        | Context::Prompt
        | Context::StationPrompt
        | Context::Help
        | Context::HelpFilter
        | Context::PageFilter => HelpTab::Everywhere,
    }
}

/// The tab's name on the tab row and in the title.
pub fn tab_title(tab: HelpTab) -> &'static str {
    match tab {
        HelpTab::Everywhere => "Everywhere",
        HelpTab::Library => "Library",
        HelpTab::Queue => "Queue",
        HelpTab::Playlists => "Playlists",
        HelpTab::Radio => "Radio",
        HelpTab::Spotify => "Spotify",
        HelpTab::Devices => "Devices",
        HelpTab::Messages => "Messages",
        HelpTab::Settings => "Settings",
        HelpTab::Stage => "Stage",
    }
}

/// A titled group of bindings in the help overlay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub title: &'static str,
    pub bindings: Vec<Binding>,
}

/// The sections of one tab, in display order. A tab whose keys are all on
/// Everywhere has none.
pub fn tab_sections(tab: HelpTab) -> Vec<Section> {
    let section = |title: &'static str, group: Group| Section {
        title,
        bindings: keymap::help_rows(group),
    };
    let mut sections = match tab {
        HelpTab::Everywhere => vec![
            section("Navigation", Group::Navigation),
            section("Switching", Group::Switching),
            section("Shared", Group::Shared),
            section("Playback", Group::Playback),
        ],
        HelpTab::Playlists => vec![
            section("Playlists", Group::Area("Playlists")),
            section("Playlist view", Group::Area("Playlist view")),
        ],
        HelpTab::Spotify => vec![section("Spotify", Group::Area("Spotify"))],
        other => {
            let title = tab_title(other);
            vec![section(title, Group::Area(title))]
        }
    };
    sections.retain(|s| !s.bindings.is_empty());
    sections
}

/// One binding that matches a filter, and the tab it lives on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FilterRow {
    pub tab: HelpTab,
    pub binding: Binding,
}

/// Every binding of every tab whose keys or action contain `query`, ignoring
/// case, in tab order. A blank query matches everything.
pub fn filter_help(query: &str) -> Vec<FilterRow> {
    let query = query.trim().to_lowercase();
    let mut rows = Vec::new();
    for &tab in HELP_TABS {
        for section in tab_sections(tab) {
            for binding in section.bindings {
                let matches = query.is_empty()
                    || binding.keys.to_lowercase().contains(&query)
                    || binding.action.to_lowercase().contains(&query);
                if matches {
                    rows.push(FilterRow { tab, binding });
                }
            }
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::{self, Group};

    fn playback() -> Vec<Binding> {
        keymap::help_rows(Group::Playback)
    }

    fn navigation() -> Vec<Binding> {
        keymap::help_rows(Group::Navigation)
    }

    fn area(title: &'static str) -> Vec<Binding> {
        keymap::help_rows(Group::Area(title))
    }

    /// Every binding on the Everywhere tab.
    fn everywhere() -> Vec<Binding> {
        tab_sections(HelpTab::Everywhere)
            .into_iter()
            .flat_map(|s| s.bindings)
            .collect()
    }

    fn titles(sections: &[Section]) -> Vec<&'static str> {
        sections.iter().map(|s| s.title).collect()
    }

    #[test]
    fn seek_lives_on_the_arrows_and_h_l_move() {
        assert!(
            playback()
                .iter()
                .any(|b| b.keys == "→ / ←" && b.action.contains("5s"))
        );
        assert!(
            playback()
                .iter()
                .any(|b| b.keys == "Shift-→ / Shift-←" && b.action.contains("30s"))
        );
        assert!(playback().iter().all(|b| {
            !b.keys
                .split(" / ")
                .any(|k| matches!(k, "h" | "l" | "H" | "L"))
        }));
        assert!(navigation().iter().any(|b| b.keys == "h / l"));
    }

    #[test]
    fn every_binding_documents_both_a_key_and_an_action() {
        for entry in keymap::TABLE {
            if let Some((_, binding)) = &entry.help {
                assert!(!binding.keys.is_empty());
                assert!(!binding.action.is_empty());
            }
        }
    }

    const ALL_CONTEXTS: [Context; 27] = [
        Context::Library,
        Context::LibraryTree,
        Context::Search,
        Context::FolderPrompt,
        Context::Queue,
        Context::Devices,
        Context::Settings,
        Context::Sidebar,
        Context::SettingsPrompt,
        Context::SettingsLogin,
        Context::Stage,
        Context::Playlists,
        Context::PlaylistView,
        Context::PlaylistPicker,
        Context::Radio,
        Context::Messages,
        Context::Update,
        Context::Prompt,
        Context::StationPrompt,
        Context::Help,
        Context::HelpFilter,
        Context::PageFilter,
        Context::SpotifyBrowse,
        Context::SpotifySearch,
        Context::SpotifyStage,
        Context::SpotifyQueue,
        Context::SpotifyDevices,
    ];

    /// Columns a hint row needs: labels plus ` · ` between them.
    fn row_width(hints: &[Hint]) -> usize {
        let labels: usize = hints.iter().map(|h| h.label.chars().count()).sum();
        labels + 3 * hints.len().saturating_sub(1)
    }

    #[test]
    // Later hints drop first on narrow terminals.
    fn every_context_fits_a_wide_footer_with_more() {
        for context in ALL_CONTEXTS {
            let mut width = row_width(context_hints(context));
            if let Some(more) = more_hint(context) {
                width += 3 + more.label.chars().count();
            }
            assert!(width <= 110, "{context:?} needs {width} columns");
        }
    }

    #[test]
    fn more_shows_only_where_question_mark_opens_help() {
        for context in ALL_CONTEXTS {
            match context {
                Context::Search
                | Context::FolderPrompt
                | Context::Prompt
                | Context::StationPrompt
                | Context::SettingsPrompt
                | Context::Update
                | Context::Help
                | Context::HelpFilter
                | Context::PageFilter
                | Context::PlaylistPicker
                | Context::SpotifySearch => {
                    assert_eq!(more_hint(context), None, "{context:?}")
                }
                _ => assert_eq!(more_hint(context), Some(MORE), "{context:?}"),
            }
        }
        assert_eq!(MORE.key.code, KeyCode::Char('?'));
    }

    #[test]
    fn library_hints_lead_with_pause_and_label_the_messages_key() {
        let labels: Vec<&str> = context_hints(Context::Library)
            .iter()
            .map(|h| h.label)
            .collect();
        assert_eq!(
            labels,
            [
                "Space pause",
                "/ search",
                "a add",
                "] queue",
                "F add folder",
                "6 messages"
            ]
        );
    }

    #[test]
    fn the_playlist_view_footer_names_its_keys() {
        let labels: Vec<&str> = context_hints(Context::PlaylistView)
            .iter()
            .map(|h| h.label)
            .collect();
        assert_eq!(
            labels,
            [
                "Enter play",
                "J jump",
                "d delete",
                "Alt-↑↓ move",
                "Esc back"
            ]
        );
        assert_eq!(help_tab_of(Context::PlaylistView), HelpTab::Playlists);
        // The view has no section of its own: its `A` is listed once, on Everywhere (M3).
        assert!(!titles(&tab_sections(HelpTab::Playlists)).contains(&"Playlist view"));
    }

    #[test]
    fn the_tree_offers_expand_with_l_and_pause_with_space() {
        let labels: Vec<&str> = context_hints(Context::LibraryTree)
            .iter()
            .map(|h| h.label)
            .collect();
        assert!(labels.contains(&"l expand"), "{labels:?}");
        assert!(labels.contains(&"Space pause"), "{labels:?}");
        assert!(!labels.contains(&"o expand"), "{labels:?}");
    }

    #[test]
    fn each_hint_sends_the_key_its_label_names() {
        for context in ALL_CONTEXTS {
            for hint in context_hints(context) {
                let token = hint.label.split_once(' ').map(|(k, _)| k).unwrap();
                let expected = match token {
                    "Space" => KeyCode::Char(' '),
                    "Enter" => KeyCode::Enter,
                    "Esc" => KeyCode::Esc,
                    "Tab" => KeyCode::Tab,
                    "←/→" => KeyCode::Right,
                    "↓" => KeyCode::Down,
                    "Alt-↑↓" => KeyCode::Down,
                    "Ctrl-r" => KeyCode::Char('r'),
                    one => KeyCode::Char(one.chars().next().unwrap()),
                };
                // Alt-↑↓ sends Alt-↓ and Ctrl-r sends Ctrl-r; the rest send no modifier.
                let modifiers = match token {
                    "Alt-↑↓" => KeyModifiers::ALT,
                    "Ctrl-r" => KeyModifiers::CONTROL,
                    _ => KeyModifiers::NONE,
                };
                assert_eq!(hint.key.code, expected, "{context:?}: {}", hint.label);
                assert_eq!(hint.key.modifiers, modifiers, "{context:?}: {}", hint.label);
            }
        }
    }

    #[test]
    fn help_tab_starts_with_the_context_then_everywhere() {
        assert_eq!(help_tab_of(Context::Queue), HelpTab::Queue);
        assert_eq!(titles(&tab_sections(HelpTab::Queue)), ["Queue"]);
        assert_eq!(
            titles(&tab_sections(HelpTab::Everywhere)),
            ["Navigation", "Switching", "Shared", "Playback"]
        );
        assert_eq!(HELP_TABS[0], HelpTab::Everywhere);
        assert_eq!(HELP_TABS.len(), 10);
    }

    #[test]
    fn tree_and_search_open_help_on_library() {
        for context in [Context::Library, Context::LibraryTree, Context::Search] {
            assert_eq!(help_tab_of(context), HelpTab::Library, "{context:?}");
        }
    }

    #[test]
    fn u_is_listed_under_everywhere() {
        assert!(
            everywhere()
                .iter()
                .any(|b| b.keys == "u" && b.action == "check for updates")
        );
        assert_eq!(help_tab_of(Context::Help), HelpTab::Everywhere);
    }

    #[test]
    fn prompts_have_no_context_section() {
        for context in [Context::Prompt, Context::StationPrompt] {
            assert_eq!(help_tab_of(context), HelpTab::Everywhere, "{context:?}");
            assert_eq!(context_title(context), None);
        }
    }

    #[test]
    fn the_filter_matches_actions_ignoring_case() {
        let rows = filter_help("VOL");
        // The volume rows are shared, so they live on Everywhere alone.
        assert!(rows.iter().any(|r| r.tab == HelpTab::Everywhere));
        assert!(rows.iter().all(|r| r.tab == HelpTab::Everywhere));
        assert!(
            rows.iter()
                .all(|r| r.binding.action.to_lowercase().contains("volume"))
        );
    }

    #[test]
    fn the_filter_matches_key_text() {
        let rows = filter_help("del");
        assert!(
            rows.iter()
                .any(|r| r.tab == HelpTab::Queue && r.binding.keys == "d / Del")
        );
    }

    #[test]
    fn a_blank_filter_keeps_everything_and_a_miss_keeps_nothing() {
        let total: usize = HELP_TABS
            .iter()
            .map(|&tab| {
                tab_sections(tab)
                    .iter()
                    .map(|s| s.bindings.len())
                    .sum::<usize>()
            })
            .sum();
        assert_eq!(filter_help("  ").len(), total);
        assert!(filter_help("zzzz").is_empty());
    }

    #[test]
    fn table_backed_hints_name_a_documented_key() {
        for context in [
            Context::Library,
            Context::LibraryTree,
            Context::Queue,
            Context::Devices,
            Context::Stage,
            Context::Playlists,
            Context::PlaylistView,
            Context::Radio,
            Context::Messages,
        ] {
            // A hint's key is documented on its own tab or on Everywhere.
            let documented: Vec<Binding> = tab_sections(help_tab_of(context))
                .into_iter()
                .chain(tab_sections(HelpTab::Everywhere))
                .flat_map(|s| s.bindings)
                .collect();
            for hint in context_hints(context) {
                let token = hint.label.split_once(' ').map(|(k, _)| k).unwrap();
                let digit = token.parse::<u8>().is_ok_and(|d| (1..=7).contains(&d));
                assert!(
                    documented.iter().any(|b| {
                        b.keys.split(" / ").any(|k| k == token)
                            // The digit row documents each digit that a hint sends.
                            || (digit && b.keys == "1–7")
                    }),
                    "{context:?}: hint {:?} has no binding on its tabs",
                    hint.label
                );
            }
        }
    }

    #[test]
    fn the_global_table_keeps_its_letters() {
        let has = |keys: &str, action: &str| {
            playback()
                .iter()
                .any(|b| b.keys == keys && b.action.contains(action))
        };
        assert!(
            everywhere()
                .iter()
                .any(|b| b.keys == "1–7" && b.action.contains("sidebar entry"))
        );
        assert!(has("p", "previous"));
        assert!(has("e", "repeat"));
        assert!(!has("r", "reload"), "r is retired; Ctrl-r reloads");
        assert!(has("v / i", "now playing"));
        assert!(playback().iter().any(|b| b.keys.contains("Alt-→")));
        assert!(playback().iter().all(|b| !b.keys.contains('N')));
        assert!(
            playback()
                .iter()
                .all(|b| !b.keys.contains('<') && !b.keys.contains('>'))
        );
        assert!(area("Library").iter().all(|b| b.keys != "R"));
        assert!(
            everywhere()
                .iter()
                .any(|b| b.keys == "Ctrl-r" && b.action.contains("rescan"))
        );
        assert!(
            everywhere()
                .iter()
                .any(|b| b.keys == "Tab" && b.action.contains("next area"))
        );
    }

    #[test]
    fn spotify_table_lists_the_mode_keys() {
        // Keys every Spotify context shares with Everywhere (Enter, Ctrl-r, /, a) are
        // listed once, on Everywhere; the Spotify tab lists the rest.
        let mode_keys = [
            "O",
            "v",
            "i",
            "Esc",
            "h",
            "l",
            "Enter",
            "Ctrl-r",
            "/",
            "a",
            "]",
            "Space",
            "n",
            "p",
            "←",
            "→",
            "Shift-←",
            "Shift-→",
            "+",
            "-",
            "m",
            "e",
            "z",
            "s",
            "A",
            "L",
            "F",
            "J",
            "PgDn",
            "PgUp",
        ];
        let documented: Vec<String> = tab_sections(HelpTab::Spotify)
            .into_iter()
            .chain(tab_sections(HelpTab::Everywhere))
            .flat_map(|s| s.bindings)
            .flat_map(|b| b.keys.split(" / ").map(str::to_owned).collect::<Vec<_>>())
            .collect();
        for key in mode_keys {
            assert!(
                documented.iter().any(|k| k == key),
                "no Spotify help for {key:?}"
            );
        }
    }
}
