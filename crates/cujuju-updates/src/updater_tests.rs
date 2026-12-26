use super::*;
use crate::{
    Host, Launcher, Request, Response, UpdatePlatform,
    fixtures::{
        CONTEXT, FakeGitHub, FakeRelease, NIGHTLY, REPO, STABLE, pack_name, plist, public_pem,
    },
};
use std::{
    ffi::OsString,
    fs::File,
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};
use tempfile::TempDir;

type Hook = Box<dyn Fn(&str) -> Option<io::Result<Response>> + Send + Sync>;

/// Everything the host and network can change while an updater runs.
struct World {
    channel: Mutex<UpdateChannel>,
    auto_download: AtomicBool,
    install_on_quit: AtomicBool,
    github: Mutex<Arc<FakeGitHub>>,
    /// Sees each URL first and may answer it.
    hook: Mutex<Option<Arc<Hook>>>,
    launches: Mutex<Vec<(PathBuf, Vec<OsString>)>>,
    launch_error: AtomicBool,
    quits: Mutex<usize>,
    updater: Mutex<Option<Updater>>,
}

struct Recorder(Arc<World>);
impl Launcher for Recorder {
    fn start(&self, program: &Path, args: &[OsString], _: Option<File>) -> io::Result<()> {
        let launch = (program.into(), args.into());
        self.0.launches.lock().unwrap().push(launch);
        if self.0.launch_error.load(Ordering::Relaxed) {
            return Err(io::Error::other("spawn failed\nstack"));
        }
        Ok(())
    }
    fn start_elevated(&self, _: &Path, _: &[OsString]) -> io::Result<()> {
        panic!("no test launch needs elevation");
    }
}

struct Fixture {
    dir: TempDir,
    world: Arc<World>,
    updater: Updater,
    events: Receiver<UpdaterEvent>,
}

fn releases() -> [FakeRelease; 2] {
    [
        FakeRelease::stable("0.2.0", "stable build"),
        FakeRelease::nightly("0.3.0", "nightly build"),
    ]
}

impl Fixture {
    fn new() -> Self {
        Self::with(&releases(), |_| {})
    }
    fn with(releases: &[FakeRelease], change: impl FnOnce(&mut UpdaterOptions)) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let world = Arc::new(World {
            channel: Mutex::new(STABLE),
            auto_download: AtomicBool::new(false),
            install_on_quit: AtomicBool::new(false),
            github: Mutex::new(Arc::new(FakeGitHub::new(releases))),
            hook: Mutex::new(None),
            launches: Mutex::default(),
            launch_error: AtomicBool::new(false),
            quits: Mutex::new(0),
            updater: Mutex::new(None),
        });
        let [channel, auto, install, net, quit] = std::array::from_fn(|_| world.clone());
        let transport = move |request: &Request<'_>| {
            let hook = net.hook.lock().unwrap().clone();
            if let Some(answer) = hook.and_then(|hook| hook(request.url)) {
                return answer;
            }
            let github = net.github.lock().unwrap().clone();
            github.get(request)
        };
        let mut options = UpdaterOptions {
            app_name: "App".into(),
            version: "0.1.0".into(),
            packaged: true,
            repo: REPO.into(),
            public_key: public_pem().into(),
            signature_context: CONTEXT.into(),
            dir: dir.path().join("updates"),
            channel: Box::new(move || *channel.channel.lock().unwrap()),
            auto_download: Box::new(move || auto.auto_download.load(Ordering::Relaxed)),
            install_on_quit: Box::new(move || install.install_on_quit.load(Ordering::Relaxed)),
            relaunch_args: Vec::new(),
            quit: Box::new(move || {
                *quit.quits.lock().unwrap() += 1;
                let updater = quit.updater.lock().unwrap().clone();
                updater.unwrap().handle_quit();
            }),
            transport: Arc::new(transport),
            launcher: Arc::new(Recorder(world.clone())),
            host: Host {
                platform: Some(UpdatePlatform::Win32),
                arch: "x64".into(),
                exe: {
                    let exe = dir.path().join("App.exe");
                    fs::write(&exe, "installed 0.1.0").unwrap();
                    exe
                },
                appimage: None,
            },
        };
        change(&mut options);
        let updater = Updater::new(options);
        *world.updater.lock().unwrap() = Some(updater.clone());
        let events = updater.subscribe();
        Self {
            dir,
            world,
            updater,
            events,
        }
    }
    fn set_channel(&self, channel: UpdateChannel) {
        *self.world.channel.lock().unwrap() = channel;
    }
    fn automatic(self) -> Self {
        self.world.auto_download.store(true, Ordering::Relaxed);
        self
    }
    fn publish(&self, releases: &[FakeRelease]) {
        *self.world.github.lock().unwrap() = Arc::new(FakeGitHub::new(releases));
    }
    fn hook(&self, hook: impl Fn(&str) -> Option<io::Result<Response>> + Send + Sync + 'static) {
        *self.world.hook.lock().unwrap() = Some(Arc::new(Box::new(hook)));
    }
    fn urls(&self) -> usize {
        let github = self.world.github.lock().unwrap().clone();
        github.urls.lock().unwrap().len()
    }
    fn staged(&self, version: &str) -> PathBuf {
        self.dir
            .path()
            .join("updates/staged")
            .join(pack_name(version))
    }
    fn launches(&self) -> Vec<(PathBuf, Vec<OsString>)> {
        self.world.launches.lock().unwrap().clone()
    }
    fn launched_installer(&self, index: usize) -> (PathBuf, String) {
        let launches = self.launches();
        let payload = crate::windows_guard::decode_guard_payload(&launches[index].1);
        (
            PathBuf::from(payload["staged"].as_str().unwrap()),
            payload["installer_args"].as_str().unwrap().into(),
        )
    }
    fn statuses(&self) -> Vec<UpdateStatus> {
        let events = self.events.try_iter();
        events
            .filter_map(|event| match event {
                UpdaterEvent::Status(status) => Some(status),
                UpdaterEvent::Found { .. } => None,
            })
            .collect()
    }
}

fn available(version: &str, nightly: bool) -> UpdateStatus {
    let version = version.into();
    UpdateStatus::Available { version, nightly }
}
fn ready(version: &str, nightly: bool) -> UpdateStatus {
    let version = version.into();
    UpdateStatus::Ready { version, nightly }
}
fn error_text(status: UpdateStatus) -> String {
    match status {
        UpdateStatus::Error { message } => message,
        status => panic!("expected an error, got {status:?}"),
    }
}

#[test]
fn builds_that_cannot_update_say_why() {
    type Change = fn(&mut UpdaterOptions);
    let cases: [(&str, Change); 4] = [
        ("installed builds", |o| o.packaged = false),
        ("public key", |o| o.public_key.clear()),
        ("not an Ed25519 key", |o| o.public_key = "junk".into()),
        ("dotted number", |o| o.version = "1.0.0-dev".into()),
    ];
    for (expected, change) in cases {
        let f = Fixture::with(&releases(), change);
        let UpdateStatus::Unavailable { reason } = f.updater.status() else {
            panic!("{expected}: the updater must be unavailable");
        };
        assert!(reason.contains(expected), "{reason}");
        f.updater.check();
        f.updater.set_auto_check(true);
        assert_eq!(f.urls(), 0);
    }
}

#[test]
fn an_update_is_found_downloaded_staged_and_installed_with_a_relaunch() {
    let f = Fixture::new();
    f.updater.check();
    assert_eq!(f.updater.status(), available("0.2.0", false));
    f.updater.download();
    assert_eq!(f.updater.status(), ready("0.2.0", false));
    assert_eq!(fs::read(f.staged("0.2.0")).unwrap(), b"stable build");
    let statuses = f.statuses();
    assert_eq!(statuses[0], UpdateStatus::Checking);
    assert!(
        statuses
            .iter()
            .any(|status| matches!(status, UpdateStatus::Downloading { percent: 100, .. }))
    );
    f.updater.quit_and_install();
    assert_eq!(*f.world.quits.lock().unwrap(), 1);
    assert_eq!(f.launches().len(), 1);
    assert_eq!(
        f.launched_installer(0),
        (f.staged("0.2.0"), "--updated /S --force-run".into())
    );
}

#[test]
fn a_failed_start_at_quit_becomes_a_one_line_error() {
    let f = Fixture::new().automatic();
    f.updater.check();
    f.world.launch_error.store(true, Ordering::Relaxed);
    f.updater.quit_and_install();
    let error = error_text(f.updater.status());
    assert_eq!(error, "The update couldn't start: spawn failed");
}

#[test]
fn a_plain_quit_installs_only_when_enabled_or_armed() {
    let f = Fixture::new().automatic();
    f.updater.install_on_quit(true);
    f.updater.check();
    f.updater.handle_quit();
    assert_eq!(f.launches(), [], "arming needs a staged update");

    let f = Fixture::new().automatic();
    f.updater.check();
    f.world.install_on_quit.store(true, Ordering::Relaxed);
    f.updater.handle_quit();
    assert_eq!(f.launches().len(), 1);
    assert_eq!(
        f.launched_installer(0),
        (f.staged("0.2.0"), "--updated /S".into())
    );

    let f = Fixture::new().automatic();
    f.updater.check();
    f.updater.install_on_quit(true);
    f.updater.handle_quit();
    assert_eq!(f.launched_installer(0).1, "--updated /S --force-run");
}

#[test]
fn a_staged_file_changed_after_ready_is_never_started() {
    for restart in [false, true] {
        let f = Fixture::new().automatic();
        f.world.install_on_quit.store(true, Ordering::Relaxed);
        f.updater.check();
        assert_eq!(f.updater.status(), ready("0.2.0", false));
        fs::write(f.staged("0.2.0"), "other bytes!").unwrap();
        if restart {
            f.updater.quit_and_install();
        } else {
            f.updater.handle_quit();
        }
        assert_eq!(f.launches(), []);
        assert!(error_text(f.updater.status()).contains("signed index"));
    }
}

#[test]
fn switching_to_stable_drops_a_staged_nightly() {
    let f = Fixture::new();
    f.world.install_on_quit.store(true, Ordering::Relaxed);
    f.set_channel(NIGHTLY);
    f.updater.check();
    f.updater.download();
    assert_eq!(f.updater.status(), ready("0.3.0", true));
    f.set_channel(STABLE);
    // Even before the next check, a nightly must not install.
    f.updater.quit_and_install();
    assert_eq!(*f.world.quits.lock().unwrap(), 0);
    f.updater.check();
    assert_eq!(f.updater.status(), available("0.2.0", false));
    f.updater.handle_quit();
    assert_eq!(f.launches(), []);
}

#[test]
fn a_nightly_found_before_switching_to_stable_is_not_downloaded() {
    let f = Fixture::new();
    f.set_channel(NIGHTLY);
    f.updater.check();
    f.set_channel(STABLE);
    f.updater.download();
    assert_eq!(f.updater.status(), available("0.2.0", false));
}

/// Switches to stable from inside the request that ends with `suffix`.
fn switch_during(suffix: &'static str, before: impl FnOnce(&Fixture)) -> Fixture {
    let f = Fixture::new();
    f.set_channel(NIGHTLY);
    before(&f);
    let world = f.world.clone();
    f.hook(move |url| {
        if url.ends_with(suffix) && *world.channel.lock().unwrap() == NIGHTLY {
            *world.channel.lock().unwrap() = STABLE;
            // A second check while one runs is ignored, not queued.
            let updater = world.updater.lock().unwrap().clone().unwrap();
            updater.check();
        }
        None
    });
    f
}

#[test]
fn a_channel_switch_during_work_restarts_on_the_new_channel() {
    let checking = switch_during("update-win32.json", |_| {});
    checking.updater.check();
    let downloading = switch_during(".index", |f| f.updater.check());
    downloading.statuses();
    downloading.updater.download();
    for f in [checking, downloading] {
        assert_eq!(f.updater.status(), available("0.2.0", false));
        let nightly = [available("0.3.0", true), ready("0.3.0", true)];
        assert!(f.statuses().iter().all(|status| !nightly.contains(status)));
    }
}

#[test]
fn a_check_owns_what_it_found_until_its_download_ends() {
    // The host setting is read between the check and its download. A switch there checks again.
    let slot = Arc::new(Mutex::new(None::<(Updater, Arc<World>)>));
    let (reader, reads) = (slot.clone(), AtomicBool::new(false));
    let f = Fixture::with(&releases(), |options| {
        options.auto_download = Box::new(move || {
            if reads.swap(true, Ordering::Relaxed) {
                return false;
            }
            let (updater, world) = reader.lock().unwrap().clone().unwrap();
            *world.channel.lock().unwrap() = NIGHTLY;
            updater.check();
            updater.download();
            true
        });
    });
    *slot.lock().unwrap() = Some((f.updater.clone(), f.world.clone()));
    f.updater.check();
    assert_eq!(f.updater.status(), available("0.3.0", true));
    let seen = [UpdateStatus::Checking, UpdateStatus::Checking];
    assert_eq!(
        f.statuses(),
        [&seen[..], &[available("0.3.0", true)]].concat()
    );
}

#[test]
fn a_ready_event_means_cleanup_is_over_and_a_new_check_can_start() {
    let f = Fixture::new().automatic();
    f.set_channel(NIGHTLY);
    let versions = ["0.4.0", "0.5.0", "0.6.0", "0.7.0"];
    let events = f.updater.subscribe();
    let updates = f.dir.path().join("updates");
    let (updater, github) = (f.updater.clone(), f.world.clone());
    let follower = thread::spawn(move || {
        for (i, version) in versions.iter().enumerate() {
            let ready = UpdaterEvent::Status(ready(version, true));
            while events.recv_timeout(Duration::from_secs(10)).unwrap() != ready {}
            assert_eq!(fs::read_dir(&updates).unwrap().count(), 1);
            if let Some(next) = versions.get(i + 1) {
                let releases = [FakeRelease::nightly(next, next)];
                *github.github.lock().unwrap() = Arc::new(FakeGitHub::new(&releases));
                updater.check();
            }
        }
    });
    f.publish(&[FakeRelease::nightly(versions[0], versions[0])]);
    f.updater.check();
    follower.join().unwrap();
    f.updater.quit_and_install();
    assert_eq!(fs::read(f.launched_installer(0).0).unwrap(), b"0.7.0");
}

#[test]
fn repeated_quit_notices_start_one_install() {
    let f = Fixture::new().automatic();
    f.updater.check();
    f.updater.quit_and_install();
    f.updater.handle_quit();
    f.updater.quit_and_install();
    assert_eq!(f.launches().len(), 1);
}

#[test]
fn unchanged_and_replaced_builds_never_interrupt_readiness() {
    let f = Fixture::new().automatic();
    f.set_channel(NIGHTLY);
    f.updater.check();
    f.statuses();
    let before = f.urls();
    f.updater.check();
    assert_eq!(f.urls(), before + 1, "an unchanged build costs one request");
    for (version, bytes) in [("0.4.0", "fourth"), ("0.5.0", "fifth")] {
        f.publish(&[FakeRelease::nightly(version, bytes)]);
        f.updater.check();
        assert_eq!(f.updater.status(), ready(version, true));
    }
    assert_eq!(f.statuses(), [ready("0.4.0", true), ready("0.5.0", true)]);
    let slots = fs::read_dir(f.dir.path().join("updates")).unwrap();
    assert_eq!(slots.count(), 1, "replaced builds are removed");
    f.updater.quit_and_install();
    assert_eq!(fs::read(f.launched_installer(0).0).unwrap(), b"fifth");
}

#[test]
fn a_failed_refresh_keeps_the_previous_install() {
    let offline = |_: &str| Some(Err(io::Error::other("offline")));
    let corrupt = |url: &str| {
        let bad = || crate::fixtures::response(200, None, b"invalid".into());
        url.ends_with(".index").then(|| Ok(bad()))
    };
    let hooks: [Hook; 2] = [Box::new(offline), Box::new(corrupt)];
    for hook in hooks {
        let f = Fixture::new().automatic();
        f.set_channel(NIGHTLY);
        f.updater.check();
        f.publish(&[FakeRelease::nightly("0.4.0", "next")]);
        f.hook(hook);
        f.updater.check();
        assert_eq!(f.updater.status(), ready("0.3.0", true));
        f.updater.quit_and_install();
        assert_eq!(
            fs::read(f.launched_installer(0).0).unwrap(),
            b"nightly build"
        );
    }
}

#[test]
fn quitting_during_a_refresh_installs_the_previous_build() {
    let f = Fixture::new().automatic();
    f.set_channel(NIGHTLY);
    f.updater.check();
    f.publish(&[FakeRelease::nightly("0.4.0", "next")]);
    let world = f.world.clone();
    f.hook(move |url| {
        if url.ends_with(".index") {
            let updater = world.updater.lock().unwrap().clone().unwrap();
            assert_eq!(updater.status(), ready("0.3.0", true));
            updater.quit_and_install();
        }
        None
    });
    f.updater.check();
    assert_eq!(f.launches().len(), 1);
    assert_eq!(
        fs::read(f.launched_installer(0).0).unwrap(),
        b"nightly build"
    );
    assert_eq!(f.updater.status(), ready("0.3.0", true));
}

#[test]
fn a_refresh_never_hides_a_failed_install() {
    for (staged_first, suffix) in [(true, ".index"), (true, ".json"), (false, ".index")] {
        let f = Fixture::new().automatic();
        f.set_channel(NIGHTLY);
        if staged_first {
            f.updater.check();
            f.publish(&[FakeRelease::nightly("0.4.0", "next")]);
        }
        f.world.launch_error.store(true, Ordering::Relaxed);
        let world = f.world.clone();
        let at_quit = Arc::new(Mutex::new(None));
        let seen = at_quit.clone();
        f.hook(move |url| {
            if !url.ends_with(suffix) {
                return None;
            }
            let updater = world.updater.lock().unwrap().clone().unwrap();
            updater.install_on_quit(true);
            updater.handle_quit();
            *seen.lock().unwrap() = Some(updater.status());
            Some(Err(io::Error::other("offline")))
        });
        f.updater.check();
        assert_eq!(f.launches().len(), usize::from(staged_first));
        let at_quit = at_quit.lock().unwrap().clone().expect("a quit");
        assert_eq!(matches!(at_quit, UpdateStatus::Error { .. }), staged_first);
        assert_eq!(f.updater.status(), at_quit, "{suffix}");
        assert_eq!(f.statuses().last(), Some(&at_quit));
        assert!(!f.updater.state().busy);
    }
}

#[test]
fn rejected_and_abandoned_updates_leave_no_files() {
    // The fixture's file isn't a bundle, so it is rebuilt and then fails the bundle check.
    let mut mac = releases();
    mac[0].builds[0].0 = UpdatePlatform::Darwin;
    let f = Fixture::with(&mac, |options| {
        options.host.platform = Some(UpdatePlatform::Darwin);
        let contents = options.dir.with_file_name("App.app").join("Contents");
        fs::create_dir_all(contents.join("MacOS")).unwrap();
        fs::write(contents.join("MacOS/App"), "app").unwrap();
        fs::write(contents.join("Info.plist"), plist("0.1.0")).unwrap();
        options.host.exe = options.dir.with_file_name("App.app/Contents/MacOS/App");
    })
    .automatic();
    f.updater.check();
    assert!(error_text(f.updater.status()).contains("isn't this app's bundle"));
    let files = |f: &Fixture| fs::read_dir(f.dir.path().join("updates")).unwrap().count();
    assert_eq!(files(&f), 0);

    // A signed but empty file never displaces a ready update.
    let f = Fixture::new().automatic();
    f.set_channel(NIGHTLY);
    f.updater.check();
    f.publish(&[FakeRelease::nightly("0.4.0", "")]);
    f.updater.check();
    assert_eq!(f.updater.status(), ready("0.3.0", true));
    assert_eq!(files(&f), 1);

    let f = Fixture::new().automatic();
    let world = f.world.clone();
    f.hook(move |url| {
        if url.ends_with(".exe") {
            let updater = world.updater.lock().unwrap().clone().unwrap();
            updater.handle_quit();
        }
        None
    });
    f.updater.check();
    assert_eq!(files(&f), 0);
}

#[test]
fn a_newer_build_is_offered_when_automatic_downloads_are_off() {
    let f = Fixture::new();
    f.updater.check();
    f.updater.download();
    f.updater.check();
    assert_eq!(f.updater.status(), ready("0.2.0", false));
    f.set_channel(NIGHTLY);
    f.updater.check();
    assert_eq!(f.updater.status(), available("0.3.0", true));
    f.updater.download();
    assert_eq!(f.updater.status(), ready("0.3.0", true));
}

#[test]
fn failures_without_a_staged_build_are_shown_and_leave_no_files() {
    let f = Fixture::new();
    f.hook(|url| {
        let evil = || crate::fixtures::response(200, None, b"evil".into());
        url.ends_with(".index").then(|| Ok(evil()))
    });
    f.updater.check();
    f.updater.download();
    assert!(error_text(f.updater.status()).contains("does not match"));
    assert_eq!(
        fs::read_dir(f.dir.path().join("updates")).unwrap().count(),
        0
    );

    f.hook(|_| Some(Err(io::Error::other("no route\nwhole response"))));
    f.updater.check();
    assert_eq!(error_text(f.updater.status()), "no route");
}

#[test]
fn files_the_updater_does_not_own_survive() {
    let f = Fixture::new().automatic();
    let theirs = f.dir.path().join("updates/theirs");
    fs::create_dir_all(theirs.parent().unwrap()).unwrap();
    fs::write(&theirs, "keep").unwrap();
    f.updater.check();
    assert_eq!(f.updater.status(), ready("0.2.0", false));
    assert_eq!(fs::read(&theirs).unwrap(), b"keep");
}

#[test]
fn scheduled_checks_announce_each_version_once_and_stop() {
    const FAST: Duration = Duration::from_millis(1);
    const TIMEOUT: Duration = Duration::from_secs(10);
    let f = Fixture::with(&[], |_| {});
    f.updater.check();
    assert!(matches!(f.updater.status(), UpdateStatus::UpToDate { .. }));
    f.publish(&releases());
    f.updater.schedule(Some((FAST, FAST)));
    let deadline = Instant::now() + TIMEOUT;
    let found = |version: &str| UpdaterEvent::Found {
        version: version.into(),
    };
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if f.events.recv_timeout(left).expect("a scheduled check") == found("0.2.0") {
            break;
        }
    }
    f.updater.set_auto_check(false);
    assert!(f.updater.0.timer.lock().unwrap().is_none());
    f.updater.run_check(true);
    f.updater.check();
    assert!(f.events.try_iter().all(|event| event != found("0.2.0")));
    f.set_channel(NIGHTLY);
    f.updater.run_check(true);
    assert!(f.events.try_iter().any(|event| event == found("0.3.0")));
}
