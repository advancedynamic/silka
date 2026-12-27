//! Demo page: **typography specimen** (`glyph-atlas` milestone).
//!
//! What this page proves by eye — and what the unit tests guard numerically:
//!
//! - the **bundled Inter** really is being used, including its *variable font*
//!   nature: a weight run of 400 → 700 uses a single font file, not four
//!   (REKOMENDASI §3.6);
//! - **`measure(text, constraints)`** is what lays this page out: each block is
//!   placed below the previous one using the measured height, exactly as the
//!   box-constraints layout system will later do (§3.4);
//! - paragraph **wrapping** follows the column width, and `max_lines` truncates
//!   while flagging `overflowed` (the foundation for truncation/ellipsis);
//! - **font fallback**: a multi-script line must be readable, not tofu boxes —
//!   Inter carries no CJK/Arabic/emoji, so what shows up there comes from
//!   system fonts via cosmic-text (§3.3).
//!
//! All colors and spacing come from the active theme tokens; font sizes are
//! derived from the `typography.body_size` token, so the Cupertino (13pt) and
//! Tailwind (14pt) presets produce different scales on their own (§2.6).

use silka_paint::{Color, Point, Quad, Rect, Scene, Size};
use silka_text::{FontWeight, TextConstraints, TextEngine, TextStyle};
use silka_theme::Theme;

/// A block of text that has already been placed on the page.
#[derive(Debug, Clone)]
pub struct Block {
    /// The text content.
    pub text: String,
    /// Style (size, weight, tracking, wrapping).
    pub style: TextStyle,
    /// Color — always a semantic token.
    pub color: Color,
    /// The block's top-left corner, in logical points.
    pub origin: Point,
    /// The measured height, in logical points.
    pub height: f32,
}

/// Assemble a single frame's scene for this page.
pub fn scene(text: &mut TextEngine, theme: &Theme, size: Size) -> Scene {
    let mut scene = Scene::new(theme.color.background);

    let panel = panel(theme, size);
    if !panel.size.is_empty() {
        scene.push_shadowed(
            Quad::new(panel)
                .background(theme.color.surface)
                .corners(theme.corners(theme.radius.lg).clamp_to(panel.size))
                .border(theme.space(0.25), theme.color.separator),
            theme.shadow.md,
        );
    }

    let limit = column_limit(theme, size);
    for block in arrange(text, theme, size) {
        // Blocks stack top to bottom: once one block no longer fits in the
        // panel (the window got shorter), neither will any of the rest.
        if block.origin.y + block.height > panel.max_y() {
            break;
        }
        let layout = text.layout(&block.text, &block.style, limit);
        let run = text.rasterize(&layout, block.origin, block.color);
        if !run.is_empty() {
            scene.push(run);
        }
    }

    scene
}

/// The panel rectangle that holds the specimen.
pub fn panel(theme: &Theme, size: Size) -> Rect {
    let margin = theme.space(6.0);
    Rect::new(
        margin,
        margin,
        (size.width - margin * 2.0).max(0.0),
        (size.height - margin * 2.0).max(0.0),
    )
}

/// Constraints for the text column inside the panel.
pub fn column_limit(theme: &Theme, size: Size) -> TextConstraints {
    let panel = panel(theme, size);
    TextConstraints::width((panel.size.width - theme.space(8.0)).max(0.0))
}

/// Page layout — **pure logic that can be tested without a GPU**.
///
/// This is a small demonstration of the "constraints go down, sizes come up"
/// protocol: each block is measured against the column width, then the vertical
/// cursor advances by the measured height plus a gap from the spacing scale.
pub fn arrange(text: &mut TextEngine, theme: &Theme, size: Size) -> Vec<Block> {
    let panel = panel(theme, size);
    let limit = column_limit(theme, size);
    let left = panel.min_x() + theme.space(4.0);
    let mut y = panel.min_y() + theme.space(4.0);

    // The type scale is derived from tokens, not loose magic numbers: swapping
    // presets shifts the whole scale automatically.
    let body = theme.typography.body_size;
    let row = theme.typography.body_line_height;

    let mut out: Vec<Block> = Vec::new();
    let add = |out: &mut Vec<Block>,
               engine_text: &mut TextEngine,
               content: &str,
               style: TextStyle,
               color: Color,
               distance: f32,
               y: &mut f32| {
        let dims = engine_text.measure(content, &style, limit);
        out.push(Block {
            text: content.to_string(),
            style,
            color,
            origin: Point::new(left, *y),
            height: dims.height(),
        });
        *y += dims.height() + distance;
    };

    add(
        &mut out,
        text,
        "Typography",
        TextStyle::new()
            .size(body * 2.0)
            .weight(FontWeight::SEMIBOLD)
            // Negative tracking at large sizes — the SF habit that makes
            // headings feel "Apple" (§3.6).
            .tracking(-0.02)
            .line_height(1.15)
            .single_line(),
        theme.color.label,
        theme.space(1.0),
        &mut y,
    );

    add(
        &mut out,
        text,
        "Inter variable, shaped by cosmic-text, rasterised into the glyph atlas.",
        TextStyle::new()
            .size(body * 1.15)
            .line_height(row)
            .max_lines(2),
        theme.color.secondary_label,
        theme.space(4.0),
        &mut y,
    );

    add(
        &mut out,
        text,
        "The greatest enemy of a new GUI framework is not rendering but \
         text: shaping, font fallback, bidi, and IME. That is why this layer \
         rides on cosmic-text, and all we write ourselves is the glyph atlas \
         with its subpixel-variant cache plus a measure API for the layout \
         system.",
        TextStyle::new().size(body).line_height(row),
        theme.color.label,
        theme.space(4.0),
        &mut y,
    );

    for (name, weight_value) in [
        ("Regular 400", FontWeight::REGULAR),
        ("Medium 500", FontWeight::MEDIUM),
        ("Semibold 600", FontWeight::SEMIBOLD),
        ("Bold 700", FontWeight::BOLD),
    ] {
        add(
            &mut out,
            text,
            name,
            TextStyle::new()
                .size(body * 1.3)
                .weight(weight_value)
                .line_height(row)
                .single_line(),
            theme.color.label,
            theme.space(0.5),
            &mut y,
        );
    }

    add(
        &mut out,
        text,
        "Fallback: 日本語 · 한국어 · العربية · Ελληνικά",
        TextStyle::new()
            .size(body * 1.15)
            .line_height(row)
            .single_line(),
        theme.color.secondary_label,
        theme.space(2.0),
        &mut y,
    );

    add(
        &mut out,
        text,
        "Tabular figures 0123456789 — and accents: àéîõü",
        TextStyle::new().size(body).line_height(row).single_line(),
        theme.color.secondary_label,
        0.0,
        &mut y,
    );

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_paint::Command;
    use silka_theme::{Appearance, Preset};

    const VIEWPORT: Size = Size::new(1024.0, 720.0);

    /// A deterministic engine: with no system fonts, test results do not
    /// depend on whichever fonts happen to be installed on the CI machine
    /// (§9.5).
    fn engine() -> TextEngine {
        TextEngine::bundled_only()
    }

    fn theme() -> Theme {
        Theme::cupertino(Appearance::Dark)
    }

    #[test]
    fn blocks_run_from_top_to_bottom_without_overlapping() {
        let mut e = engine();
        let block = arrange(&mut e, &theme(), VIEWPORT);
        assert!(block.len() >= 8);
        for pair in block.windows(2) {
            let bottom = pair[0].origin.y + pair[0].height;
            assert!(
                pair[1].origin.y >= bottom - 1e-3,
                "blocks overlap: {:?} then {:?}",
                pair[0],
                pair[1]
            );
        }
    }

    #[test]
    fn every_block_is_inside_the_panel() {
        let mut e = engine();
        let t = theme();
        let panel = panel(&t, VIEWPORT);
        for block in arrange(&mut e, &t, VIEWPORT) {
            assert!(block.origin.x >= panel.min_x(), "{block:?}");
            assert!(block.origin.y >= panel.min_y(), "{block:?}");
            assert!(block.origin.y + block.height <= panel.max_y(), "{block:?}");
        }
    }

    #[test]
    fn the_title_is_larger_than_the_body() {
        let mut e = engine();
        let t = theme();
        let block = arrange(&mut e, &t, VIEWPORT);
        assert_eq!(block[0].text, "Typography");
        assert!(block[0].style.size > t.typography.body_size);
        assert!(block[0].height > block[1].height / 2.0);
    }

    #[test]
    fn the_text_color_is_always_a_semantic_token() {
        let mut e = engine();
        for preset in [Preset::Cupertino, Preset::Tailwind] {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance);
                for block in arrange(&mut e, &t, VIEWPORT) {
                    assert!(
                        block.color == t.color.label || block.color == t.color.secondary_label,
                        "color is not from a token: {block:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_type_scale_follows_the_preset() {
        let mut e = engine();
        let cupertino = arrange(&mut e, &Theme::cupertino(Appearance::Light), VIEWPORT);
        let tailwind = arrange(&mut e, &Theme::tailwind(Appearance::Light), VIEWPORT);
        // Tailwind body 14pt > Cupertino 13pt, so its heading is bigger too.
        assert!(tailwind[0].style.size > cupertino[0].style.size);
    }

    #[test]
    fn a_paragraph_wraps_to_the_column_width() {
        let mut e = engine();
        let t = theme();
        let paragraph = arrange(&mut e, &t, VIEWPORT)
            .into_iter()
            .find(|b| b.text.starts_with("The greatest enemy"))
            .expect("the paragraph exists");

        let width = e.measure(
            &paragraph.text,
            &paragraph.style,
            column_limit(&t, VIEWPORT),
        );
        let narrow = e.measure(
            &paragraph.text,
            &paragraph.style,
            column_limit(&t, Size::new(520.0, 720.0)),
        );
        assert!(width.line_count >= 2);
        assert!(
            narrow.line_count > width.line_count,
            "a narrower column must have more lines: {width:?} vs {narrow:?}"
        );
    }

    #[test]
    fn the_subtitle_is_limited_to_two_lines() {
        let mut e = engine();
        let t = theme();
        let sub = &arrange(&mut e, &t, VIEWPORT)[1];
        assert_eq!(sub.style.max_lines, Some(2));
        // A column this narrow needs more than two lines — so the remaining
        // lines really are truncated, rather than happening to fit.
        let narrow = column_limit(&t, Size::new(220.0, 720.0));
        let mut unlimited = sub.style.clone();
        unlimited.max_lines = None;
        assert!(e.measure(&sub.text, &unlimited, narrow).line_count > 2);

        let m = e.measure(&sub.text, &sub.style, narrow);
        assert_eq!(m.line_count, 2);
        assert!(m.overflowed, "the cut-off lines must be marked as overflow");
    }

    #[test]
    fn the_weight_scale_uses_a_single_variable_font() {
        let mut e = engine();
        let t = theme();
        let weight_value: Vec<FontWeight> = arrange(&mut e, &t, VIEWPORT)
            .iter()
            .filter(|b| {
                b.text.ends_with("400")
                    || b.text.ends_with("500")
                    || b.text.ends_with("600")
                    || b.text.ends_with("700")
            })
            .map(|b| b.style.weight)
            .collect();
        assert_eq!(
            weight_value,
            vec![
                FontWeight::REGULAR,
                FontWeight::MEDIUM,
                FontWeight::SEMIBOLD,
                FontWeight::BOLD
            ]
        );
        // A single font file for all of them.
        assert!(e.ui_family().is_some_and(|f| f.contains("Inter")));
    }

    #[test]
    fn the_scene_contains_a_panel_and_glyph_runs() {
        let mut e = engine();
        let t = theme();
        let s = scene(&mut e, &t, VIEWPORT);
        assert_eq!(s.clear_color(), t.color.background);

        let mut bounds = 0;
        let mut glyph = 0;
        let mut total_glyph = 0;
        for c in s.commands() {
            match c {
                Command::Quad(q) => {
                    bounds += 1;
                    assert_eq!(q.background, t.color.surface);
                }
                Command::GlyphRun(r) => {
                    glyph += 1;
                    total_glyph += r.len();
                    assert!(r.color == t.color.label || r.color == t.color.secondary_label);
                }
                Command::Shadow(_) => {}
                other => panic!("unexpected command: {other:?}"),
            }
        }
        assert_eq!(bounds, 1, "one panel");
        assert!(glyph >= 8, "one glyph run per text block: {glyph}");
        assert!(
            total_glyph > 100,
            "the specimen must be dense with text: {total_glyph}"
        );
        assert!(!e.glyphs().is_empty(), "the atlas is filled");
    }

    #[test]
    fn glyph_runs_are_inside_the_panel() {
        let mut e = engine();
        let t = theme();
        let panel = panel(&t, VIEWPORT);
        for c in scene(&mut e, &t, VIEWPORT).commands() {
            if let Command::GlyphRun(r) = c {
                let b = r.bounds().expect("the run is not empty");
                assert!(b.min_x() >= panel.min_x() - 2.0, "{b:?}");
                assert!(b.max_x() <= panel.max_x() + 2.0, "{b:?}");
                assert!(b.max_y() <= panel.max_y() + 2.0, "{b:?}");
            }
        }
    }

    #[test]
    fn the_second_frame_adds_no_new_glyphs() {
        // Proof the atlas really is a cache: drawing the same frame twice
        // rasterizes nothing more (§3.5 "render only when dirty" only means
        // something if repeating a frame really is cheap).
        let mut e = engine();
        let t = theme();
        scene(&mut e, &t, VIEWPORT);
        let after_frame_1 = e.glyphs().len();
        scene(&mut e, &t, VIEWPORT);
        assert_eq!(e.glyphs().len(), after_frame_1);
    }

    /// This page is rendered to an offscreen texture through **exactly the
    /// same** path as the window (pipeline, sRGB format, blending, glyph
    /// atlas), then its pixels are counted. This is what catches "the text
    /// never reached the GPU": every other test in this file stops on the CPU
    /// side and stays green even with a blank screen.
    #[test]
    fn the_text_specimen_is_really_drawn_on_the_gpu() {
        use silka_paint::Command;
        use silka_renderer::{Gpu, OffscreenTarget, Rgba8Image, SurfaceGeometry};

        const SCALE: f64 = 2.0;

        let Ok(gpu) = Gpu::headless() else {
            eprintln!("skipped: no GPU for headless rendering");
            return;
        };
        let mut e = engine();
        e.set_scale_factor(SCALE as f32);
        let t = theme();
        let mut target = OffscreenTarget::new(&gpu, SurfaceGeometry::from_logical(VIEWPORT, SCALE))
            .expect("target headless");

        // Sample area: the panel's interior, far enough from the border that
        // anti-aliased edges are not counted.
        let panel = panel(&t, VIEWPORT).deflate(silka_paint::Insets::all(2.0));
        let surface = t.color.surface;
        let count_up = |img: &Rgba8Image| {
            let f = |v: f32| (v as f64 * SCALE).round().max(0.0) as u32;
            let mut n = 0;
            for y in f(panel.min_y())..f(panel.max_y()).min(img.height()) {
                for x in f(panel.min_x())..f(panel.max_x()).min(img.width()) {
                    let p = img.pixel(x, y);
                    let far = |c: u8, token: f32| (c as f32 - token * 255.0).abs() > 30.0;
                    if far(p[0], surface.r) || far(p[1], surface.g) || far(p[2], surface.b) {
                        n += 1;
                    }
                }
            }
            n
        };

        let scene = scene(&mut e, &t, VIEWPORT);
        let run_count = scene
            .commands()
            .iter()
            .filter(|c| matches!(c, Command::GlyphRun(_)))
            .count();
        assert!(run_count >= 8);

        let with_text = target
            .render_with_glyphs(&gpu, &scene, &mut e)
            .expect("render the text page");
        let filled = count_up(&with_text);
        assert!(
            filled > 5_000,
            "the text page is nearly empty on screen: only {filled} non-surface pixels"
        );

        // Negative control: the same panel with no GlyphRun at all must yield
        // ZERO non-surface pixels over the same area.
        let mut without_text = Scene::new(t.color.background);
        let bounds = super::panel(&t, VIEWPORT);
        without_text.push_shadowed(
            Quad::new(bounds)
                .background(t.color.surface)
                .corners(t.corners(t.radius.lg).clamp_to(bounds.size))
                .border(t.space(0.25), t.color.separator),
            t.shadow.md,
        );
        let plain = target
            .render_with_glyphs(&gpu, &without_text, &mut e)
            .expect("rendering the plain panel failed");
        assert_eq!(
            count_up(&plain),
            0,
            "a plain panel already has non-surface pixels — the sample threshold is wrong"
        );
    }

    #[test]
    fn a_window_that_is_too_small_produces_no_negative_sizes() {
        let mut e = engine();
        let t = theme();
        for size in [Size::ZERO, Size::new(10.0, 10.0), Size::new(0.0, 720.0)] {
            let p = panel(&t, size);
            assert!(p.size.width >= 0.0 && p.size.height >= 0.0, "{size:?}");
            assert!(column_limit(&t, size).max_width >= 0.0, "{size:?}");
            // Must not panic.
            let _ = scene(&mut e, &t, size);
        }
    }
}
