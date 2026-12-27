//! Native compact builder and workshop. Subscribe to events to own saved values.
mod blocks;
mod builder;
mod controls;
mod fields;
mod flow;
mod manual;
mod panels;
mod tests_panel;
use crate::{
    hooks::FocusScrollExt,
    input::TextInput,
    theme::{Theme, theme},
};
pub use builder::{PatternBuilder, PatternChanged};
use controls::*;
pub use cujuju_patterns as engine;
use engine::*;
use gpui::{
    AnyElement, App, ClipboardItem, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, KeyDownEvent, Role, ScrollHandle, SharedString, Stateful, StyledText, Window, div,
    prelude::*, px,
};
use std::{collections::HashMap, rc::Rc};

pub type Preview = Rc<dyn Fn(&TextMatch, &PreparedText, &mut Window, &mut App) -> AnyElement>;
#[derive(Default, Clone)]
pub struct PatternHost {
    pub preview: Option<Preview>,
    pub meaning_hint: Option<String>,
    pub meaning_blocked: Option<String>,
}
pub enum WorkshopEvent {
    Apply(Box<TextMatch>),
    Cancel,
}
impl EventEmitter<WorkshopEvent> for PatternWorkshop {}

mod results;
use results::Results;

pub struct PatternWorkshop {
    session: Session,
    results: Results,
    pub host: PatternHost,
    focus: FocusHandle,
    fields: HashMap<&'static str, Entity<TextInput>>,
    scroll: ScrollHandle,
    catalog_scroll: ScrollHandle,
    full: bool,
    library: bool,
    cut: bool,
    more: bool,
    hover: Option<usize>,
    editing: Option<usize>,
    notice: String,
    next_focus: Option<&'static str>,
}
impl Focusable for PatternWorkshop {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl PatternWorkshop {
    pub fn new(value: &TextMatch, manual: Option<bool>, cx: &mut Context<Self>) -> Self {
        let session = Session::new(value, manual);
        Self {
            results: Results::new(&session.draft().pattern),
            session,
            host: PatternHost::default(),
            focus: cx.focus_handle(),
            fields: HashMap::new(),
            scroll: ScrollHandle::new(),
            catalog_scroll: ScrollHandle::new(),
            full: false,
            library: false,
            cut: false,
            more: false,
            hover: None,
            editing: None,
            notice: String::new(),
            next_focus: None,
        }
    }
    pub fn draft(&self) -> &Draft {
        self.session.draft()
    }
    fn blocked(&self) -> Option<&str> {
        self.host
            .meaning_blocked
            .as_deref()
            .filter(|v| !v.is_empty() && self.draft().pattern.filter == Filter::Meaning)
    }
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let pattern = &self.session.draft().pattern;
        if self.results.pattern != *pattern {
            self.results = Results::new(pattern)
        }
        cx.notify();
    }
    fn reset_fields(&mut self) {
        self.fields.clear();
        self.library = false;
        self.cut = false;
        self.more = false;
        self.hover = None;
        self.editing = None;
    }
    fn select(&mut self, i: usize, panel: Panel) {
        self.session.select(i, panel);
        self.reset_fields();
    }
    fn apply(&self, cx: &mut Context<Self>) {
        if self.blocked().is_none()
            && let Ok(prepared) = &self.results.prepared
            && let Some(value) = prepared.saved()
        {
            cx.emit(WorkshopEvent::Apply(Box::new(value)));
        }
    }
    fn modes(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let manual = self.draft().pattern.manual.is_some();
        row()
            .children(
                [("Guided", false), ("Edit regex", true)].map(|(label, value)| {
                    edit(label, manual == value, window, cx, move |s| {
                        s.session.set_manual(value);
                        s.reset_fields()
                    })
                }),
            )
            .child(div().flex_1())
            .child(action(
                "Undo",
                NO_STATE,
                self.session.can_undo(),
                window,
                cx,
                |s, _, _| {
                    s.session.undo();
                    s.reset_fields()
                },
            ))
            .child(edit("Reset", NO_STATE, window, cx, |s| {
                s.session.reset();
                s.reset_fields()
            }))
    }
    fn tabs(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let d = self.draft();
        let s = &d.pattern;
        let message = [
            s.whole,
            s.scope != Scope::Any,
            !s.other.is_empty(),
            !s.require.is_empty(),
            !s.exclude.is_empty(),
        ]
        .into_iter()
        .filter(|v| *v)
        .count();
        let tabs = [
            ("Block", Panel::Block, 0),
            (
                "Connections",
                Panel::Links,
                s.parts.iter().filter(|p| p.link.is_some()).count(),
            ),
            ("Message", Panel::Message, message),
            (
                "Captures",
                Panel::Captures,
                s.parts
                    .iter()
                    .filter(|p| p.name().is_some() || p.anon == Some(true))
                    .count(),
            ),
            (
                "Filters",
                Panel::Filters,
                usize::from(s.filter != Filter::Off),
            ),
        ];
        row().children(
            tabs.into_iter()
                .filter(|(_, panel, _)| {
                    s.manual.is_none() || matches!(panel, Panel::Captures | Panel::Filters)
                })
                .map(|(label, panel, n)| {
                    let title = if n == 0 {
                        label.to_string()
                    } else {
                        format!("{label} · {n}")
                    };
                    edit(title, d.panel == panel, window, cx, move |view| {
                        view.select(view.draft().selected, panel)
                    })
                    .debug_selector(move || label.into())
                }),
        )
    }
    fn footer(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = theme(window, cx);
        let s = &self.draft().pattern;
        let enabled = self.results.prepared.is_ok() && self.blocked().is_none();
        row()
            .p_2()
            .bg(t.surface)
            .border_t_1()
            .border_color(t.border)
            .when(s.manual.is_none(), |r| {
                r.child(edit("Match case", s.flags == "u", window, cx, |s| {
                    s.session
                        .change(|p| p.flags = if p.flags == "u" { "iu" } else { "u" }.into())
                }))
            })
            .child(div().flex_1())
            .child(action("Cancel", NO_STATE, true, window, cx, |_, _, cx| {
                cx.emit(WorkshopEvent::Cancel)
            }))
            .child(
                action("Use pattern", NO_STATE, enabled, window, cx, |s, _, cx| {
                    s.apply(cx)
                })
                .when(enabled, |b| b.bg(t.accent).text_color(t.bg)),
            )
    }
}
impl Render for PatternWorkshop {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(w, cx);
        let d = self.draft().clone();
        let mut editor = stack().child(self.modes(w, cx));
        if let Some(m) = &d.pattern.manual {
            editor = editor.child(self.manual(m, w, cx))
        } else {
            editor = editor.child(self.guided(&d, w, cx))
        }
        let mut content = stack()
            .p_3()
            .id("workshop-scroll")
            .track_scroll(&self.scroll)
            .min_h_0()
            .flex_1()
            .overflow_y_scroll()
            .bg(t.bg)
            .child(editor);
        if d.pattern.manual.is_some() || !d.pattern.parts.is_empty() {
            let inspector = match d.panel {
                Panel::Block => self.block_panel(&d, w, cx),
                Panel::Links => self.connections(&d, w, cx),
                Panel::Message => self.message(&d.pattern, w, cx),
                Panel::Captures => self.captures(&d, w, cx),
                Panel::Filters => self.filters(&d.pattern, w, cx),
            };
            content = content
                .child(self.regex(w, cx))
                .child(self.tabs(w, cx))
                .child(inspector);
        }
        if let Err(error) = &self.results.prepared {
            content = content.child(error_text(error, t))
        }
        if let Some(msg) = self.blocked() {
            content = content.child(error_text(msg, t))
        }
        if !self.notice.is_empty() {
            content = content.child(div().text_color(t.accent).child(self.notice.clone()))
        }
        content = content.child(self.tests(&d, w, cx));
        if let (Some(preview), Ok(prepared)) = (&self.host.preview, &self.results.prepared)
            && let Some(value) = prepared.saved()
        {
            content = content.child(preview(&value, prepared, w, cx))
        }
        if let Some(label) = self.next_focus.take()
            && let Some(input) = self.fields.get(label)
        {
            if matches!(label, fields::ALTERNATIVE | fields::SEARCH | fields::CUT) {
                const INSPECTOR_INDEX: usize = 3;
                self.scroll.scroll_to_item(INSPECTOR_INDEX);
            }
            let focus = input.focus_handle(cx);
            w.focus(&focus, cx);
        }
        let content = content.follow_focus(&self.scroll);
        stack()
            .size_full()
            .gap_0()
            .bg(t.surface)
            .text_color(t.text)
            .text_xs()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|s, e: &KeyDownEvent, _, cx| {
                if e.keystroke.key == "escape" {
                    if s.fields.values().any(|input| input.read(cx).is_composing()) {
                        return;
                    }
                    cx.emit(WorkshopEvent::Cancel);
                    cx.stop_propagation()
                }
            }))
            .child(
                row()
                    .p_2()
                    .justify_between()
                    .child(title("Build a pattern"))
                    .child(action("Close", NO_STATE, true, w, cx, |_, _, cx| {
                        cx.emit(WorkshopEvent::Cancel)
                    })),
            )
            .child(content)
            .child(self.footer(w, cx))
    }
}
