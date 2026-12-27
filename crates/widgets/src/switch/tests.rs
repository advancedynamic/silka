//! `switch` tests — all of its non-visual logic, without a GPU.
//!
//! What gets proven here is the `KOMPONEN.md` Definition of Done one item at
//! a time: correct geometry in both presets, springs that can be retargeted
//! and that accept a handoff of the finger's velocity, dragging that really
//! does move the thumb, full keyboard + focus ring, the AccessKit node, the
//! 44pt hit target, dark mode, and reduced-motion.

use super::*;

use std::cell::Cell;
use std::time::Duration;

use silka_core::animation::{Motion, Tick};
use silka_core::input::{
    Event, FocusDirection, InputRouter, KeyCode, KeyEvent, PointerButton, PointerEvent,
    PointerPhase,
};
use silka_core::tree::{NodeId, RenderTree};
use silka_core::view::{reconcile, View};
use silka_paint::{Command, Scene};
use silka_theme::{Appearance, Preset};

const SPACE: Size = Size::new(400.0, 200.0);
/// 120 Hz — comes from the display link, not from a 16.6 ms constant (§3.5).
const FRAME: Duration = Duration::from_micros(8_333);

fn theme() -> Theme {
    Theme::cupertino(Appearance::Dark)
}

fn fonts() -> Fonts {
    Fonts::bundled_only()
}

fn sample_tree(view: impl Into<View>) -> RenderTree {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, view);
    tree.layout(BoxConstraints::loose(SPACE));
    tree
}

/// Rebuild the tree from a new view — mimics one `AppRuntime` frame.
fn frame(tree: &mut RenderTree, view: impl Into<View>) {
    reconcile(tree, view);
    tree.layout(BoxConstraints::loose(SPACE));
}

fn id(tree: &RenderTree) -> NodeId {
    tree.children(tree.root())[0]
}

fn node(tree: &RenderTree) -> &SwitchNode {
    tree.node_ref::<SwitchNode>(id(tree)).expect("SwitchNode")
}

/// Advance every spring in the tree until it stops; returns the frame count.
fn until_idle(tree: &mut RenderTree) -> u32 {
    let mut n = 0;
    while crate::is_animating(tree) {
        let tick = Tick::manual(FRAME, Motion::Full);
        crate::advance(tree, &tick);
        n += 1;
        assert!(n < 2_000, "the spring never settles");
    }
    n
}

/// A global point inside the track, `x` points from the node's left edge.
fn point(tree: &RenderTree, x: f32) -> Point {
    let b = tree.bounds(id(tree));
    Point::new(b.origin.x + x, b.origin.y + b.size.height * 0.5)
}

fn pointer(
    router: &mut InputRouter,
    tree: &mut RenderTree,
    phase: PointerPhase,
    p: Point,
    t: Duration,
) {
    let mut e = PointerEvent::new(phase, p, t);
    if matches!(phase, PointerPhase::Down | PointerPhase::Up) {
        e = e.button(PointerButton::Primary);
    }
    router.dispatch(tree, &Event::Pointer(e));
}

/// One full tap on the track.
fn tap(router: &mut InputRouter, tree: &mut RenderTree) {
    let p = point(tree, 10.0);
    pointer(router, tree, PointerPhase::Move, p, Duration::ZERO);
    pointer(
        router,
        tree,
        PointerPhase::Down,
        p,
        Duration::from_millis(4),
    );
    pointer(router, tree, PointerPhase::Up, p, Duration::from_millis(40));
}

fn button(router: &mut InputRouter, tree: &mut RenderTree, key: NamedKey) {
    router.dispatch(
        tree,
        &Event::Key(KeyEvent::pressed(KeyCode::Named(key), Duration::ZERO)),
    );
}

fn s_inset(theme: &Theme) -> f32 {
    SwitchStyle::from_theme(theme).inset
}

fn quads(tree: &mut RenderTree, theme: &Theme) -> Vec<silka_paint::Quad> {
    let mut scene = Scene::new(theme.color.background);
    tree.paint_into(&mut scene);
    scene
        .commands()
        .iter()
        .filter_map(|c| match c {
            Command::Quad(q) => Some(q.clone()),
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Geometry & tokens
// ---------------------------------------------------------------------------

#[test]
fn track_size_varies_by_preset_but_is_always_a_scale_multiple() {
    let cupertino = SwitchStyle::from_theme(&Theme::cupertino(Appearance::Light));
    let tailwind = SwitchStyle::from_theme(&Theme::tailwind(Appearance::Light));

    assert_eq!(cupertino.track, Size::new(52.0, 32.0), "HIG 51x31");
    assert_eq!(tailwind.track, Size::new(44.0, 24.0), "shadcn w-11 h-6");

    for s in [cupertino, tailwind] {
        // travel = width - height: the inset and the thumb's diameter cancel
        // each other out, so a thicker track does not shorten the thumb's
        // journey.
        assert_eq!(s.travel(), s.track.width - s.track.height);
        assert_eq!(s.thumb_size(), s.track.height - s.inset * 2.0);
        assert!(s.thumb_size() > 0.0 && s.travel() > 0.0);
    }
}

#[test]
fn hit_target_is_at_least_44pt_even_when_the_track_is_smaller() {
    for preset in Preset::ALL {
        let t = Theme::new(preset, Appearance::Dark);
        let tree = sample_tree(switch_only_in(&t).label("Wi-Fi"));
        let size = tree.size(id(&tree));
        assert!(
            size.height >= MIN_HIT_TARGET && size.width >= MIN_HIT_TARGET,
            "{preset:?}: the hit target is only {size:?}"
        );
        // …and the drawn track stays token-sized, centered inside that box.
        let track = node(&tree).track_rect();
        assert_eq!(track.size, SwitchStyle::from_theme(&t).track);
        assert!((track.center().y - size.height * 0.5).abs() < 1e-3);
    }
}

#[test]
fn labeled_row_is_still_as_tall_as_the_hit_target() {
    let f = fonts();
    let t = theme();
    let tree = sample_tree(switch_in(&f, &t, "Airplane mode"));
    let size = tree.size(id(&tree));
    assert!(size.height >= MIN_HIT_TARGET, "{size:?}");
    // The label widens the row, so clicking it activates the switch too.
    assert!(
        size.width > SwitchStyle::from_theme(&t).track.width + 8.0,
        "{size:?}"
    );
}

#[test]
fn thumb_moves_edge_to_edge_without_leaving_the_track() {
    let s = SwitchStyle::from_theme(&theme());
    let track = Rect::new(0.0, 0.0, s.track.width, s.track.height);
    let off = s.thumb_rect(track, 0.0, 0.0);
    let lit_up = s.thumb_rect(track, 1.0, 0.0);

    assert_eq!(off.origin.x, s.inset);
    assert!((lit_up.max_x() - (track.max_x() - s.inset)).abs() < 1e-3);
    assert_eq!(lit_up.origin.x - off.origin.x, s.travel());
    // Values outside 0..1 are clamped rather than pushing the thumb out.
    assert_eq!(s.thumb_rect(track, 5.0, 0.0), lit_up);
    assert_eq!(s.thumb_rect(track, -5.0, 0.0), off);

    // The press stretch grows away from the side it occupies — it never
    // sticks out of the track.
    let stretched_left = s.thumb_rect(track, 0.0, 6.0);
    let stretched_right = s.thumb_rect(track, 1.0, 6.0);
    assert_eq!(stretched_left.origin.x, off.origin.x);
    assert!((stretched_right.max_x() - lit_up.max_x()).abs() < 1e-3);
    assert!(stretched_right.max_x() <= track.max_x() - s.inset + 1e-3);
}

#[test]
fn colors_always_come_from_tokens_in_both_presets_and_appearances() {
    for preset in Preset::ALL {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let t = Theme::new(preset, appearance);
            let s = SwitchStyle::from_theme(&t);

            assert_eq!(s.track_for(false, false, false, false), t.color.separator);
            assert_eq!(s.track_for(true, false, false, false), t.color.accent);
            assert_eq!(s.track_for(true, false, true, false), t.color.accent_hover);
            assert_eq!(s.track_for(true, false, true, true), t.color.accent_pressed);
            assert_eq!(
                s.track_for(false, false, true, false),
                t.color.surface_hover
            );
            assert_eq!(
                s.track_for(false, false, true, true),
                t.color.surface_pressed
            );
            assert_eq!(s.thumb_for(false), t.color.on_accent);
            assert_eq!(
                s.pill.style, t.radius.style,
                "the corner geometry follows the preset"
            );

            // Disabled: the same token derivation faded toward the
            // background — not some new grey born in the widget layer.
            assert_eq!(
                s.track_for(true, true, false, false),
                t.color.accent.lerp(t.color.background, DIMMED)
            );
            // Hovering a disabled control produces nothing at all.
            assert_eq!(
                s.track_for(true, true, true, true),
                s.track_for(true, true, false, false)
            );
        }
    }
}

#[test]
fn track_and_thumb_are_drawn_as_pills() {
    let t = theme();
    let mut tree = sample_tree(switch_only_in(&t).label("Wi-Fi").on(true));
    let q = quads(&mut tree, &t);
    assert_eq!(q.len(), 2, "one track + one thumb");

    assert_eq!(q[0].background, t.color.accent);
    assert_eq!(q[1].background, t.color.on_accent);
    for bounds in &q {
        // Pill: radius = half the shortest side, not a loose number.
        assert!(
            (bounds.corners.radii.max() - bounds.rect.size.min_side() * 0.5).abs() < 1e-3,
            "{bounds:?}"
        );
        assert_eq!(bounds.corners.style, t.radius.style);
    }
    // The thumb sits inside the track, hugging the right-hand side because
    // the switch is on.
    assert!(q[1].rect.center().x > q[0].rect.center().x);
    assert!((q[1].rect.max_x() - (q[0].rect.max_x() - s_inset(&t))).abs() < 1e-3);
}

// ---------------------------------------------------------------------------
// Spring
// ---------------------------------------------------------------------------

#[test]
fn new_value_moves_the_thumb_on_a_spring_then_truly_stops() {
    let t = theme();
    let mut tree = sample_tree(switch_only_in(&t).label("Wi-Fi").on(false));
    assert_eq!(node(&tree).fraction(), 0.0);
    assert!(
        !crate::is_animating(&tree),
        "an idle one requests no frames"
    );

    frame(&mut tree, switch_only_in(&t).label("Wi-Fi").on(true));
    assert!(crate::is_animating(&tree), "new value = motion");
    assert_eq!(node(&tree).fraction(), 0.0, "does not move before a tick");

    let n = until_idle(&mut tree);
    assert!(n > 3, "the motion takes several frames, not a jump: {n}");
    assert_eq!(node(&tree).fraction(), 1.0);
    assert!(!crate::is_animating(&tree), "stopped = the GPU may sleep");
}

#[test]
fn reversed_midway_keeps_its_position_instead_of_restarting() {
    let t = theme();
    let mut tree = sample_tree(switch_only_in(&t).label("Wi-Fi").on(false));
    frame(&mut tree, switch_only_in(&t).label("Wi-Fi").on(true));

    for _ in 0..5 {
        crate::advance(&mut tree, &Tick::manual(FRAME, Motion::Full));
    }
    let center = node(&tree).fraction();
    assert!(center > 0.0 && center < 1.0, "must be midway: {center}");

    // Flipped again before it arrives: its position must not jump.
    frame(&mut tree, switch_only_in(&t).label("Wi-Fi").on(false));
    assert!((node(&tree).fraction() - center).abs() < 1e-6);
    until_idle(&mut tree);
    assert_eq!(node(&tree).fraction(), 0.0);
}

#[test]
fn track_color_follows_a_spring_not_a_jump() {
    let t = theme();
    let mut tree = sample_tree(switch_only_in(&t).label("Wi-Fi").on(false));
    assert_eq!(node(&tree).track_color(), t.color.separator);

    frame(&mut tree, switch_only_in(&t).label("Wi-Fi").on(true));
    assert_eq!(node(&tree).track_target(), t.color.accent);
    crate::advance(&mut tree, &Tick::manual(FRAME, Motion::Full));
    crate::advance(&mut tree, &Tick::manual(FRAME, Motion::Full));
    let center = node(&tree).track_color();
    assert_ne!(center, t.color.separator, "the color must move along");
    assert_ne!(center, t.color.accent, "…and has not arrived yet");

    until_idle(&mut tree);
    assert_eq!(node(&tree).track_color(), t.color.accent);
}

#[test]
fn reduced_motion_drops_the_bounce_not_the_movement() {
    let t = theme();
    let run = |motion: Motion| {
        let mut tree = sample_tree(
            switch_only_in(&t)
                .label("Wi-Fi")
                .on(false)
                .spring(Spring::bouncy()),
        );
        frame(
            &mut tree,
            switch_only_in(&t)
                .label("Wi-Fi")
                .on(true)
                .spring(Spring::bouncy()),
        );
        let mut peak: f32 = 0.0;
        let mut n = 0;
        while crate::is_animating(&tree) {
            crate::advance(&mut tree, &Tick::manual(FRAME, motion));
            peak = peak.max(node(&tree).fraction());
            n += 1;
            assert!(n < 2_000);
        }
        (peak, n, node(&tree).fraction())
    };

    let (full, full_frames, _) = run(Motion::Full);
    let (damped, damped_frames, end) = run(Motion::Reduced);

    assert!(
        full >= 1.0,
        "a bouncy spring must overshoot the target: {full}"
    );
    assert!(
        damped <= 1.0 + 1e-4,
        "reduced-motion must not bounce: {damped}"
    );
    // Motion that *explains* is still there — only the bounce is gone.
    assert!(damped_frames > 1 && full_frames > 1);
    assert_eq!(end, 1.0, "still reaches the destination");
}

#[test]
fn decorative_motion_disappears_entirely_under_reduced_motion() {
    let t = theme();
    let mut tree = sample_tree(switch_only_in(&t).label("Wi-Fi").on(false).decorative());
    frame(
        &mut tree,
        switch_only_in(&t).label("Wi-Fi").on(true).decorative(),
    );
    // One reduced-motion tick is enough: decorative motion is not run at all,
    // it lands straight on its destination.
    crate::advance(&mut tree, &Tick::manual(FRAME, Motion::Reduced));
    assert_eq!(node(&tree).fraction(), 1.0);
    assert!(!crate::is_animating(&tree));
}

#[test]
fn settle_finishes_everything_immediately() {
    let t = theme();
    let mut tree = sample_tree(switch_only_in(&t).label("Wi-Fi").on(false));
    frame(&mut tree, switch_only_in(&t).label("Wi-Fi").on(true));
    assert!(crate::is_animating(&tree));
    crate::settle(&mut tree);
    assert!(!crate::is_animating(&tree));
    assert_eq!(node(&tree).fraction(), 1.0);
    assert_eq!(node(&tree).track_color(), t.color.accent);
}

// ---------------------------------------------------------------------------
// Taps & drags
// ---------------------------------------------------------------------------

/// A mock application: it holds the value, like a signal in a real app.
fn ui(t: &Theme, value: &Rc<Cell<bool>>) -> impl Into<View> {
    let write = value.clone();
    switch_only_in(t)
        .label("Wi-Fi")
        .on(value.get())
        .on_change(move |v| write.set(v))
}

#[test]
fn tap_flips_the_value_through_the_input_layer() {
    let t = theme();
    let value = Rc::new(Cell::new(false));
    let mut tree = sample_tree(ui(&t, &value));
    let mut router = InputRouter::new();

    tap(&mut router, &mut tree);
    assert!(value.get(), "the first tap turns it on");
    assert_eq!(node(&tree).activations(), 1);

    // The new value comes back on rebuild — it is not guessed by the node.
    frame(&mut tree, ui(&t, &value));
    assert!(node(&tree).is_on());
    until_idle(&mut tree);
    assert_eq!(node(&tree).fraction(), 1.0);

    tap(&mut router, &mut tree);
    assert!(!value.get(), "the second tap turns it off");
}

#[test]
fn node_never_gets_ahead_of_the_app() {
    let t = theme();
    // An application that **refuses** the change: the value never follows.
    let mut tree = sample_tree(
        switch_only_in(&t)
            .label("Wi-Fi")
            .on(false)
            .on_change(|_| {}),
    );
    let mut router = InputRouter::new();
    tap(&mut router, &mut tree);
    assert!(
        !node(&tree).is_on(),
        "without a rebuild, the value stays the same"
    );
    assert_eq!(node(&tree).activations(), 1, "but the request is recorded");
    until_idle(&mut tree);
    assert_eq!(
        node(&tree).fraction(),
        0.0,
        "the thumb returns to its place"
    );
}

#[test]
fn pressing_then_dragging_out_cancels_the_tap() {
    let t = theme();
    let value = Rc::new(Cell::new(false));
    let mut tree = sample_tree(ui(&t, &value));
    let mut router = InputRouter::new();

    let inner = point(&tree, 10.0);
    let outer = Point::new(inner.x + 300.0, inner.y);
    pointer(
        &mut router,
        &mut tree,
        PointerPhase::Down,
        inner,
        Duration::ZERO,
    );
    pointer(
        &mut router,
        &mut tree,
        PointerPhase::Up,
        outer,
        Duration::from_millis(30),
    );
    assert!(!value.get(), "released outside = cancelled, like AppKit");
}

#[test]
fn drag_moves_the_thumb_before_the_value_changes() {
    let t = theme();
    let value = Rc::new(Cell::new(false));
    let mut tree = sample_tree(ui(&t, &value));
    let mut router = InputRouter::new();
    let travel = SwitchStyle::from_theme(&t).travel();

    let initial = point(&tree, 8.0);
    pointer(
        &mut router,
        &mut tree,
        PointerPhase::Down,
        initial,
        Duration::ZERO,
    );
    for i in 1..=5 {
        let p = Point::new(initial.x + travel * 0.2 * i as f32, initial.y);
        pointer(
            &mut router,
            &mut tree,
            PointerPhase::Move,
            p,
            Duration::from_millis(8 * i),
        );
    }

    // The thumb already follows the finger; the value has not changed yet.
    assert!(node(&tree).is_dragging());
    assert!(node(&tree).fraction() > 0.9, "{}", node(&tree).fraction());
    assert!(!value.get());
    // The track color has already crossed over with the thumb — it does not
    // wait for the finger to lift.
    assert!(node(&tree).visual_on());

    let end = Point::new(initial.x + travel, initial.y);
    pointer(
        &mut router,
        &mut tree,
        PointerPhase::Up,
        end,
        Duration::from_millis(48),
    );
    assert!(value.get(), "a drag to the end turns it on");
    assert!(!node(&tree).is_dragging());
}

#[test]
fn drag_that_returns_to_its_origin_does_not_change_the_value() {
    let t = theme();
    let value = Rc::new(Cell::new(false));
    let mut tree = sample_tree(ui(&t, &value));
    let mut router = InputRouter::new();
    let travel = SwitchStyle::from_theme(&t).travel();

    let initial = point(&tree, 8.0);
    pointer(
        &mut router,
        &mut tree,
        PointerPhase::Down,
        initial,
        Duration::ZERO,
    );
    for (i, k) in [0.5_f32, 0.8, 0.3, 0.05].into_iter().enumerate() {
        let p = Point::new(initial.x + travel * k, initial.y);
        pointer(
            &mut router,
            &mut tree,
            PointerPhase::Move,
            p,
            Duration::from_millis(8 * (i as u64 + 1)),
        );
    }
    pointer(
        &mut router,
        &mut tree,
        PointerPhase::Up,
        Point::new(initial.x + travel * 0.05, initial.y),
        Duration::from_millis(60),
    );

    assert!(!value.get());
    assert_eq!(node(&tree).activations(), 0, "no request at all");
    // The thumb still comes home on a spring, it does not jump.
    assert!(crate::is_animating(&tree));
    until_idle(&mut tree);
    assert_eq!(node(&tree).fraction(), 0.0);
}

#[test]
fn fling_beats_position() {
    let t = theme();
    let value = Rc::new(Cell::new(false));
    let mut tree = sample_tree(ui(&t, &value));
    let mut router = InputRouter::new();
    let travel = SwitchStyle::from_theme(&t).travel();

    // Only a third of the way along, but flung hard right within 8 ms.
    let initial = point(&tree, 8.0);
    pointer(
        &mut router,
        &mut tree,
        PointerPhase::Down,
        initial,
        Duration::ZERO,
    );
    for i in 1..=3 {
        let p = Point::new(initial.x + travel * 0.11 * i as f32, initial.y);
        pointer(
            &mut router,
            &mut tree,
            PointerPhase::Move,
            p,
            Duration::from_millis(4 * i),
        );
    }
    let release = Point::new(initial.x + travel * 0.33, initial.y);
    pointer(
        &mut router,
        &mut tree,
        PointerPhase::Up,
        release,
        Duration::from_millis(16),
    );

    assert!(
        value.get(),
        "the fling direction decides, not the position a third of the way along"
    );
}

#[test]
fn tiny_shift_still_counts_as_a_tap() {
    let t = theme();
    let value = Rc::new(Cell::new(false));
    let mut tree = sample_tree(ui(&t, &value));
    let mut router = InputRouter::new();

    let p = point(&tree, 10.0);
    pointer(
        &mut router,
        &mut tree,
        PointerPhase::Down,
        p,
        Duration::ZERO,
    );
    let few = Point::new(p.x + 1.0, p.y);
    pointer(
        &mut router,
        &mut tree,
        PointerPhase::Move,
        few,
        Duration::from_millis(8),
    );
    assert!(!node(&tree).is_dragging(), "1pt is not a drag yet");
    pointer(
        &mut router,
        &mut tree,
        PointerPhase::Up,
        few,
        Duration::from_millis(20),
    );
    assert!(value.get(), "a finger that shifts slightly still taps");
}

#[test]
fn cancelled_by_the_os_is_not_a_release() {
    let t = theme();
    let value = Rc::new(Cell::new(false));
    let mut tree = sample_tree(ui(&t, &value));
    let mut router = InputRouter::new();

    let p = point(&tree, 10.0);
    pointer(
        &mut router,
        &mut tree,
        PointerPhase::Down,
        p,
        Duration::ZERO,
    );
    pointer(
        &mut router,
        &mut tree,
        PointerPhase::Cancel,
        p,
        Duration::from_millis(20),
    );
    assert!(!value.get(), "a cancel never produces a change");
    assert!(!node(&tree).is_pressed());
}

// ---------------------------------------------------------------------------
// Keyboard & focus
// ---------------------------------------------------------------------------

#[test]
fn keyboard_covers_the_whole_contract() {
    let t = theme();
    let value = Rc::new(Cell::new(false));
    let mut tree = sample_tree(ui(&t, &value));
    let mut router = InputRouter::new();

    // Tab lands focus on the switch — the keyboard is not a second-class citizen.
    router.move_focus(&mut tree, FocusDirection::Next);
    assert_eq!(router.focus().focused(), Some(id(&tree)));
    assert!(node(&tree).is_focused());

    button(&mut router, &mut tree, NamedKey::Space);
    assert!(value.get());
    frame(&mut tree, ui(&t, &value));

    button(&mut router, &mut tree, NamedKey::Space);
    assert!(!value.get());
    frame(&mut tree, ui(&t, &value));

    // The arrows set an explicit value, they do not flip it.
    button(&mut router, &mut tree, NamedKey::ArrowRight);
    assert!(value.get());
    frame(&mut tree, ui(&t, &value));
    button(&mut router, &mut tree, NamedKey::ArrowRight);
    assert!(value.get(), "right twice stays on");
    assert_eq!(
        node(&tree).activations(),
        3,
        "the second one is not a new activation"
    );

    button(&mut router, &mut tree, NamedKey::ArrowLeft);
    assert!(!value.get());
    frame(&mut tree, ui(&t, &value));
    button(&mut router, &mut tree, NamedKey::End);
    assert!(value.get());
    frame(&mut tree, ui(&t, &value));
    button(&mut router, &mut tree, NamedKey::Home);
    assert!(!value.get());
}

#[test]
fn focus_ring_grows_on_a_spring_then_disappears() {
    let t = theme();
    let mut tree = sample_tree(switch_only_in(&t).label("Wi-Fi"));
    assert_eq!(quads(&mut tree, &t).len(), 2, "there is no ring yet");

    let mut router = InputRouter::new();
    router.move_focus(&mut tree, FocusDirection::Next);
    assert!(
        crate::is_animating(&tree),
        "the ring grows, it does not flash"
    );
    until_idle(&mut tree);
    assert_eq!(node(&tree).focus_progress(), 1.0);

    let q = quads(&mut tree, &t);
    assert_eq!(q.len(), 3, "the focus ring is drawn");
    assert_eq!(q[0].border_color, t.color.focus_ring);
    // Drawn **outside** the track so it never covers its contents.
    assert!(q[0].rect.size.width > q[1].rect.size.width);

    router.focus_node(&mut tree, None);
    until_idle(&mut tree);
    assert_eq!(
        quads(&mut tree, &t).len(),
        2,
        "the focus leaves, the ring goes with it"
    );
}

#[test]
fn press_widens_the_thumb_then_restores_it() {
    let t = theme();
    let mut tree = sample_tree(switch_only_in(&t).label("Wi-Fi"));
    let mut router = InputRouter::new();
    // The thumb is always the **last** draw command — the focus ring that
    // appears on press slots in before the track, not behind the thumb.
    let width = |tree: &mut RenderTree| {
        let q = quads(tree, &t);
        q.last().expect("the thumb is drawn").rect.size.width
    };
    let idle = width(&mut tree);

    let p = point(&tree, 10.0);
    pointer(
        &mut router,
        &mut tree,
        PointerPhase::Move,
        p,
        Duration::ZERO,
    );
    pointer(
        &mut router,
        &mut tree,
        PointerPhase::Down,
        p,
        Duration::from_millis(4),
    );
    until_idle(&mut tree);
    assert!(
        width(&mut tree) > idle,
        "the thumb stretches when pressed (iOS feel)"
    );

    pointer(
        &mut router,
        &mut tree,
        PointerPhase::Up,
        p,
        Duration::from_millis(40),
    );
    until_idle(&mut tree);
    assert!((width(&mut tree) - idle).abs() < 1e-3);
}

// ---------------------------------------------------------------------------
// Disabled
// ---------------------------------------------------------------------------

#[test]
fn disabled_switch_cannot_be_clicked_focused_or_clicked_through() {
    let t = theme();
    let value = Rc::new(Cell::new(false));
    let write = value.clone();
    let mut tree = sample_tree(
        switch_only_in(&t)
            .label("Wi-Fi")
            .disabled(true)
            .on_change(move |v| write.set(v)),
    );
    let mut router = InputRouter::new();

    tap(&mut router, &mut tree);
    assert!(!value.get());
    assert_eq!(node(&tree).activations(), 0);

    router.move_focus(&mut tree, FocusDirection::Next);
    assert_ne!(router.focus().focused(), Some(id(&tree)));

    // Still absorbs the pointer: its clicks must not reach the row behind it.
    assert_eq!(node(&tree).hit_behavior(), HitBehavior::Opaque);
    assert!(node(&tree).cursor().is_none());
}

// ---------------------------------------------------------------------------
// Accessibility
// ---------------------------------------------------------------------------

#[test]
fn accesskit_node_states_role_name_and_state() {
    let f = fonts();
    let t = theme();
    let value = Rc::new(Cell::new(false));
    let write = value.clone();
    let mut tree = sample_tree(
        switch_in(&f, &t, "Wi-Fi")
            .on(false)
            .on_change(move |v| write.set(v)),
    );

    let a11y = tree.access_tree(None);
    let e = a11y
        .find_label("Wi-Fi")
        .unwrap_or_else(|| panic!("{}", a11y.dump()));
    assert_eq!(e.node.role, AccessRole::Switch);
    assert_eq!(e.node.toggled, Some(AccessToggled::Off));
    assert!(e.node.actions.contains(AccessActions::CLICK));
    assert!(e.node.actions.contains(AccessActions::FOCUS));
    assert!(!e.node.disabled);
    assert!(
        e.bounds.size.height >= MIN_HIT_TARGET,
        "the announced box = the touchable box"
    );

    // Its name is announced **once**, even though the label is drawn as text too.
    let count = a11y
        .entries()
        .iter()
        .filter(|x| x.node.label.as_deref() == Some("Wi-Fi"))
        .count();
    assert_eq!(
        count,
        1,
        "the control name is announced twice:\n{}",
        a11y.dump()
    );

    // Its state changes for the screen reader too, not just for the eye.
    let mut router = InputRouter::new();
    tap(&mut router, &mut tree);
    let write = value.clone();
    frame(
        &mut tree,
        switch_in(&f, &t, "Wi-Fi")
            .on(value.get())
            .on_change(move |v| write.set(v)),
    );
    let a11y = tree.access_tree(None);
    assert_eq!(
        a11y.find_label("Wi-Fi").unwrap().node.toggled,
        Some(AccessToggled::On)
    );
}

#[test]
fn disabled_switch_is_still_announced_as_dimmed() {
    let t = theme();
    let tree = sample_tree(
        switch_only_in(&t)
            .label("Bluetooth")
            .on(true)
            .disabled(true),
    );

    let a11y = tree.access_tree(None);
    let e = a11y.find_label("Bluetooth").expect("is still in the tree");
    assert!(e.node.disabled);
    assert_eq!(e.node.toggled, Some(AccessToggled::On));
    assert!(e.node.actions.is_empty(), "promises no actions");
}

// ---------------------------------------------------------------------------
// Theme
// ---------------------------------------------------------------------------

#[test]
fn changing_preset_changes_size_and_color_without_losing_the_value() {
    let cupertino = Theme::cupertino(Appearance::Light);
    let tailwind = Theme::tailwind(Appearance::Dark);

    let mut tree = sample_tree(switch_only_in(&cupertino).label("Wi-Fi").on(true));
    crate::settle(&mut tree);
    assert_eq!(
        quads(&mut tree, &cupertino)[0].background,
        cupertino.color.accent
    );
    assert_eq!(
        tree.size(id(&tree)),
        Size::new(52.0_f32.max(MIN_HIT_TARGET), MIN_HIT_TARGET)
    );

    frame(&mut tree, switch_only_in(&tailwind).label("Wi-Fi").on(true));
    crate::settle(&mut tree);
    assert!(node(&tree).is_on(), "the value is not lost along the way");
    assert_eq!(node(&tree).track_rect().size, Size::new(44.0, 24.0));
    assert_eq!(
        quads(&mut tree, &tailwind)[0].background,
        tailwind.color.accent
    );
}

/// A compact window is a desktop one: the track fits inside a small control
/// while the target stays the size a finger needs.
#[test]
fn compact_track_fits_inside_a_small_control() {
    use silka_theme::{ControlToken, Density};
    for preset in Preset::ALL {
        let t = Theme::new(preset, Appearance::Light).with_density(Density::Compact);
        let style = SwitchStyle::from_theme(&t);
        assert!(
            style.track.height <= t.control_of(ControlToken::Sm),
            "{preset:?}"
        );
        assert!(style.track.width > style.track.height * 1.4, "{preset:?}");
        assert_eq!(style.min_target, crate::MIN_HIT_TARGET);
        assert_eq!(style.pill.style, silka_paint::CornerStyle::Arc);
    }
}
