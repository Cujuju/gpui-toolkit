//! Shared ordering, ownership and dismissal for floating surfaces.
//!
//! `rounds` decides when each surface is placed, `presence` follows what is on screen, and `focus`
//! returns focus to what `return_focus` works out. `keys` tells a new key press from a held one.

mod focus;
mod keys;
mod presence;
mod return_focus;
mod rounds;

use crate::hooks::EscapeOwner;
use cujuju_core::overlay::Rect;
pub(crate) use focus::replace_part;
use gpui::{
    AnyElement, AnyWindowHandle, App, AvailableSpace, Bounds, Context, DispatchPhase, Element,
    ElementId, Entity, FocusHandle, Global, GlobalElementId, HitboxBehavior, InspectorElementId,
    KeyUpEvent, KeystrokeEvent, LayoutId, LongPressEvent, MouseDownEvent, MouseEvent,
    MouseMoveEvent, MousePressureEvent, MouseUpEvent, PinchEvent, Pixels, Point, Position,
    ScrollEvent, Size, Style, Subscription, TouchDragEvent, TouchPhase, WeakFocusHandle, Window,
    WindowId, canvas, point, prelude::*, px, size,
};
use keys::Keys;
pub use keys::track_activation_keys;
pub(crate) use keys::{
    current_press, is_activation, is_bound, is_new_activation, lose_sight_of_keys, marks_repeats,
    release_key, tab_arrow, watch_keys, watch_window,
};
use presence::{Released, Stage, end_gestures, release_focus};
use return_focus::ReturnFocus;
pub(crate) use rounds::{Page, mark_page};
use rounds::{Placement, Rounds, Turn};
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

/// Whether an open surface is owed the keyboard while nothing has focus.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum KeyClaim {
    #[default]
    None,
    /// It takes keys without focus.
    List,
    /// It takes focus for one of its parts as soon as it can.
    Waiting,
}

type Close = Box<dyn Fn(&mut Window, &mut App)>;

struct Record {
    /// The window it was last drawn or opened in. A dock can move its panels to other windows.
    window: Cell<AnyWindowHandle>,
    owner: RefCell<EscapeOwner>,
    /// The surface this one was opened from. It closes with that surface.
    parent: RefCell<Weak<Record>>,

    close: Close,
    /// The surface this one is drawn inside.
    outer: RefCell<Weak<Record>>,
    /// False while closed or while its anchor is out of view.
    drawn: Cell<bool>,
    kind: LayerKind,
    /// Opening order. `None` while closed.
    order: Cell<Option<usize>>,
    /// Its order when it last closed.
    closed_order: Cell<usize>,
    /// When it last came on screen, by `Layers::last_shown`.
    shown_at: Cell<usize>,
    /// Changes with each opening and each window, unlike `order`, which also changes when a
    /// dialog comes to the front.
    session: Cell<usize>,
    /// How often it has left the screen.
    absences: Cell<usize>,
    /// Set once a frame has shown which surface is around it.
    in_tree: Cell<bool>,
    placement: Placement,
    /// Cloned by each part that GPUI has queued and not yet placed.
    pending: Rc<()>,
    bounds: RefCell<Vec<Bounds<Pixels>>>,
    return_focus: RefCell<ReturnFocus>,
    /// What was given focus in here again, until a frame shows whether it is still there.
    regained: RefCell<Weak<FocusHandle>>,
    key_claim: Cell<KeyClaim>,
    /// Whether the pointer has moved since this surface was drawn.
    pointer_moved: Cell<bool>,
    /// True while a long press is being handled. A touch shows a tooltip without moving first.
    long_press: Cell<bool>,
    stage: Cell<Stage>,
    /// The element state that last drew this surface.
    presence: RefCell<Weak<()>>,
    /// Set once a hidden surface has given up focus.
    released: RefCell<Option<Released>>,
    /// Takes focus each time a dialog appears.
    first_focus: RefCell<Option<FocusHandle>>,
    /// The parts that may hold focus.
    scopes: RefCell<Vec<FocusHandle>>,
    /// Whether focus was in `scopes` when the hint was last drawn.
    holds_focus: Cell<bool>,
    /// What had focus in the window when this was last drawn.
    last_focus: RefCell<Option<WeakFocusHandle>>,
    /// Set while hiding waits a frame for a field that took focus meanwhile.
    waited: Cell<bool>,
}

impl Record {
    fn is_drawn(&self) -> bool {
        let outer = self.outer.borrow().upgrade();
        self.drawn.get() && outer.is_none_or(|outer| outer.is_drawn())
    }

    fn is_pending(&self) -> bool {
        Rc::strong_count(&self.pending) > 1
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
    keys: Keys,
    /// Counts the surfaces that opened or came back into view.
    last_shown: usize,
    rounds: Rounds,
    records: Vec<Weak<Record>>,
    /// Layers whose content is being laid out, outermost first.
    nesting: Vec<Rc<Record>>,
    /// Escape owners of those layers and of surfaces from other modules around them.
    owners: Vec<EscapeOwner>,
}

impl Global for Layers {}

/// Set each time a dialog opens, so that gestures on the page can end.
pub(crate) struct ModalOpened;

impl Global for ModalOpened {}

impl Layers {
    /// Surfaces that can take input or block others. Hidden ones cannot.
    fn open_in(&self, window: WindowId) -> impl Iterator<Item = (usize, Rc<Record>)> {
        self.all_in(window)
            .filter(|(_, record)| !record.is_hidden())
    }

    fn all_in(&self, window: WindowId) -> impl Iterator<Item = (usize, Rc<Record>)> {
        self.records
            .iter()
            .filter_map(Weak::upgrade)
            .filter_map(move |record| {
                let order = record.order.get()?;
                (record.window.get().window_id() == window).then_some((order, record))
            })
    }
}

/// Lays out content of a surface from another module. A press in a layer opened from it then
/// belongs to `owner` as well.
pub(crate) fn inside<R>(
    owner: &EscapeOwner,
    window: &mut Window,
    cx: &mut App,
    layout: impl FnOnce(&mut Window, &mut App) -> R,
) -> R {
    cx.default_global::<Layers>().owners.push(owner.clone());
    let result = layout(window, cx);
    cx.global_mut::<Layers>().owners.pop();
    result
}

/// Whether a dialog covers the page.
pub(crate) fn modal_open(window: &Window, cx: &App) -> bool {
    let id = window.window_handle().window_id();
    cx.try_global::<Layers>().is_some_and(|layers| {
        layers
            .open_in(id)
            .any(|(_, record)| record.kind == LayerKind::Modal)
    })
}

pub(crate) fn newest_order(cx: &App) -> usize {
    cx.try_global::<Layers>()
        .map_or(0, |layers| layers.last_order)
}

/// The newest layer that a native tooltip shown now can belong to. Until the pointer moves over
/// a dialog, such a tooltip was started by something beneath it.
pub(crate) fn hint_order(window: &Window, cx: &App) -> usize {
    let Some(layers) = cx.try_global::<Layers>() else {
        return 0;
    };
    layers
        .open_in(window.window_handle().window_id())
        .filter(|(_, record)| {
            let used = record.pointer_moved.get() || record.long_press.get();
            record.kind == LayerKind::Modal && !used
        })
        .map(|(order, _)| order - 1)
        .min()
        .unwrap_or(layers.last_order)
}

/// Whether a dialog newer than `order` is open.
pub(crate) fn modal_above(order: usize, window: &Window, cx: &App) -> bool {
    let id = window.window_handle().window_id();
    cx.try_global::<Layers>().is_some_and(|layers| {
        layers
            .open_in(id)
            .any(|(other, record)| other > order && record.kind == LayerKind::Modal)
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

    pub fn with_close(
        kind: LayerKind,
        window: &Window,
        cx: &mut App,
        close: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        let record = Rc::new(Record {
            window: Cell::new(window.window_handle()),
            owner: RefCell::new(EscapeOwner::new(window, cx)),
            parent: RefCell::default(),
            close: Box::new(close),
            outer: RefCell::default(),
            drawn: Cell::default(),
            absences: Cell::default(),
            kind,
            order: Cell::default(),
            closed_order: Cell::default(),
            shown_at: Cell::default(),
            session: Cell::default(),
            in_tree: Cell::default(),
            placement: Placement::default(),
            pending: Rc::default(),
            bounds: RefCell::default(),
            return_focus: RefCell::default(),
            regained: RefCell::default(),
            key_claim: Cell::default(),
            pointer_moved: Cell::default(),
            long_press: Cell::default(),
            stage: Cell::default(),
            presence: RefCell::default(),
            released: RefCell::default(),
            first_focus: RefCell::default(),
            scopes: RefCell::default(),
            holds_focus: Cell::default(),
            last_focus: RefCell::default(),
            waited: Cell::default(),
        });
        let layers = cx.default_global::<Layers>();
        layers.records.retain(|record| record.strong_count() > 0);
        layers.records.push(Rc::downgrade(&record));
        Self { record }
    }

    /// Also true while a hidden parent keeps it off screen.
    pub fn is_open(&self) -> bool {
        self.record.order.get().is_some()
    }

    /// Open, and not known to be off screen.
    pub fn is_present(&self) -> bool {
        self.is_open() && !self.record.is_hidden()
    }

    pub fn open(&self, window: &mut Window, cx: &mut App) {
        if self.is_open() {
            return;
        }
        self.enter(window, cx);
        self.record.set_stage(Stage::Opened);
        self.record.released.take();
        self.register(cx);
        self.record.new_session();
        self.record.placement.reset();
        self.record.pointer_moved.set(false);
        self.record.holds_focus.set(false);
        self.record.waited.set(false);
        let focused = ReturnFocus::current(&self.record, window, cx);
        *self.record.return_focus.borrow_mut() = focused;
        // Older layers inside cached views must report how many rounds they need.
        window.refresh();
        self.check_next_frame(window);
        if self.record.kind == LayerKind::Modal {
            end_gestures(window, cx);
        }
    }

    /// Joins the front of the window. Registering here, not while drawing, keeps Escape in
    /// opening order.
    fn register(&self, cx: &mut App) {
        let layers = cx.default_global::<Layers>();
        layers.last_order += 1;
        self.record.order.set(Some(layers.last_order));
        self.note_shown(cx);
        if self.record.kind != LayerKind::Label {
            self.owner().open(None, self.record.is_hint());
        }
        if !self.record.is_hint() {
            lose_sight_of_keys(cx);
        }
    }

    fn note_shown(&self, cx: &mut App) {
        let layers = cx.default_global::<Layers>();
        layers.last_shown += 1;
        self.record.shown_at.set(layers.last_shown);
    }

    /// Follows the view that holds this layer into another window.
    fn enter(&self, window: &Window, cx: &mut App) {
        if self.is_in(window) {
            return;
        }
        self.owner().close();
        self.leave_window(cx);
        self.record.window.set(window.window_handle());
        *self.record.owner.borrow_mut() = EscapeOwner::new(window, cx);
        self.record.bounds.borrow_mut().clear();
        self.record.new_session();
        self.record.leave_screen();
        self.record.set_stage(Stage::Opened);
        self.record.released.take();
        if !self.is_open() {
            return;
        }
        self.register(cx);
        if self.record.kind == LayerKind::Modal {
            window.defer(cx, end_gestures);
        }
        // An open dialog takes focus in its new window as well.
        if let Some(first) = self.record.first_focus.borrow().clone() {
            let focused = ReturnFocus::current(&self.record, window, cx);
            *self.record.return_focus.borrow_mut() = focused;
            window.defer(cx, move |window, cx| window.focus(&first, cx));
        }
    }

    /// Gives focus back in the window that showed this surface so far.
    fn leave_window(&self, cx: &mut App) {
        let source = self.record.window.get();
        let previous = self.record.return_focus.take();
        if !self.is_open() || self.record.scopes.borrow().is_empty() {
            return;
        }
        let record = self.record.clone();
        // Another window is being drawn now.
        cx.defer(move |cx| {
            source
                .update(cx, |_, window, cx| {
                    record.take_back_focus(&previous, window, cx);
                })
                .ok();
        });
    }

    /// True while a dialog covers the surface around this one, or the page.
    pub fn is_covered(&self, window: &Window, cx: &App) -> bool {
        let outer = self.record.outer.borrow().upgrade();
        let order = outer.and_then(|outer| outer.order.get());
        modal_above(order.unwrap_or_default(), window, cx)
    }

    /// True once a newer panel is on screen, other than one opened from this surface. Until it is
    /// drawn, its parent may be unknown. Dialogs cover a surface instead, and it comes back.
    pub fn is_superseded(&self, window: &Window, cx: &App) -> bool {
        let id = window.window_handle().window_id();
        self.record.order.get().is_some_and(|order| {
            cx.global::<Layers>().open_in(id).any(|(other, record)| {
                other > order
                    && record.kind == LayerKind::Panel
                    && record.is_drawn()
                    && !record.opened_from(&self.record)
            })
        })
    }

    /// Surfaces opened from this one close afterwards, through their own entities.
    pub fn close(&self, window: &mut Window, cx: &mut App) {
        if self.is_open() && self.record.is_hidden() && !self.record.is_hint() {
            release_focus(window, cx);
        }
        let Some(order) = self.record.order.take() else {
            return;
        };
        self.record.closed_order.set(order);
        self.record.drawn.set(false);
        self.record.bounds.borrow_mut().clear();
        self.owner().close();
        if !self.record.is_hint() {
            lose_sight_of_keys(cx);
        }
        // Suspended surfaces may have room now, also those in views that GPUI would reuse.
        rounds::refresh_suspended(window, cx);
        let mut children: Vec<_> = cx
            .global::<Layers>()
            .all_in(self.window_id())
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

    /// Call on every render, also while closed, to learn which surface this one opens from. A
    /// layer that opens while rendering must open first.
    /// `parent` names it when it is not the surface being drawn around this one.
    pub fn place_in_tree(&self, parent: Option<&Layer>, window: &Window, cx: &mut App) {
        self.enter(window, cx);
        let layers = cx.default_global::<Layers>();
        let outer = layers.nesting.last().map(Rc::downgrade).unwrap_or_default();
        let holder = match parent {
            Some(parent) => Some(parent.owner()),
            None => layers.owners.last().cloned(),
        };
        self.owner().set_parent(holder.as_ref());
        *self.record.parent.borrow_mut() = match parent {
            Some(parent) => Rc::downgrade(&parent.record),
            None => outer.clone(),
        };
        *self.record.outer.borrow_mut() = outer;
        if !self.record.in_tree.replace(true) && self.is_open() {
            // Its place decides how long others may wait.
            rounds::refresh(window, cx);
        }
        if self.is_open() && self.record.stage.get() == Stage::Opened {
            let layer = self.clone();
            window.defer(cx, move |window, cx| layer.check_drawn(window, cx));
        }
    }

    pub fn set_key_claim(&self, claim: KeyClaim) {
        self.record.key_claim.set(claim);
    }

    fn window_id(&self) -> WindowId {
        self.record.window.get().window_id()
    }

    pub fn is_in(&self, window: &Window) -> bool {
        self.window_id() == window.window_handle().window_id()
    }

    /// The window that shows the surface now. It may have closed.
    pub fn window(&self) -> AnyWindowHandle {
        self.record.window.get()
    }

    /// Runs in the window that shows the surface now, unless that window has closed.
    pub fn update_window(&self, cx: &mut App, update: impl FnOnce(&mut Window, &mut App)) {
        self.window()
            .update(cx, |_, window, cx| update(window, cx))
            .ok();
    }

    pub fn owner(&self) -> EscapeOwner {
        self.record.owner.borrow().clone()
    }

    /// Records where one part of the surface is. Later parts are dropped until they report again.
    fn set_part(&self, part: usize, bounds: Option<Bounds<Pixels>>) {
        let mut parts = self.record.bounds.borrow_mut();
        parts.truncate(part);
        parts.extend(bounds);
        self.owner().set_bounds(parts.clone());
    }

    /// False while closed, or while this surface or one around it is out of view.
    pub fn is_drawn(&self) -> bool {
        self.record.is_drawn()
    }

    /// Changes when the surface leaves the screen or its window. A touch that began before belongs elsewhere.
    pub fn appearance(&self) -> usize {
        self.record.absences.get()
    }

    /// True while closed, hidden or beneath a dialog.
    pub fn is_inert(&self, cx: &App) -> bool {
        self.record.is_hidden() || self.is_beneath_modal(cx)
    }

    /// True while closed, and while a modal opened later than this layer.
    fn is_beneath_modal(&self, cx: &App) -> bool {
        let Some(order) = self.record.order.get() else {
            return true;
        };
        cx.try_global::<Layers>().is_some_and(|layers| {
            layers
                .open_in(self.window_id())
                .any(|(other, record)| other > order && record.kind == LayerKind::Modal)
        })
    }

    /// Rank of the topmost layer covering a point.
    fn top_rank_at(&self, position: Point<Pixels>, cx: &App) -> Option<usize> {
        cx.try_global::<Layers>()?
            .open_in(self.window_id())
            .filter(|(_, record)| {
                let bounds = record.bounds.borrow();
                bounds.iter().any(|bounds| bounds.contains(&position))
            })
            .map(|(_, record)| record.placement.rank())
            .max()
    }

    /// True when a point belongs to this layer or to a layer opened from it.
    pub fn owns(&self, position: Point<Pixels>, cx: &App) -> bool {
        let top = self.top_rank_at(position, cx);
        cx.global::<Layers>()
            .open_in(self.window_id())
            .filter(|(_, record)| {
                Rc::ptr_eq(record, &self.record) || record.opened_from(&self.record)
            })
            .any(|(_, record)| {
                top == Some(record.placement.rank()) || record.owner.borrow().owns_above(position)
            })
    }

    /// True when no layer above this one covers the point.
    pub fn is_uncovered(&self, position: Point<Pixels>, cx: &App) -> bool {
        self.top_rank_at(position, cx) <= Some(self.record.placement.rank())
    }
    /// Hidden panels and panels behind the press target must not intercept page input.
    pub fn consume_press(&self, position: Point<Pixels>, window: &mut Window, cx: &mut App) {
        if self.is_drawn() && self.is_uncovered(position, cx) {
            window.prevent_default();
            cx.stop_propagation();
        }
    }
}

/// Surfaces on screen in this window, without hints.
fn surfaces(window: &Window, cx: &App) -> Vec<Rc<Record>> {
    let id = window.window_handle().window_id();
    let layers = cx.try_global::<Layers>();
    let open = layers.into_iter().flat_map(|layers| layers.open_in(id));
    open.map(|(_, record)| record)
        .filter(|record| !record.is_hint())
        .collect()
}

/// A time to pass to `is_shown_since`.
pub(crate) fn last_shown(cx: &App) -> usize {
    cx.try_global::<Layers>()
        .map_or(0, |layers| layers.last_shown)
}

/// Whether a surface has come on screen since `time`. A list gets the keys while nothing has
/// focus, so nothing else may take focus unasked.
pub(crate) fn is_shown_since(time: usize, window: &Window, cx: &App) -> bool {
    let mut surfaces = surfaces(window, cx).into_iter();
    surfaces.any(|record| record.shown_at.get() > time)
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
pub(crate) fn watch_release<T: Overlay>(cx: &mut Context<T>) -> Subscription {
    cx.on_release(|this, cx| {
        let layer = this.layer().clone();
        let scopes = this.focus_scopes();
        if !layer.is_open() {
            return;
        }
        layer.update_window(cx, |window, cx| {
            // On unmount the old focus tree is gone. A retained child may have taken
            // focus since the last paint. Closing removes this record before a visibility retry.
            let stranded = layer.record.kind == LayerKind::Modal
                && !layer.is_beneath_modal(cx)
                && layer.record.holds_focus.get()
                && window
                    .focused(cx)
                    .is_some_and(|focus| layer.record.stranded(&focus, window));
            if stranded || scopes.iter().any(|scope| scope.is_focused(window)) {
                window.blur(cx);
            }
            layer.close(window, cx);
            layer.restore_focus(window, cx);
        });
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
    /// The round it is queued for.
    round: usize,
    /// Held while queued.
    pending: Option<Rc<()>>,
    presses: bool,
    occlude_backdrop: bool,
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
    Floating {
        layer: layer.clone(),
        round: 0,
        pending: None,
        presses: !layer.record.is_hint(),
        occlude_backdrop: false,
        part: 0,
        content: Some(content.into_any_element()),
        place: Some(Box::new(place)),
        on_outside_press: None,
        visible: false,
    }
}

impl Floating {
    pub fn occlude_backdrop(mut self, occlude: bool) -> Self {
        self.occlude_backdrop = occlude;
        self
    }

    /// Orders the panels of a surface that has several, such as a menu and its submenus.
    pub fn part(mut self, part: usize) -> Self {
        self.part = part;
        self
    }

    /// Makes a hint count as part of the surface it opened from, so its controls can be pressed.
    pub fn takes_presses(mut self, presses: bool) -> Self {
        self.presses |= presses;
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

    /// Draws this in `round`, which must be the next one. Newer layers wait until it is placed.
    fn queue(mut self, round: usize, window: &mut Window, cx: &mut App) {
        let priority = rounds::priority(&self.layer.record, round);
        self.round = round;
        self.pending = Some(self.layer.record.pending.clone());
        rounds::mark_next(window, cx);
        let mut element = FloatingElement(self).into_any_element();
        element.layout_as_root(AvailableSpace::min_size(), window, cx);
        window.defer_draw(element, Point::default(), priority, None);
    }
}

impl IntoElement for Floating {
    type Element = Declared;

    fn into_element(self) -> Declared {
        // The first part stands for the whole surface.
        let record = Rc::as_ptr(&self.layer.record);
        let id = (self.part == 0).then(|| ("layer", record as usize).into());
        Declared {
            id,
            floating: Some(self),
        }
    }
}

/// The surface takes no space where it is declared.
fn no_space(window: &mut Window, cx: &mut App) -> LayoutId {
    let style = Style {
        position: Position::Absolute,
        size: size(px(0.).into(), px(0.).into()),
        ..Default::default()
    };
    window.request_layout(style, [], cx)
}

/// Queues a surface from its place in the tree. A surface inside a hidden one is never queued.
pub(crate) struct Declared {
    id: Option<ElementId>,
    floating: Option<Floating>,
}

impl Element for Declared {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        self.id.clone()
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
        (no_space(window, cx), ())
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(floating) = self.floating.take() {
            if let Some(id) = id {
                floating.layer.track(id, window, cx);
            }
            match rounds::declare(&floating.layer.record, window, cx) {
                Some(round) => floating.queue(round, window, cx),
                None => floating.layer.suspend(floating.part, window, cx),
            }
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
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
        (no_space(window, cx), ())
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
        let turn = rounds::take_turn(&this.layer.record, this.round, window, cx);
        if let Turn::Suspend = turn {
            this.layer.suspend(this.part, window, cx);
            this.pending = None;
            return;
        }
        if let Turn::Wait(round) = turn {
            let later = Floating {
                layer: this.layer.clone(),
                round,
                pending: None,
                presses: this.presses,
                occlude_backdrop: this.occlude_backdrop,
                part: this.part,
                content: Some(content),
                place: Some(place),
                on_outside_press: this.on_outside_press.take(),
                visible: false,
            };
            later.queue(round, window, cx);
            this.pending = None;
            return;
        }

        this.pending = None;
        let layers = cx.global_mut::<Layers>();
        layers.nesting.push(this.layer.record.clone());
        layers.owners.push(this.layer.owner());
        let natural = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        let widest = content.layout_as_root(natural, window, cx).width.ceil();
        // Text wraps only when the available width is known.
        let wrapped = size(widest.into(), AvailableSpace::MaxContent);
        let measured = content.layout_as_root(wrapped, window, cx);
        if let Some(origin) = place(measured, window, cx) {
            if this.part == 0 {
                this.layer.mark_drawn(window, cx);
                // Insert before panel hitboxes so the menu and its descendants still receive input.
                if this.occlude_backdrop {
                    window.insert_hitbox(
                        Bounds::new(Default::default(), window.viewport_size()),
                        HitboxBehavior::BlockMouse,
                    );
                }
            }
            let bounds = Bounds::new(origin, measured);
            if this.presses {
                window.insert_hitbox(bounds, HitboxBehavior::BlockMouse);
                this.layer.set_part(this.part, Some(bounds));
            }
            content.prepaint_at(origin, window, cx);
            this.visible = true;
        } else {
            this.layer.set_part(this.part, None);
            if this.part == 0 {
                this.layer.mark_unplaced(window, cx);
            }
        }
        let layers = cx.global_mut::<Layers>();
        layers.nesting.pop();
        layers.owners.pop();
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
        window.on_key_event(|event: &KeyUpEvent, phase, _, cx| {
            if phase.capture() {
                release_key(&event.keystroke.key, cx);
            }
        });
        if let Some(listener) = this.on_outside_press.take() {
            let layer = this.layer.clone();
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture
                    // A press also closes a popover whose anchor is out of view.
                    && !layer.is_beneath_modal(cx)
                    && !layer.owns(event.position, cx)
                {
                    listener(event, window, cx);
                }
            });
        }
        if this.layer.record.kind == LayerKind::Modal {
            let moved = this.layer.record.clone();
            let held = moved.clone();
            window.on_mouse_event(move |_: &MouseMoveEvent, _, _, _| moved.pointer_moved.set(true));
            window.on_mouse_event(move |_: &LongPressEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    held.long_press.set(true);
                    let held = held.clone();
                    // A hint that the page scheduled earlier must not count as this press.
                    cx.defer(move |_| held.long_press.set(false));
                }
            });
        }
        if this.visible {
            if this.layer.record.kind == LayerKind::Modal {
                stop_at_modal(window);
            }
            content.paint(window, cx);
        }
    }
}

/// Ends pointer input at a dialog, also where something placed later lies above its hit area.
/// Listeners run in reverse, so call before painting the dialog: only what is beneath misses out.
fn stop_at_modal(window: &mut Window) {
    fn stop<E: MouseEvent>(window: &mut Window) {
        window.on_mouse_event(|_: &E, phase, _, cx| {
            if phase.bubble() {
                cx.stop_propagation();
            }
        });
    }
    // GPUI starts a drag that was pressed earlier on any move, even once the button is up. Hovering
    // ends in each frame instead, or while a press is pending, at the next click.
    stop::<MouseMoveEvent>(window);
    stop::<MouseDownEvent>(window);
    stop::<MouseUpEvent>(window);
    stop::<MousePressureEvent>(window);
    stop::<ScrollEvent>(window);
    stop::<PinchEvent>(window);
    stop::<TouchDragEvent>(window);
    stop::<LongPressEvent>(window);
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

/// Floating roots have zero origin, so GPUI's anchored offset is their final position.
pub(crate) fn menu_position(origin: (f32, f32), round: bool) -> Point<Pixels> {
    let point = position(origin);
    if round {
        point.map(|p| p.round())
    } else {
        point
    }
}

pub(crate) fn position((left, top): (f32, f32)) -> Point<Pixels> {
    point(px(left), px(top))
}

/// An invisible child that tells where each touch begins: first `false`, then `true` if it is inside
/// the positioned parent. GPUI sends the press of a tap only once the touch ends, and no end for a
/// cancelled one. The touch is not claimed, so it can still become a tap or a scroll.
pub(crate) fn watch_touch(
    began: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                let inside = phase.bubble();
                if event.phase == TouchPhase::Started && (!inside || hitbox.is_hovered(window)) {
                    began(inside, window, cx);
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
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
