use super::*;

#[derive(Clone, Debug)]
struct Selection {
    value: String,
    hsv: Hsv,
    opacity: u8,
}

/// Each open panel checkpoints its input. Saved swatches are independent of Cancel.
pub struct PickerState {
    current: Selection,
    opened: Selection,
    before_full: Option<Selection>,
    saved: Vec<Rgb>,
}

impl PickerState {
    pub fn new(value: impl Into<String>) -> Self {
        let value = value.into();
        let parsed = parse_color(&value);
        let current = Selection {
            hsv: rgb_to_hsv(parsed.map(|c| c.rgb).unwrap_or_default()),
            opacity: alpha_percent(parsed),
            value,
        };
        Self {
            opened: current.clone(),
            current,
            before_full: None,
            saved: Vec::new(),
        }
    }
    pub fn value(&self) -> &str {
        &self.current.value
    }
    pub fn hsv(&self) -> Hsv {
        self.current.hsv
    }
    pub fn rgb(&self) -> Rgb {
        hsv_to_rgb(self.hsv())
    }
    pub fn opacity(&self) -> u8 {
        self.current.opacity
    }
    pub fn previous(&self) -> Option<Rgb> {
        self.before_full.as_ref().map(|cp| hsv_to_rgb(cp.hsv))
    }
    pub fn saved(&self) -> &[Rgb] {
        &self.saved
    }
    pub fn set_saved(&mut self, colors: Vec<Rgb>) {
        self.saved = colors
    }
    pub fn delete(&mut self, color: Rgb) {
        self.saved.retain(|&c| c != color)
    }
    pub fn select(&mut self, rgb: Rgb) {
        self.preview(carry_hsv(rgb_to_hsv(rgb), self.hsv()));
    }
    pub fn preview(&mut self, hsv: Hsv) {
        self.current.hsv = hsv;
        self.current.value = with_alpha(hsv_to_hex(hsv), self.opacity().into());
    }
    pub fn set_opacity(&mut self, opacity: u8) {
        self.current.opacity = opacity.min(PERCENT as u8);
        self.preview(self.hsv());
    }
    pub fn open_full(&mut self) {
        self.before_full.get_or_insert_with(|| self.current.clone());
    }
    pub fn add(&mut self) {
        let color = self.rgb();
        self.delete(color);
        self.saved.insert(0, color);
        self.before_full = None;
        self.preview(self.hsv());
    }
    /// Returns true when the outer panel should close.
    pub fn cancel(&mut self) -> bool {
        if let Some(cp) = self.before_full.take() {
            self.current = cp;
            false
        } else {
            self.current = self.opened.clone();
            true
        }
    }
    pub fn commit(&mut self) {
        self.before_full = None;
        self.opened = self.current.clone();
    }
}
