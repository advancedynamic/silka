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
    app("Halo silka").size(420.0, 260.0).run(halaman)
}

/// The whole "application": one centered greeting.
fn halaman(_cx: &BuildCtx) -> View {
    div()
        .justify_center()
        .items_center()
        .gap_2()
        .p_8()
        .child(
            text("Halo, silka")
                .font(FontToken::Title1)
                .text_color(ColorToken::Label)
                .single_line(),
        )
        .child(
            text("Jendela pertamamu sudah jalan.")
                .text_base()
                .text_color(ColorToken::SecondaryLabel)
                .single_line(),
        )
        .into()
}
