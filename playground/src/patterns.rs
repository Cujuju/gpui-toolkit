use crate::button;
use cujuju_ui::{
    hooks::FocusScrollExt,
    input::TextInput,
    patterns::{PatternBuilder, PatternWorkshop, WorkshopEvent, engine::TextMatch},
    theme::theme,
};
use gpui::{
    AnyView, App, Context, Entity, Focusable, Role, ScrollHandle, Window, div, prelude::*, px,
};

const NARROW: f32 = 340.;
const WIDE: f32 = 760.;
pub fn demo(w: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| Demo::new(w, cx)).into()
}

struct Demo {
    builder: Entity<PatternBuilder>,
    editor: Option<Entity<PatternWorkshop>>,
    sample: Entity<TextInput>,
    scroll: ScrollHandle,
    narrow: bool,
}
impl Demo {
    fn new(w: &mut Window, cx: &mut Context<Self>) -> Self {
        let builder = cx.new(|cx| PatternBuilder::new(TextMatch::default(), w, cx));
        cx.subscribe_in(&builder, w, |_, builder, change, w, cx| {
            builder.update(cx, |b, cx| b.set_value(change.0.clone(), w, cx));
            cx.notify()
        })
        .detach();
        let sample = cx.new(|cx| {
            TextInput::multiline("please tell us more", 2, cx).aria_label("Test the saved pattern")
        });
        cx.observe(&sample, |_, _, cx| cx.notify()).detach();
        let mut demo = Self {
            builder,
            editor: None,
            sample,
            scroll: ScrollHandle::new(),
            narrow: false,
        };
        demo.open(w, cx);
        demo
    }
    fn open(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let value = self.builder.read(cx).value().clone();
        let editor = cx.new(|cx| PatternWorkshop::new(&value, None, cx));
        cx.subscribe_in(&editor, w, |s, _, event, w, cx| {
            if let WorkshopEvent::Apply(saved) = event {
                s.builder
                    .update(cx, |b, cx| b.set_value((**saved).clone(), w, cx));
            }
            s.editor = None;
            w.focus(&s.sample.focus_handle(cx), cx);
            cx.notify()
        })
        .detach();
        w.focus(&editor.focus_handle(cx), cx);
        self.editor = Some(editor);
        cx.notify()
    }
    fn status(&self, cx: &App) -> String {
        let prepared = match self.builder.read(cx).prepared() {
            Ok(p) => p,
            Err(e) => return e,
        };
        let check = prepared.check(self.sample.read(cx).text());
        if let Some(reason) = check.reason {
            return reason;
        }
        if prepared.intent.is_some() {
            return "Local match · needs a meaning check".into();
        }
        check.alert.unwrap_or_else(|| "Matches".into())
    }
}
impl Render for Demo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(window, cx);
        let mut page = div()
            .size_full()
            .max_w(px(if self.narrow { NARROW } else { WIDE }))
            .p_3()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child("Pattern workshop")
                    .child(
                        button("narrow", "Narrow", t, self.narrow).on_click(cx.listener(
                            |s, _, _, cx| {
                                s.narrow = !s.narrow;
                                cx.notify()
                            },
                        )),
                    ),
            );
        if let Some(editor) = &self.editor {
            page = page.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .rounded_md()
                    .overflow_hidden()
                    .child(editor.clone()),
            );
        } else {
            page = page.child(
                div()
                    .id("saved-rule")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(self.builder.clone())
                            .child("Test the saved pattern")
                            .child(
                                div()
                                    .debug_selector(|| "saved-sample".into())
                                    .child(self.sample.clone()),
                            )
                            .child(
                                div()
                                    .id("saved-status")
                                    .role(Role::Status)
                                    .text_color(t.accent)
                                    .child(self.status(cx)),
                            )
                            .child(
                                button("open-inline", "Open inline editor", t, false)
                                    .on_click(cx.listener(|s, _, w, cx| s.open(w, cx))),
                            ),
                    )
                    .follow_focus(&self.scroll),
            );
        }
        page
    }
}

#[cfg(test)]
mod tests;
