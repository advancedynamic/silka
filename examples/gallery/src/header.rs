//! The furniture every demo page repeats: a title, the paragraph under it, and
//! the small heading above each specimen.
//!
//! It exists for one reason. Sixteen Tier 4/5 pages were written in one go, and
//! without a shared header each of them would have invented its own type size
//! for "title" — which is precisely the drift a gallery is supposed to *catch*.
//! One function means one answer, and a token regression in the heading shows
//! up on every page at once instead of on the one page someone remembered to
//! update.
//!
//! Nothing here knows anything about a component: it is text, spacing and
//! tokens, and not one number in it is a literal (§2.6, §2.7).

use silka_core::app::{BuildCtx, ScaleFactor};
use silka_core::signals::Signal;
use silka_core::tree::{CrossAlign, MainAlign};
use silka_core::view::{column, View};
use silka_paint::Insets;
use silka_text::FontWeight;
use silka_theme::{SpaceToken, Theme};
use silka_widgets::{active_fonts, text};

use crate::shell::InsideShell;

/// How wide a paragraph is allowed to get, in multiples of its type size.
///
/// Roughly 80 characters: past that the eye loses the start of the next line,
/// which is a typographic fact rather than a design opinion. Counted in type
/// size, not in spacing steps, because density scales the steps and leaves the
/// type alone — a paragraph must not get narrower when the padding does.
pub const PARAGRAPH_EM: f32 = 40.0;

/// The widest a paragraph on this theme may be, in logical points.
pub fn paragraph_width(t: &Theme) -> f32 {
    t.typography.body_size * PARAGRAPH_EM
}

/// The theme for this build pass, with the glyph atlas already told which
/// screen it is rasterising for.
///
/// Every page opens with these two lines; putting them here means a page that
/// forgets the scale factor cannot exist (§3.3).
pub fn start(cx: &BuildCtx) -> Theme {
    let t: Theme = cx.expect_env::<Signal<Theme>>().get();
    let dpi: ScaleFactor = cx.expect_env::<Signal<ScaleFactor>>().get();
    active_fonts().set_scale_factor(dpi.get());
    t
}

/// The page title.
pub fn title(t: &Theme, body_text: &str) -> View {
    text(body_text)
        .size(t.typography.title2.size)
        .weight(FontWeight::SEMIBOLD)
        // Negative tracking at large sizes — an SF habit (§3.6).
        .tracking(t.typography.title2.tracking)
        .color(t.color.label)
        .single_line()
        .into()
}

/// The paragraph under the title: what to look at, and what to try.
pub fn caption(t: &Theme, body_text: &str) -> View {
    text(body_text)
        .size(t.typography.callout.size)
        .line_height(t.typography.callout.line_height)
        .color(t.color.secondary_label)
        .max_width(paragraph_width(t))
        .into()
}

/// How a page opens: its title and the paragraph under it.
///
/// Inside the shell the toolbar already says which page this is, so only the
/// paragraph is left; a page shown on its own (`--solo`, or a test) has nothing
/// above it and keeps the title.
pub fn opener(cx: &BuildCtx, t: &Theme, name: &str, summary: &str) -> View {
    if cx.env::<InsideShell>().is_some() {
        return caption(t, summary);
    }
    column([title(t, name), caption(t, summary)])
        .spacing(t.space(2.0))
        .cross(CrossAlign::Start)
        .into()
}

/// The heading above one specimen.
pub fn part(t: &Theme, body_text: &str) -> View {
    text(body_text)
        .size(t.typography.subheadline.size)
        .weight(FontWeight::SEMIBOLD)
        .color(t.color.secondary_label)
        .single_line()
        .into()
}

/// A line of prose inside a specimen — the caption that says what just
/// happened.
pub fn notes(t: &Theme, body_text: impl Into<String>) -> View {
    text(body_text)
        .size(t.typography.callout.size)
        .color(t.color.secondary_label)
        .max_width(paragraph_width(t))
        .into()
}

/// Title, paragraph, then the specimens — the shape of every Tier 4/5 page.
pub fn page(
    cx: &BuildCtx,
    t: &Theme,
    name: &str,
    summary: &str,
    content: impl IntoIterator<Item = View>,
) -> View {
    let mut child = vec![opener(cx, t, name, summary)];
    child.extend(content);
    column(child)
        .spacing(t.space(4.0))
        // A desktop page starts at the top left and its panels share both
        // edges; the alignment is the layout engine's job (§3.4).
        .main(MainAlign::Start)
        .cross(CrossAlign::Stretch)
        .padding(Insets::all(t.space(5.0)))
        .into()
}

/// One specimen: a hairline panel with its heading, then whatever it is
/// showing off.
pub fn specimen(t: &Theme, name: &str, content: impl IntoIterator<Item = View>) -> View {
    let mut child = vec![part(t, name)];
    child.extend(content);
    column(child)
        .spacing(t.space(3.0))
        .cross(CrossAlign::Start)
        .padding(Insets::all(t.space(4.0)))
        .corners(t.corners(t.radius.md))
        .border(t.space_of(SpaceToken::Px), t.color.separator)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_theme::{Appearance, Preset};

    /// The header is the one place a Tier 4/5 page is allowed to name a type
    /// size, so it is the one place worth pinning: both presets have to answer,
    /// and the answers have to differ from one another.
    #[test]
    fn a_title_is_always_larger_than_its_paragraph_in_both_presets() {
        for preset in [Preset::Cupertino, Preset::Tailwind] {
            let t = Theme::new(preset, Appearance::Light);
            assert!(
                t.typography.title2.size > t.typography.body.size,
                "{preset:?}: the page title is not larger than its content"
            );
            assert!(
                t.typography.subheadline.size <= t.typography.body.size,
                "{preset:?}: a section title rivals the page title"
            );
        }
    }

    /// Density is about padding: a denser gallery must not re-wrap its prose.
    #[test]
    fn paragraph_width_ignores_density() {
        let t = Theme::cupertino(Appearance::Dark);
        let compact = t.with_density(silka_theme::Density::Compact);
        assert!(compact.space(1.0) < t.space(1.0));
        assert_eq!(paragraph_width(&compact), paragraph_width(&t));
    }
}
