//! `tree` tests — driven through the same [`AppRuntime`] a real application
//! uses.
//!
//! The reasoning matches the `list` and `table` tests: `tree()` **is** a
//! component, and what most needs proving is its cycle — open a node → the
//! flattening changes → the window is rebuilt → the height spring moves the
//! rows below. A test that stops at a single `reconcile` never sees that part,
//! and that part is the whole component.
//!
//! The pure arithmetic lives in its own modules and is tested there:
//! flattening and type-to-jump in [`super::model`], the animated gap in
//! [`super::geometry`]. What is tested here is **behaviour inside the tree**.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use silka_core::access::{AccessActions, AccessRole};
use silka_core::animation::Motion;
use silka_core::app::{app, AppRuntime};
use silka_core::input::{
    Event, KeyCode, KeyEvent, Modifiers, NamedKey, PointerButton, PointerEvent, PointerId,
    PointerPhase, ScrollDelta, ScrollEvent, ScrollPhase,
};
use silka_core::scheduler::Dirty;
use silka_core::tree::{NodeId, RenderNode, RenderTree};
use silka_core::view::{fixed, View};
use silka_paint::{Point, Rect, Size};
use silka_theme::{Appearance, Preset, Theme};

use super::*;

const VIEWPORT: Size = Size::new(600.0, 440.0);
const EXTENT: f32 = 44.0;
/// One test frame — long enough that a 0.5 s spring settles in a bounded
/// number of iterations, short enough that the motion still has middle values.
const FRAME: Duration = Duration::from_millis(12);

// ---------------------------------------------------------------------------
// Test data
// ---------------------------------------------------------------------------

/// Key layout for the small tree: root `r`, child `10 + r*10 + c`,
/// grandchild `1000 + …`. Small enough to reason about by hand.
fn small(child: usize, grandchild: usize) -> impl Fn(Option<TreeKey>) -> Vec<TreeNode> + Clone {
    move |parent: Option<TreeKey>| match parent {
        None => vec![
            TreeNode::branch(0, "Apple"),
            TreeNode::branch(1, "Duck"),
            TreeNode::leaf(2, "Cherry"),
        ],
        Some(k) if k < 10 => (0..child)
            .map(|i| {
                let key = 10 + k * 10 + i as TreeKey;
                if grandchild == 0 {
                    TreeNode::leaf(key, format!("child {k}.{i}"))
                } else {
                    TreeNode::branch(key, format!("child {k}.{i}"))
                }
            })
            .collect(),
        Some(k) if k < 1000 => (0..grandchild)
            .map(|i| TreeNode::leaf(1000 + k * 100 + i as TreeKey, format!("grandchild {k}.{i}")))
            .collect(),
        _ => Vec::new(),
    }
}

/// 50 roots × 20 branches × 50 leaves = **50,000 leaves** (51,050 nodes).
///
/// The labels are shared `Rc<str>`s: the point of the test is the render tree,
/// not how fast a test can allocate fifty thousand strings.
fn giant() -> impl Fn(Option<TreeKey>) -> Vec<TreeNode> + Clone {
    let root: Rc<str> = Rc::from("root");
    let branch: Rc<str> = Rc::from("branch");
    let leaf: Rc<str> = Rc::from("leaf");
    move |parent: Option<TreeKey>| match parent {
        None => (0..50).map(|i| TreeNode::branch(i, root.clone())).collect(),
        Some(k) if k < 50 => (0..20)
            .map(|i| TreeNode::branch(50 + k * 20 + i, branch.clone()))
            .collect(),
        Some(k) if k < 1_050 => (0..50)
            .map(|i| TreeNode::leaf(2_000 + k * 50 + i, leaf.clone()))
            .collect(),
        _ => Vec::new(),
    }
}

/// Every branch key of [`giant`] — what "expand all" opens.
fn all_branches() -> Vec<TreeKey> {
    (0..50).chain(50..1_050).collect()
}

// ---------------------------------------------------------------------------
// Harness
// ---------------------------------------------------------------------------

struct Test {
    ui: AppRuntime,
    state: Rc<Cell<Option<TreeState>>>,
    built: Rc<RefCell<Vec<usize>>>,
    opened: Rc<RefCell<Vec<TreeKey>>>,
    closed: Rc<RefCell<Vec<TreeKey>>>,
    activated: Rc<RefCell<Vec<TreeKey>>>,
    clock: Duration,
    /// The animation clock. **Never** `Instant::now()` per frame: a test loop
    /// runs in microseconds, and a spring driven by real time would barely
    /// have moved by the last assertion (§9.5 — tests must be deterministic).
    time: Instant,
}

impl Test {
    fn state(&self) -> TreeState {
        self.state
            .get()
            .expect("the state is published after the first frame")
    }

    fn frame(&mut self) {
        self.time += FRAME;
        self.ui.animate_at(self.time, crate::advance);
        self.ui.frame();
    }

    /// Settle every animation at once, then run frames until idle.
    fn complete(&mut self) {
        for _ in 0..12 {
            self.time += FRAME;
            self.ui.animate_at(self.time, |tree, _| {
                crate::settle(tree);
                Dirty::LAYOUT | Dirty::PAINT
            });
            self.frame();
            if self.ui.is_idle() && !crate::is_animating(self.ui.tree()) {
                break;
            }
        }
    }

    /// Run frames **without** settling — the only way to watch a spring.
    fn frames_until_idle(&mut self, limit: usize) -> usize {
        for i in 0..limit {
            if self.ui.is_idle() && !crate::is_animating(self.ui.tree()) {
                return i;
            }
            self.frame();
        }
        limit
    }

    fn body_id(&self) -> NodeId {
        nodes(self.ui.tree())[0]
    }

    fn body(&self) -> &TreeBody {
        self.ui
            .tree()
            .node_ref::<TreeBody>(self.body_id())
            .expect("TreeBody is in the tree")
    }

    /// How many rows actually became nodes.
    fn row_in_tree(&self) -> usize {
        count_up::<TreeRowBox>(self.ui.tree(), self.ui.tree().root())
    }

    fn built_rows(&self) -> Vec<usize> {
        std::mem::take(&mut self.built.borrow_mut())
    }

    /// The node's own height, i.e. what the scroll container is told.
    fn content_height(&self) -> f32 {
        self.ui.tree().size(self.body_id()).height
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

    fn letter(&mut self, c: char) {
        self.clock += Duration::from_millis(120);
        self.ui.dispatch(&Event::Key(
            KeyEvent::pressed(KeyCode::Character(c), self.clock).modifiers(Modifiers::NONE),
        ));
        self.complete();
    }

    fn button_with(&mut self, code: KeyCode, modifiers: Modifiers) {
        self.ui.dispatch(&Event::Key(
            KeyEvent::pressed(code, Duration::ZERO).modifiers(modifiers),
        ));
        self.complete();
    }

    /// A point inside row `i`, `x` points from the tree's leading edge.
    fn row_point(&self, i: usize, x: f32) -> Point {
        let top = self.body().metrics().row_top(i);
        let origin = self.ui.tree().global_offset(self.body_id());
        Point::new(origin.x + x, origin.y + top + EXTENT / 2.0)
    }

    /// The centre of row `i`'s chevron.
    fn chevron_point(&self, i: usize) -> Point {
        let body = self.body();
        let depth = body.flat().get(i).map_or(0, |r| r.depth);
        let s = body.style;
        self.row_point(
            i,
            s.padding + depth as f32 * s.indent + s.chevron_size / 2.0,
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

    /// A click that **does not** settle the animations afterwards — the only
    /// way to watch a disclosure actually happen.
    fn raw_click(&mut self, point: Point) {
        self.clock += Duration::from_secs(2);
        self.ui.dispatch(&Event::Pointer(PointerEvent::new(
            PointerPhase::Move,
            point,
            self.clock,
        )));
        self.ui.dispatch(&Event::Pointer(
            PointerEvent::new(PointerPhase::Down, point, self.clock).button(PointerButton::Primary),
        ));
        self.clock += Duration::from_millis(10);
        self.ui.dispatch(&Event::Pointer(
            PointerEvent::new(PointerPhase::Up, point, self.clock).button(PointerButton::Primary),
        ));
        self.clock += Duration::from_millis(60);
        self.frame();
    }

    /// Press Tab until the tree holds focus.
    fn focus_tree(&mut self) {
        for _ in 0..8 {
            if self.body().is_focused() {
                return;
            }
            self.button(NamedKey::Tab);
        }
        assert!(
            self.body().is_focused(),
            "the tree cannot be reached with Tab"
        );
    }

    /// The a11y node of row `i` (its `TreeItem`), by label.
    fn a11y_treeitem(&self, label: &str) -> silka_core::access::AccessNode {
        let tree = self.ui.access_tree();
        tree.entries()
            .iter()
            .find(|e| e.node.role == AccessRole::TreeItem && e.node.label.as_deref() == Some(label))
            .unwrap_or_else(|| panic!("there is no treeitem {label:?}:\n{}", tree.dump()))
            .node
            .clone()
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

/// Build a test tree; `decorate` applies any extra traits on top.
fn test<S>(theme: Theme, source: S, decorate: impl Fn(TreeBuilder) -> TreeBuilder + 'static) -> Test
where
    S: Fn(Option<TreeKey>) -> Vec<TreeNode> + Clone + 'static,
{
    motion_test(theme, Motion::Full, source, decorate)
}

fn motion_test<S>(
    theme: Theme,
    motion: Motion,
    source: S,
    decorate: impl Fn(TreeBuilder) -> TreeBuilder + 'static,
) -> Test
where
    S: Fn(Option<TreeKey>) -> Vec<TreeNode> + Clone + 'static,
{
    let state = Rc::new(Cell::new(None::<TreeState>));
    let built = Rc::new(RefCell::new(Vec::new()));
    let opened = Rc::new(RefCell::new(Vec::new()));
    let closed = Rc::new(RefCell::new(Vec::new()));
    let activated = Rc::new(RefCell::new(Vec::new()));

    let (s, b, o, c, a) = (
        state.clone(),
        built.clone(),
        opened.clone(),
        closed.clone(),
        activated.clone(),
    );
    let mut ui = app(move |_cx| {
        let st = use_tree_state();
        s.set(Some(st));
        let (for_row, for_open, for_close, for_action) =
            (b.clone(), o.clone(), c.clone(), a.clone());
        let build = tree_in(&theme, st, source.clone(), move |row| {
            for_row.borrow_mut().push(row.key as usize);
            // A bare-bones row: the tree is under test, not its contents.
            View::from(fixed(40.0, 16.0).label(row.label.to_string()))
        })
        .row_extent(EXTENT)
        .label("Test tree")
        .on_expand(move |k| for_open.borrow_mut().push(k))
        .on_collapse(move |k| for_close.borrow_mut().push(k))
        .on_activate(move |k| for_action.borrow_mut().push(k));
        View::from(decorate(build))
    })
    .sized(VIEWPORT.width, VIEWPORT.height);
    ui.set_motion(motion);

    ui.animate_at(Instant::now(), crate::advance);
    ui.frame();
    let mut u = Test {
        ui,
        state,
        built,
        opened,
        closed,
        activated,
        clock: Duration::ZERO,
        time: Instant::now(),
    };
    // The first frame uses the guessed viewport height; the next one shrinks
    // it to the real size (see `VIEWPORT_HINT`).
    u.complete();
    u
}

fn plain() -> Test {
    test(Theme::cupertino(Appearance::Dark), small(3, 2), |b| b)
}

// ---------------------------------------------------------------------------
// Virtualization — the promise this component rides `list` to keep
// ---------------------------------------------------------------------------

#[test]
fn a_closed_tree_builds_only_its_roots() {
    let mut u = plain();
    u.built_rows();
    u.scroll(0.0);
    assert_eq!(u.row_in_tree(), 3, "three roots, none of their children");
    assert_eq!(u.body().flat().len(), 3);
}

#[test]
fn fifty_thousand_tree_nodes_become_only_a_dozen_or_so_render_nodes() {
    let mut u = test(Theme::cupertino(Appearance::Dark), giant(), |b| b);
    u.state().open_many(all_branches());
    u.complete();

    assert_eq!(
        u.body().flat().len(),
        51_050,
        "the whole tree must be open: 50 roots + 1,000 branches + 50,000 leaves"
    );

    let visible = (VIEWPORT.height / EXTENT).ceil() as usize;
    let limit = visible + 2 * DEFAULT_OVERSCAN + 2;
    let row = u.row_in_tree();
    assert!(
        row <= limit,
        "fifty thousand nodes became {row} nodes — virtualization leaks"
    );
    assert!(row >= visible - 1, "the window does not cover the screen");
    assert!(
        u.ui.is_idle(),
        "an idle tree of fifty thousand nodes still leaves work behind"
    );

    // And it stays that way in the middle of the data, not just at the top.
    u.state().scroll_to_row(40_000, 51_050);
    u.complete();
    assert!(u.body().first() >= 39_000, "the window did not jump along");
    assert!(
        u.row_in_tree() <= limit,
        "the window swelled after the jump: {}",
        u.row_in_tree()
    );
}

#[test]
fn only_visible_rows_are_ever_built() {
    let mut u = test(Theme::cupertino(Appearance::Light), giant(), |b| b);
    u.state().open_many(all_branches());
    u.complete();
    u.built_rows();
    u.scroll(EXTENT * 5.0);

    let built = u.built_rows();
    assert!(!built.is_empty(), "no rows were built at all");
    assert!(
        built.len() < 200,
        "{} rows were built to scroll five rows",
        built.len()
    );
}

// ---------------------------------------------------------------------------
// Disclosure — the height animation
// ---------------------------------------------------------------------------

#[test]
fn opening_a_node_grows_its_height_on_a_spring() {
    let mut u = plain();
    let initial_height = u.content_height();
    assert_eq!(initial_height, 3.0 * EXTENT);

    u.raw_click(u.chevron_point(0));
    // The click alone must not have jumped the height to its final value —
    // that is what animating the height means.
    let mut height = vec![u.content_height()];
    for _ in 0..300 {
        if !crate::is_animating(u.ui.tree()) {
            break;
        }
        u.frame();
        height.push(u.content_height());
    }
    let end = *height.last().unwrap();
    assert_eq!(end, 6.0 * EXTENT, "three roots + three children");
    assert!(
        height.iter().any(|t| *t > initial_height && *t < end),
        "the height jumped without intermediate values: {height:?}"
    );
    assert!(
        height.len() > 3,
        "the animation finished in {} frames — that is a jump",
        height.len()
    );
    assert_eq!(u.opened.borrow().as_slice(), &[0]);
}

#[test]
fn block_rows_without_room_never_become_nodes() {
    // Twenty children opening at once: at the very first frame of the
    // animation none of them has room, so none of them may exist.
    let mut u = test(Theme::cupertino(Appearance::Dark), small(20, 0), |b| b);
    u.raw_click(u.chevron_point(0));
    let initial = u.row_in_tree();
    assert_eq!(
        initial, 3,
        "the block has no space yet, so it has no rows yet"
    );

    let mut peak = initial;
    for _ in 0..300 {
        if !crate::is_animating(u.ui.tree()) {
            break;
        }
        u.frame();
        peak = peak.max(u.row_in_tree());
    }
    assert_eq!(u.body().flat().len(), 23);
    assert!(
        peak <= 23,
        "invisible rows were built during the animation: {peak}"
    );
}

#[test]
fn a_half_open_block_is_really_clipped_on_screen() {
    // The one assertion a green unit test cannot stand in for (the Phase 0b
    // lesson): the clip has to reach the **scene**, not just the node tree.
    // Without it the rows with no room yet would paint straight over the rows
    // below them, and every test above would still pass.
    // The rows have to *draw* something for the clip to be worth emitting —
    // the paint pass rightly throws away a clip that wraps nothing.
    let mut u = test(Theme::cupertino(Appearance::Dark), small(6, 0), |b| {
        b.guides(1.0)
    });
    u.raw_click(u.chevron_point(0));

    let mut visible = false;
    for _ in 0..300 {
        if !crate::is_animating(u.ui.tree()) {
            break;
        }
        u.frame();
        let height = u.body().metrics().block_height();
        if height <= 0.0 || height >= 6.0 * EXTENT {
            continue;
        }
        let clips: Vec<Rect> =
            u.ui.scene()
                .commands()
                .iter()
                .filter_map(|c| match c {
                    silka_paint::Command::PushClip(r) => Some(*r),
                    _ => None,
                })
                .collect();
        let matches = clips.iter().any(|r| (r.size.height - height).abs() < 1.0);
        assert!(
            matches,
            "there is no clip as tall as the block ({height}pt) in the scene: {clips:?}"
        );
        visible = true;
    }
    assert!(
        visible,
        "the animation never passed through a half-open state"
    );
}

#[test]
fn closing_holds_the_children_until_the_spring_finishes() {
    let mut u = plain();
    u.state().set_open(0, true);
    u.complete();
    assert_eq!(u.body().flat().len(), 6);

    u.raw_click(u.chevron_point(0));
    // Closed for the chevron and for a screen reader, but the rows are still
    // there — otherwise there would be nothing left to animate.
    assert!(!u.state().is_open(0));
    assert_eq!(
        u.body().flat().len(),
        6,
        "its children disappeared before the animation ran"
    );
    assert!(!u.body().flat().get(0).unwrap().expanded);

    u.frames_until_idle(300);
    assert_eq!(u.body().flat().len(), 3, "its children were never released");
    assert_eq!(u.content_height(), 3.0 * EXTENT);
    assert_eq!(u.closed.borrow().as_slice(), &[0]);
}

#[test]
fn expand_all_is_immediate_not_an_animation() {
    let mut u = test(Theme::cupertino(Appearance::Dark), giant(), |b| b);
    u.state().open_many(all_branches());
    u.frame();
    // No height animation at all: forty thousand rows appearing is a data
    // change. (The chevrons of the roots on screen do rotate — that is a
    // handful of small marks, not a page-long slide.)
    assert!(
        !u.body().is_disclosing(),
        "opening fifty thousand rows must not animate the height"
    );
    assert_eq!(u.body().flat().len(), 51_050);
}

#[test]
fn the_chevron_rotates_instead_of_swapping_images() {
    let mut u = plain();
    let bounds = Rect::new(0.0, 0.0, 12.0, 12.0);
    let close = chevron_path(bounds, 0.0, false);
    let open = chevron_path(bounds, 1.0, false);
    assert_eq!(close.len(), 3, "two segments, one command");
    assert_eq!(open.len(), 3);
    // Closed: the tip sits on the trailing side. Open: at the bottom.
    let closing_end = close[1];
    let opening_end = open[1];
    assert!(
        closing_end.x > bounds.center().x,
        "a closed chevron does not point right"
    );
    assert!(
        opening_end.y > bounds.center().y,
        "an open chevron does not point down"
    );
    // Every vertex stays inside its box, at every angle.
    for i in 0..=10 {
        for p in chevron_path(bounds, i as f32 / 10.0, false) {
            assert!(
                p.x >= -0.01 && p.x <= 12.01 && p.y >= -0.01 && p.y <= 12.01,
                "the path leaves the box at progress {i}: {p:?}"
            );
        }
    }
    // In a mirrored layout it points the other way.
    let rtl = chevron_path(bounds, 0.0, true);
    assert!(rtl[1].x < bounds.center().x);

    // And in the tree itself the rotation really is a spring.
    u.raw_click(u.chevron_point(0));
    let mut corner = Vec::new();
    for _ in 0..300 {
        if !crate::is_animating(u.ui.tree()) {
            break;
        }
        u.frame();
        let rotate = count_rotations(u.ui.tree(), u.ui.tree().root());
        corner.push(rotate);
    }
    assert!(
        corner.iter().any(|s| *s > 0.02 && *s < 0.98),
        "the chevron jumped without intermediate angles: {corner:?}"
    );
}

/// The rotation of the first `TreeRowBox` in the tree.
fn count_rotations(tree: &RenderTree, id: NodeId) -> f32 {
    if let Some(r) = tree.node_ref::<TreeRowBox>(id) {
        return r.rotation();
    }
    for child in tree.children(id) {
        let r = count_rotations(tree, *child);
        if r != 0.0 {
            return r;
        }
    }
    0.0
}

// ---------------------------------------------------------------------------
// Pointer
// ---------------------------------------------------------------------------

#[test]
fn clicking_the_chevron_opens_without_touching_the_selection() {
    let mut u = plain();
    u.click(u.row_point(1, 200.0));
    assert_eq!(u.body().lead(), Some(1), "a click on the row body selects");

    u.click(u.chevron_point(0));
    u.complete();
    assert!(u.state().is_open(0));
    assert_eq!(
        u.body().lead(),
        Some(1),
        "a click on the chevron must not move the selection"
    );
}

#[test]
fn a_double_click_opens_a_branch_and_activates_a_leaf() {
    let mut u = plain();
    // Row 2 ("Cherry") is a leaf.
    u.click_with_modifiers(u.row_point(2, 200.0), 2, Modifiers::NONE);
    assert_eq!(u.activated.borrow().as_slice(), &[2]);

    // Row 0 is a branch: a double tap opens it instead.
    u.click_with_modifiers(u.row_point(0, 200.0), 2, Modifiers::NONE);
    u.complete();
    assert!(u.state().is_open(0));
    assert_eq!(
        u.activated.borrow().len(),
        1,
        "a branch must not be 'activated' too"
    );
}

#[test]
fn multi_selection_with_shift_and_command() {
    let mut u = test(Theme::cupertino(Appearance::Dark), small(3, 0), |b| {
        b.multi_selection()
    });
    u.state().set_open(0, true);
    u.state().set_open(1, true);
    u.complete();
    // rows: 0 Apple, 1..3 its children, 4 Duck, 5..7 its children, 8 Cherry
    assert_eq!(u.body().flat().len(), 9);

    u.click(u.row_point(1, 200.0));
    u.click_with_modifiers(u.row_point(4, 200.0), 1, Modifiers::SHIFT);
    assert_eq!(u.body().selection().ranges(), &[(1, 4)]);

    u.click_with_modifiers(u.row_point(7, 200.0), 1, Modifiers::COMMAND);
    assert_eq!(u.body().selection().ranges(), &[(1, 4), (7, 7)]);

    u.focus_tree();
    u.button_with(KeyCode::Character('a'), Modifiers::COMMAND);
    assert_eq!(u.body().selection().len(), 9);
    assert_eq!(
        u.body().selection().range_count(),
        1,
        "⌘A must not create nine entries"
    );
    u.button(NamedKey::Escape);
    assert!(u.body().selection().is_empty());
}

// ---------------------------------------------------------------------------
// Keyboard
// ---------------------------------------------------------------------------

#[test]
fn right_arrow_opens_then_enters_and_left_arrow_closes_then_goes_up() {
    let mut u = plain();
    u.focus_tree();
    assert_eq!(u.body().lead(), Some(0), "focus lands on the first row");

    // → on a closed branch opens it.
    u.button(NamedKey::ArrowRight);
    assert!(u.state().is_open(0));
    assert_eq!(u.body().lead(), Some(0), "opening does not move the cursor");

    // → again steps **into** it.
    u.button(NamedKey::ArrowRight);
    assert_eq!(u.body().lead(), Some(1));

    // ← on a leaf-ish closed row goes back up to the parent.
    u.button(NamedKey::ArrowLeft);
    assert_eq!(u.body().lead(), Some(0));

    // ← on the open parent closes it.
    u.button(NamedKey::ArrowLeft);
    assert!(!u.state().is_open(0));
    u.frames_until_idle(300);
    assert_eq!(u.body().flat().len(), 3);
}

#[test]
fn up_down_home_and_end_walk_the_flattened_tree() {
    let mut u = test(Theme::cupertino(Appearance::Dark), small(3, 0), |b| b);
    u.state().set_open(0, true);
    u.complete();
    u.focus_tree();

    u.button(NamedKey::ArrowDown);
    assert_eq!(u.body().lead(), Some(1));
    u.button(NamedKey::ArrowDown);
    assert_eq!(u.body().lead(), Some(2));
    u.button(NamedKey::ArrowUp);
    assert_eq!(u.body().lead(), Some(1));
    u.button(NamedKey::End);
    assert_eq!(u.body().lead(), Some(u.body().flat().len() - 1));
    u.button(NamedKey::Home);
    assert_eq!(u.body().lead(), Some(0));
}

#[test]
fn end_on_a_huge_tree_scrolls_itself_to_the_last_row() {
    let mut u = test(Theme::cupertino(Appearance::Dark), giant(), |b| b);
    u.state().open_many(all_branches());
    u.complete();
    u.focus_tree();
    u.button(NamedKey::End);
    let last = u.body().flat().len() - 1;
    assert_eq!(u.body().lead(), Some(last));
    // The window really did follow — the last row is on screen, not merely
    // "selected" somewhere off in the data.
    assert!(
        u.body().window().indices().any(|i| i == last),
        "the last row was not scrolled into view"
    );
}

#[test]
fn typing_a_letter_jumps_and_repeating_it_keeps_advancing() {
    let mut u = plain();
    u.focus_tree();
    // Rows: 0 Apple, 1 Duck, 2 Cherry.
    u.letter('c');
    assert_eq!(u.body().lead(), Some(2));
    u.letter('a');
    assert_eq!(u.body().lead(), Some(0), "the search wraps to the start");
    u.letter('d');
    assert_eq!(u.body().lead(), Some(1));
}

#[test]
fn enter_opens_a_branch_and_activates_a_leaf() {
    let mut u = plain();
    u.focus_tree();
    u.button(NamedKey::Enter);
    assert!(u.state().is_open(0), "Enter on a branch opens it");
    assert!(u.activated.borrow().is_empty());

    u.button(NamedKey::End);
    u.button(NamedKey::Enter);
    assert_eq!(
        u.activated.borrow().as_slice(),
        &[2],
        "Enter on a leaf opens it"
    );
}

// ---------------------------------------------------------------------------
// Lazy loading
// ---------------------------------------------------------------------------

#[test]
fn children_are_loaded_on_opening_and_not_before() {
    // A source that refuses to answer until the application has "loaded" the
    // node — exactly the shape of a network-backed tree.
    let loaded: Rc<RefCell<Vec<TreeKey>>> = Rc::new(RefCell::new(Vec::new()));
    let version = Rc::new(Cell::new(0u64));
    let requested = Rc::new(Cell::new(0usize));

    let (d, q) = (loaded.clone(), requested.clone());
    let source = move |parent: Option<TreeKey>| -> Vec<TreeNode> {
        match parent {
            None => vec![TreeNode::branch(0, "remote")],
            Some(k) => {
                q.set(q.get() + 1);
                if d.borrow().contains(&k) {
                    (0..4)
                        .map(|i| TreeNode::leaf(100 + k * 10 + i, format!("loaded {i}")))
                        .collect()
                } else {
                    Vec::new()
                }
            }
        }
    };

    let (d, v) = (loaded.clone(), version.clone());
    let decorate = move |b: TreeBuilder| {
        let (d, v) = (d.clone(), v.clone());
        b.data_version(v.get()).on_expand(move |k| {
            d.borrow_mut().push(k);
            v.set(v.get() + 1);
        })
    };
    let mut u = test(Theme::cupertino(Appearance::Dark), source, decorate);

    assert_eq!(u.body().flat().len(), 1);
    assert_eq!(
        requested.get(),
        0,
        "children were requested although nothing is open yet"
    );

    u.raw_click(u.chevron_point(0));
    u.frames_until_idle(300);
    assert_eq!(loaded.borrow().as_slice(), &[0], "on_expand was not called");
    assert_eq!(
        u.body().flat().len(),
        5,
        "newly loaded children do not appear: is data_version unused?"
    );
}

// ---------------------------------------------------------------------------
// Empty state
// ---------------------------------------------------------------------------

#[test]
fn an_empty_tree_shows_the_empty_state() {
    let empty = |_: Option<TreeKey>| Vec::new();
    let u = test(Theme::cupertino(Appearance::Light), empty, |b| {
        b.empty(|| View::from(fixed(120.0, 40.0).label("No files")))
    });
    assert_eq!(u.body().flat().len(), 0);
    assert_eq!(u.row_in_tree(), 0);
    let tree = u.ui.access_tree();
    assert!(
        tree.find_label("No files").is_some(),
        "the empty state is not readable:\n{}",
        tree.dump()
    );
}

// ---------------------------------------------------------------------------
// Accessibility
// ---------------------------------------------------------------------------

#[test]
fn the_tree_and_its_rows_are_readable_by_a_screen_reader() {
    let mut u = test(Theme::cupertino(Appearance::Light), small(3, 2), |b| b);
    u.state().set_open(0, true);
    u.state().set_open(10, true);
    u.complete();

    let tree = u.ui.access_tree();
    let root = tree
        .find_role(AccessRole::Tree)
        .unwrap_or_else(|| panic!("{}", tree.dump()));
    assert_eq!(root.node.label.as_deref(), Some("Test tree"));
    assert!(root.node.actions.contains(AccessActions::FOCUS));

    // A root branch: level 1, first of three, open, and it can be closed.
    let apple = u.a11y_treeitem("Apple");
    assert_eq!(apple.level, Some(1));
    assert_eq!(apple.position_in_set, Some(1));
    assert_eq!(apple.size_of_set, Some(3));
    assert_eq!(apple.expanded, Some(true));
    assert!(apple.actions.contains(AccessActions::COLLAPSE));

    // A leaf: deeper, and `expanded` stays absent — a leaf never announces
    // "collapsed".
    let grandchild = u.a11y_treeitem("grandchild 10.0");
    assert_eq!(grandchild.level, Some(3));
    assert_eq!(grandchild.position_in_set, Some(1));
    assert_eq!(grandchild.size_of_set, Some(2));
    assert_eq!(grandchild.expanded, None);

    // A closed branch says so, and offers to open.
    let duck = u.a11y_treeitem("Duck");
    assert_eq!(duck.level, Some(1));
    assert_eq!(duck.position_in_set, Some(2));
    assert_eq!(duck.expanded, Some(false));
    assert!(duck.actions.contains(AccessActions::EXPAND));

    // Selection reaches the row it belongs to, not the one next to it.
    u.click(u.row_point(1, 200.0));
    let child = u.a11y_treeitem("child 0.0");
    assert_eq!(child.selected, Some(true));
    assert_eq!(u.a11y_treeitem("Apple").selected, Some(false));
}

// ---------------------------------------------------------------------------
// Indentation and guides
// ---------------------------------------------------------------------------

#[test]
fn indentation_grows_with_depth_and_the_content_shifts_along() {
    let mut u = test(Theme::cupertino(Appearance::Dark), small(3, 2), |b| {
        b.guides(1.0)
    });
    u.state().set_open(0, true);
    u.state().set_open(10, true);
    u.complete();

    let style = u.body().style;
    let x: Vec<f32> = (0..3).map(|d| style.content_x(d)).collect();
    assert!(x[1] - x[0] > 0.0 && (x[2] - x[1] - (x[1] - x[0])).abs() < 0.01);

    // The row content really is placed at that offset — the application never
    // adds padding per level.
    let tree = u.ui.access_tree();
    let content = |label: &str| {
        tree.entries()
            .iter()
            .find(|e| e.node.role == AccessRole::Label && e.node.label.as_deref() == Some(label))
            .unwrap_or_else(|| panic!("there is no row content {label:?}:\n{}", tree.dump()))
            .bounds
    };
    let delta = content("grandchild 10.0").origin.x - content("Apple").origin.x;
    assert!(
        (delta - 2.0 * style.indent).abs() < 0.5,
        "depth 2 only shifted {delta}pt, it should be {}pt",
        2.0 * style.indent
    );
}

// ---------------------------------------------------------------------------
// Definition of Done
// ---------------------------------------------------------------------------

#[test]
fn correct_in_both_presets_and_both_appearances() {
    for preset in Preset::ALL {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let t = Theme::new(preset, appearance);
            let mut u = test(t, small(3, 0), |b| b.guides(1.0));
            u.state().set_open(0, true);
            u.complete();
            let style = u.body().style;
            assert_eq!(style.selection, t.color.selection);
            assert_eq!(style.hover, t.color.surface_hover);
            assert_eq!(style.guide, t.color.separator);
            assert_eq!(style.chevron, t.color.tertiary_label);
            assert!(
                u.row_in_tree() > 0,
                "empty tree in {preset:?} {appearance:?}"
            );
        }
    }
}

#[test]
fn row_height_is_raised_to_the_hig_minimum_for_a_selectable_tree() {
    let u = test(Theme::cupertino(Appearance::Dark), small(3, 0), |b| {
        b.row_extent(20.0)
    });
    assert_eq!(
        u.body().metrics().extent(),
        crate::MIN_HIT_TARGET,
        "a selectable row must be as tall as the HIG touch target"
    );

    // A display-only tree that cannot be activated either may pack its rows
    // as tightly as it likes.
    let rt = silka_core::signals::Runtime::new();
    let st = TreeState::new(&rt);
    let t = Theme::cupertino(Appearance::Dark);
    let b = tree_in(&t, st, small(3, 0), |_| View::from(fixed(10.0, 10.0)))
        .no_selection()
        .row_extent(20.0);
    assert_eq!(b.extent_final(), 20.0);

    // A selectable tree packs too, but only when it says so out loud.
    let dense = tree_in(&t, st, small(3, 0), |_| View::from(fixed(10.0, 10.0)))
        .row_extent(20.0)
        .dense();
    assert_eq!(dense.extent_final(), 20.0);
}

/// The text of a source-list row changes colour with the selection, so the
/// highlight has to be under the new row in the same frame.
#[test]
fn a_source_list_highlight_is_on_the_new_row_at_once() {
    let highlight_after_a_move = |source_list: bool| {
        let theme = Theme::cupertino(Appearance::Light);
        let mut u = motion_test(theme, Motion::Full, small(3, 0), move |b| {
            if source_list {
                b.source_list()
            } else {
                b.dense()
            }
        });
        u.state().select_row(0);
        u.complete();
        u.state().select_row(2);
        u.ui.frame();
        let extent = u.body().metrics().row_top(1);
        u.body().position()[1] / extent
    };
    assert_eq!(highlight_after_a_move(true), 2.0);
    assert!(highlight_after_a_move(false) < 2.0, "the default glides");
}

/// The row builder is told which row carries the highlight.
#[test]
fn the_row_builder_sees_the_selection() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = seen.clone();
    let mut ui = app(move |_cx| {
        let state = use_tree_state();
        state.select_row(1);
        let log = log.clone();
        let theme = Theme::cupertino(Appearance::Light);
        View::from(tree_in(&theme, state, small(3, 0), move |row| {
            log.borrow_mut().push((row.key, row.selected));
            View::from(fixed(40.0, 16.0))
        }))
    })
    .sized(VIEWPORT.width, VIEWPORT.height);
    ui.frame();
    for (key, selected) in seen.borrow().iter() {
        assert_eq!(*selected, *key == 1, "row {key}");
    }
    assert!(seen.borrow().contains(&(1, true)));
}

#[test]
fn reduced_motion_stops_the_highlight_but_not_the_disclosure() {
    let mut u = motion_test(
        Theme::cupertino(Appearance::Dark),
        Motion::Reduced,
        small(3, 0),
        |b| b,
    );
    u.raw_click(u.chevron_point(0));
    // The disclosure explains where the rows came from, so it keeps moving —
    // only its bounce is gone (§3.5, `MotionRole::Essential`).
    let initial_height = u.content_height();
    let step = u.frames_until_idle(300);
    assert!(
        step > 1,
        "disclosure was turned off by reduced motion too — that is lost information"
    );
    assert!(u.content_height() > initial_height);
    assert_eq!(u.content_height(), 6.0 * EXTENT);
}

#[test]
fn a_tree_without_selection_leaves_tab_to_the_scroll_view() {
    let u = test(Theme::cupertino(Appearance::Dark), small(3, 0), |b| {
        b.no_selection()
    });
    assert!(!u.body().is_focused());
    assert_eq!(
        u.body().focus_policy(),
        silka_core::input::FocusPolicy::NONE,
        "a tree without a selection must not become a second Tab stop"
    );
}

#[test]
fn two_trees_side_by_side_do_not_share_state() {
    let rt = silka_core::signals::Runtime::new();
    let a = TreeState::new(&rt);
    let b = TreeState::new(&rt);
    a.set_open(1, true);
    assert!(a.is_open(1));
    assert!(!b.is_open(1), "two trees share their expansion");
}

/// `TreeStyle::default()` must stay a blank shell.
///
/// Guards the P-7 back door: a raw literal in `impl Default` is the easiest way
/// for a hard-coded size to re-enter the render tree without passing through
/// `theme.space(…)`. If this test fails, the fix is to move the number into
/// [`tree`], not to update the expectation.
#[test]
fn default_style_is_blank() {
    let s = TreeStyle::default();
    for (name, value) in [
        ("guide_width", s.guide_width),
        ("chevron_size", s.chevron_size),
        ("chevron_stroke", s.chevron_stroke),
        ("chevron_gap", s.chevron_gap),
        ("indent", s.indent),
        ("padding", s.padding),
    ] {
        assert_eq!(
            value, 0.0,
            "TreeStyle::default().{name} must not be a raw number"
        );
    }
    assert!(s.focus_ring.is_none());
}
