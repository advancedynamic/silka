//! `wysiwyg` tests — driven **through the input layer**, never by poking at
//! internal methods.
//!
//! The reasoning is `text_field`'s and `text_area`'s: what has to be proven is
//! not "this function returns that value" but "a user who types, clicks, or
//! presses ⌘B gets the right result". The purely model-level rules are already
//! covered where they live ([`super::document`], [`super::history`],
//! [`super::editor`]), and the line breaker in [`super::layout`]; what is
//! tested here is the widget: the keymap, the toolbar seam, the caret geometry
//! over styled runs, and the accessibility node.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use silka_core::access::{AccessActionRequest, AccessActions, AccessRole};
use silka_core::input::{
    Event, ImeEvent, InputRouter, KeyCode, KeyEvent, Modifiers, NamedKey, PointerButton,
    PointerEvent, PointerPhase, Response,
};
use silka_core::tree::{BoxConstraints, NodeId, RenderTree};
use silka_core::view::{reconcile, View};
use silka_paint::{Point, Size};
use silka_theme::{Appearance, Preset, Theme};

use super::*;
use crate::fonts::Fonts;

const SPACE: Size = Size::new(420.0, 320.0);

fn fonts() -> Fonts {
    Fonts::bundled_only()
}

fn theme() -> Theme {
    Theme::cupertino(Appearance::Dark)
}

fn script() -> Document {
    Document::from_blocks(vec![
        Block::plain(BlockKind::Heading1, "Title"),
        Block::plain(BlockKind::Paragraph, "good earth"),
        Block::plain(BlockKind::Bullet, "first point"),
    ])
}

/// One editor inside a tree, wired up to an input router.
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
        let id = first(&tree).expect("the wysiwyg body must be in the tree");
        let mut test = Self {
            tree,
            router: InputRouter::new(),
            id,
            clock: Duration::ZERO,
        };
        test.focus();
        test
    }

    fn with(doc: Document) -> Self {
        let f = fonts();
        let t = theme();
        Self::new(wysiwyg_in(&f, &t, doc).label("Draft").rows(8))
    }

    fn body_view(&self) -> &WysiwygBody {
        self.tree.node_ref::<WysiwygBody>(self.id).expect("body")
    }

    fn document(&self) -> Document {
        self.body_view().document().clone()
    }

    fn lay_out(&mut self) {
        self.tree.layout(BoxConstraints::loose(SPACE));
    }

    fn in_sync(&mut self) {
        sync(&mut self.tree);
        self.lay_out();
    }

    fn forward(&mut self, ms: u64) -> Duration {
        self.clock += Duration::from_millis(ms);
        self.clock
    }

    fn focus(&mut self) -> Response {
        let id = self.id;
        let r = self.router.focus_node(&mut self.tree, Some(id));
        self.lay_out();
        r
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

    fn command(&mut self, c: char, modifiers: Modifiers) -> Response {
        self.button(KeyCode::Character(c), modifiers)
    }

    fn ime(&mut self, e: ImeEvent) -> Response {
        let r = self.router.dispatch(&mut self.tree, &Event::Ime(e));
        self.lay_out();
        r
    }

    /// One full press/release at `point`, `ms` after the previous event.
    ///
    /// The click **count** is the router's to decide (`ClickConfig`), never the
    /// test's: a double click is two presses close together in time and space,
    /// which is exactly what a user does.
    fn click(&mut self, point: Point, ms: u64) {
        for phase in [PointerPhase::Down, PointerPhase::Up] {
            let t = self.forward(if phase == PointerPhase::Down { ms } else { 10 });
            let e = PointerEvent::new(phase, point, t).button(PointerButton::Primary);
            self.router.dispatch(&mut self.tree, &Event::Pointer(e));
        }
        self.lay_out();
    }

    fn press_inside(&mut self, point: Point) {
        self.click(point, 600);
    }

    /// The caret rectangle in the body's own coordinates.
    fn caret(&self) -> silka_paint::Rect {
        self.body_view().caret_rect()
    }
}

// ---------------------------------------------------------------------------
// Typing, structure, and undo
// ---------------------------------------------------------------------------

#[test]
fn typing_goes_into_the_block_that_holds_the_caret() {
    let mut u = Test::with(script());
    u.type_text("X");
    assert_eq!(u.document().block(0).text(), "XTitle");
    assert_eq!(
        u.document().block(0).kind,
        BlockKind::Heading1,
        "typing must not change the block kind"
    );
}

#[test]
fn enter_splits_a_block_and_a_list_stays_a_list() {
    let mut u = Test::with(script());
    // End of the bullet, then Return: the new block is a bullet too.
    u.name(NamedKey::ArrowDown, Modifiers::COMMAND);
    u.name(NamedKey::Enter, Modifiers::NONE);
    let d = u.document();
    assert_eq!(d.block_count(), 4);
    assert_eq!(d.block(3).kind, BlockKind::Bullet, "the list continues");

    // Return again in the now-empty bullet leaves the list.
    u.name(NamedKey::Enter, Modifiers::NONE);
    assert_eq!(u.document().block(3).kind, BlockKind::Paragraph);
}

#[test]
fn undo_restores_the_block_structure_not_just_the_text() {
    let mut u = Test::with(script());
    // Select from inside the heading to inside the bullet, then type over it.
    u.name(NamedKey::ArrowRight, Modifiers::NONE);
    for _ in 0..2 {
        u.name(NamedKey::ArrowDown, Modifiers::SHIFT);
    }
    u.type_text("X");
    assert!(
        u.document().block_count() < 3,
        "the selection across blocks is deleted"
    );

    u.command('z', Modifiers::COMMAND);
    let d = u.document();
    assert_eq!(d.block_count(), 3, "undo restores three blocks");
    assert_eq!(d.block(0).kind, BlockKind::Heading1);
    assert_eq!(d.block(2).kind, BlockKind::Bullet);
    assert_eq!(d.block(2).text(), "first point");
}

#[test]
fn continuous_typing_is_undone_as_one_step() {
    let mut u = Test::with(Document::new());
    u.type_text("good");
    assert_eq!(u.document().block(0).text(), "good");
    u.command('z', Modifiers::COMMAND);
    assert_eq!(u.document().block(0).text(), "", "one word = one ⌘Z");
    u.command('z', Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(u.document().block(0).text(), "good", "⇧⌘Z repeats it");
}

// ---------------------------------------------------------------------------
// Styling
// ---------------------------------------------------------------------------

#[test]
fn bolding_part_of_a_selection_splits_the_style_span() {
    let mut u = Test::with(Document::from_blocks(vec![Block::plain(
        BlockKind::Paragraph,
        "good earth",
    )]));
    // Select "good" with ⇧→ four times, then ⌘B.
    for _ in 0..4 {
        u.name(NamedKey::ArrowRight, Modifiers::SHIFT);
    }
    u.command('b', Modifiers::COMMAND);

    let d = u.document();
    let spans = &d.block(0).spans;
    assert_eq!(spans.len(), 2, "a partial style splits one span in two");
    assert_eq!(spans[0].text, "good");
    assert!(spans[0].style.marks.contains(Marks::BOLD));
    assert_eq!(spans[1].text, " earth");
    assert!(!spans[1].style.marks.contains(Marks::BOLD));
    assert_eq!(d.block(0).text(), "good earth", "the text is unchanged");
}

#[test]
fn typing_inside_a_link_does_not_extend_the_link() {
    let doc = Document::from_blocks(vec![Block::new(
        BlockKind::Paragraph,
        vec![Span::new("silka", InlineStyle::link("https://silka.dev"))],
    )]);
    let mut u = Test::with(doc);
    for _ in 0..3 {
        u.name(NamedKey::ArrowRight, Modifiers::NONE);
    }
    u.type_text("XY");

    let d = u.document();
    assert_eq!(d.block(0).text(), "silXYka");
    let linked: String = d
        .block(0)
        .spans
        .iter()
        .filter(|s| s.style.is_link())
        .map(|s| s.text.clone())
        .collect();
    assert_eq!(
        linked, "silka",
        "the new text does not become part of the link"
    );
}

#[test]
fn toolbar_commands_are_served_on_the_next_frame_sync() {
    let mut u = Test::with(Document::from_blocks(vec![Block::plain(
        BlockKind::Paragraph,
        "one",
    )]));
    let handle = u.body_view().handle().clone();
    u.command('a', Modifiers::COMMAND);
    handle.post(EditorCommand::ToggleMark(Marks::ITALIC));
    handle.post(EditorCommand::SetBlockKind(BlockKind::Quote));
    // Nothing has happened yet: commands are queued, never applied on the spot.
    assert!(!u.document().block(0).spans[0]
        .style
        .marks
        .contains(Marks::ITALIC));

    u.in_sync();
    let d = u.document();
    assert!(d.block(0).spans[0].style.marks.contains(Marks::ITALIC));
    assert_eq!(d.block(0).kind, BlockKind::Quote);
}

#[test]
fn the_toolbar_state_reflects_the_style_at_the_caret() {
    let doc = Document::from_blocks(vec![Block::new(
        BlockKind::Heading2,
        vec![
            Span::plain("plain "),
            Span::new("thick", InlineStyle::with_marks(Marks::BOLD)),
        ],
    )]);
    let visible = Rc::new(RefCell::new(EditorSnapshot::default()));
    let copy_of = visible.clone();
    let f = fonts();
    let t = theme();
    let mut u = Test::new(
        wysiwyg_in(&f, &t, doc)
            .label("Draft")
            .rows(6)
            .on_state(move |s| *copy_of.borrow_mut() = s.clone()),
    );

    // Caret at the very start: plain text, and the block is a heading.
    u.name(NamedKey::Home, Modifiers::NONE);
    assert!(!visible.borrow().marks.contains(Marks::BOLD));
    assert_eq!(visible.borrow().kind, Some(BlockKind::Heading2));

    // Walk into the bold run: the toolbar lights up without anyone asking.
    u.name(NamedKey::End, Modifiers::NONE);
    assert!(
        visible.borrow().marks.contains(Marks::BOLD),
        "the bold button must be on when the caret is in bold text"
    );
}

#[test]
fn command_k_requests_the_link_dialog_instead_of_making_the_link() {
    let requested = Rc::new(RefCell::new(0u32));
    let count_up = requested.clone();
    let f = fonts();
    let t = theme();
    let mut u = Test::new(
        wysiwyg_in(&f, &t, Document::from_plain("good"))
            .label("Draft")
            .rows(6)
            .on_link(move || *count_up.borrow_mut() += 1),
    );
    u.command('a', Modifiers::COMMAND);
    u.command('k', Modifiers::COMMAND);
    assert_eq!(*requested.borrow(), 1, "⌘K asks the app to open the dialog");
    assert_eq!(
        u.document(),
        Document::from_plain("good"),
        "⌘K by itself has not changed anything yet"
    );

    // The dialog answers by posting the address it collected.
    let handle = u.body_view().handle().clone();
    handle.post(EditorCommand::SetLink(Some("https://silka.dev".into())));
    u.in_sync();
    assert_eq!(
        u.document().block(0).spans[0].style.link.as_deref(),
        Some("https://silka.dev")
    );

    // And a second ⌘K on the same anchor edits that link rather than nesting a
    // new one inside it.
    handle.post(EditorCommand::SetLink(None));
    u.in_sync();
    assert!(!u.document().block(0).spans[0].style.is_link());
}

#[test]
fn control_shortcuts_work_like_command() {
    let mut u = Test::with(Document::from_plain("good"));
    u.command('a', Modifiers::CONTROL);
    u.command('i', Modifiers::CONTROL);
    assert!(
        u.document().block(0).spans[0]
            .style
            .marks
            .contains(Marks::ITALIC),
        "Ctrl+I must equal ⌘I on platforms without a Command key"
    );
}

// ---------------------------------------------------------------------------
// Geometry, IME, clipboard
// ---------------------------------------------------------------------------

#[test]
fn a_click_places_the_caret_in_the_clicked_block() {
    let mut u = Test::with(script());
    let initial_caret = u.caret();
    // Click well below the first block: the caret must leave the heading.
    u.press_inside(Point::new(20.0, initial_caret.max_y() + 40.0));
    assert!(
        u.body_view().selection().focus.block > 0,
        "a click below the title must move to another block"
    );
}

#[test]
fn a_double_click_selects_a_word_and_a_triple_click_the_block() {
    let mut u = Test::with(script());
    // Walk the caret into the middle of "good earth", then click exactly where
    // it stands: the geometry under test is the widget's own, so the test must
    // not guess at coordinates.
    u.name(NamedKey::ArrowDown, Modifiers::NONE);
    for _ in 0..2 {
        u.name(NamedKey::ArrowRight, Modifiers::NONE);
    }
    let point = u.caret().center();
    u.press_inside(point);
    u.click(point, 80);
    let cell = u.body_view().selection();
    assert!(!cell.is_collapsed(), "a double click selects one word");
    let r = cell.range();
    assert_eq!(r.start.block, r.end.block);

    u.click(point, 80);
    let cell = u.body_view().selection();
    let block = cell.focus.block;
    assert_eq!(cell.range().start.offset, 0);
    assert_eq!(cell.range().end.offset, u.document().block(block).len());
}

#[test]
fn the_caret_moves_right_when_travelling_through_styled_text() {
    let doc = Document::from_blocks(vec![Block::new(
        BlockKind::Paragraph,
        vec![
            Span::new("thick", InlineStyle::with_marks(Marks::BOLD)),
            Span::plain(" plain"),
        ],
    )]);
    let mut u = Test::with(doc);
    let initial = u.caret().origin.x;
    for _ in 0..5 {
        u.name(NamedKey::ArrowRight, Modifiers::NONE);
    }
    let after_bold = u.caret().origin.x;
    assert!(
        after_bold > initial,
        "the caret must move past the bold span: {initial} -> {after_bold}"
    );
}

#[test]
fn an_ime_preedit_inside_styled_text_has_not_reached_the_document() {
    let doc = Document::from_blocks(vec![Block::new(
        BlockKind::Paragraph,
        vec![Span::new("thick", InlineStyle::with_marks(Marks::BOLD))],
    )]);
    let mut u = Test::with(doc);
    for _ in 0..3 {
        u.name(NamedKey::ArrowRight, Modifiers::NONE);
    }
    u.ime(ImeEvent::Enabled);
    u.ime(ImeEvent::Preedit {
        text: "にほn".into(),
        cursor: None,
    });
    assert_eq!(
        u.document().block(0).text(),
        "thick",
        "the composition is not content yet"
    );
    assert!(u.body_view().is_composing());

    u.ime(ImeEvent::Commit("日本".into()));
    let d = u.document();
    assert_eq!(d.block(0).text(), "thi日本ck");
    assert!(
        d.block(0)
            .spans
            .iter()
            .all(|s| s.style.marks.contains(Marks::BOLD)),
        "committed text inherits the style around it: {:?}",
        d.block(0).spans
    );
}

#[test]
fn copy_produces_two_flavours_and_the_rich_one_can_be_pasted_back() {
    let copied = Rc::new(RefCell::new(Clipping::default()));
    let copy_of = copied.clone();
    let f = fonts();
    let t = theme();
    let doc = Document::from_blocks(vec![
        Block::plain(BlockKind::Heading1, "Title"),
        Block::new(
            BlockKind::Bullet,
            vec![Span::new("point", InlineStyle::with_marks(Marks::BOLD))],
        ),
    ]);
    let mut u = Test::new(
        wysiwyg_in(&f, &t, doc)
            .label("Draft")
            .rows(8)
            .on_copy(move |c| *copy_of.borrow_mut() = c.clone()),
    );

    u.command('a', Modifiers::COMMAND);
    u.command('c', Modifiers::COMMAND);
    let c = copied.borrow().clone();
    assert_eq!(c.plain, "Title\n• point", "outside the app: plain text");

    let piece = decode(&c.rich).expect("the rich flavour must be the internal format");
    assert_eq!(piece.pieces.len(), 2);
    assert_eq!(piece.pieces[1].kind, BlockKind::Bullet);
    assert!(piece.pieces[1].spans[0].style.marks.contains(Marks::BOLD));

    // Paste it back at the end: the styles and the block kinds survive.
    u.name(NamedKey::ArrowDown, Modifiers::COMMAND);
    let handle = u.body_view().handle().clone();
    handle.post(EditorCommand::InsertFragment(piece));
    u.in_sync();
    let d = u.document();
    assert_eq!(d.block_count(), 3);
    assert_eq!(d.block(2).kind, BlockKind::Bullet);
    assert!(d.block(2).spans[0].style.marks.contains(Marks::BOLD));
}

// ---------------------------------------------------------------------------
// Definition of Done
// ---------------------------------------------------------------------------

#[test]
fn the_a11y_node_reports_multiline_role_caret_and_selection() {
    let mut u = Test::with(script());
    u.command('a', Modifiers::COMMAND);

    let mut node = silka_core::access::AccessNode::default();
    u.body_view().access(&mut node);
    assert_eq!(node.role, AccessRole::MultilineTextInput);
    assert_eq!(node.label.as_deref(), Some("Draft"));
    assert_eq!(
        node.value.as_deref(),
        Some("Title\ngood earth\nfirst point")
    );
    let cell = node.text_selection.expect("the caret must be reported");
    assert_eq!(cell.anchor, 0);
    assert_eq!(
        cell.focus,
        "Title\ngood earth\nfirst point".chars().count(),
        "the ⌘A selection covers the whole document"
    );
    assert!(node.actions.contains(AccessActions::SET_VALUE));
}

#[test]
fn dictation_replaces_the_content_through_the_set_value_action() {
    let mut u = Test::with(script());
    let id = u.id;
    let request = AccessActionRequest {
        target: id,
        action: silka_core::access::AccessAction::SetValue,
        value: Some("row one\nrow two".into()),
    };
    assert!(apply_access_action(&mut u.tree, &request));
    let d = u.document();
    assert_eq!(d.block_count(), 2);
    assert_eq!(d.block(1).text(), "row two");
}

#[test]
fn a_read_only_editor_can_be_read_but_not_changed() {
    let f = fonts();
    let t = theme();
    let mut u = Test::new(
        wysiwyg_in(&f, &t, script())
            .label("Draft")
            .rows(6)
            .read_only(true),
    );
    u.type_text("x");
    u.command('b', Modifiers::COMMAND);
    u.in_sync();
    assert_eq!(u.document(), script(), "read-only must not change");

    let mut node = silka_core::access::AccessNode::default();
    u.body_view().access(&mut node);
    assert!(!node.actions.contains(AccessActions::SET_VALUE));
}

#[test]
fn tab_leaves_the_editor_instead_of_being_swallowed() {
    let mut u = Test::with(script());
    u.name(NamedKey::Tab, Modifiers::NONE);
    // The editor does not swallow Tab: no tab character lands in the document,
    // and focus is handed to the navigation layer. A text box that eats Tab is
    // a keyboard trap (`KOMPONEN.md` DoD, §3.8).
    assert_eq!(u.document(), script(), "Tab must not become content");
}

#[test]
fn correct_in_both_presets_and_both_modes() {
    let f = fonts();
    for preset in [Preset::Cupertino, Preset::Tailwind] {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let t = Theme::new(preset, appearance);
            let style = EditorStyle::from_theme(&t);
            assert_eq!(style.text, t.color.label);
            assert_eq!(style.link, t.color.accent);
            assert_eq!(style.code_corners, t.corners(t.radius.sm));
            let mut u = Test::new(wysiwyg_in(&f, &t, script()).label("Draft").rows(6));
            u.type_text("x");
            assert_eq!(u.document().block(0).text(), "xTitle");
        }
    }
}

#[test]
fn the_editor_grows_with_its_content_up_to_the_limit() {
    let f = fonts();
    let t = theme();
    let e = wysiwyg_in(&f, &t, Document::new()).auto_grow(2, 6);
    let (min, max) = e.height_range();
    assert!(min < max, "auto_grow has a range: {min}..{max}");
    assert!(min >= crate::button::MIN_HIT_TARGET, "still touchable");
}

// ---------------------------------------------------------------------------
// The incremental block layout
// ---------------------------------------------------------------------------

/// The layout cache ([`layout::rebuild`]) is what makes a long note typable at
/// all — before it, one keystroke re-shaped every block in the document — so it
/// gets its own tests rather than riding on the widget's.
mod incremental_layout {
    use super::*;
    use crate::wysiwyg::layout::{block_key, rebuild, BlockInput, DocLayout, EditorStyle};
    use silka_paint::{Point, Rect};

    /// The blocks a test document is made of.
    fn block(text: &[(BlockKind, &str)]) -> Vec<Block> {
        text.iter()
            .map(|(kind, t)| Block::plain(*kind, *t))
            .collect()
    }

    /// Lay out `blocks`, reusing `previous` when there is one.
    fn arrange(blocks: &[Block], previous: Option<DocLayout>) -> DocLayout {
        let f = fonts();
        let style = EditorStyle::from_theme(&theme());
        let input: Vec<BlockInput<'_>> = blocks
            .iter()
            .enumerate()
            .map(|(i, b)| BlockInput {
                kind: b.kind,
                spans: &b.spans,
                number: if b.kind == BlockKind::Numbered {
                    i + 1
                } else {
                    1
                },
            })
            .collect();
        f.with(|m| {
            rebuild(
                m,
                &input,
                &style,
                320.0,
                false,
                Point::new(8.0, 6.0),
                previous,
            )
        })
    }

    /// Every glyph rectangle of a laid-out document, in order.
    fn glyph_box(l: &DocLayout) -> Vec<Rect> {
        let mut out = Vec::new();
        for b in &l.blocks {
            if let Some(m) = &b.marker {
                out.extend(m.run.glyphs.iter().map(|g| g.bounds));
            }
            for row in &b.lines {
                for seg in &row.segments {
                    out.extend(seg.run.glyphs.iter().map(|g| g.bounds));
                }
            }
        }
        out
    }

    #[test]
    fn the_block_key_covers_everything_the_shaper_reads() {
        let plain = Block::plain(BlockKind::Paragraph, "good");
        let bold = Block::new(
            BlockKind::Paragraph,
            vec![Span::new("good", InlineStyle::with_marks(Marks::BOLD))],
        );
        let link = Block::new(
            BlockKind::Paragraph,
            vec![Span::new("good", InlineStyle::link("https://a"))],
        );
        let title = Block::plain(BlockKind::Heading1, "good");

        let key = |b: &Block, number: usize, inactive: bool| {
            block_key(
                &BlockInput {
                    kind: b.kind,
                    spans: &b.spans,
                    number,
                },
                inactive,
            )
        };

        // Same content, same key: that is what makes reuse safe.
        assert_eq!(key(&plain, 1, false), key(&plain.clone(), 1, false));
        // …and everything that changes a glyph changes the key.
        assert_ne!(key(&plain, 1, false), key(&bold, 1, false));
        assert_ne!(key(&plain, 1, false), key(&link, 1, false));
        assert_ne!(key(&plain, 1, false), key(&title, 1, false));
        assert_ne!(key(&plain, 1, false), key(&plain, 2, false));
        assert_ne!(key(&plain, 1, false), key(&plain, 1, true));

        // Span boundaries count too: ["ab","c"] is not ["a","bc"].
        let a = Block::new(
            BlockKind::Paragraph,
            vec![
                Span::new("ab", InlineStyle::with_marks(Marks::BOLD)),
                Span::plain("c"),
            ],
        );
        let b = Block::new(
            BlockKind::Paragraph,
            vec![
                Span::new("a", InlineStyle::with_marks(Marks::BOLD)),
                Span::plain("bc"),
            ],
        );
        assert_ne!(key(&a, 1, false), key(&b, 1, false));
    }

    #[test]
    fn inserting_a_block_above_does_not_misplace_glyphs() {
        // The whole point of matching blocks **by content** instead of by
        // index: inserting a paragraph at the top moves everything below it,
        // and the moved blocks must land exactly where a fresh layout would
        // have put them.
        let initial = block(&[
            (BlockKind::Paragraph, "one"),
            (BlockKind::Bullet, "two"),
            (BlockKind::Quote, "three"),
        ]);
        let previous = arrange(&initial, None);

        let mut after = vec![Block::plain(BlockKind::Heading1, "New title")];
        after.extend(initial.iter().cloned());

        let staged = arrange(&after, Some(previous));
        let from_zero = arrange(&after, None);

        assert_eq!(staged.size, from_zero.size);
        assert_eq!(glyph_box(&staged), glyph_box(&from_zero));
    }

    #[test]
    fn changing_one_block_does_not_damage_its_neighbours() {
        let initial = block(&[
            (BlockKind::Paragraph, "one"),
            (BlockKind::Paragraph, "two"),
            (BlockKind::Paragraph, "three"),
        ]);
        let previous = arrange(&initial, None);

        let mut after = initial.clone();
        after[1] = Block::plain(BlockKind::Paragraph, "two with an addition");

        let staged = arrange(&after, Some(previous));
        let from_zero = arrange(&after, None);
        assert_eq!(staged.size, from_zero.size);
        assert_eq!(glyph_box(&staged), glyph_box(&from_zero));
    }

    #[test]
    fn deleting_a_block_pulls_the_rest_up() {
        let initial = block(&[
            (BlockKind::Heading1, "Title"),
            (BlockKind::Paragraph, "one"),
            (BlockKind::Paragraph, "two"),
        ]);
        let previous = arrange(&initial, None);

        let after = vec![initial[0].clone(), initial[2].clone()];
        let staged = arrange(&after, Some(previous));
        let from_zero = arrange(&after, None);
        assert_eq!(staged.size, from_zero.size);
        assert_eq!(glyph_box(&staged), glyph_box(&from_zero));
    }

    #[test]
    fn identical_blocks_are_not_mixed_up() {
        // Two identical paragraphs share a key, so the cache has to hand out
        // each cached block **once** — handing the same one out twice would
        // draw one paragraph in two places and leave a hole.
        let initial = block(&[
            (BlockKind::Paragraph, "same"),
            (BlockKind::Paragraph, "same"),
            (BlockKind::Paragraph, "different"),
        ]);
        let previous = arrange(&initial, None);
        let staged = arrange(&initial, Some(previous));
        let from_zero = arrange(&initial, None);
        assert_eq!(glyph_box(&staged), glyph_box(&from_zero));
    }
}
