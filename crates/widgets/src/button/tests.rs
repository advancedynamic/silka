//! `button` tests — every `KOMPONEN.md` Definition of Done item that can be
//! proven **without a GPU**: both presets, a spring on every state, keyboard
//! and focus ring, the AccessKit node, dark mode, the 44pt hit target, and
//! reduced-motion.

use super::*;

use silka_core::access::AccessActions;
use silka_core::animation::Motion;
use silka_core::input::{
    Event, InputRouter, KeyCode, KeyEvent, NamedKey, PointerButton, PointerEvent, PointerPhase,
};
use silka_core::tree::{NodeId, RenderTree};
use silka_core::view::reconcile;
use silka_paint::{Command, Scene, Transform};
use silka_theme::{Appearance, Preset};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

const SPACE: Size = Size::new(400.0, 200.0);
/// One 120 Hz frame — in a real application the number comes from the display
/// link, never from a constant (§3.5); in tests it only has to be deterministic.
const FRAME: Duration = Duration::from_micros(8_333);

fn theme() -> Theme {
    Theme::cupertino(Appearance::Dark)
}

fn sample_tree(view: impl Into<View>) -> RenderTree {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, view);
    tree.layout(BoxConstraints::loose(SPACE));
    tree
}

/// The button node inside the tree (found by type, not by index).
fn id_of_button(tree: &RenderTree) -> NodeId {
    fn find(tree: &RenderTree, id: NodeId) -> Option<NodeId> {
        if tree.node_ref::<ButtonBox>(id).is_some() {
            return Some(id);
        }
        tree.children(id).iter().find_map(|c| find(tree, *c))
    }
    find(tree, tree.root()).expect("this tree has no button")
}

fn button(tree: &RenderTree) -> &ButtonBox {
    tree.node_ref::<ButtonBox>(id_of_button(tree)).unwrap()
}

fn scene(tree: &mut RenderTree) -> Scene {
    let mut s = Scene::new(Color::BLACK);
    tree.paint_into(&mut s);
    s
}

fn image_box(scene: &Scene) -> Vec<Quad> {
    scene
        .commands()
        .iter()
        .filter_map(|c| match c {
            Command::Quad(q) => Some(q.clone()),
            _ => None,
        })
        .collect()
}

/// The transform of the press bracket, if the frame has one at all.
///
/// At rest there is none: `PaintCtx::with_transform` emits no command for an
/// identity matrix, which is what keeps an idle button exactly as cheap as it was
/// before scale-on-press became a real transform.
fn press_transform(scene: &Scene) -> Option<Transform> {
    scene.commands().iter().find_map(|c| match c {
        Command::PushTransform(t) => Some(*t),
        _ => None,
    })
}

fn text_color(scene: &Scene) -> Vec<Color> {
    scene
        .commands()
        .iter()
        .filter_map(|c| match c {
            Command::GlyphRun(r) => Some(r.color),
            _ => None,
        })
        .collect()
}

/// Advance the animation by one frame; true while something is still moving.
fn forward(tree: &mut RenderTree, motion: Motion) -> bool {
    let tick = Tick::manual(FRAME, motion);
    let dirty = crate::motion::advance(tree, &tick);
    dirty.contains(Dirty::ANIMATION)
}

/// Advance until everything settles; returns how many frames that took.
fn advance_until_idle(tree: &mut RenderTree, motion: Motion) -> usize {
    for n in 0..2_000 {
        if !forward(tree, motion) {
            return n;
        }
    }
    panic!("the spring never settles — the renderer would never sleep");
}

fn center_point(tree: &RenderTree) -> Point {
    let id = id_of_button(tree);
    let s = tree.size(id);
    Point::new(s.width / 2.0, s.height / 2.0)
}

/// One full click through the input layer: move, press, release.
fn click(router: &mut InputRouter, tree: &mut RenderTree, p: Point) {
    for e in [
        PointerEvent::new(PointerPhase::Move, p, Duration::ZERO),
        PointerEvent::new(PointerPhase::Down, p, Duration::from_millis(8))
            .button(PointerButton::Primary),
        PointerEvent::new(PointerPhase::Up, p, Duration::from_millis(60))
            .button(PointerButton::Primary),
    ] {
        router.dispatch(tree, &Event::Pointer(e));
    }
}

// ---------------------------------------------------------------------------
// Shape, tokens, and the two presets
// ---------------------------------------------------------------------------

#[test]
fn hit_target_is_at_least_44pt_on_both_axes() {
    let f = Fonts::bundled_only();
    let t = theme();
    let tree = sample_tree(button_in(&f, &t, "Ok"));
    let size = tree.size(id_of_button(&tree));
    assert!(
        size.height >= MIN_HIT_TARGET && size.width >= MIN_HIT_TARGET,
        "the hit target is only {size:?} (HIG asks for {MIN_HIT_TARGET}pt)"
    );
}

/// The button's height is a token now, not the accident of its font metrics plus
/// its padding. That is what lets it line up with a `text_field` beside it — and
/// it has to hold in **both** presets, which pick different numbers.
#[test]
fn button_height_comes_from_the_control_token() {
    use silka_theme::ControlToken;

    let f = Fonts::bundled_only();
    for preset in Preset::ALL {
        let t = Theme::new(preset, Appearance::Light);
        let tree = sample_tree(button_in(&f, &t, "Ok"));
        let height = tree.size(id_of_button(&tree)).height;

        // Whatever the preset asks for, clamped up by the HIG floor — never the
        // leftover of text plus padding.
        let wanted = t
            .control_of(ControlToken::Md)
            .max(t.hit_target_of(ControlToken::Md));
        assert_eq!(
            height, wanted,
            "{preset:?}: the button height must be a token, not a leftover of text measurement"
        );
    }
}

#[test]
fn colors_and_corner_shape_always_come_from_tokens() {
    let f = Fonts::bundled_only();
    for preset in Preset::ALL {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let t = Theme::new(preset, appearance);
            let mut tree = sample_tree(button_in(&f, &t, "Save"));
            let s = scene(&mut tree);

            let bounds = image_box(&s);
            assert_eq!(
                bounds.len(),
                1,
                "one button background ({preset:?} {appearance:?})"
            );
            assert_eq!(bounds[0].background, t.color.accent);
            assert_eq!(bounds[0].corners.style, t.radius.style);
            assert_eq!(text_color(&s), vec![t.color.on_accent]);
        }
    }
}

#[test]
fn every_variant_uses_its_own_role_in_both_presets() {
    let f = Fonts::bundled_only();
    for preset in Preset::ALL {
        let t = Theme::new(preset, Appearance::Dark);
        for variant in ButtonVariant::ALL {
            let style = button_variant_in(&f, &t, variant.name(), variant).style();
            match variant {
                ButtonVariant::Primary => {
                    assert_eq!(style.rest, t.color.accent);
                    assert_eq!(style.hover, t.color.accent_hover);
                    assert_eq!(style.pressed, t.color.accent_pressed);
                }
                ButtonVariant::Secondary => {
                    assert_eq!(style.rest, t.color.surface);
                    assert!(style.border_width > 0.0, "secondary has a control border");
                    assert_eq!(style.border_for(), t.color.border);
                }
                // Ghost and link draw nothing at all until they are touched.
                ButtonVariant::Ghost | ButtonVariant::Link => {
                    assert_eq!(
                        style.rest.a, 0.0,
                        "{variant:?} must not have a background at rest"
                    );
                    assert!(style.hover.a > 0.0, "{variant:?} must be visible on hover");
                    assert!(!style.shadows.is_visible());
                }
                ButtonVariant::Destructive => assert_eq!(style.rest, t.color.destructive),
            }
            // Corner shape always belongs to the preset, never to the widget.
            assert_eq!(style.corners.style, t.radius.style);
        }
    }
}

#[test]
fn link_variant_is_announced_as_a_link() {
    let f = Fonts::bundled_only();
    let t = theme();
    let tree = sample_tree(button_variant_in(&f, &t, "Learn more", ButtonVariant::Link));
    let a11y = tree.access_tree(None);
    let e = a11y
        .find_label("Learn more")
        .unwrap_or_else(|| panic!("{}", a11y.dump()));
    assert_eq!(e.node.role, AccessRole::Link);
    // The text still uses the accent token, not some new color.
    let mut tree = tree;
    assert_eq!(text_color(&scene(&mut tree)), vec![t.color.accent]);
}

#[test]
fn idle_ghost_produces_no_draw_commands_at_all() {
    let f = Fonts::bundled_only();
    let t = theme();
    let mut tree = sample_tree(button_variant_in(&f, &t, "Ghost", ButtonVariant::Ghost));
    assert!(
        image_box(&scene(&mut tree)).is_empty(),
        "a transparent background without a border must not burden the scene"
    );
}

// ---------------------------------------------------------------------------
// Accessibility
// ---------------------------------------------------------------------------

#[test]
fn its_label_is_announced_once_as_a_button() {
    let f = Fonts::bundled_only();
    let t = theme();
    let tree = sample_tree(button_in(&f, &t, "Save"));
    let a11y = tree.access_tree(None);

    let e = a11y
        .find_label("Save")
        .unwrap_or_else(|| panic!("{}", a11y.dump()));
    assert_eq!(e.node.role, AccessRole::Button);
    assert!(e.node.actions.contains(AccessActions::CLICK));
    assert!(e.node.actions.contains(AccessActions::FOCUS));
    assert_eq!(
        e.bounds.size,
        tree.size(e.id),
        "the a11y box = the layout result"
    );

    let count = a11y
        .entries()
        .iter()
        .filter(|x| x.node.label.as_deref() == Some("Save"))
        .count();
    assert_eq!(
        count,
        1,
        "the button name is announced twice:\n{}",
        a11y.dump()
    );
}

#[test]
fn disabled_button_is_still_announced_but_without_actions() {
    let f = Fonts::bundled_only();
    let t = theme();
    let tree = sample_tree(button_in(&f, &t, "Send").disabled(true));
    let a11y = tree.access_tree(None);
    let e = a11y.find_label("Send").unwrap();
    assert!(e.node.disabled, "the screen reader must know it is dimmed");
    assert!(!e.node.actions.contains(AccessActions::CLICK));
    assert!(!e.node.actions.contains(AccessActions::FOCUS));
}

// ---------------------------------------------------------------------------
// Activation: pointer & keyboard
// ---------------------------------------------------------------------------

#[test]
fn click_calls_on_press_through_the_input_layer() {
    let f = Fonts::bundled_only();
    let t = theme();
    let n = Rc::new(Cell::new(0u32));
    let note_down = n.clone();
    let mut tree =
        sample_tree(button_in(&f, &t, "Add").on_press(move || note_down.set(note_down.get() + 1)));
    let p = center_point(&tree);
    let mut router = InputRouter::new();
    click(&mut router, &mut tree, p);
    assert_eq!(n.get(), 1);
    assert_eq!(button(&tree).activations(), 1);
}

#[test]
fn pressing_then_dragging_out_cancels_the_click() {
    let f = Fonts::bundled_only();
    let t = theme();
    let n = Rc::new(Cell::new(0u32));
    let note_down = n.clone();
    let mut tree =
        sample_tree(button_in(&f, &t, "Add").on_press(move || note_down.set(note_down.get() + 1)));
    let inner = center_point(&tree);
    let outer = Point::new(SPACE.width - 1.0, SPACE.height - 1.0);

    let mut router = InputRouter::new();
    router.dispatch(
        &mut tree,
        &Event::Pointer(
            PointerEvent::new(PointerPhase::Down, inner, Duration::ZERO)
                .button(PointerButton::Primary),
        ),
    );
    router.dispatch(
        &mut tree,
        &Event::Pointer(PointerEvent::new(
            PointerPhase::Move,
            outer,
            Duration::from_millis(20),
        )),
    );
    router.dispatch(
        &mut tree,
        &Event::Pointer(
            PointerEvent::new(PointerPhase::Up, outer, Duration::from_millis(40))
                .button(PointerButton::Primary),
        ),
    );
    assert_eq!(
        n.get(),
        0,
        "a release outside the node's shape is not a click"
    );
}

#[test]
fn keyboard_activates_and_grows_the_focus_ring() {
    let f = Fonts::bundled_only();
    let t = theme();
    let n = Rc::new(Cell::new(0u32));
    let note_down = n.clone();
    let mut tree =
        sample_tree(button_in(&f, &t, "Save").on_press(move || note_down.set(note_down.get() + 1)));
    let id = id_of_button(&tree);

    let mut router = InputRouter::new();
    router.focus_node(&mut tree, Some(id));
    assert!(button(&tree).is_focused());

    // The focus ring **grows**, it does not appear: before any animation
    // frame it is still zero, afterwards it is full.
    assert_eq!(button(&tree).focus_progress(), 0.0);
    advance_until_idle(&mut tree, Motion::Full);
    assert_eq!(button(&tree).focus_progress(), 1.0);

    let ring = image_box(&scene(&mut tree))
        .into_iter()
        .find(|q| q.border_color == t.color.focus_ring)
        .expect("the focus ring must be drawn");
    assert!(ring.border_width > 0.0);
    // Drawn outside the node's box so the label stays fully readable.
    assert!(ring.rect.size.width > tree.size(id).width);

    for press_button in [NamedKey::Space, NamedKey::Enter] {
        router.dispatch(
            &mut tree,
            &Event::Key(KeyEvent::pressed(
                KeyCode::Named(press_button),
                Duration::ZERO,
            )),
        );
    }
    assert_eq!(n.get(), 2, "Space and Enter both activate");
}

#[test]
fn disabled_button_cannot_be_clicked_but_still_absorbs_the_pointer() {
    let f = Fonts::bundled_only();
    let t = theme();
    let n = Rc::new(Cell::new(0u32));
    let note_down = n.clone();
    let mut tree = sample_tree(
        button_in(&f, &t, "Send")
            .disabled(true)
            .on_press(move || note_down.set(note_down.get() + 1)),
    );
    let p = center_point(&tree);
    let mut router = InputRouter::new();
    click(&mut router, &mut tree, p);
    assert_eq!(n.get(), 0);
    assert!(!button(&tree).is_pressed());
}

#[test]
fn loading_button_refuses_activation() {
    let f = Fonts::bundled_only();
    let t = theme();
    let n = Rc::new(Cell::new(0u32));
    let note_down = n.clone();
    let mut tree = sample_tree(
        button_in(&f, &t, "Send")
            .loading(true)
            .on_press(move || note_down.set(note_down.get() + 1)),
    );
    let p = center_point(&tree);
    let mut router = InputRouter::new();
    click(&mut router, &mut tree, p);
    assert_eq!(n.get(), 0, "a busy application must not be sent to twice");

    let a11y = tree.access_tree(None);
    assert!(a11y.find_label("Send").unwrap().node.disabled);
}

// ---------------------------------------------------------------------------
// Springs: every state transitions, nothing jumps
// ---------------------------------------------------------------------------

#[test]
fn hover_shifts_the_background_on_a_spring_not_a_jump() {
    let f = Fonts::bundled_only();
    let t = theme();
    let mut tree = sample_tree(button_in(&f, &t, "Save"));
    let idle = button(&tree).background();
    assert_eq!(idle, t.color.accent);

    let p = center_point(&tree);
    let mut router = InputRouter::new();
    router.dispatch(
        &mut tree,
        &Event::Pointer(PointerEvent::new(PointerPhase::Move, p, Duration::ZERO)),
    );
    assert!(button(&tree).is_hovered());
    assert_eq!(
        button(&tree).background_target(),
        t.color.accent_hover,
        "hover sets a target, not a value"
    );
    assert_eq!(
        button(&tree).background(),
        idle,
        "the color must not have moved yet"
    );

    // One frame: already moving, but not there yet.
    forward(&mut tree, Motion::Full);
    forward(&mut tree, Motion::Full);
    let center = button(&tree).background();
    assert_ne!(center, idle, "the spring must really move");
    assert_ne!(
        center, t.color.accent_hover,
        "and must not arrive immediately"
    );

    let frames = advance_until_idle(&mut tree, Motion::Full);
    assert!(frames > 1, "an instant transition = a jump");
    assert_eq!(button(&tree).background(), t.color.accent_hover);
    assert!(
        !crate::motion::is_animating(&tree),
        "the GPU must be allowed to sleep"
    );
}

#[test]
fn press_shrinks_the_whole_button_and_release_restores_it() {
    let f = Fonts::bundled_only();
    let t = theme();
    let mut tree = sample_tree(button_in(&f, &t, "Save"));
    let id = id_of_button(&tree);
    let p = center_point(&tree);
    let mut router = InputRouter::new();
    router.dispatch(
        &mut tree,
        &Event::Pointer(PointerEvent::new(PointerPhase::Move, p, Duration::ZERO)),
    );
    router.dispatch(
        &mut tree,
        &Event::Pointer(
            PointerEvent::new(PointerPhase::Down, p, Duration::from_millis(8))
                .button(PointerButton::Primary),
        ),
    );
    advance_until_idle(&mut tree, Motion::Full);
    assert_eq!(button(&tree).press_progress(), 1.0);

    let s = scene(&mut tree);
    let full = tree.size(id);
    // The press is a REAL transform, so the label shrinks with the background
    // instead of staying at full size inside a deflated box.
    let t_press = press_transform(&s).expect("scale-on-press must become a transform");
    assert!(
        t_press.a < 1.0 && t_press.d < 1.0,
        "must shrink: {t_press:?}"
    );
    assert!(t_press.a > 0.8, "and only slightly: {t_press:?}");
    // A uniform scale with no rotation and no shear: a button must not appear to
    // slide or tilt while it is held.
    assert!((t_press.a - t_press.d).abs() < 1e-6, "{t_press:?}");
    assert!(t_press.is_axis_aligned(), "{t_press:?}");
    // The label is INSIDE the bracket — which is the whole point: the old
    // "deflate the background rect" version left the text at full size.
    let start = s
        .commands()
        .iter()
        .position(|c| matches!(c, Command::PushTransform(_)))
        .expect("there is a push");
    let done = s
        .commands()
        .iter()
        .position(|c| matches!(c, Command::PopTransform))
        .expect("there is a pop");
    assert!(
        s.commands()[start..done]
            .iter()
            .any(|c| matches!(c, Command::GlyphRun(_))),
        "the label must shrink too"
    );
    // The drawn box itself stays full size — the matrix is what shrinks it.
    assert_eq!(image_box(&s)[0].rect.size, full);
    // The hit area does **not** shrink either: a finger must not lose the
    // button in the middle of a press.
    assert_eq!(tree.size(id), full);

    router.dispatch(
        &mut tree,
        &Event::Pointer(
            PointerEvent::new(PointerPhase::Up, p, Duration::from_millis(40))
                .button(PointerButton::Primary),
        ),
    );
    advance_until_idle(&mut tree, Motion::Full);
    assert_eq!(button(&tree).press_progress(), 0.0);
    let release = scene(&mut tree);
    assert_eq!(image_box(&release)[0].rect.size, full);
    assert!(
        press_transform(&release).is_none(),
        "a button at rest must not leave a transform command behind"
    );
}

#[test]
fn retarget_mid_motion_never_jumps() {
    let f = Fonts::bundled_only();
    let t = theme();
    let mut tree = sample_tree(button_in(&f, &t, "Save"));
    let p = center_point(&tree);
    let mut router = InputRouter::new();

    // Hover starts, then is cancelled before it arrives: the value has to
    // carry on from wherever it currently is (§3.5).
    router.dispatch(
        &mut tree,
        &Event::Pointer(PointerEvent::new(PointerPhase::Move, p, Duration::ZERO)),
    );
    for _ in 0..3 {
        forward(&mut tree, Motion::Full);
    }
    let in_the_middle = button(&tree).background();

    router.dispatch(
        &mut tree,
        &Event::Pointer(PointerEvent::new(
            PointerPhase::Move,
            Point::new(SPACE.width - 1.0, SPACE.height - 1.0),
            Duration::from_millis(30),
        )),
    );
    assert!(!button(&tree).is_hovered());
    assert_eq!(button(&tree).background_target(), t.color.accent);
    assert_eq!(
        button(&tree).background(),
        in_the_middle,
        "reversing direction must not reset the position"
    );
    advance_until_idle(&mut tree, Motion::Full);
    assert_eq!(button(&tree).background(), t.color.accent);
}

#[test]
fn changing_state_through_a_diff_also_runs_on_a_spring() {
    let f = Fonts::bundled_only();
    let t = theme();
    let mut tree = RenderTree::new();
    reconcile(&mut tree, button_in(&f, &t, "Send"));
    tree.layout(BoxConstraints::loose(SPACE));
    let style = button_in(&f, &t, "Send").style();

    let stat = reconcile(&mut tree, button_in(&f, &t, "Send").disabled(true));
    assert_eq!(stat.created, 0, "the same node, only its props changed");
    tree.layout(BoxConstraints::loose(SPACE));
    assert_eq!(button(&tree).background(), style.rest, "has not moved yet");
    assert_eq!(button(&tree).background_target(), style.disabled);
    advance_until_idle(&mut tree, Motion::Full);
    assert_eq!(button(&tree).background(), style.disabled);
}

#[test]
fn rebuild_does_not_wipe_state_the_user_is_touching() {
    let f = Fonts::bundled_only();
    let t = theme();
    let mut tree = RenderTree::new();
    reconcile(&mut tree, button_in(&f, &t, "Add"));
    tree.layout(BoxConstraints::loose(SPACE));
    let p = center_point(&tree);

    let mut router = InputRouter::new();
    router.dispatch(
        &mut tree,
        &Event::Pointer(PointerEvent::new(PointerPhase::Move, p, Duration::ZERO)),
    );
    router.dispatch(
        &mut tree,
        &Event::Pointer(
            PointerEvent::new(PointerPhase::Down, p, Duration::from_millis(8))
                .button(PointerButton::Primary),
        ),
    );
    assert!(button(&tree).is_pressed() && button(&tree).is_hovered());

    // A rebuild triggered by another signal — the user's finger is still down.
    reconcile(&mut tree, button_in(&f, &t, "Add"));
    assert!(
        button(&tree).is_pressed() && button(&tree).is_hovered(),
        "a diff must not erase runtime state"
    );

    // But disabling it really does have to clear them.
    reconcile(&mut tree, button_in(&f, &t, "Add").disabled(true));
    assert!(!button(&tree).is_pressed() && !button(&tree).is_hovered());
}

// ---------------------------------------------------------------------------
// Loading
// ---------------------------------------------------------------------------

#[test]
fn loading_hides_the_label_without_changing_the_width() {
    let f = Fonts::bundled_only();
    let t = theme();
    let ordinary = sample_tree(button_in(&f, &t, "Send now"));
    let busy = sample_tree(button_in(&f, &t, "Send now").loading(true));
    assert_eq!(
        ordinary.size(id_of_button(&ordinary)),
        busy.size(id_of_button(&busy)),
        "the button must not twitch when loading starts"
    );

    let mut busy = busy;
    let s = scene(&mut busy);
    assert_eq!(
        text_color(&s),
        vec![Color::TRANSPARENT],
        "the label is hidden"
    );
    let bounds = image_box(&s);
    assert_eq!(bounds.len(), 1 + POINT_COUNT, "background + three dots");
    for point in &bounds[1..] {
        assert!(point.background.a > 0.0);
        assert_eq!(point.rect.size.width, point.rect.size.height, "round dot");
    }
}

#[test]
fn dot_pulse_keeps_frames_coming_and_rests_under_reduced_motion() {
    let f = Fonts::bundled_only();
    let t = theme();
    let mut tree = sample_tree(button_in(&f, &t, "Send").loading(true));

    // Indeterminate indicator: there is always a next frame…
    for _ in 0..50 {
        assert!(
            forward(&mut tree, Motion::Full),
            "the loading indicator must keep requesting frames"
        );
    }
    // …and its opacity really does change from frame to frame.
    let mut example = Vec::new();
    for _ in 0..40 {
        example.push(image_box(&scene(&mut tree))[1].background.a);
        forward(&mut tree, Motion::Full);
    }
    let first = example[0];
    assert!(
        example.iter().any(|a| *a != first),
        "the dots do not pulse at all: {example:?}"
    );

    // …unless the user asked for reduced motion: the dots are still there,
    // simply motionless, and the GPU may sleep.
    let mut idle = sample_tree(button_in(&f, &t, "Send").loading(true));
    assert!(!forward(&mut idle, Motion::Reduced));
    let before = image_box(&scene(&mut idle))[1].background.a;
    for _ in 0..30 {
        assert!(!forward(&mut idle, Motion::Reduced));
    }
    assert_eq!(image_box(&scene(&mut idle))[1].background.a, before);
}

#[test]
fn dot_opacity_pulses_but_never_vanishes() {
    for i in 0..POINT_COUNT {
        for step in 0..20 {
            let a = dot_opacity(step as f32 / 20.0, i);
            assert!((0.35..=1.0).contains(&a), "opacity out of range: {a}");
        }
    }
    // The dots are out of phase — otherwise this is not a travelling pulse.
    assert_ne!(dot_opacity(0.0, 0), dot_opacity(0.0, 1));
}

// ---------------------------------------------------------------------------
// Reduced motion
// ---------------------------------------------------------------------------

#[test]
fn reduced_motion_drops_decoration_but_keeps_what_explains() {
    let f = Fonts::bundled_only();
    let t = theme();
    let mut tree = sample_tree(button_in(&f, &t, "Save"));
    let p = center_point(&tree);
    let mut router = InputRouter::new();
    router.dispatch(
        &mut tree,
        &Event::Pointer(PointerEvent::new(PointerPhase::Move, p, Duration::ZERO)),
    );
    router.dispatch(
        &mut tree,
        &Event::Pointer(
            PointerEvent::new(PointerPhase::Down, p, Duration::from_millis(8))
                .button(PointerButton::Primary),
        ),
    );

    advance_until_idle(&mut tree, Motion::Reduced);
    // Shrink-on-press is decoration: gone entirely.
    assert_eq!(button(&tree).press_progress(), 0.0);
    // State color explains something: it still reaches its destination.
    assert_eq!(button(&tree).background(), t.color.accent_pressed);
    let s = scene(&mut tree);
    assert_eq!(image_box(&s)[0].rect.size, tree.size(id_of_button(&tree)));
    assert!(
        press_transform(&s).is_none(),
        "reduced motion: no shrinking at all"
    );
}

// ---------------------------------------------------------------------------
// Shared tick
// ---------------------------------------------------------------------------

#[test]
fn settle_finishes_everything_immediately() {
    let f = Fonts::bundled_only();
    let t = theme();
    let mut tree = sample_tree(button_in(&f, &t, "Save"));
    let p = center_point(&tree);
    let mut router = InputRouter::new();
    router.dispatch(
        &mut tree,
        &Event::Pointer(PointerEvent::new(PointerPhase::Move, p, Duration::ZERO)),
    );
    assert!(crate::motion::is_animating(&tree));
    crate::motion::settle(&mut tree);
    assert!(!crate::motion::is_animating(&tree));
    assert_eq!(button(&tree).background(), t.color.accent_hover);
}

#[test]
fn tree_without_animation_requests_no_frames_at_all() {
    let f = Fonts::bundled_only();
    let t = theme();
    let mut tree = sample_tree(button_in(&f, &t, "Save"));
    let tick = Tick::manual(FRAME, Motion::Full);
    assert_eq!(crate::motion::advance(&mut tree, &tick), Dirty::NONE);
    assert!(!tick.is_active(), "idle must really be zero work");
}

/// Compact draws a small button; what answers the pointer stays 44pt (HIG).
#[test]
fn compact_draws_small_but_keeps_the_44pt_target() {
    use silka_theme::{ControlToken, Density};

    for preset in [
        Theme::cupertino(Appearance::Light),
        Theme::tailwind(Appearance::Light),
    ] {
        for (density, expected) in [
            (Density::Comfortable, MIN_HIT_TARGET),
            (
                Density::Compact,
                preset
                    .with_density(Density::Compact)
                    .control_of(ControlToken::Md),
            ),
        ] {
            let t = preset.with_density(density);
            let fonts = Fonts::bundled_only();
            let mut tree = sample_tree(button_in(&fonts, &t, "Save"));
            let id = id_of_button(&tree);
            assert_eq!(tree.size(id).height, MIN_HIT_TARGET);

            let drawn = image_box(&scene(&mut tree))
                .into_iter()
                .find(|q| q.background == t.color.accent)
                .expect("the button surface is drawn")
                .rect;
            assert_eq!(drawn.size.height, expected, "{density:?}");
            assert_eq!(drawn.center().y, tree.bounds(id).center().y);
        }
    }
}

/// The invisible slack is real target: a click there, above the drawn surface
/// but inside the box, still presses.
#[test]
fn a_click_outside_the_drawn_part_still_presses_the_button() {
    use silka_theme::Density;

    let t = Theme::cupertino(Appearance::Light).with_density(Density::Compact);
    let f = Fonts::bundled_only();
    let n = Rc::new(Cell::new(0u32));
    let count = n.clone();
    let mut tree =
        sample_tree(button_in(&f, &t, "Save").on_press(move || count.set(count.get() + 1)));
    let target = tree.bounds(id_of_button(&tree));
    let drawn = drawn_rect(target, button(&tree).style().drawn_height);
    let p = Point::new(target.center().x, target.min_y() + 3.0);
    assert!(
        p.y < drawn.min_y(),
        "this point must be outside the drawing"
    );

    click(&mut InputRouter::new(), &mut tree, p);
    assert_eq!(n.get(), 1);
}

/// A panel hangs from the drawn button, not from its hit target.
#[test]
fn overlay_anchor_follows_the_drawing_not_the_target() {
    use crate::overlay::{anchor_rect, Anchor};
    use silka_theme::{ControlToken, Density};

    let t = Theme::cupertino(Appearance::Light).with_density(Density::Compact);
    let tree = sample_tree(button_in(&Fonts::bundled_only(), &t, "Open"));
    let id = id_of_button(&tree);
    let Anchor::Rect(r) = anchor_rect(&tree, id, tree.root()) else {
        panic!("the button is in the tree");
    };
    assert_eq!(r.size.height, t.control_of(ControlToken::Md));
    assert_eq!(r.center().y, tree.bounds(id).center().y);
}

#[test]
fn a_longer_label_widens_a_button_inside_a_flex_container() {
    fn toolbar(label: &str) -> View {
        silka_core::view::div()
            .items_center()
            .justify_center()
            .child(button_in(&Fonts::bundled_only(), &theme(), label))
            .into()
    }
    fn start(label: &str) -> RenderTree {
        let mut tree = RenderTree::new();
        reconcile(&mut tree, toolbar(label));
        tree.perform_layout(BoxConstraints::tight(SPACE));
        tree
    }
    let width = |tree: &RenderTree| tree.size(id_of_button(tree)).width;

    let mut tree = start("Follow");
    let before = width(&tree);
    reconcile(&mut tree, toolbar("Following everyone"));
    tree.perform_layout(BoxConstraints::tight(SPACE));
    assert!(width(&tree) > before);
    assert_eq!(width(&tree), width(&start("Following everyone")));
}
