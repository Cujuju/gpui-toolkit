use super::*;

const CELL: f32 = 18.;
const SPACING: f32 = 3.;

const GRID: f32 = (CELL + SPACING) * COLUMNS as f32 - SPACING;
const WIDTH: f32 = GRID + 2. * (PAD + BORDER);
const PERCENT_WIDTH: f32 = 36.;

impl CompactColorPicker {
    fn swatches(
        &self,
        colors: &[Rgb],
        group: &'static str,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let active = self.state.rgb();
        let mut grid = div().flex().flex_wrap().w(px(GRID)).gap(px(SPACING));
        for (i, &color) in colors.iter().enumerate() {
            let selected = active == color;
            let cell = button((group, i), rgb_to_hex(color))
                .on_click(cx.listener(move |this, _, w, cx| this.edit(w, cx, |s| s.select(color))))
                .into_div()
                .size(px(CELL))
                .flex_none()
                .rounded(px(SPACING))
                .bg(rgb(color.packed()))
                .border_1()
                .border_color(t.border)
                .when(selected, |d| {
                    d.border_2()
                        .border_color(crate::glass::readable(t.text, rgb(color.packed()).into()))
                })
                .hover(move |s| s.border_color(t.text))
                .focus_visible(move |s| s.border_color(t.accent))
                .when(group == "saved", |d| {
                    d.on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, e: &gpui::MouseDownEvent, w, cx| {
                            cx.stop_propagation();
                            let owner = cx.weak_entity();
                            let delete = MenuItem::new("Delete", move |_, cx| {
                                owner
                                    .update(cx, |this, cx| {
                                        this.state.delete(color);
                                        cx.emit(ColorPickerEvent::Saved(
                                            this.state.saved().to_vec(),
                                        ));
                                        cx.notify();
                                    })
                                    .ok();
                            })
                            .danger();
                            let options = ContextMenuOptions::new([MenuEntry::Item(delete)]);
                            this.menu
                                .update(cx, |m, cx| m.open(e.position, options, w, cx));
                        }),
                    )
                });
            grid = grid.child(cell);
        }
        grid
    }
    pub(super) fn compact(&self, t: Theme, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let rule = || div().h(px(BORDER)).bg(t.border);
        let plus = button("add-color", "Add custom color")
            .on_click(cx.listener(|this, _, w, cx| this.open_full(w, cx)))
            .into_div()
            .flex_none()
            .size(px(CELL))
            .bg(t.surface_2)
            .rounded_sm()
            .border_1()
            .border_color(t.border)
            .hover(move |s| s.border_color(t.text))
            .focus_visible(move |s| s.border_color(t.accent))
            .flex()
            .items_center()
            .justify_center()
            .child("+");
        let mut body = div()
            .w(px(WIDTH))
            .child(self.swatches(&TV_PALETTE_ROW1, "gray", t, cx))
            .child(self.swatches(&TV_PALETTE_MAIN, "palette", t, cx))
            .child(rule())
            .child(
                self.swatches(self.state.saved(), "saved", t, cx)
                    .child(plus),
            );
        if self.alpha {
            let owner = cx.weak_entity();
            let opacity = slider(
                "alpha",
                "Opacity",
                self.state.opacity().into(),
                0.0..=PERCENT,
                move |value, w, cx| {
                    owner
                        .update(cx, |this, cx| {
                            this.edit(w, cx, |s| s.set_opacity(value.round() as u8))
                        })
                        .ok();
                },
            )
            .step(1.);
            body = body.child(rule()).child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child("Opacity")
                    .child(div().flex_1().min_w_0().child(opacity))
                    .child(self.field(Field::Opacity, t, cx).w(px(PERCENT_WIDTH)))
                    .child("%"),
            );
        }
        for section in &self.sections {
            body = body.child(rule()).child(section(w, cx))
        }
        body.child(rule()).child(self.actions(t, cx))
    }
}
