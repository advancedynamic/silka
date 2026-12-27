use silka::prelude::*;

/// The notes, shared by every page through [`silka::App::provide`].
#[derive(Clone, Copy)]
pub struct Notes {
    items: Signal<Vec<Note>>,
}

#[derive(Clone)]
struct Note {
    id: i64,
    text: String,
}

impl Notes {
    pub fn new(rt: &Runtime) -> Self {
        let items = vec![Note {
            id: 0,
            text: "Rename me in src/notes.rs".to_string(),
        }];
        Self {
            items: rt.signal(items),
        }
    }

    fn add(self, text: &str) {
        let text = text.trim().to_string();
        if text.is_empty() {
            return;
        }
        self.items.update(|items| {
            let id = items.iter().map(|n| n.id + 1).max().unwrap_or(0);
            items.push(Note { id, text });
        });
    }

    fn remove(self, id: i64) {
        self.items.update(|items| items.retain(|n| n.id != id));
    }
}

pub fn page(cx: &BuildCtx) -> View {
    let notes: Notes = cx.expect_env();
    let draft = use_signal(String::new);

    let rows = notes.items.get().into_iter().map(|note| {
        div()
            // The id, not the position: a row keeps its state when another goes.
            .key(Key::num(note.id))
            .flex()
            .items_center()
            .justify_between()
            .child(text(note.text).text_color(ColorToken::Label))
            .child(
                icon_button(IconName::Trash, "Delete note")
                    .variant(ButtonVariant::Ghost)
                    .on_press(move || notes.remove(note.id)),
            )
    });

    let list = div().gap_1().children(rows);
    div()
        .p_6()
        .gap_4()
        .child(
            text_field(draft.get())
                .key("draft")
                .label("New note")
                .placeholder("Write something and press Return")
                .on_change(move |s| draft.set(s.to_string()))
                .on_submit(move |s| {
                    notes.add(s);
                    draft.set(String::new());
                }),
        )
        .child(expanded(scroll_view(list)))
        .into()
}
