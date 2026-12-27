//! # silka-todo — the app built in `docs/TUTORIAL.md`
//!
//! A small todo list, and deliberately nothing more. Its job is to be the
//! **shortest honest path** from an empty `main()` to a real window: one
//! window, one layout, one piece of state, one styled card, two presets.
//!
//! Every snippet in `docs/TUTORIAL.md` is taken from this file, so a tutorial
//! that stops compiling is a tutorial that fails CI (REKOMENDASI §9.9).
//!
//! ```text
//! cargo run -p silka-todo
//! cargo run -p silka-todo -- --preset tailwind
//! ```
//!
//! The shape follows the two binding API rules: a Dart-flavored view tree
//! (constructor function plus method chaining, §2.5) and Tailwind-style
//! utilities that always resolve through theme tokens (§2.6). What is
//! **absent** from this file is the point: no hand-assembled `Scene`, no layout
//! arithmetic, not one color literal, and not one `wgpu`/`cosmic-text` type
//! name.
//!
//! The state rules the tutorial teaches, in one place:
//!
//! - the list of tasks lives in a [`Signal`], and every mutation goes through
//!   the small pure functions in [`model`] — so the logic can be tested without
//!   a window;
//! - the parts that **read** a signal are their own [`component`], so pressing
//!   a checkbox rebuilds the list and nothing else (§2.5).

use silka::prelude::*;

use model::Task;

/// The window title.
pub const APP_NAME: &str = "Todo — silka";
/// The heading inside the card.
pub const TITLE: &str = "Today's tasks";
/// The a11y name of the "new task" field — what a screen reader announces, and
/// what the tests type into.
pub const NEW_TASK: &str = "New task";
/// The label of the add button.
pub const ADD_BUTTON: &str = "Add";
/// The label of the per-row delete button.
pub const DELETE_BUTTON: &str = "Delete";
/// The label of the button that clears every finished task.
pub const CLEAR_DONE_BUTTON: &str = "Clear completed";
/// What the card says while the list is empty.
pub const EMPTY: &str = "No tasks yet. Write one above, then press Enter.";

/// The card's width, in steps of the 4pt spacing scale (§2.6): never a raw
/// pixel count, so a preset with a different unit moves it along.
const CARD_WIDTH: f32 = 120.0;

// ---------------------------------------------------------------------------
// The model: plain Rust, no framework in sight
// ---------------------------------------------------------------------------

/// The data and the rules that act on it.
///
/// Not a single type here comes from the framework, which is exactly why the
/// tutorial writes it first: the interesting logic of an application is
/// testable long before there is a window to put it in.
pub mod model {
    /// One task.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Task {
        /// Stable identity — this is what the view uses as its key, so a
        /// deleted row never makes its neighbours lose their state.
        pub id: u64,
        /// What the user typed.
        pub title: String,
        /// Ticked or not.
        pub done: bool,
    }

    /// The list the app opens with — a tutorial whose first screen is empty
    /// teaches nothing about lists.
    pub fn example() -> Vec<Task> {
        ["Read the tutorial", "Run cargo run", "Change the preset"]
            .into_iter()
            .enumerate()
            .map(|(i, title)| Task {
                id: i as u64 + 1,
                title: title.to_string(),
                done: i == 0,
            })
            .collect()
    }

    /// The next free id: one past the largest currently on the list.
    ///
    /// That is all the view needs — the ids only have to be unique **among the
    /// tasks that exist right now**, because that is what a key identifies. An
    /// id freed by deleting the last task does come back around, and nothing
    /// notices: the old row was destroyed a frame earlier.
    pub fn next_id(list: &[Task]) -> u64 {
        list.iter().map(|t| t.id).max().unwrap_or(0) + 1
    }

    /// Append a task, ignoring blank input.
    ///
    /// Returns `true` when something was actually added — that is the signal
    /// the caller uses to decide whether to clear the input field.
    pub fn add(list: &mut Vec<Task>, title: &str) -> bool {
        let title = title.trim();
        if title.is_empty() {
            return false;
        }
        let id = next_id(list);
        list.push(Task {
            id,
            title: title.to_string(),
            done: false,
        });
        true
    }

    /// Tick or untick one task.
    pub fn set_done(list: &mut [Task], id: u64, done: bool) {
        if let Some(t) = list.iter_mut().find(|t| t.id == id) {
            t.done = done;
        }
    }

    /// Remove one task.
    pub fn delete(list: &mut Vec<Task>, id: u64) {
        list.retain(|t| t.id != id);
    }

    /// Remove every finished task.
    pub fn clear_done(list: &mut Vec<Task>) {
        list.retain(|t| !t.done);
    }

    /// How many tasks are ticked.
    pub fn done_count(list: &[Task]) -> usize {
        list.iter().filter(|t| t.done).count()
    }

    /// The line shown at the bottom of the card.
    pub fn summary(list: &[Task]) -> String {
        if list.is_empty() {
            return "No tasks".to_string();
        }
        format!("{} of {} done", done_count(list), list.len())
    }
}

// ---------------------------------------------------------------------------
// main: one window, one view tree
// ---------------------------------------------------------------------------

fn main() -> silka::Result {
    window().theme_args().run(application)
}

/// The window, described once: `main` opens it, the tests drive it without one.
///
/// Fonts, springs, the screen's scale and the OS dark mode are [`app`]'s job.
fn window() -> silka::App {
    app(APP_NAME).size(520.0, 640.0).min_size(380.0, 420.0)
}

// ---------------------------------------------------------------------------
// The view tree
// ---------------------------------------------------------------------------

/// The whole application, as one view tree.
///
/// Everything that changes while the app runs is read **below** this, inside
/// components, so typing a letter never rebuilds the page.
pub fn application(_cx: &BuildCtx) -> View {
    // Two pieces of state, and that is the entire application state.
    let list = use_signal(model::example);
    let input = use_signal(String::new);

    let width = active_theme().space(CARD_WIDTH);
    div()
        .items_center()
        .p_8()
        .child(constrained(
            BoxConstraints::new(width, width, 0.0, f32::INFINITY),
            card(list, input),
        ))
        .into()
}

/// The card: one surface, four rows.
///
/// Every value in the chain names a **role** (`Surface`, `Separator`,
/// `ShadowToken::Md`); the ambient theme turns it into a number while the view
/// is being built, which is why the same code is correct in both presets and in
/// both appearances (§2.6, §2.7).
fn card(list: Signal<Vec<Task>>, input: Signal<String>) -> View {
    div()
        .gap_5()
        .p_6()
        .bg(ColorToken::Surface)
        .rounded_xl()
        .border_1()
        .border_color(ColorToken::Separator)
        .elevation(ShadowToken::Md)
        .child(
            text(TITLE)
                .font(FontToken::Title2)
                .text_color(ColorToken::Label)
                .single_line(),
        )
        .child(form(list, input))
        .child(content(list))
        .child(footer(list))
        .into()
}

/// The input row, as **its own component**.
///
/// It is the only place `input` is read, so a keystroke rebuilds this row and
/// nothing else. The field keeps its caret, its selection, and its IME
/// composition across those rebuilds because its [`Key`] is stable (§2.5).
fn form(list: Signal<Vec<Task>>, input: Signal<String>) -> View {
    component("form", move |_cx| {
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(expanded(
                text_field(input.get())
                    .key("new")
                    .label(NEW_TASK)
                    .placeholder("What needs doing?")
                    .on_change(move |s| input.set(s.to_string()))
                    // Enter adds the task — the keyboard is not a second-class
                    // citizen (`KOMPONEN.md` Definition of Done).
                    .on_submit(move |_| submit(list, input)),
            ))
            .child(button(ADD_BUTTON).on_press(move || submit(list, input)))
            .into()
    })
}

/// The task rows, as **their own component**: ticking a box rebuilds this list
/// and leaves the input field — and whatever is being typed into it —
/// untouched.
fn content(list: Signal<Vec<Task>>) -> View {
    component("content", move |_cx| {
        let task = list.get();
        if task.is_empty() {
            return div()
                .py_4()
                .child(
                    text(EMPTY)
                        .text_base()
                        .text_color(ColorToken::TertiaryLabel),
                )
                .into();
        }
        div()
            .gap_1()
            .children(task.iter().map(|tg| row(list, tg)))
            .into()
    })
}

/// One row: a checkbox that owns the label, and a ghost delete button.
///
/// The key is the task's id, not its position — that is what keeps the widget
/// state (a half-finished spring, the focus ring) attached to the *task* when a
/// row above it is deleted.
fn row(list: Signal<Vec<Task>>, task: &Task) -> View {
    let id = task.id;
    let key = Key::num(id as i64);
    div()
        .key(key.clone())
        .flex()
        .items_center()
        .gap_2()
        .child(expanded(
            // The label belongs to the checkbox: clicking the words toggles the
            // box, and a screen reader announces the task once, not twice
            // (§3.8).
            checkbox(task.title.clone())
                .key(key)
                .checked(task.done)
                .on_toggle(move |on| list.update(|d| model::set_done(d, id, on))),
        ))
        .child(
            button_variant(DELETE_BUTTON, ButtonVariant::Ghost)
                .key(Key::num(-(id as i64) - 1))
                .on_press(move || list.update(|d| model::delete(d, id))),
        )
        .into()
}

/// The footer: the count on the left, the cleanup button on the right.
fn footer(list: Signal<Vec<Task>>) -> View {
    component("footer", move |_cx| {
        let task = list.get();
        let any_done = model::done_count(&task) > 0;
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                text(model::summary(&task))
                    .text_sm()
                    .text_color(ColorToken::SecondaryLabel)
                    .single_line(),
            )
            .child(
                button_variant(CLEAR_DONE_BUTTON, ButtonVariant::Secondary)
                    .disabled(!any_done)
                    .on_press(move || list.update(model::clear_done)),
            )
            .into()
    })
}

/// Add whatever is in the field, then empty it.
///
/// `peek()` rather than `get()` on purpose: this runs inside an event handler,
/// not inside a build, so there is no scope to subscribe — and reading without
/// tracking makes that explicit.
fn submit(list: Signal<Vec<Task>>, input: Signal<String>) {
    let title = input.peek();
    if list.update(|d| model::add(d, &title)) {
        input.set(String::new());
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use silka::core::NamedKey;
    use silka::testing::Simulator;

    // -- the model, without a window ----------------------------------------

    #[test]
    fn add_ignores_empty_input() {
        let mut d = Vec::new();
        assert!(!model::add(&mut d, "   "));
        assert!(!model::add(&mut d, ""));
        assert!(d.is_empty());
    }

    #[test]
    fn add_trims_whitespace_and_assigns_a_new_id() {
        let mut d = Vec::new();
        assert!(model::add(&mut d, "  buy coffee  "));
        assert!(model::add(&mut d, "write tutorial"));
        assert_eq!(d[0].title, "buy coffee");
        assert_eq!(d[0].id, 1);
        assert_eq!(d[1].id, 2);
        assert!(!d[0].done);
    }

    #[test]
    fn ids_are_always_unique_among_live_tasks() {
        let mut d = Vec::new();
        for title in ["a", "b", "c"] {
            model::add(&mut d, title);
        }
        // Delete from the middle: the next id still has to clear the largest
        // one still on the list, or two rows would share a key.
        model::delete(&mut d, 2);
        model::add(&mut d, "d");
        assert_eq!(d.iter().map(|t| t.id).collect::<Vec<_>>(), vec![1, 3, 4]);

        let mut unique: Vec<u64> = d.iter().map(|t| t.id).collect();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), d.len(), "every live task has its own id");
    }

    #[test]
    fn check_and_clear() {
        let mut d = model::example();
        let originally = d.len();
        model::set_done(&mut d, 2, true);
        assert_eq!(model::done_count(&d), 2);
        model::clear_done(&mut d);
        assert_eq!(d.len(), originally - 2);
        assert_eq!(model::done_count(&d), 0);
    }

    #[test]
    fn summary_reads_naturally() {
        assert_eq!(model::summary(&[]), "No tasks");
        let d = model::example();
        assert_eq!(model::summary(&d), format!("1 of {} done", d.len()));
    }

    // -- the app, still without a window ------------------------------------

    /// The window `main` opens, driven without one.
    fn ui(theme: Theme) -> Simulator {
        window()
            .window(|w| w.theme(theme))
            .test(application)
            .size(520.0, 640.0)
    }

    #[test]
    fn the_card_shows_the_title_of_every_task() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();

        for t in model::example() {
            assert!(ui.has_label(&t.title), "task {:?} is not shown", t.title);
        }
        assert!(ui.has_label(TITLE));
        assert!(ui.has_label(NEW_TASK), "the input field has an a11y name");
        assert!(ui.has_label(ADD_BUTTON));
        assert!(ui.ui().is_idle(), "an idle page leaves no work behind");
    }

    #[test]
    fn typing_then_enter_adds_a_task() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        ui.frame();

        ui.click_label(NEW_TASK).settle();
        ui.type_text("buy coffee");
        ui.key(NamedKey::Enter).settle();

        assert!(
            ui.has_label("buy coffee"),
            "the new task appears in the list"
        );
        assert!(ui.has_label("1 of 4 done"), "the list grew by one");

        // The field emptied itself, so a second Enter adds nothing at all.
        ui.key(NamedKey::Enter).settle();
        assert!(ui.has_label("1 of 4 done"), "the field is empty again");
    }

    #[test]
    fn the_add_button_does_the_same_as_enter() {
        let mut ui = ui(Theme::tailwind(Appearance::Light));
        ui.frame();

        ui.click_label(NEW_TASK).settle();
        ui.type_text("write documentation");
        ui.click_label(ADD_BUTTON).settle();
        assert!(ui.has_label("write documentation"));
    }

    #[test]
    fn checking_and_deleting_by_click() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();

        let initial = model::example();
        let second = initial[1].title.clone();

        // One of the three sample tasks starts ticked.
        assert!(ui.has_label("1 of 3 done"));

        ui.click_label(&second).settle();
        assert!(
            ui.has_label("2 of 3 done"),
            "the check is reflected in the summary"
        );

        ui.click_label(CLEAR_DONE_BUTTON).settle();
        assert!(!ui.has_label(&second), "the completed task is cleared too");
        assert!(ui.has_label("0 of 1 done"));

        // Deleting the last one empties the card.
        ui.click_label(DELETE_BUTTON).settle();
        assert!(ui.has_label(EMPTY), "an empty card has its own sentence");
    }

    #[test]
    fn colors_always_come_from_tokens_in_both_presets() {
        for preset in [Preset::Cupertino, Preset::Tailwind] {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance);
                let mut ui = ui(t);
                ui.frame();
                assert_eq!(ui.scene().clear_color(), t.color.background);

                let color: Vec<_> = ui
                    .scene()
                    .commands()
                    .iter()
                    .filter_map(|c| match c {
                        silka::paint::Command::GlyphRun(r) => Some(r.color),
                        _ => None,
                    })
                    .collect();
                assert!(!color.is_empty(), "the card has no text at all");
                for w in color {
                    assert!(
                        w == t.color.label
                            || w == t.color.secondary_label
                            || w == t.color.tertiary_label
                            || w == t.color.disabled_label
                            || w == t.color.accent
                            || w == t.color.on_accent,
                        "text color is not from a token: {w:?} ({preset:?} {appearance:?})"
                    );
                }
            }
        }
    }

    #[test]
    fn a_theme_change_does_not_erase_state() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        ui.frame();

        ui.click_label(NEW_TASK).settle();
        ui.type_text("survivor");
        ui.click_label(ADD_BUTTON).settle();
        assert!(ui.has_label("survivor"));

        let dark = Theme::tailwind(Appearance::Dark);
        let theme = ThemeControl::in_app(ui.ui());
        theme.set_preset(dark.preset);
        theme.set_appearance(Some(dark.appearance));
        ui.settle();

        assert!(
            ui.has_label("survivor"),
            "the state survives a preset change"
        );
        assert_eq!(theme.theme().color, dark.color);
    }
}
