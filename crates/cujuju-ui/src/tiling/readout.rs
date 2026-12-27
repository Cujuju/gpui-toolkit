//! Shares and lengths of the split a divider drag changes.
use super::length;
use crate::theme::theme;
use cujuju_workspace::tiling::{LayoutHandle, SplitDir, TileNode, readout_tenths};
use gpui::{
    AnyElement, App, FontWeight, IntoElement, Pixels, Rgba, SharedString, Window, div, prelude::*,
    px,
};

/// Clearance between the divider and the readout's near edge.
const OFFSET_PX: f64 = 10.0;
const TENTHS_PER_PERCENT: f64 = 10.0;
/// Shortest and longest map along the split axis. Past the longest, cells too small for their
/// numbers widen and exact proportion gives way.
const ROW_MAP_PX: (f32, f32) = (150.0, 360.0);
const COLUMN_MAP_PX: (f32, f32) = (96.0, 240.0);
/// The map's size across the split axis.
const ROW_MAP_HEIGHT: Pixels = px(48.);
const COLUMN_MAP_WIDTH: Pixels = px(96.);
const CELL_GAP_PX: f32 = 3.0;
const MARK_PX: f32 = 2.0;
const SHARE_TEXT: Pixels = px(12.);
const DETAIL_TEXT: Pixels = px(10.);
const LABEL_PAD_X_PX: f32 = 5.0;
const LABEL_PAD_Y_PX: f32 = 2.0;
/// Two label lines at 1.2 line height.
const LABEL_HEIGHT_PX: f32 = 30.0;
const UNTRADED_OPACITY: f32 = 0.55;
const CELL_TINT: f32 = 0.3;

/// Which side of the divider the readout sits on.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReadoutSide {
    Before,
    After,
}

impl ReadoutSide {
    pub fn flipped(self) -> Self {
        match self {
            Self::Before => Self::After,
            Self::After => Self::Before,
        }
    }
}

pub struct Readout<'a> {
    pub handle: &'a LayoutHandle,
    pub shares: &'a [f64],
    pub side: ReadoutSide,
    pub aligned_with: Option<&'a str>,
    /// Tints a tile's cell.
    pub color: Option<&'a dyn Fn(&str) -> Rgba>,
    /// The workspace box the handle was laid out in.
    pub workspace: cujuju_workspace::tiling::TileSize,
}

fn text_width(text: &str, size: Pixels, weight: FontWeight, window: &Window) -> f32 {
    let mut style = window.text_style();
    style.font_weight = weight;
    let text: SharedString = text.to_owned().into();
    let run = style.to_run(text.len());
    let shaped = window.text_system().shape_line(text, size, &[run], None);
    f32::from(shaped.width)
}

/// Share first, pixels second, with the traded pair lit. Positioned in workspace pixels.
pub fn resize_readout(readout: &Readout, window: &Window, cx: &App) -> AnyElement {
    let theme = theme(window, cx);
    let handle = readout.handle;
    let row = handle.split.dir == SplitDir::Row;
    let lengths: Vec<f64> = handle
        .child_rects
        .iter()
        .map(|rect| rect.length(handle.split.dir))
        .collect();
    let labels: Vec<(String, String)> = readout_tenths(&handle.split, readout.shares)
        .into_iter()
        .zip(&lengths)
        .map(|(tenths, px)| match tenths {
            Some(tenths) => (
                format!("{:.1}%", f64::from(tenths) / TENTHS_PER_PERCENT),
                format!("{} px", px.round()),
            ),
            None => ("collapsed".into(), String::new()),
        })
        .collect();
    let needs: Vec<f32> = labels
        .iter()
        .map(|(share, detail)| {
            if row {
                let share = text_width(share, SHARE_TEXT, FontWeight::BOLD, window);
                let detail = text_width(detail, DETAIL_TEXT, FontWeight::NORMAL, window);
                share.max(detail).ceil() + LABEL_PAD_X_PX * 2.0
            } else {
                LABEL_HEIGHT_PX + LABEL_PAD_Y_PX * 2.0
            }
        })
        .collect();
    // The shortest map at which every proportional cell still holds its own numbers.
    let total: f64 = lengths.iter().sum();
    let fixed = CELL_GAP_PX * labels.len() as f32 + MARK_PX;
    let fit = needs
        .iter()
        .zip(&lengths)
        .filter(|(_, px)| **px > 0.0)
        .map(|(need, px)| need * (total / px) as f32)
        .fold(0.0, f32::max);
    let (shortest, longest) = if row { ROW_MAP_PX } else { COLUMN_MAP_PX };
    let map_px = px((fixed + fit).clamp(shortest, longest));

    let mut map = div().flex().gap(px(CELL_GAP_PX));
    map = if row {
        map.h(ROW_MAP_HEIGHT).min_w(map_px)
    } else {
        map.flex_col().w(COLUMN_MAP_WIDTH).min_h(map_px)
    };
    for (index, (share, detail)) in labels.into_iter().enumerate() {
        let color = match &handle.split.children[index] {
            TileNode::Split(_) => theme.muted,
            TileNode::Slot(slot) => readout
                .color
                .map_or(theme.accent, |color| color(slot.key())),
        };
        let traded = index == handle.a || index == handle.b;
        let need = px(needs[index]);
        let cell = div()
            .debug_selector(move || format!("readout-{index}"))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .flex_grow(lengths[index].max(0.0) as f32)
            .flex_basis(px(0.))
            .flex_shrink_0()
            .rounded_sm()
            .border_1()
            .border_color(color)
            .bg(color.opacity(CELL_TINT))
            .when(!traded, |cell| cell.opacity(UNTRADED_OPACITY))
            .whitespace_nowrap()
            .child(
                div()
                    .text_size(SHARE_TEXT)
                    .line_height(gpui::relative(1.2))
                    .font_weight(FontWeight::BOLD)
                    .child(share),
            )
            .child(
                div()
                    .text_size(DETAIL_TEXT)
                    .line_height(gpui::relative(1.2))
                    .text_color(theme.muted)
                    .child(detail),
            );
        map = map.child(if row {
            cell.min_w(need)
        } else {
            cell.min_h(need)
        });
        if index == handle.gap {
            let mark = div().flex_none().rounded_xs().bg(theme.accent);
            map = map.child(if row {
                mark.w(px(MARK_PX)).h_full()
            } else {
                mark.h(px(MARK_PX)).w_full()
            });
        }
    }
    let panel = div()
        .debug_selector(|| "resize-readout".into())
        .flex_none()
        .p_2()
        .rounded_lg()
        .border_1()
        .border_color(theme.muted)
        .bg(theme.surface)
        .shadow_lg()
        .text_color(theme.text)
        .text_size(DETAIL_TEXT)
        .whitespace_nowrap()
        .child(map)
        .child(
            div()
                .mt_1()
                .child(format!("{} px", handle.extent_px.round())),
        )
        .when_some(readout.aligned_with, |panel, name| {
            panel.child(
                div()
                    .text_color(theme.accent)
                    .child(format!("Aligned with {name}")),
            )
        })
        .child(
            div()
                .flex()
                .justify_between()
                .gap_2()
                .text_color(theme.muted)
                .child("Flip (Shift)")
                .child("Free drag (Ctrl)"),
        );
    let before = readout.side == ReadoutSide::Before;
    let pane = handle.child_rects[if before { handle.a } else { handle.b }];
    let rect = handle.rect;
    let host = div().absolute().flex().items_center().justify_center();
    let host = if row {
        let host = host.top(length(pane.y)).h(length(pane.height));
        if before {
            host.right(length(readout.workspace.width - rect.x + OFFSET_PX))
        } else {
            host.left(length(rect.x + rect.width + OFFSET_PX))
        }
    } else {
        let host = host.left(length(pane.x)).w(length(pane.width));
        if before {
            host.bottom(length(readout.workspace.height - rect.y + OFFSET_PX))
        } else {
            host.top(length(rect.y + rect.height + OFFSET_PX))
        }
    };
    host.child(panel).into_any_element()
}
