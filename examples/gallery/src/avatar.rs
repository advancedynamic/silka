//! Demo page: **avatar** (`KOMPONEN.md` Tier 5).
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | The fallback is the main case | not one avatar here has a photograph, because most accounts do not; the initials are the component, not a degraded state |
//! | Initials are a function, not a guess | one word, three words, a name in a script with no capitals — [`silka_widgets::initials`] has an answer for each |
//! | The tint is deterministic | the same name always lands on the same slot, so a person keeps their colour between screens |
//! | A stack says how many are hidden | five members with room for three reads "+2", not "three of them" |
//! | AccessKit node | a named disc for a person, a single name for the group, and a decorative one is skipped entirely |
//! | Correct in both presets | diameters are spacing steps, the ring is a token, the shape follows [`silka_theme::RadiusToken`] |
//!
//! ```text
//! cargo run -p silka-gallery -- --page avatar
//! ```

use silka_core::app::BuildCtx;
use silka_core::tree::CrossAlign;
use silka_core::view::{row, View};
use silka_theme::{RadiusToken, Theme};
use silka_widgets::{avatar, avatar_group, group_plan, initials};

use crate::header;

/// The page title.
pub const TITLE: &str = "Avatar";

/// The paragraph under the title.
pub const CAPTION: &str = "A person, as a disc. What actually happens is not \
    the photo but the initials: most accounts have no picture, so that is the \
    main case — complete with a colour that is always the same for the same \
    name.";

/// The team the page shows.
pub const TEAM: [&str; 5] = [
    "Dian Permata",
    "Bagas Nugroho",
    "Sari Wulandari",
    "Rizky Pratama",
    "Nadia Ayu",
];

/// How many discs the stack has room for.
pub const LOAD: usize = 3;
/// The a11y name of the stack.
pub const TEAM_NAME: &str = "Project team";
/// The name whose initials are deliberately a single letter.
pub const ONE_WORD: &str = "Prabowo";

/// The view tree for the whole page.
pub fn page(cx: &BuildCtx) -> View {
    let t = header::start(cx);
    header::page(cx, &t, TITLE, CAPTION, [size(&t), shape(&t), stacked(&t)])
}

/// The five sizes, smallest first.
fn size(t: &Theme) -> View {
    header::specimen(
        t,
        "Size",
        [View::from(
            row([
                View::from(avatar(TEAM[0]).xs()),
                View::from(avatar(TEAM[0]).sm()),
                View::from(avatar(TEAM[0]).md()),
                View::from(avatar(TEAM[0]).lg()),
                View::from(avatar(TEAM[0]).xl()),
            ])
            .spacing(t.space(3.0))
            .cross(CrossAlign::Center),
        )],
    )
}

/// A disc, a rounded square, and one that says nothing at all.
fn shape(t: &Theme) -> View {
    header::specimen(
        t,
        "Shape and name",
        [
            View::from(
                row([
                    View::from(avatar(TEAM[1]).lg()),
                    View::from(avatar(TEAM[2]).lg().rounded(RadiusToken::Md)),
                    View::from(avatar(ONE_WORD).lg()),
                    // Decorative: it repeats a name that is already on screen,
                    // so a screen reader must not read it a second time (§3.8).
                    View::from(avatar(TEAM[3]).lg().decorative()),
                ])
                .spacing(t.space(3.0))
                .cross(CrossAlign::Center),
            ),
            header::notes(
                t,
                format!(
                    "Initials: {} · {} · {}",
                    initials(TEAM[1], 2),
                    initials(TEAM[2], 2),
                    initials(ONE_WORD, 2),
                ),
            ),
        ],
    )
}

/// The overlapping stack, with the overflow count that follows from it.
fn stacked(t: &Theme) -> View {
    let (shown, remaining) = group_plan(TEAM.len(), LOAD);
    header::specimen(
        t,
        "Stack",
        [
            View::from(
                avatar_group(TEAM.map(avatar))
                    .max(LOAD)
                    .label(TEAM_NAME)
                    .size_raw(t.space(11.0)),
            ),
            header::notes(
                t,
                format!(
                    "{shown} discs are shown, the remaining {remaining} become \"+{remaining}\"."
                ),
            ),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::app::AppRuntime;
    use silka_paint::Size;
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset};

    const VIEWPORT: Size = Size::new(880.0, 720.0);

    fn ui(theme: Theme) -> AppRuntime {
        headless_app(theme, page).sized(VIEWPORT.width, VIEWPORT.height)
    }

    #[test]
    fn the_stack_plan_leaves_room_for_its_counter() {
        // Five people in room for three is "two visible plus +3", not "three
        // visible plus +2": the counter needs a slot of its own.
        assert_eq!(
            group_plan(TEAM.len(), LOAD),
            (LOAD - 1, TEAM.len() - LOAD + 1)
        );
        // Everyone fits: no counter at all.
        assert_eq!(group_plan(2, LOAD), (2, 0));
    }

    #[test]
    fn initials_have_an_answer_for_one_word_and_for_two() {
        assert_eq!(initials(TEAM[0], 2), "DP");
        assert_eq!(initials(ONE_WORD, 2), "P");
    }

    #[test]
    fn decorative_avatars_are_not_announced_and_the_group_is_named_once() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();

        let tree = ui.access_tree();
        assert!(
            tree.find_label(TEAM_NAME).is_some(),
            "the stack must have one name:\n{}",
            tree.dump()
        );
        // Rizky appears twice on the page: once as a named disc in the stack
        // and once as a decorative one. Only the stack speaks.
        let mention = tree.dump().matches(TEAM[3]).count();
        assert!(
            mention <= 1,
            "a decorative disc is announced too ({mention}×):\n{}",
            tree.dump()
        );
        assert!(ui.is_idle(), "an avatar animates nothing");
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
