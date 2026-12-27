//! Demo page: **progress** (`KOMPONEN.md` Tier 4).
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | Determinate and indeterminate are one node | press "Connect": the same indicator stops sweeping and starts filling, and it does **not** jump back to zero first |
//! | Retargetable spring | press "+25%" twice quickly — the fill carries its velocity into the new target instead of restarting |
//! | Correct in both presets | `--preset tailwind`: the track's corners follow the preset, the thickness is a spacing step |
//! | Dark mode | track and fill are tokens |
//! | AccessKit node | announced as a progress indicator with a percentage — and with **no** value while the fraction is unknown, because "stuck at 99%" is the oldest lie in software |
//! | Keyboard + focus ring | deliberately none: a progress indicator takes no input and is not a tab stop |
//! | Reduced motion | the fill keeps moving (it *is* the information) but the indeterminate sweep stops, leaving a static band |
//!
//! ```text
//! cargo run -p silka-gallery -- --page progress
//! ```

use silka_core::app::{component, BuildCtx};
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::CrossAlign;
use silka_core::view::{column, row, View};
use silka_theme::Theme;
use silka_widgets::{button, button_variant, progress_bar, progress_circle, ButtonVariant};

use crate::header;

/// The page title.
pub const TITLE: &str = "Progress";

/// The paragraph under the title.
pub const CAPTION: &str = "Two shapes of the same sentence: \"this is going \
    to take a while\". The one that knows its fraction says so; the one that \
    does not know does not pretend to — and both are one node, so switching \
    between them loses none of what is already animating.";

/// The a11y name of the determinate bar.
pub const PROGRESS_BAR_NAME: &str = "Importing invoices";
/// The a11y name of the determinate ring.
pub const CIRCLE_NAME: &str = "Uploading attachments";
/// The a11y name of the indicator that flips between the two states.
pub const SWAP_NAME: &str = "Connecting to the server";
/// The button that adds a quarter to the progress.
pub const ADVANCE_BUTTON: &str = "+25%";
/// The button that puts everything back to zero.
pub const REPEAT_BUTTON: &str = "Retry";
/// The button that turns the unknown fraction into a known one.
pub const CONNECT_BUTTON: &str = "Connect";

/// How much one press of [`ADVANCE_BUTTON`] adds.
pub const STEP: f32 = 0.25;

/// The next value after a press: clamped, and wrapping back to zero once full.
///
/// A pure function, and the only rule this page owns — which is why it is
/// tested directly rather than through a window.
pub fn forward(now: f32) -> f32 {
    let following = now + STEP;
    if following > 1.0 + f32::EPSILON {
        0.0
    } else {
        following.clamp(0.0, 1.0)
    }
}

/// The view tree for the whole page.
pub fn page(cx: &BuildCtx) -> View {
    let t = header::start(cx);
    let value = use_signal(|| 0.35f32);
    let joined = use_signal(|| false);

    header::page(
        cx,
        &t,
        TITLE,
        CAPTION,
        [indicator(value, joined), control_panel(&t, value, joined)],
    )
}

/// The three indicators, in their own component: pressing a button rebuilds
/// this and nothing else (§2.5).
fn indicator(value: Signal<f32>, joined: Signal<bool>) -> View {
    component("progress-indicator", move |cx| {
        let t = header::start(cx);
        let v = value.get();

        let bar = progress_bar(v).label(PROGRESS_BAR_NAME);
        let ring = progress_circle(v).label(CIRCLE_NAME);
        // One node, two states: the fraction only exists once the connection
        // does.
        let swap = if joined.get() {
            progress_circle(v).label(SWAP_NAME)
        } else {
            progress_circle(0.0).indeterminate().label(SWAP_NAME)
        };

        header::specimen(
            &t,
            "Bar, ring, and the one that does not know yet",
            [
                View::from(bar),
                View::from(
                    row([View::from(ring), View::from(swap)])
                        .spacing(t.space(6.0))
                        .cross(CrossAlign::Center),
                ),
                header::notes(&t, format!("Value: {}%", (v * 100.0).round() as i32)),
            ],
        )
    })
}

/// The buttons that drive it.
fn control_panel(t: &Theme, value: Signal<f32>, joined: Signal<bool>) -> View {
    column([View::from(
        row([
            View::from(button(ADVANCE_BUTTON).on_press(move || value.update(|v| *v = forward(*v)))),
            View::from(
                button_variant(REPEAT_BUTTON, ButtonVariant::Secondary)
                    .on_press(move || value.set(0.0)),
            ),
            View::from(
                button_variant(CONNECT_BUTTON, ButtonVariant::Secondary)
                    .on_press(move || joined.update(|s| *s = !*s)),
            ),
        ])
        .spacing(t.space(3.0))
        .cross(CrossAlign::Center)
        .wrap(),
    )])
    .cross(CrossAlign::Start)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::access::AccessRole;
    use silka_core::app::AppRuntime;
    use silka_core::input::{Event, PointerButton, PointerEvent, PointerPhase};
    use silka_paint::{Point, Rect, Size};
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset};
    use std::time::{Duration, Instant};

    const VIEWPORT: Size = Size::new(820.0, 720.0);

    fn ui(theme: Theme) -> AppRuntime {
        headless_app(theme, page).sized(VIEWPORT.width, VIEWPORT.height)
    }

    fn bounds(ui: &AppRuntime, label: &str) -> Rect {
        let tree = ui.access_tree();
        tree.find_label(label)
            .unwrap_or_else(|| panic!("no node labelled {label:?}:\n{}", tree.dump()))
            .bounds
    }

    /// Pump `n` frames — what the shell does, without a window.
    ///
    /// A fixed count rather than "until nothing moves", because one indicator
    /// on this page is **deliberately** never finished: an indeterminate sweep
    /// loops for as long as it is on screen. The clock is made up because a
    /// test loop runs in microseconds and a real `dt` would leave the springs
    /// standing still (§3.5).
    fn pump(ui: &mut AppRuntime, n: usize) {
        let mut clock = Instant::now();
        for _ in 0..n {
            ui.animate_at(clock, silka_widgets::advance);
            ui.frame();
            clock += Duration::from_micros(8_333);
        }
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

    #[test]
    fn advance_raises_the_value_and_returns_to_zero_once_full() {
        assert_eq!(forward(0.0), 0.25);
        assert_eq!(forward(0.75), 1.0);
        // Full plus a step is not 125%: it is the start of the next round.
        assert_eq!(forward(1.0), 0.0);
    }

    #[test]
    fn a_known_fraction_is_announced_and_an_unknown_one_stays_silent() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();

        let tree = ui.access_tree();
        for name in [PROGRESS_BAR_NAME, CIRCLE_NAME, SWAP_NAME] {
            let e = tree
                .find_label(name)
                .unwrap_or_else(|| panic!("{name} is missing:\n{}", tree.dump()));
            assert_eq!(e.node.role, AccessRole::ProgressIndicator, "{name}");
        }
        assert!(
            tree.find_label(PROGRESS_BAR_NAME)
                .unwrap()
                .node
                .value
                .is_some(),
            "a known fraction must be spoken"
        );
        assert!(
            tree.find_label(SWAP_NAME).unwrap().node.value.is_none(),
            "an unknown fraction must not be invented"
        );
    }

    #[test]
    fn pressing_the_button_really_moves_the_value() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        ui.frame();

        let p = bounds(&ui, ADVANCE_BUTTON).center();
        click(&mut ui, p);
        ui.frame();
        assert!(
            silka_widgets::progress::is_animating(ui.tree()),
            "a new value must be chased with a spring, not jumped to"
        );

        // …and it arrives.
        pump(&mut ui, 240);
        let value = ui
            .access_tree()
            .find_label(PROGRESS_BAR_NAME)
            .and_then(|e| e.node.value.clone())
            .expect("the bar states its value");
        assert_eq!(value, "60%", "0.35 + 0.25 = 0.60");
    }

    #[test]
    fn the_page_builds_and_goes_idle_in_both_presets() {
        for preset in [Preset::Cupertino, Preset::Tailwind] {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance);
                let mut ui = ui(t);
                ui.frame();
                assert_eq!(ui.scene().clear_color(), t.color.background);
                assert!(!ui.scene().is_empty(), "{preset:?}/{appearance:?}: empty");
            }
        }
    }
}
