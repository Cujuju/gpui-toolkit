//! Finds, downloads, verifies and stages the channel's newest release, then applies it at quit.
use crate::{
    Error, Result,
    feed::{Feed, FoundUpdate, UpdateChannel},
    install::{InstallTarget, StagedUpdate, apply, install_target, seeds, stage},
    options::UpdaterOptions,
    schedule::{STARTUP_CHECK_DELAY, Schedule, WAKE_INTERVAL},
    signing::parse_public_key,
    sync::{FetchOptions, PARTIAL_NAME, fetch_update, remove_owned},
    version::Version,
};
use std::{
    fs,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread,
    time::{Duration, SystemTime},
};

/// Two directories, so a ready update survives while its replacement downloads.
const SLOTS: [&str; 2] = ["staged", "replacement"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateStatus {
    Unavailable {
        reason: String,
    },
    Idle,
    Checking,
    UpToDate {
        checked_at: SystemTime,
    },
    Available {
        version: String,
        nightly: bool,
    },
    Downloading {
        version: String,
        nightly: bool,
        percent: u8,
    },
    /// Verified and staged: applied at the next quit, or now by `quit_and_install`.
    Ready {
        version: String,
        nightly: bool,
    },
    /// Also set during quit when the staged update can't start.
    Error {
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdaterEvent {
    Status(UpdateStatus),
    /// Scheduled checks only, once per version.
    Found {
        version: String,
    },
}

#[derive(Clone)]
struct Staged {
    update: StagedUpdate,
    version: Version,
    nightly: bool,
    slot: &'static str,
}

impl Staged {
    fn allowed_on(&self, channel: UpdateChannel) -> bool {
        channel == UpdateChannel::Nightly || !self.nightly
    }
    fn ready(&self) -> UpdateStatus {
        UpdateStatus::Ready {
            version: self.version.as_str().into(),
            nightly: self.nightly,
        }
    }
}

/// What follows one channel's check.
enum Next {
    Done,
    /// The channel changed, which makes the answer stale.
    CheckAgain,
    /// `busy` stays set for the download.
    Download(Box<FoundUpdate>, UpdateChannel),
}

struct State {
    status: UpdateStatus,
    listeners: Vec<Sender<UpdaterEvent>>,
    found: Option<FoundUpdate>,
    staged: Option<Staged>,
    /// Claimed by one check or download, from its first request through its cleanup.
    busy: bool,
    quitting: bool,
    /// Whether to relaunch, once an install at quit was requested.
    armed: Option<bool>,
    announced: Option<String>,
}

impl State {
    fn emit(&mut self, event: UpdaterEvent) {
        self.listeners
            .retain(|listener| listener.send(event.clone()).is_ok());
    }
    fn set(&mut self, status: UpdateStatus) {
        self.status = status.clone();
        self.emit(UpdaterEvent::Status(status));
    }
    /// Shows a found update, unless an automatic download quietly replaces a ready one.
    fn offer(&mut self, found: &FoundUpdate, scheduled: bool, automatic: bool) {
        let version = found.release.version.as_str().to_owned();
        if self.staged.is_none() || !automatic {
            self.set(UpdateStatus::Available {
                version: version.clone(),
                nightly: found.release.prerelease,
            });
        }
        if scheduled && self.announced.as_ref() != Some(&version) {
            self.announced = Some(version.clone());
            self.emit(UpdaterEvent::Found { version });
        }
    }
    /// Falls back to the staged update when there is one.
    fn settle(&mut self, otherwise: UpdateStatus) {
        match self.staged.as_ref().map(Staged::ready) {
            None => self.set(otherwise),
            Some(ready) if ready != self.status => self.set(ready),
            Some(_) => {}
        }
    }
}

struct Ready {
    version: Version,
    target: InstallTarget,
}

struct Inner {
    options: UpdaterOptions,
    /// None when this build can't update.
    ready: Option<Ready>,
    state: Mutex<State>,
    /// Dropping the sender stops the schedule.
    timer: Mutex<Option<Sender<()>>>,
}

/// Cheap to clone. `check` and `download` block, so run them off the UI thread.
#[derive(Clone)]
pub struct Updater(Arc<Inner>);

fn failure(error: &Error) -> UpdateStatus {
    UpdateStatus::Error {
        message: error.first_line(),
    }
}

fn prepare(options: &UpdaterOptions) -> Result<Ready> {
    if !options.packaged {
        return Err(Error::new("Updates are checked in installed builds only."));
    }
    if options.public_key.is_empty() {
        return Err(Error::new(
            "This build has no update public key, so it cannot verify updates.",
        ));
    }
    parse_public_key(&options.public_key)?;
    let version = Version::parse(&options.version).ok_or_else(|| {
        let version = &options.version;
        Error::new(format!(
            "Updates need a dotted number version, not {version}."
        ))
    })?;
    let target = install_target(&options.host, &options.app_name)?;
    Ok(Ready { version, target })
}

impl Updater {
    pub fn new(options: UpdaterOptions) -> Self {
        let (ready, status) = match prepare(&options) {
            Ok(ready) => (Some(ready), UpdateStatus::Idle),
            Err(error) => {
                let reason = error.to_string();
                (None, UpdateStatus::Unavailable { reason })
            }
        };
        Self(Arc::new(Inner {
            options,
            ready,
            state: Mutex::new(State {
                status,
                listeners: Vec::new(),
                found: None,
                staged: None,
                busy: false,
                quitting: false,
                armed: None,
                announced: None,
            }),
            timer: Mutex::new(None),
        }))
    }

    /// Host callbacks run outside this lock, so they may call the updater.
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
    fn channel(&self) -> UpdateChannel {
        (self.0.options.channel)()
    }

    pub fn status(&self) -> UpdateStatus {
        self.state().status.clone()
    }

    /// Every later event, in order. Drop the receiver to unsubscribe.
    pub fn subscribe(&self) -> Receiver<UpdaterEvent> {
        let (sender, receiver) = channel();
        self.state().listeners.push(sender);
        receiver
    }

    /// Looks for an update now. A verified build stays ready during automatic refresh.
    pub fn check(&self) {
        self.run_check(false);
    }

    fn run_check(&self, scheduled: bool) {
        let Some(ready) = &self.0.ready else { return };
        loop {
            match self.check_channel(ready, scheduled) {
                Next::Done => return,
                Next::CheckAgain => {}
                Next::Download(found, channel) => return self.fetch(ready, *found, channel),
            }
        }
    }

    /// Records the current channel's result. An automatic download inherits this check's claim,
    /// so no other operation can replace what it found.
    fn check_channel(&self, ready: &Ready, scheduled: bool) -> Next {
        let channel = self.channel();
        let current = {
            let mut state = self.state();
            if state.busy || state.quitting {
                return Next::Done;
            }
            if state
                .staged
                .as_ref()
                .is_some_and(|s| !s.allowed_on(channel))
            {
                state.staged = None;
                state.armed = None;
            }
            state.busy = true;
            state.found = None;
            if state.staged.is_none() {
                state.set(UpdateStatus::Checking);
            }
            let staged = state.staged.as_ref();
            staged.map_or_else(|| ready.version.clone(), |s| s.version.clone())
        };
        let options = &self.0.options;
        let found = Feed {
            transport: &*options.transport,
            repo: &options.repo,
            channel,
            platform: options.host.platform.expect("checked in prepare"),
            arch: &options.host.arch,
            public_key: &options.public_key,
            context: &options.signature_context,
        }
        .find(&current);
        let automatic = matches!(found, Ok(Some(_))) && (options.auto_download)();
        let same_channel = self.channel() == channel;
        let mut state = self.state();
        state.busy = false;
        if state.quitting {
            return Next::Done;
        }
        if !same_channel {
            return Next::CheckAgain;
        }
        match found {
            Ok(Some(found)) => {
                state.offer(&found, scheduled, automatic);
                if automatic {
                    state.busy = true;
                    return Next::Download(Box::new(found), channel);
                }
                state.found = Some(found);
            }
            Ok(None) => state.settle(UpdateStatus::UpToDate {
                checked_at: SystemTime::now(),
            }),
            Err(error) => state.settle(failure(&error)),
        }
        Next::Done
    }

    /// Downloads, verifies and stages the update that the last check found.
    pub fn download(&self) {
        let Some(ready) = &self.0.ready else { return };
        let channel = self.channel();
        let found = {
            let mut state = self.state();
            if state.busy || state.quitting {
                return;
            }
            let Some(found) = state.found.take() else {
                return;
            };
            state.busy = channel == UpdateChannel::Nightly || !found.release.prerelease;
            state.busy.then_some(found)
        };
        match found {
            Some(found) => self.fetch(ready, found, channel),
            // A nightly found before the switch to stable.
            None => self.check(),
        }
    }

    /// Runs with `busy` claimed by the caller, and releases it.
    fn fetch(&self, ready: &Ready, found: FoundUpdate, channel: UpdateChannel) {
        let (previous, background) = {
            let state = self.state();
            // The old ready status and install stay live throughout an automatic replacement.
            let background = matches!(state.status, UpdateStatus::Ready { .. });
            (state.staged.as_ref().map(|s| s.slot), background)
        };
        let nightly = found.release.prerelease;
        let mut progress = |percent| {
            let mut state = self.state();
            if !background && !state.quitting {
                state.set(UpdateStatus::Downloading {
                    version: found.release.version.as_str().into(),
                    nightly,
                    percent,
                });
            }
        };
        progress(0);
        let slot = SLOTS[usize::from(previous == Some(SLOTS[0]))];
        let result = self
            .clear_stale(previous)
            .and_then(|()| self.stage_update(ready, &found, slot, &mut progress));
        if result.is_err() {
            // A rebuilt update can still fail its platform checks.
            let _ = self.clear_stale(previous);
        }
        let same_channel = self.channel() == channel;
        let mut state = self.state();
        match result {
            Ok(update) if same_channel && !state.quitting => {
                let staged = Staged {
                    update,
                    version: found.release.version.clone(),
                    nightly,
                    slot,
                };
                let ready = staged.ready();
                state.staged = Some(staged);
                drop(state);
                // Before the claim ends: the next download uses the old slot. A locked one is
                // retried then.
                let _ = self.clear_stale(Some(slot));
                state = self.state();
                if !state.quitting {
                    state.set(ready);
                }
            }
            // Quitting may already have reported a failed install.
            Err(error) if same_channel && !state.quitting => state.settle(failure(&error)),
            Err(_) => {}
            Ok(_) => {
                drop(state);
                let _ = self.clear_stale(previous);
                state = self.state();
            }
        }
        state.busy = false;
        drop(state);
        if !same_channel {
            self.check();
        }
    }

    /// Removes this updater's leftovers, except the slot that holds a ready update.
    fn clear_stale(&self, keep: Option<&str>) -> Result<()> {
        let names = SLOTS.into_iter().chain([PARTIAL_NAME]);
        for name in names.filter(|name| Some(*name) != keep) {
            remove_owned(&self.0.options.dir.join(name))?;
        }
        Ok(())
    }

    fn stage_update(
        &self,
        ready: &Ready,
        found: &FoundUpdate,
        slot: &str,
        on_progress: &mut dyn FnMut(u8),
    ) -> Result<StagedUpdate> {
        let options = &self.0.options;
        let dir = &options.dir;
        fs::create_dir_all(dir)?;
        let rebuilt = fetch_update(FetchOptions {
            transport: &*options.transport,
            listing: &found.file,
            index_url: &found.url,
            assets: &found.release.assets,
            seeds: &seeds(&ready.target, &options.host),
            dir,
            slot,
            on_progress,
        })?;
        let version = found.release.version.as_str();
        stage(&ready.target, rebuilt, version, &options.host.exe)
    }

    /// Applies the staged update at the next quit, however the app quits.
    pub fn install_on_quit(&self, relaunch: bool) {
        let mut state = self.state();
        if state.staged.is_some() {
            state.armed = Some(relaunch);
        }
    }

    /// Quits now and applies the staged update, starting the app again after.
    pub fn quit_and_install(&self) {
        let channel = self.channel();
        {
            let mut state = self.state();
            if !state.staged.as_ref().is_some_and(|s| s.allowed_on(channel)) {
                return;
            }
            state.armed = Some(true);
        }
        (self.0.options.quit)();
    }

    /// Call while the app quits, after its last chance to cancel. Starts the armed update.
    /// Only the first call acts, since apps can report one quit several times.
    pub fn handle_quit(&self) {
        let options = &self.0.options;
        let channel = self.channel();
        let automatic = (options.install_on_quit)();
        let (staged, relaunch) = {
            let mut state = self.state();
            if std::mem::replace(&mut state.quitting, true) {
                return;
            }
            let Some(relaunch) = state.armed.or(automatic.then_some(false)) else {
                return;
            };
            match &state.staged {
                Some(staged) if staged.allowed_on(channel) => (staged.update.clone(), relaunch),
                _ => return,
            }
        };
        let flags = relaunch.then_some(options.relaunch_args.as_slice());
        if let Err(error) = apply(
            &staged,
            &options.dir,
            flags,
            std::process::id(),
            &*options.launcher,
        ) {
            let message = format!("The update couldn't start: {}", error.first_line());
            self.state().set(UpdateStatus::Error { message });
        }
    }

    /// Starts or stops scheduled checks. The first runs shortly after this call.
    pub fn set_auto_check(&self, enabled: bool) {
        self.schedule(enabled.then_some((STARTUP_CHECK_DELAY, WAKE_INTERVAL)));
    }

    fn schedule(&self, delays: Option<(Duration, Duration)>) {
        let mut timer = self.0.timer.lock().unwrap_or_else(PoisonError::into_inner);
        *timer = None;
        let Some((startup, wake)) = delays.filter(|_| self.0.ready.is_some()) else {
            return;
        };
        let (sender, stopped) = channel();
        *timer = Some(sender);
        let inner = Arc::downgrade(&self.0);
        thread::spawn(move || {
            let mut schedule = Schedule::default();
            let mut delay = startup;
            while stopped.recv_timeout(delay) == Err(RecvTimeoutError::Timeout) {
                let Some(updater) = inner.upgrade().map(Updater) else {
                    return;
                };
                if schedule.due(SystemTime::now(), updater.channel()) {
                    updater.run_check(true);
                }
                delay = wake;
            }
        });
    }
}

#[cfg(test)]
#[path = "updater_tests.rs"]
mod tests;
