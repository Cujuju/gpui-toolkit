use crate::*;
use regress::{Flags, Regex};
use std::{fmt, ops::Range, sync::LazyLock};

#[derive(Clone, Debug)]
pub struct Expression {
    source: Manual,
    re: Regex,
    unicode: bool,
    pub captures: Captures,
}
#[derive(Clone, Debug)]
pub struct Captures {
    pub names: Vec<String>,
    pub numbers: Vec<String>,
}

/// Indices and raw capture strings retain JavaScript's UTF-16 code units.
#[derive(Debug)]
pub struct Hit {
    pub indices: regress::Match,
    input: Vec<u16>,
}
impl Hit {
    pub fn group(&self, i: usize) -> Option<&[u16]> {
        self.indices.group(i).map(|r| &self.input[r])
    }
    pub fn named(&self, name: &str) -> Option<&[u16]> {
        self.indices
            .named_groups()
            .find(|(n, _)| *n == name)?
            .1
            .map(|r| &self.input[r])
    }
    pub fn value(&self, key: &str) -> Option<String> {
        let raw = if key == "match" {
            self.group(0)
        } else {
            self.named(key).or_else(|| self.group(key.parse().ok()?))
        };
        raw.map(String::from_utf16_lossy)
    }
}

fn display_body(body: &str) -> String {
    if body.is_empty() {
        return "(?:)".into();
    }
    let mut escaped = false;
    let mut class = false;
    let mut out = String::new();
    for c in body.chars() {
        if let Some(s) = match c {
            '\n' => Some(r"\n"),
            '\r' => Some(r"\r"),
            '\u{2028}' => Some(r"\u2028"),
            '\u{2029}' => Some(r"\u2029"),
            _ => None,
        } {
            if escaped {
                out.pop();
            }
            out += s;
        } else {
            if !escaped {
                match c {
                    '[' => class = true,
                    ']' => class = false,
                    '/' if !class => out.push('\\'),
                    _ => {}
                }
            }
            out.push(c)
        }
        escaped = !escaped && c == '\\';
    }
    out
}
impl fmt::Display for Expression {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "/{}/{}", self.source.body, self.source.flags)
    }
}

impl Expression {
    pub fn compile(body: &str, flags: &str) -> Result<Self> {
        if flags.contains(['g', 'y']) {
            return Err("Message matching does not use global or sticky flags.".into());
        }
        let sorted = "dimsuv"
            .chars()
            .filter(|f| flags.contains(*f))
            .collect::<String>();
        if sorted.len() != flags.len() || (flags.contains('u') && flags.contains('v')) {
            return Err("Invalid regular expression flags.".into());
        }
        let mut options = Flags::from(flags);
        options.unicode |= options.unicode_sets;
        let compile = |src: &str| {
            if options.unicode {
                Regex::with_flags(src, options)
            } else {
                Regex::from_unicode(src.encode_utf16().map(u32::from), options)
            }
            .map_err(|e| e.to_string())
        };
        let re = compile(body)?;
        // The empty alternative exposes every capture, even for unsatisfiable expressions.
        let probe = compile(&format!("(?:{body})|"))?
            .find("")
            .ok_or("Cannot inspect captures.")?;
        let captures = Captures {
            names: probe.named_groups().map(|(n, _)| n.to_owned()).collect(),
            numbers: (1..=probe.captures.len()).map(|i| i.to_string()).collect(),
        };
        Ok(Self {
            source: Manual {
                body: display_body(body),
                flags: sorted,
            },
            re,
            unicode: options.unicode,
            captures,
        })
    }
    pub fn source(&self) -> &Manual {
        &self.source
    }
    pub fn exec(&self, text: &str) -> Option<Hit> {
        let input = text.encode_utf16().collect::<Vec<_>>();
        let indices = if self.unicode {
            self.re.find_from_utf16(&input, 0).next()
        } else {
            self.re.find_from_ucs2(&input, 0).next()
        }?;
        Some(Hit { indices, input })
    }
    pub fn test(&self, text: &str) -> bool {
        self.exec(text).is_some()
    }
}

pub fn match_ranges(re: &Expression, text: &str, max: usize) -> Vec<Range<usize>> {
    let units = text.encode_utf16().collect::<Vec<_>>();
    let ranges = |m: regress::Match| (!m.range.is_empty()).then_some(m.range);
    if re.unicode {
        re.re
            .find_from_utf16(&units, 0)
            .filter_map(ranges)
            .take(max)
            .collect()
    } else {
        re.re
            .find_from_ucs2(&units, 0)
            .filter_map(ranges)
            .take(max)
            .collect()
    }
}

pub fn compile_keyword_pattern(pattern: &str) -> Result<Expression> {
    let Manual { body, flags } = keywords::keyword_source(pattern)?;
    Expression::compile(&body, &flags)
}
pub fn keyword_regex(pattern: &str) -> Result<Option<Expression>> {
    (!trim(pattern).is_empty())
        .then(|| compile_keyword_pattern(pattern))
        .transpose()
}
pub fn workshop_regex(s: &Workshop) -> Result<Expression> {
    if let Some(m) = &s.manual {
        if m.body.is_empty() {
            return Err("Enter a regular expression.".into());
        }
        return Expression::compile(&m.body, &m.flags);
    }
    let re = Expression::compile(&guided_source(s, false)?, &s.flags)?;
    if re.test("") {
        return Err("Require some text so the pattern cannot match an empty message.".into());
    }
    Ok(re)
}

pub(crate) fn has_word_character(text: &str) -> bool {
    static WORD: LazyLock<Regex> =
        LazyLock::new(|| Regex::with_flags(keywords::WORD, "u").unwrap());
    WORD.find(text).is_some()
}
pub(crate) fn detected<'a>(
    text: &'a str,
    kinds: &'static [Kind],
) -> impl Iterator<Item = (Range<usize>, Kind)> + 'a {
    static DETECTOR: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static PRICE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\$\d+(?:\.\d\d)?$").unwrap());
    let detector = DETECTOR.get_or_init(|| {
        Regex::with_flags(
            &kinds
                .iter()
                .map(|k| format!("({})", k.source()))
                .collect::<Vec<_>>()
                .join("|"),
            "iu",
        )
        .unwrap()
    });
    detector.find_iter(text).filter_map(|m| {
        let kind = kinds[m.captures.iter().position(Option::is_some)?];
        let kind = if kind == Kind::Money && PRICE.find(m.as_str(text)).is_some() {
            Kind::Price
        } else {
            kind
        };
        Some((m.range, kind))
    })
}
