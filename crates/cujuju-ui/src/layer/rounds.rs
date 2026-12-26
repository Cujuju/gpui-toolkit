//! Keeps the surface painted on top the one that takes a press.
//!
//! GPUI places queued elements in rounds, one for each level of nesting, and a press goes to
//! whatever was placed last. Painting follows priority instead. A surface therefore takes its
//! priority from the round it is placed in, then from its opening order.
//!
//! Newer surfaces wait for older ones, so that they land on top. Rounds are limited, so each
//! surface has a deadline that leaves enough for what is nested in it and for newer dialogs. A
//! dialog always waits until its deadline, so that it also lands on top of what other code queues.
//! It waits one round more if a surface beneath it was placed just then, for what that one queues.
//!
//! What cannot be placed beneath a newer dialog, or in any round, is suspended: it stays open but
//! hidden until there is room.

use super::{LayerKind, Layers, Record, no_space};
use crate::popup_menu::MENU_PRIORITY;
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Pixels, Point, Window, WindowId,
};
use std::{
    cell::Cell,
    rc::{Rc, Weak},
};

/// GPUI panics when elements are queued beyond this round.
const GPUI_ROUNDS: usize = 10;
/// Left for content that queues elements of its own, and for an ancestor that was queued before
/// any surface could count its round.
const SPARE_ROUNDS: usize = 2;
const LAST_ROUND: usize = GPUI_ROUNDS - SPARE_ROUNDS;

/// Where counting from the page begins, which decides how far it can go on.
#[derive(Clone, Copy)]
pub(crate) enum Page {
    /// In the root element of the window, so the count is exact.
    Root,
    /// Wherever a host renders a dialog. Other code may defer that place itself.
    Dialog,
}

impl Page {
    /// The last round to count while no surface is queued.
    fn search(self) -> usize {
        match self {
            Page::Root => GPUI_ROUNDS,
            Page::Dialog => LAST_ROUND,
        }
    }
}

/// More than the surfaces that one run opens, so a later round always has the higher priority.
const ROUND_STRIDE: usize = 1 << (usize::BITS / 2);

/// Runs before every surface of its round.
const MARKER_PRIORITY: usize = 0;

#[derive(Default)]
pub(super) struct Rounds {
    /// The round being placed, or 0 for the page itself.
    current: usize,
    /// Held by the marker of the next round while it is queued. Any other marker is void.
    next: Weak<()>,
    /// Counting began on the page and goes on until this round, or 0.
    search: usize,
    /// Counting has stopped, so the round of what comes now is unknown.
    ended: bool,
    /// Windows whose frame is to be checked for reused surfaces.
    checks: Vec<WindowId>,
}

/// Where a surface is placed, as far as known from the last frame that placed it.
pub(super) struct Placement {
    /// The round that reached its place in the tree.
    declared: Cell<usize>,
    /// Rounds from the surface around it, or from the page.
    step: Cell<usize>,
    /// The round it was placed in, or 0 if not since it opened.
    round: Cell<usize>,
    /// The last round it may wait for.
    deadline: Cell<usize>,
    /// Order in which it was painted, and in which it takes presses.
    rank: Cell<usize>,
    /// Hidden for want of a round. It still takes part, so that it returns when there is room.
    pub suspended: Cell<bool>,
    /// Declared in this frame. GPUI may instead reuse the view around it.
    declared_now: Cell<bool>,
}

impl Default for Placement {
    fn default() -> Self {
        Self {
            declared: Cell::new(0),
            step: Cell::new(1),
            round: Cell::new(0),
            deadline: Cell::new(LAST_ROUND),
            rank: Cell::new(0),
            suspended: Cell::new(false),
            declared_now: Cell::new(false),
        }
    }
}

impl Placement {
    /// Forgets the last opening.
    pub fn reset(&self) {
        self.declared.set(0);
        self.round.set(0);
        self.deadline.set(LAST_ROUND);
        self.suspended.set(false);
    }

    pub fn rank(&self) -> usize {
        self.rank.get()
    }
}

/// Paints over the page's own deferred content, whatever its opening order.
pub(super) fn priority(record: &Record, round: usize) -> usize {
    MENU_PRIORITY + round * ROUND_STRIDE + record.order.get().unwrap_or_default()
}

/// Starts counting rounds from the page. Call while placing an element that no other code defers.
pub(crate) fn mark_page(page: Page, window: &mut Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    if cx
        .default_global::<Layers>()
        .taking_part(id)
        .next()
        .is_none()
    {
        return;
    }
    check_reuse(window, cx);
    if let Page::Root = page {
        correct_start(window, cx);
    }
    let rounds = &mut cx.global_mut::<Layers>().rounds;
    if rounds.current > 0 || rounds.search >= page.search() {
        return;
    }
    rounds.search = page.search();
    if let Page::Root = page {
        // A count that began in a cached view would be reused along with it, and be lost.
        rounds.next = Weak::new();
    }
    mark_next(window, cx);
}

/// The first surface of a frame counts from its last known round. The root element shows whether
/// that was wrong, such as after its view has left deferred content.
fn correct_start(window: &Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    let layers = cx.global_mut::<Layers>();
    if std::mem::take(&mut layers.rounds.current) == 0 {
        return;
    }
    for (_, record) in layers.all_in(id) {
        if record.placement.declared_now.get() {
            record.placement.declared.set(0);
        }
    }
    refresh(window, cx);
}

/// Draws again without reuse if GPUI reused a surface in this frame. Its view may have moved to
/// other rounds, but it keeps the priorities it had, and a surface without room stays hidden.
/// This needs an element of ours in the frame.
fn check_reuse(window: &Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    let checks = &mut cx.global_mut::<Layers>().rounds.checks;
    if checks.contains(&id) {
        return;
    }
    checks.push(id);
    window.defer(cx, move |window, cx| {
        let layers = cx.global_mut::<Layers>();
        layers.rounds.checks.retain(|window| *window != id);
        let (mut open, mut reused, mut waits) = (0, false, false);
        for (_, record) in layers.all_in(id) {
            let declared = record.placement.declared_now.replace(false);
            if record.drawn.get() || record.placement.suspended.get() {
                open += 1;
                reused |= !declared;
                waits |= !declared && record.placement.suspended.get();
            }
        }
        // A single one has no other to be ordered against, but may have room now.
        if waits || (reused && open > 1) {
            window.refresh();
        }
    });
}

/// Called where a surface is declared. Returns the first round that can place it, if any is left.
pub(super) fn declare(record: &Record, window: &Window, cx: &mut App) -> Option<usize> {
    record.placement.declared_now.set(true);
    check_reuse(window, cx);
    let rounds = &mut cx.global_mut::<Layers>().rounds;
    let known = record.placement.declared.get();
    let marked = rounds.next.strong_count() > 0;
    if rounds.ended && !marked {
        return None;
    }
    if rounds.current == 0 && !marked && rounds.search == 0 {
        // The first surface of this frame. Others count from the same round.
        rounds.current = known;
    }
    // An ancestor queued by other code may run before the marker of its round.
    let early = marked && known == rounds.current + 1;
    let declared = rounds.current + usize::from(early);
    record.placement.declared.set(declared);
    let outer = record.outer.borrow().upgrade();
    let around = outer.map_or(0, |outer| outer.placement.round.get());
    // Until its turn shows whether an ancestor ran early, the real round may be one later.
    let unsure = marked && !early && around != rounds.current;
    let first = declared + 1;
    record
        .placement
        .step
        .set(first.saturating_sub(around).max(1));
    (first + usize::from(unsure) <= GPUI_ROUNDS).then_some(first)
}

/// What to do with a surface whose turn has come in the round it was queued for.
pub(super) enum Turn {
    Place,
    /// Queue it again, for this round.
    Wait(usize),
    /// Leave it out, because a newer dialog has been placed.
    Suspend,
}

pub(super) fn take_turn(
    record: &Rc<Record>,
    queued_for: usize,
    window: &Window,
    cx: &mut App,
) -> Turn {
    let now = cx.global::<Layers>().rounds.current;
    if cx.global::<Layers>().is_dialog_placed_above(record, now) {
        return Turn::Suspend;
    }
    let placement = &record.placement;
    let mut last = placement.deadline.get();
    last += usize::from(cx.global::<Layers>().may_wait_longer(record, now));
    let miscounted = now != queued_for;
    if miscounted {
        placement.declared.set(now.saturating_sub(1));
        refresh(window, cx);
    }
    let waits = miscounted
        || record.kind == LayerKind::Modal
        || cx.global::<Layers>().has_older_to_place(record, now);
    if waits && now < last {
        return Turn::Wait(now + 1);
    }
    placement.rank.set(priority(record, queued_for));
    placement.round.set(now);
    Turn::Place
}

/// Draws another frame, once this one is done.
pub(super) fn refresh(window: &Window, cx: &mut App) {
    window.defer(cx, |window, _| window.refresh());
}

/// Draws surfaces that wait for room, if there are any.
pub(super) fn refresh_suspended(window: &Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    let waiting = |(_, record): (usize, Rc<Record>)| record.placement.suspended.get();
    if cx.global::<Layers>().all_in(id).any(waiting) {
        refresh(window, cx);
    }
}

impl Record {
    fn is_inside(&self, other: &Rc<Record>) -> bool {
        let outer = self.outer.borrow().upgrade();
        outer.is_some_and(|outer| Rc::ptr_eq(&outer, other) || outer.is_inside(other))
    }
}

impl Layers {
    /// Whether an older surface is still to be placed. One in a view that GPUI reuses is not
    /// queued by us, but it returns in the same round.
    fn has_older_to_place(&self, record: &Rc<Record>, now: usize) -> bool {
        let order = record.order.get().unwrap_or_default();
        self.taking_part(record.window.get().window_id())
            .any(|(other, older)| {
                let round = older.placement.round.get();
                other < order
                    && (older.is_pending() || round == 0 || round > now)
                    && !older.is_inside(record)
            })
    }

    /// Whether a surface gets one of the spare rounds. What a surface queues itself lands one
    /// round after it, so the front dialog avoids the round in which one beneath it was placed.
    fn may_wait_longer(&self, record: &Record, now: usize) -> bool {
        let order = record.order.get().unwrap_or_default();
        let mut others = self.taking_part(record.window.get().window_id());
        if record.kind != LayerKind::Modal {
            // Newer than the dialog, so it follows.
            return others.any(|(other, dialog)| {
                other < order && dialog.kind == LayerKind::Modal && dialog.is_pending()
            });
        }
        let (newer, older): (Vec<_>, Vec<_>) = others
            .filter(|(other, _)| *other != order)
            .partition(|(other, _)| *other > order);
        let is_front = newer
            .iter()
            .all(|(_, other)| other.kind != LayerKind::Modal);
        let placed_now = |older: &Record| older.placement.round.get() == now && !older.is_pending();
        is_front && older.iter().any(|(_, older)| placed_now(older))
    }

    /// Whether a newer dialog went into an earlier round, or waits only for what surfaces beneath
    /// it queue. Placed now, this surface would take its presses.
    fn is_dialog_placed_above(&self, record: &Rc<Record>, now: usize) -> bool {
        let order = record.order.get().unwrap_or_default();
        self.open_in(record.window.get().window_id())
            .any(|(other, dialog)| {
                let is_above = match dialog.is_pending() {
                    true => now > dialog.placement.deadline.get(),
                    false => (1..now).contains(&dialog.placement.round.get()),
                };
                dialog.kind == LayerKind::Modal
                    && other > order
                    && is_above
                    && !record.is_inside(&dialog)
            })
    }

    /// Surfaces that need a round: those on screen and those that wait for room.
    fn taking_part(&self, window: WindowId) -> impl Iterator<Item = (usize, Rc<Record>)> {
        self.all_in(window)
            .filter(|(_, record)| !record.is_hidden() || record.placement.suspended.get())
    }

    /// Whether to count the round after this one.
    fn goes_on(&self, window: WindowId) -> bool {
        let now = self.rounds.current;
        // Surfaces inside content that other code defers come in later rounds.
        if now < self.rounds.search {
            return true;
        }
        if now < LAST_ROUND {
            // A dialog queues each marker it waits for. This one may be in a cached view, where
            // GPUI would reuse all that follow it, also after the view has moved.
            return self
                .all_in(window)
                .any(|(_, record)| record.is_pending() && record.kind != LayerKind::Modal);
        }
        // The last rounds are counted only for what is known to need them.
        let waiting =
            |record: &Rc<Record>| record.is_pending() && !self.is_dialog_placed_above(record, now);
        self.taking_part(window)
            .filter_map(|(_, record)| record.outer.borrow().upgrade())
            .any(|outer| waiting(&outer))
    }

    /// Gives each open surface the last round that leaves enough for what must follow it.
    fn set_deadlines(&self, window: WindowId) {
        let mut open: Vec<_> = self.taking_part(window).collect();
        open.sort_by_key(|(order, _)| std::cmp::Reverse(*order));
        // Newer surfaces that no frame has reached yet. Each may be nested in the one before.
        let mut unknown = 0;
        for (_, record) in &open {
            let deadline = LAST_ROUND.saturating_sub(unknown).max(1);
            record.placement.deadline.set(deadline);
            unknown += usize::from(!record.in_tree.get());
        }
        // Deadlines only get earlier, so this ends.
        loop {
            let mut changed = false;
            let mut limit = |record: &Record, deadline: usize| {
                if deadline < record.placement.deadline.get() {
                    record.placement.deadline.set(deadline);
                    changed = true;
                }
            };
            let (mut newest, mut modal) = (LAST_ROUND, LAST_ROUND);
            for (_, record) in &open {
                limit(record, modal);
                if record.kind == LayerKind::Modal {
                    limit(record, newest);
                    modal = record.placement.deadline.get();
                }
                let deadline = record.placement.deadline.get();
                newest = newest.min(deadline);
                if let Some(outer) = record.outer.borrow().upgrade() {
                    let step = record.placement.step.get();
                    limit(&outer, deadline.saturating_sub(step).max(1));
                }
            }
            if !changed {
                return;
            }
        }
    }
}

/// Queues the marker that counts the next round, unless it is queued already.
pub(super) fn mark_next(window: &mut Window, cx: &mut App) {
    let rounds = &mut cx.global_mut::<Layers>().rounds;
    if rounds.next.strong_count() > 0 || rounds.current >= GPUI_ROUNDS {
        return;
    }
    let token = Rc::default();
    rounds.next = Rc::downgrade(&token);
    let mut marker: AnyElement = Marker(Some(token)).into_any_element();
    marker.layout_as_root(AvailableSpace::min_size(), window, cx);
    window.defer_draw(marker, Point::default(), MARKER_PRIORITY, None);
}

struct Marker(Option<Rc<()>>);

impl Element for Marker {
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
        let id = window.window_handle().window_id();
        let token = self.0.take();
        let layers = cx.global_mut::<Layers>();
        let next = layers.rounds.next.upgrade();
        if !token
            .zip(next)
            .is_some_and(|(token, next)| Rc::ptr_eq(&token, &next))
        {
            return;
        }
        layers.rounds.next = Weak::new();
        layers.rounds.current += 1;
        layers.set_deadlines(id);
        let goes_on = layers.goes_on(id);
        let waiting = layers.all_in(id).any(|(_, record)| record.is_pending());
        let rounds = &mut layers.rounds;
        rounds.ended = !goes_on && (rounds.current >= LAST_ROUND || rounds.search > 0 && !waiting);
        if goes_on {
            mark_next(window, cx);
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
        cx: &mut App,
    ) {
        // Every element is placed before the first is painted, so the next frame starts here.
        let rounds = &mut cx.global_mut::<Layers>().rounds;
        rounds.current = 0;
        rounds.search = 0;
        rounds.ended = false;
    }
}
