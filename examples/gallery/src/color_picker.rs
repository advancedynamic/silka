//! Demo page: **color picker** (`KOMPONEN.md` Tier 5).
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | A grid, not a wheel | an application built on a design system wants one of *its* colours, and a wheel offering sixteen million is a wheel that lets someone pick one which fails contrast in dark mode |
//! | The free-form case still has a door | the second grid is [`silka_widgets::spectrum`] — **generated**, because `silka-paint` has no gradient command and a few hundred quads is a bad deal at this size |
//! | Transparency is drawn, not implied | the third row is half-transparent and gets a checkerboard, so "this colour is see-through" is visible rather than inferred |
//! | One Tab stop, arrows inside | Tab reaches the grid, arrows walk it, Home/End jump, Enter and Space pick — twenty tabs to cross a palette is not keyboard support |
//! | A swatch has a name | "Accent", not `#0A84FF`, when the application has one; the hex when it does not |
//! | Hex is a pure function pair | [`silka_widgets::hex_string`] and [`silka_widgets::parse_hex`] are the two halves of the hex field an application wires up beside the grid |
//!
//! ```text
//! cargo run -p silka-gallery -- --page color-picker
//! ```

use silka_core::app::BuildCtx;
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::CrossAlign;
use silka_core::view::{column, View};
use silka_paint::Color;
use silka_theme::Theme;
use silka_widgets::{color_picker, hex_string, spectrum, text};

use crate::header;

/// The page title.
pub const TITLE: &str = "Color picker";

/// The paragraph under the title.
pub const CAPTION: &str = "A colour grid, not a colour wheel. There are two \
    reasons, and only one is about the framework: `silka-paint` has no gradient \
    command. The other matters more — an application on a design system does \
    not want an arbitrary colour, it wants one of its own.";

/// The a11y name of the design-system grid.
pub const SYSTEM_NAME: &str = "Label colour";
/// The a11y name of the generated spectrum.
pub const SPECTRUM_NAME: &str = "Spectrum";
/// The a11y name of the translucent row.
pub const TRANSLUCENT_NAME: &str = "Translucent highlight";

/// How many swatches the generated spectrum has.
pub const SPECTRUM_STEPS: usize = 24;
/// How many columns it is laid out in.
pub const SPECTRUM_COLUMNS: usize = 12;

/// The names of the design-system swatches, in grid order.
pub const COLOR_NAME: [&str; 6] = [
    "Accent",
    "Success",
    "Warning",
    "Destructive",
    "Label",
    "Secondary label",
];

/// The summary line's prefix, so a test can read the choice without pixels.
pub const CHOICE_PREFIX: &str = "Selected: ";

/// The design system's own swatches, straight out of the active theme.
///
/// This is the one thing on the page that is **not** a token by accident: it
/// is a list of tokens on purpose, which is exactly the case the component
/// exists for.
pub fn system_color(t: &Theme) -> Vec<Color> {
    vec![
        t.color.accent,
        t.color.success,
        t.color.warning,
        t.color.destructive,
        t.color.label,
        t.color.secondary_label,
    ]
}

/// The translucent row: the same accent at four opacities.
pub fn translucent_color(t: &Theme) -> Vec<Color> {
    [1.0f32, 0.6, 0.4, 0.2]
        .iter()
        .map(|a| t.color.accent.with_alpha(*a))
        .collect()
}

/// How the choice reads on the summary line.
pub fn summarize(color: Option<Color>) -> String {
    match color {
        Some(c) => format!("{CHOICE_PREFIX}{}", hex_string(c)),
        None => format!("{CHOICE_PREFIX}none yet"),
    }
}

/// The view tree for the whole page.
pub fn page(cx: &BuildCtx) -> View {
    let t = header::start(cx);
    let selected = use_signal(|| None::<Color>);

    header::page(
        cx,
        &t,
        TITLE,
        CAPTION,
        [
            header::specimen(
                &t,
                "The application palette, by name",
                [
                    View::from(
                        color_picker(selected.get())
                            .key("palette")
                            .swatches(system_color(&t))
                            .names(COLOR_NAME)
                            .columns(COLOR_NAME.len())
                            .label(SYSTEM_NAME)
                            .on_change(move |c| selected.set(Some(c))),
                    ),
                    header::notes(&t, summarize(selected.get())),
                    header::notes(
                        &t,
                        "The name belongs to the application: a screen reader \
                         hears \"Accent\", not six hexadecimal digits.",
                    ),
                ],
            ),
            header::specimen(
                &t,
                "Free case: generated, not drawn",
                [
                    View::from(
                        color_picker(selected.get())
                            .key("spectrum")
                            .swatches(spectrum(SPECTRUM_STEPS))
                            .columns(SPECTRUM_COLUMNS)
                            .label(SPECTRUM_NAME)
                            .on_change(move |c| selected.set(Some(c))),
                    ),
                    header::notes(
                        &t,
                        "With no name from the application, each swatch uses \
                         its own hex as its name.",
                    ),
                ],
            ),
            header::specimen(
                &t,
                "Alpha is drawn, not implied",
                [
                    translucent(&t, selected),
                    header::notes(
                        &t,
                        "A colour at 40% over a dark surface reads as a dark \
                         colour. The chequerboard is what makes \"this is \
                         translucent\" visible, not guessed.",
                    ),
                ],
            ),
        ],
    )
}

/// The translucent row, with its own caption.
fn translucent(t: &Theme, selected: Signal<Option<Color>>) -> View {
    let color = translucent_color(t);
    column([
        View::from(
            text("100% · 60% · 40% · 20%")
                .size(t.typography.footnote.size)
                .color(t.color.tertiary_label)
                .single_line(),
        ),
        View::from(
            color_picker(selected.get())
                .key("translucent")
                .swatches(color.clone())
                .columns(color.len())
                .label(TRANSLUCENT_NAME)
                .on_change(move |c| selected.set(Some(c))),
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
    use silka_widgets::{grid_shape, parse_hex};
    use std::time::{Duration, Instant};

    const VIEWPORT: Size = Size::new(1000.0, 900.0);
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
    fn the_summary_uses_hex_that_can_be_read_back() {
        let c = Color::hex(0x1E90FF);
        let text = summarize(Some(c));
        assert_eq!(text, "Selected: #1E90FF");
        // The two halves of a hex field really are inverses.
        assert_eq!(parse_hex(&text["Selected: ".len()..]), Some(c));
        assert_eq!(summarize(None), "Selected: none yet");
    }

    #[test]
    fn a_named_swatch_uses_its_app_name_not_its_hex() {
        let test = Test::new(Theme::cupertino(Appearance::Dark));
        for name in COLOR_NAME {
            assert!(test.exists(name), "swatch {name} has no name");
        }
        // …and a generated swatch, which the application never named, falls
        // back to its own hex.
        let hex = hex_string(spectrum(SPECTRUM_STEPS)[0]);
        assert!(
            test.exists(&hex),
            "an unnamed swatch does not use its hex: {hex}"
        );
    }

    #[test]
    fn clicking_a_swatch_writes_the_page_selection() {
        let mut test = Test::new(Theme::cupertino(Appearance::Light));
        assert!(test.choice().ends_with("none yet"));

        test.button(COLOR_NAME[1]);
        let t = Theme::cupertino(Appearance::Light);
        assert_eq!(
            test.choice(),
            format!("{CHOICE_PREFIX}{}", hex_string(system_color(&t)[1])),
            "the click on the swatch did not reach the page"
        );
    }

    #[test]
    fn the_grid_is_one_tab_stop() {
        let test = Test::new(Theme::cupertino(Appearance::Dark));
        let tree = test.ui.access_tree();
        assert_eq!(
            tree.find_label(SYSTEM_NAME)
                .expect("the grid is missing")
                .node
                .role,
            AccessRole::Group
        );
        let stop = tree.focus_order().count();
        assert!(
            stop <= 6,
            "{stop} Tab stops: the swatches have become tab stops too, and \
             crossing the palette takes twenty presses"
        );
    }

    #[test]
    fn the_grid_shape_follows_the_requested_columns() {
        // A pure function, so the layout claim is arguable without a window.
        assert_eq!(
            grid_shape(SPECTRUM_STEPS, SPECTRUM_COLUMNS),
            (SPECTRUM_COLUMNS, 2)
        );
        assert_eq!(grid_shape(COLOR_NAME.len(), COLOR_NAME.len()), (6, 1));
    }

    #[test]
    fn the_translucent_row_is_really_translucent() {
        let t = Theme::cupertino(Appearance::Dark);
        let color = translucent_color(&t);
        assert!(color[0].a >= 1.0, "the first one must be opaque");
        assert!(
            color.iter().skip(1).all(|c| c.a < 1.0),
            "nothing is translucent: the chequerboard would never \
             be drawn"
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
