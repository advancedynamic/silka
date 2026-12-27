//! `text_area` tests — driven **through the input layer**, never by poking at
//! internal methods.
//!
//! The reasoning is `text_field`'s: what has to be proven is not "this function
//! returns that value" but "a user who types, clicks, or walks the arrow keys
//! gets the right result". Everything purely Unicode (graphemes, words, undo,
//! preedit) is already tested in `silka_text::edit`, and the shared keymap in
//! `crate::editing`; what is tested here is what makes an area **multi-line**:
//! wrapping, vertical navigation with a goal column, the gutter, auto-grow, the
//! seam to the scroll view, and the accessibility node.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use silka_core::access::{AccessActions, AccessRole};
use silka_core::animation::{Motion, Tick};
use silka_core::input::{
    Event, FocusDirection, ImeEvent, InputRouter, KeyCode, KeyEvent, Modifiers, NamedKey,
    PointerButton, PointerEvent, PointerPhase, Response,
};
use silka_core::tree::{BoxConstraints, NodeId, RenderTree};
use silka_core::view::{reconcile, View};
use silka_paint::{Command, Point, Scene, Size};
use silka_theme::{Appearance, Preset, Theme};

use super::*;
use crate::fonts::Fonts;
use crate::scroll_view::ScrollView;

const SPACE: Size = Size::new(320.0, 260.0);

/// Four short lines: enough for vertical navigation, short enough to reason
/// about.
const FOUR_ROWS: &str = "one\ntwo\nthree\nfour";

fn fonts() -> Fonts {
    Fonts::bundled_only()
}

fn theme() -> Theme {
    Theme::cupertino(Appearance::Dark)
}

/// One text area inside a tree, wired up to an input router.
struct Test {
    tree: RenderTree,
    router: InputRouter,
    id: NodeId,
    clock: Duration,
}

impl Test {
    fn new(view: impl Into<View>) -> Self {
        let mut tree = RenderTree::new();
        reconcile(&mut tree, view);
        tree.layout(BoxConstraints::loose(SPACE));
        let id = first(&tree).expect("the text_area body must be in the tree");
        Self {
            tree,
            router: InputRouter::new(),
            id,
            clock: Duration::ZERO,
        }
    }

    fn body_view(&self) -> &TextAreaBody {
        self.tree.node_ref::<TextAreaBody>(self.id).expect("body")
    }

    fn frame_box(&self) -> NodeId {
        frames(&self.tree)[0]
    }

    fn scroll(&self) -> &ScrollView {
        let id = crate::scroll_view::nodes(&self.tree)[0];
        self.tree.node_ref::<ScrollView>(id).expect("scroll view")
    }

    fn text(&self) -> String {
        self.body_view().text().to_string()
    }

    fn height(&self) -> f32 {
        self.tree.size(self.frame_box()).height
    }

    fn forward(&mut self, ms: u64) -> Duration {
        self.clock += Duration::from_millis(ms);
        self.clock
    }

    fn focus(&mut self) -> Response {
        let id = self.id;
        self.router.focus_node(&mut self.tree, Some(id))
    }

    fn button(&mut self, code: KeyCode, modifiers: Modifiers) -> Response {
        let t = self.forward(20);
        let e = KeyEvent::pressed(code, t).modifiers(modifiers);
        let r = self.router.dispatch(&mut self.tree, &Event::Key(e));
        self.lay_out();
        r
    }

    fn name(&mut self, key: NamedKey, modifiers: Modifiers) -> Response {
        self.button(KeyCode::Named(key), modifiers)
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            match c {
                ' ' => self.name(NamedKey::Space, Modifiers::NONE),
                '\n' => self.name(NamedKey::Enter, Modifiers::NONE),
                c => self.button(KeyCode::Character(c), Modifiers::NONE),
            };
        }
    }

    fn ime(&mut self, e: ImeEvent) -> Response {
        let r = self.router.dispatch(&mut self.tree, &Event::Ime(e));
        self.lay_out();
        r
    }

    fn press(&mut self, point: Point) {
        let t = self.forward(300);
        self.router.dispatch(
            &mut self.tree,
            &Event::Pointer(
                PointerEvent::new(PointerPhase::Down, point, t).button(PointerButton::Primary),
            ),
        );
        self.lay_out();
    }

    fn drag_by(&mut self, point: Point) {
        let t = self.forward(16);
        let mut e = PointerEvent::new(PointerPhase::Move, point, t);
        e.buttons.insert(PointerButton::Primary);
        self.router.dispatch(&mut self.tree, &Event::Pointer(e));
        self.lay_out();
    }

    fn release(&mut self, point: Point) {
        let t = self.forward(16);
        self.router.dispatch(
            &mut self.tree,
            &Event::Pointer(
                PointerEvent::new(PointerPhase::Up, point, t).button(PointerButton::Primary),
            ),
        );
        self.lay_out();
    }

    /// Rapid-fire clicks with no pause: the router counts them as
    /// double/triple using the framework's own thresholds.
    fn click_streak(&mut self, point: Point, times: u32) {
        for _ in 0..times {
            let t = self.forward(60);
            for phase in [PointerPhase::Down, PointerPhase::Up] {
                self.router.dispatch(
                    &mut self.tree,
                    &Event::Pointer(
                        PointerEvent::new(phase, point, t).button(PointerButton::Primary),
                    ),
                );
            }
        }
        self.lay_out();
    }

    /// One frame: advance every widget animation, then lay out — the same
    /// order the shell uses (`silka_platform::run_app_with`).
    fn box_frame(&mut self, ms: u64) {
        let dt = Duration::from_millis(ms);
        self.clock += dt;
        let tick = Tick::manual(dt, Motion::Full);
        crate::advance(&mut self.tree, &tick);
        self.tree.layout(BoxConstraints::loose(SPACE));
    }

    /// What the frame cycle does after an event: sync, then lay out.
    ///
    /// It is `advance` and not a bare `layout` on purpose — that is exactly
    /// where the text area's height and its caret reveal are stitched back
    /// together (`text_area::sync`).
    fn lay_out(&mut self) {
        self.box_frame(16);
    }

    fn scene(&mut self) -> Scene {
        let mut s = Scene::new(silka_paint::Color::BLACK);
        self.tree.paint_into(&mut s);
        s
    }

    fn glyph_runs(&mut self) -> usize {
        self.scene()
            .commands()
            .iter()
            .filter(|c| matches!(c, Command::GlyphRun(_)))
            .count()
    }
}

/// An `on_change` recorder.
#[derive(Default, Clone)]
struct Notes(Rc<RefCell<Vec<String>>>);

impl Notes {
    fn record(&self) -> impl Fn(&str) + 'static {
        let side = self.0.clone();
        move |s: &str| side.borrow_mut().push(s.to_string())
    }

    fn last(&self) -> Option<String> {
        self.0.borrow().last().cloned()
    }

    fn count(&self) -> usize {
        self.0.borrow().len()
    }
}

// ---------------------------------------------------------------------------
// Multi-line editing
// ---------------------------------------------------------------------------

#[test]
fn enter_inserts_a_new_line_instead_of_submitting() {
    let f = fonts();
    let t = theme();
    let notes = Notes::default();
    let send = Notes::default();
    let mut u = Test::new(
        text_area_in(&f, &t, "")
            .on_change(notes.record())
            .on_submit(send.record()),
    );
    u.focus();
    u.type_text("one");
    u.name(NamedKey::Enter, Modifiers::NONE);
    u.type_text("two");

    assert_eq!(u.text(), "one\ntwo");
    assert_eq!(notes.last().as_deref(), Some("one\ntwo"));
    assert_eq!(
        send.count(),
        0,
        "a plain Enter is not a submit in text_area"
    );

    // ⌘Enter is what submits — the comment-box habit.
    u.name(NamedKey::Enter, Modifiers::COMMAND);
    assert_eq!(send.last().as_deref(), Some("one\ntwo"));
    assert_eq!(u.text(), "one\ntwo", "a submit does not add a line");
}

#[test]
fn up_and_down_arrows_keep_the_desired_column() {
    let f = fonts();
    let t = theme();
    // The middle line is deliberately the short one: this is exactly where a
    // naive implementation loses the column.
    let mut u = Test::new(text_area_in(&f, &t, "extremely long\nab\nextremely long"));
    u.focus();
    u.name(NamedKey::Home, Modifiers::COMMAND);
    for _ in 0..10 {
        u.name(NamedKey::ArrowRight, Modifiers::NONE);
    }
    assert_eq!(u.body_view().selection().focus, 10);

    // Down onto the short line: the caret can only reach its end…
    u.name(NamedKey::ArrowDown, Modifiers::NONE);
    assert_eq!(u.body_view().selection().focus, 17, "end of the short line");

    // …and down again it comes back to the column the eye was on.
    u.name(NamedKey::ArrowDown, Modifiers::NONE);
    assert_eq!(
        u.body_view().selection().focus,
        28,
        "the goal column was lost: the caret did not return to column 10"
    );

    // A horizontal move drops the goal column, as in every real editor: the
    // caret comes back down to where it actually stands, not to column 10.
    u.name(NamedKey::ArrowUp, Modifiers::NONE);
    assert_eq!(u.body_view().selection().focus, 17);
    u.name(NamedKey::ArrowLeft, Modifiers::NONE);
    u.name(NamedKey::ArrowDown, Modifiers::NONE);
    let down = u.body_view().selection().focus;
    assert!(
        (18..22).contains(&down),
        "a horizontal move must drop the goal column, but the caret landed at {down}"
    );
}

#[test]
fn up_arrow_on_the_first_line_goes_to_the_document_start() {
    let f = fonts();
    let t = theme();
    let mut u = Test::new(text_area_in(&f, &t, FOUR_ROWS));
    u.focus();
    u.name(NamedKey::Home, Modifiers::COMMAND);
    u.name(NamedKey::ArrowRight, Modifiers::NONE);
    u.name(NamedKey::ArrowUp, Modifiers::NONE);
    assert_eq!(u.body_view().selection().focus, 0);

    u.name(NamedKey::End, Modifiers::COMMAND);
    u.name(NamedKey::ArrowDown, Modifiers::NONE);
    assert_eq!(u.body_view().selection().focus, FOUR_ROWS.len());
}

#[test]
fn home_and_end_work_per_line_and_command_per_document() {
    let f = fonts();
    let t = theme();
    let mut u = Test::new(text_area_in(&f, &t, FOUR_ROWS));
    u.focus();
    // Caret starts at the end of the document; End/Home stay on that line.
    u.name(NamedKey::Home, Modifiers::NONE);
    assert_eq!(
        u.body_view().selection().focus,
        14,
        "start of the \"four\" line"
    );
    u.name(NamedKey::End, Modifiers::NONE);
    assert_eq!(u.body_view().selection().focus, FOUR_ROWS.len());

    u.name(NamedKey::Home, Modifiers::COMMAND);
    assert_eq!(
        u.body_view().selection().focus,
        0,
        "⌘Home = start of the document"
    );
    u.name(NamedKey::End, Modifiers::COMMAND);
    assert_eq!(u.body_view().selection().focus, FOUR_ROWS.len());
}

#[test]
fn a_multi_line_selection_produces_one_box_per_line() {
    let f = fonts();
    let t = theme();
    let mut u = Test::new(text_area_in(&f, &t, FOUR_ROWS));
    u.focus();
    u.name(NamedKey::Home, Modifiers::COMMAND);
    for _ in 0..3 {
        u.name(NamedKey::ArrowDown, Modifiers::SHIFT);
    }
    let selection = u.body_view().selection();
    assert!(!selection.is_collapsed());
    assert!(
        u.body_view().selection_rects().len() >= 3,
        "a three-line selection must have one box per line: {:?}",
        u.body_view().selection_rects()
    );
    // Each rectangle sits below the previous one.
    let bounds = u.body_view().selection_rects().to_vec();
    for pair in bounds.windows(2) {
        assert!(pair[1].origin.y >= pair[0].origin.y);
    }
}

#[test]
fn a_triple_click_selects_a_paragraph_not_the_whole_document() {
    let f = fonts();
    let t = theme();
    let mut u = Test::new(text_area_in(&f, &t, FOUR_ROWS));
    u.focus();
    let row = u.body_view().lines()[1];
    let point = Point::new(10.0, row.top + row.height / 2.0 + 8.0);
    u.click_streak(point, 3);
    let r = u.body_view().selection().range();
    assert_eq!(&FOUR_ROWS[r.clone()], "two", "range {r:?}");
}

#[test]
fn dragging_across_lines_extends_the_selection() {
    let f = fonts();
    let t = theme();
    let mut u = Test::new(text_area_in(&f, &t, FOUR_ROWS));
    let initial = Point::new(4.0, 10.0);
    u.press(initial);
    let bottom = u.body_view().lines()[2];
    let end = Point::new(200.0, bottom.top + bottom.height / 2.0 + 8.0);
    u.drag_by(end);
    u.release(end);
    let s = u.body_view().selection();
    assert!(!s.is_collapsed());
    assert!(
        s.end() >= 9,
        "the selection must reach the third line: {s:?}"
    );
}

// ---------------------------------------------------------------------------
// Soft wrap
// ---------------------------------------------------------------------------

#[test]
fn long_text_wraps_to_the_width_instead_of_scrolling_sideways() {
    let f = fonts();
    let t = theme();
    let length = "a sentence that is so very long that it has to be wrapped several times";
    let mut u = Test::new(text_area_in(&f, &t, length));
    let row = u.body_view().lines().to_vec();
    assert!(row.len() > 1, "text in a 320pt width must wrap");
    // Every visual line belongs to the same **source** line: wrapping is not a
    // newline.
    assert!(row.iter().all(|b| b.line == 0));
    assert!(
        u.text().find('\n').is_none(),
        "wrapping does not insert \\n"
    );

    // Down/up still walk the wrapped lines one at a time.
    u.focus();
    u.name(NamedKey::Home, Modifiers::COMMAND);
    u.name(NamedKey::ArrowDown, Modifiers::NONE);
    let focus = u.body_view().selection().focus;
    assert!(focus > 0 && focus < length.len());
    assert_eq!(
        focus, row[1].start,
        "the down arrow must land on the second visual line"
    );
}

#[test]
fn home_on_a_wrapped_line_goes_to_the_start_of_the_visual_line() {
    let f = fonts();
    let t = theme();
    let length = "a sentence that is so very long that it has to be wrapped several times";
    let mut u = Test::new(text_area_in(&f, &t, length));
    let row = u.body_view().lines().to_vec();
    u.focus();
    // The caret starts at the end of the document, i.e. on the last visual
    // line; Home there means the start of *that* line, not of the paragraph.
    u.name(NamedKey::Home, Modifiers::NONE);
    assert_eq!(u.body_view().selection().focus, row[row.len() - 1].start);
    assert_ne!(u.body_view().selection().focus, 0);
}

// ---------------------------------------------------------------------------
// Tab
// ---------------------------------------------------------------------------

#[test]
fn tab_moves_focus_by_default_instead_of_inserting() {
    let f = fonts();
    let t = theme();
    let mut u = Test::new(silka_core::view::column([
        View::from(text_area_in(&f, &t, "").key("a")),
        View::from(text_area_in(&f, &t, "").key("b")),
    ]));
    let second = bodies(&u.tree)[1];
    u.focus();

    u.name(NamedKey::Tab, Modifiers::NONE);
    assert_eq!(
        u.text(),
        "",
        "a Tab swallowed by the text field = a keyboard trap (accessibility DoD)"
    );
    assert_eq!(
        u.router.focus().focused(),
        Some(second),
        "Tab must be handed to focus navigation"
    );
}

#[test]
fn tab_can_be_configured_to_insert_indentation() {
    let f = fonts();
    let t = theme();
    let mut u = Test::new(text_area_in(&f, &t, "").tab(TabBehavior::InsertTab));
    u.focus();
    let r = u.name(NamedKey::Tab, Modifiers::NONE);
    assert_eq!(u.text(), "\t");
    assert!(!r.focus.changed(), "indentation does not move the focus");

    // ⇧Tab still walks focus backwards: an escape hatch always exists, even
    // when Tab itself indents.
    u.name(NamedKey::Tab, Modifiers::SHIFT);
    assert_eq!(u.text(), "\t", "⇧Tab is not indentation");
}

#[test]
fn focus_can_leave_through_tab_to_the_next_widget() {
    let f = fonts();
    let t = theme();
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        silka_core::view::column([
            View::from(text_area_in(&f, &t, "").key("a")),
            View::from(text_area_in(&f, &t, "").key("b")),
        ]),
    );
    tree.layout(BoxConstraints::loose(Size::new(320.0, 600.0)));
    let mut router = InputRouter::new();
    let body_view = bodies(&tree);
    assert_eq!(body_view.len(), 2);

    router.focus_node(&mut tree, Some(body_view[0]));
    router.move_focus(&mut tree, FocusDirection::Next);
    assert_eq!(
        router.focus().focused(),
        Some(body_view[1]),
        "text_area must be a single Tab stop, and it must be possible to leave it"
    );
}

// ---------------------------------------------------------------------------
// Height: fixed and auto-grow
// ---------------------------------------------------------------------------

#[test]
fn a_fixed_height_does_not_grow_with_the_content() {
    let f = fonts();
    let t = theme();
    let mut u = Test::new(text_area_in(&f, &t, "").rows(3));
    let initial = u.height();
    u.focus();
    for _ in 0..10 {
        u.name(NamedKey::Enter, Modifiers::NONE);
    }
    assert_eq!(u.height(), initial, "rows() is a fixed height");
    // The content is taller than the box, so the scroll view really can scroll.
    assert!(u.scroll().can_scroll());
}

#[test]
fn auto_grow_grows_with_the_content_and_stops_at_the_limit() {
    let f = fonts();
    let t = theme();
    let mut u = Test::new(text_area_in(&f, &t, "").auto_grow(2, 5));
    let small = u.height();
    u.focus();

    u.name(NamedKey::Enter, Modifiers::NONE);
    u.name(NamedKey::Enter, Modifiers::NONE);
    let medium = u.height();
    assert!(medium > small, "the box must grow: {small} -> {medium}");

    // Past the maximum it stops growing and starts scrolling instead.
    for _ in 0..10 {
        u.name(NamedKey::Enter, Modifiers::NONE);
    }
    let large = u.height();
    assert!(large > medium);
    assert!(
        large <= u.body_view().lines().len() as f32 * 100.0,
        "sanity: the height does not explode"
    );
    let (_, max) = text_area_in(&f, &t, "").auto_grow(2, 5).height_range();
    assert!(
        (large - max).abs() < 0.5,
        "height {large} must stop at the limit {max}"
    );
    assert!(u.scroll().can_scroll());
}

#[test]
fn auto_grow_shrinks_again_when_content_is_deleted() {
    let f = fonts();
    let t = theme();
    let mut u = Test::new(text_area_in(&f, &t, "one\ntwo\nthree\nfour\nfive").auto_grow(1, 8));
    let large = u.height();
    u.focus();
    u.button(KeyCode::Character('a'), Modifiers::COMMAND);
    u.name(NamedKey::Backspace, Modifiers::NONE);
    assert_eq!(u.text(), "");
    assert!(
        u.height() < large,
        "the box must shrink back: {large} -> {}",
        u.height()
    );
}

// ---------------------------------------------------------------------------
// Scrolling the caret into view
// ---------------------------------------------------------------------------

#[test]
fn a_caret_that_leaves_the_view_pulls_the_scroll_back() {
    let f = fonts();
    let t = theme();
    let mut u = Test::new(text_area_in(&f, &t, "").rows(3));
    u.focus();
    for i in 0..20 {
        u.type_text(&format!("row{i}"));
        u.name(NamedKey::Enter, Modifiers::NONE);
    }
    // The sync pass runs inside the frame cycle, not inside the event.
    for _ in 0..40 {
        u.box_frame(16);
    }
    assert!(
        u.scroll().offset() > 0.0,
        "the caret on line 20 must scroll the content"
    );

    // Back to the top of the document, and the scroll follows.
    u.name(NamedKey::Home, Modifiers::COMMAND);
    for _ in 0..400 {
        u.box_frame(16);
        if !crate::is_animating(&u.tree) {
            break;
        }
    }
    // Back at the very top: what is left is the few points of padding the
    // reveal deliberately keeps around the caret.
    assert!(
        u.scroll().offset() < 8.0,
        "a caret back at the start must scroll back: {}",
        u.scroll().offset()
    );
}

// ---------------------------------------------------------------------------
// Gutter and placeholder
// ---------------------------------------------------------------------------

#[test]
fn line_numbers_reserve_space_and_draw_one_number_per_source_line() {
    let f = fonts();
    let t = theme();
    let without = Test::new(text_area_in(&f, &t, FOUR_ROWS));
    let mut with = Test::new(text_area_in(&f, &t, FOUR_ROWS).line_numbers(true));
    assert_eq!(without.body_view().gutter_width(), 0.0);
    assert!(with.body_view().gutter_width() > 0.0);

    // One run for the text plus one per source line.
    assert_eq!(with.glyph_runs(), 5, "four line numbers + one text run");
}

#[test]
fn a_wrapped_line_gets_no_number_of_its_own() {
    let f = fonts();
    let t = theme();
    let length = "a sentence that is so very long that it has to be wrapped several times";
    let mut u = Test::new(text_area_in(&f, &t, length).line_numbers(true));
    assert!(u.body_view().lines().len() > 1, "must wrap");
    assert_eq!(
        u.glyph_runs(),
        2,
        "one paragraph = one number, even when wrapped into several lines"
    );
}

#[test]
fn the_placeholder_shows_when_empty_and_goes_away_on_typing() {
    let f = fonts();
    let t = theme();
    let mut u = Test::new(text_area_in(&f, &t, "").placeholder("Write a note"));
    assert!(u.body_view().shows_placeholder());
    u.focus();
    u.type_text("a");
    assert!(!u.body_view().shows_placeholder());
    u.name(NamedKey::Backspace, Modifiers::NONE);
    assert!(u.body_view().shows_placeholder());
}

// ---------------------------------------------------------------------------
// IME
// ---------------------------------------------------------------------------

#[test]
fn the_ime_preedit_is_visible_but_has_not_reached_the_app() {
    let f = fonts();
    let t = theme();
    let notes = Notes::default();
    let mut u = Test::new(text_area_in(&f, &t, "").on_change(notes.record()));
    u.focus();
    u.ime(ImeEvent::Enabled);
    u.ime(ImeEvent::Preedit {
        text: "にほn".into(),
        cursor: None,
    });
    assert!(u.body_view().is_composing());
    assert_eq!(u.text(), "", "the composition is not content yet");
    assert_eq!(
        notes.count(),
        0,
        "the app does not receive half-finished letters"
    );
    assert!(
        !u.body_view().preedit_rects().is_empty(),
        "the preedit is underlined"
    );

    // The normal key path is held back during composition.
    u.name(NamedKey::Enter, Modifiers::NONE);
    assert_eq!(u.text(), "", "Enter during a composition is not a new line");

    u.ime(ImeEvent::Commit("日本".into()));
    assert_eq!(u.text(), "日本");
    assert_eq!(notes.last().as_deref(), Some("日本"));
}

// ---------------------------------------------------------------------------
// Disabled / read-only
// ---------------------------------------------------------------------------

#[test]
fn read_only_can_be_selected_but_not_changed() {
    let f = fonts();
    let t = theme();
    let mut u = Test::new(text_area_in(&f, &t, FOUR_ROWS).read_only(true));
    u.focus();
    u.type_text("x");
    u.name(NamedKey::Enter, Modifiers::NONE);
    u.name(NamedKey::Backspace, Modifiers::NONE);
    assert_eq!(u.text(), FOUR_ROWS);

    u.button(KeyCode::Character('a'), Modifiers::COMMAND);
    assert!(
        !u.body_view().selection().is_collapsed(),
        "selecting is still allowed"
    );
}

#[test]
fn a_disabled_field_takes_no_focus_but_is_still_announced() {
    let f = fonts();
    let t = theme();
    let mut u = Test::new(
        text_area_in(&f, &t, "content")
            .disabled(true)
            .label("Notes"),
    );
    u.focus();
    u.type_text("x");
    assert_eq!(u.text(), "content");

    let tree = u.tree.access_tree(None);
    let e = tree.find_label("Notes").expect("is still announced");
    assert!(e.node.disabled);
    assert!(!e.node.actions.contains(AccessActions::FOCUS));
}

// ---------------------------------------------------------------------------
// Accessibility
// ---------------------------------------------------------------------------

#[test]
fn the_a11y_node_has_the_multiline_role_and_reports_the_caret() {
    let f = fonts();
    let t = theme();
    let mut u = Test::new(text_area_in(&f, &t, FOUR_ROWS).label("Notes"));
    u.focus();
    u.name(NamedKey::Home, Modifiers::COMMAND);
    for _ in 0..2 {
        u.name(NamedKey::ArrowRight, Modifiers::SHIFT);
    }

    let tree = u.tree.access_tree(Some(u.id));
    let e = tree
        .find_label("Notes")
        .expect("the field must be announced");
    assert_eq!(e.node.role, AccessRole::MultilineTextInput);
    assert_eq!(e.node.value.as_deref(), Some(FOUR_ROWS));
    assert!(e.node.actions.contains(AccessActions::SET_VALUE));
    let s = e.node.text_selection.expect("the caret must be reported");
    assert_eq!(s.anchor, 0);
    assert_eq!(s.focus, 2, "the first two characters are selected");

    // The scroll container around it advertises SCROLL on its own.
    let scroll = tree
        .entries()
        .iter()
        .find(|e| e.node.role == AccessRole::ScrollView);
    assert!(
        scroll.is_some(),
        "the scroll container must be announced too"
    );
}

#[test]
fn the_caret_is_reported_in_characters_not_bytes() {
    let f = fonts();
    let t = theme();
    // "日本" is two characters but six bytes: a screen reader counts the
    // former.
    let mut u = Test::new(text_area_in(&f, &t, "日本").label("Notes"));
    u.focus();
    let tree = u.tree.access_tree(Some(u.id));
    let s = tree
        .find_label("Notes")
        .and_then(|e| e.node.text_selection)
        .expect("caret");
    assert_eq!(s.focus, 2, "two characters, not six bytes");
}

#[test]
fn assistive_technology_can_replace_the_content_through_set_value() {
    use silka_core::access::{AccessAction, AccessActionRequest};

    let f = fonts();
    let t = theme();
    let notes = Notes::default();
    let mut u = Test::new(text_area_in(&f, &t, "old").on_change(notes.record()));
    let request = AccessActionRequest {
        target: u.id,
        action: AccessAction::SetValue,
        value: Some("dictated".into()),
    };
    assert!(apply_access_action(&mut u.tree, &request));
    assert_eq!(u.text(), "dictated");
    assert_eq!(notes.last().as_deref(), Some("dictated"));
}

// ---------------------------------------------------------------------------
// Tokens, presets, motion
// ---------------------------------------------------------------------------

#[test]
fn background_and_corners_come_from_tokens_in_both_presets() {
    let f = fonts();
    for preset in [Preset::Cupertino, Preset::Tailwind] {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let t = Theme::new(preset, appearance);
            let mut u = Test::new(text_area_in(&f, &t, "content"));
            let s = u.scene();
            let quad = s
                .commands()
                .iter()
                .find_map(|c| match c {
                    Command::Quad(q) => Some(q.clone()),
                    _ => None,
                })
                .expect("the frame must draw a background");
            assert_eq!(quad.background, t.color.surface);
            assert_eq!(
                quad.corners.style, t.radius.style,
                "the corner shape follows the preset, not a constant"
            );
        }
    }
}

#[test]
fn the_focus_ring_grows_on_a_spring_and_then_the_tree_goes_idle() {
    let f = fonts();
    let t = theme();
    let mut u = Test::new(text_area_in(&f, &t, "content"));
    u.focus();

    let frame_box = u.frame_box();
    let initial = u
        .tree
        .node_ref::<TextAreaFrame>(frame_box)
        .unwrap()
        .focus_progress();
    assert_eq!(
        initial, 0.0,
        "the ring starts from zero, it does not pop in"
    );

    u.box_frame(16);
    let after = u
        .tree
        .node_ref::<TextAreaFrame>(frame_box)
        .unwrap()
        .focus_progress();
    assert!(after > 0.0 && after < 1.0, "the ring must move: {after}");

    for _ in 0..400 {
        u.box_frame(8);
        if !is_animating(&u.tree) {
            break;
        }
    }
    assert!(!is_animating(&u.tree), "the transition never settles");
    assert!(
        u.tree
            .node_ref::<TextAreaFrame>(frame_box)
            .unwrap()
            .focus_progress()
            > 0.99
    );
}

#[test]
fn reduced_motion_reaches_the_target_without_bouncing() {
    let f = fonts();
    let t = theme();
    let mut u = Test::new(text_area_in(&f, &t, "content"));
    u.focus();
    let frame_box = u.frame_box();
    let mut tallest: f32 = 0.0;
    for _ in 0..400 {
        let tick = Tick::manual(Duration::from_millis(16), Motion::Reduced);
        crate::advance(&mut u.tree, &tick);
        let p = u
            .tree
            .node_ref::<TextAreaFrame>(frame_box)
            .unwrap()
            .focus_progress();
        tallest = tallest.max(p);
        if !is_animating(&u.tree) {
            break;
        }
    }
    assert!(!is_animating(&u.tree), "the transition never settles");
    assert!(
        tallest <= 1.0 + f32::EPSILON,
        "reduced-motion drops the bounce, but the ring overshot its destination: {tallest}"
    );
    assert!(
        u.tree
            .node_ref::<TextAreaFrame>(frame_box)
            .unwrap()
            .focus_progress()
            > 0.99,
        "the ring still arrives — reduced-motion removes the journey, not the destination"
    );
}

#[test]
fn settle_finishes_every_transition_at_once() {
    let f = fonts();
    let t = theme();
    let mut u = Test::new(text_area_in(&f, &t, "content"));
    u.focus();
    crate::settle(&mut u.tree);
    assert!(!is_animating(&u.tree));
}

// ---------------------------------------------------------------------------
// The controlled-component rule
// ---------------------------------------------------------------------------

#[test]
fn a_rebuild_with_the_same_props_value_does_not_throw_the_caret_back() {
    let f = fonts();
    let t = theme();
    let mut u = Test::new(text_area_in(&f, &t, ""));
    u.focus();
    u.type_text("good");
    u.name(NamedKey::Home, Modifiers::NONE);

    // The app rebuilds for an unrelated reason: the props still say "" because
    // this area is uncontrolled.
    reconcile(&mut u.tree, View::from(text_area_in(&f, &t, "")));
    u.lay_out();
    assert_eq!(
        u.text(),
        "good",
        "content must not be overwritten by identical props"
    );
    assert_eq!(
        u.body_view().selection().focus,
        0,
        "the caret is not thrown"
    );
    assert!(
        u.tree
            .node_ref::<TextAreaFrame>(u.frame_box())
            .is_some_and(|b| b.focus_progress() >= 0.0),
        "the frame survives across rebuilds"
    );
}

#[test]
fn a_new_value_from_the_app_still_overwrites_the_content() {
    let f = fonts();
    let t = theme();
    let mut u = Test::new(text_area_in(&f, &t, "old"));
    reconcile(&mut u.tree, View::from(text_area_in(&f, &t, "brand\nnew")));
    u.lay_out();
    assert_eq!(u.text(), "brand\nnew");
    assert_eq!(u.body_view().lines().len(), 2);
}
