//! Taffy integration tests: flexbox, grid, and **the join to the box-constraints
//! protocol** — including text measurement through the measure-function leaf.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use silka_paint::{Insets, Point, Size};
use silka_text::{TextConstraints, TextEngine, TextStyle};

use crate::view::{
    column, constrained, expanded, fixed, flexible, grid, item, measured, pad, reconcile, row,
    viewport, View,
};

use super::{
    repeat, BoxConstraints, CrossAlign, GridSpan, MainAlign, NodeId, RenderTree, TaffyBox,
    TextDirection, Track,
};

fn window(w: f32, h: f32) -> BoxConstraints {
    BoxConstraints::loose(Size::new(w, h))
}

fn child(tree: &RenderTree, id: NodeId, i: usize) -> NodeId {
    tree.children(id)[i]
}

/// The container = the root's only child.
fn container(tree: &RenderTree) -> NodeId {
    child(tree, tree.root(), 0)
}

// ---------------------------------------------------------------------------
// Flex: main & cross axis
// ---------------------------------------------------------------------------

#[test]
fn row_stacks_sideways_with_spacing() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        row([fixed(40.0, 10.0), fixed(60.0, 20.0)]).spacing(8.0),
    );
    let size = tree.layout(window(400.0, 400.0));
    assert_eq!(size, Size::new(108.0, 20.0));

    let row_view = container(&tree);
    assert_eq!(tree.offset(child(&tree, row_view, 0)), Point::ZERO);
    assert_eq!(
        tree.offset(child(&tree, row_view, 1)),
        Point::new(48.0, 0.0)
    );
}

#[test]
fn spacing_applies_only_to_the_main_axis() {
    let mut tree = RenderTree::new();
    // If `spacing` were wrongly mapped to both axes, `row` would push its
    // children downwards too — a bug that slips through easily without this
    // test.
    reconcile(
        &mut tree,
        row([fixed(40.0, 10.0), fixed(40.0, 10.0)]).spacing(12.0),
    );
    tree.layout(window(400.0, 400.0));
    let row_view = container(&tree);
    assert_eq!(
        tree.offset(child(&tree, row_view, 1)),
        Point::new(52.0, 0.0)
    );
    assert_eq!(tree.size(row_view).height, 10.0, "there is no vertical gap");
}

#[test]
fn gap_uses_the_four_point_spacing_scale() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        column([fixed(10.0, 10.0), fixed(10.0, 10.0)]).gap_3(),
    );
    tree.layout(window(400.0, 400.0));
    let column_view = container(&tree);
    assert_eq!(
        tree.offset(child(&tree, column_view, 1)).y,
        22.0,
        "gap_3 = 3 x 4pt"
    );
}

#[test]
fn gap_x_and_gap_y_are_separate() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        row([fixed(10.0, 10.0), fixed(10.0, 10.0)]).gap(6.0, 99.0),
    );
    tree.layout(window(400.0, 400.0));
    let row_view = container(&tree);
    assert_eq!(
        tree.offset(child(&tree, row_view, 1)),
        Point::new(16.0, 0.0)
    );
}

#[test]
fn main_space_between_pushes_children_to_both_edges() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        row([fixed(20.0, 10.0), fixed(20.0, 10.0)]).main(MainAlign::SpaceBetween),
    );
    tree.layout(BoxConstraints::tight(Size::new(100.0, 10.0)));
    let row_view = container(&tree);
    assert_eq!(tree.offset(child(&tree, row_view, 0)).x, 0.0);
    assert_eq!(tree.offset(child(&tree, row_view, 1)).x, 80.0);
}

#[test]
fn cross_center_centers_on_the_cross_axis() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        row([fixed(20.0, 10.0), fixed(20.0, 40.0)]).cross(CrossAlign::Center),
    );
    tree.layout(window(400.0, 400.0));
    let row_view = container(&tree);
    assert_eq!(tree.offset(child(&tree, row_view, 0)).y, 15.0);
    assert_eq!(tree.offset(child(&tree, row_view, 1)).y, 0.0);
}

#[test]
fn container_padding_shifts_every_child() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        column([fixed(20.0, 10.0)]).padding(Insets::all(12.0)),
    );
    let size = tree.layout(window(400.0, 400.0));
    let column_view = container(&tree);
    assert_eq!(
        tree.offset(child(&tree, column_view, 0)),
        Point::new(12.0, 12.0)
    );
    assert_eq!(size, Size::new(44.0, 34.0));
}

// ---------------------------------------------------------------------------
// Flex: grow / shrink / basis
// ---------------------------------------------------------------------------

#[test]
fn expanded_fills_the_remaining_main_axis_space() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        row([
            View::from(fixed(40.0, 10.0)),
            View::from(expanded(fixed(10.0, 10.0))),
        ]),
    );
    tree.layout(BoxConstraints::tight(Size::new(200.0, 10.0)));

    let row_view = container(&tree);
    let flexible = child(&tree, row_view, 1);
    assert_eq!(tree.size(flexible).width, 160.0, "40 + the remainder");
    assert_eq!(tree.offset(flexible).x, 40.0);
    // The tight constraints are passed through to the child inside the wrapper.
    assert_eq!(tree.size(child(&tree, flexible, 0)).width, 160.0);
}

#[test]
fn two_expanded_split_the_remainder_by_weight() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        row([
            View::from(expanded(fixed(10.0, 10.0))),
            View::from(item(fixed(10.0, 10.0)).grow(3.0).basis(0.0)),
        ]),
    );
    tree.layout(BoxConstraints::tight(Size::new(200.0, 10.0)));
    let row_view = container(&tree);
    assert_eq!(tree.size(child(&tree, row_view, 0)).width, 50.0);
    assert_eq!(tree.size(child(&tree, row_view, 1)).width, 150.0);
}

#[test]
fn flexible_grows_but_still_respects_the_natural_size() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        row([
            View::from(flexible(fixed(120.0, 10.0))),
            View::from(fixed(40.0, 10.0)),
        ]),
    );
    tree.layout(BoxConstraints::tight(Size::new(200.0, 10.0)));
    let row_view = container(&tree);
    // basis auto = 120, then it absorbs the remaining 40.
    assert_eq!(tree.size(child(&tree, row_view, 0)).width, 160.0);
}

#[test]
fn an_ordinary_child_does_not_shrink_even_when_overflowing() {
    let mut tree = RenderTree::new();
    // The Flutter feel: an overfull `Row` overflows rather than quietly
    // collapsing.
    reconcile(&mut tree, row([fixed(300.0, 10.0), fixed(300.0, 10.0)]));
    tree.layout(BoxConstraints::tight(Size::new(200.0, 10.0)));
    let row_view = container(&tree);
    assert_eq!(tree.size(child(&tree, row_view, 0)).width, 300.0);
    assert_eq!(tree.size(child(&tree, row_view, 1)).width, 300.0);
}

#[test]
fn explicit_shrink_restores_the_css_behavior() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        row([
            View::from(item(fixed(300.0, 10.0)).shrink(1.0)),
            View::from(item(fixed(300.0, 10.0)).shrink(1.0)),
        ]),
    );
    tree.layout(BoxConstraints::tight(Size::new(200.0, 10.0)));
    let row_view = container(&tree);
    assert_eq!(tree.size(child(&tree, row_view, 0)).width, 100.0);
    assert_eq!(tree.size(child(&tree, row_view, 1)).width, 100.0);
}

#[test]
fn wrap_moves_children_to_the_next_row() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        row([fixed(120.0, 10.0), fixed(120.0, 10.0)]).wrap(),
    );
    tree.layout(BoxConstraints::tight(Size::new(200.0, 40.0)));
    let row_view = container(&tree);
    let second = child(&tree, row_view, 1);
    assert_eq!(tree.offset(second).x, 0.0);
    assert!(
        tree.offset(second).y > 0.0,
        "the second child moves down one row"
    );
}

#[test]
fn an_item_margin_adds_distance_outside_its_box() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        row([View::from(
            item(fixed(20.0, 10.0)).margin(Insets::symmetric(6.0, 0.0)),
        )]),
    );
    let size = tree.layout(window(400.0, 400.0));
    assert_eq!(size.width, 32.0);
    assert_eq!(tree.offset(child(&tree, container(&tree), 0)).x, 6.0);
}

// ---------------------------------------------------------------------------
// RTL
// ---------------------------------------------------------------------------

#[test]
fn row_rtl_fills_from_the_right() {
    let mut tree = RenderTree::new();
    tree.set_direction(TextDirection::Rtl);
    reconcile(
        &mut tree,
        row([fixed(40.0, 10.0), fixed(60.0, 10.0)]).spacing(10.0),
    );
    tree.layout(window(400.0, 400.0));

    let row_view = container(&tree);
    assert_eq!(tree.size(row_view), Size::new(110.0, 10.0));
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

    let column_view = container(&tree);
    assert_eq!(
        tree.offset(child(&tree, column_view, 0)),
        Point::new(60.0, 0.0)
    );
    assert_eq!(
        tree.offset(child(&tree, column_view, 1)),
        Point::new(0.0, 10.0)
    );
}

// ---------------------------------------------------------------------------
// Grid
// ---------------------------------------------------------------------------

#[test]
fn grid_splits_fractional_columns_evenly() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        grid([fixed(10.0, 10.0), fixed(10.0, 10.0), fixed(10.0, 10.0)])
            .cols(repeat(3, Track::fr(1.0)))
            .rows([Track::fixed(20.0)]),
    );
    tree.layout(BoxConstraints::tight(Size::new(300.0, 20.0)));

    let g = container(&tree);
    for (i, x) in [0.0_f32, 100.0, 200.0].into_iter().enumerate() {
        let cell = child(&tree, g, i);
        assert_eq!(tree.offset(cell).x, x, "column {i}");
        assert_eq!(tree.size(cell), Size::new(100.0, 20.0));
    }
}

#[test]
fn grid_gap_reduces_the_track_width() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        grid([fixed(10.0, 10.0), fixed(10.0, 10.0)])
            .cols(repeat(2, Track::fr(1.0)))
            .rows([Track::fixed(10.0)])
            .spacing(20.0),
    );
    tree.layout(BoxConstraints::tight(Size::new(220.0, 10.0)));
    let g = container(&tree);
    assert_eq!(tree.size(child(&tree, g, 0)).width, 100.0);
    assert_eq!(tree.offset(child(&tree, g, 1)).x, 120.0);
}

#[test]
fn grid_respects_explicit_placement() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        grid([
            View::from(item(fixed(10.0, 10.0)).grid_column(GridSpan::between(2, 3))),
            View::from(item(fixed(10.0, 10.0)).grid_column(GridSpan::between(1, 2))),
        ])
        .cols(repeat(2, Track::fixed(50.0)))
        .rows([Track::fixed(10.0)]),
    );
    tree.layout(BoxConstraints::tight(Size::new(100.0, 10.0)));

    let g = container(&tree);
    // The child order in the tree is unchanged; what moves is their boxes.
    assert_eq!(tree.offset(child(&tree, g, 0)).x, 50.0);
    assert_eq!(tree.offset(child(&tree, g, 1)).x, 0.0);
}

#[test]
fn grid_span_covers_several_columns() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        grid([View::from(
            item(fixed(10.0, 10.0)).grid_column(GridSpan::span(2)),
        )])
        .cols(repeat(2, Track::fixed(50.0)))
        .rows([Track::fixed(10.0)]),
    );
    tree.layout(BoxConstraints::tight(Size::new(100.0, 10.0)));
    assert_eq!(tree.size(child(&tree, container(&tree), 0)).width, 100.0);
}

#[test]
fn an_auto_grid_track_is_the_size_of_its_content() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        grid([fixed(30.0, 10.0), fixed(70.0, 10.0)])
            .cols([Track::AUTO, Track::AUTO])
            .rows([Track::AUTO]),
    );
    let size = tree.layout(window(400.0, 400.0));
    assert_eq!(size, Size::new(100.0, 10.0));
}

// ---------------------------------------------------------------------------
// The measure-function leaf — the door text comes in through
// ---------------------------------------------------------------------------

#[test]
fn a_measured_leaf_is_called_with_the_width_from_taffy() {
    let visible: Rc<Cell<f32>> = Rc::new(Cell::new(f32::NAN));
    let note_down = Rc::clone(&visible);
    let measure = move |c: BoxConstraints| {
        note_down.set(c.max_width);
        Size::new(c.max_width.min(50.0), 12.0)
    };

    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        row([View::from(expanded(measured(measure).label("content")))]),
    );
    tree.layout(BoxConstraints::tight(Size::new(200.0, 12.0)));

    let leaf = child(&tree, child(&tree, container(&tree), 0), 0);
    assert!(
        visible.get().is_finite(),
        "the measure function must receive a finite width from taffy"
    );
    // Under `expanded` the child's size really is dictated by the container, so
    // its measured result (50) is stretched to the box it was given. What this
    // test proves is that the measure function really was called with a width
    // from Taffy.
    assert_eq!(tree.size(leaf), Size::new(200.0, 12.0));
}

#[test]
fn real_text_measurement_flows_through_flex() {
    // The most important test in this file: `silka-text` really is used as
    // Taffy's measure-function leaf (§3.4), not just in theory.
    let engine = Rc::new(RefCell::new(TextEngine::bundled_only()));
    let style = TextStyle::new().size(17.0);
    let sentence = "Hello earth from silka";

    let measure_text = {
        let engine = Rc::clone(&engine);
        let style = style.clone();
        move |c: BoxConstraints| {
            engine
                .borrow_mut()
                .measure(sentence, &style, TextConstraints::width(c.max_width))
                .size
        }
    };

    // The text's natural size, as a reference point.
    let natural = engine
        .borrow_mut()
        .measure(sentence, &style, TextConstraints::UNBOUNDED)
        .size;
    assert!(
        natural.width > 0.0,
        "the bundled font must produce real text"
    );

    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        row([
            View::from(fixed(40.0, 10.0)),
            View::from(measured(measure_text).label(sentence)),
        ])
        .spacing(8.0),
    );
    let size = tree.layout(window(4000.0, 400.0));

    let text = child(&tree, container(&tree), 1);
    assert_eq!(
        tree.size(text).width,
        natural.width,
        "flex must use the measured text width, not a guess"
    );
    assert_eq!(size.width, 40.0 + 8.0 + natural.width);
    assert_eq!(tree.offset(text).x, 48.0);
}

#[test]
fn text_in_a_narrow_column_wraps_through_measure() {
    let engine = Rc::new(RefCell::new(TextEngine::bundled_only()));
    let style = TextStyle::new().size(17.0);
    let sentence = "A long sentence that must wrap when its column is narrow";

    let measure_text = {
        let engine = Rc::clone(&engine);
        let style = style.clone();
        move |c: BoxConstraints| {
            engine
                .borrow_mut()
                .measure(sentence, &style, TextConstraints::width(c.max_width))
                .size
        }
    };
    let one_row = engine
        .borrow_mut()
        .measure(sentence, &style, TextConstraints::UNBOUNDED)
        .size;

    let mut tree = RenderTree::new();
    reconcile(&mut tree, column([measured(measure_text)]));
    tree.layout(BoxConstraints::tight(Size::new(120.0, 400.0)));

    let text = child(&tree, container(&tree), 0);
    assert!(tree.size(text).width <= 120.0);
    assert!(
        tree.size(text).height > one_row.height,
        "wrapped text must be taller than one line"
    );
}

// ---------------------------------------------------------------------------
// The join to the dirty/boundary engine
// ---------------------------------------------------------------------------

#[test]
fn a_child_size_change_propagates_up_to_the_container() {
    // A flex child receives tight constraints derived from measuring itself. If
    // that were treated as an ordinary relayout boundary, content changes would
    // never reach its container and layout would freeze silently.
    let mut tree = RenderTree::new();
    reconcile(&mut tree, row([fixed(40.0, 10.0), fixed(20.0, 10.0)]));
    tree.layout(window(400.0, 400.0));
    let row_view = container(&tree);
    assert_eq!(tree.size(row_view).width, 60.0);

    let leaf = child(&tree, row_view, 0);
    assert!(
        !tree.is_relayout_boundary(leaf),
        "tight from its own measurement is not a boundary"
    );

    reconcile(&mut tree, row([fixed(140.0, 10.0), fixed(20.0, 10.0)]));
    assert!(tree.needs_layout(tree.root()), "propagates to the root");
    tree.perform_layout(window(400.0, 400.0));
    assert_eq!(tree.size(row_view).width, 160.0);
}

#[test]
fn the_viewport_still_stops_propagation_inside_flex() {
    let build = |height: f32| -> View {
        View::from(column([
            View::from(constrained(
                BoxConstraints::tight(Size::new(200.0, 150.0)),
                viewport(column([fixed(50.0, height)])),
            )),
            View::from(fixed(20.0, 20.0)),
        ]))
    };

    let mut tree = RenderTree::new();
    reconcile(&mut tree, build(100.0));
    tree.layout(BoxConstraints::tight(Size::new(200.0, 300.0)));

    let outer = container(&tree);
    let vp = child(&tree, child(&tree, outer, 0), 0);
    let inner = child(&tree, vp, 0);
    let before = (
        tree.layout_count(tree.root()),
        tree.layout_count(outer),
        tree.layout_count(inner),
    );

    reconcile(&mut tree, build(900.0));
    tree.flush_layout();

    assert_eq!(
        tree.layout_count(tree.root()),
        before.0,
        "the root is not included"
    );
    assert_eq!(
        tree.layout_count(outer),
        before.1,
        "the outer column is not included"
    );
    assert_eq!(tree.layout_count(inner), before.2 + 1);
    assert_eq!(tree.size(inner).height, 900.0);
    assert_eq!(tree.size(vp), Size::new(200.0, 150.0));
}

#[test]
fn an_equal_container_style_marks_nothing() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, row([fixed(10.0, 10.0)]).spacing(4.0));
    tree.layout(window(400.0, 400.0));
    tree.take_dirty();

    let stat = reconcile(&mut tree, row([fixed(10.0, 10.0)]).spacing(4.0));
    assert!(stat.is_noop(), "identical props = zero work");
    assert_eq!(tree.take_dirty(), crate::scheduler::Dirty::NONE);
}

#[test]
fn adding_a_child_rebuilds_the_taffy_slots() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, row([fixed(10.0, 10.0)]));
    tree.layout(window(400.0, 400.0));
    let row_view = container(&tree);
    assert_eq!(
        tree.node_ref::<TaffyBox>(row_view)
            .map(TaffyBox::slot_count),
        Some(1)
    );

    reconcile(
        &mut tree,
        row([fixed(10.0, 10.0), fixed(10.0, 10.0), fixed(10.0, 10.0)]),
    );
    tree.perform_layout(window(400.0, 400.0));
    assert_eq!(
        tree.node_ref::<TaffyBox>(row_view)
            .map(TaffyBox::slot_count),
        Some(3)
    );
    assert_eq!(tree.size(row_view).width, 30.0);
}

#[test]
fn a_flex_container_is_still_read_as_a_group_by_a11y() {
    use crate::access::AccessRole;

    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        row([View::from(expanded(fixed(10.0, 10.0).label("Title")))]),
    );
    tree.layout(BoxConstraints::tight(Size::new(100.0, 10.0)));

    let sample_tree = tree.access_tree(None);
    assert!(
        sample_tree.find_role(AccessRole::Group).is_some(),
        "row/column is a meaningful grouping"
    );
    // The item wrapper is purely structural: it is filtered out and its label
    // rises in its place.
    assert!(sample_tree.find_label("Title").is_some());
}

// ---------------------------------------------------------------------------
// Measurement reuse
// ---------------------------------------------------------------------------

/// `depth` flex containers inside each other, alternating axis, around a leaf
/// that wraps like text: the narrower it is, the taller it gets.
fn nested(depth: usize, area: f32) -> View {
    if depth == 0 {
        return measured(move |c: BoxConstraints| {
            let width = c.max_width.min(area / 10.0).max(1.0);
            Size::new(width, area / width)
        })
        .into();
    }
    let inner = nested(depth - 1, area);
    let side = View::from(fixed(6.0, 6.0));
    if depth.is_multiple_of(2) {
        column([inner, side]).spacing(2.0).into()
    } else {
        row([View::from(expanded(inner)), side]).into()
    }
}

/// Every node's size and offset, in tree order.
fn geometry(tree: &RenderTree) -> Vec<(Size, Point)> {
    fn walk(tree: &RenderTree, id: NodeId, out: &mut Vec<(Size, Point)>) {
        out.push((tree.size(id), tree.offset(id)));
        for child in tree.children(id) {
            walk(tree, *child, out);
        }
    }
    let mut out = Vec::new();
    walk(tree, tree.root(), &mut out);
    out
}

/// Without reuse every level multiplies the work of the one below it, and
/// twelve levels are enough to run into the millions.
#[test]
fn nested_flex_layout_does_not_grow_exponentially() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, nested(12, 4000.0));
    tree.layout(window(300.0, 800.0));

    let mut leaf = tree.root();
    while let Some(child) = tree.children(leaf).first() {
        leaf = *child;
    }
    let runs = tree.layout_count(leaf);
    assert!(runs <= 60, "the innermost leaf was laid out {runs} times");
}

#[test]
fn reused_measurements_give_the_same_geometry() {
    let mut reused = RenderTree::new();
    let mut full = RenderTree::new();
    full.set_measure_cache(false);
    for (area, w, h) in [
        (4000.0, 300.0, 800.0),
        (4000.0, 180.0, 800.0),
        (900.0, 180.0, 800.0),
        (900.0, 300.0, 200.0),
        (4000.0, 300.0, 800.0),
    ] {
        for tree in [&mut reused, &mut full] {
            reconcile(tree, nested(5, area));
            tree.perform_layout(BoxConstraints::tight(Size::new(w, h)));
        }
        assert_eq!(geometry(&reused), geometry(&full), "area {area}, {w}x{h}");
    }
}

/// A relayout boundary stops the relayout, but what its ancestors remember
/// about **other** constraints is out of date all the same.
#[test]
fn a_change_behind_a_boundary_forgets_the_ancestors_measurements() {
    let build = |height: f32| {
        column([
            View::from(pad(
                Insets::all(4.0),
                constrained(
                    BoxConstraints::new(0.0, 100.0, 0.0, f32::INFINITY),
                    column([fixed(40.0, height)]),
                ),
            )),
            View::from(fixed(10.0, 10.0)),
        ])
    };
    let mut tree = RenderTree::new();
    reconcile(&mut tree, build(20.0));
    tree.perform_layout(window(200.0, 400.0));
    reconcile(&mut tree, build(90.0));
    tree.perform_layout(window(200.0, 400.0));
    tree.perform_layout(window(210.0, 400.0));

    let mut fresh = RenderTree::new();
    reconcile(&mut fresh, build(90.0));
    fresh.perform_layout(window(210.0, 400.0));
    assert_eq!(geometry(&tree), geometry(&fresh));
}
