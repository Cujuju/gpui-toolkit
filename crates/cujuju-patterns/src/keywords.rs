use crate::{Manual, PatternSpec, Result, TextMatch, space, trim};
pub(crate) const WORD: &str = r"[\p{L}\p{N}]";
pub(crate) const LEFT: &str = r"(?<![\p{L}\p{N}])";
pub(crate) const RIGHT: &str = r"(?![\p{L}\p{N}])";

pub fn regex_literal(pattern: &str) -> Option<Manual> {
    let (body, flags) = trim(pattern).strip_prefix('/')?.rsplit_once('/')?;
    if body.is_empty() || !flags.bytes().all(|c| c.is_ascii_lowercase()) {
        return None;
    }
    Some(Manual {
        body: body.into(),
        flags: if flags.is_empty() {
            "i".into()
        } else {
            flags.replace(['g', 'y'], "")
        },
    })
}
pub fn pattern_name(pattern: &str) -> String {
    regex_literal(pattern).map_or_else(|| trim(pattern).into(), |re| re.body)
}

pub fn terms(input: &str) -> impl Iterator<Item = &str> {
    input.split(',').map(trim).filter(|x| !x.is_empty())
}
fn clean(list: &[String]) -> Vec<&str> {
    let mut seen = std::collections::HashSet::new();
    list.iter()
        .map(|v| trim(v))
        .filter(|s| !s.is_empty() && seen.insert(*s))
        .collect()
}
pub fn spec_problem(spec: &PatternSpec) -> Option<String> {
    if clean(&spec.any_of).is_empty() && clean(&spec.all_of).is_empty() {
        return Some("Add at least one word to “Contains any of” or “Contains all of”.".into());
    }
    let bare = spec
        .any_of
        .iter()
        .chain(&spec.all_of)
        .chain(&spec.none_of)
        .map(|s| trim(s))
        .find(|s| !s.is_empty() && !crate::has_word_character(s));
    bare.map(|term| format!("“{term}” needs at least one letter or digit besides * and ?."))
}
pub fn escape_regex(value: &str) -> String {
    let mut out = String::new();
    for c in value.chars() {
        if r".*+?^$()|[]{}\".contains(c) {
            out.push('\\')
        }
        out.push(c)
    }
    out
}
pub(crate) fn literal(value: &str) -> String {
    let mut out = String::new();
    let mut whitespace = false;
    for c in escape_regex(value).chars() {
        if space(c) {
            if !whitespace {
                out.push_str(r"\s+")
            }
            whitespace = true;
        } else {
            if c == '/' {
                out.push('\\')
            }
            out.push(c);
            whitespace = false;
        }
    }
    out
}

fn glob(term: &str, whole: bool, group: &mut usize) -> String {
    let segment = |s: &str| s.split('?').map(literal).collect::<Vec<_>>().join(WORD);
    let mut parts = term.split('*');
    let mut body = segment(parts.next().unwrap_or_default());
    let mut rest = parts.filter(|s| !s.is_empty()).peekable();
    while let Some(s) = rest.next() {
        let piece = segment(s);
        if rest.peek().is_some() || term.ends_with('*') {
            *group += 1;
            body += &format!(r"(?=({WORD}*?{piece}))\{group}");
        } else {
            body += &format!("{WORD}*{piece}")
        }
    }
    if term.ends_with('*') {
        body += &format!("{WORD}*")
    }
    if whole {
        format!("{LEFT}{body}{RIGHT}")
    } else {
        body
    }
}
pub fn build_pattern(spec: &PatternSpec) -> Result<String> {
    if let Some(issue) = spec_problem(spec) {
        return Err(issue);
    }
    let mut group = 0;
    let mut src = |list: &[String]| {
        clean(list)
            .into_iter()
            .map(|s| glob(s, spec.whole_words, &mut group))
            .collect::<Vec<_>>()
    };
    let any = if clean(&spec.any_of).is_empty() {
        &spec.all_of
    } else {
        &spec.any_of
    };
    let body = src(any).join("|");
    let mut guard = String::new();
    for (terms, indicator) in [(&spec.all_of, '='), (&spec.none_of, '!')] {
        for term in src(terms) {
            guard += &format!(r"(?{indicator}[\s\S]*?{term})");
        }
    }
    if !guard.is_empty() {
        guard = format!(r"(?<={guard}^[\s\S]*)")
    }
    Ok(format!(
        "/(?:{body}){guard}/{}",
        if spec.match_case { "u" } else { "iu" }
    ))
}

pub fn text_pattern(value: &TextMatch) -> Result<String> {
    match &value.spec {
        Some(spec) => build_pattern(spec),
        None => Ok(value.pattern.clone()),
    }
}
pub fn text_pattern_or_empty(value: &TextMatch) -> String {
    text_pattern(value).unwrap_or_default()
}

pub(crate) fn keyword_source(pattern: &str) -> Result<Manual> {
    if let Some(re) = regex_literal(pattern) {
        return Ok(re);
    }
    let body = terms(pattern).map(literal).collect::<Vec<_>>().join("|");
    if body.is_empty() {
        return Err("Enter a keyword or /regex/.".into());
    }
    Ok(Manual {
        body: format!("{LEFT}(?:{body}){RIGHT}"),
        flags: "iu".into(),
    })
}
