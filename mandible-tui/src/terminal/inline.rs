//! Where the inline area sits on the screen (docs/design.md §2).
//!
//! The area starts on the cursor's row, or on the row below it when the
//! cursor is partway along a line, so a shell widget's prompt stays visible.
//! When the screen has too few rows below, line feeds scroll it up.

use crate::fit::MIN_HEIGHT;
use mandible_core::config::Height;
use ratatui::layout::{Position, Rect, Size};

/// The rows the inline area holds, and where the cursor goes back to when
/// mandible quits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Placement {
    pub area: Rect,
    pub cursor: Position,
}

/// The area's row count: `height`, at least [`MIN_HEIGHT`], at most the screen.
fn rows(height: Height, screen_rows: u16) -> u16 {
    height.rows(screen_rows).max(MIN_HEIGHT).min(screen_rows)
}

/// The placement for a cursor at `cursor`, and how many line feeds written
/// at the cursor make room for it.
pub(super) fn place(cursor: Position, size: Size, height: Height) -> (Placement, u16) {
    let below = u16::from(cursor.x > 0);
    let rows = rows(height, size.height)
        .min(size.height.saturating_sub(below))
        .max(1);
    let feeds = below + rows - 1;
    let last = cursor.y.saturating_add(feeds);
    let scrolled = last.saturating_add(1).saturating_sub(size.height);
    let top = cursor.y.saturating_add(below).saturating_sub(scrolled);
    let placement = Placement {
        area: Rect::new(0, top, size.width, rows),
        cursor: Position::new(cursor.x, cursor.y.saturating_sub(scrolled)),
    };
    (placement, feeds)
}

impl Placement {
    /// The placement again from `top`, the row the terminal now reports for
    /// the area's old top row, and the line feeds that make room below it.
    pub(super) fn moved_to(self, top: u16, size: Size, height: Height) -> (Placement, u16) {
        let (placed, feeds) = place(Position::new(0, top), size, height);
        let cursor = self.at_top(placed.area.y, size.width).cursor;
        (Placement { cursor, ..placed }, feeds)
    }

    /// This placement with its top row at `top` on a screen `width` wide,
    /// nothing scrolled. The cursor keeps its offset above the area.
    pub(super) fn at_top(self, top: u16, width: u16) -> Placement {
        let above = self.area.y.saturating_sub(self.cursor.y);
        Placement {
            area: Rect {
                y: top,
                width,
                ..self.area
            },
            cursor: Position::new(
                self.cursor.x.min(width.saturating_sub(1)),
                top.saturating_sub(above),
            ),
        }
    }

    /// The same placement on a resized screen: the area keeps its top row
    /// unless the screen got too short, and then moves up with the cursor.
    pub(super) fn refit(self, size: Size, height: Height) -> Placement {
        let rows = rows(height, size.height);
        let top = self.area.y.min(size.height.saturating_sub(rows));
        let shift = self.area.y - top;
        Placement {
            area: Rect::new(0, top, size.width, rows),
            cursor: Position::new(
                self.cursor.x.min(size.width.saturating_sub(1)),
                self.cursor.y.saturating_sub(shift),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Size = Size {
        width: 80,
        height: 40,
    };

    #[test]
    fn a_cursor_at_a_line_start_holds_the_area_and_one_mid_line_sits_above_it() {
        let (at_start, feeds) = place(Position::new(0, 5), SCREEN, Height::Rows(12));
        assert_eq!(
            (at_start.area, at_start.cursor, feeds),
            (Rect::new(0, 5, 80, 12), Position::new(0, 5), 11)
        );
        let (mid_line, feeds) = place(Position::new(7, 5), SCREEN, Height::Rows(12));
        assert_eq!(
            (mid_line.area, mid_line.cursor, feeds),
            (Rect::new(0, 6, 80, 12), Position::new(7, 5), 12)
        );
    }

    #[test]
    fn near_the_bottom_the_screen_scrolls_and_the_cursor_moves_up_with_it() {
        let (placed, feeds) = place(Position::new(7, 39), SCREEN, Height::Percent(50));
        assert_eq!(feeds, 20);
        assert_eq!(placed.area, Rect::new(0, 20, 80, 20));
        assert_eq!(placed.cursor, Position::new(7, 19));
    }

    #[test]
    fn a_mid_line_prompt_stays_on_screen_when_the_area_wants_every_row() {
        let (placed, _) = place(Position::new(7, 39), SCREEN, Height::Percent(100));
        assert_eq!(placed.area, Rect::new(0, 1, 80, 39));
        assert_eq!(placed.cursor, Position::new(7, 0));
    }

    #[test]
    fn the_area_is_never_shorter_than_the_minimum_the_layout_needs() {
        let (placed, _) = place(Position::new(0, 0), SCREEN, Height::Rows(3));
        assert_eq!(placed.area.height, MIN_HEIGHT);
    }

    #[test]
    fn a_shorter_screen_moves_the_area_and_the_cursor_up_together() {
        let (placed, _) = place(Position::new(7, 25), SCREEN, Height::Rows(10));
        let refit = placed.refit(Size::new(60, 30), Height::Rows(10));
        assert_eq!(refit.area, Rect::new(0, 20, 60, 10));
        assert_eq!(refit.cursor, Position::new(7, 19));
    }

    #[test]
    fn a_reported_top_row_moves_the_area_and_keeps_the_prompt_above_it() {
        let (placed, _) = place(
            Position::new(7, 14),
            Size::new(100, 30),
            Height::Percent(50),
        );
        assert_eq!(placed.area, Rect::new(0, 15, 100, 15));
        let (moved, feeds) = placed.moved_to(12, Size::new(80, 24), Height::Percent(50));
        assert_eq!(
            (moved.area, moved.cursor, feeds),
            (Rect::new(0, 12, 80, 12), Position::new(7, 11), 11)
        );
        let (near_bottom, feeds) = placed.moved_to(20, Size::new(80, 24), Height::Percent(50));
        assert_eq!(
            (near_bottom.area, near_bottom.cursor, feeds),
            (Rect::new(0, 12, 80, 12), Position::new(7, 11), 11)
        );
    }

    #[test]
    fn quitting_after_a_reflow_clears_from_the_reported_row_without_scrolling() {
        let (placed, _) = place(Position::new(7, 14), Size::new(100, 30), Height::Rows(15));
        let exit = placed.at_top(3, 70);
        assert_eq!(exit.area, Rect::new(0, 3, 70, 15));
        assert_eq!(exit.cursor, Position::new(7, 2));
        assert_eq!(placed.at_top(0, 70).cursor, Position::new(7, 0));
    }
}
