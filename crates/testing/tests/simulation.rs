//! The input simulator, proved against a real widget rather than a toy view.
//!
//! Every assertion here is about a **seam**: a synthetic press has to travel
//! through the router, into a widget's gesture state, out through a callback,
//! into a signal, back through a rebuild, and land in the accessibility tree.
//! Testing that chain is the entire reason the harness exists (§9.5) — and
//! aiming by accessible name means these tests also keep the a11y contract
//! (§3.8) honest, because a button with no announced name cannot be clicked.

use std::cell::Cell;
use std::rc::Rc;

use silka_core::input::{NamedKey, PointerButton};
use silka_core::signals::{use_signal, Signal};
use silka_core::view::{column, View};
use silka_testing::{Case, Simulator};
use silka_theme::Theme;
use silka_widgets::{button_in, text_in, Fonts};

const UP: &str = "Add";
const DOWN: &str = "Subtract";

/// A counter page: two buttons and a line of text that states the value.
fn page(fonts: &Fonts, cx: &silka_core::app::BuildCtx) -> View {
    let theme: Theme = cx.expect_env::<Signal<Theme>>().get();
    let value = use_signal(|| 0i32);
    column([
        button_in(fonts, &theme, UP)
            .on_press(move || value.set(value.get() + 1))
            .into(),
        button_in(fonts, &theme, DOWN)
            .on_press(move || value.set(value.get() - 1))
            .into(),
        View::from(text_in(fonts, format!("Value {}", value.get()))),
    ])
    .spacing(8.0)
    .into()
}

fn sim() -> Simulator {
    let fonts = Fonts::bundled_only();
    let mut s = Simulator::case(Case::ALL[0], move |cx| page(&fonts, cx))
        .size(320.0, 240.0)
        .animator(silka_widgets::advance);
    s.settle();
    s
}

/// The value the page announces, read back through the a11y tree.
fn value(s: &Simulator) -> i32 {
    let tree = s.access_tree();
    let label = tree
        .entries()
        .iter()
        .filter_map(|e| e.node.label.clone())
        .find(|l| l.starts_with("Value "))
        .unwrap_or_else(|| panic!("there is no value line:\n{}", tree.dump()));
    label
        .trim_start_matches("Value ")
        .parse()
        .expect("the value is a number")
}

#[test]
fn a_click_by_accessible_name_runs_the_callback() {
    let mut s = sim();
    assert_eq!(value(&s), 0);

    s.click_label(UP);
    s.settle();
    assert_eq!(value(&s), 1, "one click = one increment");

    s.click_label(DOWN);
    s.settle();
    assert_eq!(value(&s), 0);
}

#[test]
fn cancelling_a_gesture_produces_no_click() {
    // The distinction no coordinate-free test can make: a pointer that is
    // pressed and then taken away by the OS must not fire `on_press`.
    let mut s = sim();
    let point = s.require_center(UP);
    s.move_to(point);
    s.press();
    s.cancel();
    s.settle();
    assert_eq!(value(&s), 0, "cancel is not a click");
}

#[test]
fn releasing_outside_the_button_produces_no_click() {
    let mut s = sim();
    let point = s.require_center(UP);
    s.move_to(point);
    s.press();
    s.move_to(silka_paint::Point::new(point.x, point.y + 200.0));
    s.release();
    s.settle();
    assert_eq!(value(&s), 0, "a release out of bounds is not a click");
}

#[test]
fn a_button_can_be_activated_from_the_keyboard() {
    // Keyboard activation is an accessibility requirement, not a nicety: a
    // control reachable only by mouse is a control some users cannot use.
    let mut s = sim();
    s.tab();
    s.settle();
    s.key(NamedKey::Space);
    s.settle();
    assert_eq!(value(&s), 1, "Tab then Space must press the first button");
}

#[test]
fn repeated_clicks_accumulate() {
    let mut s = sim();
    for _ in 0..5 {
        s.click_label(UP);
        s.settle();
    }
    assert_eq!(value(&s), 5);
}

#[test]
fn the_secondary_button_is_not_a_primary_click() {
    let mut s = sim();
    let point = s.require_center(UP);
    s.move_to(point);
    s.press_button(PointerButton::Secondary);
    s.release_button(PointerButton::Secondary);
    s.settle();
    assert_eq!(value(&s), 0);
}

#[test]
fn the_application_goes_quiet_again_after_interaction() {
    // The promise §3.5 makes: once a spring has arrived, nothing keeps asking
    // for frames. A harness that could not observe this would let a permanently
    // awake GPU ship.
    let mut s = sim();
    s.click_label(UP);
    let frames = s.settle();
    assert!(frames > 1, "the press animation must take several frames");
    assert!(s.ui().is_idle(), "once quiet, nothing is pending");
    assert!(!s.ui().is_animating());
}

#[test]
fn the_callback_is_called_only_once_per_click() {
    // Counting in a `Cell` rather than through the signal: a double invocation
    // that happens to be idempotent in the UI is still a bug in the router.
    let count_up = Rc::new(Cell::new(0u32));
    let for_view = count_up.clone();
    let fonts = Fonts::bundled_only();
    let mut s = Simulator::case(Case::ALL[0], move |cx| {
        let theme: Theme = cx.expect_env::<Signal<Theme>>().get();
        let count_up = for_view.clone();
        column([button_in(&fonts, &theme, UP).on_press(move || {
            count_up.set(count_up.get() + 1);
        })])
        .into()
    })
    .size(320.0, 240.0)
    .animator(silka_widgets::advance);
    s.settle();

    s.click_label(UP);
    s.settle();
    assert_eq!(count_up.get(), 1);
}
