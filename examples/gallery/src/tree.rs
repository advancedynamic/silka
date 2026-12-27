//! Demo page: **virtualized tree** (`KOMPONEN.md` Tier 5, `NSOutlineView`).
//!
//! The number is as absurd as on the `list` and `table` pages, and for the same
//! reason: **fifty thousand files** in a thousand folders across fifty volumes.
//! A tree that is "fast" with two hundred nodes proves nothing; a tree that
//! opens, closes, scrolls, and answers the keyboard across fifty thousand nodes
//! proves the virtualization does not leak on any path — including the one that
//! is easiest to get wrong, the frames **during** a disclosure animation.
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | Virtualization | "Expand all", then scroll to file 40,000: no stutter, and only a dozen rows are ever nodes |
//! | No third virtualization system | Scrolling, rubber banding, and the scrollbar belong to `scroll_view`; the row window belongs to the same `ListMetrics` the `list` page uses |
//! | Height animation | Click a chevron: the subtree does not appear, it **grows**, and the rows below slide down on a spring |
//! | Rotating chevron | Watch the triangle while it opens — it turns, it does not swap pictures |
//! | Indentation + guides | Every level steps in, and the connector lines say which parent a row belongs to |
//! | Lazy loading | A folder's children are fetched **the moment it opens**, never before — the counter under the tree only moves when you open something |
//! | Selection | Click, ⇧-click to extend, ⌘-click to pick individually, ⌘A for everything |
//! | Full keyboard | Tab to the tree, then ↑ ↓ · → opens or steps in · ← closes or steps out · Home/End · Enter · **type a letter to jump** |
//! | Empty state | "Clear" — an empty tree says so instead of showing a blank box |
//! | AccessKit nodes | VoiceOver says "tree", and each row announces its level, its position among its siblings, and whether it is open |
//! | Both presets & dark mode | `--preset tailwind`, `--appearance dark` |
//! | Reduced motion | Turn on "Reduce motion": the highlight is instantly in place, while the disclosure keeps moving — it is what explains where the rows came from |
//!
//! What is **absent** from this file: hand-assembled `Scene`s, layout
//! arithmetic, and color numbers. Everything is a token (§2.6, §2.7).

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use silka_core::app::{component, BuildCtx, ScaleFactor};
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::{CrossAlign, MainAlign};
use silka_core::view::{column, expanded, row, View};
use silka_paint::Insets;
use silka_text::FontWeight;
use silka_theme::{ControlToken, Theme};
use silka_widgets::{
    active_fonts, button, button_variant, spacer, text, tree, use_tree_state, ButtonVariant,
    TreeKey, TreeNode, TreeRow, TreeState,
};

/// The page title.
pub const TITLE: &str = "Tree (virtualised)";
/// The tree's name for screen readers — and the anchor the tests look for.
pub const TREE_NAME: &str = "Files";

/// How many volumes (roots).
pub const VOLUME: u64 = 50;
/// How many folders per volume.
pub const FOLDER: u64 = 20;
/// How many files per folder.
pub const FILE: u64 = 50;
/// Total number of nodes when everything is open — the number the demo is
/// really about.
#[allow(dead_code)]
pub const TOTAL: usize = (VOLUME + VOLUME * FOLDER + VOLUME * FOLDER * FILE) as usize;

/// The expand-everything button.
pub const ALL_BUTTON: &str = "Expand all";
/// The collapse-everything button.
pub const CLOSE_BUTTON: &str = "Collapse all";
/// The jump-far button.
pub const FAR_BUTTON: &str = "Jump to file 40,000";
/// The button that empties the tree (showing off the empty state).
pub const EMPTY_BUTTON: &str = "Clear";
/// The button that puts the content back.
pub const FILL_BUTTON: &str = "Refill";

/// The empty-state text.
pub const EMPTY: &str = "No files";

// ---------------------------------------------------------------------------
// A hierarchy nobody ever holds in memory
// ---------------------------------------------------------------------------
//
// Not one of the fifty thousand nodes is stored anywhere: keys encode the path,
// and a level is generated the moment it is asked for. That is the honest shape
// of a large tree — a file system, a database, an API — and it is also what
// makes the lazy-loading hook meaningful rather than decorative.

/// What a key is: a volume, a folder, or a file.
enum Node {
    Volume(u64),
    Folder(u64),
    File(u64),
}

fn kind(key: TreeKey) -> Node {
    if key < VOLUME {
        Node::Volume(key)
    } else if key < VOLUME + VOLUME * FOLDER {
        Node::Folder(key - VOLUME)
    } else {
        Node::File(key - VOLUME - VOLUME * FOLDER)
    }
}

/// The key of folder `f` inside volume `v`.
fn folder_key(v: u64, f: u64) -> TreeKey {
    VOLUME + v * FOLDER + f
}

/// The key of file `b` inside the folder with **folder index** `f`.
fn file_key(f: u64, b: u64) -> TreeKey {
    VOLUME + VOLUME * FOLDER + f * FILE + b
}

/// Every folder key — what "Expand all" opens.
fn all_folders() -> Vec<TreeKey> {
    (0..VOLUME)
        .flat_map(|v| (0..FOLDER).map(move |f| folder_key(v, f)))
        .chain(0..VOLUME)
        .collect()
}

/// The display name of a node.
fn name(key: TreeKey) -> String {
    match kind(key) {
        Node::Volume(v) => format!("{} ({})", VOLUME_NAME[(v % 5) as usize], v + 1),
        Node::Folder(f) => FOLDER_NAME[(f % 8) as usize].to_string(),
        Node::File(b) => format!("file-{:05}.txt", b + 1),
    }
}

const VOLUME_NAME: [&str; 5] = ["Macintosh HD", "Archive", "Backups", "Projects", "Media"];

const FOLDER_NAME: [&str; 8] = [
    "Documents",
    "Images",
    "Music",
    "Downloads",
    "Reports",
    "Contracts",
    "Invoices",
    "Recordings",
];

/// The size shown next to a file — fake data that still looks like data.
fn size(b: u64) -> String {
    let kb = (b * 8_191) % 9_000 + 12;
    if kb < 1_000 {
        format!("{kb} KB")
    } else {
        format!("{},{} MB", kb / 1_000, (kb % 1_000) / 100)
    }
}

/// What has been "loaded" so far, plus a version the tree can watch.
///
/// Behind a [`RefCell`] rather than a signal on purpose: it is derived from
/// what the user opened, and writing to it must not schedule a frame of its own
/// — the expansion change already did.
#[derive(Default)]
struct Payload {
    loaded: BTreeSet<TreeKey>,
    version: u64,
}

impl Payload {
    fn load(&mut self, key: TreeKey) {
        if self.loaded.insert(key) {
            self.version = self.version.wrapping_add(1);
        }
    }

    fn load_all(&mut self, keys: impl IntoIterator<Item = TreeKey>) {
        let before = self.loaded.len();
        self.loaded.extend(keys);
        if self.loaded.len() != before {
            self.version = self.version.wrapping_add(1);
        }
    }

    fn already(&self, key: TreeKey) -> bool {
        self.loaded.contains(&key)
    }
}

// ---------------------------------------------------------------------------
// The page
// ---------------------------------------------------------------------------

/// The view tree for the whole page — this is what gets handed to
/// `run_app_with`.
pub fn page(cx: &BuildCtx) -> View {
    let t: Theme = cx.expect_env::<Signal<Theme>>().get();
    // Text is rasterized at the real screen resolution (§3.3).
    let dpi: ScaleFactor = cx.expect_env::<Signal<ScaleFactor>>().get();
    active_fonts().set_scale_factor(dpi.get());

    let tree_state = use_tree_state();
    let opened = use_signal(|| None::<TreeKey>);
    let filled = use_signal(|| true);
    let payload = use_signal(|| Rc::new(RefCell::new(Payload::default())));
    // The lazy-loading counter is a signal of its own so that reading it
    // rebuilds only the status line, never the tree (§2.5).
    let loaded = use_signal(|| 0usize);

    column([
        crate::header::opener(
            cx,
            &t,
            TITLE,
            "Fifty thousand files in a thousand folders, and only a dozen or \
                 so rows ever become nodes — reusing the same virtualisation as \
                 the list component rather than a third system. Click the \
                 triangle to open one: the subtree does not simply appear, it \
                 grows, and the rows below it move on a spring. A folder's \
                 contents are only fetched when that folder is opened.",
        ),
        demo_tree(&t, tree_state, opened, filled, payload, loaded),
        control_panel(&t, tree_state, filled, payload, loaded),
        status(tree_state, opened, loaded),
    ])
    .spacing(t.space(4.0))
    .main(MainAlign::Start)
    .cross(CrossAlign::Stretch)
    .padding(Insets::all(t.space(5.0)))
    .into()
}

/// The tree viewport.
///
/// The scroll axis **must** be bounded (the same rule as Flutter's): the bound
/// lives here, not inside the container.
fn demo_tree(
    t: &Theme,
    state: TreeState,
    opened: Signal<Option<TreeKey>>,
    filled: Signal<bool>,
    payload: Signal<Rc<RefCell<Payload>>>,
    loaded: Signal<usize>,
) -> View {
    let exists = filled.get();
    let storage = payload.peek();
    let version = storage.borrow().version;

    // The source: called **only** for folders that are actually open, and it
    // answers nothing at all until that folder has been loaded.
    let for_source = storage.clone();
    let source = move |parent: Option<TreeKey>| -> Vec<TreeNode> {
        if !exists {
            return Vec::new();
        }
        let payload = for_source.borrow();
        match parent {
            None => (0..VOLUME).map(|v| TreeNode::branch(v, name(v))).collect(),
            Some(k) if !payload.already(k) => Vec::new(),
            Some(k) => match kind(k) {
                Node::Volume(v) => (0..FOLDER)
                    .map(|f| {
                        let key = folder_key(v, f);
                        TreeNode::branch(key, name(key))
                    })
                    .collect(),
                Node::Folder(f) => (0..FILE)
                    .map(|b| {
                        let key = file_key(f, b);
                        TreeNode::leaf(key, name(key))
                    })
                    .collect(),
                Node::File(_) => Vec::new(),
            },
        }
    };

    let theme = *t;
    let for_open = storage.clone();

    expanded(
        tree(state, source, move |r| row_view(&theme, r))
            .row_extent(t.control_of(ControlToken::Row))
            .dense()
            .guides(t.space(0.25))
            .multi_selection()
            // Everything the source's answer depends on has to be in this
            // number, `filled` included — the flattening is cached, and a
            // source that quietly started answering differently would never be
            // asked again.
            .data_version(version.wrapping_mul(2) + u64::from(exists))
            .label(TREE_NAME)
            .background(silka_widgets::sidebar::content_background(t))
            .corners(t.corners(t.radius.md))
            .border(t.space(0.25), t.color.separator)
            .empty(move || empty(&theme))
            // **The lazy-loading hook.** The children are fetched exactly when
            // the folder opens, and the version bump is what tells the tree to
            // ask the source again.
            .on_expand(move |key| {
                for_open.borrow_mut().load(key);
                loaded.set(for_open.borrow().loaded.len());
            })
            .on_activate(move |key| opened.set(Some(key))),
    )
    .into()
}

/// One row: the name, and what the node has to say for itself.
///
/// Called **only** for rows that are actually visible — that is virtualization's
/// promise, and that is why fifty thousand files are allowed here.
fn row_view(t: &Theme, r: &TreeRow) -> View {
    let title = text(r.label.to_string())
        .size(t.typography.body_size)
        .weight(if r.expandable {
            FontWeight::MEDIUM
        } else {
            FontWeight::REGULAR
        })
        .color(t.color.label)
        .single_line();

    let caption = match kind(r.key) {
        Node::Volume(_) => format!("{FOLDER} folder"),
        Node::Folder(_) => format!("{FILE} files"),
        Node::File(b) => size(b),
    };

    row([
        View::from(title),
        // A spacer: the right-hand column is always trailing-aligned, without a
        // single layout number on this page.
        View::from(spacer()),
        View::from(
            text(caption)
                .size(t.typography.footnote.size)
                .color(t.color.tertiary_label)
                .single_line(),
        ),
    ])
    .spacing(t.space(3.0))
    .cross(CrossAlign::Center)
    .padding(Insets::symmetric(t.space(2.0), 0.0))
    .into()
}

/// What an empty tree shows instead of a blank box.
fn empty(t: &Theme) -> View {
    column([View::from(
        text(EMPTY)
            .size(t.typography.body_size)
            .color(t.color.tertiary_label)
            .single_line(),
    )])
    .main(MainAlign::Center)
    .cross(CrossAlign::Center)
    .padding(Insets::all(t.space(6.0)))
    .into()
}

/// The buttons — proof that opening everything, closing everything, and
/// jumping far all work on fifty thousand nodes.
fn control_panel(
    t: &Theme,
    state: TreeState,
    filled: Signal<bool>,
    payload: Signal<Rc<RefCell<Payload>>>,
    loaded: Signal<usize>,
) -> View {
    let for_all = payload.peek();
    let exists = filled.get();

    row([
        View::from(button(ALL_BUTTON).on_press(move || {
            // "Expand all" loads first and then opens: a single rebuild, and —
            // deliberately — no height animation (§3.5, `open_many`).
            for_all.borrow_mut().load_all(all_folders());
            loaded.set(for_all.borrow().loaded.len());
            state.open_many(all_folders());
        })),
        View::from(
            button_variant(CLOSE_BUTTON, ButtonVariant::Secondary).on_press(move || {
                state.collapse_all();
            }),
        ),
        View::from(
            button_variant(FAR_BUTTON, ButtonVariant::Secondary).on_press(move || {
                let row_view = state.flat().len();
                state.scroll_to_row(row_view.saturating_sub(11_000), row_view);
            }),
        ),
        View::from(
            button_variant(
                if exists { EMPTY_BUTTON } else { FILL_BUTTON },
                ButtonVariant::Ghost,
            )
            .on_press(move || filled.set(!exists)),
        ),
    ])
    .spacing(t.space(3.0))
    .cross(CrossAlign::Center)
    .into()
}

/// The status line — **the only place the selection is read**, so moving the
/// highlight rebuilds just this text (§2.5).
fn status(state: TreeState, opened: Signal<Option<TreeKey>>, loaded: Signal<usize>) -> View {
    component("tree-status", move |cx| {
        let t: Theme = cx.expect_env::<Signal<Theme>>().get();
        let selection = state.selection();
        let visible = state.flat().len();
        let selected = match selection.len() {
            0 => "none yet".to_string(),
            1 => selection
                .lead()
                .and_then(|i| state.flat().get(i).map(|r| r.label.to_string()))
                .unwrap_or_else(|| "one row".to_string()),
            n => format!("{n} rows"),
        };
        let active = opened
            .get()
            .map(|k| format!("opened {}", name(k)))
            .unwrap_or_else(|| "double-tap or Enter to open".to_string());
        text(format!(
            "Rows shown: {visible} · folders loaded: {} · selected: {selected} · {active}",
            loaded.get()
        ))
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
    use silka_widgets::tree::{nodes, TreeBody, TreeRowBox};
    use std::time::Duration;

    const VIEWPORT: Size = Size::new(1000.0, 820.0);

    /// A headless app assembled **exactly the way `run_app_with` does it**.
    fn ui(theme: Theme) -> AppRuntime {
        headless_app(theme, page).sized(VIEWPORT.width, VIEWPORT.height)
    }

    /// Pump frames until the app is genuinely at rest **and** no spring is
    /// still pending.
    fn idle(ui: &mut AppRuntime) {
        for _ in 0..16 {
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

    fn tree_node(ui: &AppRuntime) -> &TreeBody {
        let id = nodes(ui.tree())[0];
        ui.tree().node_ref::<TreeBody>(id).expect("TreeBody")
    }

    /// How many rows actually became nodes.
    fn row_in_tree(ui: &AppRuntime) -> usize {
        fn count_up(tree: &silka_core::tree::RenderTree, id: silka_core::tree::NodeId) -> usize {
            usize::from(tree.node_ref::<TreeRowBox>(id).is_some())
                + tree
                    .children(id)
                    .iter()
                    .map(|c| count_up(tree, *c))
                    .sum::<usize>()
        }
        count_up(ui.tree(), ui.tree().root())
    }

    fn bounds(ui: &AppRuntime, label: &str) -> Rect {
        let demo_tree = ui.access_tree();
        demo_tree
            .find_label(label)
            .unwrap_or_else(|| panic!("no node labelled {label:?}:\n{}", demo_tree.dump()))
            .bounds
    }

    fn click(ui: &mut AppRuntime, point: Point, start: Duration) {
        ui.dispatch(&Event::Pointer(PointerEvent::new(
            PointerPhase::Move,
            point,
            start,
        )));
        ui.dispatch(&Event::Pointer(
            PointerEvent::new(PointerPhase::Down, point, start).button(PointerButton::Primary),
        ));
        ui.dispatch(&Event::Pointer(
            PointerEvent::new(PointerPhase::Up, point, start + Duration::from_millis(10))
                .button(PointerButton::Primary),
        ));
        idle(ui);
    }

    /// True when the status line contains `text`.
    fn loading(ui: &AppRuntime, text: &str) -> bool {
        ui.access_tree()
            .entries()
            .iter()
            .any(|e| e.node.label.as_deref().is_some_and(|l| l.contains(text)))
    }

    fn button(ui: &mut AppRuntime, key: NamedKey) {
        ui.dispatch(&Event::Key(KeyEvent::pressed(
            KeyCode::Named(key),
            Duration::ZERO,
        )));
        idle(ui);
    }

    #[test]
    fn the_page_opens_with_only_its_volumes() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        idle(&mut ui);

        assert_eq!(
            tree_node(&ui).flat().len(),
            VOLUME as usize,
            "a closed tree must show only its volumes"
        );
        assert!(row_in_tree(&ui) > 0, "there are no rows at all");
        assert!(ui.is_idle(), "an idle page leaves work behind");
    }

    #[test]
    fn expanding_all_fifty_thousand_nodes_still_gives_a_dozen_or_so() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        idle(&mut ui);

        let p = bounds(&ui, ALL_BUTTON).center();
        click(&mut ui, p, Duration::from_secs(1));

        assert_eq!(
            tree_node(&ui).flat().len(),
            TOTAL,
            "the whole tree must be open"
        );
        let row_view = row_in_tree(&ui);
        assert!(
            row_view < 60,
            "fifty thousand nodes became {row_view} nodes — virtualization leaks"
        );

        // And it stays that way after jumping deep into the data.
        let p = bounds(&ui, FAR_BUTTON).center();
        click(&mut ui, p, Duration::from_secs(4));
        assert!(
            tree_node(&ui).first() > 30_000,
            "the window did not jump along: {}",
            tree_node(&ui).first()
        );
        assert!(row_in_tree(&ui) < 60, "the window bloated after jumping");
    }

    #[test]
    fn a_folder_is_loaded_on_opening_and_not_before() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        idle(&mut ui);
        assert!(
            loading(&ui, "folders loaded: 0"),
            "something is already loaded although nothing has been opened yet:\n{}",
            ui.access_tree().dump()
        );

        // Open the first volume by keyboard — the same path a screen-reader
        // user takes.
        for _ in 0..8 {
            button(&mut ui, NamedKey::Tab);
            if tree_node(&ui).is_focused() {
                break;
            }
        }
        assert!(
            tree_node(&ui).is_focused(),
            "the tree cannot be reached with Tab"
        );
        button(&mut ui, NamedKey::ArrowRight);

        assert_eq!(
            tree_node(&ui).flat().len(),
            (VOLUME + FOLDER) as usize,
            "the folder content did not appear after opening"
        );
        assert!(
            loading(&ui, "folders loaded: 1"),
            "the load counter did not move along:\n{}",
            ui.access_tree().dump()
        );
    }

    #[test]
    fn the_tree_and_its_rows_are_readable_by_a_screen_reader() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        idle(&mut ui);

        let demo_tree = ui.access_tree();
        let root = demo_tree
            .find_role(AccessRole::Tree)
            .unwrap_or_else(|| panic!("{}", demo_tree.dump()));
        assert_eq!(root.node.label.as_deref(), Some(TREE_NAME));
        assert!(root.node.actions.contains(AccessActions::FOCUS));

        let row_view: Vec<_> = demo_tree
            .entries()
            .iter()
            .filter(|e| e.node.role == AccessRole::TreeItem)
            .collect();
        assert!(!row_view.is_empty(), "there are no rows in the a11y tree");
        let first = &row_view[0].node;
        assert_eq!(first.level, Some(1));
        assert_eq!(first.position_in_set, Some(1));
        assert_eq!(first.size_of_set, Some(VOLUME as usize));
        assert_eq!(first.expanded, Some(false), "the volume is closed");
        assert!(first.actions.contains(AccessActions::EXPAND));
    }

    #[test]
    fn clear_shows_the_empty_state() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        idle(&mut ui);

        let p = bounds(&ui, EMPTY_BUTTON).center();
        click(&mut ui, p, Duration::from_secs(1));
        assert_eq!(tree_node(&ui).flat().len(), 0);
        assert_eq!(row_in_tree(&ui), 0);
        assert!(
            ui.access_tree().find_label(EMPTY).is_some(),
            "the empty state is not readable:\n{}",
            ui.access_tree().dump()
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
                    row_in_tree(&ui) > 0,
                    "empty tree in {preset:?} {appearance:?}"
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
