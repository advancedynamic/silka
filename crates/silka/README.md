# silka

The crate to depend on when you build an application with silka. It gathers the
framework's crates behind one name and assembles a window for you: fonts,
animation, screen scale, dark mode and accessibility need no setup.

```rust,no_run
use silka::prelude::*;

fn main() -> silka::Result {
    app("Counter").size(360.0, 240.0).run(|_cx| {
        let count = use_signal(|| 0);
        div()
            .p_8()
            .gap_4()
            .child(text(format!("Count: {}", count.get())))
            .child(button("Add").on_press(move || count.set(count.get() + 1)))
            .into()
    })
}
```

| | |
| --- | --- |
| `app` | the window and its options; `run` opens it, `test` drives it without one |
| `scaffold`, `navigation` | title bar, sidebar, body and status bar |
| `prelude` | the names an ordinary screen uses |
| `ThemeControl`, `appearance_button` | light, dark and preset while running |
| `core`, `widgets`, `chart`, `theme`, `platform`, `paint`, `text` | the full crates |

## Features

| Feature | Effect |
| --- | --- |
| `testing` | adds `App::test` and `silka::testing`; enable it in `[dev-dependencies]` |
| `tokio` | lets background work be a `Future` |

## License

Licensed under either of MIT or Apache-2.0, at your option.
