//! `list` tests — driven through the same [`AppRuntime`] a real application
//! uses.
//!
//! Not a luxury: `list()` **is** a component, and what most wants proving is
//! precisely its cycle — scroll → `sync` publishes the position → rebuild
//! constructs a new window → layout places it. A test that stops at a single
//! `reconcile` would never see that part, and that part is exactly what makes
//! a hundred thousand rows possible.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use silka_core::access::{AccessActions, AccessRole};
use silka_core::animation::Motion;
use silka_core::app::{app, AppRuntime};
use silka_core::input::{
    Event, KeyCode, KeyEvent, Modifiers, NamedKey, PointerButton, PointerEvent, PointerId,
    PointerPhase, ScrollDelta, ScrollEvent, ScrollPhase,
};
use silka_core::scheduler::Dirty;
use silka_core::tree::{NodeId, RenderTree};
use silka_core::view::{fixed, View};
use silka_paint::{Command, Point, Rect, Size};
use silka_theme::{Appearance, Preset, Theme};

use super::*;
use crate::scroll_view::ScrollView;

const VIEWPORT: Size = Size::new(400.0, 440.0);
const EXTENT: f32 = 44.0;

/// How many rows `item` built, and which indices.
#[derive(Default)]
struct Trace {
    built: RefCell<Vec<usize>>,
}

impl Trace {
    fn note_down(&self, i: usize) {
        self.built.borrow_mut().push(i);
    }

    fn take(&self) -> Vec<usize> {
        std::mem::take(&mut self.built.borrow_mut())
    }
}

/// A test handle onto a list: the app, its state, and its build trace.
struct Test {
    ui: AppRuntime,
    state: Rc<Cell<Option<ListState>>>,
    trace: Rc<Trace>,
    activation: Rc<RefCell<Vec<usize>>>,
    /// A **monotonically advancing** test clock: two clicks close together on
    /// this clock really do count as a double tap, and two far apart do not.
    /// Resetting the time to zero each round is the easiest way to turn a
    /// single-tap test quietly into a double-tap test.
    clock: Duration,
}

impl Test {
    fn state(&self) -> ListState {
        self.state
            .get()
            .expect("the state is published after the first frame")
    }

    /// One full frame, exactly like `run_app`: animation first, then the cycle.
    fn frame(&mut self) {
        self.ui.animate(crate::advance);
        self.ui.frame();
    }

    /// Finish every animation instantly, then run frames until idle.
    ///
    /// Wheel scrolling is driven by a spring (`scroll_view`), so without this
    /// every test would have to count frames — and the spring is not what is
    /// under test.
    fn complete(&mut self) {
        for _ in 0..8 {
            self.ui.animate(|tree, _| {
                crate::settle(tree);
                Dirty::LAYOUT | Dirty::PAINT
            });
            self.frame();
            // Two conditions, not one: an empty scheduler does not yet mean no
            // spring is waiting for the next frame — and it is precisely that
            // spring being carried to its end here.
            if self.ui.is_idle() && !crate::is_animating(self.ui.tree()) {
                break;
            }
        }
    }

    fn body(&self) -> NodeId {
        nodes(self.ui.tree())[0]
    }

    fn list(&self) -> &ListBody {
        self.ui
            .tree()
            .node_ref::<ListBody>(self.body())
            .expect("ListBody is in the tree")
    }

    fn scroll(&self) -> &ScrollView {
        let sv = crate::scroll_view::enclosing(self.ui.tree(), self.body())
            .expect("a list always lives inside a scroll_view");
        self.ui.tree().node_ref::<ScrollView>(sv).unwrap()
    }

    /// How many rows actually became nodes in the tree.
    fn row_in_tree(&self) -> usize {
        fn count_up(tree: &RenderTree, id: NodeId) -> usize {
            let own = usize::from(tree.node_ref::<ListRowBox>(id).is_some());
            own + tree
                .children(id)
                .iter()
                .map(|c| count_up(tree, *c))
                .sum::<usize>()
        }
        count_up(self.ui.tree(), self.ui.tree().root())
    }

    fn scroll_by(&mut self, points: f32) {
        self.ui.dispatch(&Event::Scroll(ScrollEvent {
            id: PointerId::MOUSE,
            position: Point::new(10.0, 10.0),
            delta: ScrollDelta::Points { x: 0.0, y: -points },
            phase: ScrollPhase::Wheel,
            modifiers: Modifiers::NONE,
            time: Duration::ZERO,
        }));
        self.complete();
    }

    fn button(&mut self, key: NamedKey) {
        self.ui.dispatch(&Event::Key(KeyEvent::pressed(
            KeyCode::Named(key),
            Duration::ZERO,
        )));
        self.complete();
    }

    fn click(&mut self, point: Point, times: u32) {
        // A long gap from the previous interaction so this burst stands on its
        // own, then consecutive taps close enough together to count.
        self.clock += Duration::from_secs(2);
        for _ in 0..times {
            self.ui.dispatch(&Event::Pointer(PointerEvent::new(
                PointerPhase::Move,
                point,
                self.clock,
            )));
            self.ui.dispatch(&Event::Pointer(
                PointerEvent::new(PointerPhase::Down, point, self.clock)
                    .button(PointerButton::Primary),
            ));
            self.clock += Duration::from_millis(10);
            self.ui.dispatch(&Event::Pointer(
                PointerEvent::new(PointerPhase::Up, point, self.clock)
                    .button(PointerButton::Primary),
            ));
            self.clock += Duration::from_millis(60);
        }
        self.complete();
    }
}

/// Build a test list; `decorate` attaches its extra traits.
fn test(
    theme: Theme,
    count: usize,
    decorate: impl Fn(ListBuilder) -> ListBuilder + 'static,
) -> Test {
    let state = Rc::new(Cell::new(None::<ListState>));
    let trace = Rc::new(Trace::default());
    let activation = Rc::new(RefCell::new(Vec::new()));

    let (s, j, a) = (state.clone(), trace.clone(), activation.clone());
    let mut ui = app(move |_cx| {
        let st = use_list_state();
        s.set(Some(st));
        let for_row = j.clone();
        let for_action = a.clone();
        let b = list_in(&theme, st, count, move |i| {
            for_row.note_down(i);
            // A plain row: what is under test is the list, not its content.
            View::from(fixed(320.0, EXTENT).label(format!("row {i}")))
        })
        .item_extent(EXTENT)
        .label("Test list")
        .on_activate(move |i| for_action.borrow_mut().push(i));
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
        clock: Duration::ZERO,
    };
    // The first frame uses the guessed viewport height; the next two shrink it
    // down to the real size (see `VIEWPORT_HINT`).
    test.complete();
    test
}

fn plain(count: usize) -> Test {
    test(Theme::cupertino(Appearance::Dark), count, |b| b)
}

// ---------------------------------------------------------------------------
// Virtualization — this component's central promise
// ---------------------------------------------------------------------------

#[test]
fn only_visible_rows_are_ever_built() {
    let mut u = plain(100_000);
    u.trace.take();
    u.scroll_by(0.0);

    let visible = (VIEWPORT.height / EXTENT).ceil() as usize;
    let limit = visible + 2 * DEFAULT_OVERSCAN + 2;
    assert!(
        u.row_in_tree() <= limit,
        "a hundred thousand rows became {} nodes — virtualisation is leaking",
        u.row_in_tree()
    );
    assert!(
        u.row_in_tree() >= visible,
        "the window does not cover the screen"
    );

    // The window size does **not** grow with the data: a ten-row list and a
    // hundred-thousand-row list build the same number of nodes.
    let small = plain(60);
    assert_eq!(small.row_in_tree(), u.row_in_tree());
}

#[test]
fn reported_height_covers_all_the_data_not_just_the_window() {
    let u = plain(100_000);
    let height = u.ui.tree().size(u.body()).height;
    assert_eq!(height, 100_000.0 * EXTENT);
    assert_eq!(u.scroll().content(), height);
    assert_eq!(u.scroll().max_scroll(), height - VIEWPORT.height);
}

#[test]
fn scrolling_shifts_the_window_without_adding_nodes() {
    let mut u = plain(100_000);
    let before = u.row_in_tree();
    assert_eq!(u.list().first(), 0);

    u.trace.take();
    u.scroll_by(EXTENT * 500.0);

    assert_eq!(u.list().first(), 500 - DEFAULT_OVERSCAN);
    // In the middle of the data the overscan above gets built too — what must
    // hold is the **order of magnitude**, not the exact number: the window
    // must not grow with the data.
    assert_eq!(
        u.row_in_tree(),
        before + DEFAULT_OVERSCAN,
        "the window grew beyond the promised overscan"
    );
    let built = u.trace.take();
    assert!(
        built.iter().all(|i| *i >= 490),
        "old rows were rebuilt too: {built:?}"
    );
    assert!(
        built.len() < 200,
        "jumping 500 rows built {} rows",
        built.len()
    );

    // The visible rows really did move on screen.
    let top = u.list().row_rect(500).min_y() - u.scroll().offset();
    assert!(top.abs() < 1.0, "row 500 should be at the top edge: {top}");
}

#[test]
fn window_shrinks_to_the_actual_window_height() {
    let u = plain(1_000);
    // The initial guess is far taller than the real viewport; once `sync`
    // publishes the height from layout, the window has to shrink.
    let with_guess = (VIEWPORT_HINT / EXTENT).ceil() as usize;
    assert!(
        u.row_in_tree() < with_guess,
        "the window still uses the initial guess"
    );
    assert_eq!(u.state().peek_scroll().viewport, VIEWPORT.height);
}

#[test]
fn idle_list_leaves_no_work_behind() {
    let mut u = plain(5_000);
    u.frame();
    assert!(
        u.ui.is_idle(),
        "an idle list still schedules frames — the GPU would never sleep"
    );
}

// ---------------------------------------------------------------------------
// Hit target, selection, keyboard
// ---------------------------------------------------------------------------

#[test]
fn row_hit_target_is_at_least_44pt_even_when_asked_to_be_denser() {
    let t = Theme::cupertino(Appearance::Light);
    let rt = silka_core::signals::Runtime::new();
    let st = ListState::new(&rt);
    let row = |_: usize| View::from(fixed(320.0, 20.0));

    // A selectable list: the row height is raised to the HIG hit target.
    let picked = list_in(&t, st, 50, row).item_extent(20.0);
    assert_eq!(picked.extent_final(), crate::MIN_HIT_TARGET);

    // Activatable even though not selectable: still a control.
    let activated = list_in(&t, st, 50, row)
        .item_extent(20.0)
        .selectable(false)
        .on_activate(|_| {});
    assert_eq!(activated.extent_final(), crate::MIN_HIT_TARGET);

    // A display-only list may pack as tightly as it likes.
    let compact = list_in(&t, st, 50, row).item_extent(20.0).selectable(false);
    assert_eq!(compact.extent_final(), 20.0);

    // A selectable list packs too, but only when it says so out loud.
    let dense = list_in(&t, st, 50, row).item_extent(20.0).dense();
    assert_eq!(dense.extent_final(), 20.0);

    // And what the node actually uses is the same number.
    let u = test(t, 50, |b| b.item_extent(20.0));
    assert_eq!(u.list().metrics().extent, crate::MIN_HIT_TARGET);
}

#[test]
fn click_selects_a_row_and_double_tap_activates_it() {
    let mut u = plain(200);
    let center = Point::new(100.0, EXTENT * 3.0 + EXTENT / 2.0);
    u.click(center, 1);
    assert_eq!(u.list().selected(), Some(3));
    assert_eq!(
        u.state().selected(),
        Some(3),
        "the selection is published to the state"
    );
    assert!(
        u.activation.borrow().is_empty(),
        "a single tap only selects"
    );

    u.click(center, 2);
    assert_eq!(*u.activation.borrow(), vec![3]);
}

#[test]
fn arrows_move_the_selection_and_scroll_it_into_view() {
    let mut u = plain(1_000);
    // Tab lands focus on the list; with nothing selected it picks the first
    // visible row so the focus ring has somewhere to go.
    u.button(NamedKey::Tab);
    assert!(u.list().is_focused());
    assert_eq!(u.list().selected(), Some(0));

    for _ in 0..12 {
        u.button(NamedKey::ArrowDown);
    }
    assert_eq!(u.list().selected(), Some(12));
    // Row 12 does not fit on screen at scroll zero: the list must have
    // scrolled itself.
    assert!(
        u.scroll().offset() > 0.0,
        "the selected row was left off screen"
    );
    let top = u.list().row_rect(12).min_y() - u.scroll().offset();
    assert!(
        top >= -0.5 && top + EXTENT <= VIEWPORT.height + 0.5,
        "the selected row is not fully visible: {top}"
    );

    u.button(NamedKey::End);
    assert_eq!(u.list().selected(), Some(999));
    assert_eq!(u.scroll().offset(), u.scroll().max_scroll());

    u.button(NamedKey::Home);
    assert_eq!(u.list().selected(), Some(0));
    assert_eq!(u.scroll().offset(), 0.0);

    u.button(NamedKey::PageDown);
    let one_page = (VIEWPORT.height / EXTENT).floor() as usize;
    assert_eq!(u.list().selected(), Some(one_page));
}

#[test]
fn enter_activates_the_selected_row_without_a_mouse() {
    let mut u = plain(100);
    u.button(NamedKey::Tab);
    u.button(NamedKey::ArrowDown);
    u.button(NamedKey::Enter);
    assert_eq!(*u.activation.borrow(), vec![1]);
}

#[test]
fn list_without_selection_leaves_arrows_to_its_scroll_container() {
    let mut u = test(Theme::cupertino(Appearance::Dark), 500, |b| {
        b.selectable(false)
    });
    u.button(NamedKey::Tab);
    u.button(NamedKey::ArrowDown);
    assert_eq!(u.list().selected(), None, "this list has no selection");
    assert!(
        u.scroll().offset() > 0.0,
        "arrows must bubble up and scroll"
    );
}

#[test]
fn scroll_to_item_from_the_app_scrolls_the_list() {
    let mut u = plain(2_000);
    u.state().scroll_to_item(300, 2_000);
    u.complete();
    assert!((u.scroll().offset() - 300.0 * EXTENT).abs() < 1.0);
    assert!(u.list().first() >= 300 - DEFAULT_OVERSCAN);
}

/// The whole point of `jump_to`: it reaches its target in the very next
/// frame, with no spring in flight — unlike `scroll_to`, which needs
/// `complete()` (several settling frames) to get there at all.
#[test]
fn jump_to_animates_nothing() {
    let mut u = plain(2_000);
    let before = u.scroll().offset();
    u.state().jump_to(before + 500.0 * EXTENT);
    // One frame — not `complete()` — is deliberately all this test gives it.
    u.frame();
    assert!(
        (u.scroll().offset() - (before + 500.0 * EXTENT)).abs() < 1.0,
        "jump_to did not land on its target in a single frame: {}",
        u.scroll().offset()
    );
    assert!(
        !crate::is_animating(u.ui.tree()),
        "jump_to left something animating — it should have snapped, not sprung"
    );
}

/// `scroll_to`, by contrast, is still under way after one frame — the
/// contrast that justifies `jump_to` existing as a second, separate channel
/// rather than a flag on this one.
#[test]
fn scroll_to_is_still_animating_after_one_frame() {
    let mut u = plain(2_000);
    let before = u.scroll().offset();
    let destination = before + 500.0 * EXTENT;
    u.state().scroll_to(destination);
    u.frame();
    assert!(
        (u.scroll().offset() - destination).abs() > 1.0,
        "scroll_to reached its target in a single frame — the spring is not \
         being exercised, which is exactly what jump_to is for"
    );
}

// ---------------------------------------------------------------------------
// Accessibility
// ---------------------------------------------------------------------------

#[test]
fn a11y_tree_names_the_list_its_rows_and_the_selected_row() {
    let mut u = plain(500);
    u.click(Point::new(100.0, EXTENT * 2.0 + 10.0), 1);

    let a11y = u.ui.access_tree();
    let list = a11y
        .find_role(AccessRole::List)
        .unwrap_or_else(|| panic!("{}", a11y.dump()));
    assert_eq!(list.node.label.as_deref(), Some("Test list"));
    assert!(list.node.actions.contains(AccessActions::FOCUS));

    let row: Vec<_> = a11y
        .entries()
        .iter()
        .filter(|e| e.node.role == AccessRole::ListItem)
        .collect();
    assert!(!row.is_empty(), "there are no rows in the a11y tree");
    assert!(
        row.iter()
            .all(|e| e.node.actions.contains(AccessActions::CLICK)),
        "a row that can be activated must announce it"
    );
    let selected: Vec<_> = row
        .iter()
        .filter(|e| e.node.selected == Some(true))
        .collect();
    assert_eq!(
        selected.len(),
        1,
        "exactly one selected row:\n{}",
        a11y.dump()
    );

    // The scroll container itself still announces its scroll action to screen
    // readers.
    let scroll = a11y
        .find_role(AccessRole::ScrollView)
        .unwrap_or_else(|| panic!("{}", a11y.dump()));
    assert!(scroll.node.actions.contains(AccessActions::SCROLL));
}

#[test]
fn offscreen_rows_are_not_announced_to_screen_readers() {
    let u = plain(100_000);
    let a11y = u.ui.access_tree();
    let row = a11y
        .entries()
        .iter()
        .filter(|e| e.node.role == AccessRole::ListItem)
        .count();
    assert!(
        row < 40,
        "the a11y tree swelled to {row} nodes too — virtualisation is leaking into §3.8"
    );
}

// ---------------------------------------------------------------------------
// Tokens, both presets, dark mode
// ---------------------------------------------------------------------------

#[test]
fn all_colors_come_from_tokens_in_both_presets_and_both_appearances() {
    for preset in Preset::ALL {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let t = Theme::new(preset, appearance);
            let mut u = test(t, 300, move |b| {
                b.separators(2.0).background(t.color.surface)
            });
            u.click(Point::new(100.0, EXTENT + 10.0), 1);

            let color: Vec<_> =
                u.ui.scene()
                    .commands()
                    .iter()
                    .filter_map(|c| match c {
                        Command::Quad(q) if q.background.a > 0.0 => Some(q.background),
                        _ => None,
                    })
                    .collect();
            assert!(!color.is_empty(), "the list drew nothing");
            for w in color {
                let is_valid = [
                    t.color.surface,
                    t.color.selection,
                    t.color.surface_pressed,
                    t.color.surface_hover,
                    t.color.separator,
                ]
                .iter()
                .any(|token| {
                    // Highlights fade through alpha; what must match is the
                    // color, not the opacity.
                    token.r == w.r && token.g == w.g && token.b == w.b
                });
                assert!(
                    is_valid || w.a < 1.0,
                    "a color strayed from the tokens: {w:?} ({preset:?} {appearance:?})"
                );
            }
        }
    }
}

#[test]
fn selection_highlight_uses_a_different_color_when_the_list_is_unfocused() {
    let t = Theme::cupertino(Appearance::Dark);

    // Selected with the mouse: the list holds focus, the highlight uses
    // `selection`.
    let mut focused = test(t, 100, |b| b);
    focused.click(Point::new(100.0, EXTENT + 10.0), 1);
    assert!(focused.list().is_focused());
    assert!(
        highlighted(&focused, t.color.selection),
        "the selected row must use the `selection` token"
    );

    // Selected from the app without touching focus: the selection stays
    // visible, only dimmed — that is the macOS habit, and the only way a user
    // can tell where they were.
    let mut idle = test(t, 100, |b| b);
    idle.state().select(Some(1));
    idle.complete();
    assert!(!idle.list().is_focused());
    assert_eq!(idle.list().selected(), Some(1));
    assert!(highlighted(&idle, t.color.surface_pressed));
    assert!(!highlighted(&idle, t.color.selection));
}

fn highlighted(u: &Test, color: silka_paint::Color) -> bool {
    u.ui.scene().commands().iter().any(|c| match c {
        Command::Quad(q) => {
            q.background.r == color.r
                && q.background.g == color.g
                && q.background.b == color.b
                && q.background.a > 0.0
        }
        _ => false,
    })
}

// ---------------------------------------------------------------------------
// Spring & reduced motion
// ---------------------------------------------------------------------------

#[test]
fn highlight_glides_between_rows_on_a_spring() {
    let mut u = plain(100);
    u.button(NamedKey::Tab);
    u.click(Point::new(100.0, EXTENT / 2.0), 1);
    assert_eq!(u.list().selected(), Some(0));

    // A long jump: the highlight must not land on its target immediately.
    u.ui.dispatch(&Event::Key(KeyEvent::pressed(
        KeyCode::Named(NamedKey::ArrowDown),
        Duration::ZERO,
    )));
    for _ in 0..4 {
        u.ui.dispatch(&Event::Key(KeyEvent::pressed(
            KeyCode::Named(NamedKey::ArrowDown),
            Duration::ZERO,
        )));
    }
    // One animation frame with a small dt: the highlight has moved but has not
    // arrived — that is what separates a spring from a jump.
    u.ui.animate(|tree, _| {
        crate::advance(
            tree,
            &silka_core::animation::Tick::manual(Duration::from_millis(4), Motion::Full),
        )
    });
    u.ui.frame();
    let node = u.list();
    assert!(node.is_animating(), "the highlight is not animated at all");

    u.complete();
    assert!(!u.list().is_animating(), "the spring must settle");
}

#[test]
fn reduced_motion_places_the_highlight_immediately() {
    let mut u = plain(100);
    u.button(NamedKey::Tab);
    u.ui.dispatch(&Event::Key(KeyEvent::pressed(
        KeyCode::Named(NamedKey::ArrowDown),
        Duration::ZERO,
    )));
    // A single tick with the "reduce motion" preference: the highlight lands
    // in place at once and no follow-up frame is requested.
    let dirty = u.ui.animate(|tree, _| {
        crate::advance(
            tree,
            &silka_core::animation::Tick::manual(Duration::from_millis(8), Motion::Reduced),
        )
    });
    u.ui.frame();
    assert!(!u.list().is_animating());
    assert!(
        !dirty.contains(Dirty::ANIMATION),
        "reduced motion still requests animation frames"
    );
}

// ---------------------------------------------------------------------------
// Sticky header & empty state
// ---------------------------------------------------------------------------

#[test]
fn sticky_header_stays_at_the_top_edge_while_scrolling() {
    let mut u = test(Theme::cupertino(Appearance::Dark), 500, |b| {
        b.sticky_header(32.0, || {
            View::from(fixed(320.0, 32.0).label("Column title"))
        })
    });
    let header = header_rect(&u);
    assert_eq!(header.min_y(), 0.0, "the header starts at the top edge");
    assert_eq!(header.size.height, 32.0);
    // The first row starts **below** the header.
    assert_eq!(u.list().row_rect(0).min_y(), 32.0);

    u.scroll_by(EXTENT * 20.0);
    let header = header_rect(&u);
    assert!(
        header.min_y().abs() < 0.5,
        "the header came off the top edge: {header:?}"
    );

    // A non-sticky header scrolls away with the content.
    let mut ordinary = test(Theme::cupertino(Appearance::Dark), 500, |b| {
        b.header(32.0, || {
            View::from(fixed(320.0, 32.0).label("Column title"))
        })
    });
    ordinary.scroll_by(EXTENT * 20.0);
    assert!(
        header_rect(&ordinary).min_y() < -100.0,
        "an ordinary header should have scrolled out"
    );
}

/// The header's rect in viewport coordinates (not content coordinates).
fn header_rect(u: &Test) -> Rect {
    let tree = u.ui.tree();
    let body = u.body();
    let child = tree.children(body);
    let header = *child.last().expect("the header is the last child");
    let origin =
        tree.global_offset(crate::scroll_view::enclosing(tree, body).expect("scroll container"));
    let pos = tree.global_offset(header);
    Rect::from_origin_size(
        Point::new(pos.x - origin.x, pos.y - origin.y),
        tree.size(header),
    )
}

#[test]
fn empty_list_shows_the_empty_state_and_cannot_be_scrolled() {
    let u = test(Theme::cupertino(Appearance::Light), 0, |b| {
        b.empty(|| View::from(fixed(200.0, 40.0).label("Nothing here yet")))
    });
    assert_eq!(u.row_in_tree(), 0);
    assert_eq!(u.scroll().max_scroll(), 0.0);

    let a11y = u.ui.access_tree();
    assert!(
        a11y.find_label("Nothing here yet").is_some(),
        "the empty state must be announced too:\n{}",
        a11y.dump()
    );
    assert!(
        a11y.entries()
            .iter()
            .all(|e| e.node.role != AccessRole::ListItem),
        "the empty state is not a list row"
    );
}

#[test]
fn shrinking_data_does_not_leave_the_scroll_in_empty_space() {
    // 5,000 rows scrolled far down, then the data shrinks to three.
    let state = Rc::new(Cell::new(None::<ListState>));
    let length = Rc::new(Cell::new(None::<silka_core::signals::Signal<usize>>));
    let (s, p) = (state.clone(), length.clone());
    let t = Theme::cupertino(Appearance::Dark);
    let ui = app(move |_cx| {
        let n = silka_core::signals::use_signal(|| 5_000usize);
        p.set(Some(n));
        let st = use_list_state();
        s.set(Some(st));
        View::from(
            list_in(&t, st, n.get(), move |i| {
                View::from(fixed(320.0, EXTENT).label(format!("row {i}")))
            })
            .item_extent(EXTENT),
        )
    })
    .sized(VIEWPORT.width, VIEWPORT.height);

    let mut u = Test {
        ui,
        state,
        trace: Rc::new(Trace::default()),
        activation: Rc::new(RefCell::new(Vec::new())),
        clock: Duration::ZERO,
    };
    u.complete();
    u.state().scroll_to_item(4_000, 5_000);
    u.complete();
    assert!(u.scroll().offset() > 0.0);

    length.get().expect("length signal").set(3);
    u.complete();

    assert_eq!(u.row_in_tree(), 3);
    assert_eq!(
        u.scroll().max_scroll(),
        0.0,
        "content of three rows cannot be scrolled"
    );
    assert_eq!(
        u.scroll().offset(),
        0.0,
        "the old scroll offset left the list in empty space"
    );
}

// -- RTL (§9.8, `AUDIT.md` P-6) ---------------------------------------------

#[test]
fn scrollbar_strip_changes_sides_in_an_rtl_document() {
    // The scroll container draws the vertical bar on the leading edge — right
    // in LTR, left in RTL — and the list has to refuse clicks on *that* strip,
    // not on a hard-coded right edge. A list that kept the dead zone on the
    // right in an RTL document would be wrong twice over: the thumb would be
    // unclickable, and a 44pt-wide column of real rows would be dead.
    let mut u = plain(200);
    let inset = u.list().bar_inset;
    assert!(inset > 0.0, "the test needs a visible scrollbar");
    assert!(!u.list().direction().is_rtl());

    let y = EXTENT * 3.0 + EXTENT / 2.0;
    let near_left = Point::new(inset / 2.0, y);
    let near_right = Point::new(VIEWPORT.width - inset / 2.0, y);

    // LTR: the left strip is content, the right strip belongs to the bar.
    u.click(near_left, 1);
    assert_eq!(u.list().selected(), Some(3), "the left edge is a real row");
    u.click(near_right, 1);
    assert_eq!(
        u.list().selected(),
        Some(3),
        "the right edge is the scrollbar and must not select"
    );

    // RTL: exactly the other way round, with nothing else in the list changed.
    let mut r = plain(200);
    assert!(r.ui.set_direction(silka_core::tree::TextDirection::Rtl));
    r.complete();
    assert!(r.list().direction().is_rtl());

    r.click(near_right, 1);
    assert_eq!(
        r.list().selected(),
        Some(3),
        "mirrored, the right edge is a real row"
    );
    r.click(near_left, 1);
    assert_eq!(
        r.list().selected(),
        Some(3),
        "…and the left edge is where the scrollbar now floats"
    );
}
