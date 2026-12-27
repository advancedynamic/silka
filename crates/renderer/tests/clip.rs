//! **Pixel** tests for `Command::PushClip`/`PopClip`: does what gets clipped
//! really disappear on the GPU?
//!
//! Before this milestone the backend silently ignored clip pairs, and not a
//! single test could catch it: the paint pass already discards commands that
//! fall **entirely** outside the clip, so every CPU-side test passed while
//! **partially** clipped content still drew in full on screen. That is exactly
//! the kind of bug users see as scroll views, lists, and tables leaking out of
//! their viewport.
//!
//! So what is proven here is the pixels, not the structure:
//!
//! 1. a box far larger than the clip leaves pixels only **inside** the clip
//!    rect — and **zero** outside it, even though the quad's geometry extends
//!    well past;
//! 2. text split by a clip loses its bottom half, while the unclipped control
//!    shows that half really is there;
//! 3. after `PopClip` the next drawing is unclipped again;
//! 4. nested clips produce the correct intersection **and** restore the parent
//!    rect after the pop;
//! 5. a clip outside the surface causes neither a panic nor a wgpu validation
//!    error.
//!
//! Without a GPU adapter the tests are skipped with a message — a false failure
//! in CI costs far more than one absent test.

use silka_paint::{Color, Command, Point, Quad, Rect, Scene, Size};
use silka_renderer::{Gpu, OffscreenTarget, Rgba8Image, SurfaceGeometry};
use silka_text::{TextConstraints, TextEngine, TextStyle};

/// A 128×128 point canvas — roomy enough for nested clips without touching the
/// edges.
const SIDE: f32 = 128.0;

const BACKGROUND: [u8; 4] = [0, 0, 0, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];
const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];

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
    let geometry = SurfaceGeometry::from_logical(Size::new(SIDE, SIDE), scale);
    OffscreenTarget::new(gpu, geometry).expect("failed to create the headless target")
}

/// A plain box with no rounded corners: its edges are straight, so every pixel
/// inside is fully covered and can be counted exactly.
fn bounds(rect: Rect, color: Color) -> Quad {
    Quad::new(rect).background(color)
}

/// A box larger than the canvas on every side — its geometry is guaranteed to
/// overflow any clip these tests use.
///
/// The margin keeps the box's own anti-aliased edge off the canvas. Coverage
/// there comes from screen-space derivatives, which a software rasteriser may
/// round differently, and these tests count what the clip leaves, not that.
fn whole_canvas(color: Color) -> Quad {
    const MARGIN: f32 = 8.0;
    let side = SIDE + 2.0 * MARGIN;
    bounds(Rect::new(-MARGIN, -MARGIN, side, side), color)
}

fn count(img: &Rgba8Image, color: [u8; 4]) -> usize {
    img.pixels().chunks(4).filter(|p| *p == color).count()
}

#[test]
fn a_large_box_in_a_small_clip_leaves_only_the_clip_content() {
    let Some(gpu) = gpu() else { return };
    let mut target = canvas(&gpu, 1.0);

    // A 48×48 clip in the center; the box is 128×128 — nearly seven times the
    // area.
    let clip = Rect::new(32.0, 32.0, 48.0, 48.0);
    let mut scene = Scene::new(Color::BLACK);
    scene.push(Command::PushClip(clip));
    scene.push(whole_canvas(Color::WHITE));
    scene.push(Command::PopClip);

    let img = target.render(&gpu, &scene).expect("render failed");

    // Inside: fully filled, including the pixels right on the clip edge.
    assert_eq!(img.pixel(56, 56), WHITE, "the middle of the clip is empty");
    assert_eq!(
        img.pixel(32, 32),
        WHITE,
        "the top-left corner pixel of the clip was eaten"
    );
    assert_eq!(
        img.pixel(79, 79),
        WHITE,
        "the bottom-right corner pixel of the clip was eaten"
    );

    // Outside: ZERO, even though the quad covers the whole canvas.
    assert_eq!(
        img.pixel(31, 56),
        BACKGROUND,
        "leaked to the left of the clip"
    );
    assert_eq!(
        img.pixel(80, 56),
        BACKGROUND,
        "leaked to the right of the clip"
    );
    assert_eq!(img.pixel(56, 31), BACKGROUND, "leaked above the clip");
    assert_eq!(img.pixel(56, 80), BACKGROUND, "leaked below the clip");
    assert_eq!(img.pixel(0, 0), BACKGROUND);
    assert_eq!(img.pixel(127, 127), BACKGROUND);

    // And the count is exactly the clip's area — not the canvas's.
    assert_eq!(
        count(&img, WHITE),
        48 * 48,
        "the filled area must be exactly the clip area"
    );
}

#[test]
fn the_clip_is_converted_to_physical_pixels_at_2x() {
    let Some(gpu) = gpu() else { return };
    let mut target = canvas(&gpu, 2.0);

    // The same clip in LOGICAL POINTS must cover four times as many physical
    // pixels on a 2× display — this is the `SurfaceGeometry` conversion path.
    let clip = Rect::new(32.0, 32.0, 48.0, 48.0);
    let mut scene = Scene::new(Color::BLACK);
    scene.push(Command::PushClip(clip));
    scene.push(whole_canvas(Color::WHITE));
    scene.push(Command::PopClip);

    let img = target.render(&gpu, &scene).expect("render failed");
    assert_eq!(img.width(), 256);
    assert_eq!(count(&img, WHITE), 96 * 96);
    assert_eq!(img.pixel(64, 64), WHITE, "the physical clip edge was eaten");
    assert_eq!(
        img.pixel(63, 64),
        BACKGROUND,
        "leaked one pixel to the left"
    );
    assert_eq!(img.pixel(159, 159), WHITE);
    assert_eq!(img.pixel(160, 160), BACKGROUND);
}

#[test]
fn text_split_by_a_clip_loses_its_lower_half() {
    let Some(gpu) = gpu() else { return };
    let mut engine = TextEngine::bundled_only();
    engine.set_scale_factor(1.0);
    let mut target = canvas(&gpu, 1.0);

    let style = TextStyle::new().size(40.0).single_line();
    let layout = engine.layout("Good", &style, TextConstraints::UNBOUNDED);
    let run = engine.rasterize(&layout, Point::new(12.0, 24.0), Color::WHITE);
    let text_box = run.bounds().expect("the text must have glyphs");

    // Split exactly through the middle of the text box, on a whole-pixel
    // boundary so the scissor's outward rounding does not blur what is being
    // tested.
    let split_y = ((text_box.min_y() + text_box.max_y()) * 0.5).ceil();
    let top = Rect::new(0.0, 0.0, SIDE, split_y);

    let count_rows = |img: &Rgba8Image, y0: u32, y1: u32| {
        let mut n = 0;
        for y in y0..y1 {
            for x in 0..img.width() {
                let p = img.pixel(x, y);
                if p[0] as u32 + p[1] as u32 + p[2] as u32 > 24 {
                    n += 1;
                }
            }
        }
        n
    };

    let bottom_y = split_y as u32;
    let end_y = (text_box.max_y().ceil() as u32).min(SIDE as u32);

    // Control: without a clip, the bottom half really does contain text pixels.
    let mut without_clip = Scene::new(Color::BLACK);
    without_clip.push(run.clone());
    let img = target
        .render_with_glyphs(&gpu, &without_clip, &mut engine)
        .expect("text render failed");
    let bottom_whole = count_rows(&img, bottom_y, end_y);
    let top_whole = count_rows(&img, 0, bottom_y);
    assert!(
        bottom_whole > 50 && top_whole > 50,
        "invalid control: top {top_whole}, bottom {bottom_whole}"
    );

    // With the clip: the top rows survive, the bottom rows vanish completely.
    let mut with_clip = Scene::new(Color::BLACK);
    with_clip.push(Command::PushClip(top));
    with_clip.push(run);
    with_clip.push(Command::PopClip);
    let img = target
        .render_with_glyphs(&gpu, &with_clip, &mut engine)
        .expect("text render failed");

    assert_eq!(
        count_rows(&img, bottom_y, end_y),
        0,
        "the lower half of the text leaked out of the clip"
    );
    let top_clipped = count_rows(&img, 0, bottom_y);
    assert_eq!(
        top_clipped, top_whole,
        "the upper half of the text was eaten by the clip"
    );
}

#[test]
fn after_a_clip_pop_the_next_drawing_is_not_cut() {
    let Some(gpu) = gpu() else { return };
    let mut target = canvas(&gpu, 1.0);

    let clip = Rect::new(0.0, 0.0, 32.0, 32.0);
    let outer = Rect::new(64.0, 64.0, 56.0, 56.0);
    let mut scene = Scene::new(Color::BLACK);
    scene.push(Command::PushClip(clip));
    scene.push(whole_canvas(Color::WHITE));
    scene.push(Command::PopClip);
    scene.push(bounds(outer, Color::WHITE));

    let img = target.render(&gpu, &scene).expect("render failed");

    assert_eq!(img.pixel(16, 16), WHITE, "the clip content is missing");
    assert_eq!(img.pixel(40, 16), BACKGROUND, "the clip content leaked");
    // The box after PopClip draws in full, far outside that earlier clip rect.
    assert_eq!(
        img.pixel(70, 70),
        WHITE,
        "the drawing after PopClip was cut too"
    );
    assert_eq!(
        img.pixel(118, 118),
        WHITE,
        "the far side of the second box was cut too"
    );
    assert_eq!(img.pixel(123, 123), BACKGROUND);

    // The total area: the first box is exactly the clip's area (a hard scissor
    // edge), the second roughly its own (its SDF edge is anti-aliased, so its
    // four corners do not count as solid white).
    let filled = count(&img, WHITE);
    assert!(
        (32 * 32 + 55 * 55..=32 * 32 + 56 * 56).contains(&filled),
        "one of the two boxes was not drawn as it should be: {filled}"
    );
}

#[test]
fn a_nested_clip_intersects_and_restores_the_parent_box() {
    let Some(gpu) = gpu() else { return };
    let mut target = canvas(&gpu, 1.0);

    // `silka-core` sends rects that are ALREADY intersected: `inner` below is
    // the result of outer ∩ inner viewport, not the inner viewport as-is.
    let outer = Rect::new(16.0, 16.0, 96.0, 96.0); // 16..112
    let inner = Rect::new(48.0, 48.0, 32.0, 32.0); // 48..80

    let mut scene = Scene::new(Color::BLACK);
    scene.push(Command::PushClip(outer));
    scene.push(whole_canvas(Color::hex(0x0000FF)));
    scene.push(Command::PushClip(inner));
    scene.push(whole_canvas(Color::hex(0xFF0000)));
    scene.push(Command::PopClip);
    // A band lying entirely OUTSIDE the inner clip: if the clip stack were not
    // restored, this band would disappear completely.
    scene.push(bounds(
        Rect::new(0.0, 100.0, SIDE, 28.0),
        Color::hex(0x00FF00),
    ));
    scene.push(Command::PopClip);

    let img = target.render(&gpu, &scene).expect("render failed");

    // The inner clip's intersection: red covering exactly `inner`.
    assert_eq!(img.pixel(64, 64), RED, "the inner clip content is missing");
    assert_eq!(img.pixel(48, 48), RED);
    assert_eq!(img.pixel(47, 64), BLUE, "the inner clip leaked to the left");
    assert_eq!(
        img.pixel(80, 64),
        BLUE,
        "the inner clip leaked to the right"
    );
    assert_eq!(count(&img, RED), 32 * 32);

    // The outer clip still applies to everything outside the inner one.
    assert_eq!(img.pixel(20, 20), BLUE);
    assert_eq!(
        img.pixel(15, 20),
        BACKGROUND,
        "the outer clip leaked to the left"
    );
    assert_eq!(
        img.pixel(112, 20),
        BACKGROUND,
        "the outer clip leaked to the right"
    );
    assert_eq!(
        img.pixel(64, 15),
        BACKGROUND,
        "the outer clip leaked upwards"
    );

    // After the pop what applies is the PARENT rect — not the inner one, and
    // not "no clipping" either.
    assert_eq!(
        img.pixel(64, 105),
        GREEN,
        "the band is missing: the inner clip is still active"
    );
    assert_eq!(
        img.pixel(15, 105),
        BACKGROUND,
        "the band leaked out of the parent clip"
    );
    assert_eq!(
        img.pixel(112, 105),
        BACKGROUND,
        "the band leaked out of the parent clip"
    );
    assert_eq!(
        img.pixel(64, 112),
        BACKGROUND,
        "the band leaked below the parent clip"
    );
    assert_eq!(count(&img, GREEN), 96 * 12);

    // Blue = the whole outer clip minus the red and the green. The row touching
    // the band is left out: the band's anti-aliased edge may tint it by a level
    // on a software rasteriser.
    let mut off = Vec::new();
    for y in (16..99).chain(112..128) {
        for x in 0..128 {
            let expected = if !(16..112).contains(&x) || y >= 112 {
                BACKGROUND
            } else if (48..80).contains(&x) && (48..80).contains(&y) {
                RED
            } else {
                BLUE
            };
            if img.pixel(x, y) != expected {
                off.push((x, y, img.pixel(x, y)));
            }
        }
    }
    assert!(off.is_empty(), "{} pixels are off: {off:?}", off.len());
}

#[test]
fn an_off_surface_clip_causes_no_panic_or_validation_error() {
    let Some(gpu) = gpu() else { return };
    let mut target = canvas(&gpu, 1.0);

    // Entirely past the bottom-right of the surface, entirely past its
    // top-left, extremely far away, and extreme in size — all must be safe.
    for clip in [
        Rect::new(500.0, 500.0, 100.0, 100.0),
        Rect::new(-300.0, -300.0, 100.0, 100.0),
        Rect::new(SIDE, 0.0, 10.0, 10.0),
        Rect::new(0.0, 0.0, 1.0e9, 1.0e9),
        Rect::new(-1.0e9, -1.0e9, 5.0e8, 5.0e8),
    ] {
        let mut scene = Scene::new(Color::BLACK);
        scene.push(Command::PushClip(clip));
        scene.push(whole_canvas(Color::WHITE));
        scene.push(Command::PopClip);
        let img = target.render(&gpu, &scene).expect("render failed");

        let filled = count(&img, WHITE);
        if clip.min_x() <= 0.0 && clip.max_x() >= SIDE {
            assert_eq!(filled, (SIDE * SIDE) as usize, "giant clip: {clip:?}");
        } else {
            assert_eq!(
                filled, 0,
                "a clip outside the surface still draws: {clip:?}"
            );
        }
    }
}

#[test]
fn a_clip_half_off_the_surface_is_clamped_not_dropped() {
    let Some(gpu) = gpu() else { return };
    let mut target = canvas(&gpu, 1.0);

    // The clip's top-left corner lies outside the surface — clamped correctly,
    // what remains is 0..32, and there is no validation error.
    let mut scene = Scene::new(Color::BLACK);
    scene.push(Command::PushClip(Rect::new(-32.0, -32.0, 64.0, 64.0)));
    scene.push(whole_canvas(Color::WHITE));
    scene.push(Command::PopClip);

    let img = target.render(&gpu, &scene).expect("render failed");
    assert_eq!(img.pixel(0, 0), WHITE);
    assert_eq!(img.pixel(31, 31), WHITE);
    assert_eq!(img.pixel(32, 31), BACKGROUND);
    assert_eq!(count(&img, WHITE), 32 * 32);
}

#[test]
fn an_empty_clip_draws_nothing() {
    let Some(gpu) = gpu() else { return };
    let mut target = canvas(&gpu, 1.0);

    // A viewport collapsed to zero (e.g. a scroll view with zero height).
    for clip in [
        Rect::new(32.0, 32.0, 0.0, 48.0),
        Rect::new(32.0, 32.0, 48.0, 0.0),
        Rect::new(32.0, 32.0, -48.0, -48.0),
    ] {
        let mut scene = Scene::new(Color::BLACK);
        scene.push(Command::PushClip(clip));
        scene.push(whole_canvas(Color::WHITE));
        scene.push(Command::PopClip);
        let img = target.render(&gpu, &scene).expect("render failed");
        assert_eq!(count(&img, WHITE), 0, "empty clip: {clip:?}");
    }
}

#[test]
fn the_next_frame_does_not_inherit_the_previous_frame_clip() {
    let Some(gpu) = gpu() else { return };
    let mut target = canvas(&gpu, 1.0);

    // The same target is reused: the scissor is render pass state, so this is
    // what proves it does not bleed into the next frame.
    let mut clipped = Scene::new(Color::BLACK);
    clipped.push(Command::PushClip(Rect::new(0.0, 0.0, 16.0, 16.0)));
    clipped.push(whole_canvas(Color::WHITE));
    clipped.push(Command::PopClip);
    let img = target.render(&gpu, &clipped).expect("render failed");
    assert_eq!(count(&img, WHITE), 16 * 16);

    let mut whole = Scene::new(Color::BLACK);
    whole.push(whole_canvas(Color::WHITE));
    let img = target.render(&gpu, &whole).expect("render failed");
    assert_eq!(
        count(&img, WHITE),
        (SIDE * SIDE) as usize,
        "the next frame is still cut by the previous frame's clip"
    );
}
