//! What sits on top of the laid-out panels: boundaries to drag and the reorder line.
use super::pointer::Lane;
use super::view::{Dock, Spot};
use crate::theme::theme;
use crate::tiling::number;
use cujuju_workspace::dock::{
    CONTENT_SLACK_DIGITS, DEFAULT_MIN_SIZE_PX, DefaultSize, RailSide, SplitNudge, content_size,
};
use gpui::{
    AnyElement, AnyView, App, AvailableSpace, Bounds, Context, Div, Entity, KeyDownEvent,
    MouseButton, Orientation, Pixels, Role, SharedString, Stateful, Window, canvas, div,
    prelude::*, px, size,
};

const INSERTION_LINE: Pixels = px(2.);
const SPLITTER_BAR: Pixels = px(2.);
/// Marks a panel that closes if the pointer is released now.
const COLLAPSE_VEIL: f32 = 0.5;

/// A panel that takes its first size from its content.
struct Unsized {
    id: String,
    view: AnyView,
    pad: Pixels,
    min: f64,
}

impl Dock {
    /// Built at layout time, after the panels, so it sits on this frame's boundaries.
    pub(super) fn overlay(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let dock = cx.entity();
        canvas(
            move |bounds, window, cx| {
                measure_contents(&dock, window, cx);
                let mut layer = dock.update(cx, |this, cx| {
                    let line = this.insertion(bounds, window, cx);
                    let splitters = this.splitters(bounds, window, cx);
                    div()
                        .relative()
                        .size_full()
                        .children(splitters)
                        .children(line)
                        .children(this.collapse_veil(bounds, window, cx))
                        .into_any_element()
                });
                let space = bounds.size.map(AvailableSpace::Definite);
                layer.prepaint_as_root(bounds.origin, space, window, cx);
                layer
            },
            |_, mut layer, window, cx| layer.paint(window, cx),
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    fn insertion(&self, dock: Bounds<Pixels>, window: &Window, cx: &App) -> Option<Div> {
        let (lane, line) = self.insertion_line()?;
        let origin = line.origin - dock.origin;
        let half = INSERTION_LINE / 2.;
        let bar = div()
            .debug_selector(|| "dock-insertion".into())
            .absolute()
            .bg(theme(window, cx).accent);
        Some(match lane {
            Lane::Activators => bar
                .left(origin.x)
                .top((origin.y - half).max(px(0.)))
                .w(line.size.width)
                .h(INSERTION_LINE),
            Lane::Columns => bar
                .left((origin.x - half).max(px(0.)))
                .top(origin.y)
                .h(line.size.height)
                .w(INSERTION_LINE),
        })
    }

    fn collapse_veil(&self, dock: Bounds<Pixels>, window: &Window, cx: &App) -> Option<Div> {
        let id = self.state.collapse_candidate()?;
        let panel = self.spot(&Spot::Panel(id.to_owned()))?;
        let origin = panel.origin - dock.origin;
        Some(
            div()
                .debug_selector(|| "collapse-candidate".into())
                .absolute()
                .left(origin.x)
                .top(origin.y)
                .w(panel.size.width)
                .h(panel.size.height)
                .bg(theme(window, cx).bg.opacity(COLLAPSE_VEIL)),
        )
    }

    fn splitters(
        &mut self,
        dock: Bounds<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let partition = self.state.partition();
        let ids: Vec<String> = partition
            .sequence()
            .filter(|id| self.state.has_splitter(id))
            .map(str::to_owned)
            .collect();
        ids.iter()
            .filter_map(|id| self.splitter(id, dock, window, cx))
            .collect()
    }

    fn splitter(
        &mut self,
        id: &str,
        dock: Bounds<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let panel = self.spot(&Spot::Panel(id.to_owned()))?;
        let metrics = self.metrics();
        let accent = self.accent(id, window, cx);
        let focus = self
            .splitters
            .entry(id.to_owned())
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone();
        let horizontal = self.horizontal();
        let mirrored = horizontal && self.state.options.rail_side == RailSide::Right;
        let gap = if self.cards() {
            metrics.card_gap
        } else {
            px(0.)
        };
        // Centered on the boundary: in the gap between cards, else across the edge itself.
        let hit = metrics.splitter;
        let edge = match (horizontal, mirrored) {
            (true, false) => panel.right() + gap / 2.,
            (true, true) => panel.left() - gap / 2.,
            (false, _) => panel.bottom() + gap / 2.,
        } - hit / 2.;
        let held = self.split_id() == Some(id);
        let lit = held || (focus.is_focused(window) && window.last_input_was_keyboard());
        let bounds = self.state.split_bounds(id, &self.measured());
        let name = SharedString::from(format!("splitter-{id}"));
        let group = name.clone();
        let bar = div()
            .rounded_xs()
            .when(lit, |bar| bar.bg(accent))
            .group_hover(group.clone(), move |style| style.bg(accent));
        let (pressed, keyed, pressed_focus) = (id.to_owned(), id.to_owned(), focus.clone());
        let element = div()
            .id(name.clone())
            .debug_selector(move || name.to_string())
            .group(group)
            .role(Role::Splitter)
            .aria_label("Resize panel")
            .when_some(bounds, |splitter, bounds| {
                splitter
                    .aria_numeric_value(bounds.value)
                    .aria_min_numeric_value(bounds.min)
                    .aria_max_numeric_value(bounds.max)
            })
            .track_focus(&focus)
            .occlude()
            .absolute()
            .flex()
            .items_center()
            .justify_center()
            .map(|splitter| {
                let origin = panel.origin - dock.origin;
                if horizontal {
                    splitter
                        .aria_orientation(Orientation::Vertical)
                        .cursor_col_resize()
                        .left(edge - dock.left())
                        .top(origin.y)
                        .w(hit)
                        .h(panel.size.height)
                        .child(bar.h_full().w(SPLITTER_BAR))
                } else {
                    splitter
                        .aria_orientation(Orientation::Horizontal)
                        .cursor_row_resize()
                        .left(origin.x)
                        .top(edge - dock.top())
                        .w(panel.size.width)
                        .h(hit)
                        .child(bar.w_full().h(SPLITTER_BAR))
                }
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event, window, cx| {
                    window.focus(&pressed_focus, cx);
                    this.press_splitter(&pressed, event, window, cx);
                    cx.stop_propagation();
                }),
            )
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                let coarse = event.keystroke.modifiers.shift;
                let step = |steps| {
                    if coarse {
                        SplitNudge::Coarse(steps)
                    } else {
                        SplitNudge::Fine(steps)
                    }
                };
                let nudge = match (event.keystroke.key.as_str(), horizontal) {
                    ("left", true) | ("up", false) => step(-1),
                    ("right", true) | ("down", false) => step(1),
                    ("home", _) => SplitNudge::Smallest,
                    ("end", _) => SplitNudge::Largest,
                    _ => return,
                };
                cx.stop_propagation();
                let measured = this.measured();
                this.edit(|state| state.nudge_split(&keyed, &measured, nudge), cx);
            }));
        Some(element)
    }

    fn unsized_panels(&self) -> Vec<Unsized> {
        let ids = self
            .state
            .open_ids()
            .filter(|id| self.state.size_of(id).is_none());
        ids.filter_map(|id| {
            let spec = self.state.spec(id)?;
            let entry = self.panels.get(id)?;
            let wanted = spec.default_size == Some(DefaultSize::Content);
            let view = entry.view().filter(|_| wanted && !self.is_detached(id))?;
            let floor = if self.horizontal() {
                number(super::metrics::COLUMN_MIN_WIDTH)
            } else {
                DEFAULT_MIN_SIZE_PX
            };
            Some(Unsized {
                id: id.to_owned(),
                view,
                pad: if entry.look.nested {
                    px(0.)
                } else {
                    self.metrics().content_pad
                },
                min: spec.min_size.unwrap_or(floor),
            })
        })
        .collect()
    }
}

/// Sizes newly opened panels from their content. Runs outside the dock's update, since a panel's
/// view may read the dock.
fn measure_contents(dock: &Entity<Dock>, window: &mut Window, cx: &mut App) {
    let this = dock.read(cx);
    let pending = this.unsized_panels();
    if pending.is_empty() {
        return;
    }
    let horizontal = this.horizontal();
    let header = this.metrics().header;
    let Some(area) = this.spot(&Spot::Dock).map(|dock| dock.size) else {
        return;
    };
    let border = px(1.);
    for panel in pending {
        let pads = panel.pad * 2.;
        let space = if horizontal {
            size(
                AvailableSpace::MaxContent,
                AvailableSpace::Definite(area.height - header - pads),
            )
        } else {
            size(
                AvailableSpace::Definite(area.width - pads),
                AvailableSpace::MinContent,
            )
        };
        // A row's item keeps its own width, where a lone root would stretch.
        let mut content: AnyElement = div()
            .flex()
            .when(!horizontal, |content| content.flex_col())
            .child(panel.view)
            .into_any_element();
        let natural = content.layout_as_root(space, window, cx);
        let (natural, chrome, slack, extent) = if horizontal {
            (
                natural.width,
                pads + border,
                digit_width(window),
                area.width,
            )
        } else {
            (natural.height, pads + border + header, px(0.), area.height)
        };
        let slack = number(slack) * CONTENT_SLACK_DIGITS;
        let size = content_size(
            number(natural),
            number(chrome),
            slack,
            panel.min,
            number(extent),
        );
        if let Some(size) = size {
            // A change made while drawing would not draw again.
            let dock = dock.clone();
            window.defer(cx, move |_, cx| {
                dock.update(cx, |this, cx| this.seed_size(&panel.id, size, cx));
            });
        }
    }
}

fn digit_width(window: &Window) -> Pixels {
    let style = window.text_style();
    let size = style.font_size.to_pixels(window.rem_size());
    let system = window.text_system();
    let font = system.resolve_font(&style.font());
    system
        .advance(font, size, '0')
        .map_or(px(0.), |advance| advance.width)
}
