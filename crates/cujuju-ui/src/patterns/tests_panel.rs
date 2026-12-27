use super::{fields::EXAMPLE, flow::tone, *};
impl PatternWorkshop {
    fn sample(&self, text: &str, check: Option<&Check>, t: Theme) -> StyledText {
        let mut highlights = vec![];
        if let Some(hit) = check.and_then(|c| c.hit.as_ref()) {
            if let Some(paint) = self.results.paint.as_ref().and_then(|re| re.exec(text)) {
                for (i, b) in self.draft().pattern.parts.iter().enumerate() {
                    if let Some(range) = paint.indices.named_group(&format!("cpBlock{i}")) {
                        highlights.push((range, tone(b, i, t)))
                    }
                }
            }
            if highlights.is_empty() {
                highlights.push((hit.indices.range.clone(), t.accent))
            }
        }
        marked(text, highlights)
    }
    pub(super) fn tests(&mut self, d: &Draft, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let t = theme(w, cx);
        let examples = d.examples();
        let mut passed = 0;
        let mut rows = stack();
        for (i, (text, expected)) in examples.iter().enumerate() {
            let prepared = self.results.prepared.as_ref().ok();
            let check = prepared.map(|p| p.check(text));
            let pending = prepared.is_some_and(|p| p.intent.is_some())
                && check.as_ref().is_some_and(|c| c.reason.is_none());
            let ok = !pending
                && check
                    .as_ref()
                    .is_some_and(|c| c.reason.is_none() == *expected);
            if ok {
                passed += 1
            }
            let label = match &check {
                None => "—",
                Some(_) if pending => "Pending meaning",
                Some(c) => match c.reason.as_deref() {
                    None => "Matches",
                    Some("No match") => "Skipped",
                    Some(reason) => reason,
                },
            };
            let mut sample = row().child(
                edit(
                    if *expected {
                        "Should match"
                    } else {
                        "Should skip"
                    },
                    NO_STATE,
                    w,
                    cx,
                    move |s| s.session.edit_examples(|rows| rows[i].1 = !rows[i].1),
                )
                .id(("expected", i))
                .debug_selector(move || format!("expected-{i}")),
            );
            if self.editing == Some(i) {
                let input = self.input(EXAMPLE, text, 2, w, cx, move |s, v| {
                    s.session.edit_examples(|rows| {
                        if let Some(r) = rows.get_mut(i) {
                            r.0 = v
                        }
                    })
                });
                sample = sample.child(
                    div()
                        .flex_1()
                        .min_w(px(SAMPLE_WIDTH))
                        .child(self.commit_field(EXAMPLE, input, cx)),
                );
            } else {
                let label = format!("Edit example {}", i + 1);
                let content = if text.is_empty() {
                    StyledText::new("Enter a message…")
                } else {
                    self.sample(text, check.as_ref(), t)
                };
                sample = sample.child(
                    div()
                        .id(("example", i))
                        .debug_selector(move || format!("example-{i}"))
                        .role(Role::Button)
                        .aria_label(label)
                        .focusable()
                        .tab_stop(true)
                        .cursor_pointer()
                        .bg(t.surface)
                        .rounded_md()
                        .flex_1()
                        .min_w(px(SAMPLE_WIDTH))
                        .px_2()
                        .py_1()
                        .focus_visible(move |style| style.bg(t.surface_2).underline())
                        .child(content)
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.edit_example(i);
                            cx.notify()
                        }))
                        .reveal_on_focus(),
                );
            }
            rows = rows.child(
                sample
                    .child(
                        div()
                            .text_color(if ok { t.green } else { t.muted })
                            .child(label.to_owned()),
                    )
                    .child(
                        edit("×", NO_STATE, w, cx, move |s| {
                            s.editing = None;
                            s.fields.remove(EXAMPLE);
                            s.session.edit_examples(|rows| {
                                rows.remove(i);
                            })
                        })
                        .id(("remove-example", i))
                        .aria_label(format!("Remove example {}", i + 1))
                        .debug_selector(move || format!("remove-example-{i}")),
                    ),
            );
        }
        let summary = format!("{passed} of {} as expected", examples.len());
        stack()
            .child(
                row()
                    .justify_between()
                    .child(title("Test your rule"))
                    .child(
                        div()
                            .id("tester-status")
                            .role(Role::Status)
                            .debug_selector(move || format!("passed-{passed}"))
                            .child(summary),
                    ),
            )
            .child(rows)
            .child(row().child(edit("Add example", NO_STATE, w, cx, |s| {
                let i = s.draft().examples().len();
                s.session
                    .edit_examples(|rows| rows.push((String::new(), true)));
                s.edit_example(i);
                s.scroll.scroll_to_bottom()
            })))
    }
    fn edit_example(&mut self, i: usize) {
        self.fields.remove(EXAMPLE);
        self.editing = Some(i);
        self.next_focus = Some(EXAMPLE);
    }
}
const SAMPLE_WIDTH: f32 = 138.;
