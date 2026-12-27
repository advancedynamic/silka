//! Demo page: **virtualized list** (`KOMPONEN.md` Tier 1).
//!
//! The number on this page is deliberately absurd: **a hundred thousand rows**.
//! That is not showing off, it is the only way to prove the thing that is
//! easiest to claim and rarest to get right — that only the visible rows are
//! ever built. A list that is "fast" at 200 rows proves nothing; a list that
//! stays at 120 fps across 100,000 rows proves everything.
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | Virtualization | Scroll down to row 90,000: no stutter, and memory does not move |
//! | Scrolling = `scroll_view` | Rubber banding, OS momentum, auto-hiding scrollbar — all present without this list carrying any physics code of its own |
//! | Sticky header | The column headings **stick** to the top edge while rows slide past beneath them |
//! | Spring-driven selection | Click a row then press ↓ repeatedly: the highlight *glides*, it does not blink from place to place |
//! | Hover & press | Sweep the cursor over a row; hold the mouse button down |
//! | Full keyboard support | Tab to the list, then ↑ ↓ · Page Up/Down · Home/End · Enter |
//! | Off-screen rows stay reachable | Home/End scrolls the list itself to the selected row |
//! | Hit target ≥ 44pt | Every row is 44pt tall even though its text is small |
//! | AccessKit nodes | VoiceOver says "list", announces each row, and names which one is selected |
//! | Both presets & dark mode | `--preset tailwind`, `--appearance dark` |
//! | Reduced motion | Turn on "Reduce motion" in the OS: the highlight is immediately in place |
//!
//! What is **absent** from this file: hand-assembled `Scene`s, layout
//! arithmetic, and color numbers. Everything is a token (§2.6, §2.7).

use silka_core::app::{component, BuildCtx, ScaleFactor};
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::{CrossAlign, MainAlign};
use silka_core::view::{column, expanded, row, View};
use silka_paint::Insets;
use silka_text::FontWeight;
use silka_theme::{ControlToken, Theme};
use silka_widgets::{
    active_fonts, button, button_variant, list, spacer, text, use_list_state, ButtonVariant,
    ListState,
};

/// The page title.
pub const TITLE: &str = "List (virtualised)";
/// The list's name for screen readers — and the anchor the tests look for.
pub const LIST_NAME: &str = "Transactions";
/// How many rows. A hundred thousand, and that is exactly the point of the
/// demo.
pub const ROW: usize = 100_000;

/// The jump-far button.
pub const MIDDLE_BUTTON: &str = "Jump to row 50,000";
/// The back-to-the-start button.
pub const START_BUTTON: &str = "Back to top";

/// The column-heading row's height, in spacing-scale steps (§2.6).
const HEADER_STEP_HEIGHT: f32 = 9.0;
/// The view tree for the whole page — this is what gets handed to
/// `run_app_with`.
pub fn page(cx: &BuildCtx) -> View {
    let t: Theme = cx.expect_env::<Signal<Theme>>().get();
    // Text is rasterized at the real screen resolution (§3.3).
    let dpi: ScaleFactor = cx.expect_env::<Signal<ScaleFactor>>().get();
    active_fonts().set_scale_factor(dpi.get());

    // The list state: scroll position + selected row, surviving rebuilds.
    let list_state = use_list_state();
    // The last row that was **activated** (double-tap / Enter).
    let opened = use_signal(|| None::<usize>);

    column([
        crate::header::opener(
            cx,
            &t,
            TITLE,
            "A hundred thousand rows, and only a dozen or so of them ever \
                 become nodes. Scroll as far as you like: what gets built is \
                 always just what fits on screen. Click a row and press ↓ — the \
                 highlight glides, and the list scrolls itself when the row \
                 leaves the screen.",
        ),
        demo_list(&t, list_state, opened),
        control_panel(&t, list_state),
        status(list_state, opened),
    ])
    .spacing(t.space(4.0))
    .main(MainAlign::Start)
    .cross(CrossAlign::Stretch)
    .padding(Insets::all(t.space(5.0)))
    .into()
}

/// The list viewport.
///
/// The scroll axis **must** be bounded (the same rule as Flutter's): the bound
/// lives here, not inside the container.
fn demo_list(t: &Theme, state: ListState, opened: Signal<Option<usize>>) -> View {
    let theme = *t;

    expanded(
        list(state, ROW, move |i| list_row(&theme, i))
            .item_extent(t.control_of(ControlToken::Row))
            .dense()
            .sticky_header(t.space(HEADER_STEP_HEIGHT), move || column_title(&theme))
            .separators(t.space(0.25))
            .label(LIST_NAME)
            .background(silka_widgets::sidebar::content_background(t))
            .corners(t.corners(t.radius.md))
            .border(t.space(0.25), t.color.separator)
            .on_activate(move |i| opened.set(Some(i))),
    )
    .into()
}

/// One row: number, description, and amount.
///
/// Called **only** for visible rows — that is virtualization's promise, and
/// that is why `ROW` is allowed to be a hundred thousand.
fn list_row(t: &Theme, i: usize) -> View {
    let number = text(format!("#{:06}", i + 1))
        .size(t.typography.footnote.size)
        .weight(FontWeight::MEDIUM)
        .color(t.color.tertiary_label)
        .single_line();
    let name = text(format!("Transaction {}", party_name(i)))
        .size(t.typography.body_size)
        .color(t.color.label)
        .single_line();
    let nominal = text(format!("Rp {}.000", (i % 900 + 100) * 125))
        .size(t.typography.body_size)
        .weight(FontWeight::MEDIUM)
        .color(t.color.secondary_label)
        .single_line();

    row([
        View::from(number),
        View::from(name),
        // A spacer: the amount column is always right-aligned, without a
        // single layout number on this page.
        View::from(spacer()),
        View::from(nominal),
    ])
    .spacing(t.space(3.0))
    .cross(CrossAlign::Center)
    .padding(Insets::symmetric(t.space(4.0), 0.0))
    .into()
}

/// Repeating counterparty names — fake data that still looks like data.
fn party_name(i: usize) -> &'static str {
    const NAME: [&str; 6] = [
        "Corner Coffee",
        "Sunray Ltd",
        "Jasmine Co-op",
        "Builders Supply",
        "Grace Partners",
        "Wellness Pharmacy",
    ];
    NAME[i % NAME.len()]
}

/// The column headings that stick to the list's top edge.
fn column_title(t: &Theme) -> View {
    row([
        View::from(
            text("No.")
                .size(t.typography.footnote.size)
                .weight(FontWeight::SEMIBOLD)
                .color(t.color.secondary_label)
                .single_line(),
        ),
        View::from(
            text("Party")
                .size(t.typography.footnote.size)
                .weight(FontWeight::SEMIBOLD)
                .color(t.color.secondary_label)
                .single_line(),
        ),
        // A spacer: the amount column is always right-aligned, without a
        // single layout number on this page.
        View::from(spacer()),
        View::from(
            text("Amount")
                .size(t.typography.footnote.size)
                .weight(FontWeight::SEMIBOLD)
                .color(t.color.secondary_label)
                .single_line(),
        ),
    ])
    .spacing(t.space(3.0))
    .cross(CrossAlign::Center)
    .padding(Insets::symmetric(t.space(4.0), 0.0))
    // An opaque header: rows sliding beneath it must not show through.
    .background(t.color.surface)
    .into()
}

/// Two jump-far buttons — proof that `scroll_to` works on huge data sets.
fn control_panel(t: &Theme, state: ListState) -> View {
    row([
        View::from(button(MIDDLE_BUTTON).on_press(move || state.scroll_to_item(50_000, ROW))),
        View::from(
            button_variant(START_BUTTON, ButtonVariant::Secondary)
                .on_press(move || state.scroll_to(0.0)),
        ),
    ])
    .spacing(t.space(3.0))
    .cross(CrossAlign::Center)
    .into()
}

/// The status row — **the only place the selection is read**, so moving the
/// highlight rebuilds just this text (§2.5).
fn status(state: ListState, opened: Signal<Option<usize>>) -> View {
    component("status", move |cx| {
        let t: Theme = cx.expect_env::<Signal<Theme>>().get();
        let selected = state
            .selected()
            .map(|i| format!("row #{:06}", i + 1))
            .unwrap_or_else(|| "none yet".to_string());
        let active = opened
            .get()
            .map(|i| format!("opened #{:06}", i + 1))
            .unwrap_or_else(|| "double-tap or Enter to open".to_string());
        text(format!("Selected: {selected} · {active}"))
            .size(t.typography.body_size)
            .color(t.color.tertiary_label)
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
        Event, KeyCode, KeyEvent, NamedKey, PointerButton, PointerEvent, PointerPhase,
    };
    use silka_paint::{Point, Rect, Size};
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset};
    use silka_widgets::list::{nodes, ListBody, ListRowBox};
    use std::time::Duration;

    const VIEWPORT: Size = Size::new(900.0, 760.0);

    /// A headless app assembled **exactly the way `run_app_with` does it**.
    fn ui(theme: Theme) -> AppRuntime {
        headless_app(theme, page).sized(VIEWPORT.width, VIEWPORT.height)
    }

    /// Pump frames until the app is genuinely at rest **and** no spring is
    /// still pending.
    fn idle(ui: &mut AppRuntime) {
        for _ in 0..12 {
            ui.animate(|tree, _| {
                silka_widgets::settle(tree);
                silka_core::scheduler::Dirty::LAYOUT | silka_core::scheduler::Dirty::PAINT
            });
            ui.animate(silka_widgets::advance);
            ui.frame();
            if ui.is_idle() && !silka_widgets::is_animating(ui.tree()) {
                break;
            }
        }
    }

    fn list_node(ui: &AppRuntime) -> &ListBody {
        let id = nodes(ui.tree())[0];
        ui.tree().node_ref::<ListBody>(id).expect("ListBody")
    }

    /// How many rows actually became nodes.
    fn row_in_tree(ui: &AppRuntime) -> usize {
        fn count_up(tree: &silka_core::tree::RenderTree, id: silka_core::tree::NodeId) -> usize {
            usize::from(tree.node_ref::<ListRowBox>(id).is_some())
                + tree
                    .children(id)
                    .iter()
                    .map(|c| count_up(tree, *c))
                    .sum::<usize>()
        }
        count_up(ui.tree(), ui.tree().root())
    }

    fn bounds(ui: &AppRuntime, label: &str) -> Rect {
        let tree = ui.access_tree();
        tree.find_label(label)
            .unwrap_or_else(|| panic!("no node labelled {label:?}:\n{}", tree.dump()))
            .bounds
    }

    fn click(ui: &mut AppRuntime, point: Point, times: u32, start: Duration) {
        let mut t = start;
        for _ in 0..times {
            ui.dispatch(&Event::Pointer(PointerEvent::new(
                PointerPhase::Move,
                point,
                t,
            )));
            ui.dispatch(&Event::Pointer(
                PointerEvent::new(PointerPhase::Down, point, t).button(PointerButton::Primary),
            ));
            t += Duration::from_millis(10);
            ui.dispatch(&Event::Pointer(
                PointerEvent::new(PointerPhase::Up, point, t).button(PointerButton::Primary),
            ));
            t += Duration::from_millis(60);
        }
        idle(ui);
    }

    fn button(ui: &mut AppRuntime, key: NamedKey) {
        ui.dispatch(&Event::Key(KeyEvent::pressed(
            KeyCode::Named(key),
            Duration::ZERO,
        )));
        idle(ui);
    }

    #[test]
    fn a_hundred_thousand_rows_become_only_a_dozen_or_so_nodes() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        idle(&mut ui);

        let built_rows = row_in_tree(&ui);
        assert!(built_rows > 0, "the list did not build a single row");
        assert!(
            built_rows < 60,
            "a hundred thousand rows became {built_rows} nodes — virtualisation is leaking"
        );
        assert_eq!(list_node(&ui).metrics().count, ROW);
        assert!(ui.is_idle(), "an idle page leaves no work behind");
    }

    #[test]
    fn the_list_and_its_rows_are_readable_by_a_screen_reader() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        idle(&mut ui);

        let tree = ui.access_tree();
        let demo_list = tree
            .find_role(AccessRole::List)
            .unwrap_or_else(|| panic!("{}", tree.dump()));
        assert_eq!(demo_list.node.label.as_deref(), Some(LIST_NAME));
        assert!(demo_list.node.actions.contains(AccessActions::FOCUS));

        let built_rows = tree
            .entries()
            .iter()
            .filter(|e| e.node.role == AccessRole::ListItem)
            .count();
        assert!(
            built_rows > 0,
            "there are no rows in the a11y tree:\n{}",
            tree.dump()
        );
        // The first row really does have its content announced.
        assert!(tree.find_label("#000001").is_some());
        // And the column heading is **not** one of the rows.
        assert!(tree.find_label("Amount").is_some());
    }

    #[test]
    fn a_click_selects_and_a_double_click_opens_a_row() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        idle(&mut ui);

        let second_row = bounds(&ui, "#000002").center();
        click(&mut ui, second_row, 1, Duration::from_secs(1));
        assert_eq!(list_node(&ui).selected(), Some(1));
        let tree = ui.access_tree();
        assert!(
            tree.find_label("Selected: row #000002 · double-tap or Enter to open")
                .is_some(),
            "the status did not change along:\n{}",
            tree.dump()
        );

        click(&mut ui, second_row, 2, Duration::from_secs(4));
        let tree = ui.access_tree();
        assert!(
            tree.entries().iter().any(|e| e
                .node
                .label
                .as_deref()
                .is_some_and(|l| l.contains("opened #000002"))),
            "a double click did not open the row:\n{}",
            tree.dump()
        );
    }

    #[test]
    fn the_keyboard_moves_the_selection_and_scrolls_the_list() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        idle(&mut ui);

        // Tab until the list holds focus (the buttons come first in the tree).
        for _ in 0..6 {
            button(&mut ui, NamedKey::Tab);
            if list_node(&ui).is_focused() {
                break;
            }
        }
        assert!(
            list_node(&ui).is_focused(),
            "the list cannot be reached with Tab"
        );

        button(&mut ui, NamedKey::End);
        assert_eq!(list_node(&ui).selected(), Some(ROW - 1));
        // The last row really is announced: the list scrolled itself there.
        assert!(
            ui.access_tree().find_label("#100000").is_some(),
            "the last row was not scrolled into view"
        );

        button(&mut ui, NamedKey::Home);
        assert_eq!(list_node(&ui).selected(), Some(0));
    }

    #[test]
    fn the_far_jump_button_scrolls_a_hundred_thousand_rows() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        idle(&mut ui);

        let p = bounds(&ui, MIDDLE_BUTTON).center();
        click(&mut ui, p, 1, Duration::from_secs(1));
        assert!(
            list_node(&ui).first() >= 49_000,
            "the window did not jump along: {}",
            list_node(&ui).first()
        );
        assert!(row_in_tree(&ui) < 60, "the window bloated after the jump");

        let p = bounds(&ui, START_BUTTON).center();
        click(&mut ui, p, 1, Duration::from_secs(4));
        assert_eq!(list_node(&ui).first(), 0);
    }

    #[test]
    fn correct_in_both_presets_and_both_appearances() {
        for preset in Preset::ALL {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance);
                let mut ui = ui(t);
                idle(&mut ui);
                assert_eq!(ui.scene().clear_color(), t.color.background);
                assert!(
                    row_in_tree(&ui) > 0,
                    "the list is empty in {preset:?} {appearance:?}"
                );
                let color: Vec<_> = ui
                    .scene()
                    .commands()
                    .iter()
                    .filter_map(|c| match c {
                        silka_paint::Command::GlyphRun(r) => Some(r.color),
                        _ => None,
                    })
                    .collect();
                for w in color {
                    assert!(
                        [
                            t.color.label,
                            t.color.secondary_label,
                            t.color.tertiary_label,
                            t.color.on_accent,
                        ]
                        .contains(&w),
                        "text color is not from a token: {w:?} ({preset:?} {appearance:?})"
                    );
                }
            }
        }
    }
}
