//! Demo page: **button** (`KOMPONEN.md` Tier 2).
//!
//! What this page shows off is the component's Definition of Done, item by
//! item, in a form you can **see and try by hand** — not one claimed in a
//! comment:
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | Five variants, correct in both presets | `--preset cupertino` vs `--preset tailwind` |
//! | Dark mode | `--appearance dark` / `light`, or follow the OS |
//! | A spring transition per state | Sweep the cursor in and out quickly: the color **reverses direction carrying its velocity**, it does not jump |
//! | Scale-on-press | Press and hold: the button shrinks, and springs back on release |
//! | Keyboard + focus ring | Tab around, Space/Enter presses; the focus ring **grows** |
//! | Hit target ≥ 44pt | Even the shortest button is still 44pt tall |
//! | Loading | The "Save changes" button pulses without changing width |
//! | AccessKit nodes | VoiceOver announces each button's name + role |
//! | Reduced motion | Turn on "Reduce motion" in the OS: the pulse stops, the shrink goes away, colors still cross over |
//!
//! What is **absent** from this file is the whole point: no hand-assembled
//! `Scene`, no layout arithmetic, and not a single color number — everything is
//! a token (§2.6, §2.7).

use silka_core::app::{component, BuildCtx, ScaleFactor};
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::{CrossAlign, MainAlign};
use silka_core::view::{column, row, View};
use silka_paint::Insets;
use silka_theme::Theme;
use silka_widgets::{active_fonts, button, button_variant, text, ButtonVariant};

/// The page title.
pub const TITLE: &str = "Button";
/// The name of the button that toggles the "loading" state.
pub const BUSY_BUTTON: &str = "Start loading";
/// The name of the button that is loading.
pub const SAVE_BUTTON: &str = "Save changes";
/// The name of the deliberately disabled button.
pub const DISABLED_BUTTON: &str = "Unavailable";

/// One label per variant, in the same order as [`ButtonVariant::ALL`].
pub const VARIANT: [&str; 5] = ["Save", "Cancel", "Edit", "Delete permanently", "Learn more"];

/// The view tree for the whole page — this is what gets handed to
/// `run_app_with`.
pub fn page(cx: &BuildCtx) -> View {
    let t: Theme = cx.expect_env::<Signal<Theme>>().get();
    // Text is rasterized at the real screen resolution (§3.3).
    let dpi: ScaleFactor = cx.expect_env::<Signal<ScaleFactor>>().get();
    active_fonts().set_scale_factor(dpi.get());

    let last = use_signal(String::new);
    let busy = use_signal(|| false);

    column([
        crate::header::opener(
            cx,
            &t,
            TITLE,
            "Five variants on semantic tokens. Hover, press, and Tab: every state \
                 change runs through a retargetable spring rather than a \
                 jump.",
        ),
        variant(&t, last),
        state(&t, busy),
        status(last),
    ])
    .spacing(t.space(4.0))
    .main(MainAlign::Start)
    .cross(CrossAlign::Start)
    .padding(Insets::all(t.space(5.0)))
    .into()
}

/// The row of five variants.
///
/// The buttons live in the root scope and read **no** signal at all — their
/// `on_press` closures only write. That is why the button nodes survive
/// unchanged across clicks: whatever the user's finger is pressing is never
/// rebuilt mid-interaction (§2.5).
fn variant(t: &Theme, last: Signal<String>) -> View {
    let button: Vec<View> = ButtonVariant::ALL
        .into_iter()
        .zip(VARIANT)
        .map(|(v, label)| {
            let name = label.to_string();
            button_variant(label, v)
                .key(v.name())
                .on_press(move || last.set(name.clone()))
                .into()
        })
        .collect();

    row(button)
        .spacing(t.space(3.0))
        .cross(CrossAlign::Center)
        .wrap()
        .into()
}

/// The state row: disabled, loading, and the toggle for it.
fn state(t: &Theme, busy: Signal<bool>) -> View {
    let theme = *t;
    component("state", move |cx| {
        // The theme is read here too so a change in OS dark mode rebuilds
        // this row as well, not just the page.
        let t: Theme = cx.env::<Signal<Theme>>().map(|s| s.get()).unwrap_or(theme);
        let loading = busy.get();
        row([
            View::from(button(DISABLED_BUTTON).disabled(true)),
            View::from(button(SAVE_BUTTON).loading(loading).on_press(move || {
                // A loading button refuses activation; this only
                // applies while it is not yet busy.
                busy.set(true)
            })),
            View::from(
                button_variant(
                    if loading { "Done" } else { BUSY_BUTTON },
                    ButtonVariant::Secondary,
                )
                .on_press(move || busy.update(|s| *s = !*s)),
            ),
        ])
        .spacing(t.space(3.0))
        .cross(CrossAlign::Center)
        .wrap()
        .into()
    })
}

/// The status row as **its own component**.
///
/// This is the only place `last` is read, and therefore the only scope
/// marked dirty when a button is pressed (§2.5).
fn status(last: Signal<String>) -> View {
    component("status", move |cx| {
        let t: Theme = cx.expect_env::<Signal<Theme>>().get();
        let content = last.get();
        let body_text = if content.is_empty() {
            "No button pressed yet.".to_string()
        } else {
            format!("Last pressed: {content}")
        };
        text(body_text)
            .size(t.typography.body_size)
            .color(t.color.secondary_label)
            .single_line()
            .into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::app::AppRuntime;
    use silka_core::input::{
        Event, KeyCode, KeyEvent, NamedKey, PointerButton, PointerEvent, PointerPhase,
    };
    use silka_core::scheduler::Dirty;
    use silka_paint::{Command, Point, Rect, Size};
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset};
    use silka_widgets::MIN_HIT_TARGET;
    use std::time::{Duration, Instant};

    const VIEWPORT: Size = Size::new(900.0, 640.0);

    /// A headless app assembled **exactly the way `run_app_with` does it**.
    fn ui(theme: Theme) -> AppRuntime {
        headless_app(theme, page).sized(VIEWPORT.width, VIEWPORT.height)
    }

    /// One complete frame, animation tick included — the same order as the
    /// shell (`silka_platform::run_app_with`).
    fn frame(ui: &mut AppRuntime, time: Instant) -> Dirty {
        let dirty = ui.animate_at(time, silka_widgets::advance);
        ui.frame();
        dirty
    }

    fn bounds(ui: &AppRuntime, label: &str) -> Rect {
        let tree = ui.access_tree();
        tree.find_label(label)
            .unwrap_or_else(|| panic!("no node labelled {label:?}:\n{}", tree.dump()))
            .bounds
    }

    fn label_status(ui: &AppRuntime) -> String {
        let tree = ui.access_tree();
        tree.entries()
            .iter()
            .filter_map(|e| e.node.label.clone())
            .find(|l| l.starts_with("Last pressed") || l.starts_with("No button pressed"))
            .unwrap_or_else(|| panic!("there is no status row:\n{}", tree.dump()))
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
    fn all_five_variants_are_shown_and_all_meet_the_hig() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();

        let tree = ui.access_tree();
        for (v, label) in ButtonVariant::ALL.into_iter().zip(VARIANT) {
            let e = tree
                .find_label(label)
                .unwrap_or_else(|| panic!("{label} is missing:\n{}", tree.dump()));
            assert_eq!(e.node.role, v.role());
            assert!(e
                .node
                .actions
                .contains(silka_core::access::AccessActions::CLICK));
            assert!(
                e.bounds.size.height >= MIN_HIT_TARGET && e.bounds.size.width >= MIN_HIT_TARGET,
                "the {label} hit target is only {:?}",
                e.bounds.size
            );
        }
        assert!(ui.is_idle(), "an idle page leaves no work behind");
    }

    #[test]
    fn clicking_a_button_updates_the_status_through_a_signal() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        ui.frame();
        assert!(label_status(&ui).starts_with("No button pressed"));

        let p = bounds(&ui, VARIANT[0]).center();
        click(&mut ui, p);
        let report = ui.frame();
        assert_eq!(label_status(&ui), format!("Last pressed: {}", VARIANT[0]));
        assert!(
            report.rebuilt <= 1,
            "only the status component reads its signal"
        );

        // The disabled button changes nothing.
        let off = bounds(&ui, DISABLED_BUTTON).center();
        click(&mut ui, off);
        ui.frame();
        assert_eq!(label_status(&ui), format!("Last pressed: {}", VARIANT[0]));
    }

    #[test]
    fn the_keyboard_alone_is_enough_to_use_this_page() {
        let mut ui = ui(Theme::tailwind(Appearance::Light));
        ui.frame();

        ui.dispatch(&Event::Key(KeyEvent::pressed(
            KeyCode::Named(NamedKey::Tab),
            Duration::ZERO,
        )));
        ui.dispatch(&Event::Key(KeyEvent::pressed(
            KeyCode::Named(NamedKey::Space),
            Duration::from_millis(20),
        )));
        ui.frame();
        assert_eq!(label_status(&ui), format!("Last pressed: {}", VARIANT[0]));
    }

    #[test]
    fn the_loading_toggle_starts_the_pulse_and_rejects_clicks() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        let mut time = Instant::now();
        frame(&mut ui, time);

        let toggle = bounds(&ui, BUSY_BUTTON).center();
        click(&mut ui, toggle);
        time += Duration::from_millis(16);
        frame(&mut ui, time);

        // The loading button is announced as dimmed…
        let tree = ui.access_tree();
        let e = tree.find_label(SAVE_BUTTON).unwrap();
        assert!(e.node.disabled);

        // …and its indicator keeps frames coming (§3.5).
        for _ in 0..5 {
            time += Duration::from_millis(16);
            assert!(
                frame(&mut ui, time).contains(Dirty::ANIMATION),
                "the indicator pulse must request the next frame"
            );
        }

        // Turning it off returns the app to rest.
        let done = bounds(&ui, "Done").center();
        click(&mut ui, done);
        time += Duration::from_millis(16);
        frame(&mut ui, time);
        for _ in 0..200 {
            time += Duration::from_millis(16);
            if !frame(&mut ui, time).contains(Dirty::ANIMATION) {
                return;
            }
        }
        panic!("the page never goes idle again — the GPU will never sleep");
    }

    #[test]
    fn hover_changes_color_on_a_spring_in_both_presets() {
        for preset in Preset::ALL {
            let t = Theme::new(preset, Appearance::Dark);
            if t.color.accent_hover == t.color.accent {
                // A preset that does not distinguish the two can prove
                // nothing here — and that is the tokens' business, not the
                // button's.
                continue;
            }
            let mut ui = ui(t);
            let mut time = Instant::now();
            frame(&mut ui, time);

            // Counted per **color**, not per button: this page has more than
            // one primary button, and what is being proven is where the color
            // moves to, not how many buttons there are.
            let count = |ui: &AppRuntime, color| {
                ui.scene()
                    .commands()
                    .iter()
                    .filter(|c| matches!(c, Command::Quad(q) if q.background == color))
                    .count()
            };
            assert_eq!(
                count(&ui, t.color.accent_hover),
                0,
                "nothing is hovered yet"
            );

            let p = bounds(&ui, VARIANT[0]).center();
            ui.dispatch(&Event::Pointer(PointerEvent::new(
                PointerPhase::Move,
                p,
                Duration::ZERO,
            )));
            time += Duration::from_millis(16);
            frame(&mut ui, time);
            assert_eq!(
                count(&ui, t.color.accent_hover),
                0,
                "hover must not jump to its target color ({preset:?})"
            );

            // A few frames later it arrives, and stops asking for frames.
            for _ in 0..400 {
                time += Duration::from_millis(8);
                if !frame(&mut ui, time).contains(Dirty::ANIMATION) {
                    break;
                }
            }
            assert_eq!(
                count(&ui, t.color.accent_hover),
                1,
                "the spring must reach the hover token ({preset:?})"
            );
            assert!(ui.is_idle());
        }
    }

    #[test]
    fn the_page_text_color_is_always_a_token() {
        for preset in Preset::ALL {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance);
                let mut ui = ui(t);
                ui.frame();
                assert_eq!(ui.scene().clear_color(), t.color.background);

                for c in ui.scene().commands() {
                    let Command::GlyphRun(r) = c else { continue };
                    assert!(
                        r.color == t.color.label
                            || r.color == t.color.secondary_label
                            || r.color == t.color.on_accent
                            || r.color == t.color.on_destructive
                            || r.color == t.color.accent
                            || r.color == t.color.disabled_label,
                        "text color is not from a token: {:?} ({preset:?} {appearance:?})",
                        r.color
                    );
                }
            }
        }
    }
}
