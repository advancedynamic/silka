//! Unit tests for the a11y emission pass.
//!
//! The primary verification tool is the **tree dump**: a single string that
//! carries roles, names, layout boxes, actions and focus all at once. If
//! anything shifts — a node disappears, a box is wrong, an action was left
//! unadvertised — the dump changes and the test fails with a diff a human can
//! read.
//!
//! The container used here is this test's own [`Stack`], not the built-in
//! `column`/`row`: what is under test is the **a11y pass**, and its tests must
//! not fail every time the flex engine underneath is retuned.

use silka_paint::{Insets, Point, Size};

use crate::scheduler::Dirty;
use crate::tree::{
    AccessActions, AccessNode, AccessRole, AccessToggled, Axis, BoxConstraints, LayoutCtx,
    RenderNode, RenderTree,
};
use crate::view::{fixed, pad, reconcile, viewport, Builder, View, ViewNode};

use super::{AccessAction, AccessEntry, AccessLive};

// ---------------------------------------------------------------------------
// Test fixtures
// ---------------------------------------------------------------------------

/// A simple container: stacks its children along one axis, with no spacing.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Stack {
    axis: Axis,
}

impl RenderNode for Stack {
    fn layout(&mut self, ctx: &mut LayoutCtx<'_>, constraints: BoxConstraints) -> Size {
        let child = ctx.child_count();
        let loose = match self.axis {
            Axis::Vertical => BoxConstraints::new(0.0, constraints.max_width, 0.0, f32::INFINITY),
            Axis::Horizontal => {
                BoxConstraints::new(0.0, f32::INFINITY, 0.0, constraints.max_height)
            }
        };
        let mut main_axis = 0.0f32;
        let mut cross = 0.0f32;
        let mut size = Vec::with_capacity(child);
        for i in 0..child {
            let s = ctx.layout_child(ctx.child(i), loose);
            main_axis += self.axis.main_of(s);
            cross = cross.max(self.axis.cross_of(s));
            size.push(s);
        }
        let mut position = 0.0f32;
        for (i, s) in size.iter().copied().enumerate() {
            let offset = match self.axis {
                Axis::Vertical => Point::new(0.0, position),
                Axis::Horizontal => Point::new(position, 0.0),
            };
            ctx.place_child(ctx.child(i), offset);
            position += self.axis.main_of(s);
        }
        constraints.constrain(self.axis.size_of(main_axis, cross))
    }

    fn access(&self, node: &mut AccessNode) {
        node.role = AccessRole::Group;
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct StackProps {
    axis: Axis,
}

impl ViewNode for StackProps {
    fn build(&self) -> Box<dyn RenderNode> {
        Box::new(Stack { axis: self.axis })
    }

    fn update(&self, node: &mut dyn RenderNode) -> Dirty {
        let n = node.downcast_mut::<Stack>().expect("same view type");
        if n.axis != self.axis {
            n.axis = self.axis;
            return Dirty::LAYOUT | Dirty::PAINT;
        }
        Dirty::NONE
    }
}

fn stack<C: Into<View>>(axis: Axis, children: impl IntoIterator<Item = C>) -> Builder<StackProps> {
    Builder::new(StackProps { axis }).children(children)
}

fn column<C: Into<View>>(children: impl IntoIterator<Item = C>) -> Builder<StackProps> {
    stack(Axis::Vertical, children)
}

fn row<C: Into<View>>(children: impl IntoIterator<Item = C>) -> Builder<StackProps> {
    stack(Axis::Horizontal, children)
}

/// A leaf that behaves like a real control: it has a name, a value, actions
/// and state. It stands in for what every widget in `KOMPONEN.md` must fill
/// in.
#[derive(Debug, Clone, PartialEq)]
struct Control {
    size: Size,
    node: AccessNode,
}

impl RenderNode for Control {
    fn layout(&mut self, _ctx: &mut LayoutCtx<'_>, constraints: BoxConstraints) -> Size {
        constraints.constrain(self.size)
    }

    fn access(&self, node: &mut AccessNode) {
        node.clone_from(&self.node);
    }
}

#[derive(Debug, Clone, PartialEq)]
struct ControlProps {
    size: Size,
    node: AccessNode,
}

impl ViewNode for ControlProps {
    fn build(&self) -> Box<dyn RenderNode> {
        Box::new(Control {
            size: self.size,
            node: self.node.clone(),
        })
    }

    fn update(&self, node: &mut dyn RenderNode) -> Dirty {
        let n = node.downcast_mut::<Control>().expect("same view type");
        let mut dirty = Dirty::NONE;
        if n.size != self.size {
            n.size = self.size;
            dirty |= Dirty::LAYOUT | Dirty::PAINT;
        }
        if n.node != self.node {
            n.node.clone_from(&self.node);
            dirty |= Dirty::PAINT;
        }
        dirty
    }
}

fn control(w: f32, h: f32, node: AccessNode) -> View {
    View::new(ControlProps {
        size: Size::new(w, h),
        node,
    })
}

fn button(name: &str) -> View {
    control(
        120.0,
        32.0,
        AccessNode::with_role(AccessRole::Button)
            .label(name)
            .with_actions(AccessActions::CLICK | AccessActions::FOCUS),
    )
}

fn window(w: f32, h: f32) -> BoxConstraints {
    BoxConstraints::tight(Size::new(w, h))
}

fn child(tree: &RenderTree, id: crate::tree::NodeId, i: usize) -> crate::tree::NodeId {
    tree.children(id)[i]
}

// ---------------------------------------------------------------------------
// Tree dump
// ---------------------------------------------------------------------------

#[test]
fn the_dump_holds_role_name_box_and_actions() {
    let mut tree = RenderTree::new();
    tree.set_root_label("Report");
    reconcile(
        &mut tree,
        pad(
            Insets::all(10.0),
            column([
                View::from(fixed(120.0, 24.0).label("Title")),
                button("Save"),
            ]),
        ),
    );
    tree.layout(window(300.0, 200.0));

    assert_eq!(
        tree.access_tree(None).dump(),
        "\
window \"Report\" [0,0 300x200] *focus
  container [0,0 300x200]
    group [10,10 280x180]
      label \"Title\" [10,10 120x24]
      button \"Save\" [10,34 120x32] actions=click|focus
"
    );
}

#[test]
fn the_dump_marks_value_state_and_focus() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        row([
            control(
                80.0,
                20.0,
                AccessNode::with_role(AccessRole::CheckBox)
                    .label("Archive")
                    .toggled(AccessToggled::Mixed)
                    .with_actions(AccessActions::CLICK | AccessActions::FOCUS),
            ),
            control(
                80.0,
                20.0,
                AccessNode::with_role(AccessRole::TextInput)
                    .label("Name")
                    .value("Budi")
                    .disabled(true),
            ),
        ]),
    );
    tree.layout(window(200.0, 100.0));

    let check = child(&tree, child(&tree, tree.root(), 0), 0);

    assert_eq!(
        tree.access_tree(Some(check)).dump(),
        "\
window [0,0 200x100]
  group [0,0 200x100]
    checkbox \"Archive\" [0,0 80x20] actions=click|focus toggled=mixed *focus
    text_input \"Name\" =\"Budi\" [80,0 80x20] disabled
"
    );
}

// ---------------------------------------------------------------------------
// Bounds come from layout
// ---------------------------------------------------------------------------

#[test]
fn bounds_come_from_the_layout_result_not_the_widget() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, pad(Insets::all(10.0), column([button("Save")])));
    tree.layout(window(400.0, 400.0));

    let a11y = tree.access_tree(None);
    let entry = a11y
        .find_label("Save")
        .expect("the button is in the a11y tree");
    assert_eq!(entry.bounds.origin, Point::new(10.0, 10.0));
    assert_eq!(entry.bounds.size, Size::new(120.0, 32.0));

    // Move the content: the a11y box must follow, without the widget changing
    // anything.
    reconcile(&mut tree, pad(Insets::all(40.0), column([button("Save")])));
    tree.perform_layout(window(400.0, 400.0));
    let a11y = tree.access_tree(None);
    let entry = a11y.find_label("Save").expect("the button is still there");
    assert_eq!(entry.bounds.origin, Point::new(40.0, 40.0));
}

#[test]
fn a11y_boxes_follow_the_viewport_scroll() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, viewport(column([button("Row")])));
    tree.layout(window(200.0, 100.0));
    assert_eq!(
        tree.access_tree(None)
            .find_label("Row")
            .expect("present")
            .bounds
            .origin,
        Point::new(0.0, 0.0)
    );

    reconcile(&mut tree, viewport(column([button("Row")])).scroll(30.0));
    tree.perform_layout(window(200.0, 100.0));
    assert_eq!(
        tree.access_tree(None)
            .find_label("Row")
            .expect("present")
            .bounds
            .origin,
        Point::new(0.0, -30.0),
        "the screen reader must see the same position that is drawn"
    );
}

// ---------------------------------------------------------------------------
// The node contract
// ---------------------------------------------------------------------------

#[test]
fn the_viewport_announces_scroll_actions() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, viewport(fixed(10.0, 10.0)));
    tree.layout(window(100.0, 100.0));

    let a11y = tree.access_tree(None);
    let vp = a11y
        .find_role(AccessRole::ScrollView)
        .expect("the viewport appears as a scroll view");
    assert!(vp.node.actions.contains(AccessActions::SCROLL));
}

#[test]
fn structural_containers_declare_themselves_structural() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, pad(Insets::all(4.0), fixed(10.0, 10.0)));
    tree.layout(window(100.0, 100.0));

    let a11y = tree.access_tree(None);
    let padding = a11y
        .find_role(AccessRole::Container)
        .expect("padding is a structural container");
    assert!(padding.node.role.is_structural());
    assert!(padding.node.label.is_none());
}

#[test]
fn a_hidden_node_removes_its_whole_subtree() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        column([
            button("Visible"),
            View::from(pad(
                Insets::all(2.0),
                control(
                    10.0,
                    10.0,
                    AccessNode::with_role(AccessRole::Image)
                        .label("decoration")
                        .hidden(true),
                ),
            )),
        ]),
    );
    tree.layout(window(200.0, 200.0));

    let a11y = tree.access_tree(None);
    assert!(a11y.find_label("Visible").is_some());
    assert!(
        a11y.find_label("decoration").is_none(),
        "a hidden node disappears from the a11y tree"
    );
    assert!(
        a11y.find_role(AccessRole::Image).is_none(),
        "its descendants disappear too"
    );
    // The render tree is still intact — only the a11y view loses them.
    assert!(tree.len() > a11y.len());
}

#[test]
fn the_root_never_disappears_even_when_the_tree_is_empty() {
    let tree = RenderTree::new();
    let a11y = tree.access_tree(None);
    assert_eq!(a11y.len(), 1);
    assert_eq!(a11y.root(), tree.root());
    assert_eq!(a11y.focus(), tree.root(), "focus falls back to the window");
    assert!(a11y.is_empty());
}

// ---------------------------------------------------------------------------
// Focus
// ---------------------------------------------------------------------------

#[test]
fn focus_falls_back_to_the_root_when_its_node_is_dead() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column([button("A"), button("B")]));
    tree.layout(window(200.0, 200.0));
    let b = child(&tree, child(&tree, tree.root(), 0), 1);
    assert_eq!(tree.access_tree(Some(b)).focus(), b);

    // Rebuild without button B: focus must not point at a ghost.
    reconcile(&mut tree, column([button("A")]));
    tree.perform_layout(window(200.0, 200.0));
    assert_eq!(tree.access_tree(Some(b)).focus(), tree.root());
}

#[test]
fn focus_order_follows_reading_order_not_coordinates() {
    let mut tree = RenderTree::new();
    reconcile(
        &mut tree,
        column([
            View::from(fixed(10.0, 10.0).label("not a control")),
            button("One"),
            control(
                10.0,
                10.0,
                AccessNode::with_role(AccessRole::Button)
                    .label("Off")
                    .with_actions(AccessActions::FOCUS)
                    .disabled(true),
            ),
            button("Two"),
        ]),
    );
    tree.layout(window(200.0, 200.0));

    let a11y = tree.access_tree(None);
    let name: Vec<&str> = a11y
        .focus_order()
        .filter_map(|id| a11y.get(id)?.node.label.as_deref())
        .collect();
    assert_eq!(
        name,
        ["One", "Two"],
        "a disabled node is not part of the Tab order"
    );
}

// ---------------------------------------------------------------------------
// Deltas
// ---------------------------------------------------------------------------

#[test]
fn the_first_snapshot_is_always_a_full_tree() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column([button("Save")]));
    tree.layout(window(200.0, 200.0));

    let a11y = tree.access_tree(None);
    let update = a11y.changes_since(None);
    assert!(update.full);
    assert_eq!(update.changed.len(), a11y.len());
    assert!(update.removed.is_empty());
    assert!(!update.is_empty());
}

#[test]
fn a_frame_without_changes_sends_nothing() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column([button("Save")]));
    tree.layout(window(200.0, 200.0));

    let before = tree.access_tree(None);
    let after = tree.access_tree(None);
    let update = after.changes_since(Some(&before));
    assert!(
        update.is_empty(),
        "the screen reader must not be woken without a reason"
    );
    assert!(!update.full);
}

#[test]
fn only_changed_nodes_are_sent() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column([button("Save"), button("Cancel")]));
    tree.layout(window(200.0, 200.0));
    let before = tree.access_tree(None);

    reconcile(&mut tree, column([button("Save"), button("Close")]));
    tree.perform_layout(window(200.0, 200.0));
    let after = tree.access_tree(None);

    let update = after.changes_since(Some(&before));
    let name: Vec<Option<&str>> = update
        .changed
        .iter()
        .map(|e: &AccessEntry| e.node.label.as_deref())
        .collect();
    assert_eq!(name, [Some("Close")]);
    assert!(update.removed.is_empty());
}

#[test]
fn a_node_that_becomes_live_is_sent_and_reaches_accesskit() {
    // A node turning live is exactly the "toast appeared" event: the
    // announcement only happens if the change reaches the platform, so the
    // diff must catch `live` like it catches a label.
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column([button("Save")]));
    tree.layout(window(200.0, 200.0));
    let before = tree.access_tree(None);

    let mut live_node = AccessNode::with_role(AccessRole::Button)
        .label("Save")
        .with_actions(AccessActions::CLICK | AccessActions::FOCUS);
    live_node.live = AccessLive::Assertive;
    reconcile(&mut tree, column([control(120.0, 32.0, live_node)]));
    tree.perform_layout(window(200.0, 200.0));
    let after = tree.access_tree(None);

    let update = after.changes_since(Some(&before));
    assert_eq!(
        update.changed.len(),
        1,
        "a live change must count as a node change"
    );

    // …and the AccessKit side really receives the polite/announce bit.
    let ak = update.to_tree_update(1.0);
    let id = after.find_label("Save").expect("present").id;
    let (_, node) = ak
        .nodes
        .iter()
        .find(|(kid, _)| *kid == crate::access::accesskit_id(id))
        .expect("the node is sent");
    assert_eq!(node.live(), Some(accesskit::Live::Assertive));
}

#[test]
fn live_defaults_to_off_and_is_still_sent_as_off() {
    // `Off` is a statement, not an absence: it must reach AccessKit as `Off`
    // so a screen reader never treats an unmarked subtree as live.
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column([button("Save")]));
    tree.layout(window(200.0, 200.0));

    let a11y = tree.access_tree(None);
    let id = a11y.find_label("Save").expect("present").id;
    let ak = a11y.to_tree_update(1.0);
    let (_, node) = ak
        .nodes
        .iter()
        .find(|(kid, _)| *kid == crate::access::accesskit_id(id))
        .expect("the node is sent");
    assert_eq!(node.live(), Some(accesskit::Live::Off));
}

#[test]
fn a_removed_node_brings_along_its_changed_parent() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column([button("A"), button("B")]));
    tree.layout(window(200.0, 200.0));
    let before = tree.access_tree(None);
    let container = child(&tree, tree.root(), 0);
    let b = child(&tree, container, 1);

    reconcile(&mut tree, column([button("A")]));
    tree.perform_layout(window(200.0, 200.0));
    let after = tree.access_tree(None);

    let update = after.changes_since(Some(&before));
    assert_eq!(update.removed, [b]);
    assert!(
        update.changed.iter().any(|e| e.id == container),
        "the parent must be included so the platform knows its child is gone"
    );
}

#[test]
fn a_focus_move_alone_is_still_sent() {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, column([button("A"), button("B")]));
    tree.layout(window(200.0, 200.0));
    let before = tree.access_tree(None);

    let b = child(&tree, child(&tree, tree.root(), 0), 1);
    let after = tree.access_tree(Some(b));

    let update = after.changes_since(Some(&before));
    assert!(update.changed.is_empty(), "no node changed its content");
    assert!(update.focus_changed);
    assert!(!update.is_empty(), "a focus move must be announced");
}

#[test]
fn a_tree_from_another_window_counts_as_a_new_tree() {
    let mut a = RenderTree::new();
    reconcile(&mut a, column([button("A")]));
    a.layout(window(200.0, 200.0));

    let mut b = RenderTree::new();
    reconcile(&mut b, column([button("A")]));
    b.layout(window(200.0, 200.0));

    let update = b
        .access_tree(None)
        .changes_since(Some(&a.access_tree(None)));
    assert!(
        update.full,
        "node ids from another window must not be matched"
    );
}

// ---------------------------------------------------------------------------
// Vocabulary
// ---------------------------------------------------------------------------

#[test]
fn action_capabilities_and_requests_cover_each_other() {
    assert_eq!(AccessAction::Click.capability(), AccessActions::CLICK);
    assert_eq!(AccessAction::Blur.capability(), AccessActions::FOCUS);
    assert_eq!(
        AccessAction::ScrollDown.capability(),
        AccessActions::SCROLL,
        "every scroll direction relies on one capability"
    );
}

#[test]
fn actions_is_a_bitset_with_stable_names() {
    let mut a = AccessActions::CLICK;
    a |= AccessActions::FOCUS;
    assert!(a.contains(AccessActions::CLICK | AccessActions::FOCUS));
    assert!(!a.contains(AccessActions::SCROLL));
    assert_eq!(format!("{a:?}"), "AccessActions(click|focus)");
    assert_eq!(format!("{:?}", AccessActions::NONE), "AccessActions(none)");
    a.remove(AccessActions::CLICK);
    assert_eq!(a, AccessActions::FOCUS);
}

#[test]
fn the_default_node_is_an_unnamed_container() {
    let n = AccessNode::new();
    assert_eq!(n.role, AccessRole::Container);
    assert!(n.label.is_none());
    assert!(n.actions.is_empty());
    assert!(!n.is_focusable());
}

// ---------------------------------------------------------------------------
// The AccessKit bridge
// ---------------------------------------------------------------------------

#[cfg(feature = "accesskit")]
mod accesskit_bridge {
    use super::*;
    use crate::access::{accesskit, accesskit_id};

    #[test]
    fn tree_update_carries_role_name_and_physical_pixel_box() {
        let mut tree = RenderTree::new();
        tree.set_root_label("Report");
        reconcile(&mut tree, pad(Insets::all(10.0), column([button("Save")])));
        tree.layout(window(300.0, 200.0));

        let a11y = tree.access_tree(None);
        let update = a11y.to_tree_update(2.0);

        assert_eq!(update.focus, accesskit_id(a11y.root()));
        assert_eq!(update.tree.as_ref().map(|t| t.root), Some(update.focus));
        assert_eq!(
            update.tree.as_ref().and_then(|t| t.toolkit_name.as_deref()),
            Some("silka")
        );

        let button_id = a11y.find_label("Save").expect("present").id;
        let (_, node) = update
            .nodes
            .iter()
            .find(|(id, _)| *id == accesskit_id(button_id))
            .expect("the button is sent as well");
        assert_eq!(node.role(), accesskit::Role::Button);
        assert_eq!(node.label(), Some("Save"));
        assert!(node.supports_action(accesskit::Action::Click));
        assert!(node.supports_action(accesskit::Action::Focus));
        // Logical points (10,10) 120×32 on a Retina display.
        assert_eq!(
            node.bounds(),
            Some(accesskit::Rect::new(20.0, 20.0, 260.0, 84.0))
        );
    }

    #[test]
    fn structural_containers_map_to_generic_container() {
        let mut tree = RenderTree::new();
        reconcile(&mut tree, pad(Insets::all(4.0), fixed(10.0, 10.0)));
        tree.layout(window(100.0, 100.0));

        let a11y = tree.access_tree(None);
        let padding = a11y.find_role(AccessRole::Container).expect("present");
        let update = a11y.to_tree_update(1.0);
        let (_, node) = update
            .nodes
            .iter()
            .find(|(id, _)| *id == accesskit_id(padding.id))
            .expect("present");
        assert_eq!(node.role(), accesskit::Role::GenericContainer);
    }

    #[test]
    fn an_id_is_never_inherited_by_a_reused_slot() {
        let mut tree = RenderTree::new();
        reconcile(&mut tree, column([button("A")]));
        tree.layout(window(200.0, 200.0));
        let old = child(&tree, child(&tree, tree.root(), 0), 0);

        tree.remove_subtree(old);
        reconcile(&mut tree, column([button("A")]));
        tree.perform_layout(window(200.0, 200.0));
        let new = child(&tree, child(&tree, tree.root(), 0), 0);

        assert_eq!(new.index(), old.index(), "the arena slot is reused");
        assert_ne!(
            accesskit_id(new),
            accesskit_id(old),
            "the a11y id must include the generation, or the screen reader addresses the wrong node"
        );
    }

    #[test]
    fn a_delta_does_not_carry_the_tree_data_again() {
        let mut tree = RenderTree::new();
        reconcile(&mut tree, column([button("A"), button("B")]));
        tree.layout(window(200.0, 200.0));
        let before = tree.access_tree(None);

        reconcile(&mut tree, column([button("A"), button("C")]));
        tree.perform_layout(window(200.0, 200.0));
        let update = tree.access_tree(None).changes_since(Some(&before));
        let ak = update.to_tree_update(1.0);
        assert!(ak.tree.is_none(), "only a full update carries a Tree");
        assert_eq!(ak.nodes.len(), 1);
    }

    #[test]
    fn action_requests_are_translated_and_validated() {
        let mut tree = RenderTree::new();
        reconcile(&mut tree, column([button("Save")]));
        tree.layout(window(200.0, 200.0));
        let a11y = tree.access_tree(None);
        let button_id = a11y.find_label("Save").expect("present").id;

        let is_valid = accesskit::ActionRequest {
            action: accesskit::Action::Click,
            target_tree: accesskit::TreeId::ROOT,
            target_node: accesskit_id(button_id),
            data: None,
        };
        let req = a11y
            .action_request(&is_valid)
            .expect("a valid request is accepted");
        assert_eq!(req.target, button_id);
        assert_eq!(req.action, AccessAction::Click);

        // An action that node does not advertise is rejected, not forwarded.
        let invalid = accesskit::ActionRequest {
            action: accesskit::Action::Increment,
            target_tree: accesskit::TreeId::ROOT,
            target_node: accesskit_id(button_id),
            data: None,
        };
        assert!(a11y.action_request(&invalid).is_none());

        // A node that died one frame ago is rejected too.
        let ghost = accesskit::ActionRequest {
            action: accesskit::Action::Click,
            target_tree: accesskit::TreeId::ROOT,
            target_node: accesskit::NodeId(u64::MAX),
            data: None,
        };
        assert!(a11y.action_request(&ghost).is_none());
    }

    #[test]
    fn the_new_value_comes_with_a_set_value_request() {
        let mut tree = RenderTree::new();
        reconcile(
            &mut tree,
            column([control(
                100.0,
                20.0,
                AccessNode::with_role(AccessRole::TextInput)
                    .label("Name")
                    .with_actions(AccessActions::SET_VALUE | AccessActions::FOCUS),
            )]),
        );
        tree.layout(window(200.0, 200.0));
        let a11y = tree.access_tree(None);
        let field = a11y.find_label("Name").expect("present").id;

        let req = a11y
            .action_request(&accesskit::ActionRequest {
                action: accesskit::Action::SetValue,
                target_tree: accesskit::TreeId::ROOT,
                target_node: accesskit_id(field),
                data: Some(accesskit::ActionData::Value("Budi".into())),
            })
            .expect("valid request");
        assert_eq!(req.action, AccessAction::SetValue);
        assert_eq!(req.value.as_deref(), Some("Budi"));
    }
}
