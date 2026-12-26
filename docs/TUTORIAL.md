# Aplikasi pertamamu

> Membuat aplikasi todo kecil dengan **silka**, dari jendela kosong sampai build release.
> Perkiraan waktu: 30–45 menit. Tidak perlu tahu GPU, tidak perlu tahu Flutter.

Kalau kamu pernah menulis Rust sederhana (`struct`, `Vec`, closure), kamu sudah cukup siap.
Yang akan kita bangun:

```
┌────────────────────────────────┐
│  Tugas hari ini                │
│  ┌──────────────────┐ ┌──────┐ │
│  │ Apa yang mau …   │ │Tambah│ │
│  └──────────────────┘ └──────┘ │
│  ☑ Baca dokumen tutorial  Hapus│
│  ☐ Jalankan cargo run     Hapus│
│  ☐ Ganti preset           Hapus│
│                                │
│  1 dari 3 selesai  [Bersihkan] │
└────────────────────────────────┘
```

Kode aplikasi di halaman ini diambil dari berkas berikut, dan sebuah tes memeriksa bahwa keduanya
tetap sama. Kamu bisa membacanya utuh di:

- [`examples/todo/src/bin/first_window.rs`](../examples/todo/src/bin/first_window.rs) — langkah 2 (jendela pertama)
- [`examples/todo/src/main.rs`](../examples/todo/src/main.rs) — aplikasi todo lengkap

Mau langsung punya aplikasi yang jalan? Pakai [template](COOKBOOK.md#start-a-project), lalu kembali
ke sini untuk memahami isinya.

---

## Peta perjalanan

| Langkah | Isi | Yang kamu pelajari |
|---|---|---|
| 1 | Menyiapkan proyek | satu dependensi, satu `use` |
| 2 | Jendela pertama | `app()` dan `run()` |
| 3 | Layout | `div()`, flex, `gap`, `p_*`, `constrained` |
| 4 | State | `use_signal`, `component()`, rebuild per-komponen |
| 5 | Styling | kosakata utility + token semantik |
| 6 | Preset & dark mode | Cupertino ⇄ Tailwind, ikut OS, ubah tema tanpa compile |
| 7 | Uji tanpa jendela | `test()`, klik simulasi, pohon aksesibilitas |
| 8 | Build release | ukuran binary, profil rilis |

---

## Langkah 0 — Yang perlu ada

- **Rust 1.81 atau lebih baru** (`rustup update`).
- Kartu grafis apa pun yang jalan di dekade ini. silka menggambar lewat GPU (Metal di macOS,
  Vulkan/D3D12 di Linux/Windows), tapi kamu tidak akan pernah menulis kode GPU di tutorial ini.
- Di Linux: paket sistem yang disebut di
  [`linux-deps.sh`](../.github/scripts/linux-deps.sh).

---

## Langkah 1 — Menyiapkan proyek

```bash
cargo new todo
cd todo
```

Tambahkan silka ke `Cargo.toml`:

```toml
[dependencies]
silka = "0.1"

[dev-dependencies]
silka = { version = "0.1", features = ["testing"] }
```

Baris kedua menambahkan alat uji yang dipakai di langkah 7. Ia hanya ikut saat `cargo test`.

Di kode, satu baris `use` sudah membawa semua yang dibutuhkan layar biasa:

```rust,ignore
use silka::prelude::*;
```

Yang tidak ada di sana bisa diambil dari `silka::widgets`, `silka::core`, `silka::theme`,
`silka::platform` dan `silka::chart`.

---

## Langkah 2 — Jendela pertama

Isi `src/main.rs`:

```rust
use silka::prelude::*;

fn main() -> silka::Result {
    app("Halo silka").size(420.0, 260.0).run(halaman)
}

/// Seluruh "aplikasi": satu sapaan di tengah.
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
```

```bash
cargo run
```

Jendela terbuka. Tiga hal yang baru saja terjadi:

1. **`run` memanggil `halaman` untuk membangun pohon view.** Fungsimu tidak menggambar apa pun. Ia
   hanya *mendeskripsikan* apa yang seharusnya ada; framework yang mengubah deskripsi itu jadi
   layout, lalu jadi perintah gambar.
2. **Gaya penulisannya "fungsi konstruktor + method chaining".** `text(...)` membuat node,
   `.font(...)` dan `.text_color(...)` menyetelnya. Kalau kamu pernah melihat Flutter, nesting-nya
   sama persis; yang di Dart jadi named parameter, di sini jadi method.
3. **Tidak ada satu pun angka warna.** `ColorToken::Label` artinya "warna teks utama", dan theme
   aktif yang memutuskan itu hitam atau putih. Coba ganti dark mode di setelan OS: jendelanya ikut.

Font, animasi, resolusi layar, dan aksesibilitas sudah diurus `app()`.

---

## Langkah 3 — Layout: kotak di dalam kotak

Sekarang kita membangun aplikasi todo betulan, yang versi utuhnya ada di
`examples/todo/src/main.rs`.

Satu-satunya alat layout yang kamu butuhkan untuk 90% UI adalah `div()` — kotak fleksibel yang
menumpuk anaknya ke bawah, persis seperti `div` di web sebelum ada yang menyebut `display: flex`.
Panggil `.flex()` untuk menyusun ke samping.

```rust,ignore
div()
    .flex()            // susun mendatar
    .items_center()    // rata tengah pada sumbu silang
    .justify_between() // dorong anak pertama & terakhir ke tepi
    .gap_3()           // jarak 3 langkah skala (12pt)
    .p_6()             // padding 6 langkah (24pt)
```

Angka-angka itu bukan piksel sembarangan: `gap_3()` berarti **3 langkah pada skala 4pt**, dan
skalanya milik theme. Ganti preset, semua jarak ikut bergeser bersama-sama.

Untuk membatasi lebar kartu, bungkus dengan `constrained`:

```rust
let lebar = active_theme().space(LEBAR_KARTU);
div()
    .items_center()
    .p_8()
    .child(constrained(
        BoxConstraints::new(lebar, lebar, 0.0, f32::INFINITY),
        kartu(daftar, masukan),
    ))
    .into()
```

`BoxConstraints::new(min_lebar, maks_lebar, min_tinggi, maks_tinggi)`. `space(n)` adalah cara menulis
"n langkah skala" saat angkanya dihitung. `LEBAR_KARTU` bernilai 120 langkah, yaitu 360pt pada
kerapatan bawaan `app()`. Kartu hanya menyempit kalau jendelanya lebih sempit dari itu.

> **Tidak ada aritmetika layout di kode aplikasi.** Kamu tidak akan pernah menulis
> `(lebar - padding * 2 - gap) / 2`. Kalau kamu mulai menulis itu, berarti ada utility yang
> belum kamu temukan.

Dan `expanded(...)` adalah "ambil sisa ruang":

```rust,ignore
div()
    .flex()
    .items_center()
    .gap_3()
    .child(expanded(kolom_masukan))   // memanjang
    .child(tombol_tambah)             // seukuran isinya
```

---

## Langkah 4 — State: signals

Sekarang bagian yang membuat aplikasi hidup.

### 4a. Tulis modelnya dulu, tanpa framework

Kebiasaan yang menyelamatkan banyak waktu: logika aplikasi ditulis sebagai Rust biasa, sehingga
bisa diuji tanpa jendela sama sekali.

```rust
/// Satu tugas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tugas {
    /// Identitas stabil — inilah yang dipakai view sebagai key.
    pub id: u64,
    /// Apa yang diketik pengguna.
    pub judul: String,
    /// Sudah dicentang atau belum.
    pub selesai: bool,
}

// …

/// Menambah tugas, mengabaikan masukan kosong.
///
/// Mengembalikan `true` kalau benar-benar ada yang ditambahkan — itulah tanda
/// bagi pemanggil untuk mengosongkan kolom isian.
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
```

Selebihnya (`hapus`, `setel_selesai`, `bersihkan`, `ringkasan`) sama polosnya — lihat modul
`model` di `examples/todo/src/main.rs`.

### 4b. Simpan state di signal

```rust
pub fn aplikasi(_cx: &BuildCtx) -> View {
    // Dua potong state, dan itulah seluruh state aplikasi.
    let daftar = use_signal(model::contoh);
    let masukan = use_signal(String::new);
    // …
}
```

`use_signal(init)` membuat state milik komponen ini. Ia hanya memanggil `init` sekali; pada
rebuild berikutnya kamu mendapat signal yang sama.

Aturannya cuma satu, dan sama seperti hooks di React: **panggil `use_signal` dalam urutan yang
sama setiap kali build** — jangan di dalam `if` atau loop.

Membacanya:

```rust,ignore
let tugas = daftar.get();      // salinan, dan MENCATAT langganan
daftar.with(|d| d.len());      // pinjam, juga mencatat langganan
let judul = masukan.peek();    // baca TANPA berlangganan
```

Menulisnya:

```rust,ignore
daftar.update(|d| model::hapus(d, id));  // ubah di tempat
masukan.set(String::new());              // ganti isi
```

### 4c. "Membaca" = "berlangganan"

Ini inti model state silka: siapa yang **membaca** signal saat build, dialah yang dibangun ulang
saat signal itu berubah. Bukan seluruh aplikasi — hanya bagian itu.

Karena itu kita membungkus tiap bagian yang membaca signal ke dalam `component()`:

```rust
/// Baris isian, sebagai komponennya sendiri.
///
/// Ini satu-satunya tempat `masukan` dibaca, jadi satu ketukan tombol membangun
/// ulang baris ini dan tidak ada yang lain.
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
                    .on_submit(move |_| kirim(daftar, masukan)),
            ))
            .child(button(TOMBOL_TAMBAH).on_press(move || kirim(daftar, masukan)))
            .into()
    })
}
```

Tiga hal kecil yang penting di sini:

- **`.key("baru")` pada `text_field`.** Kolom ini dibangun ulang tiap ketukan tombol (karena ia
  membaca `masukan`), tapi karena key-nya tetap, node-nya bertahan — kursor, seleksi, dan
  komposisi IME tidak hilang.
- **`.label(KOLOM_BARU)`.** Itulah nama yang diumumkan screen reader. Bukan tambahan; ia bagian
  dari kontrak komponen.
- **`on_submit`.** Enter menambah tugas. Keyboard bukan warga kelas dua.

Handler-nya sendiri:

```rust
/// Menambahkan isi kolom, lalu mengosongkannya.
///
/// Sengaja `peek()` bukan `get()`: ini berjalan di dalam event handler, bukan di
/// dalam build, jadi tidak ada scope untuk berlangganan.
fn kirim(daftar: Signal<Vec<Tugas>>, masukan: Signal<String>) {
    let judul = masukan.peek();
    if daftar.update(|d| model::tambah(d, &judul)) {
        masukan.set(String::new());
    }
}
```

### 4d. Daftar tugas dan key

```rust
fn baris(daftar: Signal<Vec<Tugas>>, tugas: &Tugas) -> View {
    let id = tugas.id;
    let kunci = Key::num(id as i64);
    div()
        .key(kunci.clone())
        .flex()
        .items_center()
        .gap_2()
        .child(expanded(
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
```

> **Kenapa key-nya `id` dan bukan posisi?**
> Hapus baris pertama, dan semua baris di bawahnya bergeser satu posisi. Kalau key-nya posisi,
> framework menyimpulkan "baris ke-2 isinya berubah" dan state widget (animasi yang sedang
> berjalan, focus ring) menempel di tempat yang salah. Dengan key `id`, framework tahu satu baris
> **hilang** dan sisanya cuma pindah. Ini disiplin yang harus kamu jaga sendiri di setiap list
> dinamis.

Label tugas menempel pada checkbox, bukan sebagai teks terpisah: klik kata-katanya ikut
mencentang, dan screen reader menyebut tugas itu sekali, bukan dua kali.

---

## Langkah 5 — Styling: kosakata utility, tanpa CSS

Kartunya:

```rust
div()
    .gap_5()
    .p_6()
    .bg(ColorToken::Surface)
    .rounded_xl()
    .border_1()
    .border_color(ColorToken::Separator)
    .elevation(ShadowToken::Md)
```

Kalau kamu pernah memakai Tailwind, ini terasa akrab — dan memang disengaja. Bedanya:

- **Tidak ada CSS di belakangnya.** Tidak ada parser, tidak ada cascade, tidak ada specificity.
  `bg` adalah method Rust; salah ketik = error compile, bukan diam-diam tidak berefek.
- **Nilainya selalu token, bukan angka.** `bg(ColorToken::Surface)` menyebut *peran*
  ("permukaan kartu"), bukan warna. Karena itu satu baris yang sama benar di light dan dark, di
  Cupertino dan Tailwind.
- **`rounded_xl()` bukan sekadar "20px".** Di preset Cupertino sudutnya *squircle* (superellipse
  ala Apple), di preset Tailwind busur lingkaran biasa. Bentuk sudut adalah parameter shader,
  jadi keduanya benar-benar berbeda geometri, bukan tiruan.

Kosakata yang paling sering dipakai:

| Keluarga | Contoh | Arti |
|---|---|---|
| Latar & garis | `bg(ColorToken::Surface)`, `border_1()`, `border_color(...)` | permukaan dan tepi |
| Sudut | `rounded_sm/md/lg/xl/full()` | radius dari token |
| Bayangan | `elevation(ShadowToken::Md)`, `shadow_sm/md/lg()` | ketinggian |
| Jarak dalam | `p_4()`, `px_6()`, `py_2()`, `pt_3()` | padding, satuan 4pt |
| Jarak antar anak | `gap_1()` … `gap_12()` | spacing skala |
| Susunan | `flex()`, `flex_col()`, `items_center()`, `justify_between()` | flexbox |
| Teks | `text_sm()`, `text_base()`, `font(FontToken::Title2)`, `font_semibold()` | skala tipografi |
| Warna teks | `text_color(ColorToken::SecondaryLabel)` | peran teks |

Untuk elemen yang bereaksi terhadap kursor, ada `interactive(...)` dengan `hover`/`pressed`/
`focused` — dan transisinya **spring**, bukan potongan mendadak:

```rust,ignore
interactive(fixed(0.0, 0.0))
    .bg(ColorToken::Surface)
    .hover(|s| s.bg(ColorToken::SurfaceHover))
    .pressed(|s| s.bg(ColorToken::SurfacePressed).scale(0.98))
    .focused(|s| s.ring(ColorToken::FocusRing))
```

Kamu tidak menyebut durasi, tidak menyebut kurva, tidak memasang timer. Untuk komponen bawaan
seperti `button` dan `checkbox`, spring-nya sudah ada di dalam. (`interactive` dan `fixed` ada di
`silka::core::view`.)

---

## Langkah 6 — Preset, dark mode, dan `main` yang lengkap

```rust
fn main() -> silka::Result {
    jendela().theme_args().run(aplikasi)
}

/// Jendelanya, dideskripsikan sekali: `main` membukanya, tes menjalankannya tanpa jendela.
fn jendela() -> silka::App {
    app(NAMA_APLIKASI)
        .size(520.0, 640.0)
        .min_size(380.0, 420.0)
}
```

`theme_args()` membaca `--preset`, `--appearance` dan `--density` dari baris perintah. Coba:

```bash
cargo run
cargo run -- --preset tailwind
cargo run -- --appearance dark
```

Tanpa `--appearance`, aplikasi mengikuti OS. Ubah dark mode di setelan OS **tanpa menutup
jendela**: warna berganti seketika, dan kamu tidak menulis satu baris pun untuk itu.

Kalau aplikasimu perlu tombol dark mode sendiri, `appearance_button(cx)` sudah jadi. Untuk setelan
yang lebih lengkap, lihat [resepnya](COOKBOOK.md#offer-a-dark-mode-setting).

### Mengubah tema tanpa compile

Tambahkan satu baris pada `app(...)`:

```rust,ignore
.theme_file(concat!(env!("CARGO_MANIFEST_DIR"), "/theme.silka"))
```

Lalu buat `theme.silka` di sebelah `Cargo.toml`:

```text
color.accent = #7C3AED
radius.md = 10
```

Setiap kali berkas itu disimpan, jendela yang sedang terbuka ikut berubah. Ini berlaku untuk warna,
radius, jarak, dan ukuran huruf; widget atau handler baru tetap butuh `cargo run`. Build release
mengabaikan berkas ini.

---

## Langkah 7 — Menguji tanpa membuka jendela

Ini bagian yang biasanya dilewatkan tutorial GUI, dan justru bagian yang membuatmu berani
mengubah kode besok.

Model polos diuji seperti Rust biasa:

```rust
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
```

Aplikasinya dijalankan dengan `test()` di tempat `main` memakai `run()`. Rakitannya sama persis,
hanya tanpa GPU dan tanpa window server:

```rust
/// Jendela yang dibuka `main`, dijalankan tanpa jendela.
fn ui(theme: Theme) -> Simulator {
    jendela()
        .window(|w| w.theme(theme))
        .test(aplikasi)
        .size(520.0, 640.0)
}
```

`Simulator` (dari `silka::testing`) bisa mengeklik, mengetik, dan membaca isi layar. `settle()`
menjalankan frame sampai semua animasi diam. Tesnya jadi berbunyi seperti kalimat manusia:

```rust
#[test]
fn mencentang_dan_menghapus_lewat_klik() {
    let mut ui = ui(Theme::cupertino(Appearance::Dark));
    ui.frame();

    let awal = model::contoh();
    let kedua = awal[1].judul.clone();

    assert!(ui.has_label("1 dari 3 selesai"));

    ui.click_label(&kedua).settle();
    // …
    ui.click_label(TOMBOL_BERSIHKAN).settle();
    // …
}
```

Perhatikan: tes mencari elemen **lewat pohon aksesibilitas**, dengan label yang sama yang
diumumkan screen reader. Efek sampingnya bagus sekali — aplikasi yang tidak bisa dites dengan cara
ini adalah aplikasi yang juga tidak bisa dipakai screen reader.

```bash
cargo test
```

Satu lagi yang murah dan sangat berguna, menjaga agar tidak ada warna liar menyelinap masuk:

```rust
#[test]
fn warna_selalu_datang_dari_token_di_kedua_preset() {
    for preset in [Preset::Cupertino, Preset::Tailwind] {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let t = Theme::new(preset, appearance);
            // … bangun UI, lalu periksa setiap warna glyph adalah salah satu token.
        }
    }
}
```

---

## Langkah 8 — Build release

```bash
cargo build --release
./target/release/todo
```

Profil `release` bawaan Rust sudah jauh lebih cepat daripada `dev`. Untuk aplikasi yang benar-benar
kamu bagikan, tambahkan ini di `Cargo.toml`:

```toml
[profile.release]
opt-level = 3
lto = "thin"        # optimasi lintas-crate; build lebih lama, binary lebih kecil & cepat
codegen-units = 1   # satu unit = optimasi terbaik
strip = "symbols"   # buang simbol debug dari binary yang didistribusikan
```

Beberapa catatan jujur:

- **Jangan pasang `panic = "abort"` tanpa berpikir.** Ia memang mengecilkan binary, tapi menutup
  pintu untuk pemulihan panic per-bagian UI. Kalau ragu, biarkan default.
- **Frame pertama selalu paling lambat**: pipeline shader dan atlas font baru dibangun di sana.
  Ukur performa setelah beberapa detik, bukan pada milidetik pertama.
- **Membungkus jadi `.app`/`.msi`/`.deb` bukan urusan `cargo build`.** Itu langkah paket
  tersendiri, di luar cakupan tutorial ini.

Cek ukurannya:

```bash
ls -lh target/release/todo
```

---

## Kesalahan umum, dan artinya

| Yang kamu lihat | Penyebab tersering |
|---|---|
| Panic "use_signal hanya boleh dipanggil saat komponen dibangun" | `use_signal` dipanggil di luar fungsi build (misal di dalam `on_press`) |
| Ketikan hilang tiap huruf | `text_field` tanpa `.key(...)`, jadi node-nya lahir baru terus |
| Baris list saling tertukar setelah hapus | key memakai indeks, bukan id |
| Klik tidak mengubah apa pun di layar | handler menulis signal, tapi tidak ada komponen yang **membaca** signal itu |
| Warna tidak ikut berubah saat dark mode | nilai warna ditulis literal, bukan lewat `ColorToken` |

---

## Selanjutnya

- **Buka [buku resep](COOKBOOK.md)**: form dengan validasi, tabel, dialog, memuat data di latar
  belakang, jendela dengan sidebar.
- **Jalankan galerinya** dari salinan repositori ini: `cargo run -p silka-gallery`. Setiap komponen
  punya halamannya sendiri, dan `--page table --solo` membuka satu halaman langsung.
- **Coba tambahkan sendiri**: filter "semua / aktif / selesai" dengan `tabs`, penyimpanan ke disk
  saat aplikasi ditutup (`on_quit`), atau menu klik-kanan per baris dengan `menu`.

Selamat — kamu baru saja menulis aplikasi desktop native, tanpa satu baris HTML, tanpa satu baris
CSS, dan tanpa pernah menyentuh GPU.
