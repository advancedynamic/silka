//! Headless **text** rasterization tests: do glyphs really reach the GPU?
//!
//! This patches the most expensive hole in the render path: `Command::GlyphRun`
//! used to be silently dropped by the backend, and not a single test could
//! catch it — every text test stopped on the CPU side (atlas filled, `GlyphRun`
//! built) and every GPU test only drew boxes. So what is proven here is the
//! **pixels**:
//!
//! 1. a scene containing text produces text pixels inside the text box;
//! 2. the same scene **without** the `GlyphRun` produces **zero** pixels in
//!    that box (a negative control — without it, any number could be coming
//!    from the background or a panel);
//! 3. a scene containing text rendered **without an atlas source** is zero too
//!    — proving those pixels really do come from the atlas and not by accident;
//! 4. text is drawn **above** the box preceding it, not painted over;
//! 5. its color comes from the draw command (a theme token), not from the
//!    atlas;
//! 6. on a 2× display glyphs really are rasterized at screen resolution.
//!
//! Everything uses the **bundled** font (`TextEngine::bundled_only`) so results
//! in CI do not depend on whichever fonts happen to be installed
//! (REKOMENDASI §9.5).
//!
//! Without a GPU adapter the tests are skipped with a message — a false failure
//! in CI costs far more than one absent test.

use silka_paint::{Color, Point, Quad, Rect, Scene, Size};
use silka_renderer::{Gpu, OffscreenTarget, Rgba8Image, SurfaceGeometry};
use silka_text::{TextConstraints, TextEngine, TextStyle};

/// A 320×120 point canvas — it fits one line of large text with a roomy margin.
const WIDTH: f32 = 320.0;
const HEIGHT: f32 = 120.0;
/// The top-left corner of the text block.
const ORIGIN: Point = Point::new(16.0, 24.0);
/// The test font size: large enough that the pixel count is well above noise.
const SIZE: f32 = 32.0;
const EXAMPLE: &str = "Good earth";

fn gpu() -> Option<Gpu> {
    match Gpu::headless() {
        Ok(gpu) => Some(gpu),
        Err(e) => {
            eprintln!("skipped: no GPU for headless rendering ({e})");
            None
        }
    }
}

fn canvas(gpu: &Gpu, scale: f64) -> OffscreenTarget {
    let geometry = SurfaceGeometry::from_logical(Size::new(WIDTH, HEIGHT), scale);
    OffscreenTarget::new(gpu, geometry).expect("failed to create the headless target")
}

fn engine(scale: f32) -> TextEngine {
    let mut e = TextEngine::bundled_only();
    e.set_scale_factor(scale);
    e
}

fn style() -> TextStyle {
    TextStyle::new().size(SIZE).single_line()
}

/// A scene holding one line of text, together with the logical box it occupies.
fn text_scene(engine: &mut TextEngine, color: Color) -> (Scene, Rect) {
    let mut scene = Scene::new(Color::BLACK);
    let layout = engine.layout(EXAMPLE, &style(), TextConstraints::UNBOUNDED);
    let run = engine.rasterize(&layout, ORIGIN, color);
    let bounds = run.bounds().expect("the text must have glyphs");
    scene.push(run);
    (scene, bounds)
}

/// Pixels within the logical box that are not background (background = solid
/// black).
///
/// The threshold of 24 leaves room for very faint anti-aliased edges, but sits
/// far below actual glyph coverage.
fn text_pixels(img: &Rgba8Image, bounds: Rect, scale: f64) -> usize {
    let mut n = 0;
    let (x0, y0, x1, y1) = physical_limit(bounds, scale, img);
    for y in y0..y1 {
        for x in x0..x1 {
            let p = img.pixel(x, y);
            if p[0] as u32 + p[1] as u32 + p[2] as u32 > 24 {
                n += 1;
            }
        }
    }
    n
}

fn physical_limit(bounds: Rect, scale: f64, img: &Rgba8Image) -> (u32, u32, u32, u32) {
    let f = |v: f32| (v as f64 * scale).round().max(0.0) as u32;
    (
        f(bounds.min_x()).min(img.width()),
        f(bounds.min_y()).min(img.height()),
        f(bounds.max_x()).min(img.width()),
        f(bounds.max_y()).min(img.height()),
    )
}

#[test]
fn text_really_produces_pixels_on_the_gpu() {
    let Some(gpu) = gpu() else { return };
    let mut engine = engine(1.0);
    let mut target = canvas(&gpu, 1.0);

    let (scene, bounds) = text_scene(&mut engine, Color::WHITE);
    let img = target
        .render_with_glyphs(&gpu, &scene, &mut engine)
        .expect("text render failed");

    let filled = text_pixels(&img, bounds, 1.0);
    let area = (bounds.size.width * bounds.size.height) as usize;
    assert!(
        filled > 200,
        "the text produced almost no pixels: {filled} out of an area of {area}"
    );
    // Text is not a solid block: most of its box stays background.
    assert!(
        filled < area * 3 / 4,
        "the text box was drawn solid ({filled} of {area}) — not glyphs"
    );
    // Outside the text box there must be nothing at all.
    assert_eq!(
        img.pixel(1, 1),
        [0, 0, 0, 255],
        "the background was stained too"
    );
}

#[test]
fn a_scene_without_a_glyph_run_yields_zero_text_pixels() {
    let Some(gpu) = gpu() else { return };
    let mut engine = engine(1.0);
    let mut target = canvas(&gpu, 1.0);

    // The box is taken from a scene that DOES contain text, then measured on a
    // scene containing nothing — the exact same area, and the result must be
    // zero.
    let (_, bounds) = text_scene(&mut engine, Color::WHITE);
    let empty = Scene::new(Color::BLACK);
    let img = target
        .render_with_glyphs(&gpu, &empty, &mut engine)
        .expect("empty render failed");

    assert_eq!(text_pixels(&img, bounds, 1.0), 0);
}

#[test]
fn without_an_atlas_source_text_never_appears() {
    let Some(gpu) = gpu() else { return };
    let mut engine = engine(1.0);
    let mut target = canvas(&gpu, 1.0);

    let (scene, bounds) = text_scene(&mut engine, Color::WHITE);
    // `render` without an atlas source: the glyph commands exist, the bitmaps
    // do not.
    let img = target.render(&gpu, &scene).expect("render failed");
    assert_eq!(
        text_pixels(&img, bounds, 1.0),
        0,
        "where did these text pixels come from? there should be no atlas at all"
    );
}

#[test]
fn text_is_drawn_on_top_of_the_box_before_it() {
    let Some(gpu) = gpu() else { return };
    let mut engine = engine(1.0);
    let mut target = canvas(&gpu, 1.0);

    // A solid white panel first, dark text after — if the draw order breaks,
    // the text is painted over and this box comes out uniformly white.
    let layout = engine.layout(EXAMPLE, &style(), TextConstraints::UNBOUNDED);
    let run = engine.rasterize(&layout, ORIGIN, Color::BLACK);
    let bounds = run.bounds().expect("the text must have glyphs");

    let mut scene = Scene::new(Color::BLACK);
    scene.push(Quad::new(Rect::new(0.0, 0.0, WIDTH, HEIGHT)).background(Color::WHITE));
    scene.push(run);

    let img = target
        .render_with_glyphs(&gpu, &scene, &mut engine)
        .expect("render failed");

    let (x0, y0, x1, y1) = physical_limit(bounds, 1.0, &img);
    let mut dark = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            if img.pixel(x, y)[0] < 128 {
                dark += 1;
            }
        }
    }
    assert!(
        dark > 200,
        "the text is covered by the panel: only {dark} dark pixels"
    );
    // Outside the text box the panel stays cleanly white.
    assert_eq!(img.pixel(1, 1), [255, 255, 255, 255]);
}

#[test]
fn the_text_color_comes_from_the_token_not_the_atlas() {
    let Some(gpu) = gpu() else { return };
    let mut engine = engine(1.0);
    let mut target = canvas(&gpu, 1.0);

    // Two colors, one atlas: the very same bitmap must serve both.
    let red = Color::hex(0xFF3B30);
    let (red_scene, bounds) = text_scene(&mut engine, red);
    let red_img = target
        .render_with_glyphs(&gpu, &red_scene, &mut engine)
        .expect("red render failed");
    let glyphs_after_frame_1 = engine.glyphs().len();

    let (white_scene, _) = text_scene(&mut engine, Color::WHITE);
    let white_img = target
        .render_with_glyphs(&gpu, &white_scene, &mut engine)
        .expect("white render failed");

    assert_eq!(
        engine.glyphs().len(),
        glyphs_after_frame_1,
        "changing the color must not rasterise the glyphs again"
    );

    let (x0, y0, x1, y1) = physical_limit(bounds, 1.0, &red_img);
    let mut red_pixels = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            let p = red_img.pixel(x, y);
            if p[0] > 128 {
                assert!(
                    p[0] > p[2] + 40,
                    "the text pixels are not as red as their token: {p:?}"
                );
                red_pixels += 1;
            }
        }
    }
    assert!(red_pixels > 100, "the red text was not drawn");
    assert_ne!(
        red_img.pixels(),
        white_img.pixels(),
        "the run color has no effect — the color must be locked somewhere else"
    );
}

#[test]
fn a_2x_screen_rasterises_text_at_screen_resolution() {
    let Some(gpu) = gpu() else { return };

    let mut one = engine(1.0);
    let mut target_1x = canvas(&gpu, 1.0);
    let (scene_1x, bounds) = text_scene(&mut one, Color::WHITE);
    let img_1x = target_1x
        .render_with_glyphs(&gpu, &scene_1x, &mut one)
        .expect("1x render failed");

    let mut two = engine(2.0);
    let mut target_2x = canvas(&gpu, 2.0);
    let (scene_2x, box_2x) = text_scene(&mut two, Color::WHITE);
    let img_2x = target_2x
        .render_with_glyphs(&gpu, &scene_2x, &mut two)
        .expect("2x render failed");

    assert_eq!(img_2x.width(), img_1x.width() * 2);
    // The logical box is nearly identical — what doubles is the pixels.
    assert!((box_2x.size.width - bounds.size.width).abs() < 2.0);

    let n1 = text_pixels(&img_1x, bounds, 1.0);
    let n2 = text_pixels(&img_2x, box_2x, 2.0);
    assert!(
        n2 > n1 * 2,
        "2x text is not more detailed: {n1} px at 1x, {n2} px at 2x"
    );

    // Crisp, not soft: glyphs at 2x still have a fully solid core.
    let (x0, y0, x1, y1) = physical_limit(box_2x, 2.0, &img_2x);
    let mut dense = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            if img_2x.pixel(x, y)[0] > 250 {
                dense += 1;
            }
        }
    }
    assert!(
        dense > 100,
        "no text pixel is truly solid at 2x ({dense}) — sampling is off the texel grid"
    );
}

#[test]
fn the_second_frame_uses_the_already_uploaded_atlas() {
    let Some(gpu) = gpu() else { return };
    let mut engine = engine(1.0);
    let mut target = canvas(&gpu, 1.0);

    let (scene, bounds) = text_scene(&mut engine, Color::WHITE);
    let frame1 = target
        .render_with_glyphs(&gpu, &scene, &mut engine)
        .expect("frame 1 failed");

    // After the first frame nothing is dirty any more: if the second frame is
    // still correct, the texture really did persist and was not re-uploaded.
    assert!(
        silka_paint::GlyphSource::take_dirty(&mut engine, silka_paint::GlyphFormat::Mask).is_none(),
        "the atlas is still marked dirty after the upload — it would be uploaded again every frame"
    );

    let frame2 = target
        .render_with_glyphs(&gpu, &scene, &mut engine)
        .expect("frame 2 failed");
    assert_eq!(frame1.pixels(), frame2.pixels());
    assert!(text_pixels(&frame2, bounds, 1.0) > 200);
}

#[test]
fn new_glyphs_in_the_next_frame_are_uploaded_too() {
    let Some(gpu) = gpu() else { return };
    let mut engine = engine(1.0);
    let mut target = canvas(&gpu, 1.0);

    // The first frame fills the atlas with one set of glyphs…
    let (scene_a, box_a) = text_scene(&mut engine, Color::WHITE);
    let img_a = target
        .render_with_glyphs(&gpu, &scene_a, &mut engine)
        .expect("frame A failed");
    assert!(text_pixels(&img_a, box_a, 1.0) > 200);

    // …the second frame uses characters that have never appeared before. If
    // the incremental upload picks the wrong rect, this new text comes out
    // blank.
    let mut scene_b = Scene::new(Color::BLACK);
    let layout = engine.layout("XYZ&#%", &style(), TextConstraints::UNBOUNDED);
    let run = engine.rasterize(&layout, ORIGIN, Color::WHITE);
    let box_b = run.bounds().expect("there are glyphs");
    scene_b.push(run);

    let img_b = target
        .render_with_glyphs(&gpu, &scene_b, &mut engine)
        .expect("frame B failed");
    assert!(
        text_pixels(&img_b, box_b, 1.0) > 200,
        "the new glyphs were not uploaded"
    );
}

/// A synthetic atlas that can be forced to change size — the "atlas fills up
/// and gets rebuilt" path happens too rarely with real fonts to rely on as a
/// test, even though it is exactly where the GPU texture must be recreated
/// **and** the bind group rebuilt.
struct HandmadeAtlas {
    size: u32,
    pixels: Vec<u8>,
    region: silka_paint::AtlasRegion,
    dirty: Option<silka_paint::AtlasRegion>,
}

impl HandmadeAtlas {
    fn new(size: u32, region: silka_paint::AtlasRegion) -> Self {
        let mut pixels = vec![0u8; (size * size) as usize];
        for y in region.y..region.max_y() {
            for x in region.x..region.max_x() {
                pixels[(y * size + x) as usize] = 0xFF;
            }
        }
        Self {
            size,
            pixels,
            region,
            dirty: Some(region),
        }
    }
}

impl silka_paint::GlyphSource for HandmadeAtlas {
    fn atlas_size(&self, format: silka_paint::GlyphFormat) -> u32 {
        match format {
            silka_paint::GlyphFormat::Mask => self.size,
            silka_paint::GlyphFormat::Color => 0,
        }
    }

    fn atlas_pixels(&self, format: silka_paint::GlyphFormat) -> &[u8] {
        match format {
            silka_paint::GlyphFormat::Mask => &self.pixels,
            silka_paint::GlyphFormat::Color => &[],
        }
    }

    fn take_dirty(&mut self, format: silka_paint::GlyphFormat) -> Option<silka_paint::AtlasRegion> {
        match format {
            silka_paint::GlyphFormat::Mask => self.dirty.take(),
            silka_paint::GlyphFormat::Color => None,
        }
    }

    fn placement(&self, _image: silka_paint::GlyphImageId) -> Option<silka_paint::GlyphPlacement> {
        Some(silka_paint::GlyphPlacement::new(
            silka_paint::GlyphFormat::Mask,
            self.region,
        ))
    }
}

#[test]
fn the_texture_is_recreated_when_the_atlas_changes_size() {
    use silka_paint::{AtlasRegion, Glyph, GlyphImageId, GlyphRun};

    let Some(gpu) = gpu() else { return };
    let mut target = canvas(&gpu, 1.0);

    let bounds = Rect::new(10.0, 10.0, 8.0, 8.0);
    let mut scene = Scene::new(Color::BLACK);
    let mut run = GlyphRun::new(Color::WHITE);
    run.push(Glyph::new(GlyphImageId::from_raw(1), bounds));
    scene.push(run);

    // A small atlas first…
    let mut atlas = HandmadeAtlas::new(16, AtlasRegion::new(0, 0, 8, 8));
    let small = target
        .render_with_glyphs(&gpu, &scene, &mut atlas)
        .expect("small atlas render failed");
    assert_eq!(small.pixel(12, 12), [255, 255, 255, 255]);

    // …then the atlas is rebuilt larger, with the glyph somewhere else. If the
    // texture/bind group are not updated too, this box comes out black.
    let mut atlas = HandmadeAtlas::new(64, AtlasRegion::new(32, 40, 8, 8));
    let large = target
        .render_with_glyphs(&gpu, &scene, &mut atlas)
        .expect("large atlas render failed");
    assert_eq!(large.pixel(12, 12), [255, 255, 255, 255]);
    assert_eq!(
        large.pixel(1, 1),
        [0, 0, 0, 255],
        "the background stays background"
    );
}

#[test]
fn a_growing_atlas_does_not_make_text_vanish() {
    let Some(gpu) = gpu() else { return };
    let mut engine = engine(1.0);
    let mut target = canvas(&gpu, 1.0);

    // Many different font sizes = many bitmaps = the atlas is forced to grow.
    // What is being tested: after the texture is recreated, the bind group is
    // rebuilt too and the contents are uploaded in full — otherwise text
    // vanishes without an error.
    let initial_size = engine.glyphs().mask_atlas().size();
    for i in 0..48 {
        let style = TextStyle::new().size(8.0 + i as f32 * 1.5).single_line();
        let layout = engine.layout(
            "Measuring the atlas until full",
            &style,
            TextConstraints::UNBOUNDED,
        );
        let _ = engine.rasterize(&layout, ORIGIN, Color::WHITE);
    }
    let grown = engine.glyphs().mask_atlas().size() > initial_size;

    let (scene, bounds) = text_scene(&mut engine, Color::WHITE);
    let img = target
        .render_with_glyphs(&gpu, &scene, &mut engine)
        .expect("render after the atlas grew failed");
    assert!(
        text_pixels(&img, bounds, 1.0) > 200,
        "the text vanished with the atlas {} (size {} → {})",
        if grown { "grown" } else { "unchanged" },
        initial_size,
        engine.glyphs().mask_atlas().size()
    );
}
