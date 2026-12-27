use super::*;
pub(super) const ALTERNATIVE: &str = "Add word or phrase";
pub(super) const EXAMPLE: &str = "Example";
pub(super) const MESSAGE: &str = "Example message";
pub(super) const BODY: &str = "Regular expression";
pub(super) const TEMPLATE: &str = "Alert template";
pub(super) const SEARCH: &str = "Search match types";
pub(super) const CUT: &str = "Split position";

impl PatternWorkshop {
    pub(super) fn input(
        &mut self,
        label: &'static str,
        value: &str,
        rows: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
        change: impl Fn(&mut Self, String) + 'static,
    ) -> Entity<TextInput> {
        if let Some(field) = self.fields.get(label) {
            return field.clone();
        }
        let input = cx.new(|cx| {
            if rows > 1 {
                TextInput::multiline(value, rows, cx)
            } else {
                TextInput::new(value, cx)
            }
            .aria_label(label)
        });
        let mut previous = value.to_owned();
        cx.observe_in(&input, w, move |s, field, _, cx| {
            if s.fields.get(label) != Some(&field) {
                return;
            }
            let input = field.read(cx);
            if input.is_composing() {
                return;
            }
            let text = input.text();
            if previous != text {
                previous = text.into();
                s.notice.clear();
                change(s, previous.clone());
                s.refresh(cx);
            } else if matches!(label, MESSAGE | BODY) {
                cx.notify()
            }
        })
        .detach();
        if matches!(label, ALTERNATIVE | EXAMPLE) {
            let focus = input.focus_handle(cx);
            let id = input.entity_id();
            let blur = cx.on_blur(&focus, w, move |s, _, cx| {
                if s.fields.get(label).is_some_and(|f| f.entity_id() == id) {
                    s.finish(label, cx);
                }
            });
            cx.observe_release(&input, move |_, _, _| drop(blur))
                .detach();
        }
        self.fields.insert(label, input.clone());
        input
    }
    pub(super) fn field(
        &mut self,
        label: &'static str,
        value: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
        change: impl Fn(&mut Self, String) + 'static,
    ) -> Div {
        let lines = match label {
            BODY => 3,
            TEMPLATE | "Other patterns" => 2,
            _ => 1,
        };
        let input = self.input(label, value, lines, w, cx, change);
        stack()
            .gap_1()
            .child(hint(label, w, cx))
            .child(slot(label, input))
    }
    pub(super) fn number(
        &mut self,
        label: &'static str,
        value: Option<i32>,
        w: &mut Window,
        cx: &mut Context<Self>,
        change: impl Fn(&mut Block, Option<i32>) + 'static,
    ) -> Div {
        self.field(
            label,
            &value.map(|n| n.to_string()).unwrap_or_default(),
            w,
            cx,
            move |s, v| {
                let n = if v.is_empty() && matches!(label, "Digits" | "Maximum digits") {
                    None
                } else {
                    Some(v.parse().unwrap_or(-1))
                };
                s.patch(|p| change(p, n))
            },
        )
        .w(px(NUMBER_WIDTH))
    }
    pub(super) fn finish(&mut self, label: &'static str, cx: &mut Context<Self>) {
        if label == EXAMPLE {
            self.editing = None
        }
        if let Some(field) = self.fields.remove(label)
            && label == ALTERNATIVE
        {
            let word = field.read(cx).text().trim().to_owned();
            if !word.is_empty()
                && self
                    .draft()
                    .pattern
                    .parts
                    .get(self.draft().selected)
                    .is_some_and(|b| !b.words.contains(&word))
            {
                self.patch(|p| p.words.push(word));
            }
        }
        self.refresh(cx);
    }
    pub(super) fn commit_field(
        &self,
        label: &'static str,
        input: Entity<TextInput>,
        cx: &mut Context<Self>,
    ) -> Div {
        slot(label, input).capture_key_down(cx.listener(move |s, e: &KeyDownEvent, w, cx| {
            if e.keystroke.key == "enter"
                && !e.keystroke.modifiers.shift
                && s.fields
                    .get(label)
                    .is_some_and(|f| !f.read(cx).is_composing())
            {
                s.finish(label, cx);
                if label == ALTERNATIVE {
                    s.next_focus = Some(label)
                } else {
                    w.focus(&s.focus, cx)
                }
                w.prevent_default();
                cx.stop_propagation()
            }
        }))
    }
    pub(super) fn insert(
        &mut self,
        label: &str,
        text: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(field) = self.fields.get(label) {
            field.update(cx, |input, cx| input.insert(text, w, cx));
            w.focus(&field.focus_handle(cx), cx)
        }
    }
}
pub(super) const NUMBER_WIDTH: f32 = 124.;
pub(super) fn slot(label: &'static str, input: Entity<TextInput>) -> Div {
    div()
        .min_w_0()
        .w_full()
        .debug_selector(move || label.into())
        .child(input)
}
