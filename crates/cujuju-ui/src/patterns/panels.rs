use super::{fields::*, *};
impl PatternWorkshop {
    pub(super) fn connections(&mut self, d: &Draft, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let i = d.selected.max(1);
        let Some(item) = d.pattern.parts.get(i) else {
            return stack().child("Highlight another phrase or split your block first.");
        };
        let link = item.connection();
        let pairs = d.pattern.parts.windows(2).enumerate().map(|(j, pair)| {
            edit(
                format!("{} → {}", pair[0].text, pair[1].text),
                j + 1 == i,
                w,
                cx,
                move |s| s.select(j + 1, Panel::Links),
            )
            .id(("pair", j))
        });
        let mut panel = stack()
            .child(row().child(title("Between blocks")).children(pairs))
            .child(row().children(Link::ALL.iter().map(|&l| {
                edit(l.label(), l == link, w, cx, move |s| {
                    s.session.patch(i, |p| p.link = Some(l))
                })
            })));
        if link == Link::Near {
            panel = panel.child(
                self.field(
                    "Max words",
                    &item.distance.unwrap_or(NEAR_WORDS).to_string(),
                    w,
                    cx,
                    move |s, v| {
                        s.session
                            .patch(i, |p| p.distance = Some(v.parse().unwrap_or(-1)))
                    },
                )
                .w(px(NUMBER_WIDTH)),
            );
        }
        panel.child(
            row()
                .child(edit("Merge this pair", NO_STATE, w, cx, move |s| {
                    s.join(i - 1)
                }))
                .child(hint(link.hint(), w, cx)),
        )
    }
    pub(super) fn message(&mut self, s: &Workshop, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let guidance =
            "Separate phrases with commas. Put each extra regex on its own line without slashes.";
        stack()
            .child(title("Match the message"))
            .child(
                row()
                    .children(
                        [
                            ("Anywhere", Scope::Any),
                            ("Starts with", Scope::Start),
                            ("Ends with", Scope::End),
                            ("Entire message", Scope::Full),
                        ]
                        .map(|(label, scope)| {
                            edit(label, s.scope == scope, w, cx, move |v| {
                                v.session.change(|p| p.scope = scope)
                            })
                        }),
                    )
                    .child(edit("Whole words only", s.whole, w, cx, |v| {
                        v.session.change(|p| p.whole = !p.whole)
                    })),
            )
            .child(self.field("Must also contain", &s.require, w, cx, |v, t| {
                v.session.change(|p| p.require = t)
            }))
            .child(
                self.field("Skip if it contains", &s.exclude, w, cx, |v, t| {
                    v.session.change(|p| p.exclude = t)
                }),
            )
            .child(row().child("Combine patterns").children(
                [("Require all", Combine::All), ("Accept any", Combine::Any)].map(
                    |(label, combine)| {
                        edit(label, s.combine == combine, w, cx, move |v| {
                            v.session.change(|p| p.combine = combine)
                        })
                    },
                ),
            ))
            .child(self.field("Other patterns", &s.other, w, cx, |v, t| {
                v.session.change(|p| p.other = t)
            }))
            .child(hint(guidance, w, cx))
    }
    pub(super) fn captures(&mut self, d: &Draft, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut panel = stack();
        let s = &d.pattern;
        if s.manual.is_none()
            && let Some(part) = s.parts.get(d.selected)
        {
            panel = panel
                .child(row().child(title("Remember a value")).children(
                    s.parts.iter().enumerate().map(|(i, p)| {
                        edit(p.text.clone(), i == d.selected, w, cx, move |s| {
                            s.select(i, Panel::Captures)
                        })
                        .id(("capture", i))
                    }),
                ))
                .child(self.field(
                    "Capture name",
                    part.name().unwrap_or_default(),
                    w,
                    cx,
                    |s, t| {
                        s.patch(|p| {
                            p.cap = Some(t);
                            p.anon = Some(false)
                        })
                    },
                ));
            if part.name().is_none() {
                panel = panel.child(row().child(edit(
                    "Numbered capture",
                    part.anon == Some(true),
                    w,
                    cx,
                    |s| s.patch(|p| p.anon = Some(p.anon != Some(true))),
                )));
            } else {
                panel = panel.child(row().child(edit("Remove name", NO_STATE, w, cx, |s| {
                    s.patch(|p| p.cap = None);
                    s.fields.remove("Capture name");
                })));
            }
        }
        let mut keys = self.results.names();
        if let Some(re) = &self.results.re {
            keys.extend(re.captures.numbers.clone())
        }
        if !keys.iter().any(|k| k == "match") {
            keys.push("match".into())
        }
        panel = panel
            .child(row().children(keys.into_iter().map(|k| {
                let token = format!("{{{k}}}");
                action(token.clone(), NO_STATE, true, w, cx, move |s, w, cx| {
                    s.insert(TEMPLATE, &token, w, cx)
                })
            })))
            .child(self.field(TEMPLATE, &s.template, w, cx, |v, t| {
                v.session.change(|p| p.template = t)
            }));
        if !s.template.is_empty() {
            let preview = self.results.prepared.as_ref().ok().and_then(|p| {
                d.examples()
                    .iter()
                    .find_map(|(t, _)| p.check(t).alert.filter(|a| !a.is_empty()))
            });
            panel = panel.child(div().text_color(theme(w, cx).accent).child(format!(
                "Alert preview · {}",
                preview.as_deref().unwrap_or("Add a matching test message.")
            )));
        }
        panel.child(hint("A named group saves what it matches. Same as earlier reuses it. Insert a capture with braces.", w, cx))
    }
    pub(super) fn filters(&mut self, s: &Workshop, w: &mut Window, cx: &mut Context<Self>) -> Div {
        use Filter::*;
        let mut panel = stack().child(title("After the regex matches")).child(
            row().children(
                [
                    ("No additional filter", Off),
                    ("Number below", Below),
                    ("Number above", Above),
                    ("Date within", Date),
                    ("Similar spelling", Fuzzy),
                    ("Similar meaning", Meaning),
                ]
                .map(|(label, f)| {
                    edit(label, s.filter == f, w, cx, move |s| {
                        s.session.change(|p| p.filter = f)
                    })
                }),
            ),
        );
        if matches!(s.filter, Below | Above | Date) {
            panel = panel.child(
                row()
                    .child("Filter value")
                    .child(edit(
                        "First value in message",
                        s.field.is_empty(),
                        w,
                        cx,
                        |v| v.session.change(|p| p.field.clear()),
                    ))
                    .children(
                        self.results
                            .names()
                            .into_iter()
                            .enumerate()
                            .map(|(i, name)| {
                                edit(name.clone(), s.field == name, w, cx, move |v| {
                                    v.session.change(|p| p.field = name.clone())
                                })
                                .id(("field", i))
                            }),
                    ),
            );
        }
        panel = match s.filter {
            Below | Above => panel
                .child(self.field(
                    "Threshold",
                    &s.amount.map(|n| n.to_string()).unwrap_or_default(),
                    w,
                    cx,
                    |s, v| {
                        s.session
                            .change(|p| p.amount = v.parse::<f64>().ok().filter(|n| n.is_finite()))
                    },
                ))
                .child(hint(
                    "The number must be strictly above or below the threshold.",
                    w,
                    cx,
                )),
            Date => panel
                .child(self.field(
                    "Days",
                    &s.days.map(|n| n.to_string()).unwrap_or_default(),
                    w,
                    cx,
                    |s, v| s.session.change(|p| p.days = v.parse().ok()),
                ))
                .child(hint(
                    "Use an ISO date like 2026-12-16. Includes today.",
                    w,
                    cx,
                )),
            Fuzzy => panel
                .child(self.field("Target word", &s.term, w, cx, |s, v| {
                    s.session.change(|p| p.term = v)
                }))
                .child(
                    row().children(
                        ["1 edit", "2 edits", "3 edits"]
                            .into_iter()
                            .enumerate()
                            .map(|(i, label)| {
                                edit(label, s.distance == i + 1, w, cx, move |s| {
                                    s.session.change(|p| p.distance = i + 1)
                                })
                            }),
                    ),
                )
                .child(hint(
                    "An edit adds, removes or replaces one character in a word.",
                    w,
                    cx,
                )),
            Meaning => panel
                .child(self.field("Meaning", &s.intent, w, cx, |s, v| {
                    s.session.change(|p| p.intent = v)
                }))
                .child(hint(
                    self.host
                        .meaning_hint
                        .clone()
                        .unwrap_or_else(|| "Your app checks meaning after a local match.".into()),
                    w,
                    cx,
                )),
            Off => panel,
        };
        panel.child(hint("Copy regex leaves out filters and templates.", w, cx))
    }
}
