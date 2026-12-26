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
}

#[derive(Default)]
pub struct PointerDrag {
    active: Option<bool>,
    swallow: bool,
}

impl PointerDrag {
    pub fn press(&mut self, engaged: bool) -> Option<DragEnd> {
        let previous = self.finish(DragReason::Dispose);
        self.swallow = false;
        self.active = Some(engaged);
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
        })
    }

    pub fn suppress_click(&mut self, event: &ClickEvent) -> bool {
        !matches!(event, ClickEvent::Keyboard(_)) && std::mem::take(&mut self.swallow)
    }
}
