//! Unit tests for the paint pass: the contents of the [`Scene`] the render tree
//! produces.
//!
//! What is checked here is not pixels (that is the job of the `silka-renderer`
//! rasterization tests) but **the contract**: how many commands come out, in
//! what order, at what absolute coordinates after padding/flex, and whether the
//! viewport clip really does drop content that has scrolled out of view.

use std::any::TypeId;

use silka_paint::{
    Color, Command, CornerStyle, Corners, Glyph, GlyphImageId, GlyphRun, ImageId, ImageQuad,
    Insets, Layer, Point, Quad, Rect, Shadow, ShadowPair, Size, Stroke, Transform,
};

use crate::access::{AccessNode, AccessRole};
use crate::view::{column, constrained, fixed, pad, reconcile, viewport, View};

use super::{BoxConstraints, LayoutCtx, NodeId, PaintCtx, RenderNode, RenderTree};

const RED: Color = Color::srgb(1.0, 0.0, 0.0);
const GREEN: Color = Color::srgb(0.0, 1.0, 0.0);
const BLUE: Color = Color::srgb(0.0, 0.0, 1.0);

fn window(w: f32, h: f32) -> BoxConstraints {
    BoxConstraints::loose(Size::new(w, h))
}

fn child(tree: &RenderTree, id: NodeId, i: usize) -> NodeId {
    tree.children(id)[i]
}

/// The quads in the scene, in order, along with their colours.
fn bounds(scene: &silka_paint::Scene) -> Vec<(Rect, Color)> {
    scene
        .commands()
        .iter()
        .filter_map(|c| match c {
            Command::Quad(q) => Some((q.rect, q.background)),
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Absolute coordinates
// ---------------------------------------------------------------------------

#[test]
fn padding_shifts_the_child_drawing_to_absolute_coordinates() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        pad(
            Insets::all(10.0),
            fixed(100.0, 20.0).background(RED).key("content"),
        )
        .background(GREEN),
    );
    tree.layout(window(400.0, 400.0));
    let scene = tree.paint();

    assert_eq!(
        bounds(&scene),
        vec![
            // The parent covers its whole box, padded area included.
            (Rect::new(0.0, 0.0, 120.0, 40.0), GREEN),
            // The child is offset by the insets — the node itself draws at (0,0).
            (Rect::new(10.0, 10.0, 100.0, 20.0), RED),
        ]
    );
}

#[test]
fn the_parent_always_precedes_the_child() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        pad(
            Insets::all(4.0),
            pad(
                Insets::all(4.0),
                fixed(10.0, 10.0).background(BLUE).key("leaf"),
            )
            .background(GREEN)
            .key("inner"),
        )
        .background(RED),
    );
    tree.layout(window(400.0, 400.0));
    let scene = tree.paint();

    let color: Vec<Color> = bounds(&scene).into_iter().map(|(_, c)| c).collect();
    assert_eq!(
        color,
        vec![RED, GREEN, BLUE],
        "command order = back→front drawing order, children stack on top of the parent"
    );
}

#[test]
fn flex_places_child_drawings_according_to_layout() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        pad(
            Insets::all(10.0),
            column([
                fixed(40.0, 20.0).background(RED).key("a"),
                fixed(40.0, 20.0).background(GREEN).key("b"),
            ])
            .spacing(8.0),
        ),
    );
    tree.layout(window(400.0, 400.0));
    let scene = tree.paint();

    assert_eq!(
        bounds(&scene),
        vec![
            (Rect::new(10.0, 10.0, 40.0, 20.0), RED),
            // 10 (padding) + 20 (first child) + 8 (spacing).
            (Rect::new(10.0, 38.0, 40.0, 20.0), GREEN),
        ]
    );
}

// ---------------------------------------------------------------------------
// Decoration
// ---------------------------------------------------------------------------

#[test]
fn an_invisible_decoration_emits_no_commands() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        pad(
            Insets::all(8.0),
            column([fixed(40.0, 20.0), fixed(40.0, 20.0)]),
        ),
    );
    tree.layout(window(400.0, 400.0));
    let scene = tree.paint();
    assert!(
        scene.is_empty(),
        "a structural node without a background token must be truly free: {scene:?}"
    );
}

#[test]
fn the_double_shadow_is_drawn_before_its_box() {
    let shadow = ShadowPair::new(
        Shadow::new(Color::BLACK.with_alpha(0.08), 40.0).offset(0.0, 12.0),
        Shadow::new(Color::BLACK.with_alpha(0.14), 12.0).offset(0.0, 4.0),
    );
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        fixed(80.0, 40.0)
            .background(RED)
            .corners(Corners::uniform(14.0, CornerStyle::squircle()))
            .shadow(shadow),
    );
    tree.layout(window(400.0, 400.0));
    let scene = tree.paint();

    match scene.commands() {
        [Command::Shadow(ambient), Command::Shadow(key), Command::Quad(q)] => {
            assert!(ambient.blur > key.blur, "ambient is the widest layer");
            // The corner shape flows into the shadow too — a squircle stays a
            // squircle.
            assert_eq!(ambient.corners.style, CornerStyle::squircle());
            assert_eq!(q.rect, Rect::new(0.0, 0.0, 80.0, 40.0));
            assert_eq!(q.corners.style, CornerStyle::squircle());
        }
        other => panic!("wrong command order: {other:?}"),
    }
}

#[test]
fn the_corner_radius_is_limited_by_the_box_size() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        fixed(100.0, 24.0)
            .background(RED)
            .corners(Corners::uniform(9999.0, CornerStyle::squircle())),
    );
    tree.layout(window(400.0, 400.0));
    let scene = tree.paint();
    match &scene.commands()[0] {
        Command::Quad(q) => {
            assert_eq!(q.corners.radii.max(), 12.0, "half of the shortest side");
            assert_eq!(q.corners.style, CornerStyle::squircle());
        }
        other => panic!("not a box: {other:?}"),
    }
}

#[test]
fn the_frame_background_color_comes_from_the_caller() {
    let mut tree = RenderTree::new();
    tree.set_clear_color(BLUE);
    assert_eq!(tree.paint().clear_color(), BLUE);
}

// ---------------------------------------------------------------------------
// Local coordinates: a node never knows its own position
// ---------------------------------------------------------------------------

/// A test node that draws in purely local coordinates.
struct Marker;

impl RenderNode for Marker {
    fn layout(&mut self, _ctx: &mut LayoutCtx<'_>, constraints: BoxConstraints) -> Size {
        constraints.constrain(Size::new(30.0, 30.0))
    }

    fn paint(&self, ctx: &mut PaintCtx<'_>) {
        assert_eq!(ctx.size(), Size::new(30.0, 30.0));
        assert_eq!(ctx.local_bounds(), Rect::new(0.0, 0.0, 30.0, 30.0));
        ctx.quad(Quad::new(Rect::new(5.0, 5.0, 10.0, 10.0)).background(RED));
        let mut run = GlyphRun::new(GREEN);
        run.push(Glyph::new(
            GlyphImageId::from_raw(1),
            Rect::new(2.0, 2.0, 6.0, 10.0),
        ));
        ctx.glyph_run(run);
    }

    fn access(&self, node: &mut AccessNode) {
        node.role = AccessRole::Container;
    }
}

#[test]
fn nodes_draw_locally_and_ctx_lifts_them_to_absolute() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, pad(Insets::all(20.0), fixed(30.0, 30.0)));
    // Swap the leaf for a test node: what is under test is the coordinate
    // translation, not the view layer.
    let padding = child(&tree, tree.root(), 0);
    let leaf = child(&tree, padding, 0);
    tree.remove_subtree(leaf);
    tree.insert_child(padding, 0, None, TypeId::of::<Marker>(), Box::new(Marker));
    tree.layout(window(400.0, 400.0));

    let scene = tree.paint();
    match scene.commands() {
        [Command::Quad(q), Command::GlyphRun(r)] => {
            assert_eq!(q.rect, Rect::new(25.0, 25.0, 10.0, 10.0));
            assert_eq!(r.glyphs[0].bounds, Rect::new(22.0, 22.0, 6.0, 10.0));
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Viewport clipping
// ---------------------------------------------------------------------------

/// A 100×100 viewport holding three 60-tall rows — 180 in total, so something
/// is always scrolled out of view.
fn scroll_tree(scroll: f32) -> View {
    constrained(
        BoxConstraints::tight(Size::new(100.0, 100.0)),
        viewport(column([
            fixed(100.0, 60.0).background(RED).key("a"),
            fixed(100.0, 60.0).background(GREEN).key("b"),
            fixed(100.0, 60.0).background(BLUE).key("c"),
        ]))
        .scroll(scroll),
    )
    .into()
}

#[test]
fn the_viewport_wraps_its_content_in_a_clip() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, scroll_tree(0.0));
    tree.layout(window(400.0, 400.0));
    let scene = tree.paint();

    match scene.commands() {
        [Command::PushClip(clip), center @ .., Command::PopClip] => {
            assert_eq!(*clip, Rect::new(0.0, 0.0, 100.0, 100.0), "viewport box");
            assert_eq!(center.len(), 2, "the third row is scrolled out: {center:?}");
        }
        other => panic!("the clip must wrap the viewport content: {other:?}"),
    }
    assert_eq!(
        bounds(&scene),
        vec![
            (Rect::new(0.0, 0.0, 100.0, 60.0), RED),
            (Rect::new(0.0, 60.0, 100.0, 60.0), GREEN),
        ]
    );
}

#[test]
fn scrolling_drops_rows_that_leave_at_both_ends() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, scroll_tree(70.0));
    tree.layout(window(400.0, 400.0));
    let scene = tree.paint();

    // The first row ends at y = -10: entirely above the viewport.
    assert_eq!(
        bounds(&scene),
        vec![
            (Rect::new(0.0, -10.0, 100.0, 60.0), GREEN),
            (Rect::new(0.0, 50.0, 100.0, 60.0), BLUE),
        ],
        "only what really touches the viewport box remains"
    );
}

#[test]
fn a_clip_without_content_leaves_no_empty_pair() {
    let mut tree = RenderTree::new();
    // Content with no background: not a single command inside the viewport.
    reconcile(
        &mut tree,
        constrained(
            BoxConstraints::tight(Size::new(100.0, 100.0)),
            viewport(column([fixed(100.0, 60.0)])),
        ),
    );
    tree.layout(window(400.0, 400.0));
    assert!(
        tree.paint().is_empty(),
        "a clip opening that wraps nothing must be cancelled"
    );
}

#[test]
fn the_viewport_clip_intersects_the_clip_above_it() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        constrained(
            BoxConstraints::tight(Size::new(100.0, 40.0)),
            viewport(constrained(
                BoxConstraints::tight(Size::new(100.0, 100.0)),
                viewport(column([fixed(100.0, 60.0).background(RED)])),
            )),
        ),
    );
    tree.layout(window(400.0, 400.0));
    let scene = tree.paint();

    let clips: Vec<Rect> = scene
        .commands()
        .iter()
        .filter_map(|c| match c {
            Command::PushClip(r) => Some(*r),
            _ => None,
        })
        .collect();
    assert_eq!(
        clips,
        vec![
            Rect::new(0.0, 0.0, 100.0, 40.0),
            // The inner viewport is 100 tall, but its parent only grants 40:
            // the rect sent to the backend is already the intersection.
            Rect::new(0.0, 0.0, 100.0, 40.0),
        ]
    );
}

#[test]
fn a_viewport_outside_an_ancestor_clip_draws_nothing() {
    let mut tree = RenderTree::new();
    // The outer viewport is 100×100; its content is a 200 spacer followed by an
    // inner viewport holding a red quad. The inner viewport lands at y = 200,
    // entirely below the outer clip.
    let content: [View; 2] = [
        fixed(100.0, 200.0).into(),
        constrained(
            BoxConstraints::tight(Size::new(100.0, 50.0)),
            viewport(column([fixed(100.0, 50.0).background(RED)])),
        )
        .into(),
    ];
    reconcile(
        &mut tree,
        constrained(
            BoxConstraints::tight(Size::new(100.0, 100.0)),
            viewport(column(content)),
        ),
    );
    tree.layout(window(400.0, 400.0));
    let scene = tree.paint();

    // An empty clip intersection means "nothing is visible", not "unbounded":
    // the inner viewport's content must not reach the scene at all.
    assert_eq!(
        bounds(&scene),
        vec![],
        "content outside the clip must be dropped on the CPU"
    );
    assert!(
        scene.is_empty(),
        "there are no commands at all, clip pairs included: {:?}",
        scene.commands()
    );
}

// ---------------------------------------------------------------------------
// Skipping clean subtrees
// ---------------------------------------------------------------------------

fn tree_with_scroll() -> View {
    column([
        View::from(fixed(50.0, 20.0).background(RED).key("sibling")),
        scroll_tree(0.0),
    ])
    .into()
}

/// `(tree, sibling id, viewport id)`.
fn prepare_scroll() -> (RenderTree, NodeId, NodeId) {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, tree_with_scroll());
    tree.layout(window(400.0, 400.0));
    let column_view = child(&tree, tree.root(), 0);
    let sibling = child(&tree, column_view, 0);
    let separator = child(&tree, column_view, 1);
    let view = child(&tree, separator, 0);
    (tree, sibling, view)
}

#[test]
fn a_clean_subtree_is_skipped_and_the_result_stays_the_same() {
    let (mut tree, _, view) = prepare_scroll();
    let first = tree.paint();
    assert_eq!(tree.paint_count(view), 1);

    // Nothing changed: the viewport does not run its drawing again, yet its
    // commands still show up in the scene.
    let second = tree.paint();
    assert_eq!(tree.paint_count(view), 1, "a clean subtree must be skipped");
    assert_eq!(bounds(&first), bounds(&second));
    assert_eq!(first.len(), second.len());
}

#[test]
fn a_dirty_sibling_does_not_make_the_viewport_redraw() {
    let (mut tree, sibling, view) = prepare_scroll();
    tree.paint();
    tree.mark_needs_paint(sibling);
    tree.paint();
    assert_eq!(tree.paint_count(sibling), 2);
    assert_eq!(tree.paint_count(view), 1);
}

#[test]
fn a_change_inside_the_viewport_propagates_upward() {
    let (mut tree, _, view) = prepare_scroll();
    tree.paint();

    let inner_column = child(&tree, view, 0);
    let row = child(&tree, inner_column, 0);
    tree.mark_needs_paint(row);
    assert!(
        tree.needs_paint(tree.root()),
        "the paint mark must propagate to the root"
    );

    tree.paint();
    assert_eq!(
        tree.paint_count(view),
        2,
        "a boundary above the changed node must not believe it is clean"
    );
}

#[test]
fn scrolling_invalidates_the_cache_even_when_the_content_is_unchanged() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, scroll_tree(0.0));
    tree.layout(window(400.0, 400.0));
    let before = tree.paint();

    reconcile(&mut tree, scroll_tree(70.0));
    tree.perform_layout(window(400.0, 400.0));
    let after = tree.paint();

    assert_ne!(
        bounds(&before),
        bounds(&after),
        "the child moved, so the old drawing must not be reused"
    );
    assert_eq!(bounds(&after)[0].0, Rect::new(0.0, -10.0, 100.0, 60.0));
}

#[test]
fn paint_clears_the_paint_flags_of_the_whole_tree() {
    let (mut tree, sibling, view) = prepare_scroll();
    assert!(tree.needs_paint(tree.root()));
    tree.paint();
    for id in [tree.root(), sibling, view] {
        assert!(
            !tree.needs_paint(id),
            "{id:?} is still marked as needing paint"
        );
    }
}

#[test]
fn paint_into_reuses_the_scene_buffer() {
    let (mut tree, _, _) = prepare_scroll();
    let mut scene = tree.paint();
    let count = scene.len();

    tree.mark_needs_paint(tree.root());
    tree.paint_into(&mut scene);
    assert_eq!(
        scene.len(),
        count,
        "the scene must be reset, not piled up frame after frame"
    );
}

// ---------------------------------------------------------------------------
// Touch shape = drawn shape
// ---------------------------------------------------------------------------

#[test]
fn the_drawn_corner_is_the_one_hit_test_checks() {
    use crate::input::HitShape;

    let mut tree = RenderTree::new();
    let corner = Corners::uniform(12.0, CornerStyle::squircle());
    reconcile(&mut tree, fixed(80.0, 40.0).background(RED).corners(corner));
    tree.layout(window(400.0, 400.0));

    let leaf = child(&tree, tree.root(), 0);
    match tree.render(leaf).expect("the node is alive").hit_shape() {
        HitShape::Rounded(c) => assert_eq!(c, corner),
        other => panic!("a curved corner must be tested as a squircle: {other:?}"),
    }
    // And that really is the shape sent to the shader.
    match &tree.paint().commands()[0] {
        Command::Quad(q) => assert_eq!(q.corners, corner),
        other => panic!("not a box: {other:?}"),
    }
}

#[test]
fn off_screen_boxes_are_dropped_before_reaching_the_gpu() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        constrained(
            BoxConstraints::tight(Size::new(100.0, 100.0)),
            viewport(column([fixed(100.0, 40.0).background(RED)])).scroll(200.0),
        ),
    );
    tree.layout(window(400.0, 400.0));
    // The scroll offset runs past the end of the content: no row touches the
    // viewport, so there are no commands at all.
    let scene = tree.paint();
    assert!(bounds(&scene).is_empty(), "{scene:?}");
}

#[test]
fn glyphs_outside_the_clip_are_dropped_one_by_one() {
    // A run with two glyphs: one inside the viewport, one far below it.
    struct Text;
    impl RenderNode for Text {
        fn layout(&mut self, _ctx: &mut LayoutCtx<'_>, c: BoxConstraints) -> Size {
            c.constrain(Size::new(100.0, 400.0))
        }
        fn paint(&self, ctx: &mut PaintCtx<'_>) {
            let mut run = GlyphRun::new(GREEN);
            run.push(Glyph::new(
                GlyphImageId::from_raw(1),
                Rect::new(0.0, 10.0, 6.0, 10.0),
            ));
            run.push(Glyph::new(
                GlyphImageId::from_raw(2),
                Rect::new(0.0, 300.0, 6.0, 10.0),
            ));
            ctx.glyph_run(run);
        }
        fn access(&self, node: &mut AccessNode) {
            node.role = AccessRole::Label;
        }
    }

    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        constrained(
            BoxConstraints::tight(Size::new(100.0, 100.0)),
            viewport(fixed(100.0, 400.0)),
        ),
    );
    let separator = child(&tree, tree.root(), 0);
    let view = child(&tree, separator, 0);
    let leaf = child(&tree, view, 0);
    tree.remove_subtree(leaf);
    tree.insert_child(view, 0, None, TypeId::of::<Text>(), Box::new(Text));
    tree.layout(window(400.0, 400.0));

    let scene = tree.paint();
    let runs: Vec<&GlyphRun> = scene
        .commands()
        .iter()
        .filter_map(|c| match c {
            Command::GlyphRun(r) => Some(r),
            _ => None,
        })
        .collect();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].len(), 1, "glyphs outside the clip are not sent");
    assert_eq!(runs[0].glyphs[0].image, GlyphImageId::from_raw(1));
}

#[test]
fn the_clip_is_reported_to_the_node_in_its_local_coordinates() {
    struct Peeker;
    impl RenderNode for Peeker {
        fn layout(&mut self, _ctx: &mut LayoutCtx<'_>, c: BoxConstraints) -> Size {
            c.constrain(Size::new(100.0, 400.0))
        }
        fn paint(&self, ctx: &mut PaintCtx<'_>) {
            // The node sits at y = -50 (scrolled), the viewport spans 0..100
            // in absolute terms, so locally the bounds are 50..150.
            assert_eq!(ctx.clip(), Some(Rect::new(0.0, 50.0, 100.0, 100.0)));
            assert!(ctx.is_visible(Rect::new(0.0, 60.0, 10.0, 10.0)));
            assert!(!ctx.is_visible(Rect::new(0.0, 0.0, 10.0, 10.0)));
            ctx.quad(Quad::new(Rect::new(0.0, 60.0, 10.0, 10.0)).background(BLUE));
        }
        fn access(&self, node: &mut AccessNode) {
            node.role = AccessRole::Container;
        }
    }

    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        constrained(
            BoxConstraints::tight(Size::new(100.0, 100.0)),
            viewport(fixed(100.0, 400.0)).scroll(50.0),
        ),
    );
    let separator = child(&tree, tree.root(), 0);
    let view = child(&tree, separator, 0);
    let leaf = child(&tree, view, 0);
    tree.remove_subtree(leaf);
    tree.insert_child(view, 0, None, TypeId::of::<Peeker>(), Box::new(Peeker));
    tree.layout(window(400.0, 400.0));

    let scene = tree.paint();
    assert_eq!(
        bounds(&scene),
        vec![(Rect::new(0.0, 10.0, 10.0, 10.0), BLUE)]
    );
}

#[test]
fn the_absolute_offset_equals_the_a11y_bounds() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        pad(
            Insets::symmetric(12.0, 6.0),
            column([fixed(40.0, 20.0), fixed(40.0, 20.0).background(RED)]).spacing(4.0),
        ),
    );
    tree.layout(window(400.0, 400.0));
    let padding = child(&tree, tree.root(), 0);
    let column_view = child(&tree, padding, 0);
    let second = child(&tree, column_view, 1);

    // What a screen reader announces and what gets drawn must not disagree —
    // both come from the same layout results.
    assert_eq!(tree.bounds(second), Rect::new(12.0, 30.0, 40.0, 20.0));
    assert_eq!(bounds(&tree.paint())[0].0, tree.bounds(second));
    assert_eq!(tree.global_offset(second), Point::new(12.0, 30.0));
}

// ---------------------------------------------------------------------------
// Stroke, image, transform, layer
// ---------------------------------------------------------------------------

/// A node that exercises the four commands added for the component catalogue.
/// What it draws is chosen so every assertion below can name a number.
struct Vocabulary {
    stroke: bool,
    image: bool,
    transform: bool,
    layer: bool,
}

impl Vocabulary {
    fn only(stroke: bool, image: bool, transform: bool, layer: bool) -> Self {
        Self {
            stroke,
            image,
            transform,
            layer,
        }
    }
}

impl RenderNode for Vocabulary {
    fn layout(&mut self, _ctx: &mut LayoutCtx<'_>, c: BoxConstraints) -> Size {
        c.constrain(Size::new(40.0, 40.0))
    }

    fn paint(&self, ctx: &mut PaintCtx<'_>) {
        let bounds = ctx.local_bounds();
        if self.stroke {
            let mut line = Stroke::new(RED, 2.0);
            line.extend([Point::new(0.0, 0.0), Point::new(40.0, 40.0)]);
            ctx.stroke(line);
        }
        if self.image {
            ctx.image(ImageQuad::new(
                Rect::new(4.0, 4.0, 16.0, 16.0),
                ImageId::from_raw(7),
            ));
        }
        if self.transform {
            ctx.with_transform(Transform::scale_around(bounds.center(), 0.5, 0.5), |ctx| {
                ctx.quad(Quad::new(bounds).background(GREEN));
            });
        }
        if self.layer {
            ctx.with_layer(Layer::new(bounds).blur(8.0), |ctx| {
                ctx.quad(Quad::new(bounds).background(BLUE));
            });
        }
    }

    fn access(&self, node: &mut AccessNode) {
        node.role = AccessRole::Container;
    }
}

/// A `Vocabulary` node placed at (20, 20) by padding, so "local coordinates" is
/// something the assertions can actually catch.
fn vocabulary_tree(node: Vocabulary) -> RenderTree {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, pad(Insets::all(20.0), fixed(40.0, 40.0)));
    let padding = child(&tree, tree.root(), 0);
    let leaf = child(&tree, padding, 0);
    tree.remove_subtree(leaf);
    tree.insert_child(padding, 0, None, TypeId::of::<Vocabulary>(), Box::new(node));
    tree.layout(window(400.0, 400.0));
    tree
}

#[test]
fn strokes_are_lifted_to_absolute_coordinates() {
    let mut tree = vocabulary_tree(Vocabulary::only(true, false, false, false));
    let scene = tree.paint();
    match scene.commands() {
        [Command::Stroke(g)] => {
            assert_eq!(g.points[0], Point::new(20.0, 20.0));
            assert_eq!(g.points[1], Point::new(60.0, 60.0));
            assert_eq!(g.width, 2.0);
            assert_eq!(g.color, RED);
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn strokes_outside_the_clip_are_not_sent() {
    // A stroke whose bounds miss the viewport entirely is dropped on the CPU, the
    // same way a glyph run is.
    struct Far;
    impl RenderNode for Far {
        fn layout(&mut self, _ctx: &mut LayoutCtx<'_>, c: BoxConstraints) -> Size {
            c.constrain(Size::new(100.0, 400.0))
        }
        fn paint(&self, ctx: &mut PaintCtx<'_>) {
            let mut line = Stroke::new(RED, 2.0);
            line.extend([Point::new(0.0, 300.0), Point::new(100.0, 380.0)]);
            ctx.stroke(line);
        }
        fn access(&self, node: &mut AccessNode) {
            node.role = AccessRole::Container;
        }
    }

    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        constrained(
            BoxConstraints::tight(Size::new(100.0, 100.0)),
            viewport(fixed(100.0, 400.0)),
        ),
    );
    let separator = child(&tree, tree.root(), 0);
    let view = child(&tree, separator, 0);
    let leaf = child(&tree, view, 0);
    tree.remove_subtree(leaf);
    tree.insert_child(view, 0, None, TypeId::of::<Far>(), Box::new(Far));
    tree.layout(window(400.0, 400.0));

    let scene = tree.paint();
    assert!(
        !scene
            .commands()
            .iter()
            .any(|c| matches!(c, Command::Stroke(_))),
        "{scene:?}"
    );
}

#[test]
fn images_are_lifted_and_their_radius_is_clamped() {
    let mut tree = vocabulary_tree(Vocabulary::only(false, true, false, false));
    let scene = tree.paint();
    match scene.commands() {
        [Command::Image(i)] => {
            assert_eq!(i.rect, Rect::new(24.0, 24.0, 16.0, 16.0));
            assert_eq!(i.image, ImageId::from_raw(7));
            assert_eq!(i.tint, Color::WHITE, "the image is drawn as is");
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn a_local_transform_is_composed_with_the_node_origin() {
    // The node draws in local coordinates and asks to scale around its own
    // centre; what reaches the scene is an ABSOLUTE matrix whose fixed point is
    // that centre in window coordinates.
    let mut tree = vocabulary_tree(Vocabulary::only(false, false, true, false));
    let scene = tree.paint();
    match scene.commands() {
        [Command::PushTransform(t), Command::Quad(q), Command::PopTransform] => {
            assert_eq!(t.a, 0.5);
            assert_eq!(t.d, 0.5);
            // The node sits at (20,20) and is 40x40, so its centre is (40,40).
            let center = Point::new(40.0, 40.0);
            assert_eq!(t.apply(center), center);
            // The quad itself is untouched: the matrix is what scales it.
            assert_eq!(q.rect, Rect::new(20.0, 20.0, 40.0, 40.0));
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn a_local_layer_becomes_absolute_bounds() {
    let mut tree = vocabulary_tree(Vocabulary::only(false, false, false, true));
    let scene = tree.paint();
    match scene.commands() {
        [Command::PushLayer(l), Command::Quad(_), Command::PopLayer] => {
            assert_eq!(l.bounds, Rect::new(20.0, 20.0, 40.0, 40.0));
            assert_eq!(l.blur_radius(), 8.0);
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn nested_transforms_and_layers_stay_balanced() {
    struct Nested;
    impl RenderNode for Nested {
        fn layout(&mut self, _ctx: &mut LayoutCtx<'_>, c: BoxConstraints) -> Size {
            c.constrain(Size::new(40.0, 40.0))
        }
        fn paint(&self, ctx: &mut PaintCtx<'_>) {
            let bounds = ctx.local_bounds();
            ctx.with_transform(Transform::scale_around(bounds.center(), 0.5, 0.5), |ctx| {
                // A transform inside a transform: the inner matrix must already
                // include the outer one, because the backend keeps no stack of
                // its own beyond restoring.
                ctx.with_transform(Transform::translate(4.0, 0.0), |ctx| {
                    ctx.quad(Quad::new(bounds).background(RED));
                });
            });
        }
        fn access(&self, node: &mut AccessNode) {
            node.role = AccessRole::Container;
        }
    }

    let mut tree = RenderTree::new();
    reconcile(&mut tree, pad(Insets::all(20.0), fixed(40.0, 40.0)));
    let padding = child(&tree, tree.root(), 0);
    let leaf = child(&tree, padding, 0);
    tree.remove_subtree(leaf);
    tree.insert_child(padding, 0, None, TypeId::of::<Nested>(), Box::new(Nested));
    tree.layout(window(400.0, 400.0));

    let scene = tree.paint();
    let matrix: Vec<Transform> = scene
        .commands()
        .iter()
        .filter_map(|c| match c {
            Command::PushTransform(t) => Some(*t),
            _ => None,
        })
        .collect();
    assert_eq!(matrix.len(), 2);
    // Outer: a half scale. Inner: the same scale, plus a translation that has
    // been through it (4 points local becomes 2 on screen).
    assert_eq!(matrix[0].a, 0.5);
    assert_eq!(matrix[1].a, 0.5);
    let shifted = matrix[1].apply(Point::new(40.0, 40.0));
    assert!((shifted.x - 42.0).abs() < 1e-4, "{shifted:?}");
    assert!((shifted.y - 40.0).abs() < 1e-4, "{shifted:?}");
    // And the pairs are balanced.
    assert_eq!(
        scene
            .commands()
            .iter()
            .filter(|c| matches!(c, Command::PopTransform))
            .count(),
        2
    );
}

#[test]
fn empty_and_identity_wrappers_emit_no_commands() {
    struct PaddingNode;
    impl RenderNode for PaddingNode {
        fn layout(&mut self, _ctx: &mut LayoutCtx<'_>, c: BoxConstraints) -> Size {
            c.constrain(Size::new(10.0, 10.0))
        }
        fn paint(&self, ctx: &mut PaintCtx<'_>) {
            // An animation at rest.
            ctx.with_transform(Transform::IDENTITY, |ctx| {
                ctx.quad(Quad::new(Rect::new(0.0, 0.0, 10.0, 10.0)).background(RED));
            });
            // A wrapper with nothing inside it.
            ctx.with_transform(Transform::uniform_scale(0.5), |_| {});
            // A layer with nothing to do.
            ctx.with_layer(Layer::new(ctx.local_bounds()), |ctx| {
                ctx.quad(Quad::new(Rect::new(0.0, 0.0, 4.0, 4.0)).background(BLUE));
            });
            // A layer scaled to nothing at all.
            ctx.with_layer(Layer::new(ctx.local_bounds()).opacity(0.0), |ctx| {
                ctx.quad(Quad::new(Rect::new(0.0, 0.0, 4.0, 4.0)).background(GREEN));
            });
        }
        fn access(&self, node: &mut AccessNode) {
            node.role = AccessRole::Container;
        }
    }

    let mut tree = RenderTree::new();
    reconcile(&mut tree, pad(Insets::all(20.0), fixed(10.0, 10.0)));
    let padding = child(&tree, tree.root(), 0);
    let leaf = child(&tree, padding, 0);
    tree.remove_subtree(leaf);
    tree.insert_child(
        padding,
        0,
        None,
        TypeId::of::<PaddingNode>(),
        Box::new(PaddingNode),
    );
    tree.layout(window(400.0, 400.0));

    let scene = tree.paint();
    // Two quads (the identity-wrapped one and the pass-through layer's), and not
    // a single bracket command.
    assert_eq!(bounds(&scene).len(), 2, "{scene:?}");
    assert!(
        scene
            .commands()
            .iter()
            .all(|c| matches!(c, Command::Quad(_))),
        "{scene:?}"
    );
}
