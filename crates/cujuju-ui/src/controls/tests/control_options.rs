//! Direct behavior tests for control options covered by issue #73.

use super::*;
use crate::{
    a11y::test_probe::{ObservedNode, capture},
    controls::*,
    input::bind_input_keys,
};
use cujuju_core::number::NumberSpec;
use gpui::{
    Bounds, DevicePixels, Font, FontId, FontMetrics, FontRun, GlyphId, LineLayout, NoopTextSystem,
    Pixels, PlatformTextSystem, RenderGlyphParams, Role, Size, TextRenderingMode, size,
};
use std::{
    borrow::Cow,
    sync::{Arc, Mutex},
};

const CUSTOM_VALUE_WIDTH: f32 = 120.;
const CUSTOM_HEIGHT: f32 = 44.;
const CUSTOM_BUTTON_WIDTH: f32 = 48.;
const CUSTOM_SEGMENT_WIDTH: f32 = 72.;
const CUSTOM_FONT_SIZE: f32 = 22.;
const RESET_TARGET: f64 = 3.;

struct RecordingTextSystem {
    inner: NoopTextSystem,
    lines: Mutex<Vec<(String, Pixels)>>,
}

impl RecordingTextSystem {
    fn new() -> Self {
        Self {
            inner: NoopTextSystem::new(),
            lines: Mutex::new(Vec::new()),
        }
    }

    fn take(&self) -> Vec<(String, Pixels)> {
        std::mem::take(&mut *self.lines.lock().unwrap())
    }
}

impl PlatformTextSystem for RecordingTextSystem {
    fn add_fonts(&self, fonts: Vec<Cow<'static, [u8]>>) -> gpui::Result<()> {
        self.inner.add_fonts(fonts)
    }

    fn all_font_names(&self) -> Vec<String> {
        self.inner.all_font_names()
    }

    fn font_id(&self, descriptor: &Font) -> gpui::Result<FontId> {
        self.inner.font_id(descriptor)
    }

    fn font_metrics(&self, font_id: FontId) -> FontMetrics {
        self.inner.font_metrics(font_id)
    }

    fn typographic_bounds(&self, font_id: FontId, glyph_id: GlyphId) -> gpui::Result<Bounds<f32>> {
        self.inner.typographic_bounds(font_id, glyph_id)
    }

    fn advance(&self, font_id: FontId, glyph_id: GlyphId) -> gpui::Result<Size<f32>> {
        self.inner.advance(font_id, glyph_id)
    }

    fn glyph_for_char(&self, font_id: FontId, ch: char) -> Option<GlyphId> {
        self.inner.glyph_for_char(font_id, ch)
    }

    fn glyph_raster_bounds(
        &self,
        params: &RenderGlyphParams,
    ) -> gpui::Result<Bounds<DevicePixels>> {
        self.inner.glyph_raster_bounds(params)
    }

    fn rasterize_glyph(
        &self,
        params: &RenderGlyphParams,
        raster_bounds: Bounds<DevicePixels>,
    ) -> gpui::Result<(Size<DevicePixels>, Vec<u8>)> {
        self.inner.rasterize_glyph(params, raster_bounds)
    }

    fn layout_line(&self, text: &str, font_size: Pixels, runs: &[FontRun]) -> LineLayout {
        self.lines
            .lock()
            .unwrap()
            .push((text.to_owned(), font_size));
        self.inner.layout_line(text, font_size, runs)
    }

    fn recommended_rendering_mode(&self, font_id: FontId, font_size: Pixels) -> TextRenderingMode {
        self.inner.recommended_rendering_mode(font_id, font_size)
    }
}

fn text_cx() -> (Arc<RecordingTextSystem>, TestAppContext) {
    let text = Arc::new(RecordingTextSystem::new());
    let cx = TestAppContext::builder()
        .with_text_system(text.clone())
        .build();
    (text, cx)
}

fn spec() -> NumberSpec {
    NumberSpec {
        min: 0.,
        max: 20.,
        ..NumberSpec::default()
    }
}

fn bounds(cx: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is rendered"))
}

fn find_node<'a>(nodes: &'a [ObservedNode], role: Role, label: &str) -> &'a ObservedNode {
    nodes
        .iter()
        .find(|node| node.role == role && node.label.as_deref() == Some(label))
        .unwrap_or_else(|| panic!("missing {role:?} {label:?} in {nodes:#?}"))
}

#[test]
fn number_picker_geometry_and_font_size_overrides() {
    let (text, mut app) = text_cx();
    let (_, ref mut cx) = open(&mut app, (), |(), _, _| {
        number_picker("qty", "Quantity", 5., spec(), |_, _, _| {})
            .value_width(CUSTOM_VALUE_WIDTH)
            .height(CUSTOM_HEIGHT)
            .button_width(CUSTOM_BUTTON_WIDTH)
            .font_size(CUSTOM_FONT_SIZE)
            .segments([NumberSegment::new("custom", "X", "Custom", |_, _, _| {})
                .width(CUSTOM_SEGMENT_WIDTH)])
            .into_any_element()
    });
    assert_eq!(
        bounds(cx, "number-value").size,
        size(px(CUSTOM_VALUE_WIDTH), px(CUSTOM_HEIGHT))
    );
    assert_eq!(
        bounds(cx, "number-inc").size,
        size(px(CUSTOM_BUTTON_WIDTH), px(CUSTOM_HEIGHT))
    );
    assert_eq!(
        bounds(cx, "number-dec").size,
        size(px(CUSTOM_BUTTON_WIDTH), px(CUSTOM_HEIGHT))
    );
    assert_eq!(
        bounds(cx, "number-segment-custom").size,
        size(px(CUSTOM_SEGMENT_WIDTH), px(CUSTOM_HEIGHT))
    );
    let lines = text.take();
    assert!(
        lines
            .iter()
            .any(|(label, size)| label == "5" && *size == px(CUSTOM_FONT_SIZE)),
        "expected value text at {CUSTOM_FONT_SIZE}px in {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|(label, size)| label == "+" && *size == px(CUSTOM_FONT_SIZE)),
        "expected step button text at {CUSTOM_FONT_SIZE}px in {lines:?}"
    );
}

#[gpui::test]
fn number_picker_non_editable_blocks_typing_but_keeps_stepping(cx: &mut TestAppContext) {
    cx.update(bind_input_keys);
    let (view, ref mut cx) = open(cx, (5., Log::<f64>::default()), |(value, log), _, cx| {
        let view = cx.entity();
        let log = log.clone();
        number_picker("qty", "Quantity", *value, spec(), move |next, _, cx| {
            log.push(next);
            view.update(cx, |view, cx| {
                view.state.0 = next;
                cx.notify();
            });
        })
        .editable(false)
        .into_any_element()
    });
    let log = view.read_with(cx, |view, _| view.state.1.clone());

    click(cx, "number-value");
    cx.simulate_input("12");
    press(cx, "enter");
    assert!(log.take().is_empty());
    assert!(!a11y_tree(cx).contains("TextInput"));

    for key in ["enter", "space", "f2"] {
        press(cx, key);
        cx.simulate_input("9");
        press(cx, "enter");
    }
    assert!(log.take().is_empty());
    assert!(!a11y_tree(cx).contains("TextInput"));

    press(cx, "up");
    click(cx, "number-inc");
    assert_eq!(log.take(), [6., 7.]);
}

#[test]
fn number_picker_zero_label_display_value_and_range_format() {
    let (text, mut app) = text_cx();
    let (view, ref mut cx) = open(&mut app, 0., |value, _, cx| {
        let view = cx.entity();
        number_picker("qty", "Quantity", *value, spec(), move |next, _, cx| {
            view.update(cx, |view, cx| {
                view.state = next;
                cx.notify();
            });
        })
        .suffix("ms")
        .zero_label("Off")
        .display_value(|v| format!("{v:.0} units").into())
        .range_format(|v, min, max| format!("range:{v}:{min}:{max}").into())
        .into_any_element()
    });

    let (_, nodes) = capture(cx);
    assert_eq!(
        find_node(&nodes, Role::SpinButton, "Quantity")
            .value
            .as_deref(),
        Some("Off")
    );
    let lines: Vec<String> = text.take().into_iter().map(|(label, _)| label).collect();
    assert!(lines.iter().any(|label| label == "Off"), "{lines:?}");
    assert!(
        lines.iter().any(|label| label == "range:0:0:20"),
        "{lines:?}"
    );
    assert!(!lines.iter().any(|label| label == "ms"), "{lines:?}");
    assert!(!lines.iter().any(|label| label == "0 units"), "{lines:?}");

    click(cx, "number-inc");
    assert_eq!(view.read_with(cx, |view, _| view.state), 1.);
    let (_, nodes) = capture(cx);
    assert_eq!(
        find_node(&nodes, Role::SpinButton, "Quantity")
            .value
            .as_deref(),
        Some("1 units")
    );
    let lines: Vec<String> = text.take().into_iter().map(|(label, _)| label).collect();
    assert!(lines.iter().any(|label| label == "1 units"), "{lines:?}");
    assert!(lines.iter().any(|label| label == "ms"), "{lines:?}");
    assert!(
        lines.iter().any(|label| label == "range:1:0:20"),
        "{lines:?}"
    );
    assert!(!lines.iter().any(|label| label == "Off"), "{lines:?}");
}

#[test]
fn number_picker_step_labels_and_reset_with() {
    let (text, mut app) = text_cx();
    let (view, ref mut cx) = open(
        &mut app,
        (0., Log::<f64>::default()),
        |(value, log), _, cx| {
            let view = cx.entity();
            let log = log.clone();
            number_picker("qty", "Quantity", *value, spec(), move |next, _, cx| {
                log.push(next);
                view.update(cx, |view, cx| {
                    view.state.0 = next;
                    cx.notify();
                });
            })
            .step_labels("Fewer lots", "More lots")
            .reset_with(RESET_TARGET, "RST", "Restore default")
            .into_any_element()
        },
    );
    let log = view.read_with(cx, |view, _| view.state.1.clone());

    let (tree, nodes) = capture(cx);
    // At min bound (0), only decrease is disabled, proving labels are not swapped.
    assert!(find_node(&nodes, Role::Button, "Fewer lots").disabled);
    assert!(!find_node(&nodes, Role::Button, "More lots").disabled);
    assert!(!find_node(&nodes, Role::Button, "Restore default").disabled);
    assert!(!tree.contains("\"Decrease\""), "{tree}");
    assert!(!tree.contains("\"Increase\""), "{tree}");
    assert!(!tree.contains("\"Reset\""), "{tree}");
    let lines: Vec<String> = text.take().into_iter().map(|(label, _)| label).collect();
    assert!(lines.iter().any(|label| label == "RST"), "{lines:?}");

    click(cx, "number-segment-reset");
    assert_eq!(log.take(), [RESET_TARGET]);
    let (_, nodes) = capture(cx);
    assert!(find_node(&nodes, Role::Button, "Restore default").disabled);
    click(cx, "number-segment-reset");
    assert!(log.take().is_empty());
}

#[test]
fn collapsible_uppercase_and_title_content() {
    let (text, mut app) = text_cx();
    let (_, ref mut cx) = open(&mut app, (), |(), _, _| {
        collapsible("upper", "Filters", |_, _| div())
            .uppercase()
            .into_any_element()
    });
    let lines: Vec<String> = text.take().into_iter().map(|(label, _)| label).collect();
    assert!(lines.iter().any(|label| label == "FILTERS"), "{lines:?}");
    assert!(!lines.iter().any(|label| label == "Filters"), "{lines:?}");
    assert!(a11y_tree(cx).contains("\"Filters\""));

    let (text, mut app) = text_cx();
    let (_, ref mut cx) = open(&mut app, (), |(), _, _| {
        collapsible("custom", "Filters", |_, _| {
            div().h(px(20.)).debug_selector(|| "body".into())
        })
        .keep_mounted(false)
        .title_content(
            div()
                .debug_selector(|| "custom-title".into())
                .child("Custom Heading"),
        )
        .into_any_element()
    });
    let header = bounds(cx, "Filters-header");
    let custom = bounds(cx, "custom-title");
    assert!(
        header.contains(&custom.center()),
        "{custom:?} in {header:?}"
    );
    let lines: Vec<String> = text.take().into_iter().map(|(label, _)| label).collect();
    assert!(
        lines.iter().any(|label| label == "Custom Heading"),
        "{lines:?}"
    );
    assert!(!lines.iter().any(|label| label == "Filters"), "{lines:?}");
    let tree = a11y_tree(cx);
    assert!(tree.contains("\"Filters\""), "{tree}");
    assert!(cx.debug_bounds("body").is_some());
    click(cx, "custom-title");
    assert!(cx.debug_bounds("body").is_none());
}
