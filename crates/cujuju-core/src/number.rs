//! Bounded number stepping, parsing and commit/cancel sessions.

use std::time::Duration;

/// PageUp and PageDown move this many steps.
pub const PAGE_STEPS: u32 = 10;
/// Minimum vertical touch travel before scrubbing engages instead of tapping to edit.
pub const SCRUB_THRESHOLD_PX: f32 = 8.;
/// Default vertical pixels per step while touch-scrubbing a number picker.
pub const SCRUB_STEP_PX: f32 = 8.;

/// Tracks vertical touch-drag scrubbing: dragging up increases, dragging down decreases.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrubState {
    anchor_y: f32,
    active: bool,
    step_px: f32,
}

impl ScrubState {
    #[must_use]
    pub fn start(y: f32, step_px: f32) -> Self {
        let step_px = if step_px.is_finite() && step_px > 0. {
            step_px
        } else {
            SCRUB_STEP_PX
        };
        Self {
            anchor_y: y,
            active: false,
            step_px,
        }
    }

    #[must_use]
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Advances scrubbing to `y`, returning the step direction and count when crossed.
    pub fn update(&mut self, y: f32) -> Option<(StepDirection, u32)> {
        if !y.is_finite() {
            return None;
        }
        let delta = self.anchor_y - y;
        if !self.active {
            if delta.abs() < SCRUB_THRESHOLD_PX {
                return None;
            }
            self.active = true;
        }
        let steps = (delta.abs() / self.step_px).floor() as u32;
        if steps == 0 {
            return None;
        }
        let direction = if delta > 0. {
            StepDirection::Up
        } else {
            StepDirection::Down
        };
        self.anchor_y -= direction.sign() as f32 * steps as f32 * self.step_px;
        Some((direction, steps))
    }
}

const REPEAT_HALVING_PERIOD: Duration = Duration::from_millis(1500);
const REPEAT_FLOOR: Duration = Duration::from_millis(15);
const DIGIT_WIDTH: f32 = 8.;
const VALUE_PADDING: f32 = 8.;
const MIN_VALUE_WIDTH: f32 = 32.;
/// Enough digits past the rounding position to tell an exact tie from a near one.
const TIE_DIGITS: usize = 25;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StepDirection {
    Down,
    Up,
}

impl StepDirection {
    #[must_use]
    pub fn sign(self) -> f64 {
        match self {
            Self::Down => -1.,
            Self::Up => 1.,
        }
    }

    #[must_use]
    pub fn reversed(self) -> Self {
        match self {
            Self::Down => Self::Up,
            Self::Up => Self::Down,
        }
    }
}

/// Replaces step arithmetic with the owner's own ladder. `None` means there is no move.
pub type MoveResolver<'a> = &'a dyn Fn(f64, StepDirection) -> Option<f64>;

/// The legal values of a number control.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NumberSpec {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    /// Decimal places. `None` infers them from `step`.
    pub precision: Option<usize>,
    /// Keep typed decimals instead of rounding to the precision.
    pub preserve_input_precision: bool,
    /// Zero is never a legal value; movement skips over it.
    pub exclude_zero: bool,
}

impl Default for NumberSpec {
    fn default() -> Self {
        Self {
            min: 1.,
            max: 100.,
            step: 1.,
            precision: None,
            preserve_input_precision: false,
            exclude_zero: false,
        }
    }
}

impl NumberSpec {
    #[must_use]
    pub fn effective_precision(&self) -> usize {
        self.precision.unwrap_or_else(|| decimals_of(self.step))
    }

    #[must_use]
    pub fn format(&self, value: f64) -> String {
        if self.preserve_input_precision {
            plain(value)
        } else {
            format_number(value, self.effective_precision())
        }
    }

    #[must_use]
    pub fn parse(&self, text: &str) -> Option<f64> {
        if self.preserve_input_precision {
            text.trim().parse::<f64>().ok().filter(|v| v.is_finite())
        } else {
            parse_number(text, self.effective_precision())
        }
    }

    /// Brings a value into bounds, then rounds it. Bounds win over rounding.
    #[must_use]
    pub fn clamp(&self, value: f64) -> f64 {
        let clamped = value.min(self.max).max(self.min);
        let precision = self.effective_precision();
        if self.preserve_input_precision || precision == 0 {
            return clamped;
        }
        let round = |value| parse_fixed(value, precision);
        let unit = parse_fixed(10_f64.powi(-(precision as i32)), precision);
        let mut rounded = round(clamped);
        // Rounding moves at most half a unit, so one unit back is the nearest candidate.
        if rounded > self.max {
            rounded = round(rounded - unit);
        } else if rounded < self.min {
            rounded = round(rounded + unit);
        }
        if (self.min..=self.max).contains(&rounded) {
            rounded
        } else {
            clamped
        }
    }

    fn resolve_step(&self, current: f64, raw: f64, direction: StepDirection) -> f64 {
        let next = self.clamp(raw);
        if !self.exclude_zero || next != 0. {
            return next;
        }
        match self.clamp(direction.sign() * self.step) {
            0. => current,
            skipped => skipped,
        }
    }

    /// Resolves a directly set value. An excluded zero becomes the nearest step on the current side.
    #[must_use]
    pub fn resolve_set(&self, current: f64, raw: f64) -> f64 {
        let next = self.clamp(raw);
        if !self.exclude_zero || next != 0. {
            return next;
        }
        let side = if current >= 0. { 1. } else { -1. };
        match self.clamp(side * self.step) {
            0. => current,
            nearest => nearest,
        }
    }

    /// Where a move lands, or `None` if the value would not change.
    #[must_use]
    pub fn moved(
        &self,
        current: f64,
        direction: StepDirection,
        steps: u32,
        resolver: Option<MoveResolver>,
    ) -> Option<f64> {
        let next = if let Some(resolve) = resolver {
            let mut next = current;
            for _ in 0..steps {
                match resolve(next, direction) {
                    Some(candidate)
                        if candidate.is_finite()
                            && (candidate - next) * direction.sign() > 0.
                            && (self.min..=self.max).contains(&candidate) =>
                    {
                        next = candidate;
                    }
                    _ => break,
                }
            }
            next
        } else {
            let raw = current + self.step * f64::from(steps) * direction.sign();
            self.resolve_step(current, raw, direction)
        };
        (next != current).then_some(next)
    }

    /// The value at a bound. An excluded zero bound resolves one step inward.
    #[must_use]
    pub fn at_bound(&self, current: f64, bound: StepDirection) -> Option<f64> {
        let raw = match bound {
            StepDirection::Down => self.min,
            StepDirection::Up => self.max,
        };
        let next = self.resolve_step(current, raw, bound.reversed());
        (next != current).then_some(next)
    }

    /// A value cell width that fits either bound plus one digit, so stepping never moves the row.
    #[must_use]
    pub fn value_width(&self) -> f32 {
        let precision = self.effective_precision();
        let digits = |value| format_number(value, precision).chars().count();
        let widest = digits(self.min).max(digits(self.max));
        ((widest + 1) as f32 * DIGIT_WIDTH + VALUE_PADDING).max(MIN_VALUE_WIDTH)
    }
}

fn plain(value: f64) -> String {
    // Adding zero turns negative zero into zero.
    (value + 0.).to_string()
}

fn decimals_of(value: f64) -> usize {
    if !value.is_finite() {
        return 0;
    }
    plain(value)
        .split_once('.')
        .map_or(0, |(_, decimals)| decimals.len())
}

/// Formats with fixed decimals, rounding exact ties away from zero.
fn format_number(value: f64, precision: usize) -> String {
    if precision == 0 || !value.is_finite() {
        return plain(value);
    }
    let exact = format!("{:.*}", precision + TIE_DIGITS, value.abs());
    let (kept, tail) = exact.split_at(exact.len() - TIE_DIGITS);
    let is_tie = tail.starts_with('5') && tail[1..].bytes().all(|digit| digit == b'0');
    let text = match kept.strip_suffix('2') {
        // A binary fraction only ties after a 2 or a 7, so the digit goes up without a carry.
        Some(rest) if is_tie => format!("{rest}3"),
        None if is_tie => format!("{}8", &kept[..kept.len() - 1]),
        _ => format!("{:.precision$}", value.abs()),
    };
    if value < 0. { format!("-{text}") } else { text }
}

fn parse_fixed(value: f64, precision: usize) -> f64 {
    format_number(value, precision)
        .parse::<f64>()
        .unwrap_or(value)
        + 0.
}

/// Reads the leading number and ignores trailing text. Integer mode truncates decimals.
fn parse_number(text: &str, precision: usize) -> Option<f64> {
    let text = text.trim();
    let bytes = text.as_bytes();
    let digits = |from: usize| {
        bytes[from..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count()
    };
    let sign = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let whole = digits(sign);
    let mut end = sign + whole;
    if precision > 0 {
        let mut fraction = 0;
        if bytes.get(end) == Some(&b'.') {
            fraction = digits(end + 1);
            if whole + fraction > 0 {
                end += 1 + fraction;
            }
        }
        if whole + fraction == 0 {
            return None;
        }
        if matches!(bytes.get(end), Some(b'e' | b'E')) {
            let exponent_sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
            let start = end + 1 + exponent_sign;
            if start < bytes.len() && digits(start) > 0 {
                end = start + digits(start);
            }
        }
    } else if whole == 0 {
        return None;
    }
    text[..end].parse::<f64>().ok().map(|value| value + 0.)
}

/// The wait before the next repeat. Acceleration halves it for every 1.5 seconds held.
#[must_use]
pub fn repeat_interval(base: Duration, held: Duration, accelerate: bool) -> Duration {
    if !accelerate {
        return base;
    }
    let halvings = held.as_millis() / REPEAT_HALVING_PERIOD.as_millis();
    let divisor = 1_u32.checked_shl(halvings as u32).unwrap_or(u32::MAX);
    (base / divisor).max(REPEAT_FLOOR)
}

/// When an editing session publishes its value.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CommitMode {
    /// Publish every change. Canceling publishes the original value again.
    #[default]
    Change,
    /// Keep changes local and publish once, on confirmation.
    Finish,
}

/// How a session ended. The owner publishes `change` when present.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SessionEnd {
    pub change: Option<f64>,
    pub settled: f64,
}

/// A commit/cancel session around a controlled number.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NumberSession {
    started_at: Option<f64>,
    draft: Option<f64>,
}

impl NumberSession {
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.started_at.is_some()
    }

    pub fn begin(&mut self, value: f64, mode: CommitMode) {
        self.started_at = Some(value);
        self.draft = (mode == CommitMode::Finish).then_some(value);
    }

    /// The value to display and step from: the draft if there is one.
    #[must_use]
    pub fn current(&self, value: f64) -> f64 {
        self.draft.unwrap_or(value)
    }

    /// Records a new value. Returns it when the owner must publish it now.
    pub fn update(&mut self, next: f64) -> Option<f64> {
        if let Some(draft) = &mut self.draft {
            *draft = next;
            None
        } else {
            Some(next)
        }
    }

    pub fn commit(&mut self, value: f64) -> SessionEnd {
        let settled = std::mem::take(self).current(value);
        SessionEnd {
            change: (settled != value).then_some(settled),
            settled,
        }
    }

    /// Ends the session. Without `revert` the latest value is kept, so a draft is published.
    pub fn cancel(&mut self, value: f64, revert: bool) -> SessionEnd {
        let session = std::mem::take(self);
        let settled = match session.started_at {
            Some(started_at) if revert => started_at,
            _ => session.current(value),
        };
        SessionEnd {
            change: (settled != value).then_some(settled),
            settled,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::StepDirection::*;
    use super::*;

    fn spec(min: f64, max: f64, step: f64) -> NumberSpec {
        NumberSpec {
            min,
            max,
            step,
            ..Default::default()
        }
    }

    #[test]
    fn precision_comes_from_the_step_unless_set() {
        for (step, decimals) in [(1., 0), (0.5, 1), (0.25, 2), (1e-7, 7), (f64::NAN, 0)] {
            assert_eq!(spec(0., 1., step).effective_precision(), decimals, "{step}");
        }
        let explicit = NumberSpec {
            precision: Some(0),
            ..spec(0., 1., 0.5)
        };
        assert_eq!(explicit.effective_precision(), 0);
    }

    #[test]
    fn steps_do_not_drift_and_bounds_win_over_rounding() {
        let tenths = spec(0., 1., 0.1);
        let mut value = 0.;
        for _ in 0..3 {
            value = tenths.moved(value, Up, 1, None).unwrap();
        }
        assert_eq!(value, 0.3);
        assert_eq!(spec(0., 0.99, 0.1).clamp(5.), 0.9);
        assert_eq!(spec(0.11, 1., 0.1).clamp(0.), 0.2);
        assert_eq!(spec(0.11, 0.14, 0.1).clamp(0.), 0.11);
        assert_eq!(spec(1., 10., 1.).clamp(2.5), 2.5);
    }

    #[test]
    fn text_round_trips_with_lenient_input() {
        let float = spec(-9., 9., 0.25);
        let integer = spec(-9., 9., 1.);
        for (text, as_float, as_integer) in [
            (" 1.5 ", Some(1.5), Some(1.)),
            ("-2.75x", Some(-2.75), Some(-2.)),
            (".5", Some(0.5), None),
            ("5.", Some(5.), Some(5.)),
            ("1e2", Some(100.), Some(1.)),
            ("1e", Some(1.), Some(1.)),
            ("", None, None),
            ("-", None, None),
            (".", None, None),
            ("abc", None, None),
        ] {
            assert_eq!(float.parse(text), as_float, "{text:?}");
            assert_eq!(integer.parse(text), as_integer, "{text:?}");
        }
        assert_eq!(float.format(1.5), "1.50");
        assert_eq!(float.format(0.125), "0.13");
        assert_eq!(float.format(-0.125), "-0.13");
        assert_eq!(integer.format(-0.), "0");
        let cents = spec(0., 1., 0.01);
        assert_eq!(cents.format(1_099_511_627_776.125), "1099511627776.13");
        assert_eq!(spec(0., 1., 0.5).format(999.75), "999.8");
        let exact = NumberSpec {
            preserve_input_precision: true,
            ..integer
        };
        assert_eq!(exact.parse("1.234"), Some(1.234));
        assert_eq!(exact.parse("1.234x"), None);
        assert_eq!(exact.format(1.234), "1.234");
        assert_eq!(exact.clamp(1.234), 1.234);
    }

    #[test]
    fn excluded_zero_is_skipped_by_moves_and_replaced_by_sets() {
        let signed = NumberSpec {
            exclude_zero: true,
            ..spec(-5., 5., 1.)
        };
        assert_eq!(signed.moved(1., Down, 1, None), Some(-1.));
        assert_eq!(signed.moved(-1., Up, 1, None), Some(1.));
        assert_eq!(
            spec(-50., 50., 1.).moved(10., Down, PAGE_STEPS, None),
            Some(0.)
        );
        let wide = NumberSpec {
            exclude_zero: true,
            ..spec(-50., 50., 1.)
        };
        assert_eq!(wide.moved(10., Down, PAGE_STEPS, None), Some(-1.));
        assert_eq!(signed.resolve_set(3., 0.), 1.);
        assert_eq!(signed.resolve_set(-3., 0.), -1.);
        let positive = NumberSpec {
            exclude_zero: true,
            ..spec(0., 5., 1.)
        };
        assert_eq!(positive.moved(1., Down, 1, None), None);
        assert_eq!(positive.at_bound(3., Down), Some(1.));
    }

    #[test]
    fn moves_stop_at_bounds_and_reject_bad_resolvers() {
        let hundred = spec(1., 100., 1.);
        assert_eq!(hundred.moved(100., Up, 1, None), None);
        assert_eq!(hundred.moved(95., Up, PAGE_STEPS, None), Some(100.));
        assert_eq!(hundred.at_bound(5., Up), Some(100.));
        assert_eq!(hundred.at_bound(1., Down), None);
        assert_eq!(spec(1., 100., 0.).moved(5., Up, 1, None), None);
        let double = |value: f64, direction| {
            Some(if direction == Up {
                value * 2.
            } else {
                value / 2.
            })
        };
        assert_eq!(hundred.moved(3., Up, 2, Some(&double)), Some(12.));
        assert_eq!(hundred.moved(3., Up, PAGE_STEPS, Some(&double)), Some(96.));
        for bad in [f64::NAN, f64::INFINITY, -1., 1000.] {
            assert_eq!(hundred.moved(3., Up, 1, Some(&|_, _| Some(bad))), None);
        }
    }

    #[test]
    fn value_width_fits_the_widest_bound() {
        assert_eq!(spec(1., 9., 1.).value_width(), 32.);
        assert_eq!(spec(1., 1000., 1.).value_width(), 48.);
        assert_eq!(spec(-1000., 9., 1.).value_width(), 56.);
        assert_eq!(spec(1., 10., 0.01).value_width(), 56.);
    }

    #[test]
    fn repeat_accelerates_to_a_floor() {
        let base = Duration::from_millis(60);
        for (held, expected) in [(0, 60), (1499, 60), (1500, 30), (3000, 15), (90_000, 15)] {
            let held = Duration::from_millis(held);
            assert_eq!(repeat_interval(base, held, true).as_millis(), expected);
            assert_eq!(repeat_interval(base, held, false), base);
        }
    }

    #[test]
    fn change_sessions_publish_steps_and_undo_on_cancel() {
        let mut session = NumberSession::default();
        session.begin(5., CommitMode::Change);
        assert_eq!(session.update(6.), Some(6.));
        assert_eq!(
            session.cancel(6., true),
            SessionEnd {
                change: Some(5.),
                settled: 5.
            }
        );
        assert!(!session.is_open());
        session.begin(5., CommitMode::Change);
        assert_eq!(session.cancel(5., true).change, None);
        session.begin(5., CommitMode::Change);
        assert_eq!(
            session.cancel(7., false),
            SessionEnd {
                change: None,
                settled: 7.
            }
        );
    }

    #[test]
    fn finish_sessions_publish_once() {
        let mut session = NumberSession::default();
        session.begin(5., CommitMode::Finish);
        assert_eq!(session.update(6.), None);
        assert_eq!(session.current(5.), 6.);
        assert_eq!(
            session.commit(5.),
            SessionEnd {
                change: Some(6.),
                settled: 6.
            }
        );
        assert_eq!(session.update(8.), Some(8.));
        session.begin(5., CommitMode::Finish);
        session.update(9.);
        assert_eq!(
            session.cancel(5., true),
            SessionEnd {
                change: None,
                settled: 5.
            }
        );
        session.begin(5., CommitMode::Finish);
        session.update(9.);
        assert_eq!(session.cancel(5., false).change, Some(9.));
    }

    #[test]
    fn scrub_state_tracks_threshold_direction_and_reversal() {
        let mut scrub = ScrubState::start(100., 8.);
        assert!(!scrub.is_active());
        assert_eq!(scrub.update(95.), None);
        assert!(!scrub.is_active());
        // Drag up past threshold increases value.
        assert_eq!(scrub.update(84.), Some((StepDirection::Up, 2)));
        assert!(scrub.is_active());
        // Reversing downward responds immediately without dead-zone hysteresis.
        assert_eq!(scrub.update(92.), Some((StepDirection::Down, 1)));
        assert_eq!(scrub.update(108.), Some((StepDirection::Down, 2)));
    }
}
