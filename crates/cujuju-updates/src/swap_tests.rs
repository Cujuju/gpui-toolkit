//! Runs the real swap helper on disposable apps.
use super::*;
use crate::launch::SystemLauncher;
use std::{
    process::{Child, Command, ExitStatus},
    thread::sleep,
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(50);
/// Long enough for a helper that ignores the running app to act.
const RUNNING_GRACE: Duration = Duration::from_millis(600);

fn wait_for(marker: &Path) -> String {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let text = fs::read_to_string(marker).unwrap_or_default();
        if text.ends_with('\n') {
            return text;
        }
        assert!(
            Instant::now() < deadline,
            "no launch in {}",
            marker.display()
        );
        sleep(POLL);
    }
}

fn names(dir: &Path) -> Vec<String> {
    let entries = fs::read_dir(dir).unwrap();
    let mut names: Vec<_> = entries
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn assert_nothing_set_aside(dir: &Path) {
    assert!(!names(dir).iter().any(|name| name.contains(".old")));
}

/// Stands in for the quitting app.
fn running_app() -> Child {
    Command::new("sleep").arg("60").spawn().unwrap()
}
fn quit(mut app: Child) {
    app.kill().unwrap();
    app.wait().unwrap();
}

fn run_script(target: &Path, staged: &Path) -> ExitStatus {
    let mut exited = Command::new("true").spawn().unwrap();
    let pid = exited.id().to_string();
    exited.wait().unwrap();
    Command::new(SHELL)
        .args(["-c", SWAP_SCRIPT, SHELL, &pid])
        .args([target, staged])
        .args(["linux", ""])
        .status()
        .unwrap()
}

#[test]
fn an_app_that_cannot_be_set_aside_stays_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let staged = dir.path().join("staged");
    fs::write(&staged, "new").unwrap();
    let missing = dir.path().join("missing");
    assert!(!run_script(&missing, &staged).success());
    assert_eq!(fs::read_to_string(&staged).unwrap(), "new");
    assert_eq!(names(dir.path()), ["staged"]);
}

#[test]
fn files_next_to_the_app_survive_the_swap() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    fs::write(path("App"), "1").unwrap();
    fs::write(path("New"), "2").unwrap();
    fs::create_dir(path("App.old")).unwrap();
    fs::write(path("App.old").join("theirs"), "0").unwrap();
    assert!(run_script(&path("App"), &path("New")).success());
    assert_eq!(fs::read_to_string(path("App")).unwrap(), "2");
    assert!(path("App.old").join("theirs").exists());
    assert_eq!(names(dir.path()), ["App", "App.old"]);
}

/// Something else can take the app's place while it quits.
#[test]
fn folders_and_links_in_place_of_the_app_are_put_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    fs::write(path("New"), "2").unwrap();
    fs::create_dir(path("App")).unwrap();
    fs::write(path("App").join("theirs"), "0").unwrap();
    run_script(&path("App"), &path("New"));
    assert_eq!(fs::read_to_string(path("App").join("theirs")).unwrap(), "0");
    assert_eq!(names(dir.path()), ["App", "New"]);
    std::os::unix::fs::symlink("App", path("Link")).unwrap();
    run_script(&path("Link"), &path("New"));
    assert!(path("Link").is_symlink());
    assert_eq!(names(dir.path()), ["App", "Link", "New"]);
}

#[cfg(target_os = "linux")]
fn app_image(version: &str) -> String {
    format!("#!/bin/sh\nprintf '%s %s\\n' '{version}' \"$2\" > \"$1\"\n")
}

/// The whole Linux path: stage, wait for quit, swap or restore, and relaunch with flags.
#[cfg(target_os = "linux")]
fn swap_app_image(lose_staged: bool, expected: &str) {
    let dir = tempfile::Builder::new()
        .prefix("install owner's app-")
        .tempdir()
        .unwrap();
    let installed = dir.path().join("App.AppImage");
    let path = dir.path().join("New App.AppImage");
    let marker = dir.path().join("relaunched");
    fs::write(&installed, app_image("1.0.0")).unwrap();
    set_mode(&installed, 0o700).unwrap();
    fs::write(&path, app_image("1.0.1")).unwrap();
    let host = Host {
        appimage: Some(installed.clone()),
        ..host(UpdatePlatform::Linux, "/tmp/mount/app")
    };
    let target = install_target(&host, "App").unwrap();
    let index = build_index(&path, UpdatePlatform::Linux, "x64", dir.path()).unwrap();
    let rebuilt = RebuiltUpdate {
        path: path.clone(),
        entries: index.entries,
    };
    let update = stage(&target, rebuilt, "1.0.1", &host.exe).unwrap();
    let flag = "--user-data-dir=an owner's profile";
    let flags = [marker.clone().into(), flag.into()];
    let app = running_app();
    apply(&update, Some(&flags), app.id(), &SystemLauncher).unwrap();
    if lose_staged {
        fs::remove_file(&path).unwrap();
    }
    sleep(RUNNING_GRACE);
    assert_eq!(fs::read_to_string(&installed).unwrap(), app_image("1.0.0"));
    quit(app);
    assert_eq!(wait_for(&marker), format!("{expected} {flag}\n"));
    assert_eq!(fs::read_to_string(&installed).unwrap(), app_image(expected));
    assert!(!path.exists());
    assert_nothing_set_aside(dir.path());
}

#[cfg(target_os = "linux")]
#[test]
fn an_app_image_is_replaced_after_quit_and_relaunched() {
    swap_app_image(false, "1.0.1");
}

#[cfg(target_os = "linux")]
#[test]
fn a_failed_swap_restores_and_relaunches_the_original() {
    swap_app_image(true, "1.0.0");
}

/// The bundle's executable records its version, bundle path and first flag.
#[cfg(target_os = "macos")]
fn mac_app(at: &Path, version: &str, id: &str, marker: &Path) -> PathBuf {
    let bundle = at.join("App.app");
    let contents = bundle.join("Contents");
    fs::create_dir_all(contents.join("MacOS")).unwrap();
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>{id}</string>
<key>CFBundleExecutable</key><string>App</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>{version}</string>
<key>CFBundleVersion</key><string>{version}</string>
<key>LSBackgroundOnly</key><true/>
</dict></plist>
"#
    );
    fs::write(contents.join("Info.plist"), plist).unwrap();
    let executable = contents.join("MacOS").join("App");
    let script = format!(
        "#!/bin/sh\necho \"{version} $(cd \"$(dirname \"$0\")/../..\" && pwd -P) $1\" >> '{}'\n",
        marker.display()
    );
    fs::write(&executable, script).unwrap();
    set_mode(&executable, EXECUTABLE_MODE).unwrap();
    bundle
}

/// The whole macOS path, relaunched by LaunchServices.
#[cfg(target_os = "macos")]
fn swap_bundle(lose_staged: bool, expected: &str) {
    let dir = tempfile::tempdir().unwrap();
    // LaunchServices reports /private/var for /var.
    let root = dir.path().canonicalize().unwrap();
    let marker = root.join("launches");
    let id = format!("test.cujuju-updates.{}.{lose_staged}", std::process::id());
    let installed = mac_app(&root.join("Applications"), "1.0.0", &id, &marker);
    let path = mac_app(&root.join("staged"), "1.0.1", &id, &marker);
    let exe = installed.join("Contents/MacOS/App");
    let host = host(UpdatePlatform::Darwin, exe);
    let target = install_target(&host, "App").unwrap();
    let index = build_index(&path, UpdatePlatform::Darwin, "arm64", &root).unwrap();
    let rebuilt = RebuiltUpdate {
        path: path.clone(),
        entries: index.entries,
    };
    let update = stage(&target, rebuilt, "1.0.1", &host.exe).unwrap();
    let app = running_app();
    let flag = "--user-data-dir=owner's";
    apply(&update, Some(&[flag.into()]), app.id(), &SystemLauncher).unwrap();
    if lose_staged {
        fs::remove_dir_all(&path).unwrap();
    }
    sleep(RUNNING_GRACE);
    let contents = installed.join("Contents");
    assert!(plist_names_version(&contents, "1.0.0"));
    quit(app);
    let launched = format!("{expected} {} {flag}\n", installed.display());
    assert_eq!(wait_for(&marker), launched);
    assert!(plist_names_version(&contents, expected));
    assert!(!path.exists());
    assert_nothing_set_aside(&root.join("Applications"));
}

#[cfg(target_os = "macos")]
#[test]
fn a_bundle_is_replaced_after_quit_and_relaunched() {
    swap_bundle(false, "1.0.1");
}

#[cfg(target_os = "macos")]
#[test]
fn a_failed_bundle_swap_restores_and_relaunches_the_original() {
    swap_bundle(true, "1.0.0");
}
