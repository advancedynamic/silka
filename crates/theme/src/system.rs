//! OS settings that reshape the tokens: accent color and reduce transparency
//! (INTEGRASI-NATIVE §6).
//!
//! Live dark mode already has a path — [`Theme::with_appearance`] rebuilds
//! every token from `(Preset, Appearance)`. The two settings here work the same
//! way: they are **pure transforms of a theme**, so the platform layer only has
//! to read a number from the OS and hand it over. Nothing caches, nothing needs
//! invalidating.
//!
//! ```
//! use silka_paint::Color;
//! use silka_theme::{Appearance, ColorToken, Theme, Transparency};
//!
//! // The user picked pink as their system accent.
//! let t = Theme::cupertino(Appearance::Light).with_accent(Color::hex(0xFF2D55));
//! assert_eq!(t.color.accent, Color::hex(0xFF2D55));
//! // The rest of the accent family follows — a widget that names
//! // `AccentHover` never learns where the color came from.
//! assert_ne!(t.color.accent_hover, Theme::cupertino(Appearance::Light).color.accent_hover);
//!
//! // "Reduce transparency" leaves no token translucent on a surface.
//! let t = t.with_transparency(Transparency::Reduced);
//! assert_eq!(t.resolve(ColorToken::AccentMuted).a, 1.0);
//! ```

use silka_paint::{linear_to_srgb, Color};

use crate::{Appearance, ColorToken, Theme};

/// The user's transparency preference, from the OS accessibility settings.
///
/// macOS: "Reduce transparency"; Windows: *Transparency effects* off; GNOME:
/// no vibrancy at all. The rule (INTEGRASI-NATIVE §6) is the same everywhere:
/// **no blur, and no token that stays translucent over its backdrop**.
///
/// ```
/// use silka_paint::Color;
/// use silka_theme::{flatten, Transparency};
///
/// // The platform layer hands over a boolean; this is the whole conversion.
/// let pref = Transparency::from_reduced(true);
/// assert!(pref.is_reduced());
///
/// // Reduced transparency means flattening a translucent token against its
/// // backdrop **once**, instead of blending it on every frame.
/// let opaque = flatten(Color::WHITE.with_alpha(0.4), Color::BLACK);
/// assert_eq!(opaque.a, 1.0);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Transparency {
    /// Materials and translucent tokens exactly as the preset wrote them.
    #[default]
    Full,
    /// The user asked for opaque surfaces.
    Reduced,
}

impl Transparency {
    /// Build from the platform's boolean flag.
    pub fn from_reduced(reduced: bool) -> Self {
        if reduced {
            Transparency::Reduced
        } else {
            Transparency::Full
        }
    }

    /// True when the user asked for opaque surfaces.
    pub fn is_reduced(self) -> bool {
        matches!(self, Transparency::Reduced)
    }

    /// Short name for logs.
    pub const fn label(self) -> &'static str {
        match self {
            Transparency::Full => "full",
            Transparency::Reduced => "reduced",
        }
    }
}

/// The WCAG relative luminance of a color, ignoring its alpha.
///
/// This is the "how bright does a human read this as" number — computed in
/// **linear** space, which is why a 50% grey does not come out at 0.5.
///
/// ```
/// use silka_paint::Color;
/// use silka_theme::relative_luminance;
///
/// assert_eq!(relative_luminance(Color::BLACK), 0.0);
/// assert!((relative_luminance(Color::WHITE) - 1.0).abs() < 1e-5);
///
/// // Green dominates the formula, blue barely registers — which is exactly
/// // why "is this text readable?" cannot be answered by eye.
/// let green = relative_luminance(Color::hex(0x00FF00));
/// let blue = relative_luminance(Color::hex(0x0000FF));
/// assert!(green > blue * 9.0);
/// ```
pub fn relative_luminance(color: Color) -> f32 {
    let [r, g, b, _] = color.to_linear();
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// The WCAG contrast ratio between two opaque colors, from 1.0 to 21.0.
///
/// The thresholds worth remembering: **4.5** for body text, **3.0** for large
/// text and UI components. Both presets are checked against these by their own
/// unit tests rather than by review.
///
/// ```
/// use silka_paint::Color;
/// use silka_theme::{contrast_ratio, Appearance, ColorToken, Theme};
///
/// // The extremes bracket the scale.
/// assert!((contrast_ratio(Color::BLACK, Color::WHITE) - 21.0).abs() < 0.1);
/// assert_eq!(contrast_ratio(Color::WHITE, Color::WHITE), 1.0);
///
/// // The order of the arguments never matters.
/// let (a, b) = (Color::hex(0x0A84FF), Color::hex(0x1C1C1E));
/// assert_eq!(contrast_ratio(a, b), contrast_ratio(b, a));
///
/// // Which is how a preset proves its own label token is readable.
/// let t = Theme::cupertino(Appearance::Dark);
/// let ratio = contrast_ratio(
///     t.color_of(ColorToken::Label),
///     t.color_of(ColorToken::Background),
/// );
/// assert!(ratio >= 4.5, "body text must clear the WCAG AA threshold");
/// ```
pub fn contrast_ratio(a: Color, b: Color) -> f32 {
    let (x, y) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if x >= y { (x, y) } else { (y, x) };
    (hi + 0.05) / (lo + 0.05)
}

/// Composite `top` over `bottom` in **linear** space and return an opaque
/// color.
///
/// This is what "reduce transparency" does to a token: the translucency is
/// resolved once, up front, instead of by the blender at paint time. Doing it
/// in linear space matters — the same operation in sRGB space darkens midtones
/// visibly.
///
/// ```
/// use silka_paint::Color;
/// use silka_theme::flatten;
///
/// // The result is always opaque: that is the point — nothing is left for the
/// // blender to do at paint time.
/// let separator = Color::WHITE.with_alpha(0.2);
/// let onto = Color::hex(0x1C1C1E);
/// let solid = flatten(separator, onto);
/// assert_eq!(solid.a, 1.0);
///
/// // A fully transparent top leaves the bottom exactly as it was…
/// assert_eq!(flatten(Color::WHITE.with_alpha(0.0), onto), onto);
/// // …and a fully opaque one replaces it (to within float round-tripping
/// // through linear space and back).
/// assert!((flatten(Color::WHITE, onto).r - 1.0).abs() < 1e-6);
///
/// // Between those it lands between the two, brighter than the backdrop.
/// assert!(solid.r > onto.r && solid.r < 1.0);
/// ```
pub fn flatten(top: Color, bottom: Color) -> Color {
    let a = top.a.clamp(0.0, 1.0);
    let [tr, tg, tb, _] = top.to_linear();
    let [br, bg, bb, _] = bottom.to_linear();
    let mix = |t: f32, b: f32| linear_to_srgb(t * a + b * (1.0 - a));
    Color::srgba(mix(tr, br), mix(tg, bg), mix(tb, bb), 1.0)
}

/// The minimum contrast at which white content is still allowed to win.
///
/// 3.0 is the WCAG threshold for large text and UI components — which is
/// exactly what content on an accent is.
const WHITE_PREFERENCE_MIN: f32 = 3.0;

/// The color that reads best on top of `background`: black or white.
///
/// Used for `on_accent` when the accent comes from the OS — a yellow system
/// accent needs black content, a blue one needs white, and the framework does
/// not get to guess.
///
/// Note that this is **not** "whichever number is larger". Black beats white on
/// systemBlue by the raw WCAG ratio (5.8 against 3.6), yet every desktop on
/// earth puts white on a blue button, and a framework that inverted that would
/// look broken rather than accessible. So white wins whenever it clears the
/// 3:1 bar for UI components, and black takes over only when white genuinely
/// falls below it — which is what happens on yellow, orange, and green.
pub fn best_contrast_on(background: Color) -> Color {
    if contrast_ratio(Color::WHITE, background) >= WHITE_PREFERENCE_MIN {
        Color::WHITE
    } else {
        Color::BLACK
    }
}

/// How far hover/pressed move away from the base accent, per appearance.
///
/// In light mode a pressed control gets **darker**, in dark mode it gets
/// **lighter** — the same direction both first-party presets already take.
const HOVER_SHIFT: f32 = 0.12;
const PRESSED_SHIFT: f32 = 0.24;

/// Alpha of the soft accent (badges, selected rows) per appearance — matched to
/// the Cupertino preset so an OS accent lands at the density widgets expect.
const MUTED_ALPHA_LIGHT: f32 = 0.15;
const MUTED_ALPHA_DARK: f32 = 0.24;
const FOCUS_ALPHA_LIGHT: f32 = 0.55;
const FOCUS_ALPHA_DARK: f32 = 0.65;
const SELECTION_ALPHA_LIGHT: f32 = 0.25;
const SELECTION_ALPHA_DARK: f32 = 0.35;

/// The scrim may not become see-through-thin under reduce transparency: a
/// modal still has to read as "everything behind me is inactive".
const SCRIM_MIN_ALPHA_REDUCED: f32 = 0.55;

impl Theme {
    /// This theme with its **whole accent family** rebuilt from one color.
    ///
    /// This is the path the OS accent color takes (INTEGRASI-NATIVE §6): macOS
    /// `AppleAccentColor`, the Windows colorization color. A widget names
    /// [`ColorToken::AccentHover`] or [`ColorToken::OnAccent`] and never learns
    /// whether the color came from the preset or from System Settings.
    ///
    /// What is derived, and why it is derived rather than asked for:
    ///
    /// - `accent_hover` / `accent_pressed` — darker in light mode, lighter in
    ///   dark mode, so a pressed control keeps reading as pressed under a
    ///   yellow accent just as it does under a blue one.
    /// - `accent_muted`, `focus_ring`, `selection` — the same color at the
    ///   alpha the presets already use.
    /// - `on_accent` — black or white, whichever has more contrast. The OS lets
    ///   users pick a yellow accent; white-on-yellow is unreadable, so this is
    ///   not a constant.
    pub fn with_accent(mut self, accent: Color) -> Self {
        let accent = accent.with_alpha(1.0);
        let (toward, muted, focus, selection) = match self.appearance {
            Appearance::Light => (
                Color::BLACK,
                MUTED_ALPHA_LIGHT,
                FOCUS_ALPHA_LIGHT,
                SELECTION_ALPHA_LIGHT,
            ),
            Appearance::Dark => (
                Color::WHITE,
                MUTED_ALPHA_DARK,
                FOCUS_ALPHA_DARK,
                SELECTION_ALPHA_DARK,
            ),
        };
        self.color.accent = accent;
        self.color.accent_hover = accent.lerp(toward, HOVER_SHIFT).with_alpha(1.0);
        self.color.accent_pressed = accent.lerp(toward, PRESSED_SHIFT).with_alpha(1.0);
        self.color.accent_muted = accent.with_alpha(muted);
        self.color.on_accent = best_contrast_on(accent);
        self.color.focus_ring = accent.with_alpha(focus);
        self.color.selection = accent.with_alpha(selection);
        self
    }

    /// This theme with the text-selection color pinned.
    ///
    /// macOS keeps `AppleHighlightColor` separate from the accent — the user
    /// can have a blue accent and a green selection — so the platform layer
    /// applies it after [`Theme::with_accent`].
    pub fn with_selection(mut self, selection: Color) -> Self {
        self.color.selection = selection;
        self
    }

    /// This theme under the user's transparency preference.
    ///
    /// Under [`Transparency::Reduced`] every translucent token is composited
    /// once over the surface it normally sits on, so nothing is left for the
    /// blender to see through; the focus ring becomes fully opaque, and the
    /// scrim is *strengthened* rather than flattened — a modal dimmer that
    /// stops dimming would remove the very separation the setting asks for.
    ///
    /// The approximation is deliberate and named: a hover fill flattened over
    /// `surface` is a hair off when the control actually sits on
    /// `surface_elevated`. Choosing one opaque value **is** what the OS setting
    /// asks for; the alternative is per-widget backdrop tracking, which is a
    /// layer system, not a color token.
    pub fn with_transparency(self, transparency: Transparency) -> Self {
        if transparency == Transparency::Full {
            return self;
        }
        let background = self.color.surface;
        let mut out = self.map_colors(|token, color| match token {
            // The dimmer keeps its job; it only gets firmer.
            ColorToken::Scrim => color.with_alpha(color.a.max(SCRIM_MIN_ALPHA_REDUCED)),
            // A focus ring is legibility, not decoration.
            ColorToken::FocusRing => color.with_alpha(1.0),
            _ if color.a < 1.0 => flatten(color, background),
            _ => color,
        });
        // Selection sits *behind text*: flattening it over the surface is right,
        // but it must not end up so dark that the label on top disappears.
        if contrast_ratio(out.color.label, out.color.selection) < 3.0 {
            out.color.selection = out.color.selection.lerp(background, 0.35).with_alpha(1.0);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ColorToken, Preset};

    #[test]
    fn os_accent_replaces_the_whole_accent_family() {
        let red = Color::hex(0xFF3B30);
        for preset in Preset::ALL {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance).with_accent(red);
                assert_eq!(t.color.accent, red);
                assert_ne!(
                    t.color.accent_hover, t.color.accent,
                    "{preset:?}/{appearance:?}: hover must differ from base"
                );
                assert_ne!(t.color.accent_pressed, t.color.accent_hover);
                assert_eq!(t.color.accent_muted.with_alpha(1.0), red);
                assert_eq!(t.color.focus_ring.with_alpha(1.0), red);
            }
        }
    }

    #[test]
    fn os_accent_does_not_touch_tokens_outside_its_family() {
        let origin = Theme::cupertino(Appearance::Dark);
        let t = origin.with_accent(Color::hex(0x30D158));
        for token in ColorToken::ALL {
            let family = matches!(
                token,
                ColorToken::Accent
                    | ColorToken::AccentHover
                    | ColorToken::AccentPressed
                    | ColorToken::AccentMuted
                    | ColorToken::OnAccent
                    | ColorToken::FocusRing
                    | ColorToken::Selection
            );
            if !family {
                assert_eq!(
                    t.color.get(token),
                    origin.color.get(token),
                    "{} changed too",
                    token.name()
                );
            }
        }
        // Geometry is not a color; the OS accent may never move the layout.
        assert_eq!(t.radius, origin.radius);
        assert_eq!(t.spacing, origin.spacing);
    }

    #[test]
    fn pressed_is_darker_in_light_and_lighter_in_dark() {
        let blue = Color::hex(0x007AFF);
        let light = Theme::cupertino(Appearance::Light).with_accent(blue);
        assert!(relative_luminance(light.color.accent_pressed) < relative_luminance(blue));
        let dark = Theme::cupertino(Appearance::Dark).with_accent(blue);
        assert!(relative_luminance(dark.color.accent_pressed) > relative_luminance(blue));
    }

    #[test]
    fn text_on_a_yellow_accent_becomes_black() {
        // The real failure this exists to prevent: macOS lets the user pick a
        // yellow accent, and white-on-yellow cannot be read.
        let yellow = Theme::cupertino(Appearance::Light).with_accent(Color::hex(0xFFCC00));
        assert_eq!(yellow.color.on_accent, Color::BLACK);
        // …while blue keeps the white content every desktop uses, even though
        // black scores higher on the raw WCAG ratio.
        let blue = Theme::cupertino(Appearance::Light).with_accent(Color::hex(0x0A84FF));
        assert_eq!(blue.color.on_accent, Color::WHITE);
        for color in [0xFFCC00, 0x0A84FF, 0xFF375F, 0x30D158, 0x8E8E93] {
            let t = Theme::tailwind(Appearance::Dark).with_accent(Color::hex(color));
            assert!(
                contrast_ratio(t.color.on_accent, t.color.accent) >= 3.0,
                "{color:#08X}: the contrast of the content against the accent is too low"
            );
        }
    }

    #[test]
    fn selection_may_differ_from_the_accent() {
        let t = Theme::cupertino(Appearance::Light)
            .with_accent(Color::hex(0x007AFF))
            .with_selection(Color::hex(0xB3E5C7));
        assert_eq!(t.color.selection, Color::hex(0xB3E5C7));
        assert_eq!(t.color.accent, Color::hex(0x007AFF));
    }

    #[test]
    fn full_transparency_changes_nothing() {
        for preset in Preset::ALL {
            let t = Theme::new(preset, Appearance::Dark);
            assert_eq!(t.with_transparency(Transparency::Full), t);
        }
    }

    #[test]
    fn reduce_transparency_makes_every_token_opaque() {
        for preset in Preset::ALL {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance).with_transparency(Transparency::Reduced);
                for token in ColorToken::ALL {
                    if token == ColorToken::Scrim {
                        continue; // a dimmer that stops dimming is not a dimmer
                    }
                    assert_eq!(
                        t.color.get(token).a,
                        1.0,
                        "{preset:?}/{appearance:?}: {} is still translucent",
                        token.name()
                    );
                }
            }
        }
    }

    #[test]
    fn scrim_gets_denser_when_transparency_is_reduced() {
        for preset in Preset::ALL {
            let origin = Theme::new(preset, Appearance::Light);
            let less = origin.with_transparency(Transparency::Reduced);
            assert!(less.color.scrim.a >= origin.color.scrim.a);
            assert!(less.color.scrim.a >= SCRIM_MIN_ALPHA_REDUCED);
            assert!(less.color.scrim.a < 1.0, "the scrim is still a dimmer");
        }
    }

    #[test]
    fn text_stays_readable_on_an_opaque_selection() {
        for preset in Preset::ALL {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance).with_transparency(Transparency::Reduced);
                assert!(
                    contrast_ratio(t.color.label, t.color.selection) >= 3.0,
                    "{preset:?}/{appearance:?}: the text disappears on the selection"
                );
            }
        }
    }

    #[test]
    fn flatten_respects_the_alpha_limit() {
        let background = Color::hex(0x101010);
        let near = |a: Color, b: Color| {
            let ([ar, ag, ab, aa], [br, bg, bb, ba]) = (a.components(), b.components());
            (ar - br).abs() < 1e-4
                && (ag - bg).abs() < 1e-4
                && (ab - bb).abs() < 1e-4
                && (aa - ba).abs() < 1e-4
        };
        assert!(near(
            flatten(Color::WHITE.with_alpha(0.0), background),
            background
        ));
        assert!(near(flatten(Color::WHITE, background), Color::WHITE));
        // Halfway is genuinely halfway *in linear space*, which is brighter
        // than the sRGB midpoint — that is the whole point of the conversion.
        let center = flatten(Color::WHITE.with_alpha(0.5), Color::BLACK);
        assert!(center.r > 0.5, "naive sRGB compositing would produce 0.5");
    }

    #[test]
    fn luminance_and_contrast_match_the_wcag_definition() {
        assert!((relative_luminance(Color::WHITE) - 1.0).abs() < 1e-4);
        assert!(relative_luminance(Color::BLACK).abs() < 1e-4);
        assert!((contrast_ratio(Color::WHITE, Color::BLACK) - 21.0).abs() < 0.05);
        assert!((contrast_ratio(Color::WHITE, Color::WHITE) - 1.0).abs() < 1e-4);
        // The ratio is symmetric — order of arguments must not matter.
        let a = Color::hex(0x336699);
        assert_eq!(
            contrast_ratio(a, Color::WHITE),
            contrast_ratio(Color::WHITE, a)
        );
    }

    #[test]
    fn applying_accent_then_transparency_stays_opaque() {
        // The order the shell uses: appearance, then accent, then transparency.
        let t = Theme::cupertino(Appearance::Dark)
            .with_accent(Color::hex(0xBF5AF2))
            .with_transparency(Transparency::Reduced);
        assert_eq!(t.color.accent_muted.a, 1.0);
        assert_eq!(t.color.focus_ring.a, 1.0);
        // Flattening keeps the hue recognisable rather than washing it out.
        assert!(t.color.accent_muted != t.color.surface);
    }
}
