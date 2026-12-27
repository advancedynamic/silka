# Cookbook

Short answers to "how do I…", each one a complete view you can paste into a
project. Every example here is compiled and run by `cargo test`.

New to silka? [`TUTORIAL.md`](TUTORIAL.md) builds one application step by step.

- [Start a project](#start-a-project)
- [Validate a form](#validate-a-form)
- [Show a table](#show-a-table)
- [Ask before deleting](#ask-before-deleting)
- [Load data without freezing the window](#load-data-without-freezing-the-window)
- [Say that something worked](#say-that-something-worked)
- [Give the window a sidebar](#give-the-window-a-sidebar)
- [Offer a dark mode setting](#offer-a-dark-mode-setting)
- [Share state between pages](#share-state-between-pages)
- [Adjust colours and spacing while the app runs](#adjust-colours-and-spacing-while-the-app-runs)
- [Test a screen](#test-a-screen)
- [Give the application an icon](#give-the-application-an-icon)
- [Reach the operating system](#reach-the-operating-system)

## Start a project

```bash
cargo install cargo-generate
cargo generate --git https://github.com/advancedynamic/silka templates/sidebar --name my-app
cd my-app && cargo run
```

| Template | What you get |
| --- | --- |
| `templates/blank` | one window, one button |
| `templates/sidebar` | a sidebar, two pages, shared state, an appearance setting |
| `templates/dashboard` | figures, a chart and a table, loaded in the background |

Without `cargo-generate`, add the dependency to any project:

```toml
[dependencies]
silka = "0.1"
```

On Linux, install the packages listed in `.github/scripts/linux-deps.sh` first.

## Validate a form

Validation is a value: work out what is wrong, and tell the field.

```rust
use silka::prelude::*;

fn sign_up(_cx: &BuildCtx) -> View {
    let email = use_signal(String::new);
    let tried = use_signal(|| false);

    let problem = (!email.get().contains('@')).then(|| "Enter an email address".to_string());
    let valid = problem.is_none();

    div()
        .p_6()
        .gap_4()
        .child(form([field(
            "Email",
            text_field(email.get())
                .key("email")
                .label("Email")
                .on_change(move |s| email.set(s.to_string())),
        )
        .required(true)
        // Only after the first attempt: nobody likes being corrected mid-word.
        .error(problem.filter(|_| tried.get()))]))
        .child(button("Sign up").on_press(move || {
            tried.set(true);
            if valid {
                // Send it.
            }
        }))
        .into()
}

let mut ui = app("Sign up").test(sign_up);
assert!(!ui.has_label("Enter an email address"));
ui.click_label("Sign up").settle();
assert!(ui.has_label("Enter an email address"));
```

## Show a table

The closure is asked only for the rows on screen, so a hundred thousand rows
cost the same as twenty.

```rust
use silka::prelude::*;

fn invoices(_cx: &BuildCtx) -> View {
    let state = use_table_state();
    let columns = vec![
        col("No.").fixed(90.0),
        col("Customer").flex(1.0),
        col("Amount").fixed(120.0).trailing(),
    ];
    table(state, columns, 100_000, |row, column| {
        text(match column {
            0 => format!("{}", row + 1),
            1 => format!("Customer {}", row + 1),
            _ => format!("${}", (row + 1) * 25),
        })
        .single_line()
        .into()
    })
    .striped()
    .label("Invoices")
    .on_activate(|row| println!("open invoice {}", row + 1))
    .into()
}

let ui = app("Invoices").test(invoices);
assert!(ui.has_label("Customer 1"));
```

## Ask before deleting

A dialog is always part of the view; `open` decides whether it shows. Float it
over the page with `overlay_layer`, or with `.overlay(…)` on a `scaffold`.

```rust
use silka::prelude::*;

fn page(_cx: &BuildCtx) -> View {
    let asking = use_signal(|| false);
    let deleted = use_signal(|| false);

    let content = div()
        .p_6()
        .child(text(if deleted.get() { "Deleted" } else { "One document" }))
        .child(
            button_variant("Delete…", ButtonVariant::Destructive)
                .on_press(move || asking.set(true)),
        );

    overlay_layer(content)
        .overlay(
            dialog("Delete this document?")
                .message("This cannot be undone.")
                .open(asking.get())
                .cancel("Keep", move || asking.set(false))
                .destructive("Delete", move || {
                    deleted.set(true);
                    asking.set(false);
                }),
        )
        .into()
}

let mut ui = app("Documents").test(page);
ui.click_label("Delete…").settle();
ui.click_label("Delete").settle();
assert!(ui.has_label("Deleted"));
```

## Load data without freezing the window

`use_resource` runs a closure once on a background thread and gives back a
signal that follows it. The closure may block, so any HTTP client or database
driver works.

```rust
use silka::prelude::*;

fn fetch_rate() -> Result<f64, String> {
    // For example, with the `ureq` crate:
    // ureq::get(URL).call().map_err(|e| e.to_string())?…
    Ok(16_250.0)
}

fn rate(_cx: &BuildCtx) -> View {
    let rate = use_resource(|_cancel| fetch_rate());
    match rate.get() {
        Load::Loading => text("Loading…").into(),
        Load::Failed(why) => text(format!("Could not load the rate: {why}")).into(),
        Load::Ready(rate) => text(format!("1 USD = {rate} IDR")).into(),
    }
}

let mut ui = app("Rates").test(|_cx| component("rate", rate));
ui.ui().tasks().wait_for_idle();
ui.settle();
assert!(ui.has_label("1 USD = 16250 IDR"));
```

To start work from a button instead, take `let tasks = cx.tasks();` while
building and call `tasks.spawn_blocking(work, then)` in the handler. `then` runs
back on the UI thread, so it may write signals.

## Say that something worked

```rust
use silka::prelude::*;

fn page(_cx: &BuildCtx) -> View {
    let messages = use_toast_state();
    let save = button("Save").on_press(move || {
        messages.push(toast("Changes saved").tone(ToastTone::Success));
    });
    overlay_layer(div().p_6().child(save))
        .overlay(toasts(messages.items()).on_dismiss(move |id| {
            messages.dismiss(id);
        }))
        .into()
}

let mut ui = app("Settings").test(page);
ui.click_label("Save").frame();
ui.frame();
assert!(ui.has_label("Changes saved"));
```

## Give the window a sidebar

```rust
use silka::prelude::*;

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Inbox,
    Archive,
}

fn mail(cx: &BuildCtx) -> View {
    let page = use_signal(|| Page::Inbox);
    scaffold(cx, "Mail")
        .sidebar(
            navigation(page)
                .section("Mailboxes")
                .item(Page::Inbox, "Inbox")
                .badge("3")
                .item(Page::Archive, "Archive"),
        )
        .action(appearance_button(cx))
        .status("Up to date")
        .body(match page.get() {
            Page::Inbox => component("inbox", |_cx| text("Three messages").into()),
            Page::Archive => component("archive", |_cx| text("Nothing here").into()),
        })
        .into()
}

let mut ui = app("Mail").merged_title_bar().test(mail);
ui.click_label("Archive").settle();
assert!(ui.has_label("Nothing here"));
```

Two rules to know:

- Wrap each page in `component`. `use_signal` relies on being called in the same
  order on every build, and two pages of the same function would not be.
- `merged_title_bar` lets the sidebar run up to the window's own buttons on
  macOS. Elsewhere it changes nothing.

## Offer a dark mode setting

An application follows the OS until told otherwise. `appearance_button(cx)` is a
ready-made switch; for a setting with a "System" option, use `ThemeControl`:

```rust
use silka::prelude::*;

const CHOICES: [(&str, Option<Appearance>); 3] = [
    ("System", None),
    ("Light", Some(Appearance::Light)),
    ("Dark", Some(Appearance::Dark)),
];

fn setting(cx: &BuildCtx) -> View {
    let theme = ThemeControl::of(cx);
    let chosen = theme.choice().appearance;
    segmented_control(CHOICES.map(|(label, _)| segment(label)))
        .label("Appearance")
        .selected(CHOICES.iter().position(|c| c.1 == chosen).unwrap_or(0))
        .on_select(move |i| theme.set_appearance(CHOICES[i].1))
        .into()
}

let mut ui = app("Settings").test(setting);
ui.click_label("Dark").settle();
assert_eq!(ThemeControl::in_app(ui.ui()).theme().appearance, Appearance::Dark);
```

Writing `Signal<Theme>` yourself does not work: the window sets it every frame.

## Share state between pages

`provide` puts a value where every component can read it. Values are found by
type, so wrap signals in a struct of your own.

```rust
use silka::prelude::*;

#[derive(Clone, Copy)]
struct Cart {
    items: Signal<u32>,
}

fn shop(_cx: &BuildCtx) -> View {
    div()
        .child(component("product", |cx| {
            let cart: Cart = cx.expect_env();
            button("Add to cart")
                .on_press(move || cart.items.update(|n| *n += 1))
                .into()
        }))
        .child(component("summary", |cx| {
            let cart: Cart = cx.expect_env();
            text(format!("{} in the cart", cart.items.get())).into()
        }))
        .into()
}

let mut ui = app("Shop")
    .provide(|rt| Cart { items: rt.signal(0) })
    .test(shop);
ui.click_label("Add to cart").settle();
assert!(ui.has_label("1 in the cart"));
```

## Adjust colours and spacing while the app runs

Point the application at a theme file. In a debug build, saving that file updates
the open window; a release build ignores it.

```rust,no_run
use silka::prelude::*;

app("Notes")
    .theme_file(concat!(env!("CARGO_MANIFEST_DIR"), "/theme.silka"))
    .run(|_cx| text("Hello").into())
    .unwrap();
```

```text
color.accent = #7C3AED
radius.md = 10
space.unit = 4
font.body.size = 14
```

This covers values: colours, radii, spacing, control heights and type sizes. New
widgets and changed handlers still need `cargo run`. For a ready list of every
key, write one out with `silka::theme::dev::ThemeFile::write_template`.

Once the values are right, move them into the code, for example with
`.accent(…)`.

## Test a screen

Turn on the `testing` feature for tests, then use `test` where `main` uses `run`:

```toml
[dev-dependencies]
silka = { version = "0.1", features = ["testing"] }
```

```rust
use silka::prelude::*;

fn greeting(_cx: &BuildCtx) -> View {
    let name = use_signal(String::new);
    div()
        .child(
            text_field(name.get())
                .key("name")
                .label("Name")
                .on_change(move |s| name.set(s.to_string())),
        )
        .child(text(format!("Hello, {}", name.get())))
        .into()
}

let mut ui = app("Greeting").test(greeting);
ui.click_label("Name").type_text("Ada").settle();
assert!(ui.has_label("Hello, Ada"), "{}", ui.access_dump());
```

Everything is found by the name a screen reader announces, so a control a test
cannot find is one a blind user cannot either.

## Give the application an icon

Put a square PNG of at least 512 pixels next to `Cargo.toml`:

```rust,ignore
app("Editor")
    .icon(include_bytes!("../icon.png"))
    .run(window)
```

It shows in the Dock on macOS and in the title bar and taskbar on Windows and
X11. The icons an installer needs, and the one Wayland shows, are files made
from the same PNG: see [Releasing](RELEASE.md).

## Reach the operating system

Menus, tray icons, file dialogs, notifications and the clipboard are in
`silka::platform`. Window options that `app` has no method for go through
`window`:

```rust,no_run
use silka::platform::{file_dialog, FileStore};
use silka::prelude::*;

app("Editor")
    // Reopen where the user left the window.
    .window(|w| w.restore_state(FileStore::for_app("Editor")))
    .run(|_cx| {
        let path = use_signal(|| "No file".to_string());
        div()
            .child(text(path.get()))
            .child(button("Open…").on_press(move || {
                if let Some(file) = file_dialog().pick_file() {
                    path.set(file.display().to_string());
                }
            }))
            .into()
    })
    .unwrap();
```

The [`native_tail`](../crates/platform/examples/native_tail.rs) example shows the
rest.
