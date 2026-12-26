//! # silka-todo — the app built in `docs/TUTORIAL.md`
//!
//! A small todo list, and deliberately nothing more. Its job is to be the
//! **shortest honest path** from an empty `main()` to a real window: one
//! window, one layout, one piece of state, one styled card, two presets.
//!
//! Every snippet in `docs/TUTORIAL.md` is taken from this file, so a tutorial
//! that stops compiling is a tutorial that fails CI (REKOMENDASI §9.9).
//!
//! ```text
//! cargo run -p silka-todo
//! cargo run -p silka-todo -- --preset tailwind
//! ```
//!
//! The shape follows the two binding API rules: a Dart-flavored view tree
//! (constructor function plus method chaining, §2.5) and Tailwind-style
//! utilities that always resolve through theme tokens (§2.6). What is
//! **absent** from this file is the point: no hand-assembled `Scene`, no layout
//! arithmetic, not one color literal, and not one `wgpu`/`cosmic-text` type
//! name.
//!
//! The state rules the tutorial teaches, in one place:
//!
//! - the list of tasks lives in a [`Signal`], and every mutation goes through
//!   the small pure functions in [`model`] — so the logic can be tested without
//!   a window;
//! - the parts that **read** a signal are their own [`component`], so pressing
//!   a checkbox rebuilds the list and nothing else (§2.5).

use silka::prelude::*;

use model::Tugas;

/// The window title.
pub const NAMA_APLIKASI: &str = "Todo — silka";
/// The heading inside the card.
pub const JUDUL: &str = "Tugas hari ini";
/// The a11y name of the "new task" field — what a screen reader announces, and
/// what the tests type into.
pub const KOLOM_BARU: &str = "Tugas baru";
/// The label of the add button.
pub const TOMBOL_TAMBAH: &str = "Tambah";
/// The label of the per-row delete button.
pub const TOMBOL_HAPUS: &str = "Hapus";
/// The label of the button that clears every finished task.
pub const TOMBOL_BERSIHKAN: &str = "Bersihkan yang selesai";
/// What the card says while the list is empty.
pub const KOSONG: &str = "Belum ada tugas. Tulis satu di atas, lalu tekan Enter.";

/// The card's width, in steps of the 4pt spacing scale (§2.6): never a raw
/// pixel count, so a preset with a different unit moves it along.
const LEBAR_KARTU: f32 = 120.0;

// ---------------------------------------------------------------------------
// The model: plain Rust, no framework in sight
// ---------------------------------------------------------------------------

/// The data and the rules that act on it.
///
/// Not a single type here comes from the framework, which is exactly why the
/// tutorial writes it first: the interesting logic of an application is
/// testable long before there is a window to put it in.
pub mod model {
    /// One task.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Tugas {
        /// Stable identity — this is what the view uses as its key, so a
        /// deleted row never makes its neighbours lose their state.
        pub id: u64,
        /// What the user typed.
        pub judul: String,
        /// Ticked or not.
        pub selesai: bool,
    }

    /// The list the app opens with — a tutorial whose first screen is empty
    /// teaches nothing about lists.
    pub fn contoh() -> Vec<Tugas> {
        [
            "Baca dokumen tutorial",
            "Jalankan cargo run",
            "Ganti preset",
        ]
        .into_iter()
        .enumerate()
        .map(|(i, judul)| Tugas {
            id: i as u64 + 1,
            judul: judul.to_string(),
            selesai: i == 0,
        })
        .collect()
    }

    /// The next free id: one past the largest currently on the list.
    ///
    /// That is all the view needs — the ids only have to be unique **among the
    /// tasks that exist right now**, because that is what a key identifies. An
    /// id freed by deleting the last task does come back around, and nothing
    /// notices: the old row was destroyed a frame earlier.
    pub fn id_berikutnya(daftar: &[Tugas]) -> u64 {
        daftar.iter().map(|t| t.id).max().unwrap_or(0) + 1
    }

    /// Append a task, ignoring blank input.
    ///
    /// Returns `true` when something was actually added — that is the signal
    /// the caller uses to decide whether to clear the input field.
    pub fn tambah(daftar: &mut Vec<Tugas>, judul: &str) -> bool {
        let judul = judul.trim();
        if judul.is_empty() {
            return false;
        }
        let id = id_berikutnya(daftar);
        daftar.push(Tugas {
            id,
            judul: judul.to_string(),
            selesai: false,
        });
        true
    }

    /// Tick or untick one task.
    pub fn setel_selesai(daftar: &mut [Tugas], id: u64, selesai: bool) {
        if let Some(t) = daftar.iter_mut().find(|t| t.id == id) {
            t.selesai = selesai;
        }
    }

    /// Remove one task.
    pub fn hapus(daftar: &mut Vec<Tugas>, id: u64) {
        daftar.retain(|t| t.id != id);
    }

    /// Remove every finished task.
    pub fn bersihkan(daftar: &mut Vec<Tugas>) {
        daftar.retain(|t| !t.selesai);
    }

    /// How many tasks are ticked.
    pub fn jumlah_selesai(daftar: &[Tugas]) -> usize {
        daftar.iter().filter(|t| t.selesai).count()
    }

    /// The line shown at the bottom of the card.
    pub fn ringkasan(daftar: &[Tugas]) -> String {
        if daftar.is_empty() {
            return "Tidak ada tugas".to_string();
        }
        format!("{} dari {} selesai", jumlah_selesai(daftar), daftar.len())
    }
}

// ---------------------------------------------------------------------------
// main: one window, one view tree
// ---------------------------------------------------------------------------

fn main() -> silka::Result {
    jendela().theme_args().run(aplikasi)
}

/// The window, described once: `main` opens it, the tests drive it without one.
///
/// Fonts, springs, the screen's scale and the OS dark mode are [`app`]'s job.
fn jendela() -> silka::App {
    app(NAMA_APLIKASI).size(520.0, 640.0).min_size(380.0, 420.0)
}

// ---------------------------------------------------------------------------
// The view tree
// ---------------------------------------------------------------------------

/// The whole application, as one view tree.
///
/// Everything that changes while the app runs is read **below** this, inside
/// components, so typing a letter never rebuilds the page.
pub fn aplikasi(_cx: &BuildCtx) -> View {
    // Two pieces of state, and that is the entire application state.
    let daftar = use_signal(model::contoh);
    let masukan = use_signal(String::new);

    let lebar = active_theme().space(LEBAR_KARTU);
    div()
        .items_center()
        .p_8()
        .child(constrained(
            BoxConstraints::new(lebar, lebar, 0.0, f32::INFINITY),
            kartu(daftar, masukan),
        ))
        .into()
}

/// The card: one surface, four rows.
///
/// Every value in the chain names a **role** (`Surface`, `Separator`,
/// `ShadowToken::Md`); the ambient theme turns it into a number while the view
/// is being built, which is why the same code is correct in both presets and in
/// both appearances (§2.6, §2.7).
fn kartu(daftar: Signal<Vec<Tugas>>, masukan: Signal<String>) -> View {
    div()
        .gap_5()
        .p_6()
        .bg(ColorToken::Surface)
        .rounded_xl()
        .border_1()
        .border_color(ColorToken::Separator)
        .elevation(ShadowToken::Md)
        .child(
            text(JUDUL)
                .font(FontToken::Title2)
                .text_color(ColorToken::Label)
                .single_line(),
        )
        .child(formulir(daftar, masukan))
        .child(isi(daftar))
        .child(kaki(daftar))
        .into()
}

/// The input row, as **its own component**.
///
/// It is the only place `masukan` is read, so a keystroke rebuilds this row and
/// nothing else. The field keeps its caret, its selection, and its IME
/// composition across those rebuilds because its [`Key`] is stable (§2.5).
fn formulir(daftar: Signal<Vec<Tugas>>, masukan: Signal<String>) -> View {
    component("formulir", move |_cx| {
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(expanded(
                text_field(masukan.get())
                    .key("baru")
                    .label(KOLOM_BARU)
                    .placeholder("Apa yang mau dikerjakan?")
                    .on_change(move |s| masukan.set(s.to_string()))
                    // Enter adds the task — the keyboard is not a second-class
                    // citizen (`KOMPONEN.md` Definition of Done).
                    .on_submit(move |_| kirim(daftar, masukan)),
            ))
            .child(button(TOMBOL_TAMBAH).on_press(move || kirim(daftar, masukan)))
            .into()
    })
}

/// The task rows, as **their own component**: ticking a box rebuilds this list
/// and leaves the input field — and whatever is being typed into it —
/// untouched.
fn isi(daftar: Signal<Vec<Tugas>>) -> View {
    component("isi", move |_cx| {
        let tugas = daftar.get();
        if tugas.is_empty() {
            return div()
                .py_4()
                .child(
                    text(KOSONG)
                        .text_base()
                        .text_color(ColorToken::TertiaryLabel),
                )
                .into();
        }
        div()
            .gap_1()
            .children(tugas.iter().map(|tg| baris(daftar, tg)))
            .into()
    })
}

/// One row: a checkbox that owns the label, and a ghost delete button.
///
/// The key is the task's id, not its position — that is what keeps the widget
/// state (a half-finished spring, the focus ring) attached to the *task* when a
/// row above it is deleted.
fn baris(daftar: Signal<Vec<Tugas>>, tugas: &Tugas) -> View {
    let id = tugas.id;
    let kunci = Key::num(id as i64);
    div()
        .key(kunci.clone())
        .flex()
        .items_center()
        .gap_2()
        .child(expanded(
            // The label belongs to the checkbox: clicking the words toggles the
            // box, and a screen reader announces the task once, not twice
            // (§3.8).
            checkbox(tugas.judul.clone())
                .key(kunci)
                .checked(tugas.selesai)
                .on_toggle(move |on| daftar.update(|d| model::setel_selesai(d, id, on))),
        ))
        .child(
            button_variant(TOMBOL_HAPUS, ButtonVariant::Ghost)
                .key(Key::num(-(id as i64) - 1))
                .on_press(move || daftar.update(|d| model::hapus(d, id))),
        )
        .into()
}

/// The footer: the count on the left, the cleanup button on the right.
fn kaki(daftar: Signal<Vec<Tugas>>) -> View {
    component("kaki", move |_cx| {
        let tugas = daftar.get();
        let ada_selesai = model::jumlah_selesai(&tugas) > 0;
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                text(model::ringkasan(&tugas))
                    .text_sm()
                    .text_color(ColorToken::SecondaryLabel)
                    .single_line(),
            )
            .child(
                button_variant(TOMBOL_BERSIHKAN, ButtonVariant::Secondary)
                    .disabled(!ada_selesai)
                    .on_press(move || daftar.update(model::bersihkan)),
            )
            .into()
    })
}

/// Add whatever is in the field, then empty it.
///
/// `peek()` rather than `get()` on purpose: this runs inside an event handler,
/// not inside a build, so there is no scope to subscribe — and reading without
/// tracking makes that explicit.
fn kirim(daftar: Signal<Vec<Tugas>>, masukan: Signal<String>) {
    let judul = masukan.peek();
    if daftar.update(|d| model::tambah(d, &judul)) {
        masukan.set(String::new());
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use silka::core::NamedKey;
    use silka::testing::Simulator;

    // -- the model, without a window ----------------------------------------

    #[test]
    fn tambah_mengabaikan_masukan_kosong() {
        let mut d = Vec::new();
        assert!(!model::tambah(&mut d, "   "));
        assert!(!model::tambah(&mut d, ""));
        assert!(d.is_empty());
    }

    #[test]
    fn tambah_memangkas_spasi_dan_memberi_id_baru() {
        let mut d = Vec::new();
        assert!(model::tambah(&mut d, "  beli kopi  "));
        assert!(model::tambah(&mut d, "tulis tutorial"));
        assert_eq!(d[0].judul, "beli kopi");
        assert_eq!(d[0].id, 1);
        assert_eq!(d[1].id, 2);
        assert!(!d[0].selesai);
    }

    #[test]
    fn id_selalu_unik_di_antara_tugas_yang_hidup() {
        let mut d = Vec::new();
        for judul in ["a", "b", "c"] {
            model::tambah(&mut d, judul);
        }
        // Delete from the middle: the next id still has to clear the largest
        // one still on the list, or two rows would share a key.
        model::hapus(&mut d, 2);
        model::tambah(&mut d, "d");
        assert_eq!(d.iter().map(|t| t.id).collect::<Vec<_>>(), vec![1, 3, 4]);

        let mut unik: Vec<u64> = d.iter().map(|t| t.id).collect();
        unik.sort_unstable();
        unik.dedup();
        assert_eq!(unik.len(), d.len(), "setiap tugas hidup punya id sendiri");
    }

    #[test]
    fn centang_dan_bersihkan() {
        let mut d = model::contoh();
        let semula = d.len();
        model::setel_selesai(&mut d, 2, true);
        assert_eq!(model::jumlah_selesai(&d), 2);
        model::bersihkan(&mut d);
        assert_eq!(d.len(), semula - 2);
        assert_eq!(model::jumlah_selesai(&d), 0);
    }

    #[test]
    fn ringkasan_membaca_wajar() {
        assert_eq!(model::ringkasan(&[]), "Tidak ada tugas");
        let d = model::contoh();
        assert_eq!(model::ringkasan(&d), format!("1 dari {} selesai", d.len()));
    }

    // -- the app, still without a window ------------------------------------

    /// The window `main` opens, driven without one.
    fn ui(theme: Theme) -> Simulator {
        jendela()
            .window(|w| w.theme(theme))
            .test(aplikasi)
            .size(520.0, 640.0)
    }

    #[test]
    fn kartu_menampilkan_judul_setiap_tugas() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();

        for t in model::contoh() {
            assert!(ui.has_label(&t.judul), "tugas {:?} tidak tampil", t.judul);
        }
        assert!(ui.has_label(JUDUL));
        assert!(ui.has_label(KOLOM_BARU), "kolom masukan punya nama a11y");
        assert!(ui.has_label(TOMBOL_TAMBAH));
        assert!(ui.ui().is_idle(), "halaman diam tidak menyisakan pekerjaan");
    }

    #[test]
    fn mengetik_lalu_enter_menambah_tugas() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        ui.frame();

        ui.click_label(KOLOM_BARU).settle();
        ui.type_text("beli kopi");
        ui.key(NamedKey::Enter).settle();

        assert!(ui.has_label("beli kopi"), "tugas baru muncul di daftar");
        assert!(ui.has_label("1 dari 4 selesai"), "daftar bertambah satu");

        // The field emptied itself, so a second Enter adds nothing at all.
        ui.key(NamedKey::Enter).settle();
        assert!(ui.has_label("1 dari 4 selesai"), "kolom sudah kosong lagi");
    }

    #[test]
    fn tombol_tambah_melakukan_hal_yang_sama_dengan_enter() {
        let mut ui = ui(Theme::tailwind(Appearance::Light));
        ui.frame();

        ui.click_label(KOLOM_BARU).settle();
        ui.type_text("tulis dokumen");
        ui.click_label(TOMBOL_TAMBAH).settle();
        assert!(ui.has_label("tulis dokumen"));
    }

    #[test]
    fn mencentang_dan_menghapus_lewat_klik() {
        let mut ui = ui(Theme::cupertino(Appearance::Dark));
        ui.frame();

        let awal = model::contoh();
        let kedua = awal[1].judul.clone();

        // One of the three sample tasks starts ticked.
        assert!(ui.has_label("1 dari 3 selesai"));

        ui.click_label(&kedua).settle();
        assert!(
            ui.has_label("2 dari 3 selesai"),
            "centang terbaca di ringkasan"
        );

        ui.click_label(TOMBOL_BERSIHKAN).settle();
        assert!(!ui.has_label(&kedua), "tugas selesai ikut dibersihkan");
        assert!(ui.has_label("0 dari 1 selesai"));

        // Deleting the last one empties the card.
        ui.click_label(TOMBOL_HAPUS).settle();
        assert!(
            ui.has_label(KOSONG),
            "kartu kosong punya kalimatnya sendiri"
        );
    }

    #[test]
    fn warna_selalu_datang_dari_token_di_kedua_preset() {
        for preset in [Preset::Cupertino, Preset::Tailwind] {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance);
                let mut ui = ui(t);
                ui.frame();
                assert_eq!(ui.scene().clear_color(), t.color.background);

                let warna: Vec<_> = ui
                    .scene()
                    .commands()
                    .iter()
                    .filter_map(|c| match c {
                        silka::paint::Command::GlyphRun(r) => Some(r.color),
                        _ => None,
                    })
                    .collect();
                assert!(!warna.is_empty(), "kartu tanpa teks sama sekali");
                for w in warna {
                    assert!(
                        w == t.color.label
                            || w == t.color.secondary_label
                            || w == t.color.tertiary_label
                            || w == t.color.disabled_label
                            || w == t.color.accent
                            || w == t.color.on_accent,
                        "warna teks lepas dari token: {w:?} ({preset:?} {appearance:?})"
                    );
                }
            }
        }
    }

    #[test]
    fn ganti_theme_tidak_menghapus_state() {
        let mut ui = ui(Theme::cupertino(Appearance::Light));
        ui.frame();

        ui.click_label(KOLOM_BARU).settle();
        ui.type_text("bertahan");
        ui.click_label(TOMBOL_TAMBAH).settle();
        assert!(ui.has_label("bertahan"));

        let gelap = Theme::tailwind(Appearance::Dark);
        let tema = ThemeControl::in_app(ui.ui());
        tema.set_preset(gelap.preset);
        tema.set_appearance(Some(gelap.appearance));
        ui.settle();

        assert!(
            ui.has_label("bertahan"),
            "state hidup melewati ganti preset"
        );
        assert_eq!(tema.theme().color, gelap.color);
    }
}
