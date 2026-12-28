//! Focus that moves without the user must stay on something the user can see.

use super::*;
use crate::{
    TriState, TriStateSelection,
    alert_dialog::{AlertDialog, AlertDialogOptions},
    context_menu::{ContextMenu, ContextMenuOptions, MenuItem},
    controls::*,
    input::bind_input_keys,
    popover::{PopoverState, anchored_popover, popover_anchor},
};
use cujuju_core::{
    chips::{ChipMode, ChipOption},
    date::CalendarDate,
    number::NumberSpec,
};
use gpui::{AnyView, Entity, FocusHandle, Task};

const SAVE_TIME: Duration = Duration::from_millis(100);

pub(super) fn update<S>(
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

fn answer(accept: bool, cx: &App) -> Task<bool> {
    let timer = cx.background_executor().timer(SAVE_TIME);
    cx.spawn(async move |_| {
        timer.await;
        accept
    })
}

pub(super) fn date(log: &Log<String>, open: bool) -> DatePicker {
    let log = log.clone();
    let today = CalendarDate::parse("2026-01-12").unwrap();
    let items = ["2026-01-16"].map(Expiration::new);
    date_picker("p", "Expiration", None, items, today, move |date, _, _| {
        log.push(date.key.to_string());
    })
    .open(open)
}

/// Each control that opens a panel. It reports a request to close, which its owner ignores.
type Panel = fn(bool, Log<String>) -> AnyElement;
const PANELS: [(&str, Panel); 5] = [
    ("chips", |open, log| {
        chip_flyout("c", "Tags", Default::default(), [], |_, _, _| {})
            .on_open_change(move |_, _, _| log.push("panel".into()))
            .open(open)
            .into_any_element()
    }),
    ("search", |open, log| {
        chip_flyout("c", "Tags", Default::default(), [], |_, _, _| {})
            .search("", |_, _, _| {})
            .on_open_change(move |_, _, _| log.push("panel".into()))
            .open(open)
            .into_any_element()
    }),
    ("number", |open, log| {
        number_picker("n", "Count", 5., NumberSpec::default(), |_, _, _| {})
            .collapsible()
            .on_open_change(move |_, _, _| log.push("panel".into()))
            .open(open)
            .into_any_element()
    }),
    ("list", |open, log| {
        let trigger = div().size(px(30.));
        editable_list_flyout("l", "Lists", trigger, open, [], move |_, _| {
            log.push("panel".into());
        })
        .into_any_element()
    }),
    ("date", |open, log| {
        date(&Log::default(), open)
            .on_open_change(move |_, _, _| log.push("panel".into()))
            .into_any_element()
    }),
];

struct Opened {
    panel: Panel,
    way: Away,
    open: bool,
    away: bool,
    log: Log<String>,
}

#[gpui::test]
fn a_panel_opened_out_of_view_leaves_a_draft_alone(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    for way in Away::ALL {
        for (name, panel) in PANELS {
            let state = Opened {
                panel,
                way,
                open: false,
                away: false,
                log: Log::default(),
            };
            let (view, ref mut cx) = open(cx, state, |state, window, cx| {
                let saves = state.log.clone();
                let row = editable_list_row("r", "name").on_rename(move |name, _, _| {
                    saves.push(name.into());
                    Task::ready(true)
                });
                let panel = (state.panel)(state.open, Log::default());
                let panel = state.way.place(state.away, |_, _| panel, window, cx);
                div().child(row).child(panel).into_any_element()
            });
            click(cx, "row-rename");
            cx.simulate_input("draft");
            // The owner does both at once.
            update(&view, cx, |state| (state.open, state.away) = (true, true));
            frame(cx, Duration::from_secs(1));
            let log = view.read_with(cx, |view, _| view.state.log.clone());
            assert!(log.take().is_empty(), "{name}, {way:?}: saved early");
            cx.simulate_input("ed");
            press(cx, "enter");
            assert_eq!(log.take(), ["drafted"], "{name}, {way:?}");
        }
    }
}

#[gpui::test]
fn escape_passes_a_panel_whose_section_is_closing(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    for (name, panel) in PANELS {
        let state = Opened {
            panel,
            way: Away::Closing,
            open: false,
            away: false,
            log: Log::default(),
        };
        let (view, ref mut cx) = open(cx, state, |state, window, cx| {
            let log = state.log.clone();
            let visible = chip_flyout("v", "Visible", Default::default(), [], |_, _, _| {})
                .on_open_change(move |_, _, _| log.push("visible".into()))
                .open(true);
            let panel = (state.panel)(state.open, state.log.clone());
            let panel = state.way.place(state.away, |_, _| panel, window, cx);
            let panel = div().pt(px(200.)).child(panel);
            div().child(visible).child(panel).into_any_element()
        });
        let log = view.read_with(cx, |view, _| view.state.log.clone());
        update(&view, cx, |state| state.open = true);
        update(&view, cx, |state| state.away = true);
        assert_eq!(log.take(), ["panel"], "{name} asks to close once");
        press(cx, "escape");
        assert_eq!(log.take(), ["visible"], "{name}");
    }
}

struct Saving {
    away: bool,
    accept: bool,
    log: Log<String>,
}

fn save_then_pick(
    cx: &mut TestAppContext,
    button: &'static str,
    answers: &[bool],
    content: fn(&Saving, &mut Window, &mut App) -> AnyElement,
) {
    cx.update(bind_input_keys);
    for &accept in answers {
        let state = Saving {
            away: false,
            accept,
            log: Log::default(),
        };
        let state = (state, content);
        let (view, ref mut cx) = open(cx, state, |(state, content), window, cx| {
            let content = content(state, window, cx);
            let picker = date(&state.log, state.away);
            div().child(content).child(picker).into_any_element()
        });
        let log = view.read_with(cx, |view, _| view.state.0.log.clone());
        click(cx, button);
        cx.simulate_input("new");
        press(cx, "enter");
        update(&view, cx, |state| state.0.away = true);
        cx.advance_clock(SAVE_TIME * 2);
        settle(cx);
        press(cx, "down");
        press(cx, "enter");
        assert_eq!(log.take(), ["2026-01-16"], "accept {accept}");
    }
}

/// A refused name stays in its field with the focus, as in any input that is scrolled away.
#[gpui::test]
fn a_row_saved_out_of_view_does_not_keep_the_keyboard(cx: &mut TestAppContext) {
    save_then_pick(cx, "row-rename", &[true], |state, window, cx| {
        let (log, accept) = (state.log.clone(), state.accept);
        let row = editable_list_row("r", "a")
            .on_activate(move |_, _| log.push("activated".into()))
            .on_rename(move |_, _, cx| answer(accept, cx));
        Away::Clipped.place(state.away, |_, _| row.into_any_element(), window, cx)
    });
}

/// The owner withdraws adding while the new item is saved, so the button does not come back.
#[gpui::test]
fn a_withdrawn_add_button_does_not_get_the_keyboard(cx: &mut TestAppContext) {
    save_then_pick(cx, "list-create", &[true, false], |state, _, _| {
        let accept = state.accept;
        let trigger = div().size(px(30.));
        let list = editable_list_flyout("l", "Lists", trigger, true, [], |_, _| {});
        if state.away {
            list.into_any_element()
        } else {
            list.on_create(move |_, _, cx| answer(accept, cx))
                .into_any_element()
        }
    });
}

/// The owner closes the panel on the first change.
#[gpui::test]
fn closing_on_a_change_gives_the_trigger_the_keyboard(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    for part in ["active-a", "chip-a"] {
        let mut selection = TriStateSelection::default();
        for value in ["a", "b"] {
            selection.set(value, TriState::Included);
        }
        let (_, ref mut cx) = open(cx, (false, selection), |(open, selection), _, cx| {
            let (picked, opened) = (cx.entity(), cx.entity());
            let options = ["a", "b"].map(|value| ChipOption::new(value, value));
            let change = move |selection, _: &mut Window, cx: &mut App| {
                picked.update(cx, |view, cx| {
                    view.state = (false, selection);
                    cx.notify();
                });
            };
            chip_flyout("c", "Tags", selection.clone(), options.clone(), change)
                .mode(ChipMode::Multi)
                .show_active(options)
                .open(*open)
                .on_open_change(move |open, _, cx| {
                    opened.update(cx, |view, cx| {
                        view.state.0 = open;
                        cx.notify();
                    });
                })
                .into_any_element()
        });
        click(cx, "chip-trigger");
        click(cx, part);
        assert!(cx.debug_bounds("chip-panel").is_none(), "{part}");
        press(cx, "enter");
        assert!(cx.debug_bounds("chip-panel").is_some(), "{part}");
    }
}

/// The opacity that an owner gives to what is around a section.
#[derive(Clone, Copy, Debug)]
enum Fade {
    Opaque,
    Transparent,
    /// Changes by the smallest step as the section closes.
    Barely,
}

impl Fade {
    const ALL: [Self; 3] = [Self::Opaque, Self::Transparent, Self::Barely];

    fn opacity(self, away: bool) -> f32 {
        match self {
            Self::Barely if !away => 1. - f32::EPSILON,
            Self::Opaque | Self::Barely => 1.,
            Self::Transparent => 0.,
        }
    }
}

const PAINTED_SIZE: f32 = 180.;
const CACHED: u32 = 0x123456;
const UNCACHED: u32 = 0x654321;

/// Where the area is that clips the content of a closing section.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Clip {
    Around,
    Inside,
    /// Inside, and another section closes at the same time.
    Beside,
    /// Inside, and the section around this one starts to close as the area moves.
    Nested,
}

struct Clipping {
    clip: Clip,
    closed: bool,
    /// The left edge of the area. What it clips stays in place.
    left: f32,
    moved: bool,
    area_width: f32,
    area_height: f32,
    cached: AnyView,
    uncached: AnyView,
}

impl Clipping {
    fn area(&self, content: AnyElement) -> gpui::Div {
        // Wide enough for the padding of a section too.
        let content = div()
            .absolute()
            .w(px(PAINTED_SIZE * 2.))
            .left(px(-self.left))
            .child(content);
        div()
            .absolute()
            .left(px(self.left))
            .w(px(self.area_width))
            .h(px(self.area_height))
            .overflow_hidden()
            .child(content)
    }
}

/// What is painted of the cached content and of the same content without a cache.
fn painted(cx: &mut VisualTestContext) -> [Option<gpui::Bounds<gpui::ScaledPixels>>; 2] {
    let quads = cx.update(|window, _| window.painted_quads());
    [CACHED, UNCACHED].map(|color| {
        let mut quads = quads.iter();
        let quad = quads.find(|quad| quad.background == gpui::rgb(color).into())?;
        Some(quad.bounds.intersect(&quad.content_mask.bounds))
    })
}

/// A cached view that is not redrawn keeps the clip it was painted with.
#[gpui::test]
fn cached_content_follows_the_clip_of_its_closing_section(cx: &mut TestAppContext) {
    // The low area also cuts off the end of the section, so only its left edge moves at first.
    let edges = [(250., 0.), (250., 10.), (125., 10.), (125., -10.)];
    let edges = edges.map(|(height, step)| (PAINTED_SIZE, height, step));
    // Two halves in turn, whose edges meet.
    let halves = [(PAINTED_SIZE / 2., 125., PAINTED_SIZE / 2.)];
    let areas = edges.into_iter().chain(halves);
    let clips = [Clip::Around, Clip::Inside, Clip::Beside, Clip::Nested];
    let cases = areas.flat_map(|area| clips.map(|clip| (area, clip)));
    for ((area_width, area_height, step), clip) in cases {
        let area = format!("{clip:?} {area_width}x{area_height}, {step}");
        let [cached, uncached] = [CACHED, UNCACHED].map(|color| {
            cx.update(|cx| {
                AnyView::from(cx.new(|_| Harness {
                    state: color,
                    render: |color, _, _| {
                        let content = div().size_full().bg(gpui::rgb(*color));
                        content.into_any_element()
                    },
                }))
            })
        });
        let start = if step < 0. { 100. } else { 0. };
        let state = Clipping {
            clip,
            closed: false,
            left: start,
            moved: false,
            area_width,
            area_height,
            cached,
            uncached,
        };
        let (view, ref mut cx) = open(cx, state, |state, window, cx| {
            let size = gpui::StyleRefinement::default().size_full();
            let content = div()
                .relative()
                .size(px(PAINTED_SIZE))
                .child(div().absolute().size_full().child(state.uncached.clone()))
                .child(state.cached.clone().cached(size.absolute()))
                .into_any_element();
            if state.clip == Clip::Around {
                let section = Away::Closing.place(state.closed, |_, _| content, window, cx);
                return div().child(state.area(section)).into_any_element();
            }
            let content = div()
                .relative()
                .size(px(PAINTED_SIZE))
                .child(state.area(content))
                .into_any_element();
            if state.clip == Clip::Inside {
                return Away::Closing.place(state.closed, |_, _| content, window, cx);
            }
            if state.clip == Clip::Beside {
                let section = Away::Closing.place(state.closed, |_, _| content, window, cx);
                let other = collapsible("other", "Other", |_, _| div().size(px(10.)))
                    .animated()
                    .force_open(Some(!state.closed));
                return div().child(section).child(other).into_any_element();
            }
            let inner = collapsible("inner", "Inner", |_, _| content)
                .animated()
                .force_open(Some(!state.closed));
            let closing = state.closed && state.moved;
            Away::Closing.place(closing, |_, _| inner.into_any_element(), window, cx)
        });
        for round in 0..2 {
            let [cached, uncached] = painted(cx);
            assert!(cached.is_some(), "{area}, {round}: open");
            assert_eq!(cached, uncached, "{area}, {round}: open");
            update(&view, cx, |state| state.closed = true);
            for index in 1..=5 {
                update(&view, cx, |state| {
                    state.left = start + (step * index as f32) % PAINTED_SIZE;
                    state.moved = true;
                });
                // The area moves first, and then the section goes on closing.
                let [cached, uncached] = painted(cx);
                assert_eq!(cached, uncached, "{area}, {round}, {index}: moved");
                frame(cx, Duration::from_millis(15));
                let [cached, uncached] = painted(cx);
                let case = format!("{area}, {round}, frame {index}");
                assert!(uncached.is_some(), "{case}: still closing");
                assert_eq!(cached, uncached, "{case}");
            }
            frame(cx, Duration::from_millis(180));
            assert_eq!(painted(cx), [None, None], "closed, {round}");
            update(&view, cx, |state| {
                (state.closed, state.moved, state.left) = (false, false, start);
            });
            frame(cx, Duration::from_millis(180));
        }
    }
}

/// GPUI keeps the last placement of a cached view, which does not redraw when its section closes.
#[gpui::test]
fn escape_passes_a_cached_panel_whose_section_is_closing(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    let cases = [false, true]
        .into_iter()
        .flat_map(|at_once| Fade::ALL.map(|fade| (at_once, fade)))
        .flat_map(|case| PANELS.map(|panel| (panel, case)));
    for ((name, panel), (at_once, fade)) in cases {
        let name = format!("{name}, {fade:?}");
        let log = Log::<String>::default();
        let inner = cx.update(|cx| {
            AnyView::from(cx.new(|_| Harness {
                state: (panel, log.clone()),
                render: |(panel, log), _, _| panel(true, log.clone()),
            }))
        });
        let state = (false, false, inner, log.clone(), fade);
        let (view, ref mut cx) = open(
            cx,
            state,
            |(mounted, away, inner, log, fade), window, cx| {
                let log = log.clone();
                let visible = chip_flyout("v", "Visible", Default::default(), [], |_, _, _| {})
                    .on_open_change(move |_, _, _| log.push("visible".into()))
                    .open(true);
                let size = gpui::StyleRefinement::default().w(px(400.)).h(px(200.));
                let inner = inner.clone().cached(size).into_any_element();
                let section = Away::Closing.place(*away, |_, _| inner, window, cx);
                let section = div().opacity(fade.opacity(*away)).child(section);
                let section = div().pt(px(200.)).child(section);
                let section = mounted.then_some(section);
                div().child(visible).children(section).into_any_element()
            },
        );
        update(&view, cx, |state| state.0 = true);
        if at_once {
            // Only a window that was last used by key draws before it handles the next one.
            press(cx, "left");
            cx.update(|window, cx| {
                view.update(cx, |view, cx| {
                    view.state.1 = true;
                    cx.notify();
                });
                window.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
            });
            settle(cx);
            let mut asked = log.take();
            asked.sort();
            assert_eq!(asked, ["panel", "visible"], "{name} in the first frame");
            continue;
        }
        // Without a frame in between, so the section has not moved yet.
        update(&view, cx, |state| state.1 = true);
        assert_eq!(log.take(), ["panel"], "{name} asks to close once");
        press(cx, "escape");
        assert_eq!(log.take(), ["visible"], "{name}");
    }
}

/// How far adding an item got before the owner withdraws it.
#[derive(Clone, Copy, Debug)]
enum Adding {
    Button,
    Typed,
    Refused,
    Saving,
}

struct Withdrawing {
    withdrawn: bool,
    dates: bool,
    open: bool,
    log: Log<String>,
}

fn withdraw_adding(
    cx: &mut TestAppContext,
    step: Adding,
    dates: bool,
) -> (Entity<Harness<Withdrawing>>, VisualTestContext) {
    let state = Withdrawing {
        withdrawn: false,
        dates: false,
        open: false,
        log: Log::default(),
    };
    let (view, mut visual) = open(cx, state, |state, _, cx| {
        let (pressed, dismissed) = (cx.entity(), cx.entity());
        let trigger = div()
            .id("trigger")
            .debug_selector(|| "trigger".into())
            .size(px(30.))
            .focusable()
            .tab_stop(true)
            .on_click(move |_, _, cx| {
                pressed.update(cx, |view, cx| {
                    view.state.open = !view.state.open;
                    cx.notify();
                });
            });
        let list = editable_list_flyout("l", "Lists", trigger, state.open, [], move |_, cx| {
            dismissed.update(cx, |view, cx| {
                view.state.open = false;
                cx.notify();
            });
        });
        let list = if state.withdrawn {
            list
        } else {
            list.on_create(|_, _, cx| answer(false, cx))
        };
        let picker = date(&state.log, state.dates);
        div().child(list).child(picker).into_any_element()
    });
    let cx = &mut visual;
    click(cx, "trigger");
    if matches!(step, Adding::Button) {
        focus_next(cx);
    } else {
        click(cx, "list-create");
        cx.simulate_input("new");
    }
    if matches!(step, Adding::Refused | Adding::Saving) {
        press(cx, "enter");
    }
    if matches!(step, Adding::Refused) {
        cx.advance_clock(SAVE_TIME * 2);
        settle(cx);
    }
    update(&view, cx, |state| {
        (state.withdrawn, state.dates) = (true, dates)
    });
    (view, visual)
}

const ADDING: [Adding; 4] = [
    Adding::Button,
    Adding::Typed,
    Adding::Refused,
    Adding::Saving,
];

#[gpui::test]
fn withdrawing_add_does_not_strand_the_keyboard(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    for step in ADDING {
        let (_, ref mut cx) = withdraw_adding(cx, step, false);
        press(cx, "escape");
        assert!(cx.debug_bounds("list-panel").is_none(), "{step:?}");
        press(cx, "enter");
        assert!(cx.debug_bounds("list-panel").is_some(), "{step:?}");
    }
}

#[gpui::test]
fn a_list_opened_as_add_is_withdrawn_gets_the_keyboard(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    for step in ADDING {
        let (view, ref mut cx) = withdraw_adding(cx, step, true);
        let log = view.read_with(cx, |view, _| view.state.log.clone());
        press(cx, "down");
        press(cx, "enter");
        assert_eq!(log.take(), ["2026-01-16"], "{step:?}");
    }
}

/// The part of a chip panel that has the keyboard when the owner takes it away.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Part {
    Search,
    Tab,
    /// The other tab stays.
    OneTab,
    Chip,
    Find,
    LoadMore,
}

impl Part {
    const ALL: [Self; 6] = [
        Self::Search,
        Self::Tab,
        Self::OneTab,
        Self::Chip,
        Self::Find,
        Self::LoadMore,
    ];

    fn chips(self, gone: bool) -> ChipFlyout {
        let mut selection = TriStateSelection::default();
        if self == Self::Find {
            for index in 0..20 {
                selection.set(&index.to_string(), TriState::Included);
            }
        }
        let options = (self == Self::Chip && !gone).then(|| ChipOption::new("a", "A"));
        let chips = chip_flyout("c", "Tags", selection, options, |_, _, _| {});
        let tabs = ["a", "b"].map(|id| ChipTab::new(id, id));
        match self {
            Self::LoadMore => chips.loading(gone).on_load_more(|_, _| {}),
            Self::OneTab => {
                let tabs = tabs.into_iter().skip(usize::from(gone));
                chips.tabs(tabs, None, |_, _, _| {})
            }
            _ if gone => chips,
            Self::Search => chips.search("", |_, _, _| {}),
            Self::Tab => chips.tabs(tabs, None, |_, _, _| {}),
            Self::Find => chips.show_active([]),
            Self::Chip => chips,
        }
    }

    /// Opens the panel with the focus on this part.
    fn focus(self, cx: &mut VisualTestContext) -> FocusHandle {
        click(cx, "chip-trigger");
        self.focus_open(cx)
    }

    /// Puts the focus on this part of a panel that has just opened.
    fn focus_open(self, cx: &mut VisualTestContext) -> FocusHandle {
        match self {
            Self::Search | Self::Tab | Self::OneTab => {}
            Self::Chip => click(cx, "chip-a"),
            Self::Find => click(cx, "chip-find"),
            Self::LoadMore => click(cx, "chip-load-more"),
        }
        focused(cx).expect("the part has focus")
    }
}

pub(super) fn focused(cx: &mut VisualTestContext) -> Option<FocusHandle> {
    cx.update(|window, cx| window.focused(cx))
}

/// Escape gives the trigger the keyboard back, so Enter opens the panel again.
fn assert_closes_and_reopens(cx: &mut VisualTestContext, panel: &'static str, case: &str) {
    assert!(cx.debug_bounds(panel).is_some(), "{case}: open");
    press(cx, "escape");
    assert!(cx.debug_bounds(panel).is_none(), "{case}: closed");
    press(cx, "enter");
    assert!(cx.debug_bounds(panel).is_some(), "{case}: reopened");
}

#[gpui::test]
fn a_part_that_leaves_the_panel_does_not_strand_the_keyboard(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    for part in Part::ALL {
        let (view, ref mut cx) = open(cx, (false, part), |(gone, part), _, _| {
            part.chips(*gone).into_any_element()
        });
        let before = part.focus(cx);
        update(&view, cx, |state| state.0 = true);
        assert_ne!(
            focused(cx).as_ref(),
            Some(&before),
            "{part:?} still has focus"
        );
        update(&view, cx, |state| state.0 = false);
        assert_eq!(focused(cx).as_ref(), Some(&before), "{part:?} is back");
        update(&view, cx, |state| state.0 = true);
        assert_closes_and_reopens(cx, "chip-panel", &format!("{part:?}"));
    }
}

/// The owner removes the part and closes the panel at once.
#[gpui::test]
fn closing_without_the_focused_part_gives_the_trigger_the_keyboard(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    for part in Part::ALL {
        let (view, ref mut cx) = open(cx, (false, part, false), |(gone, part, open), _, cx| {
            let owner = cx.entity();
            let report = move |open, _: &mut Window, cx: &mut App| {
                owner.update(cx, |view, cx| {
                    view.state.2 = open;
                    cx.notify();
                });
            };
            let chips = part.chips(*gone).open(*open).on_open_change(report);
            chips.into_any_element()
        });
        part.focus(cx);
        update(&view, cx, |state| (state.0, state.2) = (true, false));
        assert!(cx.debug_bounds("chip-panel").is_none(), "{part:?}");
        press(cx, "enter");
        assert!(cx.debug_bounds("chip-panel").is_some(), "{part:?}");
    }
    for step in ADDING {
        let (view, ref mut cx) = withdraw_adding(cx, step, false);
        // Back to a list with its focus on adding, unless a save is still running.
        update(&view, cx, |state| state.withdrawn = false);
        update(&view, cx, |state| {
            (state.withdrawn, state.open) = (true, false);
        });
        cx.advance_clock(SAVE_TIME * 2);
        settle(cx);
        assert!(cx.debug_bounds("list-panel").is_none(), "{step:?}");
        press(cx, "enter");
        assert!(cx.debug_bounds("list-panel").is_some(), "{step:?}");
    }
}

/// The dialog gives focus back to where it was, which is gone by then.
#[gpui::test]
fn a_dialog_does_not_return_the_keyboard_to_a_part_that_left(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    for part in Part::ALL {
        let dialog = Rc::new(RefCell::new(None::<Entity<AlertDialog>>));
        let state = (false, part, dialog.clone());
        let (view, ref mut cx) = open(cx, state, |(gone, part, dialog), window, cx| {
            let shown = window.use_keyed_state("dialog", cx, AlertDialog::new);
            *dialog.borrow_mut() = Some(shown.clone());
            let chips = part.chips(*gone);
            let chips = chips.top_slot(move |_, _| shown.clone().into_any_element());
            chips.into_any_element()
        });
        part.focus(cx);
        let dialog = dialog.borrow().clone().unwrap();
        cx.update(|window, cx| {
            let options = AlertDialogOptions::new("Sure?");
            dialog.update(cx, |dialog, cx| dialog.open(options, window, cx));
        });
        settle(cx);
        update(&view, cx, |state| state.0 = true);
        press(cx, "escape");
        assert_closes_and_reopens(cx, "chip-panel", &format!("{part:?}"));
    }
}

/// Adding returns while the newer list of dates is still open.
#[gpui::test]
fn a_part_that_returns_under_a_newer_list_leaves_it_the_keyboard(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    for step in ADDING {
        let (view, ref mut cx) = withdraw_adding(cx, step, true);
        let log = view.read_with(cx, |view, _| view.state.log.clone());
        press(cx, "down");
        update(&view, cx, |state| state.withdrawn = false);
        press(cx, "enter");
        assert_eq!(log.take(), ["2026-01-16"], "{step:?}");
    }
}

/// Once the dates close, adding has the keyboard again, unless the user moved it.
#[gpui::test]
fn a_part_that_returned_gets_the_keyboard_once_it_is_on_top(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    for moved in [false, true] {
        for part in Part::ALL {
            let other = cx.update(|cx| cx.focus_handle());
            // The dates are in a view of their own, so closing them does not draw the panel.
            let dates = cx.update(|cx| {
                cx.new(|_| Harness {
                    state: false,
                    render: |open, _, _| date(&Log::default(), *open).into_any_element(),
                })
            });
            let state = (false, part, dates.clone(), other.clone());
            let (view, ref mut cx) = open(cx, state, |(gone, part, dates, other), _, _| {
                let size = gpui::StyleRefinement::default().w(px(300.)).h(px(100.));
                let dates = AnyView::from(dates.clone()).cached(size);
                let other = div().size(px(20.)).track_focus(other);
                let chips = part.chips(*gone);
                let dates = div().pt(px(300.)).child(dates);
                div()
                    .child(chips)
                    .child(other)
                    .child(dates)
                    .into_any_element()
            });
            let before = part.focus(cx);
            cx.update(|_, cx| {
                view.update(cx, |view, cx| {
                    view.state.0 = true;
                    cx.notify();
                });
            });
            update(&dates, cx, |open| *open = true);
            update(&view, cx, |state| state.0 = false);
            if moved {
                cx.update(|window, cx| window.focus(&other, cx));
                settle(cx);
            }
            update(&dates, cx, |open| *open = false);
            let expected = if moved { &other } else { &before };
            assert_eq!(focused(cx).as_ref(), Some(expected), "{part:?}, {moved}");
        }
    }
}

/// Tab goes on inside the panel, whose first stop is the row that is left.
#[gpui::test]
fn deleting_the_focused_row_keeps_the_keyboard_in_the_panel(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    let state = (vec!["a", "b"], Log::<String>::default());
    let (view, ref mut cx) = open(cx, state, |(items, log), _, _| {
        let log = log.clone();
        let items = items.iter().map(|id| EditableItem::new(*id, *id));
        let list = editable_list_flyout("l", "Lists", div(), true, items, |_, _| {})
            .on_activate(move |item, _, _| log.push(item.id.to_string()));
        let before = div().id("before").focusable().tab_stop(true);
        div().child(before).child(list).into_any_element()
    });
    let log = view.read_with(cx, |view, _| view.state.1.clone());
    cx.update(|window, cx| window.blur(cx));
    focus_next(cx);
    focus_next(cx);
    press(cx, "enter");
    assert_eq!(log.take(), ["a"]);
    update(&view, cx, |state| state.0 = vec!["b"]);
    focus_next(cx);
    press(cx, "enter");
    assert_eq!(log.take(), ["b"]);
}

#[gpui::test]
fn a_draft_survives_adding_being_withdrawn_for_a_moment(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    let state = (false, Log::<String>::default());
    let (view, ref mut cx) = open(cx, state, |(withdrawn, log), _, _| {
        let log = log.clone();
        let list = editable_list_flyout("l", "Lists", div(), true, [], |_, _| {});
        if *withdrawn {
            return list.into_any_element();
        }
        list.on_create(move |name, _, _| {
            log.push(name.into());
            Task::ready(true)
        })
        .into_any_element()
    });
    let log = view.read_with(cx, |view, _| view.state.1.clone());
    click(cx, "list-create");
    cx.simulate_input("dra");
    update(&view, cx, |state| state.0 = true);
    update(&view, cx, |state| state.0 = false);
    assert!(log.take().is_empty(), "saved early");
    cx.simulate_input("ft");
    press(cx, "enter");
    assert_eq!(log.take(), ["draft"]);
}

/// A save ends beneath a newer list of dates, whose keys it must leave alone.
#[gpui::test]
fn a_save_that_ends_under_a_newer_list_leaves_it_the_keyboard(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Way {
        /// Adding is withdrawn, and returns before the save ends or after it.
        Early,
        Late,
        /// It returns after the dates have closed.
        Last,
        /// The user leaves the field.
        Blurred,
    }
    let cases = [
        ("list-create", "list-create-field", true, Way::Early),
        ("list-create", "list-create-field", false, Way::Early),
        ("list-create", "list-create-field", true, Way::Late),
        ("list-create", "list-create-field", false, Way::Late),
        ("list-create", "list-create-field", true, Way::Last),
        ("list-create", "list-create-field", false, Way::Last),
        ("list-create", "list-create-field", true, Way::Blurred),
        ("list-create", "list-create-field", false, Way::Blurred),
        ("row-rename", "row-field", true, Way::Blurred),
        ("row-rename", "row-field", false, Way::Blurred),
    ];
    let cases = cases
        .into_iter()
        .flat_map(|case| [(case, true), (case, false)]);
    for ((button, field, accept, way), picks) in cases {
        let case = format!("{button}, accept {accept}, {way:?}");
        let blurred = way == Way::Blurred;
        let log = Log::<String>::default();
        let state = (false, false, accept, button, log.clone());
        let (view, ref mut cx) = open(cx, state, |(gone, dates, accept, button, log), _, _| {
            let (accept, saves) = (*accept, log.clone());
            let save = move |name: &str, cx: &mut App| {
                saves.push(format!("save {name}"));
                answer(accept, cx)
            };
            let content = if *button == "row-rename" {
                let row = editable_list_row("r", "a");
                let row = row.on_rename(move |name, _, cx| save(name, cx));
                row.into_any_element()
            } else {
                let list = editable_list_flyout("l", "Lists", div(), true, [], |_, _| {});
                let list = if *gone {
                    list
                } else {
                    list.on_create(move |name, _, cx| save(name, cx))
                };
                list.into_any_element()
            };
            let dates = div().pt(px(250.)).child(date(log, *dates));
            div().child(content).child(dates).into_any_element()
        });
        click(cx, button);
        cx.simulate_input("new");
        press(cx, "enter");
        assert_eq!(log.take(), ["save new"], "{case}");
        if blurred {
            cx.update(|window, cx| window.blur(cx));
        }
        update(&view, cx, |state| (state.0, state.1) = (!blurred, true));
        press(cx, "down");
        if way == Way::Early {
            update(&view, cx, |state| state.0 = false);
        }
        frame(cx, SAVE_TIME * 2);
        if way != Way::Last {
            update(&view, cx, |state| state.0 = false);
            assert_eq!(cx.debug_bounds(field).is_some(), !accept, "{case}");
        }
        if picks {
            press(cx, "enter");
            assert_eq!(log.take(), ["2026-01-16"], "{case}");
            continue;
        }
        if button == "row-rename" {
            continue;
        }
        // If the owner closes the dates, the list has the keyboard again: in the field, or on the
        // button.
        update(&view, cx, |state| state.1 = false);
        let keyboard = focused(cx).expect("the list has it");
        let rendered = cx.update(|window, _| keyboard.is_rendered(window));
        assert!(rendered, "{case}, on top");
        update(&view, cx, |state| state.0 = false);
        press(cx, "enter");
        let expected: &[&str] = if accept { &[] } else { &["save new"] };
        assert_eq!(log.take(), expected, "{case}, on top");
        assert!(cx.debug_bounds(field).is_some(), "{case}, on top");
    }
}

/// A panel that was out of view comes back beneath a newer list of dates.
#[gpui::test]
fn a_panel_that_returns_under_a_newer_list_leaves_it_the_keyboard(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    for (part, later) in Part::ALL
        .into_iter()
        .flat_map(|part| [(part, false), (part, true)])
    {
        let log = Log::<String>::default();
        let state = (false, false, part, log.clone(), false);
        let (view, ref mut cx) = open(cx, state, |(away, dates, part, log, shown), window, cx| {
            let owner = cx.entity();
            // The owner keeps the panel open while it is away.
            let chips = part.chips(false).open(*shown);
            let chips = chips.into_any_element();
            let chips = Away::Clipped.place(*away, |_, _| chips, window, cx);
            let dates = date(log, *dates).on_open_change(move |open, _, cx| {
                owner.update(cx, |view, cx| {
                    view.state.1 = open;
                    cx.notify();
                });
            });
            div().child(chips).child(dates).into_any_element()
        });
        update(&view, cx, |state| state.4 = true);
        let before = part.focus_open(cx);
        if later {
            update(&view, cx, |state| state.0 = true);
            update(&view, cx, |state| state.1 = true);
        } else {
            update(&view, cx, |state| (state.0, state.1) = (true, true));
        }
        assert_eq!(focused(cx), None, "{part:?}, {later}: away");
        press(cx, "down");
        update(&view, cx, |state| state.0 = false);
        assert_eq!(focused(cx), None, "{part:?}, {later}: beneath the dates");
        update(&view, cx, |state| state.1 = false);
        assert_eq!(focused(cx), Some(before), "{part:?}, {later}: on top");
    }
}

/// The dialog is beside the panel, so it stays when the owner closes that.
#[gpui::test]
fn a_dialog_that_outlives_a_panel_gives_the_trigger_the_keyboard(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    for part in Part::ALL {
        for (gone, at_once) in [(false, false), (true, false), (true, true)] {
            let dialog = Rc::new(RefCell::new(None::<Entity<AlertDialog>>));
            let state = (false, false, part, dialog.clone());
            let (view, ref mut cx) = open(cx, state, |(gone, open, part, dialog), window, cx| {
                let shown = window.use_keyed_state("dialog", cx, AlertDialog::new);
                *dialog.borrow_mut() = Some(shown.clone());
                let owner = cx.entity();
                let chips = part.chips(*gone).open(*open);
                let chips = chips.on_open_change(move |open, _, cx| {
                    owner.update(cx, |view, cx| {
                        view.state.1 = open;
                        cx.notify();
                    });
                });
                div().child(chips).child(shown).into_any_element()
            });
            part.focus(cx);
            let dialog = dialog.borrow().clone().unwrap();
            cx.update(|window, cx| {
                let options = AlertDialogOptions::new("Sure?");
                dialog.update(cx, |dialog, cx| dialog.open(options, window, cx));
            });
            settle(cx);
            if gone && !at_once {
                update(&view, cx, |state| state.0 = true);
            }
            update(&view, cx, |state| (state.0, state.1) = (gone, false));
            press(cx, "escape");
            press(cx, "enter");
            let reopened = cx.debug_bounds("chip-panel").is_some();
            assert!(reopened, "{part:?}, gone {gone}, at once {at_once}");
        }
    }
}

/// The owner answers the opening by removing the part that was to get the keyboard.
#[gpui::test]
fn a_first_part_that_is_gone_at_once_does_not_strand_the_keyboard(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    for part in [Part::Search, Part::Tab, Part::OneTab] {
        let (_, ref mut cx) = open(cx, (false, part), |(gone, part), _, cx| {
            let owner = cx.entity();
            let chips = part.chips(*gone).on_open_change(move |open, _, cx| {
                owner.update(cx, |view, cx| {
                    view.state.0 = open;
                    cx.notify();
                });
            });
            chips.into_any_element()
        });
        click(cx, "chip-trigger");
        assert_closes_and_reopens(cx, "chip-panel", &format!("{part:?}"));
    }
}

/// The part of a list row that has the keyboard when the owner takes it away.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum RowPart {
    Checkbox,
    Name,
    Pencil,
    Trash,
}

#[gpui::test]
fn a_row_part_that_returns_gets_the_keyboard_back(cx: &mut TestAppContext) {
    use RowPart::*;
    cx.update(bind_input_keys);
    let cases = [Checkbox, Name, Pencil, Trash]
        .into_iter()
        .enumerate()
        .flat_map(|(stop, part)| [(stop, part, false), (stop, part, true)]);
    for (stop, part, item) in cases {
        // Without the whole item, or only without the part.
        let state = (false, part, item);
        let (view, ref mut cx) = open(cx, state, |(gone, part, item), _, _| {
            let items = (!*gone || !*item).then(|| EditableItem::new("a", "a"));
            let missing = gone.then_some(*part);
            let list = editable_list_flyout("l", "Lists", div(), true, items, |_, _| {})
                .on_rename(|_, _, _, _| Task::ready(true))
                .on_delete(|_, _, _| Task::ready(()));
            let list = list.configure(move |_, row| {
                let row = match missing {
                    Some(Checkbox) => row,
                    _ => row.checkbox(false, false, |_, _, _| {}),
                };
                match missing {
                    Some(Pencil) => row.no_rename(),
                    Some(Trash) => row.no_delete(),
                    _ => row,
                }
            });
            list.into_any_element()
        });
        // The name itself only goes away with its row.
        if part == Name && !item {
            continue;
        }
        cx.update(|window, cx| window.blur(cx));
        for _ in 0..=stop {
            focus_next(cx);
        }
        let before = focused(cx);
        update(&view, cx, |state| state.0 = true);
        assert_ne!(focused(cx), before, "{part:?}, item {item}");
        assert!(focused(cx).is_some(), "{part:?}, item {item}");
        update(&view, cx, |state| state.0 = false);
        assert_eq!(focused(cx), before, "{part:?}, item {item}");
    }
}

/// Both were out of view, and only the dates were getting keys before that.
#[gpui::test]
fn a_panel_that_returns_with_a_newer_list_leaves_it_the_keyboard(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    let cases = Part::ALL
        .into_iter()
        .flat_map(|part| [(part, false), (part, true)]);
    for (part, over) in cases {
        let log = Log::<String>::default();
        let state = (false, false, false, false, part, log.clone());
        let (view, ref mut cx) = open(cx, state, |state, window, cx| {
            let (shown, away, dates, dates_away, part, log) = state;
            let chips = part.chips(false).open(*shown).into_any_element();
            let chips = Away::Clipped.place(*away, |_, _| chips, window, cx);
            let dates = date(log, *dates).into_any_element();
            let dates = Away::Clipped.place(*dates_away, |_, _| dates, window, cx);
            div().child(chips).child(dates).into_any_element()
        });
        update(&view, cx, |state| state.0 = true);
        let before = part.focus_open(cx);
        if over {
            // The dates open while the chips have the keyboard, which both then return to.
            update(&view, cx, |state| state.2 = true);
            update(&view, cx, |state| (state.1, state.3) = (true, true));
            update(&view, cx, |state| (state.1, state.3) = (false, false));
            assert_eq!(focused(cx), Some(before), "{part:?}");
            continue;
        }
        update(&view, cx, |state| state.1 = true);
        update(&view, cx, |state| state.2 = true);
        press(cx, "down");
        update(&view, cx, |state| state.3 = true);
        update(&view, cx, |state| (state.1, state.3) = (false, false));
        assert!(cx.debug_bounds("chip-panel").is_some(), "{part:?}");
        assert_eq!(focused(cx), None, "{part:?}");
        press(cx, "down");
        press(cx, "enter");
        assert_eq!(log.take(), ["2026-01-16"], "{part:?}");
    }
}

/// The trigger gets the keyboard once the newer list has closed too.
#[gpui::test]
fn a_panel_that_closes_under_a_newer_list_leaves_it_the_keyboard(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    for (step, blurred) in ADDING
        .into_iter()
        .flat_map(|step| [(step, false), (step, true)])
    {
        for picks in [true, false] {
            let case = format!("{step:?}, blurred {blurred}");
            let (view, ref mut cx) = withdraw_adding(cx, step, !blurred);
            if blurred {
                // The dates open while nothing has focus, so they have nowhere to return it.
                cx.update(|window, cx| window.blur(cx));
                update(&view, cx, |state| state.dates = true);
            }
            let log = view.read_with(cx, |view, _| view.state.log.clone());
            press(cx, "down");
            update(&view, cx, |state| state.open = false);
            assert!(cx.debug_bounds("list-panel").is_none(), "{case}");
            if picks {
                press(cx, "enter");
                assert_eq!(log.take(), ["2026-01-16"], "{case}");
                continue;
            }
            update(&view, cx, |state| state.dates = false);
            press(cx, "enter");
            assert!(cx.debug_bounds("list-panel").is_some(), "{case}");
        }
    }
}

/// The save hands the dialog's way back to the pencil, which then leaves with its row.
#[gpui::test]
fn a_dialog_that_outlives_a_renamed_row_gives_the_trigger_the_keyboard(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    for gone in [false, true] {
        let dialog = Rc::new(RefCell::new(None::<Entity<AlertDialog>>));
        let state = (false, false, dialog.clone());
        let (view, ref mut cx) = open(cx, state, |(shown, gone, dialog), window, cx| {
            let question = window.use_keyed_state("dialog", cx, AlertDialog::new);
            *dialog.borrow_mut() = Some(question.clone());
            let pressed = cx.entity();
            let trigger = div()
                .id("trigger")
                .debug_selector(|| "trigger".into())
                .size(px(30.))
                .focusable()
                .tab_stop(true)
                .on_click(move |_, _, cx| {
                    pressed.update(cx, |view, cx| {
                        view.state.0 = !view.state.0;
                        cx.notify();
                    });
                });
            let items = (!*gone).then(|| EditableItem::new("a", "a"));
            let list = editable_list_flyout("l", "Lists", trigger, *shown, items, |_, _| {})
                .on_rename(|_, _, _, cx| answer(true, cx));
            div().child(list).child(question).into_any_element()
        });
        click(cx, "trigger");
        click(cx, "row-rename");
        cx.simulate_input("new");
        press(cx, "enter");
        let dialog = dialog.borrow().clone().unwrap();
        cx.update(|window, cx| {
            let options = AlertDialogOptions::new("Sure?");
            dialog.update(cx, |dialog, cx| dialog.open(options, window, cx));
        });
        frame(cx, SAVE_TIME * 2);
        assert!(cx.debug_bounds("row-field").is_none(), "gone {gone}: saved");
        update(&view, cx, |state| state.1 = gone);
        update(&view, cx, |state| state.0 = false);
        press(cx, "escape");
        press(cx, "enter");
        assert!(cx.debug_bounds("list-panel").is_some(), "gone {gone}");
    }
}

/// The owner's own question took the focus and gave nothing back.
#[gpui::test]
fn a_question_answered_under_a_newer_list_leaves_it_the_keyboard(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    let cases = [(false, false), (false, true), (true, false), (true, true)];
    for (in_panel, dates) in cases {
        let case = format!("in panel {in_panel}, dates {dates}");
        let log = Log::<String>::default();
        let state = (false, in_panel, log.clone());
        let (view, ref mut cx) = open(cx, state, |(dates, in_panel, log), _, _| {
            let asked = log.clone();
            let ask = move |window: &mut Window, cx: &mut App| {
                asked.push("asked".into());
                window.blur(cx);
                answer(false, cx)
            };
            let content = if *in_panel {
                let items = [EditableItem::new("a", "a")];
                editable_list_flyout("l", "Lists", div(), true, items, |_, _| {})
                    .on_delete(|_, _, _| Task::ready(()))
                    .configure(move |_, row| {
                        let ask = ask.clone();
                        row.confirm_delete(move |_, window, cx| ask(window, cx))
                    })
                    .into_any_element()
            } else {
                editable_list_row("r", "a")
                    .on_delete(|_, _| Task::ready(()))
                    .confirm_delete(move |_, window, cx| ask(window, cx))
                    .into_any_element()
            };
            let dates = div().pt(px(250.)).child(date(log, *dates));
            div().child(content).child(dates).into_any_element()
        });
        click(cx, "row-delete");
        assert_eq!(log.take(), ["asked"], "{case}");
        if dates {
            update(&view, cx, |state| state.0 = true);
            press(cx, "down");
        }
        frame(cx, SAVE_TIME * 2);
        press(cx, "enter");
        let expected = if dates { "2026-01-16" } else { "asked" };
        assert_eq!(log.take(), [expected], "{case}");
    }
}

/// The panel was out of view while the owner took the part away.
#[gpui::test]
fn a_panel_that_returns_without_its_part_keeps_the_keyboard(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    let cases = Part::ALL
        .into_iter()
        .flat_map(|part| [(part, false), (part, true)])
        .flat_map(|(part, clicked)| [(part, clicked, false), (part, clicked, true)]);
    for (part, clicked, moves) in cases {
        let other = cx.update(|cx| cx.focus_handle());
        let state = (false, false, false, part, other.clone());
        let (view, ref mut cx) = open(cx, state, |(shown, away, gone, part, other), window, cx| {
            let owner = cx.entity();
            let chips = part.chips(*gone).open(*shown);
            let chips = chips.on_open_change(move |open, _, cx| {
                // The owner keeps the panel open while it is away.
                if open {
                    owner.update(cx, |view, cx| {
                        view.state.0 = true;
                        cx.notify();
                    });
                }
            });
            let chips = chips.into_any_element();
            let chips = Away::Clipped.place(*away, |_, _| chips, window, cx);
            let other = div().track_focus(other).size(px(10.));
            div().child(chips).child(other).into_any_element()
        });
        let before = if clicked {
            part.focus(cx)
        } else {
            update(&view, cx, |state| state.0 = true);
            part.focus_open(cx)
        };
        if moves {
            // The user or the owner goes on just as the panel leaves.
            cx.update(|window, cx| {
                window.focus(&other, cx);
                view.update(cx, |view, cx| {
                    view.state.1 = true;
                    cx.notify();
                });
            });
            settle(cx);
            update(&view, cx, |state| state.1 = false);
            assert_eq!(focused(cx), Some(other), "{part:?}, clicked {clicked}");
            continue;
        }
        update(&view, cx, |state| state.1 = true);
        let trigger = focused(cx);
        assert_eq!(trigger.is_some(), clicked, "{part:?}: away");
        update(&view, cx, |state| (state.1, state.2) = (false, true));
        let keyboard = focused(cx).expect("the panel has it");
        assert_ne!(Some(&keyboard), trigger.as_ref(), "{part:?}");
        let rendered = cx.update(|window, _| keyboard.is_rendered(window));
        assert!(rendered, "{part:?}");
        update(&view, cx, |state| state.2 = false);
        assert_eq!(focused(cx), Some(before), "{part:?} is back");
    }
}

/// Two lists of dates are open above a list of items, whose trigger opens it again.
#[gpui::test]
fn closing_one_of_two_newer_lists_leaves_the_other_the_keyboard(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    let cases = [false, true]
        .into_iter()
        .flat_map(|together| [(together, false), (together, true)])
        .flat_map(|case| [[false; 2], [true, false], [false, true]].map(|away| (case, away)));
    for ((together, last_first), hidden) in cases {
        let case = format!("together {together}, last first {last_first}, hidden {hidden:?}");
        let log = Log::<String>::default();
        let state = (false, [false; 2], [false; 2], log.clone());
        let (view, ref mut cx) = open(cx, state, |(shown, dates, away, log), window, cx| {
            let owner = cx.entity();
            let trigger = div()
                .id("trigger")
                .debug_selector(|| "trigger".into())
                .size(px(30.))
                .focusable()
                .tab_stop(true)
                .on_click(move |_, _, cx| {
                    owner.update(cx, |view, cx| {
                        view.state.0 = !view.state.0;
                        cx.notify();
                    });
                });
            let list = editable_list_flyout("l", "Lists", trigger, *shown, [], |_, _| {});
            // The dates replace the button that has the keyboard.
            let list = if dates[0] {
                list
            } else {
                list.on_create(|_, _, _| Task::ready(true))
            };
            let picked = log.clone();
            let today = CalendarDate::parse("2026-01-12").unwrap();
            let items = ["2026-01-23"].map(Expiration::new);
            let second = date_picker("q", "Second", None, items, today, move |date, _, _| {
                picked.push(date.key.to_string());
            });
            let first = date(log, dates[0]).into_any_element();
            let second = second.open(dates[1]).into_any_element();
            div()
                .child(list)
                .child(Away::Clipped.place(away[0], |_, _| first, window, cx))
                .child(Away::Clipped.place(away[1], |_, _| second, window, cx))
                .into_any_element()
        });
        click(cx, "trigger");
        focus_next(cx);
        if together {
            update(&view, cx, |state| state.1 = [true; 2]);
        } else {
            update(&view, cx, |state| state.1[0] = true);
            update(&view, cx, |state| state.1[1] = true);
        }
        // One of them may be out of view while the older list closes.
        update(&view, cx, |state| state.2 = hidden);
        update(&view, cx, |state| state.0 = false);
        update(&view, cx, |state| state.2 = [false; 2]);
        let (closed, left) = if last_first {
            (1, "2026-01-16")
        } else {
            (0, "2026-01-23")
        };
        update(&view, cx, |state| state.1[closed] = false);
        press(cx, "down");
        press(cx, "enter");
        assert_eq!(log.take(), [left], "{case}");
        // That focused the trigger of the dates, so start over without it.
        cx.update(|window, cx| window.blur(cx));
    }
}

/// The dates are to return the keyboard to the trigger of the list beneath them.
#[gpui::test]
fn dates_and_a_newer_surface_return_the_keyboard_in_any_order(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    for (asks, dates_first) in [(false, false), (false, true), (true, false), (true, true)] {
        let case = format!("asks {asks}, dates first {dates_first}");
        let surfaces = Rc::new(RefCell::new(
            None::<(Entity<AlertDialog>, Entity<ContextMenu>)>,
        ));
        let state = (false, false, surfaces.clone());
        let (view, ref mut cx) = open(cx, state, |(shown, dates, surfaces), window, cx| {
            let owner = cx.entity();
            let trigger = div()
                .id("trigger")
                .debug_selector(|| "trigger".into())
                .size(px(30.))
                .focusable()
                .on_click(move |_, _, cx| {
                    owner.update(cx, |view, cx| {
                        view.state.0 = true;
                        cx.notify();
                    });
                });
            let list = editable_list_flyout("l", "Lists", trigger, *shown, [], |_, _| {});
            // The dates replace the button that has the keyboard.
            let list = if *dates {
                list
            } else {
                list.on_create(|_, _, _| Task::ready(true))
            };
            let dialog = window.use_keyed_state("dialog", cx, AlertDialog::new);
            let menu = window.use_keyed_state("menu", cx, ContextMenu::new);
            *surfaces.borrow_mut() = Some((dialog.clone(), menu.clone()));
            div()
                .child(list)
                .child(date(&Log::default(), *dates))
                .child(dialog)
                .child(menu)
                .into_any_element()
        });
        click(cx, "trigger");
        focus_next(cx);
        update(&view, cx, |state| state.1 = true);
        update(&view, cx, |state| state.0 = false);
        assert_eq!(focused(cx), None);
        let (dialog, menu) = surfaces.take().expect("rendered");
        cx.update(|window, cx| {
            if asks {
                let options = AlertDialogOptions::new("Sure?");
                dialog.update(cx, |dialog, cx| dialog.open(options, window, cx));
            } else {
                let items = [MenuItem::new("Copy", |_, _| {}).into()];
                let options = ContextMenuOptions::new(items);
                let at = gpui::point(px(30.), px(40.));
                menu.update(cx, |menu, cx| menu.open(at, options, window, cx));
            }
        });
        settle(cx);
        assert!(focused(cx).is_some(), "{case}");
        if dates_first {
            update(&view, cx, |state| state.1 = false);
            press(cx, "escape");
        } else {
            press(cx, "escape");
            update(&view, cx, |state| state.1 = false);
        }
        press(cx, "enter");
        assert!(cx.debug_bounds("list-panel").is_some(), "{case}");
    }
}

/// The dialog was opened from the menu, which closes first and had no focus to return.
#[gpui::test]
fn a_dialog_does_not_return_the_keyboard_to_a_closed_menu(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    let surfaces = Rc::new(RefCell::new(
        None::<(Entity<AlertDialog>, Entity<ContextMenu>)>,
    ));
    let (view, ref mut cx) = open(
        cx,
        (Log::default(), surfaces.clone()),
        |(log, surfaces), window, cx| {
            let dialog = window.use_keyed_state("dialog", cx, AlertDialog::new);
            let menu = window.use_keyed_state("menu", cx, ContextMenu::new);
            *surfaces.borrow_mut() = Some((dialog.clone(), menu.clone()));
            div()
                .child(date(log, true))
                .child(dialog)
                .child(menu)
                .into_any_element()
        },
    );
    let (dialog, menu) = surfaces.take().expect("rendered");
    cx.update(|window, cx| {
        let options = ContextMenuOptions::new([MenuItem::new("Copy", |_, _| {}).into()]);
        let at = gpui::point(px(30.), px(40.));
        menu.update(cx, |menu, cx| menu.open(at, options, window, cx));
    });
    settle(cx);
    cx.update(|window, cx| {
        let options = AlertDialogOptions::new("Sure?");
        dialog.update(cx, |dialog, cx| dialog.open(options, window, cx));
    });
    settle(cx);
    cx.update(|window, cx| menu.update(cx, |menu, cx| menu.close(window, cx)));
    settle(cx);
    press(cx, "escape");
    assert_eq!(focused(cx), None);
    // The dates get the keys again.
    press(cx, "down");
    press(cx, "enter");
    assert_eq!(view.read_with(cx, |view, _| view.state.0.take()).len(), 1);
}

/// Another surface stays open that was not getting the keys when the list opened or closed.
#[gpui::test]
fn dates_return_the_keyboard_over_an_older_surface(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Older {
        Popover,
        /// It opened after the list, while nothing had focus. It cannot use the keyboard.
        PopoverBetween,
        /// It takes the keys only if nothing had focus when it opened.
        Dates,
    }
    for older in [Older::Popover, Older::PopoverBetween, Older::Dates] {
        let popover = Rc::new(RefCell::new(None::<Entity<PopoverState>>));
        let state = (false, [false; 2], popover.clone());
        let (view, ref mut cx) = open(cx, state, |(shown, dates, shared), window, cx| {
            let owner = cx.entity();
            let trigger = div()
                .id("trigger")
                .size(px(30.))
                .focusable()
                .tab_stop(true)
                .on_click(move |_, _, cx| {
                    owner.update(cx, |view, cx| {
                        view.state.0 = true;
                        cx.notify();
                    });
                });
            let list = editable_list_flyout("l", "Lists", trigger, *shown, [], |_, _| {});
            let popover = window.use_keyed_state("popover", cx, PopoverState::new);
            *shared.borrow_mut() = Some(popover.clone());
            let panel = div().debug_selector(|| "plain-panel".into()).size(px(50.));
            let [first, second] = dates.map(|open| date(&Log::default(), open));
            div()
                .child(popover_anchor(&popover, list))
                .child(anchored_popover(&popover, panel))
                .child(div().id("first").child(first))
                .child(div().id("second").child(second))
                .into_any_element()
        });
        let popover = popover.take().expect("rendered");
        let open_popover = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| popover.update(cx, |popover, cx| popover.open(window, cx)));
            settle(cx);
        };
        focus_next(cx);
        let trigger = focused(cx);
        match older {
            Older::Popover => open_popover(cx),
            Older::PopoverBetween => {}
            Older::Dates => update(&view, cx, |state| state.1[0] = true),
        }
        press(cx, "enter");
        assert!(cx.debug_bounds("list-panel").is_some(), "{older:?}");
        cx.update(|window, cx| window.blur(cx));
        if older == Older::PopoverBetween {
            open_popover(cx);
        }
        update(&view, cx, |state| state.1[1] = true);
        update(&view, cx, |state| state.0 = false);
        assert_eq!(focused(cx), None, "{older:?}");
        update(&view, cx, |state| state.1[1] = false);
        let plain = cx.debug_bounds("plain-panel").is_some();
        assert_eq!(plain, older != Older::Dates, "{older:?} stays open");
        assert_eq!(focused(cx), trigger, "{older:?}");
    }
}

/// The chips came back beneath the dates, which are to return the keyboard to another trigger.
#[gpui::test]
fn a_waiting_panel_gets_the_keyboard_before_an_older_trigger(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    let state = (false, false, false, false);
    let (view, ref mut cx) = open(cx, state, |(shown, chips, away, dates), window, cx| {
        let owner = cx.entity();
        let trigger = div()
            .id("trigger")
            .debug_selector(|| "trigger".into())
            .size(px(30.))
            .focusable()
            .on_click(move |_, _, cx| {
                owner.update(cx, |view, cx| {
                    view.state.0 = true;
                    cx.notify();
                });
            });
        let list = editable_list_flyout("l", "Lists", trigger, *shown, [], |_, _| {});
        let chips = Part::Search.chips(false).open(*chips).into_any_element();
        div()
            .child(list)
            .child(Away::Clipped.place(*away, |_, _| chips, window, cx))
            .child(date(&Log::default(), *dates))
            .into_any_element()
    });
    click(cx, "trigger");
    cx.update(|window, cx| window.blur(cx));
    update(&view, cx, |state| state.1 = true);
    let search = focused(cx);
    assert!(search.is_some());
    update(&view, cx, |state| state.2 = true);
    assert_eq!(focused(cx), None);
    update(&view, cx, |state| state.3 = true);
    update(&view, cx, |state| state.0 = false);
    update(&view, cx, |state| state.2 = false);
    assert_eq!(focused(cx), None);
    update(&view, cx, |state| state.3 = false);
    assert_eq!(focused(cx), search);
}

/// The search field left before the panel was clipped, and both return beneath the dates.
#[gpui::test]
fn a_part_that_left_before_its_panel_gets_the_keyboard_back(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    for (with_dates, panel_first) in [(false, false), (false, true), (true, false), (true, true)] {
        let case = format!("with dates {with_dates}, panel first {panel_first}");
        let log = Log::<String>::default();
        let state = (false, false, false, false, log.clone());
        let (view, ref mut cx) = open(cx, state, |(shown, gone, away, dates, log), window, cx| {
            let typed = log.clone();
            let chips = Part::Search.chips(true);
            let chips = if *gone {
                chips
            } else {
                chips.search("", move |text, _, _| typed.push(text.to_owned()))
            };
            let chips = chips.open(*shown).into_any_element();
            let chips = Away::Clipped.place(*away, |_, _| chips, window, cx);
            div()
                .child(chips)
                .child(date(&Log::default(), *dates))
                .into_any_element()
        });
        update(&view, cx, |state| state.0 = true);
        let search = focused(cx);
        update(&view, cx, |state| state.1 = true);
        assert_ne!(focused(cx), search, "{case}");
        update(&view, cx, |state| state.2 = true);
        assert_eq!(focused(cx), None, "{case}");
        update(&view, cx, |state| state.3 = with_dates);
        if panel_first {
            update(&view, cx, |state| state.2 = false);
            update(&view, cx, |state| state.1 = false);
        } else {
            update(&view, cx, |state| state.1 = false);
            update(&view, cx, |state| state.2 = false);
        }
        update(&view, cx, |state| state.3 = false);
        press(cx, "x");
        assert_eq!(log.take(), ["x"], "{case}");
        assert_eq!(focused(cx), search, "{case}");
    }
}

/// The dates were open before the row asked or saved, but out of view.
#[gpui::test]
fn a_row_leaves_the_keyboard_to_a_list_that_came_into_view(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    for (button, opened) in ["row-delete", "row-rename"]
        .into_iter()
        .flat_map(|button| [(button, false), (button, true)])
    {
        let case = format!("{button}, opened {opened}");
        let log = Log::<String>::default();
        let state = (opened, true, log.clone());
        let (view, ref mut cx) = open(cx, state, |(dates, away, log), window, cx| {
            let (asked, saved) = (log.clone(), log.clone());
            let row = editable_list_row("r", "a")
                .on_rename(move |_, _, cx| {
                    saved.push("row".into());
                    answer(false, cx)
                })
                .on_delete(|_, _| Task::ready(()))
                .confirm_delete(move |_, window, cx| {
                    asked.push("row".into());
                    window.blur(cx);
                    answer(false, cx)
                });
            let dates = date(log, *dates).into_any_element();
            let dates = Away::Clipped.place(*away, |_, _| dates, window, cx);
            div().child(row).child(dates).into_any_element()
        });
        click(cx, button);
        if button == "row-rename" {
            cx.simulate_input("new");
            press(cx, "enter");
            cx.update(|window, cx| window.blur(cx));
        }
        assert_eq!(log.take(), ["row"], "{case}");
        update(&view, cx, |state| (state.0, state.1) = (true, false));
        press(cx, "down");
        frame(cx, SAVE_TIME * 2);
        press(cx, "enter");
        assert_eq!(log.take(), ["2026-01-16"], "{case}");
    }
}

/// The owner removes the button that had the keyboard, or was about to get it back.
#[gpui::test]
fn a_removed_row_button_does_not_keep_the_keyboard(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    for asks in [false, true] {
        let log = Log::<String>::default();
        let state = (false, false, log.clone());
        let (view, ref mut cx) = open(cx, state, |(gone, dates, log), _, _| {
            let row = editable_list_row("r", "a")
                .on_delete(|_, _| Task::ready(()))
                .confirm_delete(|_, window, cx| {
                    window.blur(cx);
                    answer(false, cx)
                });
            let row = if *gone { row.no_delete() } else { row };
            div().child(row).child(date(log, *dates)).into_any_element()
        });
        if asks {
            click(cx, "row-delete");
        } else {
            // The row itself comes first.
            focus_next(cx);
            focus_next(cx);
        }
        let button = focused(cx);
        assert_eq!(button.is_some(), !asks);
        update(&view, cx, |state| state.0 = true);
        frame(cx, SAVE_TIME * 2);
        assert_eq!(focused(cx), button);
        if let Some(button) = button {
            assert!(!cx.update(|window, _| button.is_rendered(window)));
        }
        update(&view, cx, |state| state.1 = true);
        press(cx, "down");
        press(cx, "enter");
        assert_eq!(log.take(), ["2026-01-16"], "asks {asks}");
        // Escape has somewhere to go again.
        let keyboard = focused(cx).expect("the dates have it");
        assert!(
            cx.update(|window, _| keyboard.is_rendered(window)),
            "asks {asks}"
        );
    }
}

/// The dialog has to know that it shares its return target with the dates.
#[gpui::test]
fn a_dialog_over_a_closed_menu_leaves_the_keyboard_with_the_dates(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    /// When the dates open, and what happens to the list beneath the dialog.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Order {
        /// They get the keyboard from the list.
        DatesFirst,
        MenuFirst,
        /// The list is out of view as it closes.
        MenuFirstClipped,
        /// The list stays open out of view.
        MenuFirstStaysClipped,
    }
    use Order::*;
    for order in [
        DatesFirst,
        MenuFirst,
        MenuFirstClipped,
        MenuFirstStaysClipped,
    ] {
        let surfaces = Rc::new(RefCell::new(
            None::<(Entity<AlertDialog>, Entity<ContextMenu>)>,
        ));
        let log = Log::<String>::default();
        let state = (false, false, true, surfaces.clone(), log.clone(), false);
        let (view, ref mut cx) = open(cx, state, |state, window, cx| {
            let (shown, dates, adds, surfaces, log, away) = state;
            let owner = cx.entity();
            let trigger = div()
                .id("trigger")
                .debug_selector(|| "trigger".into())
                .size(px(30.))
                .focusable()
                .on_click(move |_, _, cx| {
                    owner.update(cx, |view, cx| {
                        view.state.0 = true;
                        cx.notify();
                    });
                });
            let list = editable_list_flyout("l", "Lists", trigger, *shown, [], |_, _| {});
            let list = if *adds {
                list.on_create(|_, _, _| Task::ready(true))
            } else {
                list
            };
            let dialog = window.use_keyed_state("dialog", cx, AlertDialog::new);
            let menu = window.use_keyed_state("menu", cx, ContextMenu::new);
            *surfaces.borrow_mut() = Some((dialog.clone(), menu.clone()));
            let list = list.into_any_element();
            div()
                .child(Away::Clipped.place(*away, |_, _| list, window, cx))
                .child(date(log, *dates))
                .child(dialog)
                .child(menu)
                .into_any_element()
        });
        let (dialog, menu) = surfaces.take().expect("rendered");
        let open_menu = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                let options = ContextMenuOptions::new([MenuItem::new("Copy", |_, _| {}).into()]);
                let position = gpui::point(px(30.), px(40.));
                menu.update(cx, |menu, cx| menu.open(position, options, window, cx));
            });
            settle(cx);
            assert!(focused(cx).is_some());
        };
        let open_dialog = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                let options = AlertDialogOptions::new("Sure?");
                dialog.update(cx, |dialog, cx| dialog.open(options, window, cx));
            });
            settle(cx);
        };
        let close_menu = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| menu.update(cx, |menu, cx| menu.close(window, cx)));
            settle(cx);
        };
        click(cx, "trigger");
        focus_next(cx);
        if order == DatesFirst {
            // The part with the keyboard goes as the dates open.
            update(&view, cx, |state| (state.1, state.2) = (true, false));
            assert_eq!(focused(cx), None);
            press(cx, "down");
            open_menu(cx);
            update(&view, cx, |state| state.0 = false);
            open_dialog(cx);
            close_menu(cx);
        } else {
            open_menu(cx);
            cx.update(|window, cx| window.blur(cx));
            update(&view, cx, |state| state.1 = true);
            press(cx, "down");
            open_dialog(cx);
            // First the dates and the dialog share the target in the list, then its trigger.
            close_menu(cx);
            update(&view, cx, |state| state.5 = order != MenuFirst);
            let list = cx.debug_bounds("list-panel");
            assert_eq!(list.is_some(), order == MenuFirst, "{order:?}");
            if order != MenuFirstStaysClipped {
                update(&view, cx, |state| state.0 = false);
                update(&view, cx, |state| state.5 = false);
            }
        }
        assert!(dialog.read_with(cx, |dialog, _| dialog.is_open()));
        press(cx, "escape");
        press(cx, "enter");
        assert_eq!(log.take(), ["2026-01-16"], "{order:?}");
    }
}
