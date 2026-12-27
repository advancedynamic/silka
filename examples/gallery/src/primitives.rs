//! Demo page: **Tier 0 primitives** — the type scale and the container box
//! (`KOMPONEN.md` Tier 0), both written in the utility vocabulary of §2.6.
//!
//! The two oldest pages of this gallery (the typography specimen and the
//! squircle/arc comparison) assemble a `Scene` by hand, because they predate
//! the widget layer. This page shows the same two things **through the widget
//! layer**, which is what makes them usable inside the shell — and, more
//! importantly, is what makes them a test of the real path:
//! `text()` measuring itself through `silka-text`, and a container that
//! resolves its corners and shadows from tokens.
//!
//! It is also the page where the vocabulary earns its keep the most visibly.
//! What a heading used to take, and what it takes now:
//!
//! ```text
//! // before
//! text(title)
//!     .size(t.typography.caption1.size)
//!     .weight(FontWeight::SEMIBOLD)
//!     .tracking(t.typography.caption1.tracking)
//!     .color(t.color.tertiary_label)
//!     .single_line()
//!
//! // after
//! text(title)
//!     .font(FontToken::Caption1)
//!     .font_semibold()
//!     .text_color(ColorToken::TertiaryLabel)
//!     .single_line()
//! ```
//!
//! Note what disappeared with the theme lookups: the chance of taking the
//! *size* of one role and the *tracking* of another. `font()` moves the four
//! properties of a typographic role together, because separating them is how a
//! type scale drifts.
//!
//! | What it proves | How to check it |
//! |---|---|
//! | The type scale is a set of tokens, not eleven literals | Switch preset in the top bar: every line changes size, weight and tracking at once |
//! | Optical tracking at large sizes | `large_title` is visibly tighter than `caption2` — an SF habit (§3.6) |
//! | Squircle vs arc | The left card of each pair is a superellipse, the right one a circular arc, at exactly the same nominal radius |
//! | Layered shadows follow the shape | The shadow under a squircle is not the shadow of a rounded rectangle |
//! | Dark mode | Every colour on this page is a token, so nothing here is tuned for one appearance |

use silka_core::app::{BuildCtx, ScaleFactor};
use silka_core::signals::Signal;
use silka_core::tree::CrossAlign;
use silka_core::view::{div, fixed, View};
use silka_paint::{CornerStyle, Corners};
#[cfg(test)]
use silka_theme::TypeStyle;
use silka_theme::{ColorToken, FontToken, RadiusToken, ShadowToken, Theme};
use silka_widgets::{active_fonts, text};

/// The page title.
pub const TITLE: &str = "Text & containers";

/// The sample line rendered at every step of the type scale.
pub const EXAMPLE: &str = "Sphinx of black quartz, judge my vow";

/// Size of one specimen card, in spacing steps.
const CARD: f32 = 16.0;

/// The steps of the type scale, from the smallest to the largest.
///
/// Returned as **tokens**: the page names eleven roles and holds not one
/// number, which is the whole claim — a preset switch changes all eleven at
/// once.
pub fn scale() -> [FontToken; 11] {
    FontToken::ALL
}

/// The same scale resolved against one theme — for the tests, which have to
/// compare numbers somewhere.
#[cfg(test)]
pub fn scale_in_use(t: &Theme) -> [(&'static str, TypeStyle); 11] {
    scale().map(|token| (token.name(), t.typography.get(token)))
}

/// The radius/elevation pairs shown in the container section.
pub fn level() -> [(RadiusToken, ShadowToken); 4] {
    [
        (RadiusToken::Sm, ShadowToken::Sm),
        (RadiusToken::Md, ShadowToken::Sm),
        (RadiusToken::Lg, ShadowToken::Md),
        (RadiusToken::Xl, ShadowToken::Lg),
    ]
}

/// The view tree for the whole page.
pub fn page(cx: &BuildCtx) -> View {
    let t: Theme = cx.expect_env::<Signal<Theme>>().get();
    // Text is rasterised at the real screen resolution; the logical sizes
    // below do not change with it (§3.3).
    let dpi: ScaleFactor = cx.expect_env::<Signal<ScaleFactor>>().get();
    active_fonts().set_scale_factor(dpi.get());

    div()
        .items_start()
        .gap_4()
        .p_5()
        .child(crate::header::opener(
            cx,
            &t,
            TITLE,
            "The two Tier 0 primitives every other component is built \
                 from: a line of text that measures itself, and a box that takes \
                 its corners and its shadows from tokens. Switch the preset in \
                 the top bar — this whole page follows without a single number \
                 in this file changing.",
        ))
        .child(section_title("The type scale"))
        .child(specimen())
        .child(section_title("Corners & shadows"))
        .child(cards(&t))
        .into()
}

/// A section heading.
fn section_title(title: &str) -> View {
    text(title)
        .font(FontToken::Caption1)
        .font_semibold()
        .text_color(ColorToken::TertiaryLabel)
        .single_line()
        .into()
}

/// The type scale: token name on the left, the sample rendered on the right.
fn specimen() -> View {
    div()
        .items_start()
        .gap_2()
        .children(scale().map(|token| {
            div()
                .flex()
                .cross(CrossAlign::Baseline)
                .gap_3()
                .child(
                    text(token.name())
                        .text_xs()
                        .text_color(ColorToken::TertiaryLabel)
                        .single_line(),
                )
                .child(
                    text(EXAMPLE)
                        // One call for size, line height, weight and tracking:
                        // the four properties of a typographic role travel
                        // together.
                        .font(token)
                        .text_color(ColorToken::Label)
                        .single_line(),
                )
        }))
        .into()
}

/// Four radius steps × two corner shapes.
fn cards(t: &Theme) -> View {
    let side = t.space(CARD);
    div()
        .items_start()
        .gap_3()
        .children(level().map(|(radius, elevation)| {
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    text(radius.name())
                        .text_xs()
                        .text_color(ColorToken::TertiaryLabel)
                        .single_line(),
                )
                // This page (like `cards`) is one of the few allowed to pick a
                // corner *shape* by hand, because comparing the two shapes is
                // precisely its job. Everything else — the radius included — is
                // a token.
                .child(card(t, side, radius, CornerStyle::squircle(), elevation))
                .child(card(t, side, radius, CornerStyle::Arc, elevation))
        }))
        .into()
}

/// One specimen card.
fn card(
    t: &Theme,
    side: f32,
    radius: RadiusToken,
    style: CornerStyle,
    elevation: ShadowToken,
) -> View {
    fixed(side, side)
        .bg(ColorToken::Surface)
        .rounded_raw(Corners::uniform(t.radius.get(radius), style))
        .border_1()
        .border_color(ColorToken::Separator)
        .elevation(elevation)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::app::AppRuntime;
    use silka_paint::{Command, Size};
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset};

    const VIEWPORT: Size = Size::new(960.0, 900.0);

    fn ui(theme: Theme) -> AppRuntime {
        let mut ui = headless_app(theme, page).sized(VIEWPORT.width, VIEWPORT.height);
        ui.frame();
        ui
    }

    #[test]
    fn scale_rises_monotonically() {
        for preset in [Preset::Cupertino, Preset::Tailwind] {
            let t = Theme::new(preset, Appearance::Light);
            let step = scale_in_use(&t);
            for pair in step.windows(2) {
                assert!(
                    pair[1].1.size >= pair[0].1.size,
                    "{preset:?}: '{}' ({}) is smaller than '{}' ({})",
                    pair[1].0,
                    pair[1].1.size,
                    pair[0].0,
                    pair[0].1.size
                );
            }
        }
    }

    #[test]
    fn a_large_title_is_tighter_than_small_text() {
        // Optical tracking: at large sizes the letters move closer together,
        // never further apart (§3.6).
        let t = Theme::cupertino(Appearance::Light);
        assert!(t.typography.large_title.tracking <= t.typography.caption2.tracking);
    }

    #[test]
    fn scale_follows_the_preset() {
        let a = scale_in_use(&Theme::cupertino(Appearance::Light));
        let b = scale_in_use(&Theme::tailwind(Appearance::Light));
        assert!(
            a.iter().zip(b.iter()).any(|(x, y)| x.1 != y.1),
            "both presets give an identical type scale — the token \
             has no effect at all"
        );
    }

    #[test]
    fn the_page_draws_text_and_boxes() {
        let ui = ui(Theme::cupertino(Appearance::Dark));
        let command = ui.scene().commands();
        assert!(
            command.iter().any(|c| matches!(c, Command::GlyphRun(_))),
            "not a single glyph was drawn"
        );
        assert!(
            command.iter().any(|c| matches!(c, Command::Quad(_))),
            "not a single box was drawn"
        );
        assert!(
            command.iter().any(|c| matches!(c, Command::Shadow(_))),
            "the layered shadow is not drawn"
        );
    }

    #[test]
    fn the_background_is_always_the_background_token() {
        for preset in [Preset::Cupertino, Preset::Tailwind] {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance);
                assert_eq!(ui(t).scene().clear_color(), t.color.background);
            }
        }
    }

    /// The utilities really do resolve against the theme the frame installs —
    /// not against `Theme::default`, which is the failure mode a page written
    /// this way would otherwise hide.
    #[test]
    fn specimen_boxes_take_their_color_and_hairline_from_tokens() {
        for preset in [Preset::Cupertino, Preset::Tailwind] {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance);
                let ui = ui(t);
                let bounds: Vec<_> = ui
                    .scene()
                    .commands()
                    .iter()
                    .filter_map(|c| match c {
                        Command::Quad(q) => Some(q.clone()),
                        _ => None,
                    })
                    .collect();
                assert_eq!(bounds.len(), level().len() * 2);
                for q in bounds {
                    assert_eq!(q.background, t.color.surface, "{preset:?} {appearance:?}");
                    assert_eq!(q.border_color, t.color.separator);
                    assert_eq!(q.border_width, t.space(0.25), "border_1 = hairline");
                }
            }
        }
    }

    /// Both corner shapes, at exactly the same nominal radius — the comparison
    /// this page exists for.
    #[test]
    fn each_row_pairs_a_squircle_with_an_arc_of_the_same_radius() {
        let t = Theme::cupertino(Appearance::Dark);
        let ui = ui(t);
        let bounds: Vec<_> = ui
            .scene()
            .commands()
            .iter()
            .filter_map(|c| match c {
                Command::Quad(q) => Some(q.clone()),
                _ => None,
            })
            .collect();
        for (pair, (radius, _)) in bounds.chunks(2).zip(level()) {
            assert_eq!(pair[0].corners.style, CornerStyle::squircle());
            assert_eq!(pair[1].corners.style, CornerStyle::Arc);
            assert_eq!(pair[0].corners.radii, pair[1].corners.radii);
            assert_eq!(pair[0].corners.radii.max(), t.radius.get(radius));
        }
    }
}
