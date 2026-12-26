//! Versions are dotted numbers (`0.41.3`). Release tags add a `v`.
use std::cmp::Ordering;

#[derive(Clone, Debug)]
pub(crate) struct Version {
    text: String,
    parts: Vec<u64>,
}

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let parts = text
            .split('.')
            .map(|part| {
                let digits = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
                digits.then(|| part.parse().ok()).flatten()
            })
            .collect::<Option<_>>()?;
        Some(Self {
            text: text.into(),
            parts,
        })
    }
    /// None for a tag that names no version, such as `nightly`.
    pub fn from_tag(tag: &str) -> Option<Self> {
        Self::parse(tag.strip_prefix('v')?)
    }
    pub fn tag(&self) -> String {
        format!("v{}", self.text)
    }
    pub fn as_str(&self) -> &str {
        &self.text
    }
}

/// Missing parts count as 0, so `0.2` equals `0.2.0`.
impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        let part = |version: &Self, i| version.parts.get(i).copied().unwrap_or(0);
        (0..self.parts.len().max(other.parts.len()))
            .map(|i| part(self, i).cmp(&part(other, i)))
            .find(|order| order.is_ne())
            .unwrap_or(Ordering::Equal)
    }
}
impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl PartialEq for Version {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
impl Eq for Version {}

#[test]
fn versions_compare_numerically_and_tags_need_a_v_prefix() {
    let v = |text| Version::parse(text).unwrap();
    assert!(v("0.10.0") > v("0.9.9"));
    assert_eq!(v("0.2"), v("0.2.0"));
    assert!(v("1.0.0") < v("1.0.1"));
    assert_eq!(Version::from_tag("v0.41.3").unwrap().as_str(), "0.41.3");
    assert_eq!(v("0.41.3").tag(), "v0.41.3");
    for tag in ["nightly", "v1.0.0-beta", "1.0.0", "v", "v1..2", "v+1"] {
        assert!(Version::from_tag(tag).is_none(), "{tag}");
    }
}
