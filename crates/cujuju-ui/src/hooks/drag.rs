use gpui::{ClickEvent, MouseUpEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragReason {
    Release,
    LostRelease,
    Escape,
    ContextMenu,
    Blur,
    PointerCancel,
    LostCapture,
    Dispose,
}

#[derive(Debug, Clone)]
pub struct DragEnd {
    pub reason: DragReason,
    pub engaged: bool,
    pub release: Option<MouseUpEvent>,
    pub touch_release: Option<gpui::TouchDragEvent>,
}

#[derive(Default)]
pub struct PointerDrag {
    active: Option<bool>,
    swallow: bool,
    capture: Option<gpui::HitboxId>,
    pub(super) touch: bool,
}

impl PointerDrag {
    pub fn press(&mut self, engaged: bool) -> Option<DragEnd> {
        let previous = self.finish(DragReason::Dispose);
        self.swallow = false;
        self.active = Some(engaged);
        self.touch = false;
        previous
    }

    pub fn active(&self) -> bool {
        self.active.is_some()
    }
    pub fn engaged(&self) -> bool {
        self.active == Some(true)
    }
    pub fn engage(&mut self) {
        if self.active() {
            self.active = Some(true);
        }
    }

    pub fn release(&mut self, event: &MouseUpEvent) -> Option<DragEnd> {
        let mut end = self.finish(DragReason::Release)?;
        end.release = Some(event.clone());
        Some(end)
    }

    pub fn finish(&mut self, reason: DragReason) -> Option<DragEnd> {
        if reason == DragReason::ContextMenu && !self.engaged() {
            return None;
        }
        let engaged = self.active.take()?;
        self.swallow = engaged;
        Some(DragEnd {
            reason,
            engaged,
            release: None,
            touch_release: None,
        })
    }

    pub fn suppress_click(&mut self, event: &ClickEvent) -> bool {
        !matches!(event, ClickEvent::Keyboard(_)) && std::mem::take(&mut self.swallow)
    }
}

impl PointerDrag {
    pub fn capture(&mut self, id: gpui::HitboxId, w: &mut gpui::Window) {
        self.capture = Some(id);
        w.capture_pointer(id);
    }
    pub fn lost_capture(&self, w: &gpui::Window) -> bool {
        self.capture.is_some() && self.capture != w.captured_hitbox()
    }
    pub fn release_capture(&mut self, w: &mut gpui::Window) {
        if let Some(id) = self.capture.take()
            && w.captured_hitbox() == Some(id)
        {
            w.release_pointer();
        }
    }
    pub fn disarm(&mut self) {
        self.swallow = false;
    }
    pub(super) fn awaiting_click(&self) -> bool {
        self.swallow
    }
    pub(crate) fn take_click(&mut self) -> bool {
        std::mem::take(&mut self.swallow)
    }
}
