// Ported from TradingView Lightweight Charts (Apache-2.0); changed: rewritten in Rust. See ../UPSTREAM.md.
//! Time-scale animations: scrolling to an offset, and kinetic scrolling.

/// Milliseconds on the host's monotonic clock.
pub type Millis = f64;

/// Moves the right offset in a straight line over a fixed duration.
#[derive(Clone, Copy, Debug)]
pub struct OffsetAnimation {
    source: f64,
    target: f64,
    start: Millis,
    duration: Millis,
}

impl OffsetAnimation {
    pub fn new(source: f64, target: f64, start: Millis, duration: Millis) -> Self {
        Self {
            source,
            target,
            start,
            duration,
        }
    }

    pub fn finished(&self, now: Millis) -> bool {
        (now - self.start) / self.duration >= 1.0
    }

    pub fn position(&self, now: Millis) -> f64 {
        let progress = ((now - self.start) / self.duration).max(0.0);
        if progress >= 1.0 {
            self.target
        } else {
            self.source + (self.target - self.source) * progress
        }
    }

    /// Keeps the view still when the base index moves by `delta`, and still ends at the target.
    pub fn shift(&mut self, delta: f64, now: Millis) {
        let progress = (now - self.start) / self.duration;
        if progress < 1.0 {
            self.source -= delta / (1.0 - progress);
        }
    }
}

/// A pause longer than this before release cancels the fling.
const MAX_START_DELAY: Millis = 50.0;
/// The animation stops this close to its end position.
const END_DISTANCE: f64 = 1.0;
/// How many recent positions the release speed is averaged over.
const SAMPLE_COUNT: usize = 4;

#[derive(Clone, Copy, Debug)]
struct Sample {
    time: Millis,
    position: f64,
}

/// Scrolling that continues after release and slows down.
#[derive(Clone, Debug)]
pub struct KineticAnimation {
    min_speed: f64,
    max_speed: f64,
    damping: f64,
    min_move: f64,
    /// Newest first.
    samples: Vec<Sample>,
    start: Option<Sample>,
    duration: Millis,
    speed: f64,
}

impl KineticAnimation {
    pub fn new(min_speed: f64, max_speed: f64, damping: f64, min_move: f64) -> Self {
        Self {
            min_speed,
            max_speed,
            damping,
            min_move,
            samples: Vec::with_capacity(SAMPLE_COUNT + 1),
            start: None,
            duration: 0.0,
            speed: 0.0,
        }
    }

    pub fn add_position(&mut self, position: f64, time: Millis) {
        if let Some(newest) = self.samples.first_mut() {
            if newest.time == time {
                newest.position = position;
                return;
            }
            if (newest.position - position).abs() < self.min_move {
                return;
            }
        }
        self.samples.insert(0, Sample { time, position });
        self.samples.truncate(SAMPLE_COUNT);
    }

    pub fn start(&mut self, position: f64, time: Millis) {
        if self.samples.len() < 2 || time - self.samples[0].time > MAX_START_DELAY {
            return;
        }
        let steps: Vec<(f64, f64)> = self
            .samples
            .windows(2)
            .map(|pair| {
                let distance = pair[0].position - pair[1].position;
                let speed = distance / (pair[0].time - pair[1].time);
                (sign(speed) * speed.abs().min(self.max_speed), distance)
            })
            .collect();
        let direction = sign(steps[0].0);
        let same_way = steps
            .iter()
            .take_while(|(speed, _)| sign(*speed) == direction);
        let total: f64 = same_way.clone().map(|(_, distance)| distance).sum();
        let speed: f64 = same_way
            .map(|(speed, distance)| distance / total * speed)
            .sum();
        if speed.abs() < self.min_speed || speed.is_nan() {
            return;
        }
        let log_damping = self.damping.ln();
        self.start = Some(Sample { time, position });
        self.speed = speed;
        self.duration = ((END_DISTANCE * log_damping) / -speed.abs()).ln() / log_damping;
    }

    pub fn position(&self, now: Millis) -> f64 {
        self.start.map_or(0.0, |start| {
            let elapsed = self.elapsed(start, now);
            start.position + self.speed * (self.damping.powf(elapsed) - 1.0) / self.damping.ln()
        })
    }

    pub fn shift(&mut self, delta: f64) {
        if let Some(start) = &mut self.start {
            start.position -= delta;
        }
    }

    pub fn finished(&self, now: Millis) -> bool {
        self.start
            .is_none_or(|start| self.elapsed(start, now) == self.duration)
    }

    fn elapsed(&self, start: Sample, now: Millis) -> Millis {
        (now - start.time).max(0.0).min(self.duration)
    }
}

/// JavaScript `Math.sign`: zero stays zero.
fn sign(value: f64) -> f64 {
    if value == 0.0 { 0.0 } else { value.signum() }
}

#[derive(Clone, Debug)]
pub enum TimeScaleAnimation {
    Offset(OffsetAnimation),
    Kinetic(KineticAnimation),
}

impl TimeScaleAnimation {
    pub fn position(&self, now: Millis) -> f64 {
        match self {
            Self::Offset(animation) => animation.position(now),
            Self::Kinetic(animation) => animation.position(now),
        }
    }

    pub fn finished(&self, now: Millis) -> bool {
        match self {
            Self::Offset(animation) => animation.finished(now),
            Self::Kinetic(animation) => animation.finished(now),
        }
    }

    pub(crate) fn shift(&mut self, delta: f64, now: Millis) {
        match self {
            Self::Offset(animation) => animation.shift(delta, now),
            Self::Kinetic(animation) => animation.shift(delta),
        }
    }
}
