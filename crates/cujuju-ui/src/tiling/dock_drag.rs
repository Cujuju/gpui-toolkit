//! Dragging a tile onto another tile, a tab header, or out of the window.
use super::options::{DragPhase, TileDrop, TileRelease, TilingEvent};
use super::workspace::{Gesture, TilingWorkspace};
use super::{number, window_rect};
use crate::hooks::DragEnd;
use cujuju_workspace::tiling::{DOCK_THRESHOLD_PX, DropZone, LayoutRect, TileLayout, tile_hit_at};
use gpui::{App, Bounds, Context, MouseButton, MouseDownEvent, Pixels, Point, Window, point};

pub(super) struct DockDrag {
    pub id: String,
    pub press: Point<Pixels>,
    pub position: Point<Pixels>,
    /// The pointer is outside the window.
    pub outside: bool,
}

pub(super) struct DockPreview {
    pub drop: TileDrop,
    pub rect: LayoutRect,
    /// The tab header under the pointer, in window coordinates.
    pub tab_rect: Option<Bounds<Pixels>>,
    pub available: Vec<DropZone>,
}

fn inside_window(position: Point<Pixels>, window: &Window) -> bool {
    Bounds::new(Point::default(), window.viewport_size()).contains(&position)
}

impl TilingWorkspace {
    pub(super) fn dragged_id(&self) -> Option<&str> {
        match &self.gesture {
            Gesture::Dock(drag) if self.pointer.engaged() => Some(&drag.id),
            _ => None,
        }
    }

    /// A press on a tile's grip. It becomes a drag once the pointer passes the threshold.
    pub(super) fn press_grip(
        &mut self,
        id: &str,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(location) = self.layout.as_ref().and_then(|root| root.find_slot(id)) else {
            return;
        };
        // A lone tile has nowhere to dock here, but may still leave the window or go to the host.
        let alone = location.path.is_empty() && !location.slot.is_group();
        let leaves = self.options.drop_outside || self.options.on_release.is_some();
        if event.button != MouseButton::Left || self.placing.is_some() || (alone && !leaves) {
            return;
        }
        let drag = DockDrag {
            id: id.to_owned(),
            press: event.position,
            position: event.position,
            outside: false,
        };
        self.begin_gesture(Gesture::Dock(drag), window, cx);
    }

    /// A tab pulled off its strip continues the same press as a tile drag.
    pub(super) fn take_over_dock(
        &mut self,
        id: String,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pointer.engage();
        self.gesture = Gesture::Dock(DockDrag {
            id,
            press: position,
            position,
            outside: false,
        });
        cx.emit(TilingEvent::DragPhase(DragPhase::Start));
        self.move_dock(position, window, cx);
    }

    pub(super) fn move_dock(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let engaged = self.pointer.engaged();
        let Gesture::Dock(drag) = &mut self.gesture else {
            return;
        };
        if !engaged {
            let travel = position - drag.press;
            if number(travel.x).hypot(number(travel.y)) < DOCK_THRESHOLD_PX {
                return;
            }
            self.pointer.engage();
            cx.emit(TilingEvent::DragPhase(DragPhase::Start));
        }
        drag.position = position;
        let outside = !inside_window(position, window);
        if outside != drag.outside {
            drag.outside = outside;
            cx.emit(TilingEvent::DragPhase(if outside {
                DragPhase::Outside
            } else {
                DragPhase::Inside
            }));
        }
        let id = drag.id.clone();
        cx.emit(TilingEvent::DragMoved { id, position });
        cx.notify();
    }

    /// What a release at `position` would do to `id`, with every zone the target accepts.
    pub(super) fn dock_preview(
        &self,
        id: &str,
        position: Point<Pixels>,
        layout: &TileLayout,
        cx: &App,
    ) -> Option<DockPreview> {
        let root = self.layout.as_ref()?;
        let exclude = root
            .find_slot(id)
            .is_some_and(|location| !location.slot.is_group())
            .then_some(id);
        let local = position - self.bounds.origin;
        let hit = tile_hit_at(
            layout,
            number(local.x),
            number(local.y),
            &DropZone::ALL,
            exclude,
        )?;
        let tab_rect = self
            .tab_targets
            .get(&hit.target_id)
            .copied()
            .filter(|bounds| self.options.tabs && bounds.contains(&position));
        let drop = |zone| TileDrop {
            target_id: hit.target_id.clone(),
            zone,
            tab: zone == DropZone::Center && tab_rect.is_some(),
        };
        let available = DropZone::ALL
            .into_iter()
            .filter(|&zone| self.can_drop(id, &drop(zone), cx))
            .collect();
        let zone = if tab_rect.is_some() {
            DropZone::Center
        } else {
            hit.zone
        };
        Some(DockPreview {
            drop: drop(zone),
            rect: hit.rect,
            tab_rect,
            available,
        })
    }

    pub(super) fn finish_dock(
        &mut self,
        drag: DockDrag,
        end: DragEnd,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !end.engaged {
            return;
        }
        cx.emit(TilingEvent::DragPhase(DragPhase::End));
        let Some(position) = end.release.map(|event| event.position) else {
            return;
        };
        let drop = self
            .dock_preview(&drag.id, position, &self.shown_layout(), cx)
            .filter(|preview| preview.available.contains(&preview.drop.zone))
            .map(|preview| preview.drop);
        let release = TileRelease {
            id: drag.id,
            drop,
            position,
            outside: !inside_window(position, window),
        };
        let this = cx.weak_entity();
        let hook = self.options.on_release.clone();
        // Deferred, so hosts hear the end of the drag first and may update this workspace.
        window.defer(cx, move |window, cx| {
            if hook.is_some_and(|hook| hook(&release, window, cx)) {
                return;
            }
            this.update(cx, |this, cx| this.release_tile(release, window, cx))
                .ok();
        });
    }

    fn release_tile(&mut self, release: TileRelease, window: &mut Window, cx: &mut Context<Self>) {
        if release.outside && self.options.drop_outside {
            cx.emit(TilingEvent::DroppedOutside {
                id: release.id,
                position: release.position,
            });
        } else if let Some(drop) = release.drop {
            self.drop_tile(&release.id, &drop, release.position, window, cx);
        }
    }

    /// Window bounds of a tile, for hosts that place their own UI beside it.
    pub fn tile_bounds(&self, id: &str) -> Option<Bounds<Pixels>> {
        let rect = *self.shown_layout().tiles.get(id)?;
        Some(window_rect(rect, self.bounds))
    }

    pub(super) fn local(&self, position: Point<Pixels>) -> Point<Pixels> {
        point(
            position.x - self.bounds.origin.x,
            position.y - self.bounds.origin.y,
        )
    }
}
