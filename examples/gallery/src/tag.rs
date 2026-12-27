//! Demo page: **tag** (`KOMPONEN.md` Tier 5).
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | A tag **does** something, a badge **says** something | the chips here are buttons carrying a toggled state; the pills on the badge page are labels |
//! | Interactive states on a spring | hover and press: background, border and focus ring all move, none of them cut |
//! | Keyboard | Tab to a chip, Space toggles it; Tab again reaches its **cross**, which is its own control; Delete on the chip removes it |
//! | The cross has its own name | a screen reader says "Delete Urgent", not "×" |
//! | Hit target ≥ 44pt | the chip's box clears the floor while the drawn pill stays small inside it |
//! | Correct in both presets | the tone comes from [`silka_widgets::BadgeTone`], the radius from [`silka_theme::RadiusToken::Full`] |
//!
//! ```text
//! cargo run -p silka-gallery -- --page tag
//! ```

use silka_core::app::{component, BuildCtx};
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::{CrossAlign, MainAlign};
use silka_core::view::{row, View};
use silka_theme::Theme;
use silka_widgets::{button_variant, tag, BadgeTone, ButtonVariant};

use crate::header;

/// The page title.
pub const TITLE: &str = "Tag";

/// The paragraph under the title.
pub const CAPTION: &str = "A pill you can press: a filter that lights up, and \
    a label you can take off. Its shape is nearly identical to a badge, and \
    that is the trap — what separates them is not decoration but the contract: \
    role, tab stop, touch target, and spring.";

/// The filter chips, in order.
pub const FILTER: [&str; 4] = ["All", "Unpaid", "Due date", "Paid"];
/// The removable labels the page starts with.
pub const LABEL: [&str; 3] = ["Urgent", "Long-standing client", "Birthday"];
/// The chip that is deliberately unusable.
pub const LOCKED: &str = "Archive (locked)";
/// The prefix of a cross's accessible name.
pub const DELETE: &str = "Delete";

/// The name a cross announces itself with.
///
/// Pure, and the one string this page owns: a cross that announced "×" would
/// be three identical buttons to a screen reader.
pub fn delete_name(label: &str) -> String {
    format!("{DELETE} {label}")
}

/// The view tree for the whole page.
pub fn page(cx: &BuildCtx) -> View {
    let t = header::start(cx);
    let selected = use_signal(|| 0usize);
    let label = use_signal(|| LABEL.map(String::from).to_vec());

    header::page(
        cx,
        &t,
        TITLE,
        CAPTION,
        [filter(selected), removable(label), off(&t)],
    )
}

/// The filter row: exactly one chip on at a time.
fn filter(selected: Signal<usize>) -> View {
    component("tag-filter", move |cx| {
        let t = header::start(cx);
        let active = selected.get();
        let chip = FILTER.iter().enumerate().map(|(i, name)| {
            View::from(
                tag(*name)
                    .key(*name)
                    .tone(BadgeTone::Accent)
                    .selected(i == active)
                    .on_select(move |_| selected.set(i)),
            )
        });

        header::specimen(
            &t,
            "Filters",
            [
                View::from(
                    row(chip.collect::<Vec<_>>())
                        .spacing(t.space(2.0))
                        .cross(CrossAlign::Center)
                        .wrap(),
                ),
                header::notes(&t, format!("Active: {}", FILTER[active])),
            ],
        )
    })
}

/// The removable labels, plus the button that brings them back.
fn removable(label: Signal<Vec<String>>) -> View {
    component("label-tag", move |cx| {
        let t = header::start(cx);
        let now = label.get();

        let chip: Vec<View> = now
            .iter()
            .map(|name| {
                let for_delete = name.clone();
                View::from(
                    tag(name.clone())
                        .key(name.clone())
                        .tone(BadgeTone::Warning)
                        .remove_label(delete_name(name))
                        .on_remove(move || {
                            label.update(|l| l.retain(|x| *x != for_delete));
                        }),
                )
            })
            .collect();

        let content: Vec<View> = if chip.is_empty() {
            vec![header::notes(&t, "Every label has been taken off.")]
        } else {
            vec![View::from(
                row(chip)
                    .spacing(t.space(2.0))
                    .cross(CrossAlign::Center)
                    .wrap(),
            )]
        };

        let mut child = content;
        child.push(View::from(
            button_variant("Bring them all back", ButtonVariant::Secondary)
                .on_press(move || label.set(LABEL.map(String::from).to_vec())),
        ));

        header::specimen(&t, "Removable", child)
    })
}

/// The chip that cannot be used — still announced, dimmed rather than hidden.
fn off(t: &Theme) -> View {
    header::specimen(
        t,
        "Unavailable",
        [View::from(
            row([View::from(
                tag(LOCKED).disabled(true).selected(true).on_select(|_| {}),
            )])
            .main(MainAlign::Start)
            .cross(CrossAlign::Center),
        )],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::access::{AccessActions, AccessRole, AccessToggled};
    use silka_core::app::AppRuntime;
    use silka_core::input::{Event, PointerButton, PointerEvent, PointerPhase};
    use silka_paint::{Point, Rect, Size};
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset};
    use std::time::Duration;

    const VIEWPORT: Size = Size::new(880.0, 720.0);

    fn ui(theme: Theme) -> AppRuntime {
        headless_app(theme, page).sized(VIEWPORT.width, VIEWPORT.height)
    }

    fn bounds(ui: &AppRuntime, label: &str) -> Rect {
        let tree = ui.access_tree();
        tree.find_label(label)
            .unwrap_or_else(|| panic!("no node labelled {label:?}:\n{}", tree.dump()))
            .bounds
    }

    fn click(ui: &mut AppRuntime, point: Point) {
        for e in [
            PointerEvent::new(PointerPhase::Move, point, Duration::ZERO),
            PointerEvent::new(PointerPhase::Down, point, Duration::from_millis(8))
                .button(PointerButton::Primary),
            PointerEvent::new(PointerPhase::Up, point, Duration::from_millis(60))
                .button(PointerButton::Primary),
        ] {
            ui.dispatch(&Event::Pointer(e));
        }
    }

    #[test]
    fn the_cross_name_says_what_is_deleted() {
        assert_eq!(delete_name("Urgent"), "Delete Urgent");
    }

    #[test]
    fn a_chip_is_a_toggle_button_with_a_large_enough_touch_target() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();

        let tree = ui.access_tree();
        let e = tree
            .find_label(FILTER[0])
            .unwrap_or_else(|| panic!("{}", tree.dump()));
        assert_eq!(e.node.role, AccessRole::Button);
        assert_eq!(
            e.node.toggled,
            Some(AccessToggled::On),
            "the active one is on"
        );
        assert!(e.node.actions.contains(AccessActions::FOCUS));
        assert!(
            e.bounds.size.height >= silka_widgets::MIN_HIT_TARGET,
            "the touch target of the chip is only {:?}",
            e.bounds.size
        );

        // The disabled one is still announced — dimmed, not hidden (§3.8).
        let locked = tree.find_label(LOCKED).expect("is still announced");
        assert!(locked.node.disabled);
        assert!(!locked.node.actions.contains(AccessActions::CLICK));
    }

    #[test]
    fn choosing_another_chip_moves_the_on_state() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        ui.frame();

        let p = bounds(&ui, FILTER[2]).center();
        click(&mut ui, p);
        ui.frame();

        let tree = ui.access_tree();
        assert_eq!(
            tree.find_label(FILTER[2]).unwrap().node.toggled,
            Some(AccessToggled::On)
        );
        assert_eq!(
            tree.find_label(FILTER[0]).unwrap().node.toggled,
            Some(AccessToggled::Off),
            "the filter is a single choice"
        );
    }

    #[test]
    fn the_cross_really_removes_its_tag() {
        let mut ui = ui(Theme::tailwind(Appearance::Dark));
        ui.frame();

        let p = bounds(&ui, &delete_name(LABEL[1])).center();
        click(&mut ui, p);
        ui.frame();

        let tree = ui.access_tree();
        assert!(
            tree.find_label(LABEL[1]).is_none(),
            "the tag was not removed:\n{}",
            tree.dump()
        );
        assert!(
            tree.find_label(LABEL[0]).is_some(),
            "its neighbour disappeared too"
        );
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
