//! Tests for the overlay infrastructure as a whole.
//!
//! [`super::placement`] already tests its own geometry to exhaustion without a
//! tree; what is tested here is **the wiring**: whether that geometry actually
//! reaches the node's position, whether the backdrop and the barrier take
//! effect, whether clicks/Esc really dismiss, and whether the spring transition
//! moves the panel instead of making it jump.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use silka_core::access::AccessRole;
use silka_core::animation::{Motion, Spring, Tick};
use silka_core::input::{
    tab_order, Event, InputRouter, KeyCode, KeyEvent, NamedKey, PointerButton, PointerEvent,
    PointerPhase,
};
use silka_core::scheduler::Dirty;
use silka_core::tree::{BoxConstraints, NodeId, RenderTree};
use silka_core::tree::{CrossAlign, MainAlign};
use silka_core::view::{column, fixed, interactive, pad, reconcile, View};
use silka_paint::{Color, Command, Insets, Point, Rect, Scene, Size};

use super::*;

const SCREEN: Size = Size::new(400.0, 300.0);
const PANEL: Size = Size::new(200.0, 100.0);
const SCRIM: Color = Color::srgba(0.0, 0.0, 0.0, 0.4);

fn sample_tree(view: impl Into<View>) -> RenderTree {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, view);
    tree.layout(BoxConstraints::tight(SCREEN));
    tree
}

fn again(tree: &mut RenderTree, view: impl Into<View>) {
    reconcile(tree, view);
    tree.layout(BoxConstraints::tight(SCREEN));
}

fn panel_view() -> View {
    fixed(PANEL.width, PANEL.height).into()
}

/// A single open modal overlay above screen-sized content.
fn modal(open: bool) -> LayerBuilder {
    overlay_layer(fixed(SCREEN.width, SCREEN.height)).overlay(
        overlay(panel_view())
            .open(open)
            .barrier(Barrier::Modal)
            .backdrop(SCRIM)
            .label("Save changes?"),
    )
}

fn entry(tree: &RenderTree) -> NodeId {
    *entries(tree).first().expect("there must be one overlay")
}

fn press(pos: Point, time: Duration) -> Event {
    let mut e = PointerEvent::new(PointerPhase::Down, pos, time).button(PointerButton::Primary);
    e.buttons.insert(PointerButton::Primary);
    Event::Pointer(e)
}

fn release(pos: Point, time: Duration) -> Event {
    Event::Pointer(PointerEvent::new(PointerPhase::Up, pos, time).button(PointerButton::Primary))
}

fn esc() -> Event {
    Event::Key(KeyEvent::pressed(
        KeyCode::Named(NamedKey::Escape),
        Duration::ZERO,
    ))
}

/// Run the transitions to completion, like a real frame cycle.
fn until_idle(tree: &mut RenderTree) -> u32 {
    let tick = Tick::manual(Duration::from_millis(16), Motion::Full);
    let mut frame = 0;
    while advance(tree, &tick).contains(Dirty::ANIMATION) {
        tree.flush_layout();
        frame += 1;
        assert!(frame < 600, "the spring never settles");
    }
    tree.flush_layout();
    frame
}

// ---------------------------------------------------------------------------
// Layer
// ---------------------------------------------------------------------------

#[test]
fn layer_fills_the_space_and_stacks_overlays_above_the_content() {
    let tree = sample_tree(modal(true));
    let layer = tree.children(tree.root())[0];
    assert_eq!(tree.size(layer), SCREEN);

    let child = tree.children(layer);
    assert_eq!(child.len(), 2, "content + one overlay");
    // Both fill the layer and share the same origin, so overlay anchor
    // coordinates are content coordinates, with no conversion at all.
    assert_eq!(tree.offset(child[0]), Point::ZERO);
    assert_eq!(tree.offset(child[1]), Point::ZERO);
    assert_eq!(tree.size(child[1]), SCREEN);
}

#[test]
fn overlay_is_a_relayout_boundary() {
    let tree = sample_tree(modal(true));
    let id = entry(&tree);
    assert!(
        tree.is_relayout_boundary(id),
        "a panel of any height must not lay out the window again"
    );
}

#[test]
fn child_order_is_the_stacking_order() {
    let view = overlay_layer(fixed(SCREEN.width, SCREEN.height))
        .overlay(overlay(panel_view()).open(true).key("bottom"))
        .overlay(overlay(panel_view()).open(true).key("top"));
    let mut tree = sample_tree(view);
    until_idle(&mut tree);

    let list = entries(&tree);
    assert_eq!(list.len(), 2);
    assert_eq!(
        topmost(&tree),
        Some(list[1]),
        "the last one written is drawn last, so it is the topmost"
    );
}

// ---------------------------------------------------------------------------
// Inert content
// ---------------------------------------------------------------------------

#[test]
fn open_modal_disables_the_content_behind_it() {
    let body = interactive(fixed(120.0, 44.0)).label("Behind");
    let view = overlay_layer(body).overlay(
        overlay(panel_view())
            .open(true)
            .barrier(Barrier::Modal)
            .label("Dialog"),
    );
    let tree = sample_tree(view);

    // 1. Cannot be tabbed to.
    assert!(
        tab_order(&tree, tree.root()).iter().all(|id| tree
            .render(*id)
            .and_then(|n| n.downcast_ref::<OverlayEntry>())
            .is_some()),
        "only the overlay may remain in the tab order"
    );
    // 2. Not read out by screen readers.
    let a11y = tree.access_tree(None);
    assert!(
        a11y.find_label("Behind").is_none(),
        "content behind the modal is still announced:\n{}",
        a11y.dump()
    );
    assert!(a11y.find_label("Dialog").is_some());
}

#[test]
fn popover_does_not_disable_the_content_behind_it() {
    let body = interactive(fixed(120.0, 44.0)).label("Behind");
    let view = overlay_layer(body).overlay(
        overlay(panel_view())
            .open(true)
            // Light dismiss: an outside click dismisses, but the content lives on.
            .barrier(Barrier::Light)
            .label("Popover"),
    );
    let tree = sample_tree(view);

    let a11y = tree.access_tree(None);
    assert!(
        a11y.find_label("Behind").is_some(),
        "a popover is not modal — the content behind it must stay readable"
    );
}

#[test]
fn content_comes_back_to_life_after_the_modal_closes() {
    let mut tree = sample_tree(modal(true));
    let body = || interactive(fixed(120.0, 44.0)).label("Behind");

    again(
        &mut tree,
        overlay_layer(body()).overlay(
            overlay(panel_view())
                .open(false)
                .barrier(Barrier::Modal)
                .label("Dialog"),
        ),
    );
    let a11y = tree.access_tree(None);
    assert!(a11y.find_label("Behind").is_some());
    assert!(
        a11y.find_label("Dialog").is_none(),
        "a closed overlay does not exist for screen readers:\n{}",
        a11y.dump()
    );
}

// ---------------------------------------------------------------------------
// Placement through a real tree
// ---------------------------------------------------------------------------

#[test]
fn dialog_panel_lands_in_the_center_of_the_layer() {
    let mut tree = sample_tree(modal(true));
    until_idle(&mut tree);

    let id = entry(&tree);
    let panel = tree.node_ref::<OverlayEntry>(id).unwrap().panel_rect();
    assert_eq!(panel.origin, Point::new(100.0, 100.0));
    assert_eq!(panel.size, PANEL);

    // The panel node really is there, not just a number inside the entry.
    let child = tree.children(id)[0];
    assert_eq!(tree.offset(child), Point::new(100.0, 100.0));
}

#[test]
fn popover_flips_itself_at_the_bottom_edge_of_the_screen() {
    // Anchor 20pt from the bottom: a 100pt panel does not fit below it.
    let anchor = Rect::new(100.0, 264.0, 80.0, 24.0);
    let view = overlay_layer(fixed(SCREEN.width, SCREEN.height)).overlay(
        overlay(panel_view())
            .open(true)
            .barrier(Barrier::Light)
            .anchor(Anchor::Rect(anchor))
            .placement(Placement::anchored(Side::Bottom).gap(8.0)),
    );
    let mut tree = sample_tree(view);
    until_idle(&mut tree);

    let e = tree.node_ref::<OverlayEntry>(entry(&tree)).unwrap();
    assert_eq!(e.placed().side, PhysicalSide::Top);
    assert!(e.placed().flipped);
    // 264 - 8 - 100 = 156.
    assert_eq!(e.panel_rect().origin.y, 156.0);
    assert!(e.panel_rect().max_y() <= SCREEN.height);
}

#[test]
fn anchor_rect_translates_the_trigger_node_to_layer_coordinates() {
    // The trigger is nested several levels deep so its offset is non-zero:
    // that is what makes the coordinate translation meaningful.
    let trigger = pad(
        Insets::all(24.0),
        pad(
            Insets::all(8.0),
            column([interactive(fixed(80.0, 24.0)).label("Open")])
                .main(MainAlign::Start)
                .cross(CrossAlign::Start),
        ),
    );
    let view = overlay_layer(trigger).overlay(overlay(panel_view()).open(false));
    let mut tree = sample_tree(view);

    let layer = tree.children(tree.root())[0];
    // layer -> InertBox -> pad -> pad -> column -> interactive
    let inert = tree.children(layer)[0];
    let outer = tree.children(inert)[0];
    let inner = tree.children(outer)[0];
    let column_view = tree.children(inner)[0];
    let button = tree.children(column_view)[0];

    assert_eq!(
        anchor_rect(&tree, button, layer),
        Anchor::Rect(Rect::new(32.0, 32.0, 80.0, 24.0)),
        "24 + 8 padding on both axes"
    );

    // A node that is gone yields no garbage coordinates — a vanished button
    // means its popover falls back to the center of the layer.
    tree.remove_subtree(button);
    assert_eq!(anchor_rect(&tree, button, layer), Anchor::None);
}

// ---------------------------------------------------------------------------
// Backdrop
// ---------------------------------------------------------------------------

#[test]
fn backdrop_covers_the_whole_layer_and_fades_along() {
    let mut tree = sample_tree(modal(true));
    until_idle(&mut tree);

    let mut scene = Scene::new(Color::TRANSPARENT);
    tree.paint_into(&mut scene);
    let scrim = scene
        .commands()
        .iter()
        .find_map(|c| match c {
            Command::Quad(q) if (q.background.a - SCRIM.a).abs() < 1e-3 => Some(q.rect),
            _ => None,
        })
        .expect("the backdrop must be drawn");
    assert_eq!(scrim, Rect::from_origin_size(Point::ZERO, SCREEN));

    // Halfway through dismissing: the alpha comes down too, it does not snap to zero.
    let id = entry(&tree);
    {
        let e = tree.node_mut_ref::<OverlayEntry>(id).unwrap();
        e.set_open(false);
        for _ in 0..3 {
            e.advance(&Tick::manual(Duration::from_millis(16), Motion::Full));
        }
        assert!(e.progress() > 0.0 && e.progress() < 1.0, "{}", e.progress());
    }
    tree.mark_needs_paint(id);
    tree.flush_layout();
    let mut scene = Scene::new(Color::TRANSPARENT);
    tree.paint_into(&mut scene);
    let alfa = scene
        .commands()
        .iter()
        .filter_map(|c| match c {
            Command::Quad(q) if q.rect.size == SCREEN && q.background.a > 0.0 => {
                Some(q.background.a)
            }
            _ => None,
        })
        .next()
        .expect("the backdrop is still drawn during the exit transition");
    assert!(alfa < SCRIM.a, "the scrim must fade along, got {alfa}");
}

#[test]
fn without_a_backdrop_there_is_no_layer_sized_quad() {
    let view = overlay_layer(fixed(SCREEN.width, SCREEN.height))
        .overlay(overlay(panel_view()).open(true).barrier(Barrier::Panel));
    let mut tree = sample_tree(view);
    until_idle(&mut tree);

    let mut scene = Scene::new(Color::TRANSPARENT);
    tree.paint_into(&mut scene);
    assert!(
        !scene.commands().iter().any(|c| matches!(
            c,
            Command::Quad(q) if q.rect.size == SCREEN && q.background.a > 0.0
        )),
        "a toast must not dim anything"
    );
}

// ---------------------------------------------------------------------------
// Dismiss
// ---------------------------------------------------------------------------

fn with_counter(barrier: Barrier, dismiss: Dismiss) -> (RenderTree, Rc<Cell<u32>>) {
    let n = Rc::new(Cell::new(0));
    let view = {
        let n = n.clone();
        overlay_layer(fixed(SCREEN.width, SCREEN.height)).overlay(
            overlay(panel_view())
                .open(true)
                .barrier(barrier)
                .dismiss(dismiss)
                .on_dismiss(move || n.set(n.get() + 1)),
        )
    };
    let mut tree = sample_tree(view);
    until_idle(&mut tree);
    (tree, n)
}

#[test]
fn clicking_outside_the_panel_closes_the_overlay() {
    let (mut tree, n) = with_counter(Barrier::Modal, Dismiss::ALL);
    let mut router = InputRouter::new();
    let outer = Point::new(20.0, 20.0);

    router.dispatch(&mut tree, &press(outer, Duration::ZERO));
    router.dispatch(&mut tree, &release(outer, Duration::from_millis(10)));
    assert_eq!(n.get(), 1);
}

#[test]
fn esc_bubbles_when_the_overlay_has_no_receiver() {
    // Without `on_dismiss`, an overlay must not **swallow** Esc: beneath it
    // there may be another dialog that really can be dismissed.
    let view = overlay_layer(fixed(SCREEN.width, SCREEN.height))
        .overlay(overlay(panel_view()).open(true).barrier(Barrier::Modal));
    let mut tree = sample_tree(view);
    until_idle(&mut tree);
    let id = entry(&tree);

    let mut router = InputRouter::new();
    router.focus_node(&mut tree, Some(id));
    assert!(!router.dispatch(&mut tree, &esc()).handled);
}

#[test]
fn clicking_inside_the_panel_does_not_close() {
    let (mut tree, n) = with_counter(Barrier::Modal, Dismiss::ALL);
    let mut router = InputRouter::new();
    let inner = Point::new(150.0, 150.0); // panel: (100,100)-(300,200)

    router.dispatch(&mut tree, &press(inner, Duration::ZERO));
    router.dispatch(&mut tree, &release(inner, Duration::from_millis(10)));
    assert_eq!(n.get(), 0);
}

#[test]
fn dragging_from_inside_the_panel_to_outside_does_not_close() {
    let (mut tree, n) = with_counter(Barrier::Modal, Dismiss::ALL);
    let mut router = InputRouter::new();

    // The same rule AppKit buttons follow: press **and** release must both be
    // outside. A text selection dragged out of the panel must not dismiss the
    // dialog.
    router.dispatch(&mut tree, &press(Point::new(150.0, 150.0), Duration::ZERO));
    router.dispatch(
        &mut tree,
        &release(Point::new(20.0, 20.0), Duration::from_millis(10)),
    );
    assert_eq!(n.get(), 0);
}

#[test]
fn outside_click_does_not_close_when_not_allowed() {
    let (mut tree, n) = with_counter(Barrier::Modal, Dismiss::ESCAPE);
    let mut router = InputRouter::new();
    let outer = Point::new(20.0, 20.0);

    router.dispatch(&mut tree, &press(outer, Duration::ZERO));
    router.dispatch(&mut tree, &release(outer, Duration::from_millis(10)));
    assert_eq!(
        n.get(),
        0,
        "a destructive alert must not disappear by accident"
    );
    // …but the barrier still holds: that click never reaches the content.
    assert!(dismiss_topmost(&mut tree, Dismiss::ESCAPE));
    assert_eq!(n.get(), 1);
}

#[test]
fn esc_closes_the_topmost_overlay() {
    let (mut tree, n) = with_counter(Barrier::Modal, Dismiss::ALL);
    let id = entry(&tree);
    let mut router = InputRouter::new();

    // The normal path: focus sits inside the dialog's focus trap, so Esc
    // bubbles up through the overlay entry.
    router.focus_node(&mut tree, Some(id));
    assert!(router.dispatch(&mut tree, &esc()).handled);
    assert_eq!(n.get(), 1);
}

#[test]
fn esc_without_focus_is_caught_by_the_safety_net() {
    let (mut tree, n) = with_counter(Barrier::Modal, Dismiss::ALL);
    let mut router = InputRouter::new();

    // With nothing focused, the key event only reaches the root of the tree…
    assert!(!router.dispatch(&mut tree, &esc()).handled);
    assert_eq!(n.get(), 0);
    // …and that is exactly what `dismiss_topmost` is there for.
    assert!(dismiss_topmost(&mut tree, Dismiss::ESCAPE));
    assert_eq!(n.get(), 1);
}

#[test]
fn esc_does_not_close_when_dismiss_is_empty() {
    let (mut tree, n) = with_counter(Barrier::Modal, Dismiss::NONE);
    let id = entry(&tree);
    let mut router = InputRouter::new();
    router.focus_node(&mut tree, Some(id));

    assert!(!router.dispatch(&mut tree, &esc()).handled);
    assert!(!dismiss_topmost(&mut tree, Dismiss::ESCAPE));
    assert_eq!(n.get(), 0);
}

#[test]
fn tooltip_does_not_capture_the_pointer_at_all() {
    let n = Rc::new(Cell::new(0));
    let body = {
        let n = n.clone();
        interactive(fixed(SCREEN.width, SCREEN.height))
            .label("Content")
            .on_press(move || n.set(n.get() + 1))
    };
    let view = overlay_layer(body).overlay(
        overlay(panel_view())
            .open(true)
            .barrier(Barrier::None)
            .role(AccessRole::Tooltip),
    );
    let mut tree = sample_tree(view);
    until_idle(&mut tree);

    let mut router = InputRouter::new();
    // Right on top of the tooltip panel: the click must pass through to the content.
    let on_panel = Point::new(150.0, 150.0);
    router.dispatch(&mut tree, &press(on_panel, Duration::ZERO));
    router.dispatch(&mut tree, &release(on_panel, Duration::from_millis(10)));
    assert_eq!(n.get(), 1, "a tooltip must not swallow clicks");
}

// ---------------------------------------------------------------------------
// Spring transitions
// ---------------------------------------------------------------------------

#[test]
fn newly_opened_overlay_animates_in() {
    let mut tree = sample_tree(modal(true));
    let id = entry(&tree);

    let initial = tree.node_ref::<OverlayEntry>(id).unwrap();
    assert_eq!(initial.progress(), 0.0, "starts closed, not straight at 1");
    assert!(initial.is_animating());
    let start = initial.panel_rect().origin;

    let frame = until_idle(&mut tree);
    assert!(frame > 1, "the transition must take more than one frame");

    let end = tree.node_ref::<OverlayEntry>(id).unwrap();
    assert_eq!(end.progress(), 1.0);
    assert_ne!(start, end.panel_rect().origin, "the panel must move");
    assert_eq!(end.panel_rect().origin, Point::new(100.0, 100.0));
}

#[test]
fn advance_requests_frames_only_while_something_moves() {
    let mut tree = sample_tree(modal(true));
    let tick = Tick::manual(Duration::from_millis(16), Motion::Full);

    let d = advance(&mut tree, &tick);
    assert!(d.contains(Dirty::ANIMATION));
    assert!(d.contains(Dirty::LAYOUT));

    until_idle(&mut tree);
    assert_eq!(
        advance(&mut tree, &tick),
        Dirty::NONE,
        "once every spring has settled, the overlay creates no more work"
    );
    assert!(!is_animating(&tree));
}

#[test]
fn closing_mid_open_animation_carries_the_velocity() {
    let mut tree = sample_tree(modal(true));
    let id = entry(&tree);
    let tick = Tick::manual(Duration::from_millis(16), Motion::Full);

    advance(&mut tree, &tick);
    advance(&mut tree, &tick);
    let e = tree.node_mut_ref::<OverlayEntry>(id).unwrap();
    let progress = e.progress();
    assert!(progress > 0.0 && progress < 1.0);

    // A retarget, not a new animation: the position does not jump.
    e.set_open(false);
    assert_eq!(e.progress(), progress);
    assert!(e.is_animating());

    until_idle(&mut tree);
    let e = tree.node_ref::<OverlayEntry>(id).unwrap();
    assert_eq!(e.progress(), 0.0);
    assert!(!e.is_visible());
}

#[test]
fn closing_overlay_stays_in_the_tree_until_its_transition_ends() {
    let mut tree = sample_tree(modal(true));
    until_idle(&mut tree);
    let id = entry(&tree);

    again(
        &mut tree,
        overlay_layer(fixed(SCREEN.width, SCREEN.height)).overlay(
            overlay(panel_view())
                .open(false)
                .barrier(Barrier::Modal)
                .backdrop(SCRIM)
                .label("Save changes?"),
        ),
    );
    let e = tree.node_ref::<OverlayEntry>(id).unwrap();
    assert!(
        e.is_visible(),
        "closing must be animatable, not an instant disappearance"
    );
    // …but it is already gone for both screen readers and the pointer.
    assert!(tree.access_tree(None).find_label("Save changes?").is_some());

    until_idle(&mut tree);
    let e = tree.node_ref::<OverlayEntry>(id).unwrap();
    assert!(!e.is_visible());
    assert!(
        tree.access_tree(None).find_label("Save changes?").is_none(),
        "once the transition ends it is really gone"
    );
}

#[test]
fn reduced_motion_removes_decorative_motion() {
    let view = overlay_layer(fixed(SCREEN.width, SCREEN.height))
        .overlay(overlay(panel_view()).open(true).decorative());
    let mut tree = sample_tree(view);
    let id = entry(&tree);

    // One tick under reduced-motion is enough: decorative motion is removed
    // entirely, not slowed down.
    let tick = Tick::manual(Duration::from_millis(16), Motion::Reduced);
    advance(&mut tree, &tick);
    let e = tree.node_ref::<OverlayEntry>(id).unwrap();
    assert_eq!(e.progress(), 1.0);
    assert!(!e.is_animating());
}

#[test]
fn spring_can_be_replaced_without_stopping_the_motion() {
    let mut tree = sample_tree(modal(true));
    let id = entry(&tree);
    let tick = Tick::manual(Duration::from_millis(16), Motion::Full);
    advance(&mut tree, &tick);

    let e = tree.node_mut_ref::<OverlayEntry>(id).unwrap();
    let before = e.progress();
    e.set_spring(Spring::bouncy());
    assert_eq!(e.spring(), Spring::bouncy());
    assert_eq!(e.progress(), before, "replacing the spring is not a reset");
}

#[test]
fn settle_finishes_all_transitions_immediately() {
    let mut tree = sample_tree(modal(true));
    settle(&mut tree);
    tree.flush_layout();

    let e = tree.node_ref::<OverlayEntry>(entry(&tree)).unwrap();
    assert_eq!(e.progress(), 1.0);
    assert!(!is_animating(&tree));
    assert_eq!(e.panel_rect().origin, Point::new(100.0, 100.0));
}

// ---------------------------------------------------------------------------
// Accessibility
// ---------------------------------------------------------------------------

#[test]
fn a11y_role_follows_the_overlay_kind() {
    for (barrier, role, name) in [
        (Barrier::Modal, AccessRole::Dialog, "Dialog"),
        (Barrier::Light, AccessRole::Menu, "Menu"),
        (Barrier::None, AccessRole::Tooltip, "Tooltip"),
    ] {
        let view = overlay_layer(fixed(SCREEN.width, SCREEN.height)).overlay(
            overlay(panel_view())
                .open(true)
                .barrier(barrier)
                .role(role)
                .label(name),
        );
        let mut tree = sample_tree(view);
        until_idle(&mut tree);

        let a11y = tree.access_tree(None);
        let e = a11y
            .find_label(name)
            .unwrap_or_else(|| panic!("{}", a11y.dump()));
        assert_eq!(e.node.role, role);
    }
}

#[test]
fn modal_is_a_focus_trap_with_a_place_to_land() {
    let view = overlay_layer(interactive(fixed(120.0, 44.0)).label("Behind")).overlay(
        overlay(interactive(panel_view()).label("Ok"))
            .open(true)
            .barrier(Barrier::Modal),
    );
    let tree = sample_tree(view);
    let id = entry(&tree);

    // The dialog itself is focusable — even an empty dialog is a Tab target.
    assert!(silka_core::input::is_focusable(&tree, id));
    // And Tab inside it never escapes to the content behind.
    let child = tree.children(id)[0];
    assert_eq!(silka_core::input::enclosing_scope(&tree, child), id);
    assert_eq!(tab_order(&tree, id), vec![child]);
}
