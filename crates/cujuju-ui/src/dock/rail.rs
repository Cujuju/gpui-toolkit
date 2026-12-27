//! The strip of buttons that opens columns.
use super::activator::Click;
use super::label::{Glyph, glyph, vertical_label};
use super::metrics::{COLUMN_MIN_WIDTH, FLYOUT_MARKER_DASH, RAIL_MARKER, Surfaces};
use super::parts::hint;
use super::pointer::Lane;
use super::view::{Dock, Spot};
use crate::popup_menu::{PopupItem, PopupMenu, PopupPlace};
use crate::theme::theme;
use crate::tiling::number;
use cujuju_workspace::dock::{OpenPolicy, RailOverflow, RailSide, visible_rail_count};
use gpui::{
    Anchor, AnyElement, App, AvailableSpace, Bounds, Context, CursorStyle, Edges, Entity,
    FontStyle, FontWeight, HoverListenerMode, MouseButton, Orientation, Pixels, Role, SharedString,
    Stateful, Window, canvas, div, prelude::*, px, size,
};

const MORE_GLYPH: &str = "⋯";
/// Shows that a panned rail continues past its edge.
const PAN_FADE: Pixels = px(18.);

impl Dock {
    /// Built at layout time, so the buttons that fit come from this frame's height.
    pub(super) fn rail(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let metrics = self.metrics();
        // With every panel pinned open, the rail has nothing to offer.
        let empty = self.state.options.has_rail_divider() && self.state.rail_ids().is_empty();
        if empty {
            self.overflowed.clear();
            self.drop_rail();
        }
        let theme = theme(window, cx);
        let left = self.state.options.rail_side == RailSide::Left;
        let dock = cx.entity();
        div()
            .debug_selector(|| "rail".into())
            .relative()
            .flex_none()
            .h_full()
            .overflow_hidden()
            .w(if empty { px(0.) } else { metrics.rail })
            .when(!self.cards(), |rail| {
                let rail = rail
                    .bg(Surfaces::of(theme).header)
                    .border_color(theme.border);
                match (empty, left) {
                    (true, _) => rail,
                    (false, true) => rail.border_r_1(),
                    (false, false) => rail.border_l_1(),
                }
            })
            .when(!empty, |rail| {
                rail.child(
                    canvas(
                        move |bounds, window, cx| {
                            let mut buttons = build(&dock, bounds, window, cx);
                            let space = bounds.size.map(AvailableSpace::Definite);
                            buttons.prepaint_as_root(bounds.origin, space, window, cx);
                            buttons
                        },
                        |_, mut buttons, window, cx| buttons.paint(window, cx),
                    )
                    .size_full(),
                )
                .child(self.track(Spot::Rail, cx))
            })
            .into_any_element()
    }

    fn rail_button(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        let (theme, metrics) = (theme(window, cx), self.metrics());
        let surfaces = Surfaces::of(theme);
        let (open, flyout) = (self.state.is_open(id), self.state.is_flyout(id));
        let accent = self.accent(id, window, cx);
        let look = self
            .panels
            .get(id)
            .map(|entry| entry.look.clone())
            .unwrap_or_default();
        let mut font = window.text_style().font();
        font.weight = FontWeight::SEMIBOLD;
        if flyout {
            font.style = FontStyle::Italic;
        }
        let color = if open { theme.text } else { theme.muted };
        let label = vertical_label(
            look.label_on_rail(),
            font,
            metrics.title,
            metrics.rail_label_max,
            color.into(),
            window,
            cx,
        );
        let selector = format!("activator-{id}");
        let left = self.state.options.rail_side == RailSide::Left;
        let marker = open.then(|| marker(flyout, left, accent));
        let button = div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .role(Role::Tab)
            .aria_selected(open)
            .relative()
            .flex()
            .flex_none()
            .flex_col()
            .items_center()
            .w_full()
            .gap(metrics.gap)
            .py(metrics.rail_button_pad)
            .border_1()
            .border_color(gpui::transparent_black())
            .text_color(color)
            .when(open, |button| button.bg(surfaces.open))
            .hover(move |style| style.bg(surfaces.hover))
            .when(self.state.is_pinned(id), |button| {
                button.child(glyph(Glyph::Pin, metrics.rail_pin, accent.into()))
            })
            .children(self.icon(id, window, cx))
            .child(label)
            .children(self.count(id, window, cx))
            .children(self.badge(id, window, cx))
            .children(marker)
            .child(self.track_outer(Spot::Activator(id.to_owned()), Edges::all(px(1.)), cx));
        let button = self.activate_with(button, id, Click::Toggle, Lane::Activators, window, cx);
        let button = self.hovering(button, id, cx);
        self.dimmed(self.with_menu(button, id, cx), id)
    }

    /// Stands in for the buttons that did not fit, including as the focus and flyout anchor.
    fn more_button(
        &mut self,
        hidden: &[String],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        let (theme, metrics) = (theme(window, cx), self.metrics());
        let label = SharedString::from(format!("{} more panels", hidden.len()));
        // A hidden panel that had focus keeps it here.
        let holder = self.roving.clone().filter(|id| hidden.contains(id));
        let focus = holder.unwrap_or_else(|| hidden[0].clone());
        let focus = self.activator(&focus, cx).tab_stop(false);
        div()
            .id("more-panels")
            .debug_selector(|| "more-panels".into())
            .role(Role::Button)
            .aria_label(label.clone())
            .aria_expanded(self.menu.is_some())
            // The open menu says more than the hint, which would cover it.
            .when(self.menu.is_none(), |button| button.tooltip(hint(label)))
            .track_focus(&focus)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w_full()
            .h(metrics.header)
            .border_1()
            .border_color(gpui::transparent_black())
            .text_color(theme.muted)
            .cursor_pointer()
            .hover(move |style| style.text_color(theme.text).bg(Surfaces::of(theme).hover))
            .focus_visible(move |style| style.border_color(theme.accent))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.menu_was_open = this.menu.is_some()),
            )
            .on_click(cx.listener(|this, _, window, cx| {
                // The press that closed the menu must not open it again.
                if !std::mem::take(&mut this.menu_was_open) {
                    this.open_overflow_menu(window, cx);
                }
            }))
            .on_key_down(cx.listener(|this, event, window, cx| {
                this.overflow_key(event, window, cx);
            }))
            .child(MORE_GLYPH)
            .child(self.track_outer(Spot::Overflow, Edges::all(px(1.)), cx))
    }

    fn open_overflow_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(anchor) = self.spot(&Spot::Overflow) else {
            return;
        };
        let dock = cx.weak_entity();
        let items = self.overflowed.iter().map(|id| {
            let look = self
                .panels
                .get(id)
                .map(|entry| entry.look.clone())
                .unwrap_or_default();
            let (dock, target) = (dock.clone(), id.clone());
            PopupItem {
                checked: Some(self.state.is_open(id)),
                hint: look.count.clone(),
                ..PopupItem::new(look.label_on_rail(), move |window, cx| {
                    dock.update(cx, |this, cx| this.toggle(&target, window, cx))
                        .ok();
                })
            }
        });
        let items = items.collect();
        let place = match self.state.options.rail_side {
            RailSide::Left => PopupPlace {
                position: anchor.top_right(),
                corner: Anchor::TopLeft,
            },
            RailSide::Right => PopupPlace {
                position: anchor.origin,
                corner: Anchor::TopRight,
            },
        };
        let restore = window.focused(cx);
        let menu = cx.new(|cx| PopupMenu::new("More panels", items, place, restore, window, cx));
        self.show_menu(menu, window, cx);
    }

    fn set_overflowed(&mut self, hidden: Vec<String>, window: &Window, cx: &mut Context<Self>) {
        let focused = |id: &&String| {
            let focus = self.activators.get(*id);
            focus.is_some_and(|focus| focus.is_focused(window))
        };
        if let Some(id) = hidden.iter().find(focused) {
            self.roving = Some(id.clone());
        }
        if self.overflowed != hidden {
            self.overflowed = hidden;
            // This frame chose its tab stop and flyout anchors before it knew what fits.
            let dock = cx.entity_id();
            cx.defer(move |cx| cx.notify(dock));
        }
    }
}

/// Fades the ends of a panned rail that have more buttons past them.
fn pan_fades(this: &Dock, window: &Window, cx: &App) -> Vec<gpui::Div> {
    let surface = Surfaces::of(theme(window, cx)).header;
    let (at, furthest) = (
        this.rail_scroll.offset().y,
        -this.rail_scroll.max_offset().y,
    );
    let fade = |angle: f32| {
        div()
            .absolute()
            .left_0()
            .w_full()
            .h(PAN_FADE)
            .bg(gpui::linear_gradient(
                angle,
                gpui::linear_color_stop(surface.opacity(0.), 0.),
                gpui::linear_color_stop(surface, 1.),
            ))
    };
    let above = (at < px(0.)).then(|| fade(0.).top_0());
    let below = (at > furthest).then(|| fade(180.).bottom_0());
    above.into_iter().chain(below).collect()
}

/// The accent bar on the rail's outer edge. Dashes mean the panel only floats.
fn marker(flyout: bool, left: bool, accent: gpui::Rgba) -> AnyElement {
    let bar = div()
        .absolute()
        .top_0()
        .bottom_0()
        .w(RAIL_MARKER)
        .overflow_hidden()
        .map(|bar| if left { bar.left_0() } else { bar.right_0() });
    if !flyout {
        return bar.bg(accent).into_any_element();
    }
    bar.debug_selector(|| "flyout-marker".into())
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let mut top = bounds.top();
                    while top < bounds.bottom() {
                        let height = FLYOUT_MARKER_DASH.min(bounds.bottom() - top);
                        let dash = Bounds::new(
                            gpui::point(bounds.left(), top),
                            size(bounds.size.width, height),
                        );
                        window.paint_quad(gpui::fill(dash, accent));
                        top += FLYOUT_MARKER_DASH * 2.;
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}

fn build(
    dock: &Entity<Dock>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let (label, ids, multi) = {
        let dock = dock.read(cx);
        let state = &dock.state;
        let ids: Vec<String> = state.rail_ids().into_iter().map(str::to_owned).collect();
        let open_on_rail = ids.iter().filter(|id| state.is_open(id)).count();
        let pinnable_on_rail = !state.options.has_rail_divider()
            && ids.len() > 1
            && ids
                .iter()
                .any(|id| state.is_pinned(id) || state.spec(id).is_some_and(|spec| spec.pinnable));
        let multi =
            state.options.policy == OpenPolicy::Multi || open_on_rail > 1 || pinnable_on_rail;
        (dock.look.label.clone(), ids, multi)
    };
    let strip = div()
        .id("rail-strip")
        .role(Role::TabList)
        .aria_label(label)
        .aria_orientation(Orientation::Vertical)
        .when(multi, |strip| {
            strip.a11y_synthetic_children(|builder| {
                builder.parent_node().set_multiselectable();
            })
        })
        .size_full()
        .flex()
        .flex_col();
    if dock.read(cx).state.options.rail_overflow == RailOverflow::Pan {
        return dock.update(cx, |this, cx| {
            this.set_overflowed(Vec::new(), window, cx);
            let cursor = if this.panning() {
                Some(CursorStyle::ClosedHand)
            } else {
                this.pan_armed(window, cx).then_some(CursorStyle::OpenHand)
            };
            let buttons: Vec<_> = ids
                .iter()
                .map(|id| {
                    let button = this.rail_button(id, window, cx);
                    button.when_some(cursor, |button, cursor| button.cursor(cursor))
                })
                .collect();
            let strip = strip
                .when_some(cursor, |strip, cursor| strip.cursor(cursor))
                // Holding Space is keyboard input, which would otherwise end the hover.
                .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
                .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                    this.rail_hovered = *hovered;
                    cx.notify();
                }))
                .overflow_y_scroll()
                .track_scroll(&this.rail_scroll)
                .on_mouse_down(MouseButton::Left, cx.listener(Dock::press_rail))
                .on_mouse_down(MouseButton::Middle, cx.listener(Dock::press_rail))
                .children(buttons);
            div()
                .relative()
                .size_full()
                .child(strip)
                .children(pan_fades(this, window, cx))
                .into_any_element()
        });
    }
    let space = size(
        AvailableSpace::Definite(bounds.size.width.min(COLUMN_MIN_WIDTH)),
        AvailableSpace::MinContent,
    );
    let mut extents = Vec::with_capacity(ids.len());
    for id in &ids {
        let button = dock.update(cx, |this, cx| this.rail_button(id, window, cx));
        let height = button
            .into_any_element()
            .layout_as_root(space, window, cx)
            .height;
        extents.push(number(height));
    }
    dock.update(cx, |this, cx| {
        let more = number(this.metrics().header);
        let shown = visible_rail_count(&extents, number(bounds.size.height), Some(more));
        let hidden = ids[shown..].to_vec();
        this.set_overflowed(hidden.clone(), window, cx);
        let buttons: Vec<_> = ids[..shown]
            .iter()
            .map(|id| this.rail_button(id, window, cx))
            .collect();
        strip
            .children(buttons)
            .when(!hidden.is_empty(), |strip| {
                strip.child(this.more_button(&hidden, window, cx))
            })
            .into_any_element()
    })
}
