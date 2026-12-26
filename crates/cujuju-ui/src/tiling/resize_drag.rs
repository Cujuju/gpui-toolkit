//! Divider drags, keyboard steps and equalizing.
use super::readout::ReadoutSide;
use super::workspace::{Gesture, TilingWorkspace};
use super::{length, number};
use crate::gestures::GestureOwner;
use crate::hooks::{DragEnd, DragReason};
use cujuju_workspace::tiling::{
    AUTO_SCROLL_MAX_FRAME, DraftShares, LayoutHandle, PUSH_KEY_STEP_PX, PushTarget, PushedLayout,
    RESIZE_KEY_STEPS, ResizeGuide, ResizeSnap, SplitDir, TileLayout, TileNode, equalized_push,
    equalized_shares, nearest_guide, pushed_layout, resize_guides, resize_split, resized_shares,
    scroll_speed,
};
use gpui::{Context, Modifiers, MouseButton, MouseDownEvent, Pixels, Point, Window, point};
use std::time::Instant;

/// The divider a press landed on.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Divider {
    Between(Box<LayoutHandle>),
    /// Push mode's bottom edge.
    Bottom,
}

impl Divider {
    pub fn dir(&self) -> SplitDir {
        match self {
            Self::Between(handle) => handle.split.dir,
            Self::Bottom => SplitDir::Column,
        }
    }

    pub fn key(&self) -> String {
        match self {
            Self::Between(handle) => divider_key(handle),
            Self::Bottom => "bottom".into(),
        }
    }
}

/// Names a divider by its place in the tree.
pub(super) fn divider_key(handle: &LayoutHandle) -> String {
    format!("{:?}-{}", handle.path, handle.gap)
}

enum Mode {
    /// Trades shares between the divider's two sides.
    Share {
        handle: Box<LayoutHandle>,
        guides: Vec<ResizeGuide>,
        sizes: Option<Vec<f64>>,
    },
    /// Moves everything below the divider.
    Push {
        target: PushTarget,
        layout: TileLayout,
        height_px: f64,
        /// The tallest this drag has made the workspace.
        hold_px: f64,
        draft: Option<PushedLayout>,
    },
}

pub(super) struct ResizeDrag {
    /// The tree the drag started from. A change underneath cancels the drag.
    root: TileNode,
    pub key: String,
    dir: SplitDir,
    mode: Mode,
    press: Point<Pixels>,
    /// The press point in workspace pixels, so scrolling keeps the divider under the pointer.
    press_local: f64,
    position: Point<Pixels>,
    delta: f64,
    snap: ResizeSnap,
    pub side: ReadoutSide,
    pub aligned_with: Option<String>,
    last_frame: Option<Instant>,
    /// Sub-pixel scroll carried between frames.
    carry_px: f64,
}

impl ResizeDrag {
    pub fn share_draft(&self) -> Option<DraftShares> {
        match &self.mode {
            Mode::Share {
                handle,
                sizes: Some(sizes),
                ..
            } => Some(DraftShares {
                path: handle.path.clone(),
                sizes: sizes.clone(),
            }),
            _ => None,
        }
    }

    pub fn push_draft(&self) -> Option<&PushedLayout> {
        match &self.mode {
            Mode::Push { draft, .. } => draft.as_ref(),
            Mode::Share { .. } => None,
        }
    }

    pub fn hold_px(&self) -> f64 {
        match &self.mode {
            Mode::Push { hold_px, .. } => *hold_px,
            Mode::Share { .. } => 0.0,
        }
    }

    /// Only drags that trade shares have a readout.
    pub fn trades(&self) -> bool {
        matches!(self.mode, Mode::Share { .. })
    }
}

fn along(position: Point<Pixels>, dir: SplitDir) -> f64 {
    number(match dir {
        SplitDir::Row => position.x,
        SplitDir::Column => position.y,
    })
}

fn snap_for(modifiers: Modifiers) -> ResizeSnap {
    if modifiers.control {
        ResizeSnap::Free
    } else {
        ResizeSnap::Nearest
    }
}

impl TilingWorkspace {
    pub(super) fn push_draft(&self) -> Option<&PushedLayout> {
        match &self.gesture {
            Gesture::Resize(drag) => drag.push_draft(),
            _ => None,
        }
    }

    fn resize_from(
        &self,
        divider: Divider,
        press: Point<Pixels>,
        snap: ResizeSnap,
    ) -> Option<ResizeDrag> {
        let root = self.layout.clone()?;
        let dir = divider.dir();
        let key = divider.key();
        let size = self.layout_size();
        let mut side = ReadoutSide::Before;
        let mode = match divider {
            Divider::Between(handle) if !self.options.pushes() || dir == SplitDir::Row => {
                // Fixed at the press, so the readout stays put when the panes cross in size.
                let span = |index: usize| handle.child_rects[index].length(dir);
                if span(handle.a) < span(handle.b) {
                    side = ReadoutSide::After;
                }
                Mode::Share {
                    guides: resize_guides(&self.options.align_with, &handle, size, |root| {
                        self.options_for(root)
                    }),
                    handle,
                    sizes: None,
                }
            }
            divider => Mode::Push {
                target: match divider {
                    Divider::Between(handle) => PushTarget::Divider {
                        path: handle.path,
                        gap: handle.gap,
                    },
                    Divider::Bottom => PushTarget::Bottom,
                },
                layout: self.shown_layout(),
                height_px: size.height,
                hold_px: size.height,
                draft: None,
            },
        };
        Some(ResizeDrag {
            root,
            key,
            dir,
            mode,
            press,
            press_local: along(self.local(press), dir),
            position: press,
            delta: 0.0,
            snap,
            side,
            aligned_with: None,
            last_frame: None,
            carry_px: 0.0,
        })
    }

    pub(super) fn press_divider(
        &mut self,
        divider: Divider,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button != MouseButton::Left || self.placing.is_some() {
            return;
        }
        cx.stop_propagation();
        // Focused at the press, so Ctrl and Shift reach the workspace during the drag.
        if let Some(focus) = self.handle_focus.get(&divider.key()) {
            window.focus(focus, cx);
        }
        let drag = self.resize_from(divider, event.position, snap_for(event.modifiers));
        if let Some(drag) = drag {
            let pushes = !drag.trades();
            self.begin_gesture(Gesture::Resize(Box::new(drag)), window, cx);
            if pushes {
                self.follow_scroll(window, cx);
            }
        }
    }

    pub(super) fn move_resize(
        &mut self,
        position: Point<Pixels>,
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Gesture::Resize(drag) = &mut self.gesture else {
            return;
        };
        drag.position = position;
        // Engaged by travel, so a click or double-click on the divider keeps its click.
        if along(position, drag.dir) != along(drag.press, drag.dir) {
            self.pointer.engage();
        }
        self.resnap(modifiers, window, cx);
    }

    /// Pressing or releasing Ctrl re-snaps in place, without waiting for a move.
    pub(super) fn resnap(
        &mut self,
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bounds = self.bounds;
        let Gesture::Resize(drag) = &mut self.gesture else {
            return;
        };
        let snap = snap_for(modifiers);
        let local = along(drag.position, drag.dir) - along(bounds.origin, drag.dir);
        let delta = local - drag.press_local;
        if delta != drag.delta || snap != drag.snap {
            drag.snap = snap;
            drag.delta = delta;
            self.draft_resize(window, cx);
        }
    }

    /// Shift moves the readout to the divider's other side.
    pub(super) fn flip_readout(&mut self, cx: &mut Context<Self>) {
        if let Gesture::Resize(drag) = &mut self.gesture {
            drag.side = drag.side.flipped();
            cx.notify();
        }
    }

    fn draft_resize(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Gesture::Resize(drag) = &self.gesture else {
            return;
        };
        if self.layout.as_ref() != Some(&drag.root) {
            self.end_gesture(DragReason::Dispose, window, cx);
            return;
        }
        let options = self.options_for(&drag.root);
        let floor = self.options.min_height_px;
        if let Gesture::Resize(drag) = &mut self.gesture {
            drag.draft(&options, floor);
        }
        cx.notify();
    }

    pub(super) fn finish_resize(
        &mut self,
        drag: ResizeDrag,
        end: DragEnd,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Only a seen release commits, and only onto the tree the drag measured.
        let commits = end.reason == DragReason::Release && self.layout.as_ref() == Some(&drag.root);
        let hold = drag.hold_px();
        if commits {
            self.commit_resize(drag, cx);
        }
        if hold > 0.0 {
            self.keep_trailing(hold, window, cx);
        }
    }

    fn commit_resize(&mut self, drag: ResizeDrag, cx: &mut Context<Self>) {
        match drag.mode {
            Mode::Share {
                handle,
                sizes: Some(sizes),
                ..
            } => self.restructure(resize_split(&drag.root, &handle.path, &sizes), cx),
            Mode::Push {
                height_px,
                draft: Some(draft),
                ..
            } if draft.root != drag.root || draft.height_px != height_px => self.apply(
                cujuju_workspace::tiling::TreeEdit {
                    root: Some(draft.root),
                    height_px: Some(draft.height_px),
                },
                cx,
            ),
            _ => {}
        }
    }

    /// One arrow press on a focused divider.
    pub(super) fn step_divider(&mut self, divider: Divider, forward: bool, cx: &mut Context<Self>) {
        let steps = if forward {
            RESIZE_KEY_STEPS
        } else {
            -RESIZE_KEY_STEPS
        };
        let Some(mut drag) = self.resize_from(divider, Point::default(), ResizeSnap::By(steps))
        else {
            return;
        };
        let options = self.options_for(&drag.root);
        drag.draft(&options, self.options.min_height_px);
        self.commit_resize(drag, cx);
    }

    pub(super) fn equalize(&mut self, divider: Divider, cx: &mut Context<Self>) {
        let (Some(root), Divider::Between(handle)) = (&self.layout, divider) else {
            return;
        };
        let next = if self.options.pushes() && handle.split.dir == SplitDir::Column {
            equalized_push(root, &self.shown_layout(), &handle)
        } else {
            resize_split(root, &handle.path, &equalized_shares(&handle))
        };
        self.restructure(next, cx);
    }

    /// Scrolls the host's container while a pushing drag nears its edge, once per frame.
    fn follow_scroll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.options.scroller.is_none() {
            return;
        }
        let this = cx.weak_entity();
        window.on_next_frame(move |window, cx| {
            this.update(cx, |this, cx| {
                if this.scroll_frame(window, cx) {
                    this.follow_scroll(window, cx);
                }
            })
            .ok();
        });
    }

    fn scroll_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let now = cx.background_executor().now();
        let top = number(self.bounds.origin.y);
        let engaged = self.pointer.engaged();
        let (Some(scroller), Gesture::Resize(drag)) =
            (self.options.scroller.clone(), &mut self.gesture)
        else {
            return false;
        };
        let view = scroller.bounds();
        let speed = scroll_speed(
            along(drag.position, drag.dir),
            drag.press_local + top,
            number(view.top()),
            number(view.bottom()),
        );
        if engaged && speed != 0.0 {
            let elapsed = drag
                .last_frame
                .map(|last| now.duration_since(last).min(AUTO_SCROLL_MAX_FRAME))
                .unwrap_or_default();
            drag.last_frame = Some(now);
            drag.carry_px += speed * elapsed.as_secs_f64();
            let whole = drag.carry_px.trunc();
            drag.carry_px -= whole;
            if whole != 0.0 {
                let offset = scroller.offset();
                let y = (offset.y - length(whole)).clamp(-scroller.max_offset().y, length(0.0));
                scroller.set_offset(point(offset.x, y));
                cx.notify();
            }
        } else {
            drag.last_frame = None;
            drag.carry_px = 0.0;
        }
        // Wheel and auto-scroll both move the workspace under a still pointer.
        self.resnap(window.modifiers(), window, cx);
        true
    }
}

impl ResizeDrag {
    fn draft(&mut self, options: &cujuju_workspace::tiling::TileLayoutOptions, floor_px: f64) {
        let (delta, snap) = (self.delta, self.snap);
        match &mut self.mode {
            Mode::Share {
                handle,
                guides,
                sizes,
            } => {
                let stepping = matches!(snap, ResizeSnap::By(_));
                if delta == 0.0 && !stepping {
                    *sizes = None;
                    self.aligned_with = None;
                    return;
                }
                // A nearby divider in another layout beats the step grid, so the two line up.
                let guide = (snap == ResizeSnap::Nearest)
                    .then(|| nearest_guide(guides, handle.center() + delta))
                    .flatten();
                self.aligned_with = guide.map(|guide| guide.name.clone());
                *sizes = Some(match guide {
                    Some(guide) => {
                        let travel = guide.position_px - handle.center();
                        resized_shares(handle, travel, ResizeSnap::Free)
                    }
                    None => resized_shares(handle, delta, snap),
                });
            }
            Mode::Push {
                target,
                layout,
                height_px,
                hold_px,
                draft,
            } => {
                let travel = match snap {
                    ResizeSnap::By(steps) => f64::from(steps.signum()) * PUSH_KEY_STEP_PX,
                    _ => delta,
                };
                let next = pushed_layout(
                    &self.root, layout, *height_px, target, travel, options, floor_px,
                );
                *hold_px = hold_px.max(next.height_px);
                *draft = Some(next);
            }
        }
    }
}
