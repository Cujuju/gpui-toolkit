use super::*;
const COLOR_FIELD_HEIGHT: f32 = 28.;
const COLOR_FIELD_PAD: f32 = 8.;
const OPACITY_PAD: f32 = 4.;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Field {
    Opacity,
    Hex,
    Rgb,
}
impl Field {
    pub(super) const ALL: [Self; 3] = [Self::Opacity, Self::Hex, Self::Rgb];
    fn label(self) -> &'static str {
        match self {
            Self::Opacity => "Opacity percent",
            Self::Hex => "Hex",
            Self::Rgb => "RGB",
        }
    }
    fn formatted(self, s: &PickerState) -> String {
        let Rgb { r, g, b } = s.rgb();
        match self {
            Self::Opacity => s.opacity().to_string(),
            Self::Hex => rgb_to_hex(s.rgb()).to_uppercase(),
            Self::Rgb => format!("{r}, {g}, {b}"),
        }
    }
    pub(super) fn input(
        self,
        state: &PickerState,
        w: &mut Window,
        cx: &mut Context<CompactColorPicker>,
    ) -> Entity<TextInput> {
        let input = cx.new(|cx| {
            TextInput::new(self.formatted(state), cx)
                .plain()
                .placeholder(match self {
                    Self::Hex => "Hex",
                    Self::Rgb => "R, G, B",
                    Self::Opacity => "",
                })
                .aria_label(self.label())
        });
        let focus = input.focus_handle(cx);
        cx.on_blur(&focus, w, move |this, w, cx| this.accept(self, w, cx))
            .detach();
        if self == Self::Opacity {
            cx.observe_in(&input, w, move |this, input, w, cx| {
                let input = input.read(cx);
                if input.focus_handle(cx).is_focused(w)
                    && !input.is_composing()
                    && let Some(value) = opacity(input.text())
                    && value != this.state.opacity()
                {
                    this.state.set_opacity(value);
                    cx.emit(ColorPickerEvent::Change(this.state.value().into()));
                    cx.notify();
                }
            })
            .detach();
        }
        input
    }
}
fn opacity(text: &str) -> Option<u8> {
    text.trim().parse().ok().filter(|&n| n <= PERCENT as u8)
}

impl CompactColorPicker {
    pub(super) fn field(&self, field: Field, t: PickerTokens, cx: &mut Context<Self>) -> Div {
        let input = self.fields[field as usize].clone();
        div()
            .on_mouse_down(MouseButton::Left, move |e, w, cx| {
                input.update(cx, |input, cx| input.press_padding(e, w, cx))
            })
            .debug_selector(move || field.label().into())
            .font_family(MONO)
            .text_color(t.text)
            .map(|d| {
                if field == Field::Opacity {
                    d.h(px(ACTION_HEIGHT)).px(px(OPACITY_PAD)).text_right()
                } else {
                    d.h(px(COLOR_FIELD_HEIGHT)).px(px(COLOR_FIELD_PAD))
                }
            })
            .rounded(px(t.small_radius))
            .border_1()
            .border_color(t.border)
            .bg(t.surface_2)
            .child(self.fields[field as usize].clone())
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, w, cx| {
                if e.keystroke.key == "enter" && !w.default_prevented() {
                    this.accept(field, w, cx);
                    cx.stop_propagation();
                }
            }))
    }
    pub(super) fn sync(&self, w: &mut Window, cx: &mut Context<Self>) {
        for field in Field::ALL {
            let input = &self.fields[field as usize];
            let text = field.formatted(&self.state);
            if input.read(cx).text() != text {
                input.update(cx, |input, cx| input.set_text(text, w, cx));
            }
        }
    }
    pub(super) fn flush(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        // Popover dismissal can restore focus before GPUI delivers the field's blur.
        for field in Field::ALL {
            self.accept(field, w, cx);
        }
    }
    fn accept(&mut self, field: Field, w: &mut Window, cx: &mut Context<Self>) {
        let input = self.fields[field as usize].read(cx);
        if input.is_composing() || input.text() == field.formatted(&self.state) {
            return;
        }
        let text = input.text().trim().to_owned();
        self.edit(w, cx, |s| {
            if field == Field::Opacity {
                if let Some(value) = opacity(&text) {
                    s.set_opacity(value)
                }
                return;
            }
            let color = if field == Field::Hex {
                let hex = text.strip_prefix('#').unwrap_or(&text);
                parse_color(&format!("#{hex}"))
                    .filter(|c| c.a == 1.)
                    .map(|c| c.rgb)
            } else {
                parse_rgb_input(&text)
            };
            if let Some(color) = color {
                s.select(color)
            }
        });
    }
}
