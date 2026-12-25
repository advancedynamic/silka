//! Squarified treemap layout: areas proportional to values, tiles as close to
//! square as the order allows (Bruls, Huizing and van Wijk, 2000).
//!
//! ```
//! use silka_chart::treemap::squarify;
//! use silka_paint::Rect;
//!
//! let tiles = squarify(&[6.0, 3.0, 1.0], Rect::new(0.0, 0.0, 100.0, 50.0));
//!
//! // Six tenths of the value gets six tenths of the area.
//! assert!((tiles[0].size.width * tiles[0].size.height - 3000.0).abs() < 1.0);
//! ```

use silka_paint::Rect;

/// Divide `area` between `values`, in the given order.
///
/// Largest first gives the squarest tiles. Values that are not positive get an
/// empty rect, so the result always lines up with the input.
pub fn squarify(values: &[f64], area: Rect) -> Vec<Rect> {
    let mut out = vec![Rect::new(area.min_x(), area.min_y(), 0.0, 0.0); values.len()];
    let usable: Vec<usize> = (0..values.len())
        .filter(|i| values[*i].is_finite() && values[*i] > 0.0)
        .collect();
    let total: f64 = usable.iter().map(|i| values[*i]).sum();
    if total <= 0.0 || area.size.is_empty() {
        return out;
    }
    let scale = f64::from(area.size.width) * f64::from(area.size.height) / total;

    let mut rest = area;
    let mut start = 0;
    while start < usable.len() {
        let side = f64::from(rest.size.min_side()).max(f64::EPSILON);
        // The worst aspect ratio in a strip of `count` tiles along `side`.
        let worst = |count: usize| {
            let row = &usable[start..start + count];
            let sum: f64 = row.iter().map(|i| values[*i] * scale).sum();
            let depth = sum / side;
            row.iter()
                .map(|i| values[*i] * scale / depth)
                .map(|length| (length / depth).max(depth / length))
                .fold(0.0, f64::max)
        };
        let mut count = 1;
        while start + count < usable.len() && worst(count + 1) <= worst(count) {
            count += 1;
        }

        let row = &usable[start..start + count];
        let sum: f64 = row.iter().map(|i| values[*i] * scale).sum();
        let depth = (sum / side) as f32;
        let mut along = 0.0f32;
        let wide = rest.size.width >= rest.size.height;
        for i in row {
            let length = (values[*i] * scale / (sum / side)) as f32;
            out[*i] = if wide {
                Rect::new(rest.min_x(), rest.min_y() + along, depth, length)
            } else {
                Rect::new(rest.min_x() + along, rest.min_y(), length, depth)
            };
            along += length;
        }
        rest = if wide {
            Rect::new(
                rest.min_x() + depth,
                rest.min_y(),
                (rest.size.width - depth).max(0.0),
                rest.size.height,
            )
        } else {
            Rect::new(
                rest.min_x(),
                rest.min_y() + depth,
                rest.size.width,
                (rest.size.height - depth).max(0.0),
            )
        };
        start += count;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_keep_their_share_and_never_overlap() {
        let area = Rect::new(10.0, 20.0, 300.0, 180.0);
        let values = [30.0, 22.0, 15.0, 11.0, 9.0, 0.0, 6.0, 4.0, f64::NAN, 3.0];
        let tiles = squarify(&values, area);
        assert_eq!(tiles.len(), values.len());
        for (v, r) in values.iter().zip(&tiles) {
            let expected = if *v > 0.0 { v / 100.0 * 54_000.0 } else { 0.0 };
            let got = f64::from(r.size.width * r.size.height);
            assert!((got - expected).abs() < 1.0, "{v}: {got} != {expected}");
            assert!(r.min_x() >= 9.99 && r.max_x() <= 310.01);
            assert!(r.min_y() >= 19.99 && r.max_y() <= 200.01);
        }
        for (i, a) in tiles.iter().enumerate() {
            for b in &tiles[i + 1..] {
                let shared = a
                    .intersect(*b)
                    .map_or(0.0, |r| r.size.width * r.size.height);
                assert!(shared < 0.5, "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn nothing_to_divide_is_not_an_error() {
        let area = Rect::new(0.0, 0.0, 10.0, 10.0);
        assert!(squarify(&[], area).is_empty());
        assert!(squarify(&[0.0, -1.0], area)[1].size.is_empty());
    }
}
