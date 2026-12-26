//! Runs the real swap helper on disposable apps.
use super::*;
use crate::{installed::contents, launch::SystemLauncher};
use std::{
    os::unix::fs::MetadataExt,
    process::{Child, Command, ExitStatus, Stdio},
    thread::{self, sleep},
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

const LINUX: [&str; 2] = ["linux", ""];
const DARWIN: [&str; 2] = ["darwin", "Contents/MacOS/App"];

/// Relaunches without flags. A stand-in for macOS `open` records its arguments and opens nothing.
fn script(pid: u32, target: &Path, staged: &Path, kind: [&str; 2]) -> Command {
    let parent = target.parent().unwrap();
    let tools = parent.join("tools");
    fs::create_dir_all(&tools).unwrap();
    let open = tools.join("open");
    let record = "#!/bin/sh\necho \"$(printf '[%s]' \"$@\")\" > \"$(dirname \"$0\")/launched\"\n";
    fs::write(&open, record).unwrap();
    set_mode(&open, EXECUTABLE_MODE).unwrap();
    let path = format!("{}:{}", tools.display(), std::env::var("PATH").unwrap());
    let inode = fs::symlink_metadata(target).map_or(0, |metadata| metadata.ino());
    let held = File::open(target).ok();
    let platform = if kind == LINUX {
        UpdatePlatform::Linux
    } else {
        UpdatePlatform::Darwin
    };
    let contents = contents(platform, target, Path::new(kind[1])).unwrap_or_default();
    let aside = aside_path(target).unwrap();
    let swap_record = tools.join(SWAP_RECORD_NAME);
    let mut command = Command::new(SHELL);
    command
        .args(["-c", SWAP_SCRIPT, SHELL, &pid.to_string()])
        .args([target, staged])
        .args(kind)
        .args([
            &inode.to_string(),
            &contents,
            aside.to_str().unwrap(),
            swap_record.to_str().unwrap(),
            "deadbeef01234567",
            RELAUNCH,
        ])
        .stdin(held.map_or_else(Stdio::null, Stdio::from))
        .env("PATH", path);
    command
}

fn run_script(target: &Path, staged: &Path, kind: [&str; 2]) -> ExitStatus {
    run_with_flags(target, staged, kind, &[])
}

fn run_with_flags(target: &Path, staged: &Path, kind: [&str; 2], flags: &[&str]) -> ExitStatus {
    let mut exited = Command::new("true").spawn().unwrap();
    exited.wait().unwrap();
    let mut script = script(exited.id(), target, staged, kind);
    script.args(flags).status().unwrap()
}

/// A program that leaves `launched` in the tools folder when it runs.
fn program(at: &Path, dir: &Path, text: &str) {
    let marker = dir.join("tools/launched");
    fs::write(
        at,
        format!("#!/bin/sh\n# {text}\necho ran > '{}'\n", marker.display()),
    )
    .unwrap();
    set_mode(at, EXECUTABLE_MODE).unwrap();
}

fn mac_bundle(at: &Path, dir: &Path, text: &str) {
    fs::create_dir_all(at.join("Contents/MacOS")).unwrap();
    fs::write(at.join("Contents/Info.plist"), text).unwrap();
    program(&at.join("Contents/MacOS/App"), dir, text);
}

fn assert_never_launched(dir: &Path) {
    sleep(RUNNING_GRACE);
    assert!(!dir.join("tools/launched").exists(), "relaunched");
}

#[test]
fn an_app_that_cannot_be_set_aside_stays_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let staged = dir.path().join("staged");
    fs::write(&staged, "new").unwrap();
    let missing = dir.path().join("missing");
    assert!(!run_script(&missing, &staged, LINUX).success());
    assert_eq!(fs::read_to_string(&staged).unwrap(), "new");
    assert_eq!(names(dir.path()), ["staged", "tools"]);
}

#[test]
fn files_next_to_the_app_survive_the_swap() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    program(&path("App"), dir.path(), "1");
    program(&path("New"), dir.path(), "2");
    fs::create_dir(path("App.old")).unwrap();
    fs::write(path("App.old").join("theirs"), "0").unwrap();
    assert!(run_script(&path("App"), &path("New"), LINUX).success());
    assert!(fs::read_to_string(path("App")).unwrap().contains("# 2"));
    assert!(path("App.old").join("theirs").exists());
    assert_eq!(names(dir.path()), ["App", "App.old", "tools"]);
    wait_for(&path("tools/launched"));
}

#[test]
fn bundles_and_links_to_them_are_replaced_and_relaunched() {
    let flags = ["--profile", "an owner's"];
    let cases = [
        (false, &[][..], ""),
        (false, &flags, "[--args][--profile][an owner's]"),
        (true, &[], ""),
    ];
    for (linked, flags, passed) in cases {
        let dir = tempfile::tempdir().unwrap();
        let path = |name: &str| dir.path().join(name);
        mac_bundle(&path("Real.app"), dir.path(), "1");
        mac_bundle(&path("New.app"), dir.path(), "2");
        if linked {
            std::os::unix::fs::symlink("Real.app", path("App.app")).unwrap();
        } else {
            fs::rename(path("Real.app"), path("App.app")).unwrap();
        }
        assert!(run_with_flags(&path("App.app"), &path("New.app"), DARWIN, flags).success());
        let version = |app: &str| fs::read_to_string(path(app).join("Contents/Info.plist"));
        assert_eq!(version("App.app").unwrap(), "2");
        assert!(!path("App.app").is_symlink());
        assert_eq!(version("Real.app").ok().as_deref(), linked.then_some("1"));
        assert_nothing_set_aside(dir.path());
        let opened = format!("[-n][{}]{passed}\n", path("App.app").display());
        assert_eq!(wait_for(&path("tools/launched")), opened);
    }
}

type Place = fn(&Path, &Path);

/// What can sit at the app's path without being the app.
fn impostors(kind: [&str; 2]) -> Vec<Place> {
    let folder: Place = |at, _| {
        fs::create_dir(at).unwrap();
        fs::write(at.join("sample.txt"), "theirs").unwrap();
    };
    if kind == LINUX {
        let link: Place = |at, dir| {
            program(&dir.join("other"), dir, "theirs");
            std::os::unix::fs::symlink("other", at).unwrap();
        };
        return vec![folder, link];
    }
    let file: Place = |at, _| fs::write(at, "theirs").unwrap();
    let other_app: Place = |at, dir| {
        mac_bundle(at, dir, "theirs");
        let programs = at.join("Contents/MacOS");
        fs::rename(programs.join("App"), programs.join("Other")).unwrap();
    };
    vec![folder, file, other_app]
}

/// Everything under `dir`, without following links.
fn snapshot(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_symlink() {
            let link = fs::read_link(&path).unwrap();
            found.push((path, link.into_os_string().into_encoded_bytes()));
        } else if path.is_dir() {
            found.extend(snapshot(&path));
            found.push((path, Vec::new()));
        } else {
            let bytes = fs::read(&path).unwrap();
            found.push((path, bytes));
        }
    }
    found.sort();
    found
}

#[test]
fn anything_but_the_app_stays_in_place_and_is_never_launched() {
    for kind in [LINUX, DARWIN] {
        for place in impostors(kind) {
            let dir = tempfile::tempdir().unwrap();
            let (target, staged) = (dir.path().join("App"), dir.path().join("New"));
            place(&target, dir.path());
            fs::write(&staged, "new").unwrap();
            // Creates the tools folder, so the snapshots match.
            script(0, &target, &staged, kind);
            let before = snapshot(dir.path());
            assert!(!run_script(&target, &staged, kind).success());
            assert_never_launched(dir.path());
            assert_eq!(snapshot(dir.path()), before);
        }
    }
}

/// Looks just like the app, as a manual reinstall would.
fn reinstall(kind: [&str; 2]) -> Place {
    if kind == LINUX {
        |at, dir| program(at, dir, "reinstalled")
    } else {
        |at, dir| mac_bundle(at, dir, "reinstalled")
    }
}

fn remove(path: &Path) {
    if path.is_dir() {
        fs::remove_dir_all(path).unwrap();
    } else {
        fs::remove_file(path).unwrap();
    }
}

/// Runs the helper around `change` and expects it to leave the result alone.
fn refuses_after(
    kind: [&str; 2],
    staged_exists: bool,
    while_waiting: bool,
    change: impl Fn(&Path, &Path),
) {
    let build = if kind == LINUX { program } else { mac_bundle };
    let dir = tempfile::tempdir().unwrap();
    let (target, staged) = (dir.path().join("App"), dir.path().join("New"));
    build(&target, dir.path(), "1");
    if staged_exists {
        build(&staged, dir.path(), "2");
    }
    let app = running_app();
    // Only the helper may hold the app open, so the command must be gone before the change.
    let mut helper = {
        let mut command = script(app.id(), &target, &staged, kind);
        if while_waiting {
            let helper = command.spawn().unwrap();
            drop(command);
            sleep(RUNNING_GRACE);
            change(&target, dir.path());
            helper
        } else {
            change(&target, dir.path());
            command.spawn().unwrap()
        }
    };
    let before = snapshot(dir.path());
    quit(app);
    assert!(!helper.wait().unwrap().success());
    assert_never_launched(dir.path());
    assert_eq!(snapshot(dir.path()), before);
}

#[test]
fn whatever_replaces_the_app_survives() {
    thread::scope(|scope| {
        for kind in [LINUX, DARWIN] {
            for place in impostors(kind).into_iter().chain([reinstall(kind)]) {
                for (staged, waiting) in [(true, true), (true, false), (false, true)] {
                    // Deleting the app could free its inode for the replacement.
                    scope.spawn(move || {
                        refuses_after(kind, staged, waiting, |target, dir| {
                            remove(target);
                            place(target, dir);
                        });
                    });
                }
            }
            // The same folder or file with new contents.
            for waiting in [true, false] {
                scope.spawn(move || refuses_after(kind, true, waiting, reinstall(kind)));
            }
        }
    });
}

#[test]
fn read_only_folders_in_the_old_app_are_removed() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    mac_bundle(&path("App.app"), dir.path(), "1");
    mac_bundle(&path("New.app"), dir.path(), "2");
    set_mode(&path("App.app/Contents/MacOS"), 0o555).unwrap();
    assert!(run_script(&path("App.app"), &path("New.app"), DARWIN).success());
    assert_eq!(names(dir.path()), ["App.app", "tools"]);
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
    let index = build_index(&path, UpdatePlatform::Linux, "x64", dir.path())
        .unwrap()
        .index;
    let rebuilt = RebuiltUpdate {
        path: path.clone(),
        entries: index.entries,
    };
    let update = stage(&target, rebuilt, "1.0.1", &host.exe).unwrap();
    let flag = "--user-data-dir=an owner's profile";
    let flags = [marker.clone().into(), flag.into()];
    let app = running_app();
    apply(&update, dir.path(), Some(&flags), app.id(), &SystemLauncher).unwrap();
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
    assert!(!dir.path().join(SWAP_RECORD_NAME).exists());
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
    let index = build_index(&path, UpdatePlatform::Darwin, "arm64", &root)
        .unwrap()
        .index;
    let rebuilt = RebuiltUpdate {
        path: path.clone(),
        entries: index.entries,
    };
    let update = stage(&target, rebuilt, "1.0.1", &host.exe).unwrap();
    let app = running_app();
    let flag = "--user-data-dir=owner's";
    apply(
        &update,
        &root,
        Some(&[flag.into()]),
        app.id(),
        &SystemLauncher,
    )
    .unwrap();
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
    assert!(!root.join(SWAP_RECORD_NAME).exists());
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
