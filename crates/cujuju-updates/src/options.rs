use crate::{
    feed::{Transport, UpdateChannel},
    launch::Launcher,
    manifest::{UpdatePlatform, current_arch},
};
use std::{ffi::OsString, io, path::PathBuf, sync::Arc};

/// A host setting, read each time it matters. It may be called from any thread.
pub type Live<T> = Box<dyn Fn() -> T + Send + Sync>;

/// Where the running app is installed.
#[derive(Clone, Debug)]
pub struct Host {
    /// None on an OS without an update path.
    pub platform: Option<UpdatePlatform>,
    /// Node's name for the architecture, such as `x64` or `arm64`.
    pub arch: String,
    pub exe: PathBuf,
    /// The AppImage file a Linux app runs from.
    pub appimage: Option<PathBuf>,
}

impl Host {
    pub fn current() -> io::Result<Self> {
        Ok(Self {
            platform: UpdatePlatform::current(),
            arch: current_arch().into(),
            exe: std::env::current_exe()?,
            appimage: std::env::var_os("APPIMAGE").map(PathBuf::from),
        })
    }
}

pub struct UpdaterOptions {
    /// Shown in messages about where the app is installed.
    pub app_name: String,
    /// The running version, as dotted numbers.
    pub version: String,
    /// False in development builds, which never update.
    pub packaged: bool,
    /// `owner/name` of the public repo whose releases are the updates.
    pub repo: String,
    /// Ed25519 public key (PEM). Empty when the build has none, which disables updates.
    pub public_key: String,
    /// Must match the release tool's.
    pub signature_context: String,
    /// A folder the updater owns, for downloads and the staged update.
    pub dir: PathBuf,
    pub channel: Live<UpdateChannel>,
    /// Read when an update is found. False waits for `Updater::download`.
    pub auto_download: Live<bool>,
    /// Read at quit. Applies a staged update without relaunching. Explicit arming wins.
    pub install_on_quit: Live<bool>,
    /// Flags for the relaunched app. NSIS installers must forward them in customInstall.
    pub relaunch_args: Vec<OsString>,
    /// Asks the app to quit. The app must then call `Updater::handle_quit`.
    pub quit: Box<dyn Fn() + Send + Sync>,
    pub transport: Arc<dyn Transport>,
    pub launcher: Arc<dyn Launcher>,
    pub host: Host,
}
