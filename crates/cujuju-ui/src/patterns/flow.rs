use super::{fields::*, *};
use gpui::{Rgba, rgb};

const TOKEN_WIDTH: f32 = 260.;
const BRIDGE_WIDTH: f32 = 5.;
struct DragBlock {
    owner: gpui::EntityId,
    index: usize,
}
struct DragLabel(String);
impl Render for DragLabel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(window, cx);
        div()
            .p_2()
            .rounded_md()
            .bg(t.surface_2)
            .text_color(t.text)
            .child(self.0.clone())
    }
}

pub(super) fn tone(b: &Block, i: usize, t: Theme) -> Rgba {
    let light = t.bg.r > t.text.r;
    match b.kind {
        Kind::Fixed if i > 0 && i.is_multiple_of(2) => {
            if light {
                rgb(0x526511)
            } else {
                rgb(0xb5d17a)
            }
        }
        Kind::Fixed => t.accent,
        Kind::List | Kind::Except | Kind::Group | Kind::Reuse => {
            if light {
                rgb(0x6637a5)
            } else {
                rgb(0xb79cff)
            }
        }
        Kind::Price | Kind::Number | Kind::Money | Kind::Percent => {
            if light {
                rgb(0x895400)
            } else {
                rgb(0xf0b34a)
            }
        }
        _ => t.green,
    }
}
impl PatternWorkshop {
    pub(super) fn guided(&mut self, d: &Draft, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let input = self.input(MESSAGE, &d.message, 2, w, cx, |s, text| {
            s.session.update(text);
            s.fields.retain(|&k, _| k == MESSAGE);
            s.library = false;
            s.cut = false;
            s.more = false;
            s.editing = None;
        });
        let mut range = input.read(cx).selection_utf16();
        let choice = if range.is_empty() {
            None
        } else {
            // The editor retains trailing whitespace outside the final block.
            let end = spans(&d.pattern.parts).last().map_or(0, |span| span.end);
            range.end = range.end.min(end);
            make_choice(&d.pattern.parts, range)
        };
        let active = !d.pattern.parts.is_empty();
        let presets = row()
            .child(hint("Try", w, cx))
            .children(TEMPLATES.iter().enumerate().map(|(i, &title)| {
                edit(title, d.demo == Some(i), w, cx, move |s| {
                    s.session.load(i);
                    s.reset_fields()
                })
            }));
        let controls = row()
            .child(edit_choice(choice, w, cx))
            .child(action("Split words", NO_STATE, active, w, cx, |s, _, _| {
                s.replace(split_words(&s.draft().pattern.parts), 0)
            }))
            .child(action("Auto-detect", NO_STATE, active, w, cx, |s, _, _| {
                if let Some(Selection { parts, selected }) = detect(&s.draft().pattern.parts) {
                    s.replace(parts, selected)
                } else {
                    s.notice =
                        "No new patterns detected. Highlight a phrase to make a block.".into()
                }
            }));
        let mut panel = stack()
            .child(presets)
            .child(hint(
                "Example message · Highlight a word or phrase, then choose Make block.",
                w,
                cx,
            ))
            .child(slot(MESSAGE, input))
            .child(controls);
        if active {
            let mut lane = div()
                .id("block-flow")
                .flex()
                .items_center()
                .gap_1()
                .overflow_x_scroll()
                .py_1();
            for (i, b) in d.pattern.parts.iter().enumerate() {
                if i > 0 {
                    let token = match b.connection() {
                        Link::Either => "⇄".into(),
                        Link::None => "·".into(),
                        _ => gap_source(b).unwrap_or_else(|_| "…".into()),
                    };
                    lane = lane.child(
                        edit(
                            token,
                            d.panel == Panel::Links && d.selected.max(1) == i,
                            w,
                            cx,
                            move |s| s.select(i, Panel::Links),
                        )
                        .id(("link", i))
                        .aria_label(format!("Edit connection before {}", b.text))
                        .flex_none(),
                    );
                }
                let t = theme(w, cx);
                let color = tone(b, i, t);
                let selected = d.selected == i;
                let hovered = self.hover == Some(i);
                let caption = if let Some(name) = b.name() {
                    format!("{} · {name}", b.kind.label())
                } else if b.repeat == Some(Repeat::Optional) {
                    format!("{} · optional", b.kind.label())
                } else {
                    b.kind.label().to_owned()
                };
                let source = block_source(b)
                    .map(|body| {
                        if b.repeat == Some(Repeat::Optional) {
                            format!("(?:{body})?")
                        } else {
                            body
                        }
                    })
                    .unwrap_or_else(|_| "…".into());
                let text = b.text.clone();
                let owner = cx.entity_id();
                let cell = stack()
                    .gap_0()
                    .items_center()
                    .flex_none()
                    .max_w(px(TOKEN_WIDTH))
                    .child(
                        edit(text.clone(), selected, w, cx, move |s| {
                            s.select(i, Panel::Block)
                        })
                        .when(hovered, |b| highlight(b, t))
                        .id(("piece", i))
                        .debug_selector(move || format!("piece-{i}"))
                        .flex()
                        .flex_col_reverse()
                        .items_center()
                        .text_color(color)
                        .child(div().truncate().text_color(t.muted).child(caption))
                        .on_drag(DragBlock { owner, index: i }, move |_, _, _, cx| {
                            cx.new(|_| DragLabel(text.clone()))
                        })
                        .on_drop(cx.listener(
                            move |s, drag: &DragBlock, _, cx| {
                                if drag.owner == cx.entity_id() && drag.index != i {
                                    s.move_to(drag.index, i);
                                    s.refresh(cx)
                                }
                            },
                        )),
                    )
                    .child(
                        div()
                            .h(px(BRIDGE_WIDTH))
                            .w_full()
                            .bg(color.opacity(if selected || hovered { 0.35 } else { 0.12 })),
                    )
                    .child(
                        edit(source, selected, w, cx, move |s| s.select(i, Panel::Block))
                            .when(hovered, |b| highlight(b, t))
                            .id(("token", i))
                            .text_color(color),
                    )
                    .id(("flow", i))
                    .on_hover(cx.listener(move |s, over: &bool, _, cx| {
                        s.hover = over.then_some(i);
                        cx.notify()
                    }));
                lane = lane.child(cell);
            }
            let mut mirror = div()
                .truncate()
                .text_color(theme(w, cx).muted)
                .child("Select a link to change spacing or order.");
            if let Some(i) = self.hover
                && let Some(b) = d.pattern.parts.get(i)
            {
                mirror = div().truncate().child(marked(
                    &d.message,
                    [(spans(&d.pattern.parts)[i].clone(), tone(b, i, theme(w, cx)))],
                ));
            }
            panel = panel.child(lane).child(mirror)
        }
        panel
    }
    pub(super) fn regex(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let re = self.results.re.as_ref();
        stack()
            .child(
                row()
                    .child(edit(
                        if self.full {
                            "Hide regex"
                        } else {
                            "Full regex"
                        },
                        self.full,
                        window,
                        cx,
                        |s| s.full = !s.full,
                    ))
                    .child(action(
                        "Copy regex",
                        NO_STATE,
                        re.is_some(),
                        window,
                        cx,
                        |s, _, cx| {
                            if let Some(re) = &s.results.re {
                                cx.write_clipboard(
                                    gpui::ClipboardKind::Standard,
                                    ClipboardItem::new_string(re.to_string()),
                                );
                                s.notice = "Regex copied.".into()
                            }
                        },
                    )),
            )
            .when(self.full, |p| {
                p.child(code(
                    re.map(ToString::to_string).unwrap_or_default(),
                    theme(window, cx),
                ))
            })
    }
}
fn edit_choice(
    choice: Option<Selection>,
    window: &Window,
    cx: &mut Context<PatternWorkshop>,
) -> crate::hooks::Reveal<Stateful<Div>> {
    action(
        "Make block",
        NO_STATE,
        choice.is_some(),
        window,
        cx,
        move |s, _, _| {
            if let Some(choice) = &choice {
                s.replace(choice.parts.clone(), choice.selected);
                s.next_focus = Some(ALTERNATIVE);
            }
        },
    )
}
