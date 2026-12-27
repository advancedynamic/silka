//! Demo page: **text_field** (`KOMPONEN.md` Tier 2, "the hardest component in
//! the whole catalog").
//!
//! What this page shows off is the component's Definition of Done in a form you
//! can **try by hand** — not one claimed in a comment:
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | Correct in both presets | `--preset cupertino` vs `--preset tailwind` |
//! | Dark mode | `--appearance dark` / `light`, or follow the OS |
//! | Per-grapheme caret | Type "café" then press ← : the caret steps over é once, not twice |
//! | Per-word selection | Double-click a word; triple-click selects the entire content |
//! | Drag-select | Press and drag: the highlight follows, and the drag may leave the field |
//! | Full keyboard support | ←/→, ⌥←/⌥→ by word, ⌘←/⌘→ to the ends, Shift extends, ⌘A, ⌘Z/⇧⌘Z |
//! | Focus ring on a spring | Tab in and out quickly: the ring **grows**, it does not snap on |
//! | Inline IME preedit | Turn on a CJK input, start typing: the composition text appears underlined inside the field, and the "Hello" line below has **not** changed yet |
//! | Hit target ≥ 44pt | The field is 44pt tall even though its line is far shorter |
//! | AccessKit nodes | VoiceOver announces the field's name **and** its content |
//! | Reduced motion | Turn on "Reduce motion" in the OS: the focus ring still moves, without bouncing |
//!
//! What is **absent** from this file is the whole point: no hand-assembled
//! `Scene`, no layout arithmetic, not a single color number, and not a single
//! wgpu/cosmic-text type name.

use silka_core::access::AccessRole;
use silka_core::app::{component, BuildCtx, ScaleFactor};
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::{BoxConstraints, CrossAlign, MainAlign};
use silka_core::view::{column, constrained, row, View};
use silka_paint::Insets;
use silka_theme::{ColorToken, SpaceToken, Theme};
use silka_widgets::{
    active_fonts, icon, icon_button, number_field, parse_number, text, text_field, IconName,
};

/// The page title.
pub const TITLE: &str = "Text Field";
/// The main field's a11y name.
pub const NAME_COLUMN: &str = "Name";
/// The second field's a11y name.
pub const EMAIL_COLUMN: &str = "Email";
/// The read-only field's a11y name.
pub const KEY_COLUMN: &str = "Licence key";
/// The disabled field's a11y name.
pub const DISABLED_COLUMN: &str = "Customer number";
/// The read-only field's fixed content.
pub const KEY: &str = "SILKA-2026-XYZ7";

/// The whole-number field's name.
pub const FIELD_QUANTITY: &str = "Quantity";
/// The currency field's name.
pub const FIELD_PRICE: &str = "Price";
/// The search field's name.
pub const FIELD_SEARCH: &str = "Search";
/// The button inside the search field.
pub const CLEAR_SEARCH: &str = "Clear search";

/// The field width in spacing-scale steps (4pt) — 80 steps = 320pt.
const WIDTH: f32 = 80.0;

/// The view tree for the whole page — this is what gets handed to
/// `run_app_with`.
pub fn page(cx: &BuildCtx) -> View {
    let t: Theme = cx.expect_env::<Signal<Theme>>().get();
    // Text is rasterized at the real screen resolution (§3.3).
    let dpi: ScaleFactor = cx.expect_env::<Signal<ScaleFactor>>().get();
    active_fonts().set_scale_factor(dpi.get());

    let name = use_signal(String::new);
    let email = use_signal(String::new);
    let sent = use_signal(|| 0u32);

    column([
        crate::header::opener(
            cx,
            &t,
            TITLE,
            "The caret and the selection move by grapheme cluster, a double \
                 click selects a word, and IME composition is rendered inline \
                 and underlined — the text only reaches the application once \
                 the IME commits.",
        ),
        form(&t, name, email, sent),
        echo(name, email, sent),
        crate::header::part(&t, "Numbers"),
        numbers(&t),
        crate::header::part(&t, "Prefix and suffix"),
        sections(&t),
    ])
    .spacing(t.space(4.0))
    .main(MainAlign::Start)
    .cross(CrossAlign::Start)
    .padding(Insets::all(t.space(5.0)))
    .into()
}

/// One form row: label on the left, field on the right — the macOS Settings
/// layout (`KOMPONEN.md` Tier 2 `label` + `form`).
fn field_row(t: &Theme, label: &str, column: View) -> View {
    // Measured in type size: the label has to fit whatever the density is.
    let label_width = t.typography.body_size * 9.0;
    row([
        View::from(constrained(
            BoxConstraints::new(label_width, label_width, 0.0, f32::INFINITY),
            text(label)
                .size(t.typography.body_size)
                .color(t.color.secondary_label)
                .single_line()
                // The field's name is announced **once**, from the field
                // itself: the label the eye sees is its visual counterpart, not
                // a second node that gets announced too (§3.8).
                .role(AccessRole::Container),
        )),
        View::from(constrained(
            BoxConstraints::new(t.space(WIDTH), t.space(WIDTH), 0.0, f32::INFINITY),
            column,
        )),
    ])
    .spacing(t.space(3.0))
    .cross(CrossAlign::Center)
    .into()
}

/// Four fields: two live ones, one read-only, one disabled.
///
/// The fields live in the root scope and read **no** signal beyond their own
/// value; `on_change` only writes. That is why the field nodes survive
/// unchanged across keystrokes — whatever the user is typing into is never
/// rebuilt mid-interaction (§2.5).
fn form(t: &Theme, name: Signal<String>, email: Signal<String>, sent: Signal<u32>) -> View {
    let theme = *t;
    // The fields are wrapped in their own component so that writing `name`
    // rebuilds only this form, not the whole page.
    component("form", move |cx| {
        let t: Theme = cx.env::<Signal<Theme>>().map(|s| s.get()).unwrap_or(theme);
        column([
            field_row(
                &t,
                NAME_COLUMN,
                text_field(name.get())
                    .key("name")
                    .placeholder("Full name")
                    .label(NAME_COLUMN)
                    .on_change(move |s| name.set(s.to_string()))
                    .on_submit(move |_| sent.update(|n| *n += 1))
                    .into(),
            ),
            field_row(
                &t,
                EMAIL_COLUMN,
                text_field(email.get())
                    .key("email")
                    .placeholder("name@example.com")
                    .label(EMAIL_COLUMN)
                    .on_change(move |s| email.set(s.to_string()))
                    .on_submit(move |_| sent.update(|n| *n += 1))
                    .into(),
            ),
            field_row(
                &t,
                KEY_COLUMN,
                text_field(KEY)
                    .key("key")
                    .label(KEY_COLUMN)
                    .read_only(true)
                    .into(),
            ),
            field_row(
                &t,
                DISABLED_COLUMN,
                text_field("")
                    .key("off")
                    .placeholder("Not available yet")
                    .label(DISABLED_COLUMN)
                    .disabled(true)
                    .into(),
            ),
        ])
        .spacing(t.space(3.0))
        .cross(CrossAlign::Center)
        .into()
    })
}

/// The echo row as **its own component**.
///
/// This is the only place the field contents are read for display, which makes
/// it living proof that IME preedit has **not** yet reached the application:
/// while composition is in progress, this row does not move.
fn echo(name: Signal<String>, email: Signal<String>, sent: Signal<u32>) -> View {
    component("echo", move |cx| {
        let t: Theme = cx.expect_env::<Signal<Theme>>().get();
        let n = name.get();
        let s = email.get();
        let send = sent.get();
        let content = match (n.is_empty(), s.is_empty()) {
            (true, true) => "Hello — the field is still empty.".to_string(),
            (false, true) => format!("Hello, {n}."),
            (true, false) => format!("Hello — email: {s}"),
            (false, false) => format!("Hello, {n} — email: {s}"),
        };
        let content = if send > 0 {
            format!("{content} (Enter pressed {send}×)")
        } else {
            content
        };
        text(content)
            .size(t.typography.body_size)
            .color(t.color.secondary_label)
            .single_line()
            .into()
    })
}

/// Fields for numbers: ↑ and ↓ step, letters are refused, and Return brings the
/// value back into range.
fn numbers(t: &Theme) -> View {
    let theme = *t;
    component("numbers", move |cx| {
        let t: Theme = cx.env::<Signal<Theme>>().map(|s| s.get()).unwrap_or(theme);
        let quantity = use_signal(|| String::from("2"));
        let price = use_signal(|| String::from("125000"));
        let weight = use_signal(|| String::from("1.5"));
        let discount = use_signal(|| String::from("10"));

        let read = |s: Signal<String>| parse_number(&s.get()).unwrap_or(0.0);
        let total = read(quantity) * read(price) * (1.0 - read(discount) / 100.0);
        column([
            field_row(
                &t,
                FIELD_QUANTITY,
                number_field(quantity.get())
                    .key("quantity")
                    .label(FIELD_QUANTITY)
                    .range(1.0, 99.0)
                    .on_change(move |s| quantity.set(s.to_string()))
                    .into(),
            ),
            field_row(
                &t,
                FIELD_PRICE,
                number_field(price.get())
                    .key("price")
                    .label(FIELD_PRICE)
                    .prefix("Rp")
                    .range(0.0, 10_000_000.0)
                    .step(5_000.0)
                    .on_change(move |s| price.set(s.to_string()))
                    .into(),
            ),
            field_row(
                &t,
                "Weight",
                number_field(weight.get())
                    .key("weight")
                    .label("Weight")
                    .suffix("kg")
                    .range(0.0, 50.0)
                    .step(0.1)
                    .decimals(1)
                    .on_change(move |s| weight.set(s.to_string()))
                    .into(),
            ),
            field_row(
                &t,
                "Discount",
                number_field(discount.get())
                    .key("discount")
                    .label("Discount")
                    .suffix("%")
                    .stepper(false)
                    .range(0.0, 100.0)
                    .on_change(move |s| discount.set(s.to_string()))
                    .into(),
            ),
            crate::header::notes(&t, format!("Total: Rp {total:.0}")),
        ])
        .spacing(t.space(3.0))
        .cross(CrossAlign::Start)
        .into()
    })
}

/// What can sit inside a field's frame: words, units, icons, a button.
fn sections(t: &Theme) -> View {
    let theme = *t;
    component("sections", move |cx| {
        let t: Theme = cx.env::<Signal<Theme>>().map(|s| s.get()).unwrap_or(theme);
        let site = use_signal(String::new);
        let user = use_signal(String::new);
        let phone = use_signal(String::new);
        let query = use_signal(|| String::from("silka"));

        let mut search = text_field(query.get())
            .key("search")
            .label(FIELD_SEARCH)
            .placeholder("Search")
            .leading(icon(IconName::Search).color(ColorToken::SecondaryLabel))
            .on_change(move |s| query.set(s.to_string()));
        if !query.get().is_empty() {
            search = search.trailing(
                icon_button(IconName::Close, CLEAR_SEARCH)
                    .size(SpaceToken::S3)
                    .on_press(move || query.set(String::new())),
            );
        }
        column([
            field_row(
                &t,
                "Website",
                text_field(site.get())
                    .key("site")
                    .label("Website")
                    .prefix("https://")
                    .suffix(".com")
                    .section_dividers(true)
                    .on_change(move |s| site.set(s.to_string()))
                    .into(),
            ),
            field_row(
                &t,
                "Username",
                text_field(user.get())
                    .key("user")
                    .label("Username")
                    .prefix("@")
                    .on_change(move |s| user.set(s.to_string()))
                    .into(),
            ),
            field_row(
                &t,
                "Phone",
                text_field(phone.get())
                    .key("phone")
                    .label("Phone")
                    .prefix("+62")
                    .section_dividers(true)
                    .placeholder("812 3456 7890")
                    .accept(|c| c.is_ascii_digit())
                    .on_change(move |s| phone.set(s.to_string()))
                    .into(),
            ),
            field_row(&t, FIELD_SEARCH, search.into()),
        ])
        .spacing(t.space(3.0))
        .cross(CrossAlign::Start)
        .into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::access::{AccessActions, AccessRole};
    use silka_core::app::AppRuntime;
    use silka_core::input::{
        Event, ImeEvent, KeyCode, KeyEvent, Modifiers, NamedKey, PointerButton, PointerEvent,
        PointerPhase,
    };
    use silka_paint::{Point, Rect, Size};
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset};
    use silka_widgets::MIN_HIT_TARGET;
    use std::time::{Duration, Instant};

    const VIEWPORT: Size = Size::new(900.0, 640.0);

    /// A headless app assembled **exactly the way `run_app_with` does it**.
    fn ui(theme: Theme) -> AppRuntime {
        headless_app(theme, page).sized(VIEWPORT.width, VIEWPORT.height)
    }

    /// One complete frame, animation tick included — the same order as the
    /// shell (`silka_platform::run_app_with`).
    fn frame(ui: &mut AppRuntime, time: Instant) {
        ui.animate_at(time, silka_widgets::advance);
        ui.frame();
    }

    /// A node's rectangle **according to the accessibility tree** — that way
    /// the tests click exactly where a screen reader announces (§3.8).
    fn bounds(ui: &AppRuntime, label: &str) -> Rect {
        let tree = ui.access_tree();
        tree.find_label(label)
            .unwrap_or_else(|| panic!("no node labelled {label:?}:\n{}", tree.dump()))
            .bounds
    }

    /// A field's content according to the a11y tree (what is announced = what
    /// is stored).
    fn value(ui: &AppRuntime, label: &str) -> String {
        let tree = ui.access_tree();
        tree.find_label(label)
            .and_then(|e| e.node.value.clone())
            .unwrap_or_else(|| panic!("field {label:?} has no value:\n{}", tree.dump()))
    }

    /// The echo row below the form.
    fn echo_is_readable(ui: &AppRuntime) -> String {
        let tree = ui.access_tree();
        tree.entries()
            .iter()
            .filter_map(|e| e.node.label.clone())
            .find(|l| l.starts_with("Hello"))
            .unwrap_or_else(|| panic!("there is no echo row:\n{}", tree.dump()))
    }

    fn click(ui: &mut AppRuntime, point: Point) {
        for e in [
            PointerEvent::new(PointerPhase::Move, point, Duration::ZERO),
            PointerEvent::new(PointerPhase::Down, point, Duration::from_millis(8))
                .button(PointerButton::Primary),
            PointerEvent::new(PointerPhase::Up, point, Duration::from_millis(60))
                .button(PointerButton::Primary),
        ] {
            ui.dispatch(&Event::Pointer(e));
        }
    }

    fn type_text(ui: &mut AppRuntime, text: &str) {
        for (i, c) in text.chars().enumerate() {
            let time = Duration::from_millis(100 + i as u64 * 20);
            let e = if c == ' ' {
                KeyEvent::pressed(KeyCode::Named(NamedKey::Space), time)
            } else {
                KeyEvent::pressed(KeyCode::Character(c), time)
            };
            ui.dispatch(&Event::Key(e));
        }
    }

    #[test]
    fn number_fields_step_and_come_back_into_range() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        ui.frame();
        let at = bounds(&ui, FIELD_PRICE).center();
        click(&mut ui, at);
        let press = |ui: &mut AppRuntime, key| {
            ui.dispatch(&Event::Key(KeyEvent::pressed(
                KeyCode::Named(key),
                Duration::from_millis(100),
            )));
            ui.frame();
        };
        press(&mut ui, NamedKey::ArrowUp);
        assert_eq!(value(&ui, FIELD_PRICE), "130000");

        let at = bounds(&ui, FIELD_QUANTITY).center();
        click(&mut ui, at);
        press(&mut ui, NamedKey::End);
        type_text(&mut ui, "x55");
        ui.frame();
        assert_eq!(value(&ui, FIELD_QUANTITY), "255");
        press(&mut ui, NamedKey::Enter);
        assert_eq!(value(&ui, FIELD_QUANTITY), "99");
    }

    #[test]
    fn the_button_inside_the_search_field_clears_it_and_leaves() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        ui.frame();
        let field = bounds(&ui, FIELD_SEARCH);
        let button = bounds(&ui, CLEAR_SEARCH);
        assert!(button.min_x() > field.center().x && button.max_x() <= field.max_x());
        click(&mut ui, button.center());
        ui.frame();
        assert_eq!(value(&ui, FIELD_SEARCH), "");
        assert!(ui.access_tree().find_label(CLEAR_SEARCH).is_none());
    }

    #[test]
    fn the_page_shows_four_fields_that_can_be_announced() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();

        for label in [NAME_COLUMN, EMAIL_COLUMN, KEY_COLUMN, DISABLED_COLUMN] {
            let tree = ui.access_tree();
            let e = tree
                .find_label(label)
                .unwrap_or_else(|| panic!("{label} is missing:\n{}", tree.dump()));
            assert_eq!(e.node.role, AccessRole::TextInput);
            assert!(
                e.bounds.size.height >= MIN_HIT_TARGET,
                "the {label} hit target is only {:?}",
                e.bounds.size
            );
        }
        assert_eq!(value(&ui, KEY_COLUMN), KEY);
        assert!(ui.is_idle(), "an idle page leaves no work behind");
    }

    #[test]
    fn typing_in_a_field_changes_its_content_and_the_echo_row() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        ui.frame();
        assert!(echo_is_readable(&ui).contains("still empty"));

        let point = bounds(&ui, NAME_COLUMN).center();
        click(&mut ui, point);
        type_text(&mut ui, "Ayu");
        ui.frame();

        assert_eq!(value(&ui, NAME_COLUMN), "Ayu");
        assert_eq!(echo_is_readable(&ui), "Hello, Ayu.");
        // The other fields stay empty: focus really belongs to one field.
        assert_eq!(value(&ui, EMAIL_COLUMN), "");
    }

    #[test]
    fn continuous_typing_never_throws_the_caret_back() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();
        let point = bounds(&ui, NAME_COLUMN).center();
        click(&mut ui, point);

        // Every letter triggers on_change → signal → form rebuild. If the
        // prop value overwrote the field's content, the result would be
        // scrambled.
        for (i, c) in "Nyoman".chars().enumerate() {
            ui.dispatch(&Event::Key(KeyEvent::pressed(
                KeyCode::Character(c),
                Duration::from_millis(100 + i as u64 * 20),
            )));
            ui.frame();
        }
        assert_eq!(value(&ui, NAME_COLUMN), "Nyoman");
    }

    #[test]
    fn the_keyboard_alone_is_enough_to_fill_in_the_form() {
        let mut ui = ui(Theme::tailwind(Appearance::Light));
        ui.frame();

        // Tab enters the first field, then Tab again into the second — the
        // disabled field is skipped entirely.
        ui.dispatch(&Event::Key(KeyEvent::pressed(
            KeyCode::Named(NamedKey::Tab),
            Duration::ZERO,
        )));
        type_text(&mut ui, "Ayu");
        ui.dispatch(&Event::Key(KeyEvent::pressed(
            KeyCode::Named(NamedKey::Tab),
            Duration::from_millis(200),
        )));
        type_text(&mut ui, "ayu");
        ui.frame();

        assert_eq!(value(&ui, NAME_COLUMN), "Ayu");
        assert_eq!(value(&ui, EMAIL_COLUMN), "ayu");

        // Enter in the focused field calls `on_submit`.
        ui.dispatch(&Event::Key(KeyEvent::pressed(
            KeyCode::Named(NamedKey::Enter),
            Duration::from_millis(400),
        )));
        ui.frame();
        assert!(echo_is_readable(&ui).contains("Enter pressed 1×"));
    }

    #[test]
    fn select_all_then_typing_replaces_the_field_content() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();
        let point = bounds(&ui, NAME_COLUMN).center();
        click(&mut ui, point);
        type_text(&mut ui, "wrong");
        ui.frame();

        ui.dispatch(&Event::Key(
            KeyEvent::pressed(KeyCode::Character('a'), Duration::from_millis(500))
                .modifiers(Modifiers::COMMAND),
        ));
        type_text(&mut ui, "right");
        ui.frame();
        assert_eq!(value(&ui, NAME_COLUMN), "right");
    }

    #[test]
    fn the_ime_preedit_does_not_reach_the_app_until_commit() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();
        let point = bounds(&ui, NAME_COLUMN).center();
        click(&mut ui, point);

        ui.dispatch(&Event::Ime(ImeEvent::Enabled));
        ui.dispatch(&Event::Ime(ImeEvent::Preedit {
            text: "にほn".into(),
            cursor: None,
        }));
        ui.frame();
        assert_eq!(
            value(&ui, NAME_COLUMN),
            "",
            "the composition is not content yet"
        );
        assert!(echo_is_readable(&ui).contains("still empty"));

        ui.dispatch(&Event::Ime(ImeEvent::Commit("日本".into())));
        ui.frame();
        assert_eq!(value(&ui, NAME_COLUMN), "日本");
        assert_eq!(echo_is_readable(&ui), "Hello, 日本.");
    }

    #[test]
    fn disabled_and_read_only_fields_cannot_be_changed() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        ui.frame();

        let point = bounds(&ui, DISABLED_COLUMN).center();
        click(&mut ui, point);
        type_text(&mut ui, "x");
        ui.frame();
        assert_eq!(value(&ui, DISABLED_COLUMN), "");

        let point = bounds(&ui, KEY_COLUMN).center();
        click(&mut ui, point);
        type_text(&mut ui, "x");
        ui.frame();
        assert_eq!(value(&ui, KEY_COLUMN), KEY);

        let tree = ui.access_tree();
        assert!(!tree
            .find_label(DISABLED_COLUMN)
            .expect("is still announced")
            .node
            .actions
            .contains(AccessActions::FOCUS));
    }

    #[test]
    fn focus_starts_a_transition_and_then_the_page_goes_idle_again() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        let mut clock = Instant::now();
        frame(&mut ui, clock);

        let point = bounds(&ui, NAME_COLUMN).center();
        click(&mut ui, point);
        assert!(!ui.is_idle(), "focus must schedule a frame");

        // The spring stops on its own; otherwise the GPU never sleeps (§3.5).
        for _ in 0..600 {
            clock += Duration::from_millis(8);
            frame(&mut ui, clock);
            if ui.is_idle() {
                break;
            }
        }
        assert!(ui.is_idle(), "the focus transition never settles");
    }

    #[test]
    fn the_page_background_is_always_the_background_token_in_both_presets() {
        for preset in [Preset::Cupertino, Preset::Tailwind] {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance);
                let mut ui = ui(t);
                ui.frame();
                assert_eq!(ui.scene().clear_color(), t.color.background);
            }
        }
    }
}
