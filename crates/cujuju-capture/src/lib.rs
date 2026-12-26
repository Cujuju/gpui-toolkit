//! Screenshots of GPUI apps on seeded data, drawn offscreen without showing a window.
//! Time is simulated, so repeat runs on one machine produce the same bytes.

mod capture;
mod promote;
mod renderer;
mod stage;

pub use capture::{CaptureOptions, Demo, capture_screenshots, largest_overflow};
pub use promote::{PromoteOptions, promote_screenshots};
pub use stage::Stage;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Result<T> = std::result::Result<T, Error>;
