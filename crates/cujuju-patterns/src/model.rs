use crate::{Kind, Link};
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextMatch {
    pub pattern: String,
    pub spec: Option<PatternSpec>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workshop: Option<Workshop>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatternSpec {
    pub any_of: Vec<String>,
    pub all_of: Vec<String>,
    pub none_of: Vec<String>,
    pub whole_words: bool,
    pub match_case: bool,
}
impl Default for PatternSpec {
    fn default() -> Self {
        Self {
            any_of: vec![],
            all_of: vec![],
            none_of: vec![],
            whole_words: true,
            match_case: false,
        }
    }
}
pub fn is_pattern_spec(value: &serde_json::Value) -> bool {
    PatternSpec::deserialize(value).is_ok()
}

macro_rules! options {
    ($name:ident { $($id:ident),+ }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all="camelCase")]
        pub enum $name { $($id),+ }
    }
}
options!(Scope {
    Any,
    Start,
    End,
    Full
});
options!(Combine { Any, All });
options!(Filter {
    Off,
    Below,
    Above,
    Date,
    Fuzzy,
    Meaning
});
options!(Repeat {
    Once,
    Optional,
    Many
});
options!(Lookaround {
    After,
    NotAfter,
    Before,
    NotBefore
});

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manual {
    pub body: String,
    pub flags: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Workshop {
    pub parts: Vec<Block>,
    pub scope: Scope,
    pub whole: bool,
    pub require: String,
    pub exclude: String,
    pub other: String,
    pub combine: Combine,
    pub flags: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manual: Option<Manual>,
    pub template: String,
    pub filter: Filter,
    pub field: String,
    pub amount: Option<f64>,
    pub days: Option<i32>,
    pub term: String,
    pub distance: usize,
    pub intent: String,
}

impl Default for Workshop {
    fn default() -> Self {
        Self {
            parts: vec![],
            scope: Scope::Any,
            whole: false,
            require: String::new(),
            exclude: String::new(),
            other: String::new(),
            combine: Combine::All,
            flags: "iu".into(),
            manual: None,
            template: String::new(),
            filter: Filter::Off,
            field: String::new(),
            amount: Some(150.),
            days: Some(7),
            term: "restock".into(),
            distance: 1,
            intent: "Restock news".into(),
        }
    }
}
pub fn workshop(parts: Vec<Block>) -> Workshop {
    Workshop {
        parts,
        ..Workshop::default()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Block {
    pub text: String,
    pub gap: String,
    pub kind: Kind,
    pub words: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inner: Option<Vec<Block>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<Link>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distance: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size_max: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat: Option<Repeat>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lazy: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edge: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<Lookaround>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guard: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cap: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anon: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#ref: Option<String>,
}
pub fn block(text: &str) -> Block {
    Block {
        text: text.into(),
        kind: Kind::Fixed,
        gap: String::new(),
        words: vec![text.into()],
        inner: None,
        link: None,
        distance: None,
        value: None,
        min: None,
        max: None,
        size: None,
        size_max: None,
        repeat: None,
        from: None,
        to: None,
        lazy: None,
        edge: None,
        context: None,
        guard: None,
        cap: None,
        anon: None,
        r#ref: None,
    }
}
impl Block {
    pub fn connection(&self) -> Link {
        self.link.unwrap_or(if self.gap.is_empty() {
            Link::None
        } else {
            Link::Space
        })
    }
    pub fn name(&self) -> Option<&str> {
        self.cap.as_deref().filter(|n| !n.is_empty())
    }
    pub fn plain(&self) -> bool {
        self.kind == Kind::Fixed
            && self.name().is_none()
            && self.anon != Some(true)
            && self.repeat.is_none()
            && self.link.is_none()
            && self.context.is_none()
            && self.edge != Some(true)
    }
    pub fn children(&self) -> &[Self] {
        if self.kind == Kind::Group {
            self.inner.as_deref().unwrap_or_default()
        } else {
            &[]
        }
    }
}
pub fn flatten(parts: &[Block]) -> Vec<&Block> {
    let mut out = vec![];
    for p in parts {
        out.push(p);
        out.extend(flatten(p.children()));
    }
    out
}
pub fn named(parts: &[Block]) -> Vec<&str> {
    flatten(parts).into_iter().filter_map(Block::name).collect()
}
pub fn text_of(parts: &[Block]) -> String {
    parts
        .iter()
        .flat_map(|p| [p.gap.as_str(), p.text.as_str()])
        .collect()
}
