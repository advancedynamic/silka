//! **Pixel** tests for the four commands that unblocked the component
//! catalogue: stroke, transform, image, and layer.
//!
//! Structure tests live next to the code that builds the instances (`instance.rs`
//! is full of them, and they need no GPU). What can only be proven here is that
//! the shader really rasterises what those instances describe — the same gap
//! `clips.rs` exists to close for clipping:
//!
//! 1. a **stroke** produces a line of the requested width, and a diagonal one is
//!    not thinner than a horizontal one (the bug the old column rasteriser had);
//! 2. a **round cap** really reaches past its endpoint, and a butt cap does not;
//! 3. a **transform** moves the pixels of a whole subtree, not just its geometry;
//! 4. an **image** shows its own texels, and a coverage mask takes the tint from
//!    its command rather than from the atlas;
//! 5. a **layer** applies group opacity, and a blurred layer bleeds colour beyond
//!    the shape that was drawn into it.
//!
//! Without a GPU adapter the tests are skipped with a message — a false failure
//! in CI costs far more than one absent test.

use silka_paint::{
    Color, ImageAtlas, ImageQuad, Layer, LineCap, LineJoin, NoGlyphs, Point, Quad, Rect, Scene,
    Size, Stroke, Transform,
};
use silka_renderer::{Gpu, OffscreenTarget, Rgba8Image, SurfaceGeometry};

/// A 64×64 point canvas at 1× — logical points and physical pixels coincide, so
/// every assertion below can name the pixel it means.
const SIDE: f32 = 64.0;

fn gpu() -> Option<Gpu> {
    match Gpu::headless() {
        Ok(gpu) => Some(gpu),
        Err(e) => {
            eprintln!("skipped: no GPU for headless rendering ({e})");
            None
        }
    }
}

fn canvas(gpu: &Gpu) -> OffscreenTarget {
    OffscreenTarget::new(
        gpu,
        SurfaceGeometry::from_logical(Size::new(SIDE, SIDE), 1.0),
    )
    .expect("failed to create the headless target")
}

fn render(gpu: &Gpu, scene: &Scene) -> Rgba8Image {
    canvas(gpu).render(gpu, scene).expect("render failed")
}

fn render_with_image(gpu: &Gpu, scene: &Scene, atlas: &mut ImageAtlas) -> Rgba8Image {
    canvas(gpu)
        .render_with_sources(gpu, scene, &mut NoGlyphs, atlas)
        .expect("render failed")
}

/// True when a pixel is clearly lit rather than background or a faint AA edge.
fn lit(img: &Rgba8Image, x: u32, y: u32) -> bool {
    img.pixel(x, y)[0] > 128
}

/// How many lit pixels a vertical column holds — the thickness of a line as the
/// screen actually shows it.
fn column_thickness(img: &Rgba8Image, x: u32) -> u32 {
    (0..img.height()).filter(|y| lit(img, x, *y)).count() as u32
}

fn black_scene() -> Scene {
    Scene::new(Color::BLACK)
}

/// One sRGB-encoded channel byte as linear light — the space the sampler blends
/// in, and so the only space where a blend tolerance means anything.
fn linear(v: u8) -> f32 {
    let c = v as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

// ---------------------------------------------------------------------------
// Stroke
// ---------------------------------------------------------------------------

#[test]
fn a_stroke_draws_a_line_of_the_requested_width() {
    let Some(gpu) = gpu() else { return };
    let mut s = black_scene();
    s.push(Stroke::line(
        Point::new(8.0, 32.0),
        Point::new(56.0, 32.0),
        Color::WHITE,
        6.0,
    ));
    let img = render(&gpu, &s);

    // The centre of the line is lit, and its thickness is the width asked for
    // (± one pixel of anti-aliasing at each edge).
    assert!(lit(&img, 32, 32), "the line was not drawn at all");
    let thickness = column_thickness(&img, 32);
    assert!(
        (5..=7).contains(&thickness),
        "thickness is {thickness}, should be 6"
    );
    // Well away from the line there is nothing at all.
    assert_eq!(img.pixel(32, 8), [0, 0, 0, 255]);
    assert_eq!(img.pixel(4, 32), [0, 0, 0, 255], "before the left end");
}

#[test]
fn a_diagonal_segment_is_no_thinner_than_a_flat_one() {
    // The exact bug the column rasteriser had: a diagonal drawn as one box per
    // pixel column thins out unless its height is corrected by √(1+m²). A capsule
    // has the right thickness by construction.
    let Some(gpu) = gpu() else { return };

    let mut flat = black_scene();
    flat.push(Stroke::line(
        Point::new(8.0, 32.0),
        Point::new(56.0, 32.0),
        Color::WHITE,
        6.0,
    ));
    let mut diagonal = black_scene();
    diagonal.push(Stroke::line(
        Point::new(8.0, 8.0),
        Point::new(56.0, 56.0),
        Color::WHITE,
        6.0,
    ));

    let a = column_thickness(&render(&gpu, &flat), 32);
    let b = column_thickness(&render(&gpu, &diagonal), 32);
    // A 45° line covers √2 times more rows for the same perpendicular width.
    assert!(b >= a, "diagonal {b} is thinner than flat {a}");
    assert!(b <= a * 2, "diagonal {b} is far too thick (flat {a})");
}

#[test]
fn a_round_cap_passes_its_end_and_a_flat_cap_does_not() {
    let Some(gpu) = gpu() else { return };
    let line = |cap: LineCap| {
        let mut s = black_scene();
        s.push(
            Stroke::line(
                Point::new(20.0, 32.0),
                Point::new(44.0, 32.0),
                Color::WHITE,
                8.0,
            )
            .cap(cap),
        );
        render(&gpu, &s)
    };

    let round = line(LineCap::Round);
    let flat = line(LineCap::Butt);
    // Two points past the endpoint: inside a round cap (radius 4), outside a
    // butt cap.
    assert!(lit(&round, 46, 32), "the round cap is not rounded");
    assert!(!lit(&flat, 46, 32), "the flat cap got longer instead");
    // Both are lit well inside the segment.
    assert!(lit(&round, 32, 32) && lit(&flat, 32, 32));
}

#[test]
fn a_polyline_is_connected_at_its_vertices() {
    // A notch at a join is the classic artefact of drawing segments separately;
    // the round join dot is what fills the wedge.
    let Some(gpu) = gpu() else { return };
    let mut s = black_scene();
    let mut line = Stroke::new(Color::WHITE, 6.0)
        .cap(LineCap::Butt)
        .join(LineJoin::Round);
    line.extend([
        Point::new(8.0, 48.0),
        Point::new(32.0, 16.0),
        Point::new(56.0, 48.0),
    ]);
    s.push(line);
    let img = render(&gpu, &s);

    // The apex itself is covered — that is the join.
    assert!(lit(&img, 32, 17), "the join has a hole at its peak");
    // And both arms are drawn.
    assert!(lit(&img, 20, 32));
    assert!(lit(&img, 44, 32));
}

// ---------------------------------------------------------------------------
// Transform
// ---------------------------------------------------------------------------

#[test]
fn a_transform_moves_pixels_not_just_geometry() {
    let Some(gpu) = gpu() else { return };
    let bounds = Rect::new(16.0, 16.0, 32.0, 32.0);

    let mut as_is = black_scene();
    as_is.push(Quad::new(bounds).background(Color::WHITE));
    let full = render(&gpu, &as_is);
    assert!(lit(&full, 20, 20), "control: the full box covers (20,20)");

    let mut shrinking = black_scene();
    shrinking.with_transform(Transform::scale_around(bounds.center(), 0.5, 0.5), |s| {
        s.push(Quad::new(bounds).background(Color::WHITE));
    });
    let small = render(&gpu, &shrinking);

    // The centre stays put — that is what "around the centre" means…
    assert!(lit(&small, 32, 32));
    // …and the corner the full-size box covered is now background.
    assert!(
        !lit(&small, 20, 20),
        "the transform has no effect on the pixels"
    );
    // The scaled box covers 24..40, so its own corner is lit.
    assert!(lit(&small, 26, 26));
}

#[test]
fn rotation_tilts_the_box() {
    let Some(gpu) = gpu() else { return };
    let bounds = Rect::new(24.0, 28.0, 16.0, 8.0);
    let mut s = black_scene();
    s.with_transform(
        Transform::rotate_around(bounds.center(), core::f32::consts::FRAC_PI_2),
        |s| {
            s.push(Quad::new(bounds).background(Color::WHITE));
        },
    );
    let img = render(&gpu, &s);
    // A quarter turn swaps the box's axes: what was wide is now tall.
    assert!(
        lit(&img, 32, 26),
        "did not rotate: top and bottom are empty"
    );
    assert!(
        !lit(&img, 22, 32),
        "did not rotate: left and right are still filled"
    );
}

// ---------------------------------------------------------------------------
// Image
// ---------------------------------------------------------------------------

#[test]
fn an_image_shows_its_own_texels() {
    let Some(gpu) = gpu() else { return };
    // A 2×2 bitmap: red, green / blue, white.
    let mut atlas = ImageAtlas::new();
    #[rustfmt::skip]
    let pixels: [u8; 16] = [
        255, 0, 0, 255,   0, 255, 0, 255,
        0, 0, 255, 255,   255, 255, 255, 255,
    ];
    let id = atlas
        .insert_rgba(2, 2, &pixels)
        .expect("goes into the atlas");

    let mut s = black_scene();
    s.push(ImageQuad::new(Rect::new(0.0, 0.0, 32.0, 32.0), id));
    let img = render_with_image(&gpu, &s, &mut atlas);

    // Sampled a quarter and three quarters across, as near the texel centres as
    // whole pixels allow: a pixel centre sits half a pixel off, which is 1/32 of
    // a texel here, so bilinear filtering still blends in a few per cent of each
    // neighbour.
    //
    // The comparison happens in **linear light**, because that is the space the
    // sampler blends in and the readback is sRGB-encoded. The encoding is at its
    // steepest near black: 3% of linear light comes back as 49/255, so a
    // tolerance stated in encoded bytes would have to be ~50 wide — wide enough
    // to accept a genuinely wrong texel. In linear light the same blend is a
    // budget of a few per cent, which is what this test actually means.
    let near = |a: [u8; 4], b: [u8; 3]| (0..3).all(|i| (linear(a[i]) - linear(b[i])).abs() <= 0.08);
    assert!(near(img.pixel(8, 8), [255, 0, 0]), "{:?}", img.pixel(8, 8));
    assert!(
        near(img.pixel(24, 8), [0, 255, 0]),
        "{:?}",
        img.pixel(24, 8)
    );
    assert!(
        near(img.pixel(8, 24), [0, 0, 255]),
        "{:?}",
        img.pixel(8, 24)
    );
    // Outside the destination box nothing is drawn.
    assert_eq!(img.pixel(48, 48), [0, 0, 0, 255]);
}

#[test]
fn a_monochrome_icon_is_colored_by_its_token() {
    // The reason an icon lives in the same atlas as a photograph: its entry is
    // coverage, and the command's tint is what colours it — so one bitmap serves
    // every token.
    let Some(gpu) = gpu() else { return };
    let mut atlas = ImageAtlas::new();
    let id = atlas
        .insert_mask(1, 1, &[255])
        .expect("goes into the atlas");

    let blue = Color::hex(0x0A84FF);
    let mut s = black_scene();
    s.push(ImageQuad::new(Rect::new(16.0, 16.0, 32.0, 32.0), id).tint(blue));
    let img = render_with_image(&gpu, &s, &mut atlas);

    let p = img.pixel(32, 32);
    assert!(p[2] > 200, "the icon does not have the token color: {p:?}");
    assert!(p[0] < 80, "the icon does not have the token color: {p:?}");
}

#[test]
fn image_corners_cut_the_bitmap() {
    // What makes an avatar a circle: the same superellipse that rounds a box,
    // applied as a mask over the bitmap.
    let Some(gpu) = gpu() else { return };
    let mut atlas = ImageAtlas::new();
    let id = atlas
        .insert_mask(1, 1, &[255])
        .expect("goes into the atlas");

    let bounds = Rect::new(16.0, 16.0, 32.0, 32.0);
    let mut s = black_scene();
    s.push(
        ImageQuad::new(bounds, id)
            .tint(Color::WHITE)
            // radius_full on a square box = a circle.
            .corners(silka_paint::Corners::uniform(
                9999.0,
                silka_paint::CornerStyle::Arc,
            ))
            .normalized(),
    );
    let img = render_with_image(&gpu, &s, &mut atlas);

    assert!(lit(&img, 32, 32), "the middle must be filled");
    assert!(
        !lit(&img, 17, 17),
        "the corner must be cut by the round mask"
    );
}

// ---------------------------------------------------------------------------
// Layer
// ---------------------------------------------------------------------------

#[test]
fn a_layer_applies_group_opacity() {
    let Some(gpu) = gpu() else { return };
    let bounds = Rect::new(16.0, 16.0, 32.0, 32.0);

    let mut s = black_scene();
    s.with_layer(Layer::new(bounds).opacity(0.5), |s| {
        s.push(Quad::new(bounds).background(Color::WHITE));
    });
    let img = render(&gpu, &s);

    let p = img.pixel(32, 32);
    assert!(p[0] > 40 && p[0] < 250, "not half transparent: {p:?}");
    assert_eq!(p[0], p[1], "must stay a neutral gray: {p:?}");
    assert_eq!(p[1], p[2], "must stay a neutral gray: {p:?}");
    // Outside the layer bounds nothing is composited at all.
    assert_eq!(img.pixel(4, 4), [0, 0, 0, 255]);
}

#[test]
fn a_pass_through_layer_equals_drawing_directly() {
    // The promise that makes it safe to wrap a subtree defensively: a layer with
    // nothing to do must produce the very same pixels, with no texture involved.
    let Some(gpu) = gpu() else { return };
    let bounds = Rect::new(16.0, 16.0, 32.0, 32.0);

    let mut direct = black_scene();
    direct.push(Quad::new(bounds).background(Color::WHITE));

    let mut layered = black_scene();
    layered.with_layer(Layer::new(bounds), |s| {
        s.push(Quad::new(bounds).background(Color::WHITE));
    });

    assert_eq!(
        render(&gpu, &direct).pixels(),
        render(&gpu, &layered).pixels()
    );
}

#[test]
fn a_blur_layer_bleeds_color_outside_its_shape() {
    let Some(gpu) = gpu() else { return };
    let limit = Rect::new(8.0, 8.0, 48.0, 48.0);
    let shape = Rect::new(28.0, 28.0, 8.0, 8.0);

    let mut sharp = black_scene();
    sharp.push(Quad::new(shape).background(Color::WHITE));
    let sharp = render(&gpu, &sharp);
    assert_eq!(
        sharp.pixel(20, 32),
        [0, 0, 0, 255],
        "control: without blur, outside the shape must be empty"
    );

    let mut blurry = black_scene();
    blurry.with_layer(Layer::new(limit).blur(12.0), |s| {
        s.push(Quad::new(shape).background(Color::WHITE));
    });
    let blurry = render(&gpu, &blurry);

    // Colour has spread outside the square that was drawn…
    assert!(
        blurry.pixel(20, 32)[0] > 2,
        "there is no blur at all: {:?}",
        blurry.pixel(20, 32)
    );
    // …and the centre has given some of its light away.
    assert!(
        blurry.pixel(32, 32)[0] < 255,
        "the center did not dim: {:?}",
        blurry.pixel(32, 32)
    );
    // Still nothing beyond the layer's own bounds.
    assert_eq!(blurry.pixel(2, 2), [0, 0, 0, 255]);
}

#[test]
fn many_layers_and_plain_commands_mix_without_losing_order() {
    // Two sibling layers reuse one target texture. If the second failed to clear
    // it, the first one's pixels would show up inside the second — the bug this
    // test exists to catch.
    let Some(gpu) = gpu() else { return };
    let left = Rect::new(4.0, 24.0, 16.0, 16.0);
    let right = Rect::new(44.0, 24.0, 16.0, 16.0);

    let mut s = black_scene();
    s.with_layer(Layer::new(left).opacity(0.9), |s| {
        s.push(Quad::new(left).background(Color::WHITE));
    });
    s.push(Quad::new(Rect::new(28.0, 28.0, 8.0, 8.0)).background(Color::WHITE));
    s.with_layer(Layer::new(right).opacity(0.9), |s| {
        s.push(Quad::new(right).background(Color::WHITE));
    });
    let img = render(&gpu, &s);

    assert!(lit(&img, 12, 32), "the first layer is missing");
    assert!(
        lit(&img, 32, 32),
        "the command between the two layers is missing"
    );
    assert!(lit(&img, 52, 32), "the second layer is missing");
    // The gaps between them stayed empty: no layer leaked into another.
    assert!(!lit(&img, 24, 32));
    assert!(!lit(&img, 40, 32));
}
