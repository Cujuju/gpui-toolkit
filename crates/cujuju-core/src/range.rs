/// Rounds to the nearest step from `min` and stays in range.
pub fn snap_to_step(value: f32, min: f32, max: f32, step: f32) -> f32 {
    if step <= 0. || !value.is_finite() {
        return value.clamp(min, max.max(min));
    }
    let snapped = min + ((value - min) / step).round() * step;
    // Two extra digits absorb binary drift without hiding a fractional step.
    let digits = (2. - step.log10().floor()).clamp(0., 6.) as i32;
    let scale = 10_f32.powi(digits);
    ((snapped * scale).round() / scale).clamp(min, max.max(min))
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
    fn stays_in_range() {
        assert_eq!(snap_to_step(-5., 0., 10., 1.), 0.);
        assert_eq!(snap_to_step(50., 0., 10., 3.), 10.);
        assert_eq!(snap_to_step(3.3, 0., 10., 0.), 3.3);
    }
}
