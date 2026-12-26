//! Keeps the surface painted on top the one that takes a press.
//!
//! GPUI places queued elements in rounds, one for each level of nesting, and a press goes to
//! whatever was placed last. Painting follows priority instead. A surface therefore takes its
//! priority from the round it is placed in, then from its opening order.
//!
//! Newer surfaces wait for older ones, so that they land on top. Rounds are limited, so each
//! surface has a deadline that leaves enough for what is nested in it and for newer dialogs.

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

/// More than the surfaces that one run opens, so a later round always has the higher priority.
const ROUND_STRIDE: usize = 1 << (usize::BITS / 2);

/// Runs before every surface of its round.
const MARKER_PRIORITY: usize = 0;

#[derive(Default)]
pub(super) struct Rounds {
    /// The round being placed, or 0 for the page itself.
    current: usize,
    /// Held by the marker of the next round while it is queued.
    next: Weak<()>,
    /// Cloned by each queued part of a surface.
    queued: Rc<()>,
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
}

impl Default for Placement {
    fn default() -> Self {
        Self {
            declared: Cell::new(0),
            step: Cell::new(1),
            round: Cell::new(0),
            deadline: Cell::new(LAST_ROUND),
            rank: Cell::new(0),
        }
    }
}

impl Placement {
    /// Forgets the last opening.
    pub fn reset(&self) {
        self.declared.set(0);
        self.round.set(0);
        self.deadline.set(LAST_ROUND);
    }

    pub fn rank(&self) -> usize {
        self.rank.get()
    }
}

/// Paints over the page's own deferred content, whatever its opening order.
pub(super) fn priority(record: &Record, round: usize) -> usize {
    MENU_PRIORITY + round * ROUND_STRIDE + record.order.get().unwrap_or_default()
}

/// Called where a surface is declared. Returns the first round that can place it.
pub(super) fn declare(record: &Record, cx: &mut App) -> usize {
    let rounds = &mut cx.global_mut::<Layers>().rounds;
    let known = record.placement.declared.get();
    let marked = rounds.next.strong_count() > 0;
    if rounds.current == 0 && !marked {
        // The first surface of this frame. Others count from the same round.
        rounds.current = known;
    }
    // An ancestor queued by other code may run before the marker of its round.
    let early = marked && known == rounds.current + 1;
    let declared = rounds.current + usize::from(early);
    record.placement.declared.set(declared);
    let outer = record.outer.borrow().upgrade();
    let around = outer.map_or(0, |outer| outer.placement.round.get());
    let first = declared + 1;
    record
        .placement
        .step
        .set(first.saturating_sub(around).max(1));
    first
}

/// Held by a queued part of a surface.
pub(super) fn queue(window: &mut Window, cx: &mut App) -> Rc<()> {
    mark_next(window, cx);
    cx.global::<Layers>().rounds.queued.clone()
}

/// What to do with a surface whose turn has come in the round it was queued for.
pub(super) enum Turn {
    Place,
    /// Queue it again, for this round.
    Wait(usize),
}

pub(super) fn take_turn(
    record: &Rc<Record>,
    queued_for: usize,
    window: &Window,
    cx: &mut App,
) -> Turn {
    // No marker runs after the last round.
    let now = if queued_for > LAST_ROUND {
        queued_for
    } else {
        cx.global::<Layers>().rounds.current
    };
    let placement = &record.placement;
    let miscounted = now != queued_for;
    if miscounted {
        placement.declared.set(now - 1);
        refresh(window, cx);
    }
    let waits = miscounted || cx.global::<Layers>().has_older_to_place(record, now);
    if waits && now < placement.deadline.get() {
        return Turn::Wait(now + 1);
    }
    placement.rank.set(priority(record, queued_for));
    if placement.round.replace(now) != now && cx.global::<Layers>().has_nested(record) {
        // Views inside it that GPUI reused still have the priorities of the old round.
        refresh(window, cx);
    }
    Turn::Place
}

/// Draws another frame, once this one is done.
pub(super) fn refresh(window: &Window, cx: &mut App) {
    window.defer(cx, |window, _| window.refresh());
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
        self.open_in(record.window.get().window_id())
            .any(|(other, older)| {
                let round = older.placement.round.get();
                other < order
                    && (older.is_pending() || round == 0 || round > now)
                    && !older.is_inside(record)
            })
    }

    fn has_nested(&self, record: &Rc<Record>) -> bool {
        self.open_in(record.window.get().window_id())
            .any(|(_, other)| other.is_inside(record))
    }

    /// Gives each open surface the last round that leaves enough for what must follow it.
    fn set_deadlines(&self, window: WindowId) {
        let mut open: Vec<_> = self.all_in(window).collect();
        open.sort_by_key(|(order, _)| std::cmp::Reverse(*order));
        // Any of these may turn out to be nested in any other.
        let unknown = |record: &Record| usize::from(!record.in_tree.get() && !record.is_hidden());
        let all_unknown: usize = open.iter().map(|(_, record)| unknown(record)).sum();
        for (_, record) in &open {
            let others = all_unknown - unknown(record);
            let deadline = LAST_ROUND.saturating_sub(others).max(1);
            record.placement.deadline.set(deadline);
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
fn mark_next(window: &mut Window, cx: &mut App) {
    let rounds = &mut cx.global_mut::<Layers>().rounds;
    if rounds.next.strong_count() > 0 || rounds.current >= LAST_ROUND {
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
        self.0 = None;
        let layers = cx.global_mut::<Layers>();
        layers.rounds.current += 1;
        layers.set_deadlines(window.window_handle().window_id());
        // Other code may have declared surfaces before this ran, which the next marker finds.
        if Rc::strong_count(&layers.rounds.queued) > 1 {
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
        cx.global_mut::<Layers>().rounds.current = 0;
    }
}
