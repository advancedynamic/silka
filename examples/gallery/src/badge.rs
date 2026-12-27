//! Demo page: **badge** (`KOMPONEN.md` Tier 4).
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | Correct in both presets | `--preset tailwind`: the pill keeps [`silka_theme::RadiusToken::Full`], so only the type and the tint change |
//! | Dark mode | `--appearance dark`: every tone is a token, so all five move together |
//! | The tone vocabulary | five tones × three variants, in one grid — "danger" has to look the same here as on a filter chip |
//! | A count cannot overflow its pill | `99+` instead of a four-digit number stretching a dot across a toolbar |
//! | One character is a circle | the `3` pill is as wide as it is tall, because the minimum width **is** the height |
//! | AccessKit node | a badge with a name is announced as "Status: Paid"; one without is structural, so its text is not read twice |
//! | Reduced motion | nothing here moves: a badge is a statement, not a control |
//!
//! ```text
//! cargo run -p silka-gallery -- --page badge
//! cargo run -p silka-gallery -- --page badge --preset tailwind --appearance light
//! ```
//!
//! The page deliberately shows the **whole** matrix rather than a pretty
//! selection: a tone that only looks right next to its own kind is a tone that
//! will surprise someone in a table row.

use silka_core::app::BuildCtx;
use silka_core::tree::{CrossAlign, MainAlign};
use silka_core::view::{column, row, View};
use silka_theme::Theme;
use silka_widgets::{badge, badge_count, BadgeTone, BadgeVariant};

use crate::header;

/// The page title.
pub const TITLE: &str = "Badge";

/// The paragraph under the title.
pub const CAPTION: &str = "A status pill: five tones × three variants, plus a \
    counter that cannot overflow. A badge states something — the clickable \
    thing is a ghost-variant button, and mixing the two turns a status into a \
    mysterious button.";

/// The a11y name of the status pill the tests look for.
pub const STATUS_NAME: &str = "Status: Paid";
/// The a11y name of the unread counter.
pub const COUNT_NAME: &str = "Unread messages";
/// The counter that is deliberately larger than its cap.
pub const LARGE_COUNT: u64 = 1_240;
/// The cap the large counter is written against.
pub const LIMIT: u64 = 99;

/// The view tree for the whole page.
pub fn page(cx: &BuildCtx) -> View {
    let t = header::start(cx);
    header::page(
        cx,
        &t,
        TITLE,
        CAPTION,
        [matrix(&t), counter(&t), in_sentence(&t)],
    )
}

/// Every tone against every variant — the grid that makes an inconsistent tone
/// impossible to miss.
fn matrix(t: &Theme) -> View {
    let row_view = BadgeVariant::ALL.map(|variant| {
        let pill = BadgeTone::ALL.map(|tone| {
            View::from(
                badge(tone.name())
                    .key(format!("{}-{}", variant.name(), tone.name()))
                    .tone(tone)
                    .variant(variant),
            )
        });
        View::from(
            row([
                header::notes(t, variant.name()),
                View::from(row(pill).spacing(t.space(2.0)).cross(CrossAlign::Center)),
            ])
            .spacing(t.space(4.0))
            .cross(CrossAlign::Center),
        )
    });

    header::specimen(
        t,
        "Tone × variant",
        [View::from(column(row_view).spacing(t.space(3.0)))],
    )
}

/// Counts, including one that has to be capped.
fn counter(t: &Theme) -> View {
    header::specimen(
        t,
        "Counter",
        [View::from(
            row([
                View::from(badge_count(3).tone(BadgeTone::Accent)),
                View::from(badge_count(12).tone(BadgeTone::Accent)),
                View::from(
                    badge_count(LARGE_COUNT)
                        .max_count(LARGE_COUNT, LIMIT)
                        .tone(BadgeTone::Danger)
                        .label(COUNT_NAME),
                ),
                View::from(badge("Draft").dot(true)),
            ])
            .spacing(t.space(3.0))
            .cross(CrossAlign::Center),
        )],
    )
}

/// A badge where badges actually live: at the end of a line of text.
fn in_sentence(t: &Theme) -> View {
    header::specimen(
        t,
        "Inline",
        [View::from(
            row([
                header::notes(t, "Invoice #001280"),
                View::from(
                    badge("Paid")
                        .tone(BadgeTone::Success)
                        .soft()
                        .label(STATUS_NAME),
                ),
            ])
            .spacing(t.space(2.0))
            .main(MainAlign::Start)
            .cross(CrossAlign::Center),
        )],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::app::AppRuntime;
    use silka_paint::{Command, Size};
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset};

    const VIEWPORT: Size = Size::new(900.0, 760.0);

    fn ui(theme: Theme) -> AppRuntime {
        headless_app(theme, page).sized(VIEWPORT.width, VIEWPORT.height)
    }

    #[test]
    fn a_named_pill_is_announced_once_and_a_plain_one_not_twice() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();

        let tree = ui.access_tree();
        for name in [STATUS_NAME, COUNT_NAME] {
            assert!(
                tree.find_label(name).is_some(),
                "{name} is missing from the a11y tree:\n{}",
                tree.dump()
            );
        }
        // A pill with no name of its own is still readable — its text is the
        // whole of what it says.
        assert!(
            tree.find_label(BadgeTone::Neutral.name()).is_some(),
            "a pill without a name is not readable at all:\n{}",
            tree.dump()
        );
        // …but a *named* pill must not be announced twice: the name replaces
        // the text rather than joining it.
        assert!(
            tree.find_label("Paid").is_none(),
            "a named pill is announced twice:\n{}",
            tree.dump()
        );
        assert!(ui.is_idle(), "a badge animates nothing");
    }

    #[test]
    fn a_large_counter_is_capped_instead_of_overflowing() {
        // The page's only claim about text: what the capped counter says.
        assert_eq!(silka_widgets::format_count(LARGE_COUNT, LIMIT), "99+");
        assert_eq!(silka_widgets::format_count(12, LIMIT), "12");
    }

    #[test]
    fn every_pill_color_comes_from_a_token_in_both_presets() {
        for preset in [Preset::Cupertino, Preset::Tailwind] {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance);
                let mut ui = ui(t);
                ui.frame();
                assert_eq!(ui.scene().clear_color(), t.color.background);

                let is_valid = [
                    t.color.label,
                    t.color.secondary_label,
                    t.color.tertiary_label,
                    t.color.on_accent,
                    t.color.accent,
                    t.color.success,
                    t.color.warning,
                    t.color.destructive,
                ];
                for c in ui.scene().commands() {
                    if let Command::GlyphRun(r) = c {
                        assert!(
                            is_valid.contains(&r.color),
                            "text color is not from a token: {:?} ({preset:?} {appearance:?})",
                            r.color
                        );
                    }
                }
            }
        }
    }
}
