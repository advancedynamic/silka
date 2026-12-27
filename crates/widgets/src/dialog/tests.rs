//! Tests for `dialog()` as a whole.
//!
//! [`crate::overlay`] already tests its own geometry, backdrop, dismissal, and
//! spring transition; what is tested here is **what the dialog adds**: the
//! per-OS button convention, the keyboard default button, the cancel action
//! wired to Esc, and the `KOMPONEN.md` Definition of Done (both presets, dark
//! mode, a11y, hit target, reduced-motion).

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use silka_core::access::{AccessActions, AccessRole};
use silka_core::animation::{Motion, Spring, Tick};
use silka_core::input::{
    Event, InputRouter, KeyCode, KeyEvent, NamedKey, PointerButton, PointerEvent, PointerPhase,
};
use silka_core::scheduler::Dirty;
use silka_core::tree::{BoxConstraints, NodeId, RenderTree};
use silka_core::view::{fixed, reconcile, View};
use silka_paint::{Color, Command, Point, Scene, Size};
use silka_theme::{Appearance, Preset};

use super::*;
use crate::motion::{advance, settle};
use crate::overlay::{dismiss_topmost, entries, overlay_layer, OverlayEntry};

const SCREEN: Size = Size::new(640.0, 480.0);

fn fonts() -> Fonts {
    // No system fonts: test results must not depend on whatever fonts happen
    // to be installed on the CI machine (§9.5).
    Fonts::bundled_only()
}

fn theme() -> Theme {
    Theme::cupertino(Appearance::Dark)
}

fn sample_tree(view: impl Into<View>) -> RenderTree {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, view);
    tree.layout(BoxConstraints::tight(SCREEN));
    tree
}

/// An open dialog over screen-sized content, done animating.
fn open(d: DialogBuilder) -> RenderTree {
    let mut tree =
        sample_tree(overlay_layer(fixed(SCREEN.width, SCREEN.height)).overlay(d.open(true)));
    settle(&mut tree);
    tree.flush_layout();
    tree
}

fn entry(tree: &RenderTree) -> NodeId {
    *entries(tree).first().expect("there must be one overlay")
}

fn panel(tree: &RenderTree) -> silka_paint::Rect {
    tree.node_ref::<OverlayEntry>(entry(tree))
        .expect("overlay")
        .panel_rect()
}

fn scene(tree: &mut RenderTree) -> Scene {
    let mut s = Scene::new(Color::TRANSPARENT);
    tree.paint_into(&mut s);
    s
}

fn button_key(code: NamedKey) -> Event {
    Event::Key(KeyEvent::pressed(KeyCode::Named(code), Duration::ZERO))
}

fn press(pos: Point) -> Event {
    let mut e =
        PointerEvent::new(PointerPhase::Down, pos, Duration::ZERO).button(PointerButton::Primary);
    e.buttons.insert(PointerButton::Primary);
    Event::Pointer(e)
}

fn release(pos: Point) -> Event {
    Event::Pointer(
        PointerEvent::new(PointerPhase::Up, pos, Duration::from_millis(10))
            .button(PointerButton::Primary),
    )
}

/// A counter that can be handed to an action.
fn tally_up() -> (Rc<Cell<u32>>, impl Fn() + Clone) {
    let n = Rc::new(Cell::new(0u32));
    let write = {
        let n = n.clone();
        move || n.set(n.get() + 1)
    };
    (n, write)
}

// ---------------------------------------------------------------------------
// Per-OS convention
// ---------------------------------------------------------------------------

fn name(actions: &[DialogAction]) -> Vec<&str> {
    actions.iter().map(DialogAction::label).collect()
}

#[test]
fn button_order_follows_each_os_convention() {
    let written = || {
        vec![
            action("Save").confirm(),
            action("Cancel").cancel(),
            action("Don't Save"),
        ]
    };

    // macOS/GNOME: default farthest right, cancel to its left, the rest on the
    // far left.
    let mac = ButtonOrder::ConfirmLast.arrange(written());
    assert_eq!(name(&mac), ["Don't Save", "Cancel", "Save"]);

    // Windows: exactly its mirror image.
    let win = ButtonOrder::ConfirmFirst.arrange(written());
    assert_eq!(name(&win), ["Save", "Cancel", "Don't Save"]);
}

#[test]
fn what_swaps_between_os_is_the_group_not_each_button() {
    // Two "other" actions written as A then B. Under either convention the
    // "other" group may switch sides, but A is still read before B — if the
    // whole vector were reversed, Windows would show B before A.
    let written = || {
        vec![
            action("A"),
            action("B"),
            action("Cancel").cancel(),
            action("Save").confirm(),
        ]
    };

    let mac = ButtonOrder::ConfirmLast.arrange(written());
    assert_eq!(name(&mac), ["A", "B", "Cancel", "Save"]);

    let win = ButtonOrder::ConfirmFirst.arrange(written());
    assert_eq!(name(&win), ["Save", "Cancel", "A", "B"]);
}

#[test]
fn destructive_action_takes_the_primary_button_position() {
    let sort = ButtonOrder::ConfirmLast.arrange(vec![
        action("Delete").destructive(),
        action("Cancel").cancel(),
    ]);
    assert_eq!(name(&sort), ["Cancel", "Delete"]);
}

#[test]
fn default_arrangement_comes_from_the_platform_not_the_caller() {
    assert_eq!(ButtonOrder::default(), ButtonOrder::Platform);
    assert_eq!(ButtonOrder::Platform.resolved(), ButtonOrder::PLATFORM);
    assert_eq!(
        ButtonOrder::ConfirmFirst.resolved(),
        ButtonOrder::ConfirmFirst
    );

    let expectation = if cfg!(target_os = "windows") {
        ButtonOrder::ConfirmFirst
    } else {
        ButtonOrder::ConfirmLast
    };
    assert_eq!(ButtonOrder::PLATFORM, expectation);

    // And the builder really does use it.
    let f = fonts();
    let t = theme();
    let d = dialog_in(&f, &t, "Title")
        .confirm("Save", || {})
        .cancel("Cancel", || {});
    assert_eq!(
        name(&d.arranged()),
        name(&expectation.arrange(d.arranged()))
    );
}

#[test]
fn visual_order_is_the_tab_order() {
    // Tab walks the tree as it stands, so the on-screen button order **is**
    // the focus order: on macOS the first Tab lands on Cancel, not on Save.
    let f = fonts();
    let t = theme();
    let tree = open(
        dialog_in(&f, &t, "Save changes?")
            .order(ButtonOrder::ConfirmLast)
            .confirm("Save", || {})
            .cancel("Cancel", || {}),
    );

    let a11y = tree.access_tree(None);
    let sort: Vec<String> = silka_core::input::tab_order(&tree, entry(&tree))
        .into_iter()
        .filter_map(|id| {
            a11y.entries()
                .iter()
                .find(|e| e.id == id)?
                .node
                .label
                .clone()
        })
        .collect();
    assert_eq!(sort, ["Cancel", "Save"], "{}", a11y.dump());
}

// ---------------------------------------------------------------------------
// Shape & layout
// ---------------------------------------------------------------------------

#[test]
fn panel_is_centered_in_the_layer_with_the_token_width() {
    let f = fonts();
    let t = theme();
    let tree = open(
        dialog_in(&f, &t, "Save changes?")
            .message("Unsaved changes will be lost.")
            .confirm("Save", || {})
            .cancel("Cancel", || {}),
    );

    let p = panel(&tree);
    assert_eq!(p.size.width, t.space(DIALOG_WIDTH_STEPS));
    assert!(p.size.height > 0.0);
    // Dead center, and entirely on screen.
    assert!((p.center().x - SCREEN.width / 2.0).abs() < 0.5, "{p:?}");
    assert!((p.center().y - SCREEN.height / 2.0).abs() < 0.5, "{p:?}");
    assert!(p.min_x() >= 0.0 && p.max_x() <= SCREEN.width);
}

#[test]
fn panel_narrows_in_a_window_narrower_than_the_dialog() {
    let f = fonts();
    let t = theme();
    let narrow = Size::new(240.0, 320.0);
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        overlay_layer(fixed(narrow.width, narrow.height)).overlay(
            dialog_in(&f, &t, "Title")
                .message("A message that is long enough to need wrapping.")
                .open(true)
                .confirm("Ok", || {}),
        ),
    );
    tree.layout(BoxConstraints::tight(narrow));
    settle(&mut tree);
    tree.flush_layout();

    let p = panel(&tree);
    assert!(p.size.width <= narrow.width, "{p:?}");
    assert!(p.max_x() <= narrow.width + 0.5, "{p:?}");
}

#[test]
fn dialog_without_actions_leaves_no_empty_button_row() {
    let f = fonts();
    let t = theme();
    let tree = open(dialog_in(&f, &t, "Connecting…").message("Please wait."));
    let a11y = tree.access_tree(None);
    assert!(
        !a11y
            .entries()
            .iter()
            .any(|e| e.node.role == AccessRole::Button),
        "{}",
        a11y.dump()
    );
}

// ---------------------------------------------------------------------------
// Keyboard
// ---------------------------------------------------------------------------

/// A focusable control that lets **every** key pass through.
///
/// It stands in for `text_field` (`KOMPONEN.md` Tier 2, not built yet) to
/// answer one question that cannot be answered without it: when focus sits on
/// a control that does not swallow Return, does Return reach the dialog's
/// default button? An ordinary button cannot be used to ask, because it
/// **must** swallow Return for itself.
#[derive(Debug, Default)]
struct FakeColumn {
    label: String,
}

impl silka_core::tree::RenderNode for FakeColumn {
    fn layout(
        &mut self,
        _ctx: &mut silka_core::tree::LayoutCtx<'_>,
        constraints: BoxConstraints,
    ) -> Size {
        constraints.constrain(Size::new(200.0, 28.0))
    }

    fn access(&self, node: &mut silka_core::access::AccessNode) {
        node.role = AccessRole::TextInput;
        node.label = Some(self.label.clone());
        node.actions |= AccessActions::FOCUS;
    }

    fn focus_policy(&self) -> silka_core::input::FocusPolicy {
        silka_core::input::FocusPolicy::FOCUSABLE
    }
}

#[derive(Debug, Clone, PartialEq)]
struct FakeColumnProps {
    label: String,
}

impl silka_core::view::ViewNode for FakeColumnProps {
    fn build(&self) -> Box<dyn silka_core::tree::RenderNode> {
        Box::new(FakeColumn {
            label: self.label.clone(),
        })
    }

    fn update(&self, _node: &mut dyn silka_core::tree::RenderNode) -> Dirty {
        Dirty::NONE
    }
}

fn fake_column(label: &str) -> View {
    silka_core::view::Builder::new(FakeColumnProps {
        label: label.to_string(),
    })
    .into()
}

/// The [`DialogPanel`] node in the tree — the entry point for Return-path
/// tests.
fn panel_node(tree: &RenderTree) -> NodeId {
    fn find(tree: &RenderTree, id: NodeId) -> Option<NodeId> {
        if tree.node_ref::<DialogPanel>(id).is_some() {
            return Some(id);
        }
        tree.children(id).iter().find_map(|a| find(tree, *a))
    }
    find(tree, tree.root()).expect("the dialog must have a panel")
}

#[test]
fn return_runs_the_default_button_from_another_control_in_the_dialog() {
    let f = fonts();
    let t = theme();
    let (save, write_save) = tally_up();
    let (cancel, write_cancel) = tally_up();
    // A focusable control that does **not** swallow Return — standing in here
    // for a single-line text field inside the dialog (`text_field` does not
    // exist yet; see `FakeColumn`).
    let column = fake_column("File name");
    let mut tree = open(
        dialog_in(&f, &t, "Save changes?")
            .content(column)
            .confirm("Save", write_save)
            .cancel("Cancel", write_cancel),
    );

    let column_id = tree
        .access_tree(None)
        .find_label("File name")
        .expect("input field")
        .id;
    let mut router = InputRouter::new();
    router.focus_node(&mut tree, Some(column_id));
    assert!(
        router
            .dispatch(&mut tree, &button_key(NamedKey::Enter))
            .handled
    );
    assert_eq!(
        save.get(),
        1,
        "Return from inside the dialog = the default button"
    );
    assert_eq!(cancel.get(), 0);
}

#[test]
fn focused_button_wins_over_the_default_button() {
    // Return is offered to the focused node first; whoever presses Return
    // while focus is on "Cancel" really does mean to cancel.
    let f = fonts();
    let t = theme();
    let (save, write_save) = tally_up();
    let (cancel, write_cancel) = tally_up();
    let mut tree = open(
        dialog_in(&f, &t, "Save changes?")
            .confirm("Save", write_save)
            .cancel("Cancel", write_cancel),
    );

    let id = tree
        .access_tree(None)
        .find_label("Cancel")
        .expect("the Cancel button")
        .id;
    let mut router = InputRouter::new();
    router.focus_node(&mut tree, Some(id));
    assert!(
        router
            .dispatch(&mut tree, &button_key(NamedKey::Enter))
            .handled
    );
    assert_eq!(cancel.get(), 1);
    assert_eq!(save.get(), 0);
}

#[test]
fn return_without_focus_is_caught_by_the_safety_net() {
    let f = fonts();
    let t = theme();
    let (save, write) = tally_up();
    let mut tree = open(dialog_in(&f, &t, "Save?").confirm("Save", write));

    let mut router = InputRouter::new();
    // With nothing focused, the key event only reaches the root of the tree…
    assert!(
        !router
            .dispatch(&mut tree, &button_key(NamedKey::Enter))
            .handled
    );
    assert_eq!(save.get(), 0);
    // …and that is exactly where `activate_default` comes in.
    assert!(activate_default(&mut tree));
    assert_eq!(save.get(), 1);
}

#[test]
fn return_does_not_touch_a_closed_dialog() {
    let f = fonts();
    let t = theme();
    let (save, write) = tally_up();
    let mut tree = sample_tree(
        overlay_layer(fixed(SCREEN.width, SCREEN.height)).overlay(
            dialog_in(&f, &t, "Save?")
                .open(false)
                .confirm("Save", write),
        ),
    );
    assert!(!activate_default(&mut tree));
    assert_eq!(save.get(), 0);
}

#[test]
fn destructive_action_is_never_run_by_return() {
    // HIG: a destructive action must never be the default button — a Return
    // pressed by reflex must not delete anything.
    let f = fonts();
    let t = theme();
    let (delete, write_delete) = tally_up();
    let (cancel, write_cancel) = tally_up();
    let mut tree = open(
        alert_in(&f, &t, "Delete 3 files?")
            .destructive("Delete", write_delete)
            .cancel("Cancel", write_cancel),
    );

    let mut router = InputRouter::new();
    let panel = panel_node(&tree);
    router.focus_node(&mut tree, Some(panel));
    assert!(
        !router
            .dispatch(&mut tree, &button_key(NamedKey::Enter))
            .handled
    );
    assert!(!activate_default(&mut tree));
    assert_eq!(delete.get(), 0);
    assert_eq!(cancel.get(), 0);
}

#[test]
fn esc_runs_the_cancel_action() {
    let f = fonts();
    let t = theme();
    let (cancel, write) = tally_up();
    let mut tree = open(
        dialog_in(&f, &t, "Save changes?")
            .confirm("Save", || {})
            .cancel("Cancel", write),
    );

    let mut router = InputRouter::new();
    let dialog_id = entry(&tree);
    router.focus_node(&mut tree, Some(dialog_id));
    assert!(
        router
            .dispatch(&mut tree, &button_key(NamedKey::Escape))
            .handled
    );
    assert_eq!(cancel.get(), 1, "Esc must be the same as pressing Cancel");
}

#[test]
fn explicit_on_dismiss_takes_precedence_over_the_cancel_action() {
    let f = fonts();
    let t = theme();
    let (cancel, write_cancel) = tally_up();
    let (close, write_close) = tally_up();
    let mut tree = open(
        dialog_in(&f, &t, "Title")
            .cancel("Cancel", write_cancel)
            .on_dismiss(write_close),
    );

    assert!(dismiss_topmost(&mut tree, Dismiss::ESCAPE));
    assert_eq!(close.get(), 1);
    assert_eq!(cancel.get(), 0);
}

#[test]
fn button_can_be_activated_from_the_keyboard_with_space() {
    let f = fonts();
    let t = theme();
    let (save, write) = tally_up();
    let mut tree = open(dialog_in(&f, &t, "Save?").confirm("Save", write));

    let mut router = InputRouter::new();
    // The first Tab lands on the dialog itself (where a modal takes focus,
    // see `Barrier::Modal`), the second Tab moves to the first button inside
    // it, and Space then activates it — the keyboard is not a second-class
    // citizen (`KOMPONEN.md` DoD).
    router.dispatch(&mut tree, &button_key(NamedKey::Tab));
    assert_eq!(router.focus().focused(), Some(entry(&tree)));
    router.dispatch(&mut tree, &button_key(NamedKey::Tab));
    router.dispatch(&mut tree, &button_key(NamedKey::Space));
    assert_eq!(save.get(), 1);
}

// ---------------------------------------------------------------------------
// Pointer dismissal
// ---------------------------------------------------------------------------

#[test]
fn clicking_outside_closes_a_dialog_but_not_an_alert() {
    let f = fonts();
    let t = theme();
    let outer = Point::new(8.0, 8.0);

    let (n, write) = tally_up();
    let mut tree = open(dialog_in(&f, &t, "Title").cancel("Cancel", write));
    let mut router = InputRouter::new();
    router.dispatch(&mut tree, &press(outer));
    router.dispatch(&mut tree, &release(outer));
    assert_eq!(n.get(), 1, "shadcn dialog: click outside = cancel");

    let (n, write) = tally_up();
    let mut tree = open(alert_in(&f, &t, "Delete?").cancel("Cancel", write));
    let mut router = InputRouter::new();
    router.dispatch(&mut tree, &press(outer));
    router.dispatch(&mut tree, &release(outer));
    assert_eq!(
        n.get(),
        0,
        "an NSAlert must not disappear because the cursor slipped"
    );
    // …but Esc still works.
    assert!(dismiss_topmost(&mut tree, Dismiss::ESCAPE));
    assert_eq!(n.get(), 1);
}

#[test]
fn clicking_a_button_runs_its_action_through_the_input_layer() {
    let f = fonts();
    let t = theme();
    let (save, write) = tally_up();
    let mut tree = open(dialog_in(&f, &t, "Save?").confirm("Save", write));

    let bounds = tree
        .access_tree(None)
        .find_label("Save")
        .expect("the Save button")
        .bounds;
    let mut router = InputRouter::new();
    router.dispatch(&mut tree, &press(bounds.center()));
    router.dispatch(&mut tree, &release(bounds.center()));
    assert_eq!(save.get(), 1);
}

// ---------------------------------------------------------------------------
// Accessibility
// ---------------------------------------------------------------------------

#[test]
fn dialog_has_a_role_name_and_actions_for_screen_readers() {
    let f = fonts();
    let t = theme();
    let tree = open(
        dialog_in(&f, &t, "Save changes?")
            .message("Unsaved changes will be lost.")
            .confirm("Save", || {})
            .cancel("Cancel", || {}),
    );
    let a11y = tree.access_tree(None);

    let d = a11y
        .find_label("Save changes?")
        .unwrap_or_else(|| panic!("{}", a11y.dump()));
    assert_eq!(d.node.role, AccessRole::Dialog);

    // The title is announced **once**: as the dialog's name, no longer as text.
    let count = a11y
        .entries()
        .iter()
        .filter(|e| e.node.label.as_deref() == Some("Save changes?"))
        .count();
    assert_eq!(count, 1, "the title is announced twice:\n{}", a11y.dump());

    // The message is still readable when walking the dialog's contents.
    let message = a11y
        .find_label("Unsaved changes will be lost.")
        .unwrap_or_else(|| panic!("{}", a11y.dump()));
    assert_eq!(message.node.role, AccessRole::Label);

    for label in ["Save", "Cancel"] {
        let b = a11y
            .find_label(label)
            .unwrap_or_else(|| panic!("{label} is missing:\n{}", a11y.dump()));
        assert_eq!(b.node.role, AccessRole::Button);
        assert!(b.node.actions.contains(AccessActions::CLICK));
        assert!(b.node.actions.contains(AccessActions::FOCUS));
    }
}

#[test]
fn content_behind_the_dialog_is_truly_inert() {
    let f = fonts();
    let t = theme();
    let body = silka_core::view::interactive(fixed(120.0, 44.0)).label("Behind");
    let mut tree = sample_tree(
        overlay_layer(body).overlay(dialog_in(&f, &t, "Title").open(true).confirm("Ok", || {})),
    );
    settle(&mut tree);
    tree.flush_layout();

    let a11y = tree.access_tree(None);
    assert!(
        a11y.find_label("Behind").is_none(),
        "content behind the modal is still announced:\n{}",
        a11y.dump()
    );
    assert!(silka_core::input::tab_order(&tree, tree.root())
        .iter()
        .all(|id| *id != tree.children(tree.root())[0]));
}

#[test]
fn disabled_button_is_announced_dimmed_and_cannot_be_clicked() {
    let f = fonts();
    let t = theme();
    let (n, write) = tally_up();
    let mut tree = open(
        dialog_in(&f, &t, "Title").action(action("Save").confirm().on_press(write).disabled(true)),
    );

    let a11y = tree.access_tree(None);
    let b = a11y
        .find_label("Save")
        .unwrap_or_else(|| panic!("{}", a11y.dump()));
    assert!(b.node.disabled);
    assert!(!b.node.actions.contains(AccessActions::CLICK));

    // Including via the default button: a disabled action has no callback.
    assert!(!activate_default(&mut tree));
    let mut router = InputRouter::new();
    router.dispatch(&mut tree, &press(b.bounds.center()));
    router.dispatch(&mut tree, &release(b.bounds.center()));
    assert_eq!(n.get(), 0);
}

#[test]
fn every_button_hit_target_is_at_least_44pt() {
    let f = fonts();
    let t = theme();
    let tree = open(
        dialog_in(&f, &t, "Title")
            .confirm("Ok", || {})
            .cancel("Cancel", || {}),
    );
    let a11y = tree.access_tree(None);
    for label in ["Ok", "Cancel"] {
        let b = a11y.find_label(label).expect("button");
        assert!(
            b.bounds.size.height >= crate::MIN_HIT_TARGET,
            "the {label} hit target is only {:?}",
            b.bounds.size
        );
    }
}

// ---------------------------------------------------------------------------
// Tokens: both presets + dark mode
// ---------------------------------------------------------------------------

#[test]
fn all_colors_and_corners_come_from_tokens_in_both_presets() {
    let f = fonts();
    for preset in Preset::ALL {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let t = Theme::new(preset, appearance);
            let mut tree = open(
                dialog_in(&f, &t, "Save changes?")
                    .message("Unsaved changes will be lost.")
                    .confirm("Save", || {})
                    .cancel("Cancel", || {}),
            );
            let s = scene(&mut tree);
            let bounds: Vec<_> = s
                .commands()
                .iter()
                .filter_map(|c| match c {
                    Command::Quad(q) => Some(q.clone()),
                    _ => None,
                })
                .collect();

            // Scrim: one quad the size of the layer, colored by the `scrim`
            // token.
            assert!(
                bounds
                    .iter()
                    .any(|q| q.rect.size == SCREEN && q.background == t.color.scrim),
                "{preset:?}/{appearance:?}: the backdrop is not the scrim token"
            );
            // Panel: elevated surface, corners follow the preset's shape.
            let p = panel(&tree);
            let card = bounds
                .iter()
                .find(|q| q.rect.size == p.size)
                .unwrap_or_else(|| panic!("{preset:?}/{appearance:?}: the panel is not drawn"));
            assert_eq!(card.background, t.color.surface_elevated);
            assert_eq!(card.corners.style, t.radius.style);
            assert_eq!(card.corners.radii.max(), t.radius.xl);
            assert_eq!(card.border_color, t.color.separator);

            // The primary button uses the accent, and no text color escapes
            // the tokens.
            assert!(bounds.iter().any(|q| q.background == t.color.accent));
            for c in s.commands() {
                if let Command::GlyphRun(r) = c {
                    assert!(
                        r.color == t.color.label
                            || r.color == t.color.secondary_label
                            || r.color == t.color.on_accent,
                        "the text color strayed from the tokens: {:?} ({preset:?}/{appearance:?})",
                        r.color
                    );
                }
            }
        }
    }
}

#[test]
fn dark_mode_changes_the_panel_color_without_moving_its_geometry() {
    let f = fonts();
    let measure = |appearance| {
        let t = Theme::cupertino(appearance);
        let mut tree = open(
            dialog_in(&f, &t, "Title")
                .message("Message.")
                .confirm("Ok", || {}),
        );
        let p = panel(&tree);
        let background = scene(&mut tree)
            .commands()
            .iter()
            .find_map(|c| match c {
                Command::Quad(q) if q.rect.size == p.size => Some(q.background),
                _ => None,
            })
            .expect("panel");
        (p, background)
    };
    let (light_rect, light) = measure(Appearance::Light);
    let (dark_rect, dark) = measure(Appearance::Dark);

    assert_ne!(light, dark, "the panel must follow dark mode");
    assert_eq!(
        light_rect, dark_rect,
        "only colors change at sunset, not the layout"
    );
}

// ---------------------------------------------------------------------------
// Spring transition
// ---------------------------------------------------------------------------

/// Advance every transition until it settles, like a real frame loop.
fn until_idle(tree: &mut RenderTree, motion: Motion) -> u32 {
    let tick = Tick::manual(Duration::from_millis(16), motion);
    let mut frame = 0;
    while advance(tree, &tick).contains(Dirty::ANIMATION) {
        tree.flush_layout();
        frame += 1;
        assert!(frame < 600, "the spring never settles");
    }
    tree.flush_layout();
    frame
}

#[test]
fn newly_opened_dialog_moves_instead_of_jumping() {
    let f = fonts();
    let t = theme();
    let mut tree = sample_tree(
        overlay_layer(fixed(SCREEN.width, SCREEN.height))
            .overlay(dialog_in(&f, &t, "Title").open(true).confirm("Ok", || {})),
    );
    let id = entry(&tree);
    let start = panel(&tree).origin;
    assert_eq!(tree.node_ref::<OverlayEntry>(id).unwrap().progress(), 0.0);

    let frame = until_idle(&mut tree, Motion::Full);
    assert!(frame > 1, "the transition must take more than one frame");
    assert_ne!(start, panel(&tree).origin, "the panel must move");
    assert_eq!(tree.node_ref::<OverlayEntry>(id).unwrap().progress(), 1.0);
}

#[test]
fn closing_mid_open_animation_carries_the_velocity() {
    let f = fonts();
    let t = theme();
    let mut tree = sample_tree(
        overlay_layer(fixed(SCREEN.width, SCREEN.height))
            .overlay(dialog_in(&f, &t, "Title").open(true).confirm("Ok", || {})),
    );
    let id = entry(&tree);
    let tick = Tick::manual(Duration::from_millis(16), Motion::Full);
    advance(&mut tree, &tick);
    advance(&mut tree, &tick);

    let e = tree.node_mut_ref::<OverlayEntry>(id).unwrap();
    let progress = e.progress();
    assert!(progress > 0.0 && progress < 1.0);
    e.set_open(false);
    // A retarget, not a new animation: the position does not jump to zero.
    assert_eq!(e.progress(), progress);

    until_idle(&mut tree, Motion::Full);
    let e = tree.node_ref::<OverlayEntry>(id).unwrap();
    assert_eq!(e.progress(), 0.0);
    assert!(!e.is_visible());
}

#[test]
fn reduced_motion_drops_the_bounce_without_dropping_the_motion() {
    let f = fonts();
    let t = theme();
    let run = |motion| {
        let mut tree = sample_tree(
            overlay_layer(fixed(SCREEN.width, SCREEN.height)).overlay(
                dialog_in(&f, &t, "Title")
                    // The bounciest spring: if reduced-motion is right, even
                    // this one must not overshoot its target.
                    .spring(Spring::bouncy())
                    .open(true)
                    .confirm("Ok", || {}),
            ),
        );
        let id = entry(&tree);
        let tick = Tick::manual(Duration::from_millis(16), motion);
        let mut peak: f32 = 0.0;
        let mut frame = 0;
        while advance(&mut tree, &tick).contains(Dirty::ANIMATION) {
            tree.flush_layout();
            peak = peak.max(tree.node_ref::<OverlayEntry>(id).unwrap().progress());
            frame += 1;
            assert!(frame < 600, "the spring never settles");
        }
        (
            frame,
            peak,
            tree.node_ref::<OverlayEntry>(id).unwrap().progress(),
        )
    };

    let (full_frames, full_peak, full_end) = run(Motion::Full);
    assert!(full_peak > 1.0, "a bouncy spring must overshoot its target");
    assert_eq!(full_end, 1.0);

    let (frame_reduced, reduced_peak, reduced_end) = run(Motion::Reduced);
    assert!(
        reduced_peak <= 1.0 + 1e-4,
        "reduced motion must not bounce, got {reduced_peak}"
    );
    assert!(
        frame_reduced > 1,
        "motion that explains is kept, not removed"
    );
    assert_eq!(reduced_end, 1.0);
    let _ = full_frames;
}
