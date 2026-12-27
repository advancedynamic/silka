//! The one raw-image type the native layer speaks (INTEGRASI-NATIVE §2, §4).
//!
//! Tray icons, menu-item icons, and clipboard images all need "some pixels" —
//! and each underlying crate has its own struct for that (`tray_icon::Icon`,
//! `muda::Icon`, `arboard::ImageData`). Rather than leaking three of them into
//! our public API, everything crosses the boundary as an [`RgbaImage`]: width,
//! height, and 8-bit **non-premultiplied** RGBA, row-major, top-left origin.
//!
//! The type exists mostly so the one invariant that every one of those crates
//! silently assumes — `rgba.len() == width * height * 4` — is checked **once**,
//! in code that can be unit-tested, instead of being discovered as a panic or a
//! garbled icon at runtime.
//!
//! ```
//! use silka_platform::{ImageError, RgbaImage};
//!
//! // The invariant is checked once, here, rather than assumed by every crate
//! // that later receives the buffer.
//! let icon = RgbaImage::new(2, 2, vec![255u8; 2 * 2 * 4]).expect("16 bytes for 4 pixels");
//! assert_eq!((icon.width(), icon.height()), (2, 2));
//! assert_eq!(icon.rgba().len(), 16);
//!
//! // A buffer that does not match its dimensions is an error, not a garbled
//! // tray icon discovered by a user.
//! assert!(matches!(RgbaImage::new(2, 2, vec![0u8; 10]), Err(ImageError::WrongLength { expected: 16, actual: 10 })));
//!
//! // A solid fill, for placeholders and tests.
//! let red = RgbaImage::solid(16, 16, [255, 0, 0, 255]).unwrap();
//! assert_eq!(&red.rgba()[..4], &[255, 0, 0, 255]);
//! ```

use core::fmt;

/// An 8-bit RGBA image, row-major, top-left origin, **not** premultiplied.
///
/// The buffer is validated once, here, rather than handed straight to an OS
/// call that would answer a wrong length with a crash or a garbled icon.
///
/// ```
/// use silka_platform::image::RgbaImage;
///
/// let icon = RgbaImage::solid(16, 16, [0x0A, 0x84, 0xFF, 0xFF]).unwrap();
/// assert_eq!((icon.width(), icon.height()), (16, 16));
/// assert_eq!(icon.pixel(0, 0), Some([0x0A, 0x84, 0xFF, 0xFF]));
/// assert_eq!(icon.pixel(16, 0), None); // out of bounds, not a panic
/// assert_eq!(icon.rgba().len(), 16 * 16 * 4);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbaImage {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

/// Why a buffer could not be accepted as an [`RgbaImage`].
///
/// ```
/// use silka_platform::image::{ImageError, RgbaImage};
///
/// // A zero dimension: every OS rejects it, some of them by crashing.
/// assert_eq!(RgbaImage::new(0, 16, vec![]), Err(ImageError::Empty));
///
/// // A length that does not match w * h * 4 would be read past the end.
/// assert_eq!(
///     RgbaImage::new(2, 2, vec![0u8; 8]),
///     Err(ImageError::WrongLength { expected: 16, actual: 8 })
/// );
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageError {
    /// A zero width or height. Every OS rejects those, some by crashing.
    Empty,
    /// `rgba.len()` does not match `width * height * 4`.
    WrongLength {
        /// How many bytes `width × height × 4` calls for.
        expected: usize,
        /// How many bytes were actually handed over.
        actual: usize,
    },
}

impl fmt::Display for ImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImageError::Empty => write!(f, "empty image: width or height is 0"),
            ImageError::WrongLength { expected, actual } => {
                write!(
                    f,
                    "wrong RGBA length: expected {expected} bytes, got {actual}"
                )
            }
        }
    }
}

impl std::error::Error for ImageError {}

/// The bytes given to [`RgbaImage::from_png`] are not a readable PNG.
///
/// ```
/// use silka_platform::image::RgbaImage;
///
/// let error = RgbaImage::from_png(b"not a picture").unwrap_err();
/// assert!(error.to_string().starts_with("not a readable PNG"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PngError(String);

impl fmt::Display for PngError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "not a readable PNG: {}", self.0)
    }
}

impl std::error::Error for PngError {}

impl RgbaImage {
    /// Build an image from raw RGBA bytes, checking the size invariant.
    pub fn new(width: u32, height: u32, rgba: impl Into<Vec<u8>>) -> Result<Self, ImageError> {
        let rgba = rgba.into();
        if width == 0 || height == 0 {
            return Err(ImageError::Empty);
        }
        let expected = width as usize * height as usize * 4;
        if rgba.len() != expected {
            return Err(ImageError::WrongLength {
                expected,
                actual: rgba.len(),
            });
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }

    /// A solid-colour image — mainly useful for tests and placeholders.
    pub fn solid(width: u32, height: u32, rgba: [u8; 4]) -> Result<Self, ImageError> {
        if width == 0 || height == 0 {
            return Err(ImageError::Empty);
        }
        let pixels = width as usize * height as usize;
        let mut data_bytes = Vec::with_capacity(pixels * 4);
        for _ in 0..pixels {
            data_bytes.extend_from_slice(&rgba);
        }
        Self::new(width, height, data_bytes)
    }

    /// Read a PNG of any colour type.
    ///
    /// ```no_run
    /// use silka_platform::image::RgbaImage;
    ///
    /// # let bytes: &[u8] = &[];
    /// // Usually `include_bytes!("../icon.png")`.
    /// let icon = RgbaImage::from_png(bytes).expect("the bundled icon is a PNG");
    /// ```
    pub fn from_png(bytes: &[u8]) -> Result<Self, PngError> {
        let decoded = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
            .map_err(|e| PngError(e.to_string()))?
            .into_rgba8();
        let (width, height) = decoded.dimensions();
        Self::new(width, height, decoded.into_raw()).map_err(|e| PngError(e.to_string()))
    }

    /// The image scaled to fit a square of `side` pixels, centred.
    ///
    /// Colours are weighted by their opacity, so the colour hidden under
    /// transparent pixels never shows up as a fringe around the shape.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub(crate) fn fitted(&self, side: u32) -> Self {
        let side = side.max(1);
        let scale = side as f32 / self.width.max(self.height) as f32;
        let width = ((self.width as f32 * scale).round() as u32).clamp(1, side);
        let height = ((self.height as f32 * scale).round() as u32).clamp(1, side);

        let premultiplied: Vec<f32> = self
            .rgba
            .chunks_exact(4)
            .flat_map(|p| {
                let a = p[3] as f32 / 255.0;
                // From 0 to 1, because `resize` cuts off anything above that.
                [0, 1, 2]
                    .map(|c| p[c] as f32 / 255.0 * a)
                    .into_iter()
                    .chain([a])
            })
            .collect();
        let source = image::Rgba32FImage::from_raw(self.width, self.height, premultiplied)
            .expect("the length was checked when the image was made");
        // Triangle rather than a sharper filter: it cannot overshoot, so the
        // values stay in range without another pass.
        let scaled = image::imageops::resize(
            &source,
            width,
            height,
            image::imageops::FilterType::Triangle,
        );

        let mut rgba = vec![0u8; side as usize * side as usize * 4];
        let (left, top) = ((side - width) / 2, (side - height) / 2);
        for (x, y, p) in scaled.enumerate_pixels() {
            let i = ((y + top) as usize * side as usize + (x + left) as usize) * 4;
            let a = p[3];
            if a > 0.0 {
                for c in 0..3 {
                    rgba[i + c] = (p[c] / a * 255.0).round() as u8;
                }
                rgba[i + 3] = (a * 255.0).round() as u8;
            }
        }
        Self {
            width: side,
            height: side,
            rgba,
        }
    }

    /// Width in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The raw bytes.
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    /// Take ownership of the raw bytes.
    pub fn into_rgba(self) -> Vec<u8> {
        self.rgba
    }

    /// One pixel, or `None` when the coordinates are outside the image.
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let i = (y as usize * self.width as usize + x as usize) * 4;
        Some([
            self.rgba[i],
            self.rgba[i + 1],
            self.rgba[i + 2],
            self.rgba[i + 3],
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgba_length_must_match() {
        assert_eq!(
            RgbaImage::new(2, 2, vec![0u8; 15]),
            Err(ImageError::WrongLength {
                expected: 16,
                actual: 15
            })
        );
        assert!(RgbaImage::new(2, 2, vec![0u8; 16]).is_ok());
    }

    #[test]
    fn an_empty_image_is_rejected_before_it_reaches_the_os() {
        // A 0-width icon makes some platforms crash instead of complaining.
        assert_eq!(RgbaImage::new(0, 4, Vec::new()), Err(ImageError::Empty));
        assert_eq!(RgbaImage::new(4, 0, Vec::new()), Err(ImageError::Empty));
        assert_eq!(RgbaImage::solid(0, 0, [1, 2, 3, 4]), Err(ImageError::Empty));
    }

    #[test]
    fn solid_fills_every_pixel() {
        let img = RgbaImage::solid(3, 2, [10, 20, 30, 255]).expect("valid size");
        assert_eq!(img.width(), 3);
        assert_eq!(img.height(), 2);
        assert_eq!(img.rgba().len(), 3 * 2 * 4);
        assert!(img.rgba().chunks_exact(4).all(|p| p == [10, 20, 30, 255]));
    }

    #[test]
    fn pixels_are_read_row_by_row_from_the_top_left() {
        // Row-major, top-left origin: pixel (0,1) is the *second* row.
        let mut data_bytes = vec![0u8; 2 * 2 * 4];
        data_bytes[8..12].copy_from_slice(&[1, 2, 3, 4]);
        let img = RgbaImage::new(2, 2, data_bytes).expect("valid size");
        assert_eq!(img.pixel(0, 1), Some([1, 2, 3, 4]));
        assert_eq!(img.pixel(0, 0), Some([0, 0, 0, 0]));
    }

    #[test]
    fn an_out_of_bounds_pixel_is_not_a_panic() {
        let img = RgbaImage::solid(1, 1, [9, 9, 9, 9]).expect("valid size");
        assert_eq!(img.pixel(1, 0), None);
        assert_eq!(img.pixel(0, 1), None);
    }

    #[test]
    fn a_png_is_read_back_pixel_for_pixel() {
        let mut png = std::io::Cursor::new(Vec::new());
        let source = image::RgbaImage::from_raw(2, 1, vec![1, 2, 3, 255, 4, 5, 6, 128]).unwrap();
        source.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let read = RgbaImage::from_png(png.get_ref()).expect("a valid PNG");
        assert_eq!((read.width(), read.height()), (2, 1));
        assert_eq!(read.pixel(0, 0), Some([1, 2, 3, 255]));
        assert_eq!(read.pixel(1, 0), Some([4, 5, 6, 128]));
    }

    #[test]
    fn bytes_that_are_not_a_png_are_refused() {
        assert!(RgbaImage::from_png(b"GIF89a").is_err());
        assert!(RgbaImage::from_png(&[]).is_err());
    }

    #[test]
    fn fitting_keeps_the_proportions_and_centres() {
        let wide = RgbaImage::solid(80, 40, [10, 20, 30, 255]).unwrap();
        let icon = wide.fitted(16);
        assert_eq!((icon.width(), icon.height()), (16, 16));
        assert_eq!(icon.pixel(8, 8), Some([10, 20, 30, 255]));
        assert_eq!(icon.pixel(8, 0), Some([0, 0, 0, 0]), "letterboxed above");
        assert_eq!(icon.pixel(8, 15), Some([0, 0, 0, 0]), "and below");
    }

    #[test]
    fn transparent_pixels_do_not_tint_their_neighbours() {
        // White next to fully transparent black: the edge fades, but stays white.
        let mut data = Vec::new();
        for i in 0..16 * 16 {
            data.extend_from_slice(if i % 16 < 7 {
                &[255, 255, 255, 255]
            } else {
                &[0, 0, 0, 0]
            });
        }
        let icon = RgbaImage::new(16, 16, data).unwrap().fitted(4);
        assert!(icon
            .rgba()
            .chunks_exact(4)
            .any(|p| (1..255).contains(&p[3])));
        for p in icon.rgba().chunks_exact(4).filter(|p| p[3] > 0) {
            assert_eq!(&p[..3], &[255, 255, 255]);
        }
    }
}
