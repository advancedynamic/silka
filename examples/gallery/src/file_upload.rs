//! Demo page: **file upload**.
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | A file dropped on the window reaches the page | drag a few files from the desktop: the area lights up while they are over the window |
//! | The native chooser, for everybody who does not drag | press "Choose files…", or Tab to it and press Space |
//! | Work off the UI thread, reported as it goes | drop a file of a few megabytes and watch its bar |
//! | A refusal that says why | drop a `.zip`, a folder, or something over the size limit |
//! | A failure that can be retried | delete the file while it waits, or drop one that cannot be read |
//!
//! There is no server behind the gallery, so nothing is sent: each file is read
//! from disk in pieces, which is the half of an upload that can really be done
//! here. An application puts its request where [`read_piece`] throws the bytes
//! away.
//!
//! ```text
//! cargo run -p silka-gallery -- --page file-upload
//! ```

use std::cell::RefCell;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use silka_core::access::AccessRole;
use silka_core::app::{component, AppRuntime, BuildCtx};
use silka_core::signals::{Runtime, Signal};
use silka_core::task::Tasks;
use silka_core::tree::{CrossAlign, MainAlign};
use silka_core::view::{column, expanded, interactive, row, View};
use silka_paint::Insets;
use silka_platform::winit::event::WindowEvent;
use silka_platform::{file_dialog, wake_notifier, NativeWindow};
use silka_theme::{ColorToken, RadiusToken, SpaceToken, Theme};
use silka_widgets::{
    button, button_variant, icon, icon_button, progress_bar, text, ButtonVariant, IconName,
};

use crate::kepala;

/// The page title.
pub const TITLE: &str = "File upload";
/// The button that opens the native chooser.
pub const CHOOSE: &str = "Choose files…";
/// The a11y name of the area files are dropped on.
pub const DROP_AREA: &str = "File drop area";
/// What is accepted, in the words shown under the area's heading.
const RULES: &str = "Images, PDF and text files, up to 10 MB each";

const SUMMARY: &str = "Drop files anywhere on this page, or choose them. Each \
    one is read in the background and reports how far it is; one that is not \
    accepted says why. The gallery has no server, so nothing leaves this \
    computer.";

/// The extensions that are accepted.
const ACCEPTED: [&str; 9] = [
    "png", "jpg", "jpeg", "gif", "webp", "pdf", "txt", "md", "csv",
];
/// The largest file that is accepted, in bytes.
const LARGEST: u64 = 10_000_000;
/// How much of a file one background task reads.
const PIECE: u64 = 256 * 1024;

/// How far one file has come.
#[derive(Debug, Clone, PartialEq)]
pub enum Progress {
    /// Being read; the bytes done so far.
    Reading(u64),
    /// Read to the end.
    Done,
    /// Something went wrong that may go right the next time.
    Failed(String),
    /// Not a file this page takes, however often it is tried.
    Refused(String),
}

/// One file in the list.
#[derive(Debug, Clone, PartialEq)]
pub struct Upload {
    id: u64,
    path: PathBuf,
    /// In bytes, once the file has been looked at.
    size: Option<u64>,
    progress: Progress,
}

impl Upload {
    fn name(&self) -> String {
        self.path.file_name().map_or_else(
            || self.path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
    }
}

/// The files of the page, and what the window has for it.
///
/// It lives in the shell's `Env` rather than in the page: the window delivers
/// drops, and a file that is half read should still be there after a look at
/// another page.
#[derive(Clone)]
pub struct Uploads {
    files: Signal<Vec<Upload>>,
    next_id: Signal<u64>,
    /// Files are being held over the window.
    hovering: Signal<bool>,
    /// What the window delivered since the last frame.
    waiting: Rc<RefCell<Waiting>>,
}

#[derive(Default)]
struct Waiting {
    dropped: Vec<PathBuf>,
    choose: bool,
}

impl Uploads {
    /// An empty list.
    pub fn new(rt: &Runtime) -> Self {
        Self {
            files: rt.signal(Vec::new()),
            next_id: rt.signal(0),
            hovering: rt.signal(false),
            waiting: Rc::default(),
        }
    }

    /// Take note of a raw window event; the next frame acts on it.
    pub fn window_event(&self, event: &WindowEvent) {
        match event {
            WindowEvent::HoveredFile(_) => self.hovering.set_if_changed(true),
            WindowEvent::HoveredFileCancelled => self.hovering.set_if_changed(false),
            WindowEvent::DroppedFile(path) => {
                self.waiting.borrow_mut().dropped.push(path.clone());
                self.hovering.set_if_changed(false)
            }
            _ => return,
        };
        // The hook is outside the event path that asks for frames.
        wake_notifier()();
    }

    /// Ask for the native chooser, which needs the window a page does not have.
    fn request_choice(&self) {
        self.waiting.borrow_mut().choose = true;
        wake_notifier()();
    }

    /// Open the chooser if it was asked for, and wait for the answer.
    ///
    /// Call it while nothing of the application is borrowed: the dialog runs an
    /// event loop of its own.
    pub fn choose_if_asked(&self, window: Option<&NativeWindow>) {
        if !std::mem::take(&mut self.waiting.borrow_mut().choose) {
            return;
        }
        let mut dialog = file_dialog()
            .title("Choose files to upload")
            .filter("Images, PDF and text", &ACCEPTED);
        if let Some(window) = window {
            dialog = dialog.parent(window.winit());
        }
        if let Some(paths) = dialog.pick_files() {
            self.waiting.borrow_mut().dropped.extend(paths);
        }
    }

    /// Start on whatever was dropped or chosen since the last frame.
    ///
    /// Only while the page is showing: a file dropped on another page was not
    /// meant for this one.
    pub fn accept(&self, ui: &AppRuntime) {
        let paths = std::mem::take(&mut self.waiting.borrow_mut().dropped);
        if !paths.is_empty() && ui.access_tree().find_label(DROP_AREA).is_some() {
            self.add(&ui.tasks(), paths);
        }
    }

    fn add(&self, tasks: &Tasks, paths: Vec<PathBuf>) {
        for path in paths {
            if self.files.peek_with(|f| f.iter().any(|u| u.path == path)) {
                continue;
            }
            let id = self.next_id.peek();
            self.next_id.set(id + 1);
            let refusal = refuse_type(&path);
            let accepted = refusal.is_none();
            self.files.update(|files| {
                files.push(Upload {
                    id,
                    path,
                    size: None,
                    progress: refusal.map_or(Progress::Reading(0), Progress::Refused),
                })
            });
            if accepted {
                self.read_on(tasks, id);
            }
        }
    }

    fn change(&self, id: u64, f: impl FnOnce(&mut Upload)) {
        self.files.update(|files| {
            if let Some(file) = files.iter_mut().find(|u| u.id == id) {
                f(file);
            }
        });
    }

    /// Read the next piece in the background, and then the one after it.
    ///
    /// A file taken off the list stops here, because nothing asks for its next
    /// piece.
    fn read_on(&self, tasks: &Tasks, id: u64) {
        let next = self.files.peek_with(|files| {
            let file = files.iter().find(|u| u.id == id)?;
            match file.progress {
                Progress::Reading(done) => Some((file.path.clone(), done)),
                _ => None,
            }
        });
        let Some((path, done)) = next else {
            return;
        };
        let (uploads, again) = (self.clone(), tasks.clone());
        tasks.spawn_blocking(
            move |_| read_piece(&path, done),
            move |(size, progress)| {
                uploads.change(id, |file| {
                    file.size = size.or(file.size);
                    file.progress = progress;
                });
                uploads.read_on(&again, id);
            },
        );
    }

    fn retry(&self, tasks: &Tasks, id: u64) {
        self.change(id, |file| file.progress = Progress::Reading(0));
        self.read_on(tasks, id);
    }

    fn remove(&self, id: u64) {
        self.files.update(|files| files.retain(|u| u.id != id));
    }
}

/// Why a file of this type is not taken, if it is not.
fn refuse_type(path: &Path) -> Option<String> {
    let extension = path.extension()?.to_string_lossy().to_lowercase();
    (!ACCEPTED.contains(&extension.as_str()))
        .then(|| format!(".{extension} files are not accepted"))
}

/// Why a file of this size is not taken, if it is not.
fn refuse_size(size: u64) -> Option<String> {
    (size > LARGEST).then(|| format!("{} is over the 10 MB limit", human_size(size)))
}

/// Read one piece of a file, on a worker thread: its size, and how far it is.
fn read_piece(path: &Path, done: u64) -> (Option<u64>, Progress) {
    let attempt = || -> std::io::Result<(u64, Progress)> {
        // Asked by path, before opening: Windows refuses to open a folder at all.
        let about = std::fs::metadata(path)?;
        let size = about.len();
        if about.is_dir() {
            return Ok((0, Progress::Refused("Folders are not accepted".into())));
        }
        if path.extension().is_none() {
            let why = "Files without an extension are not accepted";
            return Ok((size, Progress::Refused(why.into())));
        }
        if let Some(why) = refuse_size(size) {
            return Ok((size, Progress::Refused(why)));
        }
        let mut file = File::open(path)?;
        file.seek(SeekFrom::Start(done))?;
        let mut piece = Vec::new();
        let read = file.take(PIECE).read_to_end(&mut piece)? as u64;
        // An application sends `piece` from here.
        let done = done + read;
        let progress = if read == 0 || done >= size {
            Progress::Done
        } else {
            Progress::Reading(done)
        };
        Ok((size, progress))
    };
    match attempt() {
        Ok((size, progress)) => (Some(size), progress),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            (None, Progress::Failed("The file is no longer there".into()))
        }
        Err(e) => (None, Progress::Failed(format!("Could not be read: {e}"))),
    }
}

/// A size the way the Finder writes it: powers of a thousand.
fn human_size(bytes: u64) -> String {
    match bytes {
        0..=999 => format!("{bytes} bytes"),
        1_000..=999_999 => format!("{} KB", (bytes as f64 / 1e3).round()),
        _ => format!("{:.1} MB", bytes as f64 / 1e6),
    }
}

/// The view tree for the whole page.
pub fn page(cx: &BuildCtx) -> View {
    let t = kepala::mulai(cx);
    let uploads: Uploads = cx.expect_env();
    kepala::halaman(
        cx,
        &t,
        TITLE,
        SUMMARY,
        [drop_area(uploads.clone()), file_list(uploads)],
    )
}

/// Where files land. Its own component, because it is the only thing that
/// changes while they are held over the window.
fn drop_area(uploads: Uploads) -> View {
    component("drop-area", move |cx| {
        let t = kepala::mulai(cx);
        let hovering = uploads.hovering.get();
        let (fill, edge, ink) = if hovering {
            (t.color.accent_muted, t.color.accent, ColorToken::Accent)
        } else {
            (
                t.color.surface_sunken,
                t.color.border,
                ColorToken::SecondaryLabel,
            )
        };
        let chooser = uploads.clone();
        let area = column([
            View::from(icon(IconName::Upload).xl().color(ink)),
            text(if hovering {
                "Let go to add them"
            } else {
                "Drop files here"
            })
            .size(t.typography.headline.size)
            .weight(silka_text::FontWeight::SEMIBOLD)
            .color(t.color.label)
            .single_line()
            .into(),
            text(RULES)
                .size(t.typography.callout.size)
                .color(t.color.secondary_label)
                .into(),
            button(CHOOSE)
                .on_press(move || chooser.request_choice())
                .into(),
        ])
        .spacing(t.space(2.0))
        .main(MainAlign::Center)
        .cross(CrossAlign::Center)
        .padding(Insets::all(t.space(6.0)))
        .background(fill)
        .corners(t.corners_of(RadiusToken::Lg))
        .border(t.space_of(SpaceToken::Px), edge);
        interactive(area)
            .role(AccessRole::Group)
            .label(DROP_AREA)
            .focusable(false)
            .into()
    })
}

/// The files so far, one row each, under a line that counts them.
fn file_list(uploads: Uploads) -> View {
    component("file-list", move |cx| {
        let t = kepala::mulai(cx);
        let files = uploads.files.get();
        if files.is_empty() {
            return kepala::catatan(&t, "No files yet.");
        }
        let done = files
            .iter()
            .filter(|f| f.progress == Progress::Done)
            .count();
        let mut rows = vec![kepala::bagian(
            &t,
            &format!("{done} of {} files ready", files.len()),
        )];
        let tasks = cx.tasks();
        rows.extend(files.iter().map(|f| file_row(&t, &uploads, &tasks, f)));
        column(rows)
            .spacing(t.space(2.0))
            .cross(CrossAlign::Stretch)
            .into()
    })
}

fn file_row(t: &Theme, uploads: &Uploads, tasks: &Tasks, file: &Upload) -> View {
    let name = file.name();
    let id = file.id;
    let size = file.size.map(human_size);
    let (mark, ink, status) = match &file.progress {
        Progress::Reading(done) => {
            let status = match file.size {
                Some(size) => format!("{} of {}", human_size(*done), human_size(size)),
                None => "Waiting".to_string(),
            };
            (IconName::Upload, ColorToken::SecondaryLabel, status)
        }
        Progress::Done => (
            IconName::Check,
            ColorToken::Success,
            format!("{} · Done", size.unwrap_or_default()),
        ),
        Progress::Failed(why) | Progress::Refused(why) => {
            (IconName::Warning, ColorToken::Destructive, why.clone())
        }
    };

    let mut lines: Vec<View> = vec![
        text(&name)
            .size(t.typography.body_size)
            .color(t.color.label)
            .single_line()
            .into(),
        text(status)
            .size(t.typography.footnote.size)
            .color(t.color.secondary_label)
            .into(),
    ];
    if let Progress::Reading(done) = file.progress {
        let share = file.size.map_or(0.0, |s| done as f32 / s.max(1) as f32);
        lines.push(progress_bar(share).label(format!("Reading {name}")).into());
    }

    let mut cells: Vec<View> = vec![
        icon(mark).color(ink).into(),
        expanded(
            column(lines)
                .spacing(t.space(1.0))
                .cross(CrossAlign::Stretch),
        )
        .into(),
    ];
    if matches!(file.progress, Progress::Failed(_)) {
        let (uploads, tasks) = (uploads.clone(), tasks.clone());
        cells.push(
            button_variant("Retry", ButtonVariant::Secondary)
                .on_press(move || uploads.retry(&tasks, id))
                .into(),
        );
    }
    let list = uploads.clone();
    cells.push(
        icon_button(IconName::Close, format!("Remove {name}"))
            .on_press(move || list.remove(id))
            .into(),
    );
    row(cells)
        .spacing(t.space(3.0))
        .cross(CrossAlign::Center)
        .padding(Insets::symmetric(t.space(3.0), t.space(1.0)))
        .corners(t.corners_of(RadiusToken::Md))
        .border(t.space_of(SpaceToken::Px), t.color.separator)
        .key(id.to_string())
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Halaman;
    use silka_core::input::{Event, PointerButton, PointerEvent, PointerPhase};
    use silka_theme::{Appearance, Preset};
    use std::time::Duration;

    fn gallery(page: Halaman, preset: Preset) -> AppRuntime {
        let theme = Theme::new(preset, Appearance::Light);
        let mut ui = crate::shell::aplikasi(theme, page, false).sized(1200.0, 800.0);
        ui.frame();
        ui
    }

    fn uploads(ui: &AppRuntime) -> Uploads {
        ui.env().expect("the shell keeps the uploads")
    }

    /// Deliver files the way the window does, then run until nothing is read.
    fn drop_files(ui: &mut AppRuntime, paths: &[&str]) {
        let state = uploads(ui);
        for path in paths {
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
            state.window_event(&WindowEvent::HoveredFile(path.clone()));
            state.window_event(&WindowEvent::DroppedFile(path));
        }
        state.accept(ui);
        settle(ui);
    }

    fn settle(ui: &mut AppRuntime) {
        loop {
            ui.tasks().wait_for_idle();
            ui.frame();
            if ui.tasks().is_idle() {
                break;
            }
        }
        ui.frame();
    }

    fn press(ui: &mut AppRuntime, label: &str) {
        let tree = ui.access_tree();
        let found = tree.find_label(label);
        let at = found
            .unwrap_or_else(|| panic!("no {label:?} in\n{}", tree.dump()))
            .bounds
            .center();
        for (phase, ms) in [(PointerPhase::Down, 0), (PointerPhase::Up, 60)] {
            ui.dispatch(&Event::Pointer(
                PointerEvent::new(phase, at, Duration::from_millis(ms))
                    .button(PointerButton::Primary),
            ));
        }
        ui.frame();
    }

    #[test]
    fn dropped_files_are_read_refused_or_fail_each_with_its_reason() {
        for preset in Preset::ALL {
            let mut ui = gallery(Halaman::FileUpload, preset);
            drop_files(
                &mut ui,
                &["../../README.md", "Cargo.toml", "src", "missing.png"],
            );
            let files = uploads(&ui).files.peek();
            let progress: Vec<_> = files.iter().map(|f| f.progress.clone()).collect();
            assert_eq!(progress[0], Progress::Done);
            assert!(matches!(&progress[1], Progress::Refused(w) if w.contains(".toml")));
            assert!(matches!(&progress[2], Progress::Refused(w) if w.contains("Folders")));
            assert!(matches!(&progress[3], Progress::Failed(_)));
            let tree = ui.access_tree();
            assert!(
                tree.find_label("1 of 4 files ready").is_some(),
                "{}",
                tree.dump()
            );
        }
    }

    #[test]
    fn a_failed_file_can_be_retried_and_any_file_removed() {
        let mut ui = gallery(Halaman::FileUpload, Preset::Cupertino);
        drop_files(&mut ui, &["missing.png"]);
        press(&mut ui, "Retry");
        settle(&mut ui);
        let state = uploads(&ui);
        assert!(matches!(
            state.files.peek()[0].progress,
            Progress::Failed(_)
        ));
        press(&mut ui, "Remove missing.png");
        assert!(state.files.peek().is_empty());
    }

    #[test]
    fn the_same_file_is_not_listed_twice() {
        let mut ui = gallery(Halaman::FileUpload, Preset::Cupertino);
        drop_files(&mut ui, &["../../README.md", "../../README.md"]);
        assert_eq!(uploads(&ui).files.peek().len(), 1);
    }

    #[test]
    fn a_file_dropped_on_another_page_is_left_alone() {
        let mut ui = gallery(Halaman::Tombol, Preset::Cupertino);
        drop_files(&mut ui, &["../../README.md"]);
        assert!(uploads(&ui).files.peek().is_empty());
        assert!(!uploads(&ui).hovering.peek());
    }

    #[test]
    fn the_button_asks_the_window_for_the_chooser() {
        let mut ui = gallery(Halaman::FileUpload, Preset::Cupertino);
        press(&mut ui, CHOOSE);
        assert!(uploads(&ui).waiting.borrow().choose);
    }

    #[test]
    fn size_and_type_limits_say_what_is_wrong() {
        assert_eq!(refuse_size(LARGEST), None);
        assert!(refuse_size(12_345_678).is_some_and(|w| w.contains("12.3 MB")));
        assert_eq!(refuse_type(Path::new("photo.JPG")), None);
        assert!(refuse_type(Path::new("a.zip")).is_some_and(|w| w.contains(".zip")));
        assert_eq!(human_size(999), "999 bytes");
        assert_eq!(human_size(1_500), "2 KB");
    }
}
