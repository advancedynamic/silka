//! Demo page: **card** (`KOMPONEN.md` Tier 5).
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | A vocabulary for the surface | four variants side by side: raised off the page, drawn on it, filled, or nothing but padding — a nested card that looked like its parent was the old bug |
//! | Header, body, footer | one card assembled from the three parts, with the hairline the header owns rather than a divider written at the call site |
//! | A card is a landmark | it carries a name, so a screen reader can jump to it; the title inside is then structural instead of a second announcement |
//! | A pressable card is a button | the last one takes Space/Enter, shows a focus ring, and says `button` — a clickable card that stayed a `group` would be unreachable from the keyboard |
//! | Correct in both presets | corners, hairline, elevation and padding are all tokens; `--preset tailwind` changes the corner *shape*, not the code |
//!
//! ```text
//! cargo run -p silka-gallery -- --page card
//! ```

use silka_core::app::{component, BuildCtx};
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::CrossAlign;
use silka_core::view::{column, row, View};
use silka_theme::Theme;
use silka_widgets::{card, card_body, card_footer, card_header, card_padded, text, CardVariant};

use crate::header;

/// The page title.
pub const TITLE: &str = "Card";

/// The paragraph under the title.
pub const CAPTION: &str = "The surface a group of content sits on. Both \
    applications in this repository grew one of their own at some point — the \
    same four lines, each with its own idea of how much padding a card \
    has.";

/// The name of the card assembled from header, body and footer.
pub const INVOICE_NAME: &str = "Latest invoice";
/// The subtitle of that card.
pub const INVOICE_SUB: &str = "Last 30 days";
/// The name of the pressable card.
pub const PRESS_NAME: &str = "Open the recap";
/// What the page says before the pressable card has been used.
pub const NOT_YET: &str = "not pressed yet";

/// The view tree for the whole page.
pub fn page(cx: &BuildCtx) -> View {
    let t = header::start(cx);
    let pressed = use_signal(|| 0u32);

    header::page(
        cx,
        &t,
        TITLE,
        CAPTION,
        [variant(&t), part(&t), pressable(pressed)],
    )
}

/// The four surfaces, in a row so a nested one cannot hide.
fn variant(t: &Theme) -> View {
    let card = CardVariant::ALL.map(|v| {
        View::from(
            card_padded([View::from(
                text(v.name())
                    .size(t.typography.callout.size)
                    .color(t.color.label)
                    .single_line(),
            )])
            .key(v.name())
            .variant(v)
            .label(format!("Card {}", v.name())),
        )
    });

    header::specimen(
        t,
        "Four surfaces",
        [View::from(
            row(card)
                .spacing(t.space(4.0))
                .cross(CrossAlign::Stretch)
                .wrap(),
        )],
    )
}

/// One card out of its three parts.
fn part(t: &Theme) -> View {
    let content = card_body([
        View::from(
            text("Rp 128.400.000")
                .size(t.typography.title2.size)
                .color(t.color.label)
                .single_line(),
        ),
        View::from(
            text("42 transactions, 3 of them awaiting approval.")
                .size(t.typography.body.size)
                .color(t.color.secondary_label),
        ),
    ]);

    let footer = card_footer([View::from(
        text("Updated 5 minutes ago")
            .size(t.typography.footnote.size)
            .color(t.color.tertiary_label)
            .single_line(),
    )]);

    header::specimen(
        t,
        "Header, body, footer",
        [View::from(
            card([
                View::from(card_header(INVOICE_NAME).subtitle(INVOICE_SUB)),
                View::from(content),
                footer,
            ])
            .label(INVOICE_NAME),
        )],
    )
}

/// The card that is a button — its own component, because it is the only place
/// the counter is read (§2.5).
fn pressable(pressed: Signal<u32>) -> View {
    component("card-pressed", move |cx| {
        let t = header::start(cx);
        let n = pressed.get();
        let caption = if n == 0 {
            NOT_YET.to_string()
        } else {
            format!("pressed {n}×")
        };

        header::specimen(
            &t,
            "A pressable card",
            [View::from(
                column([
                    View::from(
                        card_padded([View::from(
                            text("This month's recap")
                                .size(t.typography.headline.size)
                                .color(t.color.label)
                                .single_line(),
                        )])
                        .variant(CardVariant::Elevated)
                        .label(PRESS_NAME)
                        .on_press(move || pressed.update(|v| *v += 1)),
                    ),
                    header::notes(&t, caption),
                ])
                .spacing(t.space(3.0))
                .cross(CrossAlign::Start),
            )],
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::access::{AccessActions, AccessRole};
    use silka_core::app::AppRuntime;
    use silka_core::input::{
        Event, KeyCode, KeyEvent, NamedKey, PointerButton, PointerEvent, PointerPhase,
    };
    use silka_paint::{Point, Rect, Size};
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset};
    use std::time::Duration;

    const VIEWPORT: Size = Size::new(960.0, 820.0);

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
    fn a_card_is_a_landmark_and_a_pressable_one_is_a_button() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();

        let tree = ui.access_tree();
        let invoice = tree
            .find_label(INVOICE_NAME)
            .unwrap_or_else(|| panic!("{}", tree.dump()));
        assert!(
            !invoice.node.actions.contains(AccessActions::CLICK),
            "an ordinary card is not a control"
        );

        let press = tree.find_label(PRESS_NAME).expect("the pressable card");
        assert_eq!(press.node.role, AccessRole::Button);
        assert!(press.node.actions.contains(AccessActions::CLICK));
        assert!(press.node.actions.contains(AccessActions::FOCUS));
    }

    #[test]
    fn pressing_a_card_runs_its_action_by_mouse_and_by_keyboard() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        ui.frame();
        assert!(ui.access_tree().dump().contains(NOT_YET));

        let p = bounds(&ui, PRESS_NAME).center();
        click(&mut ui, p);
        ui.frame();
        assert!(
            ui.access_tree().dump().contains("pressed 1×"),
            "the click did not run its action:\n{}",
            ui.access_tree().dump()
        );

        // The keyboard reaches it too — that is the whole point of it being a
        // button rather than a clickable box.
        ui.dispatch(&Event::Key(KeyEvent::pressed(
            KeyCode::Named(NamedKey::Space),
            Duration::from_millis(80),
        )));
        ui.frame();
        assert!(ui.access_tree().dump().contains("pressed 2×"));
    }

    #[test]
    fn every_variant_appears_in_both_presets() {
        for preset in [Preset::Cupertino, Preset::Tailwind] {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance);
                let mut ui = ui(t);
                ui.frame();
                assert_eq!(ui.scene().clear_color(), t.color.background);
                let tree = ui.access_tree();
                for v in CardVariant::ALL {
                    assert!(
                        tree.find_label(&format!("Card {}", v.name())).is_some(),
                        "variant {} is missing in {preset:?}/{appearance:?}",
                        v.name()
                    );
                }
            }
        }
    }
}
