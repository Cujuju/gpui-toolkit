use super::*;
/// Draws the track and follows a drag that leaves the control.
pub(super) fn paint_slider(
    state: Entity<SliderState>,
    change: Change,
    focus: FocusHandle,
    fraction: f32,
    ticks: Vec<(f32, Hsla)>,
    palette: Theme,
) -> impl IntoElement {
    let style = change.style;
    let accent = style.fill.unwrap_or_else(|| palette.accent.into());
    let muted: Hsla = palette.muted.into();
    let measured = state.clone();
    canvas(
        move |bounds, window, cx| {
            let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
            measured.update(cx, |state, _| {
                state.bounds = bounds;
                state.hitbox = Some(hitbox.id);
            });
        },
        move |bounds, _, window, _| {
            let center = bounds.center().y;
            let thumb = style.thumb_width(bounds);
            let thickness = f32::from(style.track_height);
            let at = |fraction: f32| {
                bounds.left() + px(thumb / 2.) + (bounds.size.width - px(thumb)) * fraction
            };
            let bar = |left: Pixels, right: Pixels, height: f32| {
                Bounds::from_corners(
                    gpui::point(left, center - px(height / 2.)),
                    gpui::point(right, center + px(height / 2.)),
                )
            };
            let radius = px(thickness / 2.);
            let (start, end) = if style.inset_track {
                (at(0.), at(1.))
            } else {
                (bounds.left(), bounds.right())
            };
            let track = bar(start, end, thickness);
            window.paint_quad(
                gpui::fill(
                    track,
                    style.track.unwrap_or_else(|| muted.opacity(TRACK_OPACITY)),
                )
                .corner_radii(radius),
            );
            if !change.mixed {
                let filled = bar(start, at(fraction), thickness);
                window.paint_quad(gpui::fill(filled, accent).corner_radii(radius));
            }
            for (fraction, color) in ticks {
                let left = at(fraction) - px(TICK_WIDTH / 2.);
                window.paint_quad(gpui::fill(
                    bar(left, left + px(TICK_WIDTH), TICK_HEIGHT),
                    color,
                ));
            }
            if !change.mixed {
                let left = at(fraction) - px(thumb / 2.);
                let knob_bounds = bar(left, left + px(thumb), thumb);
                let mut knob = gpui::fill(knob_bounds, style.thumb.unwrap_or(accent))
                    .corner_radii(px(thumb / 2.));
                if style.focus_visible.is_none() && focus.is_focused(window) {
                    knob = knob.border_widths(px(2.)).border_color(palette.text);
                }
                window.paint_quad(knob);
            }
            SliderState::watch(state, change, window);
        },
    )
    .size_full()
}
