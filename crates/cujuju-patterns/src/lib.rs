//! Portable pattern workshop. Persist TextMatch, prepare once per edit, check many messages.
mod catalog;
mod draft;
mod editing;
mod examples;
mod expression;
mod guided;
mod keywords;
mod matching;
mod model;
pub use catalog::*;
pub use draft::*;
pub use editing::*;
pub use examples::*;
pub use expression::*;
pub use guided::*;
pub use keywords::*;
pub use matching::*;
pub use model::*;

pub type Result<T> = std::result::Result<T, String>;
pub(crate) fn space(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}
pub(crate) fn trim(s: &str) -> &str {
    s.trim_matches(space)
}
