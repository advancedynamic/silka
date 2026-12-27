//! Demo page: **counter** — living proof that the whole chain works.
//!
//! This page is deliberately as visually simple as possible, because what it
//! proves is not the visuals but the **path**: a single mouse click has to
//! travel through the entire framework and end up as different pixels on
//! screen.
//!
//! ```text
//! click → hit-test squircle (§3.6)          crates/core: input
//!      → Interactive::event → on_press      crates/core: tree
//!      → Signal::update                     crates/core: signals
//!      → scope "number" marked dirty          crates/core: signals
//!      → FrameScheduler::request            crates/core: scheduler
//!      → AppRuntime::frame: rebuild ONLY that component  (§2.5)
//!      → view-diff → box constraints + Taffy (§2, §3.4)
//!      → pass paint → Scene (§3.2)
//!      → glyph atlas → wgpu                 crates/renderer
//! ```
//!
//! What is **absent** from this file is the whole point: no hand-assembled
//! `Scene`, no layout arithmetic, not a single color number, and not a single
//! wgpu/cosmic-text type name. All that is written is a Dart-flavored view tree
//! (§2.5) on top of theme tokens (§2.6, §2.7).

use silka_core::app::{component, BuildCtx, ScaleFactor};
use silka_core::signals::{use_signal, Signal};
use silka_core::view::{div, View};
use silka_theme::{ColorToken, Theme};
use silka_widgets::{active_fonts, button, button_variant, text, ButtonVariant};

/// The increment button's name — also used by the tests to find it in the
/// accessibility tree, so what the tests click is **exactly** what a screen
/// reader announces (§3.8).
pub const ADD_BUTTON: &str = "Increment";
/// The decrement button's name.
pub const SUBTRACT_BUTTON: &str = "Decrement";
/// The reset button's name.
pub const RESET_BUTTON: &str = "Reset";

/// The page title.
pub const TITLE: &str = "Counter";

/// The view tree for the whole page — this is what gets handed to `run_app`.
///
/// Read in the root scope: a change of theme or scale factor rebuilds this page
/// in its entirety (every value here is a token), but **the counter is not read
/// here** — that is what makes a click rebuild a single component rather than
/// the page.
pub fn page(cx: &BuildCtx) -> View {
    let t: Theme = cx.expect_env::<Signal<Theme>>().get();
    // Text is rasterized at the real screen resolution; the logical sizes
    // below do not change with it (§3.3).
    let dpi: ScaleFactor = cx.expect_env::<Signal<ScaleFactor>>().get();
    active_fonts().set_scale_factor(dpi.get());

    let count = use_signal(|| 0i32);

    div()
        .items_start()
        .gap_4()
        .p_5()
        .child(crate::header::opener(
            cx,
            &t,
            TITLE,
            "Click a button below: the signal changes, only the number \
                 component is rebuilt, and the number really does change on screen.",
        ))
        .child(number_value(count))
        .child(control_panel(&t, count))
        .into()
}

/// The big number as **its own component**.
///
/// This is the only place the counter is read, and therefore the only scope
/// marked dirty when a button is pressed (§2.5).
fn number_value(count: Signal<i32>) -> View {
    component("number", move |cx| {
        let t: Theme = cx.expect_env::<Signal<Theme>>().get();
        // The one number on the page that is genuinely not a token: this is a
        // display figure, five times body size, and no type scale has a role
        // for "the hero digit of a demo".
        text(count.get().to_string())
            .size(t.typography.body_size * 5.0)
            .font_semibold()
            .tracking(-0.03)
            .text_color(ColorToken::Accent)
            .single_line()
            .into()
    })
}

/// The button row.
///
/// The buttons live in the root scope and do **not** read the counter — their
/// `on_press` closures only write. That is why the button nodes survive
/// unchanged across clicks: what the user's finger is pressing is never rebuilt
/// mid-interaction.
fn control_panel(_t: &Theme, count: Signal<i32>) -> View {
    div()
        .flex()
        .items_center()
        .gap_3()
        .child(button(ADD_BUTTON).on_press(move || count.update(|n| *n += 1)))
        .child(
            button_variant(SUBTRACT_BUTTON, ButtonVariant::Secondary)
                .on_press(move || count.update(|n| *n -= 1)),
        )
        .child(
            button_variant(RESET_BUTTON, ButtonVariant::Secondary).on_press(move || count.set(0)),
        )
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::app::AppRuntime;
    use silka_core::input::{
        Event, KeyCode, KeyEvent, NamedKey, PointerButton, PointerEvent, PointerPhase,
    };
    use silka_paint::{Command, Point, Rect, Size};
    use silka_platform::headless_app;
    use silka_renderer::{Gpu, OffscreenTarget, Rgba8Image, SurfaceGeometry};
    use silka_theme::{Appearance, Preset};
    use std::time::Duration;

    const VIEWPORT: Size = Size::new(720.0, 540.0);
    /// A Retina screen — which also forces the scale factor path to be
    /// exercised.
    const SCALE: f64 = 2.0;

    /// A headless app assembled **exactly the way `run_app` does it**.
    fn ui(theme: Theme) -> AppRuntime {
        let ui = headless_app(theme, page).sized(VIEWPORT.width, VIEWPORT.height);
        // What the shell does every frame; once is enough here since the test
        // window never moves between monitors.
        ui.env::<Signal<ScaleFactor>>()
            .expect("run_app provides the scale factor")
            .set(ScaleFactor(SCALE as f32));
        ui
    }

    /// A node's rectangle **according to the accessibility tree**.
    ///
    /// Deliberately via the a11y path: that way the tests click exactly where a
    /// screen reader announces, and the geometry comes from the layout result
    /// (§3.8) — not from coordinates restated here.
    fn bounds(ui: &AppRuntime, label: &str) -> Rect {
        let tree = ui.access_tree();
        tree.find_label(label)
            .unwrap_or_else(|| panic!("no node labelled {label:?}:\n{}", tree.dump()))
            .bounds
    }

    /// The number currently on screen, read from the a11y tree.
    ///
    /// If this is right, a screen reader announces the same number that is
    /// drawn — both come from the same node.
    fn number_is_readable(ui: &AppRuntime) -> i32 {
        let tree = ui.access_tree();
        tree.entries()
            .iter()
            .filter_map(|e| e.node.label.as_deref()?.parse::<i32>().ok())
            .next()
            .unwrap_or_else(|| panic!("no label is a number:\n{}", tree.dump()))
    }

    /// One full click through the input layer: move, press, release.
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

    // -- what can be tested without a GPU at all ----------------------------

    #[test]
    fn the_page_shows_text_and_three_buttons() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();

        // The text really does become draw commands, not just empty nodes.
        let run: Vec<usize> = ui
            .scene()
            .commands()
            .iter()
            .filter_map(|c| match c {
                Command::GlyphRun(r) => Some(r.len()),
                _ => None,
            })
            .collect();
        assert!(
            run.len() >= 5,
            "title + subtitle + number + three button labels: {run:?}"
        );
        assert!(
            run.iter().sum::<usize>() > 60,
            "the page has almost no glyphs: {run:?}"
        );

        // All three buttons are in the a11y tree, clickable, and their hit
        // targets satisfy the HIG.
        let tree = ui.access_tree();
        for label in [ADD_BUTTON, SUBTRACT_BUTTON, RESET_BUTTON] {
            let e = tree
                .find_label(label)
                .unwrap_or_else(|| panic!("{label} is missing:\n{}", tree.dump()));
            assert_eq!(e.node.role, silka_core::access::AccessRole::Button);
            assert!(e
                .node
                .actions
                .contains(silka_core::access::AccessActions::CLICK));
            assert!(
                e.bounds.size.height >= silka_widgets::MIN_HIT_TARGET,
                "the {label} hit target is only {:?}",
                e.bounds.size
            );
        }
        assert!(ui.is_idle(), "an idle page leaves no work behind");
    }

    #[test]
    fn a_click_raises_the_number_and_rebuilds_only_the_number_component() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        ui.frame();
        assert_eq!(number_is_readable(&ui), 0);

        let add = bounds(&ui, ADD_BUTTON).center();
        click(&mut ui, add);
        assert!(
            !ui.is_idle(),
            "a click must schedule exactly one frame through the signal"
        );

        let report = ui.frame();
        assert_eq!(number_is_readable(&ui), 1);
        assert_eq!(
            report.rebuilt, 1,
            "only the number component reads the counter"
        );
        assert_eq!(report.diff.created, 0, "no node was recreated");
        assert_eq!(report.diff.removed, 0);
        assert!(ui.is_idle());

        // The other buttons write the same counter, from the same scope.
        for _ in 0..3 {
            let p = bounds(&ui, ADD_BUTTON).center();
            click(&mut ui, p);
            ui.frame();
        }
        assert_eq!(number_is_readable(&ui), 4);

        let p = bounds(&ui, SUBTRACT_BUTTON).center();
        click(&mut ui, p);
        ui.frame();
        assert_eq!(number_is_readable(&ui), 3);

        let p = bounds(&ui, RESET_BUTTON).center();
        click(&mut ui, p);
        ui.frame();
        assert_eq!(number_is_readable(&ui), 0);
    }

    #[test]
    fn a_click_outside_the_buttons_changes_nothing() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();

        // Top-left corner of the window: outside every control.
        click(&mut ui, Point::new(4.0, 4.0));
        ui.frame();
        assert_eq!(number_is_readable(&ui), 0);
    }

    #[test]
    fn the_keyboard_can_activate_a_button_without_a_mouse() {
        let mut ui = ui(Theme::tailwind(Appearance::Light));
        ui.frame();

        // Tab moves focus to the first button, Space activates it — the
        // keyboard is not a second-class citizen (`KOMPONEN.md` DoD).
        ui.dispatch(&Event::Key(KeyEvent::pressed(
            KeyCode::Named(NamedKey::Tab),
            Duration::ZERO,
        )));
        ui.dispatch(&Event::Key(KeyEvent::pressed(
            KeyCode::Named(NamedKey::Space),
            Duration::from_millis(20),
        )));
        ui.frame();
        assert_eq!(number_is_readable(&ui), 1);
    }

    #[test]
    fn colors_and_sizes_always_come_from_tokens() {
        for preset in [Preset::Cupertino, Preset::Tailwind] {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance);
                let mut ui = ui(t);
                ui.frame();
                assert_eq!(ui.scene().clear_color(), t.color.background);

                let color: Vec<_> = ui
                    .scene()
                    .commands()
                    .iter()
                    .filter_map(|c| match c {
                        Command::GlyphRun(r) => Some(r.color),
                        _ => None,
                    })
                    .collect();
                for w in color {
                    assert!(
                        w == t.color.label
                            || w == t.color.secondary_label
                            || w == t.color.accent
                            || w == t.color.on_accent,
                        "text color is not from a token: {w:?} ({preset:?} {appearance:?})"
                    );
                }

                // The primary button's background is a token too, in both
                // presets.
                let button_box = ui
                    .scene()
                    .commands()
                    .iter()
                    .filter_map(|c| match c {
                        Command::Quad(q) if q.background == t.color.accent => Some(q.clone()),
                        _ => None,
                    })
                    .count();
                assert_eq!(button_box, 1, "exactly one primary button");
            }
        }
    }

    #[test]
    fn a_theme_change_rebuilds_the_page_and_recolors_the_number() {
        let light = Theme::cupertino(Appearance::Light);
        let mut ui = ui(light);
        ui.frame();
        let p = bounds(&ui, ADD_BUTTON).center();
        click(&mut ui, p);
        ui.frame();
        assert_eq!(number_is_readable(&ui), 1);

        let dark = Theme::cupertino(Appearance::Dark);
        ui.env::<Signal<Theme>>()
            .expect("the theme is provided")
            .set(dark);
        ui.set_clear_color(dark.color.background);
        ui.frame();

        // State survives the theme rebuild — only the tokens change.
        assert_eq!(number_is_readable(&ui), 1);
        assert!(ui
            .scene()
            .commands()
            .iter()
            .any(|c| matches!(c, Command::GlyphRun(r) if r.color == dark.color.accent)));
    }

    // -- pixel proof: what changes is not just state, but the screen --------

    /// Count the pixels that are **not** the background color inside a logical
    /// rectangle, and hash its contents.
    ///
    /// The hash is FNV-1a over the region's raw bytes — enough to answer the
    /// one question that matters: "is this part of the screen actually
    /// different?"
    fn snippet(img: &Rgba8Image, territory: Rect, background: silka_paint::Color) -> (u32, u64) {
        let f = |v: f32| (v as f64 * SCALE).round().max(0.0) as u32;
        let mut n = 0u32;
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for y in f(territory.min_y())..f(territory.max_y()).min(img.height()) {
            for x in f(territory.min_x())..f(territory.max_x()).min(img.width()) {
                let p = img.pixel(x, y);
                for c in p {
                    hash ^= c as u64;
                    hash = hash.wrapping_mul(0x100_0000_01b3);
                }
                let far = |c: u8, token: f32| (c as f32 - token * 255.0).abs() > 24.0;
                if far(p[0], background.r) || far(p[1], background.g) || far(p[2], background.b) {
                    n += 1;
                }
            }
        }
        (n, hash)
    }

    /// **The most valuable integration test in the repo**: a single click
    /// simulated through the input layer must end up as different pixels in a
    /// texture the GPU rendered through **exactly the same** path as the window
    /// (pipeline, sRGB format, blending, glyph atlas).
    ///
    /// Every other test in this file stops on the CPU side and would stay green
    /// even with a blank screen; this one cannot.
    #[test]
    fn a_click_changes_the_pixels_of_the_number_on_screen() {
        let Ok(gpu) = Gpu::headless() else {
            eprintln!("skipped: no GPU for headless rendering");
            return;
        };

        let theme = Theme::cupertino(Appearance::Dark);
        let mut ui = ui(theme);
        ui.frame();

        let mut target = OffscreenTarget::new(&gpu, SurfaceGeometry::from_logical(VIEWPORT, SCALE))
            .expect("target headless");
        let draw = |ui: &AppRuntime, target: &mut OffscreenTarget| -> Rgba8Image {
            active_fonts()
                .with(|engine| target.render_with_glyphs(&gpu, ui.scene(), engine))
                .expect("render the counter page")
        };

        // A horizontal band as tall as the number: only the number falls
        // inside it, and its rectangle comes from the layout result (via the
        // a11y tree), not from coordinates restated here.
        let number0 = bounds(&ui, "0");
        let band = Rect::new(
            0.0,
            number0.min_y(),
            VIEWPORT.width,
            number0.size.height.max(1.0),
        );

        let before = draw(&ui, &mut target);
        let (n0, h0) = snippet(&before, band, theme.color.background);
        assert!(
            n0 > 200,
            "the number \"0\" is barely drawn: only {n0} non-background pixels"
        );

        // Negative control: an empty band inside the page padding must be
        // exactly zero, proving the sampling threshold does not pass by
        // accident.
        let empty = Rect::new(0.0, 0.0, VIEWPORT.width, theme.space(4.0));
        assert_eq!(
            snippet(&before, empty, theme.color.background).0,
            0,
            "wrong sample threshold: the empty band already has non-background pixels"
        );

        // One click through the input layer.
        let add = bounds(&ui, ADD_BUTTON).center();
        click(&mut ui, add);
        assert!(!ui.is_idle());
        ui.frame();
        assert_eq!(number_is_readable(&ui), 1);

        let after = draw(&ui, &mut target);
        let (n1, h1) = snippet(&after, band, theme.color.background);
        assert!(n1 > 100, "the number \"1\" is not drawn: {n1} pixels");
        assert_ne!(
            h0, h1,
            "the screen did not change after the click — number {n0} vs {n1} pixels"
        );

        // Going back to zero must restore **exactly the same** pixels: proof
        // that what changed is the content, not something accumulating frame
        // after frame.
        let zero = bounds(&ui, RESET_BUTTON).center();
        click(&mut ui, zero);
        ui.frame();
        assert_eq!(number_is_readable(&ui), 0);
        let once_more = draw(&ui, &mut target);
        let (n2, h2) = snippet(&once_more, band, theme.color.background);
        assert_eq!(
            (n0, h0),
            (n2, h2),
            "going back to 0 must be identical to the start"
        );
    }
}
