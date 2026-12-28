use crate::*;
use cujuju_ui::{
    alert_dialog::{AlertDialog, AlertDialogOptions},
    context_menu::{
        ContextMenu, ContextMenuOptions, MenuButton, MenuEntry, MenuItem, MenuSlider, Submenu,
    },
    input::bind_input_keys,
};

type Menu = Entity<ContextMenu>;

fn page(cx: &mut TestAppContext) -> (Menu, FocusHandle, VisualTestContext) {
    cx.update(bind_input_keys);
    let ((menu, page), _, mut visual) = host(
        cx,
        |window, cx| (cx.new(|cx| ContextMenu::new(window, cx)), cx.focus_handle()),
        |(menu, page), _, _| div().size_full().track_focus(page).child(menu.clone()),
    );
    let cx = &mut visual;
    cx.move_focus(&page);
    (menu, page, visual)
}

fn open_at(
    menu: &Menu,
    left: f32,
    top: f32,
    options: ContextMenuOptions,
    cx: &mut VisualTestContext,
) {
    cx.update(|window, cx| {
        menu.update(cx, |menu, cx| menu.open(at(left, top), options, window, cx))
    });
    cx.run_until_parked_with_frame();
}

fn is_open(menu: &Menu, cx: &mut VisualTestContext) -> bool {
    menu.read_with(cx, |menu, _| menu.is_open())
}

fn item(log: &Log, label: &'static str) -> MenuItem {
    let log = log.clone();
    MenuItem::new(label, move |_, _| note(&log, label))
}

/// Cut, two submenus, a disabled submenu, then Paste.
fn edit(log: &Log) -> ContextMenuOptions {
    let recent = Submenu::new(
        "Recent",
        [
            item(log, "One").into(),
            item(log, "Two").into(),
            Submenu::new("Older", [item(log, "Three").into()]).into(),
        ],
    );
    let symbols = Submenu::new(
        "Symbols",
        [item(log, "AAPL").into(), item(log, "MSFT").into()],
    );
    let closed = log.clone();
    ContextMenuOptions::new([
        item(log, "Cut").into(),
        recent.into(),
        symbols.into(),
        Submenu::new("Locked", [item(log, "Never").into()])
            .disabled(true)
            .into(),
        MenuEntry::Divider,
        item(log, "Paste").into(),
    ])
    .on_close(move |_, _| note(&closed, "closed"))
}

#[gpui::test]
fn opens_at_the_pointer_and_stays_inside_the_window(cx: &mut TestAppContext) {
    let log = Log::default();
    let (menu, _, ref mut cx) = page(cx);
    open_at(&menu, 100., 120., edit(&log), cx);
    assert_eq!(cx.bounds("menu-level-0").origin, at(100., 120.));
    open_at(&menu, 795., 595., edit(&log), cx);
    let (_, _, right, bottom) = corners(cx.bounds("menu-level-0"));
    assert_eq!((right, bottom), (796., 596.));
    cx.update(|window, cx| menu.update(cx, |menu, cx| menu.move_to(at(50., 60.), window, cx)));
    cx.run_until_parked_with_frame();
    assert_eq!(cx.bounds("menu-level-0").origin, at(50., 60.));
}

#[gpui::test]
fn reserved_edges_are_kept_clear(cx: &mut TestAppContext) {
    use cujuju_ui::hooks::FloatingInsets;
    cx.update(|cx| {
        cx.set_global(FloatingInsets(gpui::Edges {
            top: px(40.),
            ..Default::default()
        }))
    });
    let (menu, _, ref mut cx) = page(cx);
    open_at(&menu, 100., 5., edit(&Log::default()), cx);
    assert_eq!(cx.bounds("menu-level-0").top(), px(44.));
}

#[gpui::test]
fn a_click_acts_closes_and_returns_focus(cx: &mut TestAppContext) {
    let log = Log::default();
    let (menu, page, ref mut cx) = page(cx);
    open_at(&menu, 100., 100., edit(&log), cx);
    assert!(!cx.has_focus(&page));
    cx.click_on("menu-Cut");
    assert_eq!(taken(&log), ["Cut", "closed"]);
    assert!(!is_open(&menu, cx) && cx.has_focus(&page));

    open_at(&menu, 100., 100., edit(&log), cx);
    cx.click_at(700., 500.);
    assert_eq!(taken(&log), ["closed"]);
    open_at(&menu, 100., 100., edit(&log), cx);
    cx.simulate_keystrokes("escape");
    assert_eq!(taken(&log), ["closed"]);
}

#[gpui::test]
fn item_states_follow_the_host(cx: &mut TestAppContext) {
    let log = Log::default();
    let (menu, _, ref mut cx) = page(cx);
    let on = Rc::new(RefCell::new(false));
    let (read, write) = (on.clone(), on.clone());
    let icons = Rc::new(RefCell::new(0));
    let drawn = icons.clone();
    let options = ContextMenuOptions::new([
        MenuItem::new("Grid", move |_, _| {
            let next = !*write.borrow();
            *write.borrow_mut() = next;
        })
        .checked(move |_| *read.borrow())
        .keep_open()
        .shortcut("Ctrl+G")
        .into(),
        item(&log, "Blocked")
            .disabled(true)
            .disabled_reason("Market is closed")
            .into(),
        item(&log, "Absent")
            .when(|_| false)
            .icon(move |_, _| {
                *drawn.borrow_mut() += 1;
                None
            })
            .into(),
    ]);
    open_at(&menu, 100., 100., options, cx);
    assert!(!cx.shows("menu-Absent") && *icons.borrow() == 0);
    cx.click_on("menu-Blocked");
    assert!(is_open(&menu, cx) && taken(&log).is_empty());

    let before = cx.accessible();
    cx.click_on("menu-Grid");
    assert!(is_open(&menu, cx) && *on.borrow());
    let after = cx.accessible();
    for text in ["MenuItemCheckBox", "Ctrl+G", "Market is closed"] {
        assert!(after.contains(text), "{text} missing from {after}");
    }
    let toggled = |tree: &str| tree.to_lowercase().contains("\"toggled\": \"true\"");
    assert!(!toggled(&before) && toggled(&after), "{after}");
}

#[gpui::test]
fn button_rows_and_sliders_work_by_pointer_and_keyboard(cx: &mut TestAppContext) {
    let log = Log::default();
    let (menu, _, ref mut cx) = page(cx);
    let size = Rc::new(RefCell::new(50.));
    let (read, write) = (size.clone(), size.clone());
    let (left, right) = (log.clone(), log.clone());
    let options = ContextMenuOptions::new([
        MenuEntry::Buttons(vec![
            MenuButton::new("Left", move |_, _| note(&left, "Left")),
            MenuButton::new("Off", |_, _| unreachable!()).disabled(true),
            MenuButton::new("Right", move |_, _| note(&right, "Right")),
        ]),
        MenuSlider::new(
            "Size",
            0. ..=100.,
            move |_| *read.borrow(),
            move |value, _, _| *write.borrow_mut() = value,
        )
        .step(5.)
        .unit("%")
        .into(),
        item(&log, "Last").into(),
    ]);
    open_at(&menu, 100., 100., options.clone(), cx);
    // Pointing at the slider is enough for the arrow keys.
    cx.hover("menu-Size");
    cx.simulate_keystrokes("right right left");
    assert_eq!(*size.borrow(), 55.);
    cx.simulate_keystrokes("end");
    assert_eq!(*size.borrow(), 100.);
    cx.press("down enter");
    assert_eq!(taken(&log), ["Last"]);

    open_at(&menu, 100., 100., options.clone(), cx);
    cx.press("down down enter");
    assert_eq!(taken(&log), ["Right"]);
    open_at(&menu, 100., 100., options, cx);
    cx.click_on("menu-Off");
    assert!(is_open(&menu, cx));
    cx.click_on("menu-Left");
    assert!(!is_open(&menu, cx));
}

#[gpui::test]
fn dragging_a_slider_past_its_menu_keeps_the_menu(cx: &mut TestAppContext) {
    let (menu, _, ref mut cx) = page(cx);
    let size = Rc::new(RefCell::new(50.));
    let (read, write) = (size.clone(), size.clone());
    let slider = MenuSlider::new(
        "Size",
        0. ..=100.,
        move |_| *read.borrow(),
        move |value, _, _| *write.borrow_mut() = value,
    );
    open_at(
        &menu,
        100.,
        100.,
        ContextMenuOptions::new([slider.into()]),
        cx,
    );
    let row = cx.bounds("menu-Size");
    let start = row.bottom_left() + at(60., -10.);
    let left = gpui::MouseButton::Left;
    cx.simulate_mouse_down(start, left, Modifiers::default());
    cx.simulate_mouse_move(at(700., 500.), left, Modifiers::default());
    assert_eq!(*size.borrow(), 100.);
    cx.simulate_mouse_up(at(700., 500.), left, Modifiers::default());
    cx.simulate_mouse_move(start, None, Modifiers::default());
    cx.run_until_parked_with_frame();
    assert_eq!(*size.borrow(), 100.);
    assert!(is_open(&menu, cx));
}

#[gpui::test]
fn arrow_keys_move_open_and_leave(cx: &mut TestAppContext) {
    let log = Log::default();
    let (menu, _, ref mut cx) = page(cx);
    let open = |cx: &mut VisualTestContext| open_at(&menu, 100., 100., edit(&log), cx);
    let chosen = |cx: &mut VisualTestContext, keys: &'static str| {
        cx.press(keys);
        cx.press("enter");
        let mut log = taken(&log);
        assert_eq!(log.pop().as_deref(), Some("closed"), "{keys}");
        log.concat()
    };
    open(cx);
    assert_eq!(chosen(cx, "down"), "Cut");
    open(cx);
    // Up wraps, and the disabled submenu is skipped.
    assert_eq!(chosen(cx, "up"), "Paste");
    open(cx);
    assert_eq!(chosen(cx, "down down down down"), "Paste");
    open(cx);
    assert_eq!(chosen(cx, "end home"), "Cut");
    open(cx);
    assert_eq!(chosen(cx, "down down right down"), "Two");
    open(cx);
    assert_eq!(chosen(cx, "down down enter"), "One");
    open(cx);
    assert_eq!(chosen(cx, "down down right up right"), "Three");
    open(cx);
    cx.press("down down right up right left");
    assert!(cx.shows("menu-level-1") && !cx.shows("menu-level-2"));
    cx.press("left");
    assert!(!cx.shows("menu-level-1"));
    // Focus is back on the row that opened it.
    assert_eq!(chosen(cx, "down down"), "Paste");
}

#[gpui::test]
fn escape_and_outside_presses_close_every_level(cx: &mut TestAppContext) {
    let log = Log::default();
    let (menu, page, ref mut cx) = page(cx);
    open_at(&menu, 100., 100., edit(&log), cx);
    cx.press("down down right up right");
    assert!(cx.shows("menu-level-2"));
    cx.simulate_keystrokes("escape");
    assert!(!is_open(&menu, cx) && cx.has_focus(&page));

    open_at(&menu, 100., 100., edit(&log), cx);
    cx.hover("menu-Recent");
    cx.click_on("menu-Two");
    assert_eq!(taken(&log), ["closed", "Two", "closed"]);
}

#[gpui::test]
fn hover_opens_submenus_and_switches_between_them(cx: &mut TestAppContext) {
    let log = Log::default();
    let (menu, _, ref mut cx) = page(cx);
    open_at(&menu, 100., 100., edit(&log), cx);
    cx.hover("menu-Recent");
    let (parent, child) = (cx.bounds("menu-level-0"), cx.bounds("menu-level-1"));
    assert_eq!(child.left(), parent.right());
    let row = cx.bounds("menu-Recent");
    // Straight down is not towards the submenu, so the next one opens at once.
    cx.move_to(
        f32::from(row.center().x) - 20.,
        f32::from(row.bottom()) + 10.,
    );
    assert!(cx.shows("menu-AAPL") && !cx.shows("menu-One"));
    cx.hover("menu-Locked");
    assert!(!cx.shows("menu-level-1") && !cx.shows("menu-Never"));
}

#[gpui::test]
fn a_diagonal_trip_to_the_submenu_ignores_rows_on_the_way(cx: &mut TestAppContext) {
    let (menu, _, ref mut cx) = page(cx);
    open_at(&menu, 100., 100., edit(&Log::default()), cx);
    let row = cx.bounds("menu-Recent");
    let edge = f32::from(row.right());
    let bottom = f32::from(row.bottom());
    cx.move_to(edge - 30., bottom - 3.);
    assert!(cx.shows("menu-One"));
    // Across the top of Symbols, towards the submenu.
    cx.move_to(edge - 10., bottom + 6.);
    assert!(cx.shows("menu-One"));
    cx.move_to(edge + 20., bottom + 12.);
    cx.wait(2000);
    assert!(cx.shows("menu-One"));

    cx.move_to(edge - 30., bottom - 3.);
    cx.move_to(edge - 10., bottom + 6.);
    assert!(cx.shows("menu-One"));
    cx.wait(2000);
    assert!(cx.shows("menu-AAPL") && !cx.shows("menu-One"));
}

#[gpui::test]
fn a_submenu_flips_left_and_closes_when_its_row_scrolls(cx: &mut TestAppContext) {
    let log = Log::default();
    let (menu, _, ref mut cx) = page(cx);
    let mut entries: Vec<MenuEntry> =
        vec![Submenu::new("Recent", [item(&log, "One").into()]).into()];
    entries.extend((0..60).map(|_| item(&log, "Row").into()));
    open_at(&menu, 700., 100., ContextMenuOptions::new(entries), cx);
    let (_, top, right, bottom) = corners(cx.bounds("menu-level-0"));
    assert_eq!((top, right, bottom), (4., 796., 596.));
    cx.hover("menu-Recent");
    assert_eq!(
        cx.bounds("menu-level-1").right(),
        cx.bounds("menu-level-0").left()
    );
    cx.wheel(at(700., 300.), -40.);
    assert!(!cx.shows("menu-level-1") && is_open(&menu, cx));
}

#[gpui::test]
fn keyboard_movement_scrolls_a_tall_menu(cx: &mut TestAppContext) {
    let log = Log::default();
    let (menu, _, ref mut cx) = page(cx);
    let mut entries: Vec<MenuEntry> = (0..60).map(|_| item(&log, "Row").into()).collect();
    entries.push(item(&log, "Bottom").into());
    open_at(&menu, 100., 100., ContextMenuOptions::new(entries), cx);
    assert!(cx.bounds("menu-Bottom").top() > px(600.));
    cx.press("end");
    cx.redraw();
    assert!(cx.bounds("menu-Bottom").bottom() <= px(596.));
}

#[gpui::test]
fn a_searchable_submenu_filters_and_moves_into_results(cx: &mut TestAppContext) {
    let log = Log::default();
    let (menu, _, ref mut cx) = page(cx);
    let mut rows: Vec<MenuEntry> = vec![
        item(&log, "Apple").into(),
        MenuEntry::Divider,
        item(&log, "Grape").into(),
        item(&log, "Melon").into(),
    ];
    rows.extend((0..60).map(|_| item(&log, "Filler").into()));
    let options = ContextMenuOptions::new([Submenu::new("Fruit", rows).searchable().into()]);
    open_at(&menu, 100., 100., options, cx);
    cx.hover("menu-Fruit");
    let (_, top, _, bottom) = corners(cx.bounds("menu-level-1"));
    assert_eq!(bottom - top, 360.);
    cx.simulate_input("ap");
    assert!(cx.shows("menu-Apple") && cx.shows("menu-Grape"));
    assert!(!cx.shows("menu-Melon") && !cx.shows("menu-Filler"));
    cx.press("down down enter");
    assert_eq!(taken(&log), ["Grape"]);
}

#[gpui::test]
fn a_custom_row_opens_its_submenu_without_a_row_click(cx: &mut TestAppContext) {
    let log = Log::default();
    let (menu, _, ref mut cx) = page(cx);
    let rows = log.clone();
    let custom = MenuEntry::custom_with_submenu(
        Submenu::new("Colors", [item(&log, "Red").keep_open().into()]),
        move |row, _, _| {
            let rows = rows.clone();
            div()
                .id("host-row")
                .flex()
                .on_click(move |_, _, _| note(&rows, "row"))
                .child(div().debug_selector(|| "label".into()).size(px(40.)))
                .child(row.submenu_trigger(div().debug_selector(|| "trigger".into()).size(px(20.))))
                .into_any_element()
        },
    );
    let options = ContextMenuOptions::new([
        custom,
        Submenu::new("Plain", [item(&log, "Other").into()]).into(),
    ]);
    open_at(&menu, 100., 100., options, cx);
    cx.click_on("label");
    assert_eq!(taken(&log), ["row"]);
    cx.hover("trigger");
    assert!(cx.shows("menu-Red"));
    cx.click_on("trigger");
    cx.click_on("menu-Red");
    assert_eq!(taken(&log), ["Red"]);
    assert!(is_open(&menu, cx));
    cx.hover("menu-Plain");
    assert!(cx.shows("menu-Other") && !cx.shows("menu-Red"));
}

#[gpui::test]
fn a_header_and_host_surface_apply_to_the_root(cx: &mut TestAppContext) {
    let log = Log::default();
    let (menu, _, ref mut cx) = page(cx);
    let options = edit(&log).solid().min_width(px(240.)).header(|_, _| {
        div()
            .debug_selector(|| "header".into())
            .child("AAPL")
            .into_any_element()
    });
    open_at(&menu, 100., 100., options, cx);
    assert!(cx.bounds("menu-level-0").size.width >= px(240.));
    assert!(cx.bounds("header").bottom() <= cx.bounds("menu-Cut").top());
}

#[gpui::test]
fn a_dialog_opened_from_an_item_takes_and_returns_focus(cx: &mut TestAppContext) {
    let ((menu, dialog, page), _, ref mut cx) = host(
        cx,
        |window, cx| {
            (
                cx.new(|cx| ContextMenu::new(window, cx)),
                cx.new(|cx| AlertDialog::new(window, cx)),
                cx.focus_handle(),
            )
        },
        |(menu, dialog, page), _, _| {
            div()
                .size_full()
                .track_focus(page)
                .child(menu.clone())
                .child(dialog.clone())
        },
    );
    cx.move_focus(&page);
    let shown = dialog.clone();
    let delete = MenuItem::new("Delete", move |window, cx| {
        shown.update(cx, |dialog, cx| {
            dialog.open(AlertDialogOptions::new("Delete?"), window, cx)
        });
    });
    open_at(
        &menu,
        100.,
        100.,
        ContextMenuOptions::new([delete.into()]),
        cx,
    );
    cx.click_on("menu-Delete");
    assert!(!is_open(&menu, cx) && dialog.read_with(cx, |dialog, _| dialog.is_open()));
    assert!(!cx.has_focus(&page));
    cx.simulate_keystrokes("escape");
    assert!(cx.has_focus(&page));
}

#[gpui::test]
fn rows_are_named_for_screen_readers(cx: &mut TestAppContext) {
    let (menu, _, ref mut cx) = page(cx);
    open_at(&menu, 100., 100., edit(&Log::default()), cx);
    cx.hover("menu-Recent");
    let tree = cx.accessible();
    for text in ["\"Menu\"", "\"MenuItem\"", "Recent", "Symbols", "expanded"] {
        assert!(tree.contains(text), "{text} missing from {tree}");
    }
}

/// Recent, whose submenu is searchable, then Symbols, also searchable, then Paste.
fn searchable(log: &Log) -> ContextMenuOptions {
    let submenu = |name: &'static str, rows: [&'static str; 2]| {
        Submenu::new(name, rows.map(|row| item(log, row).into())).searchable()
    };
    ContextMenuOptions::new([
        submenu("Recent", ["One", "Two"]).into(),
        submenu("Symbols", ["AAPL", "MSFT"]).into(),
        item(log, "Paste").into(),
    ])
}

#[gpui::test]
fn a_submenu_that_opens_after_a_rest_takes_typing(cx: &mut TestAppContext) {
    let log = Log::default();
    let (menu, _, ref mut cx) = page(cx);
    open_at(&menu, 100., 100., searchable(&log), cx);
    let row = cx.bounds("menu-Recent");
    let (edge, bottom) = (f32::from(row.right()), f32::from(row.bottom()));
    cx.move_to(edge - 30., bottom - 3.);
    cx.simulate_input("one");
    assert!(cx.shows("menu-One") && !cx.shows("menu-Two"));
    // Rest on Symbols, on the way to the open submenu, until it takes over.
    cx.move_to(edge - 10., bottom + 6.);
    assert!(cx.shows("menu-One"));
    cx.wait(2000);
    assert!(cx.shows("menu-AAPL") && cx.shows("menu-MSFT"));
    cx.simulate_input("ms");
    assert!(!cx.shows("menu-AAPL") && cx.shows("menu-MSFT"));
    cx.press("down enter");
    assert_eq!(taken(&log), ["MSFT"]);
}

#[gpui::test]
fn keys_work_in_the_parent_after_a_focused_submenu_closes(cx: &mut TestAppContext) {
    let log = Log::default();
    let (menu, page, ref mut cx) = page(cx);
    open_at(&menu, 100., 100., searchable(&log), cx);
    cx.hover("menu-Recent");
    assert!(cx.shows("menu-level-1"));
    cx.hover("menu-Paste");
    cx.wait(2000);
    assert!(!cx.shows("menu-level-1"));
    cx.press("up enter");
    assert_eq!(taken(&log), ["Paste"]);
    assert!(!is_open(&menu, cx) && cx.has_focus(&page));

    // The same when moving the menu closes the submenu.
    open_at(&menu, 100., 100., searchable(&log), cx);
    cx.hover("menu-Recent");
    cx.update(|window, cx| menu.update(cx, |menu, cx| menu.move_to(at(300., 300.), window, cx)));
    cx.run_until_parked_with_frame();
    assert!(!cx.shows("menu-level-1"));
    cx.press("up enter");
    assert_eq!(taken(&log), ["Paste"]);
}

#[gpui::test]
fn keys_work_after_scrolling_closes_a_focused_submenu(cx: &mut TestAppContext) {
    let log = Log::default();
    let (menu, _, ref mut cx) = page(cx);
    let mut entries: Vec<MenuEntry> = vec![
        Submenu::new("Recent", [item(&log, "One").into()])
            .searchable()
            .into(),
    ];
    entries.extend((0..60).map(|_| item(&log, "Row").into()));
    entries.push(item(&log, "Last").into());
    open_at(&menu, 100., 100., ContextMenuOptions::new(entries), cx);
    cx.hover("menu-Recent");
    assert!(cx.shows("menu-level-1"));
    cx.wheel(at(110., 300.), -40.);
    assert!(!cx.shows("menu-level-1") && is_open(&menu, cx));
    cx.press("up enter");
    assert_eq!(taken(&log), ["Last"]);
}

#[gpui::test]
fn a_search_field_is_named_after_its_submenu(cx: &mut TestAppContext) {
    let (menu, _, ref mut cx) = page(cx);
    open_at(&menu, 100., 100., searchable(&Log::default()), cx);
    cx.hover("menu-Symbols");
    let tree = cx.accessible();
    // Both the search region and the field that takes the focus.
    assert_eq!(tree.matches("\"Search Symbols\"").count(), 2, "{tree}");
    assert!(tree.contains("Search…"), "{tree}");
}

#[gpui::test]
fn submenus_hold_still_beneath_a_dialog(cx: &mut TestAppContext) {
    let log = Log::default();
    let ((menu, dialog), _, ref mut cx) = with_dialog(cx);
    open_at(&menu, 100., 100., searchable(&log), cx);
    let row = cx.bounds("menu-Recent");
    let (edge, bottom) = (f32::from(row.right()), f32::from(row.bottom()));
    cx.move_to(edge - 30., bottom - 3.);
    // Heading for the open submenu, across Symbols.
    cx.move_to(edge - 10., bottom + 6.);
    open_dialog(&dialog, cx);
    cx.wait(2000);
    cx.press("escape");
    assert!(cx.shows("menu-One") && !cx.shows("menu-AAPL"));
    cx.press("down enter");
    assert_eq!(taken(&log), ["One"]);
}

#[gpui::test]
fn keys_work_after_the_focused_item_disappears(cx: &mut TestAppContext) {
    let log = Log::default();
    let (menu, _, ref mut cx) = page(cx);
    let shown = Rc::new(RefCell::new(true));
    let (read, write) = (shown.clone(), shown);
    let once = MenuItem::new("Once", move |_, _| *write.borrow_mut() = false)
        .when(move |_| *read.borrow())
        .keep_open();
    let options = ContextMenuOptions::new([once.into(), item(&log, "Paste").into()]);
    open_at(&menu, 100., 100., options, cx);
    cx.press("down enter");
    assert!(is_open(&menu, cx) && !cx.shows("menu-Once"));
    cx.press("down enter");
    assert_eq!(taken(&log), ["Paste"]);
}

type WithDialog = (Menu, Entity<AlertDialog>);

fn with_dialog(cx: &mut TestAppContext) -> (WithDialog, Entity<Host>, VisualTestContext) {
    cx.update(bind_input_keys);
    host(
        cx,
        |window, cx| {
            (
                cx.new(|cx| ContextMenu::new(window, cx)),
                cx.new(|cx| AlertDialog::new(window, cx)),
            )
        },
        |(menu, dialog), _, _| div().child(menu.clone()).child(dialog.clone()),
    )
}

fn open_dialog(dialog: &Entity<AlertDialog>, cx: &mut VisualTestContext) {
    let options = AlertDialogOptions::new("Delete?");
    cx.update(|window, cx| dialog.update(cx, |dialog, cx| dialog.open(options, window, cx)));
    cx.run_until_parked_with_frame();
}

#[gpui::test]
fn a_menu_opened_over_a_dialog_works_by_keyboard(cx: &mut TestAppContext) {
    let log = Log::default();
    let ((menu, dialog), _, ref mut cx) = with_dialog(cx);
    open_dialog(&dialog, cx);
    open_at(&menu, 100., 100., edit(&log), cx);
    cx.press("down enter");
    assert_eq!(taken(&log), ["Cut", "closed"]);
    // Focus is back on Cancel.
    cx.press("enter");
    assert!(!dialog.read_with(cx, |dialog, _| dialog.is_open()));
}

#[gpui::test]
fn filtering_out_a_row_closes_its_submenu(cx: &mut TestAppContext) {
    let log = Log::default();
    let (menu, _, ref mut cx) = page(cx);
    let older = Submenu::new("Older", [item(&log, "Three").into()]);
    let rows = [older.into(), item(&log, "Newer").into()];
    let options = ContextMenuOptions::new([Submenu::new("Recent", rows).searchable().into()]);
    open_at(&menu, 100., 100., options, cx);
    cx.hover("menu-Recent");
    cx.hover("menu-Older");
    assert!(cx.shows("menu-Three"));
    cx.simulate_input("new");
    assert!(!cx.shows("menu-Older") && !cx.shows("menu-Three"));
    // The submenu does not come back with its row.
    cx.press("backspace backspace backspace");
    assert!(cx.shows("menu-Older") && !cx.shows("menu-Three"));
}

#[gpui::test]
fn anchored_holds_require_a_full_press_on_the_same_row(cx: &mut TestAppContext) {
    use cujuju_ui::{context_menu::ContextMenuStyle, popover::Placement};
    let log = Log::default();
    let (menu, _, ref mut cx) = page(cx);
    let anchor = Bounds::new(at(300., 80.), size(px(80.), px(22.)));
    let duration = Duration::from_millis(400);
    let options = ContextMenuOptions::new([item(&log, "Clear").hold_to_confirm(duration).into()])
        .with_style(ContextMenuStyle {
            row: gpui::StyleRefinement::default().h(px(42.)),
            ..Default::default()
        });
    let open = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            menu.update(cx, |menu, cx| {
                menu.open_anchored(anchor, Placement::BelowEnd, options.clone(), window, cx)
            })
        });
        cx.run_until_parked_with_frame();
    };
    let finish = |cx: &mut VisualTestContext| {
        cx.advance_clock(duration);
        cx.update(|window, cx| window.run_next_frame_callbacks(cx));
        cx.run_until_parked_with_frame();
    };
    open(cx);
    let panel = cx.bounds("menu-level-0");
    assert_eq!(panel.right(), anchor.right());
    assert!(panel.top() > anchor.bottom());
    let row = cx.bounds("menu-Clear");
    assert_eq!(row.size.height, px(42.));
    cx.click_on("menu-Clear");
    finish(cx);
    assert!(taken(&log).is_empty());
    let left = gpui::MouseButton::Left;
    cx.simulate_mouse_down(row.center(), left, Modifiers::none());
    open(cx);
    finish(cx);
    cx.simulate_mouse_up(row.center(), left, Modifiers::none());
    assert!(taken(&log).is_empty());
    cx.simulate_mouse_down(row.center(), left, Modifiers::none());
    finish(cx);
    cx.simulate_mouse_up(row.center(), left, Modifiers::none());
    assert_eq!(taken(&log), ["Clear"]);
    assert!(!is_open(&menu, cx));
    open(cx);
    cx.press("down");
    cx.press("enter");
    assert!(taken(&log).is_empty());
    keys::key_down("space", false, cx);
    finish(cx);
    keys::key_up("space", cx);
    assert_eq!(taken(&log), ["Clear"]);
}

#[gpui::test]
fn menu_can_consume_the_press_that_dismisses_it(cx: &mut TestAppContext) {
    let ((menu, log), _, ref mut cx) = host(
        cx,
        |window, cx| (cx.new(|cx| ContextMenu::new(window, cx)), Log::default()),
        |(menu, log), _, _| {
            let page = log.clone();
            div()
                .size_full()
                .on_mouse_down(gpui::MouseButton::Left, move |_, _, _| note(&page, "page"))
                .child(menu.clone())
        },
    );
    open_at(&menu, 100., 100., edit(&log).consume_outside_press(), cx);
    cx.click_at(700., 500.);
    assert_eq!(taken(&log), ["closed"]);
    cx.click_at(700., 500.);
    assert_eq!(taken(&log), ["page"]);
}

#[gpui::test]
fn menu_backdrop_blocks_hover_only_while_drawn(cx: &mut TestAppContext) {
    let ((menu, log), _, ref mut cx) = host(
        cx,
        |window, cx| (cx.new(|cx| ContextMenu::new(window, cx)), Log::default()),
        |(menu, log), _, _| {
            let page = log.clone();
            div()
                .size_full()
                .on_mouse_move(move |_, _, _| note(&page, "move"))
                .child(menu.clone())
        },
    );
    open_at(&menu, 100., 100., edit(&log).occlude_backdrop(), cx);
    cx.move_to(700., 500.);
    assert!(taken(&log).is_empty());
    cx.click_at(700., 500.);
    assert_eq!(taken(&log), ["closed"]);
    cx.move_to(600., 400.);
    assert_eq!(taken(&log), ["move"]);
}

#[gpui::test]
fn menu_rounds_after_placement_when_requested(cx: &mut TestAppContext) {
    let (menu, _, ref mut cx) = page(cx);
    let log = Log::default();
    open_at(&menu, 100.25, 120.5, edit(&log).round_offset(), cx);
    assert_eq!(cx.bounds("menu-level-0").origin, at(100., 121.));
}

#[gpui::test]
fn menu_keydown_cancels_a_pointer_confirmation(cx: &mut TestAppContext) {
    let (menu, _, ref mut cx) = page(cx);
    let log = Log::default();
    let duration = Duration::from_millis(400);
    let options = ContextMenuOptions::new([item(&log, "Clear").hold_to_confirm(duration).into()])
        .cancel_pointer_on_keydown();
    open_at(&menu, 100., 100., options, cx);
    let at = cx.bounds("menu-Clear").center();
    let left = gpui::MouseButton::Left;
    let advance = |cx: &mut VisualTestContext, elapsed| {
        cx.advance_clock(elapsed);
        cx.update(|window, cx| window.run_next_frame_callbacks(cx));
        cx.run_until_parked_with_frame();
    };
    cx.simulate_mouse_down(at, left, Modifiers::none());
    let almost = duration - Duration::from_millis(1);
    advance(cx, almost);
    cx.press("f6");
    advance(cx, duration);
    cx.simulate_mouse_up(at, left, Modifiers::none());
    assert!(is_open(&menu, cx));
    assert!(taken(&log).is_empty());
    cx.simulate_mouse_down(at, left, Modifiers::none());
    advance(cx, almost);
    assert!(taken(&log).is_empty());
    advance(cx, duration - almost);
    cx.simulate_mouse_up(at, left, Modifiers::none());
    assert_eq!(taken(&log), ["Clear"]);
}

#[gpui::test]
fn menu_keys_focus_and_cycle_enabled_items(cx: &mut TestAppContext) {
    let (menu, _, ref mut cx) = page(cx);
    let log = Log::default();
    for (keys, expected) in [
        ("enter", "First"),
        ("shift-tab space", "Last"),
        ("tab tab enter", "First"),
    ] {
        let options = ContextMenuOptions::new([
            item(&log, "Hidden").when(|_| false).into(),
            item(&log, "Off").disabled(true).into(),
            item(&log, "First").into(),
            MenuEntry::Divider,
            item(&log, "Last").into(),
        ])
        .focus_first()
        .cycle_tab()
        .scroll_panel();
        open_at(&menu, 100., 100., options, cx);
        cx.press(keys);
        assert_eq!(taken(&log), [expected], "{keys}");
    }
}
