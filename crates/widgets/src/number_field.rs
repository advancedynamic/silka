//! `number_field()` — a text field for a number (`KOMPONEN.md` Tier 2).
//!
//! ```
//! # use silka_core::signals::Runtime;
//! use silka_widgets::{number_field, parse_number};
//!
//! # let rt = Runtime::new();
//! let price = rt.signal(String::from("250000"));
//!
//! number_field(price.get())
//!     .label("Price")
//!     .prefix("Rp")
//!     .range(0.0, 1_000_000.0)
//!     .step(5_000.0)
//!     .on_change(move |s| price.set(s.to_owned()));
//!
//! assert_eq!(parse_number(&price.get()), Some(250_000.0));
//! ```
//!
//! It is a composition: [`mod@crate::text_field`] does the editing,
//! [`mod@crate::stepper`] draws the `−`/`+` at the end of it, and one node
//! around both owns the keys that mean something else for a number.
//!
//! ## The value is text
//!
//! While somebody is typing, `-` and `1.` are on their way to being numbers and
//! are not numbers yet. A field bound to an `f64` would have to throw them away
//! or rewrite them under the caret, so this one is bound to the text and
//! [`parse_number`] reads it. The range is enforced when a value is *finished*:
//! by Return, by stepping, never by a keystroke.
//!
//! | Key | Does |
//! |---|---|
//! | ↑ / ↓ | one step |
//! | Page Up / Page Down | ten steps |
//! | Return | tidies the text into range, then calls `on_submit` |

use std::rc::Rc;

use silka_core::access::{AccessNode, AccessRole};
use silka_core::input::{Event, EventCtx, FocusPolicy, HitBehavior, KeyCode, NamedKey};
use silka_core::scheduler::Dirty;
use silka_core::signals::Key;
use silka_core::tree::{BoxConstraints, LayoutCtx, PaintCtx, RenderNode};
use silka_core::view::{Builder, View, ViewNode};
use silka_paint::{Color, Point, Size};
use silka_theme::Theme;

use crate::editing::TextCallback;
use crate::fonts::Fonts;
use crate::stepper::{stepper_in, StepperStyle};
use crate::text_field::{text_field_in, ArrowKeys, TextField};

/// Steps taken by Page Up and Page Down.
const PAGE_STEPS: f64 = 10.0;

/// Read what a number field holds, or `None` while it is not a number yet.
///
/// A comma is read as a decimal separator, because that is the key half the
/// world has under its thumb on a numeric keypad.
///
/// ```
/// use silka_widgets::parse_number;
///
/// assert_eq!(parse_number(" 12,5 "), Some(12.5));
/// assert_eq!(parse_number("-"), None);
/// assert_eq!(parse_number(""), None);
/// ```
pub fn parse_number(text: &str) -> Option<f64> {
    let value: f64 = text.trim().replace(',', ".").parse().ok()?;
    value.is_finite().then_some(value)
}

fn is_numeric_char(c: char) -> bool {
    c.is_ascii_digit() || matches!(c, '-' | '.' | ',')
}

/// The arithmetic of the field, apart from anything on screen.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rules {
    min: f64,
    max: f64,
    step: f64,
    decimals: usize,
}

impl Rules {
    fn clamp(&self, value: f64) -> f64 {
        value.max(self.min).min(self.max)
    }

    fn write(&self, value: f64) -> String {
        let text = format!("{:.*}", self.decimals, self.clamp(value));
        // "-0" is a rounding artefact, not a number anybody typed.
        if text.starts_with('-') && !text.contains(|c: char| ('1'..='9').contains(&c)) {
            return text[1..].to_string();
        }
        text
    }

    /// The text after moving `steps` steps; stepping from nothing starts at 0.
    fn stepped(&self, text: &str, steps: f64) -> String {
        self.write(parse_number(text).unwrap_or(0.0) + steps * self.step)
    }

    /// The finished form of `text`; anything unreadable is left for the user to
    /// correct.
    fn tidied(&self, text: &str) -> String {
        parse_number(text).map_or_else(|| text.to_string(), |v| self.write(v))
    }
}

// ---------------------------------------------------------------------------
// Render node
// ---------------------------------------------------------------------------

/// The node around the field that owns the number keys.
#[derive(Debug)]
pub struct NumberFieldBox {
    props: NumberFieldProps,
}

impl NumberFieldBox {
    /// The number currently in the field, if it is one.
    pub fn value(&self) -> Option<f64> {
        parse_number(&self.props.text)
    }

    fn replace(&mut self, text: String) {
        if text == self.props.text {
            return;
        }
        // Kept here as well as reported: a held-down arrow can repeat before
        // the application's next frame brings the new text back.
        self.props.text.clone_from(&text);
        if let Some(cb) = self.props.on_change.clone() {
            cb.call(&text);
        }
    }
}

impl RenderNode for NumberFieldBox {
    fn type_name(&self) -> &'static str {
        "NumberField"
    }

    fn layout(&mut self, ctx: &mut LayoutCtx<'_>, constraints: BoxConstraints) -> Size {
        if ctx.child_count() == 0 {
            return constraints.smallest();
        }
        let child = ctx.child(0);
        let size = ctx.layout_child(child, constraints);
        ctx.place_child(child, Point::ZERO);
        size
    }

    fn paint(&self, ctx: &mut PaintCtx<'_>) {
        ctx.paint_children();
    }

    fn access(&self, node: &mut AccessNode) {
        // The field and the stepper inside announce themselves.
        node.role = AccessRole::Container;
    }

    fn hit_behavior(&self) -> HitBehavior {
        HitBehavior::DeferToChild
    }

    fn focus_policy(&self) -> FocusPolicy {
        FocusPolicy::NONE
    }

    fn event(&mut self, ctx: &mut EventCtx<'_>, event: &Event) {
        let Event::Key(k) = event else {
            return;
        };
        if self.props.locked || !k.is_pressed() || !k.modifiers.is_empty() {
            return;
        }
        let KeyCode::Named(key) = &k.code else {
            return;
        };
        let rules = self.props.rules;
        let text = match key {
            NamedKey::ArrowUp => rules.stepped(&self.props.text, 1.0),
            NamedKey::ArrowDown => rules.stepped(&self.props.text, -1.0),
            NamedKey::PageUp => rules.stepped(&self.props.text, PAGE_STEPS),
            NamedKey::PageDown => rules.stepped(&self.props.text, -PAGE_STEPS),
            NamedKey::Enter => {
                self.replace(rules.tidied(&self.props.text));
                if let Some(cb) = self.props.on_submit.clone() {
                    ctx.handled();
                    cb.call(&self.props.text);
                }
                return;
            }
            _ => return,
        };
        ctx.handled();
        self.replace(text);
    }
}

// ---------------------------------------------------------------------------
// View
// ---------------------------------------------------------------------------

/// Props of [`NumberFieldBox`].
#[derive(Debug, Clone, PartialEq)]
pub struct NumberFieldProps {
    text: String,
    rules: Rules,
    /// Disabled or read-only: the keys do nothing.
    locked: bool,
    on_change: Option<TextCallback>,
    on_submit: Option<TextCallback>,
}

impl ViewNode for NumberFieldProps {
    fn build(&self) -> Box<dyn RenderNode> {
        Box::new(NumberFieldBox {
            props: self.clone(),
        })
    }

    fn update(&self, node: &mut dyn RenderNode) -> Dirty {
        let n = node
            .downcast_mut::<NumberFieldBox>()
            .expect("the same view type means the same render node type");
        // Nothing here is drawn; the field and the stepper mark themselves.
        n.props = self.clone();
        Dirty::NONE
    }
}

/// The builder returned by [`number_field`].
pub struct NumberField {
    fonts: Fonts,
    theme: Theme,
    field: TextField,
    props: NumberFieldProps,
    label: Option<String>,
    prefix: Option<String>,
    suffix: Option<String>,
    stepper: bool,
    disabled: bool,
    key: Option<Key>,
}

/// A field for a number, with `−` and `+` at its end — see the
/// [module docs](self).
pub fn number_field(text: impl Into<String>) -> NumberField {
    number_field_in(
        &crate::ambient::active_fonts(),
        &crate::ambient::active_theme(),
        text,
    )
}

/// [`number_field`] with an explicit engine and theme.
pub fn number_field_in(fonts: &Fonts, theme: &Theme, text: impl Into<String>) -> NumberField {
    let text = text.into();
    NumberField {
        fonts: fonts.clone(),
        theme: *theme,
        field: text_field_in(fonts, theme, text.clone())
            .arrow_keys(ArrowKeys::Bubble)
            .accept(is_numeric_char),
        props: NumberFieldProps {
            text,
            rules: Rules {
                min: f64::NEG_INFINITY,
                max: f64::INFINITY,
                step: 1.0,
                decimals: 0,
            },
            locked: false,
            on_change: None,
            on_submit: None,
        },
        label: None,
        prefix: None,
        suffix: None,
        stepper: true,
        disabled: false,
        key: None,
    }
}

impl NumberField {
    /// The accessibility name.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Hint shown while the field is empty.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.field = self.field.placeholder(placeholder);
        self
    }

    /// The smallest and largest value a finished number may have.
    pub fn range(mut self, min: f64, max: f64) -> Self {
        self.props.rules.min = min.min(max);
        self.props.rules.max = max.max(min);
        self
    }

    /// How far one step goes. The default is 1.
    pub fn step(mut self, step: f64) -> Self {
        if step.is_finite() && step > 0.0 {
            self.props.rules.step = step;
        }
        self
    }

    /// Decimal places written by stepping and by Return. The default is none.
    pub fn decimals(mut self, places: usize) -> Self {
        self.props.rules.decimals = places;
        self
    }

    /// A unit before the number, e.g. a currency.
    pub fn prefix(mut self, text: impl Into<String>) -> Self {
        self.prefix = Some(text.into());
        self
    }

    /// A unit after the number, before the stepper.
    pub fn suffix(mut self, text: impl Into<String>) -> Self {
        self.suffix = Some(text.into());
        self
    }

    /// Show the `−`/`+` at the end of the field. On by default.
    pub fn stepper(mut self, show: bool) -> Self {
        self.stepper = show;
        self
    }

    /// Make it unusable.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self.props.locked = disabled;
        self.field = self.field.disabled(disabled);
        self
    }

    /// Called with the field's text after every change.
    pub fn on_change(mut self, f: impl Fn(&str) + 'static) -> Self {
        self.props.on_change = Some(TextCallback::new(f));
        self
    }

    /// Called on Return, after the text has been tidied into range.
    pub fn on_submit(mut self, f: impl Fn(&str) + 'static) -> Self {
        self.props.on_submit = Some(TextCallback::new(f));
        self
    }

    /// Stable identity.
    pub fn key(mut self, key: impl Into<Key>) -> Self {
        self.key = Some(key.into());
        self
    }

    fn step_buttons(&self) -> View {
        let rules = self.props.rules;
        let text = self.props.text.clone();
        let value = parse_number(&text);
        // The stepper is driven by direction, not by the number: it counts in
        // `f32`, which cannot tell 25,000,000 from 25,000,001.
        let low = if value.is_some_and(|v| v <= rules.min) {
            0.0
        } else {
            -1.0
        };
        let high = if value.is_some_and(|v| v >= rules.max) {
            0.0
        } else {
            1.0
        };
        let mut style = StepperStyle::from_theme(&self.theme);
        style.border_width = 0.0;
        style.rest = Color::TRANSPARENT;
        style.disabled_background = Color::TRANSPARENT;

        let announced: Rc<str> = text.clone().into();
        let on_change = self.props.on_change.clone();
        let mut buttons = stepper_in(&self.fonts, &self.theme, 0.0)
            .range(low, high)
            .step(1.0)
            .bare()
            .format(move |_| announced.to_string())
            .style(style)
            .disabled(self.disabled)
            // One Tab stop: the arrow keys already step from the text.
            .focusable(false)
            .on_change(move |direction| {
                if let Some(cb) = &on_change {
                    cb.call(&rules.stepped(&text, f64::from(direction)));
                }
            });
        if let Some(label) = &self.label {
            buttons = buttons.label(label.clone());
        }
        buttons.into()
    }
}

impl From<NumberField> for View {
    fn from(n: NumberField) -> View {
        let buttons = n.stepper.then(|| n.step_buttons());
        let mut field = n.field;
        if let Some(label) = &n.label {
            field = field.label(label.clone());
        }
        if let Some(cb) = &n.props.on_change {
            let cb = cb.clone();
            field = field.on_change(move |s| cb.call(s));
        }
        if let Some(prefix) = &n.prefix {
            field = field.prefix(prefix.clone());
        }
        field = match (n.suffix, buttons) {
            (Some(unit), None) => field.suffix(unit),
            (None, Some(buttons)) => field.trailing(buttons),
            (Some(unit), Some(buttons)) => {
                let unit = field.affix(unit);
                field.trailing(
                    silka_core::view::row([unit, buttons])
                        .cross(silka_core::tree::CrossAlign::Center),
                )
            }
            (None, None) => field,
        };
        let mut b = Builder::new(n.props).child(field);
        if let Some(key) = n.key {
            b = b.key(key);
        }
        b.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::access::AccessRole;
    use silka_core::input::{InputRouter, KeyEvent, PointerButton, PointerEvent, PointerPhase};
    use silka_core::tree::{NodeId, RenderTree};
    use silka_core::view::{column, reconcile};
    use silka_theme::Appearance;
    use std::cell::RefCell;
    use std::time::Duration;

    const WINDOW: Size = Size::new(320.0, 120.0);

    struct Page {
        text: Rc<RefCell<String>>,
        tree: RenderTree,
        router: InputRouter,
    }

    impl Page {
        fn new(text: &str) -> Self {
            let mut page = Self {
                text: Rc::new(RefCell::new(text.to_string())),
                tree: RenderTree::new(),
                router: InputRouter::new(),
            };
            page.build();
            page
        }

        fn build(&mut self) {
            let sink = self.text.clone();
            let field = number_field_in(
                &Fonts::bundled_only(),
                &Theme::cupertino(Appearance::Light),
                self.text.borrow().clone(),
            )
            .label("Amount")
            .prefix("$")
            .suffix("kg")
            .range(0.0, 30_000_000.0)
            .on_change(move |s| *sink.borrow_mut() = s.to_string());
            reconcile(&mut self.tree, column([View::from(field)]));
            self.tree.layout(BoxConstraints::tight(WINDOW));
        }

        fn key(&mut self, code: KeyCode) {
            self.router.dispatch(
                &mut self.tree,
                &Event::Key(KeyEvent::pressed(code, Duration::ZERO)),
            );
            self.build();
        }

        fn click(&mut self, at: Point) {
            for phase in [PointerPhase::Move, PointerPhase::Down, PointerPhase::Up] {
                let mut e = PointerEvent::new(phase, at, Duration::ZERO);
                if phase != PointerPhase::Move {
                    e = e.button(PointerButton::Primary);
                }
                self.router.dispatch(&mut self.tree, &Event::Pointer(e));
            }
            self.build();
        }

        fn rect(&self, role: AccessRole) -> silka_paint::Rect {
            let tree = self.tree.access_tree(None::<NodeId>);
            let found = tree.entries().iter().find(|e| e.node.role == role);
            found.expect("announced").bounds
        }

        fn text(&self) -> String {
            self.text.borrow().clone()
        }
    }

    #[test]
    fn letters_are_refused_and_partial_numbers_survive() {
        let mut page = Page::new("");
        let at = page.rect(AccessRole::TextInput).center();
        page.click(at);
        for c in "-1x.a5".chars() {
            page.key(KeyCode::Character(c));
        }
        assert_eq!(page.text(), "-1.5");
        // Out of range while typing is allowed; Return is what settles it.
        page.key(KeyCode::Named(NamedKey::Enter));
        assert_eq!(page.text(), "0");
    }

    #[test]
    fn arrows_and_buttons_step_large_numbers_exactly() {
        let mut page = Page::new("25000000");
        let at = page.rect(AccessRole::TextInput).center();
        page.click(at);
        page.key(KeyCode::Named(NamedKey::ArrowUp));
        assert_eq!(page.text(), "25000001");
        page.key(KeyCode::Named(NamedKey::PageDown));
        assert_eq!(page.text(), "24999991");

        let buttons = page.rect(AccessRole::Stepper);
        page.click(Point::new(buttons.max_x() - 4.0, buttons.center().y));
        assert_eq!(page.text(), "24999992");
        page.click(Point::new(buttons.min_x() + 4.0, buttons.center().y));
        assert_eq!(page.text(), "24999991");
    }

    #[test]
    fn buttons_stay_inside_the_field_and_never_make_it_taller() {
        let page = Page::new("5");
        let field = page.rect(AccessRole::TextInput);
        let buttons = page.rect(AccessRole::Stepper);
        assert!(buttons.min_x() > field.center().x && buttons.max_x() <= field.max_x());
        assert!(buttons.min_y() >= field.min_y() && buttons.max_y() <= field.max_y());
    }

    #[test]
    fn stepping_down_to_zero_never_writes_minus_zero() {
        let rules = Rules {
            min: -1.0,
            max: 1.0,
            step: 0.1,
            decimals: 1,
        };
        assert_eq!(rules.stepped("0.1", -1.0), "0.0");
        assert_eq!(rules.stepped("-0.04", 0.0), "0.0");
        assert_eq!(rules.stepped("", 1.0), "0.1");
    }
}
