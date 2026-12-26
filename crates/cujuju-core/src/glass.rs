//! Tint controls for glass menus.

use serde_json::Value;
use std::ops::RangeInclusive;

/// Percentages are stored as whole numbers and blur in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuTintKnobs {
    pub darken: f32,
    pub alpha: f32,
    pub saturate: f32,
    pub backdrop_saturate: f32,
    pub blur: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TintKnob {
    Darken,
    Alpha,
    Saturate,
    BackdropSaturate,
    Blur,
}

impl TintKnob {
    pub const ALL: [Self; 5] = [
        Self::Darken,
        Self::Alpha,
        Self::Saturate,
        Self::BackdropSaturate,
        Self::Blur,
    ];

    pub fn range(self) -> RangeInclusive<f32> {
        match self {
            Self::Darken => 0. ..=60.,
            Self::Alpha => 5. ..=50.,
            Self::Saturate | Self::BackdropSaturate => 0. ..=2.,
            Self::Blur => 0. ..=30.,
        }
    }

    pub fn step(self) -> f32 {
        match self {
            Self::Saturate | Self::BackdropSaturate => 0.05,
            Self::Darken | Self::Alpha | Self::Blur => 1.,
        }
    }

    pub fn format(self, value: f32) -> String {
        match self {
            Self::Darken | Self::Alpha => format!("{value:.0}%"),
            Self::Saturate | Self::BackdropSaturate => format!("{value:.2}"),
            Self::Blur => format!("{value:.0}px"),
        }
    }

    /// The key used in saved settings.
    fn key(self) -> &'static str {
        match self {
            Self::Darken => "darken",
            Self::Alpha => "alpha",
            Self::Saturate => "saturate",
            Self::BackdropSaturate => "backdropSaturate",
            Self::Blur => "blur",
        }
    }
}

const fn knobs(
    darken: f32,
    alpha: f32,
    saturate: f32,
    backdrop_saturate: f32,
    blur: f32,
) -> MenuTintKnobs {
    MenuTintKnobs {
        darken,
        alpha,
        saturate,
        backdrop_saturate,
        blur,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuTintPreset {
    SmokedNavy,
    Frost,
    Vapor,
    Ink,
    Stone,
}

impl MenuTintPreset {
    pub const ALL: [Self; 5] = [
        Self::SmokedNavy,
        Self::Frost,
        Self::Vapor,
        Self::Ink,
        Self::Stone,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::SmokedNavy => "Smoked Navy",
            Self::Frost => "Frost",
            Self::Vapor => "Vapor",
            Self::Ink => "Ink",
            Self::Stone => "Stone",
        }
    }

    pub fn knobs(self) -> MenuTintKnobs {
        match self {
            Self::SmokedNavy => knobs(35., 35., 1., 0.8, 10.),
            Self::Frost => knobs(15., 50., 0.4, 0.5, 14.),
            Self::Vapor => knobs(25., 22., 0.8, 1., 18.),
            Self::Ink => knobs(55., 45., 1.4, 1.4, 8.),
            Self::Stone => knobs(40., 40., 0., 0., 4.),
        }
    }

    /// Distinct preset values for one control, in order. The first preset with a value owns it.
    pub fn ticks(knob: TintKnob) -> Vec<(f32, Self)> {
        let mut ticks: Vec<(f32, Self)> = Vec::new();
        for preset in Self::ALL {
            let value = preset.knobs().get(knob);
            if !ticks.iter().any(|(seen, _)| *seen == value) {
                ticks.push((value, preset));
            }
        }
        ticks.sort_by(|a, b| a.0.total_cmp(&b.0));
        ticks
    }
}

impl Default for MenuTintKnobs {
    fn default() -> Self {
        MenuTintPreset::SmokedNavy.knobs()
    }
}

impl MenuTintKnobs {
    pub fn get(self, knob: TintKnob) -> f32 {
        match knob {
            TintKnob::Darken => self.darken,
            TintKnob::Alpha => self.alpha,
            TintKnob::Saturate => self.saturate,
            TintKnob::BackdropSaturate => self.backdrop_saturate,
            TintKnob::Blur => self.blur,
        }
    }

    pub fn set(&mut self, knob: TintKnob, value: f32) {
        *match knob {
            TintKnob::Darken => &mut self.darken,
            TintKnob::Alpha => &mut self.alpha,
            TintKnob::Saturate => &mut self.saturate,
            TintKnob::BackdropSaturate => &mut self.backdrop_saturate,
            TintKnob::Blur => &mut self.blur,
        } = value;
    }

    /// Clamps each value. A value that is not finite returns to its default.
    pub fn normalized(self) -> Self {
        let mut result = Self::default();
        for knob in TintKnob::ALL {
            let value = self.get(knob);
            if value.is_finite() {
                result.set(
                    knob,
                    value.clamp(*knob.range().start(), *knob.range().end()),
                );
            }
        }
        result
    }

    /// The preset these values match exactly.
    pub fn preset(self) -> Option<MenuTintPreset> {
        MenuTintPreset::ALL
            .into_iter()
            .find(|preset| preset.knobs() == self)
    }

    /// Reads saved settings. Missing or invalid fields use their defaults.
    pub fn from_json(text: &str) -> Option<Self> {
        let saved: Value = serde_json::from_str(text).ok()?;
        let mut result = Self::default();
        for knob in TintKnob::ALL {
            if let Some(value) = saved.get(knob.key()).and_then(Value::as_f64) {
                result.set(knob, value as f32);
            }
        }
        Some(result.normalized())
    }

    pub fn to_json(self) -> String {
        let knobs = self.normalized();
        TintKnob::ALL
            .into_iter()
            .map(|knob| {
                // Through text, so 0.8 is not saved as 0.800000011920929.
                let value = knobs.get(knob).to_string().parse::<f64>();
                (
                    knob.key().to_owned(),
                    Value::from(value.unwrap_or_default()),
                )
            })
            .collect::<Value>()
            .to_string()
    }

    /// The opaque menu color for a host surface, as red, green and blue from 0 to 1.
    pub fn tint(self, surface: [f32; 3]) -> [f32; 3] {
        let knobs = self.normalized();
        let max = surface.into_iter().fold(f32::MIN, f32::max);
        let min = surface.into_iter().fold(f32::MAX, f32::min);
        let lightness = (max + min) / 2.;
        let range = 1. - (2. * lightness - 1.).abs();
        // Channels spread from the lightness in proportion to saturation, up to full saturation.
        let limit = if max > min {
            range / (max - min)
        } else {
            f32::MAX
        };
        let spread = knobs.saturate.min(limit);
        let keep = 1. - knobs.darken / 100.;
        surface.map(|channel| (lightness + (channel - lightness) * spread) * keep)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: [f32; 3], expected: [f32; 3]) {
        for (a, e) in actual.into_iter().zip(expected) {
            assert!((a - e).abs() < 0.001, "{actual:?} != {expected:?}");
        }
    }

    #[test]
    fn default_is_the_smoked_navy_preset() {
        assert_eq!(
            MenuTintKnobs::default().preset(),
            Some(MenuTintPreset::SmokedNavy)
        );
        let mut custom = MenuTintKnobs::default();
        custom.set(TintKnob::Blur, 11.);
        assert_eq!(custom.preset(), None);
    }

    #[test]
    fn presets_are_distinct_and_in_range() {
        for preset in MenuTintPreset::ALL {
            assert_eq!(preset.knobs().normalized(), preset.knobs());
            assert_eq!(preset.knobs().preset(), Some(preset));
        }
    }

    #[test]
    fn normalizing_clamps_and_replaces_invalid_values() {
        let knobs = knobs(90., -4., f32::NAN, f32::INFINITY, 12.).normalized();
        assert_eq!(knobs, super::knobs(60., 5., 1., 0.8, 12.));
    }

    #[test]
    fn saved_settings_round_trip_and_tolerate_damage() {
        for preset in MenuTintPreset::ALL {
            let saved = preset.knobs().to_json();
            assert_eq!(MenuTintKnobs::from_json(&saved), Some(preset.knobs()));
        }
        assert!(
            MenuTintKnobs::default()
                .to_json()
                .contains("\"backdropSaturate\":0.8")
        );
        assert_eq!(MenuTintKnobs::from_json("{oops"), None);
        let partial = MenuTintKnobs::from_json(r#"{"darken":99,"alpha":"40","blur":null}"#);
        assert_eq!(partial, Some(knobs(60., 35., 1., 0.8, 10.)));
        assert_eq!(
            MenuTintKnobs::from_json("[]"),
            Some(MenuTintKnobs::default())
        );
    }

    #[test]
    fn saving_normalizes_first() {
        let saved = knobs(900., 35., 1., 0.8, 10.).to_json();
        assert_eq!(MenuTintKnobs::from_json(&saved).unwrap().darken, 60.);
    }

    #[test]
    fn tint_darkens_and_changes_saturation() {
        let surface = [0.2, 0.3, 0.6];
        close(knobs(0., 35., 1., 1., 0.).tint(surface), surface);
        close(knobs(50., 35., 1., 1., 0.).tint(surface), [0.1, 0.15, 0.3]);
        close(knobs(0., 35., 0., 1., 0.).tint(surface), [0.4; 3]);
        // Doubling 50% saturation reaches full saturation and stops there.
        close(knobs(0., 35., 2., 1., 0.).tint(surface), [0., 0.2, 0.8]);
        close(knobs(0., 35., 2., 1., 0.).tint([0.5; 3]), [0.5; 3]);
    }

    #[test]
    fn ticks_are_sorted_without_duplicates() {
        let values: Vec<f32> = MenuTintPreset::ticks(TintKnob::Darken)
            .into_iter()
            .map(|(value, _)| value)
            .collect();
        assert_eq!(values, [15., 25., 35., 40., 55.]);
        assert_eq!(
            MenuTintPreset::ticks(TintKnob::Blur)[0],
            (4., MenuTintPreset::Stone)
        );
    }

    #[test]
    fn values_have_units() {
        assert_eq!(TintKnob::Alpha.format(35.), "35%");
        assert_eq!(TintKnob::Blur.format(10.), "10px");
        assert_eq!(TintKnob::Saturate.format(1.), "1.00");
    }
}
