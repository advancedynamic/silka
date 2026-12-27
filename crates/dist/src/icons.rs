//! Icon files for an installed application, all made from one PNG.
//!
//! Every system wants its own format: an `.icns` in the macOS bundle, an `.ico`
//! for the Windows installer, a resource linked into the Windows executable,
//! and a folder of PNGs on Linux. [`icon_files`] makes them all, and the
//! `silka-icons` command writes them to a folder:
//!
//! ```text
//! cargo install silka-dist --features icons
//! silka-icons icon.png packaging/icons
//! ```
//!
//! Only with the `icons` feature, which is for the machine that makes a
//! release. An application that uses this crate for updates does not need it.

use core::fmt;
use std::io::Cursor;

use image::{imageops, ImageFormat, Rgba32FImage, RgbaImage};

/// The smallest source picture, in pixels a side.
pub const MIN_SOURCE: u32 = 512;

/// The PNGs written for Linux.
const LINUX: [u32; 6] = [16, 32, 48, 128, 256, 512];
/// The sizes inside the `.ico` and the Windows resource.
const WINDOWS: [u32; 7] = [16, 20, 24, 32, 48, 64, 256];
/// The entries of an `.icns` that hold a PNG, by type and pixel size. The
/// 16-point icon is stored at 2x only (`ic11`): readers disagree about PNG data
/// in the 1x types.
const MACOS: [(&[u8; 4], u32); 8] = [
    (b"ic11", 32),
    (b"ic12", 64),
    (b"ic07", 128),
    (b"ic13", 256),
    (b"ic08", 256),
    (b"ic14", 512),
    (b"ic09", 512),
    (b"ic10", 1024),
];

/// One file to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconFile {
    /// The file's name, without a folder.
    pub name: String,
    /// What to write into it.
    pub bytes: Vec<u8>,
}

/// Why no icons were made.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum IconError {
    /// The source is not a readable PNG.
    Unreadable(String),
    /// The source is not square.
    NotSquare {
        /// Its width in pixels.
        width: u32,
        /// Its height in pixels.
        height: u32,
    },
    /// The source is smaller than [`MIN_SOURCE`].
    TooSmall(u32),
}

impl fmt::Display for IconError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable(why) => write!(f, "not a readable PNG: {why}"),
            Self::NotSquare { width, height } => {
                write!(f, "the icon must be square, not {width}×{height}")
            }
            Self::TooSmall(side) => write!(
                f,
                "the icon is {side} pixels wide; use at least {MIN_SOURCE}, and 1024 for macOS"
            ),
        }
    }
}

impl std::error::Error for IconError {}

/// Make every icon file from one square PNG.
///
/// Returns `AppIcon.icns`, `icon.ico`, `icon.res` (for the linker) and
/// `<size>x<size>.png` files. A size larger than the source is left out rather
/// than blown up.
pub fn icon_files(png: &[u8]) -> Result<Vec<IconFile>, IconError> {
    let source = image::load_from_memory_with_format(png, ImageFormat::Png)
        .map_err(|e| IconError::Unreadable(e.to_string()))?
        .into_rgba8();
    let (width, height) = source.dimensions();
    if width != height {
        return Err(IconError::NotSquare { width, height });
    }
    if width < MIN_SOURCE {
        return Err(IconError::TooSmall(width));
    }

    let macos: Vec<_> = MACOS
        .iter()
        .filter(|(_, side)| *side <= width)
        .map(|(kind, side)| (*kind, encode_png(&scaled(&source, *side))))
        .collect();
    let windows: Vec<_> = WINDOWS
        .iter()
        .map(|side| (*side, windows_image(&scaled(&source, *side))))
        .collect();

    let file = |name: &str, bytes| IconFile {
        name: name.to_string(),
        bytes,
    };
    let mut files = vec![
        file("AppIcon.icns", icns(&macos)),
        file("icon.ico", ico(&windows)),
        file("icon.res", resource(&windows)),
    ];
    files.extend(LINUX.iter().map(|side| {
        file(
            &format!("{side}x{side}.png"),
            encode_png(&scaled(&source, *side)),
        )
    }));
    Ok(files)
}

/// Scale with colours weighted by opacity, so what is hidden under transparent
/// pixels does not leave a fringe. Channels run from 0 to 1, because `resize`
/// cuts off anything above that.
fn scaled(source: &RgbaImage, side: u32) -> RgbaImage {
    if source.width() == side {
        return source.clone();
    }
    let premultiplied = Rgba32FImage::from_fn(source.width(), source.height(), |x, y| {
        let [r, g, b, a] = source.get_pixel(x, y).0.map(|c| f32::from(c) / 255.0);
        image::Rgba([r * a, g * a, b * a, a])
    });
    let small = imageops::resize(&premultiplied, side, side, imageops::FilterType::Triangle);
    RgbaImage::from_fn(side, side, |x, y| {
        let [r, g, b, a] = small.get_pixel(x, y).0;
        if a <= 0.0 {
            return image::Rgba([0; 4]);
        }
        let colour = |c: f32| (c / a * 255.0).round() as u8;
        image::Rgba([colour(r), colour(g), colour(b), (a * 255.0).round() as u8])
    })
}

fn encode_png(image: &RgbaImage) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, ImageFormat::Png)
        .expect("an RGBA image in memory can always be written as PNG");
    bytes.into_inner()
}

fn icns(entries: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let total = 8 + entries.iter().map(|(_, png)| 8 + png.len()).sum::<usize>();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"icns");
    out.extend_from_slice(&(total as u32).to_be_bytes());
    for (kind, png) in entries {
        out.extend_from_slice(*kind);
        out.extend_from_slice(&(8 + png.len() as u32).to_be_bytes());
        out.extend_from_slice(png);
    }
    out
}

/// One picture the way Windows stores it: a PNG at 256 pixels, a bitmap below
/// that, because installers and older dialogs read nothing else there.
fn windows_image(image: &RgbaImage) -> Vec<u8> {
    let side = image.width();
    if side >= 256 {
        return encode_png(image);
    }
    let mask_row = side.div_ceil(32) as usize * 4;
    let mut out = Vec::new();
    out.extend_from_slice(&40u32.to_le_bytes()); // BITMAPINFOHEADER
    out.extend_from_slice(&side.to_le_bytes());
    out.extend_from_slice(&(side * 2).to_le_bytes()); // colour and mask
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&[0; 24]); // uncompressed; the rest is optional
    for y in (0..side).rev() {
        for x in 0..side {
            let [r, g, b, a] = image.get_pixel(x, y).0;
            out.extend_from_slice(&[b, g, r, a]);
        }
    }
    // The 1-bit mask, for readers that ignore alpha.
    for y in (0..side).rev() {
        let mut row = vec![0u8; mask_row];
        for x in (0..side).filter(|x| image.get_pixel(*x, y).0[3] == 0) {
            row[x as usize / 8] |= 0x80 >> (x % 8);
        }
        out.extend_from_slice(&row);
    }
    out
}

/// The part of a directory entry that `.ico` files and resources share.
fn directory_entry(side: u32, length: usize) -> Vec<u8> {
    let side = if side >= 256 { 0 } else { side as u8 };
    let mut out = vec![side, side, 0, 0];
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&(length as u32).to_le_bytes());
    out
}

fn directory_header(count: usize) -> Vec<u8> {
    [0u16, 1, count as u16]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect()
}

fn ico(images: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = directory_header(images.len());
    let mut offset = 6 + 16 * images.len();
    for (side, data) in images {
        out.extend(directory_entry(*side, data.len()));
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += data.len();
    }
    for (_, data) in images {
        out.extend_from_slice(data);
    }
    out
}

/// A compiled resource (`.res`), which the MSVC linker takes as an input file.
fn resource(images: &[(u32, Vec<u8>)]) -> Vec<u8> {
    const ICON: u16 = 3;
    const GROUP_ICON: u16 = 14;

    fn push(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&32u32.to_le_bytes()); // size of this header
        for v in [0xFFFF, kind, 0xFFFF, id] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&0u32.to_le_bytes());
        let (flags, language) = if kind == 0 {
            (0, 0)
        } else {
            (0x1010u16, 0x0409u16)
        };
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&language.to_le_bytes());
        out.extend_from_slice(&[0; 8]);
        out.extend_from_slice(data);
        out.resize(out.len().next_multiple_of(4), 0);
    }

    let mut out = Vec::new();
    push(&mut out, 0, 0, &[]); // the empty entry that marks a 32-bit file
    let mut group = directory_header(images.len());
    for (i, (side, data)) in images.iter().enumerate() {
        let id = i as u16 + 1;
        push(&mut out, ICON, id, data);
        group.extend(directory_entry(*side, data.len()));
        group.extend_from_slice(&id.to_le_bytes());
    }
    // Explorer shows the group with the lowest id.
    push(&mut out, GROUP_ICON, 1, &group);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(width: u32, height: u32) -> Vec<u8> {
        encode_png(&RgbaImage::from_fn(width, height, |x, _| {
            if x < width / 2 {
                image::Rgba([200, 40, 20, 255])
            } else {
                image::Rgba([0, 0, 0, 0])
            }
        }))
    }

    fn named<'a>(files: &'a [IconFile], name: &str) -> &'a [u8] {
        &files.iter().find(|f| f.name == name).expect(name).bytes
    }

    fn u32_at(bytes: &[u8], at: usize) -> usize {
        u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
    }

    #[test]
    fn a_picture_that_cannot_be_an_icon_is_refused() {
        assert!(matches!(icon_files(b"no"), Err(IconError::Unreadable(_))));
        assert_eq!(
            icon_files(&source(600, 512)),
            Err(IconError::NotSquare {
                width: 600,
                height: 512
            })
        );
        assert_eq!(icon_files(&source(256, 256)), Err(IconError::TooSmall(256)));
    }

    #[test]
    fn the_icns_lengths_add_up_and_nothing_is_enlarged() {
        let files = icon_files(&source(512, 512)).unwrap();
        let icns = named(&files, "AppIcon.icns");
        let be = |at: usize| u32::from_be_bytes(icns[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!(&icns[..4], b"icns");
        assert_eq!(be(4), icns.len());
        let (mut at, mut kinds) = (8, Vec::new());
        while at < icns.len() {
            kinds.push(icns[at..at + 4].to_vec());
            assert_eq!(&icns[at + 9..at + 12], b"PNG");
            at += be(at + 4);
        }
        assert_eq!(at, icns.len());
        assert!(kinds.contains(&b"ic09".to_vec()));
        assert!(!kinds.contains(&b"ic10".to_vec()), "1024 from a 512 source");
    }

    #[test]
    fn every_ico_entry_points_at_its_picture() {
        let files = icon_files(&source(512, 512)).unwrap();
        let ico = named(&files, "icon.ico");
        let mut end = 6 + 16 * WINDOWS.len();
        for (i, side) in WINDOWS.iter().enumerate() {
            let entry = 6 + 16 * i;
            let (length, offset) = (u32_at(ico, entry + 8), u32_at(ico, entry + 12));
            assert_eq!(ico[entry] as u32, side % 256);
            assert_eq!(offset, end);
            if *side < 256 {
                assert_eq!(u32_at(ico, offset), 40, "a bitmap header");
                assert_eq!(u32_at(ico, offset + 8) as u32, side * 2);
            } else {
                assert_eq!(&ico[offset + 1..offset + 4], b"PNG");
            }
            end = offset + length;
        }
        assert_eq!(end, ico.len());
    }

    #[test]
    fn the_resource_holds_every_picture_and_one_group() {
        let files = icon_files(&source(512, 512)).unwrap();
        let res = named(&files, "icon.res");
        let (mut at, mut kinds) = (0, Vec::new());
        while at < res.len() {
            kinds.push(u16::from_le_bytes([res[at + 10], res[at + 11]]));
            at = (at + u32_at(res, at + 4) + u32_at(res, at)).next_multiple_of(4);
        }
        assert_eq!(at, res.len());
        let mut expected = vec![0];
        expected.extend([3; WINDOWS.len()]);
        expected.push(14);
        assert_eq!(kinds, expected);
    }

    #[test]
    fn a_gradient_keeps_its_shades() {
        let gradient = RgbaImage::from_fn(512, 512, |x, _| {
            let shade = (x / 2) as u8;
            image::Rgba([shade, 255 - shade, 90, 255])
        });
        let files = icon_files(&encode_png(&gradient)).unwrap();
        let small = image::load_from_memory(named(&files, "128x128.png"))
            .unwrap()
            .into_rgba8();
        for x in 2..126 {
            let [r, g, b, a] = small.get_pixel(x, 64).0;
            let expected = (x * 2) as u8;
            assert!(r.abs_diff(expected) <= 2, "{x}: {r} vs {expected}");
            assert!(g.abs_diff(255 - expected) <= 2);
            assert_eq!((b, a), (90, 255));
        }
    }

    #[test]
    fn the_edge_of_the_shape_keeps_its_colour() {
        let files = icon_files(&source(513, 513)).unwrap();
        let small = image::load_from_memory(named(&files, "16x16.png"))
            .unwrap()
            .into_rgba8();
        let edge: Vec<_> = small
            .pixels()
            .filter(|p| (1..255).contains(&p[3]))
            .collect();
        assert!(!edge.is_empty());
        for p in edge {
            assert!(p[0].abs_diff(200) <= 1 && p[1].abs_diff(40) <= 1, "{p:?}");
        }
    }
}
