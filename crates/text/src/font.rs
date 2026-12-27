//! Font sources: **bundled Inter** plus system fallback.
//!
//! Why Inter (REKOMENDASI §3.6): SF Pro cannot be shipped because of Apple's
//! license, whereas Inter is open (SIL OFL 1.1), feels very close to SF, and
//! version 4 carries an `opsz` (optical size) axis. What is bundled here is
//! `InterVariable.ttf` — a single variable font file covering the whole weight
//! range, so `weight(600)` is an axis setting rather than a second file.
//!
//! System fallback is still mandatory: Inter contains no CJK, Arabic, or emoji.
//! System fonts cover those (§3.3 "per-platform font fallback"), and cosmic-text
//! picks them per script.
//!
//! ```
//! use silka_text::{FontOptions, TextEngine, BUNDLED_UI_FONT};
//!
//! // An application wants both: Inter for the UI, the system for everything
//! // Inter does not cover.
//! let full = FontOptions {
//!     bundled_ui_font: true,
//!     system_fonts: true,
//! };
//! assert!(full.system_fonts);
//!
//! // Tests and CI want neither surprise nor a font scan: the same machine
//! // must produce the same glyph metrics as any other.
//! let deterministic = FontOptions::bundled_only();
//! assert!(deterministic.bundled_ui_font);
//! assert!(!deterministic.system_fonts);
//!
//! let engine = TextEngine::with_fonts(deterministic);
//! assert!(engine.ui_family().is_some());
//!
//! // The bundled file is a single variable font, which is why `weight(600)`
//! // is an axis setting and not a second file to ship.
//! assert!(BUNDLED_UI_FONT.len() > 1024);
//! ```

use std::sync::Arc;

use cosmic_text::{Family, FontSystem};

use crate::style::FontFamily;

/// The UI font file bundled into the binary.
///
/// A single **variable** font covering the whole weight range, which is why
/// asking for semibold is an axis setting rather than a second file to ship.
/// It is loaded automatically whenever [`FontOptions::bundled_ui_font`] is set,
/// so applications rarely touch this constant directly — it is exposed for the
/// cases that need the raw bytes, such as embedding the same face into an
/// exported PDF or handing it to a second engine.
///
/// License: SIL Open Font License 1.1 — see `assets/fonts/LICENSE-Inter.txt`.
///
/// ```
/// use silka_text::BUNDLED_UI_FONT;
///
/// // A real TrueType/OpenType file, compiled into the binary — there is no
/// // font path to get wrong at runtime and nothing to install on the user's
/// // machine.
/// assert!(BUNDLED_UI_FONT.len() > 100_000);
/// assert_eq!(&BUNDLED_UI_FONT[..4], b"\x00\x01\x00\x00");
/// ```
pub const BUNDLED_UI_FONT: &[u8] = include_bytes!("../assets/fonts/InterVariable.ttf");

/// Where fonts come from when a [`crate::TextEngine`] is created.
///
/// ```
/// use silka_text::{FontOptions, TextEngine};
///
/// // Applications want the default: bundled Inter plus system fallback for
/// // the CJK, Arabic, and emoji Inter does not cover.
/// assert!(FontOptions::default().system_fonts);
///
/// // Tests and CI want determinism, because no two machines have the same
/// // font list. `TextEngine::bundled_only()` is the shorthand for this.
/// let deterministic = FontOptions::bundled_only();
/// assert!(!deterministic.system_fonts);
/// let _engine = TextEngine::with_fonts(deterministic);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FontOptions {
    /// Load the bundled UI font (Inter). Almost always what you want.
    pub bundled_ui_font: bool,
    /// Load system fonts as fallback (CJK, Arabic, emoji).
    ///
    /// Turning this off makes results **deterministic** — which is what unit
    /// tests and CI use, since CI machines each have a different font list.
    pub system_fonts: bool,
}

impl Default for FontOptions {
    fn default() -> Self {
        Self {
            bundled_ui_font: true,
            system_fonts: true,
        }
    }
}

impl FontOptions {
    /// Bundled font only — fast and deterministic, no fallback.
    pub fn bundled_only() -> Self {
        Self {
            bundled_ui_font: true,
            system_fonts: false,
        }
    }
}

/// The result of loading fonts.
pub(crate) struct LoadedFonts {
    pub(crate) system: FontSystem,
    /// The UI font's family name as reported by the file itself — read from the
    /// font rather than guessed as a constant.
    pub(crate) ui_family: Option<String>,
}

pub(crate) fn load(options: FontOptions) -> LoadedFonts {
    // `FontSystem::new` also detects the OS locale (which matters for picking
    // the right Han font). Deterministic mode skips that deliberately.
    let mut system = if options.system_fonts {
        FontSystem::new()
    } else {
        FontSystem::new_with_locale_and_db("en-US".to_string(), fontdb::Database::new())
    };

    let mut ui_family = None;
    if options.bundled_ui_font {
        let db = system.db_mut();
        let ids = db.load_font_source(fontdb::Source::Binary(Arc::new(BUNDLED_UI_FONT)));
        ui_family = ids
            .first()
            .and_then(|id| db.face(*id))
            .and_then(|face| face.families.first())
            .map(|(name, _)| name.clone());
        // The file covers every weight, but a face is listed under one, and the
        // matcher only takes a family for certain when the weight agrees too.
        // Under 400 alone, bold text goes to whichever system font has a bold
        // face (Menlo, on macOS).
        if let Some(face) = ids.first().and_then(|id| db.face(*id)).cloned() {
            for weight in (100..=900).step_by(100).filter(|w| *w != face.weight.0) {
                db.push_face_info(fontdb::FaceInfo {
                    weight: fontdb::Weight(weight),
                    ..face.clone()
                });
            }
        }
        if let Some(name) = ui_family.clone() {
            // Generic sans-serif points at our UI font too, so text never falls
            // back to cosmic-text's default ("Open Sans"), which may not exist
            // on this machine.
            db.set_sans_serif_family(name);
        }
    }

    LoadedFonts { system, ui_family }
}

/// Translate the framework's semantic family into a cosmic-text family.
pub(crate) fn family_for<'a>(family: &'a FontFamily, ui_family: Option<&'a str>) -> Family<'a> {
    match family {
        FontFamily::Ui => match ui_family {
            Some(name) => Family::Name(name),
            None => Family::SansSerif,
        },
        FontFamily::SansSerif => Family::SansSerif,
        FontFamily::Serif => Family::Serif,
        FontFamily::Monospace => Family::Monospace,
        FontFamily::Named(name) => Family::Name(name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every weight comes out of the bundled font even with system fonts loaded.
    #[test]
    fn no_weight_falls_through_to_a_system_font() {
        use crate::{FontWeight, TextConstraints, TextEngine, TextStyle};
        let mut bundled = TextEngine::bundled_only();
        let mut with_system = TextEngine::with_fonts(FontOptions::default());
        for weight in [400, 500, 600, 700, 800, 900] {
            let style = TextStyle::new().size(20.0).weight(FontWeight(weight));
            let expected = bundled.measure("Illustration", &style, TextConstraints::UNBOUNDED);
            let got = with_system.measure("Illustration", &style, TextConstraints::UNBOUNDED);
            assert_eq!(got, expected, "weight {weight}");
        }
    }

    #[test]
    fn bundled_font_ships_in_the_binary_and_is_truetype() {
        assert!(
            BUNDLED_UI_FONT.len() > 100_000,
            "the bundled font is too small: {}",
            BUNDLED_UI_FONT.len()
        );
        // sfnt tag: 0x00010000 (TrueType) or "OTTO".
        let tag = &BUNDLED_UI_FONT[..4];
        assert!(
            tag == [0x00, 0x01, 0x00, 0x00] || tag == b"OTTO",
            "tag: {tag:?}"
        );
    }

    #[test]
    fn bundled_only_loads_one_family_at_nine_weights() {
        let loaded = load(FontOptions::bundled_only());
        let family = loaded.ui_family.expect("the bundled font names itself");
        let mut weights: Vec<u16> = Vec::new();
        for face in loaded.system.db().faces() {
            assert_eq!(face.families[0].0, family);
            weights.push(face.weight.0);
        }
        weights.sort_unstable();
        assert_eq!(weights, [100, 200, 300, 400, 500, 600, 700, 800, 900]);
    }

    #[test]
    fn ui_family_points_to_the_bundled_font() {
        let loaded = load(FontOptions::bundled_only());
        let name = loaded.ui_family.clone().unwrap();
        assert_eq!(
            family_for(&FontFamily::Ui, loaded.ui_family.as_deref()),
            Family::Name(&name)
        );
    }

    #[test]
    fn without_the_bundled_font_ui_falls_back_to_sans_serif() {
        assert_eq!(family_for(&FontFamily::Ui, None), Family::SansSerif);
    }

    #[test]
    fn generic_families_are_mapped_as_is() {
        assert_eq!(family_for(&FontFamily::Monospace, None), Family::Monospace);
        assert_eq!(family_for(&FontFamily::Serif, None), Family::Serif);
        let brand = FontFamily::named("Acme Sans");
        assert_eq!(family_for(&brand, None), Family::Name("Acme Sans"));
    }
}
