use super::*;
use std::sync::Arc;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[derive(Default)]
pub(super) struct Sampler {
    pub error: Option<&'static str>,
    pending: bool,
    session: Arc<()>,
}

type Selection = Result<Option<Rgb>, &'static str>;
const LABEL: &str = "Pick color from screen";
const ICON_SIZE: f32 = 14.;

#[cfg(any(target_os = "macos", target_os = "linux", test))]
fn normalized(channels: [f64; 3]) -> Rgb {
    let [r, g, b] = channels.map(|n| (n * f64::from(u8::MAX)).round() as u8);
    Rgb { r, g, b }
}

#[cfg(any(windows, test))]
fn colorref(value: u32) -> Rgb {
    // COLORREF is 0x00bbggrr, unlike a packed HTML color.
    let [r, g, b, _] = value.to_le_bytes();
    Rgb { r, g, b }
}

impl CompactColorPicker {
    fn completion(&self, w: &Window, cx: &Context<Self>) -> impl Fn(Selection) + use<> {
        let owner = cx.weak_entity();
        let window = w.to_async(cx);
        let session = Arc::downgrade(&self.sampler.session);
        move |result| {
            if session.upgrade().is_none() {
                return;
            }
            window
                .clone()
                .update(|w, cx| {
                    owner
                        .update(cx, |editor, cx| {
                            editor.sampler = Sampler::default();
                            match result {
                                Ok(Some(color)) => editor.edit(w, cx, |s| s.select(color)),
                                Ok(None) => {}
                                Err(message) => editor.sampler.error = Some(message),
                            }
                            cx.notify();
                        })
                        .ok();
                })
                .ok();
        }
    }

    #[cfg(any(windows, target_os = "linux"))]
    fn sample(&self, w: &Window, cx: &mut Context<Self>) {
        let finish = self.completion(w, cx);
        let session = Arc::downgrade(&self.sampler.session);
        let executor = cx.background_executor().clone();
        #[cfg(windows)]
        let task = executor.spawn_blocking(move || windows::pick(session));
        #[cfg(target_os = "linux")]
        let task = executor.clone().spawn(linux::pick(session, executor));
        cx.spawn_in(w, async move |_, _| finish(task.await))
            .detach();
    }

    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    pub(super) fn eyedropper(
        &self,
        t: PickerTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        button("sample-color", LABEL)
            .disabled(self.sampler.pending)
            .on_click(cx.listener(|this, _, w, cx| {
                this.flush(w, cx);
                this.sampler.pending = true;
                this.sampler.error = None;
                this.sample(w, cx);
                cx.notify();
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
    #[test]
    fn desktop_channel_formats_agree() {
        let expected = Rgb::from_hex(0x2f417f);
        assert_eq!(colorref(0x007f412f), expected);
        assert_eq!(normalized([47., 65., 127.].map(|v| v / 255.)), expected);
        assert_eq!(
            normalized([0x2f2f, 0x4141, 0x7f7f].map(|n| f64::from(n) / f64::from(u16::MAX))),
            expected
        );
        assert_eq!(normalized([0., 0.5, 1.]), Rgb::from_hex(0x0080ff));
    }

    #[gpui::test]
    fn failed_cancelled_and_late_samples_never_replace_a_preview(cx: &mut gpui::TestAppContext) {
        let (editor, ref mut cx) = cx.add_window_view(|w, cx| {
            let mut e = CompactColorPicker::new("#1234", w, cx);
            e.state.open_full();
            e
        });
        let begin = |cx: &mut gpui::VisualTestContext| {
            cx.update(|w, cx| {
                editor.update(cx, |e, cx| {
                    e.sampler.pending = true;
                    e.completion(w, cx)
                })
            })
        };
        begin(cx)(Err("No display"));
        editor.read_with(cx, |e, _| {
            assert_eq!(e.sampler.error, Some("No display"));
            assert!(!e.sampler.pending);
        });
        let cancelled = begin(cx);
        cancelled(Ok(None));
        cancelled(Ok(Some(Rgb::default())));
        editor.read_with(cx, |e, _| assert_eq!(e.state.value(), "#1234"));
        begin(cx)(Ok(Some(colorref(0x007f412f))));
        // The picker stores whole percentages. 0x44 rounds to 27%, encoded as 0x45.
        editor.read_with(cx, |e, _| assert_eq!(e.state.value(), "#2f417f45"));
        let late = begin(cx);
        cx.update(|w, cx| editor.update(cx, |e, cx| e.cancel(w, cx)));
        late(Ok(Some(Rgb::default())));
        editor.read_with(cx, |e, _| assert_eq!(e.state.value(), "#1234"));
    }
}
