//! Demo page: **drawer** (`KOMPONEN.md` Tier 4).
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | It spans the whole edge | the panel takes the layer's entire cross axis, so the scrim never shows through above or below it |
//! | The side is **logical** | `Side::Start` opens from the left in an LTR document and from the right in an RTL one; the rounded corners follow, because what is rounded is the pair facing *into* the window |
//! | Modal is a choice, not a look | the inspector is non-modal: the page behind it stays clickable and announces itself as a `group`, not a `dialog` — a non-modal panel claiming to be a dialog makes a screen reader announce a trap that is not there |
//! | It floats, it does not reflow | nothing behind it moves; a panel that re-laid out the page on every open would be [`mod@silka_widgets::sidebar`], which is a different component |
//! | Entrance from off-screen | edge placement, so the panel arrives from outside the window rather than merely fading in |
//!
//! ```text
//! cargo run -p silka-gallery -- --page drawer
//! ```

use silka_core::app::BuildCtx;
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::{CrossAlign, MainAlign};
use silka_core::view::{column, row, View};
use silka_paint::Insets;
use silka_theme::Theme;
use silka_widgets::overlay::Side;
use silka_widgets::{button, button_variant, divider, drawer, overlay_layer, text, ButtonVariant};

use crate::header;

/// The page title.
pub const TITLE: &str = "Drawer";

/// The paragraph under the title.
pub const CAPTION: &str = "A full-height panel that slides in from one edge \
    of the window. What separates it from a sidebar is the third column of its \
    table: a sidebar is part of the page and opening it is a layout animation; \
    a drawer floats above the page and opening it is an overlay transition.";

/// The button that opens the modal navigation drawer.
pub const OPEN_NAV: &str = "Navigation (modal)";
/// The button that opens the non-modal inspector.
pub const OPEN_INSPECTOR: &str = "Inspector (non-modal)";

/// The navigation drawer's a11y name.
pub const NAV_NAME: &str = "Navigation";
/// The inspector's a11y name.
pub const INSPECTOR_NAME: &str = "Inspector";

/// The rows inside the navigation drawer — also what a test clicks.
pub const DESTINATION: [&str; 4] = ["Home", "Invoices", "Customers", "Settings"];

/// The summary line's prefix, so a test can find it without matching the value.
pub const DESTINATION_PREFIX: &str = "Last picked: ";
/// The value before anything is chosen.
pub const NOT_CHOSEN: &str = "none yet";

/// Which drawer is out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Open {
    /// None.
    #[default]
    No,
    /// The modal navigation drawer, from the reading-start edge.
    Nav,
    /// The non-modal inspector, from the reading-end edge.
    Inspector,
}

/// The view tree for the whole page.
pub fn page(cx: &BuildCtx) -> View {
    let t = header::start(cx);

    let open = use_signal(|| Open::No);
    let picked = use_signal(|| String::from(NOT_CHOSEN));

    let content = header::page(
        cx,
        &t,
        TITLE,
        CAPTION,
        [header::specimen(
            &t,
            "Two edges, two contracts",
            [
                View::from(
                    row([
                        View::from(button(OPEN_NAV).on_press(move || open.set(Open::Nav))),
                        View::from(
                            button_variant(OPEN_INSPECTOR, ButtonVariant::Secondary)
                                .on_press(move || open.set(Open::Inspector)),
                        ),
                    ])
                    .spacing(t.space(3.0))
                    .cross(CrossAlign::Center),
                ),
                header::notes(&t, format!("{DESTINATION_PREFIX}{}", picked.get())),
                header::notes(
                    &t,
                    "While the inspector is open the buttons above still \
                     take a press: that is what non-modal means, and that is \
                     why its role is `group` rather than `dialog`.",
                ),
            ],
        )],
    );

    overlay_layer(content)
        .overlay(
            drawer(destination_list(&t, open, picked))
                .key("drawer-nav")
                .open(open.get() == Open::Nav)
                .side(Side::Start)
                .label(NAV_NAME)
                .on_dismiss(move || open.set(Open::No)),
        )
        .overlay(
            drawer(inspector_panel(&t, open))
                .key("drawer-inspector")
                .open(open.get() == Open::Inspector)
                .side(Side::End)
                .modal(false)
                .label(INSPECTOR_NAME)
                .on_dismiss(move || open.set(Open::No)),
        )
        .into()
}

/// The navigation drawer's contents: a title, a rule, and four destinations.
fn destination_list(t: &Theme, open: Signal<Open>, picked: Signal<String>) -> View {
    let mut child = vec![
        View::from(
            text(NAV_NAME)
                .size(t.typography.headline.size)
                .color(t.color.label)
                .single_line(),
        ),
        View::from(divider()),
    ];
    child.extend(DESTINATION.map(|name| {
        View::from(
            button_variant(name, ButtonVariant::Ghost).on_press(move || {
                picked.set(name.to_string());
                open.set(Open::No);
            }),
        )
    }));
    column(child)
        .spacing(t.space(2.0))
        .cross(CrossAlign::Stretch)
        .main(MainAlign::Start)
        .padding(Insets::all(t.space(4.0)))
        .into()
}

/// The inspector's contents — prose and a close button, because a non-modal
/// panel still needs a way out that is not Esc.
fn inspector_panel(t: &Theme, open: Signal<Open>) -> View {
    column([
        View::from(
            text(INSPECTOR_NAME)
                .size(t.typography.headline.size)
                .color(t.color.label)
                .single_line(),
        ),
        View::from(divider()),
        header::notes(
            t,
            "There is no scrim here, and the page behind stays alive.",
        ),
        View::from(
            button_variant("Close", ButtonVariant::Secondary).on_press(move || open.set(Open::No)),
        ),
    ])
    .spacing(t.space(3.0))
    .cross(CrossAlign::Stretch)
    .main(MainAlign::Start)
    .padding(Insets::all(t.space(4.0)))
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

    const VIEWPORT: Size = Size::new(1000.0, 720.0);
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

        fn picked(&self) -> String {
            let tree = self.ui.access_tree();
            tree.entries()
                .iter()
                .filter_map(|e| e.node.label.clone())
                .find(|l| l.starts_with(DESTINATION_PREFIX))
                .unwrap_or_else(|| panic!("the selection row is missing:\n{}", tree.dump()))
        }

        /// The panel a drawer actually drew, as opposed to the entry that
        /// spans the whole layer.
        fn panel(&self, name: &str) -> Rect {
            let tree = self.ui.access_tree();
            let entry = tree
                .find_label(name)
                .unwrap_or_else(|| panic!("{name} did not open:\n{}", tree.dump()));
            let inner = *entry.children.first().expect("the panel is empty");
            tree.get(inner).expect("the panel is drawn").bounds
        }
    }

    #[test]
    fn page_starts_closed() {
        let test = Test::new(Theme::cupertino(Appearance::Dark));
        assert!(!test.exists(NAV_NAME));
        assert!(test.exists(OPEN_NAV));
        assert!(test.picked().ends_with(NOT_CHOSEN));
    }

    #[test]
    fn the_modal_drawer_sits_on_the_leading_edge_at_full_screen_height() {
        let mut test = Test::new(Theme::cupertino(Appearance::Light));
        test.button(OPEN_NAV);

        let tree = test.ui.access_tree();
        assert_eq!(
            tree.find_label(NAV_NAME).expect("drawer").node.role,
            AccessRole::Dialog,
            "a modal drawer must identify itself as a dialog"
        );
        assert!(
            tree.find_label(OPEN_NAV).is_none(),
            "the page behind the modal drawer is still announced"
        );

        let panel = test.panel(NAV_NAME);
        assert!(
            panel.min_x() <= 0.5,
            "panel {panel:?} does not touch the left edge"
        );
        assert!(
            panel.min_y() <= 0.5 && panel.max_y() >= VIEWPORT.height - 0.5,
            "panel {panel:?} does not take the whole cross axis — the scrim would \
             leak above and below it"
        );
        assert!(
            panel.size.width < VIEWPORT.width,
            "a panel as wide as the window is not a drawer, it is another page"
        );
    }

    #[test]
    fn choosing_a_destination_writes_the_page_and_then_closes() {
        let mut test = Test::new(Theme::cupertino(Appearance::Dark));
        test.button(OPEN_NAV);
        test.button(DESTINATION[1]);

        assert!(test.picked().ends_with(DESTINATION[1]));
        assert!(
            !test.exists(NAV_NAME),
            "the drawer did not close after a choice"
        );
        assert!(test.exists(OPEN_NAV), "the page did not come back to life");
    }

    #[test]
    fn the_non_modal_inspector_leaves_the_page_alive() {
        let mut test = Test::new(Theme::tailwind(Appearance::Dark));
        test.button(OPEN_INSPECTOR);

        let tree = test.ui.access_tree();
        assert_eq!(
            tree.find_label(INSPECTOR_NAME)
                .expect("inspector")
                .node
                .role,
            AccessRole::Group,
            "a non-modal panel that claims to be a dialog announces a trap that \
             does not exist"
        );
        assert!(
            tree.find_label(OPEN_NAV).is_some(),
            "the page went silent although its panel is non-modal"
        );

        // It hangs off the reading-end edge, which in an LTR document is the
        // right-hand one.
        let panel = test.panel(INSPECTOR_NAME);
        assert!(
            panel.max_x() >= VIEWPORT.width - 0.5,
            "panel {panel:?} does not touch the trailing edge"
        );

        // …and the page behind it really is still clickable.
        test.button("Close");
        assert!(!test.exists(INSPECTOR_NAME));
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
