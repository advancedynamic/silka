//! Demo page: **select / dropdown** (`KOMPONEN.md` Tier 2).
//!
//! What the eye checks on this page, one Definition of Done item at a time:
//!
//! - **Correct in both presets**: the box and panel corners are squircles in
//!   Cupertino, arcs in Tailwind (`--preset tailwind`); every color is a token,
//!   so a change in OS dark mode mid-session follows immediately.
//! - **Spring transitions**: hover the box — its background *moves toward* the
//!   hover color, it does not jump. Open it and immediately close it: the
//!   disclosure triangle reverses carrying its velocity, and the panel emerges
//!   from its anchor (a transition owned by the same overlay system dialogs
//!   use).
//! - **Full keyboard support + focus ring**: Tab reaches the box (the focus
//!   ring grows on a spring), Space/Enter/arrows open it, arrows walk the list,
//!   Home/End jump, Enter selects, Esc closes without changing anything. Typing
//!   letters jumps to the matching option — native-menu-style typeahead, and
//!   our answer to "search/filter" until `text_field` becomes a search box
//!   inside the popup.
//! - **Hit target ≥ 44pt**: the box **and** every popup row.
//! - **A long list**: the country picker holds 20 rows in a 6-row window — its
//!   scrolling follows the keyboard highlight as little as possible, rather
//!   than jumping to the middle.
//! - **The disabled state**: the third box dims toward the page background,
//!   cannot be opened, and is skipped by Tab — but a screen reader still
//!   announces it as dimmed.
//!
//! ```text
//! cargo run -p silka-gallery -- --page choice
//! cargo run -p silka-gallery -- --page choice --preset tailwind --appearance light
//! ```
//!
//! A limitation named honestly because it shows up immediately: **focus does
//! not move automatically** to a freshly opened panel (a gap already recorded
//! in `silka_widgets::overlay`). On a select that barely registers — the
//! trigger is meant to own the keyboard while the popup is open, exactly like a
//! macOS pop-up button — but it does mean a screen reader has not yet "entered"
//! the menu itself.

use silka_core::access::AccessRole;
use silka_core::app::{BuildCtx, ScaleFactor};
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::{BoxConstraints, CrossAlign, MainAlign};
use silka_core::view::{column, constrained, row, View};
use silka_paint::Insets;
use silka_text::FontWeight;
use silka_theme::Theme;
use silka_widgets::{
    active_fonts, combo_box, overlay_layer, select, text, MenuState, Select, SelectState,
};

/// The page title.
pub const TITLE: &str = "Select";

/// The currency control's name — also used by the tests to find it in the
/// a11y tree.
pub const CURRENCY_LABEL: &str = "Currency";
/// The country control's name.
pub const COUNTRY_LABEL: &str = "Country";
/// The name of the deliberately disabled control.
pub const DISABLED_LABEL: &str = "Period (locked)";

/// The autocomplete field's name.
pub const LABEL_AUTOCOMPLETE: &str = "Find a country";

/// The most suggestions shown at once: past this, typing one more letter is
/// quicker than reading on.
pub const MAX_SUGGESTIONS: usize = 8;

/// The currency options.
pub const CURRENCY: [&str; 5] = ["Rupiah", "US dollar", "Euro", "Yen", "Singapore dollar"];

/// The period options for the disabled control.
pub const PERIOD: [&str; 3] = ["Daily", "Monthly", "Yearly"];

/// How many country rows are visible before the popup becomes scrollable.
pub const VISIBLE_COUNTRIES: usize = 6;

/// The country list — deliberately longer than its window.
pub fn country() -> Vec<String> {
    [
        "Indonesia",
        "Malaysia",
        "Singapore",
        "Thailand",
        "Vietnam",
        "Philippines",
        "Japan",
        "South Korea",
        "China",
        "India",
        "Australia",
        "New Zealand",
        "United States",
        "Canada",
        "Mexico",
        "Brazil",
        "Germany",
        "France",
        "Netherlands",
        "United Kingdom",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// The countries that match what was typed: names that start with it first, then
/// names that merely contain it.
pub fn suggestions(query: &str) -> Vec<String> {
    let query = query.trim().to_lowercase();
    let (mut starts, contains): (Vec<_>, Vec<_>) = country()
        .into_iter()
        .filter(|name| name.to_lowercase().contains(&query))
        .partition(|name| name.to_lowercase().starts_with(&query));
    starts.extend(contains);
    starts.truncate(MAX_SUGGESTIONS);
    starts
}

/// The view tree for the whole page — this is what gets handed to
/// `run_app_with`.
pub fn page(cx: &BuildCtx) -> View {
    let t: Theme = cx.expect_env::<Signal<Theme>>().get();
    // Text is rasterized at the real screen resolution; the logical sizes
    // below do not change with it (§3.3).
    let dpi: ScaleFactor = cx.expect_env::<Signal<ScaleFactor>>().get();
    active_fonts().set_scale_factor(dpi.get());

    // One signal per select: all of the rules (the clamped highlight, the
    // scroll that follows it, the popup closing after a choice) live in
    // `SelectState::apply`, so this page writes no rules at all.
    let currency = use_signal(|| SelectState::with_selected(0));
    let country_state = use_signal(SelectState::new);
    let period = use_signal(|| SelectState::with_selected(1));

    let currency_s = select(CURRENCY)
        .label(CURRENCY_LABEL)
        .key("currency")
        .bind(currency);
    let country_s = select(country())
        .label(COUNTRY_LABEL)
        .placeholder("Pick a country…")
        .max_visible(VISIBLE_COUNTRIES)
        .key("country")
        .bind(country_state);
    let period_s = select(PERIOD)
        .label(DISABLED_LABEL)
        .disabled(true)
        .key("period")
        .bind(period);

    // Autocomplete: the page decides what matches, the component does the rest.
    let query = use_signal(String::new);
    let found = use_signal(|| None::<String>);
    let search_state = use_signal(MenuState::default);
    let search = combo_box(query.get())
        .key("autocomplete")
        .label(LABEL_AUTOCOMPLETE)
        .placeholder("Type a few letters…")
        .suggestions(suggestions(&query.get()))
        .bind(search_state)
        .on_change(move |s| query.set(s.to_string()))
        .on_select(move |_, name| {
            query.set(name.to_string());
            found.set(Some(name.to_string()));
        });
    let search_width = t.space(56.0);
    let search_field = constrained(
        BoxConstraints::new(search_width, search_width, 0.0, f32::INFINITY),
        search.field(),
    );

    // Content first, popups after: the order written here **is** the stacking
    // order (`silka_widgets::overlay`), and not one panel computes its own
    // position.
    let mut page = overlay_layer(body(
        cx,
        &t,
        [
            (CURRENCY_LABEL, &currency_s),
            (COUNTRY_LABEL, &country_s),
            (DISABLED_LABEL, &period_s),
        ],
        summary(&currency_s, &country_s),
        column([
            crate::header::part(&t, "Autocomplete"),
            form_row(&t, LABEL_AUTOCOMPLETE, search_field.into()),
            crate::header::notes(
                &t,
                match found.get() {
                    Some(name) => format!("Found: {name}"),
                    None => "Type to filter, arrows to walk the list, Return to pick.".into(),
                },
            ),
        ])
        .spacing(t.space(4.0))
        .cross(CrossAlign::Start)
        .into(),
    ))
    .overlay(currency_s.popup())
    .overlay(country_s.popup())
    .overlay(period_s.popup());
    for panel in search.overlays() {
        page = page.overlay(panel);
    }
    page.into()
}

/// The summary text of the current selection — proof that what was clicked
/// really changes the value, not just closes the panel.
pub fn summary(currency: &Select, country: &Select) -> String {
    format!(
        "Selected: {} · {}",
        currency.selected_label().unwrap_or("—"),
        country.selected_label().unwrap_or("—"),
    )
}

/// The content behind the overlay layer: title, three form rows, and the
/// summary.
fn body(
    cx: &BuildCtx,
    t: &Theme,
    controls: [(&str, &Select); 3],
    summary: String,
    autocomplete: View,
) -> View {
    let opener = crate::header::opener(
        cx,
        t,
        TITLE,
        "Click the box, or Tab to it and press Space. Arrows walk the \
         options, typing a letter jumps to the matching one, Esc closes.",
    );

    let row: Vec<View> = controls
        .iter()
        .map(|(name, s)| form_row(t, name, s.trigger()))
        .collect();

    column([
        opener,
        View::from(column(row).spacing(t.space(4.0))),
        View::from(
            text(summary)
                .size(t.typography.body_size)
                .weight(FontWeight::MEDIUM)
                .color(t.color.accent)
                .single_line(),
        ),
        autocomplete,
    ])
    .spacing(t.space(4.0))
    .main(MainAlign::Start)
    .cross(CrossAlign::Start)
    .padding(Insets::all(t.space(5.0)))
    .into()
}

/// One form row: name on the left, control on the right — the macOS Settings
/// arrangement.
///
/// The name column's width is pinned via `constrained` so all three controls
/// **line up**; that is the macOS Settings layout, and the layout engine is
/// what computes it, not arithmetic on this page (§3.4).
fn form_row(t: &Theme, name: &str, control: View) -> View {
    let name_width = t.space(38.0);
    row([
        View::from(constrained(
            BoxConstraints::new(name_width, name_width, 0.0, f32::INFINITY),
            text(name)
                .size(t.typography.body_size)
                .color(t.color.secondary_label)
                .single_line()
                // The name is already announced from the select's own node.
                .role(AccessRole::Container),
        )),
        control,
    ])
    .spacing(t.space(4.0))
    .cross(CrossAlign::Center)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::access::{AccessActions, AccessRole, AccessTree};
    use silka_core::app::AppRuntime;
    use silka_core::input::{
        Event, KeyCode, KeyEvent, NamedKey, PointerButton, PointerEvent, PointerPhase,
    };
    use silka_paint::{Point, Rect, Size};
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset};
    use std::time::{Duration, Instant};

    const VIEWPORT: Size = Size::new(900.0, 640.0);
    /// The gap between test frames — 120 Hz, the same number a ProMotion
    /// display link reports. A **fake clock**, not `Instant::now()`: tests must
    /// not depend on how fast the CI machine runs their loop (§9.5).
    const ONE_FRAME: Duration = Duration::from_millis(8);

    /// A headless app + fake clock, assembled exactly the way `run_app_with`
    /// does it.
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

        /// Pump frames until nothing is moving any more.
        ///
        /// The iteration cap is deliberate: an animation that never settles
        /// must become a test failure, not a test that hangs forever.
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

        /// The value a screen reader announces for a control.
        fn value(&self, label: &str) -> Option<String> {
            self.tree()
                .find_label(label)
                .and_then(|e| e.node.value.clone())
        }

        /// How many menu rows assistive technology can currently see.
        fn menu_row(&self) -> usize {
            self.tree()
                .entries()
                .iter()
                .filter(|e| e.node.role == AccessRole::MenuItem)
                .count()
        }

        /// The text in a field, which shares its name with the group around it.
        fn typed(&self, label: &str) -> Option<String> {
            let tree = self.tree();
            let field = tree.entries().iter().find(|e| {
                e.node.role == AccessRole::TextInput && e.node.label.as_deref() == Some(label)
            });
            field.and_then(|e| e.node.value.clone())
        }

        fn click(&mut self, point: Point) {
            for e in [
                PointerEvent::new(PointerPhase::Move, point, Duration::ZERO),
                PointerEvent::new(PointerPhase::Down, point, Duration::from_millis(8))
                    .button(PointerButton::Primary),
                PointerEvent::new(PointerPhase::Up, point, Duration::from_millis(60))
                    .button(PointerButton::Primary),
            ] {
                self.ui.dispatch(&Event::Pointer(e));
            }
            self.let_settle();
        }

        fn click_label(&mut self, label: &str) {
            let point = self.bounds(label).center();
            self.click(point);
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
    fn the_page_shows_three_controls_with_the_hig_hit_target() {
        let screen = Screen::new(Theme::cupertino(Appearance::Dark));

        let tree = screen.tree();
        for label in [CURRENCY_LABEL, COUNTRY_LABEL, DISABLED_LABEL] {
            let e = tree
                .find_label(label)
                .unwrap_or_else(|| panic!("{label} is missing:\n{}", tree.dump()));
            assert_eq!(e.node.role, AccessRole::Button);
            assert!(
                e.bounds.size.height >= silka_widgets::MIN_HIT_TARGET,
                "the {label} hit target is only {:?}",
                e.bounds.size
            );
        }
        // A closed popup does not exist at all for assistive technology.
        assert_eq!(screen.menu_row(), 0);
        assert_eq!(screen.value(CURRENCY_LABEL).as_deref(), Some("Rupiah"));
        assert_eq!(
            screen.value(COUNTRY_LABEL),
            None,
            "no country is selected yet"
        );
    }

    #[test]
    fn a_click_opens_the_popup_and_choosing_changes_the_value_on_screen() {
        let mut screen = Screen::new(Theme::cupertino(Appearance::Light));

        screen.click_label(CURRENCY_LABEL);
        assert_eq!(screen.menu_row(), CURRENCY.len());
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

        screen.click_label("Euro");
        assert_eq!(screen.value(CURRENCY_LABEL).as_deref(), Some("Euro"));
        assert_eq!(screen.menu_row(), 0, "choosing closes the popup");
        // The on-screen summary changes too — not just internal state.
        assert!(screen.tree().entries().iter().any(|e| e
            .node
            .label
            .as_deref()
            .is_some_and(|l| l.contains("Euro"))));
    }

    #[test]
    fn the_keyboard_walks_a_long_list_and_chooses() {
        let mut screen = Screen::new(Theme::tailwind(Appearance::Dark));

        // Tab twice to reach the country control, then Space opens it.
        screen.press(KeyCode::Named(NamedKey::Tab));
        screen.press(KeyCode::Named(NamedKey::Tab));
        screen.press(KeyCode::Named(NamedKey::Space));
        assert_eq!(
            screen.menu_row(),
            country().len(),
            "every row is in the a11y tree"
        );

        // Move down past the visible window, then choose.
        for _ in 0..8 {
            screen.press(KeyCode::Named(NamedKey::ArrowDown));
        }
        screen.press(KeyCode::Named(NamedKey::Enter));
        assert_eq!(screen.value(COUNTRY_LABEL).as_deref(), Some("China"));
        assert_eq!(screen.menu_row(), 0);
    }

    #[test]
    fn typing_filters_and_return_picks_while_the_field_keeps_focus() {
        let mut page = Screen::new(Theme::cupertino(Appearance::Light));
        page.click_label(LABEL_AUTOCOMPLETE);
        for c in "in".chars() {
            page.press(KeyCode::Character(c));
        }
        // Two start with "in"; the others only contain it.
        assert_eq!(suggestions("in")[..2], ["Indonesia", "India"]);
        assert_eq!(page.menu_row(), suggestions("in").len());
        let field = page.bounds(LABEL_AUTOCOMPLETE);
        let first = page.bounds("Indonesia");
        assert!(
            (first.min_x() - field.min_x()).abs() < 24.0
                && first.min_y() >= field.max_y() - 1.0
                && first.min_y() < field.max_y() + 30.0,
            "field {field:?}, first suggestion {first:?}"
        );

        page.press(KeyCode::Character('d'));
        page.press(KeyCode::Named(NamedKey::ArrowDown));
        page.press(KeyCode::Named(NamedKey::ArrowDown));
        page.press(KeyCode::Named(NamedKey::Enter));
        assert_eq!(page.typed(LABEL_AUTOCOMPLETE).as_deref(), Some("India"));
        assert_eq!(page.menu_row(), 0);

        // Still typing in the same field, and Escape only closes the list.
        page.press(KeyCode::Named(NamedKey::Backspace));
        assert_eq!(page.typed(LABEL_AUTOCOMPLETE).as_deref(), Some("Indi"));
        assert!(page.menu_row() > 0);
        page.press(KeyCode::Named(NamedKey::Escape));
        assert_eq!(page.menu_row(), 0);
        assert_eq!(page.typed(LABEL_AUTOCOMPLETE).as_deref(), Some("Indi"));
    }

    #[test]
    fn escape_closes_without_changing_the_choice() {
        let mut screen = Screen::new(Theme::cupertino(Appearance::Dark));
        let before = screen.value(CURRENCY_LABEL);

        screen.click_label(CURRENCY_LABEL);
        screen.press(KeyCode::Named(NamedKey::ArrowDown));
        screen.press(KeyCode::Named(NamedKey::Escape));
        assert_eq!(screen.menu_row(), 0);
        assert_eq!(screen.value(CURRENCY_LABEL), before);
    }

    #[test]
    fn a_disabled_control_is_still_announced_but_cannot_be_opened() {
        let mut screen = Screen::new(Theme::cupertino(Appearance::Light));

        {
            let tree = screen.tree();
            let e = tree.find_label(DISABLED_LABEL).expect("is still announced");
            assert!(e.node.disabled);
            assert!(!e.node.actions.contains(AccessActions::CLICK));
            assert!(!e.node.is_focusable(), "not part of the Tab order");
        }

        screen.click_label(DISABLED_LABEL);
        assert_eq!(screen.menu_row(), 0, "a disabled control opens nothing");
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
