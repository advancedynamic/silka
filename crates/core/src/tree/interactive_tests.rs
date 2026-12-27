//! **The proof for AUDIT P-2**: interaction states on the utility system
//! transition through a spring, not by cutting.
//!
//! What is asserted here is behaviour a reader can check against REKOMENDASI
//! §2.6 discipline #2 and §3.5:
//!
//! 1. a hover produces **in-between values** — colours that belong to neither
//!    the resting nor the hovered palette — before it arrives;
//! 2. it does arrive, and the tree then **stops asking for frames**;
//! 3. reversing mid-transition **retargets** instead of restarting, so the
//!    velocity is carried across;
//! 4. reduced motion lands on the value in one step and schedules nothing,
//!    while the decorative part of the state (the scale) never happens at all.

use std::time::Duration;

use silka_paint::{Color, Point, Size};

use crate::animation::{Motion, Tick};
use crate::input::{Event, InputRouter, PointerButton, PointerEvent, PointerPhase};
use crate::scheduler::Dirty;
use crate::view::{fixed, interactive, reconcile, View};

use super::{BoxConstraints, Interactive, NodeId, RenderTree};

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

const IDLE: Color = Color::srgba(0.2, 0.2, 0.2, 1.0);
const HOVER: Color = Color::srgba(0.8, 0.8, 0.8, 1.0);

fn ms(v: u64) -> Duration {
    Duration::from_millis(v)
}

fn sample_tree(view: impl Into<View>) -> RenderTree {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, view);
    tree.layout(BoxConstraints::loose(Size::new(200.0, 100.0)));
    tree
}

fn card() -> View {
    interactive(fixed(120.0, 44.0))
        .label("Card")
        .background(IDLE)
        .hover_background(HOVER)
        .into()
}

fn node(tree: &RenderTree) -> &Interactive {
    tree.node_ref::<Interactive>(id(tree)).expect("card node")
}

fn id(tree: &RenderTree) -> NodeId {
    tree.children(tree.root())[0]
}

fn background(tree: &RenderTree) -> Color {
    node(tree).current_decoration().background
}

fn motion(pos: Point, time: Duration) -> Event {
    Event::Pointer(PointerEvent::new(PointerPhase::Move, pos, time))
}

fn press(pos: Point, time: Duration) -> Event {
    let mut e = PointerEvent::new(PointerPhase::Down, pos, time).button(PointerButton::Primary);
    e.buttons.insert(PointerButton::Primary);
    Event::Pointer(e)
}

/// One frame of the tree-wide animation pass.
fn forward(tree: &mut RenderTree, motion: Motion) -> Dirty {
    tree.advance(&Tick::manual(ms(16), motion))
}

// ---------------------------------------------------------------------------
// 1 + 2: a hover is a transition, and it ends
// ---------------------------------------------------------------------------

#[test]
fn hover_transitions_through_intermediate_values_not_a_jump() {
    let mut tree = sample_tree(card());
    let mut router = InputRouter::new();

    // Resting: exactly the resting colour, nothing is moving.
    assert_eq!(background(&tree), IDLE);
    assert!(!tree.is_animating());

    router.dispatch(&mut tree, &motion(Point::new(40.0, 20.0), ms(0)));
    assert!(node(&tree).hovered);
    // The pointer arriving only re-aims the spring; not one pixel has moved
    // yet, and that is the point — the old code would already be showing the
    // hover colour here.
    assert_eq!(background(&tree), IDLE, "no frame has been advanced yet");
    assert!(tree.is_animating(), "the spring has been retargeted");

    // Several frames later there must be values *between* the two colours.
    let mut between = Vec::new();
    for _ in 0..4 {
        forward(&mut tree, Motion::Full);
        between.push(background(&tree));
    }
    for (i, c) in between.iter().enumerate() {
        assert!(
            c.r > IDLE.r && c.r < HOVER.r,
            "tick {i}: {c:?} is not an intermediate value — the transition is a hard cut"
        );
    }
    // And it really is a progression, not one jump followed by a plateau.
    for w in between.windows(2) {
        assert!(
            w[1].r > w[0].r,
            "the value must rise monotonically toward the target"
        );
    }

    // It settles, and once settled the tree stops asking for frames (§3.5).
    let mut frame = 0;
    while tree.is_animating() {
        forward(&mut tree, Motion::Full);
        frame += 1;
        assert!(frame < 600, "the hover spring never finishes");
    }
    assert_eq!(background(&tree), HOVER);
    assert_eq!(
        forward(&mut tree, Motion::Full),
        Dirty::NONE,
        "a settled tree requests no more frames"
    );
    assert!(
        frame > 3,
        "the transition must take several frames, not one"
    );
}

#[test]
fn advance_requests_the_next_frame_then_stops() {
    let mut tree = sample_tree(card());
    let mut router = InputRouter::new();
    router.dispatch(&mut tree, &motion(Point::new(40.0, 20.0), ms(0)));

    let d = forward(&mut tree, Motion::Full);
    assert!(
        d.contains(Dirty::PAINT),
        "the color changed, so it must repaint"
    );
    assert!(
        d.contains(Dirty::ANIMATION),
        "the spring is not finished, so it must schedule the next frame"
    );

    while tree.is_animating() {
        forward(&mut tree, Motion::Full);
    }
    assert!(!forward(&mut tree, Motion::Full).contains(Dirty::ANIMATION));
}

// ---------------------------------------------------------------------------
// 3: retarget carries velocity
// ---------------------------------------------------------------------------

#[test]
fn leaving_midway_retargets_while_carrying_velocity() {
    let mut tree = sample_tree(card());
    let mut router = InputRouter::new();

    router.dispatch(&mut tree, &motion(Point::new(40.0, 20.0), ms(0)));
    for _ in 0..3 {
        forward(&mut tree, Motion::Full);
    }
    let in_the_middle = background(&tree);
    assert!(in_the_middle.r > IDLE.r && in_the_middle.r < HOVER.r);

    // The pointer leaves while the transition is still running.
    router.dispatch(&mut tree, &motion(Point::new(190.0, 90.0), ms(48)));
    assert!(!node(&tree).hovered);

    // Velocity is still pointing *towards* the hover colour, so the very next
    // frame keeps rising for a moment before turning around: that overshoot is
    // the evidence the animation was retargeted and not restarted from scratch.
    forward(&mut tree, Motion::Full);
    let after = background(&tree);
    assert!(
        after.r > in_the_middle.r,
        "velocity must be carried over: {after:?} vs {in_the_middle:?}"
    );

    while tree.is_animating() {
        forward(&mut tree, Motion::Full);
    }
    assert_eq!(background(&tree), IDLE, "finally back to the resting color");
}

// ---------------------------------------------------------------------------
// 4: reduced motion
// ---------------------------------------------------------------------------

#[test]
fn reduced_motion_goes_straight_to_the_final_value_without_a_frame() {
    let mut tree = sample_tree(card());
    let mut router = InputRouter::new();
    router.dispatch(&mut tree, &motion(Point::new(40.0, 20.0), ms(0)));

    // A single frame is enough: with `dt` this large the closed-form solution
    // of a bounce-free spring is already inside the tolerance, so the value
    // lands and nothing further is scheduled.
    let d = forward(&mut tree, Motion::Reduced);
    assert_eq!(background(&tree), HOVER, "reduced motion lands immediately");
    assert!(d.contains(Dirty::PAINT));
    assert!(
        !d.contains(Dirty::ANIMATION),
        "must not keep scheduling frames"
    );
    assert!(!tree.is_animating());
    assert_eq!(forward(&mut tree, Motion::Reduced), Dirty::NONE);
}

#[test]
fn reduced_motion_drops_the_scale_but_keeps_the_color() {
    let mut tree = sample_tree(
        interactive(fixed(120.0, 44.0))
            .background(IDLE)
            .hover_background(HOVER)
            .pressed(|s| s.bg_raw(Color::srgba(1.0, 0.0, 0.0, 1.0)).scale(0.9)),
    );
    let mut router = InputRouter::new();
    router.dispatch(&mut tree, &motion(Point::new(40.0, 20.0), ms(0)));
    router.dispatch(&mut tree, &press(Point::new(40.0, 20.0), ms(8)));
    assert!(node(&tree).pressed);

    // Decorative: gone entirely, not merely fast.
    for _ in 0..5 {
        forward(&mut tree, Motion::Reduced);
        assert_eq!(
            node(&tree).scale_now(),
            1.0,
            "decorative scale must not happen at all"
        );
    }
    // Essential: the colour that says "you are pressing this" still arrives.
    assert_eq!(background(&tree), Color::srgba(1.0, 0.0, 0.0, 1.0));

    // With full motion the same press does scale the drawn box.
    let mut full = sample_tree(
        interactive(fixed(120.0, 44.0))
            .background(IDLE)
            .pressed(|s| s.scale(0.9)),
    );
    let mut router = InputRouter::new();
    router.dispatch(&mut full, &motion(Point::new(40.0, 20.0), ms(0)));
    router.dispatch(&mut full, &press(Point::new(40.0, 20.0), ms(8)));
    forward(&mut full, Motion::Full);
    forward(&mut full, Motion::Full);
    let s = node(&full).scale_now();
    assert!(s < 1.0 && s > 0.9, "the scale is moving toward 0.9: {s}");
}

// ---------------------------------------------------------------------------
// The focus ring is a transition too
// ---------------------------------------------------------------------------

#[test]
fn the_focus_ring_grows_through_a_spring() {
    let mut tree = sample_tree(
        interactive(fixed(120.0, 44.0))
            .background(IDLE)
            .focus_ring(2.0, Color::srgba(0.0, 0.5, 1.0, 1.0)),
    );
    let mut router = InputRouter::new();
    assert_eq!(node(&tree).focus_progress(), 0.0);

    router.dispatch(&mut tree, &press(Point::new(40.0, 20.0), ms(0)));
    assert!(node(&tree).focused);
    assert_eq!(node(&tree).focus_progress(), 0.0, "no frame yet");

    forward(&mut tree, Motion::Full);
    let t = node(&tree).focus_progress();
    assert!(t > 0.0 && t < 1.0, "the ring must grow, not pop in: {t}");

    while tree.is_animating() {
        forward(&mut tree, Motion::Full);
    }
    assert_eq!(node(&tree).focus_progress(), 1.0);
}

// ---------------------------------------------------------------------------
// The system owns the spring, not the widget
// ---------------------------------------------------------------------------

#[test]
fn a_new_node_starts_at_rest_without_an_entry_animation() {
    let tree = sample_tree(card());
    assert_eq!(background(&tree), IDLE);
    assert!(!tree.is_animating(), "a new card must not fade in");
}

#[test]
fn settle_motion_finishes_everything_at_once() {
    let mut tree = sample_tree(card());
    let mut router = InputRouter::new();
    router.dispatch(&mut tree, &motion(Point::new(40.0, 20.0), ms(0)));
    forward(&mut tree, Motion::Full);
    assert!(tree.is_animating());

    tree.settle_motion();
    assert!(!tree.is_animating());
    assert_eq!(background(&tree), HOVER);
}

#[test]
fn state_styles_stack_hover_then_focus_then_press() {
    let press_color = Color::srgba(1.0, 0.0, 0.0, 1.0);
    let mut tree = sample_tree(
        interactive(fixed(120.0, 44.0))
            .background(IDLE)
            .hover(|s| s.bg_raw(HOVER))
            .pressed(|s| s.bg_raw(press_color)),
    );
    let mut router = InputRouter::new();

    router.dispatch(&mut tree, &motion(Point::new(40.0, 20.0), ms(0)));
    assert_eq!(node(&tree).target_decoration().background, HOVER);

    router.dispatch(&mut tree, &press(Point::new(40.0, 20.0), ms(8)));
    assert_eq!(
        node(&tree).target_decoration().background,
        press_color,
        "press wins over hover"
    );
}

/// The whole loop as an application sees it: hover → the app keeps scheduling
/// frames → the transition finishes → the app goes idle and the GPU sleeps.
#[test]
fn the_app_schedules_frames_until_the_transition_ends_then_rests() {
    use std::time::{Duration as D, Instant};

    use crate::app::app;

    let mut ui = app(|_cx| {
        interactive(fixed(120.0, 44.0))
            .background(IDLE)
            .hover_background(HOVER)
            .into()
    })
    .sized(200.0, 100.0);
    ui.frame();
    assert!(ui.is_idle(), "the page is at rest before it is touched");

    ui.dispatch(&motion(Point::new(40.0, 20.0), ms(0)));
    assert!(!ui.is_idle(), "hover wakes the scheduler");

    let mut time = Instant::now();
    let mut frame = 0;
    while !ui.is_idle() {
        time += D::from_micros(8_333); // 120 Hz, from the display link
        ui.advance_animations_at(time);
        ui.frame();
        frame += 1;
        assert!(frame < 600, "the application never comes back to rest");
    }
    assert!(frame > 3, "a transition, not a single frame");
    let id = ui.tree().children(ui.tree().root())[0];
    assert_eq!(
        ui.tree()
            .node_ref::<Interactive>(id)
            .expect("card node")
            .current_decoration()
            .background,
        HOVER
    );
}

#[test]
fn disabled_uses_its_own_style_and_ignores_hover() {
    let dimmed = Color::srgba(0.5, 0.5, 0.5, 1.0);
    let mut tree = sample_tree(
        interactive(fixed(120.0, 44.0))
            .background(IDLE)
            .hover(|s| s.bg_raw(HOVER))
            .disabled_style(|s| s.bg_raw(dimmed))
            .disabled(true),
    );
    let mut router = InputRouter::new();
    router.dispatch(&mut tree, &motion(Point::new(40.0, 20.0), ms(0)));
    assert_eq!(node(&tree).target_decoration().background, dimmed);
    assert_eq!(
        background(&tree),
        dimmed,
        "already in position since it was built"
    );
}
