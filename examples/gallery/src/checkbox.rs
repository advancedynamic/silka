//! Demo page: **checkbox** (`KOMPONEN.md` Tier 2).
//!
//! What this page shows off is the component's Definition of Done, item by
//! item, in a form you can **see and try by hand** — not one claimed in a
//! comment:
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | Correct in both presets | `--preset cupertino` (squircle corners) vs `--preset tailwind` (4pt arc) |
//! | Dark mode | `--appearance dark` / `light`, or follow the OS |
//! | Check animation | Click: the stroke is **drawn** from root to tip, it does not pop in finished |
//! | Retargetable spring | Click twice quickly: the stroke reverses from where it currently is, it does not jump to zero |
//! | Indeterminate state | Check just one item — "Select all" turns into a dash, not a checkmark |
//! | Hover / press | The box shrinks slightly while held, and springs back on release |
//! | Keyboard + focus ring | Tab around, **Space** activates (Enter deliberately does not — that belongs to the default button) |
//! | Hit target ≥ 44pt | The box is 16pt, but the whole row — label included — is clickable |
//! | AccessKit nodes | VoiceOver announces "checkbox, checked/partially checked" |
//! | Reduced motion | Turn on "Reduce motion" in the OS: the focus ring and the shrink go away, the stroke is still drawn |
//!
//! What is **absent** from this file is the whole point: no hand-assembled
//! `Scene`, no layout arithmetic, and not a single color number — everything is
//! a token (§2.6, §2.7).

use silka_core::app::{component, BuildCtx, ScaleFactor};
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::{CrossAlign, MainAlign};
use silka_core::view::{column, row, View};
use silka_paint::Insets;
use silka_theme::Theme;
use silka_widgets::{active_fonts, checkbox, checkbox_only, CheckState};

/// The page title.
pub const TITLE: &str = "Checkbox";
/// The name of the parent checkbox whose state is derived from its children.
pub const SELECT_ALL: &str = "Select all";
/// The name of each option.
pub const ITEM: [&str; 3] = [
    "Sync automatically",
    "Send crash reports",
    "Join the beta programme",
];
/// The name of the checkbox deliberately disabled in the unchecked state.
pub const OFF: &str = "Not available on this plan";
/// The name of the checkbox deliberately disabled in the checked state.
pub const LOCKED: &str = "Always on";
/// The name of the checkbox with no visible label (its a11y name still
/// exists).
pub const NO_LABEL: &str = "Select the first row";

/// The parent checkbox state, **derived** from its children.
///
/// A pure function, deliberately living on this page rather than inside the
/// widget: `Mixed` is not something a control can infer about itself — it
/// always comes from the data (`KOMPONEN.md`, the indeterminate note).
pub fn parent_state(picked: &[bool]) -> CheckState {
    if picked.is_empty() {
        // Without this branch `all()` on an empty slice is `true` and a parent
        // with no children would render as checked — wrong for a dynamic list
        // that happens to be empty (a filter with no hits, data not in yet).
        CheckState::Off
    } else if picked.iter().all(|v| *v) {
        CheckState::On
    } else if picked.iter().any(|v| *v) {
        CheckState::Mixed
    } else {
        CheckState::Off
    }
}

/// The view tree for the whole page — this is what gets handed to
/// `run_app_with`.
///
/// The title and the description are read in the root scope; **the selection is
/// not**, so a single click rebuilds one component rather than the page
/// (§2.5).
pub fn page(cx: &BuildCtx) -> View {
    let t: Theme = cx.expect_env::<Signal<Theme>>().get();
    // Text is rasterized at the real screen resolution (§3.3).
    let dpi: ScaleFactor = cx.expect_env::<Signal<ScaleFactor>>().get();
    active_fonts().set_scale_factor(dpi.get());

    let picked = use_signal(|| [false; ITEM.len()]);

    column([
        crate::header::opener(
            cx,
            &t,
            TITLE,
            "Tick a single item: the parent turns into a dash \
                 (indeterminate), not a check. Click twice quickly — the \
                 stroke reverses from where it is right now, carrying its \
                 velocity.",
        ),
        choice(picked),
        off(&t),
    ])
    .spacing(t.space(4.0))
    .main(MainAlign::Start)
    .cross(CrossAlign::Start)
    .padding(Insets::all(t.space(5.0)))
    .into()
}

/// The parent + children group as **its own component**.
///
/// This is the only place `picked` is read, and therefore the only scope
/// marked dirty when a box is clicked.
fn choice(picked: Signal<[bool; ITEM.len()]>) -> View {
    component("choices", move |cx| {
        let t: Theme = cx.expect_env::<Signal<Theme>>().get();
        let value = picked.get();

        let mut child: Vec<View> = Vec::with_capacity(ITEM.len() + 1);
        child.push(
            checkbox(SELECT_ALL)
                .key("all")
                .state(parent_state(&value))
                // Activating a "partial" parent means committing: everything
                // turns on (`CheckState::toggled`).
                .on_change(move |new| picked.set([new.is_on(); ITEM.len()]))
                .into(),
        );
        for (i, label) in ITEM.into_iter().enumerate() {
            child.push(
                checkbox(label)
                    .key(label)
                    .checked(value[i])
                    .on_toggle(move |v| {
                        picked.update(|all| all[i] = v);
                    })
                    .into(),
            );
        }

        column(child)
            .spacing(t.space(2.0))
            .cross(CrossAlign::Start)
            // The children are indented like a nested macOS list; the inset is
            // a token, not a loose magic number.
            .padding(Insets::symmetric(t.space(0.0), t.space(1.0)))
            .into()
    })
}

/// The row of unusable checkboxes, plus one with no visible label.
///
/// All three remain in the accessibility tree: a disabled control is
/// **announced** as dimmed, not hidden (§3.8).
fn off(t: &Theme) -> View {
    row([
        View::from(checkbox(OFF).disabled(true)),
        View::from(checkbox(LOCKED).checked(true).disabled(true)),
        View::from(checkbox_only().label(NO_LABEL).checked(true)),
    ])
    .spacing(t.space(6.0))
    .cross(CrossAlign::Center)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::access::{AccessActions, AccessRole, AccessToggled};
    use silka_core::app::AppRuntime;
    use silka_core::input::{
        Event, KeyCode, KeyEvent, NamedKey, PointerButton, PointerEvent, PointerPhase,
    };
    use silka_paint::{Command, Point, Rect, Size};
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset};
    use std::time::{Duration, Instant};

    const VIEWPORT: Size = Size::new(720.0, 620.0);

    fn ui(theme: Theme) -> AppRuntime {
        headless_app(theme, page).sized(VIEWPORT.width, VIEWPORT.height)
    }

    /// A node's rectangle **according to the accessibility tree** — the tests
    /// click exactly where a screen reader announces.
    fn bounds(ui: &AppRuntime, label: &str) -> Rect {
        let tree = ui.access_tree();
        tree.find_label(label)
            .unwrap_or_else(|| panic!("no node labelled {label:?}:\n{}", tree.dump()))
            .bounds
    }

    fn state(ui: &AppRuntime, label: &str) -> AccessToggled {
        let tree = ui.access_tree();
        tree.find_label(label)
            .unwrap_or_else(|| panic!("{}", tree.dump()))
            .node
            .toggled
            .unwrap_or_else(|| panic!("{label} has no toggled state"))
    }

    fn click(ui: &mut AppRuntime, point: Point) {
        for e in [
            PointerEvent::new(PointerPhase::Move, point, Duration::ZERO),
            PointerEvent::new(PointerPhase::Down, point, Duration::from_millis(8))
                .button(PointerButton::Primary),
            PointerEvent::new(PointerPhase::Up, point, Duration::from_millis(60))
                .button(PointerButton::Primary),
        ] {
            ui.dispatch(&Event::Pointer(e));
        }
    }

    /// Pump frames until every spring settles — exactly what the shell does,
    /// only without a window.
    ///
    /// The clock is **made up by the test** rather than taken from
    /// `Instant::now()`: a test loop runs in microseconds, so the real `dt`
    /// would be nearly zero and the springs would never arrive. `animate_at`
    /// exists for precisely this, and 8.3 ms is one ProMotion frame — not an
    /// invented 16.6 ms (§3.5).
    fn until_idle(ui: &mut AppRuntime) {
        let mut clock = Instant::now();
        for _ in 0..600 {
            ui.animate_at(clock, silka_widgets::advance);
            ui.frame();
            if !silka_widgets::is_animating(ui.tree()) {
                return;
            }
            clock += Duration::from_micros(8_333);
        }
        panic!("the spring never stops");
    }

    // -- pure logic ---------------------------------------------------------

    #[test]
    fn the_parent_state_is_derived_from_its_children() {
        assert_eq!(parent_state(&[false, false, false]), CheckState::Off);
        assert_eq!(parent_state(&[true, true, true]), CheckState::On);
        assert_eq!(parent_state(&[true, false, false]), CheckState::Mixed);
        assert_eq!(parent_state(&[false, true, true]), CheckState::Mixed);
    }

    #[test]
    fn a_parent_without_children_is_unchecked() {
        // `all()` on an empty slice is `true`, so without a special branch the
        // parent of an empty list would render as checked — and checking it
        // would select nothing. This page always has 3 items, but the helper is
        // pure and reusable for dynamic lists.
        assert_eq!(parent_state(&[]), CheckState::Off);
    }

    // -- the page -----------------------------------------------------------

    #[test]
    fn every_box_is_in_the_a11y_tree_with_the_right_role_and_hit_target() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();

        let tree = ui.access_tree();
        for label in [SELECT_ALL, ITEM[0], ITEM[1], ITEM[2], NO_LABEL] {
            let e = tree
                .find_label(label)
                .unwrap_or_else(|| panic!("{label} is missing:\n{}", tree.dump()));
            assert_eq!(e.node.role, AccessRole::CheckBox, "{label}");
            assert!(e.node.actions.contains(AccessActions::CLICK), "{label}");
            assert!(e.node.actions.contains(AccessActions::FOCUS), "{label}");
            assert!(
                e.bounds.size.height >= silka_widgets::MIN_HIT_TARGET,
                "the {label} hit target is only {:?}",
                e.bounds.size
            );
        }

        // Disabled ones are still announced, but carry no actions.
        for label in [OFF, LOCKED] {
            let e = tree.find_label(label).expect("is still announced");
            assert!(e.node.disabled, "{label}");
            assert!(!e.node.actions.contains(AccessActions::CLICK), "{label}");
        }
        assert!(ui.is_idle(), "an idle page leaves no work behind");
    }

    #[test]
    fn checking_one_child_makes_its_parent_indeterminate() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        ui.frame();
        assert_eq!(state(&ui, SELECT_ALL), AccessToggled::Off);

        let p = bounds(&ui, ITEM[0]).center();
        click(&mut ui, p);
        ui.frame();

        assert_eq!(state(&ui, ITEM[0]), AccessToggled::On);
        assert_eq!(
            state(&ui, SELECT_ALL),
            AccessToggled::Mixed,
            "the parent must be 'partial', not checked"
        );

        // The rest follow → the parent goes full.
        for label in [ITEM[1], ITEM[2]] {
            let p = bounds(&ui, label).center();
            click(&mut ui, p);
            ui.frame();
        }
        assert_eq!(state(&ui, SELECT_ALL), AccessToggled::On);
    }

    #[test]
    fn clicking_a_partial_parent_turns_everything_on() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();

        let p = bounds(&ui, ITEM[1]).center();
        click(&mut ui, p);
        ui.frame();
        assert_eq!(state(&ui, SELECT_ALL), AccessToggled::Mixed);

        let p = bounds(&ui, SELECT_ALL).center();
        click(&mut ui, p);
        ui.frame();
        for label in ITEM {
            assert_eq!(state(&ui, label), AccessToggled::On, "{label}");
        }

        // Once more = turn everything off.
        let p = bounds(&ui, SELECT_ALL).center();
        click(&mut ui, p);
        ui.frame();
        for label in ITEM {
            assert_eq!(state(&ui, label), AccessToggled::Off, "{label}");
        }
    }

    #[test]
    fn a_click_on_the_label_also_checks_the_box() {
        let mut ui = ui(Theme::tailwind(Appearance::Light));
        ui.frame();

        // Far to the right of the check box — still inside the same label.
        let b = bounds(&ui, ITEM[2]);
        click(&mut ui, Point::new(b.max_x() - 4.0, b.center().y));
        ui.frame();
        assert_eq!(state(&ui, ITEM[2]), AccessToggled::On);
    }

    #[test]
    fn the_keyboard_can_check_a_box_without_a_mouse() {
        let mut ui = ui(Theme::tailwind(Appearance::Dark));
        ui.frame();

        // Tab lands on the first control (the parent), Space activates it.
        ui.dispatch(&Event::Key(KeyEvent::pressed(
            KeyCode::Named(NamedKey::Tab),
            Duration::ZERO,
        )));
        ui.dispatch(&Event::Key(KeyEvent::pressed(
            KeyCode::Named(NamedKey::Space),
            Duration::from_millis(20),
        )));
        ui.frame();
        for label in ITEM {
            assert_eq!(state(&ui, label), AccessToggled::On, "{label}");
        }
    }

    #[test]
    fn the_check_stroke_is_really_animated_and_then_stops() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();
        until_idle(&mut ui);

        let p = bounds(&ui, ITEM[0]).center();
        click(&mut ui, p);
        ui.frame();
        assert!(
            silka_widgets::is_animating(ui.tree()),
            "a click must start a movement, not a jump"
        );
        assert!(!ui.is_idle(), "the next frame must be scheduled");

        until_idle(&mut ui);
        assert!(ui.is_idle(), "once settled, the GPU may sleep (§3.5)");
    }

    #[test]
    fn colors_and_shape_always_come_from_tokens_in_both_presets() {
        for preset in [Preset::Cupertino, Preset::Tailwind] {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance);
                let mut ui = ui(t);
                ui.frame();
                until_idle(&mut ui);
                assert_eq!(ui.scene().clear_color(), t.color.background);

                // A checked box exists from the start (the locked one + the
                // unlabeled one), so both box colors are guaranteed to show
                // up.
                let background: Vec<_> = ui
                    .scene()
                    .commands()
                    .iter()
                    .filter_map(|c| match c {
                        Command::Quad(q) => Some(q.clone()),
                        _ => None,
                    })
                    .collect();
                assert!(!background.is_empty());
                for q in &background {
                    let is_valid = q.background == t.color.surface
                        || q.background == t.color.accent
                        || q.background == t.color.surface_sunken
                        || q.background == t.color.on_accent
                        || q.background == t.color.disabled_label;
                    assert!(
                        is_valid,
                        "color is not from a token: {:?} ({preset:?} {appearance:?})",
                        q.background
                    );
                }
                // The check box uses the active preset's corner shape —
                // squircle in Cupertino, arc in Tailwind (§2.7).
                assert!(
                    background
                        .iter()
                        .any(|q| q.corners.style == t.radius.style && q.border_width > 0.0),
                    "no box uses the corners of preset {preset:?}"
                );

                let text: Vec<_> = ui
                    .scene()
                    .commands()
                    .iter()
                    .filter_map(|c| match c {
                        Command::GlyphRun(r) => Some(r.color),
                        _ => None,
                    })
                    .collect();
                for w in text {
                    assert!(
                        w == t.color.label
                            || w == t.color.secondary_label
                            || w == t.color.disabled_label,
                        "text color is not from a token: {w:?} ({preset:?} {appearance:?})"
                    );
                }
            }
        }
    }
}
