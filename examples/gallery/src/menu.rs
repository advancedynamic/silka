//! Demo page: **menu / context menu** (`KOMPONEN.md` Tier 3 `context_menu`).
//!
//! This is the **in-app** menu — drawn by us, inside the window. It is not the
//! native menubar at the top of the macOS screen, and it is not the tray menu;
//! those belong to `silka_platform::menu`, and
//! [`mod@silka_widgets::menu`] opens with the table that says
//! which to reach for when.
//!
//! What the eye checks here, one Definition of Done item at a time:
//!
//! - **Correct in both presets**: panel and row corners are squircles in
//!   Cupertino and arcs in Tailwind (`--preset tailwind`); every colour is a
//!   token, so an OS dark-mode switch mid-session follows immediately.
//! - **Spring transitions**: hover the trigger — its background *moves towards*
//!   the hover colour instead of jumping; open and immediately close it and the
//!   disclosure triangle reverses carrying its velocity.
//! - **It rides the overlay system**: drag the window until the trigger nears
//!   the bottom edge and the panel **flips above it**; nudge the right edge and
//!   the submenu opens leftwards instead. Not one coordinate of that is
//!   computed by the menu itself.
//! - **Full keyboard support**: Tab reaches the trigger, Space/↓ opens it,
//!   ↑/↓ walk the rows (skipping separators and the disabled row), Home/End
//!   jump, → opens the submenu and ← backs out, Return chooses, **Esc closes
//!   one level** rather than everything, and typing letters jumps to a matching
//!   row — native-menu typeahead.
//! - **Right-click**: the canvas below opens the same menu **at the cursor**,
//!   while an ordinary left-click on it still does nothing but pass through.
//!   Shift+F10 opens it from the keyboard.
//! - **Hit target ≥ 44pt** on the trigger and on every row; checkable rows
//!   carry a check mark or a radio dot, and the shortcut column is right where
//!   a native menu puts it.
//!
//! ```text
//! cargo run -p silka-gallery -- --page menu
//! cargo run -p silka-gallery -- --page menu --preset tailwind --appearance light
//! ```

use silka_core::access::AccessRole;
use silka_core::app::{BuildCtx, ScaleFactor};
use silka_core::input::KeyCode;
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::{BoxConstraints, CrossAlign, MainAlign};
use silka_core::view::{column, constrained, row, View};
use silka_paint::Insets;
use silka_text::FontWeight;
use silka_theme::Theme;
use silka_widgets::menu::{cmd, cmd_shift, item, menu, separator, MenuEntry, MenuState};
use silka_widgets::{active_fonts, overlay_layer, text};

/// The page title.
pub const TITLE: &str = "Menu & context menu";

/// The name of the button-triggered menu.
pub const VIEW_LABEL: &str = "View";
/// The name of the chip-triggered menu.
pub const LABEL_FILTER: &str = "Filter";
/// The name of the right-click region.
pub const CANVAS_LABEL: &str = "Canvas";

/// The entries of the "View" menu — icons, shortcuts, checkables, a
/// disabled row, a separator, and a nested submenu, all in one place so the
/// page shows every kind of row at once.
pub fn view_content() -> Vec<MenuEntry> {
    vec![
        item("view.zoom_in", "Zoom in")
            .icon("+")
            .shortcut(cmd(KeyCode::Character('+')))
            .into(),
        item("view.zoom_out", "Zoom out")
            .icon("−")
            .shortcut(cmd(KeyCode::Character('-')))
            .into(),
        item("view.zoom_reset", "Actual size")
            .shortcut(cmd(KeyCode::Character('0')))
            .into(),
        separator(),
        item("view.grid", "Show grid").checkbox(true).into(),
        item("view.ruler", "Show ruler").checkbox(false).into(),
        separator(),
        item("view.sort", "Sort by")
            .submenu([
                item("sort.name", "Name").radio(true),
                item("sort.date", "Date modified").radio(false),
                item("sort.size", "Size").radio(false),
            ])
            .into(),
        item("view.export", "Export view…")
            .shortcut(cmd_shift(KeyCode::Character('e')))
            .enabled(false)
            .into(),
    ]
}

/// The entries of the "Filter" chip menu — one radio group, nothing else.
pub fn filter_content() -> Vec<MenuEntry> {
    vec![
        item("filter.all", "All transactions").radio(true).into(),
        item("filter.in", "Money in").radio(false).into(),
        item("filter.out", "Money out").radio(false).into(),
        separator(),
        item("filter.clear", "Clear filter").into(),
    ]
}

/// The entries of the canvas context menu.
pub fn context_content() -> Vec<MenuEntry> {
    vec![
        item("ctx.cut", "Cut")
            .shortcut(cmd(KeyCode::Character('x')))
            .into(),
        item("ctx.copy", "Copy")
            .shortcut(cmd(KeyCode::Character('c')))
            .into(),
        item("ctx.paste", "Paste")
            .shortcut(cmd(KeyCode::Character('v')))
            .enabled(false)
            .into(),
        separator(),
        item("ctx.arrange", "Arrange")
            .submenu([
                item("ctx.front", "Bring to front"),
                item("ctx.back", "Send to back"),
            ])
            .into(),
        item("ctx.delete", "Delete").into(),
    ]
}

/// The view tree for the whole page — this is what gets handed to
/// `run_app_with`.
pub fn page(cx: &BuildCtx) -> View {
    let t: Theme = cx.expect_env::<Signal<Theme>>().get();
    // Text is rasterized at the real screen resolution; the logical sizes below
    // do not change with it (§3.3).
    let dpi: ScaleFactor = cx.expect_env::<Signal<ScaleFactor>>().get();
    active_fonts().set_scale_factor(dpi.get());

    // One signal per menu — every rule (the highlight skipping separators, a
    // submenu closing when the pointer moves away, Esc closing one level) lives
    // in `MenuState::apply`, so this page writes no rules at all.
    let view = use_signal(MenuState::new);
    let filter = use_signal(MenuState::new);
    let context = use_signal(MenuState::new);
    let last = use_signal(|| String::from("—"));

    let view_m = menu(view_content())
        .label(VIEW_LABEL)
        .key("view-menu")
        .bind(view)
        .on_activate(move |id| last.set(id.to_string()));
    let m_filter = menu(filter_content())
        .label(LABEL_FILTER)
        .key("menu-filter")
        .chip(true)
        .bind(filter)
        .on_activate(move |id| last.set(id.to_string()));
    let context_m = menu(context_content())
        .label(CANVAS_LABEL)
        .key("context-menu")
        .bind(context)
        .on_activate(move |id| last.set(id.to_string()));

    let body = body(
        cx,
        &t,
        row([view_m.trigger(VIEW_LABEL), m_filter.trigger(LABEL_FILTER)])
            .spacing(t.space(3.0))
            .cross(CrossAlign::Center)
            .into(),
        context_m.context_area(canvas(&t)),
        last.get(),
    );

    // Content first, panels after: the order written here **is** the stacking
    // order (`silka_widgets::overlay`), and not one panel computes its own
    // position.
    let mut layer = overlay_layer(body);
    for panel in view_m
        .overlays()
        .into_iter()
        .chain(m_filter.overlays())
        .chain(context_m.overlays())
    {
        layer = layer.overlay(panel);
    }
    layer.into()
}

/// The right-click surface: a plain card, deliberately not a control.
fn canvas(t: &Theme) -> View {
    let content = column([
        View::from(
            text("Right-click here")
                .size(t.typography.body_size)
                .weight(FontWeight::MEDIUM)
                .color(t.color.label)
                .single_line(),
        ),
        View::from(
            text("Shift+F10 opens it from the keyboard.")
                .size(t.typography.body_size)
                .color(t.color.secondary_label)
                .single_line(),
        ),
    ])
    .spacing(t.space(1.0))
    .main(MainAlign::Center)
    .cross(CrossAlign::Center);

    constrained(
        BoxConstraints::new(t.space(96.0), f32::INFINITY, t.space(36.0), t.space(36.0)),
        silka_core::view::pad(Insets::all(t.space(4.0)), content)
            .background(t.color.surface_sunken)
            .corners(t.corners(t.radius.lg))
            .border(t.space(0.25), t.color.separator),
    )
    .into()
}

/// The content behind the overlay layer: title, the two triggers, the canvas,
/// and the "last chosen" line that proves a click really ran something.
fn body(cx: &BuildCtx, t: &Theme, trigger: View, canvas: View, last: String) -> View {
    let opener = crate::header::opener(
        cx,
        t,
        TITLE,
        "An in-application menu: drawn by us, themed, spring-animated. The \
         global macOS menu and the tray menu are not this — those belong to \
         silka-platform. Arrows walk the rows, → opens a submenu, ← goes back, \
         Esc closes one level, and typing a letter jumps to the matching row.",
    );

    column([
        opener,
        trigger,
        canvas,
        View::from(
            text(format!("Last picked: {last}"))
                .size(t.typography.body_size)
                .weight(FontWeight::MEDIUM)
                .color(t.color.accent)
                .single_line()
                // Announced from this line only; it is not a control.
                .role(AccessRole::Label),
        ),
    ])
    .spacing(t.space(4.0))
    .main(MainAlign::Start)
    .cross(CrossAlign::Start)
    .padding(Insets::all(t.space(5.0)))
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::access::{AccessActions, AccessTree};
    use silka_core::app::AppRuntime;
    use silka_core::input::{Event, KeyEvent, NamedKey, PointerButton, PointerEvent, PointerPhase};
    use silka_paint::{Point, Rect, Size};
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset};
    use std::time::{Duration, Instant};

    const VIEWPORT: Size = Size::new(960.0, 700.0);
    /// The gap between test frames — 120 Hz, the number a ProMotion display
    /// link reports. A **fake clock**, not `Instant::now()`: tests must not
    /// depend on how fast the CI machine runs their loop (§9.5).
    const ONE_FRAME: Duration = Duration::from_millis(8);

    struct Screen {
        ui: AppRuntime,
        clock: Instant,
    }

    impl Screen {
        fn new(theme: Theme) -> Self {
            let mut screen = Self {
                ui: headless_app(theme, page).sized(VIEWPORT.width, VIEWPORT.height),
                clock: Instant::now(),
            };
            screen.let_settle();
            screen
        }

        /// One complete frame: the animation tick first (§3.5), then
        /// rebuild → layout → paint — the same order as the shell.
        fn frame(&mut self) {
            self.clock += ONE_FRAME;
            self.ui.animate_at(self.clock, silka_widgets::advance);
            self.ui.frame();
        }

        /// Pump frames until nothing is left to do. The cap is deliberate: work
        /// that never finishes must be a failure, not a hang.
        fn let_settle(&mut self) {
            for _ in 0..600 {
                self.frame();
                if self.ui.is_idle() {
                    return;
                }
            }
            panic!("something never stops moving");
        }

        fn tree(&self) -> AccessTree {
            self.ui.access_tree()
        }

        fn bounds(&self, label: &str) -> Rect {
            let tree = self.tree();
            tree.find_label(label)
                .unwrap_or_else(|| panic!("no node labelled {label:?}:\n{}", tree.dump()))
                .bounds
        }

        /// How many menu rows assistive technology can currently see.
        fn menu_row(&self) -> usize {
            self.tree()
                .entries()
                .iter()
                .filter(|e| e.node.role == AccessRole::MenuItem)
                .count()
        }

        fn exists(&self, label: &str) -> bool {
            self.tree().find_label(label).is_some()
        }

        fn click(&mut self, point: Point, button: PointerButton) {
            for e in [
                PointerEvent::new(PointerPhase::Move, point, Duration::ZERO),
                PointerEvent::new(PointerPhase::Down, point, Duration::from_millis(8))
                    .button(button),
                PointerEvent::new(PointerPhase::Up, point, Duration::from_millis(60))
                    .button(button),
            ] {
                self.ui.dispatch(&Event::Pointer(e));
            }
            self.let_settle();
        }

        fn click_label(&mut self, label: &str) {
            let point = self.bounds(label).center();
            self.click(point, PointerButton::Primary);
        }

        fn press(&mut self, code: KeyCode) {
            self.ui.dispatch(&Event::Key(KeyEvent::pressed(
                code,
                Duration::from_millis(12),
            )));
            self.let_settle();
        }
    }

    #[test]
    fn the_context_menu_and_its_submenu_open_where_the_pointer_is_inside_the_shell() {
        // The page alone starts at the window's corner, where layer and window
        // coordinates agree; only the shell's sidebar pulls them apart.
        let theme = Theme::cupertino(Appearance::Light);
        let mut screen = Screen {
            ui: crate::shell::application(theme, crate::catalog::Page::Menu, false)
                .sized(1200.0, 750.0),
            clock: Instant::now(),
        };
        screen.let_settle();
        let at = screen.bounds(CANVAS_LABEL).center();
        screen.click(at, PointerButton::Secondary);
        let first = screen.bounds("Cut");
        assert!(
            (first.min_x() - at.x).abs() < 20.0 && (first.min_y() - at.y).abs() < 20.0,
            "pointer {at:?}, first row {first:?}"
        );

        let parent = screen.bounds("Arrange");
        let over = PointerEvent::new(PointerPhase::Move, parent.center(), Duration::ZERO);
        screen.ui.dispatch(&Event::Pointer(over));
        screen.let_settle();
        let child = screen.bounds("Bring to front");
        assert!(
            (child.min_x() - parent.max_x()).abs() < 20.0
                && (child.min_y() - parent.min_y()).abs() < 20.0,
            "parent row {parent:?}, submenu row {child:?}"
        );
    }

    #[test]
    fn the_page_shows_two_triggers_and_one_context_area() {
        let screen = Screen::new(Theme::cupertino(Appearance::Dark));
        let tree = screen.tree();

        for label in [VIEW_LABEL, LABEL_FILTER] {
            let e = tree
                .find_label(label)
                .unwrap_or_else(|| panic!("{label} is missing:\n{}", tree.dump()));
            assert_eq!(e.node.role, AccessRole::Button);
            assert!(e.node.actions.contains(AccessActions::EXPAND));
            assert!(
                e.bounds.size.height >= silka_widgets::MIN_HIT_TARGET,
                "the {label} hit target is only {:?}",
                e.bounds.size
            );
        }
        // The canvas advertises that it has a context menu — without that, a
        // right-click menu is invisible to everyone not using a mouse.
        let canvas = tree
            .find_label(CANVAS_LABEL)
            .expect("the context area exists");
        assert!(canvas.node.actions.contains(AccessActions::CONTEXT_MENU));
        // Closed menus do not exist at all for assistive technology.
        assert_eq!(screen.menu_row(), 0);
    }

    #[test]
    fn clicking_a_trigger_opens_and_choosing_changes_the_text_on_screen() {
        let mut screen = Screen::new(Theme::cupertino(Appearance::Light));

        screen.click_label(VIEW_LABEL);
        assert_eq!(
            screen.menu_row(),
            view_content().len() - 2,
            "without separators"
        );
        for e in screen.tree().entries() {
            if e.node.role == AccessRole::MenuItem {
                // A row is content, not a control: it takes the menu-row
                // token, which has no 44pt floor. The *trigger* keeps the
                // floor — that is what `hit_target_of` is for.
                let t = Theme::cupertino(Appearance::Light);
                assert_eq!(
                    e.bounds.size.height,
                    t.control_of(silka_theme::ControlToken::MenuRow),
                    "row {:?} must have the MenuRow height",
                    e.node.label
                );
            }
        }

        screen.click_label("Zoom in");
        assert_eq!(screen.menu_row(), 0, "choosing closes the menu");
        assert!(
            screen.exists("Last picked: view.zoom_in"),
            "the text on screen must change too:\n{}",
            screen.tree().dump()
        );
    }

    #[test]
    fn the_keyboard_opens_a_submenu_and_chooses_inside_it() {
        let mut screen = Screen::new(Theme::tailwind(Appearance::Dark));

        // Tab reaches the first trigger, Space opens it.
        screen.press(KeyCode::Named(NamedKey::Tab));
        screen.press(KeyCode::Named(NamedKey::Space));
        assert!(screen.menu_row() > 0);

        // End lands on the last selectable row (the disabled export row is
        // skipped), which is the submenu parent.
        screen.press(KeyCode::Named(NamedKey::End));
        screen.press(KeyCode::Named(NamedKey::ArrowRight));
        assert!(
            screen.exists("Date modified"),
            "the submenu opens to the side"
        );

        // The submenu opens with its first row highlighted, so ↓ moves to the
        // second one and Return chooses that.
        screen.press(KeyCode::Named(NamedKey::ArrowDown));
        screen.press(KeyCode::Named(NamedKey::Enter));
        assert!(screen.exists("Last picked: sort.date"));
        assert_eq!(screen.menu_row(), 0);
    }

    #[test]
    fn esc_closes_one_level() {
        let mut screen = Screen::new(Theme::cupertino(Appearance::Dark));
        screen.press(KeyCode::Named(NamedKey::Tab));
        screen.press(KeyCode::Named(NamedKey::Space));
        screen.press(KeyCode::Named(NamedKey::End));
        screen.press(KeyCode::Named(NamedKey::ArrowRight));
        assert!(screen.exists("Actual size") && screen.exists("Name"));

        screen.press(KeyCode::Named(NamedKey::Escape));
        assert!(!screen.exists("Name"), "the submenu is closed");
        assert!(
            screen.exists("Actual size"),
            "the parent menu is still open"
        );

        screen.press(KeyCode::Named(NamedKey::Escape));
        assert_eq!(screen.menu_row(), 0);
        assert!(screen.exists("Last picked: —"), "Esc chooses nothing");
    }

    #[test]
    fn a_right_click_on_the_canvas_opens_the_context_menu() {
        let mut screen = Screen::new(Theme::cupertino(Appearance::Light));
        let canvas = screen.bounds(CANVAS_LABEL);
        // Deliberately off-centre: a context menu belongs at the cursor.
        let point = Point::new(canvas.min_x() + 24.0, canvas.min_y() + 24.0);
        screen.click(point, PointerButton::Secondary);

        assert!(
            screen.exists("Cut"),
            "the context menu is open:\n{}",
            screen.tree().dump()
        );
        let row = screen.bounds("Cut");
        assert!(
            row.min_x() >= point.x - 8.0 && row.min_y() >= point.y - 8.0,
            "panel {row:?} must appear near the cursor {point:?}"
        );

        screen.click_label("Copy");
        assert!(screen.exists("Last picked: ctx.copy"));
    }

    #[test]
    fn a_left_click_on_the_canvas_opens_nothing() {
        let mut screen = Screen::new(Theme::cupertino(Appearance::Dark));
        let canvas = screen.bounds(CANVAS_LABEL);
        screen.click(canvas.center(), PointerButton::Primary);
        assert_eq!(screen.menu_row(), 0);
    }

    #[test]
    fn an_idle_page_leaves_no_work_in_either_preset() {
        for preset in Preset::ALL {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let theme = Theme::new(preset, appearance);
                let screen = Screen::new(theme);
                assert!(
                    screen.ui.is_idle(),
                    "{preset:?}/{appearance:?}: an idle page still requests frames"
                );
                assert_eq!(screen.ui.scene().clear_color(), theme.color.background);
            }
        }
    }
}
