use super::*;
use crate::layer::{Layer, LayerKind};
mod dialog;
mod lists;
pub struct PatternChanged(pub TextMatch);
impl EventEmitter<PatternChanged> for PatternBuilder {}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Mode {
    Keywords,
    Lists,
    Guided,
    Regex,
}
use Mode::*;

const MAX_HIGHLIGHTS: usize = 50;
const DIALOG_WIDTH: f32 = 760.;
const DIALOG_INSET: f32 = 14.;
const METHODS: [Mode; 4] = [Keywords, Lists, Guided, Regex];

pub struct PatternBuilder {
    pub host: PatternHost,
    pub tester: bool,
    value: TextMatch,
    prepared: Result<PreparedText>,
    keyword_draft: Option<String>,
    keywords: Entity<TextInput>,
    terms: [Entity<TextInput>; 3],
    drafts: HashMap<Mode, TextMatch>,
    sample: Entity<TextInput>,
    testing: bool,
    editor: Option<Entity<PatternWorkshop>>,
    /// Puts the workshop in order with other dialogs, menus and tooltips.
    layer: Layer,
    focus: [FocusHandle; 4],
}

impl PatternBuilder {
    pub fn new(value: TextMatch, w: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.on_focus_lost(w, |s, w, cx| {
            if let Some(editor) = &s.editor {
                let focus = editor.focus_handle(cx);
                if w.focus_lost_restore_target(cx)
                    .is_some_and(|target| target == focus)
                {
                    w.focus(&focus, cx)
                }
            }
        })
        .detach();
        let keywords = cx.new(|cx| TextInput::new(&value.pattern, cx).aria_label("Keywords"));
        cx.observe(&keywords, |s, field, cx| {
            let input = field.read(cx);
            if !input.is_composing() && s.mode() == Keywords && input.text() != s.value.pattern {
                let pattern = input.text().to_owned();
                s.keyword_draft = Some(pattern.clone());
                s.propose(
                    TextMatch {
                        pattern,
                        ..Default::default()
                    },
                    cx,
                )
            }
        })
        .detach();
        let sample = cx.new(|cx| TextInput::multiline("", 2, cx).aria_label("Try it"));
        cx.observe(&sample, |_, _, cx| cx.notify()).detach();
        let this = cx.weak_entity();
        let layer = Layer::with_close(LayerKind::Modal, w, cx, move |w, cx| {
            this.update(cx, |s, cx| s.close_editor(w, cx)).ok();
        });
        Self {
            host: PatternHost::default(),
            tester: true,
            prepared: prepare_text(&value),
            value,
            keyword_draft: None,
            keywords,
            terms: Self::term_inputs(w, cx),
            drafts: HashMap::new(),
            sample,
            testing: false,
            editor: None,
            layer,
            focus: METHODS.map(|_| cx.focus_handle().tab_stop(true)),
        }
    }
    fn close_editor(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.editor = None;
        self.layer.close(w, cx);
        cx.notify();
    }
    pub fn prepared(&self) -> Result<&PreparedText> {
        self.prepared.as_ref().map_err(Clone::clone)
    }
    pub fn value(&self) -> &TextMatch {
        &self.value
    }
    /// Echo each accepted PatternChanged value synchronously.
    pub fn set_value(&mut self, value: TextMatch, w: &mut Window, cx: &mut Context<Self>) {
        self.prepared = prepare_text(&value);
        self.value = value;
        self.sync_keywords(w, cx);
        cx.notify();
    }
    fn sync_keywords(&self, w: &mut Window, cx: &mut Context<Self>) {
        if self.mode() == Keywords && self.keywords.read(cx).text() != self.value.pattern {
            self.keywords
                .update(cx, |s, cx| s.set_text(&self.value.pattern, w, cx))
        }
    }
    fn propose(&self, value: TextMatch, cx: &mut Context<Self>) {
        cx.emit(PatternChanged(value))
    }
    fn mode(&self) -> Mode {
        if let Some(s) = &self.value.workshop {
            return if s.manual.is_some() { Regex } else { Guided };
        }
        if self.value.spec.is_some() {
            Lists
        } else if self.keyword_draft.as_ref() == Some(&self.value.pattern)
            || regex_literal(&self.value.pattern).is_none()
        {
            Keywords
        } else {
            Regex
        }
    }
    fn switch(&mut self, next: Mode, w: &mut Window, cx: &mut Context<Self>) {
        let current = self.mode();
        if next == Keywords && self.value.spec.is_none() && self.value.workshop.is_none() {
            self.keyword_draft = Some(self.value.pattern.clone());
            self.sync_keywords(w, cx);
            cx.notify();
            return;
        }
        self.drafts.insert(current, self.value.clone());
        if matches!(next, Guided | Regex) {
            let initial = self.drafts.get(&next).unwrap_or(&self.value);
            let editor = cx.new(|cx| {
                let mut view = PatternWorkshop::new(initial, Some(next == Regex), cx);
                view.host = self.host.clone();
                view
            });
            cx.subscribe_in(&editor, w, move |s, _, event, w, cx| {
                s.close_editor(w, cx);
                if let WorkshopEvent::Apply(value) = event {
                    s.drafts.remove(&Guided);
                    s.drafts.remove(&Regex);
                    s.propose((**value).clone(), cx);
                }
                w.focus(&s.focus[next as usize], cx);
                cx.notify();
            })
            .detach();
            self.layer.open(w, cx);
            w.focus(&editor.focus_handle(cx), cx);
            self.editor = Some(editor);
            cx.notify();
        } else if current != next {
            if let Some(value) = self.drafts.get(&next) {
                self.propose(value.clone(), cx)
            } else if next == Lists {
                let any_of = if current == Keywords {
                    terms(&self.value.pattern).map(String::from).collect()
                } else {
                    vec![]
                };
                self.propose_spec(
                    PatternSpec {
                        any_of,
                        ..Default::default()
                    },
                    cx,
                );
            } else {
                let pattern = self
                    .value
                    .spec
                    .as_ref()
                    .map(|s| s.any_of.join(", "))
                    .unwrap_or_default();
                self.keyword_draft = Some(pattern.clone());
                self.propose(
                    TextMatch {
                        pattern,
                        ..Default::default()
                    },
                    cx,
                )
            }
        }
    }
    fn test(&self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let t = theme(w, cx);
        if !self.testing {
            return row().child(button("Test it", "Test it", NO_STATE, true, t).on_click(
                cx.listener(|s, _, w, cx| {
                    s.testing = true;
                    w.focus(&s.sample.focus_handle(cx), cx);
                    cx.notify()
                }),
            ));
        }
        let mut panel = stack()
            .child(hint("Try it", w, cx))
            .child(fields::slot("Try it", self.sample.clone()));
        let sample = self.sample.read(cx).text();
        if !sample.is_empty() {
            let ranges = self
                .prepared
                .as_ref()
                .map(|p| match_ranges(&p.re, sample, MAX_HIGHLIGHTS))
                .unwrap_or_default();
            let summary = match &self.prepared {
                Err(_) => "Nothing to test yet.".into(),
                Ok(p) if ranges.is_empty() => if p.re.test(sample) {
                    "Matches empty text."
                } else {
                    "No match."
                }
                .into(),
                Ok(_) => format!(
                    "Matches ({} {} marked).",
                    ranges.len(),
                    if ranges.len() == 1 { "hit" } else { "hits" }
                ),
            };
            panel = panel
                .child(marked(sample, ranges.into_iter().map(|r| (r, t.accent))))
                .child(div().id("tester-status").role(Role::Status).child(summary));
        }
        if let (Some(preview), Ok(p)) = (&self.host.preview, &self.prepared) {
            panel = panel.child(preview(&self.value, p, w, cx))
        }
        panel
    }
}

impl Render for PatternBuilder {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.layer.place_in_tree(None, w, cx);
        let mode = self.mode();
        let t = theme(w, cx);
        let methods = row().children(METHODS.map(|m| {
            let label = match m {
                Keywords => "Keywords",
                Lists => "Word lists",
                Guided if mode == Guided => "Edit blocks",
                Guided => "Build a pattern",
                Regex => "Edit regex",
            };
            button(label, label, mode == m, true, t)
                .track_focus(&self.focus[m as usize])
                .on_click(cx.listener(move |s, _, w, cx| s.switch(m, w, cx)))
        }));
        let mut panel = stack().text_xs().text_color(t.text).child(methods);
        panel = match mode {
            Keywords => panel
                .child(fields::slot("keywords-input", self.keywords.clone()))
                .child(hint("Comma-separated whole words, any case.", w, cx)),
            Lists => panel.child(self.lists(w, cx)),
            _ => {
                let regex = self
                    .prepared
                    .as_ref()
                    .map(|p| p.re.to_string())
                    .unwrap_or_else(|_| text_pattern_or_empty(&self.value));
                panel.child(code(regex, t)).when_some(
                    self.value
                        .workshop
                        .as_ref()
                        .filter(|s| s.filter != Filter::Off),
                    |p, s| p.child(hint(format!("Additional filter · {:?}", s.filter), w, cx)),
                )
            }
        };
        let started = self
            .value
            .spec
            .as_ref()
            .map_or(!self.value.pattern.trim().is_empty(), |s| {
                !s.any_of.is_empty() || !s.none_of.is_empty() || !s.all_of.is_empty()
            });
        if started && let Err(e) = &self.prepared {
            panel = panel.child(error_text(e, t))
        }
        if self.tester && self.value.workshop.is_none() {
            panel = panel.child(self.test(w, cx))
        }
        if let Some(editor) = &self.editor {
            panel = panel.child(self.dialog(editor, w, cx))
        }
        panel
    }
}
