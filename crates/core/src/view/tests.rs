//! Unit tests for view → render tree diffing: identity, keys, and cost.

use silka_paint::{Insets, Size};

use crate::scheduler::Dirty;
use crate::tree::{BoxConstraints, FixedBox, RenderTree};

use super::{column, fixed, pad, reconcile, View};

fn window() -> BoxConstraints {
    BoxConstraints::loose(Size::new(400.0, 400.0))
}

fn child(tree: &RenderTree, id: crate::tree::NodeId, i: usize) -> crate::tree::NodeId {
    tree.children(id)[i]
}

fn list(key: &[&str]) -> Vec<View> {
    key.iter()
        .map(|k| View::from(fixed(10.0, 10.0).key(*k)))
        .collect()
}

#[test]
fn builds_a_tree_from_a_view() {
    let mut tree = RenderTree::new();
    let stat = reconcile(
        &mut tree,
        column([fixed(10.0, 10.0), fixed(20.0, 20.0)]).spacing(4.0),
    );
    assert_eq!(stat.created, 3, "column + two children");
    assert_eq!(stat.reused, 0);
    assert!(stat.structure_changed());
    assert_eq!(tree.len(), 4);
}

#[test]
fn a_new_subtree_is_counted_in_full() {
    let mut tree = RenderTree::new();
    let stat = reconcile(
        &mut tree,
        pad(
            Insets::all(8.0),
            column([fixed(10.0, 10.0), fixed(10.0, 10.0)]),
        ),
    );
    assert_eq!(stat.created, 4);
}

#[test]
fn a_diff_without_changes_is_a_noop() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column([fixed(10.0, 10.0)]));
    tree.layout(window());
    let _ = tree.take_dirty();
    let count_up = tree.layout_count(tree.root());

    let stat = reconcile(&mut tree, column([fixed(10.0, 10.0)]));
    assert!(stat.is_noop(), "{stat:?}");
    assert_eq!(stat.reused, 2);
    assert_eq!(
        tree.take_dirty(),
        Dirty::NONE,
        "an identical view must not wake the renderer"
    );
    assert_eq!(tree.flush_layout(), 0);
    assert_eq!(tree.layout_count(tree.root()), count_up);
}

#[test]
fn changed_props_update_the_same_node() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column([fixed(10.0, 10.0)]));
    tree.layout(window());
    let column_view = child(&tree, tree.root(), 0);
    let leaf = child(&tree, column_view, 0);

    let stat = reconcile(&mut tree, column([fixed(40.0, 25.0)]));
    assert_eq!(stat.created, 0);
    assert_eq!(stat.reused, 2);
    assert_eq!(stat.updated, 1, "only the leaf whose props changed");
    assert_eq!(child(&tree, column_view, 0), leaf, "node identity survives");
    assert!(tree.needs_layout(leaf));

    tree.perform_layout(window());
    assert_eq!(tree.size(leaf), Size::new(40.0, 25.0));
}

#[test]
fn a_visual_only_change_does_not_request_layout() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, fixed(10.0, 10.0).label("A"));
    tree.layout(window());
    let _ = tree.take_dirty();
    let leaf = child(&tree, tree.root(), 0);

    let stat = reconcile(&mut tree, fixed(10.0, 10.0).label("B"));
    assert_eq!(stat.updated, 1);
    assert!(!tree.needs_layout(leaf), "a label does not change the size");
    assert!(tree.needs_paint(leaf));
    assert_eq!(tree.take_dirty(), Dirty::PAINT);
}

#[test]
fn a_different_view_type_replaces_the_node() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column([fixed(10.0, 10.0)]));
    let column_view = child(&tree, tree.root(), 0);
    let leaf = child(&tree, column_view, 0);

    let stat = reconcile(
        &mut tree,
        column([pad(Insets::all(2.0), fixed(10.0, 10.0))]),
    );
    assert_eq!(stat.replaced, 1);
    assert_eq!(stat.removed, 1);
    assert_eq!(stat.created, 2, "the padding + its new leaf");
    assert!(!tree.contains(leaf));
    assert_ne!(child(&tree, column_view, 0), leaf);
}

#[test]
fn keys_keep_identity_when_the_order_changes() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column(list(&["a", "b", "c"])));
    let column_view = child(&tree, tree.root(), 0);
    let initial: Vec<_> = tree.children(column_view).to_vec();

    let stat = reconcile(&mut tree, column(list(&["c", "b", "a"])));
    assert_eq!(stat.created, 0, "there are no new nodes when only swapping");
    assert_eq!(stat.removed, 0);
    assert_eq!(stat.moved, 2, "a and c swap positions, b stays");
    assert_eq!(
        tree.children(column_view),
        &[initial[2], initial[1], initial[0]],
        "state follows its key, not its position",
    );
}

#[test]
#[should_panic(expected = "duplicate key among siblings")]
fn duplicate_keys_among_siblings_are_loud_immediately() {
    // Left silent, this would swallow one of the nodes and only blow up a
    // frame later inside the arena — far from the author's mistake (§9.7).
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column(list(&["a", "b", "a"])));
}

#[test]
#[should_panic(expected = "duplicate key among siblings")]
fn duplicate_keys_are_caught_on_the_first_frame_not_the_next() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column(list(&["a", "b"])));
    // The second frame introduces a duplicate id (the data-driven list case).
    reconcile(&mut tree, column(list(&["a", "b", "b"])));
}

#[test]
fn equal_keys_under_different_parents_are_still_valid() {
    // Unique "among siblings", not unique across the whole tree.
    let mut tree = RenderTree::new();
    let stat = reconcile(
        &mut tree,
        column([
            View::from(column(list(&["a", "b"])).key("left")),
            View::from(column(list(&["a", "b"])).key("right")),
        ]),
    );
    assert_eq!(stat.created, 7);
    assert!(reconcile(
        &mut tree,
        column([
            View::from(column(list(&["a", "b"])).key("left")),
            View::from(column(list(&["a", "b"])).key("right")),
        ]),
    )
    .is_noop());
}

#[test]
fn a_missing_key_removes_the_node_and_its_descendants() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        column([
            View::from(fixed(10.0, 10.0).key("a")),
            View::from(pad(Insets::all(1.0), fixed(10.0, 10.0)).key("b")),
        ]),
    );
    let column_view = child(&tree, tree.root(), 0);
    let a = child(&tree, column_view, 0);
    let b = child(&tree, column_view, 1);

    let stat = reconcile(&mut tree, column([fixed(10.0, 10.0).key("a")]));
    assert_eq!(stat.removed, 2, "b and its child");
    assert_eq!(stat.created, 0);
    assert!(tree.contains(a));
    assert!(!tree.contains(b));
    assert_eq!(tree.children(column_view), &[a]);
}

#[test]
fn a_new_key_is_inserted_without_disturbing_the_old_ones() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column(list(&["a", "c"])));
    let column_view = child(&tree, tree.root(), 0);
    let initial: Vec<_> = tree.children(column_view).to_vec();

    let stat = reconcile(&mut tree, column(list(&["a", "b", "c"])));
    assert_eq!(stat.created, 1);
    assert_eq!(stat.removed, 0);
    assert_eq!(tree.children(column_view)[0], initial[0]);
    assert_eq!(tree.children(column_view)[2], initial[1]);
}

#[test]
fn without_keys_children_are_matched_by_position() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        column([fixed(10.0, 10.0), fixed(20.0, 20.0), fixed(30.0, 30.0)]),
    );
    let column_view = child(&tree, tree.root(), 0);
    let initial: Vec<_> = tree.children(column_view).to_vec();

    let stat = reconcile(
        &mut tree,
        column([fixed(11.0, 10.0), fixed(20.0, 20.0), fixed(33.0, 30.0)]),
    );
    assert_eq!(stat.created, 0);
    assert_eq!(stat.moved, 0);
    assert_eq!(stat.updated, 2, "only the first and third child");
    assert_eq!(tree.children(column_view), initial.as_slice());
}

#[test]
fn a_shortening_list_drops_the_leftovers_at_the_end() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        column([fixed(10.0, 10.0), fixed(20.0, 20.0), fixed(30.0, 30.0)]),
    );
    let column_view = child(&tree, tree.root(), 0);
    let initial: Vec<_> = tree.children(column_view).to_vec();

    let stat = reconcile(&mut tree, column([fixed(10.0, 10.0)]));
    assert_eq!(stat.removed, 2);
    assert_eq!(tree.children(column_view), &[initial[0]]);
    assert!(!tree.contains(initial[2]));
}

#[test]
fn a_new_child_marks_the_parent_as_needing_layout() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column([fixed(10.0, 10.0)]));
    tree.layout(window());
    let column_view = child(&tree, tree.root(), 0);
    assert!(!tree.needs_layout(column_view));

    reconcile(&mut tree, column([fixed(10.0, 10.0), fixed(10.0, 10.0)]));
    assert!(tree.needs_layout(column_view));
    tree.perform_layout(window());
    assert_eq!(tree.size(column_view), Size::new(10.0, 20.0));
}

#[test]
fn a_reused_node_keeps_its_layout_result() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column(list(&["a", "b"])));
    tree.layout(window());
    let column_view = child(&tree, tree.root(), 0);
    let a = child(&tree, column_view, 0);
    let count_up = tree.layout_count(a);
    let size = tree.size(a);

    reconcile(&mut tree, column(list(&["a", "b"])));
    tree.perform_layout(window());
    assert_eq!(tree.layout_count(a), count_up, "there is no relayout");
    assert_eq!(tree.size(a), size);
}

#[test]
fn props_are_written_to_the_existing_render_node_not_a_new_one() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, fixed(10.0, 10.0));
    let leaf = child(&tree, tree.root(), 0);

    reconcile(&mut tree, fixed(64.0, 12.0));
    let node = tree.node_ref::<FixedBox>(leaf).expect("the same node");
    assert_eq!(node.size, Size::new(64.0, 12.0));
    assert_eq!(tree.len(), 2, "there are no extra nodes");
}

#[test]
fn replacing_the_root_view_drops_the_old_subtree() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column([fixed(10.0, 10.0), fixed(10.0, 10.0)]));
    assert_eq!(tree.len(), 4);

    let stat = reconcile(&mut tree, fixed(10.0, 10.0));
    assert_eq!(stat.replaced, 1);
    assert_eq!(stat.removed, 3, "the column and its two children");
    assert_eq!(tree.len(), 2);
}
