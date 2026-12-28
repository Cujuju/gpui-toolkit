//! A trigger with a list of choices. The trigger keeps focus while the list is open, so Tab
//! leaves from there and assistive technology follows the active row.

use super::{
    presence::Presence,
    seg_buttons::hint,
    support::{FocusWatch, On, has_focus, pop_out},
};
use crate::{
    a11y::A11yDisabledExt,
    glass::glass_menu,
    hooks::{FocusScrollExt, Reveal},
    layer::{KeyClaim, Overlay},
    popover::{DismissReason, Placement, PopoverState, anchored_popover, popover_anchor},
};
use cujuju_core::list::{ListMove, Typeahead, move_in_list};
use gpui::{
    AccessibleAction, AnyElement, App, Div, ElementId, Entity, FocusHandle, Focusable,
    KeyDownEvent, KeystrokeEvent, MouseButton, Pixels, Point, Role, ScrollHandle, SharedString,
    Stateful, Subscription, Window, div, prelude::*, px,
};
use std::{ops::Deref, rc::Rc};

pub(crate) struct Combo {
    pub popover: Entity<PopoverState>,
    focus: FocusHandle,
    active: Option<SharedString>,
    scroll: ScrollHandle,
    typeahead: Typeahead,
    leaving: bool,
    watch: FocusWatch,
    /// Set once the open list was drawn.
    seen: bool,
    /// Set once the owner was asked to close a list that went out of view.
    asked_to_close: bool,
    presence: Presence,
    /// Set while the owner wants a disabled list open. It hears once that this cannot be.
    refused: bool,
    /// As last rendered, for keys that arrive while nothing has focus.
    list: Option<Rc<List>>,
    _subscriptions: [Subscription; 3],
}

impl Combo {
    pub fn new(window: &mut Window, cx: &mut gpui::Context<Self>) -> Self {
        let popover = cx.new(|cx| PopoverState::new(window, cx));
        popover.read(cx).layer().set_key_claim(KeyClaim::List);
        let focus = cx.focus_handle();
        let this = cx.weak_entity();
        let subscriptions = [
            cx.observe(&popover, |_, _, cx| cx.notify()),
            // Leaving the control closes its list. Focus stays where it went. Focus events arrive
            // while drawing, when a notification would not schedule a frame.
            cx.on_focus_out(&focus, window, |_, _, window, cx| {
                cx.defer_in(window, |combo, window, cx| {
                    if combo.popover.read(cx).is_open() && window.is_window_active() {
                        combo.leaving = true;
                        cx.notify();
                    }
                });
            }),
            cx.intercept_keystrokes(move |event, window, cx| {
                if let Some(state) = this.upgrade() {
                    Self::intercept_key(state, event, window, cx);
                }
            }),
        ];
        Self {
            popover,
            focus,
            active: None,
            scroll: ScrollHandle::new(),
            typeahead: Typeahead::default(),
            leaving: false,
            watch: FocusWatch::default(),
            seen: false,
            asked_to_close: false,
            presence: Presence::default(),
            refused: false,
            list: None,
            _subscriptions: subscriptions,
        }
    }

    /// Handle owner-opened lists without focus and reserve host shortcuts before GPUI dispatches bindings.
    fn intercept_key(
        state: Entity<Self>,
        event: &KeystrokeEvent,
        window: &mut Window,
        cx: &mut App,
    ) {
        let combo = state.read(cx);
        let (popover, list) = (combo.popover.read(cx), combo.list.clone());
        let takes = combo.presence.is_shown()
            && popover.is_open()
            && popover.layer().is_in(window)
            && popover.layer().owner().is_top()
            && !window.default_prevented();
        let Some(list) = list.filter(|_| takes) else {
            return;
        };
        let stroke = &event.keystroke;
        if stroke.key == "escape" && !stroke.modifiers.modified() {
            return;
        }
        let focused = has_focus(window, cx);
        if focused {
            if !combo.focus.is_focused(window) && !popover.focus_handle(cx).is_focused(window) {
                return;
            }
            let tab = list.keys.cycle_tab && crate::layer::tab_arrow(stroke).is_some();
            // Activation needs the original KeyDownEvent so repeats cannot select an item.
            let activation = crate::layer::is_activation(&stroke.key) && !shortcut(stroke);
            if !tab && (!list.keys.consume_unhandled || activation) {
                return;
            }
        }
        let consume = list.keys.consume_unhandled;
        let event = KeyDownEvent {
            keystroke: event.keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        };
        if (Controller { state, list }).key(&event, window, cx) || consume {
            // Closing this list puts another on top, which must not take the same key.
            window.prevent_default();
            cx.stop_propagation();
        }
    }
}

pub(crate) struct ComboRow {
    pub key: SharedString,
    /// What typing searches.
    pub label: SharedString,
    /// A hint, such as why the row is disabled.
    pub title: Option<SharedString>,
    pub enabled: bool,
    pub selected: bool,
}

#[derive(Default, Clone, Copy)]
pub(crate) struct ListKeys {
    pub cycle_tab: bool,
    pub stop_at_ends: bool,
    pub without_typeahead: bool,
    pub consume_unhandled: bool,
}

/// Everything about a combobox except how it looks.
pub(crate) struct ComboSpec {
    pub keys: ListKeys,
    pub id: ElementId,
    pub label: SharedString,
    pub value: SharedString,
    /// The chosen key. Its row may arrive after the list opens.
    pub selected: Option<SharedString>,
    pub rows: Rc<[ComboRow]>,
    pub disabled: bool,
    /// Always have an active row while open, and search by typing.
    pub is_menu: bool,
    pub placement: Placement,
    pub match_trigger_width: bool,
    pub consume_outside_press: bool,
    pub occlude_backdrop: bool,
    pub round_offset: bool,
    pub scroll_panel: bool,
    pub scrollbar: Option<gpui::Hsla>,
    pub anchor_insets: gpui::Edges<gpui::Pixels>,
    pub independent_hover: bool,
    /// Set for a pop-out, which opens this far away on the side that has room.
    pub popout_gap: Option<Pixels>,
    /// Set when the owner decides whether the list is open.
    pub controlled_open: Option<bool>,
    pub on_open_change: Option<On<bool>>,
    pub on_commit: On<usize>,
}

pub(crate) struct ComboView {
    pub focus_visible: bool,
    pub open: bool,
    pub active: Option<usize>,
}

/// What the control was last given.
struct List {
    keys: ListKeys,
    selected: Option<SharedString>,
    rows: Rc<[ComboRow]>,
    is_menu: bool,
    can_open: bool,
    controlled: bool,
    on_open_change: Option<On<bool>>,
    on_commit: On<usize>,
}

/// The control's logic, shared by its event listeners.
#[derive(Clone)]
struct Controller {
    state: Entity<Combo>,
    list: Rc<List>,
}

impl Deref for Controller {
    type Target = List;

    fn deref(&self) -> &List {
        &self.list
    }
}

fn shortcut(stroke: &gpui::Keystroke) -> bool {
    let m = stroke.modifiers;
    m.control || m.alt || m.platform || m.function
}

impl Controller {
    fn is_open(&self, cx: &App) -> bool {
        self.state.read(cx).popover.read(cx).is_open()
    }

    fn request(&self, open: bool, window: &mut Window, cx: &mut App) {
        if open == self.is_open(cx) || (open && !self.can_open) {
            return;
        }
        if open {
            let focus = self.state.read(cx).focus.clone();
            window.focus(&focus, cx);
        }
        if !self.controlled {
            self.apply(open, window, cx);
        }
        if let Some(listener) = &self.on_open_change {
            listener(open, window, cx);
        }
    }

    fn apply(&self, open: bool, window: &mut Window, cx: &mut App) {
        let popover = self.state.read(cx).popover.clone();
        if !open {
            popover.update(cx, |popover, cx| popover.close(window, cx));
            return;
        }
        popover.update(cx, |popover, cx| popover.open(window, cx));
        self.state.update(cx, |combo, _| {
            combo.typeahead.clear();
            combo.seen = false;
            combo.scroll.set_offset(Point::default());
        });
        let selected = self.selected.as_ref();
        let index = self.rows.iter().position(|row| Some(&row.key) == selected);
        if self.is_menu {
            let usable = index.filter(|index| self.rows[*index].enabled);
            self.activate(usable.or_else(|| self.first_enabled()), true, cx);
        } else {
            self.set_active(selected.cloned(), index, cx);
        }
    }

    fn first_enabled(&self) -> Option<usize> {
        self.rows.iter().position(|row| row.enabled)
    }

    fn active(&self, cx: &App) -> Option<usize> {
        let key = self.state.read(cx).active.as_ref()?;
        self.rows.iter().position(|row| row.key == *key)
    }

    fn activate(&self, index: Option<usize>, reveal: bool, cx: &mut App) {
        let key = index.map(|index| self.rows[index].key.clone());
        self.set_active(key, index.filter(|_| reveal), cx);
    }

    fn set_active(&self, key: Option<SharedString>, reveal: Option<usize>, cx: &mut App) {
        self.state.update(cx, |combo, cx| {
            if let Some(index) = reveal {
                combo.scroll.scroll_to_item(index);
            }
            if combo.active != key {
                combo.active = key;
                cx.notify();
            }
        });
    }

    /// A list its owner opened has no focus to return, so the trigger takes it. A press in the list
    /// may have focused the list itself.
    fn focus_trigger(&self, window: &mut Window, cx: &mut App) {
        let combo = self.state.read(cx);
        let panel = combo.popover.focus_handle(cx);
        if !has_focus(window, cx) || panel.contains_focused(window, cx) {
            let focus = combo.focus.clone();
            window.focus(&focus, cx);
        }
    }

    fn commit(&self, index: usize, window: &mut Window, cx: &mut App) {
        if self.can_open && self.rows[index].enabled {
            self.focus_trigger(window, cx);
            (self.on_commit)(index, window, cx);
            self.request(false, window, cx);
        }
    }

    fn moves(&self, key: &str, cx: &mut App) -> bool {
        let movement = match key {
            "down" => ListMove::Next,
            "up" => ListMove::Previous,
            "home" => ListMove::First,
            "end" => ListMove::Last,
            _ => return false,
        };
        let current = self.active(cx);
        let next = move_in_list(self.rows.len(), current, movement, |index| {
            self.rows[index].enabled
        });
        if self.keys.stop_at_ends
            && let (Some(from), Some(to)) = (current, next)
            && ((movement == ListMove::Next && to < from)
                || (movement == ListMove::Previous && to > from))
        {
            return true;
        }
        if next.is_some() {
            self.activate(next, true, cx);
        }
        true
    }

    /// Returns whether the key belonged to the control. One that is out of view takes none.
    fn key(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut App) -> bool {
        if !self.state.read(cx).presence.is_shown() {
            return false;
        }
        let keystroke = &event.keystroke;
        if shortcut(keystroke) {
            return false;
        }
        let key = keystroke.key.as_str();
        let popover = self.state.read(cx).popover.read(cx);
        let owner = popover.layer().owner();
        let covered = owner.is_open() && !owner.is_top();
        let panel = popover.focus_handle(cx);
        if covered {
            // The list above has the keyboard. The trigger still acts as a button.
            let toggles = matches!(key, "enter" | "space") && !panel.contains_focused(window, cx);
            if toggles && !event.is_held {
                self.request(false, window, cx);
            }
            return toggles;
        }
        if panel.contains_focused(window, cx) && !panel.is_focused(window) {
            // Custom row content has focus. It keeps every key that does not move in the list.
            return self.moves(key, cx);
        }
        if !self.is_open(cx) {
            let opens = matches!(key, "down" | "enter" | "space") || (self.is_menu && key == "up");
            if opens && !event.is_held {
                self.request(true, window, cx);
            }
            return opens;
        }
        if self.keys.cycle_tab
            && let Some(arrow) = crate::layer::tab_arrow(keystroke)
        {
            return self.moves(arrow, cx);
        }
        if self.moves(key, cx) {
            return true;
        }
        match key {
            "enter" | "space" => {
                if let Some(index) = self.active(cx).filter(|_| !event.is_held) {
                    self.commit(index, window, cx);
                }
                true
            }
            _ if self.is_menu && !self.keys.without_typeahead => {
                let Some(text) = keystroke
                    .key_char
                    .as_ref()
                    .filter(|text| !text.trim().is_empty())
                else {
                    return false;
                };
                let now = cx.background_executor().now();
                let labels = self
                    .rows
                    .iter()
                    .map(|row| (row.label.as_ref(), row.enabled));
                let found = self
                    .state
                    .update(cx, |combo, _| combo.typeahead.push(text, now, labels));
                if found.is_some() {
                    self.activate(found, true, cx);
                }
                true
            }
            _ => false,
        }
    }
}

/// Renders the control. `face` draws the trigger. `list` draws the rows, the notice above them
/// and the surface around both.
pub(crate) fn combobox(
    spec: ComboSpec,
    window: &mut Window,
    cx: &mut App,
    face: impl FnOnce(&ComboView, &mut Window, &mut App) -> AnyElement,
    list: impl FnOnce(&ComboView, &mut Window, &mut App) -> ComboList,
) -> Reveal<Stateful<Div>> {
    let key = ElementId::from((spec.id.clone(), "combo"));
    let state = window.use_keyed_state(key, cx, Combo::new);
    let list_state = Rc::new(List {
        keys: spec.keys,
        selected: spec.selected,
        is_menu: spec.is_menu,
        can_open: !spec.disabled && (!spec.is_menu || spec.rows.iter().any(|row| row.enabled)),
        controlled: spec.controlled_open.is_some(),
        on_open_change: spec.on_open_change,
        on_commit: spec.on_commit,
        rows: spec.rows,
    });
    let controller = Controller {
        state: state.clone(),
        list: list_state.clone(),
    };
    let refused = spec.controlled_open == Some(true) && !controller.can_open;
    let (newly_refused, refocused) = state.update(cx, |combo, cx| {
        combo.list = Some(list_state);
        let newly_refused = !std::mem::replace(&mut combo.refused, refused) && refused;
        (newly_refused, combo.watch.changed(window, cx) && combo.seen)
    });
    if refocused {
        // A list its owner opened may never have had focus to lose, so this notices focus that went
        // elsewhere. Only the drawn frame knows where that is.
        let state = state.clone();
        window.defer(cx, move |window, cx| {
            state.update(cx, |combo, cx| {
                let panel = combo.popover.focus_handle(cx);
                let inside = [&combo.focus, &panel].map(|focus| focus.contains_focused(window, cx));
                if combo.popover.read(cx).is_open()
                    && window.focused(cx).is_some()
                    && inside == [false; 2]
                    && window.is_window_active()
                {
                    combo.leaving = true;
                    cx.notify();
                }
            });
        });
    }
    let combo = state.read(cx);
    let (popover, focus, scroll) = (
        combo.popover.clone(),
        combo.focus.clone(),
        combo.scroll.clone(),
    );
    // A controlled select must draw and occlude in the frame that consumes the new value.
    if spec.is_menu
        && let Some(wanted) = spec.controlled_open
    {
        let wanted = wanted && controller.can_open;
        if wanted != popover.read(cx).is_open() {
            state.update(cx, |combo, _| combo.leaving = false);
            controller.apply(wanted, window, cx);
        }
    }
    let combo = state.read(cx);
    let (leaving, asked) = (combo.leaving, combo.asked_to_close);
    let shown = popover.read(cx).is_shown();
    let open = popover.read(cx).is_open();
    let seen = open && (shown || combo.seen);
    if seen != combo.seen {
        state.update(cx, |combo, _| combo.seen = seen);
    }

    // Defer owner callbacks until the view is available again.
    let owner_wants = spec.controlled_open;
    let wanted = owner_wants.unwrap_or(open) && controller.can_open;
    let lost = seen && !shown;
    if wanted != open {
        let controller = controller.clone();
        window.defer(cx, move |window, cx| {
            controller
                .state
                .update(cx, |combo, _| combo.leaving = false);
            controller.apply(wanted, window, cx);
            // An owner that decides is told below, or knows already.
            if !wanted
                && owner_wants.is_none()
                && let Some(listener) = &controller.on_open_change
            {
                listener(false, window, cx);
            }
        });
    } else if leaving || lost != asked {
        let controller = controller.clone();
        window.defer(cx, move |window, cx| {
            let shown = controller.state.update(cx, |combo, _| {
                combo.leaving = false;
                // The owner was asked when the control went out of view.
                let shown = combo.presence.is_shown();
                combo.asked_to_close = lost || !shown;
                shown
            });
            if (leaving && shown) || (lost && !asked) {
                controller.request(false, window, cx);
            }
        });
    }
    if newly_refused && let Some(listener) = controller.on_open_change.clone() {
        window.defer(cx, move |window, cx| listener(false, window, cx));
    }
    // After the corrections above, which may have closed the list.
    let hidden = controller.clone();
    let place = state.read(cx).presence.clone();
    let presence = place.track(window, cx, move |window, cx| {
        if hidden.is_open(cx) {
            hidden
                .state
                .update(cx, |combo, _| combo.asked_to_close = true);
            hidden.request(false, window, cx);
        }
    });
    let mut active = controller.active(cx);
    if open && spec.is_menu && !active.is_some_and(|index| controller.rows[index].enabled) {
        active = controller.first_enabled();
        let controller = controller.clone();
        window.defer(cx, move |_, cx| controller.activate(active, true, cx));
    }
    let view = ComboView {
        focus_visible: !spec.disabled
            && focus.is_focused(window)
            && window.last_input_was_keyboard(),
        open,
        active: active.filter(|_| open),
    };

    let face = face(&view, window, cx);
    let panel = open.then(|| {
        let ComboList {
            panel_style,
            surface,
            notice,
            rows,
        } = list(&view, window, cx);
        let len = rows.len();
        let rows = rows.into_iter().enumerate().map(|(index, row)| {
            let (hover, click) = (controller.clone(), controller.clone());
            let ComboRow {
                key,
                label,
                title,
                enabled,
                selected,
            } = &controller.rows[index];
            row.id(key.clone())
                .debug_selector(|| format!("option-{key}"))
                .role(Role::ListBoxOption)
                .aria_label(label.clone())
                .aria_selected(*selected)
                .report_disabled(!*enabled)
                .aria_position_in_set(index + 1)
                .aria_size_of_set(len)
                .flex_none()
                .when_some(title.clone(), |row, title| {
                    row.aria_description(title.clone()).tooltip(hint(title))
                })
                .when(*enabled, |row| {
                    row.cursor_pointer().when(!spec.independent_hover, |row| {
                        row.on_mouse_move(move |_, _, cx| {
                            hover.activate(Some(index), false, cx);
                        })
                    })
                })
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    click.commit(index, window, cx);
                })
        });
        // The popover keeps this listener and the state keeps the popover.
        let (dismiss, list_state) = (state.downgrade(), controller.list.clone());
        let scroll_rows = |container: Div| {
            container
                .id("list")
                .flex()
                .flex_col()
                .min_h_0()
                .children(rows)
                .map(|list| match spec.scrollbar {
                    Some(color) => super::ScrollArea::new(list, gpui::Axis::Vertical, color)
                        .handle(&scroll)
                        .into_any_element(),
                    None => list
                        .overflow_y_scroll()
                        .track_scroll(&scroll)
                        .into_any_element(),
                })
        };
        let surface = if spec.scroll_panel {
            scroll_rows(surface)
        } else {
            let content = surface
                .flex()
                .flex_col()
                .min_h_0()
                .children(notice)
                .child(scroll_rows(div()));
            glass_menu("surface")
                .surface_style(panel_style)
                .plain()
                .overflow_visible()
                .child(content)
                .into_any_element()
        };
        anchored_popover(&popover, place.around(surface))
            .placement(spec.placement)
            .anchor_insets(spec.anchor_insets)
            .round_offset(spec.round_offset)
            .occlude_backdrop(spec.occlude_backdrop)
            .when(spec.match_trigger_width, |panel| panel.match_anchor_width())
            .when_some(spec.popout_gap, pop_out)
            .role(Role::ListBox)
            .aria_label(spec.label.clone())
            .veto_dismiss(move |reason, window, cx| {
                if let Some(state) = dismiss.upgrade() {
                    let list = list_state.clone();
                    let controller = Controller { state, list };
                    if spec.consume_outside_press
                        && let DismissReason::OutsidePress(position) = reason
                    {
                        controller
                            .state
                            .read(cx)
                            .popover
                            .read(cx)
                            .layer()
                            .clone()
                            .consume_press(position, window, cx);
                    }
                    if reason == DismissReason::Escape {
                        controller.focus_trigger(window, cx);
                    }
                    controller.request(false, window, cx);
                }
                true
            })
    });
    let panel = panel.unwrap_or_else(|| anchored_popover(&popover, gpui::Empty));
    // The list is drawn above the page, outside this control, where assistive technology cannot
    // connect it to the focused trigger. This node stands for the active row.
    let current = view.active.map(|index| {
        let row = &controller.rows[index];
        let choose = controller.clone();
        div()
            .id("active-option")
            .absolute()
            .role(Role::ListBoxOption)
            .aria_label(row.label.clone())
            .when_some(row.title.clone(), |node, title| {
                node.aria_description(title)
            })
            .aria_selected(row.selected)
            .report_disabled(!row.enabled)
            .aria_position_in_set(index + 1)
            .aria_size_of_set(controller.rows.len())
            .aria_active_descendant()
            .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                choose.commit(index, window, cx);
            })
    });

    let toggle = {
        let controller = controller.clone();
        move |window: &mut Window, cx: &mut App| {
            let open = controller.is_open(cx);
            controller.request(!open, window, cx);
        }
    };
    let press = toggle.clone();
    let press_focus = focus.clone();
    let face = div().id("face").child(face).when(!spec.disabled, |face| {
        face.cursor_pointer()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                // The anchor around the trigger would otherwise take focus.
                window.focus(&press_focus, cx);
                window.prevent_default();
            })
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                press(window, cx);
            })
    });
    div()
        .id(spec.id)
        .role(Role::ComboBox)
        .aria_label(spec.label)
        .aria_value(spec.value)
        .aria_expanded(open)
        .report_disabled(spec.disabled)
        .flex_none()
        .rounded(px(FOCUS_RADIUS))
        .when(!spec.disabled, |root| {
            root.track_focus(&focus.tab_stop(true))
                .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                    toggle(window, cx);
                })
                .on_key_down(move |event, window, cx| {
                    if controller.key(event, window, cx) {
                        cx.stop_propagation();
                    }
                })
        })
        .child(popover_anchor(&popover, face))
        .children(current)
        .child(panel)
        .child(presence)
        .reveal_on_focus()
}

const FOCUS_RADIUS: f32 = 6.;

pub(crate) struct ComboList {
    pub panel_style: Option<Box<gpui::StyleRefinement>>,
    pub surface: Div,
    pub notice: Option<AnyElement>,
    pub rows: Vec<Div>,
}
