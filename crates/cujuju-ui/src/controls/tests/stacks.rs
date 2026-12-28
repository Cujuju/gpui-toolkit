//! A panel that is hidden for a while must not change where a stack of surfaces returns focus.

use super::{
    focus::{date, focused, update},
    *,
};
use crate::{
    alert_dialog::{AlertDialog, AlertDialogOptions},
    context_menu::{ContextMenu, ContextMenuOptions, MenuItem},
    controls::*,
    input::bind_input_keys,
};
use Panel::*;
use Step::*;
use gpui::{Entity, FocusHandle, Task};
use std::ops::RangeInclusive;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Panel {
    List,
    Chips,
    OlderDates,
    NewerDates,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Open(Panel),
    Close(Panel),
    Hide(Panel),
    Show(Panel),
    /// The list's Add button, or the chips' search field, leaves its panel and returns.
    Remove(Panel),
    Restore(Panel),
    Ask,
    OpenMenu,
    CloseMenu,
    Blur,
    Press(&'static str),
}

/// What has the keyboard, by what it does.
#[derive(Debug, PartialEq)]
enum Keyboard {
    Add,
    /// The text that the search field reported for one typed letter.
    Search(Vec<String>),
    /// Nothing has focus. These are the dates that Down and Enter chose.
    Nothing(Vec<String>),
    Other,
}

type Overlays = (Entity<AlertDialog>, Entity<ContextMenu>);

#[derive(Default)]
struct State {
    open: Vec<Panel>,
    hidden: Vec<Panel>,
    removed: Vec<Panel>,
    typed: Log<String>,
    picked: Log<String>,
    overlays: Rc<RefCell<Option<Overlays>>>,
}

impl State {
    fn render(&self, window: &mut Window, cx: &mut Context<Harness<Self>>) -> AnyElement {
        let is_open = |panel| self.open.contains(&panel);
        let owner = cx.entity();
        let trigger = div()
            .id("trigger")
            .debug_selector(|| "trigger".into())
            .size(px(30.))
            .focusable()
            .on_click(move |_, _, cx| {
                owner.update(cx, |view, cx| {
                    view.state.open.push(List);
                    cx.notify();
                });
            });
        let mut list = editable_list_flyout("l", "Lists", trigger, is_open(List), [], |_, _| {});
        if !self.removed.contains(&List) {
            list = list.on_create(|_, _, _| Task::ready(true));
        }
        let mut chips =
            chip_flyout("c", "Tags", Default::default(), [], |_, _, _| {}).open(is_open(Chips));
        if !self.removed.contains(&Chips) {
            let typed = self.typed.clone();
            chips = chips.search("", move |query, _, _| typed.push(query.to_owned()));
        }
        let older = date(&Log::default(), is_open(OlderDates));
        let newer = date(&self.picked, is_open(NewerDates));
        let dialog = window.use_keyed_state("dialog", cx, AlertDialog::new);
        let menu = window.use_keyed_state("menu", cx, ContextMenu::new);
        *self.overlays.borrow_mut() = Some((dialog.clone(), menu.clone()));
        let mut place = |panel, content: AnyElement| {
            let away = self.hidden.contains(&panel);
            Away::Clipped.place(away, |_, _| content, window, cx)
        };
        div()
            .child(place(List, list.into_any_element()))
            .child(place(Chips, chips.into_any_element()))
            .child(div().id("older").child(older))
            .child(place(NewerDates, newer.into_any_element()))
            .child(dialog)
            .child(menu)
            .into_any_element()
    }
}

struct Stack {
    view: Entity<Harness<State>>,
    cx: VisualTestContext,
    add: Option<FocusHandle>,
    search: Option<FocusHandle>,
}

impl Stack {
    /// The list is open, and its Add button has focus.
    fn new(cx: &mut TestAppContext) -> Self {
        let (view, mut visual) = open(cx, State::default(), State::render);
        let cx = &mut visual;
        click(cx, "trigger");
        focus_next(cx);
        let add = focused(cx);
        assert!(add.is_some());
        Self {
            view,
            cx: visual,
            add,
            search: None,
        }
    }

    fn step(&mut self, step: Step) {
        let cx = &mut self.cx;
        let overlays = self
            .view
            .read_with(cx, |view, _| view.state.overlays.clone());
        let (dialog, menu) = overlays.borrow().clone().unwrap();
        let state = |cx: &mut _, change: fn(&mut State, Panel), panel| {
            update(&self.view, cx, |state| change(state, panel));
        };
        match step {
            Open(panel) => state(cx, |state, panel| state.open.push(panel), panel),
            Close(panel) => state(cx, |state, panel| state.open.retain(|p| *p != panel), panel),
            Hide(panel) => state(cx, |state, panel| state.hidden.push(panel), panel),
            Show(panel) => state(
                cx,
                |state, panel| state.hidden.retain(|p| *p != panel),
                panel,
            ),
            Remove(panel) => state(cx, |state, panel| state.removed.push(panel), panel),
            Restore(panel) => state(
                cx,
                |state, panel| state.removed.retain(|p| *p != panel),
                panel,
            ),
            Ask => cx.update(|window, cx| {
                let options = AlertDialogOptions::new("Sure?");
                dialog.update(cx, |dialog, cx| dialog.open(options, window, cx));
            }),
            OpenMenu => cx.update(|window, cx| {
                let options = ContextMenuOptions::new([MenuItem::new("Copy", |_, _| {}).into()]);
                let position = gpui::point(px(30.), px(40.));
                menu.update(cx, |menu, cx| menu.open(position, options, window, cx));
            }),
            CloseMenu => cx.update(|window, cx| menu.update(cx, |menu, cx| menu.close(window, cx))),
            Blur => cx.update(|window, cx| window.blur(cx)),
            Press(key) => press(cx, key),
        }
        cx.run_until_parked_with_frame();
        if step == Open(Chips) {
            self.search = focused(cx);
        }
    }

    fn keyboard(mut self) -> Keyboard {
        let cx = &mut self.cx;
        let (typed, picked) = self.view.read_with(cx, |view, _| {
            (view.state.typed.clone(), view.state.picked.clone())
        });
        let now = focused(cx);
        let keyboard = if now.is_none() {
            press(cx, "down");
            press(cx, "enter");
            Keyboard::Nothing(picked.take())
        } else if now == self.add {
            Keyboard::Add
        } else if now == self.search {
            cx.simulate_input("x");
            cx.run_until_parked_with_frame();
            Keyboard::Search(typed.take())
        } else {
            Keyboard::Other
        };
        cx.update(|window, _| window.remove_window());
        keyboard
    }
}

fn play(cx: &mut TestAppContext, steps: &[Step]) -> Keyboard {
    let mut stack = Stack::new(cx);
    for step in steps {
        stack.step(*step);
    }
    stack.keyboard()
}

/// A panel is hidden and shown again at every pair of places in `within`, where it neither has focus
/// nor gets it back.
struct Case {
    steps: &'static [Step],
    panel: Panel,
    within: RangeInclusive<usize>,
    ends: fn() -> Keyboard,
}

const PICKED: fn() -> Keyboard = || Keyboard::Nothing(vec!["2026-01-16".into()]);
const TYPED: fn() -> Keyboard = || Keyboard::Search(vec!["x".into()]);

const DATES_THEN_REMOVED: &[Step] = &[
    Open(OlderDates),
    Open(NewerDates),
    Remove(List),
    Press("down"),
    Ask,
    Close(OlderDates),
    Press("escape"),
];

fn check(cx: &mut TestAppContext, cases: impl IntoIterator<Item = Case>) {
    cx.update(bind_input_keys);
    for case in cases {
        assert_eq!(play(cx, case.steps), (case.ends)(), "{:?}", case.steps);
        for hide in case.within.clone() {
            for show in hide..=*case.within.end() {
                let mut steps = case.steps.to_vec();
                steps.insert(show, Show(case.panel));
                steps.insert(hide, Hide(case.panel));
                assert_eq!(play(cx, &steps), (case.ends)(), "{steps:?}");
            }
        }
    }
}

#[gpui::test]
fn dates_keep_the_keyboard_after_a_panel_was_hidden(cx: &mut TestAppContext) {
    let cases = [
        Case {
            steps: DATES_THEN_REMOVED,
            panel: List,
            within: 3..=7,
            ends: PICKED,
        },
        Case {
            steps: DATES_THEN_REMOVED,
            panel: NewerDates,
            within: 2..=6,
            ends: PICKED,
        },
    ];
    check(cx, cases);
}

#[gpui::test]
fn the_button_gets_the_keyboard_after_its_panel_was_hidden(cx: &mut TestAppContext) {
    let cases = [
        Case {
            steps: &[
                Open(OlderDates),
                Blur,
                Open(NewerDates),
                Ask,
                Close(OlderDates),
                Press("escape"),
                Close(NewerDates),
            ],
            panel: List,
            within: 2..=6,
            ends: || Keyboard::Add,
        },
        // The dialog outlives the dates, and both would return focus to the button.
        Case {
            steps: &[
                Open(OlderDates),
                Blur,
                Open(NewerDates),
                Ask,
                Close(OlderDates),
                Close(NewerDates),
                Press("escape"),
            ],
            panel: List,
            within: 2..=6,
            ends: || Keyboard::Add,
        },
        Case {
            steps: &[
                OpenMenu,
                Blur,
                Open(NewerDates),
                Ask,
                CloseMenu,
                Press("escape"),
            ],
            panel: List,
            within: 2..=6,
            ends: PICKED,
        },
    ];
    check(cx, cases);
}

#[gpui::test]
fn the_search_field_gets_the_keyboard_after_a_panel_was_hidden(cx: &mut TestAppContext) {
    let cases = [
        // Two panels are hidden at once, and return in either order.
        Case {
            steps: &[Open(Chips), Ask, Hide(Chips), Show(Chips), Press("escape")],
            panel: List,
            within: 1..=5,
            ends: TYPED,
        },
        Case {
            steps: &[
                Open(Chips),
                OpenMenu,
                Ask,
                Hide(Chips),
                CloseMenu,
                Show(Chips),
                Press("escape"),
            ],
            panel: List,
            within: 3..=6,
            ends: TYPED,
        },
        // The missing field belongs to the chips, not to the list.
        Case {
            steps: &[
                Open(Chips),
                Ask,
                Remove(Chips),
                Restore(Chips),
                Press("escape"),
            ],
            panel: List,
            within: 1..=5,
            ends: TYPED,
        },
    ];
    check(cx, cases);
}
