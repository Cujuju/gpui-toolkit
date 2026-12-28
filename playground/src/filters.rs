use cujuju_ui::{
    TriState, TriStateSelection, controls::ChipIndicator, hooks::FocusScrollExt, theme::theme,
    tri_state_chip,
};
use gpui::{AnyView, App, Context, FocusHandle, ScrollHandle, Window, div, prelude::*};

pub fn demo(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| Playground::new(window, cx)).into()
}
const FILTERS: [&str; 3] = ["Price", "Volume", "News"];
struct Playground {
    focus: FocusHandle,
    scroll: ScrollHandle,
    filters: TriStateSelection,
}

impl Playground {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut filters = TriStateSelection::default();
        filters.set("Volume", TriState::Included);
        filters.set("News", TriState::Excluded);
        let scroll = crate::page_scroll(cx);
        Self {
            focus,
            scroll,
            filters,
        }
    }
}

impl Render for Playground {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(window, cx);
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
            .indicator(ChipIndicator::Glyph)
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
                .child(div().w_20().text_color(t.muted).child(label.to_owned()))
                .child(values)
        };

        div()
            .id("playground")
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &crate::Next, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &crate::Previous, window, cx| window.focus_prev(cx)))
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .gap_3()
            .p_8()
            .bg(t.bg)
            .text_color(t.text)
            .child(crate::heading("Tri-state filters"))
            .child(
                div().text_sm().text_color(t.muted).child(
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
                    .border_color(t.border)
                    .bg(t.surface)
                    .text_color(t.text)
                    .text_sm()
                    .child(div().flex().flex_wrap().gap_3().children(chips))
                    .child(div().border_b_1().border_color(t.border))
                    .child(summary("Include", self.filters.included()))
                    .child(summary("Exclude", self.filters.excluded())),
            )
            .follow_focus(&self.scroll)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn click_cycles_only_the_target(cx: &mut gpui::TestAppContext) {
        let (view, ref mut cx) = cx.add_window_view(Playground::new);
        cx.run_until_parked_with_frame();
        for expected in [TriState::Included, TriState::Excluded, TriState::Unselected] {
            let bounds = cx.debug_bounds("Price").expect("Price is rendered");
            cx.simulate_click(bounds.center(), gpui::Modifiers::none());
            cx.run_until_parked_with_frame();
            view.read_with(cx, |view, _| {
                assert_eq!(view.filters.state("Price"), expected);
                assert_eq!(view.filters.state("Volume"), TriState::Included);
                assert_eq!(view.filters.state("News"), TriState::Excluded);
            });
        }
    }

    #[gpui::test]
    fn tab_navigation_and_key_release_activate_one_chip(cx: &mut gpui::TestAppContext) {
        cx.update(crate::bind_keys);
        let (view, ref mut cx) = cx.add_window_view(Playground::new);
        cx.run_until_parked_with_frame();
        for (navigation, key, name, expected) in [
            ("tab", "space", "Price", TriState::Included),
            ("tab", "enter", "Volume", TriState::Excluded),
            ("shift-tab", "space", "Price", TriState::Excluded),
        ] {
            cx.simulate_keystrokes(navigation);
            cx.run_until_parked_with_frame();
            let before = view.read_with(cx, |view, _| view.filters.clone());
            let keystroke = gpui::Keystroke::parse(key).unwrap();
            cx.simulate_event(gpui::KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: false,
                prefer_character_input: false,
            });
            view.read_with(cx, |view, _| assert_eq!(view.filters, before));
            cx.simulate_event(gpui::KeyUpEvent { keystroke });
            cx.run_until_parked_with_frame();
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
        let (view, ref mut cx) = cx.add_window_view(|_, _| Row::default());
        cx.run_until_parked_with_frame();
        let chip = cx.debug_bounds("chip").unwrap();
        cx.simulate_click(chip.center(), gpui::Modifiers::none());
        cx.run_until_parked_with_frame();
        view.read_with(cx, |row, _| {
            assert_eq!(row.state, TriState::Included);
            assert_eq!(row.clicks, 0);
        });
        let row = cx.debug_bounds("row").unwrap();
        cx.simulate_click(row.center(), gpui::Modifiers::none());
        cx.run_until_parked_with_frame();
        view.read_with(cx, |row, _| assert_eq!(row.clicks, 1));
    }
}
