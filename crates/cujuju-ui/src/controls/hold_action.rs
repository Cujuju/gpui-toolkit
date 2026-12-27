//! Press-and-hold or hover-to-confirm actions, and their progress indicator.

use super::{
    presence::{Presence, on_gesture_lost},
    support::{Action, On, TapWatch, TextDirection, repeat_tap},
};
use crate::layer::{
    is_activation, is_new_activation, modal_above, newest_order, release_key, watch_keys,
};
use cujuju_core::hold::{HoldConfig, HoldEvent, HoldId, HoldState, HoldTrigger, StrokePlacement};
use gpui::{
    App, Bounds, Context, Entity, EntityId, FocusHandle, HitboxBehavior, Hsla, KeyDownEvent,
    KeyUpEvent, LineCap, MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent,
    PathBuilder, PathStyle, Pixels, StrokeOptions, Subscription, TouchDragEvent, TouchPhase,
    Window, WindowId, canvas, div, point, prelude::*, px, size,
};
use std::{
    f32::consts::{PI, TAU},
    rc::Rc,
};

/// How the hold in progress was started, so that its end is recognized.
#[derive(Clone, Debug, Default, PartialEq)]
enum Press {
    #[default]
    None,
    Mouse,
    Touch,
    /// A pointer hold configured to continue after release outside.
    ReleasedOutside,
    /// The key, and what had focus. The release goes unseen once focus moves.
    Key(String, Option<FocusHandle>),
}

/// A hold and what it does. Keep it in the owning view and wrap its button in
/// [`HoldAction::target`]. Dropping it ends a hold without reporting a cancellation.
pub struct HoldAction {
    state: HoldState,
    enabled: bool,
    cancel_pointer_on_keydown: bool,
    suppress_release: bool,
    hovered: bool,
    press: Press,
    taps: TapWatch,
    presence: Presence,
    /// The `SensorMark` last drawn.
    sensor: Option<EntityId>,
    on_complete: Action,
    on_progress: Option<On<f32>>,
    on_stage: Option<On<usize>>,
    on_cancel: Option<Action>,
    /// The newest layer when the hold started. A later dialog ends it.
    order: usize,
    /// The window whose events end a hold. A dock can move the target to another window.
    window: WindowId,
    _lost: [Subscription; 2],
}

/// Lives as long as the sensor is on the page.
struct SensorMark {
    _keys: Option<Subscription>,
}

impl SensorMark {
    fn new(hold: &Entity<HoldAction>, window: &Window, cx: &mut Context<Self>) -> Self {
        let mark = cx.entity_id();
        let keys = hold.read(cx).cancel_pointer_on_keydown.then(|| {
            // Intercept before bindings, including when the pressed target does not have focus.
            let weak = hold.downgrade();
            cx.intercept_keystrokes(move |_, window, cx| {
                let Some(hold) = weak.upgrade() else { return };
                let current = hold.read(cx);
                if current.sensor != Some(mark)
                    || current.window != window.window_handle().window_id()
                    || !current.is_holding()
                {
                    return;
                }
                if matches!(current.press, Press::Mouse | Press::Touch) {
                    // Keep the press until release so the interrupting key cannot take it over.
                    hold.update(cx, |s, _| s.suppress_release = true);
                    HoldAction::cancel(&hold, window, cx);
                } else if current.press == Press::ReleasedOutside
                    || (current.hovered && current.state.config.trigger == HoldTrigger::Hover)
                {
                    HoldAction::vanish(&hold, window, cx);
                }
            })
        });
        let hold = hold.downgrade();
        cx.on_release_in(window, move |_, window, cx| {
            if let Some(hold) = hold.upgrade()
                && hold.read(cx).sensor == Some(mark)
            {
                HoldAction::vanish(&hold, window, cx);
            }
        })
        .detach();
        Self { _keys: keys }
    }
}

impl HoldAction {
    pub fn new(
        config: HoldConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
        on_complete: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        watch_keys(cx);
        Self {
            state: HoldState::new(config),
            enabled: true,
            cancel_pointer_on_keydown: false,
            suppress_release: false,
            hovered: false,
            press: Press::None,
            taps: TapWatch::default(),
            presence: Presence::default(),
            sensor: None,
            on_complete: Rc::new(on_complete),
            on_progress: None,
            on_stage: None,
            on_cancel: None,
            order: 0,
            window: window.window_handle().window_id(),
            _lost: on_gesture_lost(window, cx, Self::lose),
        }
    }

    /// Cancel pointer holds on a keystroke in this window, leaving keyboard holds alone.
    #[must_use]
    pub fn cancel_pointer_on_keydown(mut self) -> Self {
        self.cancel_pointer_on_keydown = true;
        self
    }

    #[must_use]
    pub fn on_progress(mut self, listener: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_progress = Some(Rc::new(listener));
        self
    }

    /// Receives the index of each stage as it is reached.
    #[must_use]
    pub fn on_stage(mut self, listener: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_stage = Some(Rc::new(listener));
        self
    }

    #[must_use]
    pub fn on_cancel(mut self, listener: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_cancel = Some(Rc::new(listener));
        self
    }

    /// Stops new holds from starting. A hold in progress continues.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    #[must_use]
    pub fn is_holding(&self) -> bool {
        self.state.is_holding()
    }

    #[must_use]
    pub fn progress(&self) -> f32 {
        self.state.progress()
    }

    /// True once after completion or keyboard interruption of a pointer hold. Check it in the target's click listener.
    pub fn take_suppressed_click(&mut self) -> bool {
        std::mem::take(&mut self.suppress_release) || self.state.take_suppressed_click()
    }

    /// Starts a hold without a press. The target does not have to be in view.
    pub fn start(hold: &Entity<Self>, window: &mut Window, cx: &mut App) {
        if !hold.read(cx).enabled {
            return;
        }
        Self::cancel(hold, window, cx);
        let now = cx.background_executor().now();
        let order = newest_order(cx);
        let id = hold.update(cx, |hold, cx| {
            cx.notify();
            hold.suppress_release = false;
            hold.order = order;
            hold.state.start(now)
        });
        Self::schedule(hold, id, window);
    }

    pub fn cancel(hold: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let on_cancel = hold.update(cx, |hold, cx| {
            if !hold.state.cancel() {
                return None;
            }
            cx.notify();
            hold.on_cancel.clone()
        });
        if let Some(on_cancel) = on_cancel {
            on_cancel(window, cx);
        }
    }

    /// Ends a hold whose release this window may never see.
    fn lose(hold: &Entity<Self>, window: &mut Window, cx: &mut App) {
        hold.update(cx, |hold, _| {
            if hold.press == Press::Touch {
                hold.hovered = false;
            }
            hold.press = Press::None;
        });
        Self::cancel(hold, window, cx);
    }

    /// Ends a hold whose target is gone. The pointer has to enter it again.
    fn vanish(hold: &Entity<Self>, window: &mut Window, cx: &mut App) {
        hold.update(cx, |hold, _| hold.hovered = false);
        Self::lose(hold, window, cx);
    }

    /// Listens in the window that shows the target. A hold does not move there with it.
    fn enter(hold: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let id = window.window_handle().window_id();
        if hold.read(cx).window == id {
            return;
        }
        hold.update(cx, |hold, cx| {
            hold.window = id;
            hold._lost = on_gesture_lost(window, cx, Self::lose);
        });
        let hold = hold.clone();
        window.defer(cx, move |window, cx| Self::vanish(&hold, window, cx));
    }

    /// Ends the hold if a dialog has opened, or focus has left a held key, since it started.
    fn is_interrupted(hold: &Entity<Self>, window: &mut Window, cx: &mut App) -> bool {
        let this = hold.read(cx);
        let unfocused = match &this.press {
            Press::Key(_, focus) => window.focused(cx) != *focus,
            _ => false,
        };
        let interrupted = unfocused || modal_above(this.order, window, cx);
        if interrupted {
            Self::lose(hold, window, cx);
        }
        interrupted
    }

    fn schedule(hold: &Entity<Self>, id: HoldId, window: &Window) {
        let hold = hold.downgrade();
        window.on_next_frame(move |window, cx| {
            if let Some(hold) = hold.upgrade() {
                Self::frame(&hold, id, window, cx);
            }
        });
    }

    fn frame(hold: &Entity<Self>, id: HoldId, window: &mut Window, cx: &mut App) {
        // A frame of an earlier hold may come from another window, whose dialogs do not matter.
        if !hold.read(cx).state.is_current(id) || Self::is_interrupted(hold, window, cx) {
            return;
        }
        let now = cx.background_executor().now();
        // Each callback runs with the hold released, so it may cancel or restart it.
        while let Some(event) = hold.update(cx, |hold, cx| {
            cx.notify();
            hold.state.next_event(id, now)
        }) {
            let this = hold.read(cx);
            match event {
                HoldEvent::Progress(progress) => {
                    if let Some(listener) = this.on_progress.clone() {
                        listener(progress, window, cx);
                    }
                }
                HoldEvent::Stage(index) => {
                    if let Some(listener) = this.on_stage.clone() {
                        listener(index, window, cx);
                    }
                }
                HoldEvent::Completed => {
                    let listener = this.on_complete.clone();
                    listener(window, cx);
                }
            }
            // What a callback did can end the hold before anything else in this frame.
            if Self::is_interrupted(hold, window, cx) {
                return;
            }
        }
        if hold.read(cx).state.is_current(id) {
            Self::schedule(hold, id, window);
        }
    }

    /// True while the mouse must leave the hold alone.
    fn ignores_mouse(&self) -> bool {
        self.press == Press::Touch || self.follows_key()
    }

    /// True while a touch must leave the hold alone.
    fn ignores_touch(&self) -> bool {
        self.press == Press::Mouse && self.is_holding() || self.follows_key()
    }

    fn follows_key(&self) -> bool {
        matches!(self.press, Press::Key(..)) && self.is_holding()
    }

    fn press_key(hold: &Entity<Self>, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
        let this = hold.read(cx);
        if this.state.config.trigger != HoldTrigger::Press
            || this.is_holding()
            || this.press == Press::Touch
            || (this.press == Press::Mouse && this.suppress_release)
            || !this.enabled
            || !this.presence.is_shown()
            || !is_new_activation(event, cx)
        {
            return;
        }
        let press = Press::Key(event.keystroke.key.clone(), window.focused(cx));
        hold.update(cx, |hold, _| hold.press = press);
        Self::start(hold, window, cx);
    }

    fn release_key(hold: &Entity<Self>, event: &KeyUpEvent, window: &mut Window, cx: &mut App) {
        let released = &event.keystroke.key;
        release_key(released, cx);
        if matches!(&hold.read(cx).press, Press::Key(key, _) if key == released) {
            hold.update(cx, |hold, _| hold.press = Press::None);
            Self::cancel(hold, window, cx);
        }
    }

    fn begin_press(hold: &Entity<Self>, press: Press, window: &mut Window, cx: &mut App) {
        if !hold.read(cx).presence.is_shown() {
            return;
        }
        hold.update(cx, |hold, _| (hold.hovered, hold.press) = (true, press));
        Self::start(hold, window, cx);
    }

    fn end_press(hold: &Entity<Self>, inside: bool, window: &mut Window, cx: &mut App) {
        if !inside && hold.read(cx).suppress_release {
            // An outside release produces no click to suppress.
            hold.update(cx, |hold, _| hold.suppress_release = false);
        }
        if inside || hold.read(cx).state.config.cancel_on_release_outside {
            hold.update(cx, |hold, _| hold.press = Press::None);
            Self::cancel(hold, window, cx);
        } else {
            hold.update(cx, |hold, _| {
                if matches!(hold.press, Press::Mouse | Press::Touch) {
                    hold.press = Press::ReleasedOutside;
                }
            });
        }
    }

    /// Makes `element` a tab stop that a pointer, Enter or Space can hold. Set another tab index on
    /// the result if needed. Keys hold only with [`HoldTrigger::Press`].
    pub fn target<E>(hold: &Entity<Self>, element: E) -> E
    where
        E: InteractiveElement + ParentElement + Styled,
    {
        let (guard, down, up) = (hold.clone(), hold.clone(), hold.clone());
        element
            .relative()
            .tab_index(0)
            .capture_key_down(move |event, window, cx| {
                // GPUI otherwise queues a second click for the interrupting Enter or Space.
                let hold = guard.read(cx);
                if hold.suppress_release
                    && matches!(hold.press, Press::Mouse | Press::Touch)
                    && is_activation(&event.keystroke.key)
                    && !event.keystroke.modifiers.modified()
                {
                    window.prevent_default();
                }
            })
            .on_key_down(move |event, window, cx| Self::press_key(&down, event, window, cx))
            // Capture, so a hold is canceled before the release becomes a click.
            .capture_key_up(move |event, window, cx| Self::release_key(&up, event, window, cx))
            .child(Self::sensor(hold))
    }

    /// An invisible layer that follows only the pointer over its `relative()` parent. Prefer
    /// [`Self::target`], which also works from the keyboard.
    pub fn sensor(hold: &Entity<Self>) -> impl IntoElement {
        Sensor(hold.clone())
    }

    fn listen(hold: Entity<Self>) -> impl IntoElement {
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, cx| {
                let trigger = |hold: &Entity<Self>, cx: &App| hold.read(cx).state.config.trigger;
                let taps = hold.read(cx).taps.clone();
                taps.watch(window);
                window.on_mouse_event({
                    let (hold, hitbox, taps) = (hold.clone(), hitbox.clone(), taps.clone());
                    move |event: &MouseDownEvent, phase, window, cx| {
                        if phase.bubble()
                            && event.button == MouseButton::Left
                            && trigger(&hold, cx) == HoldTrigger::Press
                            && !hold.read(cx).ignores_mouse()
                            && !taps.is_tap()
                            && hitbox.is_hovered(window)
                        {
                            Self::begin_press(&hold, Press::Mouse, window, cx);
                        }
                    }
                });
                window.on_mouse_event({
                    let (hold, hitbox) = (hold.clone(), hitbox.clone());
                    // Capture, so a target that stops the event still releases the hold.
                    move |event: &MouseUpEvent, phase, window, cx| {
                        if !phase.capture() || event.button != MouseButton::Left {
                            return;
                        }
                        if hold.read(cx).ignores_mouse() || taps.is_tap() {
                            return;
                        }
                        // `is_hovered` is false after a key press, wherever the mouse is.
                        let inside = trigger(&hold, cx) == HoldTrigger::Press
                            && hitbox.is_hovered_at(event.position, window);
                        Self::end_press(&hold, inside, window, cx);
                    }
                });
                let hover = {
                    let hold = hold.clone();
                    move |hovered: bool, window: &mut Window, cx: &mut App| {
                        let hovered = hovered && hold.read(cx).presence.is_shown();
                        let was_hovered = hold
                            .update(cx, |hold, _| std::mem::replace(&mut hold.hovered, hovered));
                        if was_hovered == hovered {
                            return;
                        }
                        let on_hover = trigger(&hold, cx) == HoldTrigger::Hover;
                        if hovered && on_hover {
                            Self::start(&hold, window, cx);
                        } else if !hovered
                            && (on_hover || hold.read(cx).state.config.cancel_on_leave)
                        {
                            Self::cancel(&hold, window, cx);
                        }
                    }
                };
                window.on_mouse_event({
                    let (hold, hover, hitbox) = (hold.clone(), hover.clone(), hitbox.clone());
                    move |event: &MouseMoveEvent, phase, window, cx| {
                        if !phase.capture() || hold.read(cx).ignores_mouse() {
                            return;
                        }
                        let inside = hitbox.is_hovered(window);
                        // The release can happen where this window does not see it.
                        if hold.read(cx).press == Press::Mouse
                            && event.pressed_button != Some(MouseButton::Left)
                        {
                            Self::end_press(&hold, inside, window, cx);
                        }
                        hover(inside, window, cx);
                    }
                });
                window.on_mouse_event({
                    let (hold, hover) = (hold.clone(), hover.clone());
                    move |event: &TouchDragEvent, phase, window, cx| {
                        if event.phase == TouchPhase::Started {
                            if phase.bubble()
                                && trigger(&hold, cx) == HoldTrigger::Press
                                && hitbox.is_hovered(window)
                            {
                                // Claiming the touch keeps it from becoming a scroll, or a click
                                // that would end a hold of the mouse.
                                window.prevent_default();
                                cx.stop_propagation();
                                if !hold.read(cx).ignores_touch() {
                                    Self::begin_press(&hold, Press::Touch, window, cx);
                                }
                            }
                            return;
                        }
                        if !phase.capture() || hold.read(cx).press != Press::Touch {
                            return;
                        }
                        let inside = hitbox.bounds.contains(&event.position);
                        match event.phase {
                            TouchPhase::Ended => {
                                Self::end_press(&hold, inside, window, cx);
                                hover(false, window, cx);
                                let completed =
                                    hold.update(cx, |hold, _| hold.take_suppressed_click());
                                // Completing the hold may have put something else here.
                                if !completed && hitbox.is_hovered_at(event.position, window) {
                                    // The touch was claimed, so GPUI makes no click of it.
                                    let at = event.position;
                                    window.defer(cx, move |window, cx| repeat_tap(at, window, cx));
                                }
                            }
                            TouchPhase::Cancelled => {
                                Self::end_press(&hold, true, window, cx);
                                hover(false, window, cx);
                            }
                            _ => hover(inside, window, cx),
                        }
                    }
                });
                window.on_mouse_event(move |_: &MouseExitEvent, phase, window, cx| {
                    if phase.capture() && !hold.read(cx).ignores_mouse() {
                        hover(false, window, cx);
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }
}

#[derive(IntoElement)]
struct Sensor(Entity<HoldAction>);

impl RenderOnce for Sensor {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let hold = self.0;
        HoldAction::enter(&hold, window, cx);
        let key = ("hold-sensor", hold.entity_id());
        let mark = window.use_keyed_state(key, cx, |window, cx| SensorMark::new(&hold, window, cx));
        let presence = hold.update(cx, |hold, _| {
            hold.sensor = Some(mark.entity_id());
            hold.presence.clone()
        });
        let hidden = hold.clone();
        let presence = presence.track(window, cx, move |window, cx| {
            HoldAction::vanish(&hidden, window, cx);
        });
        div()
            .absolute()
            .inset_0()
            .child(presence)
            .child(HoldAction::listen(hold))
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum HoldShape {
    #[default]
    Circle,
    Rect,
    /// A fill from the leading edge.
    Bar,
}

const STROKE_WIDTH: f32 = 2.;
const RECT_RADIUS: f32 = 6.;

/// Draws progress around or across its `relative()` parent.
#[derive(IntoElement)]
pub struct HoldIndicator {
    progress: f32,
    color: Hsla,
    shape: HoldShape,
    stroke_width: f32,
    radius: f32,
    parent_border: f32,
    placement: StrokePlacement,
    inset: f32,
    start_angle: f32,
    start_at_corner: bool,
    counterclockwise: bool,
    line_cap: Option<LineCap>,
    size: Option<(f32, f32)>,
}

/// `progress` runs from 0 to 1. Apply any easing before passing it.
pub fn hold_indicator(progress: f32, color: impl Into<Hsla>) -> HoldIndicator {
    HoldIndicator {
        progress: progress.clamp(0., 1.),
        color: color.into(),
        shape: HoldShape::default(),
        stroke_width: STROKE_WIDTH,
        radius: RECT_RADIUS,
        parent_border: 0.,
        placement: StrokePlacement::default(),
        inset: 0.,
        start_angle: 0.,
        start_at_corner: false,
        counterclockwise: false,
        line_cap: None,
        size: None,
    }
}

impl HoldIndicator {
    #[must_use]
    pub fn shape(mut self, shape: HoldShape) -> Self {
        self.shape = shape;
        self
    }

    #[must_use]
    pub fn stroke_width(mut self, width: f32) -> Self {
        self.stroke_width = width;
        self
    }

    /// The parent's border width and corner radius, which the stroke follows.
    #[must_use]
    pub fn parent_border(mut self, width: f32, radius: f32) -> Self {
        (self.parent_border, self.radius) = (width, radius);
        self
    }

    /// Where the stroke sits, moved inward by `inset` pixels.
    #[must_use]
    pub fn placement(mut self, placement: StrokePlacement, inset: f32) -> Self {
        (self.placement, self.inset) = (placement, inset);
        self
    }

    /// Start a rectangular stroke after the upper-left corner, mirrored for counterclockwise.
    #[must_use]
    pub fn start_at_corner(mut self) -> Self {
        self.start_at_corner = true;
        self
    }

    /// Degrees clockwise from the top. Circles only.
    #[must_use]
    pub fn start_angle(mut self, degrees: f32) -> Self {
        self.start_angle = degrees;
        self
    }

    #[must_use]
    pub fn counterclockwise(mut self) -> Self {
        self.counterclockwise = true;
        self
    }

    #[must_use]
    pub fn line_cap(mut self, cap: LineCap) -> Self {
        self.line_cap = Some(cap);
        self
    }

    /// Uses its own size in the layout instead of filling the parent.
    #[must_use]
    pub fn sized(mut self, width: f32, height: f32) -> Self {
        self.size = Some((width, height));
        self
    }

    fn path(&self, bounds: Bounds<Pixels>) -> Option<gpui::Path> {
        let width = self.stroke_width;
        let center = bounds.center();
        let mut path = PathBuilder::stroke(px(width));
        let default_cap = match self.shape {
            HoldShape::Circle => LineCap::Round,
            _ => LineCap::Square,
        };
        path = path.with_style(PathStyle::Stroke(StrokeOptions {
            line_width: width,
            line_cap: self.line_cap.unwrap_or(default_cap),
            ..Default::default()
        }));
        let turn = if self.counterclockwise { -1. } else { 1. };
        match self.shape {
            HoldShape::Circle => {
                let side = f32::from(bounds.size.width.min(bounds.size.height));
                let radius = (side - width) / 2.;
                if radius <= 0. {
                    return None;
                }
                let at = |progress: f32| {
                    let angle = self.start_angle.to_radians() - PI / 2. + turn * TAU * progress;
                    center + point(px(radius * angle.cos()), px(radius * angle.sin()))
                };
                let radii = point(px(radius), px(radius));
                path.move_to(at(0.));
                // Half turns keep each arc unambiguous.
                for end in [self.progress.min(0.5), self.progress] {
                    path.arc_to(radii, px(0.), false, !self.counterclockwise, at(end));
                }
            }
            HoldShape::Rect => {
                let half_width = f32::from(bounds.size.width) / 2. - width / 2.;
                let half_height = f32::from(bounds.size.height) / 2. - width / 2.;
                if half_width <= 0. || half_height <= 0. {
                    return None;
                }
                let outset = self.placement.outset(width, self.parent_border, self.inset);
                let radius = ((self.radius + outset).max(0.) - width / 2.)
                    .clamp(0., half_width.min(half_height));
                let at = |x: f32, y: f32| center + point(px(turn * x), px(y));
                let radii = point(px(radius), px(radius));
                let (w, h, r) = (half_width, half_height, radius);
                let start = if self.start_at_corner { -w + r } else { 0. };
                path.move_to(at(start, -h));
                for (line, corner) in [
                    ((w - r, -h), (w, -h + r)),
                    ((w, h - r), (w - r, h)),
                    ((-w + r, h), (-w, h - r)),
                    ((-w, -h + r), (-w + r, -h)),
                ] {
                    path.line_to(at(line.0, line.1));
                    if r > 0. {
                        path.arc_to(
                            radii,
                            px(0.),
                            false,
                            !self.counterclockwise,
                            at(corner.0, corner.1),
                        );
                    }
                }
                if !self.start_at_corner {
                    path.line_to(at(start, -h));
                }
                let perimeter = 4. * (w + h - 2. * r) + TAU * r;
                if self.progress < 1. {
                    path = path.dash_array(&[px(perimeter * self.progress), px(perimeter)]);
                }
            }
            HoldShape::Bar => return None,
        }
        path.build().ok()
    }
}

impl RenderOnce for HoldIndicator {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let outset = match self.shape {
            HoldShape::Bar => 0.,
            _ => self
                .placement
                .outset(self.stroke_width, self.parent_border, self.inset),
        };
        let rtl = TextDirection::is_rtl(cx);
        let own_size = self.size;
        // A sized indicator still draws its stroke around its own box.
        let edge = px(-outset
            - if own_size.is_none() && self.shape != HoldShape::Bar {
                self.parent_border
            } else {
                0.
            });
        let drawing = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                if self.progress <= 0. {
                    return;
                }
                if self.shape == HoldShape::Bar {
                    let filled = size(bounds.size.width * self.progress, bounds.size.height);
                    let left = if rtl {
                        bounds.right() - filled.width
                    } else {
                        bounds.left()
                    };
                    let bar = Bounds::new(point(left, bounds.top()), filled);
                    window.paint_quad(gpui::fill(bar, self.color));
                } else if let Some(path) = self.path(bounds) {
                    window.paint_path(path, self.color);
                }
            },
        )
        .absolute()
        .top(edge)
        .right(edge)
        .bottom(edge)
        .left(edge);
        match own_size {
            Some((width, height)) => div()
                .relative()
                .flex_none()
                .w(px(width))
                .h(px(height))
                .child(drawing)
                .into_any_element(),
            None => drawing.into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{ContentMask, PaintedPath, PathCurve, PathPaint, PathTile};

    const INDICATOR_SIZE: f32 = 100.;
    const QUARTER_PROGRESS: f32 = 0.25;

    #[test]
    fn square_corner_starts_along_the_top_edge() {
        let bounds = Bounds::new(
            point(px(0.), px(0.)),
            size(px(INDICATOR_SIZE), px(INDICATOR_SIZE)),
        );
        let path = hold_indicator(QUARTER_PROGRESS, gpui::white())
            .shape(HoldShape::Rect)
            .parent_border(0., 0.)
            .stroke_width(2.)
            .start_at_corner()
            .placement(StrokePlacement::Center, 0.)
            .path(bounds)
            .expect("rectangle path");
        let painted = PaintedPath::new(path, 1., ContentMask { bounds }, gpui::white().into());
        let mut paints = Vec::new();
        painted.append_to(&mut paints, &mut Vec::new(), &mut Vec::new());
        assert_eq!(paints.len(), 1);
        let stroke = paints[0].bounds;
        assert!(stroke.size.width > stroke.size.height);
        assert!(stroke.bottom() < bounds.scale(1.).center().y);
    }

    #[test]
    fn start_angle_rotates_circle_arc_to_matching_quadrant() {
        let bounds = Bounds::new(
            point(px(0.), px(0.)),
            size(px(INDICATOR_SIZE), px(INDICATOR_SIZE)),
        );
        let box_center = bounds.scale(1.).center();
        for (angle, right_half, bottom_half) in [
            (0., true, false),
            (90., true, true),
            (180., false, true),
            (270., false, false),
        ] {
            let path = hold_indicator(QUARTER_PROGRESS, gpui::white())
                .shape(HoldShape::Circle)
                .start_angle(angle)
                .path(bounds)
                .expect("circle path");
            let painted = PaintedPath::new(path, 1., ContentMask { bounds }, gpui::white().into());
            let (mut paints, mut curves, mut tiles) = (
                Vec::<PathPaint>::new(),
                Vec::<PathCurve>::new(),
                Vec::<PathTile>::new(),
            );
            painted.append_to(&mut paints, &mut curves, &mut tiles);
            assert_eq!(paints.len(), 1, "angle {angle}");
            let arc_center = paints[0].bounds.center();
            assert_eq!(
                arc_center.x > box_center.x,
                right_half,
                "angle {angle}: {arc_center:?} vs {box_center:?}"
            );
            assert_eq!(
                arc_center.y > box_center.y,
                bottom_half,
                "angle {angle}: {arc_center:?} vs {box_center:?}"
            );
        }
    }
}
