//! Demo page: the **Tier 0/1 layout primitives and media** — `spacer`,
//! `divider`, `stack`, `align`/`center`, `aspect_ratio`, `image` and `icon`
//! (`KOMPONEN.md` Tier 0 and Tier 1).
//!
//! These are the smallest components in the catalogue and the last ones to be
//! written, which is why this page exists at all: until it did, the gallery and
//! the dashboard were both assembling separators out of constrained empty boxes
//! and gaps out of `expanded(fixed(0.0, 0.0))`. Every one of those in both
//! example applications is gone; this page is what replaced them, shown as the
//! components they always should have been.
//!
//! | What it proves | How to check it |
//! |---|---|
//! | A divider is a token, not a colour | Switch preset or appearance in the top bar: the hairline follows |
//! | A divider is a **separator** to a screen reader | The a11y dump shows `separator`, which no hand-rolled version ever did |
//! | An inset mirrors | The inset divider keeps its blank end on the reading start in an RTL document |
//! | A stack is the z-axis | The badge sits **on** the tile, not beside it — and the alignment is what decides which corner |
//! | `aspect_ratio` ties one axis to the other | Resize the window: the 16:9 frame stays 16:9 while its width changes |
//! | An icon is coverage, not colour | The same chevron appears in three colours and is **one** bitmap in the atlas |
//! | Cropping is free | The `cover` specimen is cropped through the source rect; no pixel is resampled on the CPU |

use std::cell::RefCell;

use silka_core::app::{BuildCtx, ScaleFactor};
use silka_core::signals::Signal;
use silka_core::tree::{BoxConstraints, CrossAlign};
use silka_core::view::{constrained, div, fixed, row, View};
use silka_paint::ImageId;
use silka_theme::{ColorToken, FontToken, RadiusToken, SpaceToken, Theme};
use silka_widgets::{
    active_fonts, active_images, align, aspect_ratio, center, divider, icon, image, spacer, stack,
    text, Alignment, IconName, ASPECT_16_9, ASPECT_4_3, ASPECT_SQUARE,
};

/// The page title.
pub const TITLE: &str = "Layout & media";

/// The a11y name of the divider that opens the separator section — proof that
/// a divider can carry a name at all.
pub const DIVIDER_NAME: &str = "Section divider";

/// The a11y name of the specimen picture.
pub const IMAGE_NAME: &str = "Chequerboard specimen";

/// Width of the page content, in spacing steps.
const STEP_WIDTH: f32 = 120.0;

/// The specimen bitmap's size, in pixels.
const SPECIMEN_W: u32 = 64;
/// The specimen bitmap's height, in pixels.
const SPECIMEN_H: u32 = 32;

thread_local! {
    /// The specimen bitmap, inserted **once** for the life of the thread.
    ///
    /// A page function runs on every rebuild, and inserting a bitmap on every
    /// rebuild would grow the atlas without limit — the exact mistake the atlas
    /// cannot protect an application from, so the application must not make it.
    static SPECIMEN: RefCell<Option<ImageId>> = const { RefCell::new(None) };
}

/// A 2:1 coverage mask: a solid frame around a checkerboard.
///
/// A **mask** rather than a colour bitmap, on purpose: it goes into the atlas
/// as coverage, and the theme token tints it at draw time — so even the demo
/// picture on this page holds no colour of its own (§2.6). The shape is chosen
/// so that a crop is unmistakable: the frame disappears on the cropped edges.
fn alpha_specimen() -> Vec<u8> {
    let mut alpha = vec![0u8; (SPECIMEN_W * SPECIMEN_H) as usize];
    for y in 0..SPECIMEN_H {
        for x in 0..SPECIMEN_W {
            let border = x < 2 || y < 2 || x >= SPECIMEN_W - 2 || y >= SPECIMEN_H - 2;
            let board = ((x / 8) + (y / 8)) % 2 == 0;
            alpha[(y * SPECIMEN_W + x) as usize] = if border {
                255
            } else if board {
                190
            } else {
                70
            };
        }
    }
    alpha
}

/// The specimen's handle, inserting it on first use.
fn specimen() -> Option<ImageId> {
    SPECIMEN.with(|slot| {
        if let Some(id) = *slot.borrow() {
            return Some(id);
        }
        let id = silka_widgets::active_images().insert_mask(
            SPECIMEN_W,
            SPECIMEN_H,
            &alpha_specimen(),
        )?;
        *slot.borrow_mut() = Some(id);
        Some(id)
    })
}

/// The view tree for the whole page.
pub fn page(cx: &BuildCtx) -> View {
    let t: Theme = cx.expect_env::<Signal<Theme>>().get();
    let dpi: ScaleFactor = cx.expect_env::<Signal<ScaleFactor>>().get();
    active_fonts().set_scale_factor(dpi.get());
    let images = active_images();
    images.set_scale_factor(dpi.get());

    div()
        .items_start()
        .gap_4()
        .p_5()
        .child(crate::header::opener(
            cx,
            &t,
            TITLE,
            "The seven most basic components in the catalogue, and the \
                 last ones written. Before they existed, the gallery and the \
                 dashboard each built separators out of constrained empty boxes \
                 and gaps out of zero-sized flex children. All of that is gone — \
                 this page is what replaced it.",
        ))
        .child(section_title("Spacer & divider"))
        .child(divider_section(&t))
        .child(section_title("Stack (z axis)"))
        .child(stack_section(&t))
        .child(section_title("Align & center"))
        .child(align_section(&t))
        .child(section_title("Aspect ratio"))
        .child(ratio_section(&t))
        .child(section_title("Icon"))
        .child(icon_section(&t))
        .child(section_title("Image — fit mode & rounded clip"))
        .child(image_section(&t))
        .into()
}

/// A section heading.
fn section_title(title: &str) -> View {
    text(title)
        .font(FontToken::Caption1)
        .font_semibold()
        .text_color(ColorToken::SecondaryLabel)
        .single_line()
        .into()
}

/// A small caption under a specimen.
fn caption_text(body_text: &str) -> View {
    text(body_text)
        .text_xs()
        .text_color(ColorToken::TertiaryLabel)
        .single_line()
        .into()
}

/// A specimen with its caption underneath.
fn column_specimen(content: View, caption: &str) -> View {
    div()
        .items_start()
        .gap_1()
        .child(content)
        .child(caption_text(caption))
        .into()
}

// ---------------------------------------------------------------------------
// Spacer & divider
// ---------------------------------------------------------------------------

/// A card whose header is pushed apart by a spacer and separated by a divider.
fn divider_section(t: &Theme) -> View {
    let row_title = |left: &str, right: &str| -> View {
        row([
            text(left)
                .text_base()
                .text_color(ColorToken::Label)
                .single_line()
                .into(),
            // The whole reason `spacer()` exists: the gap belongs to the layout
            // engine, and there is no number here to get wrong.
            View::from(spacer()),
            text(right)
                .text_sm()
                .text_color(ColorToken::SecondaryLabel)
                .single_line()
                .into(),
        ])
        .cross(CrossAlign::Center)
        .px_4()
        .py_3()
        .into()
    };

    let card = div()
        .items_stretch()
        .bg(ColorToken::Surface)
        .rounded_lg()
        .border_1()
        .border_color(ColorToken::Separator)
        .child(row_title("Active loans", "128"))
        // A named divider: the one case where a separator earns a name, because
        // it genuinely opens a section.
        .child(divider().label(DIVIDER_NAME))
        .child(row_title("Awaiting akad", "12"))
        // …and an inset one, the shape a list separator takes when it lines up
        // with the row's text. The inset is reading-relative, so it mirrors.
        .child(divider().inset_start(SpaceToken::S4))
        .child(row_title("Rejected", "3"))
        .child(divider().inset(SpaceToken::S4))
        .child(row_title("Paid", "1.204"));

    let vertical = row([
        caption_text("left"),
        divider().vertical().into(),
        caption_text("right"),
    ])
    .gap_3()
    .cross(CrossAlign::Stretch);

    div()
        .items_start()
        .gap_4()
        .child(constrained(
            BoxConstraints::new(
                t.space(STEP_WIDTH * 0.5),
                t.space(STEP_WIDTH * 0.5),
                0.0,
                f32::INFINITY,
            ),
            card,
        ))
        .child(column_specimen(
            constrained(
                BoxConstraints::new(0.0, f32::INFINITY, t.space(8.0), t.space(8.0)),
                vertical,
            )
            .into(),
            "divider().vertical()",
        ))
        .into()
}

// ---------------------------------------------------------------------------
// Stack
// ---------------------------------------------------------------------------

/// A tile with a count badge pinned to one corner — the canonical stack.
fn stack_section(t: &Theme) -> View {
    let tile = |alignment: Alignment, caption: &str| -> View {
        let base = div()
            .items_center()
            .justify_center()
            .bg(ColorToken::Surface)
            .rounded_lg()
            .border_1()
            .border_color(ColorToken::Separator)
            .child(
                text("Inbox")
                    .text_sm()
                    .text_color(ColorToken::SecondaryLabel)
                    .single_line(),
            );

        let badge = div()
            .items_center()
            .justify_center()
            .px_2()
            .py_px()
            .bg(ColorToken::Accent)
            .rounded_full()
            .child(
                text("9+")
                    .text_xs()
                    .font_semibold()
                    .text_color(ColorToken::OnAccent)
                    .single_line(),
            );

        column_specimen(
            constrained(
                BoxConstraints::new(t.space(22.0), t.space(22.0), t.space(14.0), t.space(14.0)),
                // `expand()` hands the whole box to **both** children: the tile
                // fills it, and the badge's own `align` is what puts the badge in
                // a corner. That is the pattern `stack`'s docs describe for a
                // child that needs a different corner from its siblings.
                stack([
                    View::from(base),
                    View::from(align(badge).alignment(alignment)),
                ])
                .expand(),
            )
            .into(),
            caption,
        )
    };

    row([
        tile(Alignment::TOP_END, "TOP_END"),
        tile(Alignment::TOP_START, "TOP_START"),
        tile(Alignment::BOTTOM_END, "BOTTOM_END"),
        tile(Alignment::CENTER, "CENTER"),
    ])
    .gap_4()
    .cross(CrossAlign::Start)
    .into()
}

// ---------------------------------------------------------------------------
// Align & center
// ---------------------------------------------------------------------------

/// One box positioned inside a bigger one, nine ways.
fn align_section(t: &Theme) -> View {
    let cell = |alignment: Alignment, caption: &str| -> View {
        let point = fixed(t.space(3.0), t.space(3.0))
            .bg(ColorToken::Accent)
            .rounded_sm();
        column_specimen(
            constrained(
                BoxConstraints::new(t.space(16.0), t.space(16.0), t.space(11.0), t.space(11.0)),
                align(point)
                    .alignment(alignment)
                    .bg(ColorToken::SurfaceSunken)
                    .rounded_md(),
            )
            .into(),
            caption,
        )
    };

    // `center(x)` is `align(x)` at its default — the name is the documentation.
    let middle = column_specimen(
        constrained(
            BoxConstraints::new(t.space(16.0), t.space(16.0), t.space(11.0), t.space(11.0)),
            center(
                text("center()")
                    .text_xs()
                    .text_color(ColorToken::SecondaryLabel)
                    .single_line(),
            )
            .bg(ColorToken::SurfaceSunken)
            .rounded_md(),
        )
        .into(),
        "center()",
    );

    row([
        cell(Alignment::TOP_START, "TOP_START"),
        cell(Alignment::TOP_CENTER, "TOP_CENTER"),
        cell(Alignment::CENTER_END, "CENTER_END"),
        cell(Alignment::BOTTOM_CENTER, "BOTTOM_CENTER"),
        middle,
    ])
    .gap_4()
    .cross(CrossAlign::Start)
    .into()
}

// ---------------------------------------------------------------------------
// Aspect ratio
// ---------------------------------------------------------------------------

/// Three frames of the same width and three different shapes.
fn ratio_section(t: &Theme) -> View {
    let frame_box = |ratio: f32, caption: &str| -> View {
        column_specimen(
            constrained(
                BoxConstraints::new(t.space(24.0), t.space(24.0), 0.0, f32::INFINITY),
                aspect_ratio(
                    ratio,
                    div()
                        .bg(ColorToken::SurfaceSunken)
                        .rounded_md()
                        .border_1()
                        .border_color(ColorToken::Separator),
                ),
            )
            .into(),
            caption,
        )
    };

    row([
        frame_box(ASPECT_16_9, "16:9"),
        frame_box(ASPECT_4_3, "4:3"),
        frame_box(ASPECT_SQUARE, "1:1"),
    ])
    .gap_4()
    .cross(CrossAlign::Start)
    .into()
}

// ---------------------------------------------------------------------------
// Icon
// ---------------------------------------------------------------------------

/// The whole built-in set, plus the proof that one bitmap serves every colour.
fn icon_section(_t: &Theme) -> View {
    let all = div()
        .flex()
        .wrap()
        .items_start()
        .gap_4()
        .children(IconName::ALL.map(|name| {
            View::from(
                div()
                    .items_center()
                    .gap_1()
                    .child(icon(name).md().color(ColorToken::Label))
                    .child(caption_text(name.name())),
            )
        }));

    // Three colours, one bitmap: the icon is coverage and the token colours it,
    // exactly as one glyph bitmap serves every text colour.
    let color = row([
        ColorToken::Label,
        ColorToken::SecondaryLabel,
        ColorToken::Accent,
        ColorToken::Destructive,
    ]
    .map(|token| View::from(icon(IconName::ChevronRight).lg().color(token))))
    .gap_2()
    .cross(CrossAlign::Center);

    div()
        .items_start()
        .gap_4()
        .child(all)
        .child(column_specimen(
            color.into(),
            "one bitmap, four colour tokens",
        ))
        .into()
}

// ---------------------------------------------------------------------------
// Image
// ---------------------------------------------------------------------------

/// The same 2:1 specimen in four fits, inside one square box.
fn image_section(t: &Theme) -> View {
    let Some(id) = specimen() else {
        return caption_text("image atlas is full — the specimen did not fit");
    };

    let side = t.space(18.0);
    let bounds = |content: View, caption: &str| -> View {
        column_specimen(
            constrained(
                BoxConstraints::new(side, side, side, side),
                // A stack in `expand()` mode is the honest square frame here: the
                // picture is handed exactly the box, so the fit mode is the only
                // thing deciding what happens to it.
                stack([content])
                    .expand()
                    .bg(ColorToken::SurfaceSunken)
                    .rounded_md(),
            )
            .into(),
            caption,
        )
    };

    row([
        bounds(
            image(id)
                .theme(t)
                .contain()
                .expand()
                .tint(ColorToken::Accent)
                .label(IMAGE_NAME)
                .into(),
            "contain",
        ),
        bounds(
            image(id)
                .theme(t)
                .cover()
                .expand()
                .tint(ColorToken::Accent)
                .into(),
            "cover",
        ),
        bounds(
            image(id)
                .theme(t)
                .fill()
                .expand()
                .tint(ColorToken::Accent)
                .into(),
            "fill",
        ),
        bounds(
            image(id)
                .theme(t)
                .cover()
                .expand()
                .rounded(RadiusToken::Xl)
                .tint(ColorToken::Accent)
                .into(),
            "cover + rounded_xl",
        ),
    ])
    .gap_4()
    .cross(CrossAlign::Start)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::access::AccessRole;
    use silka_core::app::AppRuntime;
    use silka_paint::{Command, Size};
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset};

    const VIEWPORT: Size = Size::new(1100.0, 1400.0);

    fn ui(theme: Theme) -> AppRuntime {
        let mut ui = headless_app(theme, page).sized(VIEWPORT.width, VIEWPORT.height);
        ui.frame();
        ui
    }

    #[test]
    fn every_built_in_icon_has_a_bitmap() {
        let images = silka_widgets::Images::new();
        for name in IconName::ALL {
            assert!(
                images.icon(name.name(), name.path(), 24.0, 20).is_some(),
                "icon '{}' cannot be rasterised",
                name.name()
            );
        }
    }

    #[test]
    fn the_page_draws_text_boxes_and_images() {
        let ui = ui(Theme::cupertino(Appearance::Dark));
        let command = ui.scene().commands();
        assert!(
            command.iter().any(|c| matches!(c, Command::GlyphRun(_))),
            "not a single glyph was drawn"
        );
        assert!(
            command.iter().any(|c| matches!(c, Command::Quad(_))),
            "not a single box was drawn"
        );
        assert!(
            command.iter().any(|c| matches!(c, Command::Image(_))),
            "icons and images produced no texture commands at all"
        );
    }

    #[test]
    fn a_divider_is_read_as_a_separator_by_a_screen_reader() {
        let ui = ui(Theme::cupertino(Appearance::Light));
        let tree = ui.access_tree();
        let e = tree
            .find_label(DIVIDER_NAME)
            .unwrap_or_else(|| panic!("{}", tree.dump()));
        assert_eq!(
            e.node.role,
            AccessRole::Separator,
            "the Separator role has long been in the vocabulary and this page is \
             the first to use it"
        );
    }

    #[test]
    fn a_named_image_is_content_and_an_unnamed_icon_is_decoration() {
        let ui = ui(Theme::cupertino(Appearance::Dark));
        let tree = ui.access_tree();
        let draw = tree
            .find_label(IMAGE_NAME)
            .unwrap_or_else(|| panic!("{}", tree.dump()));
        assert_eq!(draw.node.role, AccessRole::Image);

        // Every icon on this page is decorative — the caption beside it already
        // says the same thing — so exactly one node has the Image role.
        let count = tree
            .entries()
            .iter()
            .filter(|e| e.node.role == AccessRole::Image)
            .count();
        assert_eq!(
            count,
            1,
            "a decorative icon must not be announced:\n{}",
            tree.dump()
        );
    }

    #[test]
    fn the_divider_color_follows_the_token_in_both_presets() {
        // The claim the page makes at the top: not one colour lives in this
        // file, so a preset switch moves the hairline with it.
        for preset in [Preset::Cupertino, Preset::Tailwind] {
            let light = Theme::new(preset, Appearance::Light);
            let dark = Theme::new(preset, Appearance::Dark);
            assert_ne!(
                light.color_of(ColorToken::Separator),
                dark.color_of(ColorToken::Separator),
                "{preset:?}"
            );
        }
    }

    #[test]
    fn the_specimen_enters_the_atlas_only_once() {
        // A page function runs on every rebuild; inserting the bitmap each time
        // would grow the atlas without limit — and the atlas is the ambient
        // one, exactly as the page sees it.
        SPECIMEN.with(|s| *s.borrow_mut() = None);
        let a = specimen().expect("goes in");
        let b = specimen().expect("goes in");
        assert_eq!(a, b);
        SPECIMEN.with(|s| *s.borrow_mut() = None);
    }
}
