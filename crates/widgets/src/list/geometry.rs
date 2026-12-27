//! Virtualized list arithmetic — pure, no tree and no GPU.
//!
//! Everything in this file is a function from numbers to numbers, and that is
//! deliberate: virtualization is the part that is **easiest to get wrong** and
//! most expensive when it is (one row off = the whole list shivers while you
//! scroll). Keeping it out of the render node means it can be tested to
//! exhaustion without building a single tree — and `table` will later reuse
//! exactly the same code instead of growing a second virtualization system
//! (`KOMPONEN.md` ordering rule #4).

/// The range of rows actually materialized into nodes.
///
/// This is virtualization's promise: its length is proportional to the
/// **viewport**, not to the amount of data. A hundred thousand rows and ten rows
/// produce a range of the same size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ListRange {
    /// Index of the first row.
    pub first: usize,
    /// How many consecutive rows.
    pub len: usize,
}

impl ListRange {
    /// The empty range.
    pub const EMPTY: Self = Self { first: 0, len: 0 };

    /// The index just past the last row.
    pub fn end(self) -> usize {
        self.first + self.len
    }

    /// True when there is not a single row.
    pub fn is_empty(self) -> bool {
        self.len == 0
    }

    /// True when `index` falls inside the range.
    pub fn contains(self, index: usize) -> bool {
        index >= self.first && index < self.end()
    }

    /// Every index in the range.
    pub fn indices(self) -> std::ops::Range<usize> {
        self.first..self.end()
    }
}

/// Measurements of a list with uniform row height.
///
/// **Uniform** is a requirement, not a lazy simplification: only when every row
/// is the same height can "which rows are visible at scroll offset X" be
/// answered in O(1) without ever touching the data. Variable row heights demand
/// a cached prefix-sum, and that is written down as acknowledged debt in
/// [`super`] rather than hidden here.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ListMetrics {
    /// Total number of data rows (hundreds of thousands are fine).
    pub count: usize,
    /// Height of one row, in logical points.
    pub extent: f32,
    /// Header height; `0` = no header.
    pub header: f32,
    /// The header sticks to the top edge as the content scrolls past it.
    pub sticky: bool,
    /// Viewport height as measured by the last layout.
    pub viewport: f32,
}

impl Default for ListMetrics {
    fn default() -> Self {
        Self {
            count: 0,
            extent: 0.0,
            header: 0.0,
            sticky: false,
            viewport: 0.0,
        }
    }
}

impl ListMetrics {
    /// Height of the whole content, as if every row were materialized.
    pub fn content(&self) -> f32 {
        self.header + self.count as f32 * self.extent
    }

    /// The largest scroll offset that still leaves content on screen.
    pub fn max_scroll(&self) -> f32 {
        (self.content() - self.viewport).max(0.0)
    }

    /// Top edge of row `index` in content coordinates.
    pub fn row_top(&self, index: usize) -> f32 {
        self.header + index as f32 * self.extent
    }

    /// The row at content coordinate `y`, if there is one.
    ///
    /// A `y` inside the header area or past the content yields `None` — callers
    /// never have to guess what "index −1" is supposed to mean.
    pub fn index_at(&self, y: f32) -> Option<usize> {
        if self.count == 0 || self.extent <= 0.0 || y < self.header {
            return None;
        }
        let i = ((y - self.header) / self.extent).floor();
        if i < 0.0 {
            return None;
        }
        let i = i as usize;
        (i < self.count).then_some(i)
    }

    /// The rows that must be materialized at scroll offset `offset`.
    ///
    /// `overscan` is the number of spare rows above and below the viewport. It
    /// is not there for looks: within a single frame the scroll position may
    /// already have moved (spring, OS momentum) while the window being built
    /// still belongs to the previous frame. Those spare rows are what keeps the
    /// edges of the list from ever flashing empty.
    pub fn visible_range(&self, offset: f32, overscan: usize) -> ListRange {
        if self.count == 0 || self.extent <= 0.0 || self.viewport <= 0.0 {
            return ListRange::EMPTY;
        }
        let top = offset - self.header;
        let bottom = top + self.viewport;
        if bottom <= 0.0 {
            // The whole viewport still sits inside the header area: no row is
            // visible, but the spare rows are built anyway so the next scroll
            // does not start from nothing.
            return ListRange {
                first: 0,
                len: overscan.min(self.count),
            };
        }
        let last_data = self.count - 1;
        let first = (top.max(0.0) / self.extent).floor() as usize;
        let first = first.min(last_data);
        let last = ((bottom / self.extent).ceil() as usize)
            .saturating_sub(1)
            .min(last_data);
        let first = first.saturating_sub(overscan);
        let last = last.saturating_add(overscan).min(last_data);
        if first > last {
            return ListRange::EMPTY;
        }
        ListRange {
            first,
            len: last - first + 1,
        }
    }

    /// The smallest scroll offset that makes row `index` fully visible.
    ///
    /// A sticky header is taken into account: a row does not count as visible
    /// when the header itself is what hides it.
    pub fn scroll_to_reveal(&self, index: usize, offset: f32) -> f32 {
        if self.count == 0 || self.extent <= 0.0 {
            return offset;
        }
        let index = index.min(self.count - 1);
        let ceiling = if self.sticky { self.header } else { 0.0 };
        let top = self.row_top(index);
        let bottom = top + self.extent;
        let mut result = offset;
        if top < offset + ceiling {
            result = top - ceiling;
        } else if bottom > offset + self.viewport {
            result = bottom - self.viewport;
        }
        result.clamp(0.0, self.max_scroll())
    }

    /// The scroll offset that puts row `index` at the top edge of the viewport.
    pub fn scroll_to_item(&self, index: usize) -> f32 {
        if self.count == 0 {
            return 0.0;
        }
        let ceiling = if self.sticky { self.header } else { 0.0 };
        (self.row_top(index.min(self.count - 1)) - ceiling).clamp(0.0, self.max_scroll())
    }
}

// Rubber banding, momentum, and bounce are deliberately **absent** here: they
// belong to `crate::scroll_view::physics`, and this list lives inside that
// scroll container. Copying them here would give one application two different
// scroll feels — exactly what `KOMPONEN.md` ordering rule #4 forbids.

#[cfg(test)]
mod tests {
    use super::*;

    fn metrics(count: usize, viewport: f32) -> ListMetrics {
        ListMetrics {
            count,
            extent: 44.0,
            header: 0.0,
            sticky: false,
            viewport,
        }
    }

    #[test]
    fn window_is_proportional_to_the_viewport_not_the_data_count() {
        let small = metrics(50, 440.0).visible_range(0.0, 0);
        let giant = metrics(100_000, 440.0).visible_range(0.0, 0);
        assert_eq!(small, giant, "the amount of data must not be a factor");
        assert_eq!(giant.len, 10);

        // Even in the middle of a huge dataset, only ten rows are materialized.
        let center = metrics(100_000, 440.0).visible_range(44.0 * 50_000.0, 0);
        assert_eq!(center.first, 50_000);
        assert_eq!(center.len, 10);
    }

    #[test]
    fn rows_clipped_at_both_edges_are_built_too() {
        // Scrolled by half a row: row 0 is clipped at the top and one extra row
        // appears at the bottom.
        let r = metrics(100, 440.0).visible_range(22.0, 0);
        assert_eq!(r.first, 0);
        assert_eq!(r.end(), 11, "eleven rows touch the viewport");
    }

    #[test]
    fn overscan_widens_both_ways_and_stays_within_the_data() {
        let m = metrics(100, 440.0);
        // Visible: rows 20..=29. Three spare rows on each side.
        let center = m.visible_range(44.0 * 20.0, 3);
        assert_eq!(center.first, 17);
        assert_eq!(center.end(), 33);

        // At either end the spare rows are clamped to the data bounds — no
        // negative indices and none past the end.
        let top = m.visible_range(0.0, 5);
        assert_eq!(top.first, 0);
        let bottom = m.visible_range(m.max_scroll(), 5);
        assert_eq!(bottom.end(), 100);
    }

    #[test]
    fn empty_list_and_zero_viewport_build_nothing() {
        assert!(metrics(0, 440.0).visible_range(0.0, 4).is_empty());
        assert!(metrics(100, 0.0).visible_range(0.0, 4).is_empty());
        let without_height = ListMetrics {
            extent: 0.0,
            ..metrics(100, 440.0)
        };
        assert!(without_height.visible_range(0.0, 4).is_empty());
    }

    #[test]
    fn header_shifts_all_row_coordinates() {
        let m = ListMetrics {
            header: 32.0,
            ..metrics(100, 440.0)
        };
        assert_eq!(m.row_top(0), 32.0);
        assert_eq!(m.content(), 32.0 + 4400.0);
        // At scroll zero the header eats the first 32pt, so one row fewer is
        // visible than in a list without a header.
        let r = m.visible_range(0.0, 0);
        assert_eq!(r.first, 0);
        assert_eq!(r.end(), 10);
    }

    #[test]
    fn index_at_a_content_coordinate() {
        let m = ListMetrics {
            header: 20.0,
            ..metrics(10, 440.0)
        };
        assert_eq!(m.index_at(10.0), None, "still in the header");
        assert_eq!(m.index_at(20.0), Some(0));
        assert_eq!(m.index_at(63.9), Some(0));
        assert_eq!(m.index_at(64.0), Some(1));
        assert_eq!(m.index_at(20.0 + 44.0 * 10.0), None, "past the last row");
    }

    #[test]
    fn maximum_scroll_is_never_negative() {
        // Content shorter than the viewport: there is nothing to scroll.
        assert_eq!(metrics(2, 440.0).max_scroll(), 0.0);
        assert_eq!(metrics(100, 440.0).max_scroll(), 4400.0 - 440.0);
    }

    #[test]
    fn reveal_scrolls_as_little_as_possible() {
        let m = metrics(100, 440.0);
        // Already visible: does not move at all.
        assert_eq!(m.scroll_to_reveal(5, 0.0), 0.0);
        // Below the edge: just enough for the row to touch the bottom edge.
        assert_eq!(m.scroll_to_reveal(10, 0.0), 44.0 * 11.0 - 440.0);
        // Above the edge: just enough for the row to touch the top edge.
        assert_eq!(m.scroll_to_reveal(3, 1000.0), 44.0 * 3.0);
        // Never goes out of bounds.
        assert_eq!(m.scroll_to_reveal(99, 0.0), m.max_scroll());
    }

    #[test]
    fn reveal_respects_the_sticky_header() {
        let m = ListMetrics {
            header: 32.0,
            sticky: true,
            ..metrics(100, 440.0)
        };
        // Row 3 is "visible" at scroll 130 only if the header does not cover it
        // — the header is sticky, so we have to scroll back.
        let result = m.scroll_to_reveal(3, 130.0);
        assert!(
            result + m.header <= m.row_top(3),
            "the header covers row {result}"
        );
    }

    #[test]
    fn scroll_to_item_puts_the_row_at_the_top_edge() {
        let m = metrics(100, 440.0);
        assert_eq!(m.scroll_to_item(0), 0.0);
        assert_eq!(m.scroll_to_item(10), 440.0);
        // The last row cannot sit at the top edge: the scroll bottoms out.
        assert_eq!(m.scroll_to_item(99), m.max_scroll());
        assert_eq!(m.scroll_to_item(9_999), m.max_scroll());
    }
}
