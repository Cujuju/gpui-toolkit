//! Notice delivery, independent of GPUI. Durations use a monotonic clock.
mod queue;
mod receipt;
pub use queue::{Item, Queue};
pub use receipt::Receipt;
use std::time::{Duration, SystemTime};

pub const DEFAULT_VISIBLE: Duration = Duration::from_secs(6);
pub const ACK_TIMEOUT: Duration = Duration::from_secs(5);
pub const EXIT: Duration = Duration::from_millis(200);
pub const SETTLE: Duration = Duration::from_secs(4);
const MAX_KEPT: usize = 50;
const CONSOLE_RANGE: std::ops::RangeInclusive<usize> = 2..=8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    Overlay,
    System,
    Both,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Tray,
    Top,
    Console,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Center,
    Right,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub top: bool,
    pub side: Side,
}

#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub delivery: Delivery,
    pub style: Style,
    /// None uses the nearest taskbar corner, or bottom right inline.
    pub position: Option<Placement>,
    pub lip: bool,
    pub console_lines: usize,
    pub tray_visible: usize,
    pub max_kept: usize,
    pub duration: Duration,
    pub ack_timeout: Duration,
    pub reduced_motion: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            delivery: Delivery::Overlay,
            style: Style::Tray,
            position: None,
            lip: false,
            console_lines: 3,
            tray_visible: 3,
            max_kept: 8,
            duration: DEFAULT_VISIBLE,
            ack_timeout: ACK_TIMEOUT,
            reduced_motion: false,
        }
    }
}

impl Config {
    pub fn normalized(mut self) -> Self {
        self.max_kept = self.max_kept.clamp(1, MAX_KEPT);
        self.tray_visible = self.tray_visible.clamp(1, self.max_kept);
        self.console_lines = self
            .console_lines
            .clamp(*CONSOLE_RANGE.start(), *CONSOLE_RANGE.end());
        self
    }

    pub fn placement(&self, top_bar: bool, left_bar: bool) -> Placement {
        if self.style == Style::Top {
            return Placement {
                top: true,
                side: Side::Center,
            };
        }
        self.position.unwrap_or(Placement {
            top: top_bar,
            side: if left_bar { Side::Left } else { Side::Right },
        })
    }
}

#[derive(Default, Clone, Debug)]
pub struct Action {
    pub id: String,
    pub label: String,
    pub icon: Option<String>,
    pub danger: bool,
}

#[derive(Clone, Debug)]
pub struct Content {
    pub kind: String,
    pub data: serde_json::Value,
}

#[derive(Default, Clone, Debug)]
pub struct Input {
    pub title: String,
    pub body: String,
    pub short: Option<String>,
    pub key: Option<String>,
    pub tone: String,
    pub tag: Option<String>,
    pub icon: Option<String>,
    pub target: Option<String>,
    pub duration: Option<Duration>,
    pub actions: Vec<Action>,
    pub pinnable: bool,
    pub content: Option<Content>,
}

#[derive(Clone, Debug)]
pub struct Notice {
    pub id: u64,
    pub at: SystemTime,
    pub input: Input,
    pub pinned: bool,
}

#[derive(Clone, Debug)]
pub enum Event {
    System(Notice),
    Open(Notice),
    Action(Notice, String),
    Close(Notice),
}

pub enum Withdraw<'a> {
    Key(&'a str),
    Id(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drip {
    Open,
    Chip,
    Lip,
    Hidden,
}
