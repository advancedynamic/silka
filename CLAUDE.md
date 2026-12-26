# CLAUDE.md

Silka is a declarative desktop GUI framework for Rust (macOS, Windows, Linux) on winit + wgpu, organised as a Cargo workspace: library crates in `crates/`, applications in `examples/`.

## Commands

```bash
cargo check --workspace --all-targets
cargo fmt --all -- --check
cargo clippy --workspace --all-targets       # CI sets RUSTFLAGS="-D warnings", so any warning fails there
cargo test --workspace

cargo test -p silka-widgets --lib button::   # one module's unit tests
cargo test -p silka-testing --test visual    # golden-image tests
cargo test --release -p silka-testing --test waktu_frame -- --nocapture   # frame-time gate

cargo run -p silka-gallery -- --page table --solo --preset tailwind --appearance dark
cargo run -p silka-todo                      # the app built in docs/TUTORIAL.md
```

- Linux build dependencies: `.github/scripts/linux-deps.sh`.
- Incremental compilation is deliberately off (`[profile.dev]` in `Cargo.toml`, and in CI). Do not re-enable it.
- Every crate shares one `target/`, which cargo locks exclusively: concurrent cargo commands queue instead of running in parallel.
- Releases use the separate `dist` profile and `.github/workflows/release.yml`; see `docs/RELEASE.md`. `panic = "unwind"` must stay, because error boundaries (`silka_core::recover`) rely on `catch_unwind`.

### Test environment variables

| Variable | Effect |
| --- | --- |
| `SILKA_GOLDEN=new\|update` | write missing goldens / overwrite all of them |
| `SILKA_REQUIRE_GPU=1` | fail instead of silently skipping when there is no GPU adapter |
| `SILKA_BENCH_SCALE` | multiply every frame budget (CI uses 3.0) |
| `SILKA_BENCH_FORCE=1` | enforce frame budgets in debug builds, where they are otherwise not enforced |

Goldens live in `crates/testing/tests/golden/`; failing captures go to `golden/actual/` (gitignored). `SILKA_FRAME_LOG=1` prints frame timings from a running app.

## Architecture

Dependencies point downward: `paint` ← `text`, `theme`, `renderer` ← `core` (not on `renderer`) ← `widgets` ← `chart`. `platform` joins `core` to `renderer`; `testing` sits on `platform`; `silka` (`crates/silka`) sits on all of them and is the only crate an application needs; `dist` (updates, crash reports) is separate and kept nearly dependency-free.

### One frame

`AppRuntime::frame` (`crates/core/src/app/host.rs`) drives everything:

1. A signal write marks the components that read it dirty (`core::signals`). Background results are delivered at the start of the frame (`core::task`); signals are not `Send`, so workers never touch them.
2. Dirty components rebuild a lightweight `View` tree, which is diffed into the retained, ID-addressed render tree (`core::view`, `core::tree`). Lists need a `Key` for stable identity.
3. Layout uses Flutter-style box constraints with relayout boundaries; Taffy runs only inside the flex/grid node. Flex/grid asks its children for sizes through `LayoutCtx::measure_child`, which reuses earlier answers, so a node whose size depends on a changed prop must return `Dirty::LAYOUT` from `ViewNode::update`; `PAINT` alone leaves a stale size.
4. Paint emits a `silka_paint::Scene`, which `renderer` draws with one SDF shader. Per-command differences are instance data, not shader variants.

Rendering happens only when something is dirty or a spring is moving. Never add a timer or assume a 16.6 ms frame; the platform supplies the vsync interval.

`run_app` and `headless_app` (`crates/platform/src/window.rs`) assemble the same runtime, with and without a window. `silka_testing::Simulator` is built on the latter, so UI tests exercise the real assembly.

### Writing an application

New applications use `silka::app(title)…run(view)` and, for tests, `.test(view)` (`crates/silka/src/app.rs`); `scaffold` gives the title bar, sidebar, body and status bar. `examples/todo` and `examples/roster` do this. The other examples still assemble the runtime by hand; don't copy that into new code.

`run_app` writes `Signal<Theme>` every frame, so setting that signal has no lasting effect. Change the theme through `ThemeControl`.

These docs and templates are compiled or checked by tests, so a renamed API must be updated in them too:

- `templates/*` (project templates for `cargo generate`, not workspace members): `crates/silka/tests/templates.rs`
- `docs/COOKBOOK.md` and `crates/silka/README.md`: doctests of `silka`
- `docs/TUTORIAL.md`: `examples/todo/tests/tutorial.rs` compares its `rust` blocks with the source of `examples/todo`

### Crate boundaries

Third-party types stay inside the crate that wraps them:

- `wgpu`: only `crates/renderer`
- `cosmic-text`, `fontdb`: only `crates/text`
- `taffy`: only `crates/core/src/tree/taffy_box.rs`
- `accesskit`: only `core::access`, with the winit adapter in `crates/platform`
- `winit` and native integration crates (`muda`, `rfd`, `arboard`, ...): only `crates/platform`. Apps that need to go lower use its re-exports (`silka_platform::platform`, `silka_platform::winit`), the official escape hatch.

External versions are pinned in the root `[workspace.dependencies]`, with comments explaining the choice; several must match a transitive dependency's version.

### Widgets

- `RenderNode` (`crates/core/src/tree/arena.rs`) is the node contract. `layout` and `access` are required; hit-testing, focus, events and motion (`advance`, `is_animating`, `settle_motion`) have defaults that an interactive node must override.
- The public API is constructor functions plus method chaining. No DSL macros.
- Styling accepts theme tokens (`ColorToken`, `RadiusToken`, ...). Raw values go only through the explicit `*_raw` methods.
- Theme and fonts are ambient during a build (`crates/widgets/src/ambient.rs`). Each constructor that needs them has an explicit `*_in` sibling for use outside a build pass.
- New components build on existing ones: popups on `overlay`, virtualised data on `list`, multi-line editing on `text_area`.

A component is done when it is correct in both presets (Cupertino, Tailwind), light and dark; transitions its states on springs; honours reduced motion; has full keyboard navigation and a focus ring; emits an accessibility node with role, name and actions; and has a hit target of at least 44pt.

To add a gallery page, write its module in `examples/gallery/src/` and add a variant in `catalog.rs`; the sidebar, `--page` and the tests all read from there.

## Reading the docs in this repo

- `REKOMENDASI §…`, `KOMPONEN.md`, `INTEGRASI-NATIVE.md` and `STATUS.md`, cited throughout the code, are internal design notes in the gitignored `catatan/` folder and may not be present.
- `AUDIT.md` is a dated snapshot, and some crate READMEs lag behind (for example "Known debt" in `crates/widgets/README.md`). Trust the code and the `lib.rs` module docs over both.
- Write everything in English: identifiers, test names, assertion messages, comments and commit messages. Older code still has Indonesian names (`Halaman`, `jangkar`, most test names); do not copy that style into new code.
