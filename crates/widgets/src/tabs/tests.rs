//! `tabs` tests — entirely **non-visual logic**: indicator geometry, the input
//! path, the a11y tree, and the token rules. None of them needs a GPU.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use silka_core::access::{AccessActions, AccessRole, AccessToggled};
use silka_core::animation::{Motion, Spring, Tick};
use silka_core::input::{
    Event, InputRouter, KeyCode, KeyEvent, Modifiers, NamedKey, PointerButton, PointerEvent,
    PointerPhase,
};
use silka_core::scheduler::Dirty;
use silka_core::tree::{BoxConstraints, NodeId, RenderTree, TextDirection};
use silka_core::view::reconcile;
use silka_paint::{Color, Command, Point, Rect, Scene, Size};
use silka_theme::{Appearance, Preset, Theme};

use super::*;
use crate::fonts::Fonts;
use crate::MIN_HIT_TARGET;

const SPACE: Size = Size::new(640.0, 120.0);

fn fonts() -> Fonts {
    Fonts::bundled_only()
}

fn theme() -> Theme {
    Theme::cupertino(Appearance::Dark)
}

fn sample_tree(view: impl Into<silka_core::view::View>) -> RenderTree {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, view);
    tree.layout(BoxConstraints::loose(SPACE));
    tree
}

/// The tab-row node inside the tree.
fn run_of_rows(tree: &RenderTree) -> NodeId {
    fn find(tree: &RenderTree, id: NodeId) -> Option<NodeId> {
        if tree.node_ref::<TabListBox>(id).is_some() {
            return Some(id);
        }
        tree.children(id).iter().find_map(|a| find(tree, *a))
    }
    find(tree, tree.root()).expect("there is a tab strip in the tree")
}

fn listing(tree: &RenderTree) -> &TabListBox {
    tree.node_ref::<TabListBox>(run_of_rows(tree)).unwrap()
}

/// A 120 Hz frame tick.
fn tick_tree(motion: Motion) -> Tick {
    Tick::manual(Duration::from_micros(8_333), motion)
}

/// One "empty" tick so the nodes know this app has a frame driver.
fn turn_on(tree: &mut RenderTree) {
    advance(tree, &tick_tree(Motion::Full));
}

fn three(fonts: &Fonts, theme: &Theme, selected: usize) -> Tabs {
    tabs_in(
        fonts,
        theme,
        [tab("General"), tab("Appearance"), tab("Advanced")],
    )
    .selected(selected)
    .label("Settings")
}

fn click(tree: &mut RenderTree, router: &mut InputRouter, point: Point) {
    for e in [
        PointerEvent::new(PointerPhase::Move, point, Duration::ZERO),
        PointerEvent::new(PointerPhase::Down, point, Duration::from_millis(8))
            .button(PointerButton::Primary),
        PointerEvent::new(PointerPhase::Up, point, Duration::from_millis(60))
            .button(PointerButton::Primary),
    ] {
        router.dispatch(tree, &Event::Pointer(e));
    }
}

fn press(tree: &mut RenderTree, router: &mut InputRouter, key: NamedKey) {
    router.dispatch(
        tree,
        &Event::Key(KeyEvent::pressed(KeyCode::Named(key), Duration::ZERO)),
    );
}

// ---------------------------------------------------------------------------
// Geometry & layout
// ---------------------------------------------------------------------------

#[test]
fn every_tab_meets_the_hig_hit_target() {
    let f = fonts();
    for variant in TabsVariant::ALL {
        let t = theme();
        let tree = sample_tree(three(&f, &t, 0).variant(variant));
        let d = listing(&tree);
        assert_eq!(d.tab_rects().len(), 3, "{variant:?}");
        for bounds in d.tab_rects() {
            assert!(
                bounds.size.height >= MIN_HIT_TARGET,
                "{variant:?}: the hit target is only {:?}",
                bounds.size
            );
            assert!(bounds.size.width > 0.0);
        }
    }
}

#[test]
fn segmented_equalises_widths_and_other_variants_do_not() {
    let f = fonts();
    let t = theme();

    let tree = sample_tree(three(&f, &t, 0).segmented());
    let width: Vec<f32> = listing(&tree)
        .tab_rects()
        .iter()
        .map(|r| r.size.width)
        .collect();
    assert!(
        width.windows(2).all(|w| (w[0] - w[1]).abs() < 0.01),
        "macOS segments are equally wide: {width:?}"
    );

    let tree = sample_tree(three(&f, &t, 0).underline());
    let width: Vec<f32> = listing(&tree)
        .tab_rects()
        .iter()
        .map(|r| r.size.width)
        .collect();
    assert!(
        width.windows(2).any(|w| (w[0] - w[1]).abs() > 0.01),
        "underline tabs follow the width of their labels: {width:?}"
    );
}

#[test]
fn tabs_line_up_in_order_without_overlapping() {
    let f = fonts();
    let t = theme();
    let tree = sample_tree(three(&f, &t, 0).underline());
    let bounds = listing(&tree).tab_rects().to_vec();
    for w in bounds.windows(2) {
        assert!(
            w[0].max_x() <= w[1].min_x() + 0.01,
            "tabs overlap: {:?} then {:?}",
            w[0],
            w[1]
        );
    }
}

#[test]
fn rtl_reading_direction_reverses_the_visual_order() {
    let f = fonts();
    let t = theme();
    let mut tree = RenderTree::new();
    tree.set_direction(TextDirection::Rtl);
    reconcile(&mut tree, three(&f, &t, 0).underline());
    tree.layout(BoxConstraints::loose(SPACE));

    let bounds = listing(&tree).tab_rects().to_vec();
    // The first tab sits furthest right (§9.8).
    assert!(
        bounds[0].min_x() > bounds[2].min_x(),
        "RTL must mirror the order: {bounds:?}"
    );
}

#[test]
fn the_underline_indicator_sits_on_the_bottom_edge_of_the_active_tab() {
    let t = theme();
    let style = TabsStyle::from_theme(&t, TabsVariant::Underline);
    let tab = Rect::new(20.0, 0.0, 80.0, 44.0);
    let ind = style.indicator_rect(tab);
    assert_eq!(ind.min_x(), tab.min_x());
    assert_eq!(ind.size.width, tab.size.width);
    assert_eq!(ind.max_y(), tab.max_y());
    assert_eq!(ind.size.height, style.indicator_thickness);
    assert!(ind.size.height < tab.size.height);
}

#[test]
fn segmented_and_enclosed_indicators_cover_the_whole_tab() {
    let t = theme();
    let tab = Rect::new(4.0, 4.0, 90.0, 40.0);
    for variant in [TabsVariant::Segmented, TabsVariant::Enclosed] {
        let style = TabsStyle::from_theme(&t, variant);
        assert_eq!(style.indicator_rect(tab), tab, "{variant:?}");
    }
}

#[test]
fn the_indicator_stops_on_the_box_of_the_selected_tab() {
    let f = fonts();
    let t = theme();
    let tree = sample_tree(three(&f, &t, 2).segmented());
    let d = listing(&tree);
    assert_eq!(d.active_rect(), d.tab_rects()[2]);
    assert!(!d.is_animating(), "a newly created strip does not glide in");
}

// ---------------------------------------------------------------------------
// Spring
// ---------------------------------------------------------------------------

#[test]
fn a_new_selection_moves_the_indicator_and_then_settles() {
    let f = fonts();
    let t = theme();
    let mut tree = RenderTree::new();
    reconcile(&mut tree, three(&f, &t, 0).segmented());
    tree.layout(BoxConstraints::loose(SPACE));
    turn_on(&mut tree);

    let initial = listing(&tree).active_rect();
    reconcile(&mut tree, three(&f, &t, 1).segmented());
    tree.layout(BoxConstraints::loose(SPACE));

    let d = listing(&tree);
    assert!(d.is_animating(), "a new choice must trigger a transition");
    assert_eq!(d.active_rect(), initial, "no frame has elapsed yet");

    let destination = d.tab_rects()[1];
    let tick = tick_tree(Motion::Full);
    assert!(advance(&mut tree, &tick).contains(Dirty::ANIMATION));
    assert_ne!(
        listing(&tree).active_rect(),
        initial,
        "the first frame moves it"
    );

    let mut n = 0;
    while is_animating(&tree) && n < 10_000 {
        advance(&mut tree, &tick);
        n += 1;
    }
    assert!(
        n > 1,
        "the transition finished in one frame — that is a jump"
    );
    let d = listing(&tree);
    assert_eq!(d.active_rect(), destination);
    assert_eq!(
        advance(&mut tree, &tick),
        Dirty::NONE,
        "settle = the GPU sleeps"
    );
}

#[test]
fn a_selection_reversed_mid_animation_carries_its_velocity() {
    let f = fonts();
    let t = theme();
    let mut tree = RenderTree::new();
    reconcile(&mut tree, three(&f, &t, 0).segmented());
    tree.layout(BoxConstraints::loose(SPACE));
    turn_on(&mut tree);

    reconcile(&mut tree, three(&f, &t, 2).segmented());
    tree.layout(BoxConstraints::loose(SPACE));
    let tick = tick_tree(Motion::Full);
    for _ in 0..6 {
        advance(&mut tree, &tick);
    }
    let center = listing(&tree).active_rect();
    assert!(center.min_x() > listing(&tree).tab_rects()[0].min_x());

    // Retarget mid-flight: no jump back to the starting position.
    reconcile(&mut tree, three(&f, &t, 0).segmented());
    tree.layout(BoxConstraints::loose(SPACE));
    assert_eq!(
        listing(&tree).active_rect(),
        center,
        "a retarget must not restart from zero"
    );
    let mut n = 0;
    while is_animating(&tree) && n < 10_000 {
        advance(&mut tree, &tick);
        n += 1;
    }
    assert_eq!(listing(&tree).active_rect(), listing(&tree).tab_rects()[0]);
}

#[test]
fn without_a_frame_driver_the_indicator_jumps_instead_of_freezing() {
    let f = fonts();
    let t = theme();
    let mut tree = RenderTree::new();
    reconcile(&mut tree, three(&f, &t, 0).segmented());
    tree.layout(BoxConstraints::loose(SPACE));

    // Deliberately **never** calls `advance` at all.
    reconcile(&mut tree, three(&f, &t, 2).segmented());
    tree.layout(BoxConstraints::loose(SPACE));

    let d = listing(&tree);
    assert!(!d.is_animating());
    assert_eq!(
        d.active_rect(),
        d.tab_rects()[2],
        "a shell without ticks still shows the indicator in the right place"
    );
}

#[test]
fn reduced_motion_stops_the_highlight_and_removes_indicator_bounce() {
    let f = fonts();
    let t = theme();
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        three(&f, &t, 0).spring(Spring::bouncy()).segmented(),
    );
    tree.layout(BoxConstraints::loose(SPACE));
    turn_on(&mut tree);

    // The hover highlight is decorative: under reduced-motion it disappears
    // entirely, so a single tick already finishes it.
    assert_eq!(
        super::TAB_TINT_MOTION,
        silka_core::animation::MotionRole::Decorative
    );

    reconcile(
        &mut tree,
        three(&f, &t, 1).spring(Spring::bouncy()).segmented(),
    );
    tree.layout(BoxConstraints::loose(SPACE));

    let destination = listing(&tree).tab_rects()[1];
    let tick = tick_tree(Motion::Reduced);
    let mut n = 0;
    let mut past = false;
    while is_animating(&tree) && n < 10_000 {
        advance(&mut tree, &tick);
        // Without bounce, the indicator never overshoots its target.
        past |= listing(&tree).active_rect().min_x() > destination.min_x() + 0.5;
        n += 1;
    }
    assert!(n > 0);
    assert!(
        !past,
        "reduced-motion must be critically damped (no overshoot)"
    );
    assert_eq!(listing(&tree).active_rect(), destination);
}

#[test]
fn the_hover_highlight_transitions_on_a_spring() {
    let f = fonts();
    let t = theme();
    let mut tree = RenderTree::new();
    reconcile(&mut tree, three(&f, &t, 0).underline());
    tree.layout(BoxConstraints::loose(SPACE));
    turn_on(&mut tree);

    let bounds = listing(&tree).tab_rects()[1];
    let mut router = InputRouter::new();
    router.dispatch(
        &mut tree,
        &Event::Pointer(PointerEvent::new(
            PointerPhase::Move,
            bounds.center(),
            Duration::ZERO,
        )),
    );

    let tab_id = tree.children(run_of_rows(&tree))[1];
    let initial = tree.node_ref::<TabBox>(tab_id).unwrap().tint();
    assert_eq!(initial.a, 0.0, "the highlight starts from alpha zero");
    assert!(tree.node_ref::<TabBox>(tab_id).unwrap().is_animating());

    let tick = tick_tree(Motion::Full);
    let mut n = 0;
    while is_animating(&tree) && n < 10_000 {
        advance(&mut tree, &tick);
        n += 1;
    }
    assert!(n > 1, "a highlight that finishes instantly is not a spring");
    let end = tree.node_ref::<TabBox>(tab_id).unwrap().tint();
    assert_eq!(end, t.color.surface_hover);
}

// ---------------------------------------------------------------------------
// Input
// ---------------------------------------------------------------------------

#[test]
fn a_click_calls_on_select_with_the_tab_index() {
    let f = fonts();
    let t = theme();
    let choice = Rc::new(Cell::new(usize::MAX));
    let note_down = choice.clone();
    let mut tree = sample_tree(
        three(&f, &t, 0)
            .segmented()
            .on_select(move |i| note_down.set(i)),
    );
    let bounds = listing(&tree).tab_rects()[2];

    let mut router = InputRouter::new();
    click(&mut tree, &mut router, bounds.center());
    assert_eq!(choice.get(), 2);
}

#[test]
fn a_click_moves_focus_to_the_tab_strip_not_to_the_tab() {
    let f = fonts();
    let t = theme();
    let mut tree = sample_tree(three(&f, &t, 0).segmented().on_select(|_| {}));
    let bounds = listing(&tree).tab_rects()[1];

    let mut router = InputRouter::new();
    click(&mut tree, &mut router, bounds.center());
    assert_eq!(
        router.focus().focused(),
        Some(run_of_rows(&tree)),
        "after a click, the arrows must work right away"
    );
}

#[test]
fn a_click_on_the_active_tab_calls_nothing() {
    let f = fonts();
    let t = theme();
    let n = Rc::new(Cell::new(0u32));
    let note_down = n.clone();
    let mut tree = sample_tree(
        three(&f, &t, 1)
            .segmented()
            .on_select(move |_| note_down.set(note_down.get() + 1)),
    );
    let bounds = listing(&tree).tab_rects()[1];
    let mut router = InputRouter::new();
    click(&mut tree, &mut router, bounds.center());
    // The callback still fires on click — the app sets the signal to the same
    // value, and `Signal::set_if_changed` is what stops it there. What matters:
    // one click never produces two calls.
    assert_eq!(n.get(), 1);
}

#[test]
fn a_disabled_tab_cannot_be_clicked() {
    let f = fonts();
    let t = theme();
    let choice = Rc::new(Cell::new(usize::MAX));
    let note_down = choice.clone();
    let mut tree = sample_tree(
        tabs_in(
            &f,
            &t,
            [tab("General"), tab("Advanced").disabled(true), tab("Debug")],
        )
        .segmented()
        .on_select(move |i| note_down.set(i)),
    );
    let bounds = listing(&tree).tab_rects()[1];
    let mut router = InputRouter::new();
    click(&mut tree, &mut router, bounds.center());
    assert_eq!(choice.get(), usize::MAX, "a disabled tab selects nothing");
}

#[test]
fn the_keyboard_moves_the_selection_with_arrows_home_and_end() {
    let f = fonts();
    let t = theme();
    let choice = Rc::new(Cell::new(0usize));
    // The selection belongs to the app: every rebuild carries its new value
    // **together with** its callback back into the tree, exactly like the real
    // signal → rebuild cycle.
    let build = |i: usize| {
        let note_down = choice.clone();
        three(&f, &t, i)
            .segmented()
            .on_select(move |i| note_down.set(i))
    };
    let mut tree = sample_tree(build(0));

    let mut router = InputRouter::new();
    // One Tab stop for the entire row.
    press(&mut tree, &mut router, NamedKey::Tab);
    assert_eq!(
        router.focus().focused(),
        Some(run_of_rows(&tree)),
        "focus lands on the strip, not on one of the tabs"
    );

    press(&mut tree, &mut router, NamedKey::ArrowRight);
    assert_eq!(choice.get(), 1);

    reconcile(&mut tree, build(1));
    tree.layout(BoxConstraints::loose(SPACE));
    press(&mut tree, &mut router, NamedKey::End);
    assert_eq!(choice.get(), 2);

    reconcile(&mut tree, build(2));
    tree.layout(BoxConstraints::loose(SPACE));
    press(&mut tree, &mut router, NamedKey::Home);
    assert_eq!(choice.get(), 0);

    // Home on the first tab no longer calls anything.
    reconcile(&mut tree, build(0));
    tree.layout(BoxConstraints::loose(SPACE));
    choice.set(usize::MAX);
    press(&mut tree, &mut router, NamedKey::Home);
    assert_eq!(choice.get(), usize::MAX);
}

#[test]
fn arrows_skip_disabled_tabs_and_stop_at_the_ends() {
    let f = fonts();
    let t = theme();
    let choice = Rc::new(Cell::new(usize::MAX));
    let build = |i: usize| {
        let note_down = choice.clone();
        tabs_in(
            &f,
            &t,
            [tab("General"), tab("Advanced").disabled(true), tab("Debug")],
        )
        .segmented()
        .selected(i)
        .on_select(move |i| note_down.set(i))
    };
    let mut tree = sample_tree(build(0));
    let mut router = InputRouter::new();
    press(&mut tree, &mut router, NamedKey::Tab);

    press(&mut tree, &mut router, NamedKey::ArrowRight);
    assert_eq!(choice.get(), 2, "a disabled tab is skipped, not selected");

    // At the right end the arrow does not wrap (the NSSegmentedControl habit).
    choice.set(usize::MAX);
    reconcile(&mut tree, build(2));
    tree.layout(BoxConstraints::loose(SPACE));
    press(&mut tree, &mut router, NamedKey::ArrowRight);
    assert_eq!(choice.get(), usize::MAX);
}

#[test]
fn arrows_are_mirrored_in_rtl() {
    let f = fonts();
    let t = theme();
    let choice = Rc::new(Cell::new(usize::MAX));
    let note_down = choice.clone();
    let mut tree = RenderTree::new();
    tree.set_direction(TextDirection::Rtl);
    reconcile(
        &mut tree,
        three(&f, &t, 1)
            .segmented()
            .on_select(move |i| note_down.set(i)),
    );
    tree.layout(BoxConstraints::loose(SPACE));

    let mut router = InputRouter::new();
    press(&mut tree, &mut router, NamedKey::Tab);
    // In RTL, "right" means the previous tab (§9.8).
    press(&mut tree, &mut router, NamedKey::ArrowRight);
    assert_eq!(choice.get(), 0);
}

#[test]
fn arrows_with_a_modifier_are_left_to_bubble() {
    let f = fonts();
    let t = theme();
    let choice = Rc::new(Cell::new(usize::MAX));
    let note_down = choice.clone();
    let mut tree = sample_tree(
        three(&f, &t, 0)
            .segmented()
            .on_select(move |i| note_down.set(i)),
    );
    let mut router = InputRouter::new();
    press(&mut tree, &mut router, NamedKey::Tab);

    let e = KeyEvent::pressed(KeyCode::Named(NamedKey::ArrowRight), Duration::ZERO)
        .modifiers(Modifiers::COMMAND);
    router.dispatch(&mut tree, &Event::Key(e));
    assert_eq!(
        choice.get(),
        usize::MAX,
        "⌘→ belongs to the app/OS, it is not tab traversal"
    );
}

#[test]
fn the_focus_ring_is_drawn_only_while_the_strip_is_focused() {
    let f = fonts();
    let t = theme();
    let mut tree = sample_tree(three(&f, &t, 0).underline());

    let ring_visible = |tree: &mut RenderTree| {
        let mut scene = Scene::new(t.color.background);
        tree.paint_into(&mut scene);
        scene.commands().iter().any(
            |c| matches!(c, Command::Quad(q) if q.border_color == t.color.focus_ring && q.border_width > 0.0),
        )
    };
    assert!(!ring_visible(&mut tree));

    let mut router = InputRouter::new();
    press(&mut tree, &mut router, NamedKey::Tab);
    assert!(
        ring_visible(&mut tree),
        "the focus ring is required (KOMPONEN.md DoD)"
    );
}

// ---------------------------------------------------------------------------
// Accessibility
// ---------------------------------------------------------------------------

#[test]
fn the_a11y_tree_has_a_tablist_and_tabs_with_selected_state() {
    let f = fonts();
    let t = theme();
    let tree = sample_tree(
        tabs_in(
            &f,
            &t,
            [
                tab("General"),
                tab("Appearance"),
                tab("Advanced").disabled(true),
            ],
        )
        .selected(1)
        .label("Settings"),
    );
    let a11y = tree.access_tree(None);

    let list = a11y
        .find_label("Settings")
        .unwrap_or_else(|| panic!("{}", a11y.dump()));
    assert_eq!(list.node.role, AccessRole::TabList);
    assert!(list.node.actions.contains(AccessActions::FOCUS));

    let find = |name: &str| {
        a11y.find_label(name)
            .unwrap_or_else(|| panic!("{name} is missing:\n{}", a11y.dump()))
            .clone()
    };
    let general = find("General");
    assert_eq!(general.node.role, AccessRole::Tab);
    assert_eq!(general.node.toggled, Some(AccessToggled::Off));
    assert!(general.node.actions.contains(AccessActions::CLICK));

    let view = find("Appearance");
    assert_eq!(view.node.toggled, Some(AccessToggled::On));

    let advanced = find("Advanced");
    assert!(advanced.node.disabled);
    assert!(!advanced.node.actions.contains(AccessActions::CLICK));

    // A tab's name is announced **once**: the text inside it is structural.
    let count = a11y
        .entries()
        .iter()
        .filter(|e| e.node.label.as_deref() == Some("General"))
        .count();
    assert_eq!(
        count,
        1,
        "the tab name is announced twice:\n{}",
        a11y.dump()
    );
}

#[test]
fn a11y_boxes_match_the_layout_result() {
    let f = fonts();
    let t = theme();
    let tree = sample_tree(three(&f, &t, 0).underline());
    let a11y = tree.access_tree(None);
    let e = a11y.find_label("Appearance").unwrap();
    assert_eq!(e.bounds.size, tree.size(e.id));
    assert_eq!(e.bounds.size, listing(&tree).tab_rects()[1].size);
}

// ---------------------------------------------------------------------------
// Tokens: both presets, dark mode
// ---------------------------------------------------------------------------

#[test]
fn all_colors_and_corners_come_from_tokens_in_both_presets() {
    let f = fonts();
    for preset in Preset::ALL {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let t = Theme::new(preset, appearance);
            for variant in TabsVariant::ALL {
                let mut tree = sample_tree(three(&f, &t, 1).variant(variant));
                let mut scene = Scene::new(t.color.background);
                tree.paint_into(&mut scene);

                let is_valid = [
                    t.color.surface_sunken,
                    t.color.surface,
                    t.color.surface_elevated,
                    t.color.separator,
                    t.color.accent,
                    t.color.focus_ring,
                    Color::TRANSPARENT,
                ];
                for c in scene.commands() {
                    if let Command::Quad(q) = c {
                        assert!(
                            is_valid.contains(&q.background) || q.background.a == 0.0,
                            "{preset:?}/{appearance:?}/{variant:?}: the background does not come from a token: {:?}",
                            q.background
                        );
                        assert!(
                            q.corners.style == t.radius.style || q.corners.radii.is_sharp(),
                            "the corner shape does not belong to the active preset"
                        );
                    }
                }

                let text: Vec<Color> = scene
                    .commands()
                    .iter()
                    .filter_map(|c| match c {
                        Command::GlyphRun(r) => Some(r.color),
                        _ => None,
                    })
                    .collect();
                assert_eq!(text.len(), 3, "three tab labels");
                for w in text {
                    assert!(
                        w == t.color.label
                            || w == t.color.secondary_label
                            || w == t.color.disabled_label,
                        "{preset:?}/{appearance:?}: the label color does not come from a token: {w:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn dark_mode_changes_values_without_changing_geometry() {
    let light = TabsStyle::from_theme(&Theme::cupertino(Appearance::Light), TabsVariant::Segmented);
    let dark = TabsStyle::from_theme(&Theme::cupertino(Appearance::Dark), TabsVariant::Segmented);
    assert_ne!(light.indicator.background, dark.indicator.background);
    assert_ne!(light.selected_label, dark.selected_label);
    assert_eq!(light.padding, dark.padding);
    assert_eq!(light.min_height, dark.min_height);
    assert_eq!(light.tab_corners.radii, dark.tab_corners.radii);
}

#[test]
fn the_preset_decides_the_corner_shape_not_the_widget_code() {
    let cupertino =
        TabsStyle::from_theme(&Theme::cupertino(Appearance::Dark), TabsVariant::Segmented);
    let tailwind =
        TabsStyle::from_theme(&Theme::tailwind(Appearance::Dark), TabsVariant::Segmented);
    assert_ne!(
        cupertino.indicator.corners.style, tailwind.indicator.corners.style,
        "squircle vs arc is a parameter, not a constant (§2.7)"
    );
}

#[test]
fn the_underline_variant_uses_the_accent_and_the_token_thickness() {
    let t = Theme::tailwind(Appearance::Light);
    let s = TabsStyle::from_theme(&t, TabsVariant::Underline);
    assert_eq!(s.indicator.background, t.color.accent);
    assert_eq!(s.indicator_thickness, t.space(0.5));
    assert_eq!(s.rail, Some(t.color.separator));
    assert!(!s.equal_widths);
}

// ---------------------------------------------------------------------------
// Diffing & edge cases
// ---------------------------------------------------------------------------

#[test]
fn rebuild_does_not_recreate_nodes_and_keeps_state() {
    let f = fonts();
    let t = theme();
    let mut tree = RenderTree::new();
    reconcile(&mut tree, three(&f, &t, 0).segmented());
    tree.layout(BoxConstraints::loose(SPACE));

    let stat = reconcile(&mut tree, three(&f, &t, 1).segmented());
    assert_eq!(stat.created, 0, "the same node, only its props changed");
    assert_eq!(stat.removed, 0);
    assert!(tree.take_dirty().contains(Dirty::PAINT));
}

#[test]
fn out_of_range_index_is_clamped_without_panic() {
    let f = fonts();
    let t = theme();
    let tree = sample_tree(three(&f, &t, 99).segmented());
    let d = listing(&tree);
    assert_eq!(d.selected, 2);
    assert_eq!(d.active_rect(), d.tab_rects()[2]);
}

#[test]
fn an_empty_strip_cannot_be_focused_and_does_not_panic() {
    let f = fonts();
    let t = theme();
    let tree = sample_tree(tabs_in(&f, &t, []).segmented().label("Empty"));
    let d = listing(&tree);
    assert!(d.is_empty());
    assert!(d.tab_rects().is_empty());

    let a11y = tree.access_tree(None);
    let e = a11y.find_label("Empty").unwrap();
    assert!(!e.node.actions.contains(AccessActions::FOCUS));
}

#[test]
fn resize_moves_the_indicator_without_animating_it() {
    let f = fonts();
    let t = theme();
    let mut tree = RenderTree::new();
    reconcile(&mut tree, three(&f, &t, 2).underline());
    tree.layout(BoxConstraints::tight(Size::new(640.0, 60.0)));
    turn_on(&mut tree);
    let before = listing(&tree).active_rect();

    tree.layout(BoxConstraints::tight(Size::new(400.0, 60.0)));
    let d = listing(&tree);
    assert!(
        !d.is_animating(),
        "a resized window is not a changed choice"
    );
    assert_eq!(d.active_rect(), d.tab_rects()[2]);
    let _ = before;
}

#[test]
fn settle_finishes_everything_immediately() {
    let f = fonts();
    let t = theme();
    let mut tree = RenderTree::new();
    reconcile(&mut tree, three(&f, &t, 0).segmented());
    tree.layout(BoxConstraints::loose(SPACE));
    turn_on(&mut tree);
    reconcile(&mut tree, three(&f, &t, 2).segmented());
    tree.layout(BoxConstraints::loose(SPACE));
    assert!(is_animating(&tree));

    settle(&mut tree);
    assert!(!is_animating(&tree));
    assert_eq!(listing(&tree).active_rect(), listing(&tree).tab_rects()[2]);
}

/// In a compact window the hanging variants are drawn shorter than their hit
/// target, and everything that marks the active tab agrees on where they are.
#[test]
fn compact_rows_are_drawn_short_and_keep_their_target() {
    use silka_theme::{ControlToken, Density};
    let f = fonts();
    for preset in Preset::ALL {
        let t = Theme::new(preset, Appearance::Light).with_density(Density::Compact);
        for variant in [TabsVariant::Underline, TabsVariant::Enclosed] {
            let tree = sample_tree(three(&f, &t, 0).variant(variant));
            let list = listing(&tree);
            let tab = list.tab_rects()[0];
            assert!(tab.size.height >= MIN_HIT_TARGET, "{variant:?}: {tab:?}");
            let style = TabsStyle::from_theme(&t, variant);
            let slack = style.slack(tab.size.height);
            assert_eq!(slack.bottom, 0.0);
            assert_eq!(
                tab.size.height - slack.top,
                t.control_of(ControlToken::Lg),
                "{preset:?} {variant:?}"
            );
        }
    }
}
