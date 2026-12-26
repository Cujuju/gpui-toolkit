use crate::{
    keywords::{LEFT, RIGHT, WORD, literal},
    *,
};

pub const MAX_LENGTH: i32 = 1000;
pub const MAX_REPEAT: i32 = 20;
pub const NEAR_WORDS: i32 = 3;
pub const LETTERS: (i32, i32) = (3, 8);
pub const REPETITIONS: (i32, i32) = (2, 5);
pub const CUSTOM_SET: &str = "a-zA-Z0-9-";

fn count(value: i32, min: i32, max: i32) -> Result<i32> {
    if (min..=max).contains(&value) {
        Ok(value)
    } else {
        Err(format!("Choose a whole number from {min} to {max}."))
    }
}
pub fn gap_source(p: &Block) -> Result<String> {
    if p.connection() == Link::Near {
        let distance = count(p.distance.unwrap_or(NEAR_WORDS), 0, MAX_REPEAT)?;
        Ok(format!(r"(?:\s+\S+){{0,{distance}}}\s+"))
    } else {
        Ok(p.connection().source().into())
    }
}

impl Kind {
    pub fn supports_lazy(self) -> bool {
        matches!(
            self,
            Self::Word | Self::Words | Self::Multi | Self::Unicode | Self::Chars
        )
    }
}
fn core(p: &Block) -> Result<String> {
    use Kind::*;
    let value = literal(p.value.as_deref().unwrap_or(&p.text));
    let lazy = if p.lazy == Some(true) && p.kind.supports_lazy() {
        "?"
    } else {
        ""
    };
    Ok(match p.kind {
        Fixed => literal(&p.text),
        Group => sequence(p.children(), false)?,
        List | Except => {
            if p.words.is_empty() || p.words.iter().any(|w| trim(w).is_empty()) {
                return Err("Add a word or phrase to the list.".into());
            }
            let mut words = p.words.iter().collect::<Vec<_>>();
            words.sort_by_cached_key(|w| std::cmp::Reverse(w.encode_utf16().count()));
            let set = words
                .iter()
                .map(|w| literal(w))
                .collect::<Vec<_>>()
                .join("|");
            if p.kind == Except {
                format!("{LEFT}(?!(?:{set}){RIGHT}){WORD}+")
            } else if words.len() == 1 {
                set
            } else {
                format!("(?:{set})")
            }
        }
        Number => {
            let min = count(p.size.unwrap_or(1), 1, MAX_LENGTH)?;
            let range = match p.size_max {
                Some(n) => format!("{{{min},{}}}", count(n, min, MAX_LENGTH)?),
                None if p.size.is_some() => format!("{{{min}}}"),
                None => "+".into(),
            };
            format!(r"(?<!\d)\d{range}(?!\d)")
        }
        Starts => format!("{LEFT}{value}{WORD}*"),
        Ends => format!("{LEFT}{WORD}*{value}{RIGHT}"),
        Contains => format!("{LEFT}{WORD}*{value}{WORD}*{RIGHT}"),
        Letters => {
            let min = count(p.min.unwrap_or(LETTERS.0), 1, MAX_LENGTH)?;
            let max = count(p.max.unwrap_or(LETTERS.1), min, MAX_LENGTH)?;
            format!(r"{LEFT}\p{{L}}{{{min},{max}}}{RIGHT}")
        }
        Chars => {
            let set = p
                .value
                .as_deref()
                .unwrap_or(CUSTOM_SET)
                .replace('\\', r"\\")
                .replace(']', r"\]")
                .replace('^', r"\^");
            format!("(?-i:[{set}]+{lazy})")
        }
        Reuse => format!(
            r"\k<{}>",
            p.r#ref
                .as_deref()
                .ok_or("Choose a previously named capture.")?
        ),
        kind => format!("{}{lazy}", kind.source()),
    })
}
pub fn block_source(p: &Block) -> Result<String> {
    let mut body = core(p)?;
    if p.repeat == Some(Repeat::Many) {
        let min = count(p.from.unwrap_or(REPETITIONS.0), 1, MAX_REPEAT)?;
        let max = count(p.to.unwrap_or(REPETITIONS.1), min, MAX_REPEAT)?;
        body = format!("(?:{body}){{{min},{max}}}");
        if p.lazy == Some(true) {
            body.push('?')
        }
    }
    if p.edge == Some(true) {
        body = format!("{LEFT}{body}{RIGHT}")
    }
    if let Some(context) = p.context {
        let guard = literal(
            p.guard
                .as_deref()
                .filter(|s| !s.is_empty())
                .ok_or("Enter text for the lookaround.")?,
        );
        body = match context {
            Lookaround::After => format!("(?<={guard}){body}"),
            Lookaround::NotAfter => format!("(?<!{guard}){body}"),
            Lookaround::Before => format!("{body}(?={guard})"),
            Lookaround::NotBefore => format!("{body}(?!{guard})"),
        }
    }
    Ok(if let Some(name) = p.name() {
        format!("(?<{name}>{body})")
    } else if p.anon == Some(true) {
        format!("({body})")
    } else {
        body
    })
}

fn sequence(parts: &[Block], paint: bool) -> Result<String> {
    let wrap = |piece: String, i| {
        if paint {
            format!("(?<cpBlock{i}>{piece})")
        } else {
            piece
        }
    };
    let first = parts
        .iter()
        .position(|p| p.repeat != Some(Repeat::Optional))
        .ok_or("Keep at least one required block.")?;
    let mut out = String::new();
    let mut i = 0;
    while i < parts.len() {
        let p = &parts[i];
        let gap = if i > first {
            gap_source(p)?
        } else {
            String::new()
        };
        let piece = block_source(p)?;
        if let Some(next) = parts.get(i + 1).filter(|n| n.connection() == Link::Either) {
            if p.repeat == Some(Repeat::Optional)
                || next.repeat == Some(Repeat::Optional)
                || flatten(&parts[i..=i + 1])
                    .iter()
                    .any(|b| b.name().is_some() || b.anon == Some(true) || b.kind == Kind::Reuse)
                || parts
                    .get(i + 2)
                    .is_some_and(|b| b.connection() == Link::Either)
            {
                return Err(
                    "Either order needs two required blocks without captures or overlapping pairs."
                        .into(),
                );
            }
            let other = block_source(next)?;
            out += &gap;
            out += &wrap(format!(r"(?:{piece}\s+{other}|{other}\s+{piece})"), i);
            i += 1;
        } else if p.repeat == Some(Repeat::Optional) {
            let tail = if i < first {
                gap_source(&parts[i + 1])?
            } else {
                String::new()
            };
            out += &format!("(?:{gap}{}{tail})?", wrap(piece, i));
        } else {
            out += &gap;
            out += &wrap(piece, i)
        }
        i += 1;
    }
    Ok(out)
}

fn validate_parts<'a>(parts: &'a [Block], names: &mut Vec<&'a str>, repeated: bool) -> Result<()> {
    for p in parts {
        if trim(&p.text).is_empty() {
            return Err("Choose a valid block and connection.".into());
        }
        if matches!(
            p.kind,
            Kind::Starts | Kind::Ends | Kind::Contains | Kind::Chars
        ) && p.value.as_deref() == Some("")
        {
            return Err("Enter text for the block.".into());
        }
        if p.kind == Kind::Reuse && !names.contains(&p.r#ref.as_deref().unwrap_or_default()) {
            return Err("Choose a previously named capture.".into());
        }
        if let Some(name) = p.name()
            && (name.starts_with(|c: char| c.is_ascii_digit())
                || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                || name == "match"
                || name
                    .strip_prefix("cpBlock")
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
                || names.contains(&name))
        {
            return Err("Use a unique capture name starting with a letter or underscore. “match” is reserved.".into());
        }
        let many = p.repeat == Some(Repeat::Many);
        if many && repeated {
            return Err("Avoid repeated ranges inside another repeated group.".into());
        }
        if p.kind == Kind::Group {
            validate_parts(
                p.inner.as_deref().ok_or("Choose a group of blocks.")?,
                names,
                repeated || many,
            )?
        }
        if let Some(name) = p.name() {
            names.push(name)
        }
    }
    Ok(())
}

pub fn guided_source(s: &Workshop, paint: bool) -> Result<String> {
    if !matches!(s.flags.as_str(), "iu" | "u") {
        return Err("Choose valid message and matching options.".into());
    }
    if s.parts.is_empty() {
        return Err("Enter an example message.".into());
    }
    validate_parts(&s.parts, &mut vec![], false)?;
    let mut body = sequence(&s.parts, paint)?;
    let extra = s
        .other
        .lines()
        .map(trim)
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>();
    let mut guards = String::new();
    // The inner assertion runs at message start, leaving the consumed span intact.
    let mut guard = |t: &str, op: char| guards += &format!(r"(?<=(?{op}[\s\S]*?(?:{t}))^[\s\S]*)");
    if s.combine == Combine::Any && !extra.is_empty() {
        body = format!("(?:{body}|{})", extra.join("|"))
    } else {
        for t in extra {
            guard(t, '=')
        }
    }
    for t in terms(&s.require) {
        guard(&literal(t), '=')
    }
    for t in terms(&s.exclude) {
        guard(&literal(t), '!')
    }
    if s.whole {
        body = format!("{LEFT}{body}{RIGHT}")
    }
    if matches!(s.scope, Scope::Start | Scope::Full) {
        body.insert(0, '^')
    }
    body += &guards;
    if matches!(s.scope, Scope::End | Scope::Full) {
        body.push('$')
    }
    Ok(body)
}
