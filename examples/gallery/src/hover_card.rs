//! Demo page: **hover card** (`KOMPONEN.md` Tier 4).
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | You are allowed to move into it | rest on the mention, wait for the card, then travel to it — the card stays, because it takes the pointer ([`Barrier::Panel`]) while a tooltip refuses to |
//! | It is slower than a tooltip, on purpose | a preview that flashes past while the pointer crosses a paragraph is noise, so it waits 700 ms and lingers 300 |
//! | It really is a popover | the anchor, the arrow, the auto-flip and the transition are [`mod@silka_widgets::popover`]'s, unchanged — three defaults are all that differ |
//! | Rich content, not one line | an avatar, a name, a line of prose and a button that works |
//! | AccessKit node | announced as a dialog carrying the person's name; the page behind it stays reachable |
//!
//! ```text
//! cargo run -p silka-gallery -- --page hover-card
//! ```
//!
//! # Two watched shapes, one panel
//!
//! [`crate::touch`] watches the mention **and** the card's own body, and the
//! panel is up while either is under the pointer. That is the whole difference
//! between this and [`crate::tooltip`]: travelling from the link to the card
//! crosses a gap, and a component that watched only the link would go away
//! halfway across it.

use silka_core::access::AccessRole;
use silka_core::app::BuildCtx;
use silka_core::signals::use_signal;
use silka_core::tree::{CrossAlign, MainAlign};
use silka_core::view::{column, interactive, row, View};
use silka_paint::Insets;
use silka_theme::Theme;
use silka_widgets::overlay::{Anchor, Barrier, Side};
use silka_widgets::tooltip::TooltipDelay;
use silka_widgets::{
    avatar, button_variant, hover_card, overlay_layer, text, ButtonVariant, HOVER_CARD_DELAY,
};

use crate::{anchor, header, touch};

/// The page title.
pub const TITLE: &str = "Hover card";

/// The paragraph under the title.
pub const CAPTION: &str = "A preview that appears when the pointer rests on a \
    mention — and that you are allowed to move into. That is its one important \
    difference from a tooltip: the panel accepts the pointer, so walking over \
    to it still counts as \"still on it\", while outside the panel every click \
    passes straight through to the page.";

/// The node key of the mention that opens the card.
pub const MENTION_KEY: &str = "hover-card-mention";
/// The node key of the card's own body — the second shape [`crate::touch`]
/// watches, so travelling into the card counts as staying.
pub const PANEL_KEY: &str = "hover-card-panel";

/// The mention's text, which is also its a11y name.
pub const MENTION_TEXT: &str = "@ada";

/// The person the card is about — also the card's a11y name.
pub const NAME: &str = "Ada Lovelace";
/// The line of prose under the name.
pub const BIO: &str = "Wrote the first algorithm for a machine that was \
    never built.";
/// The button on the card.
pub const FOLLOW_BUTTON: &str = "Follow";

/// The sentence the mention sits in, so the card has something to hover *over*.
pub const SENTENCE: &str = "Meeting notes rewritten by";

/// The delays the card's own body uses.
///
/// Opening is instant: the pointer arriving on the panel means it is already
/// there, and a second wait would make the card blink out halfway through the
/// journey it exists to allow. Leaving keeps the card's own grace period.
pub const PANEL_DELAY: TooltipDelay = TooltipDelay {
    open: std::time::Duration::ZERO,
    close: HOVER_CARD_DELAY.close,
    warm: std::time::Duration::ZERO,
};

/// The barrier the card uses — restated here because it is the one property a
/// screenshot cannot show.
pub const BLOCKER: Barrier = Barrier::Panel;

/// The view tree for the whole page.
pub fn page(cx: &BuildCtx) -> View {
    let t = header::start(cx);

    let mention_anchor = use_signal(Anchor::default);
    let mention_top = use_signal(|| false);
    let panel_top = use_signal(|| false);
    anchor::track_it(MENTION_KEY, mention_anchor);
    touch::track_it(MENTION_KEY, mention_top, HOVER_CARD_DELAY);
    touch::track_it(PANEL_KEY, panel_top, PANEL_DELAY);

    // Either shape under the pointer keeps the card up — the "travel to it"
    // rule, written once.
    let is_open = mention_top.get() || panel_top.get();

    let content = header::page(
        cx,
        &t,
        TITLE,
        CAPTION,
        [header::specimen(
            &t,
            "A mention inside a sentence",
            [
                View::from(
                    row([header::notes(&t, SENTENCE), mention_text(&t)])
                        .spacing(t.space(1.5))
                        .cross(CrossAlign::Center),
                ),
                header::notes(
                    &t,
                    "Rest the pointer on that mention, wait a moment, then \
                     walk over to the card: the card stays.",
                ),
            ],
        )],
    );

    overlay_layer(content)
        .overlay(
            hover_card(card(&t))
                .key("card")
                .open(is_open)
                .anchor(mention_anchor.get())
                .side(Side::Bottom)
                .width(t.space(66.0))
                .label(NAME),
        )
        .into()
}

/// The mention itself: a hoverable shape that is **not** a button, because it
/// does nothing when pressed.
fn mention_text(t: &Theme) -> View {
    interactive(
        text(MENTION_TEXT)
            .size(t.typography.callout.size)
            .color(t.color.accent)
            .single_line(),
    )
    .key(MENTION_KEY)
    .role(AccessRole::Label)
    .label(MENTION_TEXT)
    .focusable(false)
    .rounded_sm()
    .hover_bg(silka_theme::ColorToken::SurfaceHover)
    .into()
}

/// The card's body — keyed, so [`crate::touch`] can see the pointer arrive on
/// it and keep the panel up.
fn card(t: &Theme) -> View {
    interactive(
        column([
            View::from(
                row([
                    View::from(avatar(NAME).sm()),
                    View::from(
                        text(NAME)
                            .size(t.typography.headline.size)
                            .color(t.color.label)
                            .single_line(),
                    ),
                ])
                .spacing(t.space(2.5))
                .cross(CrossAlign::Center),
            ),
            header::notes(t, BIO),
            View::from(button_variant(FOLLOW_BUTTON, ButtonVariant::Secondary)),
        ])
        .spacing(t.space(2.5))
        .cross(CrossAlign::Start)
        .main(MainAlign::Start)
        .padding(Insets::all(t.space(0.5))),
    )
    .key(PANEL_KEY)
    .role(AccessRole::Group)
    .focusable(false)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::app::AppRuntime;
    use silka_core::input::{Event, PointerEvent, PointerPhase};
    use silka_paint::{Point, Rect, Size};
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset};
    use std::time::{Duration, Instant};

    const VIEWPORT: Size = Size::new(900.0, 700.0);
    const FRAME: Duration = Duration::from_millis(16);

    struct Test {
        ui: AppRuntime,
        clock: Instant,
    }

    impl Test {
        fn new(theme: Theme) -> Self {
            anchor::forget();
            touch::forget();
            let ui = headless_app(theme, page).sized(VIEWPORT.width, VIEWPORT.height);
            let mut test = Self {
                ui,
                clock: Instant::now(),
            };
            test.frame();
            test
        }

        fn frame(&mut self) {
            self.clock += FRAME;
            self.ui.animate_at(self.clock, crate::shell::forward);
            self.ui.frame();
        }

        fn frames(&mut self, n: usize) {
            for _ in 0..n {
                self.frame();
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

        fn point_at(&mut self, point: Point) {
            self.ui.dispatch(&Event::Pointer(PointerEvent::new(
                PointerPhase::Move,
                point,
                Duration::ZERO,
            )));
            self.frame();
        }
    }

    #[test]
    fn the_page_starts_without_a_card() {
        let test = Test::new(Theme::cupertino(Appearance::Dark));
        assert!(test.exists(MENTION_TEXT), "the mention is missing");
        assert!(!test.exists(BIO), "the card appeared without a pointer");
    }

    #[test]
    fn it_waits_longer_than_a_tooltip_and_then_appears() {
        let mut test = Test::new(Theme::cupertino(Appearance::Light));
        let p = test.bounds(MENTION_TEXT).center();
        test.point_at(p);

        // A tooltip would already be up by here; a preview must not be.
        test.frames(31);
        assert!(
            !test.exists(BIO),
            "the card appeared as fast as a tooltip — its 700 ms delay is gone"
        );

        test.frames(30);
        assert!(test.exists(BIO), "the card never appeared");
        assert!(
            test.exists(FOLLOW_BUTTON),
            "the button inside the card is missing"
        );
    }

    #[test]
    fn walking_onto_the_card_does_not_close_it() {
        let mut test = Test::new(Theme::cupertino(Appearance::Dark));
        test.point_at(test.bounds(MENTION_TEXT).center());
        test.frames(60);
        assert!(test.exists(BIO));

        // Straight onto the card — measured on its prose, because the card's
        // **name** belongs to the overlay entry, which spans the whole layer.
        // This is the whole component: a tooltip would be gone the moment the
        // pointer left its trigger.
        let card = test.bounds(BIO).center();
        test.point_at(card);
        test.frames(60);
        assert!(
            test.exists(BIO),
            "the card disappeared when the pointer moved onto it"
        );

        // Away from both, and it finally leaves.
        test.point_at(Point::new(VIEWPORT.width - 4.0, 4.0));
        test.frames(90);
        assert!(!test.exists(BIO), "the card stayed after the pointer left");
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
