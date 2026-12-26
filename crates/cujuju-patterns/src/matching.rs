use crate::*;
use jiff::{Timestamp, ToSpan, civil::Date, tz::TimeZone};
use regress::Regex;
use std::sync::LazyLock;

const MAX_DAYS: i32 = 36500;
const MAX_LETTERS: usize = 64;
static PLACEHOLDER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{(\w+)\}").unwrap());
static WORDS: LazyLock<Regex> = LazyLock::new(|| Regex::with_flags(r"[\p{L}\p{N}]+", "u").unwrap());
static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[+-]?\d+(?:\.\d+)?").unwrap());
static DAY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d{4}-\d{2}-\d{2}").unwrap());

pub fn now_ms() -> i64 {
    Timestamp::now().as_millisecond()
}
pub fn local_day(offset: i32, now: i64) -> Result<String> {
    Timestamp::from_millisecond(now)
        .and_then(|t| {
            t.to_zoned(TimeZone::system())
                .date()
                .checked_add(offset.days())
        })
        .map(|d| d.to_string())
        .map_err(|e| e.to_string())
}

pub fn interpolate(template: &str, hit: &Hit) -> String {
    let mut out = String::new();
    let mut cursor = 0;
    for token in PLACEHOLDER.find_iter(template) {
        out += &template[cursor..token.start()];
        if let Some(value) = hit.value(&template[token.start() + 1..token.end() - 1]) {
            out += &value
        }
        cursor = token.end();
    }
    out + &template[cursor..]
}
fn validate(s: &Workshop, groups: &Captures) -> Result<()> {
    for t in PLACEHOLDER.find_iter(&s.template) {
        let token = t.as_str(&s.template);
        let key = &token[1..token.len() - 1];
        if key != "match" && !groups.names.iter().chain(&groups.numbers).any(|n| n == key) {
            return Err(format!("Unknown capture {token} in the alert template."));
        }
    }
    if matches!(s.filter, Filter::Below | Filter::Above | Filter::Date)
        && !s.field.is_empty()
        && !groups.names.contains(&s.field)
    {
        return Err("Select an existing capture for the filter.".into());
    }
    match s.filter {
        Filter::Above | Filter::Below if !s.amount.is_some_and(f64::is_finite) => {
            Err("Enter a number to compare.".into())
        }
        Filter::Date if !s.days.is_some_and(|days| (0..=MAX_DAYS).contains(&days)) => {
            Err("Enter a day range up to 100 years.".into())
        }
        Filter::Fuzzy
            if !(1..=3).contains(&s.distance)
                || s.term.chars().count() > MAX_LETTERS
                || !WORDS
                    .find(&s.term)
                    .is_some_and(|m| m.range.len() == s.term.len()) =>
        {
            Err(format!(
                "Enter a single word of up to {MAX_LETTERS} letters or digits and choose a distance."
            ))
        }
        Filter::Meaning if trim(&s.intent).is_empty() => {
            Err("Describe the meaning to check.".into())
        }
        _ => Ok(()),
    }
}

fn similar(word: &str, target: &[char], limit: usize) -> bool {
    if word.chars().count().abs_diff(target.len()) > limit {
        return false;
    }
    let mut row = (0..=target.len()).collect::<Vec<_>>();
    for (i, c) in word.chars().enumerate() {
        let mut diag = row[0];
        row[0] = i + 1;
        for (j, t) in target.iter().enumerate() {
            let next = (row[j] + 1)
                .min(row[j + 1] + 1)
                .min(diag + usize::from(c != *t));
            diag = row[j + 1];
            row[j + 1] = next;
        }
        if row.iter().all(|d| *d > limit) {
            return false;
        }
    }
    row[target.len()] <= limit
}

fn reject(s: &Workshop, text: &str, m: &Hit, now: i64) -> Option<String> {
    let field = || {
        if s.field.is_empty() {
            text.to_owned()
        } else {
            m.named(&s.field)
                .map(String::from_utf16_lossy)
                .unwrap_or_default()
        }
    };
    match s.filter {
        Filter::Below | Filter::Above => {
            let raw = field().replace(',', "");
            let Some(amount) = NUMBER
                .find(&raw)
                .and_then(|v| v.as_str(&raw).parse::<f64>().ok())
            else {
                return Some("No number".into());
            };
            let threshold = s.amount.expect("validated threshold");
            let (op, pass) = if s.filter == Filter::Below {
                ("below", amount < threshold)
            } else {
                ("above", amount > threshold)
            };
            (!pass).then(|| format!("Not {op} {threshold}"))
        }
        Filter::Date => {
            let raw = field();
            let Some(day) = DAY
                .find(&raw)
                .map(|m| m.as_str(&raw))
                .filter(|d| d.parse::<Date>().is_ok())
            else {
                return Some("Invalid date".into());
            };
            let inside = local_day(0, now).is_ok_and(|start| day >= start.as_str())
                && local_day(s.days.expect("validated day range"), now)
                    .is_ok_and(|end| day <= end.as_str());
            (!inside).then(|| "Outside dates".into())
        }
        Filter::Fuzzy => {
            let target = s.term.to_lowercase().chars().collect::<Vec<_>>();
            let input = text.to_lowercase();
            (!WORDS
                .find_iter(&input)
                .any(|m| similar(m.as_str(&input), &target, s.distance)))
            .then(|| "Spelling differs".into())
        }
        _ => None,
    }
}

#[derive(Debug)]
pub struct Check {
    pub hit: Option<Hit>,
    pub reason: Option<String>,
    pub alert: Option<String>,
}
#[derive(Debug, Clone)]
pub struct PreparedText {
    pub re: Expression,
    pub intent: Option<String>,
    workshop: Option<Workshop>,
}
impl PreparedText {
    pub fn check(&self, text: &str) -> Check {
        self.check_at(text, now_ms())
    }
    pub fn check_at(&self, text: &str, now: i64) -> Check {
        let hit = self.re.exec(text);
        let reason = match &hit {
            None => Some("No match".into()),
            Some(m) => self.workshop.as_ref().and_then(|s| reject(s, text, m, now)),
        };
        let alert = hit
            .as_ref()
            .zip(self.workshop.as_ref())
            .filter(|(_, s)| reason.is_none() && !s.template.is_empty())
            .map(|(m, s)| interpolate(&s.template, m));
        Check { hit, reason, alert }
    }
    pub fn saved(&self) -> Option<TextMatch> {
        self.workshop.clone().map(|s| TextMatch {
            pattern: self.re.to_string(),
            spec: None,
            workshop: Some(s),
        })
    }
}
pub fn prepare_compiled(re: Expression, s: Option<&Workshop>) -> Result<PreparedText> {
    if let Some(s) = s {
        validate(s, &re.captures)?
    }
    let intent = s
        .filter(|s| s.filter == Filter::Meaning)
        .map(|s| s.intent.clone());
    Ok(PreparedText {
        re,
        intent,
        workshop: s.cloned(),
    })
}
pub fn prepare_text(value: &TextMatch) -> Result<PreparedText> {
    let re = match &value.workshop {
        Some(s) => workshop_regex(s)?,
        None => compile_keyword_pattern(&text_pattern(value)?)?,
    };
    prepare_compiled(re, value.workshop.as_ref())
}
