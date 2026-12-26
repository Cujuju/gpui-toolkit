//! Text turned to read downward, for the rail.
use gpui::{
    App, Bounds, Font, FontStyle, Hsla, IntoElement, Pixels, SharedString, Styled, TextRun,
    TransformationMatrix, TruncateFrom, Window, canvas, px,
};

const ELLIPSIS: &str = "…";
/// Where the baseline sits in the line, close to common UI fonts.
const BASELINE: f32 = 0.76;
/// GPUI names the system font this way. SVG text needs a family it can find.
const SYSTEM_FONT: &str = ".SystemUIFont";
const FALLBACK_FAMILIES: &str = "Segoe UI, system-ui, sans-serif";

fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            other => out.push(other),
        }
    }
    out
}

/// GPUI text has no vertical mode, so this paints the line as an SVG turned a quarter clockwise.
pub(super) fn vertical_label(
    text: SharedString,
    font: Font,
    size: Pixels,
    max: Pixels,
    color: Hsla,
    window: &mut Window,
    _: &App,
) -> impl IntoElement + use<> {
    let run = |len: usize| TextRun {
        len,
        font: font.clone(),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let text = SharedString::from(text.replace('\n', " "));
    let (text, _) = window
        .text_system()
        .line_wrapper(font.clone(), size)
        .truncate_line(
            text.clone(),
            max,
            ELLIPSIS,
            &[run(text.len())],
            TruncateFrom::End,
        );
    let shaped = window
        .text_system()
        .shape_line(text.clone(), size, &[run(text.len())], None);
    let length = shaped.width().ceil();
    let line = (size * LINE_HEIGHT).ceil();
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| paint(&text, &font, size, bounds, color, window, cx),
    )
    .flex_none()
    .w(line)
    .h(length)
}

const LINE_HEIGHT: f32 = 1.3;

fn paint(
    text: &str,
    font: &Font,
    size: Pixels,
    bounds: Bounds<Pixels>,
    color: Hsla,
    window: &mut Window,
    cx: &App,
) {
    if text.is_empty() {
        return;
    }
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let size = f32::from(size);
    let family = match font.family.as_ref() {
        SYSTEM_FONT => FALLBACK_FAMILIES.to_owned(),
        family => format!("{}, {FALLBACK_FAMILIES}", escaped(family)),
    };
    let style = match font.style {
        FontStyle::Normal => "normal",
        FontStyle::Italic | FontStyle::Oblique => "italic",
    };
    // Turning clockwise puts the line's top on the right, so the baseline is measured from there.
    let baseline = width - (width - size) / 2.0 - size * BASELINE;
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}"><text xml:space="preserve" transform="translate({baseline} 0) rotate(90)" font-family="{family}" font-weight="{}" font-style="{style}" font-size="{size}" textLength="{height}">{}</text></svg>"#,
        font.weight.0,
        escaped(text),
    );
    // The atlas keys an SVG by its path, so the path carries everything that changes the image.
    let key = SharedString::from(format!("dock-label:{svg}"));
    let unit = TransformationMatrix::unit();
    // A label that cannot be drawn keeps its button, tooltip and accessible name.
    let _ = window.paint_svg(bounds, key, Some(svg.as_bytes()), unit, color, cx);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Glyph {
    ChevronLeft,
    ChevronRight,
    ChevronDown,
    Close,
    Pin,
    Unpinned,
    Detach,
    Attach,
}

impl Glyph {
    fn body(self) -> (&'static str, &'static str) {
        const STROKE: &str = r#"fill="none" stroke="black" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round""#;
        const FILL: &str = r#"fill="black" stroke="black" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round""#;
        const PIN: &str = "M5.5 2h5M6.5 2v5L4 9.5v1h8v-1L9.5 7V2M8 10.5V14.5";
        match self {
            Self::ChevronLeft => ("M10 3.5 5.5 8 10 12.5", STROKE),
            Self::ChevronRight => ("M6 3.5 10.5 8 6 12.5", STROKE),
            Self::ChevronDown => ("M3.5 6 8 10.5 12.5 6", STROKE),
            Self::Close => ("M4 4l8 8M12 4l-8 8", STROKE),
            Self::Pin => (PIN, FILL),
            Self::Unpinned => (PIN, STROKE),
            Self::Detach => ("M9 3h4v4M13 3 8 8M7 3H3v10h10V9", STROKE),
            Self::Attach => ("M12 8H8V4M8 8l5-5M7 3H3v10h10V9", STROKE),
        }
    }
}

/// A small line icon in `color`.
pub(super) fn glyph(glyph: Glyph, size: Pixels, color: Hsla) -> impl IntoElement + use<> {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            let (path, paint) = glyph.body();
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="{path}" {paint}/></svg>"#
            );
            let key = SharedString::from(format!("dock-glyph:{svg}"));
            let unit = TransformationMatrix::unit();
            let _ = window.paint_svg(bounds, key, Some(svg.as_bytes()), unit, color, cx);
        },
    )
    .flex_none()
    .size(size.max(px(1.)))
}
