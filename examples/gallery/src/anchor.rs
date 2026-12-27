//! Publishing a trigger's rectangle to whatever floats above it.
//!
//! An anchored overlay — a tooltip, a popover, a hover card — has to be told
//! *where* its trigger is, in the overlay layer's coordinates
//! ([`silka_widgets::overlay::Anchor`]). That rectangle cannot be known while
//! the view is being built, because a node never learns its own position
//! (`silka_core::tree`); it exists only after the frame's layout has run.
//!
//! The catalogue already solves this for the components that own both halves:
//! `combo_box`, `date_picker` and `menu` each leave a request behind and answer
//! it in a `sync` pass that `silka_widgets::advance` runs once per frame. A
//! component that takes its anchor as a *parameter* — `tooltip`, `popover`,
//! `hover_card` — deliberately has no such pass, because it does not own the
//! trigger and cannot guess which node the application meant.
//!
//! So the application supplies it, and this module is the gallery's copy of
//! that seam: name a trigger with [`silka_core::view::Builder::key`], hand
//! [`track_it`] that key and a signal, and after every layout the signal holds
//! the trigger's rect.
//!
//! ```ignore
//! let anchor = use_signal(Anchor::default);
//! anchor::track_it("trigger", anchor);
//!
//! overlay_layer(button("Delete").key("trigger"))
//!     .overlay(tooltip("Delete permanently").anchor(anchor.get()).open(true))
//! ```
//!
//! ## Why a registry and not a parameter
//!
//! [`sync`] is called from [`crate::shell::forward`], which is handed a
//! `RenderTree` and nothing else — the same signature every animation driver
//! has. A thread-local registry is how a page reaches that pass without the
//! shell growing a parameter for every page that might want one. It is a
//! gallery-local convenience, and it is deliberately **not** in the widget
//! crate: an application that anchors an overlay to a node it owns should say
//! so explicitly rather than through a name lookup.

use std::cell::RefCell;

use silka_core::scheduler::Dirty;
use silka_core::signals::{Key, Signal};
use silka_core::tree::{NodeId, RenderTree};
use silka_widgets::overlay::{anchor_rect, Anchor, OverlayLayer};

thread_local! {
    /// Every trigger the current page asked to have measured.
    ///
    /// Keyed by the node key, so a page that rebuilds ten times a second
    /// registers the same entry ten times and the list stays one long.
    static REQUEST: RefCell<Vec<(Key, Signal<Anchor>)>> = const {
        RefCell::new(Vec::new())
    };
}

/// Publish the rect of the node keyed `key` into `destination` after every layout.
///
/// Safe to call on every rebuild: the entry is replaced, not appended.
pub fn track_it(key: impl Into<Key>, destination: Signal<Anchor>) {
    let key = key.into();
    REQUEST.with(|p| {
        let mut p = p.borrow_mut();
        match p.iter_mut().find(|(k, _)| *k == key) {
            Some(slot) => slot.1 = destination,
            None => p.push((key, destination)),
        }
    });
}

/// Forget every request — only tests need this.
pub fn forget() {
    REQUEST.with(|p| p.borrow_mut().clear());
}

/// Answer every outstanding request against this frame's layout.
///
/// Returns [`Dirty::NONE`] on purpose: writing the signal is what schedules the
/// rebuild, exactly like any other piece of state. Returning a layout flag as
/// well would relayout the whole tree for a value that only one overlay reads.
///
/// A trigger that is no longer mounted resolves to [`Anchor::None`], which is
/// the honest answer — its panel falls back to the centre of the layer instead
/// of to coordinates that meant something two pages ago.
pub fn sync(tree: &RenderTree) -> Dirty {
    REQUEST.with(|p| {
        for (key, destination) in p.borrow().iter() {
            destination.set_if_changed(count_up(tree, key));
        }
    });
    Dirty::NONE
}

/// The anchor for one key: find the node, find the layer above it, subtract.
fn count_up(tree: &RenderTree, key: &Key) -> Anchor {
    let Some(trigger) = find(tree, tree.root(), key) else {
        return Anchor::None;
    };
    match layers(tree, trigger) {
        Some(layer) => anchor_rect(tree, trigger, layer),
        // No overlay layer above the trigger: the page forgot to mount one, and
        // a rect in a coordinate space that does not exist is worse than none.
        None => Anchor::None,
    }
}

/// Depth-first search for the node carrying `key`.
fn find(tree: &RenderTree, id: NodeId, key: &Key) -> Option<NodeId> {
    if tree.key(id).as_ref() == Some(key) {
        return Some(id);
    }
    for child in tree.children(id) {
        if let Some(hit) = find(tree, *child, key) {
            return Some(hit);
        }
    }
    None
}

/// The nearest overlay layer above `id` — the coordinate space an anchor is
/// expressed in.
fn layers(tree: &RenderTree, id: NodeId) -> Option<NodeId> {
    let mut now = tree.parent(id);
    while let Some(n) = now {
        if tree.node_ref::<OverlayLayer>(n).is_some() {
            return Some(n);
        }
        now = tree.parent(n);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::signals::Runtime;
    use silka_core::tree::{BoxConstraints, CrossAlign};
    use silka_core::view::{column, fixed, reconcile, View};
    use silka_paint::{Rect, Size};
    use silka_widgets::overlay_layer;

    const SCREEN: Size = Size::new(400.0, 300.0);

    /// An overlay layer with one 80×24 trigger at its top left.
    fn trigger_in_column(key: &'static str) -> View {
        overlay_layer(column([View::from(fixed(80.0, 24.0).key(key))]).cross(CrossAlign::Start))
            .into()
    }

    fn sample_tree(view: View) -> RenderTree {
        let mut tree = RenderTree::new();
        reconcile(&mut tree, view);
        tree.layout(BoxConstraints::tight(SCREEN));
        tree
    }

    #[test]
    fn the_anchor_is_the_trigger_box_in_layer_coordinates() {
        let rt = Runtime::new();
        let destination = rt.signal(Anchor::None);
        forget();
        track_it("trigger", destination);

        // Inside a column, so the trigger keeps its own size instead of being
        // stretched to the layer the way a layer's direct child is.
        let tree = sample_tree(trigger_in_column("trigger"));
        assert_eq!(sync(&tree), Dirty::NONE, "syncing does not lay out again");

        match destination.get() {
            Anchor::Rect(r) => {
                assert_eq!(r.size, Size::new(80.0, 24.0));
                // The layer is the root here, so layer-local == global.
                assert_eq!(r, Rect::new(0.0, 0.0, 80.0, 24.0));
            }
            other => panic!("the trigger was not measured: {other:?}"),
        }
        forget();
    }

    #[test]
    fn a_missing_trigger_becomes_no_anchor_not_stale_coordinates() {
        let rt = Runtime::new();
        let destination = rt.signal(Anchor::None);
        forget();
        track_it("trigger", destination);

        let exists = sample_tree(trigger_in_column("trigger"));
        sync(&exists);
        assert!(destination.get().is_some());

        // The page moved on; the key is gone.
        let gone = sample_tree(trigger_in_column("other"));
        sync(&gone);
        assert_eq!(destination.get(), Anchor::None);
        forget();
    }

    #[test]
    fn without_an_overlay_layer_there_is_no_anchor() {
        let rt = Runtime::new();
        let destination = rt.signal(Anchor::None);
        forget();
        track_it("trigger", destination);

        // A trigger with no overlay layer above it: there is no coordinate
        // space to answer in.
        let tree = sample_tree(fixed(40.0, 40.0).key("trigger").into());
        sync(&tree);
        assert_eq!(destination.get(), Anchor::None);
        forget();
    }

    #[test]
    fn the_same_request_does_not_pile_up() {
        let rt = Runtime::new();
        forget();
        for _ in 0..10 {
            track_it("trigger", rt.signal(Anchor::None));
        }
        assert_eq!(REQUEST.with(|p| p.borrow().len()), 1);
        forget();
    }
}
