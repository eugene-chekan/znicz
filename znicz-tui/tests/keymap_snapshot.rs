//! Characterization snapshot of the footer hints and help, per context.
//!
//! The fixture was taken before the key table existed. Later steps of the
//! refactor must keep this dump identical. Regenerate only with
//! `ZNICZ_WRITE_KEYS_SNAPSHOT=1`, and only from code known to be correct.

use znicz_tui::keys::{
    Context, context_hints, context_title, filter_sections, help_sections, more_hint,
};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/keys_today.txt");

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

        let sections = help_sections(context);
        for section in &sections {
            let dim = if section.dim { " [dim]" } else { "" };
            out.push_str(&format!("help: {}{dim}\n", section.title));
            for binding in &section.bindings {
                out.push_str(&format!("  {} | {}\n", binding.keys, binding.action));
            }
        }

        let filtered = filter_sections(help_sections(context), "o");
        let titles: Vec<&str> = filtered.iter().map(|s| s.title).collect();
        let titles = if titles.is_empty() {
            "none".to_string()
        } else {
            titles.join(", ")
        };
        out.push_str(&format!("filter \"o\": {titles}\n"));

        let blank = filter_sections(help_sections(context), "");
        out.push_str(&format!("filter \"\": {}\n", blank.len()));
    }
    out
}

#[test]
fn keys_match_the_snapshot_taken_before_the_key_table() {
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
