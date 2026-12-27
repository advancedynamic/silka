//! Demo page: **dialogs & alerts** (`KOMPONEN.md` Tier 4).
//!
//! What the eye checks on this page, one Definition of Done item at a time:
//!
//! - **A dimmed backdrop + centered panel** coming from the `scrim` and
//!   `surface_elevated` tokens — compare across both presets
//!   (`--preset tailwind`) and both appearances: the corners are squircles in
//!   Cupertino, arcs in Tailwind.
//! - **A retargetable spring transition**: press the opening button and then
//!   immediately press Esc — the dialog reverses carrying its velocity, it does
//!   not first jump to zero.
//! - **Per-OS button convention**: the first dialog uses
//!   [`ButtonOrder::Platform`] (on macOS "Cancel" on the left, "Save" on the
//!   right), while the two dialogs below it force both orderings so they can be
//!   seen side by side without switching OS.
//! - **Keyboard**: Tab enters the dialog's focus trap and never escapes to the
//!   content behind it, Space/Enter activates the focused button, Return runs
//!   the default button from anywhere **inside** the dialog, and Esc runs the
//!   cancel action.
//! - **An alert does not vanish because the cursor slipped**: clicking outside
//!   the panel closes an ordinary dialog, but not an alert (`NSAlert`).
//! - **Reduced motion**: the transition is marked `Essential`, so under that
//!   setting the panel still moves (the motion explains where the dialog came
//!   from) but the bounce is dropped. Not yet observable from this page — the
//!   shell does not read the OS setting yet (INTEGRASI-NATIVE §6) — so what
//!   guards it is the `silka_widgets::dialog` test that runs the same
//!   transition under `Motion::Reduced`.
//!
//! ```text
//! cargo run -p silka-gallery -- --page dialog
//! cargo run -p silka-gallery -- --page dialog --preset tailwind --appearance light
//! ```
//!
//! One limitation is named honestly here because it shows up immediately:
//! **focus does not move automatically** to a freshly opened panel (a gap
//! already recorded in `silka_widgets::overlay`), so after a dialog appears via
//! a click, press Tab once to enter its focus trap. The safety net for the
//! "nothing is focused yet" case already exists as shell functions —
//! `overlay::dismiss_topmost` and `dialog::activate_default` — but wiring them
//! up is the application's input cycle's job, and `run_app_with` has no hook
//! for that yet.

use silka_core::app::{BuildCtx, ScaleFactor};
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::{CrossAlign, MainAlign};
use silka_core::view::{column, row, View};
use silka_paint::Insets;
use silka_theme::Theme;
use silka_widgets::{
    active_fonts, alert, button, button_variant, dialog, overlay_layer, text, ButtonOrder,
    ButtonVariant,
};

/// The page title.
pub const TITLE: &str = "Dialog";

/// The button that opens the ordinary dialog.
pub const OPEN_SAVE: &str = "Save changes…";
/// The button that opens the destructive alert.
pub const OPEN_DELETE: &str = "Delete files…";
/// The button that opens the dialog with Windows-style button order.
pub const OPEN_WINDOWS: &str = "Windows layout…";

/// The ordinary dialog's title.
pub const SAVE_TITLE: &str = "Save changes?";
/// The destructive alert's title.
pub const DELETE_TITLE: &str = "Delete 3 files?";
/// The title of the Windows-button-order example dialog.
pub const WINDOWS_TITLE: &str = "Windows button order";

/// The answer before the user presses anything.
pub const NOT_ANSWERED: &str = "none yet";

/// Which dialog is currently open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Open {
    /// None.
    #[default]
    No,
    /// The "Save changes?" dialog.
    Save,
    /// The "Delete 3 files?" alert.
    Delete,
    /// The Windows-button-order example dialog.
    Windows,
}

/// The view tree for the whole page — this is what gets handed to
/// `run_app_with`.
pub fn page(cx: &BuildCtx) -> View {
    let t: Theme = cx.expect_env::<Signal<Theme>>().get();
    // Text is rasterized at the real screen resolution; the logical sizes
    // below do not change with it (§3.3).
    let dpi: ScaleFactor = cx.expect_env::<Signal<ScaleFactor>>().get();
    active_fonts().set_scale_factor(dpi.get());

    let open = use_signal(|| Open::No);
    let answer = use_signal(|| String::from(NOT_ANSWERED));

    // `answer` is written from inside the dialog and read on the page: proof
    // that the button clicked really does run its action, not merely close the
    // panel.
    let answer_with = move |what: &'static str| {
        move || {
            answer.set(what.to_string());
            open.set(Open::No);
        }
    };
    let close = move || open.set(Open::No);

    overlay_layer(body(cx, &t, open, answer))
        .overlay(
            dialog(SAVE_TITLE)
                .message(
                    "This document has unsaved changes. Closing it now \
                     will throw them away.",
                )
                .open(open.get() == Open::Save)
                .action(silka_widgets::action("Don't Save").on_press(answer_with("Don't Save")))
                .cancel("Cancel", answer_with("Cancel"))
                .confirm("Save", answer_with("Save")),
        )
        .overlay(
            // A destructive alert: clicking outside does not close it, and
            // Return never runs "Delete" (HIG).
            alert(DELETE_TITLE)
                .message("Deleted files cannot be recovered.")
                .open(open.get() == Open::Delete)
                .cancel("Cancel", answer_with("Cancel"))
                .destructive("Delete", answer_with("Delete")),
        )
        .overlay(
            dialog(WINDOWS_TITLE)
                .message(
                    "The same layout forced into the Windows convention: \
                     the default button on the left, cancel to its right.",
                )
                .open(open.get() == Open::Windows)
                .order(ButtonOrder::ConfirmFirst)
                .cancel("Cancel", close)
                .confirm("Ok", close),
        )
        .into()
}

/// The page content behind the dialog — inert while a modal is open.
fn body(cx: &BuildCtx, t: &Theme, open: Signal<Open>, answer: Signal<String>) -> View {
    column([
        crate::header::opener(
            cx,
            t,
            TITLE,
            "A modal with a dimmed backdrop, on the same overlay system \
                 as popover and toast. The button order follows the OS \
                 convention; Esc cancels, Return runs the default button.",
        ),
        View::from(
            text(format!("Last answer: {}", answer.get()))
                .size(t.typography.callout.size)
                .color(t.color.tertiary_label)
                .single_line(),
        ),
        View::from(
            row([
                View::from(button(OPEN_SAVE).on_press(move || open.set(Open::Save))),
                View::from(
                    button_variant(OPEN_DELETE, ButtonVariant::Destructive)
                        .on_press(move || open.set(Open::Delete)),
                ),
                View::from(
                    button_variant(OPEN_WINDOWS, ButtonVariant::Secondary)
                        .on_press(move || open.set(Open::Windows)),
                ),
            ])
            .spacing(t.space(3.0))
            .cross(CrossAlign::Center)
            .wrap(),
        ),
    ])
    .spacing(t.space(4.0))
    .main(MainAlign::Start)
    .cross(CrossAlign::Start)
    .padding(Insets::all(t.space(5.0)))
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::access::{AccessActions, AccessRole};
    use silka_core::app::AppRuntime;
    use silka_core::input::{
        Event, KeyCode, KeyEvent, NamedKey, PointerButton, PointerEvent, PointerPhase,
    };
    use silka_paint::{Command, Point, Rect, Scene, Size};
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset};
    use std::time::{Duration, Instant};

    const VIEWPORT: Size = Size::new(900.0, 640.0);
    /// One 60 Hz frame — a fake clock, because tests must not wait on real
    /// time to let springs move (§9.5).
    const FRAME: Duration = Duration::from_millis(16);

    /// This page inside **exactly the same** lifecycle as `run_app_with`:
    /// animate → frame, with a clock the test controls.
    struct Test {
        ui: AppRuntime,
        clock: Instant,
    }

    impl Test {
        fn new(theme: Theme) -> Self {
            let ui = headless_app(theme, page).sized(VIEWPORT.width, VIEWPORT.height);
            Self {
                ui,
                clock: Instant::now(),
            }
        }

        /// One frame, springs stepped included — the same order as the shell.
        fn frame(&mut self) {
            self.clock += FRAME;
            self.ui.animate_at(self.clock, silka_widgets::advance);
            self.ui.frame();
        }

        /// Pump frames until nothing is moving any more.
        fn idle(&mut self) -> u32 {
            let mut n = 0;
            while !self.ui.is_idle() {
                self.frame();
                n += 1;
                assert!(n < 600, "the page never goes idle");
            }
            n
        }

        fn bounds(&self, label: &str) -> Rect {
            let tree = self.ui.access_tree();
            tree.find_label(label)
                .unwrap_or_else(|| panic!("no node labelled {label:?}:\n{}", tree.dump()))
                .bounds
        }

        fn exists(&self, label: &str) -> bool {
            self.ui.access_tree().find_label(label).is_some()
        }

        fn click(&mut self, point: Point) {
            for e in [
                PointerEvent::new(PointerPhase::Move, point, Duration::ZERO),
                PointerEvent::new(PointerPhase::Down, point, Duration::from_millis(8))
                    .button(PointerButton::Primary),
                PointerEvent::new(PointerPhase::Up, point, Duration::from_millis(60))
                    .button(PointerButton::Primary),
            ] {
                self.ui.dispatch(&Event::Pointer(e));
            }
        }

        fn button(&mut self, label: &str) {
            let p = self.bounds(label).center();
            self.click(p);
        }

        fn key(&mut self, named: NamedKey) {
            self.ui.dispatch(&Event::Key(KeyEvent::pressed(
                KeyCode::Named(named),
                Duration::ZERO,
            )));
        }

        fn answer(&self) -> String {
            let tree = self.ui.access_tree();
            tree.entries()
                .iter()
                .filter_map(|e| e.node.label.clone())
                .find(|l| l.starts_with("Last answer: "))
                .unwrap_or_else(|| panic!("the answer row is missing:\n{}", tree.dump()))
        }

        fn scene(&self) -> &Scene {
            self.ui.scene()
        }
    }

    #[test]
    fn the_page_starts_without_a_dialog_and_is_really_idle() {
        let mut test = Test::new(Theme::cupertino(Appearance::Dark));
        test.idle();

        assert!(!test.exists(SAVE_TITLE));
        for label in [OPEN_SAVE, OPEN_DELETE, OPEN_WINDOWS] {
            assert!(test.exists(label), "{label} is missing");
        }
        assert!(test.ui.is_idle(), "an idle page leaves no work behind");
    }

    #[test]
    fn a_click_opens_a_dialog_that_animates_in_and_then_goes_idle() {
        let mut test = Test::new(Theme::cupertino(Appearance::Light));
        test.idle();

        test.button(OPEN_SAVE);
        assert!(!test.ui.is_idle(), "a click must schedule a frame");
        test.frame();

        // The dialog is in the a11y tree from the very first frame…
        let a11y = test.ui.access_tree();
        let d = a11y
            .find_label(SAVE_TITLE)
            .unwrap_or_else(|| panic!("{}", a11y.dump()));
        assert_eq!(d.node.role, AccessRole::Dialog);
        // …and the content behind it is already inert.
        assert!(
            a11y.find_label(OPEN_SAVE).is_none(),
            "content behind the modal is still announced:\n{}",
            a11y.dump()
        );

        // …but it is still moving: the transition is a spring, not a jump.
        // This is a regression that actually happened once — an animation
        // **started by the view-diff** (the `open` prop changed) must still
        // schedule the next frame.
        assert!(
            !test.ui.is_idle(),
            "a panel that has just appeared must request the next frame"
        );
        let frame = test.idle();
        assert!(frame > 1, "the transition must take more than one frame");

        let panel = test.bounds(SAVE_TITLE);
        assert!(
            (panel.center().x - VIEWPORT.width / 2.0).abs() < 1.0,
            "{panel:?}"
        );
    }

    #[test]
    fn a_dialog_button_answers_and_then_closes() {
        let mut test = Test::new(Theme::cupertino(Appearance::Dark));
        test.idle();
        assert!(test.answer().ends_with(NOT_ANSWERED));

        test.button(OPEN_SAVE);
        test.idle();
        test.button("Save");
        test.idle();

        assert!(test.answer().ends_with("Save"));
        assert!(
            !test.exists(SAVE_TITLE),
            "once the exit transition is over, the dialog is really gone"
        );
        // The content behind it comes back to life.
        assert!(test.exists(OPEN_SAVE));
    }

    #[test]
    fn esc_cancels_once_focus_has_entered_the_dialog() {
        let mut test = Test::new(Theme::tailwind(Appearance::Dark));
        test.idle();
        test.button(OPEN_SAVE);
        test.idle();

        // Tab enters the dialog's focus trap; Esc then bubbles through the
        // overlay entry and runs the cancel action.
        test.key(NamedKey::Tab);
        test.key(NamedKey::Escape);
        test.idle();

        assert!(test.answer().ends_with("Cancel"));
        assert!(!test.exists(SAVE_TITLE));
    }

    #[test]
    fn the_keyboard_activates_a_dialog_button_without_a_mouse() {
        let mut test = Test::new(Theme::cupertino(Appearance::Light));
        test.idle();
        test.button(OPEN_WINDOWS);
        test.idle();

        // The first Tab lands on the dialog itself (where a modal lands), the
        // second on the first button — which under the Windows order is the
        // default one — and then Space activates it.
        test.key(NamedKey::Tab);
        test.key(NamedKey::Tab);
        test.key(NamedKey::Space);
        test.idle();
        assert!(!test.exists(WINDOWS_TITLE));
    }

    #[test]
    fn clicking_outside_closes_a_dialog_but_not_an_alert() {
        let mut test = Test::new(Theme::cupertino(Appearance::Dark));
        let corner_spot = Point::new(6.0, 6.0);

        test.idle();
        test.button(OPEN_SAVE);
        test.idle();
        test.click(corner_spot);
        test.idle();
        assert!(
            !test.exists(SAVE_TITLE),
            "ordinary dialog: an outside click = cancel"
        );
        assert!(test.answer().ends_with("Cancel"));

        test.button(OPEN_DELETE);
        test.idle();
        test.click(corner_spot);
        test.idle();
        assert!(
            test.exists(DELETE_TITLE),
            "an alert must not vanish because of a slipped cursor"
        );
    }

    #[test]
    fn page_and_panel_colors_always_come_from_tokens() {
        for preset in Preset::ALL {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance);
                let mut test = Test::new(t);
                test.idle();
                assert_eq!(test.scene().clear_color(), t.color.background);

                test.button(OPEN_SAVE);
                test.idle();

                let bounds: Vec<_> = test
                    .scene()
                    .commands()
                    .iter()
                    .filter_map(|c| match c {
                        Command::Quad(q) => Some(q.clone()),
                        _ => None,
                    })
                    .collect();
                assert!(
                    bounds
                        .iter()
                        .any(|q| q.background == t.color.scrim && q.rect.size == VIEWPORT),
                    "{preset:?}/{appearance:?}: the backdrop is not the scrim token"
                );
                // Found by width, not by color alone: in the Cupertino preset
                // `surface_elevated` equals `surface`, so secondary buttons
                // share the panel's background.
                let width = t.space(silka_widgets::DIALOG_WIDTH_STEPS);
                let panel = bounds
                    .iter()
                    .find(|q| {
                        q.background == t.color.surface_elevated
                            && (q.rect.size.width - width).abs() < 0.5
                    })
                    .unwrap_or_else(|| panic!("{preset:?}/{appearance:?}: the panel is not drawn"));
                assert_eq!(panel.corners.style, t.radius.style);
                assert_eq!(panel.corners.radii.max(), t.radius.xl);
            }
        }
    }

    #[test]
    fn every_dialog_button_is_clickable_and_meets_the_hit_target() {
        let mut test = Test::new(Theme::cupertino(Appearance::Dark));
        test.idle();
        test.button(OPEN_SAVE);
        test.idle();

        let tree = test.ui.access_tree();
        for label in ["Save", "Cancel", "Don't Save"] {
            let e = tree
                .find_label(label)
                .unwrap_or_else(|| panic!("{label} is missing:\n{}", tree.dump()));
            assert_eq!(e.node.role, AccessRole::Button);
            assert!(e.node.actions.contains(AccessActions::CLICK));
            assert!(
                e.bounds.size.height >= silka_widgets::MIN_HIT_TARGET,
                "the {label} hit target is only {:?}",
                e.bounds.size
            );
        }
    }
}
