//! The frame's box drawing: the only place that knows the border characters,
//! the junctions, divider titles, pane headers, popup boxes and selection styles.

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};

use crate::format;
use crate::theme;

/// The characters one box style draws with.
pub struct BoxSet {
    pub top_left: &'static str,
    pub top_right: &'static str,
    pub bottom_left: &'static str,
    pub bottom_right: &'static str,
    pub horizontal: &'static str,
    pub vertical: &'static str,
    /// ┬
    pub down_horizontal: &'static str,
    /// ┴
    pub up_horizontal: &'static str,
    /// ├
    pub vertical_right: &'static str,
    /// ┤
    pub vertical_left: &'static str,
    /// ┼
    pub cross: &'static str,
}

pub struct Chrome {
    pub set: BoxSet,
}

impl Chrome {
    /// Rounded corners with thin edges: the only style today.
    pub const STYLE1: Chrome = Chrome {
        set: BoxSet {
            top_left: "╭",
            top_right: "╮",
            bottom_left: "╰",
            bottom_right: "╯",
            horizontal: "─",
            vertical: "│",
            down_horizontal: "┬",
            up_horizontal: "┴",
            vertical_right: "├",
            vertical_left: "┤",
            cross: "┼",
        },
    };
}

impl Default for Chrome {
    fn default() -> Self {
        Self::STYLE1
    }
}

/// The glyph where lines meet at a cell, given which sides carry a line.
pub fn junction_glyph(
    chrome: &Chrome,
    up: bool,
    down: bool,
    left: bool,
    right: bool,
) -> &'static str {
    let set = &chrome.set;
    match (up, down, left, right) {
        (true, true, true, true) => set.cross,
        (true, true, true, false) => set.vertical_left,
        (true, true, false, true) => set.vertical_right,
        (false, true, true, true) => set.down_horizontal,
        (true, false, true, true) => set.up_horizontal,
        (false, true, false, true) => set.top_left,
        (false, true, true, false) => set.top_right,
        (true, false, false, true) => set.bottom_left,
        (true, false, true, false) => set.bottom_right,
        (true, true, false, false) | (true, false, false, false) | (false, true, false, false) => {
            set.vertical
        }
        _ => set.horizontal,
    }
}

/// Writes the outer rounded border of `area`.
pub fn draw_frame(buf: &mut Buffer, area: Rect, chrome: &Chrome) {
    if area.width < 2 || area.height < 2 {
        return;
    }
    let style = theme::border_active();
    let set = &chrome.set;
    let (left, right) = (area.x, area.right() - 1);
    let (top, bottom) = (area.y, area.bottom() - 1);
    let edge = set.horizontal.repeat(usize::from(area.width - 2));

    buf.set_string(left, top, set.top_left, style);
    buf.set_string(right, top, set.top_right, style);
    buf.set_string(left, bottom, set.bottom_left, style);
    buf.set_string(right, bottom, set.bottom_right, style);
    buf.set_string(left + 1, top, &edge, style);
    buf.set_string(left + 1, bottom, &edge, style);
    for y in top + 1..bottom {
        buf.set_string(left, y, set.vertical, style);
        buf.set_string(right, y, set.vertical, style);
    }
}

/// The line style of a pane header: the accent when its list has focus, grey otherwise.
fn pane_line(focused: bool) -> Style {
    if focused {
        theme::border_active()
    } else {
        theme::border_idle()
    }
}

/// Writes `─ title ─` into the first line of `row`, keeping `reserved` cells free on the right.
/// The title sits between one leading `─` and a space each side; the rest of the row is `─`.
/// The line is drawn in `line_style`; the title is the title style when `focused`, dim otherwise.
fn divider_title_within(
    buf: &mut Buffer,
    row: Rect,
    title: &str,
    focused: bool,
    reserved: usize,
    line_style: Style,
) {
    if row.width == 0 || row.height == 0 {
        return;
    }
    let title_style = if focused {
        theme::title()
    } else {
        theme::dim()
    };
    buf.set_string(row.x, row.y, "─".repeat(usize::from(row.width)), line_style);

    // Room for the title is the row minus the leading `─`, the two padding
    // spaces, the trailing `─` and whatever `reserved` takes on the right.
    let room = usize::from(row.width).saturating_sub(4 + reserved);
    if room == 0 || title.is_empty() {
        return;
    }
    let padded = format!(" {} ", format::truncate(title, room));
    buf.set_string(row.x + 1, row.y, padded, title_style);
}

/// Writes `─ title ─` into `row`, using the title style when focused.
pub fn divider_title(buf: &mut Buffer, row: Rect, title: &str, focused: bool) {
    divider_title_within(buf, row, title, focused, 0, pane_line(focused));
}

/// The frame's own top-edge title: its line is the frame's style whatever the focus,
/// and only the title changes with focus.
pub fn edge_divider_title(buf: &mut Buffer, row: Rect, title: &str, focused: bool) {
    divider_title_within(buf, row, title, focused, 0, theme::border_active());
}

/// A divider row that joins the frame: `row` starts on the column's left divider, which
/// becomes `├`, and its last cell is the frame's right border, which becomes `┤`. The title
/// sits after one `─`, as in `divider_title`.
pub fn joined_divider_title(buf: &mut Buffer, row: Rect, title: &str, focused: bool) {
    if row.width < 2 || row.height == 0 {
        return;
    }
    let inner = Rect {
        x: row.x + 1,
        width: row.width - 1,
        ..row
    };
    divider_title_within(buf, inner, title, focused, 0, pane_line(focused));
    let style = theme::border_active();
    let chrome = Chrome::default();
    let left = junction_glyph(&chrome, true, true, false, true);
    buf.set_string(row.x, row.y, left, style);
    if row.right() < buf.area.right() {
        let right = junction_glyph(&chrome, true, true, true, false);
        buf.set_string(row.right(), row.y, right, style);
    }
}

/// Draws a pane header on the first row of `area` and returns the body below it.
pub fn pane(buf: &mut Buffer, area: Rect, title: &str, focused: bool, right: Option<&str>) -> Rect {
    pane_with_line(buf, area, title, focused, right, pane_line(focused))
}

/// A pane header on the frame's top edge: the frame's line style whatever the focus.
pub fn edge_pane(buf: &mut Buffer, area: Rect, title: &str, focused: bool, right: Option<&str>) {
    pane_with_line(buf, area, title, focused, right, theme::border_active());
}

fn pane_with_line(
    buf: &mut Buffer,
    area: Rect,
    title: &str,
    focused: bool,
    right: Option<&str>,
    line_style: Style,
) -> Rect {
    let body = Rect {
        x: area.x,
        y: area.y.saturating_add(1),
        width: area.width,
        height: area.height.saturating_sub(1),
    };
    if area.height == 0 {
        return body;
    }
    let right_text = right
        .map(|text| format!(" {text} "))
        .filter(|text| usize::from(area.width) >= text.chars().count() + 4);
    let reserved = right_text.as_ref().map_or(0, |text| text.chars().count());

    let row = Rect { height: 1, ..area };
    divider_title_within(buf, row, title, focused, reserved, line_style);
    if let Some(text) = right_text {
        let x = area.right() - 1 - reserved as u16;
        buf.set_string(x, area.y, text, theme::dim());
    }
    body
}

/// Clears `area`, draws the rounded popup box with `title` on its top edge and
/// `hints` on its bottom edge, and returns the inner rect.
pub fn popup(frame: &mut Frame, area: Rect, title: Line<'static>, hints: &str) -> Rect {
    frame.render_widget(Clear, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(theme::border_active())
        .title(title);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if area.height >= 2 {
        let edge = Rect {
            x: area.x,
            y: area.bottom() - 1,
            width: area.width,
            height: 1,
        };
        let text = edge_text_area(edge);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(hints.to_string(), theme::dim()))),
            text,
        );
        // The same blank cell either side of the hints as the frame's own bottom edge, and
        // one after the hints when they do not fill the span.
        let drawn = u16::try_from(hints.chars().count())
            .unwrap_or(u16::MAX)
            .min(text.width);
        blank_edge_gaps(frame.buffer_mut(), edge, drawn);
    }
    inner
}

/// The style of the selected row: solid when its list has focus, grey otherwise.
pub fn selection_style(focused: bool) -> Style {
    if focused {
        theme::selected()
    } else {
        theme::selected_idle()
    }
}

/// The text span of a bottom edge: inset past the corner glyphs (`╰─`, `─╯`) and one
/// blank cell beside each of them.
pub fn edge_text_area(edge: Rect) -> Rect {
    Rect {
        x: edge.x + 3,
        y: edge.y,
        width: edge.width.saturating_sub(6),
        height: 1,
    }
}

/// Blanks the cells that keep an edge's text from sitting against a dash: the cell on each
/// side of the span, and the cell after `hint_width` drawn columns when that is inside the
/// span. The edge's dashes run under those cells. The frame's own edge has no hint and
/// passes 0.
pub fn blank_edge_gaps(buf: &mut Buffer, edge: Rect, hint_width: u16) {
    let text = edge_text_area(edge);
    if text.width == 0 || edge.height == 0 {
        return;
    }
    buf[(text.x - 1, edge.y)].set_symbol(" ");
    buf[(text.right(), edge.y)].set_symbol(" ");
    let after = text.x.saturating_add(hint_width);
    if hint_width > 0 && after < text.right() {
        buf[(after, edge.y)].set_symbol(" ");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    fn symbol(buf: &Buffer, x: u16, y: u16) -> &str {
        buf.cell((x, y)).expect("cell in range").symbol()
    }

    /// Cells always report `bg`/`underline_color` as `Reset`, so compare the parts that show.
    fn same_look(actual: Style, expected: Style) -> bool {
        actual.fg == expected.fg && actual.add_modifier == expected.add_modifier
    }

    fn row_span(buf: &Buffer, x: u16, y: u16, width: u16) -> String {
        (x..x + width)
            .map(|x| symbol(buf, x, y).to_string())
            .collect()
    }

    fn row_text(buf: &Buffer, y: u16) -> String {
        (0..buf.area.width)
            .map(|x| symbol(buf, x, y).to_string())
            .collect()
    }

    #[test]
    fn frame_corners_are_rounded_and_edges_are_thin() {
        let area = Rect::new(0, 0, 6, 3);
        let mut buf = Buffer::empty(area);
        draw_frame(&mut buf, area, &Chrome::default());
        assert_eq!(symbol(&buf, 0, 0), "╭");
        assert_eq!(symbol(&buf, 5, 0), "╮");
        assert_eq!(symbol(&buf, 0, 2), "╰");
        assert_eq!(symbol(&buf, 5, 2), "╯");
        assert_eq!(symbol(&buf, 2, 0), "─");
        assert_eq!(symbol(&buf, 0, 1), "│");
    }

    #[test]
    fn junction_glyph_picks_the_t_and_corner_shapes() {
        let chrome = Chrome::default();
        let glyph = |up, down, left, right| junction_glyph(&chrome, up, down, left, right);
        assert_eq!(glyph(true, true, true, false), "┤");
        assert_eq!(glyph(true, true, false, true), "├");
        assert_eq!(glyph(false, true, true, true), "┬");
        assert_eq!(glyph(true, false, true, true), "┴");
        assert_eq!(glyph(true, true, true, true), "┼");
        assert_eq!(glyph(false, true, false, true), "╭");
        assert_eq!(glyph(true, false, true, false), "╯");
        assert_eq!(glyph(true, true, false, false), "│");
        assert_eq!(glyph(false, false, true, true), "─");
        assert_eq!(glyph(false, false, false, false), "─");
    }

    #[test]
    fn focused_divider_title_is_the_title_style_and_others_are_dim() {
        let row = Rect::new(0, 0, 20, 1);
        let mut buf = Buffer::empty(row);
        divider_title(&mut buf, row, "Queue · 4", true);
        assert_eq!(row_text(&buf, 0), "─ Queue · 4 ────────");
        assert!(same_look(buf.cell((2, 0)).unwrap().style(), theme::title()));

        let mut buf = Buffer::empty(row);
        divider_title(&mut buf, row, "Queue · 4", false);
        assert!(same_look(buf.cell((2, 0)).unwrap().style(), theme::dim()));
    }

    #[test]
    fn pane_returns_the_body_below_its_header_row() {
        let area = Rect::new(2, 1, 20, 5);
        let mut buf = Buffer::empty(Rect::new(0, 0, 30, 8));
        let body = pane(&mut buf, area, "Albums", true, Some("12"));
        assert_eq!(body, Rect::new(2, 2, 20, 4));
        assert_eq!(row_span(&buf, 2, 1, 20), "─ Albums ────── 12 ─");
        assert_eq!(symbol(&buf, 2, 1), "─");
    }

    #[test]
    fn edge_text_area_leaves_the_corners_and_one_cell_each_side() {
        assert_eq!(
            edge_text_area(Rect::new(0, 23, 80, 1)),
            Rect::new(3, 23, 74, 1)
        );
    }

    #[test]
    fn selection_style_is_the_solid_bar_when_focused_and_grey_when_not() {
        assert_eq!(selection_style(true), theme::selected());
        assert_eq!(selection_style(false), theme::selected_idle());
    }

    #[test]
    fn a_popup_hint_with_no_right_text_leaves_no_dash_before_the_corner() {
        let mut terminal = Terminal::new(TestBackend::new(40, 10)).unwrap();
        terminal
            .draw(|frame| {
                popup(frame, Rect::new(0, 0, 30, 6), "Box".into(), "Esc cancel");
            })
            .unwrap();
        let buf = terminal.backend().buffer();
        let edge = 5;
        // The hint fills columns 3 to 12; the cell after it is a blank, not one of the edge's dashes.
        assert_eq!(row_span(buf, 3, edge, 10), "Esc cancel");
        assert_eq!(symbol(buf, 13, edge), " ", "{:?}", row_text(buf, edge));
        assert_eq!(symbol(buf, 14, edge), "─", "{:?}", row_text(buf, edge));
    }

    #[test]
    fn popup_draws_its_title_in_the_top_edge_and_returns_the_inner_rect() {
        let mut terminal = Terminal::new(TestBackend::new(40, 10)).unwrap();
        let mut inner = Rect::default();
        terminal
            .draw(|frame| {
                inner = popup(frame, Rect::new(5, 2, 20, 6), "Devices".into(), "Esc close");
            })
            .unwrap();
        assert_eq!(inner, Rect::new(6, 3, 18, 4));
        let buf = terminal.backend().buffer();
        assert!(row_text(buf, 2).contains("Devices"));
        assert!(row_text(buf, 7).contains("Esc close"));
    }
}
