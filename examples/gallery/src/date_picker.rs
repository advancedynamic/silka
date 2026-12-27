//! Demo page: **date picker** (`KOMPONEN.md` Tier 5).
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | The field reads back what it shows | it writes `10/08/2026` in the reader's own order and parses that same order back — and **refuses** anything ambiguous rather than guessing, because `3/8` is two different real dates depending on who is looking |
//! | It announces its value, not its digits | a screen reader says "Due date, 10 Agustus 2026, button"; without the value it would say "a button called Jatuh tempo" and nothing else |
//! | It can be emptied again | Delete or Backspace on the field clears it — a date field that can be set and not unset is the most common bug of this kind |
//! | Almost nothing here is new | the grid, its arrows and its locale are [`mod@silka_widgets::calendar`]'s; the anchoring, the flip and the dismissal are [`mod@silka_widgets::overlay`]'s |
//! | Keyboard | Space, Enter or ↓ opens, Esc closes, and the grid takes over from there |
//! | Bounds | the second field refuses everything outside its range, panel included |
//!
//! ```text
//! cargo run -p silka-gallery -- --page date-picker
//! ```
//!
//! **A limitation stated rather than hidden:** the panel's anchor is published
//! by a sync seam that runs after layout, so the very first open lands one
//! frame late — the same seam `menu` and `combo_box` use.

use silka_core::app::BuildCtx;
use silka_core::date::Date;
use silka_core::locale::Locale;
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::{CrossAlign, MainAlign};
use silka_core::view::{column, row, View};
use silka_theme::Theme;
use silka_widgets::{date_picker, overlay_layer, text, DatePicker, DatePickerState};

use crate::header;

/// The page title.
pub const TITLE: &str = "Date picker";

/// The paragraph under the title.
pub const CAPTION: &str = "A date field with a calendar underneath it. The \
    grid belongs to `calendar` and the panel placement to the overlay system; \
    what this component adds is exactly three things — a field that can be \
    read back, a control that announces its value, and a way to empty it \
    again.";

/// The day that counts as "today" here, so the page looks the same every day.
pub const TODAY: Date = Date::new(2026, 8, 18);

/// The name of the ordinary field.
pub const LABEL_TEMPO: &str = "Due date";
/// The name of the bounded field.
pub const COMPACT_LABEL: &str = "Meeting date";

/// The first day the bounded field accepts.
pub const START_LIMIT: Date = Date::new(2026, 8, 17);
/// The last day it accepts.
pub const END_LIMIT: Date = Date::new(2026, 8, 28);

/// What the empty field shows.
pub const PLACEHOLDER: &str = "dd/mm/yyyy";

/// The summary line's prefix, so a test can read the value without pixels.
pub const VALUE_PREFIX: &str = "Value: ";
/// The value shown while the field is empty.
pub const EMPTY: &str = "empty";

/// How the field's value reads on the summary line.
pub fn summarize(locale: Locale, value: Option<Date>) -> String {
    match value {
        Some(d) => format!(
            "{VALUE_PREFIX}{} · {}",
            locale.numeric(d),
            locale.date_long(d)
        ),
        None => format!("{VALUE_PREFIX}{EMPTY}"),
    }
}

/// The view tree for the whole page.
pub fn page(cx: &BuildCtx) -> View {
    let t = header::start(cx);

    let tempo = use_signal(|| DatePickerState::with_value(Date::new(2026, 8, 10)));
    let tight = use_signal(DatePickerState::default);

    // Every rule — "picking closes the panel", "the panel opens on the month
    // the value is in", "closing drops the anchor" — lives in
    // `DatePickerState::apply`, so this page writes none of them.
    let p_tempo = date_picker(tempo.get())
        .key("tempo")
        .locale(Locale::ID_ID)
        .today(TODAY)
        .placeholder(PLACEHOLDER)
        .label(LABEL_TEMPO)
        .on_intent(move |i| {
            tempo.update(|s| {
                s.apply(i, TODAY);
            });
        });
    let compact_p = date_picker(tight.get())
        .key("meeting")
        .locale(Locale::ID_ID)
        .today(TODAY)
        .min(START_LIMIT)
        .max(END_LIMIT)
        .placeholder(PLACEHOLDER)
        .label(COMPACT_LABEL)
        .on_intent(move |i| {
            tight.update(|s| {
                s.apply(i, TODAY);
            });
        });

    overlay_layer(body(cx, &t, &p_tempo, &compact_p, tempo))
        // Fields first, panels after: the order written here **is** the
        // stacking order.
        .overlay(p_tempo.panel())
        .overlay(compact_p.panel())
        .into()
}

/// The page behind the panels: two labelled fields and the summary line.
fn body(
    cx: &BuildCtx,
    t: &Theme,
    tempo: &DatePicker,
    tight: &DatePicker,
    value: Signal<DatePickerState>,
) -> View {
    header::page(
        cx,
        t,
        TITLE,
        CAPTION,
        [header::specimen(
            t,
            "Two fields, one contract",
            [
                View::from(
                    row([
                        row_view(t, LABEL_TEMPO, tempo),
                        row_view(t, COMPACT_LABEL, tight),
                    ])
                    .spacing(t.space(8.0))
                    .cross(CrossAlign::Start),
                ),
                header::notes(t, summarize(Locale::ID_ID, value.get().value)),
                header::notes(
                    t,
                    "The right field only accepts 17–28 August. Press \
                         Delete in either field to empty it again.",
                ),
            ],
        )],
    )
}

/// One field with its caption above it.
fn row_view(t: &Theme, name: &str, picker: &DatePicker) -> View {
    column([
        View::from(
            text(name)
                .size(t.typography.footnote.size)
                .color(t.color.tertiary_label)
                .single_line(),
        ),
        picker.field(),
    ])
    .spacing(t.space(2.0))
    .cross(CrossAlign::Start)
    .main(MainAlign::Start)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::access::AccessRole;
    use silka_core::app::AppRuntime;
    use silka_core::input::{
        Event, KeyCode, KeyEvent, NamedKey, PointerButton, PointerEvent, PointerPhase,
    };
    use silka_paint::{Point, Rect, Size};
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset};
    use std::time::{Duration, Instant};

    const VIEWPORT: Size = Size::new(1000.0, 820.0);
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
            // The anchor seam publishes **after** a layout, so the first open
            // is placed on the frame after it.
            self.frame();
            self.frame();
        }

        fn bounds(&self, label: &str) -> Rect {
            let tree = self.ui.access_tree();
            tree.find_label(label)
                .unwrap_or_else(|| panic!("no node labelled {label:?}:\n{}", tree.dump()))
                .bounds
        }

        /// The **field** named `name`, as opposed to the caption printed above
        /// it: the two deliberately share a name, because that is the name a
        /// screen reader should announce, so they are told apart by role.
        fn column(&self, name: &str) -> silka_core::access::AccessEntry {
            let tree = self.ui.access_tree();
            tree.entries()
                .iter()
                .find(|e| {
                    e.node.role == AccessRole::Button && e.node.label.as_deref() == Some(name)
                })
                .unwrap_or_else(|| panic!("field {name:?} is missing:\n{}", tree.dump()))
                .clone()
        }

        fn exists(&self, label: &str) -> bool {
            self.ui.access_tree().find_label(label).is_some()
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

        fn button(&mut self, label: &str) {
            let p = self.bounds(label).center();
            self.click(p);
        }

        /// Click the field named `name`, not its caption.
        fn open(&mut self, name: &str) {
            let p = self.column(name).bounds.center();
            self.click(p);
        }

        fn key(&mut self, named: NamedKey) {
            self.ui.dispatch(&Event::Key(KeyEvent::pressed(
                KeyCode::Named(named),
                Duration::ZERO,
            )));
            self.idle();
        }

        fn value(&self) -> String {
            let tree = self.ui.access_tree();
            tree.entries()
                .iter()
                .filter_map(|e| e.node.label.clone())
                .find(|l| l.starts_with(VALUE_PREFIX))
                .unwrap_or_else(|| panic!("the value row is missing:\n{}", tree.dump()))
        }
    }

    #[test]
    fn the_summary_shows_the_number_and_its_spelled_out_form() {
        let d = Some(Date::new(2026, 8, 10));
        assert_eq!(
            summarize(Locale::ID_ID, d),
            "Value: 10/08/2026 · 10 Agustus 2026"
        );
        assert_eq!(summarize(Locale::ID_ID, None), "Value: empty");
    }

    #[test]
    fn the_field_announces_its_date_as_a_value_not_as_a_name() {
        let test = Test::new(Theme::cupertino(Appearance::Dark));
        let column = test.column(LABEL_TEMPO);
        assert_eq!(
            column.node.value.as_deref(),
            Some("10 Agustus 2026"),
            "the field does not speak its content: a screen reader only hears \
             its name and cannot tell what is inside it"
        );
        // Empty is empty: no invented value.
        assert!(test.column(COMPACT_LABEL).node.value.is_none());
    }

    #[test]
    fn clicking_the_field_opens_the_calendar_on_the_month_of_its_value() {
        let mut test = Test::new(Theme::cupertino(Appearance::Light));
        assert!(
            !test.exists("10 Agustus 2026"),
            "the panel is open without being asked"
        );

        test.open(LABEL_TEMPO);
        assert!(
            test.exists("10 Agustus 2026"),
            "the panel did not open on the month of its value:\n{}",
            test.ui.access_tree().dump()
        );

        // Picking a day closes it — that is what makes it a *picker*.
        test.button("14 Agustus 2026");
        assert!(test.value().starts_with("Value: 14/08/2026"));
        assert!(
            !test.exists("14 Agustus 2026"),
            "the panel did not close after a choice"
        );
    }

    #[test]
    fn delete_clears_the_field_again() {
        let mut test = Test::new(Theme::cupertino(Appearance::Dark));
        assert!(test.value().starts_with("Value: 10/08/2026"));

        // Focus the field with the keyboard, then empty it — the bug this
        // exists to prevent is a field that can be set and never unset.
        test.key(NamedKey::Tab);
        test.key(NamedKey::Delete);
        assert_eq!(test.value(), format!("{VALUE_PREFIX}{EMPTY}"));
    }

    #[test]
    fn the_bounded_panel_rejects_dates_outside_its_range() {
        let mut test = Test::new(Theme::tailwind(Appearance::Dark));
        test.open(COMPACT_LABEL);

        let tree = test.ui.access_tree();
        let outer = tree
            .find_label("5 Agustus 2026")
            .expect("the out-of-range cell is missing");
        assert!(outer.node.disabled, "the out-of-range date is not dimmed");
        let inner = tree
            .find_label("20 Agustus 2026")
            .expect("the in-range cell is missing");
        assert!(!inner.node.disabled);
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
