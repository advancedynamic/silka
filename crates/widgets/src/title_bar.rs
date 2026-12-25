//! `title_bar()` — the strip along the top of a window: its name, and the few
//! controls that belong to the whole window.
//!
//! ```
//! use silka_core::view::View;
//! use silka_widgets::{icon_button, spacer, title_bar, title_bar_text, IconName};
//!
//! let bar = title_bar(
//!     0.0,
//!     [
//!         title_bar_text("Inbox"),
//!         View::from(spacer()),
//!         View::from(icon_button(IconName::Search, "Search")),
//!     ],
//! );
//! # let _ = bar;
//! ```
//!
//! On macOS it can take the place of the OS titlebar, the way a unified toolbar
//! does: the window is configured with `unified_titlebar(TITLE_BAR_HEIGHT)`,
//! and `leading` is the room its close, minimise and zoom buttons occupy. That
//! number comes from the platform crate; this one only leaves the space.
//!
//! It draws no surface and no rule of its own. The bar shares the plane of the
//! content under it ([`crate::sidebar::content_background`]), and a
//! [`divider()`](crate::divider()) goes between them.

use silka_core::tree::{BoxConstraints, CrossAlign};
use silka_core::view::{constrained, row, View};
use silka_paint::Insets;
use silka_text::FontWeight;
use silka_theme::{Theme, MIN_HIT_TARGET};

use crate::fonts::Fonts;
use crate::text::text_in;

/// The height of the bar: exactly the HIG hit target, so a control in it can
/// fill it from edge to edge.
pub const TITLE_BAR_HEIGHT: f32 = MIN_HIT_TARGET;

/// A title bar holding `children`, in reading order, after `leading` points of
/// room for the window's own buttons.
///
/// Use [`title_bar_in`] outside a build pass.
pub fn title_bar<C: Into<View>>(leading: f32, children: impl IntoIterator<Item = C>) -> View {
    title_bar_in(&crate::ambient::active_theme(), leading, children)
}

/// [`title_bar`] with an explicit theme.
pub fn title_bar_in<C: Into<View>>(
    theme: &Theme,
    leading: f32,
    children: impl IntoIterator<Item = C>,
) -> View {
    let edge = theme.space(4.0);
    constrained(
        BoxConstraints::new(0.0, f32::INFINITY, TITLE_BAR_HEIGHT, TITLE_BAR_HEIGHT),
        row(children)
            .spacing(theme.space(2.0))
            .cross(CrossAlign::Center)
            .padding(Insets {
                left: leading.max(edge),
                right: edge,
                ..Insets::ZERO
            }),
    )
    .into()
}

/// The window's name, in the weight a title bar shows it in.
///
/// Use [`title_bar_text_in`] outside a build pass.
pub fn title_bar_text(title: impl Into<String>) -> View {
    title_bar_text_in(
        &crate::ambient::active_fonts(),
        &crate::ambient::active_theme(),
        title,
    )
}

/// [`title_bar_text`] with an explicit engine and theme.
pub fn title_bar_text_in(fonts: &Fonts, theme: &Theme, title: impl Into<String>) -> View {
    text_in(fonts, title)
        .size(theme.typography.headline.size)
        .weight(FontWeight::SEMIBOLD)
        .tracking(theme.typography.headline.tracking)
        .color(theme.color.label)
        .single_line()
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::tree::RenderTree;
    use silka_core::view::{fixed, reconcile};
    use silka_theme::{Appearance, Density};

    /// Where the first child starts, for a bar with this much leading room.
    fn first_child_x(theme: &Theme, leading: f32) -> f32 {
        let mut tree = RenderTree::new();
        let bar = title_bar_in(theme, leading, [fixed(20.0, 20.0).label("first")]);
        reconcile(&mut tree, bar);
        tree.layout(BoxConstraints::new(0.0, 600.0, 0.0, 400.0));
        let access = tree.access_tree(None);
        access
            .find_label("first")
            .expect("the child")
            .bounds
            .min_x()
    }

    #[test]
    fn the_bar_keeps_its_height_and_leaves_room_for_the_window_buttons() {
        for density in [Density::Comfortable, Density::Compact] {
            let t = Theme::cupertino(Appearance::Light).with_density(density);
            assert_eq!(first_child_x(&t, 84.0), 84.0);
            assert_eq!(first_child_x(&t, 0.0), t.space(4.0));
        }
    }
}
