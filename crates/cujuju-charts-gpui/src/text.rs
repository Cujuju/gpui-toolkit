// Ported from TradingView Lightweight Charts (Apache-2.0); changed: rewritten for GPUI. See ../../cujuju-charts/UPSTREAM.md.
//! Single lines of text, centred on the height of capitals and digits.

use gpui::{
    App, FontWeight, Hsla, Pixels, Point, ShapedLine, TextAlign, TextRun, Window, point, px,
};
use gpui::{Font, Rgba, SharedString};

/// Upstream switches from white to black text above this brightness.
const DARK_TEXT_ABOVE: f32 = 160.0 / 255.0;

/// Black or white, whichever reads better on `background`.
pub fn text_on(background: Hsla) -> Hsla {
    let Rgba { r, g, b, .. } = background.into();
    let brightness = 0.199 * r + 0.687 * g + 0.114 * b;
    if brightness > DARK_TEXT_ABOVE {
        gpui::black()
    } else {
        gpui::white()
    }
}

/// Text in the chart's font.
#[derive(Clone)]
pub struct ChartText {
    font: Font,
    size: Pixels,
}

impl ChartText {
    pub(crate) fn new(font: Font, size: Pixels) -> Self {
        Self { font, size }
    }

    pub fn shape(&self, text: impl Into<SharedString>, color: Hsla, window: &Window) -> ShapedLine {
        self.shape_in(self.font.clone(), text.into(), color, window)
    }

    pub(crate) fn shape_bold(&self, text: &str, color: Hsla, window: &Window) -> ShapedLine {
        let mut font = self.font.clone();
        font.weight = FontWeight::BOLD;
        self.shape_in(font, text.to_owned().into(), color, window)
    }

    fn shape_in(&self, font: Font, text: SharedString, color: Hsla, window: &Window) -> ShapedLine {
        let run = TextRun {
            len: text.len(),
            font,
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        window
            .text_system()
            .shape_line(text, self.size, &[run], None)
    }

    /// Paints a line of digits or capitals from `left_middle` to the right.
    pub fn paint(
        &self,
        line: &ShapedLine,
        left_middle: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let baseline = left_middle.y + self.cap_height(window) / 2.0;
        self.paint_on(line, point(left_middle.x, baseline), window, cx);
    }

    /// The same for time labels, whose middle also counts descenders, as in "Apr".
    pub(crate) fn paint_time(
        &self,
        line: &ShapedLine,
        left_middle: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let baseline = left_middle.y + (self.cap_height(window) - self.descent(window)) / 2.0;
        self.paint_on(line, point(left_middle.x, baseline), window, cx);
    }

    fn paint_on(
        &self,
        line: &ShapedLine,
        baseline: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let system = window.text_system();
        let ascent = system.ascent(system.resolve_font(&self.font), self.size);
        let height = ascent + self.descent(window);
        let origin = point(baseline.x, baseline.y - ascent);
        // GPUI reports a glyph it cannot rasterize; the chart is still usable without it.
        let _ = line.paint(origin, height, TextAlign::Left, None, window, cx);
    }

    fn cap_height(&self, window: &Window) -> Pixels {
        let system = window.text_system();
        system.cap_height(system.resolve_font(&self.font), self.size)
    }

    fn descent(&self, window: &Window) -> Pixels {
        let system = window.text_system();
        system
            .descent(system.resolve_font(&self.font), self.size)
            .abs()
    }
}

pub(crate) fn width(line: &ShapedLine) -> f64 {
    f64::from(f32::from(line.width()))
}

pub(crate) fn pixels(value: f64) -> Pixels {
    px(value as f32)
}
