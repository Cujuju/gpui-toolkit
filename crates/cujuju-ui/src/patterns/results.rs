use super::*;
pub(super) struct Results {
    pub(super) pattern: Workshop,
    pub(super) re: Option<Expression>,
    pub(super) paint: Option<Expression>,
    pub(super) prepared: Result<PreparedText>,
}
impl Results {
    pub(super) fn new(s: &Workshop) -> Self {
        let re = workshop_regex(s);
        let paint = if re.is_ok() && s.manual.is_none() && s.other.trim().is_empty() {
            guided_source(s, true)
                .and_then(|body| Expression::compile(&body, &s.flags))
                .ok()
        } else {
            None
        };
        let prepared = re.clone().and_then(|r| prepare_compiled(r, Some(s)));
        Self {
            pattern: s.clone(),
            re: re.ok(),
            paint,
            prepared,
        }
    }
    pub(super) fn names(&self) -> Vec<String> {
        self.re
            .as_ref()
            .map(|re| re.captures.names.clone())
            .unwrap_or_else(|| {
                named(&self.pattern.parts)
                    .into_iter()
                    .map(String::from)
                    .collect()
            })
    }
}
