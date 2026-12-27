//! What `app()` and `scaffold()` promise, checked without a window.

use silka::paint::{Color, Command};
use silka::prelude::*;
use silka::testing::Simulator;
use silka::widgets::{active_fonts, Fonts};

fn counter(_cx: &BuildCtx) -> View {
    let count = use_signal(|| 0);
    div()
        .p_8()
        .child(text(format!("Count: {}", count.get())))
        .child(button("Add").on_press(move || count.set(count.get() + 1)))
        .into()
}

#[test]
fn a_button_changes_what_is_on_screen() {
    let mut ui = app("Counter").test(counter);
    assert!(ui.has_label("Count: 0"));
    ui.click_label("Add").settle();
    assert!(ui.has_label("Count: 1"), "{}", ui.access_dump());
}

#[test]
fn text_is_drawn_without_any_setup() {
    let ui = app("Counter").test(counter);
    let runs = ui
        .scene()
        .commands()
        .iter()
        .filter(|c| matches!(c, silka::paint::Command::GlyphRun(_)))
        .count();
    assert!(runs >= 2, "the label and the button both draw text");
}

#[test]
fn the_defaults_are_a_compact_cupertino_window() {
    let ui = app("Counter").headless(counter);
    let theme = ThemeControl::in_app(&ui).theme();
    assert_eq!(theme.preset, Preset::Cupertino);
    assert_eq!(theme.density, Density::Compact);
}

#[test]
fn theme_arguments_are_read_and_others_ignored() {
    let theme = |args: &[&str]| {
        let args = args.iter().map(|s| s.to_string());
        let ui = app("Counter").theme_args_from(args).headless(counter);
        ThemeControl::in_app(&ui).theme()
    };
    assert_eq!(theme(&["--preset", "tailwind"]).preset, Preset::Tailwind);
    assert_eq!(theme(&["--preset", "shadcn"]).preset, Preset::Tailwind);
    assert_eq!(theme(&["--preset", "nonsense"]).preset, Preset::Cupertino);
    assert_eq!(theme(&["--preset"]).preset, Preset::Cupertino);

    let t = theme(&[
        "--open",
        "file.txt",
        "--appearance",
        "dark",
        "--density",
        "comfortable",
    ]);
    assert_eq!(t.appearance, Appearance::Dark);
    assert_eq!(t.density, Density::Comfortable);
}

#[test]
fn provided_values_reach_every_component() {
    #[derive(Clone, Copy)]
    struct Session {
        user: Signal<String>,
    }
    let ui = app("Mail")
        .provide(|rt| Session {
            user: rt.signal("Ada".to_string()),
        })
        .test(|_cx| {
            component("greeting", |cx| {
                let session: Session = cx.expect_env();
                text(format!("Hello, {}", session.user.get())).into()
            })
        });
    assert!(ui.has_label("Hello, Ada"));
}

#[test]
fn the_screen_scale_reaches_the_text_engine() {
    let fonts = Fonts::bundled_only();
    let mut ui = app("Counter").fonts(fonts).headless(counter);
    ui.frame();
    let scale: Signal<silka::core::ScaleFactor> = ui.env().unwrap();
    scale.set(silka::core::ScaleFactor(2.0));
    ui.frame();
    assert_eq!(active_fonts().scale_factor(), 2.0);
}

#[test]
fn an_animator_of_its_own_runs_next_to_the_widgets() {
    let ticks = std::rc::Rc::new(std::cell::Cell::new(0));
    let seen = ticks.clone();
    let mut ui = app("Counter")
        .animate(move |_, _| {
            seen.set(seen.get() + 1);
            silka::core::Dirty::NONE
        })
        .test(counter);
    ui.click_label("Add").settle();
    assert!(ticks.get() > 0);
}

// -- scaffold ---------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Inbox,
    Archive,
}

fn mail(cx: &BuildCtx) -> View {
    let page = use_signal(|| Page::Inbox);
    let confirm = use_signal(|| false);
    scaffold(cx, "Mail")
        .sidebar(
            navigation(page)
                .heading("Postbox")
                .section("Mailboxes")
                .item(Page::Inbox, "Inbox")
                .icon(IconName::Bell)
                .badge("3")
                .item(Page::Archive, "Archive"),
        )
        .action(appearance_button(cx))
        .action(button("Empty").on_press(move || confirm.set(true)))
        .status("Up to date")
        .overlay(
            dialog("Empty the mailbox?")
                .open(confirm.get())
                .cancel("Keep", move || confirm.set(false)),
        )
        .body(match page.get() {
            Page::Inbox => component("inbox", |_cx| {
                let read = use_signal(|| 0);
                div()
                    .child(text(format!("Read: {}", read.get())))
                    .child(button("Read one").on_press(move || read.set(read.get() + 1)))
                    .into()
            }),
            Page::Archive => component("archive", |_cx| text("Nothing archived").into()),
        })
        .into()
}

fn mail_window() -> Simulator {
    let mut ui = app("Mail").merged_title_bar().test(mail).size(900.0, 600.0);
    ui.settle();
    ui
}

#[test]
fn the_scaffold_shows_every_part() {
    let ui = mail_window();
    for label in [
        "Mail",
        "Postbox",
        "Mailboxes",
        "Inbox",
        "Archive",
        "Up to date",
        "Read: 0",
    ] {
        assert!(
            ui.has_label(label),
            "{label:?} is missing:\n{}",
            ui.access_dump()
        );
    }
}

#[test]
fn the_sidebar_switches_the_body() {
    let mut ui = mail_window();
    ui.click_label("Archive").settle();
    assert!(ui.has_label("Nothing archived"));
    assert!(!ui.has_label("Read: 0"));
}

#[test]
fn folding_the_sidebar_gives_its_room_to_the_body() {
    let mut ui = mail_window();
    let before = ui.bounds_of("Read: 0").unwrap().origin.x;
    ui.click_label("Toggle sidebar").settle();
    let after = ui.bounds_of("Read: 0").unwrap().origin.x;
    assert!(after < before - 100.0, "from {before} to {after}");
}

#[test]
fn a_dialog_floats_over_the_whole_window() {
    let mut ui = mail_window();
    assert!(!ui.has_label("Empty the mailbox?"));
    ui.click_label("Empty").settle();
    let dialog = ui
        .bounds_of("Empty the mailbox?")
        .expect("the dialog is open");
    let middle = dialog.center().x;
    assert!(
        (middle - 450.0).abs() < 1.0,
        "centred on the window: {middle}"
    );
}

#[test]
fn the_appearance_button_switches_and_keeps_page_state() {
    let mut ui = mail_window();
    ui.click_label("Read one").settle();
    ui.click_label("Switch to dark mode").settle();
    let control = ThemeControl::in_app(ui.ui());
    assert_eq!(control.theme().appearance, Appearance::Dark);
    assert!(ui.has_label("Read: 1"), "{}", ui.access_dump());
    assert!(ui.has_label("Switch to light mode"));
}

#[test]
fn a_scaffold_alone_is_a_title_bar_and_a_body() {
    let mut ui = app("Note")
        .test(|cx| scaffold(cx, "Note").body(text("Hello")).into())
        .size(400.0, 300.0);
    ui.settle();
    assert!(ui.has_label("Note") && ui.has_label("Hello"));
    assert!(!ui.has_label("Toggle sidebar"));
}

#[test]
fn a_view_that_never_mentions_the_theme_still_follows_it() {
    let mut ui = app("Counter").appearance(Appearance::Light).test(counter);
    ui.frame();
    let drawn = |ui: &Simulator, color: Color| {
        ui.ui()
            .scene()
            .commands()
            .iter()
            .any(|c| matches!(c, Command::Quad(q) if q.background == color))
    };
    let light = ThemeControl::in_app(ui.ui()).theme();
    assert!(drawn(&ui, light.color.accent));

    ThemeControl::in_app(ui.ui()).set_preset(Preset::Tailwind);
    ui.settle();
    let tailwind = ThemeControl::in_app(ui.ui()).theme();
    assert_ne!(tailwind.color.accent, light.color.accent);
    assert!(drawn(&ui, tailwind.color.accent));
}

#[test]
fn a_control_is_measured_again_when_the_theme_resizes_it() {
    let view = |_cx: &BuildCtx| -> View {
        div()
            .items_center()
            .justify_center()
            .child(button("Add"))
            .into()
    };
    let size = |ui: &Simulator| ui.bounds_of("Add").expect("on screen").size;
    for density in [Density::Comfortable, Density::Compact] {
        let mut fresh = app("Fresh").density(density).test(view);
        fresh.settle();

        let mut ui = app("Changed").density(Density::Compact).test(view);
        ui.settle();
        ThemeControl::in_app(ui.ui()).set_density(density);
        ui.settle();
        assert_eq!(size(&ui), size(&fresh), "{density:?}");
    }
}

#[test]
fn an_unreadable_icon_does_not_stop_the_application() {
    let ui = app("Editor")
        .icon(b"not a png")
        .test(|_cx| text("Ready").into());
    assert!(ui.has_label("Ready"));
}
