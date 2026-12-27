//! A panel of editable rows with an inline field for adding another.

use super::{
    editable_list_row::{
        Confirm, ConfirmDelete, EditableListRow, OnMove, RowFocus, RowState, editable_list_row,
    },
    name_edit::{NameEdit, OnSave},
    panel_focus::PanelFocus,
    presence::Presence,
    support::{Action, FocusWatch, OnRef, TextDirection, focus_group, focus_ring, reveal, row},
};
use crate::{
    glass::glass_menu,
    popover::{DismissReason, Placement, PopoverState, anchored_popover, popover_anchor},
    theme::theme,
};
use gpui::{
    AnyElement, App, ElementId, Entity, FocusHandle, Focusable, Pixels, Point, Role, ScrollHandle,
    SharedString, Task, Window, div, prelude::*, px,
};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
};

const PANEL_MIN_WIDTH: f32 = 220.;
const PANEL_MAX_HEIGHT: f32 = 0.6;
const PANEL_PADDING_Y: f32 = 6.;
const LIST_GAP: f32 = 2.;
const FOOTER_MARGIN: f32 = 6.;
const FOOTER_HEIGHT: f32 = 32.;
const FOOTER_PADDING_X: f32 = 8.;
const FOOTER_RADIUS: f32 = 6.;
const FOOTER_GAP: f32 = 6.;
const HOVER_TINT: f32 = 0.05;
const DEFAULT_CREATE_LABEL: &str = "New";
const DEFAULT_PLACEHOLDER: &str = "Name…";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EditableItem {
    pub id: SharedString,
    pub name: SharedString,
}

impl EditableItem {
    pub fn new(id: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
        }
    }
}

type KeepOpen = Rc<dyn Fn(Point<Pixels>, &mut Window, &mut App) -> bool>;
type OnRename = Rc<dyn Fn(&EditableItem, &str, &mut Window, &mut App) -> Task<bool>>;
type OnDelete = Rc<dyn Fn(&EditableItem, &mut Window, &mut App) -> Task<()>>;
type Configure = Rc<dyn Fn(&EditableItem, EditableListRow) -> EditableListRow>;

/// Swaps start and end for right-to-left text.
fn mirrored(placement: Placement) -> Placement {
    match placement {
        Placement::BelowStart => Placement::BelowEnd,
        Placement::BelowEnd => Placement::BelowStart,
        Placement::AboveStart => Placement::AboveEnd,
        Placement::AboveEnd => Placement::AboveStart,
        beside => beside,
    }
}

/// What the panel keeps for one item.
#[derive(Clone)]
struct Entry {
    /// Lives here because the row is gone while the panel is closed.
    row: Entity<RowState>,
    /// Contains the row.
    focus: FocusHandle,
}

#[derive(PartialEq)]
struct FocusedRow {
    id: SharedString,
    index: usize,
    editing: bool,
}

struct FlyoutState {
    popover: Entity<PopoverState>,
    presence: Presence,
    /// Of the footer, which goes away when the owner withdraws `on_create`.
    footer: Presence,
    create: Entity<NameEdit>,
    entries: HashMap<SharedString, Entry>,
    /// Outlives the entry of an item that is gone, which may come back.
    row_focus: HashMap<SharedString, RowFocus>,
    scroll: ScrollHandle,
    watch: FocusWatch,
    held: PanelFocus,
    /// The row that had focus at the last render.
    focused: Option<FocusedRow>,
    /// Whether the panel was open at the last render.
    shown: bool,
    /// The owner's own delete confirmations on screen. The panel cannot tell a press in them from
    /// one outside.
    confirming: usize,
}

#[derive(IntoElement)]
pub struct EditableListFlyout {
    id: ElementId,
    label: SharedString,
    trigger: AnyElement,
    open: bool,
    items: Vec<EditableItem>,
    on_dismiss: Action,
    placement: Placement,
    keep_open: Option<KeepOpen>,
    empty_message: Option<SharedString>,
    on_activate: Option<OnRef<EditableItem>>,
    on_rename: Option<OnRename>,
    on_delete: Option<OnDelete>,
    confirm_delete: Option<Confirm>,
    on_create: Option<OnSave>,
    create_label: SharedString,
    placeholder: Option<SharedString>,
    on_move: Option<OnMove>,
    configure: Option<Configure>,
}

/// Shows `items` in a panel under `trigger` while `open`. `on_dismiss` asks the owner to close it.
pub fn editable_list_flyout(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    trigger: impl IntoElement,
    open: bool,
    items: impl IntoIterator<Item = EditableItem>,
    on_dismiss: impl Fn(&mut Window, &mut App) + 'static,
) -> EditableListFlyout {
    EditableListFlyout {
        id: id.into(),
        label: label.into(),
        trigger: trigger.into_any_element(),
        open,
        items: items.into_iter().collect(),
        on_dismiss: Rc::new(on_dismiss),
        placement: Placement::BelowStart,
        keep_open: None,
        empty_message: None,
        on_activate: None,
        on_rename: None,
        on_delete: None,
        confirm_delete: None,
        on_create: None,
        create_label: DEFAULT_CREATE_LABEL.into(),
        placeholder: None,
        on_move: None,
        configure: None,
    }
}

impl EditableListFlyout {
    /// The preferred side. Start and end follow the text direction. Left and right do not.
    #[must_use]
    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// Keeps the panel open when this returns true for an outside press at that position, such as
    /// one on a surface of the owner's that the panel does not know.
    #[must_use]
    pub fn keep_open_on_press(
        mut self,
        keeps: impl Fn(Point<Pixels>, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.keep_open = Some(Rc::new(keeps));
        self
    }

    #[must_use]
    pub fn empty_message(mut self, message: impl Into<SharedString>) -> Self {
        self.empty_message = Some(message.into());
        self
    }

    #[must_use]
    pub fn on_activate(
        mut self,
        listener: impl Fn(&EditableItem, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_activate = Some(Rc::new(listener));
        self
    }

    /// Allows renaming. Resolve to false to keep the field open with the typed text.
    #[must_use]
    pub fn on_rename(
        mut self,
        save: impl Fn(&EditableItem, &str, &mut Window, &mut App) -> Task<bool> + 'static,
    ) -> Self {
        self.on_rename = Some(Rc::new(save));
        self
    }

    #[must_use]
    pub fn on_delete(
        mut self,
        delete: impl Fn(&EditableItem, &mut Window, &mut App) -> Task<()> + 'static,
    ) -> Self {
        self.on_delete = Some(Rc::new(delete));
        self
    }

    /// Replaces the confirmation dialog. The panel stays open while it is pending.
    #[must_use]
    pub fn confirm_delete(
        mut self,
        confirm: impl Fn(ConfirmDelete, &mut Window, &mut App) -> Task<bool> + 'static,
    ) -> Self {
        self.confirm_delete = Some(Rc::new(confirm));
        self
    }

    /// Adds the field for new items. Resolve to false to keep it open with the typed text.
    #[must_use]
    pub fn on_create(
        mut self,
        create: impl Fn(&str, &mut Window, &mut App) -> Task<bool> + 'static,
    ) -> Self {
        self.on_create = Some(Rc::new(create));
        self
    }

    #[must_use]
    pub fn create_label(mut self, label: impl Into<SharedString>) -> Self {
        self.create_label = label.into();
        self
    }

    #[must_use]
    pub fn create_placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Allows reordering. The listener receives the current index and the index after the move.
    #[must_use]
    pub fn on_move(
        mut self,
        listener: impl Fn(usize, usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_move = Some(Rc::new(listener));
        self
    }

    /// Adjusts single rows, such as adding an icon or withdrawing a permission.
    #[must_use]
    pub fn configure(
        mut self,
        configure: impl Fn(&EditableItem, EditableListRow) -> EditableListRow + 'static,
    ) -> Self {
        self.configure = Some(Rc::new(configure));
        self
    }

    fn row(&self, index: usize, item: &EditableItem) -> EditableListRow {
        let id = ElementId::from((self.id.clone(), item.id.clone()));
        let mut row = editable_list_row(id, item.name.clone());
        if let Some(activate) = self.on_activate.clone() {
            let item = item.clone();
            row = row.on_activate(move |window, cx| activate(&item, window, cx));
        }
        if let Some(rename) = self.on_rename.clone() {
            let item = item.clone();
            row = row.on_rename(move |name, window, cx| rename(&item, name, window, cx));
        }
        if let Some(delete) = self.on_delete.clone() {
            let item = item.clone();
            row = row.on_delete(move |window, cx| delete(&item, window, cx));
        }
        if let Some(confirm) = self.confirm_delete.clone() {
            row = row.confirm_delete(move |request, window, cx| confirm(request, window, cx));
        }
        if let Some(on_move) = self.on_move.clone() {
            row = row.reorder(
                self.id.clone(),
                index,
                self.items.len(),
                move |from, to, window, cx| on_move(from, to, window, cx),
            );
        }
        if let Some(configure) = &self.configure {
            row = configure(item, row);
        }
        row
    }

    fn entry(
        &self,
        index: usize,
        item: &EditableItem,
        state: &Entity<FlyoutState>,
        moved: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let entry = state.update(cx, |state, cx| {
            let (held, presence) = (state.held.clone(), state.presence.clone());
            let handles = state.row_focus.entry(item.id.clone());
            let handles = handles.or_insert_with(|| RowFocus::new(cx)).clone();
            let entry = state.entries.entry(item.id.clone());
            let entry = entry.or_insert_with(|| Entry {
                row: {
                    let edit = cx.new(|cx| NameEdit::in_panel(held, presence, window, cx));
                    let id = ElementId::from((self.id.clone(), item.id.clone()));
                    let id = window.with_global_id(id, |id, _| id.clone());
                    cx.new(|cx| RowState::new(edit, handles, id, cx))
                },
                focus: cx.focus_handle(),
            });
            let edit = entry.row.read(cx).edit.clone();
            edit.update(cx, |edit, _| edit.set_shown());
            entry.clone()
        });
        let editing = entry.row.read(cx).edit.read(cx).has_focus(window, cx);
        let row = self.row(index, item).state(entry.row);
        let (scroll, panel) = {
            let state = state.read(cx);
            (state.scroll.clone(), state.popover.focus_handle(cx))
        };
        let focused = editing || entry.focus.contains_focused(window, cx);
        let revealed = focused && {
            let now = FocusedRow {
                id: item.id.clone(),
                index,
                editing,
            };
            state.update(cx, |state, _| {
                let before = state.focused.replace(now);
                let before = before.filter(|before| before.id == item.id);
                // Its field opened, perhaps because the owner asked, or a key moved the row.
                let opened = editing && !before.as_ref().is_some_and(|before| before.editing);
                let carried = before.is_some_and(|before| before.index != index);
                moved || opened || (carried && window.last_input_was_keyboard())
            })
        };
        // The confirmation can outlast the panel, which must not outlive its place on the page.
        let state = state.downgrade();
        let row = row.in_list().wrap_confirm(|confirm| {
            Rc::new(move |request, window, cx| {
                state.update(cx, |state, _| state.confirming += 1).ok();
                let answer = confirm(request, window, cx);
                let state = state.clone();
                cx.spawn(async move |cx| {
                    let confirmed = answer.await;
                    state.update(cx, |state, _| state.confirming -= 1).ok();
                    confirmed
                })
            })
        });
        focus_group(&entry.focus, &panel)
            .id(ElementId::from((
                ElementId::from((self.id.clone(), item.id.clone())),
                "item",
            )))
            .relative()
            .role(Role::ListItem)
            .aria_label(item.name.clone())
            .child(row)
            .children(revealed.then(|| reveal(vec![scroll])))
            .into_any_element()
    }

    /// Keeps each edit that is pending or was refused, and each running delete, even while the
    /// panel is closed.
    fn keep_edits(
        &self,
        state: &Entity<FlyoutState>,
        open: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let items: HashSet<&SharedString> = self.items.iter().map(|item| &item.id).collect();
        let closed = state.update(cx, |state, cx| {
            let closed = std::mem::replace(&mut state.shown, open) && !open;
            state.entries.retain(|id, entry| {
                let row = entry.row.read(cx);
                let pending = row.is_deleting(cx) || row.edit.read(cx).is_open();
                items.contains(id) && (open || closed || pending)
            });
            let held = &state.held;
            (state.row_focus).retain(|id, row| items.contains(id) || row.any(|it| held.had(it)));
            closed
        });
        if open {
            return;
        }
        let edits: HashMap<_, _> = (state.read(cx).entries.iter())
            .map(|(id, entry)| (id.clone(), entry.row.read(cx).edit.clone()))
            .collect();
        for (index, item) in self.items.iter().enumerate() {
            if let Some(edit) = edits.get(&item.id) {
                self.row(index, item).sync_edit(edit, window, cx);
            }
        }
        if closed {
            let create = state.read(cx).create.clone();
            window.defer(cx, move |window, cx| {
                for edit in edits.values().chain([&create]) {
                    NameEdit::leave(edit, window, cx);
                }
            });
        }
    }

    fn footer(&self, create: &Entity<NameEdit>, window: &Window, cx: &mut App) -> AnyElement {
        let palette = theme(window, cx);
        let field_label = (self.placeholder.clone()).unwrap_or_else(|| "New item name".into());
        let placeholder = (self.placeholder.clone()).unwrap_or_else(|| DEFAULT_PLACEHOLDER.into());
        if let Some(field) = NameEdit::field(create, field_label, placeholder, window, cx) {
            return field
                .debug_selector(|| "list-create-field".into())
                .flex_none()
                .mt(px(FOOTER_MARGIN))
                .h(px(FOOTER_HEIGHT))
                .px(px(FOOTER_PADDING_X))
                .rounded(px(FOOTER_RADIUS))
                .into_any_element();
        }
        // The plus sign is drawn, so a label that brings its own does not repeat it.
        let label = self.create_label.trim_start_matches('+').trim_start();
        let label = SharedString::from(label.to_owned());
        let edit = create.clone();
        row(TextDirection::is_rtl(cx))
            .id("create")
            .debug_selector(|| "list-create".into())
            .role(Role::Button)
            .aria_label(label.clone())
            .track_focus(&create.read(cx).home().clone().tab_stop(true))
            .flex_none()
            .items_center()
            .gap(px(FOOTER_GAP))
            .mt(px(FOOTER_MARGIN))
            .h(px(FOOTER_HEIGHT))
            .px(px(FOOTER_PADDING_X))
            .rounded(px(FOOTER_RADIUS))
            .border_1()
            .border_dashed()
            .border_color(palette.muted)
            .text_color(palette.muted)
            .cursor_pointer()
            .hover(move |style| {
                style
                    .bg(palette.accent.opacity(HOVER_TINT))
                    .text_color(palette.text)
            })
            .focus_visible(move |style| style.shadow(focus_ring(palette.border)))
            .child("+")
            .child(label)
            .on_click(move |_, window, cx| {
                NameEdit::open(&edit, SharedString::default(), window, cx);
            })
            .into_any_element()
    }
}

impl RenderOnce for EditableListFlyout {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = ElementId::from((self.id.clone(), "list"));
        let state = window.use_keyed_state(key, cx, |window, cx| {
            let popover = cx.new(|cx| PopoverState::new(window, cx));
            let held = PanelFocus::new(&popover);
            let presence = Presence::default();
            let around = presence.clone();
            let footer = Presence::default();
            let create = cx.new(|cx| {
                let mut edit = NameEdit::in_panel(held.clone(), around, window, cx);
                edit.set_row(footer.clone(), None);
                edit
            });
            FlyoutState {
                popover,
                presence,
                create,
                footer,
                entries: HashMap::new(),
                row_focus: HashMap::new(),
                scroll: ScrollHandle::new(),
                watch: FocusWatch::default(),
                held,
                focused: None,
                shown: false,
                confirming: 0,
            }
        });
        let (popover, create) = {
            let state = state.read(cx);
            (state.popover.clone(), state.create.clone())
        };
        let open = popover.read(cx).is_open();
        let held = state.read(cx).held.clone();
        held.follow(window, cx);
        // A change in the edit has to redraw the panel.
        create.read(cx);
        let blank = SharedString::default();
        NameEdit::sync(
            &create,
            blank,
            false,
            self.on_create.clone(),
            None,
            window,
            cx,
        );
        self.keep_edits(&state, open, window, cx);
        if self.open != open {
            let (popover, open) = (popover.clone(), self.open);
            let around = state.read(cx).presence.clone();
            window.defer(cx, move |window, cx| {
                if !open {
                    held.close(window, cx);
                    return;
                }
                popover.update(cx, |popover, cx| popover.open(window, cx));
                if around.is_shown() {
                    let focus = popover.focus_handle(cx);
                    window.focus(&focus, cx);
                }
            });
        }

        // The popover keeps this listener and the state keeps the popover.
        let (weak, on_dismiss) = (state.downgrade(), self.on_dismiss.clone());
        let dismiss: Action = Rc::new(move |window, cx| {
            if (weak.upgrade()).is_some_and(|state| state.read(cx).confirming == 0) {
                on_dismiss(window, cx);
            }
        });
        let (hidden, hidden_state) = (dismiss.clone(), state.downgrade());
        let place = state.read(cx).presence.clone();
        let presence = place.track_anchor(window, cx, move |window, cx| {
            let Some(state) = hidden_state.upgrade() else {
                return;
            };
            // The rows are not rendered now, so they cannot do this. The owner may keep the panel.
            let rows: Vec<_> = (state.read(cx).entries.values())
                .map(|entry| entry.row.clone())
                .collect();
            for row in &rows {
                RowState::close_dialog(row, window, cx);
            }
            if state.read(cx).popover.read(cx).is_open() {
                hidden(window, cx);
            }
        });

        let panel = open.then(|| {
            let palette = theme(window, cx);
            let (moved, scroll) = state.update(cx, |state, cx| {
                create.update(cx, |create, _| create.set_shown());
                (state.watch.moved(window, cx), state.scroll.clone())
            });
            let rows: Vec<_> = (self.items.iter().enumerate())
                .map(|(index, item)| self.entry(index, item, &state, moved, window, cx))
                .collect();
            let empty = rows.is_empty();
            let list = div()
                .id("list")
                .debug_selector(|| "list-rows".into())
                .flex()
                .flex_col()
                .min_w_0()
                .gap(px(LIST_GAP))
                .max_h(window.viewport_size().height * PANEL_MAX_HEIGHT)
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .when(!empty, |list| {
                    list.role(Role::List).aria_label(self.label.clone())
                })
                .children(self.empty_message.clone().filter(|_| empty).map(|message| {
                    div()
                        .id("empty")
                        .debug_selector(|| "list-empty".into())
                        .role(Role::Status)
                        .aria_label(message.clone())
                        .px(px(FOOTER_PADDING_X))
                        .py_2()
                        .text_color(palette.muted)
                        .child(message)
                }))
                .children(rows);
            let footer = state.read(cx).footer.clone();
            let footer = footer.track_place(window, cx, |_, _| {});
            let content = div()
                .flex()
                .flex_col()
                .debug_selector(|| "list-panel".into())
                .min_w(px(PANEL_MIN_WIDTH))
                .py(px(PANEL_PADDING_Y))
                .child(list)
                .children(self.on_create.is_some().then(|| {
                    let field = self.footer(&create, window, cx);
                    div().flex_none().child(field).child(footer)
                }));
            let surface = glass_menu("surface")
                .plain()
                .overflow_visible()
                .child(content);
            let (dismiss, keep_open) = (dismiss.clone(), self.keep_open.clone());
            anchored_popover(&popover, place.around(surface))
                .placement(if TextDirection::is_rtl(cx) {
                    mirrored(self.placement)
                } else {
                    self.placement
                })
                .role(Role::Dialog)
                .aria_label(self.label.clone())
                .veto_dismiss(move |reason, window, cx| {
                    let kept = match (reason, &keep_open) {
                        (DismissReason::OutsidePress(at), Some(keeps)) => keeps(at, window, cx),
                        _ => false,
                    };
                    if !kept {
                        dismiss(window, cx);
                    }
                    true
                })
        });
        let panel = panel.unwrap_or_else(|| anchored_popover(&popover, gpui::Empty));
        let trigger = std::mem::replace(&mut self.trigger, div().into_any_element());
        div()
            .flex_none()
            .child(popover_anchor(&popover, trigger))
            .child(panel)
            .child(presence)
    }
}
