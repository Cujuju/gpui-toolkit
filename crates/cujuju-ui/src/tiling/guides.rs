//! The zone map a dock drag paints over its target.
use crate::theme::theme;
use cujuju_workspace::tiling::{DOCK_EDGE_SHARE, DockSide, DropZone};
use gpui::{
    App, Bounds, Div, FontWeight, IntoElement, PathBuilder, Pixels, Point, SharedString, Size,
    Window, canvas, div, point, prelude::*, px, relative,
};

const SURFACE_OPACITY: f32 = 0.42;
const LINE_OPACITY: f32 = 0.6;
const ACTIVE_OPACITY: f32 = 0.24;
const BLOCKED_OPACITY: f32 = 0.55;
const LINE: Pixels = px(1.);
const ACTIVE_LINE: Pixels = px(2.);
const BLOCKED_DASH: [Pixels; 2] = [px(4.), px(3.)];
const LABEL_SIZE: Pixels = px(11.);
/// Below these sizes labels drop their text, then their padding.
const ICON_ONLY: Size<Pixels> = Size {
    width: px(240.),
    height: px(100.),
};
const BARE_ICON: Size<Pixels> = Size {
    width: px(92.),
    height: px(80.),
};
/// Icons also shrink with the smallest tiles.
const ICON: Size<Pixels> = Size {
    width: px(15.),
    height: px(12.),
};
const ICON_MAX_SHARE: f32 = 0.24;

/// Corners of a zone as fractions of the tile: a band along each edge and the center between.
fn corners(zone: DropZone) -> [(f32, f32); 4] {
    let near = DOCK_EDGE_SHARE as f32;
    let far = 1.0 - near;
    match zone {
        DropZone::Side(DockSide::Left) => [(0., 0.), (near, near), (near, far), (0., 1.)],
        DropZone::Side(DockSide::Right) => [(1., 0.), (far, near), (far, far), (1., 1.)],
        DropZone::Side(DockSide::Top) => [(0., 0.), (1., 0.), (far, near), (near, near)],
        DropZone::Side(DockSide::Bottom) => [(0., 1.), (near, far), (far, far), (1., 1.)],
        DropZone::Center => [(near, near), (far, near), (far, far), (near, far)],
    }
}

fn label_center(zone: DropZone) -> (f32, f32) {
    let near = DOCK_EDGE_SHARE as f32 / 2.0;
    match zone {
        DropZone::Side(DockSide::Left) => (near, 0.5),
        DropZone::Side(DockSide::Right) => (1.0 - near, 0.5),
        DropZone::Side(DockSide::Top) => (0.5, near),
        DropZone::Side(DockSide::Bottom) => (0.5, 1.0 - near),
        DropZone::Center => (0.5, 0.5),
    }
}

fn polygon(zone: DropZone, bounds: Bounds<Pixels>) -> [Point<Pixels>; 4] {
    corners(zone).map(|(x, y)| bounds.origin + point(bounds.size.width * x, bounds.size.height * y))
}

fn zone_icon(zone: DropZone, tile: Size<Pixels>, color: gpui::Rgba) -> Div {
    let width = ICON.width.min(tile.width * ICON_MAX_SHARE);
    let height = ICON.height.min(tile.height * ICON_MAX_SHARE);
    let half = div().absolute().bg(color);
    div()
        .relative()
        .flex_none()
        .w(width)
        .h(height)
        .border_1()
        .border_color(color)
        .rounded_xs()
        .child(match zone {
            DropZone::Side(DockSide::Left) => half.left_0().top_0().h_full().w(relative(0.5)),
            DropZone::Side(DockSide::Right) => half.right_0().top_0().h_full().w(relative(0.5)),
            DropZone::Side(DockSide::Top) => half.left_0().top_0().w_full().h(relative(0.5)),
            DropZone::Side(DockSide::Bottom) => half.left_0().bottom_0().w_full().h(relative(0.5)),
            DropZone::Center => half.left_0().top_0().w_full().h(relative(0.25)),
        })
}

/// Fills its parent. Zones missing from `available` are struck out; a blocked `active` zone warns.
pub fn dock_zone_guides(
    active: Option<DropZone>,
    available: Vec<DropZone>,
    center_label: SharedString,
    tile: Size<Pixels>,
    window: &Window,
    cx: &App,
) -> impl IntoElement {
    let theme = theme(window, cx);
    let blocked = active.is_some_and(|zone| !available.contains(&zone));
    let paint = move |bounds: Bounds<Pixels>, _: (), window: &mut Window, _: &mut App| {
        for zone in DropZone::ALL {
            let mut line = PathBuilder::stroke(LINE);
            line.add_polygon(&polygon(zone, bounds), true);
            if let Ok(path) = line.build() {
                window.paint_path(path, theme.muted.opacity(LINE_OPACITY));
            }
        }
        let Some(zone) = active else {
            return;
        };
        let color = if blocked { theme.red } else { theme.accent };
        let mut fill = PathBuilder::fill();
        fill.add_polygon(&polygon(zone, bounds), true);
        if let Ok(path) = fill.build() {
            window.paint_path(path, color.opacity(ACTIVE_OPACITY));
        }
        let mut line = PathBuilder::stroke(ACTIVE_LINE);
        if blocked {
            line = line.dash_array(&BLOCKED_DASH);
        }
        line.add_polygon(&polygon(zone, bounds), true);
        if let Ok(path) = line.build() {
            window.paint_path(path, color);
        }
    };
    let below = |limit: Size<Pixels>| tile.width <= limit.width || tile.height <= limit.height;
    let (icon_only, bare) = (below(ICON_ONLY), below(BARE_ICON));
    let labels = DropZone::ALL.map(|zone| {
        let (x, y) = label_center(zone);
        let open = available.contains(&zone);
        let text: SharedString = match zone {
            DropZone::Side(DockSide::Left) => "Left".into(),
            DropZone::Side(DockSide::Right) => "Right".into(),
            DropZone::Side(DockSide::Top) => "Above".into(),
            DropZone::Side(DockSide::Bottom) => "Below".into(),
            DropZone::Center => center_label.clone(),
        };
        let lit = open && active == Some(zone);
        // A zero-size flex box centers its label on the point.
        div()
            .absolute()
            .left(relative(x))
            .top(relative(y))
            .size_0()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .debug_selector(move || format!("zone-{zone:?}-{open}"))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_1()
                    .rounded_sm()
                    .border_1()
                    .border_color(if lit {
                        theme.accent
                    } else {
                        theme.surface.opacity(0.)
                    })
                    .bg(theme.surface)
                    .text_color(theme.text)
                    .text_size(LABEL_SIZE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .whitespace_nowrap()
                    .when(!bare, |label| label.px_1().py_0p5())
                    .when(!open, |label| label.opacity(BLOCKED_OPACITY).line_through())
                    .child(zone_icon(zone, tile, theme.text))
                    .when(!icon_only, |label| label.child(text)),
            )
    });
    div()
        .size_full()
        .relative()
        .overflow_hidden()
        .rounded_lg()
        .bg(theme.surface.opacity(SURFACE_OPACITY))
        .child(canvas(|_, _, _| (), paint).absolute().size_full())
        .children(labels)
}
