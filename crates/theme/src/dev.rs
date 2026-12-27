//! **Design tokens in a text file, reloaded without a restart** (REKOMENDASI §9.1).
//!
//! §9.1 calls developer experience "the biggest danger": choosing Dart-style
//! Rust costs us Flutter's sub-second hot reload, and polish comes from
//! thousands of small iterations. Recompiling to move a padding by two points is
//! how a design system dies of attrition.
//!
//! This module closes the cheapest and largest part of that gap, and only that
//! part: **every value the utility vocabulary can produce comes from a
//! [`Theme`]** (§2.6), so making the theme loadable from a file makes the whole
//! visual surface editable while the application runs. No recompilation, no
//! restart, no code reload — the shell re-reads the file, writes the
//! `Signal<Theme>`, and the components that read the theme rebuild themselves.
//!
//! What it deliberately does **not** claim: this is not hot reload. Layout
//! structure, event handlers, and new widgets still need a compile. The skeleton
//! for that lives in `silka_core::hot`, and it is honest about being a skeleton.
//!
//! # The format
//!
//! A deliberately tiny `key = value` list — no dependency, no nesting, no
//! quoting rules to learn, and every error carries a line number:
//!
//! ```text
//! # silka theme tokens
//! preset = cupertino
//! appearance = dark
//!
//! color.accent = #0A84FF
//! color.surface = #1C1C1E
//! color.scrim = #00000066     # RGBA is allowed too
//!
//! radius.style = squircle     # or: arc, squircle(0.6)
//! radius.md = 8
//! space.unit = 4
//! font.body.size = 13
//! ```
//!
//! `preset` and `appearance` choose the **base** theme; everything after them is
//! an override on top of it. That ordering is what lets a file be three lines
//! long: start from Tailwind dark, change the accent, done.
//!
//! ```
//! use silka_theme::dev::ThemeOverrides;
//! use silka_theme::{Appearance, ColorToken, Preset, Theme};
//! use silka_paint::Color;
//!
//! let text = "\
//! preset = tailwind
//! appearance = dark
//! color.accent = #FF5F1F
//! radius.md = 10
//! ";
//!
//! let overrides = ThemeOverrides::parse(text).expect("valid");
//! let theme = overrides.apply(Theme::default());
//!
//! assert_eq!(theme.preset, Preset::Tailwind);
//! assert_eq!(theme.appearance, Appearance::Dark);
//! assert_eq!(theme.color.get(ColorToken::Accent), Color::hex(0xFF5F1F));
//! assert_eq!(theme.radius.md, 10.0);
//! ```
//!
//! # Getting a file to start from
//!
//! [`ThemeOverrides::dump`] writes the **whole** active theme out in this
//! format, which is how a designer gets a complete, correct starting point
//! instead of a blank file and a guess:
//!
//! ```
//! use silka_theme::dev::ThemeOverrides;
//! use silka_theme::{Appearance, Theme};
//!
//! let theme = Theme::cupertino(Appearance::Dark);
//! let text = ThemeOverrides::dump(&theme);
//!
//! // And it round-trips: what comes back out is the theme that went in.
//! let same = ThemeOverrides::parse(&text).unwrap().apply(Theme::default());
//! assert_eq!(same.radius, theme.radius);
//! assert_eq!(ThemeOverrides::dump(&same), text);
//! ```

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use silka_paint::{Color, CornerStyle};

use crate::{
    Appearance, ColorToken, ControlToken, Density, FontToken, Preset, RadiusToken, Theme,
    TypeStyle, TypographyTokens,
};

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// A parse failure, with the line it happened on.
///
/// The line number is the whole point: a token file is edited by hand, often by
/// somebody who does not read Rust, and "something is wrong" is not a usable
/// message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenParseError {
    /// 1-based line number.
    pub line: usize,
    /// What was wrong, in one sentence.
    pub message: String,
}

impl fmt::Display for TokenParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for TokenParseError {}

/// Why a [`ThemeFile`] could not be turned into overrides.
#[derive(Debug)]
pub enum ThemeFileError {
    /// The file could not be read.
    Io(std::io::Error),
    /// The file was read but does not parse.
    Parse(TokenParseError),
}

impl fmt::Display for ThemeFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ThemeFileError::Io(e) => write!(f, "the token file could not be read: {e}"),
            ThemeFileError::Parse(e) => write!(f, "the token file is invalid — {e}"),
        }
    }
}

impl std::error::Error for ThemeFileError {}

impl From<std::io::Error> for ThemeFileError {
    fn from(e: std::io::Error) -> Self {
        ThemeFileError::Io(e)
    }
}

impl From<TokenParseError> for ThemeFileError {
    fn from(e: TokenParseError) -> Self {
        ThemeFileError::Parse(e)
    }
}

// ---------------------------------------------------------------------------
// ThemeOverrides
// ---------------------------------------------------------------------------

/// A parsed token file: a base theme to start from, plus the values to change.
///
/// Ordered rather than a map, so applying twice is applying the file twice —
/// there is no hidden "last one wins across reloads" state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ThemeOverrides {
    preset: Option<Preset>,
    appearance: Option<Appearance>,
    density: Option<Density>,
    colors: Vec<(ColorToken, Color)>,
    radii: Vec<(RadiusToken, f32)>,
    corner_style: Option<CornerStyle>,
    space_unit: Option<f32>,
    controls: Vec<(ControlToken, f32)>,
    font_sizes: Vec<(FontToken, f32)>,
}

impl ThemeOverrides {
    /// Parse the format described in the module docs.
    pub fn parse(text: &str) -> Result<Self, TokenParseError> {
        let mut out = Self::default();
        for (i, raw) in text.lines().enumerate() {
            let line = i + 1;
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let Some((key, rest)) = trimmed.split_once('=') else {
                return Err(TokenParseError {
                    line,
                    message: format!("expected `key = value`, found {trimmed:?}"),
                });
            };
            // A comment may follow a value ("# too dark on the projector") — but
            // `#` also *starts* a color literal, so in that one case the comment
            // begins at the second `#`.
            let value_raw = rest.trim();
            let value = match value_raw.strip_prefix('#') {
                Some(after) => {
                    let end = after.find('#').map_or(value_raw.len(), |p| p + 1);
                    &value_raw[..end]
                }
                None => value_raw.split('#').next().unwrap_or(""),
            };
            out.apply_row(key.trim(), value.trim(), line)?;
        }
        Ok(out)
    }

    /// Read and parse a file in one call.
    pub fn from_path(path: impl AsRef<Path>) -> Result<Self, ThemeFileError> {
        let text = std::fs::read_to_string(path.as_ref())?;
        Ok(Self::parse(&text)?)
    }

    /// True when the file changed nothing.
    pub fn is_empty(&self) -> bool {
        self.preset.is_none()
            && self.appearance.is_none()
            && self.density.is_none()
            && self.colors.is_empty()
            && self.radii.is_empty()
            && self.corner_style.is_none()
            && self.space_unit.is_none()
            && self.controls.is_empty()
            && self.font_sizes.is_empty()
    }

    /// How many values will be written by [`ThemeOverrides::apply`].
    pub fn len(&self) -> usize {
        self.colors.len()
            + self.radii.len()
            + self.controls.len()
            + self.font_sizes.len()
            + usize::from(self.corner_style.is_some())
            + usize::from(self.space_unit.is_some())
            + usize::from(self.density.is_some())
    }

    /// The base preset the file asked for, if any.
    pub fn preset(&self) -> Option<Preset> {
        self.preset
    }

    /// The density the file asked for, if any.
    pub fn density(&self) -> Option<Density> {
        self.density
    }

    /// The base appearance the file asked for, if any.
    pub fn appearance(&self) -> Option<Appearance> {
        self.appearance
    }

    /// Build the theme this file describes.
    ///
    /// `base` is what a file that says nothing at all resolves to — normally the
    /// theme the application already has, so a token file only needs to spell
    /// out what it wants to be different.
    pub fn apply(&self, base: Theme) -> Theme {
        let preset = self.preset.unwrap_or(base.preset);
        let appearance = self.appearance.unwrap_or(base.appearance);
        // Rebuilding from the preset rather than mutating `base` is what makes a
        // reload idempotent: editing `preset = tailwind` and back again returns
        // exactly the original theme instead of a hybrid.
        let density = self.density.unwrap_or(base.density);
        let mut theme =
            if preset == base.preset && appearance == base.appearance && density == base.density {
                base
            } else {
                Theme::new(preset, appearance).with_density(density)
            };

        // An accent is a family: hover, pressed, focus ring and the ink on top of
        // it follow the one line, and a token the file names itself still wins.
        let accent = self.colors.iter().rev().find(|c| c.0 == ColorToken::Accent);
        if let Some((_, accent)) = accent {
            theme = theme.with_accent(*accent);
        }
        for (token, color) in &self.colors {
            theme.color.set(*token, *color);
        }
        if let Some(style) = self.corner_style {
            theme.radius.style = style;
        }
        for (token, value) in &self.radii {
            let value = value.max(0.0);
            match token {
                RadiusToken::None => {}
                RadiusToken::Sm => theme.radius.sm = value,
                RadiusToken::Md => theme.radius.md = value,
                RadiusToken::Lg => theme.radius.lg = value,
                RadiusToken::Xl => theme.radius.xl = value,
                RadiusToken::Full => theme.radius.full = value,
            }
        }
        if let Some(unit) = self.space_unit {
            // A zero or negative unit would collapse the whole layout; a token
            // file is edited by hand, so it is guarded rather than trusted.
            theme.spacing.unit = unit.max(0.5);
        }
        for (token, value) in &self.controls {
            // A control cannot be shorter than a hairline; a token file is edited
            // by hand, so this is guarded rather than trusted.
            let value = value.max(1.0);
            match token {
                ControlToken::Sm => theme.control.sm = value,
                ControlToken::Md => theme.control.md = value,
                ControlToken::Lg => theme.control.lg = value,
                ControlToken::Row => theme.control.row = value,
                ControlToken::MenuRow => theme.control.menu_row = value,
            }
        }
        for (token, size) in &self.font_sizes {
            set_font_size(&mut theme.typography, *token, size.max(1.0));
        }
        theme
    }

    /// Write `theme` out in this format, completely.
    ///
    /// The output re-parses into the same theme, which the round-trip test in
    /// this module keeps true.
    pub fn dump(theme: &Theme) -> String {
        let mut out = String::new();
        out.push_str("# silka theme tokens\n");
        out.push_str("# Generated by ThemeOverrides::dump — edit and save; the\n");
        out.push_str("# preview app applies it without a restart (§9.1).\n\n");
        out.push_str(&format!("preset = {}\n", preset_name(theme.preset)));
        out.push_str(&format!(
            "appearance = {}\n",
            appearance_name(theme.appearance)
        ));
        out.push_str(&format!("density = {}\n\n", theme.density.name()));

        out.push_str("# --- colors ---\n");
        for token in ColorToken::ALL {
            out.push_str(&format!(
                "color.{} = {}\n",
                token.name(),
                hex_from_color(theme.color.get(token))
            ));
        }

        out.push_str("\n# --- radius ---\n");
        out.push_str(&format!(
            "radius.style = {}\n",
            corner_style_text(theme.radius.style)
        ));
        for token in RadiusToken::ALL {
            if matches!(token, RadiusToken::None) {
                continue;
            }
            out.push_str(&format!(
                "radius.{} = {}\n",
                token.name(),
                theme.radius.get(token)
            ));
        }

        out.push_str("\n# --- spacing ---\n");
        out.push_str(&format!("space.unit = {}\n", theme.spacing.unit));

        out.push_str("\n# --- control heights ---\n");
        out.push_str("# Visual height. The hit target is derived, never dumped:\n");
        out.push_str("# it is a rule (>= 44pt), not a value to tune.\n");
        for token in ControlToken::ALL {
            out.push_str(&format!(
                "control.{} = {}\n",
                token.name(),
                theme.control.get(token)
            ));
        }

        out.push_str("\n# --- typography ---\n");
        for token in FontToken::ALL {
            out.push_str(&format!(
                "font.{}.size = {}\n",
                token.name(),
                theme.typography.get(token).size
            ));
        }
        out
    }

    fn apply_row(&mut self, key: &str, value: &str, line: usize) -> Result<(), TokenParseError> {
        let wrong = |message: String| TokenParseError { line, message };
        match key {
            "preset" => {
                self.preset = Some(match value {
                    "cupertino" => Preset::Cupertino,
                    "tailwind" | "shadcn" => Preset::Tailwind,
                    other => {
                        return Err(wrong(format!(
                            "unknown preset {other:?} — expected `cupertino` or `tailwind`"
                        )))
                    }
                });
            }
            "appearance" => {
                self.appearance = Some(match value {
                    "light" => Appearance::Light,
                    "dark" => Appearance::Dark,
                    other => {
                        return Err(wrong(format!(
                            "unknown appearance {other:?} — expected `light` or `dark`"
                        )))
                    }
                });
            }
            "density" => {
                self.density = Some(match value {
                    "comfortable" => Density::Comfortable,
                    "compact" => Density::Compact,
                    other => {
                        return Err(wrong(format!(
                            "unknown density {other:?} — expected `comfortable` or `compact`"
                        )))
                    }
                });
            }
            "space.unit" => self.space_unit = Some(number_value(value, line)?),
            "radius.style" => self.corner_style = Some(corner_style(value, line)?),
            _ => {
                if let Some(name) = key.strip_prefix("color.") {
                    let token = ColorToken::ALL
                        .into_iter()
                        .find(|t| t.name() == name)
                        .ok_or_else(|| wrong(format!("unknown color token {name:?}")))?;
                    self.colors.push((token, color(value, line)?));
                } else if let Some(name) = key.strip_prefix("radius.") {
                    let token = RadiusToken::ALL
                        .into_iter()
                        .find(|t| t.name() == name)
                        .ok_or_else(|| wrong(format!("unknown radius token {name:?}")))?;
                    self.radii.push((token, number_value(value, line)?));
                } else if let Some(name) = key.strip_prefix("control.") {
                    let token = ControlToken::ALL
                        .into_iter()
                        .find(|t| t.name() == name)
                        .ok_or_else(|| wrong(format!("unknown control token {name:?}")))?;
                    self.controls.push((token, number_value(value, line)?));
                } else if let Some(rest) = key.strip_prefix("font.") {
                    let Some(name) = rest.strip_suffix(".size") else {
                        return Err(wrong(format!(
                            "only `font.<token>.size` is supported, found {key:?}"
                        )));
                    };
                    let token = FontToken::ALL
                        .into_iter()
                        .find(|t| t.name() == name)
                        .ok_or_else(|| wrong(format!("unknown font token {name:?}")))?;
                    self.font_sizes.push((token, number_value(value, line)?));
                } else {
                    return Err(wrong(format!("unknown key {key:?}")));
                }
            }
        }
        Ok(())
    }
}

fn number_value(value: &str, line: usize) -> Result<f32, TokenParseError> {
    value.parse::<f32>().map_err(|_| TokenParseError {
        line,
        message: format!("expected a number, found {value:?}"),
    })
}

fn color(value: &str, line: usize) -> Result<Color, TokenParseError> {
    let digits = value.trim().trim_start_matches('#');
    let wrong = || TokenParseError {
        line,
        message: format!("expected #RRGGBB or #RRGGBBAA, found {value:?}"),
    };
    match digits.len() {
        6 => {
            let rgb = u32::from_str_radix(digits, 16).map_err(|_| wrong())?;
            Ok(Color::hex(rgb))
        }
        8 => {
            let rgba = u32::from_str_radix(digits, 16).map_err(|_| wrong())?;
            Ok(Color::hexa(rgba))
        }
        _ => Err(wrong()),
    }
}

fn corner_style(value: &str, line: usize) -> Result<CornerStyle, TokenParseError> {
    if value == "arc" {
        return Ok(CornerStyle::Arc);
    }
    if value == "squircle" {
        return Ok(CornerStyle::squircle());
    }
    if let Some(rest) = value.strip_prefix("squircle(") {
        if let Some(inner) = rest.strip_suffix(')') {
            let smoothing = number_value(inner.trim(), line)?;
            return Ok(CornerStyle::Squircle {
                smoothing: smoothing.clamp(0.0, 1.0),
            });
        }
    }
    Err(TokenParseError {
        line,
        message: format!("expected `arc`, `squircle` or `squircle(0.0–1.0)`, found {value:?}"),
    })
}

fn set_font_size(t: &mut TypographyTokens, token: FontToken, size: f32) {
    let change = |style: &mut TypeStyle| {
        // The line height is stored as a multiple, so changing the size keeps
        // the rhythm of the scale instead of squashing it.
        style.size = size;
    };
    match token {
        FontToken::Caption2 => change(&mut t.caption2),
        FontToken::Caption1 => change(&mut t.caption1),
        FontToken::Footnote => change(&mut t.footnote),
        FontToken::Subheadline => change(&mut t.subheadline),
        FontToken::Callout => change(&mut t.callout),
        FontToken::Body => {
            change(&mut t.body);
            t.body_size = size;
        }
        FontToken::Headline => change(&mut t.headline),
        FontToken::Title3 => change(&mut t.title3),
        FontToken::Title2 => change(&mut t.title2),
        FontToken::Title1 => change(&mut t.title1),
        FontToken::LargeTitle => change(&mut t.large_title),
    }
}

fn preset_name(preset: Preset) -> &'static str {
    match preset {
        Preset::Cupertino => "cupertino",
        Preset::Tailwind => "tailwind",
    }
}

fn appearance_name(appearance: Appearance) -> &'static str {
    match appearance {
        Appearance::Light => "light",
        Appearance::Dark => "dark",
    }
}

fn corner_style_text(style: CornerStyle) -> String {
    match style {
        CornerStyle::Arc => String::from("arc"),
        CornerStyle::Squircle { smoothing } => format!("squircle({smoothing})"),
    }
}

fn hex_from_color(c: Color) -> String {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let (r, g, b, a) = (byte(c.r), byte(c.g), byte(c.b), byte(c.a));
    if a == 255 {
        format!("#{r:02X}{g:02X}{b:02X}")
    } else {
        format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
    }
}

// ---------------------------------------------------------------------------
// ThemeFile
// ---------------------------------------------------------------------------

/// A token file being watched by polling its modification time.
///
/// Polling rather than a file-system watcher, and on purpose: the framework
/// gains no dependency, the check is one `stat` per frame on a file that is
/// almost always in the OS cache, and it only happens in a development build.
/// A watcher (`notify`) is the right answer for a hundred files; this is one.
///
/// ```no_run
/// use silka_theme::dev::ThemeFile;
/// use silka_theme::Theme;
///
/// let mut file = ThemeFile::new("design/tokens.silka");
/// let mut theme = Theme::default();
///
/// // Once per frame, in a dev build. `None` means "nothing changed", which is
/// // the answer 99.99% of the time and costs one `stat`.
/// if let Some(result) = file.poll() {
///     match result {
///         Ok(overrides) => theme = overrides.apply(theme),
///         // A half-saved file parses badly for a few milliseconds. Keeping the
///         // last good theme and showing the message beats flashing a broken UI.
///         Err(e) => eprintln!("tokens: {e}"),
///     }
/// }
/// ```
#[derive(Debug)]
pub struct ThemeFile {
    path: PathBuf,
    stamp: Option<SystemTime>,
    /// True until the first poll, so the first call always loads.
    fresh: bool,
}

impl ThemeFile {
    /// Watch `path`. Nothing is read until the first [`ThemeFile::poll`].
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            stamp: None,
            fresh: true,
        }
    }

    /// The file being watched.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Read the file now, regardless of whether it changed.
    pub fn load(&mut self) -> Result<ThemeOverrides, ThemeFileError> {
        self.stamp = self.mtime();
        self.fresh = false;
        ThemeOverrides::from_path(&self.path)
    }

    /// Return the overrides **only when the file changed** since the last poll.
    ///
    /// The first call always reads (there is nothing to compare against yet). A
    /// missing file is not an error while polling — a designer deleting the file
    /// should not take the application down — so it yields `None` and the
    /// application keeps the theme it has.
    pub fn poll(&mut self) -> Option<Result<ThemeOverrides, ThemeFileError>> {
        let now = self.mtime();
        if now.is_none() {
            self.stamp = None;
            self.fresh = false;
            return None;
        }
        if !self.fresh && now == self.stamp {
            return None;
        }
        Some(self.load())
    }

    /// Write a complete token file for `theme`, creating the parent directory.
    ///
    /// This is how a project gets its first token file: dump the theme it
    /// already uses, then start editing.
    pub fn write_template(path: impl AsRef<Path>, theme: &Theme) -> std::io::Result<()> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(path, ThemeOverrides::dump(theme))
    }

    fn mtime(&self) -> Option<SystemTime> {
        std::fs::metadata(&self.path)
            .ok()
            .and_then(|m| m.modified().ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_accent_brings_its_hover_and_focus_colours_along() {
        let base = Theme::cupertino(Appearance::Light);
        let purple = Color::hex(0x7C3AED);
        let apply = |text: &str| ThemeOverrides::parse(text).unwrap().apply(base);

        assert_eq!(
            apply("color.accent = #7C3AED").color,
            base.with_accent(purple).color
        );

        // Named in the file, in either order, it is what the file says.
        for text in [
            "color.accent = #7C3AED\ncolor.accent_hover = #112233",
            "color.accent_hover = #112233\ncolor.accent = #7C3AED",
        ] {
            let theme = apply(text);
            assert_eq!(theme.color.accent, purple);
            assert_eq!(theme.color.accent_hover, Color::hex(0x112233));
        }
    }

    #[test]
    fn blank_lines_and_comments_are_skipped() {
        let o = ThemeOverrides::parse("\n# comment\n   \n").unwrap();
        assert!(o.is_empty());
        assert_eq!(o.len(), 0);
    }

    #[test]
    fn rgb_and_rgba_colors() {
        let o = ThemeOverrides::parse("color.accent = #0A84FF\ncolor.scrim = #00000066").unwrap();
        let t = o.apply(Theme::default());
        assert_eq!(t.color.get(ColorToken::Accent), Color::hex(0x0A84FF));
        assert_eq!(t.color.get(ColorToken::Scrim), Color::hexa(0x00000066));
    }

    #[test]
    fn comment_after_a_color_value_does_not_swallow_the_color() {
        let o = ThemeOverrides::parse("color.accent = #0A84FF # system blue").unwrap();
        let t = o.apply(Theme::default());
        assert_eq!(t.color.get(ColorToken::Accent), Color::hex(0x0A84FF));
    }

    #[test]
    fn preset_and_appearance_become_the_base() {
        let o = ThemeOverrides::parse("preset = tailwind\nappearance = dark").unwrap();
        let t = o.apply(Theme::cupertino(Appearance::Light));
        assert_eq!(t.preset, Preset::Tailwind);
        assert_eq!(t.appearance, Appearance::Dark);
        // The whole palette came from the new preset, not just the two lines.
        assert_eq!(t.color, Theme::tailwind(Appearance::Dark).color);
    }

    #[test]
    fn applying_twice_gives_the_same_result() {
        let o = ThemeOverrides::parse("preset = tailwind\ncolor.accent = #FF0000").unwrap();
        let once = o.apply(Theme::default());
        let twice = o.apply(o.apply(Theme::default()));
        assert_eq!(once.color, twice.color);
        assert_eq!(once.radius, twice.radius);
    }

    #[test]
    fn radius_and_corner_style() {
        let o = ThemeOverrides::parse("radius.style = squircle(0.4)\nradius.md = 9.5").unwrap();
        let t = o.apply(Theme::default());
        assert_eq!(t.radius.md, 9.5);
        assert_eq!(t.radius.style, CornerStyle::Squircle { smoothing: 0.4 });

        let arc = ThemeOverrides::parse("radius.style = arc")
            .unwrap()
            .apply(Theme::default());
        assert_eq!(arc.radius.style, CornerStyle::Arc);
    }

    #[test]
    fn spacing_unit_must_not_be_zero() {
        let t = ThemeOverrides::parse("space.unit = 0")
            .unwrap()
            .apply(Theme::default());
        assert!(t.spacing.unit >= 0.5, "unit 0 would collapse the whole UI");
    }

    #[test]
    fn body_font_size_follows_body_size() {
        let t = ThemeOverrides::parse("font.body.size = 15")
            .unwrap()
            .apply(Theme::default());
        assert_eq!(t.typography.get(FontToken::Body).size, 15.0);
        assert_eq!(t.typography.body_size, 15.0);
    }

    #[test]
    fn error_message_names_the_line_number() {
        let e = ThemeOverrides::parse("preset = cupertino\ncolor.nonsense = #FFFFFF").unwrap_err();
        assert_eq!(e.line, 2);
        assert!(e.to_string().contains("line 2"));
        assert!(e.message.contains("nonsense"));

        let e = ThemeOverrides::parse("without an equals sign").unwrap_err();
        assert_eq!(e.line, 1);

        let e = ThemeOverrides::parse("radius.md = blue").unwrap_err();
        assert!(e.message.contains("number"));

        let e = ThemeOverrides::parse("color.accent = 0A84FF00FF").unwrap_err();
        assert!(e.message.contains("RRGGBB"));

        let e = ThemeOverrides::parse("preset = bootstrap").unwrap_err();
        assert!(e.message.contains("cupertino"));
    }

    #[test]
    fn dump_round_trips_for_both_presets() {
        for preset in [Preset::Cupertino, Preset::Tailwind] {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let original = Theme::new(preset, appearance);
                let text = ThemeOverrides::dump(&original);
                let back_home = ThemeOverrides::parse(&text)
                    .expect("the dump must be readable again")
                    .apply(Theme::default());
                assert_eq!(back_home.preset, original.preset);
                assert_eq!(back_home.appearance, original.appearance);
                assert_eq!(back_home.radius, original.radius);
                assert_eq!(back_home.spacing, original.spacing);
                for token in FontToken::ALL {
                    assert_eq!(
                        back_home.typography.get(token).size,
                        original.typography.get(token).size,
                        "{preset:?}/{appearance:?} {}",
                        token.name()
                    );
                }
                // Colors are compared through the file rather than as floats:
                // the format is 8 bits per channel, so "round-trips" means the
                // *text* comes back identical, not that a f32 survived being
                // quantised (`0.6` → 153 → `0.6`).
                assert_eq!(ThemeOverrides::dump(&back_home), text);
            }
        }
    }

    #[test]
    fn missing_file_is_not_an_error_while_polling() {
        let mut f = ThemeFile::new("no/such/file.silka");
        assert!(f.poll().is_none(), "a missing file must not kill the app");
        assert!(f.poll().is_none());
    }

    #[test]
    fn polling_reads_once_then_stays_quiet() {
        let dir = std::env::temp_dir().join(format!("silka-dev-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tokens.silka");
        std::fs::write(&path, "color.accent = #FF0000\n").unwrap();

        let mut file = ThemeFile::new(&path);
        let first = file.poll().expect("the first call always reads");
        assert_eq!(
            first.unwrap().apply(Theme::default()).color.accent,
            Color::hex(0xFF0000)
        );
        assert!(
            file.poll().is_none(),
            "without changes there is no work at all"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn template_can_be_written_and_read() {
        let dir = std::env::temp_dir().join(format!("silka-tpl-{}", std::process::id()));
        let path = dir.join("nested/tokens.silka");
        let theme = Theme::tailwind(Appearance::Dark);
        ThemeFile::write_template(&path, &theme).unwrap();

        let read_out = ThemeOverrides::from_path(&path)
            .unwrap()
            .apply(Theme::default());
        assert_eq!(
            ThemeOverrides::dump(&read_out),
            ThemeOverrides::dump(&theme)
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Density rides the same file as every other token — and the round trip
    /// goes through `apply`, because that is where density used to be dropped:
    /// `with_appearance`/`with_preset` rebuilt from scratch and silently reset
    /// it to `Comfortable`. Dumping without parsing would not have caught that.
    #[test]
    fn density_round_trips_through_apply() {
        for density in Density::ALL {
            let origin = Theme::cupertino(Appearance::Dark).with_density(density);
            let text = ThemeOverrides::dump(&origin);
            assert!(
                text.contains(&format!("density = {}", density.name())),
                "the dump must name density {density_choice:?}:\n{text}",
                density_choice = density
            );

            // Apply onto a *different* base: that is the reload path, and the
            // path that loses the density if `apply` forgets to carry it.
            let back = ThemeOverrides::parse(&text)
                .unwrap()
                .apply(Theme::tailwind(Appearance::Light));
            assert_eq!(back.density, density);
            // And the scaled numbers must arrive with it, not the base's.
            assert_eq!(back.spacing.unit, origin.spacing.unit);
            assert_eq!(
                back.control_of(ControlToken::Md),
                origin.control_of(ControlToken::Md)
            );
        }
    }

    /// Parsing `density = compact` alone must densify the theme it is applied
    /// to — a one-line override file is the common hot-reload edit.
    #[test]
    fn one_density_line_changes_the_theme() {
        let t = ThemeOverrides::parse("density = compact")
            .unwrap()
            .apply(Theme::default());
        assert_eq!(t.density, Density::Compact);
        assert!(
            t.control_of(ControlToken::Md) < Theme::default().control_of(ControlToken::Md),
            "compact must be shorter than comfortable"
        );
    }

    /// An unknown density is an error naming the valid values, like every
    /// other key in this format.
    #[test]
    fn unknown_density_is_rejected() {
        let e = ThemeOverrides::parse("density = dense").unwrap_err();
        assert!(e.message.contains("comfortable"), "{e:?}");
        assert!(e.message.contains("compact"), "{e:?}");
    }
}
