//! Scroll physics: **macOS-style rubber banding**, scrollbar geometry, and
//! keyboard steps — all pure functions.
//!
//! Deliberately kept apart from the node. What lives here is the one part of
//! `scroll_view` that can go wrong *quietly*: a bounce that snaps back too
//! hard, a thumb that sits half a pixel off the finger dragging it, or a scroll
//! that sticks one point short of the end. As pure functions they can be tested
//! without a tree, without a GPU, and without a clock (REKOMENDASI §9.5).
//!
//! ## Rubber band
//!
//! The formula Apple uses in UIScrollView:
//!
//! ```text
//! f(x) = L · x / (x + L)        L = coefficient × viewport size
//! ```
//!
//! `x` is the raw pull distance and `f(x)` the visible displacement: it starts
//! out 1:1 under the finger, then grows heavier, and never passes `L`. Its
//! derivative — [`rubber_band_factor`] — is the form actually used while
//! scrolling, because scroll events arrive as **deltas**, not as a total
//! distance from the point where the pull began:
//!
//! ```text
//! f'(x) = (1 − y/L)²           y = the displacement currently visible
//! ```
//!
//! The two are mathematically consistent, and a test proves it by integrating
//! that factor back into `f`.

/// macOS/UIKit rubber-band coefficient: maximum displacement = 0.55 × viewport.
pub const RUBBER_BAND: f32 = 0.55;

/// Length-comparison threshold in logical points.
///
/// Far below a single physical pixel on a 3× display, so "equal" here means
/// equal to the eye while staying stable against f32 rounding error.
const EPS: f32 = 1.0 / 1024.0;

// ---------------------------------------------------------------------------
// Scroll bounds
// ---------------------------------------------------------------------------

/// The largest scroll offset that still leaves content on screen.
///
/// Zero means the content fits entirely — and that is more than a number: a
/// container whose `max_scroll` is zero **must not** swallow scroll events, so
/// that the container above it takes over instead (scroll chaining).
pub fn max_scroll(viewport: f32, content: f32) -> f32 {
    (content - viewport).max(0.0)
}

/// Clamp a scroll position into the valid range.
pub fn clamp_scroll(offset: f32, max: f32) -> f32 {
    offset.clamp(0.0, max.max(0.0))
}

/// Displacement past the bounds: negative at the top/left, positive at the
/// bottom/right, zero while inside.
pub fn overshoot(offset: f32, max: f32) -> f32 {
    if offset < 0.0 {
        offset
    } else if offset > max {
        offset - max
    } else {
        0.0
    }
}

/// The nearest edge for a position — where the rubber band bounces back to.
pub fn nearest_bound(offset: f32, max: f32) -> f32 {
    clamp_scroll(offset, max)
}

// ---------------------------------------------------------------------------
// Rubber band
// ---------------------------------------------------------------------------

/// Maximum displacement allowed past an edge (`L` in the formula above).
pub fn overscroll_limit(viewport: f32, coefficient: f32) -> f32 {
    (viewport * coefficient).max(0.0)
}

/// Damping factor for a scroll **delta** once the content is past an edge.
///
/// 1 exactly at the edge (free movement), 0 at maximum displacement (nothing
/// left to pull). This is `f'` from Apple's formula, expressed in terms of the
/// displacement currently visible, so nothing has to remember the raw pull
/// distance.
pub fn rubber_band_factor(overshoot: f32, viewport: f32, coefficient: f32) -> f32 {
    let limit = overscroll_limit(viewport, coefficient);
    if limit <= 0.0 {
        return 0.0;
    }
    let y = (overshoot.abs() / limit).clamp(0.0, 1.0);
    (1.0 - y) * (1.0 - y)
}

/// Closed form of Apple's formula: raw pull distance → visible displacement.
///
/// The sign follows the sign of `raw`.
pub fn rubber_band_offset(raw: f32, viewport: f32, coefficient: f32) -> f32 {
    let limit = overscroll_limit(viewport, coefficient);
    if limit <= 0.0 {
        return 0.0;
    }
    let x = raw.abs();
    (limit * x / (x + limit)).copysign(raw)
}

/// Inverse of [`rubber_band_offset`]: visible displacement → the raw pull
/// distance that produced it.
///
/// This is what makes the rubber band **step-size independent**. Scroll events
/// arrive as deltas tens of points wide, not as infinitesimal movement;
/// multiplying a delta that large by [`rubber_band_factor`] drifts well off the
/// curve (and right at the edge, where the factor is still 1, damps nothing at
/// all). So what [`apply_delta`] does instead is go back to the raw pull
/// distance, add the delta there, and map it forward again — the result is
/// exactly what dragging a finger that far would give, however coarse the
/// sampling.
pub fn rubber_band_raw(offset: f32, viewport: f32, coefficient: f32) -> f32 {
    let limit = overscroll_limit(viewport, coefficient);
    let y = offset.abs();
    if limit <= 0.0 || y >= limit {
        return f32::INFINITY.copysign(offset);
    }
    (limit * y / (limit - y)).copysign(offset)
}

/// Apply one scroll delta, with rubber banding past the edges.
///
/// Three rules that have to hold together, and the order matters:
///
/// 1. The part of the movement that travels **back** into bounds is never
///    damped — stretched content must follow the finger 1:1 on the way home.
/// 2. The part that lands **inside** the bounds moves 1:1.
/// 3. Whatever is left, out past the edge, is damped by [`rubber_band_factor`]
///    and never passes [`overscroll_limit`].
pub fn apply_delta(current: f32, delta: f32, max: f32, viewport: f32, coefficient: f32) -> f32 {
    if !delta.is_finite() || delta == 0.0 {
        return current;
    }
    let max = max.max(0.0);
    let mut pos = current;
    let mut remaining = delta;

    // 1. Head home first: any existing displacement is spent without damping.
    if pos < 0.0 && remaining > 0.0 {
        let step = remaining.min(-pos);
        pos += step;
        remaining -= step;
    } else if pos > max && remaining < 0.0 {
        let step = (-remaining).min(pos - max);
        pos -= step;
        remaining += step;
    }
    if remaining == 0.0 {
        return pos;
    }

    // 2. Inside the bounds: 1:1.
    if pos >= 0.0 && pos <= max {
        let space = if remaining > 0.0 { max - pos } else { pos };
        let step = remaining.abs().min(space) * remaining.signum();
        pos += step;
        remaining -= step;
    }
    if remaining == 0.0 {
        return pos;
    }

    // 3. Past the edge: along the curve, not by a per-step multiplication.
    let (limit, direction) = if remaining > 0.0 {
        (max, 1.0f32)
    } else {
        (0.0, -1.0)
    };
    let displacement = (pos - limit).abs();
    let raw = rubber_band_raw(displacement, viewport, coefficient) + remaining.abs();
    let new = rubber_band_offset(raw, viewport, coefficient);
    if new.is_finite() {
        limit + new * direction
    } else {
        limit + overscroll_limit(viewport, coefficient) * direction
    }
}

// ---------------------------------------------------------------------------
// Scrollbar
// ---------------------------------------------------------------------------

/// Scrollbar thumb geometry along the scroll axis, in container-local
/// coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thumb {
    /// Distance from the container's leading edge to the start of the thumb.
    pub offset: f32,
    /// Thumb length along the scroll axis.
    pub length: f32,
}

impl Thumb {
    /// The far end of the thumb.
    pub fn end(self) -> f32 {
        self.offset + self.length
    }

    /// True when `pos` (a scroll-axis coordinate) falls on the thumb.
    pub fn contains(self, pos: f32) -> bool {
        pos >= self.offset && pos <= self.end()
    }
}

/// Thumb geometry for a given scroll state.
///
/// `None` means there is nothing to scroll — and therefore that no scrollbar
/// may be drawn at all.
///
/// Two behaviours borrowed from macOS:
///
/// - Thumb length is proportional to the **visible fraction of the content**,
///   but never shorter than `min_length` (hit target, HIG).
/// - When the content stretches past an edge, the thumb **shrinks** while
///   staying stuck to that edge — the feedback that makes rubber banding read
///   as deliberate rather than as a bug.
pub fn thumb(viewport: f32, content: f32, offset: f32, min_length: f32) -> Option<Thumb> {
    if viewport <= 0.0 || content <= viewport + EPS {
        return None;
    }
    let max = max_scroll(viewport, content);
    let minimum = min_length.clamp(0.0, viewport);
    let ideal = viewport * (viewport / content);
    let mut length = ideal.clamp(minimum, viewport);

    let displacement = overshoot(offset, max).abs();
    if displacement > 0.0 {
        length = (length - displacement).max(minimum);
    }

    let path = (viewport - length).max(0.0);
    let position = if offset < 0.0 {
        0.0
    } else if offset > max {
        path
    } else if max <= 0.0 {
        0.0
    } else {
        (offset / max) * path
    };
    Some(Thumb {
        offset: position.clamp(0.0, path),
        length,
    })
}

/// Inverse of [`thumb`]: a dragged thumb position → a scroll position.
///
/// Used when the user drags the scrollbar directly. Always in bounds —
/// dragging the bar never produces a rubber band, exactly as in AppKit.
pub fn scroll_for_thumb(viewport: f32, content: f32, thumb_offset: f32, min_length: f32) -> f32 {
    let Some(t) = thumb(viewport, content, 0.0, min_length) else {
        return 0.0;
    };
    let path = (viewport - t.length).max(0.0);
    if path <= 0.0 {
        return 0.0;
    }
    let max = max_scroll(viewport, content);
    clamp_scroll(thumb_offset / path * max, max)
}

// ---------------------------------------------------------------------------
// Keyboard steps & scroll-to
// ---------------------------------------------------------------------------

/// How far a single Page Up/Down scrolls.
///
/// One full screen **minus one line**: the same convention as macOS, Windows,
/// and every browser — the eye needs a line of overlap to find its place again.
pub fn page_step(viewport: f32, line: f32) -> f32 {
    (viewport - line.max(0.0)).max(viewport * 0.5).max(0.0)
}

/// The smallest scroll position that makes the range `[start, start + extent]`
/// fully visible, with `padding` at its edges.
///
/// Already visible = do not move at all. That rule is what keeps
/// `scroll_into_view` from hopping about as focus moves between items that are
/// already both on screen.
pub fn scroll_to_reveal(offset: f32, viewport: f32, start: f32, extent: f32, padding: f32) -> f32 {
    let top = start - padding;
    let bottom = start + extent.max(0.0) + padding;
    if top < offset {
        top
    } else if bottom > offset + viewport {
        // Content taller than the viewport is aligned to its leading edge:
        // seeing the start of a long item is always more useful than
        // seeing its end.
        (bottom - viewport).min(top)
    } else {
        offset
    }
}

/// Scroll velocity from a pair of event samples, in logical points per second.
///
/// Trackpad inertia arrives from the OS as a stream of deltas (INTEGRASI-NATIVE
/// §3), not as a velocity. This turns it back into one so it can be handed off
/// to the spring when the content hits an edge — the handoff promised by §3.5,
/// only with a different source than a finger.
pub fn velocity_from(delta: f32, dt: std::time::Duration) -> f32 {
    let dt = dt.as_secs_f32();
    if dt <= 0.0 || !delta.is_finite() {
        return 0.0;
    }
    delta / dt
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const VIEWPORT: f32 = 400.0;

    #[test]
    fn max_scroll_is_zero_when_the_content_fits() {
        assert_eq!(max_scroll(400.0, 300.0), 0.0);
        assert_eq!(max_scroll(400.0, 400.0), 0.0);
        assert_eq!(max_scroll(400.0, 1000.0), 600.0);
    }

    #[test]
    fn displacement_exists_only_outside_the_bounds() {
        assert_eq!(overshoot(0.0, 600.0), 0.0);
        assert_eq!(overshoot(300.0, 600.0), 0.0);
        assert_eq!(overshoot(-20.0, 600.0), -20.0);
        assert_eq!(overshoot(640.0, 600.0), 40.0);
        assert_eq!(nearest_bound(-20.0, 600.0), 0.0);
        assert_eq!(nearest_bound(640.0, 600.0), 600.0);
    }

    #[test]
    fn rubber_band_factor_falls_from_one_to_zero() {
        let f0 = rubber_band_factor(0.0, VIEWPORT, RUBBER_BAND);
        assert!((f0 - 1.0).abs() < 1e-6, "must be free at the edge: {f0}");

        let limit = overscroll_limit(VIEWPORT, RUBBER_BAND);
        assert_eq!(rubber_band_factor(limit, VIEWPORT, RUBBER_BAND), 0.0);
        assert_eq!(rubber_band_factor(limit * 2.0, VIEWPORT, RUBBER_BAND), 0.0);

        // Monotonically decreasing, and never outside 0..1.
        let mut previous = f0;
        for i in 1..=40 {
            let f = rubber_band_factor(limit * i as f32 / 40.0, VIEWPORT, RUBBER_BAND);
            assert!((0.0..=1.0).contains(&f), "wild factor: {f}");
            assert!(f <= previous, "the factor rises at step {i}");
            previous = f;
        }
        // The sign of the displacement makes no difference: stretching up and
        // stretching down behave identically.
        assert_eq!(
            rubber_band_factor(-30.0, VIEWPORT, RUBBER_BAND),
            rubber_band_factor(30.0, VIEWPORT, RUBBER_BAND)
        );
    }

    #[test]
    fn zero_viewport_never_produces_nan() {
        assert_eq!(rubber_band_factor(10.0, 0.0, RUBBER_BAND), 0.0);
        assert_eq!(rubber_band_offset(10.0, 0.0, RUBBER_BAND), 0.0);
        assert_eq!(apply_delta(0.0, 50.0, 0.0, 0.0, RUBBER_BAND), 0.0);
        assert!(thumb(0.0, 1000.0, 0.0, 44.0).is_none());
    }

    #[test]
    fn displacement_never_exceeds_its_limit() {
        let limit = overscroll_limit(VIEWPORT, RUBBER_BAND);
        assert_eq!(limit, VIEWPORT * RUBBER_BAND);
        // Any pull, however large, stops at the limit.
        assert!(rubber_band_offset(1.0e6, VIEWPORT, RUBBER_BAND) < limit);
        assert!(rubber_band_offset(1.0e6, VIEWPORT, RUBBER_BAND) > limit * 0.99);
        // The sign follows the direction of the pull.
        assert!(rubber_band_offset(-100.0, VIEWPORT, RUBBER_BAND) < 0.0);
        // Nearly 1:1 at first — the content must feel stuck to the finger.
        let small = rubber_band_offset(1.0, VIEWPORT, RUBBER_BAND);
        assert!(small > 0.99 && small < 1.0, "{small}");
    }

    /// The per-step factor and the closed form must be **the same formula**:
    /// summing up small steps has to land on `f(x)`.
    #[test]
    fn factor_integral_equals_the_closed_form() {
        let step = 0.05f32;
        let mut pos = 0.0f32;
        let mut pull = 0.0f32;
        while pull < 200.0 {
            pos = apply_delta(pos, -step, 0.0, VIEWPORT, RUBBER_BAND);
            pull += step;
        }
        let close = rubber_band_offset(-pull, VIEWPORT, RUBBER_BAND);
        assert!(
            (pos - close).abs() < 0.5,
            "integral {pos} vs closed form {close}"
        );
    }

    #[test]
    fn pull_distance_and_displacement_round_trip() {
        for raw in [0.0f32, 3.0, 40.0, 500.0] {
            let y = rubber_band_offset(raw, VIEWPORT, RUBBER_BAND);
            let returned = rubber_band_raw(y, VIEWPORT, RUBBER_BAND);
            assert!((returned - raw).abs() < 0.01, "{raw} -> {y} -> {returned}");
        }
        // At the limit (and beyond) the pull is infinite — which is the right
        // answer, and `apply_delta` handles it as "stop at the limit".
        let limit = overscroll_limit(VIEWPORT, RUBBER_BAND);
        assert!(rubber_band_raw(limit, VIEWPORT, RUBBER_BAND).is_infinite());
        assert!(rubber_band_raw(-3.0, VIEWPORT, RUBBER_BAND) < 0.0);
    }

    #[test]
    fn damping_does_not_depend_on_the_step_size() {
        // One 100-point step must land in the same place as a hundred 1-point
        // steps. This is what breaks if the per-step factor is applied as-is
        // to deltas the size of a scroll event.
        let max = 600.0;
        let once = apply_delta(600.0, 100.0, max, VIEWPORT, RUBBER_BAND);
        let mut staged = 600.0;
        for _ in 0..100 {
            staged = apply_delta(staged, 1.0, max, VIEWPORT, RUBBER_BAND);
        }
        assert!(
            (once - staged).abs() < 0.01,
            "at once {once} vs staged {staged}"
        );
    }

    #[test]
    fn within_bounds_it_moves_one_to_one() {
        let max = 600.0;
        assert_eq!(apply_delta(0.0, 120.0, max, VIEWPORT, RUBBER_BAND), 120.0);
        assert_eq!(apply_delta(120.0, -50.0, max, VIEWPORT, RUBBER_BAND), 70.0);
        // Right up to the edge with no damping.
        assert_eq!(apply_delta(590.0, 10.0, max, VIEWPORT, RUBBER_BAND), 600.0);
    }

    #[test]
    fn crossing_the_edge_is_damped_immediately() {
        let max = 600.0;
        let new = apply_delta(590.0, 60.0, max, VIEWPORT, RUBBER_BAND);
        assert!(new > 600.0, "must stretch past the edge: {new}");
        assert!(
            new < 650.0,
            "the remaining 50 points must be damped, not move in full: {new}"
        );
    }

    #[test]
    fn returning_from_displacement_is_never_damped() {
        let max = 600.0;
        // Stretched 40 points past the top; a 40-point pull must land exactly on 0.
        assert_eq!(apply_delta(-40.0, 40.0, max, VIEWPORT, RUBBER_BAND), 0.0);
        // Anything beyond that: the remainder enters normal territory, still 1:1.
        assert_eq!(apply_delta(-40.0, 60.0, max, VIEWPORT, RUBBER_BAND), 20.0);
        // Symmetric at the bottom end.
        assert_eq!(apply_delta(640.0, -40.0, max, VIEWPORT, RUBBER_BAND), 600.0);
    }

    #[test]
    fn extreme_pull_still_stops_at_the_limit() {
        let max = 600.0;
        let limit = overscroll_limit(VIEWPORT, RUBBER_BAND);
        let top = apply_delta(0.0, -1.0e9, max, VIEWPORT, RUBBER_BAND);
        assert!(top >= -limit && top <= 0.0, "{top}");
        let bottom = apply_delta(max, 1.0e9, max, VIEWPORT, RUBBER_BAND);
        assert!(bottom <= max + limit, "{bottom}");
        assert!(apply_delta(0.0, f32::NAN, max, VIEWPORT, RUBBER_BAND) == 0.0);
    }

    #[test]
    fn there_is_no_thumb_when_the_content_fits() {
        assert!(thumb(400.0, 400.0, 0.0, 44.0).is_none());
        assert!(thumb(400.0, 200.0, 0.0, 44.0).is_none());
        assert!(thumb(400.0, 401.0, 0.0, 44.0).is_some());
    }

    #[test]
    fn thumb_length_is_proportional_to_the_visible_share() {
        let t = thumb(400.0, 800.0, 0.0, 10.0).expect("can be scrolled");
        assert!((t.length - 200.0).abs() < 1e-3, "{t:?}");
        assert_eq!(t.offset, 0.0);

        // At the bottom end the thumb sits flush with the trailing edge.
        let t = thumb(400.0, 800.0, 400.0, 10.0).expect("can be scrolled");
        assert!((t.end() - 400.0).abs() < 1e-3, "{t:?}");

        // Halfway down, exactly halfway along its track.
        let t = thumb(400.0, 800.0, 200.0, 10.0).expect("can be scrolled");
        assert!((t.offset - 100.0).abs() < 1e-3, "{t:?}");
    }

    #[test]
    fn thumb_is_never_shorter_than_the_hit_target() {
        // Content 100× the viewport: proportional sizing would give 4 points —
        // undraggable by anyone.
        let t = thumb(400.0, 40_000.0, 0.0, 44.0).expect("can be scrolled");
        assert!(t.length >= 44.0, "{t:?}");
        // A viewport shorter than the hit target still gives a sane result.
        let t = thumb(30.0, 300.0, 0.0, 44.0).expect("can be scrolled");
        assert!(t.length <= 30.0, "{t:?}");
    }

    #[test]
    fn thumb_shrinks_when_the_content_stretches() {
        let normal = thumb(400.0, 800.0, 0.0, 10.0).expect("can be scrolled");
        let stretched = thumb(400.0, 800.0, -60.0, 10.0).expect("can be scrolled");
        assert!(
            stretched.length < normal.length,
            "{stretched:?} vs {normal:?}"
        );
        assert_eq!(stretched.offset, 0.0, "sticks to the edge that was passed");

        let bottom = thumb(400.0, 800.0, 460.0, 10.0).expect("can be scrolled");
        assert!(bottom.length < normal.length);
        assert!((bottom.end() - 400.0).abs() < 1e-3, "{bottom:?}");
        // Never shrinks below the hit target.
        let extreme = thumb(400.0, 800.0, -1000.0, 44.0).expect("can be scrolled");
        assert!(extreme.length >= 44.0);
    }

    #[test]
    fn thumb_and_its_inverse_round_trip() {
        for offset in [0.0f32, 37.0, 200.0, 399.5, 400.0] {
            let t = thumb(400.0, 800.0, offset, 44.0).expect("can be scrolled");
            let returned = scroll_for_thumb(400.0, 800.0, t.offset, 44.0);
            assert!(
                (returned - offset).abs() < 0.01,
                "{offset} -> {t:?} -> {returned}"
            );
        }
        // Drags outside the track are clamped, not turned into wild positions.
        assert_eq!(scroll_for_thumb(400.0, 800.0, -100.0, 44.0), 0.0);
        assert_eq!(scroll_for_thumb(400.0, 800.0, 10_000.0, 44.0), 400.0);
        assert_eq!(scroll_for_thumb(400.0, 300.0, 50.0, 44.0), 0.0);
    }

    #[test]
    fn one_page_leaves_one_line_of_overlap() {
        assert_eq!(page_step(400.0, 20.0), 380.0);
        // A tiny viewport must never produce a zero or negative step.
        assert_eq!(page_step(30.0, 20.0), 15.0);
        assert!(page_step(0.0, 20.0) >= 0.0);
    }

    #[test]
    fn scroll_to_reveal_stays_put_when_already_visible() {
        // An item in the middle of the viewport: no reason to move.
        assert_eq!(scroll_to_reveal(100.0, 400.0, 200.0, 40.0, 8.0), 100.0);
        // Above the screen → scroll up to the top edge + padding.
        assert_eq!(scroll_to_reveal(300.0, 400.0, 100.0, 40.0, 8.0), 92.0);
        // Below the screen → scroll down until its end fits + padding.
        assert_eq!(scroll_to_reveal(0.0, 400.0, 500.0, 40.0, 8.0), 148.0);
        // Content taller than the viewport: its start takes priority.
        assert_eq!(scroll_to_reveal(0.0, 100.0, 50.0, 400.0, 0.0), 50.0);
    }

    #[test]
    fn velocity_from_two_samples() {
        assert_eq!(velocity_from(30.0, Duration::from_millis(10)), 3000.0);
        assert_eq!(velocity_from(30.0, Duration::ZERO), 0.0);
        assert_eq!(velocity_from(f32::NAN, Duration::from_millis(10)), 0.0);
    }
}
