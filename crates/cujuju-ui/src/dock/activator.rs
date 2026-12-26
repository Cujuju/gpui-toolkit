//! What a rail button, header or column title does for its panel.
use super::parts::hint;
use super::pointer::Lane;
use super::view::{Dock, Spot};
use crate::popup_menu::{PopupItem, PopupMenu, PopupPlace};
use cujuju_workspace::dock::{FocusMove, panel_menu, rail_tab_stop};
use gpui::{
    Anchor, Context, Div, KeyDownEvent, MouseButton, Pixels, Point, SharedString, Stateful, Window,
    prelude::*,
};

/// What a click does to an open panel.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Click {
    Toggle,
    /// Folds a column back to the rail. The pin stays, so it returns to its place.
    Collapse,
}

impl Dock {
    /// The one activator Tab reaches.
    pub(super) fn tab_stop(&self) -> Option<String> {
        let ids: Vec<&str> = self
            .state
            .panel_ids()
            .filter(|id| !self.overflowed.iter().any(|hidden| hidden == id))
            .collect();
        rail_tab_stop(&ids, self.roving.as_deref(), &self.state).map(str::to_owned)
    }

    /// Focus, keys, click and drag for the element that stands for `id`.
    pub(super) fn activate_with(
        &mut self,
        element: Stateful<Div>,
        id: &str,
        click: Click,
        lane: Lane,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let stop = self.tab_stop().as_deref() == Some(id);
        let focus = self.activator(id, cx).tab_stop(stop);
        let tooltip = self
            .panels
            .get(id)
            .and_then(|entry| entry.look.tooltip.clone());
        let accent = self.accent(id, cx);
        let (clicked, pressed, keyed) = (id.to_owned(), id.to_owned(), id.to_owned());
        element
            .track_focus(&focus)
            .aria_expanded(self.state.is_open(id))
            .aria_label(self.spoken_label(id))
            .when_some(tooltip, |element, text| element.tooltip(hint(text)))
            .cursor_pointer()
            .focus_visible(move |style| style.border_color(accent))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event, window, cx| {
                    this.press_activator(&pressed, lane, event, window, cx);
                }),
            )
            .on_click(cx.listener(move |this, _, window, cx| match click {
                Click::Toggle => this.toggle(&clicked, window, cx),
                Click::Collapse => {
                    this.edit(|state| state.set_open(&clicked, false), cx);
                }
            }))
            .on_key_down(cx.listener(move |this, event, window, cx| {
                this.activator_key(&keyed, event, window, cx);
            }))
    }

    fn spoken_label(&self, id: &str) -> SharedString {
        let title = self.title(id);
        let Some(look) = self.panels.get(id).map(|entry| &entry.look) else {
            return title;
        };
        let badge = look.badge.map(|badge| format!("{badge:?}").to_lowercase());
        let pinned = self.state.is_pinned(id).then(|| "pinned".to_owned());
        let marks = look.count.as_ref().map(ToString::to_string);
        let marks = marks.into_iter().chain(badge).chain(pinned);
        marks
            .fold(title.to_string(), |label, mark| format!("{label}, {mark}"))
            .into()
    }

    /// Opens or closes a panel the user chose. A floating panel takes focus.
    pub(super) fn toggle(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.is_flyout(id) {
            self.dismiss(id, window, cx);
            return;
        }
        self.edit(|state| state.toggle(id), cx);
        self.focus_flyout(id, window, cx);
    }

    fn activator_key(
        &mut self,
        id: &str,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        let focus = |step| Some(step);
        let step = match key {
            "up" | "down" if modifiers.alt => {
                if self.state.options.reorderable {
                    let delta = if key == "up" { -1 } else { 1 };
                    self.edit(|state| state.move_by(id, delta), cx);
                }
                None
            }
            "f10" if modifiers.shift => {
                self.open_panel_menu(id, None, window, cx);
                None
            }
            "menu" => {
                self.open_panel_menu(id, None, window, cx);
                None
            }
            _ if modifiers.modified() => return,
            "down" => focus(FocusMove::Next),
            "up" => focus(FocusMove::Previous),
            "home" => focus(FocusMove::First),
            "end" => focus(FocusMove::Last),
            "right" => {
                if !self.state.is_open(id) {
                    self.toggle(id, window, cx);
                }
                None
            }
            "left" => {
                if self.state.is_open(id) {
                    self.edit(|state| state.set_open(id, false), cx);
                }
                None
            }
            _ => return,
        };
        if let Some(target) = step.and_then(|step| self.state.focus_target(id, step)) {
            let target = target.to_owned();
            self.focus_activator(&target, window, cx);
        }
        cx.stop_propagation();
    }

    /// The overflow button moves focus like the panel it stands in for. Enter opens its menu.
    pub(super) fn overflow_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let steps = matches!(key, "up" | "down" | "home" | "end");
        let holder = self
            .roving
            .clone()
            .or_else(|| self.overflowed.first().cloned());
        if let Some(id) = holder.filter(|_| steps) {
            // Every hidden panel shares this button, so one step leaves the whole group.
            let from = match key {
                "down" => self.overflowed.last().cloned().unwrap_or(id),
                "up" => self.overflowed.first().cloned().unwrap_or(id),
                _ => id,
            };
            self.activator_key(&from, event, window, cx);
        }
    }

    pub(super) fn focus_activator(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = self.activator(id, cx);
        window.focus(&focus, cx);
        self.roving = Some(id.to_owned());
        cx.notify();
    }

    /// Where a menu or floating panel for `id` attaches. The overflow button stands in for hidden ones.
    pub(super) fn anchor_spot(&self, id: &str) -> Spot {
        if self.overflowed.iter().any(|hidden| hidden == id) {
            Spot::Overflow
        } else {
            Spot::Activator(id.to_owned())
        }
    }

    /// Opens at the pointer, or below the activator from the keyboard.
    pub(super) fn open_panel_menu(
        &mut self,
        id: &str,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.state.is_leaf(id) {
            return;
        }
        let anchor = || {
            self.spot(&self.anchor_spot(id))
                .map(|spot| spot.bottom_left())
        };
        let Some(position) = at.or_else(anchor) else {
            return;
        };
        let dock = cx.weak_entity();
        let mut items = Vec::new();
        for (index, section) in panel_menu(&self.state, id).into_iter().enumerate() {
            for (row, item) in section.into_iter().enumerate() {
                let (dock, id) = (dock.clone(), id.to_owned());
                items.push(PopupItem {
                    hint: item.shortcut.map(Into::into),
                    disabled: item.blocked.map(|reason| reason.to_string().into()),
                    separated: index > 0 && row == 0,
                    ..PopupItem::new(item.command.label(), move |_, cx| {
                        dock.update(cx, |this, cx| {
                            this.edit(|state| state.run_command(&id, item.command), cx);
                        })
                        .ok();
                    })
                });
            }
        }
        let place = PopupPlace {
            position,
            corner: Anchor::TopLeft,
        };
        let restore = Some(self.activator(id, cx));
        let label = self.title(id);
        let menu = cx.new(|cx| PopupMenu::new(label, items, place, restore, window, cx));
        self.show_menu(menu, window, cx);
    }

    /// Opens the panel menu from a right click anywhere on a title bar.
    pub(super) fn with_menu(
        &self,
        element: Stateful<Div>,
        id: &str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = id.to_owned();
        element.on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.open_panel_menu(&id, Some(event.position), window, cx);
            }),
        )
    }
}
