//! Demo page: **the WYSIWYG editor** (`KOMPONEN.md` Tier 6, the heaviest
//! component in the catalogue).
//!
//! What this page proves, in a form you can try by hand rather than one claimed
//! in a comment:
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | The model is a **document**, not a string | Put the caret in a bullet and press Return: a new bullet. Press Return again in the empty one: it leaves the list |
//! | Styled inline runs | Select half a word and press ⌘B — only that half turns bold, and the run splits exactly there |
//! | The toolbar reflects the caret | Walk the caret in and out of bold text with the arrow keys: the "Bold" button lights up and goes out without a click |
//! | Selection across blocks and styles | Drag from inside the heading down into the second bullet |
//! | Undo works on **operations** | Delete that cross-block selection and press ⌘Z: the heading is a heading again and the bullet is a bullet |
//! | Typing is one undo step | Type a word, press ⌘Z once: the whole word goes |
//! | The block menu is the Tier 2 `select` | Open it with the mouse or Space: an anchored popup with typeahead, flipping at the screen edge |
//! | The link sheet is the Tier 4 `dialog` | ⌘K, or the "Link" button: a modal with Esc to cancel |
//! | Typing inside a link does not extend it | Put the caret in the middle of the link and type: the anchor keeps its own text |
//! | Copy keeps styling **inside** the app | ⌘C, put the caret at the end, then ⌘V (this page keeps the rich flavour in a signal, the way a shell keeps it on the pasteboard) |
//! | IME in the middle of styled text | Compose Japanese inside the bold run: the preedit is underlined in place and never reaches the document until it is committed |
//! | AccessKit | VoiceOver announces "text area", reads the document, and follows the caret |
//!
//! ```text
//! cargo run -p silka-gallery -- --page wysiwyg
//! cargo run -p silka-gallery -- --page wysiwyg --preset tailwind --appearance light
//! ```
//!
//! What is **absent** from this file is the point: no hand-assembled `Scene`,
//! no caret arithmetic, no popup placement, and not one colour literal.

use silka_core::app::{component, BuildCtx, ScaleFactor};
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::{BoxConstraints, CrossAlign, MainAlign};
use silka_core::view::{column, constrained, View};
use silka_paint::Insets;
use silka_theme::Theme;
use silka_widgets::wysiwyg::{
    decode, link_dialog, toolbar, wysiwyg, Block, BlockKind, Document, EditorCommand, EditorHandle,
    EditorSnapshot, InlineStyle, Marks, Span,
};
use silka_widgets::{active_fonts, overlay_layer, text, SelectState};

/// The page title.
pub const TITLE: &str = "WYSIWYG editor";
/// The editor's a11y name.
pub const SCRIPT: &str = "Release draft";
/// The address used by the sample link.
pub const LINK: &str = "https://silka.dev/releases";

/// The editor width in spacing-scale steps (4pt) — 150 steps = 600pt.
const WIDTH: f32 = 150.0;

/// The document the page opens with: every block kind and every mark, so a
/// regression in any of them is visible without typing a character.
pub fn initial_script() -> Document {
    Document::from_blocks(vec![
        Block::plain(BlockKind::Heading1, "Release notes"),
        Block::new(
            BlockKind::Paragraph,
            vec![
                Span::plain("Version "),
                Span::new("1.0", InlineStyle::with_marks(Marks::BOLD)),
                Span::plain(" is finally "),
                Span::new("out", InlineStyle::with_marks(Marks::ITALIC)),
                Span::plain(" — see "),
                Span::new("the full notes", InlineStyle::link(LINK)),
                Span::plain("."),
            ],
        ),
        Block::plain(BlockKind::Heading2, "What's new"),
        Block::new(
            BlockKind::Bullet,
            vec![
                Span::plain("a rich text editor with "),
                Span::new("per-operation undo", InlineStyle::with_marks(Marks::CODE)),
            ],
        ),
        Block::plain(BlockKind::Bullet, "lists, quotes, and code blocks"),
        Block::plain(BlockKind::Numbered, "select text"),
        Block::plain(BlockKind::Numbered, "press ⌘B"),
        Block::plain(BlockKind::Quote, "What is not tested is not finished."),
        Block::plain(BlockKind::Code, "cargo run -p silka-gallery"),
    ])
}

/// The view tree for the whole page.
pub fn page(cx: &BuildCtx) -> View {
    let t: Theme = cx.expect_env::<Signal<Theme>>().get();
    // Text is rasterized at the real screen resolution (§3.3).
    let dpi: ScaleFactor = cx.expect_env::<Signal<ScaleFactor>>().get();
    active_fonts().set_scale_factor(dpi.get());

    let script = use_signal(initial_script);
    let state = use_signal(EditorSnapshot::default);
    let block = use_signal(SelectState::new);
    let open_link = use_signal(|| false);
    let link_url = use_signal(String::new);
    // The in-app pasteboard. A shell would put `Clipping::rich` on the system
    // pasteboard under a private flavour and `Clipping::plain` under the public
    // one; the gallery has no pasteboard yet (INTEGRASI-NATIVE §4), and a
    // signal proves exactly the same round trip.
    let board = use_signal(String::new);
    // The command queue is created **once** and shared by the toolbar, the
    // dialog, and the editor — a fresh one per rebuild would drop whatever a
    // button posted in the frame before it.
    let channels = use_signal(EditorHandle::new).get();

    let bar = toolbar(channels.clone(), &state.get())
        .block_state(block)
        .on_link(move || {
            link_url.set(state.get().link.unwrap_or_default());
            open_link.set(true);
        });
    let dialog = link_dialog(channels.clone(), link_url.get())
        .open(open_link.get())
        .text(state.get().selected_text)
        .on_url(move |s| link_url.set(s.to_string()))
        .on_close(move || open_link.set(false));

    let content = column([
        crate::header::opener(
            cx,
            &t,
            TITLE,
            "Select part of a word and press ⌘B: the style span splits exactly \
                 there. Press ⌘Z after deleting a selection that crosses blocks \
                 — a heading becomes a heading again, a bullet a bullet again. \
                 ⌘K inserts a link; typing inside a link does not widen it.",
        ),
        bar.view(),
        editor(
            &t,
            Wiring {
                script,
                state,
                board,
                open_link,
                link_url,
                channels,
            },
        ),
        echo(state, script),
    ])
    .spacing(t.space(4.0))
    .main(MainAlign::Start)
    .cross(CrossAlign::Start)
    .padding(Insets::all(t.space(5.0)));

    // Both the dropdown's popup and the link modal live in the **one** overlay
    // layer, exactly as `KOMPONEN.md` rule #3 demands: this page computes no
    // position and owns no panel.
    overlay_layer(content)
        .overlay(bar.popup())
        .overlay(dialog)
        .into()
}

/// Everything the editor's component has to be handed.
///
/// A named struct rather than six positional arguments: six `Signal`s in a row
/// is how two of them end up swapped without the compiler noticing.
#[derive(Clone)]
struct Wiring {
    script: Signal<Document>,
    state: Signal<EditorSnapshot>,
    board: Signal<String>,
    open_link: Signal<bool>,
    link_url: Signal<String>,
    channels: EditorHandle,
}

/// The editor itself, in its own component.
///
/// Its own component so that writing `script` rebuilds this subtree and nothing
/// else — which is exactly why the node the user is typing into is never
/// rebuilt out from under them (§2.5).
fn editor(t: &Theme, wiring: Wiring) -> View {
    let theme = *t;
    let Wiring {
        script,
        state,
        board,
        open_link,
        link_url,
        channels,
    } = wiring;
    component("editor-wysiwyg", move |cx| {
        let t: Theme = cx.env::<Signal<Theme>>().map(|s| s.get()).unwrap_or(theme);
        let paste = channels.clone();
        let e = wysiwyg(script.get())
            .key("draft")
            .handle(channels.clone())
            .label(SCRIPT)
            .placeholder("Write the release notes…")
            .rows(14)
            .on_change(move |d| script.set(d.clone()))
            .on_state(move |s| state.set(s.clone()))
            .on_copy(move |c| board.set(c.rich.clone()))
            .on_paste(move || {
                // The rich flavour is preferred and the plain one is the
                // fallback — the same order a shell would ask the pasteboard
                // for its flavours in.
                let content = board.get();
                match decode(&content) {
                    Some(f) => paste.post(EditorCommand::InsertFragment(f)),
                    None if !content.is_empty() => paste.post(EditorCommand::InsertText(content)),
                    None => {}
                }
            })
            .on_link(move || {
                // The editor cannot open a modal — it has no overlay layer of
                // its own — so it asks, and the page opens the one it already
                // mounted, prefilled with the link the caret is already in.
                link_url.set(state.get().link.unwrap_or_default());
                open_link.set(true);
            });
        constrained(
            BoxConstraints::new(t.space(WIDTH), t.space(WIDTH), 0.0, f32::INFINITY),
            View::from(e),
        )
        .into()
    })
}

/// The status row below the editor — the only place the document is read for
/// display, which makes it living proof that an IME preedit has not yet reached
/// the application.
fn echo(state: Signal<EditorSnapshot>, script: Signal<Document>) -> View {
    component("echo-wysiwyg", move |cx| {
        let t: Theme = cx.expect_env::<Signal<Theme>>().get();
        let d = script.get();
        let s = state.get();
        let block = d.block_count();
        let letter = d.access_text().chars().count();
        let kind = s
            .kind
            .map_or("mixed".to_string(), |k| k.label().to_string());
        let style = Marks::ALL
            .iter()
            .filter(|m| s.marks.contains(**m))
            .map(|m| m.name())
            .collect::<Vec<_>>()
            .join(" · ");
        let style = if style.is_empty() {
            "plain".to_string()
        } else {
            style
        };
        let body_text = format!(
            "{block} blocks · {letter} characters · caret in {kind} · style: {style}{}",
            if s.can_undo { " · ⌘Z available" } else { "" }
        );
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

    const VIEWPORT: Size = Size::new(1000.0, 800.0);

    /// A headless app assembled **exactly the way `run_app_with` does it**.
    fn ui(theme: Theme) -> AppRuntime {
        headless_app(theme, page).sized(VIEWPORT.width, VIEWPORT.height)
    }

    fn frame(ui: &mut AppRuntime, time: Instant) {
        ui.animate_at(time, silka_widgets::advance);
        ui.frame();
    }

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
            .unwrap_or_else(|| panic!("{label:?} has no value:\n{}", tree.dump()))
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
        // Deliberately **no** frame here: a test that wants to see the focus
        // transition scheduled has to look before the frame runs.
    }

    fn button(ui: &mut AppRuntime, code: KeyCode, m: Modifiers, ms: u64) {
        ui.dispatch(&Event::Key(
            KeyEvent::pressed(code, Duration::from_millis(ms)).modifiers(m),
        ));
        ui.frame();
    }

    fn type_text(ui: &mut AppRuntime, body_text: &str) {
        for (i, c) in body_text.chars().enumerate() {
            let time = 100 + i as u64 * 20;
            let code = match c {
                ' ' => KeyCode::Named(NamedKey::Space),
                '\n' => KeyCode::Named(NamedKey::Enter),
                c => KeyCode::Character(c),
            };
            button(ui, code, Modifiers::NONE, time);
        }
    }

    /// The status row below the editor.
    fn echo_is_readable(ui: &AppRuntime) -> String {
        let tree = ui.access_tree();
        tree.entries()
            .iter()
            .filter_map(|e| e.node.label.clone())
            .find(|l| l.contains("blocks ·"))
            .unwrap_or_else(|| panic!("there is no echo row:\n{}", tree.dump()))
    }

    #[test]
    fn the_page_shows_a_multiline_editor_that_can_be_announced() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();

        let tree = ui.access_tree();
        let e = tree
            .find_label(SCRIPT)
            .unwrap_or_else(|| panic!("{SCRIPT} is missing:\n{}", tree.dump()));
        assert_eq!(e.node.role, AccessRole::MultilineTextInput);
        assert!(
            e.node.text_selection.is_some(),
            "the caret must be reported"
        );
        assert!(e.node.actions.contains(AccessActions::SET_VALUE));
        assert!(value(&ui, SCRIPT).starts_with("Release notes"));
        assert!(echo_is_readable(&ui).contains("9 blocks"));
    }

    #[test]
    fn bolding_part_of_a_selection_shows_in_the_toolbar_and_the_document() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();
        let point = bounds(&ui, SCRIPT).center();
        click(&mut ui, point);

        ui.frame();
        // ⌘Home, then ⇧→ four times over "Rele", then ⌘B.
        button(
            &mut ui,
            KeyCode::Named(NamedKey::Home),
            Modifiers::COMMAND,
            100,
        );
        for i in 0..4 {
            button(
                &mut ui,
                KeyCode::Named(NamedKey::ArrowRight),
                Modifiers::SHIFT,
                200 + i * 10,
            );
        }
        button(&mut ui, KeyCode::Character('b'), Modifiers::COMMAND, 300);
        ui.frame();

        assert!(
            echo_is_readable(&ui).contains("Bold"),
            "the toolbar must reflect the style: {}",
            echo_is_readable(&ui)
        );
        assert_eq!(value(&ui, SCRIPT).lines().next(), Some("Release notes"));
    }

    #[test]
    fn undo_restores_the_block_structure() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        ui.frame();
        let point = bounds(&ui, SCRIPT).center();
        click(&mut ui, point);
        ui.frame();
        assert!(echo_is_readable(&ui).contains("9 blocks"));

        // ⌘A then type: nine blocks collapse into one.
        button(&mut ui, KeyCode::Character('a'), Modifiers::COMMAND, 100);
        type_text(&mut ui, "X");
        assert!(
            echo_is_readable(&ui).contains("1 block"),
            "{}",
            echo_is_readable(&ui)
        );

        button(&mut ui, KeyCode::Character('z'), Modifiers::COMMAND, 400);
        assert!(
            echo_is_readable(&ui).contains("9 blocks"),
            "⌘Z must restore nine blocks, not just their text: {}",
            echo_is_readable(&ui)
        );
        assert!(value(&ui, SCRIPT).starts_with("Release notes"));
    }

    #[test]
    fn the_ime_preedit_does_not_reach_the_app_until_commit() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();
        let point = bounds(&ui, SCRIPT).center();
        click(&mut ui, point);
        ui.frame();
        let before = value(&ui, SCRIPT);

        ui.dispatch(&Event::Ime(ImeEvent::Enabled));
        ui.dispatch(&Event::Ime(ImeEvent::Preedit {
            text: "にほn".into(),
            cursor: None,
        }));
        ui.frame();
        assert_eq!(
            value(&ui, SCRIPT),
            before,
            "the composition is not content yet"
        );

        ui.dispatch(&Event::Ime(ImeEvent::Commit("日本".into())));
        ui.frame();
        assert!(value(&ui, SCRIPT).contains("日本"));
    }

    #[test]
    fn the_page_goes_idle_again_after_the_focus_transition() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        let mut clock = Instant::now();
        frame(&mut ui, clock);
        let point = bounds(&ui, SCRIPT).center();
        click(&mut ui, point);
        assert!(!ui.is_idle(), "focus must schedule a frame");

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
