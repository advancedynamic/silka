//! Letting an application change its own theme while it runs.
//!
//! The window owns the theme: every frame it folds the OS appearance, accent
//! and contrast settings into it and writes the result to `Signal<Theme>`. A
//! "dark mode" switch therefore cannot write that signal itself, because the
//! next frame would undo it. What it changes instead is the **choice** the
//! window applies on top, through [`ThemeControl`].

use std::path::PathBuf;

use silka_core::app::{AppRuntime, BuildCtx};
use silka_core::signals::Signal;
use silka_theme::dev::{ThemeFile, ThemeOverrides};
use silka_theme::{Appearance, Density, Preset, Theme};

use crate::lifecycle::{AccentSource, SystemSettings};
use crate::watch::{watch_with, Recursion, Watch};

/// What an application chose over the window's theme.
///
/// `None` leaves that part to the window, so the default changes nothing and
/// keeps following the OS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ThemeChoice {
    /// The preset, or `None` for the window's.
    pub preset: Option<Preset>,
    /// Light or dark, or `None` to follow the window (and usually the OS).
    pub appearance: Option<Appearance>,
    /// The density, or `None` for the window's.
    pub density: Option<Density>,
}

impl ThemeChoice {
    fn rebuild(self, theme: Theme) -> Theme {
        let mut out = theme;
        if let Some(preset) = self.preset.filter(|p| *p != out.preset) {
            out = out.with_preset(preset);
        }
        if let Some(appearance) = self.appearance.filter(|a| *a != out.appearance) {
            out = out.with_appearance(appearance);
        }
        if let Some(density) = self.density.filter(|d| *d != out.density) {
            out = out.with_density(density);
        }
        out
    }

    /// The window's `theme` with this choice applied.
    ///
    /// Switching preset or appearance starts again from that preset's tokens,
    /// so the OS settings the window had folded in are folded in once more.
    pub(crate) fn over(
        self,
        theme: Theme,
        settings: SystemSettings,
        accent: AccentSource,
    ) -> Theme {
        let chosen = self.rebuild(theme);
        if chosen == theme {
            theme
        } else {
            settings.apply(chosen, accent)
        }
    }
}

/// The handle a theme switcher holds.
///
/// ```
/// use silka_core::view::fixed;
/// use silka_platform::{headless_app, ThemeControl};
/// use silka_theme::{Appearance, Theme};
///
/// let ui = headless_app(Theme::default(), |cx| {
///     let theme = ThemeControl::of(cx);
///     // …`button("Dark mode").on_press(move || theme.toggle_appearance())`
///     let _ = theme;
///     fixed(80.0, 24.0).into()
/// });
///
/// let theme = ThemeControl::in_app(&ui);
/// theme.toggle_appearance();
/// assert_eq!(theme.theme().appearance, Appearance::Dark);
///
/// // Back to whatever the OS says.
/// theme.set_appearance(None);
/// assert_eq!(theme.choice().appearance, None);
/// ```
#[derive(Debug, Clone, Copy)]
pub struct ThemeControl {
    theme: Signal<Theme>,
    choice: Signal<ThemeChoice>,
}

impl ThemeControl {
    /// The control for the application being built.
    ///
    /// # Panics
    ///
    /// In a runtime that neither [`run_app`](crate::run_app) nor
    /// [`headless_app`](crate::headless_app) put together.
    pub fn of(cx: &BuildCtx) -> Self {
        Self {
            theme: cx.expect_env(),
            choice: cx.expect_env(),
        }
    }

    /// The control for an application held from outside, as a test does.
    ///
    /// # Panics
    ///
    /// Under the same condition as [`ThemeControl::of`].
    pub fn in_app(app: &AppRuntime) -> Self {
        Self {
            theme: app.env().expect("headless_app provides Signal<Theme>"),
            choice: app
                .env()
                .expect("headless_app provides Signal<ThemeChoice>"),
        }
    }

    /// The theme on screen. Reading it subscribes the component being built.
    pub fn theme(self) -> Theme {
        self.theme.get()
    }

    /// What has been chosen so far. Subscribes, like [`ThemeControl::theme`].
    pub fn choice(self) -> ThemeChoice {
        self.choice.get()
    }

    /// Switch the preset.
    pub fn set_preset(self, preset: Preset) {
        self.update(|c| c.preset = Some(preset));
    }

    /// Pin light or dark; `None` goes back to following the window.
    ///
    /// Going back shows on the window's next frame, because only the window
    /// knows what the OS is set to.
    pub fn set_appearance(self, appearance: Option<Appearance>) {
        self.update(|c| c.appearance = appearance);
    }

    /// Pin the opposite of what is on screen now.
    pub fn toggle_appearance(self) {
        self.set_appearance(Some(self.theme.peek().appearance.toggled()));
    }

    /// Switch the density.
    pub fn set_density(self, density: Density) {
        self.update(|c| c.density = Some(density));
    }

    fn update(self, change: impl FnOnce(&mut ThemeChoice)) {
        let mut choice = self.choice.peek();
        change(&mut choice);
        self.choice.set_if_changed(choice);
        // Shown right away rather than on the next frame of a window, so the
        // same handler works in a headless test, which has none.
        self.theme.set_if_changed(choice.rebuild(self.theme.peek()));
    }
}

/// A token file applied over the window's theme, and followed while it changes.
pub(crate) struct LiveThemeFile {
    file: ThemeFile,
    overrides: ThemeOverrides,
    /// Wakes an idle window when the file is saved. `None` when the OS refused
    /// the watch; the file is then read on whatever frame comes next.
    watch: Option<Watch>,
}

impl LiveThemeFile {
    pub(crate) fn new(path: PathBuf) -> Self {
        // The directory rather than the file: most editors save by replacing
        // the file, and a watch on the old one goes quiet after that.
        let folder = match path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
            _ => PathBuf::from("."),
        };
        let name = path.file_name().map(|name| name.to_os_string());
        let wake = crate::event::wake_notifier();
        let watch = watch_with(folder, Recursion::Off, move |change| {
            let is_ours = |p: &std::path::Path| p.file_name() == name.as_deref();
            if is_ours(change.path()) || change.moved_to().is_some_and(is_ours) {
                wake();
            }
        });
        Self {
            watch: watch.ok(),
            file: ThemeFile::new(path),
            overrides: ThemeOverrides::default(),
        }
    }

    /// `theme` with the newest overrides that parsed.
    pub(crate) fn apply(&mut self, theme: Theme) -> Theme {
        if let Some(watch) = &self.watch {
            // Only the wake-up matters; the file's own time stamp says the rest.
            let _ = watch.poll();
        }
        match self.file.poll() {
            Some(Ok(overrides)) => self.overrides = overrides,
            Some(Err(e)) => eprintln!("silka: {}: {e}", self.file.path().display()),
            None => {}
        }
        if self.overrides.is_empty() {
            theme
        } else {
            self.overrides.apply(theme)
        }
    }
}
