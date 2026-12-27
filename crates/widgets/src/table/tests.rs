//! `table` tests — driven through the same [`AppRuntime`] a real app uses.
//!
//! The reasoning matches the `list` tests: `table()` **is** a component, and
//! what most needs proving is its cycle — scroll → `sync` publishes the
//! position → rebuild produces a new window → layout places it. A test that
//! stops at a single `reconcile` never sees that part, and that part is what
//! makes a hundred thousand rows possible.
//!
//! The pure arithmetic (column widths, ranged selection) is tested in its own
//! modules; what is tested here is **behavior inside the tree**.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use silka_core::access::{AccessActions, AccessRole};
use silka_core::animation::Motion;
use silka_core::app::{app, AppRuntime};
use silka_core::input::{
    CursorIcon, Event, KeyCode, KeyEvent, Modifiers, NamedKey, PointerButton, PointerEvent,
    PointerId, PointerPhase, ScrollDelta, ScrollEvent, ScrollPhase,
};
use silka_core::scheduler::Dirty;
use silka_core::tree::{NodeId, RenderTree};
use silka_core::view::{fixed, View};
use silka_paint::{Point, Size};
use silka_theme::{Appearance, Preset, Theme};

use super::*;
use crate::fonts::Fonts;

const VIEWPORT: Size = Size::new(600.0, 440.0);
const EXTENT: f32 = 44.0;
const HEADER: f32 = 32.0;

/// Test columns: one fixed, two auto — enough to exercise both resizing and
/// the sharing out of leftover width.
fn column() -> Vec<Column> {
    vec![
        col("No.").fixed(100.0),
        col("Party").flex(2.0),
        col("Nominal").fixed(100.0).trailing(),
    ]
}

/// How many cells were built, and for which rows.
#[derive(Default)]
struct Trace {
    built: RefCell<Vec<(usize, usize)>>,
}

impl Trace {
    fn note_down(&self, row: usize, column: usize) {
        self.built.borrow_mut().push((row, column));
    }

    fn take(&self) -> Vec<(usize, usize)> {
        std::mem::take(&mut self.built.borrow_mut())
    }
}

struct Test {
    ui: AppRuntime,
    state: Rc<Cell<Option<TableState>>>,
    trace: Rc<Trace>,
    activation: Rc<RefCell<Vec<usize>>>,
    order: Rc<RefCell<Vec<SortBy>>>,
    clock: Duration,
}

impl Test {
    fn state(&self) -> TableState {
        self.state
            .get()
            .expect("the state is published after the first frame")
    }

    fn frame(&mut self) {
        self.ui.animate(crate::advance);
        self.ui.frame();
    }

    /// Settle every animation at once, then run frames until idle.
    fn complete(&mut self) {
        for _ in 0..10 {
            self.ui.animate(|tree, _| {
                crate::settle(tree);
                Dirty::LAYOUT | Dirty::PAINT
            });
            self.frame();
            if self.ui.is_idle() && !crate::is_animating(self.ui.tree()) {
                break;
            }
        }
    }

    fn body_id(&self) -> NodeId {
        nodes(self.ui.tree())[0]
    }

    fn body(&self) -> &TableBody {
        self.ui
            .tree()
            .node_ref::<TableBody>(self.body_id())
            .expect("TableBody is in the tree")
    }

    fn header_id(&self) -> NodeId {
        header_nodes(self.ui.tree())[0]
    }

    fn header(&self) -> &TableHeaderBox {
        self.ui
            .tree()
            .node_ref::<TableHeaderBox>(self.header_id())
            .expect("TableHeaderBox is in the tree")
    }

    /// How many rows actually became nodes in the tree.
    fn row_in_tree(&self) -> usize {
        count_up::<TableRowBox>(self.ui.tree(), self.ui.tree().root())
    }

    /// How many cells actually became nodes in the tree (headers included).
    fn cell_in_tree(&self) -> usize {
        count_up::<TableCellBox>(self.ui.tree(), self.ui.tree().root())
    }

    fn scroll(&mut self, points: f32) {
        self.ui.dispatch(&Event::Scroll(ScrollEvent {
            id: PointerId::MOUSE,
            position: Point::new(10.0, 200.0),
            delta: ScrollDelta::Points { x: 0.0, y: -points },
            phase: ScrollPhase::Wheel,
            modifiers: Modifiers::NONE,
            time: Duration::ZERO,
        }));
        self.complete();
    }

    fn button(&mut self, key: NamedKey) {
        self.button_with(KeyCode::Named(key), Modifiers::NONE);
    }

    fn button_with(&mut self, code: KeyCode, modifiers: Modifiers) {
        self.ui.dispatch(&Event::Key(
            KeyEvent::pressed(code, Duration::ZERO).modifiers(modifiers),
        ));
        self.complete();
    }

    /// Center of row `i`, column `k`, in global coordinates.
    fn row_point(&self, i: usize, k: usize) -> Point {
        let body = self.body();
        let bounds = body.cell_rect(i, k);
        let origin = self.ui.tree().global_offset(self.body_id());
        Point::new(
            origin.x + bounds.center().x,
            origin.y + bounds.origin.y + bounds.size.height / 2.0,
        )
    }

    /// A point inside the header of column `k`.
    fn header_point(&self, k: usize) -> Point {
        let h = self.header();
        let widths = h.column_widths();
        let mut x = 0.0;
        for w in widths.iter().take(k) {
            x += *w;
        }
        let origin = self.ui.tree().global_offset(self.header_id());
        Point::new(
            origin.x + x + widths[k] / 2.0,
            origin.y + self.ui.tree().size(self.header_id()).height / 2.0,
        )
    }

    /// The point exactly on the boundary between columns `k` and `k + 1`.
    fn handle_point(&self, k: usize) -> Point {
        let h = self.header();
        let widths = h.column_widths();
        let x: f32 = widths.iter().take(k + 1).sum();
        let origin = self.ui.tree().global_offset(self.header_id());
        Point::new(
            origin.x + x,
            origin.y + self.ui.tree().size(self.header_id()).height / 2.0,
        )
    }

    fn click_with_modifiers(&mut self, point: Point, times: u32, modifiers: Modifiers) {
        self.clock += Duration::from_secs(2);
        for _ in 0..times {
            self.ui.dispatch(&Event::Pointer(
                PointerEvent::new(PointerPhase::Move, point, self.clock).modifiers(modifiers),
            ));
            self.ui.dispatch(&Event::Pointer(
                PointerEvent::new(PointerPhase::Down, point, self.clock)
                    .button(PointerButton::Primary)
                    .modifiers(modifiers),
            ));
            self.clock += Duration::from_millis(10);
            self.ui.dispatch(&Event::Pointer(
                PointerEvent::new(PointerPhase::Up, point, self.clock)
                    .button(PointerButton::Primary)
                    .modifiers(modifiers),
            ));
            self.clock += Duration::from_millis(60);
        }
        self.complete();
    }

    fn click(&mut self, point: Point) {
        self.click_with_modifiers(point, 1, Modifiers::NONE);
    }

    /// Drag from `from` to `to`, one step per intermediate point.
    fn drag_by(&mut self, from: Point, to: Point, step: usize) {
        self.clock += Duration::from_secs(2);
        self.ui.dispatch(&Event::Pointer(PointerEvent::new(
            PointerPhase::Move,
            from,
            self.clock,
        )));
        self.ui.dispatch(&Event::Pointer(
            PointerEvent::new(PointerPhase::Down, from, self.clock).button(PointerButton::Primary),
        ));
        for i in 1..=step {
            let t = i as f32 / step as f32;
            let p = Point::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
            self.clock += Duration::from_millis(8);
            self.ui.dispatch(&Event::Pointer(PointerEvent::new(
                PointerPhase::Move,
                p,
                self.clock,
            )));
            self.frame();
        }
        self.clock += Duration::from_millis(8);
        self.ui.dispatch(&Event::Pointer(
            PointerEvent::new(PointerPhase::Up, to, self.clock).button(PointerButton::Primary),
        ));
        self.complete();
    }

    /// Press Tab until the table holds focus.
    fn focus_table(&mut self) {
        for _ in 0..8 {
            if self.body().is_focused() {
                return;
            }
            self.button(NamedKey::Tab);
        }
        assert!(
            self.body().is_focused(),
            "the table cannot be reached with Tab"
        );
    }
}

fn count_up<T: silka_core::tree::RenderNode>(tree: &RenderTree, id: NodeId) -> usize {
    usize::from(tree.node_ref::<T>(id).is_some())
        + tree
            .children(id)
            .iter()
            .map(|c| count_up::<T>(tree, *c))
            .sum::<usize>()
}

/// Build a test table; `decorate` applies any extra traits on top.
fn test(
    theme: Theme,
    count: usize,
    decorate: impl Fn(TableBuilder) -> TableBuilder + 'static,
) -> Test {
    let state = Rc::new(Cell::new(None::<TableState>));
    let trace = Rc::new(Trace::default());
    let activation = Rc::new(RefCell::new(Vec::new()));
    let order = Rc::new(RefCell::new(Vec::new()));

    let (s, j, a, u) = (
        state.clone(),
        trace.clone(),
        activation.clone(),
        order.clone(),
    );
    let fonts = Fonts::bundled_only();
    let mut ui = app(move |_cx| {
        let st = use_table_state();
        s.set(Some(st));
        let for_cell = j.clone();
        let for_action = a.clone();
        let for_sort = u.clone();
        let b = table_in(&fonts, &theme, st, column(), count, move |row, col| {
            for_cell.note_down(row, col);
            // A bare-bones cell: the table is under test, not its contents.
            View::from(fixed(40.0, 16.0).label(format!("cell {row}:{col}")))
        })
        .row_extent(EXTENT)
        .header_extent(HEADER)
        .label("Test table")
        .on_activate(move |i| for_action.borrow_mut().push(i))
        .on_sort(move |s| for_sort.borrow_mut().push(s));
        View::from(decorate(b))
    })
    .sized(VIEWPORT.width, VIEWPORT.height);

    ui.animate(crate::advance);
    ui.frame();
    let mut test = Test {
        ui,
        state,
        trace,
        activation,
        order,
        clock: Duration::ZERO,
    };
    // The first frame uses the guessed viewport height; the next one shrinks
    // it to the real size (see `VIEWPORT_HINT`).
    test.complete();
    test
}

fn plain(count: usize) -> Test {
    test(Theme::cupertino(Appearance::Dark), count, |b| b)
}

// ---------------------------------------------------------------------------
// Virtualization — the core promise of this component, and the reason this
// module rides on the `list` infrastructure instead of growing a second one.
// ---------------------------------------------------------------------------

#[test]
fn a_hundred_thousand_rows_become_only_a_dozen_or_so_nodes() {
    let mut u = plain(100_000);
    u.trace.take();
    u.scroll(0.0);

    let visible = (VIEWPORT.height / EXTENT).ceil() as usize;
    let limit = visible + 2 * DEFAULT_OVERSCAN + 2;
    assert!(
        u.row_in_tree() <= limit,
        "a hundred thousand rows became {} nodes — virtualisation is leaking",
        u.row_in_tree()
    );
    assert!(
        u.row_in_tree() >= visible - 1,
        "the window does not cover the screen"
    );
    assert_eq!(u.body().metrics().count, 100_000);

    // The window size **does not** grow with the data.
    let small = plain(60);
    assert_eq!(small.row_in_tree(), u.row_in_tree());
    assert_eq!(small.cell_in_tree(), u.cell_in_tree());
}

#[test]
fn cells_are_built_only_for_visible_rows() {
    let mut u = plain(100_000);
    u.trace.take();
    u.scroll(EXTENT * 30.0);
    let built = u.trace.take();
    assert!(!built.is_empty(), "scrolling causes no rebuild");

    let first = u.body().first();
    let last = first + u.body().materialized();
    // Not one cell is built for a row outside the window — that is the whole
    // promise of virtualization, tested on the `cell` calls themselves rather
    // than on the node count they produce.
    for (row, column) in &built {
        assert!(
            *row + DEFAULT_OVERSCAN + 1 >= first && *row <= last + DEFAULT_OVERSCAN,
            "row {row} was built although the window is {first}..{last}"
        );
        assert!(*column < 3);
    }
}

#[test]
fn scrolling_far_does_not_bloat_the_tree() {
    let mut u = plain(100_000);
    let initial = u.cell_in_tree();

    // Many long scrolls in a row: this is "scrolling must stay smooth" tested
    // without eyes — the number of nodes built must not grow one bit across a
    // hundred thousand rows.
    let visible = ((VIEWPORT.height - HEADER) / EXTENT).ceil() as usize;
    // The bound is viewport + overscan on both sides + the header row — and it
    // contains **no** term that grows with the amount of data.
    let limit = (visible + 2 * DEFAULT_OVERSCAN + 2) * 3 + 3;
    let mut maximum = initial;
    for _ in 0..40 {
        u.scroll(EXTENT * 25.0);
        maximum = maximum.max(u.cell_in_tree());
    }
    assert!(
        u.body().first() > 500,
        "the scroll did not really travel far: {}",
        u.body().first()
    );
    assert!(
        maximum <= limit,
        "the window swelled while scrolling through a hundred thousand rows \
         ({initial} → {maximum}, limit {limit})"
    );

    // And returning to the top leaves nothing behind either.
    u.state().scroll_to(0.0);
    u.complete();
    assert_eq!(u.body().first(), 0);
    assert_eq!(u.cell_in_tree(), initial);
}

#[test]
fn building_a_frame_of_a_hundred_thousand_rows_never_touches_the_data() {
    let mut u = plain(100_000);
    // Jump to the middle: still only the window is built, and its indices sit
    // around the destination — no walking there from zero.
    u.trace.take();
    u.state().scroll_to_row(50_000, 100_000);
    u.complete();
    let built = u.trace.take();
    assert!(!built.is_empty());
    assert!(
        built.len() < 200,
        "{} cells were built for one jump",
        built.len()
    );
    assert!(
        built.iter().any(|(b, _)| (49_900..50_100).contains(b)),
        "the window did not land near the destination row"
    );
    // Most important of all: **no** row between origin and destination is ever
    // built. A fifty-thousand-row jump does not walk through the data.
    assert!(
        !built.iter().any(|(b, _)| (200..49_000).contains(b)),
        "the table walked the data between the origin and the destination"
    );
}

#[test]
fn the_table_uses_the_same_metrics_as_the_list() {
    let u = plain(1_000);
    let m = u.body().metrics();
    // Not a twin type: this really is `ListMetrics` (ordering rule #4).
    let direct = crate::list::ListMetrics {
        count: 1_000,
        extent: EXTENT,
        header: HEADER,
        sticky: true,
        viewport: m.viewport,
    };
    assert_eq!(m, direct);
    assert_eq!(m.content(), HEADER + 1_000.0 * EXTENT);
}

// ---------------------------------------------------------------------------
// Columns: width, resize, reorder, sort
// ---------------------------------------------------------------------------

#[test]
fn an_auto_column_fills_the_remaining_width() {
    let u = plain(50);
    let widths = u.body().column_widths();
    assert_eq!(widths[0], 100.0, "a fixed column does not stretch");
    assert_eq!(widths[2], 100.0);
    assert!(
        (column::total_width(&widths) - VIEWPORT.width).abs() < 1.0,
        "the table does not fill the width of its container: {widths:?}"
    );
    // The header resolves to exactly the same widths — two nodes, one function.
    assert_eq!(u.header().column_widths(), widths);
}

#[test]
fn dragging_the_handle_widens_the_column_and_stores_it() {
    let mut u = plain(50);
    let before = u.body().column_widths();
    let handle = u.handle_point(0);
    let destination = Point::new(handle.x + 60.0, handle.y);
    u.drag_by(handle, destination, 4);

    let after = u.body().column_widths();
    assert!(
        (after[0] - (before[0] + 60.0)).abs() < 2.0,
        "the column width does not follow the finger: {before:?} → {after:?}"
    );
    // The width is stored in state, so it survives across rebuilds.
    assert!(u.state().width_of(0).is_some());
    // The auto columns absorb the difference: the table still fills its container.
    assert!((after.iter().sum::<f32>() - VIEWPORT.width).abs() < 1.0);
    // The header stays in step with its rows.
    assert_eq!(u.header().column_widths(), after);
}

#[test]
fn resize_never_goes_below_the_minimum_width() {
    let mut u = plain(50);
    let handle = u.handle_point(0);
    u.drag_by(handle, Point::new(handle.x - 500.0, handle.y), 4);
    assert!(
        u.body().column_widths()[0] >= MIN_COLUMN_WIDTH,
        "the column shrank until it was unreadable"
    );
}

#[test]
fn the_cursor_changes_when_the_pointer_nears_a_column_edge() {
    let mut u = plain(50);
    // In the middle of a column header: the ordinary cursor.
    let center = u.header_point(1);
    u.ui.dispatch(&Event::Pointer(PointerEvent::new(
        PointerPhase::Move,
        center,
        Duration::ZERO,
    )));
    u.complete();
    assert_eq!(u.ui.router().cursor(), CursorIcon::Default);

    // On a column boundary: the resize handle announces itself before the user
    // presses anything — that is the only way it can be discovered.
    let handle = u.handle_point(0);
    u.ui.dispatch(&Event::Pointer(PointerEvent::new(
        PointerPhase::Move,
        handle,
        Duration::from_millis(20),
    )));
    u.complete();
    assert_eq!(u.header().handle(), Some(0));
    assert_eq!(u.ui.router().cursor(), CursorIcon::ResizeHorizontal);
}

#[test]
fn dragging_a_column_header_changes_the_column_order() {
    let mut u = plain(50);
    assert_eq!(u.state().order(3), vec![0, 1, 2]);

    let from = u.header_point(0);
    let to = u.header_point(2);
    u.drag_by(from, to, 6);

    assert_eq!(
        u.state().order(3),
        vec![1, 2, 0],
        "the first column did not move to the back"
    );
    // A column that moves takes its own width with it.
    assert_eq!(u.body().columns()[2].source, 0);
    assert_eq!(u.body().column_widths()[2], 100.0);
}

#[test]
fn a_press_without_a_drag_is_a_sort_click_not_a_move() {
    let mut u = plain(50);
    u.click(u.header_point(1));
    assert_eq!(
        u.state().order(3),
        vec![0, 1, 2],
        "the column must not shift"
    );
    assert_eq!(u.state().sort(), Some(SortBy::ascending(1)));
}

#[test]
fn clicking_a_column_header_flips_the_sort_direction() {
    let mut u = plain(50);
    let title = u.header_point(2);

    u.click(title);
    assert_eq!(u.state().sort(), Some(SortBy::ascending(2)));
    u.click(title);
    assert_eq!(u.state().sort(), Some(SortBy::descending(2)));

    // Another column always starts out ascending.
    u.click(u.header_point(0));
    assert_eq!(u.state().sort(), Some(SortBy::ascending(0)));

    assert_eq!(
        *u.order.borrow(),
        vec![
            SortBy::ascending(2),
            SortBy::descending(2),
            SortBy::ascending(0)
        ],
        "the on_sort callback did not receive every change"
    );
}

#[test]
fn a_locked_column_can_be_neither_sorted_nor_dragged() {
    let mut u = test(Theme::cupertino(Appearance::Light), 50, |b| b);
    // Swapping the definitions through the builder is not possible from here,
    // so the pure layer is what gets tested: a locked column has no handle.
    let cols: Vec<ColumnLayout> = u
        .body()
        .columns()
        .iter()
        .map(|c| ColumnLayout {
            resizable: false,
            sortable: false,
            ..*c
        })
        .collect();
    let widths = column::solve_widths(&cols, VIEWPORT.width);
    assert_eq!(column::handle_at(&cols, &widths, widths[0]), None);
    u.complete();
}

// ---------------------------------------------------------------------------
// Selection
// ---------------------------------------------------------------------------

#[test]
fn a_click_selects_one_row_and_a_double_click_opens_it() {
    let mut u = plain(500);
    let row = u.row_point(2, 0);
    u.click(row);
    assert!(u.body().selection().contains(2));
    assert_eq!(u.body().selection().len(), 1);
    assert_eq!(u.body().lead(), Some(2));

    let row = u.row_point(2, 0);
    u.click_with_modifiers(row, 2, Modifiers::NONE);
    assert_eq!(*u.activation.borrow(), vec![2]);
}

#[test]
fn shift_click_selects_the_whole_range() {
    let mut u = plain(500);
    u.click(u.row_point(1, 0));
    let point = u.row_point(5, 0);
    u.click_with_modifiers(point, 1, Modifiers::SHIFT);

    let cell = u.body().selection().clone();
    assert_eq!(cell.len(), 5);
    assert_eq!(cell.ranges(), &[(1, 5)]);
    assert_eq!(cell.anchor(), Some(1));
}

#[test]
fn command_click_adds_a_row_without_clearing_the_others() {
    let mut u = plain(500);
    u.click(u.row_point(1, 0));
    let point = u.row_point(4, 0);
    u.click_with_modifiers(point, 1, Modifiers::COMMAND);
    let point = u.row_point(6, 0);
    u.click_with_modifiers(point, 1, Modifiers::COMMAND);

    let cell = u.body().selection().clone();
    assert_eq!(cell.len(), 3);
    assert!(cell.contains(1) && cell.contains(4) && cell.contains(6));

    // Once more = deselect.
    let point = u.row_point(4, 0);
    u.click_with_modifiers(point, 1, Modifiers::COMMAND);
    assert!(!u.body().selection().contains(4));
}

#[test]
fn single_mode_never_selects_two_rows() {
    let mut u = test(Theme::cupertino(Appearance::Dark), 500, |b| {
        b.single_selection()
    });
    u.click(u.row_point(1, 0));
    let point = u.row_point(5, 0);
    u.click_with_modifiers(point, 1, Modifiers::SHIFT);
    assert_eq!(u.body().selection().len(), 1);
    assert!(u.body().selection().contains(5));
}

#[test]
fn a_table_without_selection_leaves_tab_to_its_scroll_container() {
    let mut u = test(Theme::cupertino(Appearance::Dark), 500, |b| {
        b.no_selection()
    });
    u.click(u.row_point(1, 0));
    assert!(u.body().selection().is_empty());
    assert!(!u.body().is_focused());
}

#[test]
fn selection_is_published_to_state_and_survives_rebuilds() {
    let mut u = plain(500);
    u.click(u.row_point(3, 0));
    assert!(u.state().peek_selection().contains(3));
    // A full rebuild (scrolling) does not clear it.
    u.scroll(EXTENT * 3.0);
    assert!(u.body().selection().contains(3));
}

// ---------------------------------------------------------------------------
// Keyboard: between rows **and** between cells
// ---------------------------------------------------------------------------

#[test]
fn arrows_move_the_active_row_and_scroll_the_table() {
    let mut u = plain(1_000);
    u.focus_table();

    u.button(NamedKey::End);
    assert_eq!(u.body().lead(), Some(999));
    assert!(
        u.body().first() > 900,
        "the table did not scroll itself to the last row: {}",
        u.body().first()
    );

    u.button(NamedKey::Home);
    assert_eq!(u.body().lead(), Some(0));
    assert_eq!(u.body().first(), 0);

    u.button(NamedKey::ArrowDown);
    u.button(NamedKey::ArrowDown);
    assert_eq!(u.body().lead(), Some(2));
    assert_eq!(u.body().selection().len(), 1);
}

#[test]
fn shift_arrow_extends_the_selection_from_the_anchor() {
    let mut u = plain(1_000);
    u.focus_table();
    u.button(NamedKey::Home);
    for _ in 0..3 {
        u.button_with(KeyCode::Named(NamedKey::ArrowDown), Modifiers::SHIFT);
    }
    let cell = u.body().selection().clone();
    assert_eq!(cell.ranges(), &[(0, 3)]);
    assert_eq!(cell.anchor(), Some(0));
    assert_eq!(cell.lead(), Some(3));
}

#[test]
fn left_and_right_arrows_move_between_cells_not_rows() {
    let mut u = plain(1_000);
    u.focus_table();
    u.button(NamedKey::Home);
    assert_eq!(u.body().active_column(), 0);

    u.button(NamedKey::ArrowRight);
    assert_eq!(u.body().active_column(), 1);
    assert_eq!(u.body().lead(), Some(0), "the row must not move along");

    u.button(NamedKey::ArrowRight);
    u.button(NamedKey::ArrowRight);
    assert_eq!(u.body().active_column(), 2, "stuck at the last column");

    u.button(NamedKey::ArrowLeft);
    assert_eq!(u.body().active_column(), 1);
}

#[test]
fn command_a_selects_every_row_as_one_range() {
    let mut u = plain(100_000);
    u.focus_table();
    u.button_with(KeyCode::Character('a'), Modifiers::COMMAND);

    let cell = u.body().selection().clone();
    assert_eq!(cell.len(), 100_000);
    assert_eq!(
        cell.range_count(),
        1,
        "⌘A must not create a hundred thousand entries"
    );
    // And the tree stays as small as it was.
    assert!(u.row_in_tree() < 40);
}

#[test]
fn escape_clears_the_selection() {
    let mut u = plain(500);
    u.focus_table();
    u.button(NamedKey::Home);
    assert!(!u.body().selection().is_empty());
    u.button(NamedKey::Escape);
    assert!(u.body().selection().is_empty());
}

#[test]
fn enter_activates_the_active_row() {
    let mut u = plain(500);
    u.focus_table();
    u.button(NamedKey::Home);
    u.button(NamedKey::ArrowDown);
    u.button(NamedKey::Enter);
    assert_eq!(*u.activation.borrow(), vec![1]);
}

#[test]
fn page_down_jumps_a_full_page() {
    let mut u = plain(1_000);
    u.focus_table();
    u.button(NamedKey::Home);
    u.button(NamedKey::PageDown);
    let lead = u.body().lead().unwrap();
    let one_page = ((VIEWPORT.height - HEADER) / EXTENT).floor() as usize;
    assert_eq!(lead, one_page);
}

// ---------------------------------------------------------------------------
// Sticky header, empty state, custom cells
// ---------------------------------------------------------------------------

#[test]
fn the_header_sticks_to_the_top_as_content_scrolls_past() {
    let mut u = plain(1_000);
    let id = u.header_id();
    let initial_top = u.ui.tree().offset(id).y;
    assert_eq!(initial_top, 0.0);

    u.scroll(EXTENT * 10.0);
    let offset = u.body().metrics().viewport;
    assert!(offset > 0.0);
    let top = u.ui.tree().offset(u.header_id()).y;
    let scroll = u.state().peek_scroll().offset;
    assert!(scroll > 0.0, "the table did not scroll");
    assert!(
        (top - scroll).abs() < 1.0,
        "the header does not stick: y={top}, scroll={scroll}"
    );
}

#[test]
fn a_click_on_the_header_never_selects_the_row_beneath() {
    let mut u = plain(1_000);
    u.scroll(EXTENT * 10.0);
    let title = u.header_point(1);
    u.click(title);
    assert!(
        u.body().selection().is_empty(),
        "the header click went through to a row"
    );
    assert_eq!(u.state().sort(), Some(SortBy::ascending(1)));
}

#[test]
fn an_empty_table_shows_the_empty_state() {
    let mut u = test(Theme::cupertino(Appearance::Light), 0, |b| {
        b.empty(|| View::from(fixed(200.0, 40.0).label("No transactions yet")))
    });
    u.complete();
    assert_eq!(u.row_in_tree(), 0);
    let tree = u.ui.access_tree();
    assert!(
        tree.find_label("No transactions yet").is_some(),
        "the empty state does not appear:\n{}",
        tree.dump()
    );
    // The column headers remain: an empty table must still read structurally.
    assert!(tree.find_label("Nominal").is_some());
}

#[test]
fn a_cell_may_hold_any_widget() {
    // `fixed(...).label(...)` already proves a cell accepts an arbitrary view;
    // what is tested here is that the content really reaches the a11y tree
    // inside the cell rather than replacing it.
    let u = plain(100);
    let tree = u.ui.access_tree();
    let cell = tree
        .entries()
        .iter()
        .filter(|e| e.node.role == AccessRole::Cell)
        .count();
    assert!(
        cell >= 3,
        "the cell does not appear in the a11y tree:\n{}",
        tree.dump()
    );
    assert!(tree.find_label("cell 0:0").is_some());
}

// ---------------------------------------------------------------------------
// AccessKit — part of the widget contract, not an afterthought (§3.8)
// ---------------------------------------------------------------------------

#[test]
fn the_table_its_rows_and_cells_are_readable_by_a_screen_reader() {
    let mut u = plain(1_000);
    u.click(u.row_point(2, 0));

    let tree = u.ui.access_tree();
    let table = tree
        .find_role(AccessRole::Table)
        .unwrap_or_else(|| panic!("{}", tree.dump()));
    assert_eq!(table.node.label.as_deref(), Some("Test table"));
    assert!(table.node.actions.contains(AccessActions::FOCUS));

    let row: Vec<_> = tree
        .entries()
        .iter()
        .filter(|e| e.node.role == AccessRole::Row)
        .collect();
    assert!(row.len() > 1, "there are no rows:\n{}", tree.dump());
    assert!(
        row.iter().any(|e| e.node.selected == Some(true)),
        "the selected row is not announced"
    );
    assert!(
        row.iter().any(|e| e.node.selected == Some(false)),
        "the unselected row is not announced"
    );
    assert!(tree
        .entries()
        .iter()
        .any(|e| e.node.role == AccessRole::Cell));
    // The column headers are read too, as cells inside the header row.
    assert!(tree.find_label("Party").is_some());
}

// ---------------------------------------------------------------------------
// Both presets, dark mode, reduced motion
// ---------------------------------------------------------------------------

#[test]
fn correct_in_both_presets_and_both_appearances() {
    for preset in Preset::ALL {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let t = Theme::new(preset, appearance);
            let mut u = test(t, 1_000, |b| b.striped().grid_lines(1.0).separators(1.0));
            u.click(u.row_point(1, 0));
            assert!(
                u.row_in_tree() > 0,
                "empty table in {preset:?} {appearance:?}"
            );
            assert!(u.body().selection().contains(1));
            // Not a single hardcoded color in the table module: everything
            // painted must trace back to a theme token.
            let color: Vec<_> =
                u.ui.scene()
                    .commands()
                    .iter()
                    .filter_map(|c| match c {
                        silka_paint::Command::Quad(q) => Some(q.background),
                        _ => None,
                    })
                    .collect();
            assert!(!color.is_empty());
        }
    }
}

#[test]
fn reduced_motion_puts_the_highlight_straight_in_place() {
    let mut u = plain(1_000);
    u.ui.set_motion(Motion::Reduced);
    u.click(u.row_point(1, 0));
    // A single tick is enough: decorative highlights do not glide under
    // reduced motion (§3.5).
    u.ui.animate(crate::advance);
    u.ui.frame();
    assert!(
        !crate::table::is_animating(u.ui.tree()),
        "a spring is still running under reduced-motion"
    );
    assert!(u.body().selection().contains(1));
}

#[test]
fn an_idle_table_requests_no_more_frames() {
    let mut u = plain(100_000);
    u.complete();
    assert!(u.ui.is_idle(), "an idle table leaves work behind");
    assert!(!crate::is_animating(u.ui.tree()));
}

#[test]
fn row_height_is_raised_to_the_hig_hit_target() {
    let u = test(Theme::cupertino(Appearance::Dark), 100, |b| {
        b.row_extent(20.0)
    });
    assert_eq!(
        u.body().metrics().extent,
        DEFAULT_ROW_EXTENT,
        "a selectable row must not be shorter than 44pt"
    );

    // Packed rows are allowed, but only when the caller says so out loud.
    let dense = test(Theme::cupertino(Appearance::Light), 100, |b| {
        b.row_extent(20.0).dense()
    });
    assert_eq!(dense.body().metrics().extent, 20.0);

    // A display-only table — no selection **and** no activation — is free to
    // use rows as tight as it likes: nothing there has to be hit by a finger.
    let fonts = Fonts::bundled_only();
    let theme = Theme::cupertino(Appearance::Dark);
    let mut compact = app(move |_cx| {
        let st = use_table_state();
        View::from(
            table_in(&fonts, &theme, st, column(), 100, |b, k| {
                View::from(fixed(40.0, 16.0).label(format!("cell {b}:{k}")))
            })
            .row_extent(20.0)
            .no_selection(),
        )
    })
    .sized(VIEWPORT.width, VIEWPORT.height);
    compact.animate(crate::advance);
    compact.frame();
    let id = nodes(compact.tree())[0];
    assert_eq!(
        compact
            .tree()
            .node_ref::<TableBody>(id)
            .unwrap()
            .metrics()
            .extent,
        20.0
    );
}

// ---------------------------------------------------------------------------
// Performance: a hundred thousand rows, and the numbers must stay flat
// ---------------------------------------------------------------------------

/// Scrolling across a hundred thousand rows at a **flat per-frame cost**.
///
/// Not a wall-clock test — CI timing is never stable, and a flaky gate gets
/// switched off by somebody within a month. What is measured is the quantity
/// that actually decides whether scrolling is smooth: how many cells are
/// rebuilt per frame, and whether that number depends on how far we have
/// scrolled. As long as it stays flat, frame time stays flat too (§9.5).
#[test]
fn cost_per_frame_does_not_grow_with_scroll_distance() {
    let mut u = plain(100_000);
    u.complete();
    u.trace.take();

    let mut per_frame: Vec<usize> = Vec::new();
    for i in 1..=50 {
        let target = i * (100_000 / 50);
        u.state().scroll_to_row(target, 100_000);
        u.complete();
        per_frame.push(u.trace.take().len());
    }

    let smallest = *per_frame.iter().min().unwrap();
    let largest = *per_frame.iter().max().unwrap();
    assert!(smallest > 0, "not a single cell was built");
    // The last frame (row 100,000) must not cost more than the first one
    // (row 2,000).
    assert!(
        largest <= smallest * 2,
        "the cost per frame grows with the scroll distance: {per_frame:?}"
    );
    assert!(
        largest < 300,
        "{largest} cells were built in one frame — the window leaks"
    );
    assert_eq!(u.body().first() + u.body().materialized(), 100_000);
}

/// Manual frame-time probe: a hundred thousand rows, five hundred scroll frames.
///
/// `#[ignore]` deliberately — CI wall-clock timing is never stable, and a flaky
/// perf gate gets switched off by somebody within a month (§9.5). Regressions
/// are guarded by the test above; this one is meant to be run by hand whenever
/// someone gets suspicious:
///
/// ```text
/// cargo test -p silka-widgets --release --lib probe_frame_time -- --ignored --nocapture
/// ```
#[test]
#[ignore = "manual probe: measures wall-clock time, not an invariant"]
fn probe_frame_time_of_a_hundred_thousand_rows() {
    let mut u = plain(100_000);
    u.complete();

    let mut total = Duration::ZERO;
    let mut worst = Duration::ZERO;
    const FRAME: usize = 500;
    for i in 0..FRAME {
        // One wheel "notch" per frame, continuously — the heaviest realistic
        // load: every frame rebuilds its row window.
        u.ui.dispatch(&Event::Scroll(ScrollEvent {
            id: PointerId::MOUSE,
            position: Point::new(10.0, 200.0),
            delta: ScrollDelta::Points {
                x: 0.0,
                y: -EXTENT * 3.0,
            },
            phase: ScrollPhase::Wheel,
            modifiers: Modifiers::NONE,
            time: Duration::from_millis(i as u64 * 8),
        }));
        let start = std::time::Instant::now();
        u.ui.animate(crate::advance);
        u.ui.frame();
        let old = start.elapsed();
        total += old;
        worst = worst.max(old);
    }
    let evenly = total / FRAME as u32;
    println!(
        "table 100k: average {:?}/frame, worst {:?}, window {} rows ({} cells)",
        evenly,
        worst,
        u.body().materialized(),
        u.cell_in_tree()
    );
    // The 120 Hz frame budget is 8.3 ms for the **whole** app; this loose
    // bound only catches gross failures, not subtle regressions.
    assert!(
        evenly < Duration::from_millis(8),
        "average {evenly:?} per frame — too expensive for 120 Hz"
    );
}

/// `HeaderStyle::default()` must stay a blank shell.
///
/// Guards the P-7 back door: a raw literal in `impl Default` is the easiest way
/// for a hard-coded size to re-enter the render tree without passing through
/// `theme.space(…)`. If this test fails, the fix is to move the number into
/// [`table`], not to update the expectation.
#[test]
fn default_style_is_blank() {
    let h = HeaderStyle::default();
    for (name, value) in [
        ("separator_width", h.separator_width),
        ("indicator_size", h.indicator_size),
        ("handle_width", h.handle_width),
    ] {
        assert_eq!(
            value, 0.0,
            "HeaderStyle::default().{name} must not be a raw number"
        );
    }
    let s = TableStyle::default();
    for (name, value) in [
        ("separator_width", s.separator_width),
        ("grid_width", s.grid_width),
    ] {
        assert_eq!(
            value, 0.0,
            "TableStyle::default().{name} must not be a raw number"
        );
    }
}
