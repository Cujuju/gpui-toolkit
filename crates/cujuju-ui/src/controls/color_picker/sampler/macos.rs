use super::*;
use block2::RcBlock;
use objc2_app_kit::{NSColor, NSColorSampler, NSColorSpace};
fn srgb(color: &NSColor) -> Option<Rgb> {
    let c = color.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
    Some(normalized([
        c.redComponent(),
        c.greenComponent(),
        c.blueComponent(),
    ]))
}

impl CompactColorPicker {
    fn selection_handler(&self, w: &Window, cx: &Context<Self>) -> RcBlock<dyn Fn(*mut NSColor)> {
        let finish = self.completion(w, cx);
        RcBlock::new(move |color: *mut NSColor| {
            // AppKit lends the selected color for this callback, or nil on cancellation.
            finish(Ok(unsafe { color.as_ref() }.and_then(srgb)));
        })
    }

    pub(super) fn sample(&self, w: &Window, cx: &Context<Self>) {
        let handler = self.selection_handler(w, cx);
        // AppKit retains the sampler and block and calls back on the main thread.
        unsafe { NSColorSampler::new().showSamplerWithSelectionHandler(&handler) }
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
