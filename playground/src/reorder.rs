use cujuju_ui::{
    reorder::{Item, Layout, ReorderView},
    theme::theme,
};
use gpui::{AnyView, App, Context, Entity, ScrollHandle, Window, div, prelude::*, px};

struct Demo {
    list: Entity<ReorderView>,
    grid: Entity<ReorderView>,
    scroll: ScrollHandle,
}

pub fn demo(w: &mut Window, cx: &mut App) -> AnyView {
    let tasks =
        [
            ("Choose a route", None),
            (
                "Pack the camera",
                Some("Charge batteries and format memory cards."),
            ),
            ("Check the forecast", None),
            ("Meet at the trailhead", Some("North parking lot, 7 AM.")),
        ]
        .map(|(name, detail)| {
            Item::new(name, move |w, cx| {
                let t = theme(w, cx);
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .p_3()
                    .rounded_md()
                    .bg(t.surface)
                    .child(div().text_color(t.muted).child("⠿"))
                    .child(div().flex().flex_col().child(name).children(
                        detail.map(|text| div().text_sm().text_color(t.muted).child(text)),
                    ))
            })
        });
    let tiles = [
        "Lake", "Summit", "Forest", "Creek", "Ridge", "Meadow", "Falls", "Canyon",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, name)| {
        Item::new(name, move |w, cx| {
            let t = theme(w, cx);
            div()
                .flex()
                .items_center()
                .gap_3()
                .p_4()
                .rounded_md()
                .bg(t.surface_2)
                .child(
                    div()
                        .text_sm()
                        .text_color(t.accent)
                        .child(format!("{:02}", i + 1)),
                )
                .child(name)
        })
    });
    let list = cx.new(|cx| ReorderView::new(Layout::Vertical, tasks, w, cx));
    let grid = cx
        .new(|cx| ReorderView::new(Layout::Grid(3.try_into().unwrap()), tiles, w, cx).gap(px(8.)));
    cx.new(|cx| Demo {
        list,
        grid,
        scroll: crate::page_scroll(cx),
    })
    .into()
}

impl Render for Demo {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(w, cx);
        div().id("reorder-page").size_full().overflow_y_scroll().track_scroll(&self.scroll)
            .on_action(cx.listener(|_,_:&crate::Next,w,cx| w.focus_next(cx)))
            .on_action(cx.listener(|_,_:&crate::Previous,w,cx| w.focus_prev(cx)))
            .flex().flex_col().gap_3().p_8().bg(t.bg).text_color(t.text)
            .child(crate::heading("Reorder"))
            .child(div().text_sm().text_color(t.muted).child("Drag an item or focus it and press Alt + an arrow key. Press Escape to cancel a drag."))
            .child(div().mt_2().child("Trip checklist"))
            .child(div().flex_none().child(self.list.clone()))
            .child(div().mt_2().child("Photo sequence"))
            .child(div().flex_none().child(self.grid.clone()))
    }
}
