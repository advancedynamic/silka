//! Unit tests for the §2.6 utility vocabulary.
//!
//! What is being proven here is not "the setter sets": it is the two contracts
//! the vocabulary exists for.
//!
//! 1. **One call, two geometries** — `rounded_lg()` is a 14pt squircle under
//!    Cupertino and an 8pt arc under Tailwind, with the call site unchanged
//!    (§2.7).
//! 2. **The 4pt scale** — `p_4()` is four *steps*, i.e. 16pt, and follows the
//!    scale when a brand preset changes the unit.
//!
//! Everything is read back through a real diff into the render tree, not from
//! the props: what the node ends up holding is what the paint pass and
//! hit-testing will use.

use silka_paint::{Color, CornerStyle, Insets, Size};
use silka_text::{FontWeight, TextStyle};
use silka_theme::{Appearance, ColorToken, Preset, RadiusToken, SpaceToken, SpacingTokens, Theme};

use crate::scheduler::Dirty;
use crate::tree::{
    Axis, BoxConstraints, ContainerStyle, CrossAlign, Decoration, FlexWrap, Interactive,
    LayoutItem, LayoutMode, MainAlign, PaddingBox, RenderNode, RenderTree, TaffyBox,
};

use super::{
    active_theme, container, div, expanded, fixed, interactive, item, pad, reconcile, with_theme,
    Builder, TextStyled, View, ViewNode,
};

// ---------------------------------------------------------------------------
// Helpers: build a view, diff it, read the node back
// ---------------------------------------------------------------------------

fn with_node<N: RenderNode, R>(view: impl Into<View>, f: impl FnOnce(&N) -> R) -> R {
    let mut tree = RenderTree::new();
    reconcile(&mut tree, view);
    let root = tree.root();
    let id = tree.children(root)[0];
    let node = tree
        .render(id)
        .expect("the root node exists after a diff")
        .downcast_ref::<N>()
        .expect("the render node type matches its view");
    f(node)
}

fn decoration(view: impl Into<View>) -> Decoration {
    with_node::<TaffyBox, _>(view, |n| n.decoration)
}

fn padding(view: impl Into<View>) -> Insets {
    with_node::<TaffyBox, _>(view, |n| n.style.padding)
}

fn style(view: impl Into<View>) -> ContainerStyle {
    with_node::<TaffyBox, _>(view, |n| n.style.clone())
}

fn both_presets<T: PartialEq + core::fmt::Debug>(f: impl Fn() -> T) -> (T, T) {
    let a = with_theme(Theme::new(Preset::Cupertino, Appearance::Light), &f);
    let b = with_theme(Theme::new(Preset::Tailwind, Appearance::Light), &f);
    (a, b)
}

// ---------------------------------------------------------------------------
// The ambient theme
// ---------------------------------------------------------------------------

#[test]
fn without_with_theme_there_is_still_a_default_theme() {
    // A utility must never panic just because nobody installed a theme: the
    // default is Cupertino/light, exactly what `Theme::default()` says.
    assert_eq!(active_theme().preset, Preset::Cupertino);
    assert_eq!(active_theme().appearance, Appearance::Light);
}

#[test]
fn with_theme_nests_and_restores() {
    let outer = Theme::tailwind(Appearance::Dark);
    with_theme(outer, || {
        assert_eq!(active_theme().preset, Preset::Tailwind);
        with_theme(Theme::cupertino(Appearance::Light), || {
            assert_eq!(active_theme().preset, Preset::Cupertino);
        });
        // The inner block gave the theme back.
        assert_eq!(active_theme().appearance, Appearance::Dark);
    });
    assert_eq!(active_theme().preset, Theme::default().preset);
}

#[test]
fn with_theme_restores_even_after_a_panic() {
    let result = std::panic::catch_unwind(|| {
        with_theme(Theme::tailwind(Appearance::Dark), || panic!("on purpose"));
    });
    assert!(result.is_err());
    assert_eq!(active_theme().preset, Theme::default().preset);
}

// ---------------------------------------------------------------------------
// Radius: one call, two geometries (§2.7)
// ---------------------------------------------------------------------------

#[test]
fn rounded_lg_yields_different_geometry_in_the_two_presets() {
    let (cupertino, tailwind) = both_presets(|| decoration(div().rounded_lg()).corners);

    // Different radius…
    assert_eq!(cupertino.radii.top_left, 14.0);
    assert_eq!(tailwind.radii.top_left, 8.0);
    // …and, more importantly, a different *shape*: the squircle is a shader
    // parameter, not a constant (§3.6).
    assert_eq!(cupertino.style, CornerStyle::squircle());
    assert_eq!(tailwind.style, CornerStyle::Arc);
    assert_ne!(cupertino, tailwind);
}

#[test]
fn every_radius_token_differs_between_presets_except_none_and_full() {
    for token in [
        RadiusToken::Sm,
        RadiusToken::Md,
        RadiusToken::Lg,
        RadiusToken::Xl,
    ] {
        let (a, b) = both_presets(|| decoration(div().rounded(token)).corners);
        assert_ne!(a, b, "{}", token.name());
    }
    // `none` and `full` are the two ends of the scale: both presets agree on
    // the number, and only the shape differs.
    let (a, b) = both_presets(|| decoration(div().rounded_none()).corners);
    assert_eq!(a.radii.max(), 0.0);
    assert_eq!(b.radii.max(), 0.0);
    let (a, b) = both_presets(|| decoration(div().rounded_full()).corners);
    assert_eq!(a.radii.max(), b.radii.max());
}

#[test]
fn rounded_equals_resolving_through_the_theme() {
    let t = Theme::tailwind(Appearance::Dark);
    let from_utility = with_theme(t, || decoration(div().rounded_md()).corners);
    assert_eq!(from_utility, t.corners_of(RadiusToken::Md));
}

// ---------------------------------------------------------------------------
// Spacing: the 4pt scale
// ---------------------------------------------------------------------------

#[test]
fn p_4_is_16pt_in_both_presets() {
    let (cupertino, tailwind) = both_presets(|| padding(div().p_4()));
    assert_eq!(cupertino, Insets::all(16.0));
    assert_eq!(tailwind, Insets::all(16.0));
}

#[test]
fn the_spacing_scale_is_multiples_of_4pt() {
    for (got, expected) in [
        (padding(div().p_0()), 0.0),
        (padding(div().p_1()), 4.0),
        (padding(div().p_2()), 8.0),
        (padding(div().p_3()), 12.0),
        (padding(div().p_4()), 16.0),
        (padding(div().p_6()), 24.0),
        (padding(div().p_12()), 48.0),
        (padding(div().p_24()), 96.0),
    ] {
        assert_eq!(got, Insets::all(expected));
    }
    // The hairline is the one value deliberately off the scale.
    assert_eq!(padding(div().p_px()), Insets::all(1.0));
}

#[test]
fn px_py_and_single_sides_touch_only_their_own_edges() {
    assert_eq!(
        padding(div().px_4()),
        Insets {
            top: 0.0,
            right: 16.0,
            bottom: 0.0,
            left: 16.0
        }
    );
    assert_eq!(
        padding(div().py_2()),
        Insets {
            top: 8.0,
            right: 0.0,
            bottom: 8.0,
            left: 0.0
        }
    );
    assert_eq!(
        padding(div().pt_1().pr_2().pb_3().pl_4()),
        Insets {
            top: 4.0,
            right: 8.0,
            bottom: 12.0,
            left: 16.0
        }
    );
}

#[test]
fn chain_order_wins_like_tailwind() {
    // `.p_4().px_2()` = 16pt vertically, 8pt horizontally — the later utility
    // wins on the axis it names, exactly as a Tailwind class list behaves.
    assert_eq!(
        padding(div().p_4().px_2()),
        Insets {
            top: 16.0,
            right: 8.0,
            bottom: 16.0,
            left: 8.0
        }
    );
}

#[test]
fn the_scale_follows_the_brand_preset_unit() {
    // A custom brand preset that doubles the unit moves every spacing utility
    // at once — that is the whole point of resolving through a token.
    let brand = Theme::cupertino(Appearance::Light).with_spacing(SpacingTokens { unit: 8.0 });
    let got = with_theme(brand, || padding(div().p_4()));
    assert_eq!(got, Insets::all(32.0));
    // …and the hairline stays a hairline.
    assert_eq!(
        with_theme(brand, || padding(div().p_px())),
        Insets::all(1.0)
    );
}

#[test]
fn gap_follows_the_same_scale_as_padding() {
    let brand = Theme::tailwind(Appearance::Dark).with_spacing(SpacingTokens { unit: 8.0 });
    let s = with_theme(brand, || style(div().gap_3()));
    assert_eq!(s.gap_x, 24.0);
    assert_eq!(s.gap_y, 24.0);
    // The token form agrees with the shorthand.
    let other = with_theme(brand, || style(div().gap_token(SpaceToken::S3)));
    assert_eq!(s.gap_x, other.gap_x);
}

#[test]
fn p_also_applies_to_pad() {
    // `Padded` is a trait, so the vocabulary is written once and works on every
    // view that has insets — here the dedicated `pad()` node.
    let insets =
        with_node::<PaddingBox, _>(pad(Insets::ZERO, fixed(10.0, 10.0)).p_4(), |n| n.insets);
    assert_eq!(insets, Insets::all(16.0));
}

#[test]
fn margin_is_only_for_flex_items() {
    let margin =
        with_node::<LayoutItem, _>(item(fixed(10.0, 10.0)).mx_2().mt_4(), |n| n.style.margin);
    assert_eq!(
        margin,
        Insets {
            top: 16.0,
            right: 8.0,
            bottom: 0.0,
            left: 8.0
        }
    );
}

// ---------------------------------------------------------------------------
// Color, border, shadow
// ---------------------------------------------------------------------------

#[test]
fn bg_uses_color_tokens_not_numbers() {
    for preset in Preset::ALL {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let t = Theme::new(preset, appearance);
            let got = with_theme(t, || decoration(div().bg(ColorToken::Surface)).background);
            assert_eq!(got, t.color.surface, "{preset:?}/{appearance:?}");
        }
    }
}

#[test]
fn the_same_token_changes_in_dark_mode() {
    let light = Theme::cupertino(Appearance::Light);
    let a = with_theme(light, || {
        decoration(div().bg(ColorToken::Background)).background
    });
    let b = with_theme(light.with_appearance(Appearance::Dark), || {
        decoration(div().bg(ColorToken::Background)).background
    });
    assert_ne!(a, b);
}

#[test]
fn the_escape_hatch_passes_colors_through_unchanged() {
    let purple = Color::hex(0x7C3AED);
    assert_eq!(decoration(div().bg_raw(purple)).background, purple);
    assert_eq!(
        decoration(div().border_color_raw(purple)).border_color,
        purple
    );
}

#[test]
fn border_width_is_tied_to_the_scale() {
    assert_eq!(decoration(div().border_1()).border_width, 1.0);
    assert_eq!(decoration(div().border_2()).border_width, 2.0);
    assert_eq!(decoration(div().border_4()).border_width, 4.0);
    assert_eq!(decoration(div().border_2().border_0()).border_width, 0.0);
    // Width and color are set independently, GPUI-style.
    let d = decoration(div().border_1().border_color(ColorToken::Separator));
    assert_eq!(d.border_width, 1.0);
    assert_eq!(d.border_color, Theme::default().color.separator);
}

#[test]
fn shadow_md_is_the_ambient_plus_key_pair_from_the_preset() {
    for preset in Preset::ALL {
        let t = Theme::new(preset, Appearance::Light);
        let got = with_theme(t, || decoration(div().shadow_md()).shadows);
        assert_eq!(got, t.shadow.md, "{preset:?}");
        assert!(got.is_visible());
        assert!(got.ambient.blur > got.key.blur, "{preset:?}");
    }
    assert!(!decoration(div().shadow_md().shadow_none())
        .shadows
        .is_visible());
}

#[test]
fn higher_elevation_means_a_wider_shadow() {
    let sm = decoration(div().shadow_sm()).shadows;
    let md = decoration(div().shadow_md()).shadows;
    let lg = decoration(div().shadow_lg()).shadows;
    assert!(sm.ambient.blur < md.ambient.blur);
    assert!(md.ambient.blur < lg.ambient.blur);
}

// ---------------------------------------------------------------------------
// Layout vocabulary
// ---------------------------------------------------------------------------

#[test]
fn div_stacks_downward_and_stretches_by_default() {
    let s = style(div());
    assert_eq!(s.mode, LayoutMode::Flex);
    assert_eq!(s.axis, Axis::Vertical);
    assert_eq!(s.cross, CrossAlign::Stretch);
    // `container()` is the same node under a name that is not from the web.
    assert_eq!(style(container()), s);
}

#[test]
fn flex_and_alignment_map_to_the_container_vocabulary() {
    let s = style(div().flex().items_center().justify_between());
    assert_eq!(s.axis, Axis::Horizontal);
    assert_eq!(s.cross, CrossAlign::Center);
    assert_eq!(s.main, MainAlign::SpaceBetween);

    let s = style(div().flex_col().items_end().justify_evenly());
    assert_eq!(s.axis, Axis::Vertical);
    assert_eq!(s.cross, CrossAlign::End);
    assert_eq!(s.main, MainAlign::SpaceEvenly);

    assert_eq!(style(div().flex().wrap()).wrap, FlexWrap::Wrap);
    assert_eq!(style(div().flex().wrap().nowrap()).wrap, FlexWrap::NoWrap);
}

#[test]
fn flex_1_equals_expanded() {
    let a = with_node::<LayoutItem, _>(item(fixed(10.0, 10.0)).flex_1(), |n| n.style);
    let b = with_node::<LayoutItem, _>(expanded(fixed(10.0, 10.0)), |n| n.style);
    assert_eq!(a, b);
}

#[test]
fn a_full_utility_chain_takes_part_in_layout() {
    // The §2.6 example, end to end: build → diff → layout, with the numbers
    // coming out where the tokens said they would.
    let mut tree = RenderTree::new();
    with_theme(Theme::cupertino(Appearance::Light), || {
        reconcile(
            &mut tree,
            div()
                .flex()
                .items_center()
                .gap_3()
                .px_4()
                .py_2()
                .rounded_lg()
                .bg(ColorToken::Surface)
                .shadow_md()
                .child(fixed(60.0, 20.0).label("Save"))
                .child(fixed(60.0, 20.0).label("Cancel")),
        );
    });
    tree.perform_layout(BoxConstraints::loose(Size::new(400.0, 200.0)));
    let root = tree.root();
    let id = tree.children(root)[0];
    let size = tree.size(id);
    // 60 + 12 (gap_3) + 60 + 2 × 16 (px_4) = 164 wide, 20 + 2 × 8 (py_2) = 36 tall.
    assert_eq!(size.width, 164.0);
    assert_eq!(size.height, 36.0);
}

#[test]
fn wrapping_one_frame_is_enough_for_the_whole_tree() {
    // The integration the shell has to perform, in full: wrap the frame. Every
    // component rebuild happens synchronously inside it, so no constructor and
    // no `BuildCtx` has to carry a theme argument (§2.5).
    let mut ui = crate::app::app(|_cx| {
        View::from(
            div()
                .bg(ColorToken::Accent)
                .child(crate::app::component("content", |_| {
                    View::from(div().bg(ColorToken::Surface).rounded_lg())
                })),
        )
    })
    .sized(200.0, 100.0);

    let t = Theme::tailwind(Appearance::Dark);
    with_theme(t, || ui.frame());

    fn traverse(tree: &RenderTree, id: crate::tree::NodeId, t: &Theme, n: &mut usize) {
        if let Some(node) = tree.render(id).and_then(|x| x.downcast_ref::<TaffyBox>()) {
            if node.decoration.background == t.color.surface {
                assert_eq!(node.decoration.corners, t.corners_of(RadiusToken::Lg));
                *n += 1;
            }
        }
        for child in tree.children(id) {
            traverse(tree, *child, t, n);
        }
    }

    let mut found = 0;
    let root = ui.tree().root();
    traverse(ui.tree(), root, &t, &mut found);
    assert_eq!(found, 1, "child components use the active theme too");
}

// ---------------------------------------------------------------------------
// Interactive
// ---------------------------------------------------------------------------

#[test]
fn interactive_accepts_tokens_for_every_state() {
    let t = Theme::tailwind(Appearance::Light);
    let mut tree = RenderTree::new();
    with_theme(t, || {
        reconcile(
            &mut tree,
            interactive(fixed(80.0, 32.0))
                .label("Save")
                .bg(ColorToken::Accent)
                .hover_bg(ColorToken::AccentHover)
                .press_bg(ColorToken::AccentPressed)
                .rounded_md(),
        );
    });
    let root = tree.root();
    let id = tree.children(root)[0];
    let node = tree
        .render(id)
        .expect("the root node exists after a diff")
        .downcast_ref::<Interactive>()
        .expect("interactive() is an Interactive");
    assert_eq!(node.decoration.background, t.color.accent);
    assert_eq!(node.hover.background, Some(t.color.accent_hover));
    assert_eq!(node.press.background, Some(t.color.accent_pressed));
    // Corners feed hit-testing as well as the shader, so the touch area is a
    // squircle exactly when the box is (§3.6).
    assert_eq!(node.corners, t.corners_of(RadiusToken::Md));
}

// ---------------------------------------------------------------------------
// Typography — proven through a stand-in implementor of `TextStyled`
// ---------------------------------------------------------------------------

/// A minimal props type that carries a text style, standing in for the text
/// leaf that lives in `silka-widgets` (which needs the font stack, and so
/// cannot live here).
#[derive(Debug, Clone, PartialEq)]
struct TextProps {
    style: TextStyle,
    color: Color,
}

impl Default for TextProps {
    fn default() -> Self {
        Self {
            style: TextStyle::new(),
            color: Color::TRANSPARENT,
        }
    }
}

impl TextStyled for TextProps {
    fn text_style_mut(&mut self) -> &mut TextStyle {
        &mut self.style
    }

    fn text_color_mut(&mut self) -> &mut Color {
        &mut self.color
    }
}

impl ViewNode for TextProps {
    fn build(&self) -> Box<dyn RenderNode> {
        unreachable!("the test props are never diffed")
    }

    fn update(&self, _node: &mut dyn RenderNode) -> Dirty {
        unreachable!("the test props are never diffed")
    }
}

fn text_style(f: impl FnOnce(Builder<TextProps>) -> Builder<TextProps>) -> TextProps {
    let mut result = TextProps::default();
    f(Builder::new(TextProps::default())).map(|p| result = p.clone());
    result
}

#[test]
fn the_typography_scale_comes_from_the_preset() {
    for preset in Preset::ALL {
        let t = Theme::new(preset, Appearance::Light);
        let p = with_theme(t, || text_style(|b| b.text_base()));
        assert_eq!(p.style.size, t.typography.body.size, "{preset:?}");
        assert_eq!(
            p.style.line_height, t.typography.body.line_height,
            "{preset:?}"
        );
    }
    // Larger role = larger text, in both presets.
    let (a, b) = both_presets(|| {
        let small = text_style(|x| x.text_sm()).style.size;
        let large = text_style(|x| x.text_2xl()).style.size;
        large > small
    });
    assert!(a && b);
}

#[test]
fn text_weight_and_color_use_tokens() {
    let t = Theme::cupertino(Appearance::Dark);
    let p = with_theme(t, || {
        text_style(|b| {
            b.text_base()
                .font_semibold()
                .text_color(ColorToken::SecondaryLabel)
        })
    });
    assert_eq!(p.style.weight, FontWeight(600));
    assert_eq!(p.color, t.color.secondary_label);

    // The weight utility comes after the role, so it wins — chain order again.
    let p = with_theme(t, || text_style(|b| b.font_bold().text_base()));
    assert_eq!(p.style.weight, FontWeight(t.typography.body.weight));
}
