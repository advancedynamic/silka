//! Demo page: **popover** (`KOMPONEN.md` Tier 4).
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | The arrow points at what opened it | open the panel and drag the window down: when it flips above the trigger, the arrow flips with it — and this page computes not one coordinate |
//! | It is a panel you may enter | unlike a tooltip, the pointer can go in and use the controls; a click **outside** is what closes it |
//! | Light dismissal | Esc, or a click anywhere else, and the panel leaves carrying its velocity rather than blinking out |
//! | Controls inside keep working | the switch in the panel really writes the summary line below the buttons |
//! | Without an arrow it is still a popover | the second panel drops the arrow and moves to the reading-end side — one method, no second component |
//! | AccessKit node | [`silka_core::access::AccessRole::Dialog`] with the caller's name; the content behind it stays reachable, because a popover is not modal |
//!
//! ```text
//! cargo run -p silka-gallery -- --page popover
//! ```
//!
//! Where the anchor comes from is [`crate::anchor`]: a node never learns its
//! own position, so the trigger's rectangle is published after the frame's
//! layout and read here as an ordinary signal.

use silka_core::app::BuildCtx;
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::{CrossAlign, MainAlign};
use silka_core::view::{column, row, View};
use silka_paint::Insets;
use silka_theme::Theme;
use silka_widgets::overlay::{Anchor, Side};
use silka_widgets::{button, button_variant, overlay_layer, popover, switch, ButtonVariant};

use crate::{anchor, header};

/// The page title.
pub const TITLE: &str = "Popover";

/// The paragraph under the title.
pub const CAPTION: &str = "A panel anchored to whatever opened it — and its \
    arrow really does point back at it. All of its placement belongs to the \
    same overlay system as dialog and menu; the only thing this component adds \
    is that arrow, which reads whichever side was finally used.";

/// The node key of the trigger that opens the arrowed panel.
pub const FILTER_KEY: &str = "popover-filter";
/// The node key of the trigger that opens the arrowless one.
pub const HELP_KEY: &str = "popover-help";

/// The arrowed trigger's name.
pub const FILTER_BUTTON: &str = "Filter…";
/// The arrowless trigger's name.
pub const HELP_BUTTON: &str = "What is this?";

/// The arrowed panel's a11y name.
pub const PANEL_FILTER: &str = "Filter transactions";
/// The arrowless panel's a11y name.
pub const HELP_PANEL: &str = "About this page";

/// The switch inside the panel — proof that a control inside a popover is a
/// control, not a picture of one.
pub const PAID_TOGGLE: &str = "Hide the paid ones";

/// The button that closes the panel from inside it.
pub const APPLY_BUTTON: &str = "Apply";

/// The summary line's prefix, so a test can find it without matching the value.
pub const SUMMARY_PREFIX: &str = "Hide the paid ones: ";

/// The view tree for the whole page.
pub fn page(cx: &BuildCtx) -> View {
    let t = header::start(cx);

    let open_filter = use_signal(|| false);
    let open_help = use_signal(|| false);
    let hide = use_signal(|| false);

    let j_filter = use_signal(Anchor::default);
    let help_anchor = use_signal(Anchor::default);
    anchor::track_it(FILTER_KEY, j_filter);
    anchor::track_it(HELP_KEY, help_anchor);

    let content = header::page(
        cx,
        &t,
        TITLE,
        CAPTION,
        [header::specimen(
            &t,
            "Two panels, one placement system",
            [
                View::from(
                    row([
                        View::from(
                            button(FILTER_BUTTON)
                                .key(FILTER_KEY)
                                .on_press(move || open_filter.update(|b| *b = !*b)),
                        ),
                        View::from(
                            button_variant(HELP_BUTTON, ButtonVariant::Secondary)
                                .key(HELP_KEY)
                                .on_press(move || open_help.update(|b| *b = !*b)),
                        ),
                    ])
                    .spacing(t.space(3.0))
                    .cross(CrossAlign::Center),
                ),
                header::notes(&t, format!("{SUMMARY_PREFIX}{}", yes_no(hide.get()))),
            ],
        )],
    );

    overlay_layer(content)
        .overlay(
            popover(panel_filter(&t, hide, open_filter))
                .key("panel-filter")
                .open(open_filter.get())
                .anchor(j_filter.get())
                .side(Side::Bottom)
                .width(t.space(56.0))
                .label(PANEL_FILTER)
                .on_dismiss(move || open_filter.set(false)),
        )
        .overlay(
            popover(help_panel(&t))
                .key("panel-help")
                .open(open_help.get())
                .anchor(help_anchor.get())
                .side(Side::End)
                .arrow(false)
                .width(t.space(60.0))
                .label(HELP_PANEL)
                .on_dismiss(move || open_help.set(false)),
        )
        .into()
}

/// "yes"/"no" — the summary line's value, kept out of the format string so a
/// test can assert on the words rather than on a `Debug` spelling.
pub fn yes_no(value: bool) -> &'static str {
    if value {
        "yes"
    } else {
        "no"
    }
}

/// The arrowed panel: a real control and a button that closes it.
fn panel_filter(t: &Theme, hide: Signal<bool>, open: Signal<bool>) -> View {
    column([
        View::from(
            switch(PAID_TOGGLE)
                .on(hide.get())
                .on_change(move |v| hide.set(v)),
        ),
        View::from(
            button_variant(APPLY_BUTTON, ButtonVariant::Primary).on_press(move || open.set(false)),
        ),
    ])
    .spacing(t.space(3.0))
    .cross(CrossAlign::Stretch)
    .main(MainAlign::Start)
    .padding(Insets::all(t.space(0.5)))
    .into()
}

/// The arrowless panel: prose only, and therefore nothing to tab to.
fn help_panel(t: &Theme) -> View {
    column([header::notes(
        t,
        "A panel with no arrow, on the trailing side. That side is logical: \
         right in an LTR document, left in RTL — and it still flips on its own \
         when the window edge is close.",
    )])
    .padding(Insets::all(t.space(0.5)))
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

    const VIEWPORT: Size = Size::new(900.0, 700.0);
    const FRAME: Duration = Duration::from_millis(16);

    struct Test {
        ui: AppRuntime,
        clock: Instant,
    }

    impl Test {
        fn new(theme: Theme) -> Self {
            anchor::forget();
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

        /// Pump frames until nothing is moving any more.
        fn idle(&mut self) {
            let mut n = 0;
            while !self.ui.is_idle() {
                self.frame();
                n += 1;
                assert!(n < 600, "the page never goes idle");
            }
            // One extra frame, because the anchor seam publishes **after** a
            // layout: the very first open is placed on the frame after it.
            self.frame();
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

        /// The summary line, read out of the a11y tree.
        fn summary(&self) -> String {
            let tree = self.ui.access_tree();
            tree.entries()
                .iter()
                .filter_map(|e| e.node.label.clone())
                .find(|l| l.starts_with(SUMMARY_PREFIX))
                .unwrap_or_else(|| panic!("the summary row is missing:\n{}", tree.dump()))
        }
    }

    #[test]
    fn page_starts_closed() {
        let test = Test::new(Theme::cupertino(Appearance::Dark));
        assert!(!test.exists(PANEL_FILTER));
        assert!(!test.exists(HELP_PANEL));
        assert!(test.exists(FILTER_BUTTON));
        assert!(test.summary().ends_with("no"));
    }

    #[test]
    fn a_click_opens_the_panel_below_its_trigger() {
        let mut test = Test::new(Theme::cupertino(Appearance::Light));
        test.button(FILTER_BUTTON);

        let tree = test.ui.access_tree();
        let panel = tree
            .find_label(PANEL_FILTER)
            .unwrap_or_else(|| panic!("{}", tree.dump()));
        assert_eq!(panel.node.role, AccessRole::Dialog);

        // A popover is not modal: the page behind it is still announced.
        assert!(
            tree.find_label(FILTER_BUTTON).is_some(),
            "the content behind the popover was silenced too — that is modal behaviour"
        );

        let trigger = test.bounds(FILTER_BUTTON);
        let inner = *panel.children.first().expect("the panel is empty");
        let bounds = tree.get(inner).expect("the panel is drawn").bounds;
        assert!(
            bounds.min_y() >= trigger.max_y(),
            "panel {bounds:?} is not below its trigger {trigger:?}"
        );
    }

    #[test]
    fn controls_inside_the_panel_really_work() {
        let mut test = Test::new(Theme::cupertino(Appearance::Dark));
        test.button(FILTER_BUTTON);
        assert!(test.summary().ends_with("no"));

        test.button(PAID_TOGGLE);
        assert!(
            test.summary().ends_with("yes"),
            "the switch inside the popover is only a picture"
        );

        // …and the button inside closes the panel it lives in.
        test.button(APPLY_BUTTON);
        assert!(!test.exists(PANEL_FILTER));
    }

    #[test]
    fn esc_and_an_outside_click_both_close() {
        let mut test = Test::new(Theme::tailwind(Appearance::Dark));

        test.button(FILTER_BUTTON);
        // Focus does **not** move to a freshly opened panel on its own yet (a
        // gap recorded in `silka_widgets::overlay`), and Esc travels up from
        // whatever holds the keyboard — so the keyboard is put inside the panel
        // first, exactly as a reader would by reaching for its switch.
        test.button(PAID_TOGGLE);
        test.key(NamedKey::Escape);
        assert!(!test.exists(PANEL_FILTER), "Esc did not close the panel");

        test.button(HELP_BUTTON);
        assert!(test.exists(HELP_PANEL));
        test.click(Point::new(6.0, 6.0));
        assert!(
            !test.exists(HELP_PANEL),
            "an outside click did not close the panel"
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
