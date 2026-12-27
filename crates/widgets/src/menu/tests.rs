//! `menu` tests — no GPU, no system fonts, no window (§9.5).
//!
//! Two layers, deliberately kept apart:
//!
//! 1. **The rules** — [`MenuState::apply`] and the navigation helpers are pure
//!    functions, so every keyboard rule is checked as arithmetic.
//! 2. **The assembled component** — a real render tree, real layout, real input
//!    routing, and the real a11y tree, driven through the same frame cycle an
//!    application uses (`advance` → rebuild). That second layer is what catches
//!    the class of bug the first cannot: a rule that is right on paper and
//!    never reaches the screen (the lesson recorded in `notes/STATUS.md`).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use silka_core::access::{AccessActions, AccessRole, AccessToggled};
use silka_core::animation::{Motion, Tick};
use silka_core::input::{
    Event, InputRouter, KeyCode, KeyEvent, Modifiers, NamedKey, PointerButton, PointerEvent,
    PointerPhase,
};
use silka_core::signals::{Runtime, Signal};
use silka_core::tree::{BoxConstraints, NodeId, RenderTree};
use silka_core::view::{column, reconcile, View};
use silka_paint::{Point, Rect, Size};
use silka_theme::{Appearance, ControlToken, Preset, Theme};

use super::*;
use crate::overlay::{entries as overlay_entries, overlay_layer, OverlayEntry};
use crate::Fonts;

const SCREEN: Size = Size::new(720.0, 520.0);
const ONE_FRAME: Duration = Duration::from_millis(8);

fn theme() -> Theme {
    Theme::cupertino(Appearance::Dark)
}

/// The menu every test uses: two commands with shortcuts, a separator, a
/// checkable pair, a disabled row, and a submenu.
fn content() -> Vec<MenuEntry> {
    vec![
        item("zoom.in", "Zoom in")
            .shortcut(cmd(KeyCode::Character('+')))
            .into(),
        item("zoom.out", "Zoom out")
            .shortcut(cmd(KeyCode::Character('-')))
            .into(),
        separator(),
        item("view.grid", "Toggle grid").checkbox(true).into(),
        item("view.ruler", "Toggle ruler").checkbox(false).into(),
        item("view.export", "Export…").enabled(false).into(),
        item("view.sort", "Sort by")
            .submenu([
                item("sort.name", "Name").radio(true),
                item("sort.date", "Date").radio(false),
            ])
            .into(),
    ]
}

/// Index of each interesting row of the root level, named so the tests read
/// like sentences instead of like arithmetic.
const ZOOM_IN: usize = 0;
const ZOOM_OUT: usize = 1;
const DIVIDER: usize = 2;
const GRID: usize = 3;
const RULER: usize = 4;
const EXPORT: usize = 5;
const SORT_BY: usize = 6;

fn model() -> MenuModel {
    MenuModel::new(content())
}

// ---------------------------------------------------------------------------
// The rules — pure functions
// ---------------------------------------------------------------------------

#[test]
fn shortcuts_are_written_in_each_os_convention() {
    let s = shortcut(
        Modifiers::META.union(Modifiers::SHIFT),
        KeyCode::Character('s'),
    );
    // macOS: symbols, fixed order ⌃⌥⇧⌘, uppercase key, no separator.
    assert_eq!(s.display(ShortcutStyle::Symbols), "⇧⌘S");
    // Windows/Linux: words joined by `+`.
    assert_eq!(s.display(ShortcutStyle::Words), "Shift+Meta+S");

    let all = shortcut(
        Modifiers::CONTROL
            .union(Modifiers::ALT)
            .union(Modifiers::SHIFT)
            .union(Modifiers::META),
        KeyCode::Named(NamedKey::Enter),
    );
    assert_eq!(all.display(ShortcutStyle::Symbols), "⌃⌥⇧⌘↩");
    assert_eq!(
        all.display(ShortcutStyle::Words),
        "Ctrl+Alt+Shift+Meta+Enter"
    );

    // A key with no spelling prints nothing rather than a placeholder.
    let odd = shortcut(Modifiers::NONE, KeyCode::Unidentified);
    assert_eq!(odd.display(ShortcutStyle::Words), "");
}

#[test]
fn step_skips_separators_and_disabled_items() {
    let entries = content();
    // Down from the second command jumps **over** the separator.
    assert_eq!(step(&entries, Some(ZOOM_OUT), 1), Some(GRID));
    // Down from the last checkable jumps over the disabled export row.
    assert_eq!(step(&entries, Some(RULER), 1), Some(SORT_BY));
    // And back up again, still skipping it.
    assert_eq!(step(&entries, Some(SORT_BY), -1), Some(RULER));
    // Nothing highlighted: ↓ starts at the top, ↑ at the bottom.
    assert_eq!(step(&entries, None, 1), Some(ZOOM_IN));
    assert_eq!(step(&entries, None, -1), Some(SORT_BY));
    // The ends wrap, the way every native menu does.
    assert_eq!(step(&entries, Some(SORT_BY), 1), Some(ZOOM_IN));
    assert_eq!(step(&entries, Some(ZOOM_IN), -1), Some(SORT_BY));
    // A separator is never a landing place.
    assert_ne!(step(&entries, Some(ZOOM_OUT), 1), Some(DIVIDER));

    // A level with nothing selectable settles on nothing instead of spinning.
    let off = vec![separator(), item("x", "X").enabled(false).into()];
    assert_eq!(step(&off, None, 1), None);
    assert_eq!(step(&off, Some(0), -1), None);
}

#[test]
fn typing_a_letter_cycles_from_the_current_position() {
    let entries = content();
    // "t" matches both "Toggle …" rows; typing it twice walks through them.
    assert_eq!(typeahead(&entries, "t", None), Some(GRID));
    assert_eq!(typeahead(&entries, "t", Some(GRID)), Some(RULER));
    assert_eq!(typeahead(&entries, "t", Some(RULER)), Some(GRID));
    // A longer prefix refines what is highlighted instead of moving on.
    assert_eq!(typeahead(&entries, "toggle r", Some(GRID)), Some(RULER));
    // Case is irrelevant; a disabled row never matches.
    assert_eq!(typeahead(&entries, "ZOOM I", None), Some(ZOOM_IN));
    assert_eq!(typeahead(&entries, "export", None), None);
    assert_eq!(typeahead(&entries, "", None), None);
}

#[test]
fn path_walks_submenus_and_rejects_what_does_not_exist() {
    let m = model();
    assert_eq!(m.level(&[]).unwrap().len(), content().len());
    assert_eq!(m.level(&[SORT_BY]).unwrap().len(), 2);
    assert_eq!(m.item_at(&[SORT_BY], 1).unwrap().id(), "sort.date");
    // A path through an item without a submenu does not exist…
    assert!(m.level(&[ZOOM_IN]).is_none());
    // …and neither does one through a separator.
    assert!(m.level(&[DIVIDER]).is_none());
    assert_eq!(m.depth(), 2);
}

#[test]
fn opening_highlights_nothing() {
    let m = model();
    let mut s = MenuState::new();
    let anchor = Anchor::Rect(Rect::new(10.0, 20.0, 120.0, 44.0));
    assert!(s.apply(MenuIntent::Open(anchor), &m));
    assert!(s.is_open());
    assert_eq!(s.anchor, anchor);
    assert_eq!(
        s.highlight, None,
        "a menu that highlights right away invites an accidental Return"
    );
    assert_eq!(s.visible_levels(), 1);
}

#[test]
fn esc_closes_one_level_not_everything() {
    let m = model();
    let mut s = MenuState::new();
    s.apply(MenuIntent::Open(Anchor::None), &m);
    s.apply(
        MenuIntent::Highlight {
            depth: 0,
            index: Some(SORT_BY),
        },
        &m,
    );
    s.apply(MenuIntent::Descend, &m);
    assert_eq!(s.depth(), 1);
    assert_eq!(
        s.highlight,
        Some(0),
        "the keyboard enters the first row of the submenu"
    );

    // One level out: the parent row is highlighted again, the menu stays open.
    assert!(s.apply(MenuIntent::CloseLevel, &m));
    assert_eq!(s.depth(), 0);
    assert_eq!(s.highlight, Some(SORT_BY));
    assert!(s.is_open());

    // Once more and the menu itself closes.
    assert!(s.apply(MenuIntent::CloseLevel, &m));
    assert!(!s.is_open());
}

#[test]
fn highlighting_at_the_top_level_closes_the_open_submenu() {
    let m = model();
    let mut s = MenuState::new();
    s.apply(MenuIntent::Open(Anchor::None), &m);
    s.apply(
        MenuIntent::OpenSubmenu {
            depth: 0,
            index: SORT_BY,
            anchor: Some(Anchor::Rect(Rect::new(0.0, 0.0, 100.0, 44.0))),
            focus_first: false,
        },
        &m,
    );
    assert_eq!(s.depth(), 1);
    // The pointer moves to another row of the parent level.
    s.apply(
        MenuIntent::Highlight {
            depth: 0,
            index: Some(GRID),
        },
        &m,
    );
    assert_eq!(s.depth(), 0, "the submenu closed too");
    assert_eq!(s.highlight, Some(GRID));
}

#[test]
fn choosing_a_submenu_parent_opens_it_instead_of_running_it() {
    let m = model();
    let mut s = MenuState::new();
    s.apply(MenuIntent::Open(Anchor::None), &m);
    assert!(s.apply(
        MenuIntent::Activate {
            depth: 0,
            index: SORT_BY
        },
        &m
    ));
    assert!(s.is_open(), "the menu must not close");
    assert_eq!(s.depth(), 1);
    // The handler must not report an activation for it either.
    assert!(s.activated(&m, 0, SORT_BY).is_none());
    assert_eq!(
        s.activated(&m, 0, ZOOM_IN).map(MenuItem::id),
        Some("zoom.in")
    );
}

#[test]
fn disabled_item_cannot_be_highlighted_or_run() {
    let m = model();
    let mut s = MenuState::new();
    s.apply(MenuIntent::Open(Anchor::None), &m);
    assert!(!s.apply(
        MenuIntent::Activate {
            depth: 0,
            index: EXPORT
        },
        &m
    ));
    assert!(s.is_open());
    s.apply(
        MenuIntent::Highlight {
            depth: 0,
            index: Some(EXPORT),
        },
        &m,
    );
    assert_eq!(
        s.highlight, None,
        "a disabled row does not take the highlight"
    );
    assert!(s.activated(&m, 0, EXPORT).is_none());
    // A separator is just as unselectable.
    s.apply(
        MenuIntent::Highlight {
            depth: 0,
            index: Some(DIVIDER),
        },
        &m,
    );
    assert_eq!(s.highlight, None);
}

#[test]
fn running_an_item_closes_the_whole_menu() {
    let m = model();
    let mut s = MenuState::new();
    s.apply(MenuIntent::Open(Anchor::None), &m);
    s.apply(MenuIntent::Descend, &m); // nothing highlighted: no-op
    s.apply(
        MenuIntent::Highlight {
            depth: 0,
            index: Some(SORT_BY),
        },
        &m,
    );
    s.apply(MenuIntent::Descend, &m);
    assert!(s.apply(MenuIntent::Activate { depth: 1, index: 1 }, &m));
    assert!(!s.is_open());
    assert_eq!(s.depth(), 0, "the whole submenu chain closed too");
}

#[test]
fn level_without_an_anchor_may_not_show_yet() {
    let m = model();
    let mut s = MenuState::new();
    s.apply(MenuIntent::Open(Anchor::None), &m);
    s.apply(
        MenuIntent::Highlight {
            depth: 0,
            index: Some(SORT_BY),
        },
        &m,
    );
    s.apply(MenuIntent::Descend, &m);
    assert_eq!(s.depth(), 1);
    assert_eq!(
        s.visible_levels(),
        1,
        "a panel without an anchor must not be drawn at a guessed place"
    );

    let bounds = Rect::new(40.0, 80.0, 160.0, 44.0);
    assert!(s.apply(
        MenuIntent::SubmenuAnchor {
            depth: 0,
            anchor: Anchor::Rect(bounds)
        },
        &m
    ));
    assert_eq!(s.visible_levels(), 2);
    // A second measurement of the same level changes nothing — no repaint loop.
    assert!(!s.apply(
        MenuIntent::SubmenuAnchor {
            depth: 0,
            anchor: Anchor::Rect(bounds)
        },
        &m
    ));
}

#[test]
fn top_level_highlight_keeps_marking_the_open_path() {
    let m = model();
    let mut s = MenuState::new();
    s.apply(MenuIntent::Open(Anchor::None), &m);
    s.apply(
        MenuIntent::Highlight {
            depth: 0,
            index: Some(SORT_BY),
        },
        &m,
    );
    s.apply(MenuIntent::Descend, &m);
    assert_eq!(
        s.highlight_at(0),
        Some(SORT_BY),
        "the parent stays highlighted"
    );
    assert_eq!(s.highlight_at(1), Some(0));
    assert!(s.is_submenu_open(0, SORT_BY));
    assert!(!s.is_submenu_open(0, GRID));
}

#[test]
fn submenu_triangle_points_to_the_end_of_the_row() {
    let bounds = Rect::new(10.0, 4.0, 10.0, 16.0);
    let ltr = triangle_columns(bounds, false);
    let rtl = triangle_columns(bounds, true);
    assert_eq!(ltr.len(), rtl.len());
    // LTR: the base is at the left and the columns get shorter towards the tip.
    assert!(ltr[0].size.height > ltr[ltr.len() - 1].size.height);
    assert_eq!(ltr[0].min_x(), bounds.min_x());
    // RTL: mirrored — the base sits at the right edge.
    assert_eq!(rtl[0].max_x(), bounds.max_x());
    for k in ltr.iter().chain(rtl.iter()) {
        assert!(bounds.min_y() - 0.01 <= k.min_y() && k.max_y() <= bounds.max_y() + 0.01);
    }
    assert!(triangle_columns(Rect::new(0.0, 0.0, 0.0, 0.0), false).is_empty());
}

// ---------------------------------------------------------------------------
// The assembled component — a real tree, real input, real a11y
// ---------------------------------------------------------------------------

/// A whole page driven through the frame cycle of a real application.
struct Screen {
    _rt: Runtime,
    fonts: Fonts,
    theme: Theme,
    state: Signal<MenuState>,
    picked: Rc<RefCell<Vec<String>>>,
    tree: RenderTree,
    router: InputRouter,
    clock: Duration,
    trigger_box: Rect,
    context: bool,
    /// The OS motion preference this page is driven under.
    motion: Motion,
    /// Where the overlay layer starts inside the window.
    layer_origin: Point,
}

impl Screen {
    fn new(theme: Theme) -> Self {
        Self::with(theme, Rect::new(40.0, 60.0, 0.0, 0.0), false)
    }

    /// `bounds` places the trigger; only its origin matters (the control sizes
    /// itself), and it is what lets a test put the trigger near the bottom edge
    /// to watch the panel flip.
    fn with(theme: Theme, bounds: Rect, context: bool) -> Self {
        let rt = Runtime::new();
        let state = rt.signal(MenuState::new());
        let mut screen = Self {
            _rt: rt,
            fonts: Fonts::bundled_only(),
            theme,
            state,
            picked: Rc::new(RefCell::new(Vec::new())),
            tree: RenderTree::new(),
            router: InputRouter::new(),
            clock: Duration::ZERO,
            trigger_box: bounds,
            context,
            motion: Motion::Full,
            layer_origin: Point::ZERO,
        };
        screen.build();
        screen
    }

    fn menu(&self) -> Menu {
        let picked = self.picked.clone();
        menu_in(&self.fonts, &self.theme, content())
            .label("Appearance")
            .key("test")
            .bind(self.state)
            .on_activate(move |id| picked.borrow_mut().push(id.to_string()))
    }

    /// The page: the trigger inside the content, every panel in the layer.
    fn view(&self) -> View {
        let m = self.menu();
        let trigger = if self.context {
            // A canvas-sized region, so a right-click anywhere inside it is a
            // right-click on the region and not merely on its label.
            m.context_area(
                silka_core::view::fixed(320.0, 180.0).background(self.theme.color.surface),
            )
        } else {
            m.trigger("Appearance")
        };
        // A padded column places the trigger where the test asked for it; the
        // overlay layer hands its content tight constraints, so a control
        // mounted straight into it would be stretched to the whole page.
        let body = column([trigger]).padding(silka_paint::Insets {
            left: self.trigger_box.min_x(),
            top: self.trigger_box.min_y(),
            right: 0.0,
            bottom: 0.0,
        });
        let mut layer = overlay_layer(body);
        for panel in m.overlays() {
            layer = layer.overlay(panel);
        }
        if self.layer_origin == Point::ZERO {
            return layer.into();
        }
        silka_core::view::pad(
            silka_paint::Insets {
                left: self.layer_origin.x,
                top: self.layer_origin.y,
                right: 0.0,
                bottom: 0.0,
            },
            layer,
        )
        .into()
    }

    fn build(&mut self) {
        let view = self.view();
        reconcile(&mut self.tree, view);
        self.tree.layout(BoxConstraints::tight(SCREEN));
    }

    /// One frame, in the order the shell uses: animate, then rebuild.
    fn frame(&mut self) {
        self.clock += ONE_FRAME;
        let tick = Tick::manual(ONE_FRAME, self.motion);
        crate::motion::advance(&mut self.tree, &tick);
        self.build();
    }

    /// Run frames until nothing moves **and** nothing is still waiting to be
    /// measured — with a cap, so work that never finishes becomes a failure
    /// instead of a hang.
    ///
    /// The second condition is the whole point of the sync pass: a row that
    /// still wants its rect means the application has a frame of work left,
    /// exactly as `AppRuntime::is_idle` would report.
    fn let_settle(&mut self) {
        for _ in 0..400 {
            self.frame();
            if !crate::motion::is_animating(&self.tree) && !self.awaiting_size() {
                crate::motion::settle(&mut self.tree);
                self.tree.flush_layout();
                return;
            }
        }
        panic!("something never stops moving");
    }

    /// True while some row still owes the state its rect.
    fn awaiting_size(&self) -> bool {
        self.find::<MenuRowBox>().into_iter().any(|id| {
            self.tree
                .node_ref::<MenuRowBox>(id)
                .is_some_and(MenuRowBox::wants_anchor)
        })
    }

    fn find<T: silka_core::tree::RenderNode>(&self) -> Vec<NodeId> {
        fn traverse<T: silka_core::tree::RenderNode>(
            tree: &RenderTree,
            id: NodeId,
            out: &mut Vec<NodeId>,
        ) {
            if tree.node_ref::<T>(id).is_some() {
                out.push(id);
            }
            for child in tree.children(id) {
                traverse::<T>(tree, *child, out);
            }
        }
        let mut out = Vec::new();
        traverse::<T>(&self.tree, self.tree.root(), &mut out);
        out
    }

    fn trigger(&self) -> NodeId {
        *self
            .find::<MenuTriggerBox>()
            .first()
            .expect("the trigger is in the tree")
    }

    fn bounds(&self, id: NodeId) -> Rect {
        self.tree.bounds(id)
    }

    /// Every row currently in the tree, in paint order.
    fn row(&self) -> Vec<NodeId> {
        self.find::<MenuRowBox>()
    }

    /// The rows of one level.
    fn level_row(&self, depth: usize) -> Vec<NodeId> {
        self.row()
            .into_iter()
            .filter(|id| {
                self.tree
                    .node_ref::<MenuRowBox>(*id)
                    .is_some_and(|r| r.depth() == depth)
            })
            .collect()
    }

    /// The row at `(depth, index)`, looked up by the index it carries — not by
    /// its position among the rows, which separators shift.
    fn nth_row(&self, depth: usize, index: usize) -> NodeId {
        self.row()
            .into_iter()
            .find(|id| {
                self.tree
                    .node_ref::<MenuRowBox>(*id)
                    .is_some_and(|r| r.depth() == depth && r.index() == index)
            })
            .unwrap_or_else(|| panic!("there is no row ({depth}, {index})"))
    }

    fn visible_panels(&self) -> Vec<Rect> {
        overlay_entries(&self.tree)
            .into_iter()
            .filter_map(|id| {
                let e = self.tree.node_ref::<OverlayEntry>(id)?;
                e.is_visible().then(|| {
                    let origin = self.tree.global_offset(id);
                    let r = e.panel_rect();
                    Rect::from_origin_size(
                        Point::new(r.min_x() + origin.x, r.min_y() + origin.y),
                        r.size,
                    )
                })
            })
            .collect()
    }

    fn a11y(&self) -> silka_core::access::AccessTree {
        self.tree.access_tree(self.router.focus().focused())
    }

    fn role(&self, role: AccessRole) -> usize {
        self.a11y()
            .entries()
            .iter()
            .filter(|e| e.node.role == role)
            .count()
    }

    fn click_at(&mut self, point: Point, button: PointerButton) {
        for e in [
            PointerEvent::new(PointerPhase::Move, point, self.clock),
            PointerEvent::new(PointerPhase::Down, point, self.clock + ONE_FRAME).button(button),
            PointerEvent::new(PointerPhase::Up, point, self.clock + ONE_FRAME * 2).button(button),
        ] {
            self.router.dispatch(&mut self.tree, &Event::Pointer(e));
        }
        self.let_settle();
    }

    fn point_at(&mut self, point: Point) {
        self.router.dispatch(
            &mut self.tree,
            &Event::Pointer(PointerEvent::new(PointerPhase::Move, point, self.clock)),
        );
        self.let_settle();
    }

    fn press(&mut self, code: KeyCode) {
        self.router.dispatch(
            &mut self.tree,
            &Event::Key(KeyEvent::pressed(code, self.clock)),
        );
        self.let_settle();
    }

    fn type_text(&mut self, c: char) {
        self.press(KeyCode::Character(c));
    }

    fn open_by_click(&mut self) {
        let point = self.bounds(self.trigger()).center();
        self.click_at(point, PointerButton::Primary);
    }

    fn state(&self) -> MenuState {
        self.state.peek()
    }
}

#[test]
fn clicking_the_trigger_opens_a_panel_attached_below_it() {
    let mut screen = Screen::new(theme());
    // A closed menu keeps its panel in the tree (that is what lets its
    // disappearance be animated), but it exists for nobody: no menu item is
    // announced, and no panel contributes pixels.
    assert_eq!(screen.role(AccessRole::MenuItem), 0);
    assert_eq!(screen.role(AccessRole::Menu), 0);
    assert!(screen.visible_panels().is_empty());

    let trigger = screen.bounds(screen.trigger());
    screen.open_by_click();

    assert!(screen.state().is_open());
    assert_eq!(
        screen.level_row(0).len(),
        content().len() - 1,
        "without separators"
    );
    let panel = screen.visible_panels();
    assert_eq!(panel.len(), 1);
    // Placed by the overlay system, not by this component: below the trigger
    // and aligned to the start of the line.
    assert!(
        panel[0].min_y() >= trigger.max_y(),
        "panel {:?} must be below trigger {:?}",
        panel[0],
        trigger
    );
    assert!((panel[0].min_x() - trigger.min_x()).abs() < 1.0);
    // …and it does not leave the screen.
    assert!(panel[0].max_x() <= SCREEN.width + 0.01);
    assert!(panel[0].max_y() <= SCREEN.height + 0.01);
}

#[test]
fn panel_flips_up_at_the_bottom_edge_of_the_screen() {
    // The trigger sits near the bottom edge: "below" no longer fits.
    let mut screen = Screen::with(
        theme(),
        Rect::new(40.0, SCREEN.height - 60.0, 0.0, 0.0),
        false,
    );
    let trigger = screen.bounds(screen.trigger());
    screen.open_by_click();

    let panel = screen.visible_panels();
    assert_eq!(panel.len(), 1);
    assert!(
        panel[0].max_y() <= trigger.min_y() + 0.01,
        "panel {:?} must flip above trigger {:?} — its geometry belongs to the overlay system",
        panel[0],
        trigger
    );
}

#[test]
fn rows_are_announced_with_role_state_and_hit_target() {
    let mut screen = Screen::new(theme());
    screen.open_by_click();

    let tree = screen.a11y();
    // The panel itself is a menu, and the separator is announced as one.
    assert!(
        screen.role(AccessRole::Menu) >= 1,
        "the panel has the Menu role"
    );
    assert_eq!(screen.role(AccessRole::Separator), 1);
    assert_eq!(screen.role(AccessRole::MenuItem), content().len() - 1);

    let row = |label: &str| {
        tree.find_label(label)
            .unwrap_or_else(|| panic!("there is no row {label:?}:\n{}", tree.dump()))
    };

    // Rows are content, so they take the menu-row token — no 44pt floor, the
    // same rule the table and the list follow. Their *controls* keep the floor.
    let wanted = theme().control_of(ControlToken::MenuRow);
    for e in tree.entries() {
        if e.node.role == AccessRole::MenuItem {
            assert_eq!(
                e.bounds.size.height, wanted,
                "row {:?} must have the MenuRow height",
                e.node.label,
            );
        }
    }

    // Checkable rows carry their state; a plain command carries none, so a
    // screen reader never announces "not checked" for a command.
    assert_eq!(row("Toggle grid").node.toggled, Some(AccessToggled::On));
    assert_eq!(row("Toggle ruler").node.toggled, Some(AccessToggled::Off));
    assert_eq!(row("Zoom in").node.toggled, None);

    // The disabled row is still announced, dimmed and unclickable.
    let off = row("Export…");
    assert!(off.node.disabled);
    assert!(!off.node.actions.contains(AccessActions::CLICK));

    // The submenu parent advertises that it opens something.
    let parent = row("Sort by");
    assert!(parent.node.actions.contains(AccessActions::EXPAND));
}

#[test]
fn clicking_a_row_runs_it_then_closes() {
    let mut screen = Screen::new(theme());
    screen.open_by_click();

    let bounds = screen.bounds(screen.nth_row(0, ZOOM_IN));
    screen.click_at(bounds.center(), PointerButton::Primary);

    assert_eq!(screen.picked.borrow().as_slice(), ["zoom.in"]);
    assert!(!screen.state().is_open(), "choosing always closes the menu");
    assert_eq!(screen.role(AccessRole::MenuItem), 0);
}

#[test]
fn clicking_outside_closes_without_running_anything() {
    let mut screen = Screen::new(theme());
    screen.open_by_click();
    assert!(screen.state().is_open());

    screen.click_at(
        Point::new(SCREEN.width - 8.0, SCREEN.height - 8.0),
        PointerButton::Primary,
    );
    assert!(!screen.state().is_open());
    assert!(screen.picked.borrow().is_empty());
}

#[test]
fn keyboard_navigates_opens_a_submenu_and_chooses_inside_it() {
    let mut screen = Screen::new(theme());

    // Tab reaches the trigger, Space opens the menu.
    screen.press(KeyCode::Named(NamedKey::Tab));
    screen.press(KeyCode::Named(NamedKey::Space));
    assert!(screen.state().is_open());
    assert_eq!(screen.state().highlight, None);

    // End jumps to the last selectable row — the submenu parent.
    screen.press(KeyCode::Named(NamedKey::End));
    assert_eq!(screen.state().highlight, Some(SORT_BY));

    // → opens it. The panel appears only once its anchor has been measured, so
    // there is no frame in which it hangs somewhere it does not belong.
    screen.press(KeyCode::Named(NamedKey::ArrowRight));
    assert_eq!(screen.state().depth(), 1);
    assert_eq!(screen.visible_panels().len(), 2, "two panels are visible");
    assert_eq!(screen.level_row(1).len(), 2);
    assert_eq!(screen.state().highlight, Some(0));

    // The submenu really hangs beside its parent row, not on top of it.
    let parent = screen.bounds(screen.nth_row(0, SORT_BY));
    let panel = screen.visible_panels();
    assert!(
        panel[1].min_x() >= parent.max_x() - 0.01 || panel[1].max_x() <= parent.min_x() + 0.01,
        "submenu {:?} must be beside parent row {:?}",
        panel[1],
        parent
    );

    // ↓ then Return chooses inside the submenu.
    screen.press(KeyCode::Named(NamedKey::ArrowDown));
    screen.press(KeyCode::Named(NamedKey::Enter));
    assert_eq!(screen.picked.borrow().as_slice(), ["sort.date"]);
    assert!(!screen.state().is_open());
}

#[test]
fn esc_closes_one_level_in_a_real_tree() {
    let mut screen = Screen::new(theme());
    screen.press(KeyCode::Named(NamedKey::Tab));
    screen.press(KeyCode::Named(NamedKey::Space));
    screen.press(KeyCode::Named(NamedKey::End));
    screen.press(KeyCode::Named(NamedKey::ArrowRight));
    assert_eq!(screen.visible_panels().len(), 2);

    screen.press(KeyCode::Named(NamedKey::Escape));
    assert_eq!(screen.visible_panels().len(), 1, "only the submenu closed");
    assert!(screen.state().is_open());

    screen.press(KeyCode::Named(NamedKey::Escape));
    assert!(!screen.state().is_open());
    assert!(screen.picked.borrow().is_empty(), "Esc chooses nothing");
}

#[test]
fn left_arrow_returns_from_a_submenu() {
    let mut screen = Screen::new(theme());
    screen.press(KeyCode::Named(NamedKey::Tab));
    screen.press(KeyCode::Named(NamedKey::Space));
    screen.press(KeyCode::Named(NamedKey::End));
    screen.press(KeyCode::Named(NamedKey::ArrowRight));
    assert_eq!(screen.state().depth(), 1);

    screen.press(KeyCode::Named(NamedKey::ArrowLeft));
    assert_eq!(screen.state().depth(), 0);
    assert_eq!(screen.state().highlight, Some(SORT_BY));
    // ← at the root level does nothing: there is no menubar to walk into yet.
    screen.press(KeyCode::Named(NamedKey::ArrowLeft));
    assert!(screen.state().is_open());
}

#[test]
fn typing_a_letter_jumps_to_the_matching_row() {
    let mut screen = Screen::new(theme());
    screen.open_by_click();

    screen.type_text('t');
    assert_eq!(screen.state().highlight, Some(GRID));
    screen.type_text('t');
    assert_eq!(
        screen.state().highlight,
        Some(RULER),
        "the same letter moves to the next match"
    );
    // Return then chooses whatever the letters landed on.
    screen.press(KeyCode::Named(NamedKey::Enter));
    assert_eq!(screen.picked.borrow().as_slice(), ["view.ruler"]);
}

#[test]
fn hovering_with_the_cursor_opens_a_submenu_without_a_click() {
    let mut screen = Screen::new(theme());
    screen.open_by_click();

    let parent = screen.bounds(screen.nth_row(0, SORT_BY));
    screen.point_at(parent.center());
    assert_eq!(screen.state().depth(), 1, "hover opens the submenu");
    assert_eq!(
        screen.state().highlight,
        None,
        "entering with the cursor highlights no row at first"
    );

    // Moving to another row of the parent level closes it again.
    let other = screen.bounds(screen.nth_row(0, GRID));
    screen.point_at(other.center());
    assert_eq!(screen.state().depth(), 0);
    assert_eq!(screen.visible_panels().len(), 1);
}

#[test]
fn right_click_opens_a_menu_at_the_cursor_position() {
    let mut screen = Screen::with(theme(), Rect::new(80.0, 100.0, 0.0, 0.0), true);
    let point = Point::new(200.0, 160.0);
    screen.click_at(point, PointerButton::Secondary);

    let s = screen.state();
    assert!(s.is_open(), "a right click opens the context menu");
    match s.anchor {
        Anchor::Point(p) => {
            assert!(
                (p.x - point.x).abs() < 1.0 && (p.y - point.y).abs() < 1.0,
                "the context menu sticks to the cursor, not to the box of its region: {p:?}"
            );
        }
        other => panic!("the context menu anchor must be a point, not {other:?}"),
    }
    // The panel hangs at that point and still stays on screen.
    let panel = screen.visible_panels();
    assert_eq!(panel.len(), 1);
    assert!(panel[0].min_y() >= point.y - 0.01);
    assert!(panel[0].max_y() <= SCREEN.height + 0.01);

    // A11y: the region advertises that it has a context menu at all.
    let tree = screen.a11y();
    assert!(tree
        .entries()
        .iter()
        .any(|e| e.node.actions.contains(AccessActions::CONTEXT_MENU)));
}

#[test]
fn left_click_in_the_context_area_opens_nothing() {
    let mut screen = Screen::with(theme(), Rect::new(80.0, 100.0, 0.0, 0.0), true);
    screen.click_at(Point::new(90.0, 110.0), PointerButton::Primary);
    assert!(
        !screen.state().is_open(),
        "a context region must not steal left clicks from its content"
    );
}

#[test]
fn all_drawn_values_come_from_tokens_in_both_presets() {
    for preset in Preset::ALL {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let t = Theme::new(preset, appearance);
            let m = menu_in(&Fonts::bundled_only(), &t, content());
            let trigger = m.trigger_style();
            assert_eq!(trigger.rest, t.color.surface);
            assert_eq!(trigger.hover, t.color.surface_hover);
            assert_eq!(trigger.focus_ring, t.color.focus_ring);
            assert_eq!(trigger.corners.style, t.radius.style);
            assert!(trigger.min_height >= t.hit_target_of(ControlToken::Md));

            let row = m.row_style(0);
            assert_eq!(row.highlight, t.color.surface_hover);
            assert_eq!(row.mark, t.color.accent);
            assert_eq!(row.corners.style, t.radius.style);
            // A row is content: the menu-row token, not the control floor.
            assert_eq!(row.min_height, t.control_of(ControlToken::MenuRow));
            // The level has both checkables and a submenu, so both gutters are
            // reserved; a level without them reserves neither.
            assert!(row.leading > 0.0 && row.trailing > 0.0);
            let plain = menu_in(&Fonts::bundled_only(), &t, [item("a", "A")]).row_style(0);
            assert_eq!((plain.leading, plain.trailing), (0.0, 0.0));

            // A chip differs only in its corner radius — nothing else forks.
            let chip = menu_in(&Fonts::bundled_only(), &t, content())
                .chip(true)
                .trigger_style();
            assert_eq!(chip.corners.radii.max(), t.radius.full);
        }
    }
}

#[test]
fn idle_page_leaves_no_work_behind() {
    let mut screen = Screen::new(theme());
    screen.let_settle();
    assert!(!crate::motion::is_animating(&screen.tree));
    // Opening and closing both come to rest — no spring left running, which is
    // what lets the GPU sleep (§3.5).
    screen.open_by_click();
    assert!(!crate::motion::is_animating(&screen.tree));
    screen.press(KeyCode::Named(NamedKey::Escape));
    assert!(!crate::motion::is_animating(&screen.tree));
}

#[test]
fn empty_menu_makes_nothing_panic() {
    let rt = Runtime::new();
    let state = rt.signal(MenuState::new());
    let fonts = Fonts::bundled_only();
    let t = theme();
    let m = menu_in(&fonts, &t, Vec::<MenuEntry>::new())
        .label("Empty")
        .bind(state)
        .open(true);
    let mut layer = overlay_layer(column([m.trigger("Empty")]));
    for panel in m.overlays() {
        layer = layer.overlay(panel);
    }
    let mut tree = RenderTree::new();
    reconcile(&mut tree, layer);
    tree.layout(BoxConstraints::tight(SCREEN));
    crate::motion::settle(&mut tree);
    tree.flush_layout();

    let mut s = state.peek();
    // Every navigation intent is a no-op instead of an index into nothing.
    assert!(!s.apply(MenuIntent::Move(1), m.model()));
    assert!(!s.apply(MenuIntent::First, m.model()));
    assert!(!s.apply(MenuIntent::Descend, m.model()));
    assert_eq!(s.highlight, None);
}

#[test]
fn gutter_and_triangle_are_mirrored_in_rtl() {
    let t = theme();
    let style = menu_in(&Fonts::bundled_only(), &t, content()).row_style(0);
    let ltr = style.insets(false);
    let rtl = style.insets(true);
    // The mark gutter sits at the start of the line and the submenu triangle at
    // its end, so an Arabic UI swaps the two without a single value being
    // recomputed in the view layer (§9.8).
    assert_eq!(ltr.left - style.padding.left, style.leading);
    assert_eq!(ltr.right - style.padding.right, style.trailing);
    assert_eq!(rtl.right - style.padding.right, style.leading);
    assert_eq!(rtl.left - style.padding.left, style.trailing);
    // The row is exactly as wide either way: mirroring moves space, never adds.
    assert_eq!(ltr.horizontal(), rtl.horizontal());
}

#[test]
fn reduced_motion_still_opens_the_menu_and_still_stops() {
    let mut screen = Screen::new(theme());
    screen.motion = Motion::Reduced;

    screen.open_by_click();
    assert!(screen.state().is_open());
    // The motion is `Essential`, so reduced motion drops the bounce but keeps
    // the panel arriving — and it still comes to rest, which is what lets the
    // GPU sleep afterwards.
    assert!(!crate::motion::is_animating(&screen.tree));
    assert_eq!(screen.visible_panels().len(), 1);

    screen.press(KeyCode::Named(NamedKey::End));
    screen.press(KeyCode::Named(NamedKey::ArrowRight));
    assert_eq!(
        screen.visible_panels().len(),
        2,
        "the submenu still opens under reduced motion"
    );
}

/// A layer that does not start at the window's corner (a page beside a
/// sidebar): the submenu still opens right beside its row.
#[test]
fn a_hovered_submenu_opens_beside_its_row_in_an_offset_layer() {
    let mut page = Screen::new(theme());
    page.layer_origin = Point::new(150.0, 40.0);
    page.let_settle();
    page.open_by_click();

    let row = page.bounds(page.nth_row(0, SORT_BY));
    page.point_at(row.center());
    let panels = page.visible_panels();
    assert_eq!(panels.len(), 2);
    let submenu = panels[1];
    assert!(
        (submenu.min_x() - row.max_x()).abs() < 24.0
            && (submenu.min_y() - row.min_y()).abs() < 24.0,
        "row {row:?}, submenu {submenu:?}"
    );
}
