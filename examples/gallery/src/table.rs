//! Demo page: **virtualized table** (`KOMPONEN.md` Tier 5).
//!
//! The number is as absurd as on the `list` page: **a hundred thousand
//! rows**, four columns. And that is exactly the point of the demo — a table
//! that is "fast" at two hundred rows proves nothing, while a table that stays
//! smooth across a hundred thousand rows **while** its columns are dragged,
//! resized, and sorted proves the virtualization does not leak on any path.
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | Virtualization | Scroll to row 90,000: no stutter, memory does not move |
//! | No second virtualization system | Scrolling, rubber banding, and the scrollbar belong to `scroll_view`; the row window belongs to `ListMetrics` — exactly as on the `list` page |
//! | Per-column sorting | Click a column heading; click again to reverse it. A hundred thousand rows are sorted **once**, then cached |
//! | Column resizing | Drag the boundary between headings; the cursor changes as you approach it |
//! | Column reordering | Drag a heading left/right; the drop indicator glides along |
//! | Multi-selection | Click, ⇧-click to extend a range, ⌘-click to pick individually, ⌘A for everything |
//! | Sticky header | The headings stick to the top edge while rows slide past |
//! | Auto vs fixed widths | "Party" stretches with the window; "No.", "Status", and "Amount" do not |
//! | Custom cells | The "Status" column holds a colored badge, not text — a cell accepts any widget |
//! | Cell-wise keyboard navigation | Tab to the table, then ↑ ↓ (⇧ extends) · ← → move by **cell** · Page · Home/End · Esc · Enter |
//! | Empty state | The "Clear" button — an empty table still shows its column headings |
//! | AccessKit nodes | VoiceOver says "table", announcing each row and its cells |
//! | Both presets & dark mode | `--preset tailwind`, `--appearance dark` |
//! | Reduced motion | Turn on "Reduce motion" in the OS: the highlight is immediately in place |
//!
//! What is **absent** from this file: hand-assembled `Scene`s, layout
//! arithmetic, and color numbers. Everything is a token (§2.6, §2.7).

use std::cell::RefCell;
use std::rc::Rc;

use silka_core::app::{component, BuildCtx, ScaleFactor};
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::{CrossAlign, MainAlign};
use silka_core::view::{column, expanded, row, View};
use silka_paint::Insets;
use silka_text::FontWeight;
use silka_theme::{ControlToken, Theme};
use silka_widgets::{
    active_fonts, button, button_variant, col, table, text, use_table_state, BadgeTone,
    ButtonVariant, Column, SortBy, SortDirection, TableState,
};

/// The page title.
pub const TITLE: &str = "Table (virtualised)";
/// The table's name for screen readers — and the anchor the tests look for.
pub const TABLE_NAME: &str = "Transactions";
/// How many rows. A hundred thousand, and that is exactly the point of the
/// demo.
pub const ROW: usize = 100_000;

/// The jump-far button.
pub const MIDDLE_BUTTON: &str = "Jump to row 50,000";
/// The button that empties the table (showing off the empty state).
pub const EMPTY_BUTTON: &str = "Clear";
/// The button that puts the content back.
pub const FILL_BUTTON: &str = "Refill";
/// The button that restores the original column widths & order.
pub const RESET_BUTTON: &str = "Reset columns";

/// The empty-state text.
pub const EMPTY: &str = "No transactions yet";

/// The column-heading row's height, in spacing-scale steps (§2.6).
const HEADER_STEP_HEIGHT: f32 = 9.0;
// ---------------------------------------------------------------------------
// Fake data that still looks like data
// ---------------------------------------------------------------------------

const NAME: [&str; 6] = [
    "Corner Coffee",
    "Sunray Ltd",
    "Jasmine Co-op",
    "Builders Supply",
    "Grace Partners",
    "Wellness Pharmacy",
];

const STATUS: [&str; 3] = ["Paid", "Pending", "Cancel"];

/// The counterparty name for row `i`.
fn party_name(i: usize) -> &'static str {
    NAME[(i * 7 + i / 6) % NAME.len()]
}

/// The status of row `i`.
fn status(i: usize) -> &'static str {
    STATUS[(i * 3 + i / 5) % STATUS.len()]
}

/// The amount for row `i`, in rupiah.
fn nominal(i: usize) -> u64 {
    ((i * 8_191) % 900 + 100) as u64 * 125_000
}

/// An amount with thousands separators — an unseparated number is unreadable.
fn rupiah(n: u64) -> String {
    let number_value = n.to_string();
    let mut out = String::with_capacity(number_value.len() + number_value.len() / 3);
    for (i, c) in number_value.chars().enumerate() {
        if i > 0 && (number_value.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    format!("Rp {out}")
}

// ---------------------------------------------------------------------------
// Sorting: computed once, then cached
// ---------------------------------------------------------------------------

/// The row permutation produced by sorting, along with the key that produced
/// it.
///
/// This is not a luxury: sorting a hundred thousand rows on **every** rebuild
/// means every single pixel of scrolling pays O(n log n), and the
/// "virtualization" promise is broken somewhere nobody is looking. The cache
/// lives behind a [`RefCell`] rather than a signal precisely so that filling it
/// does **not** schedule a frame — it is derived data, not state.
#[derive(Default)]
struct Order {
    key: Option<Option<SortBy>>,
    row: Rc<Vec<u32>>,
}

impl Order {
    /// The permutation for `sort`, recomputed only when its key changes.
    fn resolve(&mut self, sort: Option<SortBy>, count: usize) -> Rc<Vec<u32>> {
        if self.key == Some(sort) && self.row.len() == count {
            return self.row.clone();
        }
        let mut row: Vec<u32> = (0..count as u32).collect();
        if let Some(s) = sort {
            row.sort_by(|a, b| {
                let (a, b) = (*a as usize, *b as usize);
                let sorted_order = match s.column {
                    0 => a.cmp(&b),
                    1 => party_name(a).cmp(party_name(b)).then(a.cmp(&b)),
                    2 => status(a).cmp(status(b)).then(a.cmp(&b)),
                    _ => nominal(a).cmp(&nominal(b)).then(a.cmp(&b)),
                };
                if s.direction == SortDirection::Descending {
                    sorted_order.reverse()
                } else {
                    sorted_order
                }
            });
        }
        let row = Rc::new(row);
        self.key = Some(sort);
        self.row = row.clone();
        row
    }
}

// ---------------------------------------------------------------------------
// The page
// ---------------------------------------------------------------------------

/// The column definitions — the only place widths, alignment, and headings are
/// written.
pub fn demo_columns(t: &Theme) -> Vec<Column> {
    // In multiples of the type size: a column has to fit its text, and density
    // shrinks the spacing scale without shrinking the text.
    let em = |n: f32| t.typography.body_size * n;
    vec![
        col("No.").fixed(em(7.0)).min_width(em(5.0)),
        col("Party").flex(3.0).min_width(em(7.0)),
        col("Status").fixed(em(8.0)).center(),
        col("Amount").fixed(em(11.0)).trailing(),
    ]
}

/// The view tree for the whole page — this is what gets handed to
/// `run_app_with`.
pub fn page(cx: &BuildCtx) -> View {
    let t: Theme = cx.expect_env::<Signal<Theme>>().get();
    // Text is rasterized at the real screen resolution (§3.3).
    let dpi: ScaleFactor = cx.expect_env::<Signal<ScaleFactor>>().get();
    active_fonts().set_scale_factor(dpi.get());

    let table_state = use_table_state();
    let opened = use_signal(|| None::<usize>);
    let filled = use_signal(|| true);
    // The sort permutation cache; see [`Order`].
    let order = use_signal(|| Rc::new(RefCell::new(Order::default())));

    column([
        crate::header::opener(
            cx,
            &t,
            TITLE,
            "A hundred thousand rows in columns, and only a dozen or so of \
                 them ever become nodes — reusing the same virtualisation as \
                 the list component rather than a second system. Click a column \
                 heading to sort, drag its edge to resize, drag the heading to \
                 move it. ⇧-click extends the selection, ⌘-click picks rows one \
                 by one, ⌘A selects everything.",
        ),
        demo_table(&t, table_state, opened, filled, order),
        control_panel(&t, table_state, filled),
        status_bar(table_state, opened),
    ])
    .spacing(t.space(4.0))
    .main(MainAlign::Start)
    .cross(CrossAlign::Stretch)
    .padding(Insets::all(t.space(5.0)))
    .into()
}

/// The table viewport.
///
/// The scroll axis **must** be bounded (the same rule as Flutter's): the bound
/// lives here, not inside the container.
fn demo_table(
    t: &Theme,
    state: TableState,
    opened: Signal<Option<usize>>,
    filled: Signal<bool>,
    order: Signal<Rc<RefCell<Order>>>,
) -> View {
    let count = if filled.get() { ROW } else { 0 };
    // Reading `sort()` here is what makes the table rebuild every time a
    // column heading is clicked — no callback needs wiring up (§2.5).
    let permutation = order.peek().borrow_mut().resolve(state.sort(), count);

    let theme = *t;

    expanded(
        table(state, demo_columns(t), count, move |row, column| {
            let data = permutation[row] as usize;
            cell(&theme, data, column)
        })
        .row_extent(t.control_of(ControlToken::Row))
        .dense()
        .header_extent(t.space(HEADER_STEP_HEIGHT))
        .separators(t.space(0.25))
        .striped()
        .label(TABLE_NAME)
        .background(silka_widgets::sidebar::content_background(t))
        .corners(t.corners(t.radius.md))
        .border(t.space(0.25), t.color.separator)
        .empty(move || empty(&theme))
        .on_activate(move |i| opened.set(Some(i))),
    )
    .into()
}

/// One cell: its column decides its shape.
///
/// The "Status" column returns a **badge**, not text — that is what "custom
/// cells" means in `KOMPONEN.md`: a cell accepts any view, there is no special
/// cell type to learn.
fn cell(t: &Theme, i: usize, column: usize) -> View {
    match column {
        0 => text(format!("#{:06}", i + 1))
            .size(t.typography.footnote.size)
            .weight(FontWeight::MEDIUM)
            .color(t.color.tertiary_label)
            .single_line()
            .into(),
        1 => text(party_name(i))
            .size(t.typography.body_size)
            .color(t.color.label)
            .single_line()
            .into(),
        2 => badge(t, status(i)),
        _ => text(rupiah(nominal(i)))
            .size(t.typography.body_size)
            .weight(FontWeight::MEDIUM)
            .color(t.color.secondary_label)
            .single_line()
            .into(),
    }
}

/// The status badge — the only "graphic" on this page, and all this page still
/// decides about it is which **tone** each status means.
///
/// It used to be a hand-rolled pill here (a padded, coloured, rounded box). The
/// catalogue grew [`mod@silka_widgets::badge`] precisely because this file and
/// the ERP dashboard had each written that same pill, slightly differently.
fn badge(_t: &Theme, status: &str) -> View {
    let tone = match status {
        "Paid" => BadgeTone::Success,
        "Pending" => BadgeTone::Warning,
        _ => BadgeTone::Neutral,
    };
    silka_widgets::badge(status)
        .tone(tone)
        .soft()
        .label(format!("Status: {status}"))
        .into()
}

/// What shows up when the table is empty.
fn empty(t: &Theme) -> View {
    column([View::from(
        text(EMPTY)
            .size(t.typography.body_size)
            .color(t.color.tertiary_label)
            .single_line(),
    )])
    .main(MainAlign::Center)
    .cross(CrossAlign::Center)
    .into()
}

/// The buttons that prove `scroll_to`, the empty state, and the column reset.
fn control_panel(t: &Theme, state: TableState, filled: Signal<bool>) -> View {
    let content = filled.get();
    let content_label = if content { EMPTY_BUTTON } else { FILL_BUTTON };
    row([
        View::from(button(MIDDLE_BUTTON).on_press(move || state.scroll_to_row(50_000, ROW))),
        View::from(
            button_variant(content_label, ButtonVariant::Secondary).on_press(move || {
                filled.set(!content);
                state.clear_selection();
            }),
        ),
        View::from(
            button_variant(RESET_BUTTON, ButtonVariant::Secondary).on_press(move || {
                state.reset_widths();
                state.set_order(Vec::new());
                state.set_sort(None);
            }),
        ),
    ])
    .spacing(t.space(3.0))
    .cross(CrossAlign::Center)
    .into()
}

/// The status row — **the only place the selection is read**, so moving the
/// highlight rebuilds just this text (§2.5).
fn status_bar(state: TableState, opened: Signal<Option<usize>>) -> View {
    component("table-status", move |cx| {
        let t: Theme = cx.expect_env::<Signal<Theme>>().get();
        let cell = state.selection();
        let selected = match cell.len() {
            0 => "none yet".to_string(),
            1 => format!("row #{:06}", cell.first().unwrap_or(0) + 1),
            n => format!("{n} rows"),
        };
        let sorted_order = match state.sort() {
            Some(s) => format!(
                "sorted by column {} {}",
                s.column,
                if s.direction == SortDirection::Ascending {
                    "ascending"
                } else {
                    "descending"
                }
            ),
            None => "unsorted".to_string(),
        };
        let active = opened
            .get()
            .map(|i| format!("opened #{:06}", i + 1))
            .unwrap_or_else(|| "double-tap or Enter to open".to_string());
        text(format!("Selected: {selected} · {sorted_order} · {active}"))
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
        Event, KeyCode, KeyEvent, Modifiers, NamedKey, PointerButton, PointerEvent, PointerPhase,
    };
    use silka_paint::{Point, Rect, Size};
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset};
    use silka_widgets::table::{header_nodes, nodes, TableBody, TableCellBox, TableHeaderBox};
    use std::time::Duration;

    const VIEWPORT: Size = Size::new(1200.0, 800.0);

    /// A headless app assembled **exactly the way `run_app_with` does it**.
    fn ui(theme: Theme) -> AppRuntime {
        headless_app(theme, page).sized(VIEWPORT.width, VIEWPORT.height)
    }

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

    fn body(ui: &AppRuntime) -> &TableBody {
        let id = nodes(ui.tree())[0];
        ui.tree().node_ref::<TableBody>(id).expect("TableBody")
    }

    /// How many cells actually became nodes.
    fn cell_in_tree(ui: &AppRuntime) -> usize {
        fn count_up(tree: &silka_core::tree::RenderTree, id: silka_core::tree::NodeId) -> usize {
            usize::from(tree.node_ref::<TableCellBox>(id).is_some())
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
    fn a_hundred_thousand_rows_with_columns_become_a_dozen_or_so_nodes() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        idle(&mut ui);

        let cell = cell_in_tree(&ui);
        assert!(cell > 0, "the table did not build a single cell");
        assert!(
            cell < 4 * 40,
            "a hundred thousand rows became {cell} cells — virtualisation is leaking"
        );
        assert_eq!(body(&ui).metrics().count, ROW);
        assert!(ui.is_idle(), "an idle page leaves no work behind");
    }

    #[test]
    fn scrolling_a_hundred_thousand_rows_does_not_bloat_the_tree() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        idle(&mut ui);
        let initial = cell_in_tree(&ui);

        // Forty big jumps across the whole data set: the number of live nodes
        // must not grow by one. This is "scrolling must stay smooth" in a form
        // that can be tested without eyes.
        let mut maximum = initial;
        for i in 1..=40 {
            let target = i * (ROW / 40);
            ui.dispatch(&Event::Key(KeyEvent::pressed(
                KeyCode::Named(NamedKey::Tab),
                Duration::ZERO,
            )));
            body(&ui).state().unwrap().scroll_to_row(target, ROW);
            idle(&mut ui);
            maximum = maximum.max(cell_in_tree(&ui));
        }
        assert!(
            maximum <= initial + 4 * 8,
            "the window bloated while scrolling ({initial} → {maximum})"
        );
        assert!(body(&ui).first() > 90_000);
    }

    #[test]
    fn the_table_its_rows_and_cells_are_readable_by_a_screen_reader() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        idle(&mut ui);

        let tree = ui.access_tree();
        let demo_table = tree
            .find_role(AccessRole::Table)
            .unwrap_or_else(|| panic!("{}", tree.dump()));
        assert_eq!(demo_table.node.label.as_deref(), Some(TABLE_NAME));
        assert!(demo_table.node.actions.contains(AccessActions::FOCUS));

        let row = tree
            .entries()
            .iter()
            .filter(|e| e.node.role == AccessRole::Row)
            .count();
        assert!(
            row > 1,
            "there are no rows in the a11y tree:\n{}",
            tree.dump()
        );
        let cell = tree
            .entries()
            .iter()
            .filter(|e| e.node.role == AccessRole::Cell)
            .count();
        assert!(
            cell > 4,
            "there are no cells in the a11y tree:\n{}",
            tree.dump()
        );
        // The column headings are announced, and the first row really does
        // carry its data.
        assert!(tree.find_label("Amount").is_some());
        assert!(tree.find_label("#000001").is_some());
    }

    #[test]
    fn clicking_a_column_header_sorts_a_hundred_thousand_rows() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        idle(&mut ui);

        let before = bounds(&ui, "#000001");
        assert!(before.size.width > 0.0);

        let title = bounds(&ui, "Party").center();
        click(&mut ui, title, 1, Duration::from_secs(1));
        assert_eq!(
            body(&ui).state().unwrap().sort(),
            Some(SortBy::ascending(1))
        );
        // The first row changes: the data really is sorted, not just the arrow
        // moving.
        let tree = ui.access_tree();
        assert!(
            tree.find_label("Builders Supply").is_some(),
            "the column is not sorted in ascending order:\n{}",
            tree.dump()
        );

        // A second click reverses the direction — and still does not touch the
        // node count.
        click(&mut ui, title, 1, Duration::from_secs(4));
        assert_eq!(
            body(&ui).state().unwrap().sort(),
            Some(SortBy::descending(1))
        );
        assert!(cell_in_tree(&ui) < 4 * 40);
    }

    #[test]
    fn multi_selection_by_keyboard_updates_the_status_too() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        idle(&mut ui);

        // Tab until the table holds focus.
        for _ in 0..8 {
            button(&mut ui, NamedKey::Tab);
            if body(&ui).is_focused() {
                break;
            }
        }
        assert!(
            body(&ui).is_focused(),
            "the table cannot be reached with Tab"
        );

        button(&mut ui, NamedKey::Home);
        for _ in 0..2 {
            ui.dispatch(&Event::Key(
                KeyEvent::pressed(KeyCode::Named(NamedKey::ArrowDown), Duration::ZERO)
                    .modifiers(Modifiers::SHIFT),
            ));
            idle(&mut ui);
        }
        assert_eq!(body(&ui).selection().len(), 3);
        let tree = ui.access_tree();
        assert!(
            tree.entries().iter().any(|e| e
                .node
                .label
                .as_deref()
                .is_some_and(|l| l.contains("3 rows"))),
            "the status does not report the multiple selection:\n{}",
            tree.dump()
        );

        // ← → move by cell, not by row.
        button(&mut ui, NamedKey::ArrowRight);
        assert_eq!(body(&ui).active_column(), 1);
        assert_eq!(body(&ui).selection().len(), 3, "the selection changed too");
    }

    #[test]
    fn an_empty_table_shows_the_empty_state_and_keeps_its_headers() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        idle(&mut ui);

        let p = bounds(&ui, EMPTY_BUTTON).center();
        click(&mut ui, p, 1, Duration::from_secs(1));

        let tree = ui.access_tree();
        assert!(
            tree.find_label(EMPTY).is_some(),
            "the empty state does not appear:\n{}",
            tree.dump()
        );
        assert!(
            tree.find_label("Amount").is_some(),
            "the column header is missing"
        );
        assert_eq!(body(&ui).metrics().count, 0);

        // And back again.
        let p = bounds(&ui, FILL_BUTTON).center();
        click(&mut ui, p, 1, Duration::from_secs(4));
        assert_eq!(body(&ui).metrics().count, ROW);
    }

    #[test]
    fn the_far_jump_button_scrolls_a_hundred_thousand_rows() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        idle(&mut ui);

        let p = bounds(&ui, MIDDLE_BUTTON).center();
        click(&mut ui, p, 1, Duration::from_secs(1));
        assert!(
            body(&ui).first() >= 49_000,
            "the window did not jump along: {}",
            body(&ui).first()
        );
        assert!(
            cell_in_tree(&ui) < 4 * 40,
            "the window bloated after the jump"
        );
    }

    #[test]
    fn columns_fill_the_width_and_the_header_lines_up_with_the_rows() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        idle(&mut ui);

        let widths = body(&ui).column_widths();
        assert_eq!(widths.len(), 4);
        let id = header_nodes(ui.tree())[0];
        let header = ui.tree().node_ref::<TableHeaderBox>(id).unwrap();
        assert_eq!(
            header.column_widths(),
            widths,
            "the column header is not aligned with its rows"
        );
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
                    cell_in_tree(&ui) > 0,
                    "empty table in {preset:?} {appearance:?}"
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
                            // The status pill's ink is its **tone**, and a tone
                            // is a token like any other: a badge that stayed
                            // grey in every state would be the bug.
                            t.color.success,
                            t.color.warning,
                        ]
                        .contains(&w),
                        "text color is not from a token: {w:?} ({preset:?} {appearance:?})"
                    );
                }
            }
        }
    }
}
