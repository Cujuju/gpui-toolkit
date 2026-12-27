//! Which parts of a dock follow the reading direction, and which name a screen edge.
use cujuju_ui::controls::TextDirection::{self, LeftToRight, RightToLeft};
use cujuju_ui::dock::{Dock, DockBreadcrumbs, DockLook, DockPanel};
use cujuju_workspace::dock::{DockOptions, OpenPolicy, Orientation, PanelSpec, RailSide};
use gpui::{
    AppContext, Bounds, Context, Entity, InteractiveElement, IntoElement, ParentElement, Pixels,
    Render, Styled, TestAppContext, VisualTestContext, Window, div, px, size,
};

const PATH: [&str; 5] = ["a", "b", "c", "d", "e"];

struct Blank;

impl Render for Blank {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().debug_selector(|| "body".into()).w_full().h(px(20.))
    }
}

struct Host {
    dock: Entity<Dock>,
    crumbs: Entity<DockBreadcrumbs>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.crumbs.clone())
            .child(div().flex_1().min_h_0().child(self.dock.clone()))
    }
}

fn columns() -> DockOptions {
    DockOptions {
        orientation: Orientation::Horizontal,
        policy: OpenPolicy::Multi,
        ..DockOptions::default()
    }
}

/// Opens every panel. A nested panel indents its content.
fn open<'a>(
    direction: TextDirection,
    options: DockOptions,
    ids: &[&str],
    nested: bool,
    cx: &'a mut TestAppContext,
) -> (Entity<Host>, &'a mut VisualTestContext) {
    cx.update(|cx| direction.apply(cx));
    let (host, cx) = cx.add_window_view(|window, cx| {
        let dock = cx.new(|cx| Dock::new(options, DockLook::default(), window, cx));
        for id in ids {
            let spec = PanelSpec::new(*id);
            let panel = DockPanel::new(spec, format!("Panel {id}"), cx.new(|_| Blank))
                .look(|look| look.nested = nested);
            dock.update(cx, |dock, cx| dock.add_panel(panel, cx))
                .unwrap();
        }
        dock.update(cx, |dock, cx| dock.edit(|state| state.expand_all(), cx));
        Host {
            crumbs: cx.new(|cx| DockBreadcrumbs::new(dock.clone(), cx).separator("/")),
            dock,
        }
    });
    cx.simulate_resize(size(px(1400.), px(600.)));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    (host, cx)
}

fn bounds(selector: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not on screen"))
}

/// Focuses the bar's tab stop, presses each key, then activates what has the focus.
fn choose(host: &Entity<Host>, keys: &[&'static str], cx: &mut VisualTestContext) -> Vec<String> {
    cx.update(|window, cx| window.focus_next(cx));
    for key in keys.iter().copied().chain(["enter"]) {
        cx.simulate_keystrokes(key);
        let keystroke = gpui::Keystroke::parse(key).unwrap();
        cx.simulate_event(gpui::KeyUpEvent { keystroke });
        cx.run_until_parked();
    }
    host.read_with(cx, |host, cx| {
        let state = host.dock.read(cx).state();
        let open = PATH.into_iter().filter(|id| state.is_open(id));
        open.map(str::to_owned).collect()
    })
}

fn in_order(selectors: &[&'static str], direction: TextDirection, cx: &mut VisualTestContext) {
    for pair in selectors.windows(2) {
        let (first, second) = (bounds(pair[0], cx), bounds(pair[1], cx));
        match direction {
            LeftToRight => assert!(first.right() <= second.left(), "{pair:?}"),
            RightToLeft => assert!(second.right() <= first.left(), "{pair:?}"),
        }
    }
}

#[gpui::test]
fn the_path_starts_where_reading_starts(cx: &mut TestAppContext) {
    for direction in [LeftToRight, RightToLeft] {
        let (_, cx) = open(direction, columns(), &PATH, false, cx);
        in_order(
            &["crumb-a", "crumbs-hidden", "crumb-d", "crumb-e"],
            direction,
            cx,
        );
        let (bar, first) = (bounds("breadcrumbs", cx), bounds("crumb-a", cx));
        let near = match direction {
            LeftToRight => first.left() - bar.left(),
            RightToLeft => bar.right() - first.right(),
        };
        assert!(
            near < px(40.),
            "{direction:?} starts {near:?} from the edge"
        );

        // The open window follows a change.
        let other = match direction {
            LeftToRight => RightToLeft,
            RightToLeft => LeftToRight,
        };
        cx.update(|_, cx| other.apply(cx));
        cx.run_until_parked();
        in_order(
            &["crumb-a", "crumbs-hidden", "crumb-d", "crumb-e"],
            other,
            cx,
        );
    }
}

#[gpui::test]
fn the_default_arrow_points_along_the_path(cx: &mut TestAppContext) {
    let (host, cx) = open(LeftToRight, columns(), &PATH, false, cx);
    // A host's own separator stays as given.
    for direction in [LeftToRight, RightToLeft] {
        cx.update(|_, cx| direction.apply(cx));
        cx.run_until_parked();
        bounds("separator-/", cx);
    }
    host.update(cx, |host, cx| {
        host.crumbs = cx.new(|cx| DockBreadcrumbs::new(host.dock.clone(), cx));
        cx.notify();
    });
    for (direction, arrow, other) in [
        (RightToLeft, "separator-‹", "separator-›"),
        (LeftToRight, "separator-›", "separator-‹"),
    ] {
        cx.update(|_, cx| direction.apply(cx));
        cx.run_until_parked();
        bounds(arrow, cx);
        assert!(cx.debug_bounds(other).is_none(), "{direction:?}");
    }
}

#[gpui::test]
fn arrows_move_the_way_they_point(cx: &mut TestAppContext) {
    for (direction, back, forward) in [
        (LeftToRight, "left", "right"),
        (RightToLeft, "right", "left"),
    ] {
        // The bar's tab stop is the last crumb that leads somewhere.
        let mut check = |keys: &[&'static str], open_after: &[&str]| {
            let (host, cx) = open(direction, columns(), &PATH, false, cx);
            assert_eq!(
                choose(&host, keys, cx),
                open_after,
                "{direction:?} {keys:?}"
            );
            if open_after == PATH {
                assert!(cx.debug_bounds("crumb-b").is_some(), "the ellipsis opened");
            }
        };
        check(&[back], &PATH);
        check(&[back, back], &["a"]);
        check(&[back, back, back], &["a"]);
        check(&[back, forward], &["a", "b", "c", "d"]);
        // The current crumb is not a stop, and the ends do not wrap.
        check(&[forward, forward], &["a", "b", "c", "d"]);
        check(&["home"], &["a"]);
        check(&["home", "end"], &["a", "b", "c", "d"]);
    }
}

#[gpui::test]
fn the_rail_keeps_its_screen_edge(cx: &mut TestAppContext) {
    for direction in [LeftToRight, RightToLeft] {
        for rail_side in [RailSide::Left, RailSide::Right] {
            let options = DockOptions {
                rail_side,
                ..columns()
            };
            let (_, cx) = open(direction, options, &["a", "b"], false, cx);
            let columns = match rail_side {
                RailSide::Left => LeftToRight,
                RailSide::Right => RightToLeft,
            };
            in_order(&["activator-a", "panel-a", "panel-b"], columns, cx);
            in_order(&["title-a", "close-a"], direction, cx);
        }
    }
}

#[gpui::test]
fn stacked_headers_and_indents_follow_reading(cx: &mut TestAppContext) {
    for direction in [LeftToRight, RightToLeft] {
        let options = DockOptions {
            policy: OpenPolicy::Multi,
            ..DockOptions::default()
        };
        let (_, cx) = open(direction, options, &["a"], true, cx);
        in_order(&["activator-a", "pin-a"], direction, cx);
        let (content, body) = (bounds("content-a", cx), bounds("body", cx));
        let (left, right) = (body.left() - content.left(), content.right() - body.right());
        match direction {
            LeftToRight => assert!(left > px(0.) && right == px(0.)),
            RightToLeft => assert!(right > px(0.) && left == px(0.)),
        }
    }
}
