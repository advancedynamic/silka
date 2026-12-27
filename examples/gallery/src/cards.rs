//! Demo page: **squircle vs arc card grid**.
//!
//! One page for checking by eye what the unit tests already guard numerically
//! (REKOMENDASI §9.9: the gallery is a visual test tool, not a side example):
//!
//! - the left column uses **squircles** (superellipse, Apple-style continuous
//!   corners), the right column uses **arcs** (web-style circular arcs) with
//!   exactly the same nominal radius — the difference should read as a curve
//!   that "starts earlier" and a smoother transition into the straight edge,
//!   not as a rounder box;
//! - each row raises the radius (tokens `sm`→`xl`) and the elevation, so the
//!   **layered ambient + key shadows** get exercised too: the shadow must
//!   follow the card's corner shape;
//! - each card has a hairline border, to confirm the stroke sits exactly
//!   inside the edge of that same shape.
//!
//! This page is the **only place** allowed to pick a corner shape of its own,
//! because comparing the two is precisely its job. Every other value — colors,
//! radii, spacing, shadow recipes — still comes from the active theme tokens
//! (§2.6).
//!
//! ## Kept on purpose: this is the "before" picture
//!
//! Everything here is assembled by hand — the `Scene`, and the grid arithmetic
//! in [`cards`] (`(width - padding * 2 - gap) * 0.5`, one multiplication
//! per cell). It predates both the widget layer and the utility vocabulary, and
//! it is deliberately **not** being rewritten: it is the reference the newer
//! path is measured against, and it stays reachable through `--page card`.
//!
//! The same picture through the framework is [`crate::reactive`]: no scene, no
//! arithmetic, no theme lookups in the styling, and hover/press/focus on top —
//! with the cards transitioning on springs instead of snapping. Read the two
//! files side by side; that comparison is the point.

use silka_paint::{CornerStyle, Corners, Quad, Rect, Scene, ShadowPair, Size};
use silka_theme::Theme;

/// How many cards per column (one row = one radius + one elevation).
const ROW: usize = 4;

/// A single demo card, reduced to pure geometry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Card {
    /// The card's rectangle in logical points.
    pub rect: Rect,
    /// The corner geometry being shown off.
    pub corners: Corners,
    /// The layered shadow recipe from the theme tokens.
    pub shadow: ShadowPair,
}

/// Assemble a single frame's scene for this page.
pub fn scene(theme: &Theme, size: Size) -> Scene {
    let mut scene = Scene::new(theme.color.background);
    // The hairline follows the spacing scale (0.25 steps = 1pt), not a loose
    // magic number.
    let border = theme.space(0.25);
    for card in cards(theme, size) {
        scene.push_shadowed(
            Quad::new(card.rect)
                .background(theme.color.surface)
                .corners(card.corners)
                .border(border, theme.color.separator),
            card.shadow,
        );
    }
    scene
}

/// Grid layout — pure logic, tested without a GPU.
///
/// Two columns (squircle on the left, arc on the right) × `ROW` rows. If
/// the window is too narrow to fit the padding and gaps, the grid shrinks to
/// zero and never produces a card with a negative size.
pub fn cards(theme: &Theme, size: Size) -> Vec<Card> {
    let padding = theme.space(6.0);
    let gap = theme.space(4.0);

    let column_width = ((size.width - padding * 2.0 - gap) * 0.5).max(0.0);
    let row_height =
        ((size.height - padding * 2.0 - gap * (ROW as f32 - 1.0)) / ROW as f32).max(0.0);

    // The radius grows per row; the elevation grows with it so the layered
    // shadows are seen developing alongside the shape.
    let row = [
        (theme.radius.sm, theme.shadow.sm),
        (theme.radius.md, theme.shadow.sm),
        (theme.radius.lg, theme.shadow.md),
        (theme.radius.xl, theme.shadow.lg),
    ];
    let column = [CornerStyle::squircle(), CornerStyle::Arc];

    let mut out = Vec::with_capacity(ROW * column.len());
    for (i, (radius, shadow)) in row.into_iter().enumerate() {
        let y = padding + (row_height + gap) * i as f32;
        for (j, style) in column.into_iter().enumerate() {
            let x = padding + (column_width + gap) * j as f32;
            let rect = Rect::new(x, y, column_width, row_height);
            out.push(Card {
                rect,
                // The nominal radius is identical in both columns: what is
                // being compared is the shape, not the size.
                corners: Corners::uniform(radius, style).clamp_to(rect.size),
                shadow,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_paint::Command;
    use silka_theme::{Appearance, Preset};

    const VIEWPORT: Size = Size::new(1024.0, 720.0);

    fn theme() -> Theme {
        Theme::cupertino(Appearance::Dark)
    }

    #[test]
    fn a_grid_of_two_columns_and_four_rows() {
        assert_eq!(cards(&theme(), VIEWPORT).len(), ROW * 2);
    }

    #[test]
    fn the_left_column_is_squircle_and_the_right_column_is_arc() {
        for pair in cards(&theme(), VIEWPORT).chunks(2) {
            assert_eq!(pair[0].corners.style, CornerStyle::squircle());
            assert_eq!(pair[1].corners.style, CornerStyle::Arc);
            // The nominal radii must match exactly — otherwise the visual
            // comparison means nothing.
            assert_eq!(pair[0].corners.radii, pair[1].corners.radii);
            assert!(pair[0].rect.min_x() < pair[1].rect.min_x());
        }
    }

    #[test]
    fn the_comparison_still_holds_in_the_tailwind_preset() {
        // This page deliberately ignores `theme.radius.style` — in any preset
        // it must still show off both shapes.
        let t = Theme::tailwind(Appearance::Light);
        let k = cards(&t, VIEWPORT);
        assert_eq!(k[0].corners.style, CornerStyle::squircle());
        assert_eq!(k[1].corners.style, CornerStyle::Arc);
        // …but the numbers still come from that preset's tokens
        // (Tailwind sm = 4pt).
        assert_eq!(k[0].corners.radii.max(), t.radius.sm);
    }

    #[test]
    fn the_radius_rises_with_every_row() {
        let t = theme();
        let k = cards(&t, VIEWPORT);
        let radius: Vec<f32> = k.chunks(2).map(|b| b[0].corners.radii.max()).collect();
        assert_eq!(
            radius,
            vec![t.radius.sm, t.radius.md, t.radius.lg, t.radius.xl]
        );
        assert!(radius.windows(2).all(|w| w[0] < w[1]), "{radius:?}");
    }

    #[test]
    fn the_elevation_rises_up_to_the_last_row() {
        let t = theme();
        let k = cards(&t, VIEWPORT);
        let first = k[0].shadow.ambient.blur;
        let last = k[k.len() - 1].shadow.ambient.blur;
        assert!(last > first, "{first} → {last}");
    }

    #[test]
    fn every_card_is_inside_the_viewport() {
        for card in cards(&theme(), VIEWPORT) {
            assert!(
                card.rect.min_x() >= 0.0 && card.rect.min_y() >= 0.0,
                "{card:?}"
            );
            assert!(card.rect.max_x() <= VIEWPORT.width + 1e-3, "{card:?}");
            assert!(card.rect.max_y() <= VIEWPORT.height + 1e-3, "{card:?}");
            assert!(!card.rect.size.is_empty(), "{card:?}");
        }
    }

    #[test]
    fn cards_do_not_overlap_each_other() {
        let k = cards(&theme(), VIEWPORT);
        for pair in k.chunks(2) {
            assert!(pair[0].rect.max_x() <= pair[1].rect.min_x());
        }
        for row in k.chunks(2).collect::<Vec<_>>().windows(2) {
            assert!(row[0][0].rect.max_y() <= row[1][0].rect.min_y());
        }
    }

    #[test]
    fn a_window_that_is_too_small_produces_no_negative_sizes() {
        for size in [Size::ZERO, Size::new(10.0, 10.0), Size::new(0.0, 720.0)] {
            for card in cards(&theme(), size) {
                assert!(card.rect.size.width >= 0.0, "{size:?}");
                assert!(card.rect.size.height >= 0.0, "{size:?}");
            }
        }
    }

    #[test]
    fn the_radius_is_clamped_for_a_flat_card() {
        // Short window: the `xl` token must not exceed half the card height.
        let narrow = Size::new(400.0, 200.0);
        for card in cards(&theme(), narrow) {
            let limit = card.rect.size.min_side() * 0.5;
            assert!(card.corners.radii.max() <= limit + 1e-3, "{card:?}");
        }
    }

    #[test]
    fn every_card_becomes_two_shadows_plus_one_box() {
        let s = scene(&theme(), VIEWPORT);
        assert_eq!(s.len(), ROW * 2 * 3);
        match s.commands() {
            [Command::Shadow(_), Command::Shadow(_), Command::Quad(_), ..] => {}
            other => panic!("wrong command order: {:?}", &other[..3.min(other.len())]),
        }
    }

    #[test]
    fn colors_always_come_from_tokens() {
        for preset in [Preset::Cupertino, Preset::Tailwind] {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance);
                let s = scene(&t, VIEWPORT);
                assert_eq!(s.clear_color(), t.color.background);
                let bounds: Vec<_> = s
                    .commands()
                    .iter()
                    .filter_map(|c| match c {
                        Command::Quad(q) => Some(q),
                        _ => None,
                    })
                    .collect();
                assert!(!bounds.is_empty());
                for q in bounds {
                    assert_eq!(q.background, t.color.surface, "{preset:?} {appearance:?}");
                    assert_eq!(q.border_color, t.color.separator);
                    assert_eq!(q.border_width, 1.0, "hairline = 0.25 spacing step");
                }
            }
        }
    }
}
