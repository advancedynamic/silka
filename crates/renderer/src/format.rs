//! Surface configuration choices — pure logic, testable without a GPU.
//!
//! Split out of [`crate::surface`] precisely so it can be unit-tested: this is
//! the part that decides whether token colors show up correctly (sRGB) or come
//! out looking "washed out" because of the wrong color space.

use silka_paint::Color;

/// Pick the swapchain format: prefer an sRGB format so the gamma conversion is
/// done by the hardware on write instead of being guessed at in the shader.
///
/// On macOS/Metal this lands on `Bgra8UnormSrgb`.
pub(crate) fn choose_surface_format(
    available: &[wgpu::TextureFormat],
) -> Option<wgpu::TextureFormat> {
    available
        .iter()
        .copied()
        .find(|f| f.is_srgb())
        .or_else(|| available.first().copied())
}

/// Pick the alpha compositing mode: prefer `Opaque` (an ordinary UI window),
/// then `Inherit`, then whatever else is available.
pub(crate) fn choose_alpha_mode(
    available: &[wgpu::CompositeAlphaMode],
) -> wgpu::CompositeAlphaMode {
    for choice in [
        wgpu::CompositeAlphaMode::Opaque,
        wgpu::CompositeAlphaMode::Inherit,
    ] {
        if available.contains(&choice) {
            return choice;
        }
    }
    available
        .first()
        .copied()
        .unwrap_or(wgpu::CompositeAlphaMode::Auto)
}

/// Translate a token color into a GPU clear color.
///
/// This is the BINDING color space conversion point: tokens are authored in
/// sRGB (§2.7), while a `*Srgb` attachment expects **linear** values because
/// the hardware does the encoding back. Skipping this conversion makes every
/// background look far brighter than its token.
pub(crate) fn clear_color(color: Color, format: wgpu::TextureFormat) -> wgpu::Color {
    let [r, g, b, a] = if format.is_srgb() {
        color.to_linear()
    } else {
        color.components()
    };
    wgpu::Color {
        r: r as f64,
        g: g as f64,
        b: b as f64,
        a: a as f64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::TextureFormat as Tf;

    #[test]
    fn srgb_is_preferred_even_when_it_is_not_first() {
        let available = [Tf::Bgra8Unorm, Tf::Bgra8UnormSrgb];
        assert_eq!(choose_surface_format(&available), Some(Tf::Bgra8UnormSrgb));
    }

    #[test]
    fn without_srgb_take_the_first() {
        let available = [Tf::Rgba16Float, Tf::Bgra8Unorm];
        assert_eq!(choose_surface_format(&available), Some(Tf::Rgba16Float));
    }

    #[test]
    fn with_no_formats_at_all_none() {
        assert_eq!(choose_surface_format(&[]), None);
    }

    #[test]
    fn opaque_alpha_is_preferred() {
        let available = [
            wgpu::CompositeAlphaMode::PostMultiplied,
            wgpu::CompositeAlphaMode::Opaque,
        ];
        assert_eq!(
            choose_alpha_mode(&available),
            wgpu::CompositeAlphaMode::Opaque
        );
    }

    #[test]
    fn alpha_falls_back_to_inherit_then_anything() {
        assert_eq!(
            choose_alpha_mode(&[
                wgpu::CompositeAlphaMode::PostMultiplied,
                wgpu::CompositeAlphaMode::Inherit
            ]),
            wgpu::CompositeAlphaMode::Inherit
        );
        assert_eq!(
            choose_alpha_mode(&[wgpu::CompositeAlphaMode::PreMultiplied]),
            wgpu::CompositeAlphaMode::PreMultiplied
        );
        assert_eq!(choose_alpha_mode(&[]), wgpu::CompositeAlphaMode::Auto);
    }

    #[test]
    fn an_srgb_target_receives_linear_values() {
        let c = clear_color(Color::srgb(0.5, 0.5, 0.5), Tf::Bgra8UnormSrgb);
        assert!((c.r - 0.214_041).abs() < 1e-4, "r = {}", c.r);
    }

    #[test]
    fn a_non_srgb_target_receives_values_as_they_are() {
        let c = clear_color(Color::srgb(0.5, 0.5, 0.5), Tf::Bgra8Unorm);
        assert!((c.r - 0.5).abs() < 1e-6);
    }

    #[test]
    fn black_and_white_stay_black_and_white() {
        for format in [Tf::Bgra8UnormSrgb, Tf::Bgra8Unorm] {
            let black = clear_color(Color::BLACK, format);
            let white = clear_color(Color::WHITE, format);
            assert!(black.r.abs() < 1e-6);
            assert!((white.r - 1.0).abs() < 1e-6);
            assert!((white.a - 1.0).abs() < 1e-6);
        }
    }
}
