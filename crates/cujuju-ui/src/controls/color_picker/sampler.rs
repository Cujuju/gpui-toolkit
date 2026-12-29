use super::*;
use block2::RcBlock;
use objc2_app_kit::{NSColor, NSColorSampler, NSColorSpace};

const LABEL: &str = "Pick color from screen";
const ICON_SIZE: f32 = 14.;

fn srgb(color: &NSColor) -> Option<Rgb> {
    let c = color.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
    let byte = |n: f64| (n * f64::from(u8::MAX)).round() as u8;
    Some(Rgb {
        r: byte(c.redComponent()),
        g: byte(c.greenComponent()),
        b: byte(c.blueComponent()),
    })
}

impl CompactColorPicker {
    fn selection_handler(&self, w: &Window, cx: &Context<Self>) -> RcBlock<dyn Fn(*mut NSColor)> {
        let owner = cx.weak_entity();
        let window = w.to_async(cx);
        let session = std::rc::Rc::downgrade(&self.session);
        RcBlock::new(move |color: *mut NSColor| {
            // AppKit lends the selected color for this callback, or nil on cancellation.
            let Some(color) = unsafe { color.as_ref() }.and_then(srgb) else {
                return;
            };
            if session.upgrade().is_none() {
                return;
            }
            window
                .clone()
                .update(|w, cx| {
                    owner
                        .update(cx, |editor, cx| editor.edit(w, cx, |s| s.select(color)))
                        .ok();
                })
                .ok();
        })
    }

    pub(super) fn eyedropper(
        &self,
        t: PickerTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        button("sample-color", LABEL)
            .on_click(cx.listener(|this, _, w, cx| {
                this.flush(w, cx);
                let handler = this.selection_handler(w, cx);
                // AppKit retains the sampler and block and calls back on the main thread.
                unsafe { NSColorSampler::new().showSamplerWithSelectionHandler(&handler) }
            }))
            .into_div()
            .tooltip(self.tip(LABEL))
            .flex_none()
            .size(px(ACTION_HEIGHT))
            .rounded(px(t.small_radius))
            .border_1()
            .border_color(t.border)
            .bg(t.surface_2)
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(ICON_SIZE))
            .child("💧")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[gpui::test]
    fn appkit_selection_keeps_alpha_and_ignores_cancelled_sessions(cx: &mut gpui::TestAppContext) {
        let (editor, ref mut cx) = cx.add_window_view(|w, cx| {
            let mut picker = CompactColorPicker::new("#fff8", w, cx);
            picker.state.open_full();
            picker
        });
        let callback = |cx: &mut gpui::VisualTestContext| {
            cx.update(|w, cx| editor.update(cx, |e, cx| e.selection_handler(w, cx)))
        };
        let color =
            NSColor::colorWithSRGBRed_green_blue_alpha(47. / 255., 65. / 255., 127. / 255., 1.);
        let sample = std::ptr::from_ref(&*color).cast_mut();
        let value = |cx: &mut gpui::VisualTestContext| {
            editor.read_with(cx, |e, _| e.state.value().to_owned())
        };
        callback(cx).call((std::ptr::null_mut(),));
        assert_eq!(value(cx), "#fff8");
        callback(cx).call((sample,));
        assert_eq!(value(cx), "#2f417f87");
        let stale = callback(cx);
        cx.update(|w, cx| editor.update(cx, |e, cx| e.cancel(w, cx)));
        stale.call((sample,));
        assert_eq!(value(cx), "#fff8");
    }
}
