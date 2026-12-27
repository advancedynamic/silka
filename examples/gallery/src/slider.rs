//! Demo page: **slider** (`KOMPONEN.md` Tier 2).
//!
//! What the eye can check on this page, one Definition of Done item at a time:
//!
//! - **Drag, click, and keyboard.** Drag the thumb, click in the middle of the
//!   track (the thumb *travels there on a spring*, it does not teleport), then
//!   Tab to the slider and press arrows/Home/End/PageUp — the number changes in
//!   the same place.
//! - **Snapping to steps.** The "Text size" slider steps by 1pt and "Price
//!   range" by 50; your finger may stop anywhere, the value still lands on a
//!   step.
//! - **Focus ring + hit target.** The focus ring appears around whichever thumb
//!   is active, and the 44pt band around a track only 4pt thick is pressable
//!   even though it is invisible (HIG).
//! - **Two presets + dark mode.** Run with `--preset tailwind` and
//!   `--appearance light|dark`: only tokens change, there is not a single color
//!   number in this file.
//! - **Reduced motion.** With "Reduce motion" on in the OS, the thumb's
//!   magnification goes away while the value's movement stays legible (motion
//!   that explains is never switched off).
//!
//! ```text
//! cargo run -p silka-gallery -- --page slider
//! cargo run -p silka-gallery -- --page slider --preset tailwind --appearance light
//! ```
//!
//! Each row is **its own component**: dragging one slider rebuilds only that
//! row, not the page (§2.5). That is also why the number may be shown as text
//! without making the whole page recompute sixty times a second.

use silka_core::access::AccessRole;
use silka_core::app::{component, BuildCtx, ScaleFactor};
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::{BoxConstraints, CrossAlign, MainAlign};
use silka_core::view::{column, constrained, row, Builder, LayoutProps, View};
use silka_paint::Insets;
use silka_text::FontWeight;
use silka_theme::Theme;
use silka_widgets::{active_fonts, range_slider, slider, text};

/// The page title.
pub const TITLE: &str = "Slider";
/// The volume slider's name — also used by the tests to find it in the a11y
/// tree.
pub const VOLUME: &str = "Volume";
/// The text-size slider's name (stepped).
pub const SIZE: &str = "Text size";
/// The price-range slider's name (two thumbs).
pub const PRICE: &str = "Price range";
/// The name of the deliberately disabled slider.
pub const OFF: &str = "Currently locked";

/// The control column's maximum width, in spacing steps (§2.6).
const STEP_WIDTH: f32 = 120.0;

/// The view tree for the whole page — this is what gets handed to
/// `run_app_with`.
pub fn page(cx: &BuildCtx) -> View {
    let t: Theme = cx.expect_env::<Signal<Theme>>().get();
    // Text is rasterized at the real screen resolution (§3.3).
    let dpi: ScaleFactor = cx.expect_env::<Signal<ScaleFactor>>().get();
    active_fonts().set_scale_factor(dpi.get());

    // The signals are created in the root scope but **read in each row's
    // component** — that is what makes a drag rebuild only one row.
    let volume = use_signal(|| 40.0f32);
    let size = use_signal(|| 15.0f32);
    let price_min = use_signal(|| 200.0f32);
    let price_max = use_signal(|| 800.0f32);

    let content = column([
        crate::header::opener(
            cx,
            &t,
            TITLE,
            "Drag it, click the track, or Tab to it and press an arrow. The \
                 value lands on a step; the thumb follows on a spring.",
        ),
        volume_row(volume),
        size_row(size),
        price_row(price_min, price_max),
        disabled_row(&t),
    ])
    .spacing(t.space(5.0))
    .cross(CrossAlign::Stretch)
    .padding(Insets::all(t.space(5.0)));

    // The control column is never as wide as the window: an over-wide form
    // makes a slider impossible to use precisely.
    constrained(
        BoxConstraints::new(0.0, t.space(STEP_WIDTH), 0.0, f32::INFINITY),
        content,
    )
    .into()
}

/// One row's heading: name on the left, value on the right.
///
/// Both texts take the [`AccessRole::Container`] role so a screen reader does
/// not announce "Volume, Volume, 40": the name is already attached to the
/// slider, and the value rides on that same node (§3.8).
fn header(t: &Theme, name: &str, value: String) -> Builder<LayoutProps> {
    row([
        View::from(
            text(name)
                .size(t.typography.body_size)
                .weight(FontWeight::MEDIUM)
                .color(t.color.label)
                .single_line()
                .role(AccessRole::Container),
        ),
        View::from(
            text(value)
                .size(t.typography.body_size)
                .color(t.color.secondary_label)
                .single_line()
                .role(AccessRole::Container),
        ),
    ])
    .main(MainAlign::SpaceBetween)
    .cross(CrossAlign::Center)
}

/// A continuous 0–100 slider.
fn volume_row(volume: Signal<f32>) -> View {
    component("volume", move |cx| {
        let t: Theme = cx.expect_env::<Signal<Theme>>().get();
        let v = volume.get();
        column([
            View::from(header(&t, VOLUME, format!("{v:.0}%"))),
            View::from(
                slider(v)
                    .range(0.0..=100.0)
                    .label(VOLUME)
                    .on_change(move |x| volume.set(x)),
            ),
        ])
        .spacing(t.space(2.0))
        .cross(CrossAlign::Stretch)
        .into()
    })
}

/// A stepped slider — the snapping to steps `KOMPONEN.md` asks for.
fn size_row(size: Signal<f32>) -> View {
    component("size", move |cx| {
        let t: Theme = cx.expect_env::<Signal<Theme>>().get();
        let v = size.get();
        column([
            View::from(header(&t, SIZE, format!("{v:.0} pt"))),
            View::from(
                slider(v)
                    .range(9.0..=32.0)
                    .step(1.0)
                    .label(SIZE)
                    .on_change(move |x| size.set(x)),
            ),
            // A live example: the text really is the size of the slider's
            // value.
            View::from(
                text("The text size follows the value above.")
                    .size(v)
                    .color(t.color.label)
                    .single_line()
                    .role(AccessRole::Container),
            ),
        ])
        .spacing(t.space(2.0))
        .cross(CrossAlign::Stretch)
        .into()
    })
}

/// The range variant: two thumbs that must not cross each other.
fn price_row(min: Signal<f32>, max: Signal<f32>) -> View {
    component("price", move |cx| {
        let t: Theme = cx.expect_env::<Signal<Theme>>().get();
        let (a, b) = (min.get(), max.get());
        column([
            View::from(header(&t, PRICE, format!("{a:.0} – {b:.0}"))),
            View::from(
                range_slider(a, b)
                    .range(0.0..=1000.0)
                    .step(50.0)
                    .label(PRICE)
                    .on_range_change(move |x, y| {
                        min.set(x);
                        max.set(y);
                    }),
            ),
        ])
        .spacing(t.space(2.0))
        .cross(CrossAlign::Stretch)
        .into()
    })
}

/// The disabled slider: a screen reader still announces it as dimmed.
fn disabled_row(t: &Theme) -> View {
    column([
        View::from(header(t, OFF, "60".to_string())),
        View::from(slider(60.0).range(0.0..=100.0).label(OFF).disabled(true)),
    ])
    .spacing(t.space(2.0))
    .cross(CrossAlign::Stretch)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::access::AccessActions;
    use silka_core::animation::Motion;
    use silka_core::app::AppRuntime;
    use silka_core::input::{
        Event, KeyCode, KeyEvent, NamedKey, PointerButton, PointerEvent, PointerPhase,
    };
    use silka_core::scheduler::Dirty;
    use silka_paint::{Command, Point, Rect, Size};
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset};
    use silka_widgets::slider::sliders;
    use std::time::{Duration, Instant};

    const VIEWPORT: Size = Size::new(720.0, 640.0);

    fn ui(theme: Theme) -> AppRuntime {
        headless_app(theme, page).sized(VIEWPORT.width, VIEWPORT.height)
    }

    /// A slider's a11y node, looked up by name.
    fn slider_a11y(ui: &AppRuntime, name: &str) -> (Rect, Option<String>, bool) {
        let tree = ui.access_tree();
        let e = tree
            .entries()
            .iter()
            .find(|e| e.node.role == AccessRole::Slider && e.node.label.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("slider {name:?} is missing:\n{}", tree.dump()));
        (e.bounds, e.node.value.clone(), e.node.disabled)
    }

    fn value(ui: &AppRuntime, name: &str) -> f32 {
        slider_a11y(ui, name)
            .1
            .expect("a slider always carries its value")
            .parse()
            .expect("the value of a single-thumb slider is always one number")
    }

    /// One full click (move, press, release) at point `p`.
    fn click(ui: &mut AppRuntime, p: Point) {
        for (phase, ms) in [
            (PointerPhase::Move, 0),
            (PointerPhase::Down, 8),
            (PointerPhase::Up, 40),
        ] {
            let mut e = PointerEvent::new(phase, p, Duration::from_millis(ms));
            if matches!(phase, PointerPhase::Down | PointerPhase::Up) {
                e = e.button(PointerButton::Primary);
            }
            ui.dispatch(&Event::Pointer(e));
        }
    }

    fn button(ui: &mut AppRuntime, key: NamedKey) {
        ui.dispatch(&Event::Key(KeyEvent::pressed(
            KeyCode::Named(key),
            Duration::ZERO,
        )));
    }

    /// Pump frames until every spring stops (at most `limit` frames).
    fn until_idle(ui: &mut AppRuntime, limit: usize) -> usize {
        let mut now = Instant::now();
        let mut n = 0;
        while n < limit {
            let dirty = ui.animate_at(now, silka_widgets::advance);
            ui.frame();
            n += 1;
            if !dirty.contains(Dirty::ANIMATION) {
                break;
            }
            now += Duration::from_micros(8_333);
        }
        n
    }

    #[test]
    fn all_four_sliders_are_in_the_a11y_tree_with_the_hig_hit_target() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();

        for name in [VOLUME, SIZE, PRICE, OFF] {
            let (bounds, value, _) = slider_a11y(&ui, name);
            assert!(
                bounds.size.height >= silka_widgets::MIN_HIT_TARGET,
                "the hit target of {name} is only {:?}",
                bounds.size
            );
            assert!(value.is_some(), "{name} does not carry its value");
            assert!(bounds.size.width > 100.0, "{name} is barely usable");
        }

        assert_eq!(value(&ui, VOLUME), 40.0);
        assert_eq!(value(&ui, SIZE), 15.0);
        assert_eq!(slider_a11y(&ui, PRICE).1.as_deref(), Some("200 – 800"));
        assert!(slider_a11y(&ui, OFF).2, "a locked slider must be dimmed");
        assert!(ui.is_idle(), "an idle page leaves no work behind");
    }

    #[test]
    fn a_click_on_the_track_moves_the_value_and_rebuilds_only_one_row() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        ui.frame();

        let bounds = slider_a11y(&ui, VOLUME).0;
        // Three quarters along the track: the value should be close to 75.
        click(
            &mut ui,
            Point::new(bounds.min_x() + bounds.size.width * 0.75, bounds.center().y),
        );
        let report = ui.frame();
        let v = value(&ui, VOLUME);
        assert!((v - 75.0).abs() < 4.0, "click at 75% → {v}");
        assert_eq!(report.rebuilt, 1, "only the volume row reads its signal");
        // The other rows do not move along with it.
        assert_eq!(value(&ui, SIZE), 15.0);
    }

    #[test]
    fn the_keyboard_moves_a_stepped_slider_without_a_mouse() {
        let mut ui = ui(Theme::tailwind(Appearance::Dark));
        ui.frame();

        // Tab until the "Text size" slider holds focus.
        for _ in 0..2 {
            button(&mut ui, NamedKey::Tab);
        }
        ui.frame();
        button(&mut ui, NamedKey::ArrowRight);
        ui.frame();
        assert_eq!(value(&ui, SIZE), 16.0, "right arrow = one step");

        button(&mut ui, NamedKey::End);
        ui.frame();
        assert_eq!(value(&ui, SIZE), 32.0);
        button(&mut ui, NamedKey::Home);
        ui.frame();
        assert_eq!(value(&ui, SIZE), 9.0);
        // The other sliders are not dragged along by the focus.
        assert_eq!(value(&ui, VOLUME), 40.0);
    }

    #[test]
    fn a_locked_slider_can_be_neither_dragged_nor_focused() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();
        let bounds = slider_a11y(&ui, OFF).0;
        click(&mut ui, Point::new(bounds.max_x() - 8.0, bounds.center().y));
        ui.frame();
        assert_eq!(slider_a11y(&ui, OFF).1.as_deref(), Some("60"));

        let tree = ui.access_tree();
        let e = tree
            .entries()
            .iter()
            .find(|e| e.node.role == AccessRole::Slider && e.node.label.as_deref() == Some(OFF))
            .unwrap();
        assert!(!e.node.actions.contains(AccessActions::FOCUS));
    }

    #[test]
    fn the_thumb_catches_up_on_a_spring_and_the_gpu_sleeps_again() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        // The first frame primes the animation pump.
        ui.animate_at(Instant::now(), silka_widgets::advance);
        ui.frame();

        for _ in 0..2 {
            button(&mut ui, NamedKey::Tab);
        }
        ui.frame();
        button(&mut ui, NamedKey::End);
        ui.frame();

        // The value is already at the end, but the thumb is still on its way.
        assert_eq!(value(&ui, SIZE), 32.0);
        assert!(silka_widgets::is_animating(ui.tree()));

        let frame = until_idle(&mut ui, 600);
        assert!(frame > 1, "the movement finished at once — that is a jump");
        assert!(frame < 600, "the spring never settles");
        assert!(!silka_widgets::is_animating(ui.tree()));
        assert!(
            ui.is_idle(),
            "the GPU did not go back to sleep after the spring came to rest"
        );
    }

    #[test]
    fn reduced_motion_does_not_stop_the_value_from_moving() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        ui.frame();
        for _ in 0..2 {
            button(&mut ui, NamedKey::Tab);
        }
        ui.frame();
        button(&mut ui, NamedKey::End);
        ui.frame();

        // The OS "reduce motion" preference enters through the runtime, not
        // through the widget: one place, applying to the whole tree.
        ui.set_motion(Motion::Reduced);
        let n = until_idle(&mut ui, 600);
        assert!(n < 600, "motion that explains was turned off too");
        assert_eq!(value(&ui, SIZE), 32.0);
        assert!(!silka_widgets::is_animating(ui.tree()));
    }

    #[test]
    fn colors_always_come_from_tokens_in_both_presets() {
        for preset in [Preset::Cupertino, Preset::Tailwind] {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance);
                let mut ui = ui(t);
                ui.frame();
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
                for w in &background {
                    assert!(
                        *w == t.color.surface_sunken
                            || *w == t.color.accent
                            || *w == t.color.accent_muted
                            || *w == t.color.surface_elevated
                            || w.a == 0.0,
                        "a color strayed from the tokens: {w:?} ({preset:?} {appearance:?})"
                    );
                }
                // Four tracks, four fills, five thumbs (two on the range
                // slider).
                assert!(
                    background
                        .iter()
                        .filter(|w| **w == t.color.surface_sunken)
                        .count()
                        == 4,
                    "there must be four tracks"
                );
            }
        }
    }

    #[test]
    fn every_slider_has_its_own_render_node() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();
        assert_eq!(sliders(ui.tree()).len(), 4);
    }
}
