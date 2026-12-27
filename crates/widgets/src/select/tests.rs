//! `select` tests — entirely without a GPU and without system fonts (§9.5).
//!
//! Two layers, deliberately kept apart: the state rules ([`SelectState`]) are
//! tested as pure functions, and everything else goes through a real render
//! tree — layout, input, the a11y tree, and the draw commands — so that not a
//! single claim holds only on paper.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use silka_core::access::{AccessActions, AccessRole};
use silka_core::animation::{Motion, Tick};
use silka_core::input::{
    Event, InputRouter, KeyCode, KeyEvent, NamedKey, PointerButton, PointerEvent, PointerPhase,
};
use silka_core::signals::Runtime;
use silka_core::tree::{BoxConstraints, NodeId, RenderTree};
use silka_core::view::{column, reconcile, View};
use silka_paint::{Color, Command, Point, Rect, Scene, Size};
use silka_theme::{Appearance, Preset, SpaceToken, Theme};

use super::*;
use crate::overlay::{self, overlay_layer};
use crate::Fonts;
use crate::MIN_HIT_TARGET;

const SPACE: Size = Size::new(640.0, 480.0);
const OPTIONS: [&str; 4] = ["Rupiah", "Dollar (US)", "Euro", "Yen"];

fn theme() -> Theme {
    Theme::cupertino(Appearance::Dark)
}

fn sample_tree(view: impl Into<View>) -> RenderTree {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, view);
    tree.layout(BoxConstraints::tight(SPACE));
    tree
}

/// The first node of type `T` in the tree.
fn find<T: silka_core::tree::RenderNode>(tree: &RenderTree, id: NodeId) -> Option<NodeId> {
    if tree.node_ref::<T>(id).is_some() {
        return Some(id);
    }
    tree.children(id)
        .iter()
        .find_map(|child| find::<T>(tree, *child))
}

fn trigger_rect(tree: &RenderTree) -> NodeId {
    find::<SelectTrigger>(tree, tree.root()).expect("the select trigger is in the tree")
}

fn row(tree: &RenderTree) -> Vec<NodeId> {
    let mut out = Vec::new();
    fn traverse(tree: &RenderTree, id: NodeId, out: &mut Vec<NodeId>) {
        if tree.node_ref::<SelectOption>(id).is_some() {
            out.push(id);
        }
        for child in tree.children(id) {
            traverse(tree, *child, out);
        }
    }
    traverse(tree, tree.root(), &mut out);
    out
}

/// Wrap a view in a flex container.
///
/// Not decoration: the overlay layer hands its content **tight** constraints,
/// and a control handed tight constraints is obliged to fill them (Flutter-style
/// box constraints). It is the column in between that returns the control to its
/// natural size — exactly what happens on a real page.
fn own(view: impl Into<View>) -> View {
    column([view.into()]).into()
}

/// The full page: the trigger inside the content, the popup in the overlay layer.
fn page_view(s: &Select) -> View {
    overlay_layer(own(s.trigger())).overlay(s.popup()).into()
}

fn test_select(fonts: &Fonts, t: &Theme, state: SelectState) -> Select {
    select_in(fonts, t, OPTIONS).label("Currency").state(state)
}

fn scene(tree: &mut RenderTree, t: &Theme) -> Scene {
    let mut s = Scene::new(t.color.background);
    tree.paint_into(&mut s);
    s
}

fn click(router: &mut InputRouter, tree: &mut RenderTree, point: Point) {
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

fn press(router: &mut InputRouter, tree: &mut RenderTree, code: KeyCode) {
    router.dispatch(
        tree,
        &Event::Key(KeyEvent::pressed(code, Duration::from_millis(10))),
    );
}

// ---------------------------------------------------------------------------
// State rules — pure functions
// ---------------------------------------------------------------------------

#[test]
fn opening_highlights_the_selected_one() {
    let mut s = SelectState::with_selected(2);
    assert!(s.apply(SelectIntent::Open(Rect::new(10.0, 20.0, 100.0, 44.0)), 4, 4));
    assert!(s.open);
    assert_eq!(
        s.highlight, 2,
        "the popup opens with the highlight on the active choice"
    );
    assert_eq!(s.anchor, Anchor::Rect(Rect::new(10.0, 20.0, 100.0, 44.0)));
}

#[test]
fn highlight_is_clamped_to_the_valid_range() {
    let mut s = SelectState::new();
    s.apply(SelectIntent::Highlight(99), 4, 4);
    assert_eq!(s.highlight, 3);
    s.apply(SelectIntent::Highlight(0), 4, 4);
    assert_eq!(s.highlight, 0);

    // An empty list must not produce any index at all.
    let mut empty = SelectState::new();
    empty.apply(SelectIntent::Highlight(5), 0, 4);
    assert_eq!(empty.highlight, 0);
    assert_eq!(empty.selected, None);
}

#[test]
fn choosing_closes_and_stores_the_choice() {
    let mut s = SelectState::new();
    s.apply(SelectIntent::Open(Rect::default()), 4, 4);
    assert!(s.apply(SelectIntent::Commit(3), 4, 4));
    assert_eq!(s.selected, Some(3));
    assert!(!s.open, "choosing always closes the popup");
    // An out-of-range commit is clamped, not turned into a phantom index.
    s.apply(SelectIntent::Commit(9), 4, 4);
    assert_eq!(s.selected, Some(3));
}

#[test]
fn intent_that_changes_nothing_reports_unchanged() {
    let mut s = SelectState::with_selected(1);
    assert!(!s.apply(SelectIntent::Close, 4, 4), "already closed");
    assert!(!s.apply(SelectIntent::Highlight(1), 4, 4), "already there");
}

#[test]
fn scroll_window_follows_the_highlight_as_little_as_possible() {
    // 10 options, 4 visible rows.
    let mut s = SelectState::new();
    s.apply(SelectIntent::Open(Rect::default()), 10, 4);
    assert_eq!(s.first_visible, 0);

    // Down to the last visible row: the window has not moved yet.
    for i in 1..=3 {
        s.apply(SelectIntent::Highlight(i), 10, 4);
        assert_eq!(s.first_visible, 0, "highlight {i} is still visible");
    }
    // Going past it shifts the window by **one** row, never a jump.
    s.apply(SelectIntent::Highlight(4), 10, 4);
    assert_eq!(s.first_visible, 1);
    s.apply(SelectIntent::Highlight(9), 10, 4);
    assert_eq!(
        s.first_visible, 6,
        "the last row sticks to the bottom of the window"
    );
    // Back up to the top.
    s.apply(SelectIntent::Highlight(0), 10, 4);
    assert_eq!(s.first_visible, 0);
    assert_eq!(s.scroll_offset(44.0), 0.0);
    s.apply(SelectIntent::Highlight(9), 10, 4);
    assert_eq!(s.scroll_offset(44.0), 6.0 * 44.0);
}

#[test]
fn typeahead_searches_case_insensitively() {
    let options: Vec<String> = OPTIONS.iter().map(|s| s.to_string()).collect();
    assert_eq!(find_prefix(&options, "do"), Some(1));
    assert_eq!(find_prefix(&options, "y"), Some(3));
    assert_eq!(find_prefix(&options, "z"), None);
    assert_eq!(find_prefix(&options, ""), None);
}

#[test]
fn triangle_flips_direction_when_open() {
    // Closed: the topmost bar is the widest (pointing down).
    assert!(bar_width(8.0, 0, 0.0) > bar_width(8.0, 4, 0.0));
    // Open: the other way round.
    assert!(bar_width(8.0, 0, 1.0) < bar_width(8.0, 4, 1.0));
    // Mid-animation they are all the same width — no bar blows up.
    assert!((bar_width(8.0, 0, 0.5) - bar_width(8.0, 4, 0.5)).abs() < 1e-5);
    for i in 0..5 {
        for p in [0.0, 0.25, 0.5, 1.0] {
            let w = bar_width(8.0, i, p);
            assert!((0.0..=8.0).contains(&w), "strip {i} @ {p} = {w}");
        }
    }
}

// ---------------------------------------------------------------------------
// Shape & tokens
// ---------------------------------------------------------------------------

#[test]
fn trigger_hit_target_is_44pt_and_rows_use_the_menu_row_token() {
    use silka_theme::ControlToken;

    let f = Fonts::bundled_only();
    let t = theme();
    let s = test_select(&f, &t, SelectState::with_selected(0)).open(true);
    let mut tree = sample_tree(page_view(&s));
    overlay::settle(&mut tree);
    tree.layout(BoxConstraints::tight(SPACE));

    // The trigger is a control: the medium control token, clamped up by the
    // HIG floor. It must still answer 44pt under every density.
    let size = tree.size(trigger_rect(&tree));
    assert!(
        size.height >= t.hit_target_of(ControlToken::Md),
        "the trigger is only {size:?} (HIG asks for {MIN_HIT_TARGET}pt)"
    );
    assert!(size.width > 0.0);

    // Popup rows are content, not controls: the menu-row token, no 44pt floor.
    // A 12-option popup at 44pt a row is a second window, not a menu.
    let wanted = t.control_of(ControlToken::MenuRow);
    let row = row(&tree);
    assert_eq!(row.len(), OPTIONS.len());
    for id in row {
        assert_eq!(
            tree.size(id).height,
            wanted,
            "row {id:?} must be MenuRow tall ({wanted}pt), not 44pt"
        );
    }
}

#[test]
fn width_is_measured_from_the_longest_choice() {
    let f = Fonts::bundled_only();
    let t = theme();
    let short = select_in(&f, &t, ["A", "B"]);
    let length = select_in(&f, &t, ["A", "A choice that is really very long indeed"]);
    assert!(
        length.width_value() > short.width_value(),
        "the width must follow the longest choice: {} vs {}",
        length.width_value(),
        short.width_value()
    );

    // An explicit width wins, and the trigger really is that wide.
    let forced = select_in(&f, &t, OPTIONS).width(320.0);
    assert_eq!(forced.width_value(), 320.0);
    let tree = sample_tree(own(forced.trigger()));
    assert_eq!(tree.size(trigger_rect(&tree)).width, 320.0);
}

#[test]
fn panel_is_as_wide_as_the_trigger_in_both_presets() {
    let f = Fonts::bundled_only();
    for preset in Preset::ALL {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let t = Theme::new(preset, appearance);
            let s = test_select(&f, &t, SelectState::with_selected(0)).open(true);
            let mut tree = sample_tree(page_view(&s));
            overlay::settle(&mut tree);
            tree.layout(BoxConstraints::tight(SPACE));

            let trigger_width = tree.size(trigger_rect(&tree)).width;
            let panel = tree
                .node_ref::<crate::overlay::OverlayEntry>(
                    find::<crate::overlay::OverlayEntry>(&tree, tree.root()).expect("overlay"),
                )
                .expect("overlay")
                .panel_rect();
            assert_eq!(
                panel.size.width, trigger_width,
                "{preset:?}/{appearance:?}: the panel must be as wide as its trigger"
            );
            assert!(panel.size.height > 0.0);
        }
    }
}

#[test]
fn all_colors_come_from_tokens_in_both_presets() {
    let f = Fonts::bundled_only();
    for preset in Preset::ALL {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let t = Theme::new(preset, appearance);
            let s = test_select(&f, &t, SelectState::with_selected(1)).open(true);
            let mut tree = sample_tree(page_view(&s));
            overlay::settle(&mut tree);
            crate::motion::settle(&mut tree);
            tree.layout(BoxConstraints::tight(SPACE));
            let sc = scene(&mut tree, &t);

            let is_valid = |c: Color| {
                c.a == 0.0
                    || c == t.color.surface
                    || c == t.color.surface_hover
                    || c == t.color.surface_pressed
                    || c == t.color.surface_elevated
                    || c == t.color.accent
                    || c == t.color.accent_muted
                    || c == t.color.label
                    || c == t.color.secondary_label
                    || c == t.color.tertiary_label
                    || c == t.color.separator
                    || c == t.color.border
                    || c == t.color.focus_ring
            };
            for cmd in sc.commands() {
                match cmd {
                    Command::Quad(q) => {
                        assert!(
                            is_valid(q.background),
                            "{preset:?}/{appearance:?}: the background does not come from a token {:?}",
                            q.background
                        );
                        assert!(
                            q.border_width == 0.0 || is_valid(q.border_color),
                            "{preset:?}/{appearance:?}: the border does not come from a token {:?}",
                            q.border_color
                        );
                        // The corner style always belongs to the preset
                        // (squircle vs arc).
                        assert_eq!(q.corners.style, t.radius.style);
                    }
                    Command::GlyphRun(r) => assert!(
                        is_valid(r.color),
                        "{preset:?}/{appearance:?}: the text does not come from a token {:?}",
                        r.color
                    ),
                    _ => {}
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Accessibility
// ---------------------------------------------------------------------------

#[test]
fn trigger_is_announced_as_a_button_with_a_value_and_an_open_action() {
    let f = Fonts::bundled_only();
    let t = theme();
    let shut = sample_tree(page_view(&test_select(
        &f,
        &t,
        SelectState::with_selected(1),
    )));
    let a11y = shut.access_tree(None);
    let e = a11y
        .find_label("Currency")
        .unwrap_or_else(|| panic!("{}", a11y.dump()));
    assert_eq!(e.node.role, AccessRole::Button);
    assert_eq!(e.node.value.as_deref(), Some("Dollar (US)"));
    assert!(e.node.actions.contains(AccessActions::CLICK));
    assert!(e.node.actions.contains(AccessActions::FOCUS));
    assert!(
        e.node.actions.contains(AccessActions::EXPAND),
        "a closed select announces that it can be opened:\n{}",
        a11y.dump()
    );

    // The control's name is announced once, not twice (label + inner text).
    let count = a11y
        .entries()
        .iter()
        .filter(|x| x.node.label.as_deref() == Some("Currency"))
        .count();
    assert_eq!(count, 1, "{}", a11y.dump());

    // A closed popup does not exist at all for assistive technology.
    assert!(a11y.find_role(AccessRole::MenuItem).is_none());
}

#[test]
fn open_popup_becomes_a_menu_with_marked_items() {
    let f = Fonts::bundled_only();
    let t = theme();
    let s = test_select(&f, &t, SelectState::with_selected(2)).open(true);
    let mut tree = sample_tree(page_view(&s));
    overlay::settle(&mut tree);
    tree.layout(BoxConstraints::tight(SPACE));

    let a11y = tree.access_tree(None);
    let trigger_rect = a11y.find_label("Currency").expect("trigger");
    assert!(
        trigger_rect.node.actions.contains(AccessActions::COLLAPSE),
        "an open select announces that it can be closed"
    );

    let menu = a11y
        .find_role(AccessRole::Menu)
        .unwrap_or_else(|| panic!("{}", a11y.dump()));
    assert_eq!(menu.node.label.as_deref(), Some("Currency"));

    let item: Vec<_> = a11y
        .entries()
        .iter()
        .filter(|e| e.node.role == AccessRole::MenuItem)
        .collect();
    assert_eq!(item.len(), OPTIONS.len(), "{}", a11y.dump());
    for (i, e) in item.iter().enumerate() {
        assert_eq!(e.node.label.as_deref(), Some(OPTIONS[i]));
        assert!(e.node.actions.contains(AccessActions::CLICK));
        let must = if i == 2 {
            silka_core::access::AccessToggled::On
        } else {
            silka_core::access::AccessToggled::Off
        };
        assert_eq!(e.node.toggled, Some(must), "item {i}");
    }
}

// ---------------------------------------------------------------------------
// Interaction
// ---------------------------------------------------------------------------

/// Assemble a select page whose state lives in a signal, then run `f` against a
/// tree that is always rebuilt from the latest state.
struct Test {
    /// The signal runtime must outlive the test: the signals die with it.
    _rt: Runtime,
    fonts: Fonts,
    theme: Theme,
    state: silka_core::signals::Signal<SelectState>,
    tree: RenderTree,
    router: InputRouter,
    picked: Rc<RefCell<Vec<usize>>>,
}

impl Test {
    fn new(initial: SelectState) -> Self {
        let rt = Runtime::new();
        let state = rt.signal(initial);
        let mut test = Self {
            _rt: rt,
            fonts: Fonts::bundled_only(),
            theme: theme(),
            state,
            tree: RenderTree::new(),
            router: InputRouter::new(),
            picked: Rc::new(RefCell::new(Vec::new())),
        };
        test.build();
        test
    }

    fn select(&self) -> Select {
        let note_down = self.picked.clone();
        select_in(&self.fonts, &self.theme, OPTIONS)
            .label("Currency")
            .bind(self.state)
            .max_visible(3)
            .on_select(move |i| note_down.borrow_mut().push(i))
    }

    /// One "frame": rebuild the view from the latest state, then lay it out.
    fn build(&mut self) {
        let s = self.select();
        let view = overlay_layer(own(s.trigger())).overlay(s.popup());
        reconcile(&mut self.tree, view);
        self.tree.layout(BoxConstraints::tight(SPACE));
        overlay::settle(&mut self.tree);
        crate::motion::settle(&mut self.tree);
        self.tree.layout(BoxConstraints::tight(SPACE));
        let _ = self.router.sync(&mut self.tree);
    }

    fn state(&self) -> SelectState {
        self.state.peek()
    }

    fn trigger_box(&self) -> Rect {
        self.tree.bounds(trigger_rect(&self.tree))
    }

    fn click(&mut self, point: Point) {
        click(&mut self.router, &mut self.tree, point);
        self.build();
    }

    fn press(&mut self, code: KeyCode) {
        press(&mut self.router, &mut self.tree, code);
        self.build();
    }

    /// Press a key at a specific time — the gap between keystrokes is exactly
    /// what decides whether typeahead extends the prefix or starts a new one.
    fn press_at(&mut self, code: KeyCode, ms: u64) {
        self.router.dispatch(
            &mut self.tree,
            &Event::Key(KeyEvent::pressed(code, Duration::from_millis(ms))),
        );
        self.build();
    }

    fn focus_trigger(&mut self) {
        let id = trigger_rect(&self.tree);
        self.router.focus_node(&mut self.tree, Some(id));
        self.build();
    }
}

#[test]
fn click_opens_then_choosing_a_row_closes_and_changes_the_value() {
    let mut u = Test::new(SelectState::new());
    assert!(!u.state().open);
    assert_eq!(u.state().selected, None);

    let bounds = u.trigger_box();
    u.click(bounds.center());
    assert!(u.state().open, "a click opens the popup");
    // The anchor is the trigger's actual rect, not a guess.
    assert_eq!(u.state().anchor, Anchor::Rect(bounds));

    let row = row(&u.tree);
    assert_eq!(row.len(), OPTIONS.len());
    let target = u.tree.bounds(row[2]).center();
    u.click(target);
    assert_eq!(u.state().selected, Some(2));
    assert!(!u.state().open, "choosing closes the popup");
    assert_eq!(*u.picked.borrow(), vec![2], "on_select is called once");
}

#[test]
fn clicking_outside_the_panel_closes_without_changing_the_choice() {
    let mut u = Test::new(SelectState::with_selected(1));
    let bounds = u.trigger_box();
    u.click(bounds.center());
    assert!(u.state().open);

    // Bottom-right corner of the layer: far from any panel.
    u.click(Point::new(SPACE.width - 4.0, SPACE.height - 4.0));
    assert!(!u.state().open, "a click outside closes the popup");
    assert_eq!(u.state().selected, Some(1), "the choice does not change");
    assert!(u.picked.borrow().is_empty());
}

#[test]
fn keyboard_opens_navigates_and_chooses_without_a_mouse() {
    let mut u = Test::new(SelectState::new());
    u.focus_trigger();

    // Space opens; the highlight starts at the active option (none yet = 0).
    u.press(KeyCode::Named(NamedKey::Space));
    assert!(u.state().open);
    assert_eq!(u.state().highlight, 0);

    u.press(KeyCode::Named(NamedKey::ArrowDown));
    u.press(KeyCode::Named(NamedKey::ArrowDown));
    assert_eq!(u.state().highlight, 2);
    u.press(KeyCode::Named(NamedKey::ArrowUp));
    assert_eq!(u.state().highlight, 1);
    u.press(KeyCode::Named(NamedKey::End));
    assert_eq!(u.state().highlight, OPTIONS.len() - 1);
    u.press(KeyCode::Named(NamedKey::Home));
    assert_eq!(u.state().highlight, 0);

    // An arrow at the end does not wrap — it stops (the native menu habit).
    u.press(KeyCode::Named(NamedKey::ArrowUp));
    assert_eq!(u.state().highlight, 0);

    u.press(KeyCode::Named(NamedKey::ArrowDown));
    u.press(KeyCode::Named(NamedKey::Enter));
    assert_eq!(u.state().selected, Some(1));
    assert!(!u.state().open);
    assert_eq!(*u.picked.borrow(), vec![1]);
}

#[test]
fn two_quick_arrows_before_the_next_frame_are_still_two_steps() {
    // Keystrokes arriving faster than frames must not be lost: the node keeps
    // its own highlight instead of waiting for props to come back.
    let mut u = Test::new(SelectState::new());
    u.focus_trigger();
    u.press(KeyCode::Named(NamedKey::Space));

    press(
        &mut u.router,
        &mut u.tree,
        KeyCode::Named(NamedKey::ArrowDown),
    );
    press(
        &mut u.router,
        &mut u.tree,
        KeyCode::Named(NamedKey::ArrowDown),
    );
    assert_eq!(u.state().highlight, 2, "two arrows = two steps");
}

#[test]
fn escape_closes_the_popup_without_choosing() {
    let mut u = Test::new(SelectState::with_selected(0));
    u.focus_trigger();
    u.press(KeyCode::Named(NamedKey::ArrowDown));
    assert!(u.state().open, "the down arrow opens a closed popup");
    u.press(KeyCode::Named(NamedKey::ArrowDown));
    assert_eq!(u.state().highlight, 1);

    u.press(KeyCode::Named(NamedKey::Escape));
    assert!(!u.state().open);
    assert_eq!(
        u.state().selected,
        Some(0),
        "Esc does not change the choice"
    );
}

#[test]
fn typeahead_jumps_to_the_matching_choice() {
    let mut u = Test::new(SelectState::new());
    u.focus_trigger();

    // Closed: typing selects outright (macOS pop-up button).
    u.press_at(KeyCode::Character('y'), 100);
    assert_eq!(u.state().selected, Some(3));
    assert!(!u.state().open);

    // Open: typing only moves the highlight. The gap is long, so the earlier
    // prefix has been forgotten and "E" stands on its own.
    u.press(KeyCode::Named(NamedKey::Space));
    u.press_at(KeyCode::Character('E'), 3_000);
    assert_eq!(u.state().highlight, 2, "uppercase letters match too");
    assert_eq!(
        u.state().selected,
        Some(3),
        "the highlight is not the choice"
    );

    // Letters arriving in quick succession pile up into one prefix: "d" then
    // "o" searches for "do", not "o".
    u.press_at(KeyCode::Character('d'), 4_000);
    assert_eq!(u.state().highlight, 1, "\"d\" → Dollar (US)");
    u.press_at(KeyCode::Character('o'), 4_100);
    assert_eq!(u.state().highlight, 1, "\"do\" is still Dollar (US)");

    // A prefix that matches nothing falls back to the last letter, not silence.
    u.press_at(KeyCode::Character('r'), 4_200);
    assert_eq!(u.state().highlight, 0, "\"dor\" fails → \"r\" → Rupiah");
}

#[test]
fn passing_pointer_moves_the_highlight() {
    let mut u = Test::new(SelectState::new());
    let bounds = u.trigger_box();
    u.click(bounds.center());

    let row = row(&u.tree);
    let point = u.tree.bounds(row[2]).center();
    u.router.dispatch(
        &mut u.tree,
        &Event::Pointer(PointerEvent::new(
            PointerPhase::Move,
            point,
            Duration::from_millis(20),
        )),
    );
    u.build();
    assert_eq!(u.state().highlight, 2);
    assert!(u.state().open, "hover closes nothing");
}

#[test]
fn disabled_select_cannot_be_opened_or_reached_by_tab() {
    let f = Fonts::bundled_only();
    let t = theme();
    let opened = Rc::new(RefCell::new(0u32));
    let note_down = opened.clone();
    let s = select_in(&f, &t, OPTIONS)
        .label("Currency")
        .selected(Some(0))
        .disabled(true)
        .on_intent(move |_| *note_down.borrow_mut() += 1);
    let mut tree = sample_tree(page_view(&s));
    let mut router = InputRouter::new();

    let bounds = tree.bounds(trigger_rect(&tree));
    click(&mut router, &mut tree, bounds.center());
    assert_eq!(*opened.borrow(), 0, "a disabled control reports nothing");

    let a11y = tree.access_tree(None);
    let e = a11y.find_label("Currency").expect("is still announced");
    assert!(e.node.disabled, "announced as dimmed, not missing");
    assert!(!e.node.actions.contains(AccessActions::CLICK));
    assert!(!e.node.is_focusable(), "not part of the Tab order");
}

// ---------------------------------------------------------------------------
// Animation
// ---------------------------------------------------------------------------

#[test]
fn hover_reaches_the_new_color_on_a_spring_not_a_jump() {
    let f = Fonts::bundled_only();
    let t = theme();
    let s = test_select(&f, &t, SelectState::with_selected(0));
    let mut tree = sample_tree(own(s.trigger()));
    let mut router = InputRouter::new();
    let id = trigger_rect(&tree);

    let idle = tree.node_ref::<SelectTrigger>(id).unwrap().background();
    assert_eq!(idle, t.color.surface);

    let center = tree.bounds(id).center();
    router.dispatch(
        &mut tree,
        &Event::Pointer(PointerEvent::new(
            PointerPhase::Move,
            center,
            Duration::ZERO,
        )),
    );
    {
        let n = tree.node_ref::<SelectTrigger>(id).unwrap();
        assert_eq!(n.background_target(), t.color.surface_hover);
        assert_eq!(n.background(), idle, "does not move before a frame arrives");
        assert!(n.is_animating());
    }

    // One tick: the color moves toward the target without jumping to it.
    let tick = Tick::manual(Duration::from_millis(8), Motion::Full);
    assert!(crate::motion::advance(&mut tree, &tick).contains(silka_core::scheduler::Dirty::PAINT));
    let n = tree.node_ref::<SelectTrigger>(id).unwrap();
    assert_ne!(n.background(), idle, "the spring must move");
    assert_ne!(n.background(), t.color.surface_hover, "not there yet");

    // Run to settle, then it truly comes to rest.
    for _ in 0..200 {
        crate::motion::advance(&mut tree, &tick);
    }
    let n = tree.node_ref::<SelectTrigger>(id).unwrap();
    assert_eq!(n.background(), t.color.surface_hover);
    assert!(
        !n.is_animating(),
        "the GPU may sleep once the spring is done"
    );
}

#[test]
fn reduced_motion_finishes_the_motion_without_dropping_it() {
    let f = Fonts::bundled_only();
    let t = theme();
    let s = test_select(&f, &t, SelectState::with_selected(0));
    let mut tree = sample_tree(own(s.trigger()));
    let mut router = InputRouter::new();
    let id = trigger_rect(&tree);
    let center = tree.bounds(id).center();
    router.dispatch(
        &mut tree,
        &Event::Pointer(PointerEvent::new(
            PointerPhase::Move,
            center,
            Duration::ZERO,
        )),
    );

    let tick = Tick::manual(Duration::from_millis(16), Motion::Reduced);
    for _ in 0..200 {
        crate::motion::advance(&mut tree, &tick);
    }
    let n = tree.node_ref::<SelectTrigger>(id).unwrap();
    assert_eq!(
        n.background(),
        t.color.surface_hover,
        "reduced-motion still reaches the correct state"
    );
    assert!(!n.is_animating());
}

#[test]
fn indicator_triangle_animates_when_the_popup_opens() {
    let f = Fonts::bundled_only();
    let t = theme();
    let shut = test_select(&f, &t, SelectState::with_selected(0));
    let mut tree = sample_tree(own(shut.trigger()));
    let id = trigger_rect(&tree);
    assert_eq!(
        tree.node_ref::<SelectTrigger>(id).unwrap().open_progress(),
        0.0
    );

    let is_open = test_select(&f, &t, SelectState::with_selected(0)).open(true);
    reconcile(&mut tree, own(is_open.trigger()));
    {
        let n = tree.node_ref::<SelectTrigger>(id).unwrap();
        assert!(n.is_animating(), "opening the popup rotates the indicator");
        assert_eq!(
            n.open_progress(),
            0.0,
            "does not move before a frame arrives"
        );
    }
    let tick = Tick::manual(Duration::from_millis(16), Motion::Full);
    for _ in 0..200 {
        crate::motion::advance(&mut tree, &tick);
    }
    assert_eq!(
        tree.node_ref::<SelectTrigger>(id).unwrap().open_progress(),
        1.0
    );
}

#[test]
fn highlighted_row_moves_toward_the_highlight_background() {
    let f = Fonts::bundled_only();
    let t = theme();
    let mut s = SelectState::with_selected(0);
    s.apply(SelectIntent::Open(Rect::default()), OPTIONS.len(), 4);
    s.apply(SelectIntent::Highlight(2), OPTIONS.len(), 4);
    let mut tree = sample_tree(page_view(&test_select(&f, &t, s)));
    overlay::settle(&mut tree);
    crate::motion::settle(&mut tree);

    let row = row(&tree);
    let is_highlighted = tree.node_ref::<SelectOption>(row[2]).unwrap();
    assert!(is_highlighted.is_highlighted());
    assert_eq!(is_highlighted.background(), t.color.surface_hover);

    let selected = tree.node_ref::<SelectOption>(row[0]).unwrap();
    assert!(selected.is_selected());
    assert_eq!(selected.background(), t.color.accent_muted);

    let idle = tree.node_ref::<SelectOption>(row[1]).unwrap();
    assert_eq!(idle.background().a, 0.0, "an idle row draws nothing");
}

// ---------------------------------------------------------------------------
// Long popup
// ---------------------------------------------------------------------------

#[test]
fn long_list_has_a_limited_height_and_can_be_scrolled() {
    let f = Fonts::bundled_only();
    let t = theme();
    let many: Vec<String> = (0..20).map(|i| format!("Choice {i}")).collect();
    let mut state = SelectState::new();
    state.apply(SelectIntent::Open(Rect::default()), many.len(), 5);
    state.apply(SelectIntent::Highlight(19), many.len(), 5);

    let s = select_in(&f, &t, many.clone())
        .label("Long")
        .max_visible(5)
        .state(state);
    assert!(s.is_scrollable());
    assert_eq!(s.visible_rows(), 5);

    let mut tree = sample_tree(page_view(&s));
    overlay::settle(&mut tree);
    tree.layout(BoxConstraints::tight(SPACE));

    let entry = find::<crate::overlay::OverlayEntry>(&tree, tree.root()).expect("overlay");
    let panel = tree
        .node_ref::<crate::overlay::OverlayEntry>(entry)
        .unwrap()
        .panel_rect();
    let max_height = s.row_height() * 5.0 + t.space(1.0) * 2.0 + t.space_of(SpaceToken::Px) * 2.0;
    assert!(
        panel.size.height <= max_height + 1.0,
        "panel {} exceeds {} visible rows",
        panel.size.height,
        s.visible_rows()
    );

    // A highlight on the last row shifts the window so that the row really
    // does land inside the visible panel.
    let row = row(&tree);
    let last = tree.bounds(row[19]);
    assert!(
        last.max_y() <= panel.max_y() + 1.0 && last.min_y() >= panel.min_y() - 1.0,
        "highlighted row {last:?} is outside panel {panel:?}"
    );
}

/// A layer that does not start at the window's origin — a page beside a
/// sidebar. The popup must hang from the trigger, not from the trigger's window
/// position measured from the layer's corner.
#[test]
fn anchor_is_sent_in_layer_coordinates_not_window_ones() {
    use silka_core::view::{fixed, row};

    let fonts = Fonts::bundled_only();
    let t = theme();
    let intents: Rc<RefCell<Vec<SelectIntent>>> = Rc::default();
    let sink = intents.clone();
    let s =
        test_select(&fonts, &t, SelectState::new()).on_intent(move |i| sink.borrow_mut().push(i));
    let mut tree = sample_tree(row([View::from(fixed(120.0, 10.0)), page_view(&s)]));
    let id = trigger_rect(&tree);
    let trigger = tree.bounds(id);
    assert_eq!(trigger.min_x(), 120.0);

    click(&mut InputRouter::new(), &mut tree, trigger.center());
    crate::advance(
        &mut tree,
        &Tick::manual(Duration::from_millis(8), Motion::Full),
    );

    let mut state = SelectState::new();
    for i in intents.borrow().iter() {
        state.apply(*i, OPTIONS.len(), OPTIONS.len());
    }
    assert!(state.open);
    assert_eq!(
        state.anchor,
        Anchor::Rect(Rect::new(
            0.0,
            trigger.min_y(),
            trigger.size.width,
            trigger.size.height
        ))
    );
}

/// Swapping the preset must resize the trigger and the open rows, exactly as
/// if the page had been built in the new preset.
#[test]
fn a_preset_switch_lays_the_select_out_again() {
    let fonts = Fonts::bundled_only();
    let mut state = SelectState::with_selected(1);
    state.open = true;
    let page = |t: &Theme| page_view(&test_select(&fonts, t, state));
    let sizes = |tree: &RenderTree| {
        let mut out = vec![tree.size(trigger_rect(tree))];
        out.extend(row(tree).iter().map(|id| tree.size(*id)));
        out
    };

    let after = Theme::tailwind(Appearance::Dark);
    let mut tree = sample_tree(page(&theme()));
    reconcile(&mut tree, page(&after));
    tree.perform_layout(BoxConstraints::tight(SPACE));
    assert_eq!(sizes(&tree), sizes(&sample_tree(page(&after))));
}
