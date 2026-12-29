//! A live color editor. Subscribe to ColorPickerEvent to persist values and saved swatches.
use super::{button, color_swatch};
use crate::{
    context_menu::{ContextMenu, ContextMenuOptions, MenuEntry, MenuItem},
    input::TextInput,
    popover::{DismissReason, PopoverState, anchored_popover, popover_anchor},
    slider::slider,
    theme::{Theme, theme},
};
use cujuju_core::color::*;
use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, Focusable, KeyDownEvent, MouseButton,
    Window, div, prelude::*, px, rgb,
};

mod compact;
mod fields;
mod full;
mod surfaces;
use fields::Field;
pub use full::FullColorPicker;

const BORDER: f32 = 1.;
const PAD: f32 = 10.;
const GAP: f32 = 8.;
const FONT: f32 = 12.;
const ACTION_HEIGHT: f32 = 26.;

#[derive(Clone, Debug, PartialEq)]
pub enum ColorPickerEvent {
    Change(String),
    Saved(Vec<Rgb>),
    Commit(String),
    Cancel,
}

/// Swatch trigger and anchored editor. Subscribe on this entity or on the inline editor.
pub struct ColorPicker {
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
                if matches!(
                    event,
                    ColorPickerEvent::Cancel | ColorPickerEvent::Commit(_)
                ) {
                    this.popover.update(cx, |p, cx| p.close(w, cx));
                }
                cx.emit(event.clone());
                cx.notify();
            },
        )
        .detach();
        Self {
            panel,
            popover: cx.new(|cx| PopoverState::new(window, cx)),
        }
    }
    pub fn value<'a>(&self, cx: &'a App) -> &'a str {
        self.panel.read(cx).state.value()
    }
}

impl Render for ColorPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = self.panel.clone();
        let state = &panel.read(cx).state;
        let mut fill = rgb(state.rgb().packed());
        fill.a = state.opacity() as f32 / PERCENT;
        let trigger = button("open-color", "Choose color")
            .on_click(cx.listener(|this, _, w, cx| {
                if this.popover.read(cx).is_open() {
                    this.panel.update(cx, |panel, cx| panel.commit(w, cx));
                } else {
                    this.popover.update(cx, |p, cx| p.open(w, cx));
                }
            }))
            .into_div()
            .child(color_swatch(Some(fill.into()), false));
        let close = panel.clone();
        div()
            .flex()
            .child(popover_anchor(&self.popover, trigger))
            .child(
                anchored_popover(&self.popover, panel.clone())
                    .flips()
                    .aria_label("Color picker")
                    .veto_dismiss(move |reason, w, cx| {
                        if reason == DismissReason::Escape
                            && panel.read(cx).state.previous().is_some()
                        {
                            panel.update(cx, |panel, cx| panel.cancel(w, cx));
                            true
                        } else {
                            false
                        }
                    })
                    .on_dismiss(move |reason, w, cx| {
                        close.update(cx, |p, cx| match reason {
                            DismissReason::Escape => p.cancel(w, cx),
                            DismissReason::OutsidePress(_) => p.commit(w, cx),
                        })
                    }),
            )
    }
}

type Section = Box<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// Inline palette, with a nested full editor. Extra sections are rebuilt on each render.
pub struct CompactColorPicker {
    state: PickerState,
    menu: Entity<ContextMenu>,
    fields: [Entity<TextInput>; 3],
    sections: Vec<Section>,
    alpha: bool,
    standalone: bool,
    drag: Option<surfaces::Surface>,
    pointer: crate::hooks::PointerDrag,
    _lost: [gpui::Subscription; 2],
}
impl EventEmitter<ColorPickerEvent> for CompactColorPicker {}
impl CompactColorPicker {
    pub fn new(value: impl Into<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.on_release_in(window, |editor, w, _| editor.end_drag(w))
            .detach();
        let state = PickerState::new(value);
        let fields = Field::ALL.map(|field| field.input(&state, window, cx));
        Self {
            state,
            fields,
            menu: cx.new(|cx| ContextMenu::new(window, cx)),
            sections: vec![],
            alpha: true,
            standalone: false,
            drag: None,
            pointer: Default::default(),
            _lost: super::presence::on_gesture_lost(window, cx, |owner, w, cx| {
                owner.update(cx, |editor, _| editor.end_drag(w))
            }),
        }
    }
    pub fn with_saved(mut self, colors: Vec<Rgb>) -> Self {
        self.state.set_saved(colors);
        self
    }
    pub fn with_alpha(mut self, enabled: bool) -> Self {
        self.alpha = enabled;
        self
    }
    pub fn section<E: IntoElement>(
        mut self,
        render: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.sections
            .push(Box::new(move |w, cx| render(w, cx).into_any_element()));
        self
    }
    pub fn state(&self) -> &PickerState {
        &self.state
    }
    pub fn open_full(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.flush(w, cx);
        self.state.open_full();
        cx.notify();
    }
    fn edit(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut PickerState),
    ) {
        let prior = self.state.value().to_owned();
        change(&mut self.state);
        if prior != self.state.value() {
            cx.emit(ColorPickerEvent::Change(self.state.value().into()))
        }
        self.sync(w, cx);
        cx.notify();
    }
    fn cancel(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.end_drag(w);
        let mut close = false;
        self.edit(w, cx, |s| close = s.cancel());
        if self.standalone {
            self.state.open_full()
        }
        if close || self.standalone {
            cx.emit(ColorPickerEvent::Cancel)
        }
    }
    fn commit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.end_drag(w);
        self.flush(w, cx);
        self.state.commit();
        cx.emit(ColorPickerEvent::Commit(self.state.value().into()));
        cx.notify();
    }
    fn actions(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let full = self.state.previous().is_some();
        let mut actions = div().flex().gap(px(GAP));
        for label in ["Cancel", if full { "Add" } else { "Ok" }] {
            let primary = label != "Cancel";
            actions = actions.child(
                button(label, label)
                    .on_click(cx.listener(move |this, _, w, cx| {
                        if !primary {
                            this.cancel(w, cx)
                        } else if full {
                            this.flush(w, cx);
                            this.edit(w, cx, PickerState::add);
                            cx.emit(ColorPickerEvent::Saved(this.state.saved().to_vec()));
                            if this.standalone {
                                this.commit(w, cx);
                                this.state.open_full();
                            }
                        } else {
                            this.commit(w, cx)
                        }
                    }))
                    .into_div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_sm()
                    .bg(if primary { t.accent } else { t.surface_2 })
                    .when(primary, |d| {
                        d.text_color(crate::glass::readable(t.text, t.accent.into()))
                    })
                    .h(px(ACTION_HEIGHT))
                    .border_1()
                    .border_color(t.border)
                    .hover(move |s| s.border_color(t.text))
                    .focus_visible(move |s| s.border_color(t.text))
                    .child(label),
            );
        }
        actions
    }
}

impl Render for CompactColorPicker {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(w, cx);
        let body = if let Some(previous) = self.state.previous() {
            self.full(previous, t, cx)
        } else {
            self.compact(t, w, cx)
        };
        body.flex()
            .flex_col()
            .gap(px(GAP))
            .p(px(PAD))
            .bg(t.surface)
            .text_color(t.text)
            .text_size(px(FONT))
            .rounded_lg()
            .border_1()
            .border_color(t.border)
            .shadow_md()
            .child(self.menu.clone())
    }
}
