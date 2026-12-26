//! Notices when a control can no longer be seen or no longer hears the pointer.

use crate::{
    layer::{ModalOpened, modal_open, overlay_probe},
    popover::visible_part,
};
use gpui::{
    AnyElement, App, Bounds, ContentMask, Context, Element, ElementId, Entity, Global,
    GlobalElementId, HitboxBehavior, InspectorElementId, IntoElement, LayoutId, Pixels,
    Subscription, Window, point, px, size,
};
use std::{cell::Cell, rc::Rc};

/// Whether a control is on screen. Hidden content is still rendered, and clipped content is still
/// drawn, so the timers and window listeners of a control would go on.
#[derive(Clone, Default)]
pub(crate) struct Presence(Rc<Cell<bool>>);

impl Presence {
    /// Call it on every render and place the result inside the control, whose bounds it takes.
    /// `on_hidden` runs after the first frame that shows no part of the control.
    pub fn track(
        &self,
        window: &Window,
        cx: &mut App,
        on_hidden: impl FnOnce(&mut Window, &mut App) + 'static,
    ) -> AnyElement {
        self.follow(window, cx, on_hidden, shows_area)
    }

    /// Like `track`, but a control without a size, such as an empty trigger, still marks a place.
    pub fn track_anchor(
        &self,
        window: &Window,
        cx: &mut App,
        on_hidden: impl FnOnce(&mut Window, &mut App) + 'static,
    ) -> AnyElement {
        self.follow(window, cx, on_hidden, |bounds, window| {
            visible_part(bounds, window).is_some()
        })
    }

    /// Like `track`, but a control that is only scrolled away stays present. A dialog it opened is
    /// still on screen then.
    pub fn track_place(
        &self,
        window: &Window,
        cx: &mut App,
        on_hidden: impl FnOnce(&mut Window, &mut App) + 'static,
    ) -> AnyElement {
        self.follow(window, cx, on_hidden, |_, _| true)
    }

    fn follow(
        &self,
        window: &Window,
        cx: &mut App,
        on_hidden: impl FnOnce(&mut Window, &mut App) + 'static,
        in_view: fn(Bounds<Pixels>, &Window) -> bool,
    ) -> AnyElement {
        let was_shown = self.0.replace(false);
        let (shown, drawn) = (self.0.clone(), self.0.clone());
        window.defer(cx, move |window, cx| {
            if was_shown && !shown.get() {
                on_hidden(window, cx);
            }
        });
        overlay_probe(move |bounds, window, cx| {
            drawn.set(!is_closing(cx) && in_view(bounds, window));
        })
        .into_any_element()
    }

    pub fn is_shown(&self) -> bool {
        self.0.get()
    }

    /// Content that takes no pointer input, and whose controls count as hidden, while this one is
    /// hidden. Wrap the content of a popover in
    /// it, since that is placed after the control and outside it.
    pub fn around(&self, content: impl IntoElement) -> OwnedContent {
        OwnedContent {
            content: content.into_any_element(),
            owner: self.clone(),
        }
    }
}

fn shows_area(bounds: Bounds<Pixels>, window: &Window) -> bool {
    !window.content_mask().bounds.intersect(&bounds).is_empty()
}

/// Set while placing content whose owner is hidden or closing. It takes no more input, though it
/// may still be moving out of view.
struct Closing;

impl Global for Closing {}

/// Whether the content being placed is leaving with its owner. Call during prepaint.
pub(crate) fn is_closing(cx: &App) -> bool {
    cx.has_global::<Closing>()
}

pub(crate) struct OwnedContent {
    content: AnyElement,
    owner: Presence,
}

/// Content whose controls count as hidden while `closing`, though it is still painted.
pub(crate) fn closing_content(content: impl IntoElement, closing: bool) -> OwnedContent {
    Presence(Rc::new(Cell::new(!closing))).around(content)
}

/// Beyond any content, so that no clip inside closing content moves the edge of its empty mask.
const OUT_OF_REACH: usize = 1_000_000;

/// Counts the empty masks, up to `OUT_OF_REACH`. Pixels are exact up to well over twice that.
#[derive(Default)]
struct ClosingMasks(usize);

impl Global for ClosingMasks {}

/// An empty clip, so that closing content has no interactive area. GPUI reuses a cached view, with
/// the clip it was painted with, until the clip in prepaint changes. A clip inside the content can
/// also move, so no two masks in a row are the same.
fn closing_mask(window: &Window, cx: &mut App) -> ContentMask<Pixels> {
    let clip = window.content_mask().bounds;
    let ClosingMasks(count) = cx.default_global();
    *count = (*count + 1) % OUT_OF_REACH;
    let bounds = Bounds {
        origin: point(px((OUT_OF_REACH + *count) as f32), clip.top()),
        size: size(px(0.), clip.size.height),
    };
    ContentMask { bounds }
}

impl Element for OwnedContent {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.content.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        // Closing content may hold more closing content, which must not end this early.
        let starts = !self.owner.is_shown() && !is_closing(cx);
        if starts {
            cx.set_global(Closing);
        }
        let mask = starts.then(|| closing_mask(window, cx));
        window.with_content_mask(mask, |window| self.content.prepaint(window, cx));
        if !self.owner.is_shown() {
            // Above the content, which stays visible for a moment.
            window.insert_hitbox(bounds, HitboxBehavior::BlockMouse);
        }
        if starts {
            cx.remove_global::<Closing>();
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.content.paint(window, cx);
    }
}

/// Runs `lose` when the window stops hearing the pointer: another window takes over, or a dialog
/// opens above the control. The release may then never arrive.
pub(crate) fn on_gesture_lost<T: 'static>(
    window: &mut Window,
    cx: &mut Context<T>,
    lose: fn(&Entity<T>, &mut Window, &mut App),
) -> [Subscription; 2] {
    // Deferred, so that callbacks run with the entity released.
    let lose = move |window: &mut Window, cx: &mut Context<T>| {
        let this = cx.entity();
        window.defer(cx, move |window, cx| lose(&this, window, cx));
    };
    [
        cx.observe_window_activation(window, move |_, window, cx| {
            if !window.is_window_active() {
                lose(window, cx);
            }
        }),
        cx.observe_global_in::<ModalOpened>(window, move |_, window, cx| {
            if modal_open(window, cx) {
                lose(window, cx);
            }
        }),
    ]
}
