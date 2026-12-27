//! Demo page: **the card grid, written in the utility vocabulary** (§2.6).
//!
//! Its visual content is still the one from [`crate::cards`] — squircles on the
//! left, arcs on the right, radius and elevation growing per row — but nothing
//! about the route there is hand-made any more:
//!
//! 1. **No `Scene` is assembled here.** The page is a view tree; the scene is
//!    born from `signals → view-diff → layout → paint` inside
//!    [`silka_core::app::AppRuntime`] (§2, §3.5).
//! 2. **No layout arithmetic.** `crate::cards` computes
//!    `(width - padding * 2 - gap) * 0.5` for every cell; here the whole page
//!    is `div().p_6().gap_4()` plus `expanded()`, and Taffy does the division
//!    (§3.4).
//! 3. **No `theme.` in the styling.** `bg(ColorToken::Surface)`,
//!    `border_1(ColorToken::Separator)`, `elevation(ShadowToken::Md)` name the
//!    *role*; the ambient theme turns them into numbers while the view is being
//!    built (§2.6, §2.7).
//!
//! The same card, before and after the vocabulary (this file's own history):
//!
//! ```text
//! // before — four values, four theme lookups, three imports
//! fixed(0.0, 0.0)
//!     .background(t.color.surface)
//!     .corners(Corners::uniform(radius, style))
//!     .border(t.space(0.25), t.color.separator)
//!     .shadow(shadow)
//!
//! // after — four roles, no theme lookup, and three interaction states on top
//! interactive(fixed(0.0, 0.0))
//!     .bg(ColorToken::Surface)
//!     .border_1(ColorToken::Separator)
//!     .elevation(ShadowToken::Md)
//!     .hover(|s| s.bg(ColorToken::SurfaceHover))
//!     .pressed(|s| s.bg(ColorToken::SurfacePressed).scale(0.98))
//!     .focused(|s| s.ring(ColorToken::FocusRing))
//! ```
//!
//! …and the page frame lost its arithmetic entirely: `.spacing(t.space(4.0))`
//! `.cross(CrossAlign::Stretch)` `.padding(Insets::all(t.space(6.0)))` became
//! `.gap_4()` `.p_6()`, with `Insets` and `CrossAlign` no longer imported.
//!
//! ## The cards used to jump
//!
//! Every card is an `interactive(…)` with `hover`/`pressed`/`focused`, and each
//! of those states is a spring rather than a cut — the point of the
//! `utility-spring` milestone. Before it, `Interactive` picked a color with an
//! `if` chain, so an application-written card (exactly this one) snapped between
//! two colors within a single frame while first-party widgets, each carrying
//! their own spring, glided. Motion now belongs to the system: this page asks
//! for **no** duration, no curve, no timer, and still transitions.
//!
//! Under reduced motion the colors land instantly and the press scale does not
//! happen at all — decorative motion is dropped, informative motion is not
//! (§3.5). Nothing on this page has to know that either.

use silka_core::app::{component, BuildCtx};
use silka_core::signals::{Key, Signal};
use silka_core::view::{div, expanded, fixed, interactive, View};
use silka_paint::{CornerStyle, Corners};
use silka_theme::{ColorToken, RadiusToken, ShadowToken, Theme};

/// How many card rows (one row = one radius token + one elevation token).
pub const ROW: usize = 4;

/// The view tree for the whole page — this is what gets handed to `run_app`.
///
/// Read in the root scope: a theme change rebuilds this page in its entirety,
/// which is exactly what we want since every value here is a token.
pub fn page(cx: &BuildCtx) -> View {
    // The read is the subscription. The *values* are not taken from `t`: the
    // utilities below resolve their own tokens against the same theme, which is
    // ambient for the duration of this build pass.
    let _t: Theme = cx.expect_env::<Signal<Theme>>().get();

    div()
        .p_6()
        .gap_4()
        .children((0..ROW).map(|row| {
            expanded(
                div()
                    .flex()
                    .items_stretch()
                    .gap_4()
                    .child(expanded(card(row, 0)))
                    .child(expanded(card(row, 1))),
            )
        }))
        .into()
}

/// A single card as its own component.
///
/// Each card owns its scope, so hovering one rebuilds nothing at all — the
/// state lives in the render node and moves on a spring, without a rebuild.
fn card(row: usize, column: usize) -> View {
    component(Key::num((row * 2 + column) as i64), move |cx| {
        let t: Theme = cx.expect_env::<Signal<Theme>>().get();
        let (radius, elevation) = row_style(row);
        // Squircle on the left, arc on the right. This is the one escape hatch
        // on the page and it is deliberate: comparing the two shapes is the
        // page's whole job, so the shape cannot come from the preset here. The
        // *radius* still does.
        let shape = if column == 0 {
            CornerStyle::squircle()
        } else {
            CornerStyle::Arc
        };

        // Zero size: `expanded()` hands down tight constraints, so the card
        // fills its cell. The layout numbers belong to the layout engine.
        interactive(fixed(0.0, 0.0))
            .label(name(row, column))
            .corners(Corners::uniform(t.radius.get(radius), shape))
            .bg(ColorToken::Surface)
            .border_1(ColorToken::Separator)
            .elevation(elevation)
            .hover(|s| s.bg(ColorToken::SurfaceHover))
            .pressed(|s| s.bg(ColorToken::SurfacePressed).scale(0.98))
            .focused(|s| s.ring(ColorToken::FocusRing))
            .into()
    })
}

/// Radius + elevation for a row — as **tokens**, so the page never holds a
/// number.
pub fn row_style(row: usize) -> (RadiusToken, ShadowToken) {
    match row {
        0 => (RadiusToken::Sm, ShadowToken::Sm),
        1 => (RadiusToken::Md, ShadowToken::Sm),
        2 => (RadiusToken::Lg, ShadowToken::Md),
        _ => (RadiusToken::Xl, ShadowToken::Lg),
    }
}

/// The a11y name of one card — also what the tests click, so what a test aims
/// at is exactly what a screen reader announces (§3.8).
pub fn name(row: usize, column: usize) -> String {
    let (radius, _) = row_style(row);
    let shape = if column == 0 { "squircle" } else { "arc" };
    format!("Card {} {shape}", radius.name())
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::animation::Motion;
    use silka_core::app::AppRuntime;
    use silka_core::input::{Event, PointerButton, PointerEvent, PointerPhase};
    use silka_paint::{Command, Point, Quad, Rect, Size};
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset};
    use std::time::{Duration, Instant};

    const VIEWPORT: Size = Size::new(1024.0, 720.0);

    /// A headless app assembled exactly the way `run_app` does it.
    fn ui(theme: Theme) -> AppRuntime {
        headless_app(theme, page).sized(VIEWPORT.width, VIEWPORT.height)
    }

    /// One complete frame, animation tick included — the same order as the
    /// shell (`silka_platform::run_app_with`).
    fn frame(ui: &mut AppRuntime, time: Instant) {
        ui.animate_at(time, silka_widgets::advance);
        ui.frame();
    }

    fn bounds(ui: &AppRuntime) -> Vec<Quad> {
        ui.scene()
            .commands()
            .iter()
            .filter_map(|c| match c {
                Command::Quad(q) => Some(q.clone()),
                _ => None,
            })
            .collect()
    }

    /// A card's rectangle **according to the accessibility tree** — the tests
    /// aim where a screen reader announces (§3.8).
    fn card_box(ui: &AppRuntime, label: &str) -> Rect {
        let tree = ui.access_tree();
        tree.find_label(label)
            .unwrap_or_else(|| panic!("no card labelled {label:?}:\n{}", tree.dump()))
            .bounds
    }

    #[test]
    fn one_card_per_cell_and_all_of_them_rest_on_a_double_shadow() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();
        assert_eq!(bounds(&ui).len(), ROW * 2);
        // Two shadows + one quad per card, just like the `card` page.
        assert_eq!(ui.scene().len(), ROW * 2 * 3);
    }

    #[test]
    fn the_layout_is_computed_by_the_engine_not_by_the_page() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        ui.frame();
        let k = bounds(&ui);
        for row in k.chunks(2) {
            // Left and right are equally wide, aligned, and never overlap.
            assert_eq!(row[0].rect.size, row[1].rect.size);
            assert_eq!(row[0].rect.min_y(), row[1].rect.min_y());
            assert!(row[0].rect.max_x() <= row[1].rect.min_x() + 1e-3);
        }
        for two in k.chunks(2).collect::<Vec<_>>().windows(2) {
            assert!(two[0][0].rect.max_y() <= two[1][0].rect.min_y() + 1e-3);
        }
        // Everything is inside the viewport, and nothing has zero size.
        for q in &k {
            assert!(q.rect.min_x() >= 0.0 && q.rect.min_y() >= 0.0, "{q:?}");
            assert!(q.rect.max_x() <= VIEWPORT.width + 1e-3, "{q:?}");
            assert!(q.rect.max_y() <= VIEWPORT.height + 1e-3, "{q:?}");
            assert!(!q.rect.size.is_empty(), "{q:?}");
        }
    }

    #[test]
    fn padding_and_gap_come_from_the_4pt_scale() {
        // `p_6()` = 6 steps, `gap_4()` = 4 steps — in both presets, without the
        // page ever holding a number.
        for preset in [Preset::Cupertino, Preset::Tailwind] {
            let t = Theme::new(preset, Appearance::Light);
            let mut ui = ui(t);
            ui.frame();
            let k = bounds(&ui);
            assert_eq!(k[0].rect.min_x(), t.space(6.0), "{preset:?}");
            assert_eq!(k[0].rect.min_y(), t.space(6.0), "{preset:?}");
            assert_eq!(
                k[1].rect.min_x() - k[0].rect.max_x(),
                t.space(4.0),
                "{preset:?}"
            );
            assert!(
                (k[2].rect.min_y() - k[0].rect.max_y() - t.space(4.0)).abs() < 1e-3,
                "{preset:?}"
            );
        }
    }

    #[test]
    fn the_left_column_is_squircle_and_the_right_column_is_arc() {
        let mut ui = ui(Theme::tailwind(Appearance::Light));
        ui.frame();
        for row in bounds(&ui).chunks(2) {
            assert_eq!(row[0].corners.style, CornerStyle::squircle());
            assert_eq!(row[1].corners.style, CornerStyle::Arc);
            assert_eq!(row[0].corners.radii, row[1].corners.radii);
        }
    }

    #[test]
    fn radius_and_elevation_rise_with_each_row() {
        let t = Theme::cupertino(Appearance::Dark);
        let mut ui = ui(t);
        ui.frame();
        let k = bounds(&ui);
        let radius: Vec<f32> = k.chunks(2).map(|b| b[0].corners.radii.max()).collect();
        assert_eq!(
            radius,
            vec![t.radius.sm, t.radius.md, t.radius.lg, t.radius.xl]
        );
        assert!(radius.windows(2).all(|w| w[0] < w[1]), "{radius:?}");
    }

    #[test]
    fn colors_always_come_from_tokens() {
        for preset in [Preset::Cupertino, Preset::Tailwind] {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance);
                let mut ui = ui(t);
                ui.frame();
                assert_eq!(ui.scene().clear_color(), t.color.background);
                for q in bounds(&ui) {
                    assert_eq!(q.background, t.color.surface, "{preset:?} {appearance:?}");
                    assert_eq!(q.border_color, t.color.separator);
                    // `border_1()` is the hairline token, one point in every
                    // preset.
                    assert_eq!(q.border_width, t.space(0.25));
                }
            }
        }
    }

    #[test]
    fn a_theme_change_rebuilds_the_page_and_it_goes_idle_afterwards() {
        let light = Theme::cupertino(Appearance::Light);
        let mut ui = ui(light);
        ui.frame();
        assert!(ui.is_idle(), "a static page leaves no work behind");

        let dark = Theme::cupertino(Appearance::Dark);
        let signal: Signal<Theme> = ui.env().expect("the theme is provided in Env");
        signal.set(dark);
        assert!(!ui.is_idle(), "a theme change schedules exactly one frame");

        ui.set_clear_color(dark.color.background);
        let report = ui.frame();
        assert_eq!(report.rebuilt, 1, "the root is what reads the theme");
        assert_eq!(report.diff.created, 0, "no node was recreated");
        assert_eq!(report.diff.removed, 0);

        // A theme swap **re-aims** the same springs the hover uses, so the
        // cards cross-fade into dark mode instead of blinking. Pump the frames
        // the way the shell does until everything has settled.
        let mut clock = Instant::now();
        let mut n = 0;
        while !ui.is_idle() {
            clock += Duration::from_millis(16);
            frame(&mut ui, clock);
            n += 1;
            assert!(n < 600, "the theme transition never finishes");
        }
        // The new colour arrives resolved: the page said `ColorToken::Surface`
        // once and never mentioned a theme again.
        for q in bounds(&ui) {
            assert_eq!(q.background, dark.color.surface);
        }
    }

    /// The regression this page exists to guard: a card must **not** land on
    /// its hover colour within the frame the pointer arrives.
    #[test]
    fn a_card_transitions_on_hover_instead_of_jumping() {
        let t = Theme::cupertino(Appearance::Dark);
        let mut ui = ui(t);
        let mut clock = Instant::now();
        frame(&mut ui, clock);

        let target = card_box(&ui, &name(0, 0)).center();
        ui.dispatch(&Event::Pointer(PointerEvent::new(
            PointerPhase::Move,
            Point::new(target.x, target.y),
            Duration::ZERO,
        )));

        // Two frames: the first one only re-aims the spring (the pointer
        // arrived between ticks), the second is the first one that moves it.
        for _ in 0..2 {
            clock += Duration::from_millis(16);
            frame(&mut ui, clock);
        }
        let now = bounds(&ui)[0].background;
        assert_ne!(
            now, t.color.surface_hover,
            "the hover color was reached within two frames — that is a jump, not a transition"
        );
        assert_ne!(now, t.color.surface, "it has not moved at all");

        // …and it does finish, without anyone touching a timer.
        let mut n = 0;
        while !ui.is_idle() {
            clock += Duration::from_millis(16);
            frame(&mut ui, clock);
            n += 1;
            assert!(n < 600, "the hover transition never finishes");
        }
        assert!(n > 1, "the transition must take more than one frame");
        assert_eq!(bounds(&ui)[0].background, t.color.surface_hover);
    }

    /// Pointer leaves halfway: the spring reverses from where it is, it does not
    /// restart from the resting colour.
    #[test]
    fn a_pointer_leaving_midway_reverses_without_a_seam() {
        let t = Theme::cupertino(Appearance::Dark);
        let mut ui = ui(t);
        let mut clock = Instant::now();
        frame(&mut ui, clock);

        let target = card_box(&ui, &name(0, 0)).center();
        ui.dispatch(&Event::Pointer(PointerEvent::new(
            PointerPhase::Move,
            Point::new(target.x, target.y),
            Duration::ZERO,
        )));
        for _ in 0..3 {
            clock += Duration::from_millis(16);
            frame(&mut ui, clock);
        }
        let center = bounds(&ui)[0].background;

        // Out of the window entirely.
        ui.dispatch(&Event::Pointer(PointerEvent::new(
            PointerPhase::Move,
            Point::new(-10.0, -10.0),
            Duration::from_millis(64),
        )));
        clock += Duration::from_millis(16);
        frame(&mut ui, clock);
        let after = bounds(&ui)[0].background;
        assert_ne!(after, center, "it did not move back");
        assert_ne!(after, t.color.surface, "returning at once = a jump");
    }

    /// Reduced motion: the colour lands at once (a half-faded card is worse than
    /// no transition), and the press scale never happens at all (§3.5).
    #[test]
    fn reduced_motion_lands_at_once_and_does_not_shrink() {
        let t = Theme::cupertino(Appearance::Light);
        let mut ui = ui(t);
        ui.set_motion(Motion::Reduced);
        let mut clock = Instant::now();
        frame(&mut ui, clock);
        let before = bounds(&ui)[0].rect;

        let target = card_box(&ui, &name(0, 0)).center();
        let point = Point::new(target.x, target.y);
        for e in [
            PointerEvent::new(PointerPhase::Move, point, Duration::ZERO),
            PointerEvent::new(PointerPhase::Down, point, Duration::from_millis(8))
                .button(PointerButton::Primary),
        ] {
            ui.dispatch(&Event::Pointer(e));
        }
        clock += Duration::from_millis(16);
        frame(&mut ui, clock);

        assert_eq!(
            bounds(&ui)[0].background,
            t.color.surface_pressed,
            "reduced motion means landing, not fading"
        );
        assert_eq!(
            bounds(&ui)[0].rect.size,
            before.size,
            "scale is decorative motion: in this mode it does not happen at all"
        );
    }
}
