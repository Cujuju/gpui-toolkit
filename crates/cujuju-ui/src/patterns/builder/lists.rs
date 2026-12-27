use super::*;
const HEADINGS: [&str; 3] = ["Contains any of", "…and all of", "…and none of"];

impl PatternBuilder {
    pub(super) fn term_inputs(w: &mut Window, cx: &mut Context<Self>) -> [Entity<TextInput>; 3] {
        std::array::from_fn(|i| {
            let field = cx.new(|cx| TextInput::new("", cx).aria_label(HEADINGS[i]));
            cx.observe_in(&field, w, move |s, f, w, cx| {
                if f.read(cx).text().contains(',') {
                    s.commit_terms(i, w, cx)
                }
            })
            .detach();
            cx.on_blur(&field.focus_handle(cx), w, move |s, w, cx| {
                s.commit_terms(i, w, cx)
            })
            .detach();
            field
        })
    }
    pub(super) fn propose_spec(&self, spec: PatternSpec, cx: &mut Context<Self>) {
        self.propose(
            TextMatch {
                pattern: build_pattern(&spec).unwrap_or_default(),
                spec: Some(spec),
                workshop: None,
            },
            cx,
        )
    }
    fn edit_list(&self, i: usize, cx: &mut Context<Self>, edit: impl FnOnce(&mut Vec<String>)) {
        if let Some(mut spec) = self.value.spec.clone() {
            edit([&mut spec.any_of, &mut spec.all_of, &mut spec.none_of][i]);
            if Some(&spec) != self.value.spec.as_ref() {
                self.propose_spec(spec, cx)
            }
        }
    }
    fn commit_terms(&self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let input = self.terms[i].read(cx);
        if input.is_composing() || input.text().is_empty() {
            return;
        }
        let text = input.text().to_owned();
        self.edit_list(i, cx, |list| {
            for term in terms(&text) {
                if !list.iter().any(|s| s == term) {
                    list.push(term.into())
                }
            }
        });
        self.terms[i].update(cx, |input, cx| input.set_text("", w, cx));
    }
    pub(super) fn lists(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = theme(window, cx);
        let Some(spec) = self.value.spec.as_ref() else {
            return stack();
        };
        let mut panel = stack();
        for (i, list) in [&spec.any_of, &spec.all_of, &spec.none_of]
            .into_iter()
            .enumerate()
        {
            let chips = row().children(list.iter().enumerate().map(|(j, word)| {
                let word = word.clone();
                button(
                    format!("list-{i}-{j}"),
                    format!("{word}  ×"),
                    NO_STATE,
                    true,
                    t,
                )
                .aria_label(format!("Remove {word}"))
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.edit_list(i, cx, |list| list.retain(|v| v != &word))
                }))
            }));
            let field = fields::slot(HEADINGS[i], self.terms[i].clone())
                .capture_action(cx.listener(move |s, _: &crate::input::Backspace, _, cx| {
                    let input = s.terms[i].read(cx);
                    if input.text().is_empty() && !input.is_composing() {
                        s.edit_list(i, cx, |list| {
                            list.pop();
                        });
                        cx.stop_propagation()
                    }
                }))
                .capture_key_down(cx.listener(move |s, e: &KeyDownEvent, w, cx| {
                    if s.terms[i].read(cx).is_composing() {
                        return;
                    }
                    match e.keystroke.key.as_str() {
                        "enter" => s.commit_terms(i, w, cx),
                        _ => return,
                    }
                    w.prevent_default();
                    cx.stop_propagation()
                }));
            panel = panel
                .child(chips.child(hint(HEADINGS[i], window, cx)))
                .child(field);
        }
        panel = panel
            .child(
                row().children(
                    [
                        ("Whole words only", spec.whole_words),
                        ("Match case", spec.match_case),
                    ]
                    .map(|(label, active)| {
                        button(label, label, active, true, t).on_click(cx.listener(
                            move |s, _, _, cx| {
                                if let Some(mut spec) = s.value.spec.clone() {
                                    if label == "Match case" {
                                        spec.match_case = !active
                                    } else {
                                        spec.whole_words = !active
                                    }
                                    s.propose_spec(spec, cx);
                                }
                            },
                        ))
                    }),
                ),
            )
            .child(hint(
                "Enter or comma adds. * matches any run of letters or digits, ? matches one.",
                window,
                cx,
            ));
        if let Ok(pattern) = build_pattern(spec) {
            panel = panel.child(code(pattern, t)).child(
                row().child(
                    button("Edit as regex", "Edit as regex", NO_STATE, true, t)
                        .on_click(cx.listener(|s, _, w, cx| s.switch(Regex, w, cx))),
                ),
            );
        }
        panel
    }
}
