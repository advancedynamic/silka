use silka::prelude::*;

fn main() -> silka::Result {
    window().run(counter)
}

fn window() -> silka::App {
    app(env!("CARGO_PKG_NAME"))
        .size(420.0, 280.0)
        .theme_file(concat!(env!("CARGO_MANIFEST_DIR"), "/theme.silka"))
}

fn counter(_cx: &BuildCtx) -> View {
    let count = use_signal(|| 0);
    div()
        .p_8()
        .gap_4()
        .items_center()
        .justify_center()
        .child(
            text(format!("Count: {}", count.get()))
                .font(FontToken::Title1)
                .text_color(ColorToken::Label),
        )
        .child(button("Add").on_press(move || count.set(count.get() + 1)))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_button_counts() {
        let mut ui = window().test(counter);
        ui.click_label("Add").settle();
        assert!(ui.has_label("Count: 1"));
    }
}
