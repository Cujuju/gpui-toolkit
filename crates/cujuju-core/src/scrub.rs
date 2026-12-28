//! Relative pointer motion and directional steps for precision sliders.

use std::ops::RangeInclusive;

const FULL_SPEED_PX: f64 = 24.;
const HALF_SPEED_INTERVAL_PX: f64 = 60.;
const MIN_SPEED: f64 = 1. / 16.;

fn speed(distance: f64) -> f64 {
    (-(distance.abs() - FULL_SPEED_PX).max(0.) / HALF_SPEED_INTERVAL_PX)
        .exp2()
        .max(MIN_SPEED)
}

/// An unsnapped position. Only the value reported to the owner is rounded.
#[derive(Clone, Copy, Debug)]
pub struct ScrubDrag {
    x: f64,
    value: f64,
    min: f64,
    max: f64,
}

impl ScrubDrag {
    pub fn grab(x: f64, fraction: f64, range: RangeInclusive<f64>) -> Self {
        let (min, max) = range.into_inner();
        let max = max.max(min);
        Self {
            x,
            value: min + fraction.clamp(0., 1.) * (max - min),
            min,
            max,
        }
    }

    pub fn advance(&mut self, x: f64, distance: f64, travel: f64) {
        let delta = (x - self.x) * speed(distance) / travel.max(1.);
        self.x = x;
        self.value = (self.value + delta * (self.max - self.min)).clamp(self.min, self.max);
    }

    pub fn value(&self, step: f64) -> f64 {
        if self.value >= self.max || step <= 0. {
            return self.value;
        }
        (self.min + ((self.value - self.min) / step).round() * step).min(self.max)
    }
}

/// Adjacent grid point from either a snapped or an intermediate value.
pub fn scrub_key(key: &str, value: f64, range: RangeInclusive<f64>, step: f64) -> Option<f64> {
    let (min, max) = range.into_inner();
    let max = max.max(min);
    if !step.is_finite() || step <= 0. {
        return None;
    }
    let index = ((value - min) / step).round();
    let nearest = min + index * step;
    let next = match key {
        "home" => min,
        "end" => max,
        "left" | "down" if nearest < value => nearest,
        "left" | "down" => min + (index - 1.) * step,
        "right" | "up" if nearest > value => nearest,
        "right" | "up" => min + (index + 1.) * step,
        _ => return None,
    };
    Some(next.clamp(min, max))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_is_symmetric_and_speed_is_bounded() {
        assert_eq!(
            [0., 24., -24., 84., -144., 10000.].map(speed),
            [1., 1., 1., 0.5, 0.25, 1. / 16.]
        );
    }
}
