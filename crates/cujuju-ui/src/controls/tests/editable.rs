use super::*;
use crate::{controls::*, input::bind_input_keys};
use cujuju_core::date::CalendarDate;
use gpui::{Entity, FocusHandle, MouseDownEvent, MouseUpEvent, SharedString, Task, point};

const SAVE_TIME: Duration = Duration::from_millis(50);

type Row = fn(EditableListRow, &Rows) -> EditableListRow;

struct Rows {
    name: String,
    setup: Row,
    busy: bool,
    requested: bool,
    shown: bool,
    /// Whether saves and confirmations succeed.
    accept: bool,
    /// Whether they take time.
    slow: bool,
    checked: bool,
    other: FocusHandle,
    log: Log<String>,
}

type View = Entity<Harness<Rows>>;

fn answer(accept: bool, slow: bool, cx: &App) -> Task<bool> {
    if !slow {
        return Task::ready(accept);
    }
    let timer = cx.background_executor().timer(SAVE_TIME);
    cx.spawn(async move |_| {
        timer.await;
        accept
    })
}

fn row(cx: &mut TestAppContext, setup: Row) -> (View, VisualTestContext) {
    cx.update(bind_input_keys);
    let state = Rows {
        name: "Old".into(),
        setup,
        busy: false,
        requested: false,
        shown: true,
        accept: true,
        slow: false,
        checked: false,
        other: cx.update(|cx| cx.focus_handle()),
        log: Log::default(),
    };
    open(cx, state, |state, _, _| {
        let other = div()
            .id("other")
            .debug_selector(|| "other".into())
            .size(px(20.))
            .track_focus(&state.other.clone().tab_stop(true));
        let log = state.log.clone();
        let row = editable_list_row("row", state.name.clone())
            .busy(state.busy)
            .rename_requested(state.requested)
            .on_rename_close(move |_, _| log.push("close".into()));
        let row = state.shown.then(|| (state.setup)(row, state));
        div()
            .w(px(300.))
            .children(row)
            .child(other)
            .into_any_element()
    })
}

fn renames(row: EditableListRow, state: &Rows) -> EditableListRow {
    let (log, accept, slow) = (state.log.clone(), state.accept, state.slow);
    row.on_rename(move |name, _, cx| {
        log.push(format!("save {name}"));
        answer(accept, slow, cx)
    })
}

fn deletes(row: EditableListRow, state: &Rows) -> EditableListRow {
    let (asked, deleted) = (state.log.clone(), state.log.clone());
    let (accept, slow) = (state.accept, state.slow);
    row.confirm_delete(move |request, _, cx| {
        asked.push(format!("{}: {}", request.title, request.message));
        answer(accept, slow, cx)
    })
    .on_delete(move |_, _| {
        deleted.push("deleted".into());
        Task::ready(())
    })
}

fn log(view: &View, cx: &mut VisualTestContext) -> Vec<String> {
    view.read_with(cx, |view, _| view.state.log.take())
}

fn update<S: 'static>(
    view: &Entity<Harness<S>>,
    cx: &mut VisualTestContext,
    change: impl FnOnce(&mut S),
) {
    view.update(cx, |view, cx| {
        change(&mut view.state);
        cx.notify();
    });
    settle(cx);
}

fn shows(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

fn type_text(cx: &mut VisualTestContext, text: &str) {
    cx.simulate_input(text);
    settle(cx);
}

fn wait(cx: &mut VisualTestContext) {
    cx.advance_clock(SAVE_TIME);
    settle(cx);
}

fn blank(cx: &mut VisualTestContext) {
    cx.simulate_click(point(px(900.), px(700.)), Modifiers::none());
    settle(cx);
}

#[gpui::test]
fn pressing_the_name_activates_then_toggles_then_renames(cx: &mut TestAppContext) {
    let (view, ref mut cx) = row(cx, |row, state| {
        let (activated, toggled) = (state.log.clone(), state.log.clone());
        let row = renames(row, state);
        let row = row.checkbox(state.checked, false, move |next, _, _| {
            toggled.push(format!("toggle {next}"));
        });
        if state.slow {
            row.on_activate(move |_, _| activated.push("activate".into()))
        } else {
            row
        }
    });
    click(cx, "row-label");
    press(cx, "enter");
    click(cx, "row-checkbox");
    press(cx, "space");
    assert_eq!(log(&view, cx), ["toggle true"; 4]);
    update(&view, cx, |state| state.slow = true);
    click(cx, "row-label");
    assert_eq!(log(&view, cx), ["activate"]);
    click(cx, "row-checkbox");
    press(cx, "space");
    assert_eq!(log(&view, cx), ["toggle true"; 2]);
    // A disabled checkbox leaves the press to renaming.
    update(&view, cx, |state| {
        state.setup = |row, state| renames(row, state).checkbox(false, true, |_, _, _| panic!());
    });
    click(cx, "row-checkbox");
    assert!(!shows(cx, "row-field"));
    click(cx, "row-label");
    assert!(shows(cx, "row-field"));
}

#[gpui::test]
fn renaming_saves_trimmed_text_and_returns_focus(cx: &mut TestAppContext) {
    let (view, ref mut cx) = row(cx, renames);
    let label = cx.debug_bounds("row-label").unwrap();
    click(cx, "row-rename");
    let field = cx.debug_bounds("row-field").unwrap();
    assert_eq!(
        field.size.height, label.size.height,
        "the row keeps its size"
    );
    // The whole name is selected, so typing replaces it.
    type_text(cx, " New ");
    press(cx, "enter");
    assert_eq!(log(&view, cx), ["save New", "close"]);
    assert!(!shows(cx, "row-field") && shows(cx, "row-rename"));
    // Focus is on the name again.
    press(cx, "enter");
    assert!(shows(cx, "row-field"));
    type_text(cx, "Other");
    press(cx, "escape");
    assert!(!shows(cx, "row-field"));
    assert_eq!(log(&view, cx), ["close"]);
    for text in [" ", "Old"] {
        press(cx, "enter");
        type_text(cx, text);
        press(cx, "enter");
        assert_eq!(log(&view, cx), ["close"], "nothing to save for {text:?}");
    }
}

#[gpui::test]
fn leaving_the_field_saves_and_leaves_focus_alone(cx: &mut TestAppContext) {
    let (view, ref mut cx) = row(cx, renames);
    click(cx, "row-rename");
    type_text(cx, "New");
    click(cx, "other");
    assert_eq!(log(&view, cx), ["save New", "close"]);
    let focus = |cx: &mut VisualTestContext| cx.update(|window, cx| window.focused(cx));
    let other = view.read_with(cx, |view, _| view.state.other.clone());
    assert_eq!(focus(cx), Some(other));
    // Empty space cannot take focus, but a press there still leaves the field.
    click(cx, "row-rename");
    type_text(cx, "Newer");
    blank(cx);
    assert_eq!(log(&view, cx), ["save Newer", "close"]);
    // So does removing the row.
    click(cx, "row-rename");
    type_text(cx, "Newest");
    update(&view, cx, |state| state.shown = false);
    assert_eq!(log(&view, cx), ["save Newest", "close"]);
}

#[gpui::test]
fn a_failed_save_keeps_the_text_for_another_try(cx: &mut TestAppContext) {
    let (view, ref mut cx) = row(cx, renames);
    update(&view, cx, |state| {
        (state.accept, state.slow) = (false, true)
    });
    click(cx, "row-rename");
    type_text(cx, "New");
    press(cx, "enter");
    // Neither typing nor another commit does anything while saving.
    type_text(cx, "x");
    press(cx, "enter");
    blank(cx);
    assert_eq!(log(&view, cx), ["save New"]);
    wait(cx);
    assert!(shows(cx, "row-field"));
    assert!(log(&view, cx).is_empty());
    click(cx, "row-field");
    update(&view, cx, |state| state.accept = true);
    press(cx, "end");
    type_text(cx, "er");
    press(cx, "enter");
    wait(cx);
    assert_eq!(log(&view, cx), ["save Newer", "close"]);
}

#[gpui::test]
fn a_failed_keyboard_save_leaves_the_field_focused(cx: &mut TestAppContext) {
    let (view, ref mut cx) = row(cx, renames);
    update(&view, cx, |state| {
        (state.accept, state.slow) = (false, true)
    });
    click(cx, "row-rename");
    type_text(cx, "New");
    press(cx, "enter");
    wait(cx);
    type_text(cx, "!");
    press(cx, "enter");
    assert_eq!(log(&view, cx), ["save New", "save New!"]);
    // Removing the row while saving reports nothing more, since the save fails.
    update(&view, cx, |state| state.shown = false);
    wait(cx);
    assert!(log(&view, cx).is_empty());
}

#[gpui::test]
fn a_busy_row_defers_a_blur_and_refuses_the_rest(cx: &mut TestAppContext) {
    let (view, ref mut cx) = row(cx, |row, state| deletes(renames(row, state), state));
    click(cx, "row-rename");
    type_text(cx, "New");
    update(&view, cx, |state| state.busy = true);
    press(cx, "enter");
    assert!(log(&view, cx).is_empty());
    click(cx, "other");
    assert!(log(&view, cx).is_empty() && shows(cx, "row-field"));
    update(&view, cx, |state| state.busy = false);
    assert_eq!(log(&view, cx), ["save New", "close"]);
    update(&view, cx, |state| state.busy = true);
    for part in ["row-label", "row-rename", "row-delete"] {
        click(cx, part);
    }
    assert!(!shows(cx, "row-field") && log(&view, cx).is_empty());
}

#[gpui::test]
fn the_owner_can_request_a_rename_once(cx: &mut TestAppContext) {
    let (view, ref mut cx) = row(cx, renames);
    update(&view, cx, |state| {
        (state.busy, state.requested) = (true, true)
    });
    assert!(!shows(cx, "row-field"));
    update(&view, cx, |state| state.busy = false);
    assert!(shows(cx, "row-field"), "the request waited");
    press(cx, "escape");
    update(&view, cx, |_| {});
    assert!(
        !shows(cx, "row-field"),
        "holding the request does not reopen it"
    );
    update(&view, cx, |state| state.requested = false);
    update(&view, cx, |state| state.requested = true);
    assert!(shows(cx, "row-field"));
}

#[gpui::test]
fn deleting_asks_first_and_runs_once(cx: &mut TestAppContext) {
    let (view, ref mut cx) = row(cx, deletes);
    update(&view, cx, |state| state.slow = true);
    click(cx, "row-delete");
    click(cx, "row-delete");
    assert_eq!(log(&view, cx), ["Delete: Delete \"Old\"?"]);
    // The answer counts even if the row turned busy meanwhile.
    update(&view, cx, |state| state.busy = true);
    wait(cx);
    assert_eq!(log(&view, cx), ["deleted"]);
    update(&view, cx, |state| {
        (state.busy, state.accept) = (false, false);
        state.setup = |row, state| {
            deletes(row, state)
                .delete_title("Remove")
                .delete_message("Sure?")
        };
    });
    press(cx, "enter");
    wait(cx);
    assert_eq!(
        log(&view, cx),
        ["Remove: Sure?"],
        "focus stayed on the button"
    );
    update(&view, cx, |state| {
        state.setup = |row, state| deletes(row, state).delete_disabled(true);
    });
    click(cx, "row-delete");
    assert!(log(&view, cx).is_empty());
}

/// Deletes with the built-in confirmation dialog.
fn removes(row: EditableListRow, state: &Rows) -> EditableListRow {
    let (log, slow) = (state.log.clone(), state.slow);
    row.on_delete(move |_, cx| {
        log.push("deleted".into());
        if !slow {
            return Task::ready(());
        }
        let timer = cx.background_executor().timer(SAVE_TIME);
        cx.spawn(async move |_| timer.await)
    })
}

#[gpui::test]
fn the_dialog_deletes_only_on_confirmation(cx: &mut TestAppContext) {
    let (view, ref mut cx) = row(cx, removes);
    click(cx, "row-delete");
    let trash = center(cx, "row-delete");
    assert!(shows(cx, "alert-dialog"));
    let tree = a11y_tree(cx);
    assert!(tree.contains("AlertDialog") && tree.contains("Delete \\\"Old\\\"?"));
    // The backdrop neither closes the dialog nor passes the press on.
    for position in [trash, center(cx, "other"), point(px(900.), px(700.))] {
        cx.simulate_click(position, Modifiers::none());
        settle(cx);
        assert!(shows(cx, "alert-dialog") && log(&view, cx).is_empty());
    }
    press(cx, "escape");
    assert!(!shows(cx, "alert-dialog") && log(&view, cx).is_empty());
    // Focus is back on the button, and the safe choice comes first.
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(shows(cx, "alert-dialog"));
    press(cx, "enter");
    assert!(!shows(cx, "alert-dialog") && log(&view, cx).is_empty());
    click(cx, "row-delete");
    click(cx, "alert-dialog-cancel");
    assert!(!shows(cx, "alert-dialog") && log(&view, cx).is_empty());
    click(cx, "row-delete");
    click(cx, "alert-dialog-confirm");
    assert_eq!(log(&view, cx), ["deleted"]);
    assert!(!shows(cx, "alert-dialog"));
}

/// GPUI's delay for native hints, and a little more.
const HINT_TIME: Duration = Duration::from_millis(600);

fn hover(cx: &mut VisualTestContext, position: Point<gpui::Pixels>, time: Duration) {
    cx.simulate_mouse_move(position, None, Modifiers::none());
    cx.advance_clock(time);
    settle(cx);
}

#[gpui::test]
fn the_dialog_covers_the_hint_of_its_row(cx: &mut TestAppContext) {
    let (_, ref mut cx) = row(cx, |row, state| removes(row, state).info("Details"));
    let trash = center(cx, "row-delete");
    let aside = point(px(1.), px(0.));
    for (step, time) in [HINT_TIME / 6, HINT_TIME].into_iter().enumerate() {
        let pending = step == 0;
        hover(cx, point(px(900.), px(700.)), HINT_TIME);
        hover(cx, trash, time);
        assert_eq!(shows(cx, "hint"), !pending);
        // The pointer stays still from here on.
        cx.simulate_click(trash, Modifiers::none());
        cx.advance_clock(HINT_TIME);
        settle(cx);
        assert!(shows(cx, "alert-dialog"));
        assert!(!shows(cx, "hint"), "pending: {pending}");
        press(cx, "escape");
        assert!(!shows(cx, "alert-dialog"));
        hover(cx, trash + aside, HINT_TIME);
        assert!(shows(cx, "hint"), "it returns after the dialog");
    }
}

#[gpui::test]
fn a_pending_deletion_runs_once(cx: &mut TestAppContext) {
    let (view, ref mut cx) = row(cx, removes);
    update(&view, cx, |state| state.slow = true);
    click(cx, "row-delete");
    click(cx, "alert-dialog-confirm");
    click(cx, "alert-dialog-confirm");
    for key in ["enter", "space", "escape"] {
        press(cx, key);
    }
    click(cx, "row-delete");
    assert!(
        shows(cx, "alert-dialog"),
        "a running deletion stays visible"
    );
    wait(cx);
    assert_eq!(log(&view, cx), ["deleted"]);
    assert!(!shows(cx, "alert-dialog"));
    // The row can be deleted again if it is still there.
    click(cx, "row-delete");
    click(cx, "alert-dialog-confirm");
    wait(cx);
    assert_eq!(log(&view, cx), ["deleted"]);
}

#[gpui::test]
fn a_save_compares_with_the_current_name(cx: &mut TestAppContext) {
    let (view, ref mut cx) = row(cx, renames);
    click(cx, "row-rename");
    type_text(cx, "New");
    update(&view, cx, |state| state.name = "New".into());
    press(cx, "enter");
    assert_eq!(log(&view, cx), ["close"], "the owner has that name already");
    click(cx, "row-rename");
    update(&view, cx, |state| state.name = "Newest".into());
    type_text(cx, "New");
    press(cx, "enter");
    assert_eq!(log(&view, cx), ["save New", "close"]);
}

#[gpui::test]
fn a_refused_save_takes_the_keyboard_back(cx: &mut TestAppContext) {
    let (view, ref mut cx) = row(cx, renames);
    update(&view, cx, |state| {
        (state.slow, state.accept) = (true, false)
    });
    click(cx, "row-rename");
    type_text(cx, "New");
    press(cx, "enter");
    blank(cx);
    wait(cx);
    type_text(cx, "er");
    press(cx, "enter");
    assert_eq!(log(&view, cx), ["save New", "save Newer"]);
}

#[gpui::test]
fn returning_to_a_busy_field_cancels_its_deferred_save(cx: &mut TestAppContext) {
    let (view, ref mut cx) = row(cx, renames);
    click(cx, "row-rename");
    type_text(cx, "New");
    update(&view, cx, |state| state.busy = true);
    click(cx, "other");
    focus_next(cx);
    update(&view, cx, |state| state.busy = false);
    assert!(log(&view, cx).is_empty() && shows(cx, "row-field"));
}

#[gpui::test]
fn a_rename_requested_while_busy_waits(cx: &mut TestAppContext) {
    let (view, ref mut cx) = row(cx, renames);
    update(&view, cx, |state| {
        (state.busy, state.requested) = (true, true)
    });
    assert!(!shows(cx, "row-field"));
    update(&view, cx, |state| state.busy = false);
    assert!(shows(cx, "row-field"));
    let tree = a11y_tree(cx);
    assert!(tree.contains("TextInput"), "{tree}");
    assert!(tree.contains("Rename"), "{tree}");
}

#[gpui::test]
fn a_row_that_turns_busy_drops_a_pressed_key(cx: &mut TestAppContext) {
    let (view, ref mut cx) = row(cx, |row, state| {
        let log = state.log.clone();
        row.leading_control(
            div()
                .id("control")
                .debug_selector(|| "control".into())
                .size(px(20.))
                .focusable()
                .tab_stop(true)
                .on_click(move |_, _, _| log.push("control".into())),
        )
    });
    click(cx, "control");
    assert_eq!(log(&view, cx), ["control"]);
    cx.simulate_event(gpui::KeyDownEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
        is_held: false,
        prefer_character_input: false,
    });
    update(&view, cx, |state| state.busy = true);
    let keystroke = Keystroke::parse("space").unwrap();
    cx.simulate_event(KeyUpEvent { keystroke });
    assert!(log(&view, cx).is_empty());
}

#[gpui::test]
fn slots_keep_their_order_and_presses(cx: &mut TestAppContext) {
    let (view, ref mut cx) = row(cx, |row, state| {
        let (control, menu) = (state.log.clone(), state.log.clone());
        row.checkbox(false, false, |_, _, _| {})
            .leading_icon(div().debug_selector(|| "icon".into()).size(px(10.)))
            .leading_control(
                div()
                    .id("control")
                    .debug_selector(|| "control".into())
                    .size(px(10.))
                    .focusable()
                    .tab_stop(true)
                    .on_click(move |_, _, _| control.push("control".into())),
            )
            .trailing(div().debug_selector(|| "count".into()).child("3"))
            .on_context_menu(move |_, _, _| menu.push("menu".into()))
    });
    assert!(!shows(cx, "icon"), "the control replaces the icon");
    assert!(center(cx, "control").x < center(cx, "row-label").x);
    assert!(center(cx, "row-label").x < center(cx, "count").x);
    click(cx, "control");
    let at = center(cx, "row-checkbox");
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    assert_eq!(log(&view, cx), ["control", "menu"]);
    update(&view, cx, |state| state.busy = true);
    click(cx, "control");
    press(cx, "enter");
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    assert!(log(&view, cx).is_empty(), "a busy row is inert");
}

struct Items {
    items: Vec<EditableItem>,
    open: bool,
    setup: fn(EditableListFlyout, &Items, &Entity<Harness<Items>>) -> EditableListFlyout,
    accept: bool,
    slow: bool,
    log: Log<String>,
}

fn list(
    cx: &mut TestAppContext,
    setup: fn(EditableListFlyout, &Items, &Entity<Harness<Items>>) -> EditableListFlyout,
) -> (Entity<Harness<Items>>, VisualTestContext) {
    cx.update(bind_input_keys);
    let state = Items {
        items: ["a", "b", "c"].map(|id| EditableItem::new(id, id)).into(),
        open: false,
        setup,
        accept: true,
        slow: false,
        log: Log::default(),
    };
    let (view, mut visual) = open(cx, state, |state, _, cx| {
        let (view, dismissed) = (cx.entity(), cx.entity());
        let trigger = div()
            .id("trigger")
            .debug_selector(|| "trigger".into())
            .size(px(30.))
            .focusable()
            .tab_stop(true)
            .on_click(cx.listener(|view, _, _, cx| {
                view.state.open = !view.state.open;
                cx.notify();
            }));
        let flyout = editable_list_flyout(
            "lists",
            "Lists",
            trigger,
            state.open,
            state.items.clone(),
            move |_, cx| {
                dismissed.update(cx, |view, cx| {
                    view.state.log.push("dismiss".into());
                    view.state.open = false;
                    cx.notify();
                });
            },
        );
        (state.setup)(flyout, state, &view).into_any_element()
    });
    let cx = &mut visual;
    click(cx, "trigger");
    (view, visual)
}

fn entries(view: &Entity<Harness<Items>>, cx: &mut VisualTestContext) -> Vec<String> {
    view.read_with(cx, |view, _| view.state.log.take())
}

fn creates(
    flyout: EditableListFlyout,
    state: &Items,
    _: &Entity<Harness<Items>>,
) -> EditableListFlyout {
    let (log, accept, slow) = (state.log.clone(), state.accept, state.slow);
    flyout.on_create(move |name, _, cx| {
        log.push(format!("create {name}"));
        answer(accept, slow, cx)
    })
}

#[gpui::test]
fn adding_an_item_keeps_failed_text_and_returns_focus(cx: &mut TestAppContext) {
    let (view, ref mut cx) = list(cx, creates);
    let button = cx.debug_bounds("list-create").unwrap();
    click(cx, "list-create");
    assert_eq!(
        cx.debug_bounds("list-create-field").unwrap(),
        button,
        "nothing shifts"
    );
    type_text(cx, " New ");
    press(cx, "enter");
    assert_eq!(entries(&view, cx), ["create New"]);
    assert!(!shows(cx, "list-create-field"));
    press(cx, "enter");
    type_text(cx, "Dropped");
    press(cx, "escape");
    assert!(shows(cx, "list-create") && entries(&view, cx).is_empty());
    update(&view, cx, |state| {
        (state.accept, state.slow) = (false, true)
    });
    press(cx, "enter");
    type_text(cx, "Again");
    press(cx, "enter");
    press(cx, "enter");
    wait(cx);
    type_text(cx, "!");
    press(cx, "enter");
    assert_eq!(entries(&view, cx), ["create Again", "create Again!"]);
}

#[gpui::test]
fn leaving_the_new_item_saves_it_or_drops_an_empty_one(cx: &mut TestAppContext) {
    let (view, ref mut cx) = list(cx, creates);
    click(cx, "list-create");
    click(cx, "list-rows");
    assert!(shows(cx, "list-create"), "an empty field closes");
    click(cx, "list-create");
    type_text(cx, "New");
    blank(cx);
    assert_eq!(entries(&view, cx), ["dismiss", "create New"]);
    // The trigger has focus again.
    press(cx, "enter");
    assert!(shows(cx, "list-create"));
}

#[gpui::test]
fn escape_closes_the_field_before_the_panel(cx: &mut TestAppContext) {
    let (view, ref mut cx) = list(cx, |flyout, state, view| {
        creates(flyout, state, view).on_rename(|_, _, _, _| Task::ready(true))
    });
    click(cx, "row-rename");
    press(cx, "escape");
    assert!(entries(&view, cx).is_empty());
    press(cx, "escape");
    assert_eq!(entries(&view, cx), ["dismiss"]);
}

#[gpui::test]
fn rows_take_their_own_settings(cx: &mut TestAppContext) {
    let (view, ref mut cx) = list(cx, |flyout, state, _| {
        let (activated, own) = (state.log.clone(), state.log.clone());
        flyout
            .on_activate(move |item, _, _| activated.push(format!("activate {}", item.id)))
            .on_rename(|_, _, _, _| Task::ready(true))
            .on_delete(|_, _, _| Task::ready(()))
            .empty_message("Nothing here")
            .configure(move |item, row| {
                let own = own.clone();
                match item.id.as_ref() {
                    "a" => row.no_rename().no_delete(),
                    "b" => row.on_activate(move |_, _| own.push("own".into())),
                    _ => row,
                }
            })
    });
    // The selectors name the last row drawn, so leave one row at a time.
    for (id, expected, editable) in [
        ("a", "activate a", false),
        ("b", "own", true),
        ("c", "activate c", true),
    ] {
        update(&view, cx, |state| {
            state.items = vec![EditableItem::new(id, id)]
        });
        click(cx, "row-label");
        assert_eq!(entries(&view, cx), [expected]);
        assert_eq!(shows(cx, "row-rename"), editable);
        assert_eq!(shows(cx, "row-delete"), editable);
    }
    assert!(!shows(cx, "list-empty") && !shows(cx, "list-create"));
    update(&view, cx, |state| state.items.clear());
    assert!(shows(cx, "list-empty"));
}

#[gpui::test]
fn a_confirmation_does_not_dismiss_the_panel(cx: &mut TestAppContext) {
    let (view, ref mut cx) = list(cx, |flyout, state, view| {
        let (view, accept) = (view.clone(), state.accept);
        flyout
            .confirm_delete(move |_, _, cx| answer(accept, true, cx))
            .on_delete(move |item, _, cx| {
                let id: SharedString = item.id.clone();
                view.update(cx, |view, cx| {
                    view.state.items.retain(|item| item.id != id);
                    cx.notify();
                });
                Task::ready(())
            })
    });
    click(cx, "row-delete");
    // This stands for a press in the confirmation.
    blank(cx);
    assert!(entries(&view, cx).is_empty() && shows(cx, "list-panel"));
    wait(cx);
    assert_eq!(view.read_with(cx, |view, _| view.state.items.len()), 2);
    // The focused row is gone, but the panel still hears Escape.
    press(cx, "escape");
    assert_eq!(entries(&view, cx), ["dismiss"]);
}

#[gpui::test]
fn rows_move_by_drag_and_by_key(cx: &mut TestAppContext) {
    let (view, ref mut cx) = list(cx, |flyout, state, view| {
        let (log, view) = (state.log.clone(), view.clone());
        flyout
            .on_activate(|_, _, _| panic!("a drag is not a press"))
            .on_rename(|_, _, _, _| Task::ready(true))
            .on_move(move |from, to, _, cx| {
                log.push(format!("{from} to {to}"));
                view.update(cx, |view, cx| {
                    let item = view.state.items.remove(from);
                    view.state.items.insert(to, item);
                    cx.notify();
                });
            })
    });
    let last = center(cx, "row-label");
    let height = cx.debug_bounds("list-rows").unwrap().size.height / 3.;
    let first = point(last.x, last.y - height * 2.);
    let drag = |cx: &mut VisualTestContext, from: Point<gpui::Pixels>, to| {
        cx.simulate_event(MouseDownEvent {
            position: from,
            button: LEFT,
            click_count: 1,
            ..Default::default()
        });
        cx.simulate_mouse_move(from + point(px(5.), px(5.)), LEFT, Modifiers::none());
        cx.simulate_mouse_move(to, LEFT, Modifiers::none());
        cx.simulate_event(MouseUpEvent {
            position: to,
            button: LEFT,
            click_count: 1,
            ..Default::default()
        });
        settle(cx);
    };
    drag(cx, first, last);
    let order = |view: &Entity<Harness<Items>>, cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| {
            let ids = view.state.items.iter().map(|item| item.id.to_string());
            ids.collect::<String>()
        })
    };
    assert_eq!(order(&view, cx), "bca");
    drag(cx, last, first);
    assert_eq!(order(&view, cx), "abc");
    // A press on a button does not start a drag.
    let pencil = center(cx, "row-rename");
    drag(cx, pencil, first);
    assert_eq!(entries(&view, cx), ["0 to 2", "2 to 0"]);
    // Focus the last row's name, then move it up past the start.
    cx.simulate_mouse_down(last, LEFT, Modifiers::none());
    cx.simulate_mouse_up(point(px(900.), px(700.)), LEFT, Modifiers::none());
    for key in ["alt-down", "alt-up", "alt-up", "alt-up"] {
        press(cx, key);
    }
    assert_eq!(
        entries(&view, cx),
        ["2 to 1", "1 to 0"],
        "focus follows the row"
    );
    assert_eq!(order(&view, cx), "cab");
}

#[gpui::test]
fn a_dragged_row_keeps_its_place_when_the_list_changes(cx: &mut TestAppContext) {
    let (view, ref mut cx) = list(cx, |flyout, state, _| {
        let log = state.log.clone();
        flyout.on_move(move |from, to, _, _| log.push(format!("{from} to {to}")))
    });
    let from = center(cx, "row-label");
    cx.simulate_event(MouseDownEvent {
        position: from,
        button: LEFT,
        click_count: 1,
        ..Default::default()
    });
    cx.simulate_mouse_move(from + point(px(6.), px(6.)), LEFT, Modifiers::none());
    settle(cx);
    // The dragged row was third. Now it is second.
    update(&view, cx, |state| {
        state.items.remove(0);
    });
    let last = center(cx, "row-label");
    let height = cx.debug_bounds("list-rows").unwrap().size.height / 2.;
    let to = point(last.x, last.y - height);
    cx.simulate_mouse_move(to, LEFT, Modifiers::none());
    cx.simulate_event(MouseUpEvent {
        position: to,
        button: LEFT,
        click_count: 1,
        ..Default::default()
    });
    settle(cx);
    assert_eq!(entries(&view, cx), ["1 to 0"]);
}

#[gpui::test]
fn the_dialog_keeps_its_keys_from_the_panel(cx: &mut TestAppContext) {
    let (view, ref mut cx) = list(cx, |flyout, state, _| {
        let (moved, deleted) = (state.log.clone(), state.log.clone());
        flyout
            .on_move(move |from, to, _, _| moved.push(format!("{from} to {to}")))
            .on_create(|_, _, _| Task::ready(true))
            .on_delete(move |item, _, _| {
                deleted.push(format!("delete {}", item.id));
                Task::ready(())
            })
    });
    click(cx, "row-delete");
    for key in ["alt-up", "up", "a", "tab", "shift-tab"] {
        press(cx, key);
        assert!(shows(cx, "alert-dialog") && entries(&view, cx).is_empty());
    }
    // Escape closes one layer at a time.
    press(cx, "escape");
    assert!(!shows(cx, "alert-dialog") && shows(cx, "list-panel"));
    assert!(entries(&view, cx).is_empty());
    click(cx, "row-delete");
    click(cx, "alert-dialog-confirm");
    assert_eq!(entries(&view, cx), ["delete c"]);
    assert!(shows(cx, "list-panel"));
    press(cx, "escape");
    assert_eq!(entries(&view, cx), ["dismiss"]);
}

fn renames_items(
    flyout: EditableListFlyout,
    state: &Items,
    view: &Entity<Harness<Items>>,
) -> EditableListFlyout {
    let (log, accept, slow) = (state.log.clone(), state.accept, state.slow);
    creates(flyout, state, view).on_rename(move |item, name, _, cx| {
        log.push(format!("{} to {name}", item.id));
        answer(accept, slow, cx)
    })
}

fn refuse_slowly(view: &Entity<Harness<Items>>, cx: &mut VisualTestContext) {
    update(view, cx, |state| (state.accept, state.slow) = (false, true));
}

#[gpui::test]
fn a_refused_rename_survives_the_panel(cx: &mut TestAppContext) {
    let (view, ref mut cx) = list(cx, renames_items);
    refuse_slowly(&view, cx);
    click(cx, "row-rename");
    type_text(cx, "Amended");
    blank(cx);
    assert_eq!(entries(&view, cx), ["dismiss", "c to Amended"]);
    wait(cx);
    assert!(!shows(cx, "list-panel"));
    click(cx, "trigger");
    assert!(shows(cx, "row-field"), "the refused name is still there");
    // The next try saves the same text.
    update(&view, cx, |state| state.accept = true);
    click(cx, "row-field");
    press(cx, "end");
    type_text(cx, "!");
    press(cx, "enter");
    wait(cx);
    assert_eq!(entries(&view, cx), ["c to Amended!"]);
    assert!(!shows(cx, "row-field"));
}

#[gpui::test]
fn an_owner_that_closes_the_panel_leaves_the_field(cx: &mut TestAppContext) {
    let (view, ref mut cx) = list(cx, renames_items);
    refuse_slowly(&view, cx);
    for (part, event) in [("row-rename", "c to New"), ("list-create", "create New")] {
        click(cx, part);
        type_text(cx, "New");
        update(&view, cx, |state| state.open = false);
        assert_eq!(entries(&view, cx), [event], "saved once");
        // The panel is open again before the answer arrives.
        update(&view, cx, |state| state.open = true);
        wait(cx);
        assert!(shows(cx, "row-field"));
        assert!(entries(&view, cx).is_empty());
    }
    assert!(shows(cx, "list-create-field"));
    // The draft goes with its item.
    update(&view, cx, |state| {
        state.items.pop();
    });
    assert!(!shows(cx, "row-field"));
}

#[gpui::test]
fn a_save_that_ends_while_the_panel_is_closed_leaves_focus_alone(cx: &mut TestAppContext) {
    let (view, ref mut cx) = list(cx, renames_items);
    update(&view, cx, |state| state.slow = true);
    click(cx, "row-rename");
    type_text(cx, "New");
    press(cx, "enter");
    blank(cx);
    wait(cx);
    assert_eq!(entries(&view, cx), ["c to New", "dismiss"]);
    // The trigger has it.
    press(cx, "enter");
    assert!(shows(cx, "list-panel") && !shows(cx, "row-field"));
}

#[gpui::test]
fn a_refused_name_in_the_panel_takes_the_keyboard_back(cx: &mut TestAppContext) {
    let (view, ref mut cx) = list(cx, renames_items);
    refuse_slowly(&view, cx);
    for (part, events) in [
        ("row-rename", ["c to New", "c to New!"]),
        ("list-create", ["create New", "create New!"]),
    ] {
        click(cx, part);
        type_text(cx, "New");
        press(cx, "enter");
        // Focus is dropped before the answer, so the panel takes it.
        cx.update(|window, cx| window.blur(cx));
        settle(cx);
        wait(cx);
        type_text(cx, "!");
        press(cx, "enter");
        wait(cx);
        assert_eq!(entries(&view, cx), events);
        update(&view, cx, |state| state.accept = true);
        press(cx, "enter");
        wait(cx);
        entries(&view, cx);
        update(&view, cx, |state| state.accept = false);
    }
}

#[gpui::test]
fn a_row_that_turns_busy_cannot_be_dropped(cx: &mut TestAppContext) {
    let (view, ref mut cx) = list(cx, |flyout, state, _| {
        let (log, busy) = (state.log.clone(), state.slow);
        flyout
            .on_move(move |from, to, _, _| log.push(format!("{from} to {to}")))
            .configure(move |item, row| row.busy(busy && item.id == "c"))
    });
    let from = center(cx, "row-label");
    let height = cx.debug_bounds("list-rows").unwrap().size.height / 3.;
    let to = point(from.x, from.y - height);
    for (busy, moves) in [(true, vec![]), (false, vec!["2 to 1"])] {
        cx.simulate_event(MouseDownEvent {
            position: from,
            button: LEFT,
            click_count: 1,
            ..Default::default()
        });
        cx.simulate_mouse_move(from + point(px(6.), px(6.)), LEFT, Modifiers::none());
        update(&view, cx, |state| state.slow = busy);
        cx.simulate_mouse_move(to, LEFT, Modifiers::none());
        cx.simulate_event(MouseUpEvent {
            position: to,
            button: LEFT,
            click_count: 1,
            ..Default::default()
        });
        settle(cx);
        assert_eq!(entries(&view, cx), moves);
        update(&view, cx, |state| state.slow = false);
    }
}

#[gpui::test]
fn tabbing_scrolls_rows_into_view(cx: &mut TestAppContext) {
    let (view, ref mut cx) = list(cx, |flyout, _, _| {
        flyout.on_rename(|_, _, _, _| Task::ready(true))
    });
    update(&view, cx, |state| {
        state.items = (0..50)
            .map(|item| EditableItem::new(format!("i{item}"), format!("Item {item}")))
            .collect();
    });
    // The selectors name the last row.
    let inside = |cx: &mut VisualTestContext| {
        let position = center(cx, "row-label");
        cx.debug_bounds("list-rows").unwrap().contains(&position)
    };
    assert!(!inside(cx));
    press(cx, "shift");
    for _ in 0..99 {
        focus_next(cx);
    }
    assert!(inside(cx));
    press(cx, "enter");
    assert!(shows(cx, "row-field"), "the last row has the focus");
    press(cx, "escape");
    // Pressing beside the row's controls gives the panel focus, so Escape still closes it.
    let row = cx.debug_bounds("row-label").unwrap();
    cx.simulate_click(row.origin - point(px(3.), px(0.)), Modifiers::none());
    press(cx, "escape");
    assert_eq!(entries(&view, cx), ["dismiss"]);
}

#[gpui::test]
fn a_row_moved_by_key_stays_in_view(cx: &mut TestAppContext) {
    let (view, ref mut cx) = list(cx, |flyout, state, view| {
        let (log, view) = (state.log.clone(), view.clone());
        flyout
            .on_rename(|_, _, _, _| Task::ready(true))
            .on_move(move |from, to, _, cx| {
                log.push(format!("{from} to {to}"));
                view.update(cx, |view, cx| {
                    let item = view.state.items.remove(from);
                    view.state.items.insert(to, item);
                    cx.notify();
                });
            })
    });
    update(&view, cx, |state| {
        state.items = (0..50)
            .map(|item| EditableItem::new(format!("i{item}"), format!("Item {item}")))
            .collect();
    });
    press(cx, "shift");
    focus_next(cx);
    for _ in 0..49 {
        press(cx, "alt-down");
    }
    assert_eq!(entries(&view, cx).last().unwrap(), "48 to 49");
    let position = center(cx, "row-label");
    assert!(
        cx.debug_bounds("list-rows").unwrap().contains(&position),
        "{position:?} {:?}",
        cx.debug_bounds("list-rows")
    );
}

#[gpui::test]
fn a_requested_rename_scrolls_into_view(cx: &mut TestAppContext) {
    let (view, ref mut cx) = list(cx, |flyout, state, view| {
        renames_items(flyout, state, view)
            .configure(|item, row| row.rename_requested(item.id == "i49"))
    });
    update(&view, cx, |state| {
        state.items = (0..50)
            .map(|item| EditableItem::new(format!("i{item}"), format!("Item {item}")))
            .collect();
    });
    cx.run_frame(); // Reveal the newly focused field.
    let position = center(cx, "row-field");
    type_text(cx, "New");
    press(cx, "enter");
    assert_eq!(entries(&view, cx), ["i49 to New"]);
    assert!(
        cx.debug_bounds("list-rows").unwrap().contains(&position),
        "{position:?} {:?}",
        cx.debug_bounds("list-rows")
    );
}

#[gpui::test]
fn a_running_delete_survives_the_panel(cx: &mut TestAppContext) {
    let (view, ref mut cx) = list(cx, |flyout, state, _| {
        let log = state.log.clone();
        flyout
            .confirm_delete(|_, _, _| Task::ready(true))
            .on_delete(move |item, _, cx| {
                log.push(format!("delete {}", item.id));
                let timer = cx.background_executor().timer(Duration::from_secs(5));
                cx.spawn(async move |_| timer.await)
            })
    });
    click(cx, "row-delete");
    assert_eq!(entries(&view, cx), ["delete c"]);
    blank(cx);
    assert_eq!(entries(&view, cx), ["dismiss"]);
    click(cx, "trigger");
    click(cx, "row-delete");
    assert_eq!(
        entries(&view, cx),
        Vec::<String>::new(),
        "same item deleted twice"
    );
}

#[gpui::test]
fn a_removed_list_does_not_wait_for_its_confirmation(cx: &mut TestAppContext) {
    let (view, ref mut cx) = open(cx, (true, Log::<String>::default()), |state, _, _| {
        let log = state.1.clone();
        let chip = chip_flyout("t", "Tags", Default::default(), [], |_, _, _| {})
            .open(true)
            .on_open_change(move |open, _, _| log.push(format!("chip {open}")));
        let flyout = editable_list_flyout(
            "lists",
            "Lists",
            div().size(px(30.)),
            true,
            [EditableItem::new("a", "a")],
            |_, _| {},
        )
        .confirm_delete(|_, _, cx| answer(false, true, cx))
        .on_delete(|_, _, _| Task::ready(()));
        div()
            .child(chip)
            .children(state.0.then_some(flyout))
            .into_any_element()
    });
    click(cx, "row-delete");
    update(&view, cx, |state| state.0 = false);
    update(&view, cx, |_| {});
    let _ = view.read_with(cx, |view, _| view.state.1.take());
    press(cx, "escape");
    let before = view.read_with(cx, |view, _| view.state.1.take());
    wait(cx);
    press(cx, "escape");
    let after = view.read_with(cx, |view, _| view.state.1.take());
    assert_eq!(after, ["chip false"]);
    assert_eq!(before, ["chip false"]);
}

#[gpui::test]
fn a_delete_outlasts_its_dialog_and_the_panel(cx: &mut TestAppContext) {
    let (view, ref mut cx) = list(cx, |flyout, state, _| {
        let log = state.log.clone();
        flyout.on_delete(move |item, _, cx| {
            log.push(format!("delete {}", item.id));
            let timer = cx.background_executor().timer(SAVE_TIME);
            cx.spawn(async move |_| timer.await)
        })
    });
    click(cx, "row-delete");
    click(cx, "alert-dialog-confirm");
    update(&view, cx, |state| state.open = false);
    assert!(!shows(cx, "alert-dialog"));
    update(&view, cx, |state| state.open = true);
    click(cx, "row-delete");
    assert!(!shows(cx, "alert-dialog"), "it is still being deleted");
    assert_eq!(entries(&view, cx), ["delete c"]);
    // The item is still there, so it can be tried again afterwards.
    wait(cx);
    click(cx, "row-delete");
    assert!(shows(cx, "alert-dialog"));
}

#[gpui::test]
fn a_confirmation_that_goes_out_of_sight_is_canceled(cx: &mut TestAppContext) {
    let (view, ref mut cx) = open(cx, (None, Log::<String>::default()), |state, _, _| {
        let log = state.1.clone();
        let section = collapsible("s", "Filters", move |_, _| {
            editable_list_row("row", "Old").on_delete(move |_, _| {
                log.push("deleted".into());
                Task::ready(())
            })
        });
        let section = section.force_open(state.0);
        div().w(px(300.)).child(section).into_any_element()
    });
    let set = |open, cx: &mut VisualTestContext| {
        update(&view, cx, |state| state.0 = Some(open));
    };
    click(cx, "row-delete");
    assert!(shows(cx, "alert-dialog"));
    set(false, cx);
    assert!(!cx.update(|window, cx| crate::layer::modal_open(window, cx)));
    for key in ["tab", "tab", "enter"] {
        press(cx, key);
    }
    set(true, cx);
    assert!(!shows(cx, "alert-dialog"));
    assert!(view.read_with(cx, |view, _| view.state.1.take()).is_empty());
    click(cx, "row-delete");
    click(cx, "alert-dialog-confirm");
    let log = view.read_with(cx, |view, _| view.state.1.take());
    assert_eq!(log, ["deleted"]);
}

/// The owner keeps the panel open, whatever it asks.
#[gpui::test]
fn a_confirmation_ends_with_the_section_around_its_panel(cx: &mut TestAppContext) {
    for way in [None, Some(Away::Closing), Some(Away::Clipped)] {
        let state = (way, false, Log::<String>::default());
        let (view, ref mut cx) = open(cx, state, |(way, away, log), window, cx| {
            let log = log.clone();
            let items = [EditableItem::new("a", "a")];
            let trigger = div().size(px(30.));
            let flyout = editable_list_flyout("l", "Lists", trigger, true, items, |_, _| {})
                .on_delete(move |item, _, _| {
                    log.push(format!("delete {}", item.id));
                    Task::ready(())
                });
            let content = |_: &mut Window, _: &mut App| flyout.into_any_element();
            match way {
                Some(way) => way.place(*away, content, window, cx),
                None => collapsible("s", "Filters", content)
                    .force_open(Some(!away))
                    .into_any_element(),
            }
        });
        click(cx, "row-delete");
        assert!(shows(cx, "alert-dialog"), "{way:?}");
        update(&view, cx, |state| state.1 = true);
        assert!(
            !cx.update(|window, cx| crate::layer::modal_open(window, cx)),
            "{way:?}"
        );
        for key in ["tab", "tab", "enter"] {
            press(cx, key);
        }
        let log = view.read_with(cx, |view, _| view.state.2.take());
        assert!(log.is_empty(), "{way:?}: {log:?}");
    }
}

/// A row, or the panel around it, leaves the page and returns while its item is being deleted.
#[gpui::test]
fn a_returning_row_is_still_being_deleted(cx: &mut TestAppContext) {
    #[derive(Clone, Copy, Debug)]
    enum Leaves {
        Row,
        Item,
        Panel,
    }
    for leaves in [Leaves::Row, Leaves::Item, Leaves::Panel] {
        for asks in [false, true] {
            let state = (leaves, asks, true, Log::<String>::default());
            let (view, ref mut cx) = open(cx, state, |(leaves, asks, shown, log), _, _| {
                let (asks, log) = (*asks, log.clone());
                let delete = move |cx: &mut App| {
                    log.push("delete".into());
                    let timer = cx.background_executor().timer(SAVE_TIME);
                    cx.spawn(async move |_| timer.await)
                };
                if let Leaves::Row = leaves {
                    let row = editable_list_row("row", "a").on_delete(move |_, cx| delete(cx));
                    let row = if asks {
                        row.confirm_delete(|_, _, _| Task::ready(true))
                    } else {
                        row
                    };
                    return div()
                        .w(px(300.))
                        .children(shown.then_some(row))
                        .into_any_element();
                }
                let keeps_item = *shown || matches!(leaves, Leaves::Panel);
                let items = keeps_item.then(|| EditableItem::new("a", "a"));
                let trigger = div().size(px(30.));
                let flyout = editable_list_flyout("l", "Lists", trigger, true, items, |_, _| {})
                    .on_delete(move |_, _, cx| delete(cx));
                let flyout = if asks {
                    flyout.confirm_delete(|_, _, _| Task::ready(true))
                } else {
                    flyout
                };
                let keeps_panel = *shown || matches!(leaves, Leaves::Item);
                div()
                    .children(keeps_panel.then_some(flyout))
                    .into_any_element()
            });
            let log = view.read_with(cx, |view, _| view.state.3.clone());
            let delete = |cx: &mut VisualTestContext| {
                click(cx, "row-delete");
                if shows(cx, "alert-dialog-confirm") {
                    click(cx, "alert-dialog-confirm");
                }
            };
            delete(cx);
            assert_eq!(log.take(), ["delete"], "{leaves:?}, asks {asks}");
            for shown in [false, true] {
                update(&view, cx, |state| state.2 = shown);
                update(&view, cx, |_| {});
            }
            delete(cx);
            assert!(log.take().is_empty(), "{leaves:?}, asks {asks}");
            wait(cx);
            delete(cx);
            assert_eq!(log.take(), ["delete"], "it can be tried again");
        }
    }
}

/// The owner keeps the panel open, but it leaves as soon as the section starts to close.
#[gpui::test]
fn a_panel_asks_nothing_while_the_section_around_it_closes(cx: &mut TestAppContext) {
    for asks in [false, true] {
        let state = (asks, false, Log::<String>::default());
        let (view, ref mut cx) = open(cx, state, |(asks, away, log), window, cx| {
            let (deletes, questions) = (log.clone(), log.clone());
            let items = [EditableItem::new("a", "a")];
            let trigger = div().size(px(30.));
            let flyout = editable_list_flyout("l", "Lists", trigger, true, items, |_, _| {})
                .on_delete(move |item, _, _| {
                    deletes.push(format!("delete {}", item.id));
                    Task::ready(())
                });
            let flyout = if *asks {
                flyout.confirm_delete(move |_, _, _| {
                    questions.push("ask".into());
                    Task::ready(true)
                })
            } else {
                flyout
            };
            Away::Closing.place(*away, |_, _| flyout.into_any_element(), window, cx)
        });
        let trash = center(cx, "row-delete");
        update(&view, cx, |state| state.1 = true);
        frame(cx, Duration::from_millis(100));
        assert!(!shows(cx, "row-delete"), "asks {asks}");
        cx.simulate_click(trash, Modifiers::none());
        assert!(!shows(cx, "alert-dialog"), "asks {asks}");
        for key in ["tab", "tab", "enter"] {
            press(cx, key);
        }
        let log = view.read_with(cx, |view, _| view.state.2.take());
        assert!(log.is_empty(), "asks {asks}: {log:?}");
    }
}

/// A panel without a trigger of its own still takes input.
#[gpui::test]
fn a_panel_at_an_empty_trigger_deletes(cx: &mut TestAppContext) {
    for on_clip_edge in [false, true] {
        let state = (on_clip_edge, Log::<String>::default());
        let (view, ref mut cx) = open(cx, state, |(on_clip_edge, log), _, _| {
            let log = log.clone();
            let items = [EditableItem::new("a", "a")];
            let flyout = editable_list_flyout("l", "Lists", div(), true, items, |_, _| {})
                .on_delete(move |item, _, _| {
                    log.push(format!("delete {}", item.id));
                    Task::ready(())
                });
            div()
                .size(px(200.))
                .when(*on_clip_edge, |clip| clip.overflow_hidden())
                .child(flyout)
                .into_any_element()
        });
        click(cx, "row-delete");
        click(cx, "alert-dialog-confirm");
        let log = view.read_with(cx, |view, _| view.state.1.take());
        assert_eq!(log, ["delete a"], "on the clip edge {on_clip_edge}");
    }
}

#[gpui::test]
async fn a_deletion_ends_though_its_window_has_closed(cx: &mut TestAppContext) {
    for asks in [false, true] {
        let app = cx.clone();
        let (view, ref mut first) =
            open(cx, (asks, Log::<String>::default()), |(asks, log), _, _| {
                let log = log.clone();
                let row = editable_list_row("row", "a").on_delete(move |_, cx| {
                    log.push("delete".into());
                    let timer = cx.background_executor().timer(SAVE_TIME);
                    cx.spawn(async move |_| timer.await)
                });
                let row = if *asks {
                    row.confirm_delete(|_, _, _| Task::ready(true))
                } else {
                    row
                };
                div().w(px(300.)).child(row).into_any_element()
            });
        let log = view.read_with(first, |view, _| view.state.1.clone());
        let delete = |cx: &mut VisualTestContext| {
            click(cx, "row-delete");
            if shows(cx, "alert-dialog-confirm") {
                click(cx, "alert-dialog-confirm");
            }
        };
        delete(first);
        assert_eq!(log.take(), ["delete"], "asks {asks}");
        first.update(|window, _| window.remove_window());
        first.run_until_parked_with_frame();
        let root = view.clone();
        let window = app.update(|cx| cx.open_window(Default::default(), |_, _| root));
        let window = window.await.unwrap();
        let second = &mut VisualTestContext::from_window(window.into(), &app);
        second.run_until_parked_with_frame();
        delete(second);
        assert!(log.take().is_empty(), "asks {asks}: it is still running");
        wait(second);
        delete(second);
        assert_eq!(log.take(), ["delete"], "asks {asks}: it can be tried again");
        wait(second);
    }
}

/// A section that stays mounted hides the row and its question, then shows the row again.
#[gpui::test]
fn a_hidden_question_does_not_return_with_its_row(cx: &mut TestAppContext) {
    let (view, ref mut cx) = open(
        cx,
        (true, Log::<String>::default()),
        |(shown, log), _, _| {
            let log = log.clone();
            let row = editable_list_row("row", "a").on_delete(move |_, _| {
                log.push("delete".into());
                Task::ready(())
            });
            collapsible("s", "Filters", |_, _| {
                div().w(px(300.)).child(row).into_any_element()
            })
            .force_open(Some(*shown))
            .into_any_element()
        },
    );
    let log = view.read_with(cx, |view, _| view.state.1.clone());
    click(cx, "row-delete");
    assert!(shows(cx, "alert-dialog"));
    update(&view, cx, |state| state.0 = false);
    assert!(!cx.update(|window, cx| crate::layer::modal_open(window, cx)));
    // The keys that would confirm. They may reach the header of the section instead.
    press(cx, "tab");
    press(cx, "enter");
    assert!(log.take().is_empty());
    update(&view, cx, |state| state.0 = true);
    update(&view, cx, |_| {});
    assert!(!shows(cx, "alert-dialog"));
    click(cx, "row-delete");
    // A new question starts on Cancel.
    press(cx, "enter");
    assert!(!shows(cx, "alert-dialog"));
    assert!(log.take().is_empty());
    click(cx, "row-delete");
    press(cx, "tab");
    press(cx, "enter");
    assert_eq!(log.take(), ["delete"]);
}

/// The owner keeps the panel open, but none of its trigger can be seen.
#[gpui::test]
fn a_panel_hides_when_its_trigger_only_touches_the_clip_edge(cx: &mut TestAppContext) {
    let state = (px(0.), Log::<String>::default());
    let (view, ref mut cx) = open(cx, state, |(left, log), _, _| {
        let log = log.clone();
        let items = [EditableItem::new("a", "a")];
        let trigger = div().size(px(30.));
        let flyout = editable_list_flyout("l", "Lists", trigger, true, items, move |_, _| {
            log.push("dismiss".into());
        });
        div()
            .relative()
            .size(px(200.))
            .overflow_hidden()
            .child(div().absolute().left(*left).child(flyout))
            .into_any_element()
    });
    let log = view.read_with(cx, |view, _| view.state.1.clone());
    for (left, shown) in [(px(199.), true), (px(200.), false), (px(0.), true)] {
        update(&view, cx, |state| state.0 = left);
        update(&view, cx, |_| {});
        assert_eq!(shows(cx, "list-panel"), shown, "at {left}");
        let expected = if shown { vec![] } else { vec!["dismiss"] };
        assert_eq!(log.take(), expected, "at {left}");
    }
}

/// Whether the list is out of view, whether a picker is beside it, and what they report.
type KeptOpen = (bool, bool, Log<String>);

/// Its owner keeps the list open while its trigger is out of view.
fn kept_open(
    cx: &mut TestAppContext,
    with_picker: bool,
) -> (Entity<Harness<KeptOpen>>, VisualTestContext) {
    cx.update(bind_input_keys);
    let state = (false, with_picker, Log::<String>::default());
    open(cx, state, |(away, with_picker, log), window, cx| {
        let (saves, picks) = (log.clone(), log.clone());
        let trigger = div().size(px(30.));
        let items = [EditableItem::new("a", "a")];
        let list = editable_list_flyout("l", "Lists", trigger, true, items, |_, _| {}).on_rename(
            move |_, name, _, _| {
                saves.push(name.to_owned());
                Task::ready(false)
            },
        );
        let today = CalendarDate::parse("2026-01-12").unwrap();
        let dates = [Expiration::new("2026-01-16")];
        let picker = date_picker("p", "Expiration", None, dates, today, move |date, _, _| {
            picks.push(date.key.to_string());
        })
        .open(*away);
        div()
            .child(Away::Clipped.place(*away, |_, _| list.into_any_element(), window, cx))
            .children(with_picker.then_some(picker))
            .into_any_element()
    })
}

#[gpui::test]
fn a_hidden_list_leaves_the_keys_to_a_visible_picker(cx: &mut TestAppContext) {
    let (view, ref mut cx) = kept_open(cx, true);
    let log = view.read_with(cx, |view, _| view.state.2.clone());
    assert!(shows(cx, "list-panel"));
    update(&view, cx, |state| state.0 = true);
    assert!(!shows(cx, "list-panel"));
    press(cx, "down");
    press(cx, "enter");
    assert_eq!(log.take(), ["2026-01-16"]);
}

#[gpui::test]
fn a_refused_name_has_the_keyboard_when_its_list_returns(cx: &mut TestAppContext) {
    let (view, ref mut cx) = kept_open(cx, false);
    let log = view.read_with(cx, |view, _| view.state.2.clone());
    click(cx, "row-rename");
    type_text(cx, "Draft");
    update(&view, cx, |state| state.0 = true);
    assert_eq!(log.take(), ["Draft"]);
    update(&view, cx, |state| state.0 = false);
    type_text(cx, "s");
    press(cx, "enter");
    assert_eq!(log.take(), ["Drafts"]);
}

/// The request waits for its row, so it takes no focus from what can be seen.
#[gpui::test]
fn a_rename_requested_while_hidden_waits(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    for (way, was_busy) in Away::ALL
        .into_iter()
        .flat_map(|way| [(way, false), (way, true)])
    {
        let other = cx.update(|cx| cx.focus_handle());
        // Shown, busy, requested.
        let state = (true, was_busy, was_busy, other.clone(), way);
        let (view, ref mut cx) = open(
            cx,
            state,
            |(shown, busy, requested, other, way), window, cx| {
                let row = editable_list_row("row", "a")
                    .on_rename(|_, _, _| Task::ready(true))
                    .busy(*busy)
                    .rename_requested(*requested);
                let row = |_: &mut Window, _: &mut App| row.into_any_element();
                let section = way.place(!*shown, row, window, cx);
                div()
                    .child(div().id("other").size(px(20.)).track_focus(other))
                    .child(section)
                    .into_any_element()
            },
        );
        update(&view, cx, |state| state.0 = false);
        cx.update(|window, cx| window.focus(&other, cx));
        update(&view, cx, |state| (state.1, state.2) = (false, true));
        // During the closing animation, then after it.
        for elapsed in [Duration::ZERO, Duration::from_secs(1)] {
            frame(cx, elapsed);
            update(&view, cx, |_| {});
            assert!(cx.update(|window, _| other.is_focused(window)));
        }
        update(&view, cx, |state| state.0 = true);
        // The section has no height yet in its first frame.
        frame(cx, Duration::from_secs(1));
        settle(cx);
        assert!(shows(cx, "row-field"), "{way:?}, busy before: {was_busy}");
        assert!(!cx.update(|window, _| other.is_focused(window)));
    }
}

struct Saving {
    away: bool,
    /// Hides the list with its parent instead of clipping its trigger.
    unseen: bool,
    accept: bool,
    log: Log<String>,
}

/// The list stays open while a save runs, but it goes out of view.
#[gpui::test]
fn a_save_that_ends_out_of_view_leaves_the_keys_alone(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    for (unseen, accept) in [(false, false), (false, true), (true, false), (true, true)] {
        for part in ["list-create", "row-rename"] {
            let state = Saving {
                away: false,
                unseen,
                accept,
                log: Log::default(),
            };
            let (view, ref mut cx) = open(cx, state, |state, window, cx| {
                let (accept, picks) = (state.accept, state.log.clone());
                let trigger = div().size(px(30.));
                let items = [EditableItem::new("a", "a")];
                let list = editable_list_flyout("l", "Lists", trigger, true, items, |_, _| {})
                    .on_create(move |_, _, cx| answer(accept, true, cx))
                    .on_rename(move |_, _, _, cx| answer(accept, true, cx));
                let list = if state.unseen {
                    div()
                        .when(state.away, |parent| parent.hidden())
                        .child(list)
                        .into_any_element()
                } else {
                    let list = |_: &mut Window, _: &mut App| list.into_any_element();
                    Away::Clipped.place(state.away, list, window, cx)
                };
                let today = CalendarDate::parse("2026-01-12").unwrap();
                let dates = [Expiration::new("2026-01-16")];
                let pick = move |date: &Expiration, _: &mut Window, _: &mut App| {
                    picks.push(date.key.to_string());
                };
                let picker =
                    date_picker("p", "Expiration", None, dates, today, pick).open(state.away);
                div().child(list).child(picker).into_any_element()
            });
            let log = view.read_with(cx, |view, _| view.state.log.clone());
            click(cx, part);
            type_text(cx, "Draft");
            press(cx, "enter");
            update(&view, cx, |state| state.away = true);
            wait(cx);
            press(cx, "down");
            press(cx, "enter");
            let case = format!("{part}, unseen {unseen}, accept {accept}");
            assert_eq!(log.take(), ["2026-01-16"], "{case}");
        }
    }
}
