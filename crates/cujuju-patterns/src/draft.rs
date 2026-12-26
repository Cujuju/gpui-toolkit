use crate::*;
use std::collections::VecDeque;

const UNDO_LIMIT: usize = 50;
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub pattern: Workshop,
    pub message: String,
    pub selected: usize,
    pub panel: Panel,
    pub demo: Option<usize>,
    previous: Option<Manual>,
    examples: Option<Vec<Example>>,
    custom: bool,
}
impl Draft {
    fn demo(i: usize) -> Self {
        let Preset {
            pattern,
            examples,
            panel,
            selected,
        } = preset(i);
        Self {
            message: text_of(&pattern.parts),
            pattern,
            selected,
            panel,
            demo: Some(i),
            previous: None,
            examples: Some(examples),
            custom: false,
        }
    }
    pub fn examples(&self) -> Vec<Example> {
        self.examples
            .clone()
            .unwrap_or_else(|| suggestions(&self.pattern.parts))
    }
    fn start(value: &TextMatch, manual: Option<bool>) -> Self {
        let mut s = value.workshop.clone().unwrap_or_default();
        let mut manual = manual.unwrap_or_else(|| {
            if value.workshop.is_some() {
                s.manual.is_some()
            } else {
                value.spec.is_some() || regex_literal(&value.pattern).is_some()
            }
        });
        if value.workshop.is_none() && (value.spec.is_some() || !trim(&value.pattern).is_empty()) {
            if value.spec.is_none()
                && let Some(literal) = regex_literal(&value.pattern)
            {
                s.manual = Some(literal);
            } else if manual || value.spec.is_some() {
                s.manual = Some(
                    text_pattern(value)
                        .and_then(|p| compile_keyword_pattern(&p))
                        .map(|re| re.source().clone())
                        .unwrap_or_else(|_| {
                            manual = true;
                            Manual {
                                body: value.pattern.clone(),
                                flags: "iu".into(),
                            }
                        }),
                );
            } else {
                let words = terms(&value.pattern).map(String::from).collect::<Vec<_>>();
                if let Some(first) = words.first() {
                    s.parts.push(Block {
                        kind: Kind::List,
                        ..block(first)
                    });
                    s.parts[0].words = words;
                }
                s.whole = true;
            }
        }
        let previous = s.manual.clone();
        if !manual {
            s.manual = None;
            if s.parts.is_empty() {
                return Self {
                    previous,
                    ..Self::demo(0)
                };
            }
        } else if s.manual.is_none() {
            s.manual = Some(Manual {
                body: guided_source(&s, false).unwrap_or_default(),
                flags: s.flags.clone(),
            });
        }
        Self {
            message: text_of(&s.parts),
            selected: first_configured(&s.parts),
            pattern: s,
            panel: if manual {
                Panel::Captures
            } else {
                Panel::Block
            },
            demo: None,
            previous,
            examples: None,
            custom: false,
        }
    }
}
fn first_configured(parts: &[Block]) -> usize {
    parts
        .iter()
        .position(|p| p.kind != Kind::Fixed)
        .unwrap_or_default()
}

pub struct Session {
    opening: Draft,
    draft: Draft,
    history: VecDeque<Draft>,
}
impl Session {
    pub fn new(value: &TextMatch, manual: Option<bool>) -> Self {
        let opening = Draft::start(value, manual);
        Self {
            draft: opening.clone(),
            opening,
            history: VecDeque::new(),
        }
    }
    pub fn draft(&self) -> &Draft {
        &self.draft
    }
    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }
    pub fn undo(&mut self) {
        if let Some(prev) = self.history.pop_back() {
            self.draft = prev
        }
    }
    fn save(&mut self) {
        if self.history.len() == UNDO_LIMIT {
            self.history.pop_front();
        }
        self.history.push_back(self.draft.clone());
    }
    pub fn reset(&mut self) {
        self.save();
        self.draft = self.opening.clone()
    }
    pub fn load(&mut self, i: usize) {
        self.save();
        self.draft = Draft::demo(i)
    }
    pub fn change(&mut self, edit: impl FnOnce(&mut Workshop)) {
        self.save();
        edit(&mut self.draft.pattern);
    }
    pub fn select(&mut self, index: usize, panel: Panel) {
        self.draft.selected = index.min(self.draft.pattern.parts.len().saturating_sub(1));
        self.draft.panel = panel;
    }
    pub fn patch(&mut self, i: usize, edit: impl FnOnce(&mut Block)) {
        if i < self.draft.pattern.parts.len() {
            self.change(|s| edit(&mut s.parts[i]));
            self.draft.message = text_of(&self.draft.pattern.parts);
        }
    }
    pub fn replace(&mut self, parts: Vec<Block>, selected: usize) {
        self.change(|s| s.parts = parts);
        self.draft.message = text_of(&self.draft.pattern.parts);
        self.select(selected, Panel::Block);
    }
    pub fn move_to(&mut self, from: usize, to: usize) {
        if let Some(parts) = reorder(&self.draft.pattern.parts, from, to) {
            self.replace(parts, to)
        }
    }
    pub fn update(&mut self, message: String) {
        self.save();
        let d = &mut self.draft;
        let parts = replace_text(&d.pattern.parts, &message);
        if d.demo.take().is_some()
            && !parts
                .iter()
                .any(|p| p.name().is_some() || p.kind != Kind::Fixed)
        {
            d.pattern = Workshop::default();
        }
        if !d.custom {
            d.examples = None
        }
        d.message = message;
        d.selected = first_configured(&parts);
        d.pattern.parts = parts;
        d.panel = Panel::Block;
    }
    pub fn set_manual(&mut self, manual: bool) {
        if manual == self.draft.pattern.manual.is_some() {
            return;
        }
        self.save();
        let d = &mut self.draft;
        if manual {
            d.pattern.manual = Some(d.previous.clone().unwrap_or_else(|| {
                Manual {
                    body: workshop_regex(&d.pattern)
                        .map(|re| re.source().body.clone())
                        .unwrap_or_default(),
                    flags: d.pattern.flags.clone(),
                }
            }));
            d.panel = Panel::Captures;
        } else {
            d.previous = d.pattern.manual.take();
            d.panel = Panel::Block;
        }
    }
    pub fn reload_guided(&mut self) -> Result<()> {
        let body = guided_source(&self.draft.pattern, false)?;
        self.change(|s| {
            s.manual = Some(Manual {
                body,
                flags: s.flags.clone(),
            })
        });
        Ok(())
    }
    pub fn edit_examples(&mut self, edit: impl FnOnce(&mut Vec<Example>)) {
        self.save();
        let mut examples = self.draft.examples();
        edit(&mut examples);
        self.draft.examples = Some(examples);
        self.draft.custom = true;
    }
}
