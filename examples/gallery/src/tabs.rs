//! Demo page: **tabs** (`KOMPONEN.md` Tier 3).
//!
//! All three variants the catalog asks for are shown at once — segmented
//! (macOS), underline (shadcn), and enclosed — and all three are driven by
//! **one and the same signal**. That is not a visual coincidence: it is proof
//! that a variant is just a different set of tokens on one engine, not three
//! components that happen to have similar names.
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | Three variants, correct in both presets | `--preset cupertino` vs `--preset tailwind` |
//! | Dark mode | `--appearance dark` / `light`, or follow the OS |
//! | A spring-driven indicator | Click the farthest tab and then immediately another: the indicator **reverses carrying its velocity**, it does not jump |
//! | A spring-driven hover highlight | Sweep the cursor across the row quickly |
//! | Keyboard + focus ring | Tab enters the row (a single stop), then ←/→/Home/End select; the focus ring slides along |
//! | A disabled tab | "Archive" is skipped by the arrows and cannot be clicked |
//! | Hit target ≥ 44pt | Even the shortest tab is still 44pt tall |
//! | AccessKit nodes | VoiceOver announces "tab list" + which tab is selected |
//! | Reduced motion | Turn on "Reduce motion" in the OS: the hover highlight goes away, the indicator still moves but without bouncing |
//!
//! The panel below is built **only for the active tab**: the inactive ones are
//! not in the tree at all, so they cannot be Tabbed to and are not announced by
//! a screen reader — the cheapest and simultaneously most correct way to do a
//! "TabView" in a declarative model (§2.5).

use silka_core::app::{component, BuildCtx, ScaleFactor};
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::{CrossAlign, MainAlign};
use silka_core::view::{column, View};
use silka_paint::Insets;
use silka_theme::Theme;
use silka_widgets::tabs::{tab, tabs, TabsVariant};
use silka_widgets::{active_fonts, text};

/// The page title.
pub const TITLE: &str = "Tabs";

/// Labels for the segmented row.
pub const SEGMENTED: [&str; 3] = ["Day", "Week", "Month"];
/// Labels for the underline row; the last one is deliberately disabled.
pub const UNDERLINE: [&str; 3] = ["Summary", "Details", "Archive"];
/// Labels for the enclosed row.
pub const ENCLOSED: [&str; 3] = ["Code", "Preview", "Log"];

/// Panel content per index — also used by the tests to read it back from the
/// a11y tree, so what is tested is exactly what a screen reader announces.
pub const PANEL: [&str; 3] = [
    "First panel: a summary of the past week.",
    "Second panel: details per transaction.",
    "Third panel: the archive that has been closed.",
];

/// The view tree for the whole page — this is what gets handed to
/// `run_app_with`.
pub fn page(cx: &BuildCtx) -> View {
    let t: Theme = cx.expect_env::<Signal<Theme>>().get();
    // Text is rasterized at the real screen resolution (§3.3).
    let dpi: ScaleFactor = cx.expect_env::<Signal<ScaleFactor>>().get();
    active_fonts().set_scale_factor(dpi.get());

    let selected = use_signal(|| 0usize);

    column([
        crate::header::opener(
            cx,
            &t,
            TITLE,
            "Three variants, one engine, and the same single signal behind \
                 all three. Click, or Tab and then ←/→: the indicator glides on \
                 a spring that can be retargeted mid-flight.",
        ),
        run_of_rows(selected),
        panel(selected),
    ])
    .spacing(t.space(4.0))
    .main(MainAlign::Start)
    .cross(CrossAlign::Start)
    .padding(Insets::all(t.space(5.0)))
    .into()
}

/// All three rows as **a single component**.
///
/// This is the only place the selection is read alongside its tabs, so a click
/// rebuilds just this section and its panel — not the whole page (§2.5).
fn run_of_rows(selected: Signal<usize>) -> View {
    component("tab-strip", move |cx| {
        let t: Theme = cx.expect_env::<Signal<Theme>>().get();
        let active = selected.get();

        let segmented = tabs(SEGMENTED.map(tab))
            .variant(TabsVariant::Segmented)
            .selected(active)
            .label("Time range")
            .on_select(move |i| selected.set(i));

        let underline = tabs([
            tab(UNDERLINE[0]),
            tab(UNDERLINE[1]),
            // A disabled tab: skipped by the arrows, not clickable, still
            // announced by a screen reader as dimmed.
            tab(UNDERLINE[2]).disabled(true),
        ])
        .variant(TabsVariant::Underline)
        .selected(active)
        .label("Report view")
        .on_select(move |i| selected.set(i));

        let enclosed = tabs(ENCLOSED.map(tab))
            .variant(TabsVariant::Enclosed)
            .selected(active)
            .label("Source")
            .on_select(move |i| selected.set(i));

        column([
            View::from(segmented),
            View::from(underline),
            View::from(enclosed),
        ])
        // Each row carries hit target that is not drawn, which already
        // separates it from the next.
        .spacing(t.space(2.0))
        .cross(CrossAlign::Start)
        .into()
    })
}

/// The panel whose content follows the active tab.
///
/// Only the active panel is built: the others are not in the tree, so there is
/// nothing to hide from focus or from a screen reader.
fn panel(selected: Signal<usize>) -> View {
    component("panel-tab", move |cx| {
        let t: Theme = cx.expect_env::<Signal<Theme>>().get();
        let content = PANEL[selected.get().min(PANEL.len() - 1)];
        text(content)
            .size(t.typography.body_size)
            .color(t.color.secondary_label)
            .single_line()
            .into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::access::{AccessActions, AccessRole, AccessToggled};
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

    const VIEWPORT: Size = Size::new(900.0, 700.0);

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

    fn panel_is_readable(ui: &AppRuntime) -> String {
        let tree = ui.access_tree();
        tree.entries()
            .iter()
            .filter_map(|e| e.node.label.clone())
            .find(|l| PANEL.contains(&l.as_str()))
            .unwrap_or_else(|| panic!("there is no panel:\n{}", tree.dump()))
    }

    /// Each tab's selected state according to the a11y tree.
    fn selected(ui: &AppRuntime, label: &str) -> Option<AccessToggled> {
        ui.access_tree().find_label(label)?.node.toggled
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
    fn all_three_strips_are_shown_in_full_and_meet_the_hig() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();

        let tree = ui.access_tree();
        let run_of_rows: Vec<_> = tree
            .entries()
            .iter()
            .filter(|e| e.node.role == AccessRole::TabList)
            .collect();
        assert_eq!(run_of_rows.len(), 3, "three variants:\n{}", tree.dump());
        for d in &run_of_rows {
            assert!(d.node.label.is_some(), "a strip without an a11y name");
            assert!(d.node.actions.contains(AccessActions::FOCUS));
        }

        let tab: Vec<_> = tree
            .entries()
            .iter()
            .filter(|e| e.node.role == AccessRole::Tab)
            .collect();
        assert_eq!(tab.len(), 9, "three tabs per strip");
        for e in &tab {
            assert!(
                e.bounds.size.height >= MIN_HIT_TARGET,
                "the hit target of {:?} is only {:?}",
                e.node.label,
                e.bounds.size
            );
        }

        // The first tab of each row is active, the rest are not.
        assert_eq!(selected(&ui, SEGMENTED[0]), Some(AccessToggled::On));
        assert_eq!(selected(&ui, SEGMENTED[1]), Some(AccessToggled::Off));
        assert_eq!(selected(&ui, ENCLOSED[0]), Some(AccessToggled::On));

        // A disabled tab is still announced, but cannot be clicked.
        let off = ui.access_tree().find_label(UNDERLINE[2]).unwrap().clone();
        assert!(off.node.disabled);
        assert!(!off.node.actions.contains(AccessActions::CLICK));

        assert_eq!(panel_is_readable(&ui), PANEL[0]);
        assert!(ui.is_idle(), "an idle page leaves no work behind");
    }

    #[test]
    fn a_click_on_one_strip_moves_all_three_and_swaps_the_panel() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        ui.frame();

        let p = bounds(&ui, UNDERLINE[1]).center();
        click(&mut ui, p);
        assert!(!ui.is_idle(), "a click schedules exactly one frame");
        ui.frame();

        assert_eq!(panel_is_readable(&ui), PANEL[1]);
        // One signal, three rows.
        assert_eq!(selected(&ui, SEGMENTED[1]), Some(AccessToggled::On));
        assert_eq!(selected(&ui, SEGMENTED[0]), Some(AccessToggled::Off));
        assert_eq!(selected(&ui, ENCLOSED[1]), Some(AccessToggled::On));
    }

    #[test]
    fn a_disabled_tab_moves_nothing() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();

        let p = bounds(&ui, UNDERLINE[2]).center();
        click(&mut ui, p);
        ui.frame();
        assert_eq!(panel_is_readable(&ui), PANEL[0]);
    }

    #[test]
    fn the_keyboard_alone_is_enough_to_use_this_page() {
        let mut ui = ui(Theme::tailwind(Appearance::Light));
        ui.frame();

        // The first Tab enters the first row — a single stop for the whole
        // row, not one per tab.
        ui.dispatch(&Event::Key(KeyEvent::pressed(
            KeyCode::Named(NamedKey::Tab),
            Duration::ZERO,
        )));
        ui.dispatch(&Event::Key(KeyEvent::pressed(
            KeyCode::Named(NamedKey::ArrowRight),
            Duration::from_millis(20),
        )));
        ui.frame();
        assert_eq!(panel_is_readable(&ui), PANEL[1]);

        ui.dispatch(&Event::Key(KeyEvent::pressed(
            KeyCode::Named(NamedKey::End),
            Duration::from_millis(40),
        )));
        ui.frame();
        assert_eq!(panel_is_readable(&ui), PANEL[2]);

        ui.dispatch(&Event::Key(KeyEvent::pressed(
            KeyCode::Named(NamedKey::Home),
            Duration::from_millis(60),
        )));
        ui.frame();
        assert_eq!(panel_is_readable(&ui), PANEL[0]);
    }

    #[test]
    fn the_indicator_animates_and_then_the_gpu_sleeps_again() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        let mut time = Instant::now();
        frame(&mut ui, time);

        let p = bounds(&ui, SEGMENTED[2]).center();
        click(&mut ui, p);
        time += Duration::from_millis(16);
        frame(&mut ui, time);

        // A changed selection triggers a transition that asks for the next
        // frame.
        let mut n = 0;
        let mut has_animated = false;
        while n < 2_000 {
            time += Duration::from_millis(8);
            let dirty = frame(&mut ui, time);
            if dirty.contains(Dirty::ANIMATION) {
                has_animated = true;
                n += 1;
                continue;
            }
            break;
        }
        assert!(has_animated, "the indicator must really move");
        assert!(n > 1, "a one-frame transition is a jump, not a spring");
        assert!(
            ui.is_idle(),
            "once settled, the GPU goes back to sleep (§3.5)"
        );
        assert_eq!(panel_is_readable(&ui), PANEL[2]);
    }

    #[test]
    fn the_page_colors_always_come_from_tokens() {
        for preset in Preset::ALL {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance);
                let mut ui = ui(t);
                ui.frame();
                assert_eq!(ui.scene().clear_color(), t.color.background);

                for c in ui.scene().commands() {
                    if let Command::GlyphRun(r) = c {
                        assert!(
                            r.color == t.color.label
                                || r.color == t.color.secondary_label
                                || r.color == t.color.disabled_label,
                            "{preset:?}/{appearance:?}: text color is not from a token: {:?}",
                            r.color
                        );
                    }
                }
            }
        }
    }
}
