//! Demo page: **calendar** (`KOMPONEN.md` Tier 5).
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | The i18n trap, shown rather than described | two grids of the **same month**, side by side, in `id-ID` and `en-US`: the columns start on different days, and the cells move with them. A grid that filled one way and labelled the other would look perfectly normal to whoever wrote it |
//! | A cell announces the whole date | not "10" but "10 Agustus 2026" — a number on its own tells a screen reader user nothing once they have left the heading |
//! | One Tab stop, arrows inside | Tab reaches the grid, arrows walk it, and the focus ring belongs to the container so it **glides** from day to day instead of blinking |
//! | Walking off the edge asks for the next month | hold ↓ past the end: the page is asked for September, and it says yes |
//! | Six rows, always | page through the year: the grid never changes height, so nothing under it moves |
//! | Bounds are real | the third grid refuses anything outside its range, and says so by announcing those cells as dimmed |
//!
//! ```text
//! cargo run -p silka-gallery -- --page calendar
//! ```

use silka_core::app::BuildCtx;
use silka_core::date::Date;
use silka_core::locale::Locale;
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::CrossAlign;
use silka_core::view::{column, row, View};
use silka_theme::Theme;
use silka_widgets::{calendar, text};

use crate::header;

/// The page title.
pub const TITLE: &str = "Calendar";

/// The paragraph under the title.
pub const CAPTION: &str = "A month as a grid — and the hardest page in the \
    whole catalogue where localisation is concerned. Four things about it \
    depend on the reader, and all four are invisible to whoever writes it: \
    which day the week starts on, what the days are called, what the months \
    are called, and how a date is spoken.";

/// The month both demonstration grids show.
pub const MONTH: Date = Date::new(2026, 8, 1);
/// The day that counts as "today" here, so the page looks the same every day.
pub const TODAY: Date = Date::new(2026, 8, 18);

/// The a11y name of the Indonesian grid.
pub const ID_NAME: &str = "Indonesian calendar";
/// The a11y name of the American one.
pub const US_NAME: &str = "American calendar";
/// The a11y name of the bounded grid.
pub const LIMIT_NAME: &str = "Calendar with bounds";

/// The caption over the Indonesian grid — the locale tag, deliberately *not*
/// the same string as its accessible name, so a test looking for the grid
/// cannot land on its caption instead.
pub const TAG_ID: &str = "id-ID";
/// The caption over the American grid.
pub const TAG_US: &str = "en-US";

/// The first day the bounded grid accepts.
pub const START_LIMIT: Date = Date::new(2026, 8, 10);
/// The last day it accepts.
pub const END_LIMIT: Date = Date::new(2026, 8, 21);

/// The summary line's prefix, so a test can read the choice without pixels.
pub const CHOICE_PREFIX: &str = "Selected: ";
/// The value shown before anything is chosen.
pub const NOT_CHOSEN: &str = "none yet";

/// How the chosen date reads on the summary line — the locale's own spelling,
/// which is the whole point of the page.
pub fn summarize(locale: Locale, date: Option<Date>) -> String {
    match date {
        Some(d) => format!("{CHOICE_PREFIX}{}", locale.date_long(d)),
        None => format!("{CHOICE_PREFIX}{NOT_CHOSEN}"),
    }
}

/// The view tree for the whole page.
pub fn page(cx: &BuildCtx) -> View {
    let t = header::start(cx);

    let selected = use_signal(|| Some(Date::new(2026, 8, 10)));
    let id_month = use_signal(|| MONTH);
    let us_month = use_signal(|| MONTH);
    let limit_month = use_signal(|| MONTH);

    header::page(
        cx,
        &t,
        TITLE,
        CAPTION,
        [
            header::specimen(
                &t,
                "The same month, two readers",
                [
                    View::from(
                        row([
                            grid(&t, TAG_ID, ID_NAME, Locale::ID_ID, id_month, selected),
                            grid(&t, TAG_US, US_NAME, Locale::EN_US, us_month, selected),
                        ])
                        .spacing(t.space(8.0))
                        .cross(CrossAlign::Start),
                    ),
                    header::notes(&t, summarize(Locale::ID_ID, selected.get())),
                    header::notes(
                        &t,
                        "The left grid starts on Monday, the right one on \
                         Sunday. Column headings and cell filling go through \
                         the same door, so being one column off is \
                         impossible.",
                    ),
                ],
            ),
            header::specimen(
                &t,
                "A range that really refuses",
                [
                    View::from(
                        calendar(limit_month.get())
                            .key("calendar-bounded")
                            .locale(Locale::ID_ID)
                            .today(TODAY)
                            .selected(selected.get())
                            .min(START_LIMIT)
                            .max(END_LIMIT)
                            .label(LIMIT_NAME)
                            .on_select(move |d| selected.set(Some(d)))
                            .on_month(move |m| limit_month.set(m)),
                    ),
                    header::notes(
                        &t,
                        "Only 10–21 August can be picked; the rest are \
                         announced as dimmed rather than silently swallowing \
                         the click.",
                    ),
                ],
            ),
        ],
    )
}

/// One labelled grid, with its own month signal and a shared selection.
fn grid(
    t: &Theme,
    tag: &'static str,
    name: &'static str,
    locale: Locale,
    month: Signal<Date>,
    selected: Signal<Option<Date>>,
) -> View {
    column([
        View::from(
            text(tag)
                .size(t.typography.footnote.size)
                .color(t.color.tertiary_label)
                .single_line(),
        ),
        View::from(
            calendar(month.get())
                .key(name)
                .locale(locale)
                .today(TODAY)
                .selected(selected.get())
                .label(name)
                .on_select(move |d| selected.set(Some(d)))
                .on_month(move |m| month.set(m)),
        ),
    ])
    .spacing(t.space(2.0))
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

    const VIEWPORT: Size = Size::new(1100.0, 1100.0);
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

        /// Every node carrying this name, in tree order — a date appears once
        /// per grid, so this is how the two are told apart.
        fn all(&self, label: &str) -> Vec<Rect> {
            self.ui
                .access_tree()
                .entries()
                .iter()
                .filter(|e| e.node.label.as_deref() == Some(label))
                .map(|e| e.bounds)
                .collect()
        }

        fn click(&mut self, point: Point) {
            for e in [
                PointerEvent::new(PointerPhase::Move, point, Duration::ZERO),
                PointerEvent::new(PointerPhase::Down, point, Duration::from_millis(8))
                    .button(PointerButton::Primary),
                PointerEvent::new(PointerPhase::Up, point, Duration::from_millis(60))
                    .button(PointerButton::Primary),
            ] {
                self.ui.dispatch(&Event::Pointer(e));
            }
            self.idle();
        }

        fn choice(&self) -> String {
            let tree = self.ui.access_tree();
            tree.entries()
                .iter()
                .filter_map(|e| e.node.label.clone())
                .find(|l| l.starts_with(CHOICE_PREFIX))
                .unwrap_or_else(|| panic!("the selection row is missing:\n{}", tree.dump()))
        }
    }

    #[test]
    fn the_summary_uses_the_spelling_of_its_reader() {
        let d = Some(Date::new(2026, 8, 10));
        assert_eq!(summarize(Locale::ID_ID, d), "Selected: 10 Agustus 2026");
        assert_eq!(summarize(Locale::EN_US, d), "Selected: August 10, 2026");
        assert_eq!(summarize(Locale::ID_ID, None), "Selected: none yet");
    }

    #[test]
    fn a_cell_announces_the_full_date_not_the_number() {
        let test = Test::new(Theme::cupertino(Appearance::Dark));
        // Once per grid — the Indonesian ones and the bounded one.
        assert!(
            test.all("10 Agustus 2026").len() >= 2,
            "the cell does not announce its full date:\n{}",
            test.ui.access_tree().dump()
        );
        // …and the American grid spells the same day its own way.
        assert!(test.exists("August 10, 2026"));
    }

    #[test]
    fn the_two_grids_place_the_same_day_in_different_columns() {
        let test = Test::new(Theme::cupertino(Appearance::Light));
        // 1 August 2026 is a Saturday: the sixth column of a Monday-first grid
        // and the seventh of a Sunday-first one. Comparing the *offset from
        // each grid's own left edge* is what makes this a statement about the
        // calendar rather than about the page's layout.
        let id_left = test.bounds(ID_NAME).min_x();
        let us_left = test.bounds(US_NAME).min_x();
        let id_one = test.bounds("1 Agustus 2026").min_x() - id_left;
        let us_one = test.bounds("August 1, 2026").min_x() - us_left;
        assert!(
            us_one > id_one,
            "the Sunday-first grid puts August 1 in the same column \
             as the Monday-first one ({id_one} vs {us_one}) — exactly the \
             \"off by one column\" bug its author never sees"
        );
    }

    #[test]
    fn clicking_a_cell_writes_the_page_selection() {
        let mut test = Test::new(Theme::cupertino(Appearance::Dark));
        assert!(test.choice().ends_with("10 Agustus 2026"));

        let cell = test.bounds("14 Agustus 2026").center();
        test.click(cell);
        assert!(
            test.choice().ends_with("14 Agustus 2026"),
            "the click on the cell did not reach the page"
        );
    }

    #[test]
    fn the_grid_is_one_tab_stop_not_forty_two() {
        let test = Test::new(Theme::cupertino(Appearance::Dark));
        let tree = test.ui.access_tree();
        let grid = tree.find_label(ID_NAME).expect("the grid is missing");
        assert_eq!(grid.node.role, AccessRole::Group);

        let focusable = tree.focus_order().count();
        assert!(
            focusable < 20,
            "{focusable} Tab stops on this page: the cells have become tab \
             stops too, and crossing a month takes forty-two presses"
        );
    }

    #[test]
    fn out_of_range_is_announced_as_dimmed() {
        let test = Test::new(Theme::tailwind(Appearance::Dark));
        let tree = test.ui.access_tree();
        // 5 August is outside [10, 21]; in the bounded grid it must be dimmed,
        // and in the unbounded ones it must not.
        let dimmed: Vec<bool> = tree
            .entries()
            .iter()
            .filter(|e| e.node.label.as_deref() == Some("5 Agustus 2026"))
            .map(|e| e.node.disabled)
            .collect();
        assert!(
            dimmed.iter().any(|d| *d),
            "the bounded grid does not dim dates outside its range"
        );
        assert!(
            dimmed.iter().any(|d| !*d),
            "the unbounded grid is dimmed too"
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
