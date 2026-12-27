//! Unpinned panels that float over the dock, opened by hover or on purpose.
use super::metrics::{
    COLUMN_WIDTH, FLYOUT_FALLBACK_HEIGHT_FRACTION, FLYOUT_MAX_WIDTH_FRACTION, RADIUS, Surfaces,
};
use super::parts::{Bar, bar_group, reading_pad};
use super::view::{Dock, Spot};
use crate::controls::{TextDirection, row};
use crate::hooks::{EscapeOwner, OutsideEvent, escape_pressed};
use crate::layer::inside;
use crate::theme::theme;
use crate::tiling::length;
use cujuju_workspace::dock::{FlyoutWidth, HoverTimer, OpenCause, Orientation, RailSide};
use gpui::{
    Anchor, AnyElement, App, AvailableSpace, Bounds, Context, Div, Entity, FocusHandle, Point,
    Role, SharedString, Stateful, Subscription, Window, anchored, canvas, deferred, div,
    prelude::*,
};

/// Below menus, which use 100.
const FLYOUT_PRIORITY: usize = 50;

pub(super) struct Flyout {
    focus: FocusHandle,
    escape: EscapeOwner,
    _subscriptions: [Subscription; 3],
}

impl Dock {
    /// Gives each floating panel its focus and Escape handling, and drops those that closed.
    pub(super) fn sync_flyouts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<String> = self
            .state
            .flyouts()
            .into_iter()
            .map(str::to_owned)
            .collect();
        self.flyouts.retain(|id, _| ids.contains(id));
        for id in ids {
            if self.flyouts.contains_key(&id) {
                continue;
            }
            let flyout = self.new_flyout(&id, window, cx);
            self.flyouts.insert(id, flyout);
        }
    }

    fn new_flyout(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> Flyout {
        let focus = cx.focus_handle();
        let escape = EscapeOwner::new(window, cx);
        escape.open(None, false);
        let activator = self.activator(id, cx);
        let leaving = |handle: &FocusHandle, window: &mut Window, cx: &mut Context<Self>| {
            let id = id.to_owned();
            cx.on_focus_out(handle, window, move |this, _, window, cx| {
                this.focus_left(&id, window, cx);
            })
        };
        let left = [leaving(&focus, window, cx), leaving(&activator, window, cx)];
        let (this, target) = (cx.weak_entity(), id.to_owned());
        let owner = window.window_handle().window_id();
        // Reaches a flyout opened by hover, which has no focus inside it.
        let outside = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key != "escape" || window.window_handle().window_id() != owner {
                return;
            }
            let Ok(Some(escape)) = this.read_with(cx, |this, cx| {
                let flyout = this.flyouts.get(&target)?;
                // Focused content hears Escape first and may keep it.
                (!flyout.focus.contains_focused(window, cx)).then(|| flyout.escape.clone())
            }) else {
                return;
            };
            escape.dismiss(window, cx, |window, cx| {
                this.update(cx, |this, cx| this.dismiss(&target, window, cx))
                    .ok();
            });
        });
        let [surface, anchor] = left;
        Flyout {
            focus,
            escape,
            _subscriptions: [surface, anchor, outside],
        }
    }

    /// The Escape owner of an open flyout. This crate's popovers and tooltips inside it find it
    /// themselves. Other surfaces open with it as their parent, so that a press in them does not
    /// dismiss the panel.
    pub fn flyout_escape(&self, id: &str) -> Option<&EscapeOwner> {
        self.flyouts.get(id).map(|flyout| &flyout.escape)
    }

    /// Moves focus into a panel that was just opened on purpose.
    pub(super) fn focus_flyout(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_flyouts(window, cx);
        if let Some(flyout) = self.flyouts.get(id) {
            window.focus(&flyout.focus, cx);
        }
    }

    fn focus_left(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        // Another window, or a menu this dock opened, is not leaving the panel.
        if !window.is_window_active() || self.menu.is_some() || !self.state.is_flyout(id) {
            return;
        }
        let Some(focused) = window.focused(cx) else {
            return;
        };
        let inside = self.flyouts.get(id).is_some_and(|flyout| {
            flyout.focus == focused || flyout.focus.contains_focused(window, cx)
        });
        if !inside && self.activators.get(id) != Some(&focused) {
            self.close_flyout(id, cx);
        }
    }

    fn close_flyout(&mut self, id: &str, cx: &mut Context<Self>) {
        self.edit(|state| state.set_open(id, false), cx);
        self.flyouts.remove(id);
    }

    /// Closes a floating panel. Focus inside it returns to its activator.
    pub(super) fn dismiss(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let inside = self
            .flyouts
            .get(id)
            .is_some_and(|flyout| flyout.focus.contains_focused(window, cx));
        self.close_flyout(id, cx);
        if inside {
            self.focus_activator(id, window, cx);
        }
    }

    fn wait(&self, timer: HoverTimer, window: &Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(timer.delay).await;
            this.update_in(cx, |this, window, cx| {
                let closing = this.auto_hide.fire(&timer, &mut this.state);
                this.report(cx);
                if let Some(id) = closing {
                    this.dismiss(&id, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Lets a hover over an activator open its panel after a pause.
    pub(super) fn hovering(
        &self,
        element: Stateful<Div>,
        id: &str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let options = &self.state.options;
        if !options.auto_hide || !options.hover_to_open {
            return element;
        }
        let id = id.to_owned();
        // By default a key press ends a hover, with the pointer still here.
        let element =
            element.hover_listener_mode(gpui::HoverListenerMode::InputModalityIndependent);
        element.on_hover(cx.listener(move |this, hovered: &bool, window, cx| {
            let busy = this.gesture_running() || this.menu.is_some();
            let timer = if *hovered {
                this.auto_hide.activator_entered(&id, busy, &this.state)
            } else {
                this.auto_hide.activator_left(&id)
            };
            if let Some(timer) = timer {
                this.wait(timer, window, cx);
            }
        }))
    }

    /// Floating panels, placed once the dock's own layout is known.
    pub(super) fn flyout_layer(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let dock = cx.entity();
        let ids = self.state.flyouts();
        ids.into_iter()
            .map(|id| {
                let (dock, id) = (dock.clone(), id.to_owned());
                let layer = canvas(
                    move |_, window, cx| {
                        let mut surface = place(&dock, &id, window, cx)?;
                        let escape = dock.read(cx).flyout_escape(&id)?.clone();
                        let space = window.viewport_size().map(AvailableSpace::Definite);
                        inside(&escape, window, cx, |window, cx| {
                            surface.prepaint_as_root(Point::default(), space, window, cx);
                        });
                        Some(surface)
                    },
                    |_, surface, window, cx| {
                        if let Some(mut surface) = surface {
                            surface.paint(window, cx);
                        }
                    },
                );
                deferred(layer.absolute().size_0())
                    .with_priority(FLYOUT_PRIORITY)
                    .into_any_element()
            })
            .collect()
    }

    fn flyout_surface(
        &mut self,
        id: &str,
        anchor: Bounds<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (theme, metrics) = (theme(window, cx), self.metrics());
        let flyout = self.flyouts.get(id)?;
        let (focus, escape) = (flyout.focus.clone(), flyout.escape.clone());
        let dock = self
            .spot(&Spot::Dock)
            .filter(|dock| dock.size.height > gpui::px(0.));
        let viewport = window.viewport_size();
        let max_height = dock.map_or(viewport.height * FLYOUT_FALLBACK_HEIGHT_FRACTION, |dock| {
            dock.size.height
        });
        let selector = format!("flyout-{id}");
        let bar = row(TextDirection::is_rtl(cx));
        let bar = reading_pad(bar, metrics.header_pad, metrics.small_gap, cx)
            .group(bar_group(id))
            .flex_none()
            .items_center()
            .h(metrics.header)
            .gap(metrics.gap)
            .bg(Surfaces::of(theme).open)
            .border_b_1()
            .border_color(theme.border)
            .children(self.heading(id, window, cx))
            .child(self.tail(id, Bar::Flyout, window, cx));
        let (left, committed, escaped) = (id.to_owned(), id.to_owned(), id.to_owned());
        let owner = escape.clone();
        let bounds_of = escape.clone();
        let (this, keyed) = (cx.weak_entity(), cx.weak_entity());
        let pressed = id.to_owned();
        Some(
            div()
                .id(SharedString::from(selector.clone()))
                .debug_selector(move || selector)
                .role(Role::Dialog)
                .aria_label(self.title(id))
                .track_focus(&focus)
                .occlude()
                .relative()
                .flex()
                .flex_col()
                .map(|surface| match self.state.flyout_width(id) {
                    FlyoutWidth::Column(width) => surface.w(width.map_or(COLUMN_WIDTH, length)),
                    FlyoutWidth::ContentAtLeastDock => surface
                        .min_w(dock.map_or(COLUMN_WIDTH, |dock| dock.size.width))
                        .max_w(viewport.width * FLYOUT_MAX_WIDTH_FRACTION),
                })
                .max_h(max_height)
                .overflow_hidden()
                .rounded(RADIUS)
                .border_1()
                .border_color(theme.border)
                .bg(theme.surface)
                .text_color(theme.text)
                .shadow_lg()
                .hover_listener_mode(gpui::HoverListenerMode::InputModalityIndependent)
                .on_hover(cx.listener(move |this, hovered: &bool, window, cx| {
                    if *hovered {
                        this.auto_hide.surface_entered(&left);
                    } else if let Some(timer) = this.auto_hide.surface_left(&left) {
                        this.wait(timer, window, cx);
                    }
                }))
                // The bar's own controls stop their press, so pinning or closing does not commit.
                .on_any_mouse_down(cx.listener(move |this, _, _, _| {
                    this.auto_hide.commit(&committed);
                }))
                .on_key_down(move |event, window, cx| {
                    if escape_pressed(event, window) {
                        owner.dismiss(window, cx, |window, cx| {
                            keyed
                                .update(cx, |this, cx| this.dismiss(&escaped, window, cx))
                                .ok();
                        });
                    }
                })
                .child(bar)
                .child(self.content(id, window, cx))
                .child(crate::hooks::measure(move |measured, _, _| {
                    bounds_of.set_bounds(vec![measured.bounds, anchor]);
                }))
                .child(escape.outside(
                    |_| false,
                    move |event, window, cx| {
                        if matches!(event, OutsideEvent::Press(_)) {
                            this.update(cx, |this, cx| {
                                // A press in this dock's menu belongs to the menu.
                                if this.menu.is_none() {
                                    this.dismiss(&pressed, window, cx);
                                }
                            })
                            .ok();
                        }
                    },
                ))
                .into_any_element(),
        )
    }

    /// Whether `id` floats because the pointer passed over it.
    pub fn opened_by_hover(&self, id: &str) -> bool {
        self.state.is_flyout(id) && self.auto_hide.cause(id) == OpenCause::Hover
    }
}

fn place(dock: &Entity<Dock>, id: &str, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    dock.update(cx, |this, cx| {
        let anchor = this.spot(&this.anchor_spot(id))?;
        let options = &this.state.options;
        let (position, corner) = match (options.orientation, options.rail_side) {
            (Orientation::Vertical, _) => (anchor.bottom_left(), Anchor::TopLeft),
            (Orientation::Horizontal, RailSide::Left) => (anchor.top_right(), Anchor::TopLeft),
            (Orientation::Horizontal, RailSide::Right) => (anchor.origin, Anchor::TopRight),
        };
        let surface = this.flyout_surface(id, anchor, window, cx)?;
        let floating = anchored()
            .position(position)
            .anchor(corner)
            .snap_to_window();
        Some(div().child(floating.child(surface)).into_any_element())
    })
}
