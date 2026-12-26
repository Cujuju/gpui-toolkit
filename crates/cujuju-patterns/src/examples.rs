use crate::*;
use serde::{Deserialize, Serialize};

pub type Example = (String, bool);
pub const TEMPLATES: [&str; 6] = [
    "Word choices",
    "Restock alert",
    "Discord invite",
    "Nearby words",
    "Repeated text",
    "Upcoming date",
];
pub const MAX_SUGGESTIONS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Panel {
    Block,
    Links,
    Message,
    Captures,
    Filters,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub pattern: Workshop,
    pub examples: Vec<Example>,
    pub panel: Panel,
    pub selected: usize,
}
fn next(text: &str, kind: Kind) -> Block {
    Block {
        kind,
        gap: " ".into(),
        ..block(text)
    }
}
fn capture(mut p: Block, name: &str) -> Block {
    p.cap = Some(name.into());
    p
}
pub fn preset(index: usize) -> Preset {
    preset_at(index, now_ms())
}
pub fn preset_at(index: usize, now: i64) -> Preset {
    let mut s = Workshop::default();
    let mut panel = Panel::Block;
    let mut selected = 1;
    let examples = match index {
        1 => {
            s.parts = vec![
                capture(block("Orbit 65"), "product"),
                next("restock", Kind::Fixed),
                capture(next("$129.99", Kind::Price), "price"),
                capture(next("keys.shop", Kind::Domain), "website"),
            ];
            s.filter = Filter::Below;
            s.field = "price".into();
            s.template = "{product} is back at {price}. Shop at {website}.".into();
            s.exclude = "sold out".into();
            panel = Panel::Captures;
            selected = 2;
            vec![
                ("Orbit 65 restock $129.99 keys.shop".into(), true),
                ("Orbit 65 restock $189 keys.shop".into(), false),
                ("Orbit 65 restock $95 keys.shop sold out".into(), false),
            ]
        }
        2 => {
            s.parts = vec![
                block("Join"),
                capture(next("discord.gg/orbit", Kind::Invite), "invite"),
            ];
            s.template = "New invitation · {invite}".into();
            vec![
                ("Join discord.gg/orbit".into(), true),
                ("Join https://discord.com/invite/abc".into(), true),
                ("Join example.com".into(), false),
            ]
        }
        3 => {
            s.parts = vec![
                block("Orbit"),
                Block {
                    link: Some(Link::Near),
                    distance: Some(NEAR_WORDS),
                    ..next("restock", Kind::Fixed)
                },
            ];
            s.whole = true;
            panel = Panel::Links;
            vec![
                ("Orbit restock".into(), true),
                ("Orbit 65 has a restock".into(), true),
                ("Orbit might have a new restock".into(), false),
            ]
        }
        4 => {
            s.parts = vec![
                Block {
                    kind: Kind::Word,
                    ..capture(block("hello"), "word")
                },
                Block {
                    r#ref: Some("word".into()),
                    ..next("hello", Kind::Reuse)
                },
            ];
            s.whole = true;
            s.template = "Repeated word · {word}".into();
            vec![
                ("hello hello".into(), true),
                ("the the".into(), true),
                ("hello there".into(), false),
            ]
        }
        5 => {
            let launch = local_day(3, now).unwrap_or_default();
            s.parts = vec![block("Launch"), capture(next(&launch, Kind::Date), "date")];
            s.filter = Filter::Date;
            s.field = "date".into();
            s.template = "Launch scheduled for {date}".into();
            panel = Panel::Filters;
            [(3, true), (11, false), (-1, false)]
                .map(|(offset, yes)| {
                    (
                        format!("Launch {}", local_day(offset, now).unwrap_or_default()),
                        yes,
                    )
                })
                .into()
        }
        _ => {
            s.parts = vec![
                block("please tell"),
                Block {
                    words: vec!["me".into(), "us".into()],
                    ..next("me", Kind::List)
                },
                next("more", Kind::Fixed),
            ];
            vec![
                ("please tell me more".into(), true),
                ("please tell us more".into(), true),
                ("please tell them more".into(), false),
            ]
        }
    };
    Preset {
        pattern: s,
        examples,
        panel,
        selected,
    }
}
pub fn suggestions(parts: &[Block]) -> Vec<Example> {
    if parts.is_empty() {
        return vec![];
    }
    let mut examples = vec![(text_of(parts), true)];
    for (i, p) in parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.kind == Kind::List)
    {
        for word in p.words.iter().filter(|w| **w != p.text) {
            let sample = parts
                .iter()
                .enumerate()
                .flat_map(|(j, b)| [b.gap.as_str(), if i == j { word } else { &b.text }])
                .collect();
            examples.push((sample, true));
            if examples.len() == MAX_SUGGESTIONS {
                return examples;
            }
        }
    }
    examples
}
