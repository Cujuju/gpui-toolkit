//! The space a shrinking push drag leaves below the workspace. Dropping it at release would clamp
//! the scroll and jump the page, so it glides out of view first.
use super::workspace::TilingWorkspace;
use super::{length, number};
use gpui::{Context, Window, point};

/// Layout rounds to sub-pixels; within this the content already ends where it should.
const SETTLE_TOLERANCE_PX: f64 = 1.0;
/// Part of the remaining distance each frame covers, which eases the glide out.
const GLIDE_SHARE: f64 = 0.25;

impl TilingWorkspace {
    pub(super) fn keep_trailing(
        &mut self,
        hold_px: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.options.scroller.is_none() {
            return;
        }
        self.trail_px = Some(self.trail_px.unwrap_or(0.0).max(hold_px));
        cx.notify();
        self.settle_on_next_frame(window, cx);
    }

    fn settle_on_next_frame(&self, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        window.on_next_frame(move |window, cx| {
            this.update(cx, |this, cx| {
                if this.settle_trailing(cx) {
                    this.settle_on_next_frame(window, cx);
                }
            })
            .ok();
        });
    }

    /// Scrolls up until the content ends at the bottom of the scroller. Returns whether to go on.
    fn settle_trailing(&mut self, cx: &mut Context<Self>) -> bool {
        let (Some(held), Some(scroller), Some(height)) = (
            self.trail_px,
            self.options.scroller.clone(),
            self.fixed_height_px(),
        ) else {
            self.trail_px = None;
            return false;
        };
        cx.notify();
        let view = scroller.bounds();
        let offset = scroller.offset();
        let content_bottom = view.bottom() + offset.y + scroller.max_offset().y;
        let below = number(content_bottom - self.bounds.bottom()).max(0.0);
        let visible = number(view.bottom() - self.bounds.top());
        let excess = visible - (height + below);
        if excess <= SETTLE_TOLERANCE_PX || offset.y >= length(0.0) {
            self.trail_px = None;
            return false;
        }
        let step = if cx.reduce_motion() {
            excess
        } else {
            (excess * GLIDE_SHARE).max(SETTLE_TOLERANCE_PX)
        };
        scroller.set_offset(point(offset.x, (offset.y + length(step)).min(length(0.0))));
        self.trail_px = Some(held.min(visible));
        true
    }
}
