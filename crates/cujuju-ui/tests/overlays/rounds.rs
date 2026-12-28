//! Overlapping stacks of nested popovers. What is painted on top must be what takes the press.

use crate::*;
use cujuju_ui::{
    alert_dialog::{AlertDialog, AlertDialogOptions, Confirm},
    popover::{PopoverState, anchored_popover, popover_anchor},
};
use gpui::{MouseButton, StyleRefinement, canvas, deferred};

/// Covers the buttons of a centered dialog.
const OVER_DIALOG: Bounds<Pixels> = Bounds {
    origin: point(px(350.), px(195.)),
    size: size(px(290.), px(190.)),
};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Setup {
    pub chains: usize,
    pub depth: usize,
    /// Priority of a `gpui::deferred` around the stacks, which takes a round of its own.
    pub deferred: Option<usize>,
    /// How many of those there are, one inside the other.
    pub wrappers: usize,
    pub cached: bool,
    /// Opens everything in one update, before any frame shows how it is nested.
    pub at_once: bool,
}

pub(crate) const fn stacks(chains: usize, depth: usize) -> Setup {
    Setup {
        chains,
        depth,
        deferred: None,
        wrappers: 1,
        cached: false,
        at_once: false,
    }
}

pub(crate) const fn wrapped(chains: usize, depth: usize, priority: usize) -> Setup {
    Setup {
        deferred: Some(priority),
        ..stacks(chains, depth)
    }
}

const SETUPS: [Setup; 11] = [
    stacks(1, 4),
    stacks(2, 4),
    stacks(3, 4),
    stacks(5, 4),
    stacks(2, 5),
    stacks(5, 3),
    stacks(6, 2),
    wrapped(1, 4, 0),
    wrapped(2, 4, 0),
    wrapped(3, 3, 0),
    // As the floating panels of a dock do.
    wrapped(3, 4, 50),
];

/// Names and places of panels, in the order they were painted.
type Painted = Rc<RefCell<Vec<(String, Bounds<Pixels>)>>>;

#[derive(Clone)]
pub(crate) struct Stage {
    pub chains: Rc<Vec<Vec<Entity<PopoverState>>>>,
    pub dialog: Entity<AlertDialog>,
    pub pressed: Log,
    pub painted: Painted,
}

impl Stage {
    pub fn new(chains: &[usize], window: &mut Window, cx: &mut App) -> Self {
        let mut chain = |depth: &usize| -> Vec<_> {
            (0..*depth)
                .map(|_| cx.new(|cx| PopoverState::new(window, cx)))
                .collect()
        };
        Self {
            chains: Rc::new(chains.iter().map(&mut chain).collect()),
            dialog: cx.new(|cx| AlertDialog::new(window, cx)),
            pressed: Log::default(),
            painted: Rc::default(),
        }
    }

    pub fn draw(&self) -> gpui::Div {
        div().children(self.chains.iter().enumerate().map(|(i, chain)| {
            let nested = chain.iter().enumerate().rev();
            let nested = nested.fold(div(), |content, (j, state)| {
                let name = format!("{i}-{j}");
                let (pressed, painted) = (self.pressed.clone(), self.painted.clone());
                let (press, paint) = (name.clone(), name);
                let probe = canvas(
                    |_, _, _| (),
                    move |bounds, (), _, _| painted.borrow_mut().push((paint.clone(), bounds)),
                );
                let panel = div()
                    .w(OVER_DIALOG.size.width)
                    .h(OVER_DIALOG.size.height)
                    .on_mouse_down(MouseButton::Left, move |_, _, _| {
                        note(&pressed, press.clone())
                    })
                    .child(probe.absolute().size_full())
                    .child(content);
                let trigger = div().w(px(40.)).h(px(10.));
                div()
                    .child(popover_anchor(state, trigger))
                    .child(anchored_popover(state, panel))
            });
            let origin = OVER_DIALOG.origin;
            place(origin.x.into(), origin.y.into(), 40., 40.).child(nested)
        }))
    }

    pub fn open_all(&self, setup: Setup, cx: &mut VisualTestContext) {
        let states: Vec<_> = self.chains.iter().flatten().cloned().collect();
        cx.update(|window, cx| {
            for state in states.iter().filter(|_| setup.at_once) {
                state.update(cx, |state, cx| state.open(window, cx));
            }
        });
        for state in states {
            cx.update(|window, cx| state.update(cx, |state, cx| state.open(window, cx)));
            cx.run_until_parked_with_frame();
        }
    }

    pub fn ask(&self, cx: &mut VisualTestContext) {
        let log = self.pressed.clone();
        let options = AlertDialogOptions::new("Delete layout?").on_confirm(move |_, _| {
            note(&log, "confirmed");
            Confirm::Done
        });
        cx.update(|window, cx| {
            self.dialog
                .update(cx, |dialog, cx| dialog.open(options, window, cx))
        });
    }

    pub fn asks(&self, cx: &mut VisualTestContext) -> bool {
        self.dialog.read_with(cx, |dialog, _| dialog.is_open())
    }

    /// The panel painted last at a point of a fresh frame.
    fn top_at(&self, position: Point<Pixels>, cx: &mut VisualTestContext) -> String {
        cx.update(|window, _| window.refresh());
        self.painted.borrow_mut().clear();
        cx.redraw();
        let painted = self.painted.borrow();
        let top = painted
            .iter()
            .rfind(|(_, bounds)| bounds.contains(&position));
        top.expect("a panel covers the point").0.clone()
    }
}

pub(crate) fn stage(setup: Setup, cx: &mut TestAppContext) -> (Stage, VisualTestContext) {
    let ((stage, _), _, visual) = host(
        cx,
        |window, cx| {
            let stage = Stage::new(&vec![setup.depth; setup.chains], window, cx);
            let drawn = stage.clone();
            let content: Content = Box::new(move |_, _| match setup.deferred {
                Some(priority) => (0..setup.wrappers)
                    .fold(drawn.draw().into_any_element(), |inner, _| {
                        deferred(inner).with_priority(priority).into_any_element()
                    }),
                None => drawn.draw().into_any_element(),
            });
            (stage, cx.new(|_| Host { content }))
        },
        move |(stage, view), _, _| {
            let view = gpui::AnyView::from(view.clone());
            let view = match setup.cached {
                true => view
                    .cached(StyleRefinement::default().size_full())
                    .into_any_element(),
                false => view.into_any_element(),
            };
            div().size_full().child(view).child(stage.dialog.clone())
        },
    );

    (stage, visual)
}

fn each(mut check: impl FnMut(Setup)) {
    for setup in SETUPS {
        for (cached, at_once) in [(false, false), (true, false), (false, true)] {
            check(Setup {
                cached,
                at_once,
                ..setup
            });
        }
    }
}

#[gpui::test]
fn a_dialog_takes_its_presses_above_any_stack(cx: &mut TestAppContext) {
    each(|setup| {
        let mut cx = cx.new_app();
        let (stage, ref mut cx) = stage(setup, &mut cx);
        stage.open_all(setup, cx);
        stage.ask(cx);
        cx.run_until_parked_with_frame();
        // The backdrop takes this one.
        cx.click_at(360., 215.);
        assert!(
            taken(&stage.pressed).is_empty() && stage.asks(cx),
            "{setup:?}"
        );
        // Only the dialog redraws, so GPUI may reuse everything else.
        stage.dialog.update(cx, |_, cx| cx.notify());
        cx.run_until_parked_with_frame();
        cx.click_on("alert-dialog-confirm");
        assert_eq!(taken(&stage.pressed), ["confirmed"], "{setup:?}");
        assert!(!stage.asks(cx), "{setup:?}");
    });
}

#[gpui::test]
fn a_dialog_opened_with_the_stacks_takes_its_presses(cx: &mut TestAppContext) {
    for setup in SETUPS {
        let mut cx = cx.new_app();
        let (stage, ref mut cx) = stage(setup, &mut cx);
        let states: Vec<_> = stage.chains.iter().flatten().cloned().collect();
        cx.update(|window, cx| {
            for state in &states {
                state.update(cx, |state, cx| state.open(window, cx));
            }
            let log = stage.pressed.clone();
            let options = AlertDialogOptions::new("Delete layout?").on_confirm(move |_, _| {
                note(&log, "confirmed");
                Confirm::Done
            });
            stage
                .dialog
                .update(cx, |dialog, cx| dialog.open(options, window, cx));
        });
        cx.run_until_parked_with_frame();
        cx.click_on("alert-dialog-confirm");
        assert_eq!(taken(&stage.pressed), ["confirmed"], "{setup:?}");
    }
}

#[gpui::test]
fn the_panel_painted_on_top_takes_the_press_and_stays_open(cx: &mut TestAppContext) {
    each(|setup| {
        let mut cx = cx.new_app();
        let (stage, ref mut cx) = stage(setup, &mut cx);
        stage.open_all(setup, cx);
        // Closing one that others waited for moves them to earlier rounds.
        for close_first in [false, true] {
            if close_first && setup.chains > 1 {
                let first = stage.chains[0][0].clone();
                cx.update(|window, cx| first.update(cx, |state, cx| state.close(window, cx)));
                cx.run_until_parked_with_frame();
            }
            let point = OVER_DIALOG.center();
            let top = stage.top_at(point, cx);
            cx.click_at(point.x.into(), point.y.into());
            assert_eq!(taken(&stage.pressed), [top.as_str()], "{setup:?}");
            let (i, j) = top.split_once('-').unwrap();
            let (i, j): (usize, usize) = (i.parse().unwrap(), j.parse().unwrap());
            let open = stage.chains[i][j].read_with(cx, |state, _| state.is_open());
            assert!(open, "{top} closed itself: {setup:?}");
            stage.open_all(setup, cx);
        }
    });
}

/// Five pairs and a newer popover fit in the rounds that GPUI has.
#[gpui::test]
fn the_newest_of_several_overlapping_popovers_is_on_top(cx: &mut TestAppContext) {
    for setup in [stacks(6, 2), wrapped(6, 2, 0), stacks(3, 3), stacks(2, 4)] {
        let mut cx = cx.new_app();
        let (stage, ref mut cx) = stage(setup, &mut cx);
        let last = setup.chains - 1;
        for chain in &stage.chains[..last] {
            for state in chain {
                cx.update(|window, cx| state.update(cx, |state, cx| state.open(window, cx)));
                cx.run_until_parked_with_frame();
            }
        }
        let newest = &stage.chains[last][0];
        cx.update(|window, cx| newest.update(cx, |state, cx| state.open(window, cx)));
        cx.run_until_parked_with_frame();
        let point = OVER_DIALOG.center();
        assert_eq!(stage.top_at(point, cx), format!("{last}-0"), "{setup:?}");
        cx.click_at(point.x.into(), point.y.into());
        assert_eq!(taken(&stage.pressed), [format!("{last}-0")], "{setup:?}");
    }
}
