//! Demo page: the **interactive spring playground** (REKOMENDASI §3.5).
//!
//! Every transition in this design system is a spring, and a spring is the one
//! thing a screenshot cannot show. This page is where it can be *felt*: four
//! lanes race the same distance at the same instant, three of them on the
//! framework's presets ([`Spring::smooth`], [`Spring::snappy`],
//! [`Spring::bouncy`]) and the fourth on parameters you move with sliders.
//!
//! | What it proves | How to try it in the window |
//! |---|---|
//! | Springs are **retargetable mid-flight** | Click far to the right, then immediately click on the left: the pucks reverse **carrying their velocity**; they never jump |
//! | Position **and** velocity are state, not a timeline | Drag across a lane: the puck chases the finger continuously instead of restarting an animation on every move |
//! | Duration/bounce is the API, stiffness/damping is the consequence | Move the sliders: the readout under them is derived from the spring, not typed in twice (WWDC23: perceptual duration, not stiffness) |
//! | Reduced motion is honoured | Flip "Reduce motion" in the top bar: the bouncy lane stops overshooting, and nothing else about the page changes |
//! | Idle really is zero | Once the pucks settle, the window stops asking for frames — the GPU sleeps until the next click (§3.5) |
//!
//! The lane is the gallery's **own render node**. That is deliberate: it shows
//! that a component outside `silka-widgets` obeys exactly the same contract —
//! `layout`/`paint`/`access`/`event`, its springs stepped by an `advance`
//! function the application composes into a single tick, and not one wgpu type
//! in sight (§3.2, §3.5, §3.8).

use std::rc::Rc;

use silka_core::access::{AccessNode, AccessRole};
use silka_core::animation::{Spring, SpringValue, Tick};
use silka_core::app::{component, BuildCtx, ScaleFactor};
use silka_core::input::{Event, EventCtx, HitBehavior, PointerButton, PointerPhase};
use silka_core::scheduler::Dirty;
use silka_core::signals::{use_signal, Signal};
use silka_core::tree::{
    BoxConstraints, CrossAlign, LayoutCtx, MainAlign, NodeId, PaintCtx, RenderNode, RenderTree,
};
use silka_core::view::{column, constrained, row, Builder, View, ViewNode};
use silka_paint::{Color, Corners, Insets, Point, Quad, Rect, ShadowPair, Size};
use silka_theme::Theme;
use silka_widgets::{active_fonts, button, button_variant, slider, text, ButtonVariant};

/// The page title.
pub const TITLE: &str = "Spring";

/// The width of the playground, in spacing steps.
const STEP_WIDTH: f32 = 120.0;

/// The a11y name (and slider label) of the duration control.
pub const DURATION: &str = "Duration";
/// The a11y name of the bounce control.
pub const BOUNCE: &str = "Bounce";
/// The button that sends every puck to the far end.
pub const SEND: &str = "Throw to the end";
/// The button that sends every puck home.
pub const BACK_HOME: &str = "Back";
/// The button that sends every puck to the middle.
pub const CENTER: &str = "To the middle";

/// The smallest and largest duration the slider offers, in seconds.
const DURATION_MIN: f32 = 0.1;
const DURATION_MAX: f32 = 1.5;
/// The bounce range: negative is over-damped (creeps in), positive overshoots.
const BOUNCE_MIN: f32 = -0.4;
const BOUNCE_MAX: f32 = 0.7;

/// Default position of the pucks: near the start, but not glued to the edge.
const INITIAL: f32 = 0.04;

/// One lane of the playground: a name and the spring that drives it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lane {
    /// The label shown above the lane — also its a11y name.
    pub name: &'static str,
    /// Which of the four springs it runs.
    pub kind: Kind,
}

/// Which spring a lane runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// [`Spring::smooth`] — the framework default: no overshoot at all.
    Smooth,
    /// [`Spring::snappy`] — short, with a hint of overshoot.
    Snappy,
    /// [`Spring::bouncy`] — the playful one.
    Bouncy,
    /// The one the sliders control.
    Own,
}

/// The four lanes, top to bottom.
pub const LANE: [Lane; 4] = [
    Lane {
        name: "smooth",
        kind: Kind::Smooth,
    },
    Lane {
        name: "snappy",
        kind: Kind::Snappy,
    },
    Lane {
        name: "bouncy",
        kind: Kind::Bouncy,
    },
    Lane {
        name: "custom",
        kind: Kind::Own,
    },
];

/// The a11y name of one lane.
///
/// Deliberately *not* the same string as the caption printed above it: two
/// nodes sharing a name are two nodes a screen reader cannot tell apart — and
/// two nodes a test cannot tell apart either.
pub fn lane_name(l: Lane) -> String {
    format!("lane {}", l.name)
}

impl Kind {
    /// The spring for this lane; `duration`/`bounce` only matter to
    /// [`Kind::Own`].
    pub fn spring(self, duration: f32, bounce: f32) -> Spring {
        match self {
            Kind::Smooth => Spring::smooth(),
            Kind::Snappy => Spring::snappy(),
            Kind::Bouncy => Spring::bouncy(),
            Kind::Own => Spring::new(duration, bounce),
        }
    }

    /// The lane's colour — a token, never a literal (§2.6).
    pub fn color(self, t: &Theme) -> Color {
        match self {
            Kind::Smooth => t.color.accent,
            Kind::Snappy => t.color.success,
            Kind::Bouncy => t.color.warning,
            Kind::Own => t.color.destructive,
        }
    }
}

/// A one-line summary of a spring, derived from it rather than restated.
///
/// The whole point of the duration/bounce API is that stiffness and damping
/// are **consequences**; printing them next to the sliders is what makes that
/// visible instead of merely claimed.
pub fn summary(spring: Spring) -> String {
    format!(
        "duration {:.2} s · bounce {:+.2} · stiffness {:.0} · damping {:.0} · ratio {:.2}",
        spring.duration(),
        spring.bounce(),
        spring.stiffness(),
        spring.damping(),
        spring.damping_ratio(),
    )
}

// ---------------------------------------------------------------------------
// Page
// ---------------------------------------------------------------------------

/// The view tree for the whole page.
///
/// The title and the prose are read in the root scope; the target and the
/// spring parameters are read one level down, so dragging a slider rebuilds
/// the playground and the readout — not the page (§2.5).
pub fn page(cx: &BuildCtx) -> View {
    let t: Theme = cx.expect_env::<Signal<Theme>>().get();
    let dpi: ScaleFactor = cx.expect_env::<Signal<ScaleFactor>>().get();
    active_fonts().set_scale_factor(dpi.get());

    // The target is owned by the **application**, exactly like a checkbox's
    // value: the node owns the motion, never the destination.
    let target = use_signal(|| INITIAL);
    let duration = use_signal(|| 0.5f32);
    let bounce = use_signal(|| 0.2f32);

    column([
        crate::header::opener(
            cx,
            &t,
            TITLE,
            "Four lanes, one shared destination. Click anywhere on a lane \
                 — then click again across from it before the puck arrives: it \
                 reverses while carrying its velocity rather than starting over \
                 from zero. Drag to keep the target moving.",
        ),
        arena(target, duration, bounce),
        control_panel(target, duration, bounce),
    ])
    .spacing(t.space(4.0))
    .main(MainAlign::Start)
    .cross(CrossAlign::Start)
    .padding(Insets::all(t.space(5.0)))
    .into()
}

/// The four lanes as **one component**: the only place the target is read.
fn arena(target: Signal<f32>, duration: Signal<f32>, bounce: Signal<f32>) -> View {
    component("arena-spring", move |cx| {
        let t: Theme = cx.expect_env::<Signal<Theme>>().get();
        let destination = target.get();
        let d = duration.get();
        let b = bounce.get();

        let mut child: Vec<View> = Vec::with_capacity(LANE.len() * 2);
        for l in LANE {
            child.push(
                text(l.name)
                    .size(t.typography.caption1.size)
                    .color(t.color.tertiary_label)
                    .single_line()
                    .into(),
            );
            child.push(
                track(&t, l.kind.spring(d, b), l.kind.color(&t))
                    .key(l.name)
                    .label(lane_name(l))
                    .target(destination)
                    .on_target(move |v| target.set(v))
                    .into(),
            );
        }

        constrained(
            BoxConstraints::new(t.space(STEP_WIDTH), t.space(STEP_WIDTH), 0.0, f32::INFINITY),
            column(child)
                .spacing(t.space(1.0))
                .cross(CrossAlign::Stretch)
                .padding(Insets::all(t.space(3.0)))
                .background(t.color.surface)
                .corners(t.corners(t.radius.lg))
                .border(t.space(0.25), t.color.separator),
        )
        .into()
    })
}

/// The sliders, the buttons, and the readout derived from them.
fn control_panel(target: Signal<f32>, duration: Signal<f32>, bounce: Signal<f32>) -> View {
    component("spring-controls", move |cx| {
        let t: Theme = cx.expect_env::<Signal<Theme>>().get();
        let d = duration.get();
        let b = bounce.get();

        let duration_row = row([
            View::from(
                text(DURATION)
                    .size(t.typography.body_size)
                    .color(t.color.secondary_label)
                    .single_line(),
            ),
            View::from(constrained(
                BoxConstraints::new(t.space(60.0), t.space(60.0), 0.0, f32::INFINITY),
                slider(d)
                    .range(DURATION_MIN..=DURATION_MAX)
                    .step(0.05)
                    .label(DURATION)
                    .on_change(move |v| duration.set(v)),
            )),
        ])
        .spacing(t.space(3.0))
        .cross(CrossAlign::Center);

        let bounce_row = row([
            View::from(
                text(BOUNCE)
                    .size(t.typography.body_size)
                    .color(t.color.secondary_label)
                    .single_line(),
            ),
            View::from(constrained(
                BoxConstraints::new(t.space(60.0), t.space(60.0), 0.0, f32::INFINITY),
                slider(b)
                    .range(BOUNCE_MIN..=BOUNCE_MAX)
                    .step(0.05)
                    .label(BOUNCE)
                    .on_change(move |v| bounce.set(v)),
            )),
        ])
        .spacing(t.space(3.0))
        .cross(CrossAlign::Center);

        let button_view = row([
            View::from(button(SEND).on_press(move || target.set(1.0))),
            View::from(
                button_variant(BACK_HOME, ButtonVariant::Secondary)
                    .on_press(move || target.set(0.0)),
            ),
            View::from(
                button_variant(CENTER, ButtonVariant::Secondary).on_press(move || target.set(0.5)),
            ),
        ])
        .spacing(t.space(3.0))
        .cross(CrossAlign::Center);

        column([
            View::from(duration_row),
            View::from(bounce_row),
            View::from(
                text(summary(Spring::new(d, b)))
                    .size(t.typography.footnote.size)
                    .color(t.color.tertiary_label)
                    .single_line(),
            ),
            View::from(button_view),
        ])
        .spacing(t.space(3.0))
        .cross(CrossAlign::Start)
        .into()
    })
}

// ---------------------------------------------------------------------------
// Style
// ---------------------------------------------------------------------------

/// Every measurement and colour a lane draws with — all of them tokens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackStyle {
    /// Height of the whole lane.
    pub height: f32,
    /// Thickness of the rail the puck slides along.
    pub thickness: f32,
    /// Diameter of the puck.
    pub puck: f32,
    /// Free space at both ends, so an overshoot stays inside the box instead
    /// of being clipped at the edge — the overshoot is the thing worth seeing.
    pub edge: f32,
    /// The rail's colour.
    pub rel: Color,
    /// The rail's hairline.
    pub limit: Color,
    /// Hairline width.
    pub limit_width: f32,
    /// The colour of the target marker.
    pub marker: Color,
    /// Corner geometry of the rail (a pill).
    pub corners_rel: Corners,
    /// Corner geometry of the puck (a circle).
    pub corners_puck: Corners,
    /// The puck's layered shadow.
    pub shadow: ShadowPair,
}

impl TrackStyle {
    /// Resolve the style from the active theme.
    pub fn from_theme(t: &Theme) -> Self {
        let puck = t.space(6.0);
        Self {
            height: puck + t.space(2.0),
            thickness: t.space(1.5),
            puck,
            edge: t.space(2.0),
            rel: t.color.surface_sunken,
            limit: t.color.separator,
            limit_width: t.space(0.25),
            marker: t.color.tertiary_label,
            corners_rel: t.corners(t.radius.full),
            corners_puck: t.corners(t.radius.full),
            shadow: t.shadow.sm,
        }
    }
}

// ---------------------------------------------------------------------------
// Render node
// ---------------------------------------------------------------------------

/// The action a lane reports when the pointer picks a new target.
#[derive(Clone)]
pub struct TargetCallback(Rc<dyn Fn(f32)>);

impl TargetCallback {
    /// Wrap a closure.
    pub fn new(f: impl Fn(f32) + 'static) -> Self {
        Self(Rc::new(f))
    }

    /// Run it with the fraction the pointer landed on.
    pub fn call(&self, fraction: f32) {
        (self.0)(fraction)
    }
}

impl PartialEq for TargetCallback {
    /// Identity, not contents: closures are rebuilt on every rebuild.
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl core::fmt::Debug for TargetCallback {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("TargetCallback")
    }
}

/// One lane: a rail, a target marker, and a puck driven by a spring.
#[derive(Debug)]
pub struct TrackSpring {
    value: SpringValue<f32>,
    color: Color,
    style: TrackStyle,
    label: Option<String>,
    size: Size,
    on_target: Option<TargetCallback>,
    /// True between `Down` and `Up`: a `Move` only counts as scrubbing while
    /// the finger is genuinely down (the same rule the slider follows).
    dragging: bool,
}

impl TrackSpring {
    /// The puck's current position, `0.0` at the start and `1.0` at the end.
    ///
    /// It may leave that range while a bouncy spring overshoots — which is
    /// exactly why the lane reserves [`TrackStyle::edge`] at both ends.
    pub fn position(&self) -> f32 {
        self.value.position()
    }

    /// Where the puck is heading.
    pub fn target(&self) -> f32 {
        self.value.target()
    }

    /// The spring currently driving it.
    pub fn spring(&self) -> Spring {
        self.value.spring()
    }

    /// True while the puck is still moving.
    pub fn is_animating(&self) -> bool {
        self.value.is_animating()
    }

    /// Advance by one frame; true when the drawn position changed.
    pub fn advance(&mut self, tick: &Tick) -> bool {
        let before = self.value.position();
        tick.advance(&mut self.value);
        self.value.position() != before
    }

    /// The travel band: where the puck's left edge may sit.
    fn span(&self) -> (f32, f32) {
        let left = self.style.edge;
        let right = (self.size.width - self.style.puck - self.style.edge).max(left);
        (left, right)
    }

    /// The puck's rectangle for a given fraction.
    fn puck_rect(&self, fraction: f32) -> Rect {
        let (left, right) = self.span();
        let x = left + (right - left) * fraction;
        let y = ((self.size.height - self.style.puck) * 0.5).max(0.0);
        Rect::new(x, y, self.style.puck, self.style.puck)
    }

    /// The fraction a pointer at `local` is asking for.
    ///
    /// The puck's **centre** follows the finger, so the point under the cursor
    /// is the point the puck lands on — the same rule as a slider thumb.
    pub fn fraction_from(&self, local: Point) -> f32 {
        let (left, right) = self.span();
        let width = right - left;
        if width <= 0.0 {
            return 0.0;
        }
        ((local.x - self.style.puck * 0.5 - left) / width).clamp(0.0, 1.0)
    }

    /// Report the fraction under the pointer to the application.
    ///
    /// The lane never writes its own target: it asks, the application decides,
    /// and the new value comes back as props. That is what keeps every lane in
    /// step with a single signal (§2.5).
    fn pick_target(&mut self, ctx: &mut EventCtx<'_>) {
        let fraction = self.fraction_from(ctx.local());
        // The callback is copied out before it runs: it writes a signal, and
        // that write schedules a frame through this very node.
        if let Some(cb) = self.on_target.clone() {
            cb.call(fraction);
        }
        ctx.request_animation();
        ctx.request_paint();
        ctx.handled();
    }
}

impl RenderNode for TrackSpring {
    fn type_name(&self) -> &'static str {
        "TrackSpring"
    }

    fn layout(&mut self, _ctx: &mut LayoutCtx<'_>, constraints: BoxConstraints) -> Size {
        // As wide as it is allowed to be, as tall as the style says: the width
        // is the playground, so it must not shrink to its content.
        let width = if constraints.max_width.is_finite() {
            constraints.max_width
        } else {
            self.style.puck * 8.0
        };
        self.size = constraints.constrain(Size::new(width, self.style.height));
        self.size
    }

    fn paint(&self, ctx: &mut PaintCtx<'_>) {
        let g = self.style;
        let size = ctx.size();
        if size.is_empty() {
            return;
        }

        // The rail.
        let y = ((size.height - g.thickness) * 0.5).max(0.0);
        let rel = Rect::new(0.0, y, size.width, g.thickness);
        ctx.quad(
            Quad::new(rel)
                .background(g.rel)
                .corners(g.corners_rel.clamp_to(rel.size))
                .border(g.limit_width, g.limit),
        );

        // Where the puck is heading — a hairline, so the distance still to
        // cover is visible while it is being covered.
        let mark = self.puck_rect(self.target().clamp(0.0, 1.0));
        let mark_width = g.limit_width * 2.0;
        ctx.quad(
            Quad::new(Rect::new(
                mark.center().x - mark_width * 0.5,
                0.0,
                mark_width,
                size.height,
            ))
            .background(g.marker),
        );

        // The puck itself.
        let puck = self.puck_rect(self.position());
        ctx.shadowed(
            Quad::new(puck)
                .background(self.color)
                .corners(g.corners_puck.clamp_to(puck.size)),
            g.shadow,
        );
    }

    fn access(&self, node: &mut AccessNode) {
        // There is no "animated demo" role in the vocabulary, and inventing
        // one would touch the platform adapter; `Image` plus a spoken summary
        // is the honest choice — the same one `silka-chart` makes.
        node.role = AccessRole::Image;
        node.label.clone_from(&self.label);
        node.value = Some(summary(self.spring()));
    }

    fn hit_behavior(&self) -> HitBehavior {
        HitBehavior::Opaque
    }

    fn event(&mut self, ctx: &mut EventCtx<'_>, event: &Event) {
        let Event::Pointer(p) = event else { return };
        match p.phase {
            PointerPhase::Down if p.button == Some(PointerButton::Primary) => {
                self.dragging = true;
                ctx.capture_pointer();
                self.pick_target(ctx);
            }
            // Dragging keeps writing the target: the spring is asked to chase
            // a moving destination, which is the clearest demonstration that
            // retargeting is not a special case.
            PointerPhase::Move if self.dragging => self.pick_target(ctx),
            PointerPhase::Up | PointerPhase::Cancel if self.dragging => {
                self.dragging = false;
                ctx.release_pointer();
                ctx.handled();
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// View
// ---------------------------------------------------------------------------

/// A lane's props — the view form of [`TrackSpring`].
#[derive(Debug, Clone, PartialEq)]
pub struct TrackProps {
    target: f32,
    spring: Spring,
    color: Color,
    style: TrackStyle,
    label: Option<String>,
    on_target: Option<TargetCallback>,
}

impl ViewNode for TrackProps {
    fn build(&self) -> Box<dyn RenderNode> {
        Box::new(TrackSpring {
            // A fresh lane starts **at** its target: a page that has just been
            // opened must not animate in from nowhere.
            value: SpringValue::new(self.target).with_spring(self.spring),
            color: self.color,
            style: self.style,
            label: self.label.clone(),
            size: Size::ZERO,
            on_target: self.on_target.clone(),
            dragging: false,
        })
    }

    fn update(&self, node: &mut dyn RenderNode) -> Dirty {
        let n = node
            .downcast_mut::<TrackSpring>()
            .expect("the same view type means the same render node type");
        let mut dirty = Dirty::NONE;

        if n.value.spring() != self.spring {
            n.value.set_spring(self.spring);
        }
        // The heart of the page: a new target **retargets** the spring, it
        // does not restart it. Position and velocity survive.
        if n.value.target() != self.target {
            n.value.set_target(self.target);
            dirty |= Dirty::PAINT | Dirty::ANIMATION;
        }
        if n.color != self.color {
            n.color = self.color;
            dirty |= Dirty::PAINT;
        }
        if n.style != self.style {
            n.style = self.style;
            dirty |= Dirty::LAYOUT | Dirty::PAINT;
        }
        if n.label != self.label {
            n.label.clone_from(&self.label);
        }
        n.on_target.clone_from(&self.on_target);
        dirty
    }
}

/// A lane builder — a Dart-style constructor (§2.5).
#[derive(Debug)]
pub struct TrackBuilder {
    props: TrackProps,
    key: Option<silka_core::signals::Key>,
}

/// One lane of the playground, driven by `spring` and painted in `color`.
pub fn track(theme: &Theme, spring: Spring, color: Color) -> TrackBuilder {
    TrackBuilder {
        props: TrackProps {
            target: INITIAL,
            spring,
            color,
            style: TrackStyle::from_theme(theme),
            label: None,
            on_target: None,
        },
        key: None,
    }
}

impl TrackBuilder {
    /// This lane's identity among its siblings.
    pub fn key(mut self, key: impl Into<silka_core::signals::Key>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// Where the puck should head, `0.0..=1.0`.
    pub fn target(mut self, target: f32) -> Self {
        self.props.target = target;
        self
    }

    /// The a11y name.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.props.label = Some(label.into());
        self
    }

    /// Called when the pointer picks a new target.
    pub fn on_target(mut self, f: impl Fn(f32) + 'static) -> Self {
        self.props.on_target = Some(TargetCallback::new(f));
        self
    }

    /// Override the resolved style.
    pub fn style(mut self, style: TrackStyle) -> Self {
        self.props.style = style;
        self
    }
}

impl From<TrackBuilder> for View {
    fn from(b: TrackBuilder) -> View {
        let mut builder = Builder::new(b.props);
        if let Some(key) = b.key {
            builder = builder.key(key);
        }
        builder.into()
    }
}

// ---------------------------------------------------------------------------
// Animation pump
// ---------------------------------------------------------------------------

fn all(tree: &RenderTree, id: NodeId, out: &mut Vec<NodeId>) {
    out.push(id);
    for child in tree.children(id) {
        all(tree, *child, out);
    }
}

/// Advance every lane in `tree` by one frame.
///
/// The same shape as [`silka_widgets::advance`] and `silka_chart::advance`,
/// for the same reason: animation belongs to whoever owns the node, and the
/// application still calls **one** function per frame (§3.5). Only pixels
/// change — a puck moves inside its own lane, so nothing is laid out again.
pub fn advance(tree: &mut RenderTree, tick: &Tick) -> Dirty {
    let mut list = Vec::new();
    all(tree, tree.root(), &mut list);

    let mut dirty = Dirty::NONE;
    for id in list {
        let result = tree
            .node_mut_ref::<TrackSpring>(id)
            .map(|l| (l.advance(tick), l.is_animating()));
        if let Some((shifted, moving)) = result {
            if shifted {
                tree.mark_needs_paint(id);
                dirty |= Dirty::PAINT;
            }
            if moving {
                dirty |= Dirty::ANIMATION;
            }
        }
    }
    dirty
}

#[cfg(test)]
mod tests {
    use super::*;
    use silka_core::animation::Motion;
    use silka_core::app::AppRuntime;
    use silka_core::input::PointerEvent;
    use silka_paint::Command;
    use silka_platform::headless_app;
    use silka_theme::{Appearance, Preset};
    use std::time::Duration;

    const VIEWPORT: Size = Size::new(900.0, 760.0);
    const FRAME: Duration = Duration::from_micros(8_333);

    fn ui(theme: Theme) -> AppRuntime {
        let mut ui = headless_app(theme, page).sized(VIEWPORT.width, VIEWPORT.height);
        ui.frame();
        ui
    }

    fn theme() -> Theme {
        Theme::cupertino(Appearance::Dark)
    }

    fn bounds(ui: &AppRuntime, label: &str) -> Rect {
        let tree = ui.access_tree();
        tree.find_label(label)
            .unwrap_or_else(|| panic!("no node labelled {label:?}:\n{}", tree.dump()))
            .bounds
    }

    fn tap(ui: &mut AppRuntime, p: Point) {
        for e in [
            PointerEvent::new(PointerPhase::Move, p, Duration::ZERO),
            PointerEvent::new(PointerPhase::Down, p, Duration::from_millis(8))
                .button(PointerButton::Primary),
            PointerEvent::new(PointerPhase::Up, p, Duration::from_millis(60))
                .button(PointerButton::Primary),
        ] {
            ui.dispatch(&Event::Pointer(e));
        }
        ui.frame();
    }

    /// The first lane's node, straight out of the render tree.
    fn first_lane(ui: &AppRuntime) -> (NodeId, f32, f32) {
        let mut list = Vec::new();
        all(ui.tree(), ui.tree().root(), &mut list);
        for id in list {
            if let Some(l) = ui.tree().node_ref::<TrackSpring>(id) {
                return (id, l.position(), l.target());
            }
        }
        panic!("there are no spring lanes in the tree");
    }

    #[test]
    fn each_lane_has_a_different_spring_preset() {
        assert_eq!(Kind::Smooth.spring(0.5, 0.2), Spring::smooth());
        assert_eq!(Kind::Snappy.spring(0.5, 0.2), Spring::snappy());
        assert_eq!(Kind::Bouncy.spring(0.5, 0.2), Spring::bouncy());
        // Only the fourth lane listens to the sliders.
        assert_eq!(Kind::Own.spring(0.8, 0.4), Spring::new(0.8, 0.4));
    }

    #[test]
    fn the_summary_is_derived_from_the_spring_not_retyped() {
        let s = Spring::new(0.5, 0.0);
        let text = summary(s);
        assert!(text.contains("duration 0.50"), "{text}");
        assert!(
            text.contains(&format!("{:.0}", s.stiffness())),
            "the stiffness does not follow the spring value: {text}"
        );
        // Bounce 0 means critically damped: ratio 1, no overshoot.
        assert!(!s.overshoots());
    }

    #[test]
    fn the_page_draws_all_four_lanes() {
        let ui = ui(theme());
        for l in LANE {
            assert!(
                ui.access_tree().find_label(&lane_name(l)).is_some(),
                "lane '{}' is not in the a11y tree",
                l.name
            );
        }
        assert!(ui
            .scene()
            .commands()
            .iter()
            .any(|c| matches!(c, Command::Quad(_) | Command::Shadow(_))));
    }

    #[test]
    fn a_click_on_a_lane_moves_the_target_of_every_lane() {
        let mut ui = ui(theme());
        let lane = bounds(&ui, &lane_name(LANE[0]));
        // Far right — the target must follow the finger, not a fixed step.
        tap(
            &mut ui,
            Point::new(lane.origin.x + lane.size.width - 4.0, lane.center().y),
        );

        let (_, _, target) = first_lane(&ui);
        assert!(
            target > 0.9,
            "the target should be at the right end, not {target}"
        );
    }

    #[test]
    fn the_puck_moves_and_then_stops_by_itself() {
        let mut ui = ui(theme());
        let lane = bounds(&ui, &lane_name(LANE[0]));
        tap(&mut ui, Point::new(lane.center().x, lane.center().y));

        // A simulated clock, never `Instant::now()`: back-to-back frames in a
        // test are microseconds apart, and a spring asked to advance by zero
        // seconds does exactly what it is told (§9.5). The very first frame of
        // any burst is the one that *starts* the clock, so it carries `dt = 0`
        // by design — the movement begins on the second one.
        let mut clock = std::time::Instant::now();
        clock += FRAME;
        let _ = ui.animate_at(clock, advance);
        ui.frame();
        let (_, initial, _) = first_lane(&ui);

        clock += FRAME;
        let _ = ui.animate_at(clock, advance);
        ui.frame();
        let (_, after_one_frame, _) = first_lane(&ui);
        assert!(
            after_one_frame > initial,
            "the puck did not move at all ({initial} → {after_one_frame})"
        );

        // …and the rest of the frames prove it stops on its own, which is what
        // lets the GPU sleep (§3.5).
        for _ in 0..600 {
            clock += FRAME;
            let dirty = ui.animate_at(clock, advance);
            ui.frame();
            if dirty.is_empty() {
                let (_, position, target) = first_lane(&ui);
                assert!(
                    (position - target).abs() < 0.01,
                    "it stopped far from the target: {position} vs {target}"
                );
                return;
            }
        }
        panic!("the spring never settles");
    }

    #[test]
    fn a_new_target_does_not_restart_from_zero() {
        // Retargeting mid-flight is the page's whole claim: after a first
        // frame the puck has left the start, and a new target must continue
        // from where it is rather than teleport back.
        let mut n = SpringValue::new(0.0f32).with_spring(Spring::smooth());
        n.set_target(1.0);
        n.advance(Duration::from_millis(60), Motion::Full);
        let center = n.position();
        assert!(
            center > 0.0 && center < 1.0,
            "in-between position: {center}"
        );

        n.set_target(0.0);
        assert_eq!(
            n.position(),
            center,
            "a retarget must not move the position"
        );
        assert!(
            n.velocity() > 0.0,
            "the velocity must be carried over, not discarded"
        );
    }

    #[test]
    fn reduced_motion_removes_the_bounce() {
        let bouncy = Spring::bouncy();
        assert!(
            bouncy.overshoots(),
            "a bouncy spring must overshoot the target"
        );
        assert!(
            !Motion::Reduced.spring(bouncy).overshoots(),
            "with reduce motion, the spring must no longer bounce"
        );
    }

    #[test]
    fn the_fraction_follows_the_point_under_the_cursor() {
        let t = theme();
        let style = TrackStyle::from_theme(&t);
        let n = TrackSpring {
            value: SpringValue::new(0.0),
            color: t.color.accent,
            style,
            label: None,
            size: Size::new(400.0, style.height),
            on_target: None,
            dragging: false,
        };
        let (left, right) = n.span();
        assert_eq!(
            n.fraction_from(Point::new(left + style.puck * 0.5, 0.0)),
            0.0
        );
        assert_eq!(
            n.fraction_from(Point::new(right + style.puck * 0.5, 0.0)),
            1.0
        );
        // Outside the band it clamps instead of running off the rail.
        assert_eq!(n.fraction_from(Point::new(-999.0, 0.0)), 0.0);
        assert_eq!(n.fraction_from(Point::new(9_999.0, 0.0)), 1.0);
    }

    #[test]
    fn correct_in_both_presets() {
        for preset in [Preset::Cupertino, Preset::Tailwind] {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = Theme::new(preset, appearance);
                let ui = ui(t);
                assert_eq!(ui.scene().clear_color(), t.color.background);
                // Every colour on the page is a token, so the lane colours
                // must differ between the two presets exactly as the tokens do.
                assert_eq!(Kind::Smooth.color(&t), t.color.accent);
            }
        }
    }
}
