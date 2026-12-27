//! Table row selection: single, multiple, shift, and ⌘ — pure, with no tree.
//!
//! ## Why ranges, not a set of indices
//!
//! The first temptation is `HashSet<usize>`. It is wrong here, and wrong in a
//! measurable way: the selection lives in a
//! [`Signal`](silka_core::signals::Signal) that is **cloned on every rebuild**,
//! and this table is designed for a hundred thousand rows. ⌘A over a set of
//! indices means a hundred thousand `usize` copied every time the user scrolls
//! by one row — the "virtualization" promise broken in the one place nobody
//! looks.
//!
//! So the selection is stored as a **sorted list of inclusive ranges that are
//! disjoint and non-adjacent**. ⌘A becomes a single range; a scattered ⌘-click
//! selection stays as small as its number of runs; and `contains` stays
//! O(log n).

use silka_core::input::Modifiers;

/// How many rows may be selected at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SelectionMode {
    /// Many rows: shift extends, ⌘ (Ctrl on Win/Linux) adds or removes.
    #[default]
    Multiple,
    /// Exactly one row.
    Single,
    /// No selection at all — a purely presentational table.
    None,
}

impl SelectionMode {
    /// True when this table has a notion of a "selected row".
    pub fn is_selectable(self) -> bool {
        !matches!(self, SelectionMode::None)
    }
}

/// The rows currently selected, along with the anchor and the active row.
///
/// `anchor` is the pivot for shift-clicking; `lead` is the row touched last —
/// it is the one that holds the focus ring and the one scrolled into view.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Selection {
    /// Inclusive `(start, end)` ranges: sorted, disjoint, and non-adjacent.
    ranges: Vec<(usize, usize)>,
    anchor: Option<usize>,
    lead: Option<usize>,
}

impl Selection {
    /// The empty selection.
    pub const EMPTY: Self = Self {
        ranges: Vec::new(),
        anchor: None,
        lead: None,
    };

    /// A selection holding a single row.
    pub fn single(index: usize) -> Self {
        let mut s = Self::default();
        s.select_only(index);
        s
    }

    /// True when not a single row is selected.
    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    /// How many rows are selected in total.
    pub fn len(&self) -> usize {
        self.ranges.iter().map(|(a, b)| b - a + 1).sum()
    }

    /// How many runs of consecutive selected rows there are.
    ///
    /// This, not [`Selection::len`], is the selection's real memory footprint.
    pub fn range_count(&self) -> usize {
        self.ranges.len()
    }

    /// The selected ranges, in order.
    pub fn ranges(&self) -> &[(usize, usize)] {
        &self.ranges
    }

    /// True when row `index` is selected.
    pub fn contains(&self, index: usize) -> bool {
        self.ranges
            .binary_search_by(|(a, b)| {
                if index < *a {
                    core::cmp::Ordering::Greater
                } else if index > *b {
                    core::cmp::Ordering::Less
                } else {
                    core::cmp::Ordering::Equal
                }
            })
            .is_ok()
    }

    /// The first selected row.
    pub fn first(&self) -> Option<usize> {
        self.ranges.first().map(|(a, _)| *a)
    }

    /// The pivot for shift-clicking.
    pub fn anchor(&self) -> Option<usize> {
        self.anchor
    }

    /// The row touched last — holder of the focus ring.
    pub fn lead(&self) -> Option<usize> {
        self.lead
    }

    /// Set the active row without changing anything that is selected.
    pub fn set_lead(&mut self, index: Option<usize>) {
        self.lead = index;
    }

    /// The selected rows that fall inside `first..first + len`.
    ///
    /// Used while painting: only the rows inside the window need highlighting,
    /// and their count is always bounded by the viewport even when the
    /// selection covers a hundred thousand rows.
    pub fn ranges_within(&self, first: usize, len: usize) -> impl Iterator<Item = (usize, usize)> {
        let end = first.saturating_add(len);
        self.ranges
            .clone()
            .into_iter()
            .filter(move |(a, b)| *a < end && *b >= first)
            .map(move |(a, b)| (a.max(first), b.min(end.saturating_sub(1))))
    }

    /// Drop the entire selection (the anchor and active row go with it).
    pub fn clear(&mut self) {
        self.ranges.clear();
        self.anchor = None;
        self.lead = None;
    }

    /// Select **only** row `index`.
    pub fn select_only(&mut self, index: usize) {
        self.ranges.clear();
        self.ranges.push((index, index));
        self.anchor = Some(index);
        self.lead = Some(index);
    }

    /// Add the range `a..=b` to the selection.
    pub fn add_range(&mut self, a: usize, b: usize) {
        let (mut lo, mut hi) = (a.min(b), a.max(b));
        let mut out = Vec::with_capacity(self.ranges.len() + 1);
        let mut i = 0;
        // Ranges entirely to the left and not touching: pass them through.
        while i < self.ranges.len() && self.ranges[i].1.saturating_add(1) < lo {
            out.push(self.ranges[i]);
            i += 1;
        }
        // Ranges that touch or overlap: merge them into one.
        while i < self.ranges.len() && self.ranges[i].0 <= hi.saturating_add(1) {
            lo = lo.min(self.ranges[i].0);
            hi = hi.max(self.ranges[i].1);
            i += 1;
        }
        out.push((lo, hi));
        out.extend_from_slice(&self.ranges[i..]);
        self.ranges = out;
    }

    /// Remove one row from the selection (splitting a range when necessary).
    pub fn remove(&mut self, index: usize) {
        let Some(pos) = self
            .ranges
            .iter()
            .position(|(a, b)| index >= *a && index <= *b)
        else {
            return;
        };
        let (a, b) = self.ranges[pos];
        self.ranges.remove(pos);
        if index > a {
            self.ranges.insert(pos, (a, index - 1));
        }
        if index < b {
            let insert = if index > a { pos + 1 } else { pos };
            self.ranges.insert(insert, (index + 1, b));
        }
    }

    /// Toggle a single row (⌘-click).
    pub fn toggle(&mut self, index: usize) {
        if self.contains(index) {
            self.remove(index);
        } else {
            self.add_range(index, index);
        }
        self.anchor = Some(index);
        self.lead = Some(index);
    }

    /// Select **only** the range `a..=b`.
    pub fn select_range(&mut self, a: usize, b: usize) {
        self.ranges.clear();
        self.add_range(a, b);
    }

    /// Select all `count` rows — one range, however large it gets.
    pub fn select_all(&mut self, count: usize) {
        self.ranges.clear();
        if count == 0 {
            self.anchor = None;
            self.lead = None;
            return;
        }
        self.ranges.push((0, count - 1));
        self.anchor = Some(0);
        self.lead = Some(count - 1);
    }

    /// Apply a click on row `index`.
    ///
    /// The rules are Finder's rules, and not one of them may differ:
    ///
    /// | Modifier | Effect |
    /// |---|---|
    /// | plain click | that row alone; the anchor moves there |
    /// | ⌘-click | toggle that row, leave the rest alone |
    /// | ⇧-click | the range from the anchor to that row, **replacing** |
    /// | ⇧⌘-click | the range from the anchor, **added** to what is there |
    pub fn apply_click(&mut self, index: usize, modifiers: Modifiers, mode: SelectionMode) -> bool {
        let before = self.clone();
        match mode {
            SelectionMode::None => return false,
            SelectionMode::Single => self.select_only(index),
            SelectionMode::Multiple => {
                let shift = modifiers.contains(Modifiers::SHIFT);
                let command = modifiers.contains(Modifiers::COMMAND);
                match (shift, command, self.anchor) {
                    (true, true, Some(a)) => {
                        self.add_range(a, index);
                        self.lead = Some(index);
                    }
                    (true, false, Some(a)) => {
                        self.select_range(a, index);
                        self.anchor = Some(a);
                        self.lead = Some(index);
                    }
                    (_, true, _) => self.toggle(index),
                    _ => self.select_only(index),
                }
            }
        }
        *self != before
    }

    /// Apply a keyboard move to row `target`.
    ///
    /// `extend` (⇧ held) extends from the anchor without moving it — that is
    /// what makes repeated ⇧↓ grow in one direction and shrink again when it
    /// reverses, instead of piling up a new range with every keystroke.
    pub fn apply_move(&mut self, target: usize, extend: bool, mode: SelectionMode) -> bool {
        let before = self.clone();
        match mode {
            SelectionMode::None => return false,
            SelectionMode::Single => self.select_only(target),
            SelectionMode::Multiple => match (extend, self.anchor) {
                (true, Some(a)) => {
                    self.select_range(a, target);
                    self.anchor = Some(a);
                    self.lead = Some(target);
                }
                _ => self.select_only(target),
            },
        }
        *self != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selection(span: &[(usize, usize)]) -> Selection {
        let mut s = Selection::default();
        for (a, b) in span {
            s.add_range(*a, *b);
        }
        s
    }

    #[test]
    fn touching_ranges_are_merged_into_one() {
        let s = selection(&[(0, 3), (4, 6)]);
        assert_eq!(s.ranges(), &[(0, 6)]);
        assert_eq!(s.range_count(), 1);
        assert_eq!(s.len(), 7);
    }

    #[test]
    fn distant_ranges_stay_separate_and_ordered() {
        let s = selection(&[(10, 12), (0, 2), (20, 20)]);
        assert_eq!(s.ranges(), &[(0, 2), (10, 12), (20, 20)]);
        assert_eq!(s.len(), 7);
    }

    #[test]
    fn overlapping_ranges_are_merged() {
        let s = selection(&[(0, 10), (5, 20), (30, 40), (15, 35)]);
        assert_eq!(s.ranges(), &[(0, 40)]);
    }

    #[test]
    fn contains_is_right_at_the_edges_and_outside() {
        let s = selection(&[(5, 9), (20, 20)]);
        assert!(!s.contains(4));
        assert!(s.contains(5));
        assert!(s.contains(9));
        assert!(!s.contains(10));
        assert!(s.contains(20));
        assert!(!s.contains(21));
    }

    #[test]
    fn removing_a_middle_row_splits_the_range() {
        let mut s = selection(&[(0, 10)]);
        s.remove(5);
        assert_eq!(s.ranges(), &[(0, 4), (6, 10)]);
        // Left edge: the range shrinks, it does not split.
        s.remove(0);
        assert_eq!(s.ranges(), &[(1, 4), (6, 10)]);
        // Right edge: likewise.
        s.remove(10);
        assert_eq!(s.ranges(), &[(1, 4), (6, 9)]);
        // A one-row range disappears entirely.
        let mut one = selection(&[(3, 3)]);
        one.remove(3);
        assert!(one.is_empty());
    }

    #[test]
    fn selecting_a_hundred_thousand_rows_is_still_one_range() {
        let mut s = Selection::default();
        s.select_all(100_000);
        assert_eq!(s.len(), 100_000);
        assert_eq!(
            s.range_count(),
            1,
            "⌘A must not create a hundred thousand entries"
        );
        assert!(s.contains(0));
        assert!(s.contains(99_999));
        assert!(!s.contains(100_000));
    }

    #[test]
    fn only_ranges_inside_the_window_need_drawing() {
        let mut s = Selection::default();
        s.select_all(100_000);
        let visible: Vec<_> = s.ranges_within(50_000, 10).collect();
        assert_eq!(visible, vec![(50_000, 50_009)]);

        let s = selection(&[(0, 5), (100, 200), (900, 901)]);
        let visible: Vec<_> = s.ranges_within(90, 30).collect();
        assert_eq!(visible, vec![(100, 119)]);
    }

    #[test]
    fn plain_click_leaves_one_row() {
        let mut s = selection(&[(0, 10)]);
        assert!(s.apply_click(3, Modifiers::NONE, SelectionMode::Multiple));
        assert_eq!(s.ranges(), &[(3, 3)]);
        assert_eq!(s.anchor(), Some(3));
        assert_eq!(s.lead(), Some(3));
        // Clicking the same row again changes nothing.
        assert!(!s.apply_click(3, Modifiers::NONE, SelectionMode::Multiple));
    }

    #[test]
    fn shift_click_spans_from_the_anchor_and_replaces() {
        let mut s = Selection::default();
        s.apply_click(5, Modifiers::NONE, SelectionMode::Multiple);
        s.apply_click(9, Modifiers::SHIFT, SelectionMode::Multiple);
        assert_eq!(s.ranges(), &[(5, 9)]);
        assert_eq!(s.anchor(), Some(5), "the anchor does not move along");

        // Reversing direction shrinks it again instead of piling up.
        s.apply_click(2, Modifiers::SHIFT, SelectionMode::Multiple);
        assert_eq!(s.ranges(), &[(2, 5)]);
    }

    #[test]
    fn command_click_flips_one_row_without_touching_the_rest() {
        let mut s = Selection::default();
        s.apply_click(1, Modifiers::NONE, SelectionMode::Multiple);
        s.apply_click(5, Modifiers::COMMAND, SelectionMode::Multiple);
        s.apply_click(9, Modifiers::COMMAND, SelectionMode::Multiple);
        assert_eq!(s.ranges(), &[(1, 1), (5, 5), (9, 9)]);
        // Once more = deselect.
        s.apply_click(5, Modifiers::COMMAND, SelectionMode::Multiple);
        assert_eq!(s.ranges(), &[(1, 1), (9, 9)]);
    }

    #[test]
    fn shift_command_click_adds_a_range_without_clearing() {
        let mut s = Selection::default();
        s.apply_click(0, Modifiers::NONE, SelectionMode::Multiple);
        s.apply_click(10, Modifiers::COMMAND, SelectionMode::Multiple);
        s.apply_click(
            14,
            Modifiers::SHIFT | Modifiers::COMMAND,
            SelectionMode::Multiple,
        );
        assert_eq!(s.ranges(), &[(0, 0), (10, 14)]);
    }

    #[test]
    fn single_mode_ignores_modifiers() {
        let mut s = Selection::default();
        s.apply_click(2, Modifiers::NONE, SelectionMode::Single);
        s.apply_click(8, Modifiers::SHIFT, SelectionMode::Single);
        assert_eq!(s.ranges(), &[(8, 8)]);
        s.apply_click(3, Modifiers::COMMAND, SelectionMode::Single);
        assert_eq!(s.ranges(), &[(3, 3)]);
    }

    #[test]
    fn a_mode_without_selection_never_changes() {
        let mut s = Selection::default();
        assert!(!s.apply_click(2, Modifiers::NONE, SelectionMode::None));
        assert!(s.is_empty());
        assert!(!s.apply_move(4, true, SelectionMode::None));
    }

    #[test]
    fn shift_arrow_grows_and_shrinks_from_the_same_anchor() {
        let mut s = Selection::default();
        s.apply_move(4, false, SelectionMode::Multiple);
        s.apply_move(5, true, SelectionMode::Multiple);
        s.apply_move(6, true, SelectionMode::Multiple);
        assert_eq!(s.ranges(), &[(4, 6)]);
        assert_eq!(s.lead(), Some(6));
        s.apply_move(5, true, SelectionMode::Multiple);
        assert_eq!(
            s.ranges(),
            &[(4, 5)],
            "reversing = shrinking, not piling up"
        );
        assert_eq!(s.anchor(), Some(4));
    }

    #[test]
    fn an_arrow_without_shift_always_leaves_one_row() {
        let mut s = Selection::default();
        s.select_all(50);
        s.apply_move(7, false, SelectionMode::Multiple);
        assert_eq!(s.ranges(), &[(7, 7)]);
        assert_eq!(s.anchor(), Some(7));
    }

    #[test]
    fn clearing_the_selection_also_clears_the_anchor() {
        let mut s = Selection::single(3);
        s.clear();
        assert!(s.is_empty());
        assert_eq!(s.anchor(), None);
        assert_eq!(s.lead(), None);
    }
}
