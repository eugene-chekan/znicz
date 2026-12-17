//! The key table, written down: the footer hints and help tabs per context.
//!
//! The fixture is generated from `keys::TABLE` and reviewed against the key
//! changes in the plan. Later changes to a key must update it in the same
//! commit. Regenerate only with `ZNICZ_WRITE_KEYS_SNAPSHOT=1`, and only from
//! code known to be correct.

use znicz_tui::keys::{
    Context, HELP_TABS, context_hints, context_title, filter_help, help_tab_of, more_hint,
    tab_sections, tab_title,
};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/keys_table.txt");

/// All 27 contexts, in declaration order.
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

fn dump() -> String {
    let mut out = String::new();
    for context in ALL_CONTEXTS {
        out.push_str(&format!("== {context:?}\n"));

        let title = context_title(context).unwrap_or("none");
        out.push_str(&format!("title: {title}\n"));

        let hints = context_hints(context);
        if hints.is_empty() {
            out.push_str("hints: none\n");
        } else {
            let parts: Vec<String> = hints
                .iter()
                .map(|h| format!("{} | {:?} | {:?}", h.label, h.key.code, h.key.modifiers))
                .collect();
            out.push_str(&format!("hints: {}\n", parts.join("; ")));
        }

        let more = more_hint(context).map(|h| h.label).unwrap_or("none");
        out.push_str(&format!("more: {more}\n"));

        out.push_str(&format!("tab: {}\n", tab_title(help_tab_of(context))));
        out.push_str(&format!("filter \"o\": {}\n", filter_help("o").len()));
        out.push_str(&format!("filter \"\": {}\n", filter_help("").len()));
    }

    for &tab in HELP_TABS {
        out.push_str(&format!("== tab {}\n", tab_title(tab)));
        for section in tab_sections(tab) {
            out.push_str(&format!("help: {}\n", section.title));
            for binding in &section.bindings {
                out.push_str(&format!("  {} | {}\n", binding.keys, binding.action));
            }
        }
    }

    out.push_str("== filter \"o\"\n");
    for row in filter_help("o") {
        out.push_str(&format!(
            "  {} | {} | {}\n",
            tab_title(row.tab),
            row.binding.keys,
            row.binding.action
        ));
    }
    out
}

#[test]
fn keys_match_the_key_table_fixture() {
    if std::env::var_os("ZNICZ_WRITE_KEYS_SNAPSHOT").is_some() {
        std::fs::write(FIXTURE, dump()).expect("write fixture");
        return;
    }
    // A Windows checkout may turn the fixture's line endings into CRLF.
    let expected = std::fs::read_to_string(FIXTURE)
        .expect("fixture missing")
        .replace("\r\n", "\n");
    assert_eq!(dump(), expected);
}
