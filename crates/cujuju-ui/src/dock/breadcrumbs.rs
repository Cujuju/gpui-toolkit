//! The path across a dock's open columns.
use super::metrics::{CRUMB_MAX_WIDTH, RADIUS, Surfaces};
use super::parts::hint;
use super::view::Dock;
use crate::controls::{TextDirection, row};
use crate::theme::theme;
use cujuju_workspace::dock::{CrumbRun, elide_crumbs};
use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, FontWeight, IntoElement, KeyDownEvent, Render,
    Role, SharedString, Stateful, Subscription, Window, accesskit::AriaCurrent, div, prelude::*,
    px,
};
use std::collections::HashMap;
use std::rc::Rc;

/// Between crumbs unless the host picks another. Each points along the path.
const SEPARATOR_LTR: &str = "›";
const SEPARATOR_RTL: &str = "‹";
/// Names the bar for assistive technology unless the host picks another.
const DEFAULT_LABEL: &str = "Breadcrumb";
const ELLIPSIS: &str = "…";
const CRUMB_PAD: gpui::Pixels = px(2.);
const SEPARATOR_OPACITY: f32 = 0.7;

type RenderCrumb = Rc<dyn Fn(&str, &mut Window, &mut App) -> AnyElement>;

/// One thing the bar can focus.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Stop {
    Crumb(String),
    Hidden,
}

/// Shows where the user is and closes the columns after a chosen step. The path runs in the
/// host's [`TextDirection`], left to right by default.
pub struct DockBreadcrumbs {
    dock: Entity<Dock>,
    path: Vec<String>,
    /// The user asked to see the whole of this path.
    expanded: bool,
    stop: Option<Stop>,
    focus: HashMap<Stop, FocusHandle>,
    /// None draws an arrow that follows the reading direction.
    separator: Option<SharedString>,
    label: SharedString,
    render_crumb: Option<RenderCrumb>,
    _changes: Subscription,
}

impl DockBreadcrumbs {
    pub fn new(dock: Entity<Dock>, cx: &mut Context<Self>) -> Self {
        let _changes = cx.observe(&dock, |_, _, cx| cx.notify());
        Self {
            dock,
            path: Vec::new(),
            expanded: false,
            stop: None,
            focus: HashMap::new(),
            separator: None,
            label: DEFAULT_LABEL.into(),
            render_crumb: None,
            _changes,
        }
    }

    /// Drawn as given in both reading directions. The default arrow follows them.
    pub fn separator(mut self, separator: impl Into<SharedString>) -> Self {
        self.separator = Some(separator.into());
        self
    }

    /// Names the bar for assistive technology.
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    /// Draws a crumb's content from its panel id. Clicks, focus and keys stay with the bar.
    pub fn render_crumb(
        mut self,
        render: impl Fn(&str, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.render_crumb = Some(Rc::new(render));
        self
    }

    fn label(&self, id: &str, cx: &App) -> SharedString {
        let look = self.dock.read(cx).panels.get(id).map(|entry| &entry.look);
        look.map(|look| {
            if look.title.is_empty() {
                look.label_on_rail()
            } else {
                look.title.clone()
            }
        })
        .filter(|label| !label.is_empty())
        .unwrap_or_else(|| id.to_owned().into())
    }

    fn runs(&self) -> Vec<CrumbRun> {
        if self.expanded {
            (0..self.path.len()).map(CrumbRun::Crumb).collect()
        } else {
            elide_crumbs(self.path.len())
        }
    }

    /// Everything but the current location, which leads nowhere.
    fn stops(&self) -> Vec<Stop> {
        let last = self.path.len().saturating_sub(1);
        let runs = self.runs().into_iter();
        runs.filter_map(|run| match run {
            CrumbRun::Crumb(index) => (index < last).then(|| Stop::Crumb(self.path[index].clone())),
            CrumbRun::Hidden(_) => Some(Stop::Hidden),
        })
        .collect()
    }

    fn handle(&mut self, stop: &Stop, cx: &mut Context<Self>) -> FocusHandle {
        let handle = self.focus.entry(stop.clone());
        handle.or_insert_with(|| cx.focus_handle()).clone()
    }

    fn focus_stop(&mut self, stop: Stop, window: &mut Window, cx: &mut Context<Self>) {
        let handle = self.handle(&stop, cx);
        window.focus(&handle, cx);
        self.stop = Some(stop);
        cx.notify();
    }

    fn key(
        &mut self,
        stop: &Stop,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let stops = self.stops();
        let Some(at) = stops.iter().position(|other| other == stop) else {
            return;
        };
        // A path has real ends, so movement stops there.
        let last = stops.len() - 1;
        let (forward, back) = if TextDirection::is_rtl(cx) {
            ("left", "right")
        } else {
            ("right", "left")
        };
        let to = match event.keystroke.key.as_str() {
            key if key == forward => (at + 1).min(last),
            key if key == back => at.saturating_sub(1),
            "home" => 0,
            "end" => last,
            _ => return,
        };
        cx.stop_propagation();
        self.focus_stop(stops[to].clone(), window, cx);
    }

    fn button(
        &mut self,
        stop: Stop,
        content: AnyElement,
        spoken: SharedString,
        tab_stop: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        let theme = theme(window, cx);
        let selector = match &stop {
            Stop::Crumb(id) => format!("crumb-{id}"),
            // Panel ids follow "crumb-", so this cannot match one.
            Stop::Hidden => "crumbs-hidden".to_owned(),
        };
        let focus = self.handle(&stop, cx).tab_stop(tab_stop);
        crumb(selector)
            .role(Role::Button)
            .aria_label(spoken.clone())
            .tooltip(hint(spoken))
            .track_focus(&focus)
            .border_1()
            .border_color(gpui::transparent_black())
            .cursor_pointer()
            .hover(move |style| style.bg(Surfaces::of(theme).hover).text_color(theme.text))
            .focus_visible(move |style| style.border_color(theme.accent))
            .on_key_down(cx.listener(move |this, event, window, cx| {
                this.key(&stop, event, window, cx);
            }))
            .child(content)
    }
}

fn crumb(selector: String) -> Stateful<gpui::Div> {
    div()
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector)
        .min_w_0()
        .max_w(CRUMB_MAX_WIDTH)
        .truncate()
        .px(CRUMB_PAD)
        .rounded(RADIUS)
}

impl Render for DockBreadcrumbs {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(window, cx);
        let (path, metrics) = {
            let dock = self.dock.read(cx);
            let partition = dock.state.partition();
            let path: Vec<String> = partition.sequence().map(str::to_owned).collect();
            (path, dock.metrics())
        };
        if path != self.path {
            self.path = path;
            self.expanded = false;
        }
        if self.path.is_empty() {
            return div().into_any_element();
        }
        let focused = self
            .focus
            .iter()
            .find(|(_, focus)| focus.is_focused(window));
        if let Some((stop, _)) = focused {
            self.stop = Some(stop.clone());
        }
        let stops = self.stops();
        let kept = self.stop.clone().filter(|stop| stops.contains(stop));
        let tab_stop = kept.or_else(|| stops.last().cloned());
        let last = self.path.len() - 1;
        let separator = self.separator.clone().unwrap_or_else(|| {
            let rtl = TextDirection::is_rtl(cx);
            if rtl { SEPARATOR_RTL } else { SEPARATOR_LTR }.into()
        });
        let mut items: Vec<AnyElement> = Vec::new();
        for (index, run) in self.runs().into_iter().enumerate() {
            if index > 0 {
                items.push(
                    div()
                        .flex_none()
                        .debug_selector(|| format!("separator-{separator}"))
                        .px(metrics.header_pad / 2.)
                        .opacity(SEPARATOR_OPACITY)
                        .child(separator.clone())
                        .into_any_element(),
                );
            }
            items.push(match run {
                CrumbRun::Hidden(hidden) => {
                    let names: Vec<String> = hidden
                        .clone()
                        .map(|at| self.label(&self.path[at], cx).to_string())
                        .collect();
                    let spoken = format!("Show {} hidden: {}", names.len(), names.join(" › "));
                    let first = self.path[hidden.start].clone();
                    let stops_here = tab_stop == Some(Stop::Hidden);
                    self.button(
                        Stop::Hidden,
                        ELLIPSIS.into_any_element(),
                        spoken.into(),
                        stops_here,
                        window,
                        cx,
                    )
                    .flex_none()
                    .aria_expanded(false)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.expanded = true;
                        // The ellipsis goes away, so focus moves to what it hid.
                        this.focus_stop(Stop::Crumb(first.clone()), window, cx);
                    }))
                    .into_any_element()
                }
                CrumbRun::Crumb(at) => {
                    let id = self.path[at].clone();
                    let label = self.label(&id, cx);
                    let drawn = match self.render_crumb.clone() {
                        Some(render) => render(&id, window, cx),
                        None => label.clone().into_any_element(),
                    };
                    let dock = self.dock.read(cx);
                    let (leaf, accent) = (dock.state.is_leaf(&id), dock.accent(&id, window, cx));
                    if at == last {
                        crumb(format!("crumb-{id}"))
                            // A label's text is its value, not its name.
                            .role(Role::Label)
                            .aria_value(label.clone())
                            .a11y_synthetic_children(|node| {
                                node.parent_node().set_aria_current(AriaCurrent::Page);
                            })
                            .tooltip(hint(label.clone()))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if leaf { accent } else { theme.text })
                            .child(drawn)
                            .into_any_element()
                    } else {
                        let stop = Stop::Crumb(id.clone());
                        let stops_here = tab_stop.as_ref() == Some(&stop);
                        self.button(stop, drawn, label, stops_here, window, cx)
                            .when(leaf, |crumb| crumb.text_color(accent))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.dock.update(cx, |dock, cx| {
                                    dock.edit(|state| state.truncate_path(&id), cx);
                                });
                            }))
                            .into_any_element()
                    }
                }
            });
        }
        row(TextDirection::is_rtl(cx))
            .id("breadcrumbs")
            .debug_selector(|| "breadcrumbs".into())
            .role(Role::Navigation)
            .aria_label(self.label.clone())
            .flex_none()
            .items_center()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .h(metrics.header)
            .px(metrics.header_pad)
            .bg(Surfaces::of(theme).header)
            .border_b_1()
            .border_color(theme.border)
            .text_color(theme.muted)
            .text_size(metrics.title)
            .children(items)
            .into_any_element()
    }
}
