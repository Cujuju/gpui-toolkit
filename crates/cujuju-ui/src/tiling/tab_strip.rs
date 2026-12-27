//! The tabs of a tile's group: click or arrows select, a drag along reorders, a drag off docks.
use super::number;
use super::options::TileLabel;
use super::tile::{TabGroup, TileContext};
use super::workspace::{Gesture, TilingWorkspace};
use crate::gestures::GestureOwner;
use crate::hooks::{DragEnd, DragReason};
use crate::popup_menu::{PopupItem, PopupMenu, PopupPlace};
use crate::theme::{Theme, theme};
use cujuju_workspace::tiling::{
    DOCK_THRESHOLD_PX, TAB_REORDER_THRESHOLD_PX, TabSpan, edge_overlap_target, midpoint_target,
};
use cujuju_workspace::{TabFold, TabWidths, plan_tab_fold};
use gpui::{
    Anchor, AnyElement, App, AvailableSpace, Bounds, Context, KeyDownEvent, MouseButton,
    MouseDownEvent, Pixels, Point, Role, ScrollHandle, SharedString, Window, canvas, div, point,
    prelude::*, px,
};
use std::rc::Rc;

/// Folds away with the name.
const ICON_GAP: Pixels = px(6.);
const TAB_PAD_X: Pixels = px(10.);
const MORE_BUTTON: Pixels = px(24.);
const SELECTED_LINE: Pixels = px(2.);
const DRAGGED_OPACITY: f32 = 0.6;
const HOVER_TINT: f32 = 0.18;

/// When a dragged tab changes places with a neighbor.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TabReorder {
    /// The pointer passes the neighbor's center.
    #[default]
    Midpoint,
    /// The dragged tab covers enough of the neighbor.
    EdgeOverlap,
}

/// How a tab leaves its strip and becomes a tile drag.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TabBoundary {
    /// Above or below the strip.
    #[default]
    Vertical,
    /// Past any edge of the strip.
    Bounds,
}

pub type TabIcon = Rc<dyn Fn(&str, &mut Window, &mut App) -> AnyElement>;
type TabTrailing = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

#[derive(Clone)]
pub struct TabStripOptions {
    pub label: TileLabel,
    /// With icons, names fold away when room runs out, inactive tabs first.
    pub icon: Option<TabIcon>,
    /// Host controls after the tabs. Their width counts toward folding.
    pub trailing: Option<TabTrailing>,
    pub reorder: TabReorder,
    pub boundary: TabBoundary,
    /// Keep the selected tab scrolled into view.
    pub scroll_active: bool,
}

impl Default for TabStripOptions {
    fn default() -> Self {
        Self {
            label: Rc::new(|id| id.to_owned().into()),
            icon: None,
            trailing: None,
            reorder: TabReorder::default(),
            boundary: TabBoundary::default(),
            scroll_active: true,
        }
    }
}

#[derive(Default)]
pub(super) struct StripState {
    scroll: ScrollHandle,
    fold: TabFold,
    /// The tab list in window coordinates, as last laid out.
    list: Bounds<Pixels>,
    /// Tabs in the order last shown.
    ids: Vec<String>,
    shown_active: Option<String>,
}

impl StripState {
    /// Each tab's extent on screen. The scroll handle records tabs before scrolling moves them.
    fn spans(&self) -> Vec<TabSpan> {
        let scrolled = self.scroll.offset().x;
        (0..self.ids.len())
            .filter_map(|index| self.scroll.bounds_for_item(index))
            .map(|bounds| TabSpan {
                left: number(bounds.left() + scrolled),
                width: number(bounds.size.width),
            })
            .collect()
    }
}

/// Tab positions when an edge-overlap reorder engaged.
struct EdgeDrag {
    ids: Vec<String>,
    spans: Vec<TabSpan>,
    source: usize,
    start_x: f64,
}

pub(super) struct TabDrag {
    strip: String,
    id: String,
    press: Point<Pixels>,
    reorder: TabReorder,
    boundary: TabBoundary,
    edge: Option<EdgeDrag>,
    order: Option<Vec<String>>,
}

impl TilingWorkspace {
    fn press_tab(
        &mut self,
        strip: &str,
        id: &str,
        options: &TabStripOptions,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        if self.placing.is_some() {
            return;
        }
        let drag = TabDrag {
            strip: strip.to_owned(),
            id: id.to_owned(),
            press: event.position,
            reorder: options.reorder,
            boundary: options.boundary,
            edge: None,
            order: None,
        };
        self.begin_gesture(Gesture::Tab(drag), window, cx);
    }

    /// The strip's tabs in the order a live drag shows them.
    fn tab_order(&self, strip: &str, ids: &[String]) -> Vec<String> {
        match &self.gesture {
            Gesture::Tab(TabDrag {
                strip: dragged,
                order: Some(order),
                ..
            }) if dragged == strip => order.clone(),
            _ => ids.to_vec(),
        }
    }

    pub(super) fn move_tab_drag(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let engaged = self.pointer.engaged();
        let Gesture::Tab(drag) = &mut self.gesture else {
            return;
        };
        let Some(strip) = self.strips.get(&drag.strip) else {
            self.end_gesture(DragReason::Dispose, window, cx);
            return;
        };
        let (dx, dy) = (
            number(position.x - drag.press.x),
            number(position.y - drag.press.y),
        );
        let overlap = drag.reorder == TabReorder::EdgeOverlap;
        if !engaged && !overlap && dx.hypot(dy) < DOCK_THRESHOLD_PX {
            return;
        }
        let slack = px(DOCK_THRESHOLD_PX as f32);
        let outside_y =
            position.y < strip.list.top() - slack || position.y > strip.list.bottom() + slack;
        let outside_x =
            position.x < strip.list.left() - slack || position.x > strip.list.right() + slack;
        if outside_y || (drag.boundary == TabBoundary::Bounds && outside_x) {
            let id = drag.id.clone();
            self.take_over_dock(id, position, window, cx);
            return;
        }
        let (shown, spans) = (strip.ids.clone(), strip.spans());
        let previous = shown.iter().position(|id| *id == drag.id);
        let Some(previous) = previous.filter(|_| spans.len() == shown.len()) else {
            return;
        };
        if !engaged {
            if overlap {
                if dx.abs() < TAB_REORDER_THRESHOLD_PX {
                    return;
                }
                drag.edge = Some(EdgeDrag {
                    ids: shown.clone(),
                    spans: spans.clone(),
                    source: previous,
                    start_x: number(position.x),
                });
            }
            self.pointer.engage();
            drag.order = Some(shown.clone());
            cx.notify();
            if overlap {
                return;
            }
        }
        let pointer_x = number(position.x);
        let (mut order, target) = match &drag.edge {
            Some(edge) => {
                let delta = pointer_x - edge.start_x;
                let target = edge_overlap_target(&edge.spans, edge.source, delta, previous);
                (edge.ids.clone(), target)
            }
            None => {
                let mut others = spans;
                others.remove(previous);
                (shown, midpoint_target(&others, pointer_x))
            }
        };
        order.retain(|id| *id != drag.id);
        order.insert(target.min(order.len()), drag.id.clone());
        drag.order = Some(order);
        cx.notify();
    }

    pub(super) fn finish_tab(&mut self, drag: TabDrag, end: DragEnd, cx: &mut Context<Self>) {
        let index = drag
            .order
            .and_then(|order| order.iter().position(|id| *id == drag.id));
        if let Some(index) = index.filter(|_| end.reason == DragReason::Release) {
            self.move_tab(&drag.id, index, cx);
        }
    }

    /// Shows a tab and moves focus to it, wherever its strip renders next.
    fn focus_tab(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.select_tab(id, cx);
        let focus = self
            .tab_focus
            .entry(id.to_owned())
            .or_insert_with(|| cx.focus_handle())
            .clone();
        window.focus(&focus, cx);
    }

    fn tab_key(
        &mut self,
        ids: &[String],
        index: usize,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let count = ids.len();
        let next = match event.keystroke.key.as_str() {
            "right" => (index + 1) % count,
            "left" => (index + count - 1) % count,
            "home" => 0,
            "end" => count - 1,
            _ => return,
        };
        cx.stop_propagation();
        self.focus_tab(&ids[next], window, cx);
    }

    fn open_more(
        &mut self,
        group: &TabGroup,
        label: &TileLabel,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let this = cx.weak_entity();
        let items = group
            .ids
            .iter()
            .enumerate()
            .map(|(index, id)| {
                let (this, id) = (this.clone(), id.clone());
                let mut item = PopupItem::new(label(&id), move |window, cx| {
                    this.update(cx, |this, cx| this.focus_tab(&id, window, cx))
                        .ok();
                });
                item.checked = Some(index == group.active);
                item
            })
            .collect();
        let place = PopupPlace {
            position,
            corner: Anchor::TopRight,
        };
        let restore = window.focused(cx);
        let menu = cx.new(|cx| PopupMenu::new("More tabs", items, place, restore, window, cx));
        self.show_menu(menu, window, cx);
    }
}

impl TileContext {
    /// The tabs of this tile's group; empty when the tile has its own slot.
    pub fn tab_strip(&self, options: TabStripOptions) -> AnyElement {
        let Some(group) = self.tabs.clone() else {
            return div().into_any_element();
        };
        let tile = self.clone();
        // Folding depends on the room the header gives, so the strip builds once it is known.
        div()
            .id("tab-strip")
            .flex_1()
            .min_w_0()
            .h_full()
            .child(
                canvas(
                    move |bounds, window, cx| {
                        let mut strip = build_strip(&tile, &group, &options, bounds, window, cx);
                        let room = bounds.size.map(AvailableSpace::Definite);
                        strip.prepaint_as_root(bounds.origin, room, window, cx);
                        strip
                    },
                    |_, mut strip, window, cx| strip.paint(window, cx),
                )
                .size_full(),
            )
            .into_any_element()
    }
}

fn min_width(element: &mut AnyElement, window: &mut Window, cx: &mut App) -> Pixels {
    element
        .layout_as_root(AvailableSpace::min_size(), window, cx)
        .width
}

fn name_width(name: &SharedString, window: &Window) -> Pixels {
    let style = window.text_style();
    let size = style.font_size.to_pixels(window.rem_size());
    let run = style.to_run(name.len());
    let shaped = window
        .text_system()
        .shape_line(name.clone(), size, &[run], None);
    shaped.width.ceil()
}

fn build_strip(
    tile: &TileContext,
    group: &TabGroup,
    options: &TabStripOptions,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = theme(window, cx);
    let workspace = tile.workspace.clone();
    let active_id = group.ids.get(group.active).cloned();
    let trailing = options.trailing.as_ref().map(|build| build(window, cx));
    let trailing_width = options
        .trailing
        .as_ref()
        .map(|build| min_width(&mut build(window, cx), window, cx))
        .unwrap_or_default();
    let icon_widths: Vec<Option<Pixels>> = group
        .ids
        .iter()
        .map(|id| {
            let icon = options.icon.as_ref()?;
            Some(min_width(&mut icon(id, window, cx), window, cx))
        })
        .collect();
    let widths: Vec<TabWidths> = group
        .ids
        .iter()
        .zip(&icon_widths)
        .map(|(id, icon)| {
            let compact = icon.unwrap_or_default() + TAB_PAD_X * 2.;
            let gap = if icon.is_some() { ICON_GAP } else { px(0.) };
            TabWidths {
                full: f32::from(compact + gap + name_width(&(options.label)(id), window)),
                compact: f32::from(compact),
                active: Some(id) == active_id.as_ref(),
            }
        })
        .collect();
    let room = f32::from(bounds.size.width);
    let previous = workspace
        .read(cx)
        .strips
        .get(&tile.id)
        .map(|strip| strip.fold)
        .unwrap_or_default();
    let fold = if options.icon.is_some() {
        plan_tab_fold(
            &widths,
            Some(room),
            f32::from(trailing_width),
            f32::from(MORE_BUTTON),
            previous,
        )
    } else {
        TabFold::Full
    };
    let used: f32 = widths
        .iter()
        .map(|tab| {
            if fold.shows_name(tab.active) {
                tab.full
            } else {
                tab.compact
            }
        })
        .sum();
    let show_more = fold != TabFold::Full || used + f32::from(trailing_width) > room;

    let (order, scroll, dragged) = workspace.update(cx, |this, _| {
        let order = this.tab_order(&tile.id, &group.ids);
        let dragged = match &this.gesture {
            Gesture::Tab(drag) if this.pointer.engaged() => Some(drag.id.clone()),
            _ => None,
        };
        let strip = this.strips.entry(tile.id.clone()).or_default();
        strip.fold = fold;
        strip.ids.clone_from(&order);
        if options.scroll_active && strip.shown_active != active_id {
            strip.shown_active.clone_from(&active_id);
            if let Some(index) = order.iter().position(|id| Some(id) == active_id.as_ref()) {
                strip.scroll.scroll_to_item(index);
            }
        }
        (order, strip.scroll.clone(), dragged)
    });
    let ids = Rc::new(order);
    let tabs = ids
        .iter()
        .enumerate()
        .map(|(index, id)| {
            let active = Some(id) == active_id.as_ref();
            let icon = options.icon.as_ref().map(|icon| icon(id, window, cx));
            let tab = Tab {
                id,
                index,
                active,
                dragged: dragged.as_deref() == Some(id),
                name: fold.shows_name(active),
            };
            build_tab(tile, options, &ids, tab, icon, theme, cx)
        })
        .collect::<Vec<_>>();
    let list = div()
        .id("tab-list")
        .role(Role::TabList)
        .flex()
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_x_scroll()
        .track_scroll(&scroll)
        .children(tabs);
    let (recorder, tile_id) = (workspace.downgrade(), tile.id.clone());
    let band = canvas(
        move |bounds, _, cx| {
            recorder
                .update(cx, |this, _| {
                    this.strips.entry(tile_id).or_default().list = bounds;
                })
                .ok();
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full();
    let (label, group) = (options.label.clone(), group.clone());
    let corner = point(bounds.right(), bounds.bottom());
    div()
        .size_full()
        .flex()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .relative()
                .flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(band)
                .child(list),
        )
        .children(trailing.map(|trailing| div().flex_none().child(trailing)))
        .when(show_more, |strip| {
            strip.child(
                div()
                    .id("more-tabs")
                    .debug_selector(|| "more-tabs".into())
                    .role(Role::Button)
                    .aria_label("More tabs")
                    .focusable()
                    .tab_stop(true)
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .w(MORE_BUTTON)
                    .h_full()
                    .cursor_pointer()
                    .text_color(theme.muted)
                    .hover(|style| style.text_color(theme.text))
                    .focus_visible(|style| style.bg(theme.accent.opacity(HOVER_TINT)))
                    .child("⋯")
                    .on_click(move |_, window, cx| {
                        workspace.update(cx, |this, cx| {
                            this.open_more(&group, &label, corner, window, cx);
                        });
                    }),
            )
        })
        .into_any_element()
}

struct Tab<'a> {
    id: &'a str,
    index: usize,
    active: bool,
    dragged: bool,
    /// The name is shown beside the icon.
    name: bool,
}

fn build_tab(
    tile: &TileContext,
    options: &TabStripOptions,
    ids: &Rc<Vec<String>>,
    tab: Tab,
    icon: Option<AnyElement>,
    theme: Theme,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let (id, index, active) = (tab.id.to_owned(), tab.index, tab.active);
    let label = (options.label)(&id);
    let focus = tile.workspace.update(cx, |this, cx| {
        this.tab_focus
            .entry(id.clone())
            .or_insert_with(|| cx.focus_handle())
            .clone()
            .tab_stop(active)
    });
    let (press, click, keys) = (
        tile.workspace.clone(),
        tile.workspace.clone(),
        tile.workspace.clone(),
    );
    let (strip, pressed, clicked) = (tile.id.clone(), id.clone(), id.clone());
    let (options, ids) = (options.clone(), ids.clone());
    let has_icon = icon.is_some();
    let selector = format!("tab-{id}");
    div()
        .id(SharedString::from(id))
        .debug_selector(move || selector)
        .role(Role::Tab)
        .aria_label(label.clone())
        .aria_selected(active)
        .track_focus(&focus)
        .flex()
        .flex_none()
        .items_center()
        .h_full()
        .px(TAB_PAD_X)
        .border_b(SELECTED_LINE)
        .border_color(if active {
            theme.accent
        } else {
            theme.accent.opacity(0.)
        })
        .text_color(if active { theme.text } else { theme.muted })
        .cursor_pointer()
        .whitespace_nowrap()
        .when(tab.dragged, |tab| tab.opacity(DRAGGED_OPACITY))
        .hover(|style| style.text_color(theme.text))
        .focus_visible(|style| style.bg(theme.accent.opacity(HOVER_TINT)))
        .children(icon)
        .when(tab.name, |tab| {
            tab.child(div().when(has_icon, |name| name.ml(ICON_GAP)).child(label))
        })
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            press.update(cx, |this, cx| {
                this.press_tab(&strip, &pressed, &options, event, window, cx);
            });
        })
        .on_click(move |_, window, cx| {
            click.update(cx, |this, cx| this.focus_tab(&clicked, window, cx));
        })
        .on_key_down(move |event, window, cx| {
            keys.update(cx, |this, cx| this.tab_key(&ids, index, event, window, cx));
        })
}
