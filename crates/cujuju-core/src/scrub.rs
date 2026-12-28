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
            value: if fraction >= 1. {
                max
            } else {
                (min + fraction.max(0.) * (max - min)).min(max)
            },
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
        if self.value >= self.max || !step.is_finite() || step <= 0. {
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
    // A decimal grid point can differ from its literal by one representable value.
    let next = match key {
        "home" => min,
        "end" => max,
        "left" | "down" if nearest < value.next_down() => nearest,
        "left" | "down" => min + (index - 1.) * step,
        "right" | "up" if nearest > value.next_up() => nearest,
        "right" | "up" => min + (index + 1.) * step,
        _ => return None,
    };
    Some(next.clamp(min, max))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_steps_advance_past_rounding_drift() {
        assert_eq!(scrub_key("right", 0.3, 0. ..=1., 0.1), Some(0.4));
        assert_eq!(scrub_key("left", 0.45, 0. ..=1., 0.15), Some(0.3));
    }

    #[test]
    fn right_edge_is_exact_for_signed_ranges() {
        assert_eq!(ScrubDrag::grab(0., 1., -0.3..=0.1).value(0.1), 0.1);
    }

    #[test]
    fn distance_is_symmetric_and_speed_is_bounded() {
        assert_eq!(
            [0., 24., -24., 84., -144., 10000.].map(speed),
            [1., 1., 1., 0.5, 0.25, 1. / 16.]
        );
    }
}
