use super::surfaces::Surface;
use super::*;

const WIDTH: f32 = 280.;
const TRACK: f32 = 18.;
const LABEL_SIZE: f32 = 8.;
const LABEL_BOTTOM: f32 = 2.;
const LABEL_ALPHA: f32 = 0.6;

/// Standalone full editor. Add emits Saved and commits the new comparison color.
pub struct FullColorPicker {
    editor: Entity<CompactColorPicker>,
}
impl EventEmitter<ColorPickerEvent> for FullColorPicker {}
impl FullColorPicker {
    pub fn new(value: impl Into<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with_editor(window, cx, |w, cx| CompactColorPicker::new(value, w, cx))
    }
    pub fn with_editor(
        window: &mut Window,
        cx: &mut Context<Self>,
        build: impl FnOnce(&mut Window, &mut Context<CompactColorPicker>) -> CompactColorPicker,
    ) -> Self {
        let editor = cx.new(|cx| {
            let mut editor = build(window, cx);
            editor.standalone = true;
            editor.state.open_full();
            editor
        });
        cx.subscribe(&editor, |_, _, event: &ColorPickerEvent, cx| {
            cx.emit(event.clone())
        })
        .detach();
        Self { editor }
    }
}
impl Render for FullColorPicker {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.editor.clone()
    }
}

impl CompactColorPicker {
    pub(super) fn full(&self, previous: Rgb, t: PickerTokens, cx: &mut Context<Self>) -> Div {
        let square = WIDTH - 2. * t.pad - TRACK - t.gap;
        let compare = |color: Rgb, label: &'static str, short: &'static str| {
            let radius = px(t.small_radius - 1.);
            div()
                .id(label)
                .tooltip(self.tip(label))
                .flex_1()
                .flex()
                .items_end()
                .justify_center()
                .h_full()
                .map(|d| {
                    if short == "Cur" {
                        d.rounded_l(radius)
                    } else {
                        d.rounded_r(radius)
                    }
                })
                .bg(rgb(color.packed()))
                .text_color(gpui::white().opacity(LABEL_ALPHA))
                .text_size(px(LABEL_SIZE))
                .line_height(px(LABEL_SIZE))
                .pb(px(LABEL_BOTTOM))
                .child(short)
        };
        let tools = div().flex().flex_1().gap(px(t.gap));
        #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
        let tools = tools.child(self.eyedropper(t, cx));
        let hsv = self.state.hsv();
        div()
            .w(px(WIDTH))
            .when_some(self.sampler.error, |d, error| {
                d.child(div().text_color(t.text).child(error))
            })
            .child(
                div()
                    .flex()
                    .gap(px(t.gap))
                    .child(Surface::Square.draw(hsv, square, square, cx))
                    .child(Surface::Shade.draw(hsv, TRACK, square, cx)),
            )
            .child(Surface::Hue.draw(hsv, square, TRACK, cx))
            .child(
                div()
                    .flex()
                    .gap(px(t.gap))
                    .child(self.field(Field::Hex, t, cx).flex_1().min_w_0())
                    .child(self.field(Field::Rgb, t, cx).flex_1().min_w_0()),
            )
            .child(
                div()
                    .flex()
                    .gap(px(t.gap))
                    .child(
                        tools.child(
                            div()
                                .flex()
                                .flex_1()
                                .border_1()
                                .border_color(t.border)
                                .h(px(ACTION_HEIGHT))
                                .rounded(px(t.small_radius))
                                .overflow_hidden()
                                .child(compare(self.state.rgb(), "Current", "Cur"))
                                .child(compare(previous, "Previous", "Prev")),
                        ),
                    )
                    .child(self.actions(t, cx).flex_1()),
            )
    }
}
