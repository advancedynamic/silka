//! Step 2 of `docs/TUTORIAL.md`: **the first window**.
//!
//! The smallest silka application: a real window, a real GPU frame, real text,
//! and nothing else. It exists so the tutorial's opening snippet is compiled by
//! CI like any other code.
//!
//! ```text
//! cargo run -p silka-todo --bin first_window
//! ```

use silka::prelude::*;

fn main() -> silka::Result {
    app("Hello silka").size(420.0, 260.0).run(page)
}

/// The whole "application": one centered greeting.
fn page(_cx: &BuildCtx) -> View {
    div()
        .justify_center()
        .items_center()
        .gap_2()
        .p_8()
        .child(
            text("Hello, silka")
                .font(FontToken::Title1)
                .text_color(ColorToken::Label)
                .single_line(),
        )
        .child(
            text("Your first window is running.")
                .text_base()
                .text_color(ColorToken::SecondaryLabel)
                .single_line(),
        )
        .into()
}
