use super::*;
use crate::{a11y::A11yDisabledExt, hooks::Reveal};
use gpui::{HighlightStyle, Rgba};
use std::ops::Range;

pub(super) fn row() -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap_1()
        .items_center()
        .min_w_0()
        .flex_shrink_0()
}
pub(super) fn stack() -> Div {
    div().flex().flex_col().gap_2().min_w_0().flex_shrink_0()
}
pub(super) fn title(text: impl Into<SharedString>) -> Div {
    div()
        .font_weight(FontWeight::SEMIBOLD)
        .text_sm()
        .child(text.into())
}
pub(super) fn hint(text: impl Into<SharedString>, window: &Window, cx: &App) -> Div {
    div().text_color(theme(window, cx).muted).child(text.into())
}
pub(super) fn error_text(text: &str, t: Theme) -> Stateful<Div> {
    div()
        .id(text.to_owned())
        .role(Role::Alert)
        .text_color(t.red)
        .child(text.to_owned())
}
pub(super) fn code(text: String, t: Theme) -> impl IntoElement {
    div()
        .id("full-source")
        .bg(t.surface)
        .rounded_md()
        .p_2()
        .overflow_x_scroll()
        .whitespace_nowrap()
        .child(text)
}

/// The state of a button that only acts.
pub(super) const NO_STATE: Option<bool> = None;

/// The look of a pressed button, which others can borrow without its state.
pub(super) fn highlight<E: Styled>(button: E, t: Theme) -> E {
    button
        .border_color(t.accent)
        .bg(t.surface_2)
        .text_color(t.accent)
}

/// `pressed` is the state of a button that has one.
pub(super) fn button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    pressed: impl Into<Option<bool>>,
    enabled: bool,
    t: Theme,
) -> Reveal<Stateful<Div>> {
    let pressed = pressed.into();
    let id = id.into();
    let label = label.into();
    div()
        .id(id.clone())
        .debug_selector(move || id.to_string())
        .role(Role::Button)
        .aria_label(label.clone())
        .when_some(pressed, |b, pressed| b.aria_toggled(pressed.into()))
        .report_disabled(!enabled)
        .min_w_0()
        .max_w_full()
        .rounded_md()
        .border_1()
        .border_color(t.border)
        .bg(t.surface)
        .text_color(t.text)
        .when(pressed == Some(true), |b| highlight(b, t))
        .px_2()
        .py_1()
        .text_xs()
        .when(enabled, |b| {
            b.focusable()
                .tab_stop(true)
                .cursor_pointer()
                .hover(move |style| style.bg(t.surface_2).text_color(t.text))
                .focus_visible(move |style| style.underline().border_color(t.accent))
        })
        .when(!enabled, |b| b.opacity(0.5))
        .child(div().truncate().child(label))
        .reveal_on_focus()
}
pub(super) fn action(
    label: impl Into<SharedString>,
    pressed: impl Into<Option<bool>>,
    enabled: bool,
    window: &Window,
    cx: &mut Context<PatternWorkshop>,
    apply: impl Fn(&mut PatternWorkshop, &mut Window, &mut Context<PatternWorkshop>) + 'static,
) -> Reveal<Stateful<Div>> {
    let label = label.into();
    button(label.clone(), label, pressed, enabled, theme(window, cx)).when(enabled, |b| {
        b.on_click(cx.listener(move |s, _, w, cx| {
            s.notice.clear();
            apply(s, w, cx);
            s.refresh(cx);
        }))
    })
}
pub(super) fn edit(
    label: impl Into<SharedString>,
    pressed: impl Into<Option<bool>>,
    window: &Window,
    cx: &mut Context<PatternWorkshop>,
    apply: impl Fn(&mut PatternWorkshop) + 'static,
) -> Reveal<Stateful<Div>> {
    action(label, pressed, true, window, cx, move |s, _, _| apply(s))
}

pub(super) fn marked(
    text: &str,
    ranges: impl IntoIterator<Item = (Range<usize>, Rgba)>,
) -> StyledText {
    let highlights = ranges.into_iter().filter_map(|(r, color)| {
        let range = byte_offset(text, r.start)?..byte_offset(text, r.end)?;
        (!range.is_empty()).then_some((
            range,
            HighlightStyle {
                color: Some(color.into()),
                background_color: Some(color.opacity(0.15).into()),
                ..Default::default()
            },
        ))
    });
    StyledText::new(text.to_owned()).with_highlights(highlights)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::a11y::test_probe::capture;
    use gpui::{Role, TestAppContext, Toggled};

    struct Buttons;

    impl Render for Buttons {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = theme(window, cx);
            div()
                .child(button("Undo", "Undo", NO_STATE, false, t))
                .child(button("Reset", "Reset", NO_STATE, true, t))
                .child(button("Guided", "Guided", true, true, t))
                .child(button("Manual", "Manual", false, true, t))
        }
    }

    #[gpui::test]
    fn buttons_report_only_the_states_they_have(cx: &mut TestAppContext) {
        let (_, ref mut cx) = cx.add_window_view(|_, _| Buttons);
        let (tree, nodes) = capture(cx);
        for (label, disabled, toggled) in [
            ("Undo", true, None),
            ("Reset", false, None),
            ("Guided", false, Some(Toggled::True)),
            ("Manual", false, Some(Toggled::False)),
        ] {
            let node = nodes
                .iter()
                .find(|node| node.label.as_deref() == Some(label))
                .unwrap_or_else(|| panic!("{label}: {tree}"));
            assert_eq!(node.role, Role::Button);
            assert_eq!(
                (node.disabled, node.toggled),
                (disabled, toggled),
                "{label}"
            );
        }
        // Windows offers no action for a button that reports itself as selected.
        assert!(!tree.contains("\"selected\""), "{tree}");
    }
}
