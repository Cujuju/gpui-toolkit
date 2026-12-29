use super::*;

const CELL: f32 = 18.;
const SPACING: f32 = 3.;

const GRID: f32 = (CELL + SPACING) * COLUMNS as f32 - SPACING;
const CELL_RADIUS: f32 = 3.;
const GRAY_GAP: f32 = 6.;
const CELL_BORDER_ALPHA: f32 = 0.15;
const PLUS_SIZE: f32 = 16.;
const MENU_WIDTH: f32 = 100.;
const MENU_SAMPLE: f32 = 14.;
const MENU_FONT: f32 = 11.;
const TRACK_HEIGHT: f32 = 8.;
const THUMB_SIZE: f32 = 15.;
const PERCENT_WIDTH: f32 = 36.;

impl CompactColorPicker {
    fn saved_menu(
        &self,
        color: Rgb,
        position: gpui::Point<gpui::Pixels>,
        t: PickerTokens,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let fill = rgb(color.packed());
        let owner = cx.weak_entity();
        let delete = MenuItem::new("Delete", move |_, cx| {
            owner
                .update(cx, |this, cx| {
                    this.state.delete(color);
                    cx.emit(ColorPickerEvent::Saved(this.state.saved().to_vec()));
                    cx.notify();
                })
                .ok();
        })
        .danger();
        let options = ContextMenuOptions::new([MenuEntry::Item(delete)])
            .solid()
            .with_style(crate::context_menu::ContextMenuStyle {
                panel: gpui::StyleRefinement::default()
                    .px_0()
                    .py(px(t.small_gap))
                    .rounded(px(t.small_radius))
                    .bg(t.surface)
                    .border_color(t.border),
                row: gpui::StyleRefinement::default()
                    .px(px(t.pad))
                    .py(px(6.))
                    .text_size(px(t.font_size)),
                danger: gpui::StyleRefinement::default().text_color(rgb(0xef4444)),
                ..Default::default()
            })
            .consume_outside_press()
            .min_width(px(MENU_WIDTH))
            .header(move |_, _| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(GRAY_GAP))
                    .px(px(t.pad))
                    .py(px(t.small_gap))
                    .child(
                        div()
                            .size(px(MENU_SAMPLE))
                            .rounded(px(2.))
                            .border_1()
                            .border_color(t.border)
                            .bg(fill),
                    )
                    .font_family(MONO)
                    .text_size(px(MENU_FONT))
                    .text_color(t.muted)
                    .child(rgb_to_hex(color).to_uppercase())
                    .into_any_element()
            });
        self.menu
            .update(cx, |m, cx| m.open(position, options, w, cx));
    }
    fn swatches(
        &self,
        colors: &[Rgb],
        group: &'static str,
        t: PickerTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let active = self.state.rgb();
        let mut grid = div().flex().flex_wrap().w(px(GRID)).gap(px(SPACING));
        for (i, &color) in colors.iter().enumerate() {
            let selected = active == color;
            let hex = rgb_to_hex(color);
            let label = if group == "saved" {
                format!("Saved colour {hex}")
            } else {
                hex.clone()
            };
            let fill = rgb(color.packed());
            let cell = button((group, i), hex.clone())
                .on_click(cx.listener(move |this, _, w, cx| this.edit(w, cx, |s| s.select(color))))
                .into_div()
                .aria_label(label)
                .aria_toggled(selected.into())
                .tooltip(self.tip(hex))
                .size(px(CELL))
                .flex_none()
                .rounded(px(CELL_RADIUS))
                .bg(fill)
                .border_1()
                .border_color(
                    gpui::Hsla::from(fill).blend(gpui::white().opacity(CELL_BORDER_ALPHA)),
                )
                .when(selected, |d| d.border_2().border_color(gpui::white()))
                .hover(move |s| s.border_color(t.text))
                .focus_visible(move |s| s.border_color(t.accent))
                .when(group == "saved", |d| {
                    d.on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, e: &gpui::MouseDownEvent, w, cx| {
                            cx.stop_propagation();
                            this.saved_menu(color, e.position, t, w, cx);
                        }),
                    )
                });
            grid = grid.child(cell);
        }
        grid
    }
    pub(super) fn compact(&self, t: PickerTokens, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let rule = || div().h(px(1.)).bg(t.border);
        let mut body = div().w(px(GRID + 2. * t.pad));
        if self.colors {
            let plus = button("add-color", "Add custom color")
                .on_click(cx.listener(|this, _, w, cx| this.open_full(w, cx)))
                .into_div()
                .flex_none()
                .size(px(CELL))
                .bg(t.surface_2)
                .rounded(px(CELL_RADIUS))
                .text_size(px(PLUS_SIZE))
                .text_color(t.dim)
                .tooltip(self.tip("Add custom color"))
                .border_1()
                .border_color(t.border_hover)
                .hover(move |s| s.border_color(t.text))
                .focus_visible(move |s| s.border_color(t.accent))
                .flex()
                .items_center()
                .justify_center()
                .child("+");
            body = body
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(GRAY_GAP))
                        .child(self.swatches(&self.gray, "gray", t, cx))
                        .child(self.swatches(&self.main, "palette", t, cx)),
                )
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
                .step(1.)
                .with_style(opacity_style(t));
                body = body.child(rule()).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(t.small_gap))
                        .text_color(t.dim)
                        .child("Opacity")
                        .child(
                            div()
                                .relative()
                                .flex_1()
                                .min_w_0()
                                .child(opacity)
                                .child(surfaces::Touch::Opacity.target(cx)),
                        )
                        .child(self.field(Field::Opacity, t, cx).w(px(PERCENT_WIDTH)))
                        .child("%"),
                );
            }
            body = body.child(rule());
        }
        for section in &self.sections {
            body = body.child(section(w, cx)).child(rule())
        }
        body.child(self.actions(t, cx))
    }
}

pub(super) fn opacity_style(t: PickerTokens) -> crate::slider::SliderStyle {
    crate::slider::SliderStyle {
        track_height: px(TRACK_HEIGHT),
        thumb_size: px(THUMB_SIZE),
        fill: Some(t.accent.into()),
        thumb: Some(t.accent.into()),
        ..Default::default()
    }
}
