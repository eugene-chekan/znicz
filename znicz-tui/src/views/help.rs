//! The help overlay: a tab row, then one tab's keys, or every match of a filter.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::app::App;
use crate::help_state::HelpState;
use crate::keys::{self, FilterRow, HelpTab, Section};
use crate::theme;
use crate::views;

const CLOSE_HINT: &str = "/ filter · Esc close";
const FILTER_HINT: &str = "Enter keep · Esc clear";

/// Bottom-edge hint: what Enter and Esc do right now.
fn border_hint(editing: bool) -> &'static str {
    if editing { FILTER_HINT } else { CLOSE_HINT }
}
const FILTER_PREFIX: &str = "/ ";
/// One column of keys and actions reads best kept narrow.
pub(super) const MAX_WIDTH: u16 = 64;
/// Fits the longest key label (`Shift-→ / Shift-←`) plus a gap.
const KEY_COLUMN: usize = 19;
/// Columns between two tab names on the tab row.
const TAB_GAP: u16 = 2;
/// Shown where tab names are cut off on the left or right.
const MORE_LEFT: &str = "‹ ";
const MORE_RIGHT: &str = " ›";

pub fn render(frame: &mut Frame, popup: Rect, app: &mut App) {
    let inner = views::draw_popup(
        frame,
        popup,
        &title(&app.help),
        border_hint(app.help.editing),
    );

    let (tabs_area, body) = split_tabs(inner);
    app.hits.help_tabs = match tabs_area {
        Some(area) => {
            let (line, drawn) = tab_row(area.width, app.help.tab);
            frame.render_widget(Paragraph::new(line), area);
            drawn
                .into_iter()
                .map(|(x, width, tab)| {
                    let rect = Rect {
                        x: area.x + x,
                        width,
                        ..area
                    };
                    (rect, tab)
                })
                .collect()
        }
        None => Vec::new(),
    };

    let filtering = !app.help.query.as_str().trim().is_empty();
    let (list_area, prompt_area) = split_prompt(body, app.help.shows_prompt());
    let lines = if filtering {
        filter_lines(&keys::filter_help(app.help.query.as_str()), list_area.width)
    } else {
        help_lines(&keys::tab_sections(app.help.tab))
    };

    app.help
        .clamp_scroll(lines.len(), usize::from(list_area.height));
    let scroll = u16::try_from(app.help.scroll).unwrap_or(u16::MAX);
    frame.render_widget(Paragraph::new(lines).scroll((scroll, 0)), list_area);

    if let Some(prompt_area) = prompt_area {
        let line = if app.help.editing {
            crate::views::prompt_line(FILTER_PREFIX, &app.help.query)
        } else {
            crate::views::prompt_line_idle(FILTER_PREFIX, app.help.query.as_str())
        };
        frame.render_widget(Paragraph::new(line), prompt_area);
    }
}

fn title(help: &HelpState) -> String {
    format!("Keys · {}", keys::tab_title(help.tab))
}

/// The tab row under the top edge, and the body under it. No row when the popup is too short.
fn split_tabs(inner: Rect) -> (Option<Rect>, Rect) {
    if inner.height < 2 {
        return (None, inner);
    }
    let tabs = Rect { height: 1, ..inner };
    let body = Rect {
        y: inner.y + 1,
        height: inner.height - 1,
        ..inner
    };
    (Some(tabs), body)
}

/// The tab names that fit in `width` columns: `current`, then its neighbours while
/// they fit, with `‹`/`›` where names are cut. Returns the row, and each drawn
/// name's column, width and tab (columns from the row's left edge).
pub(super) fn tab_row(width: u16, current: HelpTab) -> (Line<'static>, Vec<(u16, u16, HelpTab)>) {
    let tabs = keys::HELP_TABS;
    let names: Vec<&'static str> = tabs.iter().map(|&t| keys::tab_title(t)).collect();
    let at = tabs.iter().position(|&t| t == current).unwrap_or(0);
    let room = usize::from(width);
    let fits = |first: usize, last: usize| {
        let names_width: usize = names[first..=last].iter().map(|n| n.chars().count()).sum();
        let gaps = usize::from(TAB_GAP) * (last - first);
        let left = if first > 0 {
            MORE_LEFT.chars().count()
        } else {
            0
        };
        let right = if last + 1 < names.len() {
            MORE_RIGHT.chars().count()
        } else {
            0
        };
        names_width + gaps + left + right <= room
    };

    let (mut first, mut last) = (at, at);
    loop {
        let mut grew = false;
        if first > 0 && fits(first - 1, last) {
            first -= 1;
            grew = true;
        }
        if last + 1 < names.len() && fits(first, last + 1) {
            last += 1;
            grew = true;
        }
        if !grew {
            break;
        }
    }

    let mut spans = Vec::new();
    let mut drawn = Vec::new();
    let mut column: u16 = 0;
    if first > 0 {
        spans.push(Span::styled(MORE_LEFT, theme::dim()));
        column += MORE_LEFT.chars().count() as u16;
    }
    for index in first..=last {
        if index > first {
            spans.push(Span::raw(" ".repeat(usize::from(TAB_GAP))));
            column += TAB_GAP;
        }
        let name = names[index];
        let name_width = name.chars().count() as u16;
        let style = if tabs[index] == current {
            theme::strong()
        } else {
            theme::text()
        };
        spans.push(Span::styled(name, style));
        drawn.push((column, name_width, tabs[index]));
        column += name_width;
    }
    if last + 1 < names.len() {
        spans.push(Span::styled(MORE_RIGHT, theme::dim()));
    }
    (Line::from(spans), drawn)
}

fn no_match_line() -> Line<'static> {
    Line::from(Span::styled(" no keys match", theme::dim()))
}

/// Section titles and binding rows of one tab.
fn help_lines(sections: &[Section]) -> Vec<Line<'static>> {
    if sections.is_empty() {
        return vec![Line::from(Span::styled(
            " every key here is on Everywhere",
            theme::dim(),
        ))];
    }
    let mut lines = Vec::new();
    for section in sections {
        lines.push(Line::from(Span::styled(section.title, theme::strong())));
        for binding in &section.bindings {
            lines.push(Line::from(vec![
                Span::raw(" "),
                Span::styled(
                    format!("{:<width$}", binding.keys, width = KEY_COLUMN),
                    theme::key(),
                ),
                Span::styled(binding.action, theme::text()),
            ]));
        }
    }
    lines
}

/// Every filter match, one row each, with its tab's name dim at the right.
fn filter_lines(rows: &[FilterRow], width: u16) -> Vec<Line<'static>> {
    if rows.is_empty() {
        return vec![no_match_line()];
    }
    rows.iter()
        .map(|row| {
            let key_text = format!("{:<width$}", row.binding.keys, width = KEY_COLUMN);
            let used = 1
                + KEY_COLUMN.max(row.binding.keys.chars().count())
                + row.binding.action.chars().count();
            let tab = keys::tab_title(row.tab);
            let gap = usize::from(width)
                .saturating_sub(used + tab.chars().count())
                .max(2);
            Line::from(vec![
                Span::raw(" "),
                Span::styled(key_text, theme::key()),
                Span::styled(row.binding.action, theme::text()),
                Span::raw(" ".repeat(gap)),
                Span::styled(tab, theme::dim()),
            ])
        })
        .collect()
}

/// The list area, and the filter row under it when the filter is showing.
fn split_prompt(inner: Rect, show_prompt: bool) -> (Rect, Option<Rect>) {
    if !show_prompt || inner.height < 2 {
        return (inner, None);
    }
    let list = Rect {
        height: inner.height - 1,
        ..inner
    };
    let prompt = Rect {
        y: inner.y + inner.height - 1,
        height: 1,
        ..inner
    };
    (list, Some(prompt))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::{Context, HelpTab};

    #[test]
    fn the_title_names_the_tab() {
        assert_eq!(title(&HelpState::open(Context::Queue)), "Keys · Queue");
        assert_eq!(
            title(&HelpState::open(Context::Prompt)),
            "Keys · Everywhere"
        );
    }

    #[test]
    fn every_binding_row_fits_the_popup() {
        for &tab in keys::HELP_TABS {
            for section in keys::tab_sections(tab) {
                for binding in section.bindings {
                    let width = 1
                        + KEY_COLUMN.max(binding.keys.chars().count())
                        + binding.action.chars().count();
                    assert!(
                        width <= usize::from(MAX_WIDTH) - 2,
                        "{tab:?}: {:?} / {}: {width} columns",
                        binding.keys,
                        binding.action
                    );
                }
            }
        }
    }

    #[test]
    fn every_tab_section_and_binding_gets_a_row() {
        for &tab in keys::HELP_TABS {
            let sections = keys::tab_sections(tab);
            let rows = sections.len() + sections.iter().map(|s| s.bindings.len()).sum::<usize>();
            // A tab whose keys are all on Everywhere draws one explaining row.
            let expected = if sections.is_empty() { 1 } else { rows };
            assert_eq!(help_lines(&sections).len(), expected, "{tab:?}");
        }
    }

    #[test]
    fn no_sections_draw_one_explaining_row() {
        let lines = help_lines(&[]);
        assert_eq!(lines.len(), 1);
    }

    #[test]
    fn the_filter_row_takes_the_last_inner_row() {
        let inner = Rect::new(1, 1, 40, 10);
        let (list, prompt) = split_prompt(inner, true);
        assert_eq!(list.height, 9);
        assert_eq!(prompt, Some(Rect::new(1, 10, 40, 1)));
        assert_eq!(split_prompt(inner, false), (inner, None));
    }

    #[test]
    fn the_tab_row_keeps_the_current_tab_when_names_are_cut() {
        let (line, rects) = tab_row(48, HelpTab::Stage);
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(text.chars().count() <= 48, "{text:?}");
        assert!(text.contains('‹'), "a cut name shows a marker: {text:?}");
        assert!(rects.iter().any(|(_, _, tab)| *tab == HelpTab::Stage));
        assert!(!rects.iter().any(|(_, _, tab)| *tab == HelpTab::Everywhere));
    }

    #[test]
    fn the_tab_row_draws_every_name_when_they_fit() {
        let (_, rects) = tab_row(120, HelpTab::Library);
        assert_eq!(rects.len(), keys::HELP_TABS.len());
    }
}
