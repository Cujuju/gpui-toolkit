//! A list row that can be activated, checked, renamed in place, deleted and moved.

use super::{
    name_edit::{NameEdit, OnSave},
    presence::Presence,
    seg_buttons::hint,
    support::{
        Action, CHECK, DISABLED_OPACITY, GRIP, On, PENCIL, TRASH, TextDirection, TextIcon,
        focus_ring, row,
    },
};
use crate::{
    a11y::A11yDisabledExt,
    alert_dialog::{self, AlertDialog, AlertDialogOptions},
    hooks::FocusScrollExt,
    layer::{last_shown, overlay_probe},
    theme::{Theme, theme},
};
use gpui::{
    AnyElement, App, AsyncApp, Bounds, BoxShadow, Div, ElementId, Entity, FocusHandle, Global,
    GlobalElementId, KeyDownEvent, Keystroke, Modifiers, MouseButton, Pixels, Point, Rgba, Role,
    SharedString, Stateful, Subscription, Task, WeakEntity, Window, div, prelude::*, px,
};
use std::{cell::Cell, collections::HashMap, rc::Rc};

const ROW_GAP: f32 = 6.;
const ROW_PADDING_X: f32 = 8.;
const ROW_PADDING_Y: f32 = 4.;
const ROW_RADIUS: f32 = 6.;
const LABEL_GAP: f32 = 8.;
const LABEL_HEIGHT: f32 = 28.;
const LABEL_PADDING_X: f32 = 6.;
const LABEL_RADIUS: f32 = 4.;
const TRAILING_SCALE: f32 = 0.85;
const ICON_SIZE: f32 = 12.;
const ICON_PADDING: f32 = 4.;
const GRIP_SIZE: f32 = 14.;
const CHECKBOX_SIZE: f32 = 13.;
const CHECKBOX_RADIUS: f32 = 3.;
const CHECK_SIZE: f32 = 10.;
const ACTIVE_TINT: f32 = 0.1;
const HOVER_TINT: f32 = 0.05;
const ICON_DISABLED_OPACITY: f32 = 0.4;
/// The stripe on the active row of a list. It matches the other pickers.
const RAIL_WIDTH: f32 = 3.;
const DROP_LINE_WIDTH: f32 = 2.;
const DELETE: &str = "Delete";

/// What a delete confirmation should say.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConfirmDelete {
    pub title: SharedString,
    pub message: SharedString,
    pub confirm_label: SharedString,
}

type OnDelete = Rc<dyn Fn(&mut Window, &mut App) -> Task<()>>;
pub(super) type OnMove = Rc<dyn Fn(usize, usize, &mut Window, &mut App)>;
pub(super) type Confirm = Rc<dyn Fn(ConfirmDelete, &mut Window, &mut App) -> Task<bool>>;

#[derive(Clone)]
struct Checkbox {
    checked: bool,
    disabled: bool,
    on_toggle: On<bool>,
}

#[derive(Clone)]
struct Reorder {
    list: ElementId,
    index: usize,
    count: usize,
    on_move: OnMove,
}

/// The row being dragged. The list may change meanwhile, so the row itself knows its place.
struct RowDrag(WeakEntity<RowState>);

impl RowDrag {
    /// Where the row is now in `list`, or nothing if it is gone.
    fn index(&self, list: &ElementId, cx: &App) -> Option<usize> {
        let row = self.0.upgrade()?;
        let (current, index) = row.read(cx).place.as_ref()?;
        (current == list).then_some(*index)
    }
}

struct RowGhost(SharedString);

impl gpui::Render for RowGhost {
    fn render(&mut self, window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let palette = theme(window, cx);
        div()
            .px(px(ROW_PADDING_X))
            .py(px(ROW_PADDING_Y))
            .rounded(px(ROW_RADIUS))
            .border_1()
            .border_color(palette.accent)
            .bg(palette.surface_2)
            .text_color(palette.text)
            .shadow_lg()
            .child(self.0.clone())
    }
}

/// Whether an item is being deleted: from the owner's question on, or from the dialog's answer on.
struct Deletion(bool);

impl Deletion {
    fn set(this: &Entity<Self>, active: bool, cx: &mut App) {
        this.update(cx, |deletion, cx| {
            deletion.0 = active;
            cx.notify();
        });
    }
}

/// Deletions by row. One that runs outlasts its row, so a row that returns finds it here.
#[derive(Default)]
struct Deletions(HashMap<GlobalElementId, WeakEntity<Deletion>>);

impl Global for Deletions {}

impl Deletions {
    fn of(row: GlobalElementId, cx: &mut App) -> Entity<Deletion> {
        let found = (cx.default_global::<Self>().0.get(&row)).and_then(WeakEntity::upgrade);
        found.unwrap_or_else(|| {
            let deletion = cx.new(|_| Deletion(false));
            let rows = &mut cx.global_mut::<Self>().0;
            rows.retain(|_, deletion| deletion.upgrade().is_some());
            rows.insert(row, deletion.downgrade());
            deletion
        })
    }
}

/// The parts of a row that can have focus, apart from the open field.
#[derive(Clone)]
pub(super) struct RowFocus {
    checkbox: FocusHandle,
    name: FocusHandle,
    pencil: FocusHandle,
    trash: FocusHandle,
}

impl RowFocus {
    pub fn new(cx: &App) -> Self {
        Self {
            checkbox: cx.focus_handle(),
            name: cx.focus_handle(),
            pencil: cx.focus_handle(),
            trash: cx.focus_handle(),
        }
    }

    pub fn any(&self, test: impl FnMut(&FocusHandle) -> bool) -> bool {
        [&self.checkbox, &self.name, &self.pencil, &self.trash]
            .into_iter()
            .any(test)
    }
}

pub(super) struct RowState {
    /// It lives here because this state outlasts the frame that removes the row, so the field still
    /// hears that it lost focus and saves at once.
    pub edit: Entity<NameEdit>,
    focus: RowFocus,
    deletion: Entity<Deletion>,
    /// Asks before deleting, unless the owner brings its own confirmation.
    dialog: Option<Entity<AlertDialog>>,
    presence: Presence,
    /// Whether the rename field may take the focus.
    view: Presence,
    /// The list and index of a row that can be moved now.
    place: Option<(ElementId, usize)>,
    /// Where the row is, for a menu opened from the keyboard.
    bounds: Rc<Cell<Bounds<Pixels>>>,
    _deletion: Subscription,
}

impl RowState {
    /// `id` names the row for as long as its item exists, also while it is not rendered.
    pub fn new(
        edit: Entity<NameEdit>,
        focus: RowFocus,
        id: GlobalElementId,
        cx: &mut Context<Self>,
    ) -> Self {
        let deletion = Deletions::of(id, cx);
        let view = Presence::default();
        edit.update(cx, |edit, _| {
            edit.set_row(view.clone(), Some(focus.name.clone()))
        });
        Self {
            _deletion: cx.observe(&deletion, |_, _, cx| cx.notify()),
            deletion,
            edit,
            focus,
            dialog: None,
            presence: Presence::default(),
            view,
            place: None,
            bounds: Rc::default(),
        }
    }

    /// Whether the row is being deleted, from the question on.
    pub fn is_deleting(&self, cx: &App) -> bool {
        self.dialog.is_some() || self.deletion.read(cx).0
    }

    /// Closes the confirmation once it is out of sight, where it would still hold the keyboard.
    pub fn close_dialog(this: &Entity<Self>, window: &mut Window, cx: &mut App) {
        if let Some(dialog) = this.read(cx).dialog.clone() {
            dialog.update(cx, |dialog, cx| dialog.close(window, cx));
        }
    }
}

#[derive(IntoElement)]
pub struct EditableListRow {
    id: ElementId,
    name: SharedString,
    checkbox: Option<Checkbox>,
    on_activate: Option<Action>,
    on_rename: Option<OnSave>,
    on_delete: Option<OnDelete>,
    confirm_delete: Option<Confirm>,
    active: bool,
    busy: bool,
    delete_disabled: bool,
    trailing: Option<AnyElement>,
    leading_icon: Option<AnyElement>,
    leading_control: Option<AnyElement>,
    on_context_menu: Option<On<Point<Pixels>>>,
    reorder: Option<Reorder>,
    info: Option<SharedString>,
    delete_title: Option<SharedString>,
    delete_message: Option<SharedString>,
    rename_label: Option<SharedString>,
    delete_label: Option<SharedString>,
    rename_requested: Option<bool>,
    on_rename_close: Option<Action>,
    state: Option<Entity<RowState>>,
    in_list: bool,
}

/// `id` must stay with the item when the list changes, because it keeps the open edit.
pub fn editable_list_row(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
) -> EditableListRow {
    EditableListRow {
        id: id.into(),
        name: name.into(),
        checkbox: None,
        on_activate: None,
        on_rename: None,
        on_delete: None,
        confirm_delete: None,
        active: false,
        busy: false,
        delete_disabled: false,
        trailing: None,
        leading_icon: None,
        leading_control: None,
        on_context_menu: None,
        reorder: None,
        info: None,
        delete_title: None,
        delete_message: None,
        rename_label: None,
        delete_label: None,
        rename_requested: None,
        on_rename_close: None,
        state: None,
        in_list: false,
    }
}

impl EditableListRow {
    /// Adds a checkbox. Without `on_activate`, pressing the name toggles it too.
    #[must_use]
    pub fn checkbox(
        mut self,
        checked: bool,
        disabled: bool,
        on_toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.checkbox = Some(Checkbox {
            checked,
            disabled,
            on_toggle: Rc::new(on_toggle),
        });
        self
    }

    /// Runs when the name is pressed. Without it the press toggles the checkbox or renames.
    #[must_use]
    pub fn on_activate(mut self, listener: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_activate = Some(Rc::new(listener));
        self
    }

    /// Allows renaming. Enter and leaving the field save, Escape cancels. Resolve to false to
    /// keep the field open with the typed text.
    #[must_use]
    pub fn on_rename(
        mut self,
        save: impl Fn(&str, &mut Window, &mut App) -> Task<bool> + 'static,
    ) -> Self {
        self.on_rename = Some(Rc::new(save));
        self
    }

    #[must_use]
    pub fn no_rename(mut self) -> Self {
        self.on_rename = None;
        self
    }

    /// Allows deleting after a confirmation. Report failures yourself.
    #[must_use]
    pub fn on_delete(
        mut self,
        delete: impl Fn(&mut Window, &mut App) -> Task<()> + 'static,
    ) -> Self {
        self.on_delete = Some(Rc::new(delete));
        self
    }

    #[must_use]
    pub fn no_delete(mut self) -> Self {
        self.on_delete = None;
        self
    }

    /// Replaces the confirmation dialog.
    #[must_use]
    pub fn confirm_delete(
        mut self,
        confirm: impl Fn(ConfirmDelete, &mut Window, &mut App) -> Task<bool> + 'static,
    ) -> Self {
        self.confirm_delete = Some(Rc::new(confirm));
        self
    }

    #[must_use]
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Dims the row and refuses new actions. A confirmed delete still completes, and a name left
    /// while busy is saved afterwards.
    #[must_use]
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    #[must_use]
    pub fn delete_disabled(mut self, disabled: bool) -> Self {
        self.delete_disabled = disabled;
        self
    }

    /// Places content at the end of the name, such as a count.
    #[must_use]
    pub fn trailing(mut self, content: impl IntoElement) -> Self {
        self.trailing = Some(content.into_any_element());
        self
    }

    #[must_use]
    pub fn leading_icon(mut self, icon: impl IntoElement) -> Self {
        self.leading_icon = Some(icon.into_any_element());
        self
    }

    /// Places an interactive control before the name. It replaces the leading icon.
    #[must_use]
    pub fn leading_control(mut self, control: impl IntoElement) -> Self {
        self.leading_control = Some(control.into_any_element());
        self
    }

    /// Runs on a right press, the Menu key or Shift+F10, with the position for a menu.
    #[must_use]
    pub fn on_context_menu(
        mut self,
        listener: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_context_menu = Some(Rc::new(listener));
        self
    }

    /// Lets the row be dragged within `list`, or moved with Alt and the up and down keys.
    /// `on_move` receives the current index and the index after the move.
    #[must_use]
    pub fn reorder(
        mut self,
        list: impl Into<ElementId>,
        index: usize,
        count: usize,
        on_move: impl Fn(usize, usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.reorder = Some(Reorder {
            list: list.into(),
            index,
            count,
            on_move: Rc::new(on_move),
        });
        self
    }

    /// Shows a tooltip over the row.
    #[must_use]
    pub fn info(mut self, text: impl Into<SharedString>) -> Self {
        self.info = Some(text.into());
        self
    }

    /// Replaces the title of the delete confirmation.
    #[must_use]
    pub fn delete_title(mut self, title: impl Into<SharedString>) -> Self {
        self.delete_title = Some(title.into());
        self
    }

    /// Replaces the question in the delete confirmation.
    #[must_use]
    pub fn delete_message(mut self, message: impl Into<SharedString>) -> Self {
        self.delete_message = Some(message.into());
        self
    }

    /// Replaces the accessible name of the rename button and field.
    #[must_use]
    pub fn rename_label(mut self, label: impl Into<SharedString>) -> Self {
        self.rename_label = Some(label.into());
        self
    }

    /// Replaces the accessible name of the delete button.
    #[must_use]
    pub fn delete_label(mut self, label: impl Into<SharedString>) -> Self {
        self.delete_label = Some(label.into());
        self
    }

    /// Opens the rename field when this changes to true. A change made while busy or out of
    /// view waits.
    #[must_use]
    pub fn rename_requested(mut self, requested: bool) -> Self {
        self.rename_requested = Some(requested);
        self
    }

    /// Runs whenever the rename field closes, saved or not.
    #[must_use]
    pub fn on_rename_close(mut self, listener: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_rename_close = Some(Rc::new(listener));
        self
    }

    /// Runs edge to edge in a panel, with a stripe on the active row.
    pub(super) fn in_list(mut self) -> Self {
        self.in_list = true;
        self
    }

    /// Uses state that outlives the row.
    pub(super) fn state(mut self, state: Entity<RowState>) -> Self {
        self.state = Some(state);
        self
    }

    /// Gives the edit the row's latest configuration.
    pub(super) fn sync_edit(&mut self, edit: &Entity<NameEdit>, window: &mut Window, cx: &mut App) {
        NameEdit::sync(
            edit,
            self.name.clone(),
            self.busy,
            self.on_rename.clone(),
            self.on_rename_close.take(),
            window,
            cx,
        );
    }

    /// Wraps the owner's own confirmation, if there is one.
    pub(super) fn wrap_confirm(mut self, wrap: impl FnOnce(Confirm) -> Confirm) -> Self {
        self.confirm_delete = self.confirm_delete.take().map(wrap);
        self
    }

    fn delete(&self, state: &Entity<RowState>) -> Option<Action> {
        let on_delete = self.on_delete.clone()?;
        let confirm = self.confirm_delete.clone();
        let request = ConfirmDelete {
            title: self.delete_title.clone().unwrap_or(DELETE.into()),
            message: (self.delete_message.clone())
                .unwrap_or_else(|| format!("Delete \"{}\"?", self.name).into()),
            confirm_label: DELETE.into(),
        };
        let state = state.clone();
        Some(Rc::new(move |window, cx| {
            let row = state.read(cx);
            // The question would outlast a section that is closing around the row.
            if !row.presence.is_shown() || row.is_deleting(cx) {
                return;
            }
            let Some(confirm) = &confirm else {
                ask_in_dialog(&state, request.clone(), on_delete.clone(), window, cx);
                return;
            };
            let deletion = state.read(cx).deletion.clone();
            Deletion::set(&deletion, true, cx);
            let since = last_shown(cx);
            let confirmed = confirm(request.clone(), window, cx);
            let (state, on_delete) = (state.downgrade(), on_delete.clone());
            window
                .spawn(cx, async move |cx| {
                    if confirmed.await
                        && let Ok(deleted) = cx.update(|window, cx| on_delete(window, cx))
                    {
                        deleted.await;
                    }
                    // The window may have closed while the row went on in another.
                    AsyncApp::update(cx, |cx| Deletion::set(&deletion, false, cx));
                    cx.update(|window, cx| {
                        let Some(state) = state.upgrade() else { return };
                        // The confirmation may have dropped the focus.
                        let row = state.read(cx);
                        let (edit, trash) = (row.edit.clone(), row.focus.trash.clone());
                        NameEdit::reclaim(&edit, &trash, since, window, cx);
                    })
                    .ok();
                })
                .detach();
        }))
    }

    fn body_press(&self, rename: Option<&Action>) -> Option<Action> {
        if self.busy {
            return None;
        }
        if let Some(on_activate) = &self.on_activate {
            return Some(on_activate.clone());
        }
        match &self.checkbox {
            Some(checkbox) if !checkbox.disabled => {
                let checkbox = checkbox.clone();
                Some(Rc::new(move |window, cx| {
                    (checkbox.on_toggle)(!checkbox.checked, window, cx);
                }))
            }
            _ => rename.cloned(),
        }
    }
}

fn ask_in_dialog(
    state: &Entity<RowState>,
    request: ConfirmDelete,
    on_delete: OnDelete,
    window: &mut Window,
    cx: &mut App,
) {
    let row = state.downgrade();
    let deletion = state.read(cx).deletion.clone();
    let options = AlertDialogOptions::new(request.title)
        .description(request.message)
        .confirm_label(request.confirm_label)
        .destructive()
        .on_confirm(move |window, cx| {
            Deletion::set(&deletion, true, cx);
            let deleted = on_delete(window, cx);
            let deletion = deletion.clone();
            alert_dialog::Confirm::Pending(cx.spawn(async move |cx| {
                deleted.await;
                cx.update(|cx| Deletion::set(&deletion, false, cx));
                Ok(())
            }))
        })
        .on_close(move |_, cx| {
            row.update(cx, |row, cx| {
                row.dialog = None;
                cx.notify();
            })
            .ok();
        });
    // A press does not focus the button, and the dialog returns focus to where it was.
    let trash = state.read(cx).focus.trash.clone();
    window.focus(&trash, cx);
    let dialog = cx.new(|cx| AlertDialog::new(window, cx));
    dialog.update(cx, |dialog, cx| dialog.open(options, window, cx));
    state.update(cx, |row, cx| {
        row.dialog = Some(dialog);
        cx.notify();
    });
}

fn is_menu_key(keystroke: &Keystroke) -> bool {
    let modifiers = keystroke.modifiers;
    match keystroke.key.as_str() {
        "menu" | "contextmenu" => !modifiers.modified(),
        "f10" => modifiers == Modifiers::shift(),
        _ => false,
    }
}

/// Beneath the start of the row, clear of its name.
fn menu_position(row: Bounds<Pixels>, rtl: bool) -> Point<Pixels> {
    if rtl {
        row.bottom_right()
    } else {
        row.bottom_left()
    }
}

fn icon_button(
    id: &'static str,
    data: &'static [u8],
    title: &'static str,
    label: SharedString,
    hover: Rgba,
    disabled: bool,
    palette: Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .role(Role::Button)
        .aria_label(label)
        .report_disabled(disabled)
        .tooltip(hint(title.into()))
        .flex_none()
        .p(px(ICON_PADDING))
        .rounded(px(LABEL_RADIUS))
        .text_color(palette.muted)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .map(|button| {
            if disabled {
                button.opacity(ICON_DISABLED_OPACITY).cursor_not_allowed()
            } else {
                button
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover.opacity(ACTIVE_TINT)).text_color(hover))
                    .focus_visible(move |style| style.shadow(focus_ring(palette.border)))
            }
        })
        .child(TextIcon(data, ICON_SIZE))
}

fn checkbox(
    checkbox: &Checkbox,
    focus: &FocusHandle,
    name: &SharedString,
    disabled: bool,
    window: &Window,
    cx: &App,
) -> Stateful<Div> {
    let palette = theme(window, cx);
    let Checkbox {
        checked, on_toggle, ..
    } = checkbox.clone();
    div()
        .id("checkbox")
        .debug_selector(|| "row-checkbox".into())
        .role(Role::CheckBox)
        .aria_label(format!("Toggle {name}"))
        .aria_toggled(checked.into())
        .report_disabled(disabled)
        .flex_none()
        .size(px(CHECKBOX_SIZE))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(CHECKBOX_RADIUS))
        .border_1()
        .border_color(if checked {
            palette.accent
        } else {
            palette.muted
        })
        .when(checked, |mark| {
            mark.bg(palette.accent)
                .text_color(palette.bg)
                .child(TextIcon(CHECK, CHECK_SIZE))
        })
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .map(|mark| {
            if disabled {
                mark.opacity(DISABLED_OPACITY).cursor_not_allowed()
            } else {
                mark.track_focus(&focus.clone().tab_stop(true))
                    .cursor_pointer()
                    .focus_visible(move |style| style.shadow(focus_ring(palette.border)))
                    .on_click(move |_, window, cx| on_toggle(!checked, window, cx))
            }
        })
}

fn rail(color: Rgba, rtl: bool) -> BoxShadow {
    let x = if rtl { -RAIL_WIDTH } else { RAIL_WIDTH };
    BoxShadow::new(px(x), px(0.), color.into()).inset()
}

impl Reorder {
    /// The index a key press moves the row to.
    fn key_target(&self, event: &KeyDownEvent) -> Option<usize> {
        let modifiers = event.keystroke.modifiers;
        if !modifiers.alt || modifiers.control || modifiers.platform || modifiers.shift {
            return None;
        }
        match event.keystroke.key.as_str() {
            "up" => self.index.checked_sub(1),
            "down" => Some(self.index + 1).filter(|next| *next < self.count),
            _ => None,
        }
    }

    fn attach(
        self,
        row: Stateful<Div>,
        state: &Entity<RowState>,
        name: SharedString,
        window: &Window,
        cx: &App,
    ) -> Stateful<Div> {
        let accent = theme(window, cx).accent;
        let index = self.index;
        let (over, list, target) = (self.list.clone(), self.list.clone(), self.list.clone());
        let (drop, keys) = (self.on_move.clone(), self);
        row.cursor_grab()
            .on_drag(RowDrag(state.downgrade()), move |_, _, _, cx| {
                cx.new(|_| RowGhost(name.clone()))
            })
            .can_drop(move |dragged, _, cx| {
                dragged
                    .downcast_ref::<RowDrag>()
                    .and_then(|drag| drag.index(&list, cx))
                    .is_some_and(|from| from != index)
            })
            // The line marks the edge the row lands on.
            .drag_over::<RowDrag>(move |style, drag, _, cx| {
                let y = if drag.index(&over, cx) < Some(index) {
                    -DROP_LINE_WIDTH
                } else {
                    DROP_LINE_WIDTH
                };
                style.shadow(vec![BoxShadow::new(px(0.), px(y), accent.into()).inset()])
            })
            .on_drop(move |drag: &RowDrag, window, cx| {
                if let Some(from) = drag.index(&target, cx).filter(|from| *from != index) {
                    drop(from, index, window, cx);
                }
            })
            .on_key_down(move |event, window, cx| {
                if let Some(target) = keys.key_target(event) {
                    cx.stop_propagation();
                    (keys.on_move)(keys.index, target, window, cx);
                }
            })
    }
}

impl RenderOnce for EditableListRow {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = theme(window, cx);
        let rtl = TextDirection::is_rtl(cx);
        let busy = self.busy;
        let key = ElementId::from((self.id.clone(), "row"));
        let state = self.state.take().unwrap_or_else(|| {
            window.use_keyed_state(key, cx, |window, cx| {
                let id = window.with_global_id("deletion".into(), |id, _| id.clone());
                let edit = cx.new(|cx| NameEdit::new(window, cx));
                RowState::new(edit, RowFocus::new(cx), id, cx)
            })
        });
        let place = (self.reorder.as_ref()).map(|reorder| (reorder.list.clone(), reorder.index));
        state.update(cx, |state, _| state.place = place.filter(|_| !busy));
        let edit = state.read(cx).edit.clone();
        // A change in the edit has to redraw the row's view.
        edit.read(cx);
        let rename_label =
            (self.rename_label.clone()).unwrap_or_else(|| format!("Rename {}", self.name).into());
        self.sync_edit(&edit, window, cx);
        if let Some(requested) = self.rename_requested {
            NameEdit::follow_request(&edit, requested, self.name.clone(), window, cx);
        }
        let rename: Option<Action> = self.on_rename.is_some().then(|| {
            let (edit, name) = (edit.clone(), self.name.clone());
            Rc::new(move |window: &mut Window, cx: &mut App| {
                NameEdit::open(&edit, name.clone(), window, cx);
            }) as Action
        });
        let press = self.body_press(rename.as_ref());
        let field = NameEdit::field(
            &edit,
            rename_label.clone(),
            SharedString::default(),
            window,
            cx,
        );
        let renaming = field.is_some();

        let name = match field {
            Some(field) => field
                .debug_selector(|| "row-field".into())
                .rounded(px(LABEL_RADIUS))
                .px(px(LABEL_PADDING_X)),
            None => {
                let trailing_size = window.text_style().font_size.to_pixels(window.rem_size());
                row(rtl)
                    .id("label")
                    .debug_selector(|| "row-label".into())
                    .role(Role::Button)
                    .aria_label(self.name.clone())
                    .report_disabled(press.is_none())
                    .track_focus(&edit.read(cx).home().clone().tab_stop(true))
                    .items_center()
                    .justify_between()
                    .gap(px(LABEL_GAP))
                    .px(px(LABEL_PADDING_X))
                    .rounded(px(LABEL_RADIUS))
                    // Keeps the size of the field's border.
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .hover(move |style| style.bg(palette.accent.opacity(HOVER_TINT)))
                    .focus_visible(move |style| style.shadow(focus_ring(palette.border)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .when(rtl, |text| text.text_right())
                            .child(self.name.clone()),
                    )
                    .children(self.trailing.take().map(|trailing| {
                        div()
                            .flex_none()
                            .text_color(palette.muted)
                            .text_size(trailing_size * TRAILING_SCALE)
                            .child(trailing)
                    }))
                    .when_some(press, |label, press| {
                        label
                            .cursor_pointer()
                            .on_click(move |_, window, cx| press(window, cx))
                    })
            }
        }
        .flex_1()
        .min_w_0()
        .h(px(LABEL_HEIGHT));

        let leading = match (self.leading_control.take(), self.leading_icon.take()) {
            (Some(control), _) => Some(
                div()
                    .id("leading-control")
                    // The row's cover stops the pointer. This stops the keys that activate.
                    .when(busy, |slot| {
                        slot.capture_key_down(|event, _, cx| {
                            if event.keystroke.key != "tab" {
                                cx.stop_propagation();
                            }
                        })
                        .capture_key_up(|event, _, cx| {
                            if event.keystroke.key != "tab" {
                                cx.stop_propagation();
                            }
                        })
                    })
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(control)
                    .into_any_element(),
            ),
            (None, icon) => icon,
        };
        let focus = state.read(cx).focus.clone();
        let pencil = rename.filter(|_| !renaming).map(|rename| {
            let label = rename_label;
            icon_button(
                "row-rename",
                PENCIL,
                "Rename",
                label,
                palette.text,
                busy,
                palette,
            )
            .when(!busy, |button| {
                button
                    .track_focus(&focus.pencil.clone().tab_stop(true))
                    .on_click(move |_, window, cx| rename(window, cx))
            })
        });
        let trash = self.delete(&state).filter(|_| !renaming).map(|delete| {
            let label = (self.delete_label.clone())
                .unwrap_or_else(|| format!("Delete {}", self.name).into());
            let disabled = busy || self.delete_disabled || state.read(cx).is_deleting(cx);
            let focus = focus.trash.tab_stop(!disabled);
            icon_button(
                "row-delete",
                TRASH,
                "Delete",
                label,
                palette.red,
                disabled,
                palette,
            )
            // It keeps focus while the delete is pending.
            .track_focus(&focus)
            .when(!disabled, |button| {
                button.on_click(move |_, window, cx| delete(window, cx))
            })
        });

        let row = row(rtl)
            .id(self.id)
            .relative()
            .items_center()
            .gap(px(ROW_GAP))
            .px(px(ROW_PADDING_X))
            .py(px(ROW_PADDING_Y))
            .min_w_0()
            .when(!self.in_list, |row| row.rounded(px(ROW_RADIUS)))
            .when(self.active, |row| {
                row.bg(palette.accent.opacity(ACTIVE_TINT))
                    .when(self.in_list, |row| {
                        row.shadow(vec![rail(palette.accent, rtl)])
                    })
            })
            .children(self.reorder.as_ref().map(|_| {
                div()
                    .debug_selector(|| "row-grip".into())
                    .flex_none()
                    .text_color(palette.muted)
                    .child(TextIcon(GRIP, GRIP_SIZE))
            }))
            .children(leading.map(|leading| div().flex().flex_none().items_center().child(leading)))
            .children((self.checkbox.as_ref()).map(|mark| {
                let disabled = busy || mark.disabled;
                checkbox(mark, &focus.checkbox, &self.name, disabled, window, cx)
            }))
            .child(name)
            .children(pencil)
            .children(trash)
            .map(|row| {
                if busy {
                    // Covers every part, so presses reach nothing in the row.
                    return row
                        .opacity(DISABLED_OPACITY)
                        .child(div().absolute().inset_0().block_mouse_except_scroll());
                }
                let row = row
                    .when_some(self.on_context_menu, |row, open| {
                        let (keys, bounds) = (open.clone(), state.read(cx).bounds.clone());
                        let placed = bounds.clone();
                        row.on_mouse_down(MouseButton::Right, move |event, window, cx| {
                            open(event.position, window, cx);
                        })
                        .on_key_down(move |event, window, cx| {
                            if is_menu_key(&event.keystroke) {
                                cx.stop_propagation();
                                keys(menu_position(bounds.get(), rtl), window, cx);
                            }
                        })
                        .child(overlay_probe(move |bounds, _, _| placed.set(bounds)))
                    })
                    .when_some(self.info, |row, info| {
                        row.aria_description(info.clone()).tooltip(hint(info))
                    });
                match self.reorder {
                    Some(reorder) => reorder.attach(row, &state, self.name, window, cx),
                    None => row,
                }
            });
        let presence = state.read(cx).presence.clone();
        let hidden = state.downgrade();
        let presence = presence.track_place(window, cx, move |window, cx| {
            if let Some(row) = hidden.upgrade() {
                RowState::close_dialog(&row, window, cx);
            }
        });
        // A row in a panel counts while it is scrolled away, since the panel can reveal it.
        let view = state.read(cx).view.clone();
        let view = if self.in_list {
            view.track_place(window, cx, |_, _| {})
        } else {
            view.track(window, cx, |_, _| {})
        };
        // Beside the row, so a busy row neither dims the dialog nor takes its keys.
        div()
            .min_w_0()
            .child(row.reveal_on_focus())
            .children(state.read(cx).dialog.clone())
            .child(presence)
            .child(view)
    }
}
