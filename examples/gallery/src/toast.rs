//! Demo page: **toast** (`KOMPONEN.md` Tier 4).
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | It removes itself | press "Info" and wait — four seconds later it asks the page to drop it, and the page does |
//! | Hovering pauses the countdown | press one, then rest the pointer on it: it stays. A message that vanishes while you are reading it is worse than no message |
//! | Swipe to dismiss | drag a toast sideways and let go: the finger's velocity is handed to the spring, so a flick throws it out and a nudge springs it back |
//! | The stack has a ceiling | press "Info" five times: three are on screen and the rest wait, because [`silka_widgets::toast::stack_window`] says so |
//! | A sticky one waits for you | the error never expires; only its close button or a swipe removes it |
//! | The tone is not the colour | each toast carries an icon as well, because colour alone is never a status (§3.8) |
//! | AccessKit node | a named region holding one group per message, each carrying its whole text |
//!
//! ```text
//! cargo run -p silka-gallery -- --page toast
//! ```
//!
//! **A limitation stated rather than hidden:** `AccessNode` has no live-region
//! concept yet, so a toast is announced when a screen reader reaches it rather
//! than the moment it appears.

use silka_core::app::BuildCtx;
use silka_core::signals::use_signal;
use silka_core::tree::{CrossAlign, MainAlign};
use silka_core::view::{row, View};
use silka_theme::Theme;
use silka_widgets::toast::TOAST_STACK_MAX;
use silka_widgets::{
    button, button_variant, overlay_layer, toast, toasts, use_toast_state, ButtonVariant,
    ToastState, ToastTone,
};

use crate::header;

/// The page title.
pub const TITLE: &str = "Toast";

/// The paragraph under the title.
pub const CAPTION: &str = "A fleeting message that stacks up in one corner, \
    counts itself down, and can be flicked away. The list belongs to the \
    application: this component never removes one by itself — it asks, and this \
    page decides.";

/// The name of the whole stack, as a screen reader announces it.
pub const STACK_LABEL: &str = "Notifications";

/// The button that pushes an informational toast.
pub const INFO_BUTTON: &str = "Info";
/// The button that pushes a success toast with an action.
pub const SUCCESS_BUTTON: &str = "Success + Undo";
/// The button that pushes the sticky error.
pub const ERROR_BUTTON: &str = "Error (sticky)";
/// The button that empties the stack.
pub const CLEAR_BUTTON: &str = "Clear";

/// What the informational toast says.
pub const INFO_TEXT: &str = "Sync running";
/// What the success toast says.
pub const SUCCESS_TEXT: &str = "Invoice sent";
/// The success toast's action button.
pub const UNDO_BUTTON: &str = "Undo";
/// What the sticky error says.
pub const ERROR_TEXT: &str = "Upload failed";
/// The second line of the sticky error.
pub const ERROR_DETAIL: &str = "The file is larger than 25 MB.";

/// What a screen reader announces for the sticky error — title and detail as
/// one sentence, which is also what a test looks for.
pub fn summarize_error() -> String {
    format!("{ERROR_TEXT}. {ERROR_DETAIL}")
}

/// The view tree for the whole page.
pub fn page(cx: &BuildCtx) -> View {
    let t = header::start(cx);
    // The list lives in a signal, like all state; `ToastState` is a thin
    // convenience over exactly that, not a privileged store.
    let list = use_toast_state();
    let undone = use_signal(|| 0u32);

    let content = header::page(
        cx,
        &t,
        TITLE,
        CAPTION,
        [
            header::specimen(
                &t,
                "Three tones, one stack",
                [
                    toast_button(&t, list, undone),
                    header::notes(
                        &t,
                        format!(
                            "Queued: {} · at most {TOAST_STACK_MAX} shown · \
                             undone {} times",
                            list.len(),
                            undone.get()
                        ),
                    ),
                ],
            ),
            header::specimen(
                &t,
                "What it does on its own",
                [header::notes(
                    &t,
                    "It counts down, stops counting while the pointer is over \
                     it, takes a swipe at the finger's velocity, and animates \
                     out first — only then asking to be removed.",
                )],
            ),
        ],
    );

    overlay_layer(content)
        .overlay(
            toasts(list.items())
                .label(STACK_LABEL)
                .max(TOAST_STACK_MAX)
                .on_dismiss(move |id| {
                    list.dismiss(id);
                }),
        )
        .into()
}

/// The four buttons that drive the stack.
fn toast_button(t: &Theme, list: ToastState, undone: silka_core::signals::Signal<u32>) -> View {
    row([
        View::from(button(INFO_BUTTON).on_press(move || {
            list.push(toast(INFO_TEXT).tone(ToastTone::Info));
        })),
        View::from(
            button_variant(SUCCESS_BUTTON, ButtonVariant::Secondary).on_press(move || {
                list.push(
                    toast(SUCCESS_TEXT)
                        .tone(ToastTone::Success)
                        .action(UNDO_BUTTON, move || undone.update(|n| *n += 1)),
                );
            }),
        ),
        View::from(
            button_variant(ERROR_BUTTON, ButtonVariant::Destructive).on_press(move || {
                list.push(
                    toast(ERROR_TEXT)
                        .description(ERROR_DETAIL)
                        .tone(ToastTone::Error)
                        .sticky(),
                );
            }),
        ),
        View::from(
            button_variant(CLEAR_BUTTON, ButtonVariant::Ghost).on_press(move || list.clear()),
        ),
    ])
    .spacing(t.space(3.0))
    .main(MainAlign::Start)
    .cross(CrossAlign::Center)
    .wrap()
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::app::AppRuntime;
    use silka_core::input::{Event, PointerButton, PointerEvent, PointerPhase};
    use silka_paint::{Point, Rect, Size};
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset};
    use std::time::{Duration, Instant};

    const VIEWPORT: Size = Size::new(1000.0, 720.0);
    const FRAME: Duration = Duration::from_millis(16);

    struct Test {
        ui: AppRuntime,
        clock: Instant,
    }

    impl Test {
        fn new(theme: Theme) -> Self {
            let ui = headless_app(theme, page).sized(VIEWPORT.width, VIEWPORT.height);
            let mut test = Self {
                ui,
                clock: Instant::now(),
            };
            test.frame();
            test
        }

        fn frame(&mut self) {
            self.clock += FRAME;
            self.ui.animate_at(self.clock, crate::shell::forward);
            self.ui.frame();
        }

        fn frames(&mut self, n: usize) {
            for _ in 0..n {
                self.frame();
            }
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

        /// How many nodes mention this text — how a stack of identical toasts
        /// is counted.
        fn how_many(&self, piece: &str) -> usize {
            self.ui
                .access_tree()
                .entries()
                .iter()
                .filter(|e| e.node.label.as_deref().is_some_and(|l| l.contains(piece)))
                .count()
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
            self.frames(2);
        }

        fn toast_button(&mut self, label: &str) {
            let p = self.bounds(label).center();
            self.click(p);
        }

        /// Move the pointer somewhere harmless, so a toast's countdown is not
        /// paused by a cursor left over the corner it stacks in.
        fn moving_away(&mut self) {
            self.ui.dispatch(&Event::Pointer(PointerEvent::new(
                PointerPhase::Move,
                Point::new(4.0, 4.0),
                Duration::ZERO,
            )));
            self.frame();
        }
    }

    #[test]
    fn the_page_starts_without_a_message() {
        let test = Test::new(Theme::cupertino(Appearance::Dark));
        assert!(!test.exists(INFO_TEXT));
        for label in [INFO_BUTTON, SUCCESS_BUTTON, ERROR_BUTTON, CLEAR_BUTTON] {
            assert!(test.exists(label), "{label} is missing");
        }
    }

    #[test]
    fn a_message_appears_and_then_removes_itself() {
        let mut test = Test::new(Theme::cupertino(Appearance::Light));
        test.toast_button(INFO_BUTTON);
        test.moving_away();
        assert!(test.exists(INFO_TEXT), "the message did not appear");

        // Four seconds of countdown plus the exit transition, on a made-up
        // clock: a test must never wait on real time (§9.5).
        test.frames(360);
        assert!(!test.exists(INFO_TEXT), "the message never removes itself");
    }

    #[test]
    fn a_persistent_message_does_not_leave_by_itself() {
        let mut test = Test::new(Theme::cupertino(Appearance::Dark));
        test.toast_button(ERROR_BUTTON);
        test.moving_away();
        test.frames(400);
        assert!(
            test.exists(&summarize_error()),
            "the persistent message expired too — although that is the only \
             thing that sets it apart"
        );

        test.toast_button(CLEAR_BUTTON);
        test.frames(60);
        assert!(!test.exists(&summarize_error()));
    }

    #[test]
    fn the_stack_has_a_ceiling() {
        let mut test = Test::new(Theme::cupertino(Appearance::Dark));
        for _ in 0..5 {
            test.toast_button(INFO_BUTTON);
        }
        test.moving_away();
        test.frames(4);

        assert!(
            test.how_many(INFO_TEXT) <= TOAST_STACK_MAX,
            "{} messages are shown at once, the limit is {TOAST_STACK_MAX}",
            test.how_many(INFO_TEXT)
        );
        // …and the ones waiting are still in the application's list, which is
        // why the summary line counts five.
        assert!(
            test.exists("Queued: 5 · at most 3 shown · undone 0 times"),
            "the queue is not counted:\n{}",
            test.ui.access_tree().dump()
        );
    }

    #[test]
    fn the_action_button_inside_a_message_really_works() {
        let mut test = Test::new(Theme::cupertino(Appearance::Light));
        test.toast_button(SUCCESS_BUTTON);
        test.moving_away();
        // The entrance comes from off-screen, so the action button is not
        // inside the window yet: clicking where it *will* be would miss.
        test.frames(40);
        test.toast_button(UNDO_BUTTON);
        test.frames(4);

        assert!(
            test.exists("Queued: 1 · at most 3 shown · undone 1 times"),
            "the action inside the message is only a picture:\n{}",
            test.ui.access_tree().dump()
        );
    }

    #[test]
    fn the_page_builds_in_both_presets() {
        for preset in Preset::ALL {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance);
                let test = Test::new(t);
                assert_eq!(test.ui.scene().clear_color(), t.color.background);
                assert!(
                    !test.ui.scene().is_empty(),
                    "{preset:?}/{appearance:?}: empty"
                );
            }
        }
    }
}
