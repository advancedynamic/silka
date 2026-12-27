//! The application's icon while it runs: the Dock, the taskbar and the window.
//!
//! An installed application also has an icon on disk, which is what Finder,
//! Explorer and the launcher show before it starts. Those files are made from
//! the same PNG by `silka-icons` (in `silka-dist`); see `docs/RELEASE.md`.

use winit::window::Window;

use crate::image::RgbaImage;

#[cfg(target_os = "macos")]
use objc2::{rc::Retained, AnyThread, MainThreadMarker};
#[cfg(target_os = "macos")]
use objc2_app_kit::{
    NSApplication, NSBitmapFormat, NSBitmapImageRep, NSDeviceRGBColorSpace, NSImage,
};
#[cfg(target_os = "macos")]
use objc2_foundation::{NSBundle, NSSize, NSString};

/// Give the running application its Dock icon.
///
/// macOS has no icon per window, so the window is not used. An application
/// started from a bundle that names an icon keeps that one: the system has
/// already fitted it to the shape of the other icons in the Dock.
#[cfg(target_os = "macos")]
pub(crate) fn apply(icon: &RgbaImage, _window: &Window) -> Result<(), String> {
    if bundle_has_icon() {
        return Ok(());
    }
    let mtm = MainThreadMarker::new().ok_or("the icon must be set on the main thread")?;
    let size = NSSize::new(icon.width() as f64, icon.height() as f64);
    let image = ns_image(icon, size).ok_or("AppKit could not hold the image")?;
    // SAFETY: called on the main thread, with an image AppKit owns a copy of.
    unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&image)) };
    Ok(())
}

#[cfg(target_os = "macos")]
fn bundle_has_icon() -> bool {
    let bundle = NSBundle::mainBundle();
    ["CFBundleIconFile", "CFBundleIconName"].iter().any(|key| {
        bundle
            .objectForInfoDictionaryKey(&NSString::from_str(key))
            .is_some()
    })
}

/// Give the window its title bar and taskbar icons.
///
/// Windows shows the two at different sizes and scales a wrong one badly, so
/// each is made at the size this display uses.
#[cfg(target_os = "windows")]
pub(crate) fn apply(icon: &RgbaImage, window: &Window) -> Result<(), String> {
    use winit::platform::windows::WindowExtWindows;

    let scale = window.scale_factor();
    let side = |points: f64| (points * scale).round() as u32;
    window.set_window_icon(Some(winit_icon(icon, side(16.0))?));
    window.set_taskbar_icon(Some(winit_icon(icon, side(32.0))?));
    Ok(())
}

/// Give the window its icon on X11.
///
/// Wayland has no such request: the desktop finds the icon through the
/// `.desktop` file whose name or `StartupWMClass` is the window's app id, which
/// [`identify`] sets.
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub(crate) fn apply(icon: &RgbaImage, window: &Window) -> Result<(), String> {
    window.set_window_icon(Some(winit_icon(icon, 128)?));
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn winit_icon(icon: &RgbaImage, side: u32) -> Result<winit::window::Icon, String> {
    winit::window::Icon::from_rgba(icon.fitted(side).into_rgba(), side, side)
        .map_err(|e| e.to_string())
}

/// Name the window after the executable, as X11 already does by default.
///
/// Without a name a Wayland window has no app id, and the desktop cannot match
/// it to an installed application or its icon.
#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
pub(crate) fn identify(
    attributes: winit::window::WindowAttributes,
) -> winit::window::WindowAttributes {
    use winit::platform::wayland::WindowAttributesExtWayland;

    let name = std::env::args_os().next().and_then(|path| {
        let name = std::path::Path::new(&path).file_name()?;
        Some(name.to_str()?.to_owned())
    });
    match name {
        Some(name) => attributes.with_name(name.clone(), name),
        None => attributes,
    }
}

/// An image as an `NSImage` that is `size` **logical points** large.
///
/// The bitmap is created with AppKit owning the buffer (`planes` is null) and
/// the bytes are copied in row by row: the variant that borrows the caller's
/// buffer does **not** copy it, and our `RgbaImage` is about to go out of
/// scope.
#[cfg(target_os = "macos")]
pub(crate) fn ns_image(image: &RgbaImage, size: NSSize) -> Option<Retained<NSImage>> {
    let width = image.width() as isize;
    let height = image.height() as isize;

    // SAFETY: an AppKit string constant, valid for the life of the process.
    let color_space = unsafe { NSDeviceRGBColorSpace };

    // SAFETY: `planes` is null, which asks AppKit to allocate and own the
    // buffer; every other argument describes the 8-bit RGBA layout `RgbaImage`
    // guarantees.
    let rep = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bitmapFormat_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            core::ptr::null_mut(),
            width,
            height,
            8,
            4,
            true,
            false,
            color_space,
            // `RgbaImage` is documented as **not** premultiplied; saying so is
            // the difference between a clean preview and a dark halo.
            NSBitmapFormat::AlphaNonpremultiplied,
            0,
            0,
        )
    }?;

    let dest = rep.bitmapData();
    if dest.is_null() {
        return None;
    }
    let stride = rep.bytesPerRow() as usize;
    let row_bytes = image.width() as usize * 4;
    let src = image.rgba();
    for row in 0..image.height() as usize {
        // SAFETY: `dest` is a buffer AppKit allocated for `height` rows of
        // `stride` bytes, and `row_bytes <= stride` because the bitmap has the
        // same width and 4 bytes per pixel.
        unsafe {
            core::ptr::copy_nonoverlapping(
                src[row * row_bytes..].as_ptr(),
                dest.add(row * stride),
                row_bytes,
            );
        }
    }

    rep.setSize(size);
    let result = NSImage::initWithSize(NSImage::alloc(), size);
    result.addRepresentation(&rep);
    Some(result)
}
