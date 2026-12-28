//! Key and value tooltips.

use crate::HostStyle;
use crate::{
    hooks::{FocusScrollExt, floating_bounds},
    layer::{
        Layer, LayerKind, Overlay, any_surface_open, extent, floating, hint_order, modal_above,
        overlay_probe, position, rect, watch_escape,
    },
    popover::visible_part,
};
pub use cujuju_core::overlay::TooltipPlacement;
use cujuju_core::overlay::{CursorPlacement, HoverIntent, HoverRules, place_beside_anchor};
use gpui::{
    AnyElement, AnyView, App, Bounds, Context, DispatchPhase, ElementId, Entity, FocusHandle,
    Global, Hitbox, HitboxBehavior, MouseDownEvent, MouseExitEvent, MouseMoveEvent, Pixels, Point,
    Render, Role, ScrollEvent, SharedString, Subscription, Task, WeakEntity, Window, WindowId,
    canvas, div, prelude::*, px, relative, rgb,
};
use std::{
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

const BACKGROUND: u32 = 0x0f172a;
const BORDER: u32 = 0x334155;
const KEY: u32 = 0x64748b;
const VALUE: u32 = 0xe2e8f0;
const RADIUS: f32 = 5.;
const PADDING_X: f32 = 9.;
const PADDING_Y: f32 = 6.;
const KEY_SIZE: f32 = 10.;
const VALUE_SIZE: f32 = 11.;
const KEY_MIN_WIDTH: f32 = 32.;
const COLUMN_GAP: f32 = 8.;
const LINE_HEIGHT: f32 = 1.6;
const MIN_WIDTH: f32 = 120.;
const MAX_WIDTH: f32 = 300.;
const ANCHOR_GAP: f32 = 4.;

pub type Entries = Vec<(SharedString, SharedString)>;
type Extra = Rc<dyn Fn(&mut Window, &mut App) -> Option<AnyElement>>;

/// Wraps the builder given to GPUI's `.tooltip(..)` so that a dialog opening later covers it.
/// GPUI paints tooltips above everything and leaves them there until the pointer moves.
///
/// ```ignore
/// row.tooltip(native_tooltip(move |_, cx| cx.new(|_| Hint(text.clone())).into()))
/// ```
pub fn native_tooltip(
    build: impl Fn(&mut Window, &mut App) -> AnyView + 'static,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |window, cx| {
        let content = build(window, cx);
        let order = hint_order(window, cx);
        cx.new(|_| NativeTooltip { content, order }).into()
    }
}

const HINT_RADIUS: f32 = 4.;
pub(crate) struct TextHint(SharedString, Rc<gpui::StyleRefinement>);
impl TextHint {
    pub(crate) fn new(text: SharedString, style: Rc<gpui::StyleRefinement>) -> Self {
        Self(text, style)
    }
}

/// A themed plain-text hint for GPUI's `tooltip` builder, hidden beneath modals.
pub fn text_tooltip(
    text: impl Into<SharedString>,
    style: gpui::StyleRefinement,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    let style = Rc::new(style);
    native_tooltip(move |_, cx| {
        cx.new(|_| TextHint::new(text.clone(), style.clone()))
            .into()
    })
}

impl Render for TextHint {
    fn render(&mut self, window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let palette = crate::theme::theme(window, cx);
        div()
            .max_w(px(MAX_WIDTH))
            .px_2()
            .py_1()
            .rounded(px(HINT_RADIUS))
            .border_1()
            .border_color(palette.border)
            .bg(palette.surface_2)
            .text_color(palette.text)
            .text_xs()
            .host_style(Some(&self.1))
            .debug_selector(|| "hint".into())
            .child(
                div()
                    .debug_selector(|| format!("hint-{}", self.0))
                    .child(self.0.clone()),
            )
    }
}

struct NativeTooltip {
    content: AnyView,
    order: usize,
}

impl Render for NativeTooltip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let covered = modal_above(self.order, window, cx);
        div().when(!covered, |tooltip| tooltip.child(self.content.clone()))
    }
}

/// Reads the rows as text, for example "Bid: 101.2. Ask: 101.4".
pub fn describe_entries(entries: &[(SharedString, SharedString)]) -> SharedString {
    entries
        .iter()
        .map(|(key, value)| format!("{key}: {value}"))
        .collect::<Vec<_>>()
        .join(". ")
        .into()
}

fn visible_entries(entries: Entries, show_empty: bool) -> Entries {
    entries
        .into_iter()
        .filter(|(_, value)| show_empty || !value.is_empty())
        .collect()
}

/// The visible tooltip in each window. Showing one hides the last.
#[derive(Default)]
struct Current(HashMap<WindowId, WeakEntity<TooltipState>>);
impl Global for Current {}

#[derive(Clone)]
struct Config {
    rules: HoverRules,
    freeze: bool,
    hide_on_scroll: bool,
    defer_to_surfaces: bool,
    describe: bool,
}

/// What stays fixed while a tooltip is visible.
#[derive(Clone)]
struct Frozen {
    entries: Entries,
    cursor: Point<Pixels>,
    anchor: Option<Bounds<Pixels>>,
}

/// Trigger position when the panel appeared, to notice content scrolling under it.
#[derive(Clone, Copy, Default)]
enum ShownOrigin {
    #[default]
    Hidden,
    /// Latches after the opening frame's layout, so a focus scroll does not count as scrolling away.
    Pending,
    At(Point<Pixels>),
}

struct TooltipState {
    layer: Layer,
    intent: HoverIntent,
    config: Config,
    placement: CursorPlacement,
    trigger_focus: FocusHandle,
    panel_focus: FocusHandle,
    cursor: Point<Pixels>,
    trigger: Bounds<Pixels>,
    /// False while the trigger is scrolled out of view.
    trigger_visible: bool,
    shown_at: ShownOrigin,
    panel: Option<Hitbox>,
    over_trigger: bool,
    over_panel: bool,
    from_focus: bool,
    frozen: Option<Frozen>,
    timer: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl TooltipState {
    fn new(config: Config, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let trigger_focus = cx.focus_handle();
        let mut subscriptions = Vec::from(watch_escape(cx));
        subscriptions.push(cx.on_focus_in(&trigger_focus, window, |_, window, cx| {
            // Focus events fire during drawing, when GPUI ignores requests to redraw.
            cx.defer_in(window, |this, window, cx| {
                if this.config.describe && this.trigger_focus.contains_focused(window, cx) {
                    this.from_focus = !this.over_trigger;
                    this.change(window, cx, |intent, _, rules| intent.show_now(rules));
                }
            });
        }));
        subscriptions.push(cx.on_focus_out(&trigger_focus, window, |_, _, window, cx| {
            cx.defer_in(window, |this, window, cx| {
                // Focus may move into the panel, for example to a Copy button.
                let inside = [&this.trigger_focus, &this.panel_focus]
                    .into_iter()
                    .any(|focus| focus.contains_focused(window, cx));
                if this.config.describe && !inside {
                    this.change(window, cx, |intent, _, _| intent.hide());
                }
            });
        }));
        // The tooltip may be removed while a control in its panel has focus.
        subscriptions.push(cx.on_release(|this, cx| {
            let layer = this.layer.clone();
            layer.update_window(cx, |window, cx| {
                if layer.is_open() {
                    layer.close(window, cx);
                    layer.leave_scope(window, cx);
                }
            });
        }));
        let panel_focus = cx.focus_handle();
        Self {
            layer: Layer::new(LayerKind::Hint, window, cx).with_scopes(&[&panel_focus]),
            intent: HoverIntent::default(),
            config,
            placement: CursorPlacement::default(),
            trigger_focus,
            panel_focus,
            cursor: Point::default(),
            trigger: Bounds::default(),
            trigger_visible: true,
            shown_at: ShownOrigin::Hidden,
            panel: None,
            over_trigger: false,
            over_panel: false,
            from_focus: false,
            frozen: None,
            timer: None,
            _subscriptions: subscriptions,
        }
    }

    /// Keeps the layer in step with the panel, so Escape is taken only while one is on screen.
    fn sync_panel(&mut self, on_screen: bool, window: &mut Window, cx: &mut Context<Self>) {
        if on_screen && !self.layer.is_open() {
            self.appear(window, cx);
        } else if !on_screen && self.layer.is_open() {
            self.disappear(window, cx);
        }
    }

    fn rules(&self, window: &Window, cx: &App) -> HoverRules {
        let blocked = self.layer.is_covered(window, cx)
            || self.config.defer_to_surfaces && any_surface_open(window, cx);
        HoverRules {
            can_show: self.config.rules.can_show && !blocked,
            ..self.config.rules
        }
    }

    /// Applies one input to the hover model, then syncs the layer and timer with it.
    fn change(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        input: impl FnOnce(&mut HoverIntent, Instant, HoverRules),
    ) {
        let now = cx.background_executor().now();
        let was_visible = self.intent.visible();
        let rules = self.rules(window, cx);
        input(&mut self.intent, now, rules);
        self.settle(was_visible, now, window, cx);
    }

    fn settle(
        &mut self,
        was_visible: bool,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The next render opens the layer, once it knows whether there is anything to show.
        if !self.intent.visible() {
            self.frozen = None;
            self.sync_panel(false, window, cx);
        }
        if self.intent.visible() != was_visible {
            cx.notify();
        }
        self.timer = self.intent.deadline().map(|deadline| {
            let wait = deadline.saturating_duration_since(now);
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(wait).await;
                this.update_in(cx, |this, window, cx| {
                    // The next move over the trigger then counts as arriving there.
                    this.over_trigger &= !this.layer.is_covered(window, cx);
                    this.change(window, cx, |intent, now, rules| intent.tick(now, rules));
                })
                .ok();
            })
        });
    }

    fn appear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.layer.open(window, cx);
        self.placement.reset();
        self.shown_at = ShownOrigin::Pending;
        let this = cx.weak_entity();
        let current = &mut cx.default_global::<Current>().0;
        current.retain(|_, tooltip| tooltip.upgrade().is_some());
        let window_id = window.window_handle().window_id();
        let previous = current.insert(window_id, this.clone());
        if let Some(previous) = previous.filter(|previous| *previous != this) {
            window.defer(cx, move |window, cx| {
                previous
                    .update(cx, |previous, cx| {
                        previous.change(window, cx, |intent, _, _| intent.hide());
                    })
                    .ok();
            });
        }
    }

    fn disappear(&mut self, window: &mut Window, cx: &mut App) {
        self.layer.close(window, cx);
        self.layer.leave_scope(window, cx);
        self.panel = None;
        self.over_panel = false;
        self.shown_at = ShownOrigin::Hidden;
    }

    fn pointer_moved(
        &mut self,
        position: Point<Pixels>,
        over_trigger: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let over_panel = self
            .panel
            .as_ref()
            .is_some_and(|panel| panel.is_hovered(window));
        if over_trigger && !over_panel && self.cursor != position {
            self.cursor = position;
            if self.intent.visible() {
                cx.notify();
            }
        }
        let was_over = (self.over_trigger, self.over_panel);
        self.over_trigger = over_trigger;
        self.over_panel = over_panel;
        if over_trigger && !was_over.0 {
            self.from_focus = false;
        }
        if was_over == (over_trigger, over_panel) {
            return;
        }
        self.change(window, cx, |intent, now, rules| {
            if was_over.0 && !over_trigger {
                intent.trigger_leave(now, rules);
            }
            if was_over.1 && !over_panel {
                intent.panel_leave(now, rules);
            }
            if over_trigger && !was_over.0 {
                intent.trigger_enter(now, rules);
            }
            if over_panel && !was_over.1 {
                intent.panel_enter(rules);
            }
        });
    }

    fn hide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change(window, cx, |intent, _, _| intent.hide());
    }
}

impl Overlay for TooltipState {
    fn layer(&self) -> &Layer {
        &self.layer
    }

    fn focus_scopes(&self) -> Vec<FocusHandle> {
        vec![self.trigger_focus.clone(), self.panel_focus.clone()]
    }

    fn escape(this: &Entity<Self>, window: &mut Window, cx: &mut App) {
        this.update(cx, |this, cx| this.hide(window, cx));
    }

    fn close_surface(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hide(window, cx);
    }
}

#[derive(Clone, Default)]
pub struct TooltipStyle {
    pub panel: gpui::StyleRefinement,
    pub row: gpui::StyleRefinement,
    pub key: gpui::StyleRefinement,
    pub value: gpui::StyleRefinement,
}

#[derive(IntoElement)]
pub struct KvTooltip {
    style: Option<Rc<TooltipStyle>>,
    id: ElementId,
    entries: Entries,
    trigger: AnyElement,
    placement: TooltipPlacement,
    anchor: Option<Bounds<Pixels>>,
    extra: Option<Extra>,
    label: Option<SharedString>,
    description: Option<SharedString>,
    show_empty: bool,
    focusable: bool,
    config: Config,
}

/// Shows `entries` while the pointer or keyboard focus is on `trigger`.
pub fn kv_tooltip<K: Into<SharedString>, V: Into<SharedString>>(
    id: impl Into<ElementId>,
    entries: impl IntoIterator<Item = (K, V)>,
    trigger: impl IntoElement,
) -> KvTooltip {
    KvTooltip {
        id: id.into(),
        entries: entries
            .into_iter()
            .map(|(key, value)| (key.into(), value.into()))
            .collect(),
        trigger: trigger.into_any_element(),
        style: None,
        placement: TooltipPlacement::default(),
        anchor: None,
        extra: None,
        label: None,
        description: None,
        show_empty: false,
        focusable: false,
        config: Config {
            rules: HoverRules::default(),
            freeze: false,
            hide_on_scroll: false,
            defer_to_surfaces: false,
            describe: true,
        },
    }
}

impl KvTooltip {
    #[must_use]
    pub fn with_style(mut self, style: TooltipStyle) -> Self {
        self.style = Some(Rc::new(style));
        self
    }

    /// Placements other than `Cursor` sit beside the trigger, or beside `anchor` when set.
    pub fn placement(mut self, placement: TooltipPlacement) -> Self {
        self.placement = placement;
        self
    }

    pub fn anchor(mut self, anchor: Bounds<Pixels>) -> Self {
        self.anchor = Some(anchor);
        self
    }

    /// Waits before showing, so a pointer crossing dense rows shows nothing.
    pub fn show_delay(mut self, delay: Duration) -> Self {
        self.config.rules.show_delay = delay;
        self
    }

    /// Time an interactive panel waits for the pointer to reach it.
    pub fn hide_delay(mut self, delay: Duration) -> Self {
        self.config.rules.hide_delay = delay;
        self
    }

    /// Lets the pointer enter the panel. It then stays where it first appeared.
    pub fn interactive(mut self) -> Self {
        self.config.rules.interactive = true;
        self
    }

    /// Adds content below the rows. Without rows, `None` keeps the panel closed.
    pub fn extra<E: Into<Option<AnyElement>>>(
        mut self,
        extra: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.extra = Some(Rc::new(move |window, cx| extra(window, cx).into()));
        self
    }

    /// Accessible name for the trigger group. Use this for plain triggers whose text GPUI
    /// does not expose on its own; omit it around a control that already names itself.
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Screen reader text. The default reads the rows. Set it when all content is `extra`.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn show_empty(mut self) -> Self {
        self.show_empty = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.config.rules.can_show = !disabled;
        self
    }

    /// Makes the wrapper a tab stop. Use this for plain text, but not around a control that
    /// already takes focus.
    pub fn focusable(mut self) -> Self {
        self.focusable = true;
        self
    }

    /// Turns off keyboard display and the accessible description.
    pub fn pointer_only(mut self) -> Self {
        self.config.describe = false;
        self
    }

    /// Keeps the rows and position from the moment the panel appears.
    pub fn freeze_on_show(mut self) -> Self {
        self.config.freeze = true;
        self
    }

    /// Hides on press and stays hidden until the pointer leaves and returns.
    pub fn hide_on_pointer_down(mut self) -> Self {
        self.config.rules.hide_on_press = true;
        self
    }

    pub fn hide_on_scroll(mut self) -> Self {
        self.config.hide_on_scroll = true;
        self
    }

    pub fn suppress_while_overlay_open(mut self) -> Self {
        self.config.defer_to_surfaces = true;
        self
    }
}

fn row(key: SharedString, value: SharedString, style: Option<&TooltipStyle>) -> impl IntoElement {
    div()
        .flex()
        .gap(px(COLUMN_GAP))
        .host_style(style.as_ref().map(|s| &s.row))
        .child(
            div()
                .flex_none()
                .min_w(px(KEY_MIN_WIDTH))
                .text_size(px(KEY_SIZE))
                .text_color(rgb(KEY))
                .host_style(style.as_ref().map(|s| &s.key))
                .child(format!("{key}:")),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(VALUE_SIZE))
                .text_color(rgb(VALUE))
                .host_style(style.as_ref().map(|s| &s.value))
                .child(value),
        )
}

fn panel(entries: &Entries, extra: Option<AnyElement>, style: Option<&TooltipStyle>) -> gpui::Div {
    div()
        .debug_selector(|| "kv-tooltip-panel".into())
        .flex()
        .flex_col()
        .min_w(px(MIN_WIDTH))
        .max_w(px(MAX_WIDTH))
        .px(px(PADDING_X))
        .py(px(PADDING_Y))
        .rounded(px(RADIUS))
        .border_1()
        .border_color(rgb(BORDER))
        .bg(rgb(BACKGROUND))
        .text_color(rgb(VALUE))
        .text_size(px(VALUE_SIZE))
        .line_height(relative(LINE_HEIGHT))
        .shadow(vec![
            gpui::BoxShadow::new(px(0.), px(4.), gpui::black().opacity(0.5)).blur_radius(px(16.)),
        ])
        .host_style(style.as_ref().map(|s| &s.panel))
        .children(
            entries
                .iter()
                .map(|(key, value)| row(key.clone(), value.clone(), style)),
        )
        .children(extra.map(|extra| {
            div()
                .when(!entries.is_empty(), |extra| {
                    extra
                        .debug_selector(|| "kv-tooltip-separator".into())
                        .mt_1()
                        .pt_1()
                        .border_t_1()
                        .border_color(rgb(BORDER))
                })
                .child(extra)
        }))
}

impl RenderOnce for KvTooltip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let config = self.config.clone();
        let state = window.use_keyed_state(self.id.clone(), cx, |window, cx| {
            TooltipState::new(config, window, cx)
        });
        let entries = visible_entries(self.entries, self.show_empty);
        let label = self.label.filter(|text| !text.trim().is_empty());
        let description = self
            .description
            .filter(|text| !text.trim().is_empty())
            .unwrap_or_else(|| describe_entries(&entries));
        let describe = self.config.describe && !description.is_empty();
        let visible = state.read(cx).intent.visible();
        let extra = self.extra.filter(|_| visible);
        let extra = extra.and_then(|extra| extra(window, cx));
        let has_extra = extra.is_some();
        let requested = match (self.anchor, self.placement) {
            (Some(anchor), _) => Some(Some(anchor)),
            (None, TooltipPlacement::Cursor) => None,
            (None, _) => Some(None),
        };

        let config = self.config;
        let shown = state.update(cx, |state, cx| {
            state.config = config;
            if state.layer.is_superseded(window, cx) {
                state.hide(window, cx);
            }
            if state.intent.visible() && state.frozen.is_none() {
                let interactive = state.config.rules.interactive;
                if state.config.freeze || interactive {
                    state.frozen = Some(Frozen {
                        entries: entries.clone(),
                        cursor: state.cursor,
                        // Trigger-relative anchors latch after layout so focus scrolls settle first.
                        anchor: requested.flatten(),
                    });
                }
            }
            // A frozen panel stays while the rows it holds exist, whatever happens to new ones.
            let has_rows = match &state.frozen {
                Some(frozen) if state.config.freeze => !frozen.entries.is_empty(),
                _ => !entries.is_empty(),
            };
            // A panel that comes back would otherwise open above a dialog.
            let may_show = state.layer.is_open() || !state.layer.is_covered(window, cx);
            let on_screen = state.intent.visible()
                && state.config.rules.can_show
                && (has_rows || has_extra)
                && may_show;
            state.sync_panel(on_screen, window, cx);
            state.layer.place_in_tree(None, window, cx);
            on_screen.then(|| {
                (
                    state.layer.clone(),
                    state.frozen.clone(),
                    state.config.clone(),
                )
            })
        });
        let trigger_focus = state.read(cx).trigger_focus.clone();

        let floating = shown.map(|(layer, frozen, config)| {
            let rows = match &frozen {
                Some(frozen) if config.freeze => &frozen.entries,
                _ => &entries,
            };
            let interactive = config.rules.interactive;
            // Trigger already exposes `description`; omitting Tooltip role/label avoids duplicate
            // a11y descriptions while keeping interactive `extra` descendants accessible.
            let content = panel(rows, extra, self.style.as_deref())
                .id("panel")
                .relative()
                .when(interactive, |panel| {
                    panel.track_focus(&state.read(cx).panel_focus)
                })
                .when(interactive, |panel| {
                    let state = state.clone();
                    panel
                        .occlude()
                        .child(overlay_probe(move |bounds, window, cx| {
                            let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
                            state.update(cx, |state, _| state.panel = Some(hitbox));
                        }))
                });
            let (state, placement) = (state.clone(), self.placement);
            floating(&layer, content, move |measured, window, cx| {
                let bounds = rect(floating_bounds(window, cx));
                state.update(cx, |state, _| {
                    let computed = anchor_for(requested, state);
                    let anchor = if let Some(frozen) = &mut state.frozen {
                        if frozen.anchor.is_none() {
                            frozen.anchor = computed;
                        }
                        frozen.anchor
                    } else {
                        computed
                    };
                    // Beside a trigger, as opposed to the pointer or a place the host chose.
                    let beside_trigger = anchor.is_some() && requested.flatten().is_none();
                    if beside_trigger && !state.trigger_visible {
                        return None;
                    }
                    let size = extent(measured);
                    let origin = match anchor {
                        Some(anchor) => {
                            let edge = state.placement.edge;
                            place_beside_anchor(
                                placement,
                                rect(anchor),
                                size,
                                bounds,
                                ANCHOR_GAP,
                                edge,
                            )
                        }
                        None => {
                            let cursor = state
                                .frozen
                                .as_ref()
                                .map_or(state.cursor, |frozen| frozen.cursor);
                            let cursor = (cursor.x.into(), cursor.y.into());
                            state.placement.place(cursor, size, bounds)
                        }
                    };
                    Some(position(origin))
                })
            })
            .takes_presses(interactive)
        });

        div()
            .id(self.id)
            .relative()
            .track_focus(&trigger_focus.tab_stop(self.focusable))
            .when(describe || label.is_some(), |trigger| {
                // `Role::Section` maps to AXGroup/UIA Group/AT-SPI Section; `Role::Group` maps to
                // AT-SPI Panel, whose Orca 48.1 generator speaks `aria_description` twice.
                trigger
                    .role(Role::Section)
                    .when_some(label, |trigger, label| trigger.aria_label(label))
                    .when(describe, |trigger| trigger.aria_description(description))
            })
            .child(self.trigger)
            .child(watch_pointer(state))
            .children(floating)
            .reveal_on_focus()
    }
}

/// `requested` is `None` for a tooltip that follows the pointer.
fn anchor_for(
    requested: Option<Option<Bounds<Pixels>>>,
    state: &TooltipState,
) -> Option<Bounds<Pixels>> {
    match requested {
        Some(anchor) => Some(anchor.unwrap_or(state.trigger)),
        // The last pointer position means nothing to a keyboard user.
        None => state.from_focus.then_some(state.trigger),
    }
}

fn watch_pointer(state: Entity<TooltipState>) -> impl IntoElement {
    let measured = state.clone();
    canvas(
        move |bounds, window, cx| {
            measured.update(cx, |state, cx| {
                state.trigger = bounds;
                state.trigger_visible = visible_part(bounds, window).is_some();
                match state.shown_at {
                    ShownOrigin::Pending => state.shown_at = ShownOrigin::At(bounds.origin),
                    ShownOrigin::At(shown)
                        if shown != bounds.origin && state.config.hide_on_scroll =>
                    {
                        state.shown_at = ShownOrigin::Hidden;
                        let state = cx.weak_entity();
                        window.defer(cx, move |window, cx| {
                            state.update(cx, |state, cx| state.hide(window, cx)).ok();
                        });
                    }
                    _ => {}
                }
            });
            window.insert_hitbox(bounds, HitboxBehavior::Normal)
        },
        move |_, hitbox, window, _| {
            window.on_mouse_event({
                let (state, hitbox) = (state.clone(), hitbox.clone());
                move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        let over = hitbox.is_hovered(window);
                        state.update(cx, |state, cx| {
                            state.pointer_moved(event.position, over, window, cx);
                        });
                    }
                }
            });
            window.on_mouse_event({
                let state = state.clone();
                move |event: &MouseExitEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        state.update(cx, |state, cx| {
                            state.pointer_moved(event.position, false, window, cx);
                        });
                    }
                }
            });
            window.on_mouse_event({
                let state = state.clone();
                move |_: &MouseDownEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && hitbox.is_hovered(window) {
                        state.update(cx, |state, cx| {
                            state.change(window, cx, |intent, _, rules| intent.press(rules));
                        });
                    }
                }
            });
            window.on_mouse_event(move |_: &ScrollEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    state.update(cx, |state, cx| {
                        if state.config.hide_on_scroll && state.intent.visible() {
                            state.hide(window, cx);
                        }
                    });
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

struct PanelState {
    layer: Layer,
    placement: CursorPlacement,
}

/// A tooltip panel whose owner controls when and where it appears.
#[derive(IntoElement)]
pub struct KvTooltipPanel {
    style: Option<Rc<TooltipStyle>>,
    id: ElementId,
    entries: Entries,
    cursor: Point<Pixels>,
    anchor: Option<Bounds<Pixels>>,
    placement: TooltipPlacement,
    show_empty: bool,
}

/// Render this only while it should be visible, for example over a hovered chart bar. Its host
/// also decides whether Escape hides it.
pub fn kv_tooltip_panel<K: Into<SharedString>, V: Into<SharedString>>(
    id: impl Into<ElementId>,
    entries: impl IntoIterator<Item = (K, V)>,
    position: Point<Pixels>,
) -> KvTooltipPanel {
    KvTooltipPanel {
        id: id.into(),
        entries: entries
            .into_iter()
            .map(|(key, value)| (key.into(), value.into()))
            .collect(),
        cursor: position,
        style: None,
        anchor: None,
        placement: TooltipPlacement::default(),
        show_empty: false,
    }
}

impl KvTooltipPanel {
    #[must_use]
    pub fn with_style(mut self, style: TooltipStyle) -> Self {
        self.style = Some(Rc::new(style));
        self
    }

    pub fn anchor(mut self, anchor: Bounds<Pixels>) -> Self {
        self.anchor = Some(anchor);
        self
    }

    pub fn placement(mut self, placement: TooltipPlacement) -> Self {
        self.placement = placement;
        self
    }

    pub fn show_empty(mut self) -> Self {
        self.show_empty = true;
        self
    }
}

impl RenderOnce for KvTooltipPanel {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let entries = visible_entries(self.entries, self.show_empty);
        if entries.is_empty() {
            return div().absolute().into_any_element();
        }
        let state = window.use_keyed_state(self.id.clone(), cx, |window, cx| PanelState {
            layer: Layer::label(window, cx),
            placement: CursorPlacement::default(),
        });
        let layer = state.read(cx).layer.clone();
        layer.place_in_tree(None, window, cx);
        if !layer.is_open() && layer.is_covered(window, cx) {
            return div().absolute().into_any_element();
        }
        layer.open(window, cx);
        let content = panel(&entries, None, self.style.as_deref())
            .id(self.id)
            .role(Role::Tooltip)
            .aria_label(describe_entries(&entries));
        let (anchor, placement, cursor) = (self.anchor, self.placement, self.cursor);
        floating(&layer, content, move |measured, window, cx| {
            let bounds = rect(floating_bounds(window, cx));
            let size = extent(measured);
            state.update(cx, |state, _| {
                let origin = match anchor {
                    Some(anchor) => {
                        let edge = state.placement.edge;
                        place_beside_anchor(placement, rect(anchor), size, bounds, ANCHOR_GAP, edge)
                    }
                    None => {
                        let cursor = (cursor.x.into(), cursor.y.into());
                        state.placement.place(cursor, size, bounds)
                    }
                };
                Some(position(origin))
            })
        })
        .into_any_element()
    }
}
