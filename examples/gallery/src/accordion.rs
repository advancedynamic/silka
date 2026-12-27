//! Demo page: **accordion / collapsible** (`KOMPONEN.md` Tier 5).
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | The hard part is the height, not the chevron | open a section: the rows **below** it slide down, and the paragraph inside does not re-wrap on the way — it is laid out at its natural height and clipped to the animation's |
//! | One at a time, or many | the first group is [`AccordionMode::Single`] and the second [`AccordionMode::Multiple`]; both come from one pure function, [`silka_widgets::toggled_set`] |
//! | Nothing open is a legitimate state | click an open header to close it, even in single mode — refusing that traps the reader in a section |
//! | A closed panel is **gone** | Tab past a closed section: the button inside it is unreachable, because closed means hidden from the a11y tree and skipped by focus, not merely unpainted |
//! | A disabled section stays shut | and still announces itself as dimmed rather than silently ignoring the click |
//! | AccessKit node | each header is a button carrying `expanded`; the group carries the accordion's name |
//!
//! ```text
//! cargo run -p silka-gallery -- --page accordion
//! ```

use silka_core::app::BuildCtx;
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::CrossAlign;
use silka_core::view::{column, View};
use silka_theme::Theme;
use silka_widgets::accordion::AccordionMode;
use silka_widgets::{
    accordion, button_variant, collapsible, text, toggled_set, ButtonVariant, CardVariant,
};

use crate::header;

/// The page title.
pub const TITLE: &str = "Accordion";

/// The paragraph under the title.
pub const CAPTION: &str = "Content you can fold away. The hard part is not \
    the chevron but the height: the body is laid out at its natural height \
    (otherwise the paragraph re-wraps every frame and the text \"boils\"), \
    the box is as tall as the spring says (so the rows below move with it), \
    and the box clips (so the part with no room yet does not paint over its \
    neighbours).";

/// The a11y name of the single-open group.
pub const FAQ_NAME: &str = "Frequently asked questions";
/// The a11y name of the multi-open group.
pub const SETTINGS_NAME: &str = "Advanced settings";

/// The headers of the single-open group.
pub const FAQ: [&str; 3] = [
    "How long does delivery take?",
    "How do I return an item?",
    "Can I pay on delivery?",
];

/// The answers, in the same order as [`FAQ`].
pub const ANSWERS: [&str; 3] = [
    "Two to five working days on Java, and up to ten days elsewhere. The \
     tracking number is emailed as soon as the parcel is handed to the \
     courier.",
    "Thirty days, no questions asked. The item must still be in its original \
     packaging, and we cover the return shipping.",
    "Yes, for orders under two million rupiah and only in cities our partner \
     couriers serve.",
];

/// The headers of the multi-open group.
pub const SETTINGS: [&str; 3] = ["Network", "Storage", "Diagnostics (locked)"];

/// The button that lives inside the first answer — what proves a closed panel
/// is genuinely out of the Tab order.
pub const TRACK_BUTTON: &str = "Track a parcel";

/// The summary line's prefix, so a test can read the open set without pixels.
pub const OPEN_PREFIX: &str = "Open: ";

/// The section index that is deliberately disabled.
pub const LOCKED_INDEX: usize = 2;

/// How the open set reads on the summary line.
pub fn summarize(is_open: &[usize]) -> String {
    if is_open.is_empty() {
        return format!("{OPEN_PREFIX}none");
    }
    let number: Vec<String> = is_open.iter().map(|i| (i + 1).to_string()).collect();
    format!("{OPEN_PREFIX}{}", number.join(", "))
}

/// The view tree for the whole page.
pub fn page(cx: &BuildCtx) -> View {
    let t = header::start(cx);

    let faq = use_signal(|| vec![0usize]);
    let settings = use_signal(Vec::<usize>::new);

    header::page(
        cx,
        &t,
        TITLE,
        CAPTION,
        [
            header::specimen(
                &t,
                "One at a time",
                [faq_group(&t, faq), header::notes(&t, summarize(&faq.get()))],
            ),
            header::specimen(
                &t,
                "As many as you like",
                [
                    settings_group(&t, settings),
                    header::notes(
                        &t,
                        "The third section is disabled on purpose: it is still \
                         announced as dimmed rather than silently swallowing \
                         the click.",
                    ),
                ],
            ),
        ],
    )
}

/// The single-open group: an FAQ, which is what this mode exists for.
fn faq_group(t: &Theme, is_open: Signal<Vec<usize>>) -> View {
    let now = is_open.get();
    let part = FAQ.iter().enumerate().map(|(i, title)| {
        let content: View = if i == 0 {
            column([
                header::notes(t, ANSWERS[i]),
                View::from(button_variant(TRACK_BUTTON, ButtonVariant::Secondary)),
            ])
            .spacing(t.space(3.0))
            .cross(CrossAlign::Start)
            .into()
        } else {
            header::notes(t, ANSWERS[i])
        };
        collapsible(*title)
            .key(i as i64)
            .content(content)
            .open(now.contains(&i))
            .on_toggle(move |_| {
                is_open.update(|v| *v = toggled_set(v, i, AccordionMode::Single));
            })
    });

    accordion(part).label(FAQ_NAME).into()
}

/// The multi-open group: a settings panel, and one section that refuses.
fn settings_group(t: &Theme, is_open: Signal<Vec<usize>>) -> View {
    let now = is_open.get();
    let part = SETTINGS.iter().enumerate().map(|(i, title)| {
        collapsible(*title)
            .key(i as i64)
            .subtitle(if i == LOCKED_INDEX {
                "Requires administrator rights"
            } else {
                "Available"
            })
            .content(
                text(format!("Body of the \"{title}\" section."))
                    .size(t.typography.callout.size)
                    .color(t.color.secondary_label),
            )
            .disabled(i == LOCKED_INDEX)
            .open(now.contains(&i))
            .on_toggle(move |_| {
                is_open.update(|v| *v = toggled_set(v, i, AccordionMode::Multiple));
            })
    });

    accordion(part)
        .variant(CardVariant::Outlined)
        .label(SETTINGS_NAME)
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

    const VIEWPORT: Size = Size::new(900.0, 900.0);
    const FRAME: Duration = Duration::from_millis(16);

    struct Test {
        ui: AppRuntime,
        clock: Instant,
    }

    impl Test {
        fn new(theme: Theme) -> Self {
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

        fn idle(&mut self) {
            let mut n = 0;
            while !self.ui.is_idle() {
                self.frame();
                n += 1;
                assert!(n < 600, "the page never goes idle");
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

        fn button(&mut self, label: &str) {
            let p = self.bounds(label).center();
            for e in [
                PointerEvent::new(PointerPhase::Move, p, Duration::ZERO),
                PointerEvent::new(PointerPhase::Down, p, Duration::from_millis(8))
                    .button(PointerButton::Primary),
                PointerEvent::new(PointerPhase::Up, p, Duration::from_millis(60))
                    .button(PointerButton::Primary),
            ] {
                self.ui.dispatch(&Event::Pointer(e));
            }
            self.idle();
        }

        fn is_open(&self) -> String {
            let tree = self.ui.access_tree();
            tree.entries()
                .iter()
                .filter_map(|e| e.node.label.clone())
                .find(|l| l.starts_with(OPEN_PREFIX))
                .unwrap_or_else(|| panic!("the summary row is missing:\n{}", tree.dump()))
        }

        fn point(&self, label: &str) -> Point {
            self.bounds(label).center()
        }
    }

    #[test]
    fn the_summary_translates_indices_into_human_numbers() {
        assert_eq!(summarize(&[]), "Open: none");
        assert_eq!(summarize(&[0]), "Open: 1");
        assert_eq!(summarize(&[0, 2]), "Open: 1, 3");
    }

    #[test]
    fn only_the_open_section_has_readable_content() {
        let test = Test::new(Theme::cupertino(Appearance::Dark));
        for title in FAQ {
            assert!(test.exists(title), "{title} is missing");
        }
        assert!(test.exists(ANSWERS[0]), "the first section should be open");
        assert!(
            !test.exists(ANSWERS[1]),
            "the content of a closed section is still announced — a closed drawer must \
             really be gone, not merely left undrawn"
        );
        assert!(test.is_open().ends_with("1"));
    }

    #[test]
    fn a_button_inside_a_closed_drawer_cannot_be_reached() {
        let mut test = Test::new(Theme::cupertino(Appearance::Light));
        assert!(
            test.exists(TRACK_BUTTON),
            "the first drawer is open, so its button exists"
        );

        test.button(FAQ[0]);
        assert!(
            !test.exists(TRACK_BUTTON),
            "a button inside a closed drawer can still be reached with Tab: its focus ring \
             would disappear into the drawer"
        );
        assert!(test.is_open().ends_with("none"));
    }

    #[test]
    fn one_at_a_time_closes_the_others() {
        let mut test = Test::new(Theme::cupertino(Appearance::Dark));
        test.button(FAQ[1]);

        assert!(test.exists(ANSWERS[1]));
        assert!(
            !test.exists(ANSWERS[0]),
            "opening the second did not close the first"
        );
        assert!(test.is_open().ends_with("2"));
    }

    #[test]
    fn a_disabled_section_stays_closed_and_is_still_announced() {
        let mut test = Test::new(Theme::tailwind(Appearance::Dark));
        let locked = SETTINGS[LOCKED_INDEX];

        let e = test
            .ui
            .access_tree()
            .find_label(locked)
            .expect("the locked section is missing")
            .node
            .clone();
        assert_eq!(e.role, AccessRole::Button);
        assert!(e.disabled, "the locked section is not announced as dimmed");

        let before = test.point(SETTINGS[0]);
        test.button(locked);
        assert!(
            !test.exists("Body of the \"Diagnostics (locked)\" section."),
            "the disabled section still opens"
        );
        // …and nothing else moved either.
        assert_eq!(test.point(SETTINGS[0]), before);
    }

    #[test]
    fn opening_a_section_shifts_the_rows_below_it() {
        let mut test = Test::new(Theme::cupertino(Appearance::Light));
        let before = test.bounds(SETTINGS[1]).min_y();
        test.button(SETTINGS[0]);
        let after = test.bounds(SETTINGS[1]).min_y();
        assert!(
            after > before,
            "the row below did not shift ({before} → {after}): the content \
             covers its neighbour instead of pushing it"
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
