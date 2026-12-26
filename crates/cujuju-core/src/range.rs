/// Rounds to the nearest step from `min` and stays in range.
pub fn snap_to_step(value: f32, min: f32, max: f32, step: f32) -> f32 {
    if step <= 0. || !value.is_finite() {
        return value.clamp(min, max.max(min));
    }
    let (start, width) = (as_written(min), as_written(step));
    let steps = ((f64::from(value) - start) / width).round();
    ((start + steps * width) as f32).clamp(min, max.max(min))
}

/// The decimal a caller wrote, such as 0.05, without the error of its `f32`. Multiples of it then
/// round to the same `f32` as the decimal result.
fn as_written(value: f32) -> f64 {
    value.to_string().parse().unwrap_or(value.into())
}

#[cfg(test)]
mod tests {
    use super::snap_to_step;

    #[test]
    fn snaps_without_binary_drift() {
        assert_eq!(snap_to_step(0.62, 0., 2., 0.05), 0.6);
        assert_eq!(snap_to_step(0.15 + 0.05, 0., 2., 0.05), 0.2);
        assert_eq!(snap_to_step(7.4, 1., 10., 2.), 7.);
    }

    #[test]
    fn keeps_every_digit_of_a_step() {
        assert_eq!(snap_to_step(0.03, 0., 1., 1. / 32.), 1. / 32.);
        assert_eq!(snap_to_step(0.09, 0., 1., 1. / 32.), 3. / 32.);
        assert_eq!(snap_to_step(0.0000003, 0., 1., 0.0000001), 0.0000003);
        for i in 0..=1000 {
            let written = format!("{}.{:03}", i / 1000, i % 1000);
            let value: f32 = written.parse().unwrap();
            assert_eq!(snap_to_step(value, 0., 1., 0.001), value);
        }
    }

    #[test]
    fn stays_in_range() {
        assert_eq!(snap_to_step(-5., 0., 10., 1.), 0.);
        assert_eq!(snap_to_step(50., 0., 10., 3.), 10.);
        assert_eq!(snap_to_step(3.3, 0., 10., 0.), 3.3);
    }
}
