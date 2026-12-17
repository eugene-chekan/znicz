//! Overlay vs full-width sheet, and the library strip the drawer leaves open.

use ratatui::layout::Rect;

use crate::tui_config::CoverSize;

pub const DRAWER_WIDTH: u16 = 41;
pub const MIN_STRIP: u16 = 40;
/// Minimum library strip inner width (characters) for three-column browse.
pub const MIN_COLUMNS_STRIP: usize = 60;

/// Whether the library strip is wide enough for three columns.
pub fn columns_usable(strip_inner: usize) -> bool {
    strip_inner >= MIN_COLUMNS_STRIP
}

/// Below this height the signal-path line is dropped to keep the lists usable.
pub const COMPACT_HEIGHT: u16 = 20;
/// Below this list-region height a modal takes the whole list region.
pub const MODAL_FULL_BELOW: u16 = 10;

/// A `want_w` × `want_h` box centred in the list region and clamped to it.
///
/// A short list region gives the modal all of it.
pub fn modal_rect(list: Rect, want_w: u16, want_h: u16) -> Rect {
    if list.height < MODAL_FULL_BELOW {
        return list;
    }
    let width = want_w.min(list.width);
    let height = want_h.min(list.height);
    Rect {
        x: list.x + (list.width - width) / 2,
        y: list.y + (list.height - height) / 2,
        width,
        height,
    }
}

/// A popup in the main area: 70 % of `main`, at least 40 × 8, clamped to `main`.
pub fn popup_rect(main: Rect) -> Rect {
    let width = ((u32::from(main.width) * 70 / 100) as u16).max(40);
    let height = ((u32::from(main.height) * 70 / 100) as u16).max(8);
    modal_rect(main, width, height)
}

/// `popup_rect` widened to at least `min_width` columns, never wider than `main`.
pub fn popup_rect_min_width(main: Rect, min_width: u16) -> Rect {
    let rect = popup_rect(main);
    modal_rect(main, rect.width.max(min_width.min(main.width)), rect.height)
}

pub fn cover_width(cover_rows: u16, font_w: u16, font_h: u16, area_width: u16) -> u16 {
    if cover_rows == 0 || font_w == 0 || area_width == 0 {
        return 0;
    }
    let cols = (u32::from(cover_rows) * u32::from(font_h) / u32::from(font_w)).max(1) as u16;
    cols.min(area_width / 2).max(1)
}

/// Sidebar is shown from this frame width up (never in Stage).
pub const SIDEBAR_MIN_WIDTH: u16 = 70;
/// Sidebar width, including its right divider.
pub const SIDEBAR_WIDTH: u16 = 19;
/// Now-playing panel width, including its left divider.
pub const PANEL_WIDTH: u16 = 39;
/// The panel's text width: its divider, one blank cell, then the text to the frame's border.
pub const PANEL_TEXT_WIDTH: u16 = PANEL_WIDTH - 2;
/// Frame width where the wide shape starts: the main area holds the three-column library.
pub const WIDE_MIN_WIDTH: u16 = 2 + SIDEBAR_WIDTH + MIN_COLUMNS_STRIP as u16 + PANEL_WIDTH;
/// Now-playing text rows under the cover.
pub const PANEL_TEXT_ROWS: u16 = 5;

/// Which frame shape fits the terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameShape {
    /// Sidebar, main area and now-playing panel side by side.
    Wide,
    /// Main area with a bottom bar; the sidebar only when there is room.
    Narrow,
}

/// What the frame has to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameInput {
    /// Stage (now playing, full screen) is open.
    pub stage: bool,
    /// The queue is open while Stage is shown.
    pub queue_open: bool,
    /// Cover rows the now-playing panel wants above its text.
    pub cover_rows: u16,
    /// The sidebar has focus, so below `SIDEBAR_MIN_WIDTH` it draws over main's left edge.
    pub sidebar_overlay: bool,
}

/// Every rect the frame draws into; `None` where that part is not shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameLayout {
    pub shape: FrameShape,
    /// Top border row.
    pub top_edge: Rect,
    /// Bottom border row.
    pub bottom_edge: Rect,
    /// Left sidebar.
    pub sidebar: Option<Rect>,
    /// Main content area.
    pub main: Rect,
    /// Wide now-playing panel, or the Stage queue panel.
    pub panel: Option<Rect>,
    /// Now-playing cover and text rows at the top of the panel.
    pub panel_now_playing: Option<Rect>,
    /// Panel title row.
    pub panel_title: Option<Rect>,
    /// Queue rows of the panel.
    pub panel_queue: Option<Rect>,
    /// Stage area.
    pub stage: Option<Rect>,
    /// Stage message row.
    pub message_row: Option<Rect>,
    /// Divider above the narrow bottom bar.
    pub bar_divider: Option<Rect>,
    /// Narrow bottom bar.
    pub bar: Option<Rect>,
}

/// The shape `area` gets: wide from `WIDE_MIN_WIDTH` columns.
pub fn shape_for(area: Rect) -> FrameShape {
    if area.width >= WIDE_MIN_WIDTH {
        FrameShape::Wide
    } else {
        FrameShape::Narrow
    }
}

/// Frame geometry for `area`. Every rect lies inside `area`.
pub fn frame_layout(area: Rect, input: FrameInput) -> FrameLayout {
    let shape = shape_for(area);
    // The area inside the outer border; zero-size when the area is too small.
    let body = Rect::new(
        area.x.saturating_add(area.width.min(1)),
        area.y.saturating_add(area.height.min(1)),
        area.width.saturating_sub(2),
        area.height.saturating_sub(2),
    );
    let edge_h = area.height.min(1);
    let mut layout = FrameLayout {
        shape,
        top_edge: Rect::new(area.x, area.y, area.width, edge_h),
        bottom_edge: Rect::new(
            area.x,
            area.y.saturating_add(area.height.saturating_sub(1)),
            area.width,
            edge_h,
        ),
        sidebar: None,
        main: Rect::default(),
        panel: None,
        panel_now_playing: None,
        panel_title: None,
        panel_queue: None,
        stage: None,
        message_row: None,
        bar_divider: None,
        bar: None,
    };

    if input.stage {
        let message_h = body.height.min(1);
        let stage_h = body.height.saturating_sub(message_h);
        layout.message_row = Some(Rect::new(
            body.x,
            body.y + body.height.saturating_sub(1),
            body.width,
            message_h,
        ));
        if shape == FrameShape::Wide && input.queue_open {
            // Wide is at least 120 columns, so the panel always fits. Its title is in the
            // top edge, after the junction where the column's divider meets it.
            let panel_x = body.right().saturating_sub(PANEL_WIDTH).max(body.x);
            layout.stage = Some(Rect::new(body.x, body.y, panel_x - body.x, stage_h));
            layout.panel = Some(Rect::new(panel_x, body.y, PANEL_WIDTH, stage_h));
            layout.panel_title = Some(Rect::new(panel_x + 1, area.y, PANEL_WIDTH - 1, edge_h));
            layout.panel_queue = Some(Rect::new(panel_x + 2, body.y, PANEL_TEXT_WIDTH, stage_h));
        } else {
            layout.stage = Some(Rect::new(body.x, body.y, body.width, stage_h));
        }
        return layout;
    }

    if shape == FrameShape::Wide {
        let sidebar = Rect::new(body.x, body.y, SIDEBAR_WIDTH, body.height);
        let panel_x = body.right().saturating_sub(PANEL_WIDTH);
        let main_x = sidebar.right();
        layout.sidebar = Some(sidebar);
        layout.main = Rect::new(main_x, body.y, panel_x.saturating_sub(main_x), body.height);
        layout.panel = Some(Rect::new(panel_x, body.y, PANEL_WIDTH, body.height));

        // The text sits one blank cell right of the divider, as the sidebar's does.
        let inner_x = panel_x + 2;
        let text_h = input
            .cover_rows
            .saturating_add(PANEL_TEXT_ROWS)
            .min(body.height.saturating_sub(2));
        let rest = body.height - text_h;
        let title_h = rest.min(1);
        layout.panel_now_playing = Some(Rect::new(inner_x, body.y, PANEL_TEXT_WIDTH, text_h));
        // The divider row keeps the panel's column: it joins the divider on its left.
        layout.panel_title = Some(Rect::new(panel_x, body.y + text_h, PANEL_WIDTH, title_h));
        layout.panel_queue = Some(Rect::new(
            inner_x,
            body.y + text_h + title_h,
            PANEL_TEXT_WIDTH,
            rest - title_h,
        ));
        return layout;
    }

    // Narrow: a bottom bar with a divider above it, when the body has room for both.
    let bar_rows: u16 = if area.height < COMPACT_HEIGHT { 1 } else { 2 };
    let has_bar = body.height > bar_rows;
    let upper_h = if has_bar {
        body.height - bar_rows - 1
    } else {
        body.height
    };
    if has_bar {
        layout.bar_divider = Some(Rect::new(body.x, body.y + upper_h, body.width, 1));
        layout.bar = Some(Rect::new(
            body.x,
            body.y + upper_h + 1,
            body.width,
            bar_rows,
        ));
    }
    let main_x = if area.width >= SIDEBAR_MIN_WIDTH {
        let sidebar = Rect::new(body.x, body.y, SIDEBAR_WIDTH, upper_h);
        layout.sidebar = Some(sidebar);
        sidebar.right()
    } else {
        // A focused sidebar overlays main's left edge; main keeps its full width under it (D31).
        if input.sidebar_overlay {
            layout.sidebar = Some(Rect::new(
                body.x,
                body.y,
                SIDEBAR_WIDTH.min(body.width),
                upper_h,
            ));
        }
        body.x
    };
    layout.main = Rect::new(main_x, body.y, body.right().saturating_sub(main_x), upper_h);
    layout
}

/// Cover rows for a square cover `panel_inner_width` columns wide, capped at half the body.
/// The inverse of `cover_width`; `0` when a font size is unknown.
pub fn panel_cover_rows(panel_inner_width: u16, body_height: u16, font_w: u16, font_h: u16) -> u16 {
    if font_w == 0 || font_h == 0 {
        return 0;
    }
    let rows = u32::from(panel_inner_width) * u32::from(font_w) / u32::from(font_h);
    rows.min(u32::from(body_height / 2)) as u16
}

/// The cover's cells at the top of the wide panel's now-playing rect: every row above the
/// text, as wide as those rows are tall (in cells), never wider than the rect.
pub fn panel_cover_area(now_playing: Rect, font_w: u16, font_h: u16) -> Rect {
    let rows = now_playing.height.saturating_sub(PANEL_TEXT_ROWS);
    let cols = u32::from(rows) * u32::from(font_h) / u32::from(font_w.max(1));
    Rect {
        x: now_playing.x,
        y: now_playing.y,
        width: cols.min(u32::from(now_playing.width)) as u16,
        height: rows,
    }
}

/// Stage needs this much room for the side-by-side layout.
pub const STAGE_WIDE_MIN_W: u16 = 70;
pub const STAGE_WIDE_MIN_H: u16 = 14;
/// Below this many rows Stage shows no cover.
const STAGE_COVER_MIN_H: u16 = 8;
/// A scaled-down cover is never smaller than this many cells.
const MIN_COVER_W: u16 = 4;
const MIN_COVER_H: u16 = 2;
/// Details never get wider than this when centred without a cover.
const STAGE_DETAILS_MAX_W: u16 = 80;

/// Where Stage draws the cover (if any) and the details.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StageLayout {
    pub cover: Option<Rect>,
    pub details: Rect,
}

pub fn stage_layout(
    area: Rect,
    font_w: u16,
    font_h: u16,
    show_cover: bool,
    size: CoverSize,
) -> StageLayout {
    if !show_cover || area.height < STAGE_COVER_MIN_H || area.width < 4 {
        let width = area.width.saturating_sub(2).min(STAGE_DETAILS_MAX_W);
        return StageLayout {
            cover: None,
            details: Rect {
                x: area.x + (area.width - width) / 2,
                y: area.y + area.height.min(1),
                width,
                height: area.height.saturating_sub(1),
            },
        };
    }
    if area.width >= STAGE_WIDE_MIN_W && area.height >= STAGE_WIDE_MIN_H {
        let slot = Rect {
            x: area.x,
            y: area.y,
            width: cover_width(area.height, font_w, font_h, area.width),
            height: area.height,
        };
        let cover = scaled_cover(slot, size);
        let gap = 2;
        let details_x = cover.x + cover.width + gap;
        return StageLayout {
            cover: Some(cover),
            details: Rect {
                x: details_x,
                y: area.y,
                width: (area.x + area.width).saturating_sub(details_x),
                height: area.height,
            },
        };
    }
    let slot_h = area.height / 2;
    let slot = Rect {
        x: area.x,
        y: area.y,
        width: cover_width(slot_h, font_w, font_h, area.width),
        height: slot_h,
    };
    let cover = scaled_cover(slot, size);
    let top = cover.y + cover.height + 1;
    StageLayout {
        cover: Some(cover),
        details: Rect {
            x: area.x + 1,
            y: top,
            width: area.width.saturating_sub(2),
            height: (area.y + area.height).saturating_sub(top),
        },
    }
}

/// `slot` scaled to `size`: width and height rounded down, but at least 4×2
/// cells (and never more than the slot itself), in the slot's top-left corner.
/// The image is drawn from the top-left of its rect too, so a smaller cover
/// stays in the corner.
fn scaled_cover(slot: Rect, size: CoverSize) -> Rect {
    let scale = |full: u16, min: u16| {
        let scaled = u32::from(full) * u32::from(size.percent()) / 100;
        (scaled as u16).max(min.min(full))
    };
    Rect {
        x: slot.x,
        y: slot.y,
        width: scale(slot.width, MIN_COVER_W),
        height: scale(slot.height, MIN_COVER_H),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drawer {
    Closed,
    Overlay(Rect),
    Sheet(Rect),
}

pub fn drawer(list: Rect, open: bool) -> Drawer {
    if !open {
        return Drawer::Closed;
    }
    if list.width <= DRAWER_WIDTH.saturating_add(MIN_STRIP) {
        Drawer::Sheet(list)
    } else {
        Drawer::Overlay(Rect {
            x: list.x + list.width - DRAWER_WIDTH,
            y: list.y,
            width: DRAWER_WIDTH,
            height: list.height,
        })
    }
}

pub fn strip_width(list: Rect, open: bool) -> u16 {
    match drawer(list, open) {
        Drawer::Closed | Drawer::Sheet(_) => list.width,
        Drawer::Overlay(rect) => list.width.saturating_sub(rect.width),
    }
}

/// Characters across the library strip. The main area is borderless, so the
/// strip is the visible width; an overlay's own left divider is the separator.
pub fn strip_inner(list: Rect, open: bool) -> usize {
    strip_width(list, open) as usize
}

pub fn is_sheet(list_width: u16, open: bool) -> bool {
    open && list_width <= DRAWER_WIDTH.saturating_add(MIN_STRIP)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Halfblocks report 10 × 20 px cells: a square cover is 2 columns per row.
    const FW: u16 = 10;
    const FH: u16 = 20;

    #[test]
    fn a_wide_stage_puts_the_cover_left_at_full_height() {
        let area = Rect::new(0, 0, 120, 40);
        let s = stage_layout(area, FW, FH, true, CoverSize::P100);
        let cover = s.cover.expect("cover");
        assert_eq!((cover.x, cover.y, cover.height), (0, 0, 40));
        assert_eq!(cover.width, 60, "80 wanted, capped at half the width");
        assert_eq!(s.details.x, 62, "one blank column, then details");
        assert_eq!(s.details.width, 58);
    }

    #[test]
    fn a_narrow_stage_stacks_the_cover_on_top() {
        let area = Rect::new(0, 0, 60, 30);
        let s = stage_layout(area, FW, FH, true, CoverSize::P100);
        let cover = s.cover.expect("cover");
        assert_eq!(cover.y, 0);
        assert_eq!(cover.height, 15, "half the height");
        assert_eq!(cover.x, 0, "top left");
        assert_eq!(s.details.y, 16);
        assert_eq!(s.details.height, 14);
    }

    #[test]
    fn a_short_wide_stage_also_stacks() {
        let s = stage_layout(Rect::new(0, 0, 100, 12), FW, FH, true, CoverSize::P100);
        let cover = s.cover.expect("cover");
        assert!(cover.height <= 6, "{cover:?}");
    }

    #[test]
    fn a_tiny_stage_or_show_cover_off_has_no_cover() {
        assert!(
            stage_layout(Rect::new(0, 0, 50, 7), FW, FH, true, CoverSize::P100)
                .cover
                .is_none()
        );
        let s = stage_layout(Rect::new(0, 0, 120, 40), FW, FH, false, CoverSize::P100);
        assert!(s.cover.is_none());
        assert!(s.details.width <= 80, "details centred, at most 80 wide");
        assert!(s.details.x > 0);
    }

    fn list(width: u16) -> Rect {
        Rect::new(0, 0, width, 20)
    }

    #[test]
    fn a_wide_list_gets_a_41_column_overlay_on_the_right() {
        let list = list(100);
        match drawer(list, true) {
            Drawer::Overlay(rect) => {
                assert_eq!(rect.width, 41);
                assert_eq!(rect.x, 59);
                assert_eq!(rect.height, 20);
            }
            other => panic!("expected overlay, got {other:?}"),
        }
        assert_eq!(strip_width(list, true), 59);
    }

    #[test]
    fn a_narrow_list_becomes_a_full_width_sheet() {
        // 41 + 40 = 81; at 81 or below the strip would be too thin.
        let list = list(81);
        match drawer(list, true) {
            Drawer::Sheet(rect) => assert_eq!(rect, list),
            other => panic!("expected sheet, got {other:?}"),
        }
        assert_eq!(strip_width(list, true), 81);
        assert!(is_sheet(81, true));
        assert!(!is_sheet(82, true));
    }

    #[test]
    fn a_closed_drawer_leaves_the_full_list() {
        let list = list(80);
        assert_eq!(drawer(list, false), Drawer::Closed);
        assert_eq!(strip_width(list, false), 80);
        assert!(!is_sheet(40, false));
    }

    #[test]
    fn strip_inner_counts_characters_inside_the_visible_library() {
        let wide = list(100);
        // overlay: the visible strip left of the drawer, 100 - 41
        assert_eq!(strip_inner(wide, true), 59);
        // closed: the whole borderless main area
        assert_eq!(strip_inner(wide, false), 100);
        // sheet: the drawer covers all of it
        assert_eq!(strip_inner(list(81), true), 81);
    }

    #[test]
    fn a_modal_is_centred_and_clamped_to_the_list_region() {
        let list = Rect::new(0, 0, 100, 30);
        assert_eq!(modal_rect(list, 40, 10), Rect::new(30, 10, 40, 10));
        assert_eq!(
            modal_rect(list, 200, 50),
            list,
            "never larger than the list"
        );
    }

    #[test]
    fn a_short_list_region_gives_the_modal_all_of_it() {
        let list = Rect::new(0, 2, 80, 9);
        assert_eq!(modal_rect(list, 40, 5), list);
    }

    #[test]
    fn popups_take_seventy_percent_with_a_floor() {
        let main = Rect::new(0, 0, 100, 30);
        assert_eq!(popup_rect(main), Rect::new(15, 4, 70, 21));
        let small = Rect::new(0, 0, 50, 10);
        let rect = popup_rect(small);
        assert_eq!((rect.width, rect.height), (40, 8));
    }

    #[test]
    fn a_popup_widened_to_the_tab_bar_fills_a_narrow_main_area() {
        let main = Rect::new(20, 1, 59, 19);
        let rect = popup_rect_min_width(main, 59);
        assert_eq!((rect.x, rect.width), (main.x, main.width));
        let wide = Rect::new(0, 0, 100, 30);
        assert_eq!(popup_rect_min_width(wide, 59), popup_rect(wide));
    }

    /// Recorded from the layout before cover size existed (`(x, y, w, h)`),
    /// except that a stacked cover now sits at the left, not centred.
    type R = (u16, u16, u16, u16);

    fn rect((x, y, w, h): R) -> Rect {
        Rect::new(x, y, w, h)
    }

    #[test]
    fn full_size_cover_matches_the_recorded_layout() {
        // (font w, font h, area w, area h, show cover, cover, details)
        type Case = (u16, u16, u16, u16, bool, Option<R>, R);
        let cases: [Case; 18] = [
            // wide
            (10, 20, 120, 40, true, Some((3, 2, 60, 40)), (65, 2, 58, 40)),
            (10, 20, 101, 31, true, Some((3, 2, 50, 31)), (55, 2, 49, 31)),
            (10, 20, 70, 14, true, Some((3, 2, 28, 14)), (33, 2, 40, 14)),
            (8, 16, 120, 40, true, Some((3, 2, 60, 40)), (65, 2, 58, 40)),
            (8, 16, 101, 31, true, Some((3, 2, 50, 31)), (55, 2, 49, 31)),
            (10, 20, 80, 22, true, Some((3, 2, 40, 22)), (45, 2, 38, 22)),
            // stacked
            (10, 20, 69, 40, true, Some((3, 2, 34, 20)), (4, 23, 67, 19)),
            (10, 20, 60, 30, true, Some((3, 2, 30, 15)), (4, 18, 58, 14)),
            (8, 16, 69, 40, true, Some((3, 2, 34, 20)), (4, 23, 67, 19)),
            (10, 20, 100, 12, true, Some((3, 2, 12, 6)), (4, 9, 98, 5)),
            (10, 20, 33, 9, true, Some((3, 2, 8, 4)), (4, 7, 31, 4)),
            // too small: no cover, details below the first row
            (10, 20, 50, 7, true, None, (4, 3, 48, 6)),
            // cover off: details centred, at most 80 wide
            (10, 20, 120, 40, false, None, (23, 3, 80, 39)),
            (10, 20, 101, 31, false, None, (13, 3, 80, 30)),
            (10, 20, 69, 40, false, None, (4, 3, 67, 39)),
            (10, 20, 60, 30, false, None, (4, 3, 58, 29)),
            (10, 20, 100, 12, false, None, (13, 3, 80, 11)),
            (10, 20, 50, 7, false, None, (4, 3, 48, 6)),
        ];
        for (fw, fh, w, h, show, cover, details) in cases {
            let s = stage_layout(Rect::new(3, 2, w, h), fw, fh, show, CoverSize::P100);
            let label = format!("font {fw}x{fh}, area {w}x{h}, show {show}");
            assert_eq!(s.cover, cover.map(rect), "{label}: cover");
            assert_eq!(s.details, rect(details), "{label}: details");
        }
    }

    #[test]
    fn half_size_wide_cover_is_half_as_wide_at_the_top_left() {
        // Full cover 60×40 at the top left; half is 30×20, still at the top left.
        let s = stage_layout(Rect::new(0, 0, 120, 40), FW, FH, true, CoverSize::P50);
        assert_eq!(s.cover, Some(Rect::new(0, 0, 30, 20)));
        assert_eq!(s.details, Rect::new(32, 0, 88, 40), "after cover + gap");
    }

    #[test]
    fn half_size_wide_cover_rounds_down_and_keeps_the_offset() {
        // Full cover 50×31 at (3,2); half is 25×15 (rounded down), at (3,2).
        let s = stage_layout(Rect::new(3, 2, 101, 31), FW, FH, true, CoverSize::P50);
        assert_eq!(s.cover, Some(Rect::new(3, 2, 25, 15)));
        assert_eq!(s.details, Rect::new(30, 2, 74, 31));
    }

    #[test]
    fn half_size_stacked_cover_is_at_the_top_left_and_details_follow_it() {
        // Full cover 30×15 in a 60×30 area; half is 15×7 at the top left.
        let area = Rect::new(0, 0, 60, 30);
        let s = stage_layout(area, FW, FH, true, CoverSize::P50);
        let cover = s.cover.expect("cover");
        assert_eq!(cover, Rect::new(0, 0, 15, 7), "top left");
        assert_eq!(s.details.y, cover.y + cover.height + 1, "right below it");
        assert_eq!(s.details.x, 1);
        assert_eq!(s.details.width, 58);
        assert_eq!(s.details.y + s.details.height, area.y + area.height);
    }

    #[test]
    fn scaled_cover_is_at_least_four_by_two_cells() {
        // Full cover 8×4 in a 33×9 area; 25% would be 2×1, raised to 4×2.
        let s = stage_layout(Rect::new(0, 0, 33, 9), FW, FH, true, CoverSize::P25);
        assert_eq!(s.cover, Some(Rect::new(0, 0, 4, 2)));
    }

    #[test]
    fn square_cover_columns_follow_cell_aspect() {
        // 8×16 cells, 8 rows → 16 columns; never more than half the row.
        assert_eq!(cover_width(8, 8, 16, 80), 16);
        assert_eq!(cover_width(8, 8, 16, 20), 10);
    }

    const BROWSE: FrameInput = FrameInput {
        stage: false,
        queue_open: false,
        cover_rows: 0,
        sidebar_overlay: false,
    };
    const STAGE: FrameInput = FrameInput {
        stage: true,
        queue_open: false,
        cover_rows: 0,
        sidebar_overlay: false,
    };
    const STAGE_QUEUE: FrameInput = FrameInput {
        stage: true,
        queue_open: true,
        cover_rows: 0,
        sidebar_overlay: false,
    };
    const BROWSE_OVERLAY: FrameInput = FrameInput {
        sidebar_overlay: true,
        ..BROWSE
    };

    #[test]
    fn wide_shape_starts_at_120_columns() {
        assert_eq!(WIDE_MIN_WIDTH, 120);
        let main_at_120 = 120 - 2 - SIDEBAR_WIDTH - PANEL_WIDTH;
        assert!(columns_usable(usize::from(main_at_120)));
    }

    #[test]
    fn narrow_48x14_has_no_sidebar_and_a_one_row_bar() {
        let l = frame_layout(Rect::new(0, 0, 48, 14), BROWSE);
        assert_eq!(l.shape, FrameShape::Narrow);
        assert_eq!(l.sidebar, None);
        assert_eq!(l.main, Rect::new(1, 1, 46, 10));
        assert_eq!(l.bar_divider, Some(Rect::new(1, 11, 46, 1)));
        assert_eq!(l.bar, Some(Rect::new(1, 12, 46, 1)));
        assert_eq!(l.top_edge, Rect::new(0, 0, 48, 1));
        assert_eq!(l.bottom_edge, Rect::new(0, 13, 48, 1));
        assert_eq!(l.panel, None);
    }

    #[test]
    fn a_focused_sidebar_below_the_breakpoint_overlays_main() {
        // 60 columns: the sidebar is a 19-column overlay on main's left edge, and main keeps its width.
        let l = frame_layout(Rect::new(0, 0, 60, 20), BROWSE_OVERLAY);
        assert_eq!(l.sidebar, Some(Rect::new(1, 1, SIDEBAR_WIDTH, 15)));
        assert_eq!(l.main, Rect::new(1, 1, 58, 15));
        // Without the focus there is no sidebar and main starts at the border.
        let unfocused = frame_layout(Rect::new(0, 0, 60, 20), BROWSE);
        assert_eq!(unfocused.sidebar, None);
        assert_eq!(unfocused.main, Rect::new(1, 1, 58, 15));
    }

    #[test]
    fn the_overlay_at_48x14_stays_in_the_frame_and_leaves_main_drawable() {
        let area = Rect::new(0, 0, 48, 14);
        let l = frame_layout(area, BROWSE_OVERLAY);
        assert_eq!(l.sidebar, Some(Rect::new(1, 1, SIDEBAR_WIDTH, 10)));
        assert_eq!(l.main, Rect::new(1, 1, 46, 10));
        assert!(l.main.width > 0 && l.main.height > 0);
    }

    #[test]
    fn narrow_80x24_shows_the_sidebar_and_a_two_row_bar() {
        let l = frame_layout(Rect::new(0, 0, 80, 24), BROWSE);
        assert_eq!(l.shape, FrameShape::Narrow);
        assert_eq!(l.sidebar, Some(Rect::new(1, 1, 19, 19)));
        assert_eq!(l.main, Rect::new(20, 1, 59, 19));
        assert_eq!(l.bar_divider, Some(Rect::new(1, 20, 78, 1)));
        assert_eq!(l.bar, Some(Rect::new(1, 21, 78, 2)));
        assert_eq!(l.bottom_edge, Rect::new(0, 23, 80, 1));
    }

    #[test]
    fn narrow_119x40_is_still_narrow() {
        let l = frame_layout(Rect::new(0, 0, 119, 40), BROWSE);
        assert_eq!(l.shape, FrameShape::Narrow);
        assert_eq!(l.sidebar, Some(Rect::new(1, 1, 19, 35)));
        assert_eq!(l.main, Rect::new(20, 1, 98, 35));
        assert_eq!(l.bar, Some(Rect::new(1, 37, 117, 2)));
        assert_eq!(l.panel, None);
    }

    #[test]
    fn wide_120x40_has_sidebar_main_and_panel_with_the_queue() {
        let l = frame_layout(Rect::new(0, 0, 120, 40), BROWSE);
        assert_eq!(l.shape, FrameShape::Wide);
        assert_eq!(l.sidebar, Some(Rect::new(1, 1, 19, 38)));
        assert_eq!(l.main, Rect::new(20, 1, 60, 38));
        assert!(columns_usable(usize::from(l.main.width)));
        assert_eq!(l.panel, Some(Rect::new(80, 1, 39, 38)));
        // The text is one blank cell right of the divider; the divider row keeps the column.
        assert_eq!(l.panel_now_playing, Some(Rect::new(82, 1, 37, 5)));
        assert_eq!(l.panel_title, Some(Rect::new(80, 6, 39, 1)));
        assert_eq!(l.panel_queue, Some(Rect::new(82, 7, 37, 32)));
        assert_eq!(l.bar, None);
        assert_eq!(l.bottom_edge, Rect::new(0, 39, 120, 1));
    }

    #[test]
    fn wide_200x60_gives_the_extra_width_to_the_main_area() {
        let l = frame_layout(Rect::new(0, 0, 200, 60), BROWSE);
        assert_eq!(l.sidebar, Some(Rect::new(1, 1, 19, 58)));
        assert_eq!(l.main, Rect::new(20, 1, 140, 58));
        assert_eq!(l.panel, Some(Rect::new(160, 1, 39, 58)));
        assert_eq!(l.panel_queue, Some(Rect::new(162, 7, 37, 52)));
    }

    #[test]
    fn wide_panel_cover_rows_push_the_queue_down_and_keep_one_queue_row() {
        let input = FrameInput {
            stage: false,
            queue_open: false,
            cover_rows: 12,
            sidebar_overlay: false,
        };
        let l = frame_layout(Rect::new(0, 0, 120, 40), input);
        assert_eq!(l.panel_now_playing.map(|r| r.height), Some(17));
        assert_eq!(l.panel_title.map(|r| r.y), Some(18));
        assert_eq!(l.panel_queue.map(|r| r.height), Some(20));

        let tall_cover = FrameInput {
            stage: false,
            queue_open: false,
            cover_rows: 40,
            sidebar_overlay: false,
        };
        let short = frame_layout(Rect::new(0, 0, 120, 20), tall_cover);
        let queue = short.panel_queue.expect("queue kept");
        assert!(queue.height >= 1);
    }

    #[test]
    fn stage_at_120x40_fills_the_body_above_the_message_row() {
        let l = frame_layout(Rect::new(0, 0, 120, 40), STAGE);
        assert_eq!(l.stage, Some(Rect::new(1, 1, 118, 37)));
        assert_eq!(l.message_row, Some(Rect::new(1, 38, 118, 1)));
        assert_eq!(l.sidebar, None);
        assert_eq!(l.panel, None);
    }

    #[test]
    fn stage_with_the_queue_open_splits_off_a_panel_on_the_right() {
        let l = frame_layout(Rect::new(0, 0, 120, 40), STAGE_QUEUE);
        assert_eq!(l.stage, Some(Rect::new(1, 1, 79, 37)));
        assert_eq!(l.panel, Some(Rect::new(80, 1, 39, 37)));
        // The title is in the top edge (row 0), the queue takes every body row.
        assert_eq!(l.panel_title, Some(Rect::new(81, 0, 38, 1)));
        assert_eq!(l.panel_queue, Some(Rect::new(82, 1, 37, 37)));
    }

    #[test]
    fn frame_layout_stays_inside_tiny_areas() {
        fn inside(r: Rect, area: Rect) -> bool {
            r.x >= area.x
                && r.y >= area.y
                && r.right() <= area.right()
                && r.bottom() <= area.bottom()
        }
        let areas = [
            Rect::new(0, 0, 0, 0),
            Rect::new(0, 0, 1, 1),
            Rect::new(0, 0, 10, 3),
            Rect::new(0, 0, 47, 13),
            Rect::new(0, 0, 69, 9),
            Rect::new(0, 0, 119, 2),
        ];
        for area in areas {
            for input in [BROWSE, BROWSE_OVERLAY, STAGE_QUEUE] {
                let l = frame_layout(area, input);
                let rects = [
                    Some(l.top_edge),
                    Some(l.bottom_edge),
                    l.sidebar,
                    Some(l.main),
                    l.panel,
                    l.panel_now_playing,
                    l.panel_title,
                    l.panel_queue,
                    l.stage,
                    l.message_row,
                    l.bar_divider,
                    l.bar,
                ];
                for rect in rects.into_iter().flatten() {
                    assert!(
                        inside(rect, area),
                        "{rect:?} outside {area:?} for {input:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn panel_cover_rows_is_the_inverse_of_cover_width_and_capped() {
        // 10x20 cells: a 38-column square cover is 19 rows tall.
        assert_eq!(panel_cover_rows(38, 40, FW, FH), 19);
        // Capped at half the body height.
        assert_eq!(panel_cover_rows(38, 20, FW, FH), 10);
        assert_eq!(panel_cover_rows(38, 40, 0, FH), 0);
        assert_eq!(panel_cover_rows(38, 40, FW, 0), 0);
    }
}
