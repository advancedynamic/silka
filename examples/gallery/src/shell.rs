//! The gallery **shell**: the chrome that turns a folder of demo pages into an
//! application (REKOMENDASI §9.9).
//!
//! Three things live here, and all three are what makes the gallery useful as
//! the day-to-day visual QA tool rather than a pile of examples:
//!
//! 1. **A sidebar listing every component** ([`crate::catalog`]), grouped by
//!    the tiers of `KOMPONEN.md`, so "what does this framework actually have?"
//!    is answered by looking, not by reading source.
//! 2. **A live preset and appearance switcher.** Cupertino ⇄ Tailwind and
//!    light ⇄ dark ⇄ system, applied without restarting: a token regression is
//!    two clicks away instead of two rebuilds away (§2.7).
//! 3. **A reduced-motion switch**, so the "respects reduce motion" line of
//!    every component's Definition of Done can be checked by hand.
//!
//! ## Why this file wires the runtime itself instead of calling `run_app`
//!
//! [`silka_platform::run_app`] pushes the window's theme into the
//! `Signal<Theme>` **every frame**: the shell owns the theme, the application
//! reads it. That is right for an ordinary application and wrong for exactly
//! one kind of application — this one, where changing the theme *is* the
//! feature. So the gallery assembles the same runtime by hand
//! ([`silka_platform::headless_app`] plus the same four callbacks `run_app`
//! installs) and reverses the direction of that one value: the window
//! **announces** the OS appearance, and the gallery decides what to do with it
//! ([`following_theme`]).
//!
//! Acknowledged debt: this is a copy of `run_app`'s frame wiring, so a change
//! there has to be repeated here. The proper fix is a `WindowConfig` option
//! along the lines of "the application owns the theme"; that touches the
//! platform crate and is deliberately deferred rather than smuggled in with a
//! gallery change.

use std::cell::RefCell;
use std::rc::Rc;

use silka_core::animation::{Motion, Tick};
use silka_core::app::{component, AppRuntime, BuildCtx, ScaleFactor};
use silka_core::scheduler::Dirty;
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::{BoxConstraints, CrossAlign, RenderTree};
use silka_core::view::{column, constrained, expanded, row, View};
use silka_paint::{CornerStyle, Insets, Size};
use silka_platform::{
    headless_app, wake_notifier, NativeFlow, PlatformError, WindowButtonsInset, WindowConfig,
};
use silka_text::FontWeight;
use silka_theme::{Appearance, ControlToken, Density, Preset, Theme};
use silka_widgets::sidebar::{content_background, SidebarStyle};
use silka_widgets::switch::SwitchStyle;
use silka_widgets::tabs::{tab, tabs, Tabs, TabsStyle, TabsVariant};
use silka_widgets::{
    active_fonts, divider, icon_button, scroll_view, sidebar, sidebar_item, sidebar_section,
    spacer, switch, text, ButtonVariant, Fonts, IconName, TITLE_BAR_HEIGHT,
};

use crate::catalog::{Group, Page};
use crate::file_upload::Uploads;

/// Width of the navigation sidebar, in multiples of the body type size.
///
/// Type size rather than spacing steps, because what has to fit is **text**:
/// density shrinks the spacing scale and leaves the type alone, so a width
/// counted in steps would start clipping "Menu & context menu" under Compact.
const SIDEBAR_EM: f32 = 14.0;

/// The a11y name of the sidebar — the tests find it by this name, which is
/// also what a screen reader announces (§3.8).
pub const SIDE_NAME: &str = "Component list";
/// The a11y name of the preset switcher.
pub const PRESET_NAME: &str = "Preset";
/// The a11y name of the appearance switcher.
pub const APPEARANCE_LABEL: &str = "View";
/// The a11y name of the density switcher.
pub const DENSITY_NAME: &str = "Density";
/// The label of the reduced-motion switch.
pub const MOTION_NAME: &str = "Reduce motion";
/// The a11y name of the button that hides and shows the sidebar.
pub const FOLD_LABEL: &str = "Toggle sidebar";
/// The brand shown at the top left.
pub const BRAND: &str = "silka";

// ---------------------------------------------------------------------------
// Shell state (kept in `Env`, so any page can read it too)
// ---------------------------------------------------------------------------

/// How the gallery picks between light and dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AppearanceMode {
    /// Follow the OS — the default, and the setting that makes a live dark
    /// mode change visible while the window stays open.
    #[default]
    System,
    /// Pinned to light, whatever the OS says.
    Light,
    /// Pinned to dark, whatever the OS says.
    Dark,
}

impl AppearanceMode {
    /// Every mode, in the order of the segmented control.
    pub const ALL: [AppearanceMode; 3] = [
        AppearanceMode::System,
        AppearanceMode::Light,
        AppearanceMode::Dark,
    ];

    /// The label in the segmented control.
    pub fn title(self) -> &'static str {
        match self {
            AppearanceMode::System => "System",
            AppearanceMode::Light => "Light",
            AppearanceMode::Dark => "Dark",
        }
    }

    /// Its index in [`AppearanceMode::ALL`].
    pub fn index(self) -> usize {
        AppearanceMode::ALL
            .iter()
            .position(|m| *m == self)
            .unwrap_or(0)
    }

    /// The appearance this mode pins to, or `None` when it follows the OS.
    pub fn appearance(self) -> Option<Appearance> {
        match self {
            AppearanceMode::System => None,
            AppearanceMode::Light => Some(Appearance::Light),
            AppearanceMode::Dark => Some(Appearance::Dark),
        }
    }
}

/// The reduced-motion override offered by the shell.
///
/// A newtype rather than a bare `bool` because [`silka_core::app::Env`] is
/// keyed by type: `Signal<bool>` would collide with the next boolean anyone
/// puts in there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReducedMotion(pub bool);

/// The density override offered by the shell.
///
/// Held as a separate signal rather than read back off the theme, because the
/// theme is *applied* from this choice (`following_theme`) — the arrow of
/// information runs the other way, and reading the effect back as the cause
/// would make the OS appearance override fight the picker on every frame.
///
/// The gallery opens **compact**: it is a desktop tool full of rows, and the
/// source lists and toolbars it sits next to on a Mac are drawn at that size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DensityChoice(pub Density);

impl Default for DensityChoice {
    fn default() -> Self {
        Self(Density::Compact)
    }
}

/// Whether the sidebar is folded away.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SidebarFolded(pub bool);

/// Present in `Env` when a page is shown inside the shell.
///
/// The toolbar already carries the page's name, so [`crate::header`] leaves its
/// own heading out; a `--solo` page has no toolbar and keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InsideShell;

/// The theme the next frame should use.
///
/// Pure on purpose: this is the whole "who owns the theme" decision, and it is
/// tested directly rather than through a window that cannot exist in CI.
/// The preset always survives — only the appearance is decided here.
pub fn following_theme(now: Theme, mode: AppearanceMode, os: Appearance) -> Theme {
    now.with_appearance(mode.appearance().unwrap_or(os))
}

/// The same decision for density: the picker's choice wins over whatever the
/// theme currently carries, and travels across preset and appearance changes
/// (`with_preset`/`with_appearance` preserve density — but the *picker* is the
/// source of truth here, so it is applied rather than trusted to survive).
pub fn density_theme(now: Theme, density: DensityChoice) -> Theme {
    now.with_density(density.0)
}

// ---------------------------------------------------------------------------
// Animation driver
// ---------------------------------------------------------------------------

/// One tick for everything that moves in the gallery.
///
/// Three sources, because animation belongs to whoever owns the node: the
/// widget catalogue, the chart crate, and the gallery's own spring playground.
/// The application still calls a single function once per frame (§3.5).
///
/// The last two lines are not animation at all: they are the seams that
/// publish, to whatever floats above a trigger, the two facts about it that
/// only a finished frame knows — **where** it is ([`crate::anchor`]) and
/// whether the pointer is resting on it ([`crate::touch`]). Both ride here
/// because this is the one callback that runs **after** a layout and before
/// the next build.
pub fn forward(tree: &mut RenderTree, tick: &Tick) -> Dirty {
    silka_widgets::advance(tree, tick)
        | silka_chart::advance(tree, tick)
        | crate::spring::advance(tree, tick)
        | crate::anchor::sync(tree)
        | crate::touch::sync(tree, tick)
}

// ---------------------------------------------------------------------------
// Runtime assembly
// ---------------------------------------------------------------------------

/// The gallery's `AppRuntime`, with the shell's own values in [`Env`].
///
/// Shared by the window and by the tests, so a test can never accidentally
/// exercise a different application than the one that ships.
///
/// [`Env`]: silka_core::app::Env
pub fn application(theme: Theme, initial: Page, solo: bool) -> AppRuntime {
    let density = DensityChoice::default();
    let ui = headless_app(density_theme(theme, density), move |cx| {
        if solo {
            solo_view(cx, initial)
        } else {
            skeleton(cx, initial)
        }
    })
    .with_env(|rt| rt.signal(AppearanceMode::default()))
    .with_env(|rt| rt.signal(density))
    .with_env(|rt| rt.signal(ReducedMotion::default()))
    .with_env(|rt| rt.signal(SidebarFolded::default()))
    .with_env(Uploads::new);
    if solo {
        ui
    } else {
        ui.with_env(|_| InsideShell)
    }
}

/// Open the window and run the gallery.
///
/// `solo` drops the chrome and shows a single page filling the window — the
/// shape wanted for pixel-level QA, where the sidebar would only be noise.
pub fn run(
    config: WindowConfig,
    theme: Theme,
    fonts: Fonts,
    initial: Page,
    solo: bool,
) -> Result<(), PlatformError> {
    // On macOS the sidebar runs to the top of the window and the traffic lights
    // sit on it.
    let config = if solo {
        config
    } else {
        config.unified_titlebar(TITLE_BAR_HEIGHT)
    };
    let inset = config.window_buttons_inset();
    let ui = application(theme, initial, solo).with_env(move |_| inset);

    // Read the handles out **before** the runtime moves into the closures:
    // afterwards it lives behind a `RefCell` that the frame callback borrows.
    let mode = ui
        .env::<Signal<AppearanceMode>>()
        .expect("the shell provides the appearance mode");
    let theme_sig = ui
        .env::<Signal<Theme>>()
        .expect("headless_app provides Signal<Theme>");
    let motion = ui
        .env::<Signal<ReducedMotion>>()
        .expect("the shell provides the motion mode");
    let scale = ui.env::<Signal<ScaleFactor>>();
    let uploads = ui.env::<Uploads>().expect("the shell keeps the uploads");
    let window_uploads = uploads.clone();
    // A background task that finishes while the window is idle has to wake it.
    ui.tasks().notify_with(wake_notifier());

    let app = Rc::new(RefCell::new(ui));
    let for_frame = app.clone();
    let for_input = app.clone();
    let for_access = app;

    // Only a *change* flips the animation driver: asserting it every frame
    // would fight whoever wires the OS "reduce motion" setting later on.
    let mut last_motion = ReducedMotion::default();

    config
        // Without this line the `GlyphRun` commands carry no bitmaps and every
        // page renders blank — the atlas is what crosses over to the GPU.
        .glyphs(fonts.shared())
        // The same sentence for bitmaps: without it every `Command::Image`
        // draws nothing, so the icons on the layout page would simply be gone.
        .images(silka_widgets::active_images().shared())
        .on_native_event(move |event| {
            window_uploads.window_event(event.winit_event());
            NativeFlow::Continue
        })
        .on_frame(move |ctx| {
            uploads.choose_if_asked(ctx.native());
            let mut ui = for_frame.borrow_mut();
            uploads.accept(&ui);
            ui.resize(ctx.size());

            // The window announces the OS appearance; the gallery decides.
            // This is the one line that differs from `run_app`, and it is the
            // reason the preset switcher can exist at all.
            theme_sig.set_if_changed(following_theme(
                theme_sig.get(),
                mode.get(),
                ctx.theme().appearance,
            ));
            ui.set_clear_color(theme_sig.get().color.background);

            // Text is rasterised at the real screen resolution; a window
            // dragged to another monitor writes this signal and only the
            // components that read it are rebuilt (§3.3).
            if let Some(s) = scale {
                s.set_if_changed(ScaleFactor(ctx.scale_factor() as f32));
            }
            ui.set_vsync(ctx.vsync());

            let g = motion.get();
            if g != last_motion {
                last_motion = g;
                let _ = ui.set_motion(Motion::from_reduced(g.0));
            }

            // Springs are advanced **before** the frame: the value that moves
            // becomes this frame's value, not the next frame's (§3.5).
            let _ = ui.animate(forward);
            ui.frame();

            // The only way a next frame happens: something is still dirty.
            if !ui.is_idle() {
                ctx.request_animation_frame();
            }
            ui.scene().clone()
        })
        .on_input(move |event| for_input.borrow_mut().dispatch(event))
        .on_access(move || for_access.borrow().access_tree())
        .run()
}

// ---------------------------------------------------------------------------
// The view tree
// ---------------------------------------------------------------------------

/// A single page filling the window, with no chrome (`--solo`).
fn solo_view(cx: &BuildCtx, page: Page) -> View {
    let dpi: ScaleFactor = cx.expect_env::<Signal<ScaleFactor>>().get();
    active_fonts().set_scale_factor(dpi.get());
    // Icons are coverage masks tied to a pixel grid, exactly like glyphs, so
    // the bitmap atlas needs the same number (§3.3).
    silka_widgets::active_images().set_scale_factor(dpi.get());
    page.view(cx)
}

/// The whole shell: a full-height sidebar beside toolbar, page and status bar.
///
/// The root scope reads the **theme** (every piece of chrome is made of
/// tokens, so a preset change genuinely does rebuild all of it) but not the
/// selected page — that lives one level down, so switching pages rebuilds the
/// chrome that names the page and the content area only (§2.5).
fn skeleton(cx: &BuildCtx, initial: Page) -> View {
    let t: Theme = cx.expect_env::<Signal<Theme>>().get();
    let dpi: ScaleFactor = cx.expect_env::<Signal<ScaleFactor>>().get();
    active_fonts().set_scale_factor(dpi.get());
    // Icons are coverage masks tied to a pixel grid, exactly like glyphs, so
    // the bitmap atlas needs the same number (§3.3).
    silka_widgets::active_images().set_scale_factor(dpi.get());

    let page = use_signal(|| initial);

    let body = column([
        toolbar(page),
        divider().into(),
        content(page),
        divider().into(),
        status_bar(page),
    ])
    .cross(CrossAlign::Stretch);

    row([side(page), View::from(expanded(body))])
        // The sidebar is as tall as the window, not as tall as its rows.
        .cross(CrossAlign::Stretch)
        .background(content_background(&t))
        .into()
}

/// A segmented control at toolbar size.
fn segments(t: &Theme, item: impl IntoIterator<Item = &'static str>, height: ControlToken) -> Tabs {
    tabs(item.into_iter().map(tab))
        .variant(TabsVariant::Segmented)
        .style(TabsStyle::toolbar(t, height))
}

/// The toolbar: sidebar toggle and page name at the start, the two switchers
/// that change how everything looks at the end.
///
/// Its own component, so flipping a switcher does not rebuild the page that
/// happens to be open — only the bar and whatever actually reads the theme.
fn toolbar(page: Signal<Page>) -> View {
    component("top-bar", move |cx| {
        let t: Theme = cx.expect_env::<Signal<Theme>>().get();
        let theme_sig: Signal<Theme> = cx.expect_env();
        let mode: Signal<AppearanceMode> = cx.expect_env();
        let folded: Signal<SidebarFolded> = cx.expect_env();
        let inset: WindowButtonsInset = cx.expect_env();

        let preset_picker = segments(&t, ["Cupertino", "Tailwind"], ControlToken::Md)
            .selected(usize::from(t.preset == Preset::Tailwind))
            .label(PRESET_NAME)
            .on_select(move |i| {
                let preset = if i == 0 {
                    Preset::Cupertino
                } else {
                    Preset::Tailwind
                };
                theme_sig.update(|t| *t = t.with_preset(preset));
            });

        let appearance_picker = segments(
            &t,
            AppearanceMode::ALL.map(AppearanceMode::title),
            ControlToken::Md,
        )
        .selected(mode.get().index())
        .label(APPEARANCE_LABEL)
        .on_select(move |i| {
            let m = AppearanceMode::ALL[i];
            mode.set(m);
            // Applied here as well as in the frame callback so the
            // switcher also works in a headless test, where there is no
            // window to announce anything.
            if let Some(a) = m.appearance() {
                theme_sig.update(|t| *t = t.with_appearance(a));
            }
        });

        // With the sidebar folded away the traffic lights sit on this bar, so
        // it has to make room for them itself.
        let initial = if folded.get().0 {
            inset.0.max(t.space(1.0))
        } else {
            t.space(1.0)
        };

        let content = row([
            icon_button(IconName::Menu, FOLD_LABEL)
                .variant(ButtonVariant::Ghost)
                .md()
                .toggled(!folded.get().0)
                .on_press(move || folded.update(|s| s.0 = !s.0))
                .into(),
            text(page.get().title())
                .size(t.typography.headline.size)
                .weight(FontWeight::SEMIBOLD)
                .tracking(t.typography.headline.tracking)
                .color(t.color.label)
                .single_line()
                .into(),
            // The spacer that pushes the switchers to the far side; it is a
            // flex child with zero size, so the layout engine owns the gap
            // rather than a hand-computed number.
            View::from(spacer()),
            View::from(preset_picker),
            View::from(appearance_picker),
        ])
        .spacing(t.space(2.0))
        .cross(CrossAlign::Center)
        .padding(Insets {
            right: t.space(4.0),
            left: initial,
            ..Insets::ZERO
        });

        constrained(
            BoxConstraints::new(0.0, f32::INFINITY, TITLE_BAR_HEIGHT, TITLE_BAR_HEIGHT),
            content,
        )
        .into()
    })
}

/// The status bar: where you are in the catalogue, and the two settings that
/// are set once and then left alone.
fn status_bar(page: Signal<Page>) -> View {
    component("status-bar", move |cx| {
        let t: Theme = cx.expect_env::<Signal<Theme>>().get();
        let theme_sig: Signal<Theme> = cx.expect_env();
        let motion: Signal<ReducedMotion> = cx.expect_env();
        let density: Signal<DensityChoice> = cx.expect_env();

        let density_picker = segments(&t, ["Comfortable", "Compact"], ControlToken::Sm)
            .selected(usize::from(t.density == Density::Compact))
            .label(DENSITY_NAME)
            .on_select(move |i| {
                let k = if i == 0 {
                    Density::Comfortable
                } else {
                    Density::Compact
                };
                density.set(DensityChoice(k));
                // Applied here as well as in the frame callback, the same way
                // the appearance switcher does it: a headless test has no
                // frame callback to lean on.
                theme_sig.update(|t| *t = density_theme(*t, DensityChoice(k)));
            });

        // The switch only writes the signal; the animation driver itself is
        // flipped by the frame callback, because `set_motion` belongs to the
        // runtime and a view callback may only touch signals (§2.5).
        let mut style = SwitchStyle::from_theme(&t);
        // The bar is one small control tall in either density, so the switch
        // is sized to that here rather than taken from the density.
        let height = t.control_of(ControlToken::Sm);
        style.track = Size::new(height + t.space(3.0), height - t.space(1.0));
        style.pill.style = CornerStyle::Arc;
        style.min_target = height;
        let motion_toggle = switch(MOTION_NAME)
            .on(motion.get().0)
            .style(style)
            .on_change(move |v| motion.set(ReducedMotion(v)));

        row([
            text(format!(
                "{} components  ·  {}",
                Page::ALL.len(),
                page.get().group().title()
            ))
            .size(t.typography.subheadline.size)
            .color(t.color.secondary_label)
            .single_line()
            .into(),
            View::from(spacer()),
            View::from(density_picker),
            View::from(motion_toggle),
        ])
        .spacing(t.space(4.0))
        .cross(CrossAlign::Center)
        .padding(Insets::symmetric(t.space(4.0), t.space(1.0)))
        .into()
    })
}

/// The navigation sidebar: one row per catalogue entry, grouped by tier.
fn side(page: Signal<Page>) -> View {
    component("navigation", move |cx| {
        let t: Theme = cx.expect_env::<Signal<Theme>>().get();
        let folded: Signal<SidebarFolded> = cx.expect_env();
        let inset: WindowButtonsInset = cx.expect_env();
        let active = page.get();
        let style = SidebarStyle::source_list(&t);

        let mut child: Vec<View> = Vec::with_capacity(Page::ALL.len() + Group::ALL.len());
        for group in Group::ALL {
            let group_content: Vec<Page> = Page::ALL
                .into_iter()
                .filter(|h| h.group() == group)
                .collect();
            if group_content.is_empty() {
                continue;
            }
            // The caption sits closer to its own rows than to the group above.
            let top = if child.is_empty() { 1.0 } else { 4.0 };
            child.push(
                row([sidebar_section(group.title()).color(t.color.secondary_label)])
                    .padding(Insets {
                        top: t.space(top),
                        bottom: t.space(1.0),
                        ..Insets::symmetric(t.space(2.5), 0.0)
                    })
                    .into(),
            );
            for h in group_content {
                child.push(
                    sidebar_item(h.title())
                        .key(h.slug())
                        .style(style)
                        .selected(h == active)
                        .on_press(move || page.set(h))
                        .into(),
                );
            }
        }

        // Level with the toolbar, so the hairline under it lines up with
        // nothing being out of place on this side.
        let header = constrained(
            BoxConstraints::new(0.0, f32::INFINITY, TITLE_BAR_HEIGHT, TITLE_BAR_HEIGHT),
            row([
                text(BRAND)
                    .size(t.typography.headline.size)
                    .weight(FontWeight::SEMIBOLD)
                    .tracking(t.typography.headline.tracking)
                    .color(t.color.label)
                    .single_line(),
                text("Gallery")
                    .size(t.typography.headline.size)
                    .color(t.color.tertiary_label)
                    .single_line(),
            ])
            .spacing(t.space(1.5))
            .cross(CrossAlign::Center)
            .padding(Insets {
                left: inset.0.max(t.space(4.5)),
                ..Insets::ZERO
            }),
        );

        let list = column(child).cross(CrossAlign::Stretch).padding(Insets {
            bottom: t.space(3.0),
            ..Insets::symmetric(t.space(2.0), 0.0)
        });

        sidebar([View::from(header), View::from(expanded(scroll_view(list)))])
            .style(style)
            .width(sidebar_width(&t))
            .collapsed(folded.get().0)
            .label(SIDE_NAME)
            .into()
    })
}

/// The sidebar's expanded width in logical points.
fn sidebar_width(t: &Theme) -> f32 {
    t.typography.body_size * SIDEBAR_EM
}

/// The content area: the page that is currently selected.
///
/// Each page is built inside a component **keyed by its slug**, so switching
/// pages drops the old scope with all of its state instead of handing the
/// next page a drawer full of someone else's signals.
fn content(page: Signal<Page>) -> View {
    let outer = component("content", move |cx| {
        let _t: Theme = cx.expect_env::<Signal<Theme>>().get();
        let h = page.get();
        let inner = component(h.slug(), move |cx| h.view(cx));

        if h.scrolls_itself() {
            inner
        } else {
            // Everything else gets a scrolling container, so a long catalogue
            // page is still reachable in a small window instead of being cut
            // off at the bottom edge.
            scroll_view(inner).label(h.title()).into()
        }
    });
    expanded(outer).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::access::AccessRole;
    use silka_core::input::{Event, PointerButton, PointerEvent, PointerPhase};
    use silka_core::tree::NodeId;
    use silka_paint::{Point, Rect, Size};
    use silka_theme::ControlToken;
    use std::time::Duration;

    const VIEWPORT: Size = Size::new(1280.0, 860.0);

    fn ui(theme: Theme) -> AppRuntime {
        let mut ui =
            application(theme, Page::INITIAL, false).sized(VIEWPORT.width, VIEWPORT.height);
        ui.frame();
        ui
    }

    /// A node's rectangle **according to the a11y tree** — the tests click
    /// exactly where a screen reader announces (§3.8).
    fn bounds(ui: &AppRuntime, label: &str) -> Rect {
        let tree = ui.access_tree();
        tree.find_label(label)
            .unwrap_or_else(|| panic!("no node labelled {label:?}:\n{}", tree.dump()))
            .bounds
    }

    fn has_label(ui: &AppRuntime, label: &str) -> bool {
        ui.access_tree().find_label(label).is_some()
    }

    /// One full tap at point `p`, followed by the frame it schedules.
    fn click(ui: &mut AppRuntime, p: Point) {
        for e in [
            PointerEvent::new(PointerPhase::Move, p, Duration::ZERO),
            PointerEvent::new(PointerPhase::Down, p, Duration::from_millis(8))
                .button(PointerButton::Primary),
            PointerEvent::new(PointerPhase::Up, p, Duration::from_millis(60))
                .button(PointerButton::Primary),
        ] {
            ui.dispatch(&Event::Pointer(e));
        }
        ui.frame();
    }

    fn theme() -> Theme {
        Theme::cupertino(Appearance::Dark)
    }

    #[test]
    fn the_sidebar_shows_the_whole_catalogue() {
        let ui = ui(theme());
        let tree = ui.access_tree();
        let label: Vec<&str> = tree
            .entries()
            .iter()
            .filter(|e| e.node.role == AccessRole::ListItem)
            .filter_map(|e| e.node.label.as_deref())
            .collect();
        for h in Page::ALL {
            assert!(
                label.contains(&h.title()),
                "component '{}' has no navigation row — a gallery that does not \
                 list its components is a gallery that lies",
                h.title()
            );
        }
    }

    #[test]
    fn a_navigation_click_changes_the_page() {
        let mut ui = ui(theme());
        // The counter page is the smallest page with an unmistakable label.
        let button = bounds(&ui, Page::Counter.title());
        click(&mut ui, button.center());

        assert!(
            has_label(&ui, crate::counter::ADD_BUTTON),
            "the counter page did not open after its button was clicked"
        );
    }

    /// True when the scene paints a box in exactly this colour.
    ///
    /// The shell's own background quad is what the eye actually sees; the
    /// window's clear colour is set by the frame callback, which does not exist
    /// in a headless test.
    fn paints_background(ui: &AppRuntime, color: silka_paint::Color) -> bool {
        ui.scene().commands().iter().any(|c| match c {
            silka_paint::Command::Quad(q) => q.background == color,
            _ => false,
        })
    }

    #[test]
    fn the_preset_picker_swaps_the_tokens_of_the_whole_app() {
        // Dark, because that is where the two presets' content planes differ:
        // in light both are plain white and the colour would prove nothing.
        let cupertino = content_background(&Theme::cupertino(Appearance::Dark));
        let tailwind = content_background(&Theme::tailwind(Appearance::Dark));
        assert_ne!(cupertino, tailwind);

        let mut ui = ui(theme());
        assert!(paints_background(&ui, cupertino));
        assert!(!paints_background(&ui, tailwind));

        let tab_tailwind = bounds(&ui, "Tailwind");
        click(&mut ui, tab_tailwind.center());

        let theme: Signal<Theme> = ui.env().expect("Signal<Theme>");
        assert_eq!(theme.get().preset, Preset::Tailwind);
        assert!(
            paints_background(&ui, tailwind),
            "the background must follow the preset, not stick to the old value"
        );
    }

    #[test]
    fn the_appearance_picker_pins_dark() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        let dark_tab = bounds(&ui, AppearanceMode::Dark.title());
        click(&mut ui, dark_tab.center());

        let mode: Signal<AppearanceMode> = ui.env().expect("Signal<AppearanceMode>");
        assert_eq!(mode.get(), AppearanceMode::Dark);
        let theme: Signal<Theme> = ui.env().expect("Signal<Theme>");
        assert_eq!(theme.get().appearance, Appearance::Dark);
    }

    #[test]
    fn system_mode_follows_the_os_and_a_pinned_mode_does_not() {
        let light = Theme::cupertino(Appearance::Light);
        // Following the OS: a dark-mode change on the OS lands.
        assert_eq!(
            following_theme(light, AppearanceMode::System, Appearance::Dark).appearance,
            Appearance::Dark
        );
        // Pinned: the same OS change is ignored.
        assert_eq!(
            following_theme(light, AppearanceMode::Light, Appearance::Dark).appearance,
            Appearance::Light
        );
        // And the preset always survives — this is the bug that would make the
        // preset switcher useless: the OS resets it every frame.
        let tailwind = Theme::tailwind(Appearance::Dark);
        assert_eq!(
            following_theme(tailwind, AppearanceMode::System, Appearance::Light).preset,
            Preset::Tailwind
        );
    }

    #[test]
    fn the_motion_toggle_changes_the_animation_driver() {
        let mut ui = ui(theme());
        let toggle = bounds(&ui, MOTION_NAME);
        click(&mut ui, toggle.center());

        let motion: Signal<ReducedMotion> = ui.env().expect("Signal<ReducedMotion>");
        assert!(motion.get().0, "the toggle did not write the motion signal");
    }

    /// The density picker changes the **theme the shell serves**, and the
    /// change is visible in geometry — a sidebar row grows under Comfortable. A
    /// signal write that never reached the theme would pass the picker and fail
    /// this.
    #[test]
    fn density_picker_changes_row_height() {
        let mut ui = ui(theme());
        let row = Page::Primitives.title();
        let compact = theme().with_density(Density::Compact);
        let comfortable = theme().with_density(Density::Comfortable);

        // The gallery opens compact, whatever density the theme came with.
        assert_eq!(
            bounds(&ui, row).size.height,
            compact.control_of(ControlToken::Md)
        );

        // Click each **segment's own center**: the segments are equal, so the
        // quarter points are correct by construction. The control is measured
        // again each time, because density moves the status bar it sits in.
        for (position, density, theme) in [
            (0.25, Density::Comfortable, comfortable),
            (0.75, Density::Compact, compact),
        ] {
            let picker = bounds(&ui, DENSITY_NAME);
            click(
                &mut ui,
                Point::new(
                    picker.min_x() + picker.size.width * position,
                    picker.center().y,
                ),
            );
            let signal: Signal<DensityChoice> = ui.env().expect("Signal<Density>");
            assert_eq!(signal.get(), DensityChoice(density));
            assert_eq!(
                bounds(&ui, row).size.height,
                theme.control_of(ControlToken::Md),
                "row height did not follow {density:?}"
            );
        }
    }

    #[test]
    fn every_page_can_be_built_and_produces_an_image() {
        for h in Page::ALL {
            let mut ui = application(theme(), h, true).sized(VIEWPORT.width, VIEWPORT.height);
            ui.frame();
            assert!(!ui.scene().is_empty(), "page '{}' draws nothing", h.title());
        }
    }

    // -- layout: the shell has to be *arranged*, not merely present ---------

    #[test]
    fn full_height_sidebar_sits_beside_toolbar_content_and_status_bar() {
        let t = theme();
        let mut ui = ui(t);

        let side = bounds(&ui, SIDE_NAME);
        let preset = bounds(&ui, PRESET_NAME);
        let appearance = bounds(&ui, APPEARANCE_LABEL);
        let density = bounds(&ui, DENSITY_NAME);
        let motion = bounds(&ui, MOTION_NAME);

        // The sidebar hugs the reading-start edge, keeps the width the
        // catalogue was laid out for, and runs the whole height of the window —
        // on macOS the traffic lights sit on it.
        assert_eq!(
            side.min_x(),
            0.0,
            "the sidebar does not touch the left edge"
        );
        assert_eq!(
            side.min_y(),
            0.0,
            "the sidebar does not start at the top edge"
        );
        assert!(
            (side.size.width - sidebar_width(&t)).abs() < 0.5,
            "the sidebar width is {}, not {}",
            side.size.width,
            sidebar_width(&t)
        );
        assert!(
            side.max_y() >= VIEWPORT.height - 0.5,
            "the sidebar stops at {} although the window is {} high",
            side.max_y(),
            VIEWPORT.height
        );

        // Toolbar: beside the sidebar, inside its band, preset before view, and
        // pushed to the far side.
        for (name, k) in [("preset", preset), ("appearance", appearance)] {
            assert!(
                k.min_x() > VIEWPORT.width * 0.5,
                "{name} slid to the left: {k:?}"
            );
            assert!(
                k.min_y() >= 0.0 && k.max_y() <= TITLE_BAR_HEIGHT,
                "{name} left the toolbar: {k:?}"
            );
        }
        assert!(appearance.min_x() >= preset.max_x());
        assert!(appearance.max_x() <= VIEWPORT.width);

        // Status bar: along the bottom edge, density before motion.
        for (name, k) in [("density", density), ("motion", motion)] {
            assert!(
                k.min_x() > side.max_x() && k.max_x() <= VIEWPORT.width,
                "{name} left the content column: {k:?}"
            );
            assert!(
                k.min_y() > VIEWPORT.height - TITLE_BAR_HEIGHT && k.max_y() <= VIEWPORT.height,
                "{name} is not in the status bar: {k:?}"
            );
        }
        assert!(motion.min_x() >= density.max_x());

        // Every navigation button lives inside the sidebar — the arrangement
        // no unit test would notice if the row above collapsed.
        for h in Page::ALL {
            let b = bounds(&ui, h.title());
            assert!(
                b.min_x() >= side.min_x() - 0.5 && b.max_x() <= side.max_x() + 0.5,
                "button '{}' leaves the sidebar: {b:?} vs {side:?}",
                h.title()
            );
        }

        // And the page opens **beside** the sidebar, never underneath it.
        let nav_counter = bounds(&ui, Page::Counter.title()).center();
        click(&mut ui, nav_counter);
        let add = bounds(&ui, crate::counter::ADD_BUTTON);
        assert!(
            add.min_x() >= side.max_x() - 0.5,
            "the page content covers the sidebar: {} < {}",
            add.min_x(),
            side.max_x()
        );
        assert!(
            add.min_y() >= TITLE_BAR_HEIGHT && add.max_y() <= density.min_y(),
            "page content overlaps the toolbar or status bar: {add:?}"
        );
    }

    // -- pixel proof: the shell is not just a tree, it is on the screen -----

    /// Count the pixels that are **not** the background colour in a region,
    /// and hash it: enough to answer "did this part of the screen change?".
    fn snippet(
        img: &silka_renderer::Rgba8Image,
        territory: Rect,
        background: silka_paint::Color,
        scale: f64,
    ) -> (u32, u64) {
        let f = |v: f32| (v as f64 * scale).round().max(0.0) as u32;
        let mut n = 0u32;
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for y in f(territory.min_y())..f(territory.max_y()).min(img.height()) {
            for x in f(territory.min_x())..f(territory.max_x()).min(img.width()) {
                let p = img.pixel(x, y);
                for c in p {
                    hash ^= c as u64;
                    hash = hash.wrapping_mul(0x100_0000_01b3);
                }
                let far = |c: u8, token: f32| (c as f32 - token * 255.0).abs() > 24.0;
                if far(p[0], background.r) || far(p[1], background.g) || far(p[2], background.b) {
                    n += 1;
                }
            }
        }
        (n, hash)
    }

    /// The test that cannot stay green with a blank window: the gallery is
    /// rendered through the same GPU path the window uses, and switching preset
    /// or appearance has to change the **pixels** — not merely a signal.
    #[test]
    fn changing_preset_and_dark_mode_changes_the_pixels_on_screen() {
        let Ok(gpu) = silka_renderer::Gpu::headless() else {
            eprintln!("skipped: no GPU for headless rendering");
            return;
        };

        const SCALE: f64 = 2.0;
        let light = Theme::cupertino(Appearance::Light);
        let mut ui = ui(light);
        // The scale factor the window would report; without it the glyphs are
        // rasterised for the wrong resolution.
        if let Some(s) = ui.env::<Signal<ScaleFactor>>() {
            s.set(ScaleFactor(SCALE as f32));
        }
        ui.frame();

        let mut target = silka_renderer::OffscreenTarget::new(
            &gpu,
            silka_renderer::SurfaceGeometry::from_logical(VIEWPORT, SCALE),
        )
        .expect("target headless");
        let draw = |ui: &AppRuntime, target: &mut silka_renderer::OffscreenTarget| {
            active_fonts()
                .with(|engine| target.render_with_glyphs(&gpu, ui.scene(), engine))
                .expect("render the gallery shell")
        };

        let side = bounds(&ui, SIDE_NAME);
        let before = draw(&ui, &mut target);
        let (n0, h0) = snippet(&before, side, light.color.surface, SCALE);
        assert!(
            n0 > 500,
            "the sidebar is nearly empty on screen: only {n0} non-background pixels"
        );

        // Negative control: a band above the window has nothing in it, so the
        // sampling threshold cannot be passing by accident.
        let empty = Rect::new(0.0, -20.0, VIEWPORT.width, 10.0);
        assert_eq!(snippet(&before, empty, light.color.surface, SCALE).0, 0);

        let tab_tailwind = bounds(&ui, "Tailwind").center();
        click(&mut ui, tab_tailwind);
        let tailwind = draw(&ui, &mut target);
        let (_, h1) = snippet(&tailwind, side, light.color.surface, SCALE);
        assert_ne!(h0, h1, "changing the preset did not change a single pixel");

        let dark_tab = bounds(&ui, AppearanceMode::Dark.title()).center();
        click(&mut ui, dark_tab);
        let dark = draw(&ui, &mut target);
        let (_, h2) = snippet(&dark, side, light.color.surface, SCALE);
        assert_ne!(h1, h2, "dark mode did not change a single pixel");
    }

    /// Run the springs until nothing moves, then take one more frame.
    fn settle(ui: &mut AppRuntime) {
        // A clock of its own: the loop runs far faster than real time.
        let mut now = std::time::Instant::now();
        for _ in 0..240 {
            now += Duration::from_millis(8);
            let _ = ui.animate_at(now, forward);
            ui.frame();
        }
    }

    /// Folding the sidebar gives its width to the page, and unfolding brings it
    /// back — with the traffic lights' space moving onto the toolbar meanwhile.
    #[test]
    fn sidebar_folds_and_unfolds() {
        const INSET: f32 = 80.0;
        let mut ui = application(theme(), Page::INITIAL, false)
            .with_env(|_| WindowButtonsInset(INSET))
            .sized(VIEWPORT.width, VIEWPORT.height);
        ui.frame();
        let toggle = bounds(&ui, FOLD_LABEL);
        assert!(toggle.min_x() >= sidebar_width(&theme()));

        click(&mut ui, toggle.center());
        settle(&mut ui);
        let folded = bounds(&ui, FOLD_LABEL);
        assert!(
            (folded.min_x() - INSET).abs() < 0.5,
            "the fold button covers the traffic lights or did not move: {folded:?}"
        );

        click(&mut ui, folded.center());
        settle(&mut ui);
        assert_eq!(bounds(&ui, FOLD_LABEL), toggle);
    }

    /// The toolbar names the page, so the page does not say it twice; on its
    /// own it does.
    #[test]
    fn page_title_is_shown_once() {
        let count = |solo| {
            let mut ui =
                application(theme(), Page::Button, solo).sized(VIEWPORT.width, VIEWPORT.height);
            ui.frame();
            ui.access_tree()
                .entries()
                .iter()
                .filter(|e| e.node.role != AccessRole::ListItem)
                .filter(|e| e.node.label.as_deref() == Some(Page::Button.title()))
                .count()
        };
        // Toolbar title, plus the scroll container that carries the same name.
        assert_eq!(count(false), 2);
        assert_eq!(count(true), 1);
    }

    #[test]
    fn solo_does_not_bring_the_shell() {
        let mut ui =
            application(theme(), Page::Counter, true).sized(VIEWPORT.width, VIEWPORT.height);
        ui.frame();
        assert!(
            !has_label(&ui, SIDE_NAME),
            "solo mode should have no sidebar"
        );
    }

    /// The cost of opening a page, as a count rather than a time: a page nested
    /// a level deeper must not multiply the layout work of everything inside it.
    #[test]
    fn no_page_lays_its_nodes_out_over_and_over() {
        fn walk(tree: &RenderTree, id: NodeId, nodes: &mut u32, runs: &mut u32) {
            *nodes += 1;
            *runs += tree.layout_count(id);
            for child in tree.children(id) {
                walk(tree, *child, nodes, runs);
            }
        }
        for page in Page::ALL {
            // A runtime owns its thread's signals, so each page gets a thread.
            let (nodes, runs) = std::thread::spawn(move || {
                let mut ui =
                    application(theme(), page, false).sized(VIEWPORT.width, VIEWPORT.height);
                ui.frame();
                let (mut nodes, mut runs) = (0, 0);
                walk(ui.tree(), ui.tree().root(), &mut nodes, &mut runs);
                (nodes, runs)
            })
            .join()
            .expect("the page builds");
            assert!(
                runs <= nodes * 25,
                "{}: {runs} layouts for {nodes} nodes",
                page.slug()
            );
        }
    }
}
