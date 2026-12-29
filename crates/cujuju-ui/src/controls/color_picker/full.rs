use super::surfaces::Surface;
use super::*;

const WIDTH: f32 = 280.;
const TRACK: f32 = 18.;
const SQUARE: f32 = WIDTH - 2. * PAD - TRACK - GAP;
const CHIP_WIDTH: f32 = 104.;
const LABEL_SIZE: f32 = 10.;

/// Standalone full editor. Add emits Saved and commits the new comparison color.
pub struct FullColorPicker {
    editor: Entity<CompactColorPicker>,
}
impl EventEmitter<ColorPickerEvent> for FullColorPicker {}
impl FullColorPicker {
    pub fn new(value: impl Into<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let editor = cx.new(|cx| {
            let mut editor = CompactColorPicker::new(value, window, cx);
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
    pub(super) fn full(&self, previous: Rgb, t: Theme, cx: &mut Context<Self>) -> Div {
        let compare = |color: Rgb, label: &'static str| {
            let fill = rgb(color.packed());
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .h_full()
                .bg(fill)
                .text_color(crate::glass::readable(t.text, fill.into()))
                .text_size(px(LABEL_SIZE))
                .child(label)
        };
        let hsv = self.state.hsv();
        div()
            .w(px(WIDTH + 2. * BORDER))
            .child(
                div()
                    .flex()
                    .gap(px(GAP))
                    .child(Surface::Square.draw(hsv, SQUARE, SQUARE, cx))
                    .child(Surface::Shade.draw(hsv, TRACK, SQUARE, cx)),
            )
            .child(Surface::Hue.draw(hsv, SQUARE, TRACK, cx))
            .child(
                div()
                    .flex()
                    .gap(px(GAP))
                    .child(self.field(Field::Hex, t, cx).flex_1().min_w_0())
                    .child(self.field(Field::Rgb, t, cx).flex_1().min_w_0()),
            )
            .child(
                div()
                    .flex()
                    .gap(px(GAP))
                    .child(
                        div()
                            .flex()
                            .w(px(CHIP_WIDTH))
                            .h(px(ACTION_HEIGHT))
                            .rounded_sm()
                            .overflow_hidden()
                            .child(compare(self.state.rgb(), "Current"))
                            .child(compare(previous, "Previous")),
                    )
                    .child(self.actions(t, cx).flex_1()),
            )
    }
}
