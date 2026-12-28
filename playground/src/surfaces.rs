use crate::{button, log::EventLog, page_scroll, setting};
use cujuju_core::settings::Setting;
use cujuju_ui::{
    alert_dialog::{AlertDialog, AlertDialogOptions, AlertDialogStyle, Confirm},
    context_menu::{
        ContextMenu, ContextMenuOptions, ContextMenuStyle, MenuButton, MenuEntry, MenuItem,
        MenuSlider, Submenu,
    },
    controls::{
        ButtonStyle, HoldShape, ScrollbarStyle, StrokePlacement, VerticalScrollbar,
        button as host_button, hold_indicator, pill_indicator,
    },
    glass::{
        GlassBackdrop, GlassStyle, MenuTintKnobs, can_request_window_blur, glass_menu, glass_panel,
        menu_tint_section, set_window_blur,
    },
    hooks::FocusScrollExt,
    modal::{ModalStyle, modal},
    popover::{Placement, PopoverState, anchored_popover, popover_anchor},
    slider::{SliderDrag, SliderStyle, slider},
    theme::theme,
    tooltip::{TooltipPlacement, TooltipStyle, kv_tooltip, text_tooltip},
};
use gpui::{
    AnyView, App, Bounds, Context, Div, Entity, FocusHandle, MouseButton, Pixels, Point,
    ScrollHandle, SharedString, StyleRefinement, TitlebarOptions, Window, WindowBounds,
    WindowOptions, div, prelude::*, px, size,
};
use serde::Serialize;
use std::time::Duration;

const CLEAR_HOLD: Duration = Duration::from_millis(900);
const SIMULATED_WORK: Duration = Duration::from_millis(1500);
const TINT_WIDTH: f32 = 300.;
const PANEL_WIDTH: f32 = 230.;
const PANEL_HEIGHT: f32 = 190.;
const NESTED_WIDTH: f32 = 180.;
const LIST_HEIGHT: f32 = 118.;
const MENU_AREA_HEIGHT: f32 = 84.;
const PANEL_ROWS: usize = 12;
const LIST_ROWS: usize = 10;
const DEFAULT_ZOOM: f32 = 100.;
const BLUR_WINDOW: (f32, f32) = (440., 330.);
const TITLEBAR_HEIGHT: f32 = 36.;

const PLACEMENTS: [(Placement, &str); 8] = [
    (Placement::BelowStart, "Below start"),
    (Placement::BelowEnd, "Below end"),
    (Placement::AboveStart, "Above start"),
    (Placement::AboveEnd, "Above end"),
    (Placement::RightStart, "Right start"),
    (Placement::RightEnd, "Right end"),
    (Placement::LeftStart, "Left start"),
    (Placement::LeftEnd, "Left end"),
];

pub fn demo(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| Surfaces::new(window, cx)).into()
}

struct Surfaces {
    scroll: ScrollHandle,
    clipped_scroll: ScrollHandle,
    saved_tint: Option<Setting<String>>,
    outer: Entity<PopoverState>,
    nested: Entity<PopoverState>,
    clipped: Entity<PopoverState>,
    dialog: Entity<AlertDialog>,
    shortcuts: bool,
    shortcuts_focus: FocusHandle,
    shortcuts_done: FocusHandle,
    shortcuts_scroll: ScrollHandle,
    menu: Entity<ContextMenu>,
    log: Entity<EventLog>,
    placement: usize,
    keep_open: bool,
    grid: bool,
    zoom: f32,
    preview_zoom: Option<f32>,
    /// The next failing deletion fails, and the one after that succeeds.
    fail: bool,
}

impl Surfaces {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let saved_tint = setting("menu-tint.json", &MenuTintKnobs::default().to_json());
        let knobs = saved_tint
            .as_ref()
            .and_then(|saved| MenuTintKnobs::from_json(saved.get()));
        if let Some(knobs) = knobs {
            GlassStyle {
                knobs,
                ..GlassStyle::current(cx)
            }
            .apply(cx);
        }
        Self {
            scroll: page_scroll(cx),
            clipped_scroll: ScrollHandle::new(),
            saved_tint,
            outer: cx.new(|cx| PopoverState::new(window, cx)),
            nested: cx.new(|cx| PopoverState::new(window, cx)),
            clipped: cx.new(|cx| PopoverState::new(window, cx)),
            shortcuts: false,
            shortcuts_focus: cx.focus_handle(),
            shortcuts_done: cx.focus_handle().tab_stop(true),
            shortcuts_scroll: ScrollHandle::new(),
            dialog: cx.new(|cx| AlertDialog::new(window, cx)),
            menu: cx.new(|cx| ContextMenu::new(window, cx)),
            log: cx.new(|_| EventLog::default()),
            placement: 0,
            keep_open: false,
            grid: true,
            zoom: DEFAULT_ZOOM,
            preview_zoom: None,
            fail: true,
        }
    }

    fn record(&self, name: &'static str, value: impl Serialize, cx: &mut Context<Self>) {
        self.log.update(cx, |log, cx| log.record(name, value, cx));
    }

    fn confirm(&mut self, failing: bool, window: &mut Window, cx: &mut Context<Self>) {
        // The page owns the dialog, so callbacks stored in the dialog must not own the page.
        let this = cx.weak_entity();
        self.fail = failing;
        let closed = this.clone();
        let options = AlertDialogOptions::new("Delete this layout?")
            .dismiss_on_backdrop(true)
            .with_style(AlertDialogStyle {
                panel: StyleRefinement::default().rounded(px(12.)).p(px(20.)),
                title: StyleRefinement::default().text_center(),
                confirm_hover: StyleRefinement::default().opacity(0.85),
                cancel_hover: StyleRefinement::default().opacity(0.85),
                ..Default::default()
            })
            .description("The saved layout is removed from this device. You cannot undo this.")
            .confirm_label("Delete")
            .destructive()
            .on_confirm(move |_, cx| {
                let fail = this
                    .update(cx, |this, cx| {
                        this.record("dialog", "confirming", cx);
                        std::mem::take(&mut this.fail)
                    })
                    .unwrap_or_default();
                let timer = cx.background_executor().timer(SIMULATED_WORK);
                Confirm::Pending(cx.spawn(async move |_| {
                    timer.await;
                    if fail {
                        Err("The layout is in use. Try again.".into())
                    } else {
                        Ok(())
                    }
                }))
            })
            .on_close(move |_, cx| {
                closed
                    .update(cx, |this, cx| this.record("dialog", "closed", cx))
                    .ok();
            });
        self.dialog
            .update(cx, |dialog, cx| dialog.open(options, window, cx));
    }

    fn open_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let options = self.menu_options(cx);
        self.menu
            .update(cx, |menu, cx| menu.open(at, options, window, cx));
    }

    fn menu_options(&self, cx: &mut Context<Self>) -> ContextMenuOptions {
        let this = cx.weak_entity();
        let act = {
            let this = this.clone();
            move |name: &'static str| {
                let this = this.clone();
                move |_: &mut Window, cx: &mut App| {
                    this.update(cx, |this, cx| this.record("menu", name, cx))
                        .ok();
                }
            }
        };
        let item = |name: &'static str| MenuItem::new(name, act(name));
        let symbols = ["AAPL", "AMZN", "GOOG", "META", "MSFT", "NVDA", "TSLA"];
        let (grid, toggle) = (this.clone(), this.clone());
        let (zoom, set_zoom) = (this.clone(), this.clone());
        ContextMenuOptions::new([
            item("Copy").shortcut("Ctrl+C").into(),
            item("Paste")
                .disabled(true)
                .disabled_reason("The clipboard is empty")
                .into(),
            MenuEntry::Divider,
            MenuItem::new("Show grid", move |_, cx| {
                toggle
                    .update(cx, |this, cx| {
                        this.grid = !this.grid;
                        this.record("grid", this.grid, cx);
                    })
                    .ok();
            })
            .checked(move |cx| grid.upgrade().is_some_and(|this| this.read(cx).grid))
            .keep_open()
            .into(),
            MenuSlider::new(
                "Zoom",
                50. ..=200.,
                move |cx| {
                    zoom.upgrade()
                        .map_or(DEFAULT_ZOOM, |this| this.read(cx).zoom)
                },
                move |value, _, cx| {
                    set_zoom
                        .update(cx, |this, cx| {
                            this.zoom = value;
                            this.record("zoom", value, cx);
                        })
                        .ok();
                },
            )
            .step(5.)
            .unit("%")
            .into(),
            MenuEntry::Buttons(vec![
                MenuButton::new("Left", act("Align left")),
                MenuButton::new("Center", act("Align center")),
                MenuButton::new("Right", act("Align right")),
            ]),
            Submenu::new("Compare with", symbols.map(|symbol| item(symbol).into()))
                .searchable()
                .into(),
            Submenu::new(
                "Export",
                [
                    item("Image").into(),
                    Submenu::new("Table", [item("CSV").into(), item("JSON").into()]).into(),
                ],
            )
            .into(),
            MenuEntry::Divider,
            item("Hold to clear guides")
                .hold_to_confirm(CLEAR_HOLD)
                .hold_indicator(|progress| {
                    hold_indicator(progress, gpui::rgb(0xff6e6e))
                        .shape(HoldShape::Rect)
                        .parent_border(0., 0.)
                        .stroke_width(2.)
                        .start_at_corner()
                        .placement(StrokePlacement::Center, 0.)
                })
                .into(),
            MenuItem::new("Delete…", move |window, cx| {
                this.update(cx, |this, cx| this.confirm(false, window, cx))
                    .ok();
            })
            .danger()
            .into(),
        ])
        .cancel_pointer_on_keydown()
        .cycle_tab()
        .focus_first()
        .scroll_panel()
        .occlude_backdrop()
        .round_offset()
        .with_style(ContextMenuStyle {
            panel: StyleRefinement::default().p(px(4.)).rounded(px(12.)),
            row: StyleRefinement::default()
                .rounded(px(6.))
                .px(px(10.))
                .py(px(7.)),
            ..Default::default()
        })
    }

    fn popover(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = theme(window, cx);
        let (placement, name) = PLACEMENTS[self.placement];
        let toggle = |state: &Entity<PopoverState>| {
            let state = state.clone();
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                state.update(cx, |state, cx| state.toggle(window, cx));
            }
        };
        let nested = glass_menu("nested")
            .title("Nested")
            .child(row("Escape closes only this panel."));
        let close = self.outer.clone();
        let panel = glass_menu("outer")
            .title("Watchlist")
            .header_action(popover_anchor(
                &self.nested,
                button("open-nested", "More", t, false).on_click(toggle(&self.nested)),
            ))
            .on_close(move |window, cx| close.update(cx, |state, cx| state.close(window, cx)))
            .children((1..=PANEL_ROWS).map(|index| row(format!("Row {index}"))))
            .child(
                anchored_popover(&self.nested, div().w(px(NESTED_WIDTH)).child(nested))
                    .placement(Placement::RightStart)
                    .aria_label("Nested"),
            );
        let (keep, log) = (self.keep_open, self.log.clone());
        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(popover_anchor(
                &self.outer,
                button("open-popover", "Open popover", t, false).on_click(toggle(&self.outer)),
            ))
            .child(
                anchored_popover(
                    &self.outer,
                    div()
                        .debug_selector(|| "outer-panel".into())
                        .w(px(PANEL_WIDTH))
                        .h(px(PANEL_HEIGHT))
                        .flex()
                        .flex_col()
                        .child(panel),
                )
                .placement(placement)
                .aria_label("Watchlist")
                .veto_dismiss(move |_, _, _| keep)
                .on_dismiss(move |reason, _, cx| {
                    log.update(cx, |log, cx| {
                        log.record("popover", format!("{reason:?}"), cx)
                    });
                }),
            )
            .child(
                button("placement", name, t, false).on_click(cx.listener(|this, _, _, cx| {
                    this.placement = (this.placement + 1) % PLACEMENTS.len();
                    cx.notify();
                })),
            )
            .child(
                button("keep-open", "Block dismissal", t, self.keep_open)
                    .aria_toggled(self.keep_open.into())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.keep_open = !this.keep_open;
                        cx.notify();
                    })),
            )
    }

    fn shortcuts(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = theme(window, cx);
        let close = cx.weak_entity();
        let keys = [
            ("Move focus", "Tab"),
            ("Move back", "Shift + Tab"),
            ("Activate", "Enter"),
            ("Toggle", "Space"),
            ("Dismiss", "Escape"),
            ("Next option", "↓"),
            ("Previous option", "↑"),
            ("First option", "Home"),
            ("Last option", "End"),
            ("Open submenu", "→"),
            ("Close submenu", "←"),
        ];
        let list = VerticalScrollbar::new(&self.shortcuts_scroll)
            .with_style(ScrollbarStyle {
                thumb: StyleRefinement::default().bg(t.accent),
                ..Default::default()
            })
            .wrap(
                "keys",
                div().h(px(PANEL_HEIGHT)),
                div()
                    .id("bindings")
                    .size_full()
                    .children(keys.into_iter().map(|(action, key)| {
                        div()
                            .flex()
                            .justify_between()
                            .p_2()
                            .text_sm()
                            .child(action)
                            .child(div().text_color(t.muted).child(key))
                    })),
            );
        let frame = div()
            .id("shortcut-frame")
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .child("Keyboard shortcuts")
            .child(list)
            .child(
                button("done", "Done", t, true)
                    .track_focus(&self.shortcuts_done)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.shortcuts = false;
                        cx.notify();
                    })),
            );
        modal(
            "shortcut-modal",
            "Keyboard shortcuts",
            frame,
            &self.shortcuts_focus,
            &self.shortcuts_done,
            move |_, cx| {
                close
                    .update(cx, |this, cx| {
                        this.shortcuts = false;
                        cx.notify();
                    })
                    .ok();
            },
        )
        .with_style(ModalStyle {
            frame: StyleRefinement::default()
                .w(px(TINT_WIDTH))
                .rounded_lg()
                .shadow_lg()
                .bg(t.surface)
                .text_color(t.text),
            ..Default::default()
        })
    }

    fn tooltips(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = theme(window, cx);
        let quote = [("Bid", "101.20"), ("Ask", "101.40"), ("Volume", "18,204")];
        let chip = |label: &'static str| {
            div()
                .px_2()
                .py_1()
                .rounded_md()
                .border_1()
                .border_color(t.border)
                .text_xs()
                .child(label)
        };
        let sample = |id: &'static str, label: &'static str| {
            kv_tooltip(id, quote, chip(label))
                .with_style(TooltipStyle {
                    panel: StyleRefinement::default()
                        .rounded(px(8.))
                        .bg(t.surface_2)
                        .border_color(t.border),
                    key: StyleRefinement::default().text_color(t.muted),
                    value: StyleRefinement::default().text_color(t.text),
                    ..Default::default()
                })
                .aria_label(label)
                .focusable()
        };
        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(sample("tip-cursor", "Follows the pointer"))
            .child(sample("tip-above", "Above").placement(TooltipPlacement::AboveStart))
            .child(
                sample("tip-interactive", "Can be entered")
                    .placement(TooltipPlacement::BelowStart)
                    .interactive()
                    .extra(move |_, _| {
                        div()
                            .pt_1()
                            .text_xs()
                            .text_color(t.accent)
                            .child("Move the pointer here")
                            .into_any_element()
                    }),
            )
    }

    fn clipped(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(window, cx);
        let state = self.clipped.clone();
        let trigger = button("open-clipped", "Open from a clipped list", t, false)
            .on_click(move |_, window, cx| state.update(cx, |state, cx| state.toggle(window, cx)));
        div()
            .id("clipped-list")
            .debug_selector(|| "clipped-list".into())
            .h(px(LIST_HEIGHT))
            .overflow_y_scroll()
            .track_scroll(&self.clipped_scroll)
            .rounded_md()
            .border_1()
            .border_color(t.border)
            .p_2()
            .child(div().flex().child(popover_anchor(&self.clipped, trigger)))
            .child(
                anchored_popover(
                    &self.clipped,
                    glass_menu("clipped-panel")
                        .title("Outside the list")
                        .child(row("Hides while its button is scrolled away.")),
                )
                .aria_label("Outside the list"),
            )
            .children((1..=LIST_ROWS).map(|index| {
                let label = format!("Row {index}");
                kv_tooltip(
                    ("tip-row", index),
                    [("Row", index.to_string()), ("State", "Ready".to_owned())],
                    div()
                        .debug_selector(move || format!("tip-row-{index}"))
                        .py_1()
                        .child(label.clone()),
                )
                .aria_label(label)
                .focusable()
                .hide_on_scroll()
            }))
            .follow_focus(&self.clipped_scroll)
    }
}

fn row(text: impl Into<SharedString>) -> Div {
    div().px_3().py_1().text_xs().child(text.into())
}

impl Render for Surfaces {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(window, cx);
        let this = cx.entity().downgrade();
        let anchor = std::rc::Rc::new(std::cell::Cell::new(Bounds::default()));
        let measured = anchor.clone();
        let page = cx.weak_entity();
        let preview = page.clone();
        let shown_zoom = self.preview_zoom.unwrap_or(self.zoom);
        let zoom = slider(
            "preview-zoom",
            "Preview zoom",
            shown_zoom,
            50. ..=200.,
            move |zoom, _, cx| {
                page.update(cx, |page, cx| {
                    page.zoom = zoom;
                    page.record("zoom", zoom, cx);
                })
                .ok();
            },
        )
        .step(5.)
        .on_drag(move |event, _, cx| {
            preview
                .update(cx, |page, cx| {
                    page.preview_zoom = match event {
                        SliderDrag::Preview(value) => Some(value),
                        SliderDrag::Commit(value) => {
                            page.zoom = value;
                            page.record("zoom", value, cx);
                            None
                        }
                        SliderDrag::Cancel => None,
                    };
                    cx.notify();
                })
                .ok();
        })
        .value_text(format!("{shown_zoom} percent"))
        .with_style(SliderStyle {
            inset_track: true,
            focus_visible: Some(t.border.into()),
            height: px(24.),
            thumb_size: px(16.),
            ..Default::default()
        });
        let card = move |title: &'static str, help: &'static str| {
            div()
                .flex_none()
                .flex()
                .flex_col()
                .gap_2()
                .p_4()
                .rounded_md()
                .border_1()
                .border_color(t.border)
                .bg(t.surface)
                .child(title)
                .child(div().text_xs().text_color(t.muted).child(help))
        };
        let tint = menu_tint_section(move |knobs, _, cx| {
            this.update(cx, |this, _| {
                if let Some(saved) = &mut this.saved_tint {
                    let _ = saved.set(knobs.to_json());
                }
            })
            .ok();
        });
        let left = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                card(
                    "Popovers",
                    "Escape or an outside press closes the front panel.",
                )
                .child(self.popover(window, cx))
                .child(self.clipped(window, cx)),
            )
            .child(
                card("Context menu", "Right-click the area, or use the button.").child(
                    div()
                        .id("menu-area")
                        .debug_selector(|| "menu-area".into())
                        .h(px(MENU_AREA_HEIGHT))
                        .rounded_md()
                        .border_1()
                        .border_dashed()
                        .border_color(t.border)
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap_3()
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                                this.open_menu(event.position, window, cx);
                            }),
                        )
                        .child(
                            div()
                                .on_children_prepainted(move |children, _, _| {
                                    measured.set(children[0])
                                })
                                .child(button("open-menu", "Open menu", t, false).on_click(
                                    cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                                        let options = this.menu_options(cx);
                                        this.menu.update(cx, |menu, cx| {
                                            menu.open_anchored(
                                                anchor.get(),
                                                Placement::BelowStart,
                                                options,
                                                window,
                                                cx,
                                            )
                                        });
                                    }),
                                )),
                        )
                        .child(div().w(px(110.)).child(zoom))
                        .child(format!("Zoom {shown_zoom}%"))
                        .child(
                            div()
                                .id("grid-switch")
                                .role(gpui::Role::Switch)
                                .aria_label("Grid")
                                .aria_toggled(self.grid.into())
                                .tab_index(0)
                                .focus_visible(move |s| s.bg(t.surface_2))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child("Grid")
                                .child(
                                    pill_indicator("grid-indicator", self.grid)
                                        .animate_track()
                                        .shadow(vec![
                                            gpui::BoxShadow::new(px(0.), px(0.), t.border.into())
                                                .spread_radius(px(1.))
                                                .inset(),
                                        ]),
                                )
                                .on_click(cx.listener(|page, _, _, cx| {
                                    page.grid = !page.grid;
                                    page.record("grid", page.grid, cx);
                                    cx.notify();
                                })),
                        ),
                ),
            )
            .child(
                card(
                    "Dialogs",
                    "Delete asks for confirmation. Shortcuts opens a scrollable dialog.",
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            button("delete", "Delete", t, false)
                                .tooltip(text_tooltip(
                                    "Asks before deleting",
                                    StyleRefinement::default()
                                        .bg(t.surface)
                                        .rounded(px(5.))
                                        .py(px(5.)),
                                ))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.confirm(false, window, cx);
                                })),
                        )
                        .child(button("delete-fails", "Fail once", t, false).on_click(
                            cx.listener(|this, _, window, cx| this.confirm(true, window, cx)),
                        ))
                        .child(
                            host_button("shortcuts", "Shortcuts")
                                .with_style(ButtonStyle {
                                    base: StyleRefinement::default()
                                        .rounded_md()
                                        .py_1()
                                        .px_2()
                                        .border_1()
                                        .border_color(t.border)
                                        .bg(t.surface_2)
                                        .text_color(t.text)
                                        .text_xs(),
                                    hover: StyleRefinement::default().bg(t.border),
                                    focus_visible: StyleRefinement::default()
                                        .border_color(t.accent)
                                        .underline(),
                                    ..Default::default()
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.shortcuts = true;
                                    this.shortcuts_scroll.set_offset(Point::default());
                                    cx.notify();
                                }))
                                .into_div()
                                .child("Shortcuts"),
                        ),
                ),
            )
            .child(
                card(
                    "Tooltips",
                    "Hover, or move focus to the first one with Tab.",
                )
                .child(self.tooltips(window, cx)),
            );
        let right = div()
            .flex_none()
            .w(px(TINT_WIDTH))
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .p_4()
                    .rounded_md()
                    .border_1()
                    .border_color(t.border)
                    .bg(t.surface)
                    .child(tint),
            )
            .child(
                card(
                    "Window blur",
                    "GPUI blurs the desktop behind a whole window.",
                )
                .child(
                    div().flex().child(
                        button("open-blur", "Open blurred window", t, false)
                            .on_click(|_, _, cx| open_blur_window(cx)),
                    ),
                ),
            );
        div()
            .size_full()
            .child(
                div()
                    .id("surfaces")
                    .debug_selector(|| "surfaces".into())
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .flex()
                    .flex_col()
                    .gap_4()
                    .p_6()
                    .child(crate::heading("Surfaces").flex_none())
                    .child(div().flex_none().flex().gap_4().child(left).child(right))
                    .child(self.log.clone())
                    .follow_focus(&self.scroll),
            )
            .child(self.menu.clone())
            .child(self.dialog.clone())
            .when(self.shortcuts, |page| {
                page.child(self.shortcuts(window, cx))
            })
    }
}

/// A window whose surfaces let the blurred desktop through.
struct BlurWindow {
    focus: FocusHandle,
    backdrop: GlassBackdrop,
}

impl BlurWindow {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            focus,
            backdrop: set_window_blur(true, window),
        }
    }
}

fn open_blur_window(cx: &mut App) {
    let (width, height) = BLUR_WINDOW;
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    cujuju_ui::open_window(
        cx,
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Glass window".into()),
                appears_transparent: true,
                ..Default::default()
            }),
            ..Default::default()
        },
        |window, cx| cx.new(|cx| BlurWindow::new(window, cx)),
    )
    .detach_and_log_err(cx);
}

impl Render for BlurWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(window, cx);
        let blurred = self.backdrop == GlassBackdrop::WindowBlur;
        let status = match (blurred, can_request_window_blur()) {
            (true, _) => "Blur is requested. If the desktop looks sharp, turn it off.",
            (false, true) => "Blur is off, so surfaces are solid.",
            (false, false) => "Blur is unavailable here, so surfaces are solid.",
        };
        cujuju_ui::hooks::track_held_space(glass_panel(self.backdrop, window, cx))
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &crate::Next, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &crate::Previous, window, cx| window.focus_prev(cx)))
            .size_full()
            .flex()
            .flex_col()
            .gap_4()
            .p_4()
            .pt(px(TITLEBAR_HEIGHT))
            .child(
                cujuju_ui::title_bar::drag_area()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .h(px(TITLEBAR_HEIGHT)),
            )
            .text_sm()
            .child(status)
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        button("blur", "Blur", t, blurred)
                            .aria_toggled(blurred.into())
                            .on_click(cx.listener(|this, _, window, cx| {
                                let on = this.backdrop == GlassBackdrop::WindowBlur;
                                this.backdrop = set_window_blur(!on, window);
                                cx.notify();
                            })),
                    )
                    .child(
                        button("close-window", "Close", t, false)
                            .on_click(|_, window, _| window.remove_window()),
                    ),
            )
            .child(
                glass_menu("window-menu")
                    .title("Menu tint over the desktop")
                    .backdrop(self.backdrop)
                    .children(
                        ["Opacity follows the tint settings.", "Text stays readable."].map(row),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{AnyWindowHandle, Modifiers, TestAppContext, VisualTestContext};

    fn click(cx: &mut VisualTestContext, selector: &'static str) {
        let center = cx.debug_bounds(selector).unwrap().center();
        cx.simulate_click(center, Modifiers::none());
        cx.run_until_parked_with_frame();
    }

    fn press(cx: &mut VisualTestContext, key: &'static str) {
        cx.simulate_keystrokes(key);
        cx.run_until_parked_with_frame();
    }

    fn focused_a11y_label(cx: &mut VisualTestContext) -> Option<String> {
        cx.simulate_accessibility_activation();
        cx.update(|w, _| w.refresh());
        cx.run_until_parked_with_frame();
        let json = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .expect("accessibility is active");
        let tree: serde_json::Value = serde_json::from_str(&json).expect("valid a11y JSON");
        let focus_id = tree.get("gpui_focus")?.as_str()?;
        tree.get("nodes")?
            .get(focus_id)?
            .get("aria")?
            .get("label")?
            .as_str()
            .map(ToOwned::to_owned)
    }

    fn open_glass_window(
        cx: &mut TestAppContext,
    ) -> (AnyWindowHandle, AnyWindowHandle, VisualTestContext) {
        cx.update(crate::bind_keys);
        let (_, ref mut main_cx) = cx.add_window_view(Surfaces::new);
        let main_window = main_cx.window_handle();
        main_cx.run_until_parked_with_frame();
        click(main_cx, "open-blur");
        cx.run_until_parked_with_frame();
        let glass_window = cx
            .windows()
            .into_iter()
            .find(|handle| *handle != main_window)
            .expect("Glass window opened");
        let mut glass_cx = VisualTestContext::from_window(glass_window, cx);
        glass_cx.update(|window, _| window.activate_window());
        glass_cx.run_until_parked_with_frame();
        (main_window, glass_window, glass_cx)
    }

    #[gpui::test]
    fn overlays_escape_the_clipped_page_and_close_in_order(cx: &mut TestAppContext) {
        cx.update(crate::bind_keys);
        let (page, ref mut cx) = cx.add_window_view(Surfaces::new);
        cx.run_until_parked_with_frame();
        let (outer, nested) = page.read_with(cx, |s, _| (s.outer.clone(), s.nested.clone()));
        let open = |state: &Entity<PopoverState>, cx: &mut VisualTestContext| {
            state.read_with(cx, |state, _| state.is_open())
        };
        click(cx, "open-popover");
        click(cx, "open-nested");
        assert!(open(&outer, cx) && open(&nested, cx));
        cx.simulate_keystrokes("escape");
        assert!(open(&outer, cx) && !open(&nested, cx));
        cx.simulate_keystrokes("escape");
        assert!(!open(&outer, cx));
    }

    #[gpui::test]
    fn every_sample_tooltip_shows_from_the_keyboard(cx: &mut TestAppContext) {
        const SAMPLES: usize = 3;
        const EXPECTED: usize = LIST_ROWS + SAMPLES;
        const TAB_STOPS: usize = 50;

        struct Host {
            focus: FocusHandle,
            page: Entity<Surfaces>,
        }
        impl Render for Host {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                div()
                    .track_focus(&self.focus)
                    .size_full()
                    .on_action(cx.listener(|_, _: &crate::Next, w, cx| w.focus_next(cx)))
                    .on_action(cx.listener(|_, _: &crate::Previous, w, cx| w.focus_prev(cx)))
                    .child(self.page.clone())
            }
        }

        cx.update(crate::bind_keys);
        let (_, ref mut cx) = cx.add_window_view(|window, cx| {
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            Host {
                focus,
                page: cx.new(|cx| Surfaces::new(window, cx)),
            }
        });
        cx.update(|window, _| window.activate_window());
        cx.simulate_resize(gpui::size(px(1008.), px(500.)));
        cx.run_until_parked_with_frame();

        // Clipped row 10 starts outside its nested scroll list before Tab.
        let list_before = cx.debug_bounds("clipped-list").unwrap();
        let row10_before = cx.debug_bounds("tip-row-10").unwrap();
        assert!(row10_before.bottom() > list_before.bottom());

        let mut triggers = Vec::new();
        let mut saw_row10_visible = false;
        let mut first_stop = None;
        for _ in 0..TAB_STOPS {
            cx.simulate_keystrokes("tab");
            cx.run_until_parked_with_frame();
            let focused = cx.update(|w, cx| w.focused(cx).map(|f| f.downgrade()));
            if first_stop.is_none() {
                first_stop = focused.clone();
            } else if focused == first_stop {
                break;
            }
            if let Some(panel) = cx.debug_bounds("kv-tooltip-panel") {
                assert!(
                    panel.bottom() <= px(500.) && panel.top() >= px(0.),
                    "tooltip panel outside 500pt window: {panel:?}"
                );
                if let Some(focus) = focused
                    && !triggers.contains(&focus)
                {
                    triggers.push(focus);
                }
                let list = cx.debug_bounds("clipped-list").unwrap();
                let row10 = cx.debug_bounds("tip-row-10").unwrap();
                if row10.top() >= list.top() && row10.bottom() <= list.bottom() {
                    saw_row10_visible = true;
                }
            }
        }
        assert!(saw_row10_visible, "row 10 never scrolled into clipped-list");
        assert_eq!(triggers.len(), EXPECTED);
    }

    #[gpui::test]
    fn plain_tooltip_triggers_expose_visible_names_and_descriptions(cx: &mut TestAppContext) {
        const QUOTE: &str = "Bid: 101.20. Ask: 101.40. Volume: 18,204";
        cx.update(crate::bind_keys);
        let (_, ref mut cx) = cx.add_window_view(Surfaces::new);
        cx.simulate_accessibility_activation();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked_with_frame();
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
        let triggers: Vec<(Option<&str>, Option<&str>)> = tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .filter_map(|node| {
                let aria = &node["aria"];
                (aria["role"].as_str() == Some("Section"))
                    .then_some((aria["label"].as_str(), aria["description"].as_str()))
            })
            .collect();

        for label in ["Follows the pointer", "Above", "Can be entered"] {
            assert!(
                triggers.contains(&(Some(label), Some(QUOTE))),
                "missing sample trigger {label:?} in {triggers:?}"
            );
        }
        for index in 1..=LIST_ROWS {
            let label = format!("Row {index}");
            let description = format!("Row: {index}. State: Ready");
            assert!(
                triggers.contains(&(Some(label.as_str()), Some(description.as_str()))),
                "missing clipped row {label:?} in {triggers:?}"
            );
        }
    }

    #[gpui::test]
    fn a_page_removed_with_its_overlays_open_is_freed(cx: &mut TestAppContext) {
        struct Host(Option<Entity<Surfaces>>);
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().size_full().children(self.0.clone())
            }
        }
        cx.update(crate::bind_keys);
        let (host, ref mut cx) =
            cx.add_window_view(|window, cx| Host(Some(cx.new(|cx| Surfaces::new(window, cx)))));
        cx.run_until_parked_with_frame();
        let page = host.read_with(cx, |host, _| host.0.clone().unwrap().downgrade());
        click(cx, "open-popover");
        cx.update(|window, cx| {
            page.update(cx, |page, cx| {
                page.open_menu(Point::default(), window, cx);
                page.confirm(false, window, cx);
            })
            .unwrap()
        });
        cx.run_until_parked_with_frame();
        host.update(cx, |host, cx| {
            host.0 = None;
            cx.notify();
        });
        cx.run_until_parked_with_frame();
        // GPUI keeps the last frame's listeners until the frame after it.
        cx.update(|window, _| window.refresh());
        cx.run_until_parked_with_frame();
        assert!(page.upgrade().is_none());
    }

    #[gpui::test]
    fn failed_deletion_can_be_retried(cx: &mut TestAppContext) {
        cx.update(crate::bind_keys);
        let (page, ref mut cx) = cx.add_window_view(Surfaces::new);
        let dialog = page.read_with(cx, |s, _| s.dialog.clone());
        cx.run_until_parked_with_frame();
        cx.update(|window, cx| page.update(cx, |s, cx| s.confirm(true, window, cx)));
        cx.run_until_parked_with_frame();
        for still_open in [true, false] {
            click(cx, "alert-dialog-confirm");
            assert!(dialog.read_with(cx, |d, _| d.is_pending()));
            cx.advance_clock(SIMULATED_WORK);
            cx.run_until_parked_with_frame();
            assert_eq!(dialog.read_with(cx, |d, _| d.is_open()), still_open);
        }
    }

    #[gpui::test]
    fn glass_window_supports_tab_traversal_and_keyboard_activation(cx: &mut TestAppContext) {
        let (main_window, glass_window, mut glass_cx) = open_glass_window(cx);
        let blur_window = glass_window
            .downcast::<BlurWindow>()
            .expect("Glass window root is BlurWindow");
        let backdrop = |cx: &mut VisualTestContext| {
            blur_window
                .read_with(cx, |window, _| window.backdrop)
                .expect("Glass window is open")
        };
        let initial = if can_request_window_blur() {
            GlassBackdrop::WindowBlur
        } else {
            GlassBackdrop::Opaque
        };
        assert_eq!(backdrop(&mut glass_cx), initial);

        glass_cx.simulate_keystrokes("tab");
        glass_cx.run_until_parked_with_frame();
        assert_eq!(focused_a11y_label(&mut glass_cx).as_deref(), Some("Blur"));

        press(&mut glass_cx, "space");
        assert_eq!(backdrop(&mut glass_cx), GlassBackdrop::Opaque);

        glass_cx.simulate_keystrokes("tab");
        glass_cx.run_until_parked_with_frame();
        assert_eq!(focused_a11y_label(&mut glass_cx).as_deref(), Some("Close"));

        glass_cx.simulate_keystrokes("shift-tab");
        glass_cx.run_until_parked_with_frame();
        assert_eq!(focused_a11y_label(&mut glass_cx).as_deref(), Some("Blur"));

        press(&mut glass_cx, "enter");
        assert_eq!(backdrop(&mut glass_cx), initial);

        glass_cx.simulate_keystrokes("tab");
        glass_cx.run_until_parked_with_frame();
        assert_eq!(focused_a11y_label(&mut glass_cx).as_deref(), Some("Close"));

        press(&mut glass_cx, "space");
        assert_eq!(cx.windows(), vec![main_window]);
    }

    #[gpui::test]
    fn glass_window_close_activates_with_enter(cx: &mut TestAppContext) {
        let (main_window, _, mut glass_cx) = open_glass_window(cx);
        glass_cx.simulate_keystrokes("shift-tab");
        glass_cx.run_until_parked_with_frame();
        assert_eq!(focused_a11y_label(&mut glass_cx).as_deref(), Some("Close"));

        press(&mut glass_cx, "enter");
        assert_eq!(cx.windows(), vec![main_window]);
    }
}
