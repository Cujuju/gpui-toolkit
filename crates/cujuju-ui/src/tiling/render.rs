use super::guides::dock_zone_guides;
use super::length;
use super::placement::placement_layer;
use super::readout::{Readout, resize_readout};
use super::resize_drag::{Divider, divider_key};
use super::tile::{TabGroup, TileContext};
use super::workspace::{Gesture, TilingWorkspace};
use crate::gestures::listen;
use crate::theme::theme;
use cujuju_workspace::tiling::{LayoutHandle, LayoutRect, LayoutSlot, SplitDir, TileLayout};
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Context, CursorStyle, Div, Entity, IntoElement,
    KeyDownEvent, ModifiersChangedEvent, MouseButton, Orientation, Pixels, Render, Role,
    SharedString, Stateful, Window, canvas, div, prelude::*, px,
};

/// A divider is at least this easy to grab, whatever the gap.
const GRAB_PX: f64 = 12.0;
/// The highlighted bar never vanishes with the gap, so a zero gap still shows what is grabbed.
const MIN_BAR_PX: f64 = 2.0;
const DRAGGED_OPACITY: f32 = 0.6;
const TAB_TARGET_TINT: f32 = 0.18;
const RESIZE_LABEL: &str = "Resize tiles (double-click to equalize)";
const BOTTOM_LABEL: &str = "Resize the bottom tiles";

impl Render for TilingWorkspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (workspace, painted) = (cx.entity(), cx.entity());
        let minimum = self.min_content_px();
        let menu = self.menu.as_ref().map(|(menu, _)| menu.clone());
        div()
            .id("tiling-workspace")
            .relative()
            .w_full()
            .map(|root| match self.box_height_px() {
                Some(height) => root.h(length(height)).flex_none(),
                None => root.h_full().min_h(length(minimum)),
            })
            // A growing workspace shows a preview that reaches below its current height.
            .when(!self.options.grow_height, |root| root.overflow_hidden())
            .on_modifiers_changed(
                cx.listener(|this, event: &ModifiersChangedEvent, window, cx| {
                    this.resnap(event.modifiers, window, cx);
                    if event.modifiers.shift {
                        this.flip_readout(cx);
                    }
                }),
            )
            // Tile boxes come from this frame's size, so a resize never shows a stale layout.
            .child(
                canvas(
                    move |bounds, window, cx| {
                        let mut content = build(&workspace, bounds, window, cx);
                        let space = bounds.size.map(AvailableSpace::Definite);
                        content.prepaint_as_root(bounds.origin, space, window, cx);
                        content
                    },
                    move |_, mut content, window, cx| {
                        content.paint(window, cx);
                        listen(&painted, window);
                        if painted.read(cx).dragged_id().is_some() {
                            window.set_window_cursor_style(CursorStyle::ClosedHand);
                        }
                    },
                )
                .size_full(),
            )
            .children(menu)
    }
}

pub(super) fn place(element: Div, rect: LayoutRect) -> Div {
    element
        .absolute()
        .left(length(rect.x))
        .top(length(rect.y))
        .w(length(rect.width))
        .h(length(rect.height))
}

fn build(
    workspace: &Entity<TilingWorkspace>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let (layout, tiles, render_tile) = workspace.update(cx, |this, _| {
        this.measure(bounds);
        let layout = this.shown_layout();
        let tiles = this.contexts(&layout, workspace);
        (layout, tiles, this.render_tile.clone())
    });
    // Headers report their boxes as they lay out, so the preview reads them before they reset.
    let dock = dock_overlay(workspace, &layout, bounds, window, cx);
    workspace.update(cx, |this, _| this.tab_targets.clear());
    let mut raised = Vec::new();
    let mut resting = Vec::new();
    for tile in &tiles {
        let content = render_tile(tile, window, cx);
        let selector = format!("tile-{}", tile.id);
        let element = place(div(), tile.rect)
            .id(SharedString::from(format!("tile-{}", tile.id)))
            .debug_selector(move || selector)
            .when(tile.tabs.is_some(), |element| element.role(Role::TabPanel))
            .flex()
            .flex_col()
            .when(tile.dragging, |element| element.opacity(DRAGGED_OPACITY))
            .child(content);
        if tile.raised {
            raised.push(element);
        } else {
            resting.push(element);
        }
    }
    let empty = workspace
        .read(cx)
        .options
        .empty
        .clone()
        .filter(|_| tiles.is_empty())
        .map(|empty| empty(window, cx));
    div()
        .relative()
        .w(bounds.size.width)
        .h(bounds.size.height)
        .children(empty)
        .children(resting)
        .children(dividers(workspace, &layout, window, cx))
        // A raised tile covers its neighbors and their dividers.
        .children(raised)
        .children(readout(workspace, &layout, window, cx))
        .children(dock)
        .children(placement_layer(workspace, &layout, window, cx))
        .into_any_element()
}

impl TilingWorkspace {
    /// The tiles on screen in reading order: each slot's active tab.
    fn contexts(&self, layout: &TileLayout, workspace: &Entity<Self>) -> Vec<TileContext> {
        let dragged = self.dragged_id();
        layout
            .slots
            .iter()
            .map(|entry: &LayoutSlot| {
                let slot = &entry.slot;
                TileContext {
                    id: slot.key().to_owned(),
                    rect: entry.rect,
                    dragging: dragged == Some(slot.key()),
                    tabs: slot.is_group().then(|| TabGroup {
                        ids: slot.tabs().to_vec(),
                        active: slot.active(),
                    }),
                    collapsed: slot
                        .collapsed()
                        .filter(|_| entry.collapsed)
                        .map(|collapse| collapse.edge),
                    peek: entry.peek,
                    raised: self.raised.contains(slot.key()),
                    workspace: workspace.clone(),
                }
            })
            .collect()
    }
}

fn dividers(
    workspace: &Entity<TilingWorkspace>,
    layout: &TileLayout,
    window: &mut Window,
    cx: &mut App,
) -> Vec<Stateful<Div>> {
    let this = workspace.read(cx);
    let bottom = (this.options.pushes() && this.layout.is_some()).then(|| {
        let size = this.layout_size();
        // Inside the box, which may clip. The grab area reaches up over the last tiles.
        let rect = LayoutRect {
            x: 0.0,
            y: size.height - MIN_BAR_PX,
            width: size.width,
            height: MIN_BAR_PX,
        };
        (Divider::Bottom, rect)
    });
    let between = layout
        .handles
        .iter()
        .map(|handle: &LayoutHandle| (Divider::Between(Box::new(handle.clone())), handle.rect));
    between
        .chain(bottom)
        .collect::<Vec<_>>()
        .into_iter()
        .map(|(divider, rect)| divider_element(workspace, divider, rect, window, cx))
        .collect()
}

fn divider_element(
    workspace: &Entity<TilingWorkspace>,
    divider: Divider,
    rect: LayoutRect,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let theme = theme(window, cx);
    let row = divider.dir() == SplitDir::Row;
    let key = divider.key();
    let bottom = divider == Divider::Bottom;
    let (focus, held) = workspace.update(cx, |this, cx| {
        let focus = this
            .handle_focus
            .entry(key.clone())
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone();
        let held = matches!(&this.gesture, Gesture::Resize(drag) if drag.key == key);
        (focus, held)
    });
    let lit = held || (focus.is_focused(window) && window.last_input_was_keyboard());
    let thin = if row { rect.width } else { rect.height };
    let overhang = ((GRAB_PX - thin) / 2.0).max(0.0);
    let grab = if row {
        LayoutRect {
            x: rect.x - overhang,
            width: rect.width + overhang * 2.0,
            ..rect
        }
    } else {
        LayoutRect {
            y: rect.y - overhang,
            height: rect.height + overhang * 2.0,
            ..rect
        }
    };
    let group = SharedString::from(format!("divider-{key}"));
    let bar_px = length(thin.max(MIN_BAR_PX));
    let bar = div()
        .rounded_xs()
        .when(lit, |bar| bar.bg(theme.accent))
        .group_hover(group.clone(), |style| style.bg(theme.accent));
    let (press, click, keys) = (workspace.clone(), workspace.clone(), workspace.clone());
    let (pressed, clicked) = (divider.clone(), divider.clone());
    let selector = group.clone();
    place(div(), grab)
        .id(group.clone())
        .debug_selector(move || selector.to_string())
        .group(group)
        .role(Role::Splitter)
        .aria_label(if bottom { BOTTOM_LABEL } else { RESIZE_LABEL })
        .aria_orientation(if row {
            Orientation::Vertical
        } else {
            Orientation::Horizontal
        })
        .track_focus(&focus)
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .map(|handle| {
            if row {
                handle.cursor_col_resize().child(bar.h_full().w(bar_px))
            } else {
                handle.cursor_row_resize().child(bar.w_full().h(bar_px))
            }
        })
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            press.update(cx, |this, cx| {
                this.press_divider(pressed.clone(), event, window, cx);
            });
        })
        .on_click(move |event, _, cx| {
            if event.click_count() == 2 {
                click.update(cx, |this, cx| this.equalize(clicked.clone(), cx));
            }
        })
        .on_key_down(move |event: &KeyDownEvent, _, cx| {
            let forward = match (event.keystroke.key.as_str(), row) {
                ("left", true) | ("up", false) => false,
                ("right", true) | ("down", false) => true,
                _ => return,
            };
            cx.stop_propagation();
            keys.update(cx, |this, cx| {
                this.step_divider(divider.clone(), forward, cx);
            });
        })
}

fn readout(
    workspace: &Entity<TilingWorkspace>,
    layout: &TileLayout,
    window: &Window,
    cx: &App,
) -> Option<AnyElement> {
    let this = workspace.read(cx);
    let Gesture::Resize(drag) = &this.gesture else {
        return None;
    };
    if !this.options.readout || !drag.trades() {
        return None;
    }
    let handle = layout
        .handles
        .iter()
        .find(|handle| divider_key(handle) == drag.key)?;
    let draft = drag.share_draft();
    let shares = draft
        .as_ref()
        .map_or(&handle.split.sizes, |draft| &draft.sizes);
    Some(resize_readout(
        &Readout {
            handle,
            shares,
            side: drag.side,
            aligned_with: drag.aligned_with.as_deref(),
            color: this.options.tile_color.as_deref(),
            workspace: this.layout_size(),
        },
        window,
        cx,
    ))
}

fn dock_overlay(
    workspace: &Entity<TilingWorkspace>,
    layout: &TileLayout,
    bounds: Bounds<Pixels>,
    window: &Window,
    cx: &App,
) -> Option<Div> {
    let this = workspace.read(cx);
    let Gesture::Dock(drag) = &this.gesture else {
        return None;
    };
    this.dragged_id()?;
    let preview = this.dock_preview(&drag.id, drag.position, layout, cx)?;
    let theme = theme(window, cx);
    let labels: Vec<SharedString> = this
        .options
        .center_actions()
        .into_iter()
        .map(|action| action.label)
        .collect();
    let center = preview.tab_rect.is_some();
    let guides = place(div(), preview.rect)
        .debug_selector(|| "dock-guides".into())
        .child(dock_zone_guides(
            (!center).then_some(preview.drop.zone),
            preview.available.clone(),
            labels.join(" / ").into(),
            gpui::size(length(preview.rect.width), length(preview.rect.height)),
            window,
            cx,
        ));
    let accepts = preview.available.contains(&preview.drop.zone);
    let header = preview.tab_rect.filter(|_| accepts).map(|rect| {
        let origin = rect.origin - bounds.origin;
        div()
            .debug_selector(|| "tab-drop".into())
            .absolute()
            .left(origin.x)
            .top(origin.y)
            .w(rect.size.width)
            .h(rect.size.height)
            .rounded_lg()
            .border(px(1.))
            .border_color(theme.accent)
            .bg(theme.accent.opacity(TAB_TARGET_TINT))
    });
    Some(div().absolute().size_full().child(guides).children(header))
}
