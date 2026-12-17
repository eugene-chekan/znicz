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

/// Where the user is: picks the footer hints and the first help section.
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

/// Area sections, in the order they appear when they are not first.
const AREAS: &[&str] = &[
    "Library",
    "Queue",
    "Playlists",
    "Playlist view",
    "Radio",
    "Devices",
    "Settings",
    "Stage",
    "Messages",
    "Help",
    "Spotify",
];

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

/// A titled group of bindings in the help overlay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub title: &'static str,
    pub bindings: Vec<Binding>,
    /// Belongs to another context: drawn dim, after the sections that apply now.
    pub dim: bool,
}

/// Help in display order: this context, Playback, Navigation, then the rest dim.
pub fn help_sections(context: Context) -> Vec<Section> {
    let first = context_title(context);
    let mut sections = Vec::new();
    if let Some(title) = first {
        sections.push(Section {
            title,
            bindings: keymap::help_rows(Group::Area(title)),
            dim: false,
        });
    }
    sections.push(Section {
        title: "Playback",
        bindings: keymap::help_rows(Group::Playback),
        dim: false,
    });
    sections.push(Section {
        title: "Navigation",
        bindings: keymap::help_rows(Group::Navigation),
        dim: false,
    });
    for &title in AREAS {
        if Some(title) != first {
            sections.push(Section {
                title,
                bindings: keymap::help_rows(Group::Area(title)),
                dim: true,
            });
        }
    }
    sections
}

/// Keep bindings whose keys or action contain `query`, ignoring case.
///
/// Sections left empty are dropped. A blank query keeps everything.
pub fn filter_sections(sections: Vec<Section>, query: &str) -> Vec<Section> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return sections;
    }
    sections
        .into_iter()
        .filter_map(|mut section| {
            section.bindings.retain(|b| {
                b.keys.to_lowercase().contains(&query) || b.action.to_lowercase().contains(&query)
            });
            (!section.bindings.is_empty()).then_some(section)
        })
        .collect()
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
        assert_eq!(
            help_sections(Context::PlaylistView)[0].title,
            "Playlist view"
        );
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

    fn titles(sections: &[Section]) -> Vec<&'static str> {
        sections.iter().map(|s| s.title).collect()
    }

    #[test]
    fn help_starts_with_the_context_then_playback_and_navigation() {
        let sections = help_sections(Context::Queue);
        assert_eq!(
            titles(&sections),
            [
                "Queue",
                "Playback",
                "Navigation",
                "Library",
                "Playlists",
                "Playlist view",
                "Radio",
                "Devices",
                "Settings",
                "Stage",
                "Messages",
                "Help",
                "Spotify"
            ]
        );
        let dims: Vec<bool> = sections.iter().map(|s| s.dim).collect();
        assert_eq!(
            dims,
            [
                false, false, false, true, true, true, true, true, true, true, true, true, true
            ]
        );
    }

    #[test]
    fn tree_and_search_open_help_on_library() {
        for context in [Context::Library, Context::LibraryTree, Context::Search] {
            assert_eq!(help_sections(context)[0].title, "Library", "{context:?}");
        }
    }

    #[test]
    fn help_lists_the_update_key_first() {
        let sections = help_sections(Context::Help);
        assert_eq!(sections[0].title, "Help");
        assert!(sections[0].bindings.iter().any(|b| b.keys == "u"));
    }

    #[test]
    fn prompts_have_no_context_section() {
        for context in [Context::Prompt, Context::StationPrompt] {
            let sections = help_sections(context);
            assert_eq!(sections[0].title, "Playback", "{context:?}");
            assert_eq!(sections.len(), 13, "every table still listed once");
            assert_eq!(context_title(context), None);
        }
    }

    #[test]
    fn the_filter_matches_actions_ignoring_case() {
        let sections = filter_sections(help_sections(Context::Library), "VOL");
        // The dim Spotify table has a volume row too.
        assert_eq!(titles(&sections), ["Playback", "Spotify"]);
        assert!(
            sections
                .iter()
                .flat_map(|s| s.bindings.iter())
                .all(|b| b.action.contains("volume"))
        );
    }

    #[test]
    fn the_filter_matches_key_text() {
        let sections = filter_sections(help_sections(Context::Library), "del");
        assert!(
            sections
                .iter()
                .flat_map(|s| s.bindings.iter())
                .any(|b| b.keys == "d / Del")
        );
    }

    #[test]
    fn a_blank_filter_keeps_everything_and_a_miss_keeps_nothing() {
        let all = help_sections(Context::Queue);
        assert_eq!(filter_sections(all.clone(), "  "), all);
        assert!(filter_sections(all, "zzzz").is_empty());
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
            let sections = help_sections(context);
            let documented: Vec<Binding> = sections
                .iter()
                .filter(|s| !s.dim)
                .flat_map(|s| s.bindings.iter().copied())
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
                    "{context:?}: hint {:?} has no binding in its help sections",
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
        assert!(has("1–7", "sidebar entry"));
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
            area("Devices")
                .iter()
                .any(|b| b.keys == "Ctrl-r" && b.action.contains("rescan"))
        );
        assert!(
            area("Library")
                .iter()
                .any(|b| b.keys == "Ctrl-r" && b.action.contains("rescan"))
        );
    }

    #[test]
    fn spotify_table_lists_the_mode_keys() {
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
        for context in [
            Context::SpotifyBrowse,
            Context::SpotifySearch,
            Context::SpotifyStage,
            Context::SpotifyQueue,
            Context::SpotifyDevices,
        ] {
            let sections = help_sections(context);
            let spotify = sections
                .iter()
                .find(|s| s.title == "Spotify")
                .unwrap_or_else(|| panic!("{context:?}: no Spotify section"));
            assert!(!spotify.dim, "{context:?}: the Spotify section is dim");
            let documented: Vec<&str> = spotify
                .bindings
                .iter()
                .flat_map(|b| b.keys.split(" / "))
                .collect();
            for key in mode_keys {
                assert!(
                    documented.contains(&key),
                    "{context:?}: the Spotify help has no {key:?}"
                );
            }
        }
    }
}
