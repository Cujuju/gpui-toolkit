//! A live color editor. Subscribe to ColorPickerEvent to persist values and saved swatches.
use super::button;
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

mod tokens;
pub use tokens::PickerTokens;
mod trigger;
pub use trigger::ColorPicker;
mod compact;
mod fields;
mod full;
mod sampler;
mod surfaces;
use fields::Field;
pub use full::FullColorPicker;

const MONO: &str = if cfg!(target_os = "macos") {
    "Menlo"
} else if cfg!(windows) {
    "Consolas"
} else {
    "monospace"
};
const SHADOW_OFFSET: f32 = 8.;
const SHADOW_BLUR: f32 = 32.;
const SHADOW_ALPHA: f32 = 0.7;
const ACTION_HEIGHT: f32 = 26.;

#[derive(Clone, Debug, PartialEq)]
pub enum ColorPickerEvent {
    OpenChanged(bool),
    Change(String),
    Saved(Vec<Rgb>),
    Commit(String),
    Cancel,
}

type Tooltip = std::rc::Rc<dyn Fn(&str, &mut Window, &mut App) -> gpui::AnyView>;
type Section = Box<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// Inline palette, with a nested full editor. Extra sections are rebuilt on each render.
pub struct CompactColorPicker {
    focus: gpui::FocusHandle,
    state: PickerState,
    menu: Entity<ContextMenu>,
    fields: [Entity<TextInput>; 3],
    sections: Vec<Section>,
    tokens: Option<PickerTokens>,
    tooltip: Option<Tooltip>,
    sampler: sampler::Sampler,
    gray: Vec<Rgb>,
    main: Vec<Rgb>,
    colors: bool,
    alpha: bool,
    standalone: bool,
    touch: Option<surfaces::Touch>,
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
            focus: cx.focus_handle(),
            state,
            fields,
            menu: cx.new(|cx| ContextMenu::new(window, cx)),
            sections: vec![],
            tokens: None,
            tooltip: None,
            sampler: Default::default(),
            gray: TV_PALETTE_ROW1.to_vec(),
            main: TV_PALETTE_MAIN.to_vec(),
            colors: true,
            alpha: true,
            standalone: false,
            touch: None,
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
        w.focus(&self.focus, cx);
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
        self.sampler = Default::default();
        self.end_drag(w);
        let mut close = false;
        self.edit(w, cx, |s| close = s.cancel());
        if self.standalone {
            self.state.open_full()
        }
        if !close {
            w.focus(&self.focus, cx);
        }
        if close || self.standalone {
            cx.emit(ColorPickerEvent::Cancel)
        }
    }
    fn commit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.sampler = Default::default();
        self.end_drag(w);
        self.flush(w, cx);
        self.state.commit();
        cx.emit(ColorPickerEvent::Commit(self.state.value().into()));
        cx.notify();
    }
    fn actions(&self, t: PickerTokens, cx: &mut Context<Self>) -> Div {
        let full = self.state.previous().is_some();
        let mut actions = div().flex().gap(px(t.gap));
        for label in ["Cancel", if full { "Add" } else { "Ok" }] {
            let primary = label != "Cancel";
            actions = actions.child(
                button(label, label)
                    .on_click(cx.listener(move |this, _, w, cx| {
                        if !primary {
                            this.cancel(w, cx)
                        } else if full {
                            this.flush(w, cx);
                            this.sampler = Default::default();
                            w.focus(&this.focus, cx);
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
                    .rounded(px(t.small_radius))
                    .bg(if primary { t.accent } else { t.surface_2 })
                    .text_color(if primary { t.on_accent } else { t.muted })
                    .when(primary, |d| d.font_weight(gpui::FontWeight::SEMIBOLD))
                    .border_1()
                    .border_color(if primary { t.accent } else { t.border })
                    .h(px(ACTION_HEIGHT))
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
        let t = self.tokens(w, cx);
        let body = if let Some(previous) = self.state.previous() {
            self.full(previous, t, cx)
        } else {
            self.compact(t, w, cx)
        };
        body.track_focus(&self.focus)
            .debug_selector(|| "color-panel".into())
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, w, cx| {
                if e.keystroke.key == "escape"
                    && !w.default_prevented()
                    && !this.menu.read(cx).is_open()
                {
                    cx.stop_propagation();
                    this.cancel(w, cx);
                }
            }))
            .flex()
            .flex_col()
            .gap(px(t.gap))
            .p(px(t.pad))
            .bg(t.surface)
            .text_color(t.text)
            .text_size(px(t.font_size))
            .rounded(px(t.radius))
            .border_1()
            .border_color(t.border)
            .shadow(vec![gpui::BoxShadow {
                inset: false,
                color: gpui::black().opacity(SHADOW_ALPHA),
                offset: gpui::point(px(0.), px(SHADOW_OFFSET)),
                blur_radius: px(SHADOW_BLUR),
                spread_radius: px(0.),
            }])
            .child(self.menu.clone())
    }
}
