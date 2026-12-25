//! The inbox pane: an ordinary, one-directional [`silka_widgets::list()`] of
//! conversations. Unremarkable next to [`crate::thread`] on purpose — it is
//! here to show that the *other*, already-proven shape of this component
//! still works beside the new one, not to prove anything new itself.

use silka_core::tree::CrossAlign;
use silka_core::view::{column, row, View};
use silka_theme::{ColorToken, Theme};
use silka_widgets::{avatar, list_in, spacer, text, ListState};

use crate::data::{self, Conversation};

/// Height of one conversation row.
pub const ROW_EXTENT: f32 = 48.0;
/// The a11y name of the whole list.
pub const LABEL: &str = "Conversations";

/// The conversation list. `state.selected()` **is** the active conversation
/// — there is no separate signal for it, so the list's own selection and
/// which thread is showing can never disagree with each other.
pub fn pane(t: &Theme, state: ListState) -> View {
    let theme = *t;
    let body = list_in(t, state, data::CONVERSATIONS.len(), move |i| {
        row_view(&theme, data::CONVERSATIONS[i], state.selected() == Some(i))
    })
    .source_list()
    .item_extent(ROW_EXTENT)
    .selectable(true)
    .label(LABEL);

    // Handed back bare, not wrapped in a `column`: a column sizes itself to
    // its child's own content height, and a `list` (a `scroll_view` inside)
    // has none of its own to report — it needs the caller's bound directly,
    // the same "wrap it in `expanded`, do not just nest another box around
    // it" rule `crate::app::shell` already follows for this pane.
    View::from(body)
}

fn row_view(t: &Theme, conv: Conversation, selected: bool) -> View {
    let mut portrait = avatar(conv.name).md();
    if selected {
        // The default disc is a tint of the accent, which is what it sits on.
        portrait = portrait.tint(ColorToken::OnAccent).ink(ColorToken::Accent);
    }
    let (name, detail) = if selected {
        (t.color.on_accent, t.color.on_accent)
    } else {
        (t.color.label, t.color.secondary_label)
    };
    let last = data::message_at(conv.id, data::history_len(conv.id) - 1);
    let preview = if last.from_me {
        format!("You: {}", last.text)
    } else {
        last.text.clone()
    };

    row([
        View::from(portrait),
        View::from(
            column([
                View::from(
                    text(conv.name)
                        .size(t.typography.callout.size)
                        .weight(silka_text::FontWeight::SEMIBOLD)
                        .color(name)
                        .single_line(),
                ),
                View::from(
                    text(preview)
                        .size(t.typography.footnote.size)
                        .color(detail)
                        .single_line(),
                ),
            ])
            .spacing(t.space(0.5))
            .cross(CrossAlign::Start),
        ),
        View::from(spacer()),
        View::from(
            text(data::relative_time(last.minutes_ago))
                .size(t.typography.caption1.size)
                .color(detail)
                .single_line(),
        ),
    ])
    .spacing(t.space(3.0))
    .cross(CrossAlign::Center)
    .px_3()
    .into()
}
