//! Shared ordering, ownership and dismissal for floating surfaces.
//!
//! GPUI prepaints nested deferred elements in later rounds but paints them by priority. Each
//! layer therefore takes its priority from its opening order and waits for the rounds of
//! older layers, which keeps painting and hit testing in the same order.

use crate::{hooks::EscapeOwner, popup_menu::MENU_PRIORITY};
use cujuju_core::overlay::Rect;
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Context, DispatchPhase, Element, ElementId, Entity,
    FocusHandle, Global, GlobalElementId, HitboxBehavior, InspectorElementId, KeystrokeEvent,
    LayoutId, MouseDownEvent, Pixels, Point, Position, Size, Style, Subscription, WeakFocusHandle,
    Window, WindowId, canvas, point, prelude::*, px, size,
};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LayerKind {
    Panel,
    /// Makes every older layer inert.
    Modal,
    /// Never dismisses or blocks another layer.
    Hint,
    /// A hint that only its host can remove, so it takes no Escape.
    Label,
}

type Close = Box<dyn Fn(&mut Window, &mut App)>;

struct Record {
    window: WindowId,
    owner: EscapeOwner,
    /// The surface this one was opened from. It closes with that surface.
    parent: RefCell<Weak<Record>>,
    /// Owner of a surface from another module that holds this one.
    escape_parent: RefCell<Option<EscapeOwner>>,
    close: Close,
    /// The surface this one is drawn inside.
    outer: RefCell<Weak<Record>>,
    /// False while closed or while its anchor is out of view.
    drawn: Cell<bool>,
    kind: LayerKind,
    /// Opening order. `None` while closed.
    order: Cell<Option<usize>>,
    round: Cell<usize>,
    bounds: RefCell<Vec<Bounds<Pixels>>>,
    return_focus: RefCell<Option<WeakFocusHandle>>,
}

impl Record {
    fn is_drawn(&self) -> bool {
        let outer = self.outer.borrow().upgrade();
        self.drawn.get() && outer.is_none_or(|outer| outer.is_drawn())
    }

    fn is_hint(&self) -> bool {
        matches!(self.kind, LayerKind::Hint | LayerKind::Label)
    }

    fn opened_from(&self, other: &Rc<Record>) -> bool {
        let parent = self.parent.borrow().upgrade();
        parent.is_some_and(|parent| Rc::ptr_eq(&parent, other) || parent.opened_from(other))
    }
}

#[derive(Default)]
struct Layers {
    last_order: usize,
    records: Vec<Weak<Record>>,
    /// Layers whose content is being laid out, outermost first.
    nesting: Vec<Rc<Record>>,
}

impl Global for Layers {}

impl Layers {
    fn open_in(&self, window: WindowId) -> impl Iterator<Item = (usize, Rc<Record>)> {
        self.records
            .iter()
            .filter_map(Weak::upgrade)
            .filter_map(move |record| {
                let order = record.order.get()?;
                (record.window == window).then_some((order, record))
            })
    }
}

/// Whether a dialog covers the page. Whole-window pointer listeners must check this, since
/// they hear events that the dialog's backdrop hides from elements.
pub(crate) fn modal_open(window: &Window, cx: &App) -> bool {
    let id = window.window_handle().window_id();
    cx.try_global::<Layers>().is_some_and(|layers| {
        layers
            .open_in(id)
            .any(|(_, record)| record.kind == LayerKind::Modal)
    })
}

/// One floating surface. The owning entity keeps it for its whole life.
#[derive(Clone)]
pub(crate) struct Layer {
    record: Rc<Record>,
}

impl Layer {
    pub fn new<T: Overlay>(kind: LayerKind, window: &Window, cx: &mut Context<T>) -> Self {
        let this = cx.weak_entity();
        Self::with_close(kind, window, cx, move |window, cx| {
            this.update(cx, |this, cx| this.close_surface(window, cx))
                .ok();
        })
    }

    /// A panel that its host shows by rendering it.
    pub fn label(window: &Window, cx: &mut App) -> Self {
        Self::with_close(LayerKind::Label, window, cx, |_, _| {})
    }

    fn with_close(
        kind: LayerKind,
        window: &Window,
        cx: &mut App,
        close: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        let record = Rc::new(Record {
            window: window.window_handle().window_id(),
            owner: EscapeOwner::new(window, cx),
            parent: RefCell::default(),
            escape_parent: RefCell::default(),
            close: Box::new(close),
            outer: RefCell::default(),
            drawn: Cell::default(),
            kind,
            order: Cell::default(),
            round: Cell::default(),
            bounds: RefCell::default(),
            return_focus: RefCell::default(),
        });
        let layers = cx.default_global::<Layers>();
        layers.records.retain(|record| record.strong_count() > 0);
        layers.records.push(Rc::downgrade(&record));
        Self { record }
    }

    pub fn is_open(&self) -> bool {
        self.record.order.get().is_some()
    }

    pub fn open(&self, window: &Window, cx: &mut App) {
        if self.is_open() {
            return;
        }
        let layers = cx.default_global::<Layers>();
        layers.last_order += 1;
        self.record.order.set(Some(layers.last_order));
        // Registering here, not while drawing, keeps Escape in opening order.
        if self.record.kind != LayerKind::Label {
            let parent = self.record.escape_parent.borrow();
            self.record
                .owner
                .open(parent.as_ref(), self.record.is_hint());
        }
        let focused = window.focused(cx).map(|focus| focus.downgrade());
        *self.record.return_focus.borrow_mut() = focused;
    }

    /// Surfaces opened from this one close afterwards, through their own entities.
    pub fn close(&self, window: &Window, cx: &mut App) {
        if self.record.order.take().is_none() {
            return;
        }
        self.record.drawn.set(false);
        self.record.bounds.borrow_mut().clear();
        self.record.owner.close();
        let mut children: Vec<_> = cx
            .global::<Layers>()
            .open_in(self.record.window)
            .filter(|(_, record)| {
                let parent = record.parent.borrow().upgrade();
                parent.is_some_and(|parent| Rc::ptr_eq(&parent, &self.record))
            })
            .collect();
        if children.is_empty() {
            return;
        }
        children.sort_by_key(|(order, _)| std::cmp::Reverse(*order));
        // A child may be the caller, so wait until its update has ended.
        window.defer(cx, move |window, cx| {
            for (order, record) in children {
                if record.order.get() == Some(order) {
                    (record.close)(window, cx);
                }
            }
        });
    }

    /// Call on every render, also while closed, to learn which surface this one opens from.
    /// `parent` names it when it is not the surface being drawn around this one.
    pub fn place_in_tree(&self, parent: Option<&Layer>, cx: &mut App) {
        let enclosing = cx.default_global::<Layers>().nesting.last();
        let outer = enclosing.map(Rc::downgrade).unwrap_or_default();
        *self.record.parent.borrow_mut() = match parent {
            Some(parent) => Rc::downgrade(&parent.record),
            None => outer.clone(),
        };
        *self.record.outer.borrow_mut() = outer;
    }

    /// Applies from the next opening.
    pub fn set_escape_parent(&self, owner: Option<EscapeOwner>) {
        *self.record.escape_parent.borrow_mut() = owner;
    }

    /// Returns focus to where it was before opening, unless the user has moved it elsewhere.
    pub fn restore_focus(&self, scope: &FocusHandle, window: &mut Window, cx: &mut App) {
        let previous = self.record.return_focus.take();
        let Some(previous) = previous.and_then(|focus| focus.upgrade()) else {
            return;
        };
        // A surface opened from this one can no longer return focus into it.
        for (_, record) in cx.global::<Layers>().open_in(self.record.window) {
            let mut inherited = record.return_focus.borrow_mut();
            let target = inherited.as_ref().and_then(|focus| focus.upgrade());
            if target.is_some_and(|target| scope.contains(&target, window)) {
                *inherited = Some(previous.downgrade());
            }
        }
        if window.focused(cx).is_none() || scope.contains_focused(window, cx) {
            window.focus(&previous, cx);
        }
    }

    pub fn is_in(&self, window: &Window) -> bool {
        self.record.window == window.window_handle().window_id()
    }

    pub fn owner(&self) -> &EscapeOwner {
        &self.record.owner
    }

    /// Records where one part of the surface is. Later parts are dropped until they report again.
    fn set_part(&self, part: usize, bounds: Option<Bounds<Pixels>>) {
        let mut parts = self.record.bounds.borrow_mut();
        parts.truncate(part);
        parts.extend(bounds);
        self.record.owner.set_bounds(parts.clone());
    }

    /// Surfaces drawn inside a hidden one are hidden with it.
    fn forget_nested_bounds(&self, cx: &App) {
        for (_, record) in cx.global::<Layers>().open_in(self.record.window) {
            if !record.is_drawn() {
                record.bounds.borrow_mut().clear();
                record.owner.set_bounds(Vec::new());
            }
        }
    }

    /// False while closed, or while this surface or one around it is out of view.
    pub fn is_drawn(&self) -> bool {
        self.record.is_drawn()
    }

    /// True while a modal opened later than this layer.
    pub fn is_inert(&self, cx: &App) -> bool {
        let Some(order) = self.record.order.get() else {
            return true;
        };
        cx.try_global::<Layers>().is_some_and(|layers| {
            layers
                .open_in(self.record.window)
                .any(|(other, record)| other > order && record.kind == LayerKind::Modal)
        })
    }

    /// Opening order of the topmost layer covering a point.
    fn top_order_at(&self, position: Point<Pixels>, cx: &App) -> Option<usize> {
        cx.try_global::<Layers>()?
            .open_in(self.record.window)
            .filter(|(_, record)| {
                let bounds = record.bounds.borrow();
                bounds.iter().any(|bounds| bounds.contains(&position))
            })
            .map(|(order, _)| order)
            .max()
    }

    /// True when a point belongs to this layer or to a layer opened from it.
    pub fn owns(&self, position: Point<Pixels>, cx: &App) -> bool {
        let top = self.top_order_at(position, cx);
        cx.global::<Layers>()
            .open_in(self.record.window)
            .filter(|(_, record)| {
                Rc::ptr_eq(record, &self.record) || record.opened_from(&self.record)
            })
            .any(|(order, record)| top == Some(order) || record.owner.owns_above(position))
    }

    /// True when no layer above this one covers the point.
    pub fn is_uncovered(&self, position: Point<Pixels>, cx: &App) -> bool {
        self.top_order_at(position, cx) <= self.record.order.get()
    }
}

/// True while a popover, menu or dialog is open in this window.
pub(crate) fn any_surface_open(window: &Window, cx: &App) -> bool {
    let window = window.window_handle().window_id();
    cx.try_global::<Layers>()
        .is_some_and(|layers| layers.open_in(window).any(|(_, record)| !record.is_hint()))
}

pub(crate) trait Overlay: Sized + 'static {
    fn layer(&self) -> &Layer;
    /// Handles focused inside the surface, whose own Escape handlers run first.
    fn focus_scopes(&self) -> Vec<FocusHandle>;
    fn escape(this: &Entity<Self>, window: &mut Window, cx: &mut App);
    /// Closes without asking, because the surface it was opened from has closed.
    fn close_surface(&mut self, window: &mut Window, cx: &mut Context<Self>);
}

/// Closes a surface that is removed while open and returns focus from it.
pub(crate) fn watch_release<T: Overlay>(window: &Window, cx: &mut Context<T>) -> Subscription {
    cx.on_release_in(window, |this, window, cx| {
        let layer = this.layer().clone();
        let scopes = this.focus_scopes();
        let Some(scope) = scopes.first().filter(|_| layer.is_open()) else {
            return;
        };
        // The surface has left the page, so its scope no longer counts as containing focus.
        if scopes.iter().any(|scope| scope.is_focused(window)) {
            window.blur(cx);
        }
        layer.close(window, cx);
        layer.restore_focus(scope, window, cx);
    })
}

/// Routes Escape to the topmost layer. Focused content in the layer sees the key first.
pub(crate) fn watch_escape<T: Overlay>(cx: &mut Context<T>) -> [Subscription; 2] {
    let route = |inside: bool, this: Entity<T>| {
        let this = this.downgrade();
        move |event: &KeystrokeEvent, window: &mut Window, cx: &mut App| {
            if event.keystroke.key != "escape"
                || event.keystroke.modifiers.modified()
                || event.action.is_some()
            {
                return;
            }
            let Some(this) = this.upgrade() else { return };
            let overlay = this.read(cx);
            let layer = overlay.layer().clone();
            if !layer.is_open() || !layer.is_in(window) {
                return;
            }
            let focused = overlay
                .focus_scopes()
                .iter()
                .any(|scope| scope.contains_focused(window, cx));
            if focused == inside {
                layer
                    .owner()
                    .dismiss(window, cx, |window, cx| T::escape(&this, window, cx));
            }
        }
    };
    let (outside, inside) = (route(false, cx.entity()), route(true, cx.entity()));
    [
        cx.intercept_keystrokes(outside),
        App::observe_keystrokes(cx, inside),
    ]
}

type Place = Box<dyn FnOnce(Size<Pixels>, &mut Window, &mut App) -> Option<Point<Pixels>>>;
type Press = Rc<dyn Fn(&MouseDownEvent, &mut Window, &mut App)>;

/// Lays content out at its natural size, then draws it where `place` puts it. The content is
/// hidden when `place` returns `None`.
pub(crate) struct Floating {
    layer: Layer,
    round: usize,
    part: usize,
    content: Option<AnyElement>,
    place: Option<Place>,
    on_outside_press: Option<Press>,
    visible: bool,
}

/// Call `Layer::place_in_tree` first.
pub(crate) fn floating(
    layer: &Layer,
    content: impl IntoElement,
    place: impl FnOnce(Size<Pixels>, &mut Window, &mut App) -> Option<Point<Pixels>> + 'static,
) -> Floating {
    let outer = layer.record.outer.borrow().upgrade();
    Floating {
        layer: layer.clone(),
        round: outer.map_or(1, |outer| outer.round.get() + 1),
        part: 0,
        content: Some(content.into_any_element()),
        place: Some(Box::new(place)),
        on_outside_press: None,
        visible: false,
    }
}

impl Floating {
    /// Orders the panels of a surface that has several, such as a menu and its submenus.
    pub fn part(mut self, part: usize) -> Self {
        self.part = part;
        self
    }

    /// Listen on one part only. Presses inside any part or an owned layer are not reported.
    pub fn on_outside_press(
        mut self,
        listener: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_outside_press = Some(Rc::new(listener));
        self
    }

    fn order(&self) -> usize {
        self.layer.record.order.get().unwrap_or_default()
    }

    /// Paints over the page's own deferred content, whatever its opening order.
    fn priority(&self) -> usize {
        MENU_PRIORITY + self.order()
    }

    /// Prepaint rounds left before every older layer has finished.
    fn rounds_to_wait(&self, cx: &App) -> usize {
        let order = self.order();
        cx.global::<Layers>()
            .open_in(self.layer.record.window)
            .filter(|(other, _)| *other < order)
            .map(|(_, record)| record.round.get())
            .max()
            .unwrap_or_default()
            .saturating_sub(self.round)
    }
}

impl IntoElement for Floating {
    type Element = gpui::Deferred;

    fn into_element(self) -> Self::Element {
        let priority = self.priority();
        gpui::deferred(FloatingElement(self)).priority(priority)
    }
}

struct FloatingElement(Floating);

impl Element for FloatingElement {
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
        // The surface takes no space where it is declared.
        let style = Style {
            position: Position::Absolute,
            size: size(px(0.).into(), px(0.).into()),
            ..Default::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let this = &mut self.0;
        let (Some(mut content), Some(place)) = (this.content.take(), this.place.take()) else {
            return;
        };
        if this.rounds_to_wait(cx) > 0 {
            let priority = this.priority();
            let mut later = FloatingElement(Floating {
                layer: this.layer.clone(),
                round: this.round + 1,
                part: this.part,
                content: Some(content),
                place: Some(place),
                on_outside_press: this.on_outside_press.take(),
                visible: false,
            })
            .into_any_element();
            later.layout_as_root(AvailableSpace::min_size(), window, cx);
            window.defer_draw(later, Point::default(), priority, None);
            return;
        }

        this.layer.record.round.set(this.round);
        let record = this.layer.record.clone();
        cx.global_mut::<Layers>().nesting.push(record);
        let natural = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        let widest = content.layout_as_root(natural, window, cx).width.ceil();
        // Text wraps only when the available width is known.
        let wrapped = size(widest.into(), AvailableSpace::MaxContent);
        let measured = content.layout_as_root(wrapped, window, cx);
        if let Some(origin) = place(measured, window, cx) {
            this.layer.record.drawn.set(true);
            let bounds = Bounds::new(origin, measured);
            if !this.layer.record.is_hint() {
                window.insert_hitbox(bounds, HitboxBehavior::BlockMouse);
                this.layer.set_part(this.part, Some(bounds));
            }
            content.prepaint_at(origin, window, cx);
            this.visible = true;
        } else {
            this.layer.set_part(this.part, None);
            if this.part == 0 {
                this.layer.record.drawn.set(false);
                this.layer.forget_nested_bounds(cx);
            }
        }
        cx.global_mut::<Layers>().nesting.pop();
        this.content = Some(content);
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
        let this = &mut self.0;
        let Some(content) = this.content.as_mut() else {
            return;
        };
        if let Some(listener) = this.on_outside_press.take() {
            let layer = this.layer.clone();
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture
                    && layer.is_open()
                    && !layer.is_inert(cx)
                    && !layer.owns(event.position, cx)
                {
                    listener(event, window, cx);
                }
            });
        }
        if this.visible {
            content.paint(window, cx);
        }
    }
}

pub(crate) fn rect(bounds: Bounds<Pixels>) -> Rect {
    Rect::new(
        bounds.left().into(),
        bounds.top().into(),
        bounds.size.width.into(),
        bounds.size.height.into(),
    )
}

pub(crate) fn extent(size: Size<Pixels>) -> (f32, f32) {
    (size.width.into(), size.height.into())
}

pub(crate) fn position((left, top): (f32, f32)) -> Point<Pixels> {
    point(px(left), px(top))
}

/// An invisible child that reports the bounds of its positioned parent before painting.
pub(crate) fn overlay_probe(
    measure: impl FnOnce(Bounds<Pixels>, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    canvas(measure, |_, _, _, _| {})
        .absolute()
        .top_0()
        .left_0()
        .size_full()
}
