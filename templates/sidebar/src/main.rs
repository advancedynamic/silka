mod notes;
mod settings;

use silka::prelude::*;

/// One variant per entry in the sidebar.
#[derive(Clone, Copy, PartialEq)]
enum Page {
    Notes,
    Settings,
}

fn main() -> silka::Result {
    window().run(shell)
}

fn window() -> silka::App {
    app(env!("CARGO_PKG_NAME"))
        .size(900.0, 600.0)
        .min_size(640.0, 420.0)
        .merged_title_bar()
        .theme_file(concat!(env!("CARGO_MANIFEST_DIR"), "/theme.silka"))
        .provide(notes::Notes::new)
}

fn shell(cx: &BuildCtx) -> View {
    let page = use_signal(|| Page::Notes);
    let title = match page.get() {
        Page::Notes => "Notes",
        Page::Settings => "Settings",
    };
    scaffold(cx, title)
        .sidebar(
            navigation(page)
                .heading(env!("CARGO_PKG_NAME"))
                .item(Page::Notes, "Notes")
                .icon(IconName::Star)
                .item(Page::Settings, "Settings")
                .icon(IconName::User),
        )
        .action(appearance_button(cx))
        .body(match page.get() {
            // A component each, so every page keeps its own signals.
            Page::Notes => component("notes", notes::page),
            Page::Settings => component("settings", settings::page),
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka::core::NamedKey;

    #[test]
    fn a_note_can_be_added_and_survives_leaving_the_page() {
        let mut ui = window().test(shell).size(900.0, 600.0);
        ui.click_label("New note").type_text("Buy milk");
        ui.key(NamedKey::Enter).settle();
        assert!(ui.has_label("Buy milk"), "{}", ui.access_dump());

        ui.click_label("Settings").settle();
        assert!(!ui.has_label("Buy milk"));
        ui.click_label("Notes").settle();
        assert!(ui.has_label("Buy milk"));
    }

    #[test]
    fn the_settings_page_switches_to_dark() {
        let mut ui = window().test(shell).size(900.0, 600.0);
        ui.click_label("Settings").settle();
        ui.click_label("Dark").settle();
        let theme = ThemeControl::in_app(ui.ui()).theme();
        assert_eq!(theme.appearance, Appearance::Dark);
    }
}
