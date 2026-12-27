//! Unit tests for the layout engine: constraints down, sizes up, the parent
//! places — plus the cache and relayout boundaries.

use silka_paint::{Insets, Point, Size};

use crate::scheduler::Dirty;
use crate::view::{column, constrained, fixed, pad, reconcile, row, viewport};

use super::{BoxConstraints, CrossAlign, MainAlign, RenderTree, TextDirection};

fn window(w: f32, h: f32) -> BoxConstraints {
    BoxConstraints::loose(Size::new(w, h))
}

/// The `i`-th child of `id`.
fn child(tree: &RenderTree, id: super::NodeId, i: usize) -> super::NodeId {
    tree.children(id)[i]
}

#[test]
fn a_new_tree_contains_only_the_root() {
    let tree = RenderTree::new();
    assert_eq!(tree.len(), 1);
    assert!(tree.is_empty());
    assert!(tree.contains(tree.root()));
    assert_eq!(tree.parent(tree.root()), None);
    assert_eq!(tree.depth(tree.root()), Some(0));
    assert!(
        tree.is_relayout_boundary(tree.root()),
        "the root is always a boundary"
    );
}

#[test]
fn the_hierarchy_has_parent_children_and_depth() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column([fixed(10.0, 10.0), fixed(20.0, 20.0)]));
    let root = tree.root();
    let column_view = child(&tree, root, 0);
    assert_eq!(tree.children(column_view).len(), 2);
    assert_eq!(tree.parent(column_view), Some(root));
    assert_eq!(tree.depth(child(&tree, column_view, 1)), Some(2));
    assert_eq!(tree.len(), 4);
}

#[test]
fn padding_deflates_constraints_grows_the_size_and_places_the_child() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, pad(Insets::all(8.0), fixed(100.0, 20.0)));
    tree.layout(window(400.0, 400.0));

    let padding = child(&tree, tree.root(), 0);
    let leaf = child(&tree, padding, 0);

    // Constraints go down: the child sees the space minus the insets.
    assert_eq!(
        tree.constraints(leaf).map(|c| c.biggest()),
        Some(Size::new(384.0, 384.0))
    );
    // Sizes come up.
    assert_eq!(tree.size(leaf), Size::new(100.0, 20.0));
    assert_eq!(tree.size(padding), Size::new(116.0, 36.0));
    // The parent places.
    assert_eq!(tree.offset(leaf), Point::new(8.0, 8.0));
    assert_eq!(tree.offset(padding), Point::ZERO);
}

#[test]
fn column_stacks_with_spacing_and_is_as_wide_as_the_widest_child() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        column([fixed(80.0, 20.0), fixed(120.0, 30.0)]).spacing(8.0),
    );
    let size = tree.layout(window(400.0, 400.0));
    assert_eq!(size, Size::new(120.0, 58.0));

    let column_view = child(&tree, tree.root(), 0);
    assert_eq!(
        tree.offset(child(&tree, column_view, 0)),
        Point::new(0.0, 0.0)
    );
    assert_eq!(
        tree.offset(child(&tree, column_view, 1)),
        Point::new(0.0, 28.0)
    );
}

#[test]
fn column_cross_center_centers_the_narrower_child() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        column([fixed(80.0, 20.0), fixed(120.0, 30.0)]).cross(CrossAlign::Center),
    );
    tree.layout(window(400.0, 400.0));
    let column_view = child(&tree, tree.root(), 0);
    assert_eq!(tree.offset(child(&tree, column_view, 0)).x, 20.0);
    assert_eq!(tree.offset(child(&tree, column_view, 1)).x, 0.0);
}

#[test]
fn column_cross_stretch_forces_the_child_to_the_container_width() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        column([fixed(80.0, 20.0)]).cross(CrossAlign::Stretch),
    );
    tree.layout(BoxConstraints::tight(Size::new(300.0, 200.0)));
    let column_view = child(&tree, tree.root(), 0);
    assert_eq!(tree.size(child(&tree, column_view, 0)).width, 300.0);
}

#[test]
fn main_align_center_splits_the_remaining_space() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        column([fixed(10.0, 20.0)]).main(MainAlign::Center),
    );
    tree.layout(BoxConstraints::tight(Size::new(100.0, 100.0)));
    let column_view = child(&tree, tree.root(), 0);
    assert_eq!(tree.offset(child(&tree, column_view, 0)).y, 40.0);
}

#[test]
fn row_rtl_mirrors_the_main_axis() {
    let mut tree = RenderTree::new();
    tree.set_direction(TextDirection::Rtl);
    reconcile(
        &mut tree,
        row([fixed(40.0, 10.0), fixed(60.0, 10.0)]).spacing(10.0),
    );
    tree.layout(window(400.0, 400.0));

    let row_view = child(&tree, tree.root(), 0);
    assert_eq!(tree.size(row_view), Size::new(110.0, 10.0));
    // The first child sits against the right edge.
    assert_eq!(
        tree.offset(child(&tree, row_view, 0)),
        Point::new(70.0, 0.0)
    );
    assert_eq!(tree.offset(child(&tree, row_view, 1)), Point::new(0.0, 0.0));
}

#[test]
fn column_rtl_mirrors_the_cross_axis() {
    let mut tree = RenderTree::new();
    tree.set_direction(TextDirection::Rtl);
    reconcile(&mut tree, column([fixed(40.0, 10.0), fixed(100.0, 10.0)]));
    tree.layout(window(400.0, 400.0));

    let column_view = child(&tree, tree.root(), 0);
    // The column is 100 wide; the 40-wide child sits right (start = right in
    // RTL).
    assert_eq!(
        tree.offset(child(&tree, column_view, 0)),
        Point::new(60.0, 0.0)
    );
    assert_eq!(
        tree.offset(child(&tree, column_view, 1)),
        Point::new(0.0, 10.0)
    );
}

#[test]
fn a_new_reading_direction_triggers_a_relayout() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, row([fixed(40.0, 10.0), fixed(60.0, 10.0)]));
    tree.layout(window(400.0, 400.0));
    let row_view = child(&tree, tree.root(), 0);
    assert_eq!(tree.offset(child(&tree, row_view, 0)).x, 0.0);

    tree.set_direction(TextDirection::Rtl);
    assert!(tree.needs_layout(tree.root()));
    tree.perform_layout(window(400.0, 400.0));
    assert_eq!(tree.offset(child(&tree, row_view, 0)).x, 60.0);
}

#[test]
fn constrained_box_is_limited_by_its_parent() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        constrained(
            BoxConstraints::tight(Size::new(300.0, 40.0)),
            fixed(10.0, 10.0),
        ),
    );
    tree.layout(window(100.0, 100.0));

    let bounds = child(&tree, tree.root(), 0);
    let leaf = child(&tree, bounds, 0);
    // The request for 300 is clamped to 100 by the parent; 40 fits, so it is
    // honoured.
    assert_eq!(tree.size(leaf), Size::new(100.0, 40.0));
}

#[test]
fn a_relayout_with_equal_constraints_does_no_more_work() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column([fixed(10.0, 10.0)]));
    tree.layout(window(400.0, 400.0));
    let column_view = child(&tree, tree.root(), 0);
    let before = (
        tree.layout_count(tree.root()),
        tree.layout_count(column_view),
    );

    tree.layout(window(400.0, 400.0));
    assert_eq!(
        (
            tree.layout_count(tree.root()),
            tree.layout_count(column_view)
        ),
        before,
        "same constraints + clean tree = zero work",
    );
}

#[test]
fn changed_constraints_force_a_relayout() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column([fixed(10.0, 10.0)]));
    tree.layout(window(400.0, 400.0));
    let before = tree.layout_count(tree.root());
    tree.layout(window(300.0, 400.0));
    assert_eq!(tree.layout_count(tree.root()), before + 1);
}

#[test]
fn tight_constraints_make_the_child_a_relayout_boundary() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        constrained(
            BoxConstraints::tight(Size::new(100.0, 50.0)),
            fixed(10.0, 10.0),
        ),
    );
    tree.layout(window(400.0, 400.0));

    let bounds = child(&tree, tree.root(), 0);
    let leaf = child(&tree, bounds, 0);
    assert!(tree.is_relayout_boundary(leaf));

    let count_boxes = tree.layout_count(bounds);
    let compute_root = tree.layout_count(tree.root());
    let measure_leaf = tree.layout_count(leaf);

    // Change the size the leaf asks for — under tight constraints this cannot
    // possibly change the size of anything above it.
    reconcile(
        &mut tree,
        constrained(
            BoxConstraints::tight(Size::new(100.0, 50.0)),
            fixed(30.0, 30.0),
        ),
    );
    assert_eq!(tree.pending_boundaries(), 1);
    assert_eq!(tree.flush_layout(), 1);

    assert_eq!(tree.layout_count(leaf), measure_leaf + 1);
    assert_eq!(
        tree.layout_count(bounds),
        count_boxes,
        "the parent is not included"
    );
    assert_eq!(
        tree.layout_count(tree.root()),
        compute_root,
        "the root is not included"
    );
    assert_eq!(tree.size(leaf), Size::new(100.0, 50.0));
}

#[test]
fn the_viewport_stops_dirty_propagation() {
    let mut tree = RenderTree::new();
    let build = |height: f32| {
        column([
            crate::view::View::from(constrained(
                BoxConstraints::tight(Size::new(200.0, 150.0)),
                viewport(column([fixed(50.0, height)])),
            )),
            crate::view::View::from(fixed(20.0, 20.0)),
        ])
    };
    reconcile(&mut tree, build(100.0));
    tree.layout(BoxConstraints::tight(Size::new(200.0, 300.0)));

    let outer = child(&tree, tree.root(), 0);
    let bounds = child(&tree, outer, 0);
    let vp = child(&tree, bounds, 0);
    let inner = child(&tree, vp, 0);
    let sibling = child(&tree, outer, 1);
    assert!(
        tree.is_relayout_boundary(vp),
        "a viewport is always a boundary"
    );

    let count_up = (
        tree.layout_count(tree.root()),
        tree.layout_count(outer),
        tree.layout_count(vp),
        tree.layout_count(sibling),
        tree.layout_count(inner),
    );

    reconcile(&mut tree, build(900.0));
    tree.flush_layout();

    assert_eq!(
        tree.layout_count(tree.root()),
        count_up.0,
        "the root is not included"
    );
    assert_eq!(
        tree.layout_count(outer),
        count_up.1,
        "the outer column is not included"
    );
    assert_eq!(
        tree.layout_count(vp),
        count_up.2,
        "the viewport is not included"
    );
    assert_eq!(
        tree.layout_count(sibling),
        count_up.3,
        "the sibling is not included"
    );
    assert_eq!(
        tree.layout_count(inner),
        count_up.4 + 1,
        "the scroll content is laid out again"
    );
    assert_eq!(tree.size(inner).height, 900.0);
    assert_eq!(tree.size(vp), Size::new(200.0, 150.0), "the viewport stays");
    assert_eq!(tree.size(bounds), Size::new(200.0, 150.0));
    assert_eq!(tree.pending_boundaries(), 0);
}

/// A repro tree: a scroll view inside a tightly sized box, next to an ordinary
/// leaf whose changes propagate all the way to the root.
fn tree_with_scroll_and_sibling(scroll: f32, sibling_height: f32) -> crate::view::View {
    crate::view::View::from(column([
        crate::view::View::from(constrained(
            BoxConstraints::tight(Size::new(200.0, 150.0)),
            pad(Insets::ZERO, viewport(fixed(50.0, 400.0)).scroll(scroll)),
        )),
        crate::view::View::from(fixed(20.0, sibling_height)),
    ]))
}

#[test]
fn a_full_layout_does_not_drop_queued_boundaries() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, tree_with_scroll_and_sibling(0.0, 20.0));
    tree.perform_layout(window(400.0, 400.0));

    let outer = child(&tree, tree.root(), 0);
    let bounds = child(&tree, outer, 0);
    let vp = child(&tree, child(&tree, bounds, 0), 0);
    let content = child(&tree, vp, 0);
    assert!(tree.is_relayout_boundary(vp));
    assert!(
        !tree.is_relayout_boundary(bounds),
        "the box takes part in the full layout"
    );
    assert_eq!(tree.offset(content), Point::ZERO);

    // One frame that changes TWO things at once: the scroll offset (queueing
    // the viewport) and the sibling's height (dirtying the root → full layout).
    // The full layout stops at the cache hit on `bounds`, so the viewport is
    // never touched — its queue entry must not be discarded along the way.
    reconcile(&mut tree, tree_with_scroll_and_sibling(140.0, 30.0));
    assert_eq!(tree.pending_boundaries(), 2, "viewport + root");
    assert!(tree.needs_layout(tree.root()));
    tree.perform_layout(window(400.0, 400.0));

    assert_eq!(
        tree.offset(content),
        Point::new(0.0, -140.0),
        "scroll lost: the full layout skipped a queued boundary"
    );
    assert!(!tree.needs_layout(vp), "the viewport must not stay dirty");
    assert_eq!(tree.pending_boundaries(), 0);

    // The following frames have to stay alive: a `needs_layout` that used to
    // stick meant the viewport could never be queued again.
    for (i, scroll) in [180.0_f32, 220.0, 60.0].into_iter().enumerate() {
        reconcile(&mut tree, tree_with_scroll_and_sibling(scroll, 30.0));
        tree.perform_layout(window(400.0, 400.0));
        assert_eq!(
            tree.offset(content),
            Point::new(0.0, -scroll),
            "the scroll view is dead at frame {i}"
        );
        assert_eq!(tree.pending_boundaries(), 0);
    }
}

#[test]
fn the_boundary_queue_is_free_of_duplicates() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, tree_with_scroll_and_sibling(0.0, 20.0));
    tree.perform_layout(window(400.0, 400.0));

    let outer = child(&tree, tree.root(), 0);
    let vp = child(&tree, child(&tree, child(&tree, outer, 0), 0), 0);
    let content = child(&tree, vp, 0);
    assert_eq!(tree.pending_boundaries(), 0);

    // The viewport's content is laid out with `layout_child_boundary`, so it is
    // a boundary itself: however often it is marked, the queue keeps one entry.
    tree.mark_needs_layout(content);
    tree.mark_needs_layout(content);
    tree.mark_needs_layout(content);
    assert_eq!(tree.pending_boundaries(), 1);

    // A leaf with no boundary propagates to the root — one more entry, again
    // without duplicates however often it is marked.
    let sibling = child(&tree, outer, 1);
    tree.mark_needs_layout(sibling);
    tree.mark_needs_layout(sibling);
    assert_eq!(tree.pending_boundaries(), 2, "content + root");

    tree.flush_layout();
    assert_eq!(tree.pending_boundaries(), 0);
    assert!(!tree.needs_layout(content));
    assert!(!tree.needs_layout(sibling));

    // And once the queue is drained, the next mark goes back in.
    tree.mark_needs_layout(content);
    assert_eq!(tree.pending_boundaries(), 1);
}

#[test]
fn without_a_boundary_marking_propagates_to_the_root() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column([fixed(10.0, 10.0)]));
    tree.layout(window(400.0, 400.0));
    let column_view = child(&tree, tree.root(), 0);
    let leaf = child(&tree, column_view, 0);
    assert!(!tree.is_relayout_boundary(leaf));

    let compute_root = tree.layout_count(tree.root());
    reconcile(&mut tree, column([fixed(40.0, 40.0)]));
    assert!(tree.needs_layout(tree.root()));
    tree.perform_layout(window(400.0, 400.0));

    assert_eq!(tree.layout_count(tree.root()), compute_root + 1);
    assert_eq!(tree.size(column_view), Size::new(40.0, 40.0));
}

#[test]
fn global_offset_sums_every_parent() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        pad(Insets::all(8.0), pad(Insets::all(4.0), fixed(10.0, 10.0))),
    );
    tree.layout(window(400.0, 400.0));

    let outer = child(&tree, tree.root(), 0);
    let inner = child(&tree, outer, 0);
    let leaf = child(&tree, inner, 0);
    assert_eq!(tree.global_offset(leaf), Point::new(12.0, 12.0));
    assert_eq!(tree.bounds(leaf).size, Size::new(10.0, 10.0));
    assert_eq!(tree.bounds(leaf).origin, Point::new(12.0, 12.0));
}

#[test]
fn removing_a_subtree_frees_the_slots_and_kills_the_ids() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column([fixed(10.0, 10.0), fixed(20.0, 20.0)]));
    let column_view = child(&tree, tree.root(), 0);
    let second = child(&tree, column_view, 1);
    assert_eq!(tree.len(), 4);

    let wasted = tree.remove_subtree(second);
    assert_eq!(wasted, 1);
    assert_eq!(tree.len(), 3);
    assert!(!tree.contains(second));
    assert_eq!(tree.children(column_view).len(), 1);
    assert_eq!(tree.size(second), Size::ZERO, "a dead id is safe to read");
}

#[test]
fn a_slot_is_reused_with_a_new_generation() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column([fixed(10.0, 10.0)]));
    let column_view = child(&tree, tree.root(), 0);
    let old = child(&tree, column_view, 0);
    tree.remove_subtree(old);

    reconcile(&mut tree, column([fixed(10.0, 10.0)]));
    let new = child(&tree, tree.root(), 0);
    let new = child(&tree, new, 0);
    assert_eq!(new.index(), old.index(), "the slot is reused");
    assert_ne!(new.generation(), old.generation());
    assert_ne!(new, old);
    assert!(!tree.contains(old));
}

#[test]
fn the_root_must_not_be_removed() {
    let mut tree = RenderTree::new();
    let root = tree.root();
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            tree.remove_subtree(root);
        }))
        .is_err()
    );
}

// The a11y emission pass has its own test file: `crate::access::tests`.

#[test]
fn the_viewport_shifts_its_content_without_changing_its_size() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, viewport(fixed(50.0, 1000.0)));
    tree.layout(BoxConstraints::tight(Size::new(200.0, 300.0)));
    let vp = child(&tree, tree.root(), 0);
    let content = child(&tree, vp, 0);
    assert_eq!(tree.size(vp), Size::new(200.0, 300.0));
    assert_eq!(
        tree.size(content),
        Size::new(200.0, 1000.0),
        "the width is forced by the viewport"
    );

    reconcile(&mut tree, viewport(fixed(50.0, 1000.0)).scroll(120.0));
    tree.flush_layout();
    assert_eq!(tree.offset(content), Point::new(0.0, -120.0));
    assert_eq!(tree.size(vp), Size::new(200.0, 300.0));
}

#[test]
fn take_dirty_reports_then_empties() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column([fixed(10.0, 10.0)]));
    let dirty = tree.take_dirty();
    assert!(dirty.contains(Dirty::LAYOUT));
    assert!(dirty.contains(Dirty::PAINT));
    assert_eq!(tree.take_dirty(), Dirty::NONE);
}

#[test]
fn layout_without_children_uses_the_smallest_size() {
    let mut tree = RenderTree::new();
    let size = tree.layout(BoxConstraints::new(20.0, 100.0, 30.0, 100.0));
    assert_eq!(size, Size::new(20.0, 30.0));
}

#[test]
fn node_ref_downcasts_to_the_concrete_type() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, fixed(12.0, 34.0));
    let leaf = child(&tree, tree.root(), 0);
    let node = tree
        .node_ref::<super::FixedBox>(leaf)
        .expect("the render node type matches its view");
    assert_eq!(node.size, Size::new(12.0, 34.0));
    assert!(tree.node_ref::<super::TaffyBox>(leaf).is_none());
}
