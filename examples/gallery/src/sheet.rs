//! Demo page: **sheet** (`KOMPONEN.md` Tier 4).
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | It is hinged to the top edge, not dropped on the window | the panel comes in from **off-screen** by its own height, and its top corners are square because it is attached there |
//! | Behaviourally it is a dialog | Return runs the default button, Esc runs cancel, Tab is trapped inside — the very same code, because a sheet that disagreed with a dialog about the keyboard would be a bug factory |
//! | Retargetable spring | open it and press Esc immediately: it reverses **carrying its velocity** rather than jumping back to zero first |
//! | It is where a form goes | the second sheet carries real controls, which is why a sheet is wider than a dialog |
//! | Modal means modal | while it is out, the page behind is genuinely inert — not one of its buttons is announced |
//! | AccessKit node | [`silka_core::access::AccessRole::Dialog`] with the title as its name |
//!
//! ```text
//! cargo run -p silka-gallery -- --page sheet
//! ```

use silka_core::app::BuildCtx;
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::CrossAlign;
use silka_core::view::{column, row, View};
use silka_theme::Theme;
use silka_widgets::{
    button, button_variant, overlay_layer, sheet, switch, text_field, ButtonVariant,
};

use crate::header;

/// The page title.
pub const TITLE: &str = "Sheet";

/// The paragraph under the title.
pub const CAPTION: &str = "A macOS-style modal: it comes down from the title \
    bar rather than appearing in the middle of the screen. Placement, backdrop, \
    focus trap and springs belong to the overlay system; the button order and \
    \"Return runs the default button\" belong to dialog. The only thing that \
    is really its own is the square top corners — because it is genuinely \
    attached to that edge.";

/// The button that opens the plain sheet.
pub const OPEN_EXPORT: &str = "Export…";
/// The button that opens the sheet carrying a form.
pub const OPEN_SHARE: &str = "Share…";

/// The plain sheet's title.
pub const EXPORT_TITLE: &str = "Export invoice";
/// The form sheet's title.
pub const SHARE_TITLE: &str = "Share a link";

/// The name of the field inside the form sheet.
pub const EMAIL_COLUMN: &str = "Send to";
/// The name of the switch inside the form sheet.
pub const COPY_TOGGLE: &str = "Send me a copy";

/// The answer shown before any button has been pressed.
pub const NOT_ANSWERED: &str = "none yet";
/// The summary line's prefix, so a test can find it without matching the value.
pub const ANSWER_PREFIX: &str = "Last answer: ";

/// Which sheet is out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Open {
    /// None.
    #[default]
    No,
    /// The plain one.
    Export,
    /// The one carrying a form.
    Share,
}

/// The view tree for the whole page.
pub fn page(cx: &BuildCtx) -> View {
    let t = header::start(cx);

    let open = use_signal(|| Open::No);
    let answer = use_signal(|| String::from(NOT_ANSWERED));
    let email = use_signal(String::new);
    let copy_of = use_signal(|| false);

    // Written from inside the sheet and read on the page: proof that the
    // button pressed really runs its action rather than merely closing the
    // panel.
    let answer_with = move |what: &'static str| {
        move || {
            answer.set(what.to_string());
            open.set(Open::No);
        }
    };

    let content = header::page(
        cx,
        &t,
        TITLE,
        CAPTION,
        [header::specimen(
            &t,
            "Two sheets, one keyboard contract",
            [
                View::from(
                    row([
                        View::from(button(OPEN_EXPORT).on_press(move || open.set(Open::Export))),
                        View::from(
                            button_variant(OPEN_SHARE, ButtonVariant::Secondary)
                                .on_press(move || open.set(Open::Share)),
                        ),
                    ])
                    .spacing(t.space(3.0))
                    .cross(CrossAlign::Center),
                ),
                header::notes(&t, format!("{ANSWER_PREFIX}{}", answer.get())),
            ],
        )],
    );

    overlay_layer(content)
        .overlay(
            sheet(EXPORT_TITLE)
                .message(
                    "Pick a date range in the next window. The file is \
                     saved as CSV.",
                )
                .open(open.get() == Open::Export)
                .cancel("Cancel", answer_with("Cancel"))
                .confirm("Export", answer_with("Export")),
        )
        .overlay(
            sheet(SHARE_TITLE)
                .message("Anyone with the link can read this invoice.")
                .content(form(&t, email, copy_of))
                .open(open.get() == Open::Share)
                .cancel("Cancel", answer_with("Cancel"))
                .confirm("Send", answer_with("Send")),
        )
        .into()
}

/// The form inside the second sheet — the reason a sheet is wider than a
/// dialog.
fn form(t: &Theme, email: Signal<String>, copy_of: Signal<bool>) -> View {
    column([
        View::from(
            text_field(email.get())
                .label(EMAIL_COLUMN)
                .placeholder("name@example.com")
                .on_change(move |v: &str| email.set(v.to_string())),
        ),
        View::from(
            switch(COPY_TOGGLE)
                .on(copy_of.get())
                .on_change(move |v| copy_of.set(v)),
        ),
    ])
    .spacing(t.space(3.0))
    .cross(CrossAlign::Stretch)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::access::AccessRole;
    use silka_core::app::AppRuntime;
    use silka_core::input::{
        Event, KeyCode, KeyEvent, NamedKey, PointerButton, PointerEvent, PointerPhase,
    };
    use silka_paint::{Point, Rect, Size};
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset};
    use std::time::{Duration, Instant};

    const VIEWPORT: Size = Size::new(960.0, 720.0);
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
            test.idle();
            test
        }

        fn frame(&mut self) {
            self.clock += FRAME;
            self.ui.animate_at(self.clock, crate::shell::forward);
            self.ui.frame();
        }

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
            self.idle();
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
            self.idle();
        }

        fn answer(&self) -> String {
            let tree = self.ui.access_tree();
            tree.entries()
                .iter()
                .filter_map(|e| e.node.label.clone())
                .find(|l| l.starts_with(ANSWER_PREFIX))
                .unwrap_or_else(|| panic!("the answer row is missing:\n{}", tree.dump()))
        }
    }

    #[test]
    fn the_page_starts_without_a_sheet() {
        let test = Test::new(Theme::cupertino(Appearance::Dark));
        assert!(!test.exists(EXPORT_TITLE));
        assert!(test.exists(OPEN_EXPORT));
        assert!(test.answer().ends_with(NOT_ANSWERED));
    }

    #[test]
    fn the_sheet_drops_from_the_top_edge_and_silences_the_page() {
        let mut test = Test::new(Theme::cupertino(Appearance::Light));
        test.button(OPEN_EXPORT);

        let tree = test.ui.access_tree();
        let panel = tree
            .find_label(EXPORT_TITLE)
            .unwrap_or_else(|| panic!("{}", tree.dump()));
        assert_eq!(panel.node.role, AccessRole::Dialog);
        assert!(
            tree.find_label(OPEN_EXPORT).is_none(),
            "the page behind the modal is still announced:\n{}",
            tree.dump()
        );

        // Hinged to the top edge: the panel touches it, rather than sitting in
        // the middle of the window the way a dialog does.
        let inner = *panel.children.first().expect("the panel is empty");
        let bounds = tree.get(inner).expect("the panel is drawn").bounds;
        assert!(
            bounds.min_y() <= 0.5,
            "panel {bounds:?} does not touch the top edge"
        );
    }

    #[test]
    fn a_sheet_button_answers_and_then_closes() {
        let mut test = Test::new(Theme::cupertino(Appearance::Dark));
        test.button(OPEN_EXPORT);
        test.button("Export");
        assert!(test.answer().ends_with("Export"));
        assert!(!test.exists(EXPORT_TITLE));
        // …and the page behind it comes back to life.
        assert!(test.exists(OPEN_EXPORT));
    }

    #[test]
    fn esc_cancels_just_like_in_a_dialog() {
        let mut test = Test::new(Theme::tailwind(Appearance::Dark));
        test.button(OPEN_EXPORT);

        // Tab enters the trap, Esc runs cancel — the exact contract a dialog
        // has, because it is literally the same code.
        test.key(NamedKey::Tab);
        test.key(NamedKey::Escape);
        assert!(test.answer().ends_with("Cancel"));
        assert!(!test.exists(EXPORT_TITLE));
    }

    #[test]
    fn the_form_inside_the_sheet_has_real_controls() {
        let mut test = Test::new(Theme::cupertino(Appearance::Light));
        test.button(OPEN_SHARE);

        for name in [EMAIL_COLUMN, COPY_TOGGLE] {
            assert!(test.exists(name), "{name} is missing from the sheet");
        }
        test.button("Send");
        assert!(test.answer().ends_with("Send"));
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
