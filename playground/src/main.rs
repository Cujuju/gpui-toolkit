use cujuju_ui::{TriState, TriStateSelection, tri_state_chip};
use gpui::{
    App, Bounds, Context, FocusHandle, FontWeight, KeyBinding, Role, Window, WindowBounds,
    WindowOptions, actions, div, prelude::*, px, rgb, size,
};

const BACKGROUND: u32 = 0x0f1115;
const SURFACE: u32 = 0x1a1f2e;
const BORDER: u32 = 0x2a2e37;
const TEXT: u32 = 0xe6e9ef;
const MUTED: u32 = 0xa6afc2;
const ACCENT: u32 = 0x4da3ff;
const FILTERS: [&str; 3] = ["Price", "Volume", "News"];
const DEMO_WIDTH: f32 = 620.;
const DEMO_HEIGHT: f32 = 360.;

actions!(playground, [Next, Previous, Quit]);

struct Playground {
    focus: FocusHandle,
    filters: TriStateSelection,
}

impl Playground {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut filters = TriStateSelection::default();
        filters.set("Volume", TriState::Included);
        filters.set("News", TriState::Excluded);
        Self { focus, filters }
    }
}

impl Render for Playground {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chips = FILTERS.map(|name| {
            tri_state_chip(
                name,
                name,
                self.filters.state(name),
                cx.listener(move |view, next, _, cx| {
                    view.filters.set(name, *next);
                    cx.notify();
                }),
            )
            .debug_selector(move || name.into())
        });
        let summary = |label: &str, keys: &[String]| {
            let values = if keys.is_empty() {
                "None".into()
            } else {
                keys.join(", ")
            };
            div()
                .flex()
                .gap_4()
                .child(div().w_20().text_color(rgb(MUTED)).child(label.to_owned()))
                .child(values)
        };

        div()
            .id("playground")
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &Next, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &Previous, window, cx| window.focus_prev(cx)))
            .on_action(cx.listener(|_, _: &Quit, _, cx| cx.quit()))
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_3()
            .p_8()
            .bg(rgb(BACKGROUND))
            .text_color(rgb(TEXT))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(ACCENT))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("CUJUJU   /   GPUI PLAYGROUND"),
            )
            .child(
                div()
                    .id("title")
                    .role(Role::Heading)
                    .text_2xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Tri-state filters"),
            )
            .child(
                div().text_sm().text_color(rgb(MUTED)).child(
                    "Click a filter or use Tab and Space to include, exclude, then clear it.",
                ),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_5()
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(BORDER))
                    .bg(rgb(SURFACE))
                    .text_sm()
                    .child(div().flex().flex_wrap().gap_3().children(chips))
                    .child(div().border_b_1().border_color(rgb(BORDER)))
                    .child(summary("Include", self.filters.included()))
                    .child(summary("Exclude", self.filters.excluded())),
            )
    }
}

fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("tab", Next, None),
        KeyBinding::new("shift-tab", Previous, None),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-q", Quit, None),
    ]);
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        bind_keys(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(DEMO_WIDTH), px(DEMO_HEIGHT)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |window, cx| {
                window.set_window_title("Cujuju GPUI Playground");
                cx.new(|cx| Playground::new(window, cx))
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn click_cycles_only_the_target(cx: &mut gpui::TestAppContext) {
        let (view, cx) = cx.add_window_view(Playground::new);
        cx.run_until_parked();
        for expected in [TriState::Included, TriState::Excluded, TriState::Unselected] {
            let bounds = cx.debug_bounds("Price").expect("Price is rendered");
            cx.simulate_click(bounds.center(), gpui::Modifiers::none());
            cx.run_until_parked();
            view.read_with(cx, |view, _| {
                assert_eq!(view.filters.state("Price"), expected);
                assert_eq!(view.filters.state("Volume"), TriState::Included);
                assert_eq!(view.filters.state("News"), TriState::Excluded);
            });
        }
    }

    #[gpui::test]
    fn tab_navigation_and_key_release_activate_one_chip(cx: &mut gpui::TestAppContext) {
        cx.update(bind_keys);
        let (view, cx) = cx.add_window_view(Playground::new);
        cx.run_until_parked();
        for (navigation, key, name, expected) in [
            ("tab", "space", "Price", TriState::Included),
            ("tab", "enter", "Volume", TriState::Excluded),
            ("shift-tab", "space", "Price", TriState::Excluded),
        ] {
            cx.simulate_keystrokes(navigation);
            cx.run_until_parked();
            let before = view.read_with(cx, |view, _| view.filters.clone());
            cx.simulate_keystrokes(key);
            view.read_with(cx, |view, _| assert_eq!(view.filters, before));
            let keystroke = gpui::Keystroke::parse(key).unwrap();
            cx.simulate_event(gpui::KeyUpEvent { keystroke });
            cx.run_until_parked();
            let mut after = before;
            after.set(name, expected);
            view.read_with(cx, |view, _| assert_eq!(view.filters, after));
        }
    }

    #[gpui::test]
    fn chip_click_does_not_activate_its_row(cx: &mut gpui::TestAppContext) {
        #[derive(Default)]
        struct Row {
            clicks: usize,
            state: TriState,
        }

        impl Render for Row {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                div()
                    .id("row")
                    .debug_selector(|| "row".into())
                    .flex()
                    .size_full()
                    .items_start()
                    .on_click(cx.listener(|row, _, _, _| row.clicks += 1))
                    .child(
                        tri_state_chip(
                            "chip",
                            "Price",
                            self.state,
                            cx.listener(|row, next, _, cx| {
                                row.state = *next;
                                cx.notify();
                            }),
                        )
                        .debug_selector(|| "chip".into()),
                    )
            }
        }
        let (view, cx) = cx.add_window_view(|_, _| Row::default());
        cx.run_until_parked();
        let chip = cx.debug_bounds("chip").unwrap();
        cx.simulate_click(chip.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        view.read_with(cx, |row, _| {
            assert_eq!(row.state, TriState::Included);
            assert_eq!(row.clicks, 0);
        });
        let row = cx.debug_bounds("row").unwrap();
        cx.simulate_click(row.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        view.read_with(cx, |row, _| assert_eq!(row.clicks, 1));
    }
}
