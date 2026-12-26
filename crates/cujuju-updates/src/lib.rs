//! Signed stable and nightly updates for desktop apps, independent of any UI.
//! Wire-compatible with @cujuju/electron-updates releases.

mod bundle;
mod chunker;
mod cksum;
mod error;
mod feed;
#[cfg(test)]
mod fixtures;
mod hash;
mod index;
mod install;
mod installed;
mod launch;
mod manifest;
mod options;
mod recovery;
pub mod release;
mod schedule;
mod signing;
mod swap;
mod sync;
mod updater;
mod verify;
mod version;
mod windows_guard;

pub use error::{Error, Result};
pub use feed::{Request, Response, Transport, UpdateChannel};
pub use install::WINDOWS_SEED_NAME;
pub use launch::{Launcher, SystemLauncher};
pub use manifest::UpdatePlatform;
pub use options::{Host, Live, UpdaterOptions};
pub use recovery::{SWAP_RECORD_NAME, SwapRecovery, recover_interrupted_swap};
pub use schedule::{NIGHTLY_CHECK_INTERVAL, STABLE_CHECK_INTERVAL, STARTUP_CHECK_DELAY};
pub use updater::{UpdateStatus, Updater, UpdaterEvent};
