use super::{fields::*, *};

const SNIPPETS: [(&str, &str); 6] = [
    ("Digit", r"\d"),
    ("Space", r"\s"),
    ("One or more", "+"),
    ("Optional", "?"),
    ("Either", "|"),
    ("Range", "{4,6}"),
];

impl PatternWorkshop {
    pub(super) fn manual(&mut self, m: &Manual, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let body = self.field(BODY, &m.body, w, cx, |s, v| {
            s.session.change(|p| {
                if let Some(m) = &mut p.manual {
                    m.body = v
                }
            })
        });
        let pos = self.fields[BODY].read(cx).selection_utf16().start;
        let mut flags = row().children(
            [
                ('i', "Ignore case"),
                ('u', "Unicode"),
                ('m', "Multiline"),
                ('s', "Dot includes newlines"),
            ]
            .map(|(f, title)| {
                edit(
                    format!("{f} · {title}"),
                    m.flags.contains(f),
                    w,
                    cx,
                    move |s| s.toggle_flag(f),
                )
            }),
        );
        let mut seen = String::from("iums");
        for f in m.flags.chars() {
            if !seen.contains(f) {
                seen.push(f);
                flags = flags.child(edit(
                    format!("Remove flag {f}"),
                    NO_STATE,
                    w,
                    cx,
                    move |s| s.toggle_flag(f),
                ))
            }
        }
        stack()
            .child(body)
            .child(flags.child(action(
                "Use guided version",
                NO_STATE,
                !self.draft().pattern.parts.is_empty(),
                w,
                cx,
                |s, _, _| {
                    if let Err(e) = s.session.reload_guided() {
                        s.notice = e
                    } else {
                        s.fields.remove(BODY);
                    }
                },
            )))
            .child(hint(lesson(&m.body, pos), w, cx))
            .child(row().children(SNIPPETS.map(|(label, text)| {
                action(
                    format!("{label} {text}"),
                    NO_STATE,
                    true,
                    w,
                    cx,
                    move |s, w, cx| s.insert(BODY, text, w, cx),
                )
            })))
            .child(hint("JavaScript regex. Guided edits stay separate.", w, cx))
    }
    fn toggle_flag(&mut self, flag: char) {
        self.session.change(|p| {
            if let Some(m) = &mut p.manual {
                if m.flags.contains(flag) {
                    m.flags.retain(|c| c != flag)
                } else {
                    m.flags.push(flag)
                }
            }
        })
    }
}
fn lesson(body: &str, pos: usize) -> String {
    use std::sync::LazyLock;
    static PIECES: LazyLock<Expression> = LazyLock::new(|| {
        Expression::compile(
            r"\\[dDsSwW$]|\\p\{[LN]\}|\{\d+(?:,\d*)?\}|[+*?^$|.]|[\p{L}\p{N}]+",
            "u",
        )
        .unwrap()
    });
    let ranges = match_ranges(&PIECES, body, usize::MAX);
    let Some(r) = ranges
        .iter()
        .find(|r| r.contains(&pos))
        .or_else(|| ranges.iter().find(|r| r.end == pos))
    else {
        return "Click a symbol to explore it, or insert a piece below.".into();
    };
    let piece = &body[byte_offset(body, r.start).unwrap()..byte_offset(body, r.end).unwrap()];
    let text = match piece {
        r"\d" => "One digit from 0 to 9.",
        r"\D" => "A character other than a digit.",
        r"\s" => "A whitespace character.",
        r"\S" => "A character other than whitespace.",
        r"\$" => "A literal dollar sign.",
        r"\w" => "A word character like a letter, digit or underscore.",
        r"\W" => "A character outside the word character set.",
        r"\p{L}" => "A Unicode letter.",
        r"\p{N}" => "A Unicode number.",
        "+" => "Repeat one or more times.",
        "*" => "Repeat zero or more times.",
        "?" => "Make an item optional or shorten a repeat.",
        "|" => "Try the left side or the right side.",
        "^" => "Start of the message, or line in multiline mode.",
        "$" => "End of the message, or line in multiline mode.",
        "." => "One character except line breaks, unless enabled above.",
        _ if piece.starts_with('{') => "Braces set how many times the preceding item repeats.",
        _ => "Match this text directly.",
    };
    format!("{piece} · {text}")
}
