use super::{fields::*, *};

mod library;
impl PatternWorkshop {
    pub(super) fn patch(&mut self, edit: impl FnOnce(&mut Block)) {
        self.session.patch(self.draft().selected, edit);
        self.fields.remove(MESSAGE);
    }
    pub(super) fn replace(&mut self, parts: Vec<Block>, i: usize) {
        self.session.replace(parts, i);
        self.reset_fields();
    }
    fn choose(&mut self, kind: Kind) {
        let first = named(&self.draft().pattern.parts[..self.draft().selected])
            .first()
            .map(|n| n.to_string());
        self.patch(|p| {
            p.kind = kind;
            p.value = None;
            p.r#ref = if kind == Kind::Reuse { first } else { None };
        });
        self.reset_fields();
    }
    fn alternatives(&mut self, b: &Block, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let input = self.input(ALTERNATIVE, "", 1, w, cx, |_, _| {});
        let ready = !input.read(cx).text().trim().is_empty();
        let chips = row().children(b.words.iter().enumerate().map(|(i, word)| {
            let word = word.clone();
            edit(format!("{word}  ×"), NO_STATE, w, cx, move |s| {
                s.patch(|p| p.words.retain(|x| x != &word))
            })
            .id(("alternative", i))
            .aria_label(format!("Remove {}", b.words[i]))
        }));
        let label = if b.kind == Kind::List {
            "Allowed words or phrases"
        } else {
            "Excluded words or phrases"
        };
        stack()
            .gap_1()
            .child(hint(label, w, cx))
            .child(chips)
            .child(
                row()
                    .child(div().flex_1().min_w_0().child(self.commit_field(
                        ALTERNATIVE,
                        input,
                        cx,
                    )))
                    .child(action("Add", NO_STATE, ready, w, cx, |s, _, cx| {
                        s.finish(ALTERNATIVE, cx)
                    })),
            )
    }
    fn structure(&mut self, d: &Draft, b: &Block, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let i = d.selected;
        let len = d.pattern.parts.len();
        let mut tools = row()
            .child(title(format!("Match “{}” as", b.text)))
            .child(edit(
                format!("{} ▾", b.kind.label()),
                self.library,
                w,
                cx,
                |s| {
                    s.library = !s.library;
                    s.fields.remove(SEARCH);
                    if s.library {
                        s.next_focus = Some(SEARCH)
                    }
                },
            ));
        if b.inner.is_some() {
            tools = tools.child(edit("Ungroup", NO_STATE, w, cx, move |s| {
                if let Some(parts) = ungroup(&s.draft().pattern.parts, i) {
                    s.replace(parts, i)
                }
            }));
        } else {
            tools = tools.child(action(
                "Split",
                self.cut,
                b.text.chars().count() > 1,
                w,
                cx,
                |s, _, _| {
                    s.fields.remove(CUT);
                    s.cut = !s.cut;
                    if s.cut {
                        s.next_focus = Some(CUT)
                    }
                },
            ))
        }
        if len > 1 {
            let join = i.min(len - 2);
            tools = tools
                .child(edit(
                    if i == join {
                        "Merge right"
                    } else {
                        "Merge left"
                    },
                    NO_STATE,
                    w,
                    cx,
                    move |s| s.join(join),
                ))
                .child(action(
                    "Move left",
                    NO_STATE,
                    i > 0,
                    w,
                    cx,
                    move |s, _, _| s.move_to(i, i - 1),
                ))
                .child(action(
                    "Move right",
                    NO_STATE,
                    i + 1 < len,
                    w,
                    cx,
                    move |s, _, _| s.move_to(i, i + 1),
                ));
        }
        let mut panel = stack().child(tools);
        if self.library {
            panel = panel.child(self.library(b, w, cx))
        }
        if self.cut {
            let text = b.text.clone();
            let rows = if text.contains('\n') { 2 } else { 1 };
            let position = self
                .fields
                .entry(CUT)
                .or_insert_with(|| {
                    cx.new(|cx| TextInput::selection_only(&text, rows, cx).aria_label(CUT))
                })
                .clone();
            panel = panel
                .child(hint("Place the cursor where the text should split.", w, cx))
                .child(slot(CUT, position.clone()))
                .child(action(
                    "Split here",
                    NO_STATE,
                    true,
                    w,
                    cx,
                    move |s, _, cx| {
                        let field = position.read(cx);
                        if field.text() == text
                            && let Some(parts) =
                                split(&s.draft().pattern.parts, i, field.selection_utf16().start)
                        {
                            s.replace(parts, i + 1)
                        } else {
                            s.notice = "Choose a point inside the original text.".into()
                        }
                    },
                ));
        }
        panel
    }
    pub(super) fn join(&mut self, i: usize) {
        if let Some(parts) = merge(&self.draft().pattern.parts, i) {
            self.replace(parts, i)
        }
    }
    pub(super) fn move_to(&mut self, from: usize, to: usize) {
        self.session.move_to(from, to);
        self.reset_fields()
    }
    pub(super) fn block_panel(&mut self, d: &Draft, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(b) = d.pattern.parts.get(d.selected) else {
            return stack();
        };
        let mut panel = self.structure(d, b, w, cx);
        panel = match b.kind {
            Kind::Fixed => panel.child(edit(
                "Add alternative words or phrases",
                NO_STATE,
                w,
                cx,
                |s| {
                    s.choose(Kind::List);
                    s.next_focus = Some(ALTERNATIVE)
                },
            )),
            Kind::List | Kind::Except => panel.child(self.alternatives(b, w, cx)),
            Kind::Number => panel.child(
                row()
                    .child(self.number("Digits", b.size, w, cx, |b, n| b.size = n))
                    .child(self.number("Maximum digits", b.size_max, w, cx, |b, n| b.size_max = n)),
            ),
            Kind::Letters => panel.child(
                row()
                    .child(self.number(
                        "Minimum letters",
                        b.min.or(Some(LETTERS.0)),
                        w,
                        cx,
                        |b, n| b.min = n,
                    ))
                    .child(self.number(
                        "Maximum letters",
                        b.max.or(Some(LETTERS.1)),
                        w,
                        cx,
                        |b, n| b.max = n,
                    )),
            ),
            Kind::Starts | Kind::Ends | Kind::Contains | Kind::Chars => {
                let chars = b.kind == Kind::Chars;
                panel.child(
                    self.field(
                        if chars { "Allowed set" } else { "Text to find" },
                        b.value
                            .as_deref()
                            .unwrap_or(if chars { CUSTOM_SET } else { &b.text }),
                        w,
                        cx,
                        |s, v| s.patch(|b| b.value = Some(v)),
                    ),
                )
            }
            Kind::Reuse => {
                let names = named(&d.pattern.parts[..d.selected]);
                if names.is_empty() {
                    panel.child(hint("Name an earlier block in Captures first.", w, cx))
                } else {
                    panel.child(row().child("Use capture").children(
                        names.into_iter().enumerate().map(|(i, n)| {
                            let name = n.to_owned();
                            edit(
                                name.clone(),
                                b.r#ref.as_deref() == Some(n),
                                w,
                                cx,
                                move |s| s.patch(|b| b.r#ref = Some(name.clone())),
                            )
                            .id(("reuse", i))
                        }),
                    ))
                }
            }
            _ => panel,
        };
        let mut options = row().child("Repeat").children(
            [
                ("Once", Repeat::Once),
                ("Optional", Repeat::Optional),
                ("Range", Repeat::Many),
            ]
            .map(|(label, r)| {
                edit(
                    label,
                    b.repeat.unwrap_or(Repeat::Once) == r,
                    w,
                    cx,
                    move |s| s.patch(|b| b.repeat = Some(r)),
                )
            }),
        );
        if b.repeat == Some(Repeat::Many) {
            options = options
                .child(self.number(
                    "Minimum repeats",
                    b.from.or(Some(REPETITIONS.0)),
                    w,
                    cx,
                    |b, n| b.from = n,
                ))
                .child(self.number(
                    "Maximum repeats",
                    b.to.or(Some(REPETITIONS.1)),
                    w,
                    cx,
                    |b, n| b.to = n,
                ));
        }
        options = options.child(edit("Whole words", b.edge == Some(true), w, cx, |s| {
            s.patch(|b| b.edge = Some(b.edge != Some(true)))
        }));
        if b.kind.supports_lazy() || b.repeat == Some(Repeat::Many) {
            options = options.child(edit("Shortest first", b.lazy == Some(true), w, cx, |s| {
                s.patch(|b| b.lazy = Some(b.lazy != Some(true)))
            }));
        }
        panel = panel.child(options.child(edit(
            "Lookarounds",
            self.more || b.context.is_some(),
            w,
            cx,
            |s| s.more = !s.more,
        )));
        if self.more || b.context.is_some() {
            use Lookaround::*;
            panel = panel.child(
                row().children(
                    [
                        ("No restriction", None),
                        ("Must follow", Some(After)),
                        ("Must not follow", Some(NotAfter)),
                        ("Must precede", Some(Before)),
                        ("Must not precede", Some(NotBefore)),
                    ]
                    .map(|(label, context)| {
                        edit(label, b.context == context, w, cx, move |s| {
                            s.patch(|b| b.context = context)
                        })
                    }),
                ),
            );
            if b.context.is_some() {
                panel = panel.child(self.field(
                    "Context text",
                    b.guard.as_deref().unwrap_or_default(),
                    w,
                    cx,
                    |s, v| s.patch(|b| b.guard = Some(v)),
                ))
            }
        }
        let lesson = if b.kind == Kind::List {
            format!("{} · {}", b.words.join("|"), b.kind.hint())
        } else {
            b.kind.hint().into()
        };
        panel.child(hint(lesson, w, cx))
    }
}
