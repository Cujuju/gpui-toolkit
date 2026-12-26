use super::*;
impl PatternBuilder {
    pub(super) fn dialog(
        &self,
        view: &Entity<PatternWorkshop>,
        w: &mut Window,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let size = w.viewport_size();
        let t = theme(cx);
        let focus = view.focus_handle(cx);
        let content = div()
            .id("pattern-dialog")
            .role(Role::Dialog)
            .aria_label("Build a pattern")
            .tab_group()
            .debug_selector(|| "pattern-dialog".into())
            .w_full()
            .max_w(px(DIALOG_WIDTH))
            .h_full()
            .rounded_lg()
            .overflow_hidden()
            .child(view.clone())
            .capture_key_down(move |e, w, cx| {
                if e.keystroke.key == "tab" {
                    let step = if e.keystroke.modifiers.shift {
                        Window::focus_prev
                    } else {
                        Window::focus_next
                    };
                    step(w, cx);
                    if !focus.contains_focused(w, cx) {
                        w.focus(&focus, cx);
                        step(w, cx)
                    }
                    if !focus.contains_focused(w, cx) {
                        w.focus(&focus, cx)
                    }
                    cx.stop_propagation();
                    w.prevent_default();
                }
            });
        gpui::deferred(
            gpui::anchored().position(Default::default()).child(
                div()
                    .w(size.width)
                    .h(size.height)
                    .occlude()
                    .flex()
                    .justify_center()
                    .p(px(DIALOG_INSET))
                    .bg(t.bg.opacity(0.84))
                    .child(content),
            ),
        )
    }
}
