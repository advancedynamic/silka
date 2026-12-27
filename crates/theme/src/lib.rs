//! # silka-theme
//!
//! Semantic tokens and **dual first-party presets** (REKOMENDASI §2.7):
//! **Cupertino** (Apple HIG, the default) and **Tailwind/shadcn**.
//!
//! The BINDING contract:
//!
//! - Styling utilities (`bg`, `rounded_lg`, `shadow_md`, `p_4`, `text_sm`, …)
//!   **never hard-code numbers** — they always resolve through the active
//!   theme's tokens ([`Token`]). A widget is written once against semantic
//!   tokens ([`ColorToken::Surface`], [`RadiusToken::Md`], [`FontToken::Body`])
//!   and is therefore automatically correct under both presets.
//! - **Corner geometry is a shader parameter, not a constant**:
//!   [`RadiusToken`] yields [`Corners`] — a squircle (G2-continuous
//!   superellipse) under Cupertino, a plain arc under Tailwind. The value
//!   flows through `silka-paint` commands all the way to the shader **and**
//!   to hit-testing (§2.7, §3.6).
//! - Color tokens must be **reactive** to OS changes: live dark mode, system
//!   accent color, reduce transparency (INTEGRASI-NATIVE §6). That is why
//!   [`Theme`] is pure value and gets rebuilt from `(Preset, Appearance)`
//!   every time the OS changes — there is no hidden state to invalidate.
//!
//! ## Layers
//!
//! | Layer | Module | Contents |
//! |---|---|---|
//! | Raw palette | [`palette`] | Tailwind 50–950 ramps, HIG system colors. Only place color literals live. |
//! | Semantic tokens | [`color`], [`radius`], [`shadow`], [`spacing`], [`typography`] | Roles (`surface`, `accent`, `radius_md`, `shadow_md`, 4pt scale, type scale). |
//! | Resolution | [`token`] | [`Token`] — a value with no meaning until it meets the theme. |
//! | Presets | [`preset`] | The only place tokens meet numbers. |
//! | OS settings | [`system`] | [`Theme::with_accent`], [`Transparency`] — the OS reshaping the tokens. |
//!
//! ```
//! use silka_theme::{Appearance, ColorToken, FontToken, Preset, RadiusToken, SpaceToken, Theme};
//!
//! let theme = Theme::cupertino(Appearance::Dark);
//! assert_eq!(theme.preset, Preset::Cupertino);
//!
//! // Widgets name roles, not numbers…
//! let background = theme.resolve(ColorToken::Surface);
//! let corner = theme.resolve(RadiusToken::Md);
//! let padding = theme.resolve(SpaceToken::S4);
//! let title = theme.resolve(FontToken::Title2);
//! # let _ = (background, corner, padding, title);
//!
//! // …and the preset decides what comes out.
//! let same_but_web = theme.with_preset(Preset::Tailwind);
//! assert_ne!(corner.style, same_but_web.resolve(RadiusToken::Md).style);
//! ```
//!
//! A third preset (a custom brand) only has to fill in the same tokens — no
//! CSS, no cascade, no parser (§2.6). See [`Theme::with_colors`].

#![warn(missing_docs)]
// Documentation is part of the public contract, so the checks rustdoc offers
// are turned on here rather than left to a reviewer's eye. A broken intra-doc
// link is an error: it means a rename silently orphaned a reference.
#![deny(rustdoc::broken_intra_doc_links)]
#![warn(
    rustdoc::private_intra_doc_links,
    rustdoc::invalid_codeblock_attributes,
    rustdoc::invalid_html_tags,
    rustdoc::bare_urls,
    rustdoc::unescaped_backticks
)]

pub mod color;
pub mod control;
pub mod density;
// The module doc lives in `dev.rs` as `//!`. An outer `///` here would merge
// with it and make rustdoc resolve the whole text in *this* module's scope,
// where `ThemeOverrides` does not exist.
pub mod dev;
pub mod palette;
pub mod preset;
pub mod radius;
pub mod shadow;
pub mod spacing;
pub mod system;
pub mod token;
pub mod typography;

pub use color::{ColorToken, ColorTokens};
pub use control::{ControlToken, ControlTokens, MIN_HIT_TARGET};
pub use density::Density;
pub use radius::{RadiusToken, RadiusTokens};
pub use shadow::{ShadowToken, ShadowTokens};
pub use spacing::{SpaceToken, SpacingTokens};
pub use system::{contrast_ratio, flatten, relative_luminance, Transparency};
pub use token::Token;
pub use typography::{FontToken, TypeStyle, TypographyTokens};

use silka_paint::{Color, Corners, ShadowPair};

/// Light or dark. Follows the OS setting unless the app pins it.
///
/// ```
/// use silka_theme::Appearance;
///
/// assert!(Appearance::Dark.is_dark());
/// assert_eq!(Appearance::Light.toggled(), Appearance::Dark);
/// // Light is the default, matching a fresh OS install.
/// assert_eq!(Appearance::default(), Appearance::Light);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Appearance {
    /// Light mode.
    #[default]
    Light,
    /// Dark mode.
    Dark,
}

impl Appearance {
    /// True when this is dark mode.
    pub fn is_dark(self) -> bool {
        matches!(self, Appearance::Dark)
    }

    /// The opposite of this appearance.
    pub fn toggled(self) -> Self {
        match self {
            Appearance::Light => Appearance::Dark,
            Appearance::Dark => Appearance::Light,
        }
    }
}

/// A first-party design-system preset.
///
/// A preset is the *only* place tokens meet numbers, so switching one swaps an
/// application's entire look without a widget knowing it happened.
///
/// ```
/// use silka_theme::{Appearance, Preset, RadiusToken, Theme};
///
/// assert_eq!(Preset::default(), Preset::Cupertino);
/// assert_eq!(Preset::Tailwind.name(), "tailwind");
///
/// // Cross-preset tests sweep both cells rather than hardcoding one.
/// for preset in Preset::ALL {
///     let theme = Theme::new(preset, Appearance::Dark);
///     assert!(theme.resolve(RadiusToken::Md).radii.max() > 0.0);
/// }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Preset {
    /// Modeled on Apple HIG/macOS: squircles, the HIG semantic palette, paired
    /// shadows, Inter with optical sizing.
    #[default]
    Cupertino,
    /// Modeled on shadcn/ui: 8px arcs, slate/blue 50–950 ramps, the Tailwind
    /// type scale.
    Tailwind,
}

impl Preset {
    /// Both first-party presets — used by the gallery app and cross-preset
    /// tests.
    pub const ALL: [Preset; 2] = [Preset::Cupertino, Preset::Tailwind];

    /// Preset name for CLI/gallery/debug output.
    pub const fn name(self) -> &'static str {
        match self {
            Preset::Cupertino => "cupertino",
            Preset::Tailwind => "tailwind",
        }
    }
}

/// The active theme: a preset plus an appearance, already resolved into token
/// values.
///
/// A `Theme` is a **pure value**. When the OS changes, it is rebuilt rather
/// than invalidated in place, so there is no hidden state that can go stale.
///
/// ```
/// use silka_paint::Color;
/// use silka_theme::{Appearance, ColorToken, FontToken, Preset, RadiusToken, SpaceToken, Theme};
///
/// let theme = Theme::cupertino(Appearance::Dark);
///
/// // One `resolve` for every kind of token.
/// let _surface: Color = theme.resolve(ColorToken::Surface);
/// let _gap: f32 = theme.resolve(SpaceToken::S4);
/// let corners = theme.resolve(RadiusToken::Md);
/// let _title = theme.resolve(FontToken::Title2);
///
/// // The same widget under the other preset gets a different corner *shape*,
/// // not merely a different radius (§2.7).
/// let web = theme.with_preset(Preset::Tailwind);
/// assert_ne!(corners.style, web.resolve(RadiusToken::Md).style);
///
/// // The OS switching to light mode is one call, not a cache flush.
/// let light = theme.with_appearance(Appearance::Light);
/// assert_ne!(light.color_of(ColorToken::Background), theme.color_of(ColorToken::Background));
///
/// // Ad-hoc spacing still lands on the 4pt scale.
/// assert_eq!(theme.space(3.0), 12.0);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    /// The preset in use.
    pub preset: Preset,
    /// Light/dark.
    pub appearance: Appearance,
    /// Color tokens.
    pub color: ColorTokens,
    /// Radius tokens plus the corner shape.
    pub radius: RadiusTokens,
    /// Paired shadow tokens, one per elevation.
    pub shadow: ShadowTokens,
    /// Spacing tokens.
    pub spacing: SpacingTokens,
    /// Control and row heights.
    pub control: ControlTokens,
    /// Typography tokens.
    pub typography: TypographyTokens,
    /// How closely spaced controls and rows are — see [`Density`].
    pub density: Density,
}

impl Default for Theme {
    fn default() -> Self {
        Theme::new(Preset::Cupertino, Appearance::Light)
    }
}

impl Theme {
    /// Build a theme from a preset and an appearance.
    pub fn new(preset: Preset, appearance: Appearance) -> Self {
        match preset {
            Preset::Cupertino => preset::cupertino::theme(appearance),
            Preset::Tailwind => preset::tailwind::theme(appearance),
        }
    }

    /// The Cupertino preset (framework default).
    pub fn cupertino(appearance: Appearance) -> Self {
        preset::cupertino::theme(appearance)
    }

    /// The Tailwind/shadcn preset.
    pub fn tailwind(appearance: Appearance) -> Self {
        preset::tailwind::theme(appearance)
    }

    /// The same theme under a different appearance.
    ///
    /// This is the path taken when the OS reports a dark-mode change: tokens
    /// are rebuilt, not patched. Token customizations (see
    /// [`Theme::with_colors`]) are therefore **lost** — an app with its own
    /// brand must rebuild its theme through the same function it used at
    /// startup.
    ///
    /// [`Theme::density`] is the one exception: it survives, the same way
    /// [`Theme::preset`] already does. An app that runs `Compact` and then
    /// follows the OS into dark mode does not want density silently reset to
    /// `Comfortable` on the very next appearance change.
    pub fn with_appearance(self, appearance: Appearance) -> Self {
        Theme::new(self.preset, appearance).with_density(self.density)
    }

    /// The same theme under a different preset (the gallery app's switcher).
    ///
    /// [`Theme::density`] survives this too — see [`Theme::with_appearance`].
    pub fn with_preset(self, preset: Preset) -> Self {
        Theme::new(preset, self.appearance).with_density(self.density)
    }

    /// The same theme at a different [`Density`].
    ///
    /// Rebuilt from `(self.preset, self.appearance)` — the comfortable
    /// baseline each preset function returns — and then scaled, **not**
    /// scaled from `self.spacing`/`self.control` directly. That is what
    /// makes calling this twice with the same density idempotent instead of
    /// compounding the factor, exactly the same "rebuilt, not patched"
    /// contract [`Theme::with_appearance`] already has for token
    /// customizations.
    pub fn with_density(self, density: Density) -> Self {
        let base = Theme::new(self.preset, self.appearance);
        Theme {
            spacing: base.spacing.with_density(density),
            control: base.control.with_density(density),
            density,
            ..base
        }
    }

    // --- Token resolution (§2.7: utilities never hard-code numbers) --------

    /// Resolve a token against this theme.
    ///
    /// This is the single door every styling utility goes through; concrete
    /// values (e.g. [`Color`]) also pass through it as the identity, so one
    /// signature serves both tokens and escape hatches.
    pub fn resolve<T: Token>(&self, token: T) -> T::Value {
        token.resolve(self)
    }

    /// The color of one token.
    pub fn color_of(&self, token: ColorToken) -> Color {
        self.color.get(token)
    }

    /// The distance of one spacing-scale token, in logical points.
    pub fn space_of(&self, token: SpaceToken) -> f32 {
        self.spacing.get(token)
    }

    /// The **visual** height of one control or row token, in logical points.
    ///
    /// What the widget draws. For the area that has to respond to a pointer, see
    /// [`Theme::hit_target_of`] — the two are deliberately allowed to differ.
    pub fn control_of(&self, token: ControlToken) -> f32 {
        self.control.get(token)
    }

    /// The height of the area that must **respond** for one control token.
    ///
    /// At least [`MIN_HIT_TARGET`] for anything pressable, even when the drawn
    /// control is shorter (HIG). A row is content rather than a control and keeps
    /// its own height — see [`mod@control`].
    pub fn hit_target_of(&self, token: ControlToken) -> f32 {
        self.control.hit_target(token)
    }

    /// The height a control should **draw** inside its hit target, when that is
    /// less than the target itself.
    ///
    /// `None` under [`Density::Comfortable`]: the control fills its target, which
    /// is what a touch-friendly layout wants. Under [`Density::Compact`] it is
    /// [`Theme::control_of`], so the control looks as small as a desktop toolbar
    /// expects while [`Theme::hit_target_of`] still answers the pointer — see
    /// [`mod@control`].
    ///
    /// ```
    /// use silka_theme::{Appearance, ControlToken, Density, Theme, MIN_HIT_TARGET};
    ///
    /// let t = Theme::cupertino(Appearance::Light);
    /// assert_eq!(t.drawn_height_of(ControlToken::Md), None);
    ///
    /// let t = t.with_density(Density::Compact);
    /// assert!(t.drawn_height_of(ControlToken::Md).unwrap() < MIN_HIT_TARGET);
    /// assert_eq!(t.hit_target_of(ControlToken::Md), MIN_HIT_TARGET);
    /// ```
    pub fn drawn_height_of(&self, token: ControlToken) -> Option<f32> {
        match self.density {
            Density::Comfortable => None,
            Density::Compact => Some(self.control_of(token)),
        }
    }

    /// The radius value of one token, in logical points (without its shape).
    pub fn radius_of(&self, token: RadiusToken) -> f32 {
        self.radius.get(token)
    }

    /// The full corner package for one token: radius **and** the preset's
    /// shape.
    pub fn corners_of(&self, token: RadiusToken) -> Corners {
        self.radius.corners(token)
    }

    /// The shadow recipe for one elevation token.
    pub fn shadow_of(&self, token: ShadowToken) -> ShadowPair {
        self.shadow.get(token)
    }

    /// The text style of one typography token.
    pub fn font(&self, token: FontToken) -> TypeStyle {
        self.typography.get(token)
    }

    /// The corner package for an **arbitrary** radius — the radius and its
    /// shape.
    ///
    /// Used when the radius comes from a computation (e.g. half a control's
    /// height) rather than from a token. The corner shape still belongs to the
    /// preset, so squircle/arc stays automatically correct.
    pub fn corners(self, radius: f32) -> Corners {
        Corners::uniform(radius, self.radius.style)
    }

    /// The distance of `steps` steps on the spacing scale.
    pub fn space(self, steps: f32) -> f32 {
        self.spacing.space(steps)
    }

    // --- Custom brand presets (§2.7: "just fill in the tokens") ------------

    /// This theme with its color tokens replaced.
    pub fn with_colors(mut self, color: ColorTokens) -> Self {
        self.color = color;
        self
    }

    /// This theme with every color token passed through a function.
    pub fn map_colors(mut self, f: impl FnMut(ColorToken, Color) -> Color) -> Self {
        self.color = self.color.map(f);
        self
    }

    /// This theme with its radius tokens replaced (corner shape included).
    pub fn with_radius(mut self, radius: RadiusTokens) -> Self {
        self.radius = radius;
        self
    }

    /// This theme with its shadow tokens replaced.
    pub fn with_shadows(mut self, shadow: ShadowTokens) -> Self {
        self.shadow = shadow;
        self
    }

    /// This theme with its spacing scale replaced.
    pub fn with_spacing(mut self, spacing: SpacingTokens) -> Self {
        self.spacing = spacing;
        self
    }

    /// This theme with its type scale replaced.
    pub fn with_typography(mut self, typography: TypographyTokens) -> Self {
        self.typography = typography;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_paint::CornerStyle;

    fn luminance(c: Color) -> f32 {
        let [r, g, b, _] = c.to_linear();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    #[test]
    fn default_is_cupertino_light() {
        let t = Theme::default();
        assert_eq!(t.preset, Preset::Cupertino);
        assert_eq!(t.appearance, Appearance::Light);
    }

    #[test]
    fn dark_mode_changes_every_background_token() {
        for preset in Preset::ALL {
            let light = Theme::new(preset, Appearance::Light);
            let dark = Theme::new(preset, Appearance::Dark);
            assert_ne!(light.color.background, dark.color.background, "{preset:?}");
            assert_ne!(light.color.label, dark.color.label, "{preset:?}");
        }
    }

    #[test]
    fn dark_mode_does_not_touch_geometry_and_scales() {
        // All that changes when the OS switches appearance is color (and how
        // dense the shadows are). If radius/spacing/fonts moved too, the whole
        // layout would shift at sunset.
        for preset in Preset::ALL {
            let light = Theme::new(preset, Appearance::Light);
            let dark = Theme::new(preset, Appearance::Dark);
            assert_eq!(light.radius, dark.radius, "{preset:?}");
            assert_eq!(light.spacing, dark.spacing, "{preset:?}");
            assert_eq!(light.typography, dark.typography, "{preset:?}");
        }
    }

    #[test]
    fn text_always_contrasts_with_its_background() {
        for preset in Preset::ALL {
            let dark = Theme::new(preset, Appearance::Dark);
            assert!(luminance(dark.color.label) > luminance(dark.color.background));
            let light = Theme::new(preset, Appearance::Light);
            assert!(luminance(light.color.label) < luminance(light.color.background));
        }
    }

    #[test]
    fn content_on_accent_contrasts_with_the_accent() {
        for preset in Preset::ALL {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance);
                let differing = (luminance(t.color.on_accent) - luminance(t.color.accent)).abs();
                assert!(
                    differing > 0.2,
                    "{preset:?}/{appearance:?}: contrast {differing}"
                );
                let differing =
                    (luminance(t.color.on_destructive) - luminance(t.color.destructive)).abs();
                assert!(
                    differing > 0.2,
                    "{preset:?}/{appearance:?}: contrast {differing}"
                );
            }
        }
    }

    #[test]
    fn cupertino_uses_squircle_tailwind_uses_arc() {
        assert_eq!(
            Theme::cupertino(Appearance::Light).radius.style,
            CornerStyle::squircle()
        );
        assert_eq!(
            Theme::tailwind(Appearance::Light).radius.style,
            CornerStyle::Arc
        );
    }

    #[test]
    fn tailwind_rounded_lg_is_8px() {
        assert_eq!(Theme::tailwind(Appearance::Dark).radius.lg, 8.0);
    }

    #[test]
    fn corners_carry_the_preset_shape() {
        let t = Theme::cupertino(Appearance::Dark);
        let c = t.corners(t.radius.lg);
        assert_eq!(c.radii.top_left, 14.0);
        assert_eq!(c.style, CornerStyle::squircle());
        assert_eq!(c, t.corners_of(RadiusToken::Lg));

        let t = Theme::tailwind(Appearance::Dark);
        let c = t.corners(t.radius.lg);
        assert_eq!(c.style, CornerStyle::Arc);
        assert_eq!(c.style.extent_factor(), 1.0);
    }

    #[test]
    fn shortcuts_agree_with_resolve() {
        for preset in Preset::ALL {
            let t = Theme::new(preset, Appearance::Dark);
            assert_eq!(
                t.color_of(ColorToken::Accent),
                t.resolve(ColorToken::Accent)
            );
            assert_eq!(t.space_of(SpaceToken::S6), t.resolve(SpaceToken::S6));
            assert_eq!(t.corners_of(RadiusToken::Xl), t.resolve(RadiusToken::Xl));
            assert_eq!(t.shadow_of(ShadowToken::Lg), t.resolve(ShadowToken::Lg));
            assert_eq!(t.font(FontToken::Title1), t.resolve(FontToken::Title1));
            assert_eq!(t.radius_of(RadiusToken::Md), t.radius.md);
        }
    }

    #[test]
    fn every_elevation_is_ambient_plus_key() {
        for preset in Preset::ALL {
            let t = Theme::new(preset, Appearance::Light);
            for (name, pair) in [
                ("sm", t.shadow.sm),
                ("md", t.shadow.md),
                ("lg", t.shadow.lg),
                ("xl", t.shadow.xl),
            ] {
                assert!(pair.is_visible(), "{preset:?} {name} is not visible");
                assert!(
                    pair.ambient.blur > pair.key.blur,
                    "{preset:?} {name}: ambient must be wider than key",
                );
                assert!(
                    pair.key.offset.y > 0.0,
                    "{preset:?} {name}: key must have a light direction (down)",
                );
            }
        }
    }

    #[test]
    fn higher_elevation_means_a_wider_shadow() {
        for preset in Preset::ALL {
            let t = Theme::new(preset, Appearance::Light);
            assert!(
                t.shadow.sm.ambient.blur < t.shadow.md.ambient.blur,
                "{preset:?}"
            );
            assert!(
                t.shadow.md.ambient.blur < t.shadow.lg.ambient.blur,
                "{preset:?}"
            );
            assert!(
                t.shadow.lg.ambient.blur < t.shadow.xl.ambient.blur,
                "{preset:?}"
            );
            assert!(
                t.shadow.sm.key.offset.y <= t.shadow.xl.key.offset.y,
                "{preset:?}"
            );
        }
    }

    #[test]
    fn dark_mode_deepens_shadows() {
        for preset in Preset::ALL {
            let light = Theme::new(preset, Appearance::Light);
            let dark = Theme::new(preset, Appearance::Dark);
            assert!(
                dark.shadow.md.ambient.color.a > light.shadow.md.ambient.color.a,
                "{preset:?}: the dark mode shadow must be denser",
            );
            assert!(dark.shadow.md.ambient.color.a <= 1.0);
        }
    }

    #[test]
    fn spacing_scale_is_4pt_in_both_presets() {
        for preset in Preset::ALL {
            let t = Theme::new(preset, Appearance::Light);
            assert_eq!(t.space(1.0), 4.0);
            assert_eq!(t.space(3.0), 12.0);
            assert_eq!(t.space_of(SpaceToken::S3), 12.0);
        }
    }

    #[test]
    fn switch_preset_keeps_the_appearance() {
        let t = Theme::cupertino(Appearance::Dark).with_preset(Preset::Tailwind);
        assert_eq!(t.preset, Preset::Tailwind);
        assert_eq!(t.appearance, Appearance::Dark);
    }

    #[test]
    fn switch_appearance_keeps_the_preset() {
        let t = Theme::tailwind(Appearance::Light).with_appearance(Appearance::Dark);
        assert_eq!(t.preset, Preset::Tailwind);
        assert_eq!(t.color, Theme::tailwind(Appearance::Dark).color);
    }

    /// The bug this guards against: an app running `Compact` that follows the
    /// OS into dark mode (or lets the user flip presets) must not wake up
    /// back at `Comfortable` — density is a preference, not a customization
    /// that `with_appearance`/`with_preset` are entitled to discard.
    #[test]
    fn switching_appearance_and_preset_keeps_the_density() {
        let compact = Theme::cupertino(Appearance::Light).with_density(Density::Compact);

        let dark = compact.with_appearance(Appearance::Dark);
        assert_eq!(dark.density, Density::Compact);
        assert_eq!(dark.spacing, compact.spacing);
        assert_eq!(dark.control, compact.control);

        let tailwind = compact.with_preset(Preset::Tailwind);
        assert_eq!(tailwind.density, Density::Compact);
        assert!(tailwind.spacing.unit < Theme::tailwind(Appearance::Light).spacing.unit);
    }

    #[test]
    fn appearance_toggle_round_trips() {
        assert_eq!(Appearance::Light.toggled(), Appearance::Dark);
        assert_eq!(Appearance::Dark.toggled().toggled(), Appearance::Dark);
        assert!(Appearance::Dark.is_dark());
    }

    #[test]
    fn preset_names_are_stable_for_the_cli() {
        assert_eq!(Preset::Cupertino.name(), "cupertino");
        assert_eq!(Preset::Tailwind.name(), "tailwind");
        assert_eq!(Preset::ALL.len(), 2);
    }

    #[test]
    fn custom_brand_only_needs_to_fill_tokens() {
        // A third preset with no new file: start from an existing preset and
        // swap its tokens. Widgets need to know nothing at all (§2.7).
        let purple = Color::hex(0x7C3AED);
        let t = Theme::tailwind(Appearance::Dark)
            .map_colors(|token, color| match token {
                ColorToken::Accent => purple,
                _ => color,
            })
            .with_spacing(SpacingTokens { unit: 8.0 });

        assert_eq!(t.resolve(ColorToken::Accent), purple);
        assert_eq!(t.resolve(SpaceToken::S2), 16.0);
        // The other tokens are untouched.
        assert_eq!(
            t.resolve(ColorToken::Surface),
            Theme::tailwind(Appearance::Dark).color.surface
        );
        // The hairline stays 1pt even when the scale unit changes.
        assert_eq!(t.resolve(SpaceToken::Px), 1.0);
    }

    #[test]
    fn each_preset_answers_the_whole_token_vocabulary() {
        // If a token has no answer under one of the presets, any widget using
        // it would be "correct in one theme only" — exactly the failure this
        // architecture exists to prevent.
        for preset in Preset::ALL {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance);
                for token in ColorToken::ALL {
                    assert!(t.resolve(token).a > 0.0, "{preset:?}: {}", token.name());
                }
                for token in RadiusToken::ALL {
                    assert!(t.radius_of(token) >= 0.0, "{preset:?}: {}", token.name());
                }
                for token in SpaceToken::ALL {
                    assert!(t.space_of(token) >= 0.0, "{preset:?}: {}", token.name());
                }
                for token in FontToken::ALL {
                    assert!(t.font(token).size > 0.0, "{preset:?}: {}", token.name());
                }
                for token in ShadowToken::ALL {
                    let _ = t.shadow_of(token);
                }
            }
        }
    }
}

/// Compiles and runs every Rust example in this crate's `README.md`.
///
/// The item only exists while rustdoc is collecting doctests, so it never
/// shows up in the rendered documentation. Its whole purpose is to stop the
/// README from drifting away from the API it advertises.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;
