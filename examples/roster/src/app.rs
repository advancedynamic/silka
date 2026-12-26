//! The application shell: the roster, plus three overlays layered above it —
//! the invite sheet, the member detail drawer, and the team lead's hover card.

use silka::prelude::*;
use silka::widgets::overlay::Side;
use silka::App;
use silka_core::animation::Tick;
use silka_core::scheduler::Dirty;
use silka_core::tree::RenderTree;

use crate::state::RosterState;
use crate::{detail, invite, roster};

/// The window's title.
pub const TITLE: &str = "Roster — silka";
/// This application's own work after every layout: publishing where the hover
/// card's trigger is, and whether the pointer rests on it.
fn track_triggers(tree: &mut RenderTree, tick: &Tick) -> Dirty {
    crate::anchor::sync(tree) | crate::hover::sync(tree, tick)
}

/// The application: `main` runs it in a window, the tests without one.
pub fn app() -> App {
    silka::app(TITLE)
        .size(900.0, 700.0)
        .min_size(640.0, 480.0)
        .merged_title_bar()
        .provide(RosterState::new)
        .animate(track_triggers)
}

// ---------------------------------------------------------------------------
// The view tree
// ---------------------------------------------------------------------------

/// The whole window: the roster, and the three overlays above it.
pub fn shell(cx: &BuildCtx) -> View {
    let state: RosterState = cx.expect_env();
    scaffold(cx, "Roster")
        .action(appearance_button(cx))
        .body(roster::pane(&active_theme(), state))
        .overlay(invite_sheet(state))
        .overlay(detail_drawer(state))
        .overlay(lead_hover_card(state))
        .into()
}

fn invite_sheet(state: RosterState) -> silka_widgets::Sheet {
    invite::build(
        state.invite_open.get(),
        state.invite_name,
        move || confirm_invite(state),
        move || {
            state.invite_open.set(false);
            state.invite_name.set(String::new());
        },
    )
    .key("invite-sheet")
}

/// Add whatever name is in the draft field to the roster, unless it is blank
/// — the same "trim, bail on empty" rule `silka-inbox`'s composer uses for
/// exactly the same reason: a stray Return must not create a nameless row.
fn confirm_invite(state: RosterState) {
    let name = state.invite_name.peek().trim().to_string();
    if name.is_empty() {
        return;
    }
    let id = state.next_id.peek();
    state.next_id.set(id + 1);
    state.members.update(|members| {
        members.push(crate::data::Member {
            id,
            name,
            role: "New team member".to_string(),
            bio: "Just joined — nothing on file yet.".to_string(),
        })
    });
    state.invite_open.set(false);
    state.invite_name.set(String::new());
}

fn detail_drawer(state: RosterState) -> silka_widgets::Drawer {
    let selected = state.selected.get();
    let member = selected.and_then(|id| state.members.get().into_iter().find(|m| m.id == id));

    let content = match &member {
        Some(m) => {
            let id = m.id;
            detail::panel(
                &silka_core::view::active_theme(),
                m,
                move || remove_member(state, id),
                move || state.selected.set(None),
            )
        }
        None => silka_core::view::fixed(0.0, 0.0).into(),
    };

    drawer(content)
        .key("detail-drawer")
        .open(selected.is_some())
        .side(Side::End)
        .modal(false)
        .label("Member detail")
        .on_dismiss(move || state.selected.set(None))
}

fn remove_member(state: RosterState, id: usize) {
    state
        .members
        .update(|members| members.retain(|m| m.id != id));
    state.selected.set(None);
}

fn lead_hover_card(state: RosterState) -> silka_widgets::HoverCard {
    let lead = state
        .members
        .get()
        .into_iter()
        .find(|m| m.id == crate::data::LEAD_ID);
    let content = match &lead {
        Some(m) => detail::hover_body(&silka_core::view::active_theme(), m),
        None => silka_core::view::fixed(0.0, 0.0).into(),
    };

    hover_card(content)
        .key("lead-hover-card")
        .open(state.hover_open.get())
        .anchor(state.hover_anchor.get())
        .side(Side::Bottom)
        .label(lead.map(|m| m.name).unwrap_or_default())
}
