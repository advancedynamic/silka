//! Demo page: **skeleton** (`KOMPONEN.md` Tier 4).
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | The placeholder is the shape of what is coming | press "Load": the real card takes exactly the room the skeleton was holding, so nothing jumps |
//! | The shimmer is quads, not a gradient | `silka-paint` has no gradient command; the highlight is a handful of alpha-stepped quads and looks the same |
//! | Correct in both presets | base and highlight are [`silka_theme::ColorToken::SurfaceSunken`] and `SurfaceHover`; nothing else has a colour |
//! | AccessKit node | hidden by default — a screen reader must not read a wall of empty boxes — unless it is given a name, which turns it into a busy progress indicator |
//! | Reduced motion | the shimmer loops forever and carries no information, so reduced motion **stops** it and leaves a plain block |
//!
//! ```text
//! cargo run -p silka-gallery -- --page skeleton
//! ```

use silka_core::app::{component, BuildCtx};
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::{BoxConstraints, CrossAlign};
use silka_core::view::{constrained, row, View};
use silka_theme::{RadiusToken, Theme};
use silka_widgets::{
    button, card_padded, skeleton, skeleton_circle, skeleton_text, text, CardVariant,
};

use crate::header;

/// The page title.
pub const TITLE: &str = "Skeleton";

/// The paragraph under the title.
pub const CAPTION: &str = "A spinner says \"something is happening\"; a \
    skeleton says \"THIS is happening, and this is the shape it will take\". \
    That is what keeps the page from jumping when the data lands — the room \
    was booked from the start.";

/// The button that swaps the placeholder for the real thing.
pub const LOAD_BUTTON: &str = "Load";
/// The button that puts the placeholder back.
pub const REPEAT_BUTTON: &str = "Clear again";
/// The a11y name of the one skeleton that is deliberately announced.
pub const BUSY_NAME: &str = "Loading the summary";
/// The heading of the card that arrives once loaded.
pub const CARD_TITLE: &str = "August summary";
/// The body of the card that arrives once loaded.
pub const CARD_CONTENT: &str = "Rp 128.400.000 from 42 transactions.";

/// The diameter of the round placeholder, in points.
pub const MIDLINE: f32 = 40.0;

/// The view tree for the whole page.
pub fn page(cx: &BuildCtx) -> View {
    let t = header::start(cx);
    let loaded = use_signal(|| false);

    header::page(
        cx,
        &t,
        TITLE,
        CAPTION,
        [shape(&t), swap(loaded), control_panel(&t, loaded)],
    )
}

/// The three shapes a skeleton comes in.
fn shape(t: &Theme) -> View {
    header::specimen(
        t,
        "Lines, circles, blocks",
        [
            View::from(
                row([
                    View::from(skeleton_circle(MIDLINE)),
                    // A paragraph is a share of the width it is offered, so in
                    // a row that hugs its content the width has to be said.
                    View::from(constrained(
                        BoxConstraints::new(t.space(60.0), t.space(60.0), 0.0, f32::INFINITY),
                        skeleton_text(3),
                    )),
                ])
                .spacing(t.space(4.0))
                .cross(CrossAlign::Start),
            ),
            View::from(
                skeleton()
                    .width(t.space(60.0))
                    .height(t.space(3.0))
                    .rounded(RadiusToken::Sm)
                    // The one placeholder with a name: it is the page's own
                    // "still working" announcement, and the others stay silent
                    // so a screen reader does not read four empty boxes.
                    .label(BUSY_NAME),
            ),
        ],
    )
}

/// The same box, before and after — the point of the component.
fn swap(loaded: Signal<bool>) -> View {
    component("skeleton-swap", move |cx| {
        let t = header::start(cx);
        let content: Vec<View> = if loaded.get() {
            vec![
                View::from(
                    text(CARD_TITLE)
                        .size(t.typography.headline.size)
                        .color(t.color.label)
                        .single_line(),
                ),
                View::from(
                    text(CARD_CONTENT)
                        .size(t.typography.body.size)
                        .color(t.color.secondary_label),
                ),
            ]
        } else {
            vec![
                View::from(
                    skeleton()
                        .height(t.typography.headline.size)
                        .width_fraction(0.6),
                ),
                skeleton_text(2),
            ]
        };

        header::specimen(
            &t,
            "Before and after",
            [View::from(
                card_padded(content)
                    .variant(CardVariant::Outlined)
                    .label(CARD_TITLE),
            )],
        )
    })
}

/// The two buttons that flip it.
fn control_panel(t: &Theme, loaded: Signal<bool>) -> View {
    row([
        View::from(button(LOAD_BUTTON).on_press(move || loaded.set(true))),
        View::from(button(REPEAT_BUTTON).on_press(move || loaded.set(false))),
    ])
    .spacing(t.space(3.0))
    .cross(CrossAlign::Center)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::animation::Motion;
    use silka_core::app::AppRuntime;
    use silka_core::input::{Event, PointerButton, PointerEvent, PointerPhase};
    use silka_paint::{Point, Rect, Size};
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset};
    use std::time::Duration;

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
    fn only_one_placeholder_is_announced() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();

        let tree = ui.access_tree();
        assert!(
            tree.find_label(BUSY_NAME).is_some(),
            "a named placeholder must be readable:\n{}",
            tree.dump()
        );
        // The unnamed ones are hidden: a wall of empty boxes is noise, not
        // information.
        let count = tree
            .dump()
            .lines()
            .filter(|l| l.trim_start().starts_with("progress "))
            .count();
        assert_eq!(
            count,
            1,
            "an unnamed placeholder is announced too:\n{}",
            tree.dump()
        );
    }

    #[test]
    fn the_card_replaces_the_placeholder_without_disappearing() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        ui.frame();
        assert!(
            ui.access_tree().find_label(CARD_TITLE).is_some(),
            "even an empty card is still a named landmark"
        );

        let p = bounds(&ui, LOAD_BUTTON).center();
        click(&mut ui, p);
        ui.frame();

        let tree = ui.access_tree();
        assert!(
            tree.dump().contains(CARD_CONTENT),
            "the real content never arrived:\n{}",
            tree.dump()
        );
    }

    #[test]
    fn the_shimmer_stops_when_motion_is_reduced() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();
        assert!(
            silka_widgets::skeleton::is_animating(ui.tree()),
            "without any setting, the placeholder shimmers"
        );

        let _ = ui.set_motion(Motion::Reduced);
        // The shimmer learns about the setting from the **tick**, so a frame
        // without one would still be sweeping.
        ui.animate(silka_widgets::advance);
        ui.frame();
        assert!(
            !silka_widgets::skeleton::is_animating(ui.tree()),
            "the shimmer is decorative motion that repeats forever: it must stop"
        );
    }

    #[test]
    fn the_page_builds_in_both_presets() {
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
