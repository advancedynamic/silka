//! Demo page: **tooltip** (`KOMPONEN.md` Tier 4).
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | It waits, and the wait is the component | rest the pointer on "Save" — nothing happens for half a second, and *that* is why crossing a toolbar leaves no trail of panels behind |
//! | The grace period | move off the trigger and straight back: the panel never blinks, because leaving starts a countdown rather than a close |
//! | The impatient variant | the second trigger uses [`silka_widgets::tooltip::TooltipDelay::instant`] — the same component, a different pair of numbers |
//! | It never catches the pointer | move *onto* the panel: it disappears, because a tooltip is [`silka_widgets::overlay::Barrier::None`] and the control under it stopped being hovered |
//! | Auto-flip | drag the window until a trigger nears the screen edge; the panel changes sides without this page computing a single coordinate |
//! | AccessKit node | announced as a tooltip carrying its own text — the control it describes keeps its own name |
//! | Reduced motion | the fade is **decorative**, so reduced motion removes it outright instead of merely calming it |
//!
//! ```text
//! cargo run -p silka-gallery -- --page tooltip
//! ```
//!
//! # Where "the pointer is here" comes from
//!
//! Not from the widget crate: [`silka_widgets::tooltip::TooltipTimer`] is
//! deliberately pure, and there is no "pointer entered widget X" hook in the
//! frame cycle yet. The gallery supplies both halves itself —
//! [`crate::anchor`] publishes *where* the trigger is and [`crate::touch`]
//! publishes *whether it is hovered* — and both are read here as ordinary
//! signals.

use silka_core::app::BuildCtx;
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::CrossAlign;
use silka_core::view::{row, View};
use silka_widgets::overlay::{Anchor, Side};
use silka_widgets::tooltip::TooltipDelay;
use silka_widgets::{button, button_variant, overlay_layer, tooltip, ButtonVariant};

use crate::{anchor, header, touch};

/// The page title.
pub const TITLE: &str = "Tooltip";

/// The paragraph under the title.
pub const CAPTION: &str = "A short label that appears beside whatever the \
    pointer rests on. What makes it a component is not the panel but the wait: \
    half a second before it appears, a tenth of a second before it leaves, and \
    one \"warm\" second when a neighbour is the next thing rested on.";

/// The node key of the patient trigger — what [`crate::anchor`] measures and
/// [`crate::touch`] watches.
pub const PATIENT_KEY: &str = "tooltip-patient";
/// The node key of the instant trigger.
pub const FAST_KEY: &str = "tooltip-fast";
/// The node key of the trigger whose panel sits on the reading-end side.
pub const SIDE_KEY: &str = "tooltip-side";

/// The patient trigger's own name.
pub const PATIENT_BUTTON: &str = "Save";
/// The instant trigger's own name.
pub const FAST_BUTTON: &str = "Duplicate";
/// The side-placed trigger's own name.
pub const SIDE_BUTTON: &str = "Archive it";

/// What the patient tooltip says.
pub const PATIENT_TEXT: &str = "Save to file (⌘S)";
/// What the instant tooltip says.
pub const FAST_TEXT: &str = "Copy as a new document";
/// What the side-placed tooltip says.
pub const SIDE_TEXT: &str = "Move to the archive";

/// The delays the first trigger uses — the platform default.
pub const PATIENT: TooltipDelay = TooltipDelay::HIG;

/// The view tree for the whole page.
pub fn page(cx: &BuildCtx) -> View {
    let t = header::start(cx);

    // Three triggers, three pairs of signals. Registering on every rebuild is
    // free: both seams replace an entry rather than appending one, and the
    // hover timer survives so the countdown is not restarted sixty times a
    // second.
    let patient = trigger(PATIENT_KEY, PATIENT);
    let fast = trigger(FAST_KEY, TooltipDelay::instant());
    let beside = trigger(SIDE_KEY, PATIENT);

    let content = header::page(
        cx,
        &t,
        TITLE,
        CAPTION,
        [
            header::specimen(
                &t,
                "It waits, then it answers",
                [
                    View::from(
                        row([
                            View::from(button(PATIENT_BUTTON).key(PATIENT_KEY)),
                            View::from(
                                button_variant(FAST_BUTTON, ButtonVariant::Secondary).key(FAST_KEY),
                            ),
                        ])
                        .spacing(t.space(3.0))
                        .cross(CrossAlign::Center),
                    ),
                    header::notes(
                        &t,
                        "The left one waits half a second; the right one answers \
                         instantly. Same component — the only difference is two \
                         numbers.",
                    ),
                ],
            ),
            header::specimen(
                &t,
                "A logical side, not left-right",
                [
                    View::from(button_variant(SIDE_BUTTON, ButtonVariant::Ghost).key(SIDE_KEY)),
                    header::notes(
                        &t,
                        "The panel is asked for on the trailing side: right in \
                         an LTR document, left in an RTL one — and it still \
                         flips on its own when the window edge is close.",
                    ),
                ],
            ),
        ],
    );

    // Content first, panels after: the order written here **is** the stacking
    // order, and not one panel computes its own position.
    overlay_layer(content)
        .overlay(
            tooltip(PATIENT_TEXT)
                .key("panel-patient")
                .open(patient.is_open.get())
                .anchor(patient.anchor.get())
                .side(Side::Top),
        )
        .overlay(
            tooltip(FAST_TEXT)
                .key("panel-fast")
                .open(fast.is_open.get())
                .anchor(fast.anchor.get())
                .side(Side::Bottom),
        )
        .overlay(
            tooltip(SIDE_TEXT)
                .key("panel-side")
                .open(beside.is_open.get())
                .anchor(beside.anchor.get())
                .side(Side::End),
        )
        .into()
}

/// The two signals one trigger needs: where it is, and whether it is hovered.
#[derive(Clone, Copy)]
struct Trigger {
    anchor: Signal<Anchor>,
    is_open: Signal<bool>,
}

/// Register a trigger with both gallery seams and hand back its signals.
fn trigger(key: &'static str, delay: TooltipDelay) -> Trigger {
    let p = Trigger {
        anchor: use_signal(Anchor::default),
        is_open: use_signal(|| false),
    };
    anchor::track_it(key, p.anchor);
    touch::track_it(key, p.is_open, delay);
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::access::AccessRole;
    use silka_core::app::AppRuntime;
    use silka_core::input::{Event, PointerEvent, PointerPhase};
    use silka_paint::{Point, Rect, Size};
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset, Theme};
    use std::time::{Duration, Instant};

    const VIEWPORT: Size = Size::new(900.0, 700.0);
    /// One 60 Hz frame — a made-up clock, because a test must never wait on
    /// real time to let a countdown run (§9.5).
    const FRAME: Duration = Duration::from_millis(16);

    /// This page inside the same lifecycle the shell runs it in: **`forward`**,
    /// not `silka_widgets::advance`, because the two gallery seams this page
    /// depends on live there.
    struct Test {
        ui: AppRuntime,
        clock: Instant,
    }

    impl Test {
        fn new(theme: Theme) -> Self {
            anchor::forget();
            touch::forget();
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

        /// Put the pointer at `point` and deliver the frame it schedules.
        fn point_at(&mut self, point: Point) {
            self.ui.dispatch(&Event::Pointer(PointerEvent::new(
                PointerPhase::Move,
                point,
                Duration::ZERO,
            )));
            self.frame();
        }
    }

    #[test]
    fn the_page_starts_without_a_single_panel() {
        let test = Test::new(Theme::cupertino(Appearance::Dark));
        for text in [PATIENT_TEXT, FAST_TEXT, SIDE_TEXT] {
            assert!(!test.exists(text), "{text} appeared without a pointer");
        }
        for button in [PATIENT_BUTTON, FAST_BUTTON, SIDE_BUTTON] {
            assert!(test.exists(button), "{button} is missing");
        }
    }

    #[test]
    fn a_resting_pointer_opens_the_panel_but_not_at_once() {
        let mut test = Test::new(Theme::cupertino(Appearance::Light));
        let p = test.bounds(PATIENT_BUTTON).center();

        test.point_at(p);
        assert!(
            !test.exists(PATIENT_TEXT),
            "it appeared on the first frame: the delay is gone, and the delay is \
             the component"
        );

        // The pointer is not moving any more, so nothing but the seam's own
        // request for the next frame can finish the countdown.
        test.frames(60);
        let tree = test.ui.access_tree();
        let panel = tree
            .find_label(PATIENT_TEXT)
            .unwrap_or_else(|| panic!("the panel did not appear:\n{}", tree.dump()));
        assert_eq!(panel.node.role, AccessRole::Tooltip);

        // …and it really is beside the trigger, not in the middle of the layer,
        // which is where an **unanchored** overlay lands. The entry itself
        // spans the whole layer (that is what makes it a layer), so what is
        // measured is the panel it drew inside itself.
        let trigger = test.bounds(PATIENT_BUTTON);
        let inner = *panel
            .children
            .first()
            .unwrap_or_else(|| panic!("the tooltip entry is empty:\n{}", tree.dump()));
        let bounds = tree.get(inner).expect("the panel is drawn").bounds;
        assert!(
            bounds.max_y() <= trigger.min_y(),
            "panel {bounds:?} is not above its trigger {trigger:?}"
        );
        assert!(
            bounds.size.width < VIEWPORT.width,
            "the panel is as wide as the screen: its anchor was not read"
        );
    }

    #[test]
    fn the_instant_one_does_not_wait_at_all() {
        let mut test = Test::new(Theme::cupertino(Appearance::Dark));
        let p = test.bounds(FAST_BUTTON).center();

        test.point_at(p);
        // One more frame: the seam reads the hover flag *after* the layout that
        // the pointer event scheduled.
        test.frame();
        assert!(test.exists(FAST_TEXT), "a zero delay still waits");
        assert!(
            !test.exists(PATIENT_TEXT),
            "the neighbouring panel appeared too: hover leaks between triggers"
        );
    }

    #[test]
    fn moving_away_closes_the_panel_again() {
        let mut test = Test::new(Theme::tailwind(Appearance::Dark));
        let p = test.bounds(FAST_BUTTON).center();
        test.point_at(p);
        test.frames(4);
        assert!(test.exists(FAST_TEXT));

        test.point_at(Point::new(VIEWPORT.width - 4.0, VIEWPORT.height - 4.0));
        test.frames(90);
        assert!(
            !test.exists(FAST_TEXT),
            "the panel stayed after the pointer left"
        );
    }

    #[test]
    fn the_page_builds_and_goes_idle_in_both_presets() {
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
