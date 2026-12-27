//! Headless rasterization tests: what actually comes out of the SDF shader.
//!
//! The unit tests inside the crate guard the *data* sent to the GPU; this file
//! guards the *result* — that a squircle really does differ from an arc, that
//! the border sits inside the edge, and that a double shadow really does darken
//! the background (REKOMENDASI §9.5: headless rendering for CI).
//!
//! If the machine running the tests has no GPU adapter at all (a CI container
//! without drivers), the tests are **skipped with a message** rather than
//! failing: a false failure in CI costs far more than one absent test.

use silka_paint::{Color, CornerStyle, Corners, Quad, Rect, Scene, Shadow, ShadowPair, Size};
use silka_renderer::{Gpu, OffscreenTarget, Rgba8Image, SurfaceGeometry};

/// A 256×256 logical-point canvas (scale 1.0) — large enough that the corner
/// geometry difference is measurable in whole pixels.
const SIDE: u32 = 256;
/// A 224×224 card centered on the canvas, leaving 16 points of shadow margin.
const MARGIN: f32 = 16.0;
/// The nominal radius used by every shape test.
const RADIUS: f32 = 48.0;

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
    OffscreenTarget::new(gpu, SurfaceGeometry::new(SIDE, SIDE, 1.0))
        .expect("failed to create the headless target")
}

fn card(style: CornerStyle) -> Quad {
    Quad::new(Rect::new(
        MARGIN,
        MARGIN,
        SIDE as f32 - MARGIN * 2.0,
        SIDE as f32 - MARGIN * 2.0,
    ))
    .background(Color::WHITE)
    .corners(Corners::uniform(RADIUS, style))
}

fn card_scene(style: CornerStyle) -> Scene {
    let mut s = Scene::new(Color::BLACK);
    s.push(card(style));
    s
}

/// The number of pixels genuinely filled by the card (solid white).
fn filled_pixels(img: &Rgba8Image) -> usize {
    img.pixels()
        .chunks(4)
        .filter(|p| p[0] > 250 && p[1] > 250 && p[2] > 250)
        .count()
}

fn light(p: [u8; 4]) -> u32 {
    p[0] as u32 + p[1] as u32 + p[2] as u32
}

#[test]
fn the_box_is_drawn_and_the_background_stays_background() {
    let Some(gpu) = gpu() else { return };
    let mut target = canvas(&gpu);
    let img = target
        .render(&gpu, &card_scene(CornerStyle::Arc))
        .expect("render failed");

    assert_eq!(img.width(), SIDE);
    assert_eq!(img.height(), SIDE);
    // The card's center = the fill color.
    assert_eq!(img.pixel(SIDE / 2, SIDE / 2), [255, 255, 255, 255]);
    // A canvas corner far outside the card = the background color.
    assert_eq!(light(img.pixel(1, 1)), 0);
}

#[test]
fn squircle_and_arc_produce_different_shapes() {
    let Some(gpu) = gpu() else { return };
    let mut target = canvas(&gpu);
    let squircle = target
        .render(&gpu, &card_scene(CornerStyle::squircle()))
        .expect("squircle render failed");
    let arc = target
        .render(&gpu, &card_scene(CornerStyle::Arc))
        .expect("arc render failed");

    assert_ne!(squircle.pixels(), arc.pixels(), "the two modes must differ");

    // A superellipse cuts less area off the corner than a circular arc
    // (0.073·R² vs 0.215·R²), even though it starts curving earlier — that is
    // the "Apple corner": fuller at the tip, smoother in transition.
    let squircle_area = filled_pixels(&squircle);
    let arc_area = filled_pixels(&arc);
    assert!(
        squircle_area > arc_area,
        "squircle {squircle_area} px, arc {arc_area} px",
    );

    // Both are still rounded boxes, not full rectangles.
    let full_area = (SIDE as f32 - MARGIN * 2.0).powi(2) as usize;
    assert!(squircle_area < full_area, "the squircle corner is not cut");
}

#[test]
fn the_squircle_corner_diagonal_is_fuller_than_the_arc() {
    let Some(gpu) = gpu() else { return };
    let mut target = canvas(&gpu);
    let squircle = target
        .render(&gpu, &card_scene(CornerStyle::squircle()))
        .expect("squircle render failed");
    let arc = target
        .render(&gpu, &card_scene(CornerStyle::Arc))
        .expect("arc render failed");

    // A probe point on the top-left corner's diagonal. Analytically the shape
    // boundary sits at:
    //   arc      → 14.06 points from the corner point (r·(1 − 1/√2), r = 48)
    //   squircle → 11.68 points (R = 48·1.528; R − R·2^(−1/4))
    // Pixel (28,28) — 12.5 points from the corner — falls between the two.
    let x = MARGIN as u32 + 12;
    assert_eq!(
        squircle.pixel(x, x),
        [255, 255, 255, 255],
        "the squircle must be filled"
    );
    assert_eq!(
        light(arc.pixel(x, x)),
        0,
        "the arc must still be empty at that point"
    );
}

#[test]
fn the_border_is_inside_the_edge_and_does_not_cover_content() {
    let Some(gpu) = gpu() else { return };
    let mut target = canvas(&gpu);

    let mut scene = Scene::new(Color::BLACK);
    scene.push(
        Quad::new(Rect::new(64.0, 64.0, 128.0, 128.0))
            .background(Color::WHITE)
            // An 8-point red border: thick enough to sample.
            .border(8.0, Color::hex(0xFF0000))
            .corners(Corners::uniform(16.0, CornerStyle::squircle())),
    );
    let img = target.render(&gpu, &scene).expect("render failed");

    // Just inside the left edge = border.
    let edge = img.pixel(68, 128);
    assert!(
        edge[0] > 200 && edge[1] < 60 && edge[2] < 60,
        "edge = {edge:?}"
    );
    // A few points further in = fill.
    assert_eq!(img.pixel(80, 128), [255, 255, 255, 255]);
    // Outside the box = background.
    assert_eq!(light(img.pixel(60, 128)), 0);
}

#[test]
fn a_double_shadow_darkens_the_background_below_the_card() {
    let Some(gpu) = gpu() else { return };
    let mut target = canvas(&gpu);

    let quad = Quad::new(Rect::new(64.0, 48.0, 128.0, 128.0))
        .background(Color::WHITE)
        .corners(Corners::uniform(24.0, CornerStyle::squircle()));

    let mut without = Scene::new(Color::hex(0x808080));
    without.push(quad.clone());
    let plain = target.render(&gpu, &without).expect("render failed");

    let mut with = Scene::new(Color::hex(0x808080));
    with.push_shadowed(
        quad,
        ShadowPair::new(
            Shadow::new(Color::BLACK.with_alpha(0.30), 40.0).offset(0.0, 12.0),
            Shadow::new(Color::BLACK.with_alpha(0.40), 12.0).offset(0.0, 4.0),
        ),
    );
    let shadowed = target.render(&gpu, &with).expect("render failed");

    // Just below the card (its bottom edge is at y 176): the shadow must be
    // clearly visible.
    let bottom = (128, 180);
    assert!(
        light(shadowed.pixel(bottom.0, bottom.1)) + 45 < light(plain.pixel(bottom.0, bottom.1)),
        "the shadow is not visible: {:?} vs {:?}",
        shadowed.pixel(bottom.0, bottom.1),
        plain.pixel(bottom.0, bottom.1),
    );

    // The shadow decays smoothly: brighter the further out, with never a step
    // that reverses direction (banding would show up as a reversal).
    let profile_values: Vec<u32> = (0..8)
        .map(|i| light(shadowed.pixel(128, 180 + i * 5)))
        .collect();
    assert!(
        profile_values.windows(2).all(|w| w[1] >= w[0]),
        "the gaussian does not decay monotonically: {profile_values:?}",
    );
    assert!(
        profile_values[0] < profile_values[profile_values.len() - 1],
        "{profile_values:?}"
    );
    assert_eq!(
        shadowed.pixel(2, 2),
        plain.pixel(2, 2),
        "the background far from the card must not darken too",
    );

    // The card itself stays opaque: the shadow is drawn behind it.
    assert_eq!(shadowed.pixel(128, 112), [255, 255, 255, 255]);
}

#[test]
fn an_empty_scene_produces_only_the_background_color() {
    let Some(gpu) = gpu() else { return };
    let mut target = canvas(&gpu);
    let img = target
        .render(&gpu, &Scene::new(Color::hex(0x1C1C1E)))
        .expect("render failed");
    // A sRGB↔linear round trip must return the very same bytes.
    for (x, y) in [(0, 0), (SIDE / 2, SIDE / 2), (SIDE - 1, SIDE - 1)] {
        assert_eq!(img.pixel(x, y), [0x1C, 0x1C, 0x1E, 255], "at ({x},{y})");
    }
}

#[test]
fn the_logical_size_follows_the_scale_factor() {
    let Some(gpu) = gpu() else { return };
    // 512 physical pixels @2× = 256 logical points: the same card must cover
    // the same proportion of the canvas, just with twice as many pixels.
    let mut retina = OffscreenTarget::new(&gpu, SurfaceGeometry::new(SIDE * 2, SIDE * 2, 2.0))
        .expect("failed to create the retina target");
    assert_eq!(retina.logical_size(), Size::new(SIDE as f32, SIDE as f32));

    let img = retina
        .render(&gpu, &card_scene(CornerStyle::squircle()))
        .expect("render failed");
    assert_eq!(img.width(), SIDE * 2);
    assert_eq!(img.pixel(SIDE, SIDE), [255, 255, 255, 255]);
    // A 16-point margin = 32 physical pixels: pixel (8,8) is still background.
    assert_eq!(light(img.pixel(8, 8)), 0);

    let mut one_x = canvas(&gpu);
    let img_1x = one_x
        .render(&gpu, &card_scene(CornerStyle::squircle()))
        .expect("render failed");
    let ratio = filled_pixels(&img) as f32 / filled_pixels(&img_1x) as f32;
    assert!((ratio - 4.0).abs() < 0.05, "area ratio = {ratio}");
}
