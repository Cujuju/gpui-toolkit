//! Drags inside the dock: reordering, moving a boundary and panning the rail.
use super::view::{Dock, Spot};
use crate::gestures::GestureOwner;
use crate::hooks::{DragEnd, DragReason, EscapeOwner, PointerDrag, space_held, use_held_space};
use crate::tiling::number;
use cujuju_workspace::dock::{RAIL_PAN_THRESHOLD_PX, RailOverflow, RailSide};
use gpui::{
    App, Bounds, Context, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, Window, point,
};

/// Travel before a press on a header becomes a reorder.
const REORDER_THRESHOLD_PX: f64 = 5.0;

#[derive(Default)]
pub(super) enum Gesture {
    #[default]
    Idle,
    Reorder(Reorder),
    Split {
        id: String,
        press: Point<Pixels>,
    },
    Pan {
        press: Point<Pixels>,
        offset: Point<Pixels>,
        button: MouseButton,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lane {
    /// Headers or rail buttons, stacked.
    Activators,
    /// Open columns, side by side.
    Columns,
}

pub(super) struct Reorder {
    pub id: String,
    pub lane: Lane,
    press: Point<Pixels>,
    /// Where the item lands among the others in its lane.
    slot: Option<usize>,
}

impl Reorder {
    fn along(&self, position: Point<Pixels>) -> Pixels {
        match self.lane {
            Lane::Activators => position.y,
            Lane::Columns => position.x,
        }
    }
}

impl Dock {
    fn begin_gesture(&mut self, gesture: Gesture, window: &mut Window, cx: &mut Context<Self>) {
        self.end_gesture(DragReason::Dispose, window, cx);
        self.pointer.press(false);
        self.auto_hide.cancel_opening();
        self.gesture = gesture;
        self.escape.open(None, false);
        cx.notify();
    }

    pub(super) fn press_activator(
        &mut self,
        id: &str,
        lane: Lane,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A pan already claimed this press.
        if self.gesture_running()
            || event.button != MouseButton::Left
            || !self.state.options.reorderable
        {
            return;
        }
        let reorder = Reorder {
            id: id.to_owned(),
            lane,
            press: event.position,
            slot: None,
        };
        self.begin_gesture(Gesture::Reorder(reorder), window, cx);
    }

    pub(super) fn press_splitter(
        &mut self,
        id: &str,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.end_gesture(DragReason::Dispose, window, cx);
        let measured = self.measured();
        if self.state.begin_split(id, &measured) {
            let gesture = Gesture::Split {
                id: id.to_owned(),
                press: event.position,
            };
            self.begin_gesture(gesture, window, cx);
        }
    }

    pub(super) fn press_rail(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.gesture_running() || !self.rail_pans() {
            return;
        }
        // The primary button drags a rail button to reorder it, so it pans only from bare rail.
        let on_button = self.state.rail_ids().into_iter().any(|id| {
            self.spot(&Spot::Activator(id.to_owned()))
                .is_some_and(|button| button.contains(&event.position))
        });
        if event.button == MouseButton::Left && on_button {
            return;
        }
        self.begin_pan(event, window, cx);
    }

    fn begin_pan(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let gesture = Gesture::Pan {
            press: event.position,
            offset: self.rail_scroll.offset(),
            button: event.button,
        };
        self.begin_gesture(gesture, window, cx);
    }

    fn rail_pans(&self) -> bool {
        self.spot(&Spot::Rail).is_some()
            && self.state.options.rail_overflow == RailOverflow::Pan
            && self.rail_scroll.max_offset().y > Pixels::ZERO
    }

    /// Space is held to pan the rail. A focused rail button keeps Space for itself.
    pub(super) fn pan_armed(&self, window: &Window, cx: &App) -> bool {
        let focused = |id: &str| {
            self.activators
                .get(id)
                .is_some_and(|focus| focus.is_focused(window))
        };
        space_held(window, cx)
            && self.rail_hovered
            && self.rail_pans()
            && !self.state.rail_ids().into_iter().any(focused)
    }

    /// The rail is not drawn, so what was measured or hovered on it no longer counts.
    pub(super) fn drop_rail(&mut self) {
        self.spots.remove(&Spot::Rail);
        self.rail_hovered = false;
    }

    pub(super) fn panning(&self) -> bool {
        matches!(self.gesture, Gesture::Pan { .. }) && self.pointer.engaged()
    }

    pub(super) fn gesture_running(&self) -> bool {
        self.pointer.active()
    }

    pub(super) fn dragged_id(&self) -> Option<&str> {
        match &self.gesture {
            Gesture::Reorder(reorder) if self.pointer.engaged() => Some(&reorder.id),
            _ => None,
        }
    }

    pub(super) fn split_id(&self) -> Option<&str> {
        match &self.gesture {
            Gesture::Split { id, .. } => Some(id),
            _ => None,
        }
    }

    /// The items a reorder moves among, in the order they are painted along the axis.
    fn lane(&self, lane: Lane) -> Vec<(String, Bounds<Pixels>)> {
        let ids: Vec<String> = match lane {
            Lane::Columns => self.state.draggable_columns(),
            Lane::Activators if self.horizontal() => {
                let rail = self.state.rail_ids().into_iter().map(str::to_owned);
                rail.filter(|id| !self.overflowed.contains(id)).collect()
            }
            Lane::Activators => self.state.panel_ids().map(str::to_owned).collect(),
        };
        ids.into_iter()
            .filter_map(|id| {
                let spot = match lane {
                    Lane::Columns => Spot::Panel(id.clone()),
                    Lane::Activators => Spot::Activator(id.clone()),
                };
                Some((id, self.spot(&spot)?))
            })
            .collect()
    }

    /// Columns grow leftward from a rail on the right, so their order runs against the axis.
    fn mirrored(&self, lane: Lane) -> bool {
        lane == Lane::Columns && self.state.options.rail_side == RailSide::Right
    }

    fn slot_at(&self, reorder: &Reorder, position: Point<Pixels>) -> usize {
        let at = reorder.along(position);
        let mirrored = self.mirrored(reorder.lane);
        self.lane(reorder.lane)
            .iter()
            .filter(|(id, _)| *id != reorder.id)
            .filter(|(_, bounds)| {
                let center = reorder.along(bounds.center());
                if mirrored { at < center } else { at > center }
            })
            .count()
    }

    /// The edge the dragged item would land on, as a line in window coordinates.
    pub(super) fn insertion_line(&self) -> Option<(Lane, Bounds<Pixels>)> {
        let Gesture::Reorder(reorder) = &self.gesture else {
            return None;
        };
        let slot = reorder.slot?;
        let lane = self.lane(reorder.lane);
        let others: Vec<_> = lane.iter().filter(|(id, _)| *id != reorder.id).collect();
        let before = slot.checked_sub(1).and_then(|at| others.get(at));
        let (bounds, leading) = match (others.get(slot), before) {
            (Some((_, bounds)), _) => (*bounds, true),
            (None, Some((_, bounds))) => (*bounds, false),
            (None, None) => return None,
        };
        let near = leading != self.mirrored(reorder.lane);
        let corner = bounds.bottom_right();
        let line = match (reorder.lane, near) {
            (Lane::Activators, true) => Bounds::from_corners(bounds.origin, bounds.top_right()),
            (Lane::Activators, false) => Bounds::from_corners(bounds.bottom_left(), corner),
            (Lane::Columns, true) => Bounds::from_corners(bounds.origin, bounds.bottom_left()),
            (Lane::Columns, false) => Bounds::from_corners(bounds.top_right(), corner),
        };
        Some((reorder.lane, line))
    }

    fn finish_reorder(&mut self, reorder: Reorder, cx: &mut Context<Self>) {
        let Some(slot) = reorder.slot else { return };
        let lane = self.lane(reorder.lane);
        let ids: Vec<&String> = lane.iter().map(|(id, _)| id).collect();
        let Some(from) = ids.iter().position(|id| **id == reorder.id) else {
            return;
        };
        // The neighbor whose place the item takes, so hidden panels keep theirs.
        let Some(target) = ids.get(slot).map(|id| (*id).clone()) else {
            return;
        };
        self.edit(
            |state| match reorder.lane {
                Lane::Columns => state.move_column(from, slot),
                Lane::Activators => {
                    let to = state.order().position(|id| id == target);
                    if let Some(to) = to {
                        state.move_to(&reorder.id, to);
                    }
                }
            },
            cx,
        );
    }
}

impl GestureOwner for Dock {
    fn pointer(&mut self) -> &mut PointerDrag {
        &mut self.pointer
    }

    fn gesture_escape(&self) -> &EscapeOwner {
        &self.escape
    }

    fn held_button(&self) -> MouseButton {
        match self.gesture {
            Gesture::Pan { button, .. } => button,
            _ => MouseButton::Left,
        }
    }

    fn claim_press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let on_rail = self
            .spot(&Spot::Rail)
            .is_some_and(|rail| rail.contains(&event.position));
        if event.button == MouseButton::Left && on_rail && self.pan_armed(window, cx) {
            use_held_space(window, cx);
            // Focus stays put, so Space still reaches the control that had it.
            window.prevent_default();
            self.begin_pan(event, window, cx);
        }
    }

    fn dragged(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let position = event.position;
        match &self.gesture {
            Gesture::Idle => return,
            Gesture::Reorder(reorder) => {
                let travel = reorder.along(position) - reorder.along(reorder.press);
                if !self.pointer.engaged() && number(travel).abs() < REORDER_THRESHOLD_PX {
                    return;
                }
                let next = self.slot_at(reorder, position);
                self.pointer.engage();
                if let Gesture::Reorder(reorder) = &mut self.gesture {
                    reorder.slot = Some(next);
                }
            }
            Gesture::Split { press, .. } => {
                let travel = position - *press;
                let along = if self.horizontal() {
                    travel.x
                } else {
                    travel.y
                };
                self.state.drag_split(number(along));
                // A press without travel must not freeze automatic sizes.
                self.pointer.engage();
            }
            Gesture::Pan { press, offset, .. } => {
                let travel = position.y - press.y;
                if !self.pointer.engaged() && number(travel).abs() < RAIL_PAN_THRESHOLD_PX {
                    return;
                }
                let furthest = -self.rail_scroll.max_offset().y;
                let y = (offset.y + travel).clamp(furthest, Pixels::ZERO);
                self.rail_scroll.set_offset(point(offset.x, y));
                self.pointer.engage();
            }
        }
        cx.notify();
    }

    fn settled(&mut self, end: DragEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.escape.close();
        let commit = end.reason == DragReason::Release && end.engaged;
        match std::mem::take(&mut self.gesture) {
            Gesture::Reorder(reorder) if commit => self.finish_reorder(reorder, cx),
            Gesture::Split { .. } => self.edit(|state| state.end_split(commit), cx),
            _ => {}
        }
        cx.notify();
    }
}
