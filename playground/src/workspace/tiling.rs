use crate::{button, log::EventLog};
use cujuju_ui::hooks::FocusScrollExt;
use cujuju_ui::theme::theme;
use cujuju_ui::tiling::{
    CollapseStrips, Readout, ReadoutSide, TabStripOptions, TileContext, TilingEvent, TilingOptions,
    TilingWorkspace, VerticalResize, dock_zone_guides, no_drag, resize_readout,
};
use cujuju_workspace::tiling::{
    AlignLayout, DockSide, DropZone, PlacementMode, TileLayoutOptions, TileNode, TileSize,
    TileSlot, compute_tile_layout, drop_zone_at,
};
use gpui::{
    AnyElement, App, Context, Entity, IntoElement, MouseButton, MouseMoveEvent, Rgba, Role,
    ScrollHandle, SharedString, Window, canvas, div, prelude::*, px, rgb, size,
};
use std::rc::Rc;

/// Tall enough to split twice each way at the default minimum.
const WORKSPACE_PX: f32 = 520.;
/// A folded tile shows only its header, so the strip is as thick as one.
const HEADER_PX: f64 = 30.;
const COLORS: [u32; 6] = [0x8b5cf6, 0x22c55e, 0xf59e0b, 0x3b82f6, 0xef4444, 0x14b8a6];
const GAPS_PX: [(&str, f64); 4] = [
    ("Gap 0", 0.),
    ("Gap 8", 8.),
    ("Gap 16", 16.),
    ("Gap 24", 24.),
];
const MINIMUMS_PX: [(&str, f64); 3] = [("Min 60", 60.), ("Min 120", 120.), ("Min 240", 240.)];
const READOUT_BOX: TileSize = TileSize {
    width: 520.,
    height: 120.,
};
const GUIDES_BOX: (f32, f32) = (320., 200.);
const FIRST_NEW_TILE: usize = 5;

fn color(id: &str) -> Rgba {
    let number = id.rsplit('-').next().and_then(|n| n.parse::<usize>().ok());
    rgb(COLORS[number.unwrap_or(0) % COLORS.len()])
}

fn initial() -> TileNode {
    let group =
        TileNode::Slot(TileSlot::group(0, ["tile-2", "tile-4"]).expect("the group has tabs"));
    TileNode::column(
        [1., 1.],
        [
            TileNode::tile("tile-1"),
            TileNode::row([2., 1.], [group, TileNode::tile("tile-3")]),
        ],
    )
}

pub(super) struct TilingDemo {
    workspace: Entity<TilingWorkspace>,
    next: usize,
    icons: bool,
    share: f64,
    guide: Option<DropZone>,
    block_above: bool,
    guide_origin: gpui::Point<gpui::Pixels>,
}

impl TilingDemo {
    pub fn new(
        log: Entity<EventLog>,
        scroll: ScrollHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let sibling = TileNode::row([1., 1.], [TileNode::tile("x"), TileNode::tile("y")]);
        let options = TilingOptions {
            tabs: true,
            collapse: Some(CollapseStrips {
                bar_px: HEADER_PX,
                strip_px: HEADER_PX,
            }),
            readout: true,
            tile_color: Some(Rc::new(color)),
            align_with: vec![AlignLayout {
                name: "Sibling".into(),
                layout: Some(sibling),
            }],
            keyboard_placement: true,
            drop_outside: true,
            scroller: Some(scroll),
            empty: Some(Rc::new(|_, _| {
                div()
                    .p_4()
                    .child("No tiles. Use Add tile.")
                    .into_any_element()
            })),
            ..TilingOptions::default()
        };
        let demo = cx.weak_entity();
        let workspace = cx.new(|cx| {
            let render = move |context: &TileContext, window: &mut Window, cx: &mut App| {
                let icons = demo.read_with(cx, |demo, _| demo.icons).unwrap_or(false);
                tile(context, icons, window, cx)
            };
            TilingWorkspace::new(Some(initial()), options, render, window, cx)
        });
        cx.subscribe(&workspace, move |_, workspace, event: &TilingEvent, cx| {
            let (name, detail) = match event {
                TilingEvent::DragMoved { .. } => return,
                TilingEvent::LayoutChanged => ("layout", String::new()),
                TilingEvent::DragPhase(phase) => ("drag", format!("{phase:?}")),
                TilingEvent::OverlayChanged(open) => ("overlay", open.to_string()),
                TilingEvent::Placed { id } => ("placed", id.clone()),
                TilingEvent::PlacingCancelled { id } => ("cancelled", id.clone()),
                TilingEvent::DroppedOutside { id, .. } => {
                    workspace.update(cx, |workspace, cx| workspace.remove(id, cx));
                    ("dropped outside", id.clone())
                }
            };
            log.update(cx, |log, cx| log.record(name, detail, cx));
            cx.notify();
        })
        .detach();
        Self {
            workspace,
            next: FIRST_NEW_TILE,
            icons: false,
            share: 1.,
            guide: None,
            block_above: false,
            guide_origin: gpui::Point::default(),
        }
    }

    #[cfg(test)]
    pub fn layout(&self, cx: &App) -> Option<TileNode> {
        self.workspace.read(cx).layout().cloned()
    }

    fn configure(&self, change: impl FnOnce(&mut TilingOptions), cx: &mut Context<Self>) {
        self.workspace
            .update(cx, |workspace, cx| workspace.configure(change, cx));
        cx.notify();
    }

    fn controls(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(window, cx);
        let options = self.workspace.read(cx).options();
        let (gap, grows) = (options.gap_px, options.grow_height);
        let reflow = options.placement == PlacementMode::Reflow;
        let push = options.vertical_resize == VerticalResize::Push;
        let minimum = (options.min_size)("").width;
        let gaps = GAPS_PX.map(|(label, value)| {
            button(label, label, t, gap == value).on_click(cx.listener(move |this, _, _, cx| {
                this.configure(|options| options.gap_px = value, cx);
            }))
        });
        let minimums = MINIMUMS_PX.map(|(label, value)| {
            button(label, label, t, minimum == value).on_click(cx.listener(
                move |this, _, _, cx| {
                    let size = TileSize {
                        width: value,
                        height: value,
                    };
                    this.configure(|options| options.min_size = Rc::new(move |_| size), cx);
                },
            ))
        });
        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(
                button("add-tile", "Add tile", t, false).on_click(cx.listener(
                    |this, _, window, cx| {
                        let id = format!("tile-{}", this.next);
                        this.next += 1;
                        this.workspace.update(cx, |workspace, cx| {
                            workspace.start_placing(id, "a new tile", window, cx);
                        });
                    },
                )),
            )
            .child(
                button("reset-tiles", "Reset", t, false).on_click(cx.listener(|this, _, _, cx| {
                    this.workspace.update(cx, |workspace, cx| {
                        workspace.set_layout(Some(initial()), None, cx);
                    });
                })),
            )
            .child(
                button("reflow", "Reflow placement", t, reflow).on_click(cx.listener(
                    move |this, _, _, cx| {
                        let mode = if reflow {
                            PlacementMode::Preserve
                        } else {
                            PlacementMode::Reflow
                        };
                        this.configure(|options| options.placement = mode, cx);
                    },
                )),
            )
            .child(
                button("grow", "Grow height", t, grows).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.configure(|options| options.grow_height = !grows, cx);
                    },
                )),
            )
            .child(button("push", "Push resize", t, push).on_click(cx.listener(
                move |this, _, _, cx| {
                    let mode = if push {
                        VerticalResize::Share
                    } else {
                        VerticalResize::Push
                    };
                    this.configure(|options| options.vertical_resize = mode, cx);
                },
            )))
            .child(
                button("tab-icons", "Tab icons", t, self.icons).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.icons = !this.icons;
                        this.configure(|_| {}, cx);
                    },
                )),
            )
            .children(gaps)
            .children(minimums)
    }

    /// The divider readout on its own, for hosts that draw their own chrome.
    fn readout(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = theme(window, cx);
        let tiles = ["tile-1", "tile-2", "tile-3"].map(TileNode::tile);
        let row = TileNode::row([self.share, 1., 1.], tiles);
        let layout = compute_tile_layout(Some(&row), READOUT_BOX, &TileLayoutOptions::default());
        let readout = layout.handles.first().map(|handle| {
            let readout = Readout {
                handle,
                shares: &handle.sizes,
                side: ReadoutSide::After,
                aligned_with: Some("Sibling"),
                color: Some(&color),
                workspace: READOUT_BOX,
            };
            resize_readout(&readout, window, cx)
        });
        let shares = [
            ("share-half", "½", 0.5),
            ("share-1", "1", 1.),
            ("share-3", "3", 3.),
        ];
        let picks = shares.map(|(id, label, share)| {
            button(id, label, t, self.share == share).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.share = share;
                    cx.notify();
                },
            ))
        });
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child("Resize readout")
            .child(div().flex().gap_2().children(picks))
            .child(
                div()
                    .relative()
                    .w(px(READOUT_BOX.width as f32))
                    .h(px(READOUT_BOX.height as f32))
                    .children(readout),
            )
    }

    /// The zone map on its own. Hover it to light a zone.
    fn guides(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = theme(window, cx);
        let above = DropZone::Side(DockSide::Top);
        let available = DropZone::ALL
            .into_iter()
            .filter(|zone| !self.block_above || *zone != above)
            .collect();
        let (width, height) = GUIDES_BOX;
        let demo = cx.weak_entity();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child("Dock guides")
            .child(div().flex().child(
                button("block-above", "Block above", t, self.block_above).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.block_above = !this.block_above;
                        cx.notify();
                    },
                )),
            ))
            .child(
                div()
                    .id("guides")
                    .relative()
                    .w(px(width))
                    .h(px(height))
                    .child(
                        canvas(
                            move |bounds, _, cx| {
                                demo.update(cx, |demo, _| demo.guide_origin = bounds.origin)
                                    .ok();
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    )
                    .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                        let at = event.position - this.guide_origin;
                        let (x, y) = (f32::from(at.x) / width, f32::from(at.y) / height);
                        this.guide = drop_zone_at(&DropZone::ALL, x.into(), y.into());
                        cx.notify();
                    }))
                    .hover_listener_mode(gpui::HoverListenerMode::InputModalityIndependent)
                    .on_hover(cx.listener(|this, hovered, _, cx| {
                        if !hovered {
                            this.guide = None;
                            cx.notify();
                        }
                    }))
                    .child(dock_zone_guides(
                        self.guide,
                        available,
                        "Swap / Tab".into(),
                        size(px(width), px(height)),
                        window,
                        cx,
                    )),
            )
    }
}

fn tile(context: &TileContext, icons: bool, window: &Window, cx: &mut App) -> AnyElement {
    let t = theme(window, cx);
    let tint = color(&context.id);
    let grip = context.clone();
    let folded = context.collapsed.is_some();
    let title = match context.tabs {
        None => div()
            .flex_1()
            .min_w_0()
            .truncate()
            .child(context.id.clone())
            .into_any_element(),
        Some(_) => {
            let mut options = TabStripOptions::default();
            if icons {
                options.icon = Some(Rc::new(|id, _, _| {
                    let number = id.rsplit('-').next().unwrap_or(id);
                    div().child(format!("●{number}")).into_any_element()
                }));
            }
            context.tab_strip(options).into_any_element()
        }
    };
    let control = |name: &str, glyph: &'static str| {
        let id = SharedString::from(format!("{name}-{}", context.id));
        let label = format!("{name} {}", context.id);
        let selector = id.clone();
        no_drag(div().id(id))
            .debug_selector(move || selector.to_string())
            .role(Role::Button)
            .aria_label(label)
            .focusable()
            .tab_stop(true)
            .flex_none()
            .px_1()
            .cursor_pointer()
            .focus_visible(|style| style.underline())
            .child(glyph)
            .reveal_on_focus()
    };
    let (fold, remove) = (context.clone(), context.clone());
    div()
        .size_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded_lg()
        .border_1()
        .border_color(tint)
        .bg(t.surface)
        .child(
            div()
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .gap_1()
                .h(px(HEADER_PX as f32))
                .px_2()
                .cursor_grab()
                .bg(t.surface_2)
                .border_b_1()
                .border_color(tint)
                .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                    grip.start_move(event, window, cx);
                })
                .child(context.tab_target())
                .child(title)
                .child(
                    control("fold", if folded { "▸" } else { "▾" }).on_click(move |_, _, cx| {
                        let sides = [
                            DockSide::Left,
                            DockSide::Right,
                            DockSide::Top,
                            DockSide::Bottom,
                        ];
                        let edge = sides
                            .into_iter()
                            .find(|edge| fold.can_collapse(*edge, cx).is_ok());
                        fold.set_collapsed(edge.filter(|_| !folded), cx);
                    }),
                )
                .child(control("remove", "×").on_click(move |_, _, cx| remove.remove(cx))),
        )
        .when(!folded, |tile| {
            tile.child(div().p_2().text_xs().text_color(t.muted).child(format!(
                "{} × {} px",
                context.rect.width.round(),
                context.rect.height.round()
            )))
        })
        .into_any_element()
}

impl Render for TilingDemo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(window, cx);
        let push = self.workspace.read(cx).options().vertical_resize == VerticalResize::Push;
        let grows = self.workspace.read(cx).options().grow_height;
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap_3()
            .child(self.controls(window, cx))
            .child(div().text_xs().text_color(t.muted).child(
                "Drag a header to dock, swap or tab. Drag a gap to resize, and double-click it to \
                 equalize. Add tile, then Tab and Enter place it from the keyboard.",
            ))
            .child(
                div()
                    .flex_none()
                    .border_1()
                    .border_dashed()
                    .border_color(t.border)
                    .map(|frame| match push || grows {
                        true => frame.min_h(px(WORKSPACE_PX)),
                        false => frame.h(px(WORKSPACE_PX)),
                    })
                    .child(self.workspace.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_8()
                    .child(self.readout(window, cx))
                    .child(self.guides(window, cx)),
            )
    }
}
