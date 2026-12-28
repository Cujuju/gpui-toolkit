//! Contracts every desktop platform shares. Native evidence is recorded in PORT.md.
use cujuju_ui::{
    TriState,
    hooks::{EscapeOwner, Measurement, measure},
    input::{TextInput, bind_input_keys},
    tri_state_chip,
};
use gpui::{
    Context, Entity, FocusHandle, Focusable, KeyDownEvent, KeyUpEvent, Keystroke, TestAppContext,
    VisualTestContext, Window, div, prelude::*, px,
};

const FIELD_WIDTH: f32 = 160.;
const SCALES: [f32; 5] = [1., 1.25, 1.5, 2., 3.];

struct Surface {
    owner: EscapeOwner,
    field: Entity<TextInput>,
    measured: Option<Measurement>,
}

impl Surface {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let owner = EscapeOwner::new(window, cx);
        owner.open(None, false);
        let field = cx.new(|cx| TextInput::new("", cx));
        window.focus(&field.focus_handle(cx), cx);
        Self {
            owner,
            field,
            measured: None,
        }
    }
}

impl Render for Surface {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let owner = self.owner.clone();
        let view = cx.weak_entity();
        let field = div()
            .relative()
            .w(px(FIELD_WIDTH))
            .child(self.field.clone())
            .child(measure(move |m, _, cx| {
                view.update(cx, |s, _| s.measured = Some(m)).ok();
            }));
        let chip = tri_state_chip("chip", "Rust", TriState::Excluded, |_, _, _| {});
        self.owner.route(
            div().size_full().child(field).child(chip),
            Vec::new(),
            move |_, _| owner.close(),
        )
    }
}

#[gpui::test]
fn controls_reach_the_accessibility_tree(cx: &mut TestAppContext) {
    let (view, ref mut cx) = cx.add_window_view(Surface::new);
    cx.run_until_parked_with_frame();
    cx.update(|w, _| assert!(!w.is_a11y_active()));
    cx.simulate_accessibility_activation();
    cx.update(|w, cx| {
        view.update(cx, |s, cx| {
            s.field.update(cx, |f, cx| f.set_text("query", w, cx))
        });
    });
    cx.run_until_parked_with_frame();
    let tree = cx.update(|w, _| {
        assert!(w.is_a11y_active());
        w.debug_a11y_tree_json().unwrap()
    });
    for expected in ["Rust, excluded", "Button", "TextInput", "query"] {
        assert!(tree.contains(expected), "{expected} missing from {tree}");
    }
}

#[gpui::test]
fn display_scale_keeps_logical_layout(cx: &mut TestAppContext) {
    let (view, ref mut cx) = cx.add_window_view(Surface::new);
    for scale in SCALES {
        view.update(cx, |s, cx| {
            s.measured = None;
            cx.notify();
        });
        cx.simulate_scale_factor_change(scale);
        cx.run_until_parked_with_frame();
        cx.update(|w, _| assert_eq!(w.scale_factor(), scale));
        view.read_with(cx, |s, _| {
            let m = s.measured.unwrap();
            assert_eq!(m.bounds.size.width, px(FIELD_WIDTH), "at {scale}");
            assert_eq!(m.ratio(), 1., "at {scale}");
        });
    }
}

struct KeyPaths {
    root: FocusHandle,
    panel: FocusHandle,
    sibling: FocusHandle,
    root_events: [usize; 2],
    panel_events: [usize; 2],
}

impl KeyPaths {
    fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            root: cx.focus_handle(),
            panel: cx.focus_handle(),
            sibling: cx.focus_handle(),
            root_events: [0; 2],
            panel_events: [0; 2],
        }
    }
}

impl Render for KeyPaths {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = div()
            .track_focus(&self.panel)
            .capture_key_down(cx.listener(|s, _, _, _| s.panel_events[0] += 1))
            .capture_key_up(cx.listener(|s, _, _, _| s.panel_events[1] += 1));
        div()
            .track_focus(&self.root)
            .size_full()
            .capture_key_down(cx.listener(|s, _, _, _| s.root_events[0] += 1))
            .capture_key_up(cx.listener(|s, _, _, _| s.root_events[1] += 1))
            .child(panel)
            .child(div().track_focus(&self.sibling))
    }
}

fn set_focus(handle: Option<&FocusHandle>, cx: &mut VisualTestContext) {
    cx.update(|w, cx| match handle {
        Some(handle) => w.focus(handle, cx),
        None => w.blur(cx),
    });
    cx.run_until_parked_with_frame();
}

/// Which mounted listeners see Space go down and up for each focus position.
#[gpui::test]
fn space_release_follows_the_focus_path(cx: &mut TestAppContext) {
    let (view, ref mut cx) = cx.add_window_view(KeyPaths::new);
    cx.run_until_parked_with_frame();
    let space = Keystroke::parse("space").unwrap();
    let [root, panel, sibling] =
        view.read_with(cx, |s, _| [&s.root, &s.panel, &s.sibling].map(Clone::clone));
    let (root, panel, sibling) = (Some(&root), Some(&panel), Some(&sibling));
    for (case, down, up, at_root, at_panel) in [
        ("root focused", root, root, [1, 1], [0, 0]),
        ("panel focused", panel, panel, [1, 1], [1, 1]),
        ("moved to sibling", panel, sibling, [1, 1], [1, 0]),
        // Without focus GPUI dispatches to its internal root, above every mounted element.
        ("focus lost while held", panel, None, [1, 0], [1, 0]),
        ("never focused", None, None, [0, 0], [0, 0]),
    ] {
        view.update(cx, |s, _| {
            s.root_events = [0; 2];
            s.panel_events = [0; 2];
        });
        set_focus(down, cx);
        cx.simulate_event(KeyDownEvent {
            keystroke: space.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        set_focus(up, cx);
        cx.simulate_event(KeyUpEvent {
            keystroke: space.clone(),
        });
        view.read_with(cx, |s, _| {
            assert_eq!(
                (s.root_events, s.panel_events),
                (at_root, at_panel),
                "{case}"
            );
        });
    }
}

#[gpui::test]
fn windows_keep_separate_escape_owners_and_input(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    let first = cx.add_window(Surface::new);
    let second = cx.add_window(Surface::new);
    cx.run_until_parked_with_frame();
    let state =
        |s: &Surface, cx: &gpui::App| (s.owner.is_open(), s.field.read(cx).text().to_owned());
    let mut front = VisualTestContext::from_window(second.into(), cx);
    front.simulate_input("two");
    front.simulate_keystrokes("escape");
    second
        .read_with(cx, |s, cx| assert_eq!(state(s, cx), (false, "two".into())))
        .unwrap();
    first
        .read_with(cx, |s, cx| {
            assert_eq!(state(s, cx), (true, String::new()));
            assert!(s.owner.is_top());
        })
        .unwrap();
    second.update(cx, |_, w, _| w.remove_window()).unwrap();
    cx.run_until_parked_with_frame();
    VisualTestContext::from_window(first.into(), cx).simulate_keystrokes("escape");
    first
        .read_with(cx, |s, _| assert!(!s.owner.is_open()))
        .unwrap();
}
