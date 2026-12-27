//! Demo page: **text_area** (`KOMPONEN.md` Tier 2, "multiline + soft wrap; the
//! foundation for an editor").
//!
//! What this page shows off is the component's Definition of Done in a form you
//! can **try by hand** — not one claimed in a comment:
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | Correct in both presets | `--preset cupertino` vs `--preset tailwind` |
//! | Dark mode | `--appearance dark` / `light`, or follow the OS |
//! | Soft wrap | Type one very long line: it folds against the width, it never scrolls sideways. Resize the window and it re-folds |
//! | Goal column | Put the caret far along a long line and hold ↓ through the short one: the caret comes back to the column your eye is on |
//! | Home/End per line | On a folded line they go to the ends of the **visual** line; ⌘Home/⌘End cross the whole note |
//! | Enter vs ⌘Enter | Enter opens a new line; ⌘Enter is what "sends" it |
//! | Auto-grow | The note box grows as you type, up to eight rows, and then starts scrolling |
//! | Vertical scrolling | Fill the code box: momentum, rubber banding, and the auto-hiding scrollbar all come from `scroll_view` |
//! | Configurable Tab | The note box hands Tab to focus navigation (the default); the code box indents with it — and ⇧Tab still leaves |
//! | Line numbers | The code box numbers its lines; a folded line does **not** get a number of its own |
//! | Selection across lines | Drag from the first line to the last: one highlight per line, and it may leave the box |
//! | AccessKit | VoiceOver announces "text area", reads the content, and follows the caret |
//! | Reduced motion | Turn on "Reduce motion" in the OS: the focus ring still arrives, without bouncing |
//!
//! What is **absent** from this file is the whole point: no hand-assembled
//! `Scene`, no layout arithmetic, not a single color number, and not one line
//! of caret handling.

use silka_core::access::AccessRole;
use silka_core::app::{component, BuildCtx, ScaleFactor};
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::{BoxConstraints, CrossAlign, MainAlign};
use silka_core::view::{column, constrained, View};
use silka_paint::Insets;
use silka_text::FontWeight;
use silka_theme::Theme;
use silka_widgets::{active_fonts, text, text_area, TabBehavior};

/// The page title.
pub const TITLE: &str = "Text Area";
/// The note field's a11y name.
pub const NOTES: &str = "Meeting notes";
/// The code field's a11y name.
pub const CODE: &str = "Code snippet";
/// The read-only field's a11y name.
pub const TERMS: &str = "Licence terms";
/// The read-only field's fixed content.
pub const TERMS_CONTENT: &str = "This software is provided as is, without warranty \
of any kind. The authors are not liable for any damage arising from its \
use.\n\nThe licence is valid for as long as the subscription is active.";
/// The code field's starting content.
pub const CODE_CONTENT: &str = "fn greet(name: &str) -> String {\n\tformat!(\"Hello, {name}\")\n}";

/// The field width in spacing-scale steps (4pt) — 110 steps = 440pt.
const WIDTH: f32 = 110.0;

/// The view tree for the whole page — this is what gets handed to
/// `run_app_with`.
pub fn page(cx: &BuildCtx) -> View {
    let t: Theme = cx.expect_env::<Signal<Theme>>().get();
    // Text is rasterized at the real screen resolution (§3.3).
    let dpi: ScaleFactor = cx.expect_env::<Signal<ScaleFactor>>().get();
    active_fonts().set_scale_factor(dpi.get());

    let notes = use_signal(String::new);
    let sent = use_signal(|| 0u32);

    column([
        crate::header::opener(
            cx,
            &t,
            TITLE,
            "Type a long sentence: the text wraps to the width rather than \
                 scrolling sideways. Hold the down arrow past a short line — \
                 the caret returns to the same column (the goal column). Enter \
                 opens a new line, ⌘Enter sends.",
        ),
        form(&t, notes, sent),
        echo(notes, sent),
    ])
    .spacing(t.space(4.0))
    .main(MainAlign::Start)
    .cross(CrossAlign::Start)
    .padding(Insets::all(t.space(5.0)))
    .into()
}

/// One labelled field: the label above, the area below — the shape a
/// multi-line field wants, unlike the label-left row a one-line field uses.
fn column_view(t: &Theme, label: &str, area: View) -> View {
    column([
        View::from(
            text(label)
                .size(t.typography.footnote.size)
                .weight(FontWeight::MEDIUM)
                .color(t.color.secondary_label)
                .single_line()
                // The field's name is announced **once**, from the field
                // itself: the label the eye sees is its visual counterpart, not
                // a second node that gets announced too (§3.8).
                .role(AccessRole::Container),
        ),
        View::from(constrained(
            BoxConstraints::new(t.space(WIDTH), t.space(WIDTH), 0.0, f32::INFINITY),
            area,
        )),
    ])
    .spacing(t.space(1.5))
    .cross(CrossAlign::Start)
    .into()
}

/// Three areas: one that grows, one that indents and numbers its lines, and one
/// that can only be read.
///
/// They live in their own component so that writing `notes` rebuilds this
/// form and nothing else — which is exactly why the node the user is typing
/// into is never rebuilt out from under them (§2.5).
fn form(t: &Theme, notes: Signal<String>, sent: Signal<u32>) -> View {
    let theme = *t;
    component("form-area", move |cx| {
        let t: Theme = cx.env::<Signal<Theme>>().map(|s| s.get()).unwrap_or(theme);
        column([
            column_view(
                &t,
                NOTES,
                text_area(notes.get())
                    .key("notes")
                    .placeholder("Write the meeting notes…")
                    .label(NOTES)
                    // Grows with what is written, then scrolls — the shape of
                    // every comment box worth using.
                    .auto_grow(3, 8)
                    .on_change(move |s| notes.set(s.to_string()))
                    .on_submit(move |_| sent.update(|n| *n += 1))
                    .into(),
            ),
            column_view(
                &t,
                CODE,
                text_area(CODE_CONTENT)
                    .key("code")
                    .label(CODE)
                    .rows(6)
                    .line_numbers(true)
                    // Opt-in, because Tab in a text box is a keyboard trap
                    // unless the user asked for it — ⇧Tab still leaves.
                    .tab(TabBehavior::InsertTab)
                    .into(),
            ),
            column_view(
                &t,
                TERMS,
                text_area(TERMS_CONTENT)
                    .key("terms")
                    .label(TERMS)
                    .rows(4)
                    .read_only(true)
                    .into(),
            ),
        ])
        .spacing(t.space(4.0))
        .cross(CrossAlign::Start)
        .into()
    })
}

/// The echo row as **its own component**.
///
/// The only place the note's contents are read for display, which makes it
/// living proof that an IME preedit has not yet reached the application: while
/// a composition is in progress, this row does not move.
fn echo(notes: Signal<String>, sent: Signal<u32>) -> View {
    component("echo-area", move |cx| {
        let t: Theme = cx.expect_env::<Signal<Theme>>().get();
        let content = notes.get();
        let row = content.lines().count().max(1);
        let letter = content.chars().count();
        let send = sent.get();
        let body_text = if content.is_empty() {
            "The notes are still empty.".to_string()
        } else {
            format!("{row} lines · {letter} characters")
        };
        let body_text = if send > 0 {
            format!("{body_text} (⌘Enter pressed {send}×)")
        } else {
            body_text
        };
        text(body_text)
            .size(t.typography.footnote.size)
            .color(t.color.secondary_label)
            .single_line()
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
    use std::time::{Duration, Instant};

    const VIEWPORT: Size = Size::new(900.0, 700.0);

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
            .find(|l| l.contains("characters") || l.contains("empty"))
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

    fn type_text(ui: &mut AppRuntime, body_text: &str) {
        for (i, c) in body_text.chars().enumerate() {
            let time = Duration::from_millis(100 + i as u64 * 20);
            let e = match c {
                ' ' => KeyEvent::pressed(KeyCode::Named(NamedKey::Space), time),
                '\n' => KeyEvent::pressed(KeyCode::Named(NamedKey::Enter), time),
                c => KeyEvent::pressed(KeyCode::Character(c), time),
            };
            ui.dispatch(&Event::Key(e));
        }
    }

    #[test]
    fn the_page_shows_three_multiline_areas_that_can_be_announced() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();

        for label in [NOTES, CODE, TERMS] {
            let tree = ui.access_tree();
            let e = tree
                .find_label(label)
                .unwrap_or_else(|| panic!("{label} is missing:\n{}", tree.dump()));
            assert_eq!(
                e.node.role,
                AccessRole::MultilineTextInput,
                "{label} must have the multiline role, not that of a single-line field"
            );
            assert!(
                e.node.text_selection.is_some(),
                "{label} must report the caret"
            );
        }
        assert_eq!(value(&ui, TERMS), TERMS_CONTENT);
        assert!(ui.is_idle(), "an idle page leaves no work behind");
    }

    #[test]
    fn enter_opens_a_new_line_and_command_enter_submits() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        ui.frame();
        assert!(echo_is_readable(&ui).contains("empty"));

        let point = bounds(&ui, NOTES).center();
        click(&mut ui, point);
        type_text(&mut ui, "one\ntwo");
        ui.frame();

        assert_eq!(value(&ui, NOTES), "one\ntwo");
        assert!(
            echo_is_readable(&ui).starts_with("2 lines"),
            "echo: {}",
            echo_is_readable(&ui)
        );

        ui.dispatch(&Event::Key(
            KeyEvent::pressed(KeyCode::Named(NamedKey::Enter), Duration::from_millis(500))
                .modifiers(Modifiers::COMMAND),
        ));
        ui.frame();
        assert!(echo_is_readable(&ui).contains("pressed 1×"));
        assert_eq!(value(&ui, NOTES), "one\ntwo", "submit is not a new line");
    }

    #[test]
    fn the_notes_area_grows_as_lines_are_added() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        let mut clock = Instant::now();
        frame(&mut ui, clock);
        let small = bounds(&ui, NOTES).size.height;

        let point = bounds(&ui, NOTES).center();
        click(&mut ui, point);
        type_text(&mut ui, "one\ntwo\nthree\nfour\nfive");
        for _ in 0..8 {
            clock += Duration::from_millis(16);
            frame(&mut ui, clock);
        }
        let large = bounds(&ui, NOTES).size.height;
        assert!(large > small, "auto_grow did not grow: {small} -> {large}");
    }

    #[test]
    fn tab_in_the_code_area_inserts_indentation_instead_of_moving_focus() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();
        let point = bounds(&ui, CODE).center();
        click(&mut ui, point);

        ui.dispatch(&Event::Key(KeyEvent::pressed(
            KeyCode::Named(NamedKey::Tab),
            Duration::from_millis(300),
        )));
        ui.frame();
        assert!(
            value(&ui, CODE).contains("\t"),
            "the code area chooses indentation through TabBehavior::InsertTab"
        );
    }

    #[test]
    fn tab_in_the_notes_area_leaves_the_field() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();
        let point = bounds(&ui, NOTES).center();
        click(&mut ui, point);
        ui.dispatch(&Event::Key(KeyEvent::pressed(
            KeyCode::Named(NamedKey::Tab),
            Duration::from_millis(300),
        )));
        type_text(&mut ui, "x");
        ui.frame();
        assert_eq!(
            value(&ui, NOTES),
            "",
            "Tab must leave the field, not be swallowed by it"
        );
    }

    #[test]
    fn the_read_only_area_cannot_be_changed() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        ui.frame();
        let point = bounds(&ui, TERMS).center();
        click(&mut ui, point);
        type_text(&mut ui, "x\ny");
        ui.frame();
        assert_eq!(value(&ui, TERMS), TERMS_CONTENT);

        let tree = ui.access_tree();
        assert!(!tree
            .find_label(TERMS)
            .expect("is still announced")
            .node
            .actions
            .contains(AccessActions::SET_VALUE));
    }

    #[test]
    fn the_ime_preedit_does_not_reach_the_app_until_commit() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();
        let point = bounds(&ui, NOTES).center();
        click(&mut ui, point);

        ui.dispatch(&Event::Ime(ImeEvent::Enabled));
        ui.dispatch(&Event::Ime(ImeEvent::Preedit {
            text: "にほn".into(),
            cursor: None,
        }));
        ui.frame();
        assert_eq!(value(&ui, NOTES), "", "the composition is not content yet");
        assert!(echo_is_readable(&ui).contains("empty"));

        ui.dispatch(&Event::Ime(ImeEvent::Commit("日本".into())));
        ui.frame();
        assert_eq!(value(&ui, NOTES), "日本");
    }

    #[test]
    fn focus_starts_a_transition_and_then_the_page_goes_idle_again() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        let mut clock = Instant::now();
        frame(&mut ui, clock);

        let point = bounds(&ui, NOTES).center();
        click(&mut ui, point);
        assert!(!ui.is_idle(), "focus must schedule a frame");

        // The spring stops on its own; otherwise the GPU never sleeps (§3.5).
        for _ in 0..800 {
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
