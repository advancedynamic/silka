//! Demo page: **switch / toggle** (`KOMPONEN.md` Tier 2).
//!
//! What this page shows off is the component's Definition of Done, item by
//! item, in a form you can **see and try by hand** — not one claimed in a
//! comment:
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | Correct in both presets | `--preset cupertino` (52×32 track, squircle corners) vs `--preset tailwind` (44×24, arc) |
//! | Dark mode | `--appearance dark` / `light`, or follow the OS |
//! | **Spring drag** (this component's special note) | Press the thumb and **drag**: it tracks your finger 1:1, and the track color flips exactly as it crosses the midpoint |
//! | Velocity handoff → spring | Fling the thumb from a third of the way across: the fling direction beats the position, and the spring continues your finger's velocity — it does not restart from zero |
//! | Retargetable spring | Click twice quickly: the thumb reverses from where it currently is, it does not jump |
//! | Hover / press | The thumb stretches slightly while held (the iOS feel) and the track color shifts via the hover/pressed tokens |
//! | Keyboard + focus ring | Tab around; **Space** flips it, left/right arrows (and Home/End) set an explicit value; the focus ring **grows** |
//! | Hit target ≥ 44pt | The track is 32pt/24pt tall, but the whole row — label included — is clickable |
//! | AccessKit nodes | VoiceOver announces "switch, on/off" from the same node that is drawn |
//! | Reduced motion | Turn on "Reduce motion" in the OS: the bounce goes away, the thumb still **slides** (motion that explains must not be removed) |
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
use silka_widgets::{active_fonts, switch, switch_only, text};

/// The page title.
pub const TITLE: &str = "Switch";
/// The parent switch's name: turning it on turns everything below it off.
pub const AIRPLANE_MODE: &str = "Aeroplane mode";
/// The name of each radio switch.
pub const RADIO: [&str; 3] = ["Wi-Fi", "Bluetooth", "Mobile data"];
/// The name of the switch deliberately disabled in the off state.
pub const OFF: &str = "Not available on this plan";
/// The name of the switch deliberately disabled in the on state.
pub const LOCKED: &str = "Always on";
/// The name of the switch with no visible label (its a11y name still
/// exists).
pub const NO_LABEL: &str = "Sync the first row";

/// How many radios are on — used by the summary row **and** by the tests.
pub fn lit(radio: &[bool]) -> usize {
    radio.iter().filter(|v| **v).count()
}

/// The view tree for the whole page — this is what gets handed to
/// `run_app_with`.
///
/// The title and the description are read in the root scope; **the switch
/// values are not**, so a single tap rebuilds one component rather than the
/// page (§2.5).
pub fn page(cx: &BuildCtx) -> View {
    let t: Theme = cx.expect_env::<Signal<Theme>>().get();
    // Text is rasterized at the real screen resolution (§3.3).
    let dpi: ScaleFactor = cx.expect_env::<Signal<ScaleFactor>>().get();
    active_fonts().set_scale_factor(dpi.get());

    let radio = use_signal(|| [true, false, true]);

    column([
        crate::header::opener(
            cx,
            &t,
            TITLE,
            "Do not just click it — press the thumb and drag. It follows the \
                 finger 1:1, the colour flips exactly as it passes the middle, \
                 and on release the finger's velocity is handed to the spring \
                 rather than thrown away.",
        ),
        group(radio),
        off(&t),
    ])
    .spacing(t.space(4.0))
    .main(MainAlign::Start)
    .cross(CrossAlign::Start)
    .padding(Insets::all(t.space(5.0)))
    .into()
}

/// The "airplane mode" + three radios group, as **its own component**.
///
/// This is the only place the values are read, and therefore the only scope
/// marked dirty when a switch is flipped.
fn group(radio: Signal<[bool; RADIO.len()]>) -> View {
    component("toggle", move |cx| {
        let t: Theme = cx.expect_env::<Signal<Theme>>().get();
        let value = radio.get();
        // Airplane mode is **derived** from the data, like a parent checkbox:
        // on means every radio is off.
        let airplane = lit(&value) == 0;

        let mut child: Vec<View> = Vec::with_capacity(RADIO.len() + 2);
        child.push(
            switch(AIRPLANE_MODE)
                .key("airplane")
                .on(airplane)
                // Turned on = every radio off; turned off = they all come
                // back.
                .on_change(move |lit_up| radio.set([!lit_up; RADIO.len()]))
                .into(),
        );
        for (i, label) in RADIO.into_iter().enumerate() {
            child.push(
                switch(label)
                    .key(label)
                    .on(value[i])
                    .on_change(move |v| {
                        radio.update(|all| all[i] = v);
                    })
                    .into(),
            );
        }
        child.push(
            text(summary(&value))
                .size(t.typography.body_size)
                .color(t.color.secondary_label)
                .single_line()
                .into(),
        );

        // No gap: each row is already as tall as its hit target.
        column(child).cross(CrossAlign::Start).into()
    })
}

/// The summary sentence that changes along with it — proof that the values
/// really are owned by the application, not squirreled away inside the
/// control.
pub fn summary(radio: &[bool]) -> String {
    match lit(radio) {
        0 => "All radios are off.".to_string(),
        n => format!("{n} of {} radios are on.", radio.len()),
    }
}

/// The row of unusable switches, plus one with no visible label.
///
/// All three remain in the accessibility tree: a disabled control is
/// **announced** as dimmed, not hidden (§3.8).
fn off(t: &Theme) -> View {
    row([
        View::from(switch(OFF).disabled(true)),
        View::from(switch(LOCKED).on(true).disabled(true)),
        View::from(switch_only().label(NO_LABEL).on(true)),
    ])
    .spacing(t.space(6.0))
    .cross(CrossAlign::Center)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::access::{AccessActions, AccessRole, AccessToggled};
    use silka_core::app::AppRuntime;
    use silka_core::input::{
        Event, KeyCode, KeyEvent, NamedKey, PointerButton, PointerEvent, PointerPhase,
    };
    use silka_paint::{Command, Point, Rect, Size};
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset};
    use std::time::{Duration, Instant};

    const VIEWPORT: Size = Size::new(720.0, 640.0);
    const FRAME: Duration = Duration::from_micros(8_333);

    fn ui(theme: Theme) -> AppRuntime {
        headless_app(theme, page).sized(VIEWPORT.width, VIEWPORT.height)
    }

    /// A node's rectangle **according to the accessibility tree** — the tests
    /// touch exactly where a screen reader announces.
    fn bounds(ui: &AppRuntime, label: &str) -> Rect {
        let tree = ui.access_tree();
        tree.find_label(label)
            .unwrap_or_else(|| panic!("no node labelled {label:?}:\n{}", tree.dump()))
            .bounds
    }

    fn state(ui: &AppRuntime, label: &str) -> AccessToggled {
        let tree = ui.access_tree();
        tree.find_label(label)
            .unwrap_or_else(|| panic!("{}", tree.dump()))
            .node
            .toggled
            .unwrap_or_else(|| panic!("{label} does not state its state"))
    }

    /// Pump frames until every spring stops (at most 2 simulated seconds).
    fn until_idle(ui: &mut AppRuntime) {
        let mut clock = Instant::now();
        for _ in 0..600 {
            ui.frame();
            clock += FRAME;
            if ui.animate_at(clock, silka_widgets::advance).is_empty() && ui.is_idle() {
                return;
            }
        }
        panic!("the page never stops moving");
    }

    /// One full tap at point `p`.
    fn tap(ui: &mut AppRuntime, p: Point) {
        for e in [
            PointerEvent::new(PointerPhase::Move, p, Duration::ZERO),
            PointerEvent::new(PointerPhase::Down, p, Duration::from_millis(8))
                .button(PointerButton::Primary),
            PointerEvent::new(PointerPhase::Up, p, Duration::from_millis(60))
                .button(PointerButton::Primary),
        ] {
            ui.dispatch(&Event::Pointer(e));
        }
    }

    #[test]
    fn summary_follows_the_data() {
        assert_eq!(lit(&[true, false, true]), 2);
        assert_eq!(summary(&[false, false, false]), "All radios are off.");
        assert_eq!(summary(&[true, false, true]), "2 of 3 radios are on.");
    }

    #[test]
    fn the_page_shows_every_switch_with_the_right_role() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();

        let tree = ui.access_tree();
        let mut name: Vec<&str> = vec![AIRPLANE_MODE, OFF, LOCKED, NO_LABEL];
        name.extend(RADIO);
        for label in name {
            let e = tree
                .find_label(label)
                .unwrap_or_else(|| panic!("{label} is missing:\n{}", tree.dump()));
            assert_eq!(e.node.role, AccessRole::Switch, "{label}");
            assert!(e.node.toggled.is_some(), "{label} must state its state");
            assert!(
                e.bounds.size.height >= silka_widgets::MIN_HIT_TARGET,
                "the {label} hit target is only {:?}",
                e.bounds.size
            );
        }

        // Disabled ones are still announced, but promise no actions at all.
        let dimmed = tree.find_label(OFF).unwrap();
        assert!(dimmed.node.disabled);
        assert!(dimmed.node.actions.is_empty());
        let alive = tree.find_label(RADIO[0]).unwrap();
        assert!(alive.node.actions.contains(AccessActions::CLICK));
        assert!(alive.node.actions.contains(AccessActions::FOCUS));
    }

    #[test]
    fn a_tap_flips_the_value_and_the_summary_follows() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        until_idle(&mut ui);
        assert_eq!(state(&ui, RADIO[0]), AccessToggled::On);
        assert_eq!(state(&ui, RADIO[1]), AccessToggled::Off);

        let p = bounds(&ui, RADIO[1]).center();
        tap(&mut ui, p);
        assert!(!ui.is_idle(), "a tap schedules exactly one frame");
        until_idle(&mut ui);
        assert_eq!(state(&ui, RADIO[1]), AccessToggled::On);

        // The summary is built from the same data — if it follows, the values
        // really are owned by the application.
        let tree = ui.access_tree();
        assert!(
            tree.find_label(&summary(&[true, true, true])).is_some(),
            "{}",
            tree.dump()
        );
    }

    #[test]
    fn airplane_mode_turns_everything_off_and_then_restores_it() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        until_idle(&mut ui);
        assert_eq!(state(&ui, AIRPLANE_MODE), AccessToggled::Off);

        let p = bounds(&ui, AIRPLANE_MODE).center();
        tap(&mut ui, p);
        until_idle(&mut ui);
        assert_eq!(state(&ui, AIRPLANE_MODE), AccessToggled::On);
        for label in RADIO {
            assert_eq!(state(&ui, label), AccessToggled::Off, "{label}");
        }

        let p = bounds(&ui, AIRPLANE_MODE).center();
        tap(&mut ui, p);
        until_idle(&mut ui);
        for label in RADIO {
            assert_eq!(state(&ui, label), AccessToggled::On, "{label}");
        }
    }

    #[test]
    fn a_drag_turns_it_on_without_a_single_click() {
        let mut ui = ui(Theme::tailwind(Appearance::Dark));
        until_idle(&mut ui);
        assert_eq!(state(&ui, RADIO[1]), AccessToggled::Off);

        let b = bounds(&ui, RADIO[1]);
        let y = b.center().y;
        let initial = Point::new(b.min_x() + 8.0, y);
        ui.dispatch(&Event::Pointer(
            PointerEvent::new(PointerPhase::Down, initial, Duration::ZERO)
                .button(PointerButton::Primary),
        ));
        for i in 1..=4 {
            ui.dispatch(&Event::Pointer(PointerEvent::new(
                PointerPhase::Move,
                Point::new(initial.x + 10.0 * i as f32, y),
                Duration::from_millis(8 * i),
            )));
        }
        ui.dispatch(&Event::Pointer(
            PointerEvent::new(
                PointerPhase::Up,
                Point::new(initial.x + 40.0, y),
                Duration::from_millis(40),
            )
            .button(PointerButton::Primary),
        ));
        until_idle(&mut ui);
        assert_eq!(state(&ui, RADIO[1]), AccessToggled::On);
    }

    #[test]
    fn the_keyboard_can_change_a_switch_without_a_mouse() {
        let mut ui = ui(Theme::tailwind(Appearance::Light));
        until_idle(&mut ui);

        // Tab lands on the first switch; Space flips it.
        ui.dispatch(&Event::Key(KeyEvent::pressed(
            KeyCode::Named(NamedKey::Tab),
            Duration::ZERO,
        )));
        ui.dispatch(&Event::Key(KeyEvent::pressed(
            KeyCode::Named(NamedKey::Space),
            Duration::from_millis(20),
        )));
        until_idle(&mut ui);
        assert_eq!(state(&ui, AIRPLANE_MODE), AccessToggled::On);

        // The left arrow **sets** it off; pressing twice yields the same.
        for _ in 0..2 {
            ui.dispatch(&Event::Key(KeyEvent::pressed(
                KeyCode::Named(NamedKey::ArrowLeft),
                Duration::from_millis(40),
            )));
            until_idle(&mut ui);
        }
        assert_eq!(state(&ui, AIRPLANE_MODE), AccessToggled::Off);
    }

    #[test]
    fn the_transition_runs_for_a_few_frames_and_the_app_goes_idle_again() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        until_idle(&mut ui);

        let p = bounds(&ui, RADIO[1]).center();
        tap(&mut ui, p);
        ui.frame();

        // The thumb does not jump: it takes several animation frames to
        // arrive.
        let mut clock = Instant::now();
        let mut frame = 0;
        while frame < 600 {
            clock += FRAME;
            let dirty = ui.animate_at(clock, silka_widgets::advance);
            ui.frame();
            frame += 1;
            if dirty.is_empty() && ui.is_idle() {
                break;
            }
        }
        assert!(frame > 3, "the transition jumped, only {frame} frames");
        assert!(ui.is_idle(), "a settled spring must release the GPU");
    }

    #[test]
    fn colors_always_come_from_tokens_in_both_presets() {
        for preset in Preset::ALL {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance);
                let mut ui = ui(t);
                until_idle(&mut ui);
                assert_eq!(ui.scene().clear_color(), t.color.background);

                let background: Vec<_> = ui
                    .scene()
                    .commands()
                    .iter()
                    .filter_map(|c| match c {
                        Command::Quad(q) => Some(q.background),
                        _ => None,
                    })
                    .collect();
                // An on track uses `accent`, an off one `separator`, the thumb
                // `on_accent` — no other color is born at the page layer.
                assert!(
                    background.contains(&t.color.accent),
                    "{preset:?} {appearance:?}: there is no track that is on"
                );
                assert!(background.contains(&t.color.on_accent), "{preset:?}");
                assert!(background.contains(&t.color.separator), "{preset:?}");
            }
        }
    }
}
