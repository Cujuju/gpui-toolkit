//! A bounded number with step buttons, typing, the wheel and an optional pop-out editor.

use super::{
    date_picker::PickerSize,
    presence::{Presence, on_gesture_lost},
    seg_buttons::hint,
    support::{
        HOVER_OPACITY, On, OnRef, POPOUT_GAP, PRESSED_OPACITY, TapWatch, TextDirection, focus_ring,
        pop_out,
    },
};
use crate::{
    a11y::A11yDisabledExt,
    hooks::FocusScrollExt,
    input::{End, Home, TextInput},
    popover::{Placement, PopoverState, anchored_popover, popover_anchor},
    theme::theme,
};
use cujuju_core::number::{
    CommitMode, NumberSession, NumberSpec, PAGE_STEPS, SCRUB_STEP_PX, ScrubState, SessionEnd,
    StepDirection, repeat_interval,
};
use gpui::{
    AccessibleAction, AnyElement, App, BoxShadow, ClickEvent, Context, Div, ElementId, Entity,
    FocusHandle, Focusable, FontFeatureTag, FontFeatures, FontWeight, HitboxBehavior, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent, Pixels, Role,
    ScrollEvent, SharedString, Subscription, Task, TouchDragEvent, TouchPhase, Window, black,
    canvas, div, prelude::*, px,
};
use std::{rc::Rc, time::Duration};

const REPEAT_DELAY: Duration = Duration::from_millis(400);
const REPEAT_INTERVAL: Duration = Duration::from_millis(60);
/// Digits of equal width, so the value does not shift as it changes.
const TABULAR_FIGURES: FontFeatureTag = FontFeatureTag::expect_valid(*b"tnum");
const DISABLED_OPACITY: f32 = 0.3;
const OPEN_ANCHOR_OPACITY: f32 = 0.45;
const BORDER: f32 = 1.;
const LABEL_FONT_SIZE: f32 = 11.;
const SUFFIX_GAP: f32 = 4.;
const RANGE_GAP: f32 = 6.;
const SHADOW_OFFSET: f32 = 6.;
const SHADOW_BLUR: f32 = 18.;
const SHADOW_OPACITY: f32 = 0.45;

/// The order of the value and its buttons.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum NumberLayout {
    #[default]
    ValueIncDec,
    ValueDecInc,
    IncValueDec,
    DecValueInc,
    IncDecValue,
    DecIncValue,
    /// Stacked, with increase on top.
    VerticalIncValueDec,
    VerticalDecValueInc,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Part {
    Value,
    Step(StepDirection),
}

impl NumberLayout {
    pub const ALL: [Self; 8] = [
        Self::ValueIncDec,
        Self::ValueDecInc,
        Self::IncValueDec,
        Self::DecValueInc,
        Self::IncDecValue,
        Self::DecIncValue,
        Self::VerticalIncValueDec,
        Self::VerticalDecValueInc,
    ];

    fn parts(self) -> [Part; 3] {
        const INC: Part = Part::Step(StepDirection::Up);
        const DEC: Part = Part::Step(StepDirection::Down);
        match self {
            Self::ValueIncDec => [Part::Value, INC, DEC],
            Self::ValueDecInc => [Part::Value, DEC, INC],
            Self::IncValueDec | Self::VerticalIncValueDec => [INC, Part::Value, DEC],
            Self::DecValueInc | Self::VerticalDecValueInc => [DEC, Part::Value, INC],
            Self::IncDecValue => [INC, DEC, Part::Value],
            Self::DecIncValue => [DEC, INC, Part::Value],
        }
    }

    fn is_vertical(self) -> bool {
        matches!(self, Self::VerticalIncValueDec | Self::VerticalDecValueInc)
    }
}

/// Formats the least, greatest and current values.
type RangeFormat = Rc<dyn Fn(f64, f64, f64) -> SharedString>;
type Resolver = Rc<dyn Fn(f64, StepDirection) -> Option<f64>>;

/// Lets a custom segment act through the picker, so sessions and bounds still apply.
pub struct SegmentApi {
    /// The value when the segment was pressed, including an unpublished draft.
    pub value: f64,
    state: Entity<NumberState>,
}

impl SegmentApi {
    pub fn set_value(&self, value: f64, window: &mut Window, cx: &mut App) {
        NumberState::set(&self.state, value, window, cx);
    }

    /// Confirms an open pop-out.
    pub fn commit(&self, window: &mut Window, cx: &mut App) {
        if self.state.read(cx).is_open(cx) {
            NumberState::commit(&self.state, window, cx);
        }
    }

    /// Abandons an open pop-out.
    pub fn cancel(&self, window: &mut Window, cx: &mut App) {
        if self.state.read(cx).is_open(cx) {
            NumberState::cancel(&self.state, true, window, cx);
        }
    }
}

/// A custom button in the picker's row.
#[derive(Clone)]
pub struct NumberSegment {
    key: SharedString,
    icon: SharedString,
    label: SharedString,
    at_start: bool,
    width: Option<f32>,
    disabled: Option<Rc<dyn Fn(f64) -> bool>>,
    on_select: OnRef<SegmentApi>,
}

impl NumberSegment {
    pub fn new(
        key: impl Into<SharedString>,
        icon: impl Into<SharedString>,
        label: impl Into<SharedString>,
        on_select: impl Fn(&SegmentApi, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            key: key.into(),
            icon: icon.into(),
            label: label.into(),
            at_start: false,
            width: None,
            disabled: None,
            on_select: Rc::new(on_select),
        }
    }

    /// Places the segment before the value and buttons instead of after them.
    #[must_use]
    pub fn at_start(mut self) -> Self {
        self.at_start = true;
        self
    }

    #[must_use]
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    #[must_use]
    pub fn disabled_when(mut self, disabled: impl Fn(f64) -> bool + 'static) -> Self {
        self.disabled = Some(Rc::new(disabled));
        self
    }
}

/// How a held step button repeats.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AutoRepeat {
    pub delay: Duration,
    pub interval: Duration,
    /// Halves the interval for every 1.5 seconds held.
    pub accelerate: bool,
}

impl Default for AutoRepeat {
    fn default() -> Self {
        Self {
            delay: REPEAT_DELAY,
            interval: REPEAT_INTERVAL,
            accelerate: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WheelMode {
    Enabled {
        inverted: bool,
        /// Ignore the wheel until the picker has focus, so a page scrolls past it.
        needs_focus: bool,
    },
    Disabled,
}

/// The properties that event handlers read. They always see the latest render.
#[derive(Clone)]
struct Props {
    value: f64,
    spec: NumberSpec,
    resolver: Option<Resolver>,
    disabled: bool,
    editable: bool,
    collapsible: bool,
    controlled_open: bool,
    commit_mode: CommitMode,
    revert_on_cancel: bool,
    repeat: AutoRepeat,
    on_change: On<f64>,
    on_commit: Option<On<f64>>,
    on_cancel: Option<On<f64>>,
    on_open_change: Option<On<bool>>,
}

struct NumberState {
    props: Option<Props>,
    /// The last value sent to the owner, until the owner renders again.
    published: Option<f64>,
    session: NumberSession,
    editing: bool,
    input: Entity<TextInput>,
    popover: Entity<PopoverState>,
    /// The whole control, pop-out included.
    root_focus: FocusHandle,
    value_focus: FocusHandle,
    repeat: Option<Task<()>>,
    held: Option<StepDirection>,
    /// Whether a touch holds it. The mouse then leaves it alone, and the other way round.
    touched: bool,
    scrub: Option<ScrubState>,
    suppress_click: bool,
    taps: TapWatch,
    presence: Presence,
    /// The buttons that step down and up. Each can be out of view alone.
    step_presence: [Presence; 2],
    /// The held button already stepped, so its release is not another step.
    repeated: bool,
    _blur: Subscription,
    _lost: [Subscription; 2],
}

impl NumberState {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| TextInput::new("", cx).plain());
        let focus = input.focus_handle(cx);
        // Focus events arrive while drawing, so the change waits until that is over.
        let blur = cx.on_blur(&focus, window, |_, window, cx| {
            cx.defer_in(window, |this, window, cx| {
                // Another window taking over is not the end of the edit.
                if !this.editing || !window.is_window_active() {
                    return;
                }
                // Moving to a button in the same pop-out takes the text but keeps the editor.
                let stays = this.session.is_open() && this.root_focus.contains_focused(window, cx);
                let state = cx.entity();
                window.defer(cx, move |window, cx| {
                    Self::commit_text(&state, !stays, window, cx);
                });
            });
        });
        Self {
            props: None,
            published: None,
            session: NumberSession::default(),
            editing: false,
            popover: cx.new(|cx| PopoverState::new(window, cx)),
            input,
            root_focus: cx.focus_handle(),
            value_focus: cx.focus_handle(),
            repeat: None,
            held: None,
            touched: false,
            scrub: None,
            suppress_click: false,
            taps: TapWatch::default(),
            presence: Presence::default(),
            step_presence: Default::default(),
            repeated: false,
            _blur: blur,
            _lost: on_gesture_lost(window, cx, |state, _, cx| Self::release(state, cx)),
        }
    }

    fn props(&self) -> &Props {
        self.props.as_ref().expect("set before any handler exists")
    }

    /// The owner's value.
    fn published(&self) -> f64 {
        self.published.unwrap_or(self.props().value)
    }

    fn current(&self) -> f64 {
        self.session.current(self.published())
    }

    fn is_open(&self, cx: &App) -> bool {
        self.popover.read(cx).is_open()
    }

    fn moved(&self, direction: StepDirection, steps: u32) -> Option<f64> {
        let props = self.props();
        if props.disabled {
            return None;
        }
        let resolver = props.resolver.as_deref();
        let resolve = resolver.map(|resolve| resolve as &dyn Fn(f64, StepDirection) -> Option<f64>);
        props.spec.moved(self.current(), direction, steps, resolve)
    }

    fn publish(state: &Entity<Self>, value: f64, window: &mut Window, cx: &mut App) {
        let on_change = state.update(cx, |this, cx| {
            this.published = Some(value);
            cx.notify();
            this.props().on_change.clone()
        });
        on_change(value, window, cx);
    }

    /// Starts a session if the pop-out is open without one, as when its owner refused to close it.
    fn resume_session(state: &Entity<Self>, cx: &mut App) {
        if state.read(cx).is_open(cx) && !state.read(cx).session.is_open() {
            state.update(cx, |this, _| {
                let (value, mode) = (this.published(), this.props().commit_mode);
                this.session.begin(value, mode);
            });
        }
    }

    fn emit(state: &Entity<Self>, value: f64, window: &mut Window, cx: &mut App) {
        Self::resume_session(state, cx);
        let publish = state.update(cx, |this, cx| {
            cx.notify();
            this.session.update(value)
        });
        Self::show_text(state, value, window, cx);
        if let Some(value) = publish {
            Self::publish(state, value, window, cx);
        }
    }

    /// Shows a value in the editor, so Enter does not take older text.
    fn show_text(state: &Entity<Self>, value: f64, window: &mut Window, cx: &mut App) {
        let this = state.read(cx);
        let text = this.props().spec.format(value);
        let input = this.input.clone();
        if input.read(cx).text() != text {
            input.update(cx, |input, cx| input.set_text(text, window, cx));
        }
    }

    fn sync_text(state: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let value = state.read(cx).current();
        Self::show_text(state, value, window, cx);
    }

    fn step(
        state: &Entity<Self>,
        direction: StepDirection,
        steps: u32,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let next = state.read(cx).moved(direction, steps);
        if let Some(next) = next {
            Self::emit(state, next, window, cx);
        }
        next.is_some()
    }

    fn set(state: &Entity<Self>, value: f64, window: &mut Window, cx: &mut App) {
        let this = state.read(cx);
        let current = this.current();
        let next = this.props().spec.resolve_set(current, value);
        if next != current && !this.props().disabled {
            Self::emit(state, next, window, cx);
        }
    }

    fn start_editing(state: &Entity<Self>, window: &mut Window, cx: &mut App) {
        if !state.read(cx).props().editable || state.read(cx).props().disabled {
            return;
        }
        Self::resume_session(state, cx);
        Self::sync_text(state, window, cx);
        let input = state.update(cx, |this, cx| {
            this.editing = true;
            cx.notify();
            this.input.clone()
        });
        input.update(cx, |input, cx| input.select_all(window, cx));
        window.focus(&input.focus_handle(cx), cx);
    }

    /// Takes the typed text. Text that is not a number is dropped.
    fn commit_text(state: &Entity<Self>, finish: bool, window: &mut Window, cx: &mut App) {
        let this = state.read(cx);
        if !this.editing {
            return;
        }
        let value = this.props().spec.parse(this.input.read(cx).text());
        if finish {
            state.update(cx, |this, cx| {
                this.editing = false;
                cx.notify();
            });
        }
        if let Some(value) = value {
            Self::set(state, value, window, cx);
        }
        Self::sync_text(state, window, cx);
    }

    /// Ends typing in a picker without a pop-out and keeps the keyboard on the value.
    fn stop_editing(state: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let focus = state.update(cx, |this, cx| {
            this.editing = false;
            cx.notify();
            this.value_focus.clone()
        });
        window.focus(&focus, cx);
    }

    fn request_open(state: &Entity<Self>, open: bool, window: &mut Window, cx: &mut App) {
        let this = state.read(cx);
        if this.is_open(cx) == open || (open && this.props().disabled) {
            return;
        }
        let (controlled, listener) = (
            this.props().controlled_open,
            this.props().on_open_change.clone(),
        );
        if !controlled {
            Self::apply_open(state, open, window, cx);
        }
        if let Some(listener) = listener {
            listener(open, window, cx);
        }
    }

    /// Asks to close. The owner may refuse, so the keyboard moves off the field that is gone.
    fn request_close(state: &Entity<Self>, window: &mut Window, cx: &mut App) {
        Self::request_open(state, false, window, cx);
        let this = state.read(cx);
        if this.is_open(cx) && this.input.focus_handle(cx).is_focused(window) {
            let focus = this.value_focus.clone();
            window.focus(&focus, cx);
        }
    }

    /// Opening starts a session. Closing one that nobody ended cancels it.
    fn apply_open(state: &Entity<Self>, open: bool, window: &mut Window, cx: &mut App) {
        let popover = state.read(cx).popover.clone();
        if open {
            popover.update(cx, |popover, cx| popover.open(window, cx));
            Self::resume_session(state, cx);
            // An owner may open it out of view, where typing would go unseen.
            if state.read(cx).presence.is_shown() {
                Self::start_editing(state, window, cx);
            }
        } else {
            Self::stop_input(state, cx);
            if state.read(cx).session.is_open() {
                Self::end_canceled(state, window, cx);
            }
            popover.update(cx, |popover, cx| popover.close(window, cx));
        }
    }

    /// Ends typing and any held button.
    fn stop_input(state: &Entity<Self>, cx: &mut App) {
        state.update(cx, |this, _| this.editing = false);
        Self::release(state, cx);
    }

    /// Takes the typed text, ends the session and asks to close.
    fn commit(state: &Entity<Self>, window: &mut Window, cx: &mut App) {
        if state.read(cx).props().disabled {
            return;
        }
        Self::commit_text(state, true, window, cx);
        Self::stop_input(state, cx);
        let (end, listener) = state.update(cx, |this, _| {
            let value = this.published();
            (this.session.commit(value), this.props().on_commit.clone())
        });
        Self::finish(state, end, listener, window, cx);
    }

    fn cancel(state: &Entity<Self>, close: bool, window: &mut Window, cx: &mut App) {
        Self::stop_input(state, cx);
        // An owner that kept the pop-out open hears about each dismissal.
        Self::resume_session(state, cx);
        if state.read(cx).session.is_open() {
            Self::end_canceled(state, window, cx);
        }
        if close {
            Self::request_close(state, window, cx);
        }
    }

    fn end_canceled(state: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let (end, listener) = state.update(cx, |this, _| {
            let (value, revert) = (this.published(), this.props().revert_on_cancel);
            (
                this.session.cancel(value, revert),
                this.props().on_cancel.clone(),
            )
        });
        Self::report(state, end, listener, window, cx);
    }

    fn report(
        state: &Entity<Self>,
        end: SessionEnd,
        listener: Option<On<f64>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(value) = end.change {
            Self::publish(state, value, window, cx);
        }
        if let Some(listener) = listener {
            listener(end.settled, window, cx);
        }
    }

    fn finish(
        state: &Entity<Self>,
        end: SessionEnd,
        listener: Option<On<f64>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(value) = end.change {
            Self::publish(state, value, window, cx);
        }
        Self::request_close(state, window, cx);
        if let Some(listener) = listener {
            listener(end.settled, window, cx);
        }
    }

    fn presence_of(&self, direction: StepDirection) -> &Presence {
        match direction {
            StepDirection::Down => &self.step_presence[0],
            StepDirection::Up => &self.step_presence[1],
        }
    }

    fn is_held(&self, direction: StepDirection, touched: bool) -> bool {
        self.held == Some(direction) && self.touched == touched
    }

    fn hold(
        state: &Entity<Self>,
        direction: StepDirection,
        touched: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let this = state.read(cx);
        let shown = this.presence_of(direction).is_shown();
        if !shown || (this.held.is_some() && this.touched != touched) {
            return;
        }
        let started_at = cx.background_executor().now();
        let repeat = state.read(cx).props().repeat;
        state.update(cx, |this, cx| {
            this.repeated = false;
            (this.held, this.touched) = (Some(direction), touched);
            this.repeat = Some(cx.spawn_in(window, async move |this, cx| {
                let mut wait = repeat.delay;
                loop {
                    cx.background_executor().timer(wait).await;
                    let next = cx.update(|window, cx| {
                        let state = this.upgrade()?;
                        if state.read(cx).held != Some(direction) {
                            return None;
                        }
                        let repeated =
                            state.update(cx, |this, _| std::mem::replace(&mut this.repeated, true));
                        if !repeated {
                            // A touch does not take focus from the field, so its text counts here.
                            Self::commit_text(&state, false, window, cx);
                        }
                        Self::step(&state, direction, 1, window, cx).then(|| {
                            let held = cx.background_executor().now() - started_at;
                            repeat_interval(repeat.interval, held, repeat.accelerate)
                        })
                    });
                    let Ok(Some(next)) = next else { return };
                    wait = next;
                }
            }));
        });
    }

    fn release(state: &Entity<Self>, cx: &mut App) {
        state.update(cx, |this, _| {
            this.repeat = None;
            (this.held, this.touched) = (None, false);
            this.scrub = None;
        });
    }

    /// Ends a touch on a step button. A short one is a step.
    fn end_touch(
        state: &Entity<Self>,
        direction: StepDirection,
        window: &mut Window,
        cx: &mut App,
    ) {
        let this = state.read(cx);
        let tapped = this.held == Some(direction) && !this.repeated;
        Self::release(state, cx);
        if tapped {
            Self::press_step(state, direction, window, cx);
        }
    }

    /// Steps from the typed text, if there is any. A quick press arrives before the field reports
    /// that it lost focus.
    fn press_step(
        state: &Entity<Self>,
        direction: StepDirection,
        window: &mut Window,
        cx: &mut App,
    ) {
        Self::commit_text(state, false, window, cx);
        Self::step(state, direction, 1, window, cx);
    }

    fn click_step(
        state: &Entity<Self>,
        direction: StepDirection,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut App,
    ) {
        let keyboard = matches!(event, ClickEvent::Keyboard(_));
        if !keyboard && state.read(cx).held.is_some() {
            // A touch holds a button, and its own end decides what counts.
            return;
        }
        let repeated = state.update(cx, |this, _| std::mem::take(&mut this.repeated));
        if !repeated || keyboard {
            Self::press_step(state, direction, window, cx);
        }
    }

    fn to_bound(
        state: &Entity<Self>,
        bound: StepDirection,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let this = state.read(cx);
        // A custom ladder need not contain its bounds.
        if this.props().resolver.is_some() || this.props().disabled {
            return false;
        }
        if let Some(next) = this.props().spec.at_bound(this.current(), bound) {
            Self::emit(state, next, window, cx);
        }
        true
    }

    /// Handles the keys that change the value. Returns whether the key was one of them.
    fn step_key(
        state: &Entity<Self>,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        use StepDirection::{Down, Up};
        if state.read(cx).props().disabled || event.keystroke.modifiers.modified() {
            return false;
        }
        let (direction, steps) = match event.keystroke.key.as_str() {
            "up" => (Up, 1),
            "down" => (Down, 1),
            "pageup" => (Up, PAGE_STEPS),
            "pagedown" => (Down, PAGE_STEPS),
            "home" => return Self::to_bound(state, Down, window, cx),
            "end" => return Self::to_bound(state, Up, window, cx),
            _ => return false,
        };
        Self::step(state, direction, steps, window, cx);
        true
    }
}

#[derive(IntoElement)]
pub struct NumberPicker {
    id: ElementId,
    label: SharedString,
    props: Props,
    open: Option<bool>,
    layout: NumberLayout,
    size: PickerSize,
    width: Option<f32>,
    height: Option<f32>,
    button_width: Option<f32>,
    font_size: Option<f32>,
    suffix: Option<SharedString>,
    zero_label: Option<SharedString>,
    popout_gap: Pixels,
    display_value: Option<Rc<dyn Fn(f64) -> SharedString>>,
    show_range: Option<RangeFormat>,
    icons: [SharedString; 2],
    step_labels: [SharedString; 2],
    segments: Vec<NumberSegment>,
    reset: Option<(f64, SharedString, SharedString)>,
    wheel: WheelMode,
    touch_scrub: bool,
    scrub_step_px: f32,
}

pub fn number_picker(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: f64,
    spec: NumberSpec,
    on_change: impl Fn(f64, &mut Window, &mut App) + 'static,
) -> NumberPicker {
    NumberPicker {
        id: id.into(),
        label: label.into(),
        props: Props {
            value,
            spec,
            resolver: None,
            disabled: false,
            editable: true,
            collapsible: false,
            controlled_open: false,
            commit_mode: CommitMode::default(),
            revert_on_cancel: true,
            repeat: AutoRepeat::default(),
            on_change: Rc::new(on_change),
            on_commit: None,
            on_cancel: None,
            on_open_change: None,
        },
        open: None,
        layout: NumberLayout::default(),
        size: PickerSize::default(),
        width: None,
        height: None,
        button_width: None,
        font_size: None,
        suffix: None,
        zero_label: None,
        popout_gap: POPOUT_GAP,
        display_value: None,
        show_range: None,
        icons: ["−".into(), "+".into()],
        step_labels: ["Decrease".into(), "Increase".into()],
        segments: Vec::new(),
        reset: None,
        wheel: WheelMode::Enabled {
            inverted: false,
            needs_focus: false,
        },
        touch_scrub: true,
        scrub_step_px: SCRUB_STEP_PX,
    }
}

impl NumberPicker {
    /// Replaces step arithmetic with the owner's ladder. Home and End then do nothing.
    #[must_use]
    pub fn resolve_move(
        mut self,
        resolve: impl Fn(f64, StepDirection) -> Option<f64> + 'static,
    ) -> Self {
        self.props.resolver = Some(Rc::new(resolve));
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.props.disabled = disabled;
        self
    }

    /// Whether the value can be typed. On by default.
    #[must_use]
    pub fn editable(mut self, editable: bool) -> Self {
        self.props.editable = editable;
        self
    }

    #[must_use]
    pub fn layout(mut self, layout: NumberLayout) -> Self {
        self.layout = layout;
        self
    }

    #[must_use]
    pub fn size(mut self, size: PickerSize) -> Self {
        self.size = size;
        self
    }

    /// Overrides the width of the value cell, in pixels.
    #[must_use]
    pub fn value_width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    #[must_use]
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    #[must_use]
    pub fn button_width(mut self, width: f32) -> Self {
        self.button_width = Some(width);
        self
    }

    #[must_use]
    pub fn font_size(mut self, size: f32) -> Self {
        self.font_size = Some(size);
        self
    }

    /// Rests as the value alone and shows the buttons in a pop-out on demand.
    #[must_use]
    pub fn collapsible(mut self) -> Self {
        self.props.collapsible = true;
        self
    }

    /// Lets the owner decide when the pop-out is open.
    #[must_use]
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    #[must_use]
    pub fn on_open_change(
        mut self,
        listener: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.props.on_open_change = Some(Rc::new(listener));
        self
    }

    /// When the pop-out publishes its value.
    #[must_use]
    pub fn commit_mode(mut self, mode: CommitMode) -> Self {
        self.props.commit_mode = mode;
        self
    }

    /// Called when the user confirms the pop-out.
    #[must_use]
    pub fn on_commit(mut self, listener: impl Fn(f64, &mut Window, &mut App) + 'static) -> Self {
        self.props.on_commit = Some(Rc::new(listener));
        self
    }

    /// Called when the user abandons the pop-out, with the value that remains.
    #[must_use]
    pub fn on_cancel(mut self, listener: impl Fn(f64, &mut Window, &mut App) + 'static) -> Self {
        self.props.on_cancel = Some(Rc::new(listener));
        self
    }

    /// Whether canceling restores the value from before. On by default.
    #[must_use]
    pub fn revert_on_cancel(mut self, revert: bool) -> Self {
        self.props.revert_on_cancel = revert;
        self
    }

    #[must_use]
    pub fn auto_repeat(mut self, repeat: AutoRepeat) -> Self {
        self.props.repeat = repeat;
        self
    }

    #[must_use]
    pub fn wheel(mut self, wheel: WheelMode) -> Self {
        self.wheel = wheel;
        self
    }

    /// Enables or disables vertical touch-drag scrubbing on the value cell. Enabled by default.
    #[must_use]
    pub fn touch_scrub(mut self, enabled: bool) -> Self {
        self.touch_scrub = enabled;
        self
    }

    /// Vertical touch drag distance in pixels per step while scrubbing.
    #[must_use]
    pub fn scrub_step_px(mut self, step_px: f32) -> Self {
        self.scrub_step_px = step_px;
        self
    }

    /// The space between the value and the pop-out.
    #[must_use]
    pub fn popout_gap(mut self, gap: Pixels) -> Self {
        self.popout_gap = gap;
        self
    }

    /// Text after the control, such as a unit.
    #[must_use]
    pub fn suffix(mut self, suffix: impl Into<SharedString>) -> Self {
        self.suffix = Some(suffix.into());
        self
    }

    /// Replaces a zero, and hides the suffix with it.
    #[must_use]
    pub fn zero_label(mut self, label: impl Into<SharedString>) -> Self {
        self.zero_label = Some(label.into());
        self
    }

    #[must_use]
    pub fn display_value(mut self, format: impl Fn(f64) -> SharedString + 'static) -> Self {
        self.display_value = Some(Rc::new(format));
        self
    }

    /// Shows the value out of its maximum.
    #[must_use]
    pub fn show_range(self) -> Self {
        self.range_format(|value, _, max| format!("{value} / {max}").into())
    }

    /// Shows custom text made from the value, minimum and maximum.
    #[must_use]
    pub fn range_format(
        mut self,
        format: impl Fn(f64, f64, f64) -> SharedString + 'static,
    ) -> Self {
        self.show_range = Some(Rc::new(format));
        self
    }

    /// The symbols on the step buttons.
    #[must_use]
    pub fn icons(
        mut self,
        decrease: impl Into<SharedString>,
        increase: impl Into<SharedString>,
    ) -> Self {
        self.icons = [decrease.into(), increase.into()];
        self
    }

    /// The spoken names of the step buttons.
    #[must_use]
    pub fn step_labels(
        mut self,
        decrease: impl Into<SharedString>,
        increase: impl Into<SharedString>,
    ) -> Self {
        self.step_labels = [decrease.into(), increase.into()];
        self
    }

    #[must_use]
    pub fn segments(mut self, segments: impl IntoIterator<Item = NumberSegment>) -> Self {
        self.segments.extend(segments);
        self
    }

    /// Adds a last button that restores `value`.
    #[must_use]
    pub fn reset_to(self, value: f64) -> Self {
        self.reset_with(value, "↺", "Reset")
    }

    #[must_use]
    pub fn reset_with(
        mut self,
        value: f64,
        icon: impl Into<SharedString>,
        label: impl Into<SharedString>,
    ) -> Self {
        self.reset = Some((value, icon.into(), label.into()));
        self
    }
}

/// Where a cell sits in its row or column.
#[derive(Clone, Copy)]
struct Seat {
    first: bool,
    last: bool,
    vertical: bool,
    rtl: bool,
}

impl Seat {
    const ALONE: Self = Self {
        first: true,
        last: true,
        vertical: false,
        rtl: false,
    };

    /// Rounds the outer corners and shares the border with the cell before.
    fn shape(self, cell: Div) -> Div {
        let radius = |outer: bool| px(if outer { f32::MAX } else { 0. });
        let (first, last) = (radius(self.first), radius(self.last));
        let overlap = px(if self.first { 0. } else { -BORDER });
        if self.vertical {
            return cell
                .rounded_tl(first)
                .rounded_tr(first)
                .rounded_bl(last)
                .rounded_br(last)
                .mt(overlap);
        }
        let (left, right) = if self.rtl {
            (last, first)
        } else {
            (first, last)
        };
        cell.rounded_tl(left)
            .rounded_bl(left)
            .rounded_tr(right)
            .rounded_br(right)
            .map(|cell| {
                if self.rtl {
                    cell.mr(overlap)
                } else {
                    cell.ml(overlap)
                }
            })
    }
}

impl NumberPicker {
    fn text(&self, value: f64) -> SharedString {
        if let Some(label) = self.zero_label.as_ref().filter(|_| value == 0.) {
            return label.clone();
        }
        match &self.display_value {
            Some(format) => format(value),
            None => self.props.spec.format(value).into(),
        }
    }

    fn cell_height(&self) -> Pixels {
        px(self.height.unwrap_or(self.size.metrics().height))
    }

    fn cell(&self, seat: Seat, window: &Window, cx: &App) -> Div {
        let palette = theme(window, cx);
        let font_size = self.font_size.unwrap_or(self.size.metrics().font_size);
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(self.cell_height())
            .border_1()
            .border_color(palette.border)
            .bg(palette.surface_2)
            .text_color(palette.text)
            .text_size(px(font_size))
            .font_weight(FontWeight::BOLD)
            .font_features(FontFeatures::new([(TABULAR_FIGURES, 1)]))
            .whitespace_nowrap()
            .map(|cell| seat.shape(cell))
    }

    fn min_value_width(&self) -> Pixels {
        px(self.width.unwrap_or_else(|| self.props.spec.value_width()))
    }

    fn value_cell(
        &self,
        state: &Entity<NumberState>,
        seat: Seat,
        collapsed: bool,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let this = state.read(cx);
        let (value, spec) = (this.current(), self.props.spec);
        let (disabled, editable) = (self.props.disabled, self.props.editable);
        let palette = theme(window, cx);
        let cell = self
            .cell(seat, window, cx)
            .map(|cell| {
                // A collapsed value hugs its digits, so it is never cut off.
                if collapsed {
                    cell.min_w(self.min_value_width())
                        .px(px(self.size.metrics().padding_x))
                } else {
                    cell.w(self.min_value_width())
                }
            })
            .id("value")
            .role(Role::SpinButton)
            .aria_label(self.label.clone())
            .aria_numeric_value(value)
            .aria_min_numeric_value(spec.min)
            .aria_max_numeric_value(spec.max)
            .aria_value(self.text(value))
            .report_disabled(disabled);
        if this.editing && editable && !disabled && !collapsed {
            let (keys, home, end) = (state.clone(), state.clone(), state.clone());
            let focus = this.input.focus_handle(cx);
            return cell
                .text_center()
                .shadow(focus_ring(palette.border))
                .child(this.input.clone())
                // GPUI keeps focus when the press lands on something that cannot take it.
                .on_mouse_down_out(move |_, window, cx| {
                    if focus.is_focused(window) {
                        window.blur(cx);
                    }
                })
                // The input would move its caret. In a number they go to the bounds.
                .capture_action(move |_: &Home, window, cx| {
                    if NumberState::to_bound(&home, StepDirection::Down, window, cx) {
                        cx.stop_propagation();
                    }
                })
                .capture_action(move |_: &End, window, cx| {
                    if NumberState::to_bound(&end, StepDirection::Up, window, cx) {
                        cx.stop_propagation();
                    }
                })
                .on_key_down(move |event, window, cx| {
                    let this = keys.read(cx);
                    if this.input.read(cx).is_composing() {
                        return;
                    }
                    let in_popover = this.is_open(cx);
                    match event.keystroke.key.as_str() {
                        "enter" => {
                            if in_popover {
                                NumberState::commit(&keys, window, cx);
                            } else {
                                NumberState::commit_text(&keys, true, window, cx);
                                NumberState::stop_editing(&keys, window, cx);
                            }
                        }
                        // The pop-out handles its own Escape.
                        "escape" if !in_popover => {
                            NumberState::stop_editing(&keys, window, cx);
                        }
                        _ => {
                            if !NumberState::step_key(&keys, event, window, cx) {
                                return;
                            }
                        }
                    }
                    cx.stop_propagation();
                })
                .into_any_element();
        }
        let cell = cell
            .debug_selector(|| "number-value".into())
            .when(collapsed, |cell| cell.aria_expanded(false))
            .child(self.text(value));
        if disabled {
            let faded = palette
                .surface_2
                .blend(palette.text.opacity(DISABLED_OPACITY));
            return cell
                .text_color(faded)
                .cursor_not_allowed()
                .into_any_element();
        }
        let activate = {
            let state = state.clone();
            move |window: &mut Window, cx: &mut App| {
                if collapsed {
                    NumberState::request_open(&state, true, window, cx);
                } else {
                    NumberState::start_editing(&state, window, cx);
                }
            }
        };
        let (keys, click, click_state) = (state.clone(), activate.clone(), state.clone());
        let (up, down) = (state.clone(), state.clone());
        let opens = collapsed || editable;
        let can_scrub = !collapsed && self.touch_scrub;
        let scrub_step_px = self.scrub_step_px;
        cell.relative()
            .track_focus(&this.value_focus.clone().tab_stop(true))
            .focus_visible(move |style| style.shadow(focus_ring(palette.border)))
            .when(collapsed, |cell| cell.cursor_pointer())
            .when(!collapsed && editable, |cell| cell.cursor_text())
            .when(can_scrub, |cell| {
                cell.child(scrub_listener(state.clone(), scrub_step_px))
            })
            .on_a11y_action(AccessibleAction::Increment, move |_, window, cx| {
                NumberState::step(&up, StepDirection::Up, 1, window, cx);
            })
            .on_a11y_action(AccessibleAction::Decrement, move |_, window, cx| {
                NumberState::step(&down, StepDirection::Down, 1, window, cx);
            })
            .on_click(move |_, window, cx| {
                let suppressed = click_state.update(cx, |this, _| {
                    std::mem::take(&mut this.suppress_click)
                });
                if !suppressed {
                    click(window, cx);
                }
            })
            .capture_key_down(move |event, window, cx| {
                let key = event.keystroke.key.as_str();
                let enters = matches!(key, "enter" | "space") || (key == "f2" && !collapsed);
                if enters && opens && !event.keystroke.modifiers.modified() {
                    if !event.is_held {
                        activate(window, cx);
                    }
                    cx.stop_propagation();
                } else if NumberState::step_key(&keys, event, window, cx) {
                    cx.stop_propagation();
                }
            })
            .reveal_on_focus()
            .into_any_element()
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one shape for every button in the row"
    )]
    fn button(
        &self,
        key: SharedString,
        icon: SharedString,
        label: SharedString,
        width: Option<f32>,
        disabled: bool,
        seat: Seat,
        hold: Option<(Entity<NumberState>, StepDirection)>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let palette = theme(window, cx);
        let width = width
            .or(self.button_width)
            .unwrap_or(self.size.metrics().button_width);
        let shade = |opacity| palette.surface_2.blend(palette.text.opacity(opacity));
        let button = self
            .cell(seat, window, cx)
            .relative()
            .map(|button| {
                if seat.vertical {
                    button.min_w_full()
                } else {
                    button.w(px(width))
                }
            })
            .id(key.clone())
            .debug_selector(move || format!("number-{key}"))
            .role(Role::Button)
            .aria_label(label)
            .report_disabled(disabled)
            .child(icon);
        if disabled {
            // Only the symbol fades. A fading background would show what is behind a pop-out.
            let faded = palette
                .surface_2
                .blend(palette.muted.opacity(DISABLED_OPACITY));
            return button
                .text_color(faded)
                .cursor_not_allowed()
                .into_any_element();
        }
        button
            .focusable()
            .tab_stop(true)
            .cursor_pointer()
            .text_color(palette.muted)
            .hover(move |style| style.bg(shade(HOVER_OPACITY)).text_color(palette.text))
            .active(move |style| style.bg(shade(PRESSED_OPACITY)))
            .focus_visible(move |style| style.shadow(focus_ring(palette.border)))
            .when_some(hold, |button, (state, direction)| {
                button.child(HoldSensor { state, direction })
            })
            .on_click(on_click)
            .reveal_on_focus()
            .into_any_element()
    }

    fn items(&self, state: &Entity<NumberState>, rtl: bool, window: &Window, cx: &App) -> Div {
        let value = state.read(cx).current();
        let disabled = self.props.disabled;
        let vertical = self.layout.is_vertical();
        let reset = self.reset.clone().map(|(target, icon, label)| {
            let target = self.props.spec.clamp(target);
            NumberSegment::new("reset", icon, label, move |api, window, cx| {
                api.set_value(target, window, cx);
            })
            .disabled_when(move |value| value == target)
        });
        enum Item {
            Part(Part),
            Segment(NumberSegment),
        }
        let segments = |at_start| {
            let chosen = self
                .segments
                .iter()
                .filter(move |segment| segment.at_start == at_start);
            chosen.cloned().map(Item::Segment)
        };
        let items: Vec<Item> = segments(true)
            .chain(self.layout.parts().map(Item::Part))
            .chain(segments(false))
            .chain(reset.map(Item::Segment))
            .collect();
        let len = items.len();
        let cells = items.into_iter().enumerate().map(|(index, item)| {
            let seat = Seat {
                first: index == 0,
                last: index + 1 == len,
                vertical,
                rtl,
            };
            let state = state.clone();
            match item {
                Item::Part(Part::Value) => self.value_cell(&state, seat, false, window, cx),
                Item::Part(Part::Step(direction)) => {
                    let (index, key) = match direction {
                        StepDirection::Down => (0, "dec"),
                        StepDirection::Up => (1, "inc"),
                    };
                    let stuck = state.read(cx).moved(direction, 1).is_none();
                    self.button(
                        key.into(),
                        self.icons[index].clone(),
                        self.step_labels[index].clone(),
                        None,
                        disabled || stuck,
                        seat,
                        Some((state.clone(), direction)),
                        move |event, window, cx| {
                            NumberState::click_step(&state, direction, event, window, cx);
                        },
                        window,
                        cx,
                    )
                }
                Item::Segment(segment) => {
                    let off = segment.disabled.is_some_and(|disabled| disabled(value));
                    let on_select = segment.on_select;
                    self.button(
                        format!("segment-{}", segment.key).into(),
                        segment.icon,
                        segment.label,
                        segment.width,
                        disabled || off,
                        seat,
                        None,
                        move |_, window, cx| {
                            NumberState::commit_text(&state, false, window, cx);
                            let value = state.read(cx).current();
                            let state = state.clone();
                            on_select(&SegmentApi { value, state }, window, cx);
                        },
                        window,
                        cx,
                    )
                }
            }
        });
        div()
            .flex()
            .flex_none()
            .map(|row| match (vertical, rtl) {
                (true, _) => row.flex_col().items_stretch(),
                (false, true) => row.flex_row_reverse(),
                (false, false) => row,
            })
            .children(cells)
    }
}

/// Repeats while the button is held. Leaving or releasing it stops, and so does going out of view.
#[derive(IntoElement)]
struct HoldSensor {
    state: Entity<NumberState>,
    direction: StepDirection,
}

impl RenderOnce for HoldSensor {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { state, direction } = self;
        let presence = state.read(cx).presence_of(direction).clone();
        let hidden = state.clone();
        let presence = presence.track(window, cx, move |_, cx| {
            if hidden.read(cx).held == Some(direction) {
                NumberState::release(&hidden, cx);
            }
        });
        div()
            .absolute()
            .inset_0()
            .child(presence)
            .child(hold_listener(state, direction))
    }
}

fn scrub_listener(state: Entity<NumberState>, step_px: f32) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            let scrub = state.clone();
            window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                if !phase.bubble() {
                    return;
                }
                let y = f32::from(event.position.y);
                match event.phase {
                    TouchPhase::Started if hitbox.is_hovered(window) => {
                        scrub.update(cx, |this, _| {
                            this.scrub = Some(ScrubState::start(y, step_px));
                            this.suppress_click = false;
                        });
                        // Claiming the touch keeps it from becoming a scroll or a click.
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                    TouchPhase::Moved if scrub.read(cx).scrub.is_some() => {
                        let step = scrub.update(cx, |this, _| {
                            let state = this.scrub.as_mut()?;
                            let step = state.update(y);
                            if state.is_active() {
                                this.suppress_click = true;
                            }
                            step
                        });
                        if let Some((direction, steps)) = step {
                            NumberState::step(&scrub, direction, steps, window, cx);
                        }
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                    TouchPhase::Ended if scrub.read(cx).scrub.is_some() => {
                        let was_active = scrub.update(cx, |this, _| {
                            this.scrub.take().is_some_and(|s| s.is_active())
                        });
                        if !was_active {
                            NumberState::start_editing(&scrub, window, cx);
                        }
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                    TouchPhase::Cancelled if scrub.read(cx).scrub.is_some() => {
                        scrub.update(cx, |this, _| {
                            this.scrub = None;
                        });
                    }
                    _ => {}
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

fn hold_listener(state: Entity<NumberState>, direction: StepDirection) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, cx| {
            let taps = state.read(cx).taps.clone();
            taps.watch(window);
            let pressed = taps.clone();
            let (press, leave, exit) = (state.clone(), state.clone(), state.clone());
            let (release, touch) = (state.clone(), state);
            let (over, touched) = (hitbox.clone(), hitbox.clone());
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase.bubble()
                    && event.button == MouseButton::Left
                    && !pressed.is_tap()
                    && over.is_hovered(window)
                {
                    NumberState::hold(&press, direction, false, window, cx);
                }
            });
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                // The release can happen where this window does not see it.
                let lost = event.pressed_button != Some(MouseButton::Left);
                // Both buttons watch the pointer, so only the one that lost it may stop.
                if phase.capture()
                    && (lost || !hitbox.is_hovered(window))
                    && leave.read(cx).is_held(direction, false)
                {
                    NumberState::release(&leave, cx);
                }
            });
            window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                if phase.capture() && exit.read(cx).is_held(direction, false) {
                    NumberState::release(&exit, cx);
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if phase.capture()
                    && event.button == MouseButton::Left
                    && !taps.is_tap()
                    && !release.read(cx).touched
                {
                    NumberState::release(&release, cx);
                }
            });
            // Claiming the touch keeps it from becoming a scroll or a click.
            window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                if !phase.bubble() {
                    return;
                }
                let held = touch.read(cx).is_held(direction, true);
                match event.phase {
                    TouchPhase::Started if touched.is_hovered(window) => {
                        NumberState::hold(&touch, direction, true, window, cx);
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                    TouchPhase::Moved if held && !touched.bounds.contains(&event.position) => {
                        NumberState::release(&touch, cx);
                    }
                    TouchPhase::Ended if held => {
                        NumberState::end_touch(&touch, direction, window, cx);
                    }
                    TouchPhase::Cancelled if held => NumberState::release(&touch, cx),
                    _ => {}
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

impl RenderOnce for NumberPicker {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = theme(window, cx);
        let rtl = TextDirection::is_rtl(cx);
        self.props.controlled_open = self.open.is_some();
        let key = ElementId::from((self.id.clone(), "number"));
        let state = window.use_keyed_state(key, cx, NumberState::new);
        state.update(cx, |this, cx| {
            let label = self.label.clone();
            (this.input).update(cx, |input, cx| input.set_aria_label(label, cx));
            this.props = Some(self.props.clone());
            this.published = None;
        });
        let collapsible = self.props.collapsible;
        let (popover, root_focus) = {
            let this = state.read(cx);
            (this.popover.clone(), this.root_focus.clone())
        };
        let open = popover.read(cx).is_open();
        if self.props.disabled || (collapsible && !open) {
            NumberState::release(&state, cx);
        }
        let held = state.read(cx).held;
        if held.is_some_and(|direction| state.read(cx).moved(direction, 1).is_none()) {
            // At the bound the button is disabled and no longer hears the release.
            NumberState::release(&state, cx);
        }
        let wanted = if collapsible { self.open } else { Some(false) };
        if let Some(wanted) = wanted.filter(|wanted| *wanted != open) {
            let state = state.clone();
            window.defer(cx, move |window, cx| {
                if state.read(cx).is_open(cx) != wanted {
                    NumberState::apply_open(&state, wanted, window, cx);
                }
            });
        }

        let place = state.read(cx).presence.clone();
        let hidden = state.clone();
        let presence = place.track_anchor(window, cx, move |window, cx| {
            if hidden.read(cx).is_open(cx) {
                NumberState::cancel(&hidden, true, window, cx);
            }
        });

        let value = state.read(cx).current();
        let wheel = (!self.props.disabled)
            .then_some(self.wheel)
            .and_then(|wheel| match wheel {
                WheelMode::Enabled {
                    inverted,
                    needs_focus,
                } => Some((inverted, needs_focus)),
                WheelMode::Disabled => None,
            });
        let on_wheel = {
            let (state, focus) = (state.clone(), root_focus.clone());
            move |event: &ScrollEvent, window: &mut Window, cx: &mut App| {
                let Some((inverted, needs_focus)) = wheel else {
                    return;
                };
                let delta = event
                    .delta
                    .pixel_delta(window.line_height(), window.viewport_size())
                    .y;
                if delta == px(0.) || (needs_focus && !focus.contains_focused(window, cx)) {
                    return;
                }
                let direction = if (delta > px(0.)) == inverted {
                    StepDirection::Down
                } else {
                    StepDirection::Up
                };
                // At a bound the page scrolls instead.
                if NumberState::step(&state, direction, 1, window, cx) {
                    cx.stop_propagation();
                }
            }
        };

        let row = if !collapsible {
            self.items(&state, rtl, window, cx).into_any_element()
        } else if open {
            // This keeps the row's layout. The live control is in the pop-out, so it has no role.
            let commit = state.clone();
            let placeholder = self
                .cell(Seat::ALONE, window, cx)
                .min_w(self.min_value_width())
                .px(px(self.size.metrics().padding_x))
                .opacity(OPEN_ANCHOR_OPACITY)
                .id("anchor")
                .debug_selector(|| "number-anchor".into())
                .when(!self.props.disabled, |anchor| {
                    // The anchor cannot use the keyboard, so it does not take focus.
                    anchor
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                        .tooltip(hint("Confirm".into()))
                        .on_click(move |_, window, cx| NumberState::commit(&commit, window, cx))
                })
                .child(self.text(value));
            popover_anchor(&popover, placeholder).into_any_element()
        } else {
            let cell = self.value_cell(&state, Seat::ALONE, true, window, cx);
            popover_anchor(&popover, cell).into_any_element()
        };
        let panel = (collapsible && open).then(|| {
            let shadow = BoxShadow::new(px(0.), px(SHADOW_OFFSET), black().opacity(SHADOW_OPACITY))
                .blur_radius(px(SHADOW_BLUR));
            let surface = self
                .items(&state, rtl, window, cx)
                .rounded_full()
                .bg(palette.surface_2)
                .shadow(vec![shadow])
                .on_scroll(on_wheel.clone());
            // The popover keeps this listener and the state keeps the popover.
            let dismiss = state.downgrade();
            pop_out(
                anchored_popover(&popover, place.around(surface)),
                self.popout_gap,
            )
            .placement(Placement::AboveStart)
            .role(Role::Group)
            .aria_label(self.label.clone())
            .veto_dismiss(move |_, window, cx| {
                if let Some(state) = dismiss.upgrade() {
                    NumberState::cancel(&state, true, window, cx);
                }
                true
            })
        });
        let panel = panel.unwrap_or_else(|| anchored_popover(&popover, gpui::Empty));
        let suffix = self
            .suffix
            .clone()
            .filter(|_| value != 0. || self.zero_label.is_none())
            .map(|suffix| (suffix, SUFFIX_GAP));
        let spec = self.props.spec;
        let range = self
            .show_range
            .as_ref()
            .map(|format| (format(value, spec.min, spec.max), RANGE_GAP));
        let labels = suffix.into_iter().chain(range).map(|(text, gap)| {
            div()
                .text_size(px(LABEL_FONT_SIZE))
                .text_color(palette.muted)
                .map(|label| {
                    if rtl {
                        label.mr(px(gap))
                    } else {
                        label.ml(px(gap))
                    }
                })
                .child(text)
        });
        div()
            .id(self.id.clone())
            .role(Role::Group)
            .aria_label(self.label.clone())
            .track_focus(&root_focus)
            .flex()
            .flex_none()
            .items_center()
            .when(rtl, |root| root.flex_row_reverse())
            .on_scroll(on_wheel)
            // The labels can be in view without the value that the pop-out belongs to.
            .child(div().flex_none().child(row).child(presence))
            .children(labels)
            .child(panel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_layout_has_one_value_and_both_steps() {
        for layout in NumberLayout::ALL {
            let parts = layout.parts();
            for part in [
                Part::Value,
                Part::Step(StepDirection::Up),
                Part::Step(StepDirection::Down),
            ] {
                assert!(parts.contains(&part), "{layout:?}");
            }
        }
    }
}
