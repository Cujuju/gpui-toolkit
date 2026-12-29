use super::*;
const SWATCH_SIZE: f32 = 26.;
const RADIUS_RATIO: f32 = 4. / 28.;
const ANCHOR_GAP: f32 = 6.;
const VIEWPORT_MARGIN: f32 = 8.;

/// Swatch trigger and anchored editor. Subscribe on this entity or on the inline editor.
pub struct ColorPicker {
    editing: bool,
    size: f32,
    fill: bool,
    border: bool,
    label: Option<String>,
    tip: Option<Option<String>>,
    trigger: Option<Section>,
    panel: Entity<CompactColorPicker>,
    popover: Entity<PopoverState>,
}
impl EventEmitter<ColorPickerEvent> for ColorPicker {}
impl ColorPicker {
    pub fn new(value: impl Into<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let panel = cx.new(|cx| CompactColorPicker::new(value, window, cx));
        Self::with_panel(panel, window, cx)
    }
    pub fn with_panel(
        panel: Entity<CompactColorPicker>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.subscribe_in(
            &panel,
            window,
            |this, _, event: &ColorPickerEvent, w, cx| {
                cx.emit(event.clone());
                if matches!(
                    event,
                    ColorPickerEvent::Cancel | ColorPickerEvent::Commit(_)
                ) {
                    this.editing = false;
                    this.popover.update(cx, |p, cx| p.close(w, cx));
                    cx.emit(ColorPickerEvent::OpenChanged(false));
                }
                cx.notify();
            },
        )
        .detach();
        cx.observe(&panel, |_, _, cx| cx.notify()).detach();
        let popover = cx.new(|cx| PopoverState::new(window, cx));
        // Parent layers can close the popover without a dismissal callback.
        cx.observe_in(&popover, window, |this, p, w, cx| {
            if this.editing && !p.read(cx).is_open() {
                this.editing = false;
                this.panel.update(cx, |panel, cx| panel.commit(w, cx));
            }
        })
        .detach();
        Self {
            editing: false,
            size: SWATCH_SIZE,
            fill: false,
            border: true,
            label: None,
            tip: None,
            trigger: None,
            panel,
            popover,
        }
    }
    /// Update the host value between sessions. A live preview keeps its opening checkpoint.
    pub fn set_value(&mut self, value: &str, w: &mut Window, cx: &mut Context<Self>) {
        if self.popover.read(cx).is_open() || self.value(cx) == value {
            return;
        }
        self.panel.update(cx, |editor, cx| {
            let mut state = PickerState::new(value);
            state.set_saved(editor.state.saved().to_vec());
            editor.state = state;
            editor.sync(w, cx);
            cx.notify();
        });
    }
    pub fn with_size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }
    pub fn fill(mut self, fill: bool) -> Self {
        self.fill = fill;
        self
    }
    pub fn with_border(mut self, border: bool) -> Self {
        self.border = border;
        self
    }
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }
    pub fn tip(mut self, tip: Option<String>) -> Self {
        self.tip = Some(tip);
        self
    }
    pub fn trigger<E: IntoElement>(
        mut self,
        build: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.trigger = Some(Box::new(move |w, cx| build(w, cx).into_any_element()));
        self
    }
    pub fn value<'a>(&self, cx: &'a App) -> &'a str {
        self.panel.read(cx).state.value()
    }
}

impl Render for ColorPicker {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = self.panel.clone();
        let custom = self.trigger.as_ref().map(|build| build(w, cx));
        let editor = panel.read(cx);
        let state = &editor.state;
        let t = editor.tokens(w, cx);
        let label = self
            .label
            .clone()
            .unwrap_or_else(|| format!("Colour {}", state.value()));
        let tip = self.tip.clone().unwrap_or_else(|| {
            if self.trigger.is_some() {
                self.label.clone()
            } else {
                Some(state.value().to_owned())
            }
        });
        let mut fill = rgb(state.rgb().packed());
        fill.a = parse_color(state.value()).map_or(1., |color| color.a);
        let tip = tip.filter(|text| !text.is_empty());
        let trigger = button("open-color", "Choose color")
            .on_click(cx.listener(|this, _, w, cx| {
                if this.popover.read(cx).is_open() {
                    this.panel.update(cx, |panel, cx| panel.commit(w, cx));
                } else {
                    this.editing = true;
                    this.popover.update(cx, |p, cx| p.open(w, cx));
                    cx.emit(ColorPickerEvent::OpenChanged(true));
                }
            }))
            .into_div()
            .aria_label(label)
            .aria_expanded(self.popover.read(cx).is_open())
            .when_some(tip, |d, text| d.tooltip(editor.tip(text)))
            .map(|d| {
                if let Some(custom) = custom {
                    d.child(custom)
                } else {
                    d.flex_none()
                        .bg(fill)
                        .rounded(px((self.size * RADIUS_RATIO).round()))
                        .h(px(self.size))
                        .map(|d| {
                            if self.fill {
                                d.w_full()
                            } else {
                                d.w(px(self.size))
                            }
                        })
                        .when(self.border, |d| d.border_1().border_color(t.border))
                }
            });
        let focus = editor.focus.clone();
        div()
            .when(!self.fill, |d| d.flex().items_start())
            .when(self.fill, |d| d.w_full())
            .child(popover_anchor(&self.popover, trigger))
            .child(
                anchored_popover(&self.popover, panel.clone())
                    .flips()
                    .role(gpui::Role::Dialog)
                    .offset(px(ANCHOR_GAP))
                    .viewport_margin(px(VIEWPORT_MARGIN))
                    .aria_label(if editor.state.previous().is_some() {
                        "Custom colour"
                    } else {
                        "Colour picker"
                    })
                    .on_shown(move |w, cx| w.focus(&focus, cx))
                    .veto_dismiss(move |reason, w, cx| {
                        if reason != DismissReason::Escape {
                            return false;
                        }
                        panel.update(cx, |panel, cx| panel.cancel(w, cx));
                        true
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, TestAppContext, VisualTestContext};

    fn opened(cx: &mut TestAppContext) -> (Entity<ColorPicker>, VisualTestContext) {
        let (picker, mut visual) = cx.add_window_view(|w, cx| ColorPicker::new("#123", w, cx));
        visual.update(|w, _| w.activate_window());
        visual.run_until_parked_with_frame();
        click(&mut visual, "Choose color");
        (picker, visual)
    }

    fn click(cx: &mut VisualTestContext, name: &'static str) {
        let center = cx.debug_bounds(name).unwrap().center();
        cx.simulate_click(center, Modifiers::none());
        cx.run_until_parked_with_frame();
        cx.run_until_parked_with_frame();
    }

    #[gpui::test]
    fn opening_focuses_the_dialog(cx: &mut TestAppContext) {
        let (picker, mut visual) = opened(cx);
        visual.update(|w, cx| assert!(picker.read(cx).panel.read(cx).focus.is_focused(w)));
    }

    #[gpui::test]
    fn closing_the_layer_finishes_the_full_session(cx: &mut TestAppContext) {
        let (picker, mut visual) = opened(cx);
        click(&mut visual, "Add custom color");
        let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        visual.update(|w, cx| {
            let log = events.clone();
            cx.subscribe(&picker, move |_, event: &ColorPickerEvent, _| {
                log.borrow_mut().push(event.clone())
            })
            .detach();
            picker
                .read(cx)
                .popover
                .clone()
                .update(cx, |p, cx| p.close(w, cx));
        });
        visual.run_until_parked_with_frame();
        assert!(matches!(
            events.borrow().as_slice(),
            [
                ColorPickerEvent::Commit(_),
                ColorPickerEvent::OpenChanged(false)
            ]
        ));
        click(&mut visual, "Choose color");
        assert!(visual.debug_bounds("Ok").is_some());
    }
}
