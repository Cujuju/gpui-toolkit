//! Public selection offsets use UTF-16. Reject cuts through surrogate pairs.
use crate::*;
use std::ops::Range;

fn offsets(parts: &[Block], len: impl Fn(&str) -> usize) -> Vec<Range<usize>> {
    let mut cursor = 0;
    parts
        .iter()
        .map(|p| {
            let start = cursor + len(&p.gap);
            cursor = start + len(&p.text);
            start..cursor
        })
        .collect()
}
pub fn spans(parts: &[Block]) -> Vec<Range<usize>> {
    offsets(parts, |s| s.encode_utf16().count())
}

pub fn byte_offset(text: &str, units: usize) -> Option<usize> {
    let mut used = 0;
    for (i, c) in text.char_indices() {
        if used == units {
            return Some(i);
        }
        used += c.len_utf16();
        if used > units {
            return None;
        }
    }
    (used == units).then_some(text.len())
}

fn fragment(out: &mut Vec<Block>, s: &str) -> usize {
    let raw = trim(s);
    if raw.is_empty() {
        return 0;
    }
    let gap = s.len() - s.trim_start_matches(space).len();
    out.push(Block {
        gap: s[..gap].into(),
        ..block(raw)
    });
    gap + raw.len()
}

fn slice(parts: &[Block], text: &str, range: Range<usize>) -> Vec<Block> {
    let mut out = vec![];
    let mut cursor = range.start;
    for (p, r) in parts.iter().zip(offsets(parts, str::len)) {
        let lo = range.start.max(r.start);
        let hi = range.end.min(r.end);
        if lo >= hi {
            continue;
        }
        let chunk = &text[lo..hi];
        let raw = trim(chunk);
        if raw.is_empty() {
            continue;
        }
        let start = hi - chunk.trim_start_matches(space).len();
        let mut item = if r == (lo..hi) { p.clone() } else { block(raw) };
        item.gap = text[cursor..start].into();
        out.push(item);
        cursor = start + raw.len();
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct Selection {
    pub parts: Vec<Block>,
    pub selected: usize,
}
pub fn make_choice(parts: &[Block], range: Range<usize>) -> Option<Selection> {
    let text = text_of(parts);
    let lo = byte_offset(&text, range.start)?;
    let hi = byte_offset(&text, range.end)?;
    let chunk = text.get(lo..hi)?;
    let raw = trim(chunk);
    if raw.is_empty() {
        return None;
    }
    let a = hi - chunk.trim_start_matches(space).len();
    let b = a + raw.len();
    let mut before = slice(parts, &text, 0..a);
    let mut item = offsets(parts, str::len)
        .iter()
        .position(|r| *r == (a..b))
        .map(|i| parts[i].clone())
        .unwrap_or_else(|| Block {
            gap: text[text_of(&before).len()..a].into(),
            ..block(raw)
        });
    item.kind = Kind::List;
    let selected = before.len();
    before.push(item);
    before.extend(slice(parts, &text, b..text.len()));
    Some(Selection {
        parts: before,
        selected,
    })
}

pub fn replace_text(parts: &[Block], text: &str) -> Vec<Block> {
    let old = text_of(parts);
    let left = old
        .chars()
        .zip(text.chars())
        .take_while(|(a, b)| a == b)
        .map(|(c, _)| c.len_utf8())
        .sum::<usize>();
    let right = old[left..]
        .chars()
        .rev()
        .zip(text[left..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(c, _)| c.len_utf8())
        .sum::<usize>();
    let mut out = vec![];
    let mut cursor = 0;
    for (p, r) in parts.iter().zip(offsets(parts, str::len)) {
        if p.plain() {
            continue;
        }
        let start = if r.end <= left {
            r.start
        } else if r.start >= old.len() - right {
            text.len() - (old.len() - r.start)
        } else {
            continue;
        };
        cursor += fragment(&mut out, &text[cursor..start]);
        out.push(Block {
            gap: text[cursor..start].into(),
            ..p.clone()
        });
        cursor = start + p.text.len();
    }
    fragment(&mut out, &text[cursor..]);
    out
}

pub fn split_words(parts: &[Block]) -> Vec<Block> {
    let mut out = vec![];
    for p in parts {
        if !p.plain() {
            out.push(p.clone());
            continue;
        }
        let text = format!("{}{}", p.gap, p.text);
        let mut rest = text.as_str();
        while !trim(rest).is_empty() {
            let word = rest.trim_start_matches(space);
            let end = word.find(space).unwrap_or(word.len());
            out.push(Block {
                gap: rest[..rest.len() - word.len()].into(),
                ..block(&word[..end])
            });
            rest = &word[end..];
        }
    }
    out
}

fn spacing(p: &mut Block, src: &Block) {
    p.gap.clone_from(&src.gap);
    p.link = src.link;
    p.distance = src.distance;
}
pub fn merge(parts: &[Block], i: usize) -> Option<Vec<Block>> {
    let mut out = parts.to_vec();
    let mut inner = vec![parts.get(i)?.clone(), parts.get(i + 1)?.clone()];
    inner[0].gap.clear();
    inner[0].link = None;
    let mut group = Block {
        kind: Kind::Group,
        ..block(&text_of(&inner))
    };
    group.inner = Some(inner);
    spacing(&mut group, &parts[i]);
    out.splice(i..=i + 1, [group]);
    Some(out)
}
pub fn ungroup(parts: &[Block], i: usize) -> Option<Vec<Block>> {
    let mut out = parts.to_vec();
    let group = parts.get(i)?;
    let mut inner = group.inner.clone()?;
    spacing(inner.first_mut()?, group);
    out.splice(i..=i, inner);
    Some(out)
}
pub fn reorder(parts: &[Block], from: usize, to: usize) -> Option<Vec<Block>> {
    if from >= parts.len() || to >= parts.len() {
        return None;
    }
    let mut out = parts.to_vec();
    let moved = out.remove(from);
    out.insert(to, moved);
    for (p, src) in out.iter_mut().zip(parts) {
        spacing(p, src)
    }
    Some(out)
}
pub fn split(parts: &[Block], i: usize, at: usize) -> Option<Vec<Block>> {
    let p = parts.get(i)?;
    let at = byte_offset(&p.text, at)?;
    let left = p.text[..at].trim_end_matches(space);
    let right = p.text[at..].trim_start_matches(space);
    if left.is_empty() || right.is_empty() {
        return None;
    }
    let mut first = block(left);
    spacing(&mut first, p);
    let mut second = block(right);
    second.gap = p.text[left.len()..p.text.len() - right.len()].into();
    let mut out = parts.to_vec();
    out.splice(i..=i, [first, second]);
    Some(out)
}

pub fn detect(parts: &[Block]) -> Option<Selection> {
    use Kind::*;
    const DETECTABLE: &[Kind] = &[
        Mention, Role, Channel, Timestamp, Emote, Invite, Email, Url, Uuid, Date, Time12, Time24,
        Ip, Version, Money, Percent, Thousands, Issue, Hashtag, Emoji, Decimal, Number,
    ];
    let mut out = vec![];
    let mut selected = None;
    for p in parts {
        if !p.plain() {
            out.push(p.clone());
            continue;
        }
        let text = format!("{}{}", p.gap, p.text);
        let mut cursor = 0;
        for (range, kind) in crate::expression::detected(&text, DETECTABLE) {
            cursor += fragment(&mut out, &text[cursor..range.start]);
            selected.get_or_insert(out.len());
            out.push(Block {
                gap: text[cursor..range.start].into(),
                kind,
                ..block(&text[range.clone()])
            });
            cursor = range.end;
        }
        fragment(&mut out, &text[cursor..]);
    }
    Some(Selection {
        parts: out,
        selected: selected?,
    })
}
