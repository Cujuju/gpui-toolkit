use super::*;
use crate::{
    fixtures::{plist, plist_with, version_entry},
    hash,
    release::build_index,
};
use std::{io, sync::Mutex};
use tempfile::TempDir;

fn host(platform: UpdatePlatform, exe: impl Into<PathBuf>) -> Host {
    Host {
        platform: Some(platform),
        arch: "x64".into(),
        exe: exe.into(),
        appimage: None,
    }
}

#[test]
fn each_platform_finds_what_it_replaces() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("App.exe");
    fs::write(&exe, "installed app").unwrap();
    let windows = host(UpdatePlatform::Win32, &exe);
    let target = install_target(&windows, "App").unwrap();
    assert!(matches!(target, InstallTarget::Installer(_)));
    let seed = dir.path().join(WINDOWS_SEED_NAME);
    assert_eq!(seeds(&target, &windows), [seed]);

    let bundle = format!("{}/App.app", dir.path().display());
    let mac = host(
        UpdatePlatform::Darwin,
        format!("{bundle}/Contents/MacOS/App"),
    );
    write_bundle(Path::new(&bundle), &plist("1.0.0"));
    let target = install_target(&mac, "App").unwrap();
    let InstallTarget::Swap(installed) = &target else {
        panic!("bundles are swapped");
    };
    assert_eq!(installed.executable, Path::new("Contents/MacOS/App"));
    assert_eq!(seeds(&target, &mac), [PathBuf::from(bundle)]);

    let image = dir.path().join("App.AppImage");
    fs::write(&image, "image").unwrap();
    let linux = Host {
        appimage: Some(image.clone()),
        ..host(UpdatePlatform::Linux, "/tmp/mount/app")
    };
    let target = install_target(&linux, "App").unwrap();
    assert_eq!(seeds(&target, &linux), [image]);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3, "probe files");
}

#[test]
fn only_a_file_is_replaced_as_the_app_image() {
    let dir = tempfile::tempdir().unwrap();
    let installed = dir.path().join("App.AppImage");
    let linux = Host {
        appimage: Some(installed.clone()),
        ..host(UpdatePlatform::Linux, "/tmp/mount/app")
    };
    fs::write(&installed, "old").unwrap();
    let target = install_target(&linux, "App").unwrap();
    let path = dir.path().join("New.AppImage");
    let staged = |text: &str| {
        fs::write(&path, text).unwrap();
        let index = build_index(&path, UpdatePlatform::Linux, "x64", dir.path())
            .unwrap()
            .index;
        let entries = index.entries;
        let path = path.clone();
        stage(
            &target,
            RebuiltUpdate { path, entries },
            "1.2.3",
            &linux.exe,
        )
    };
    assert!(staged("").unwrap_err().to_string().contains("is empty"));
    let update = staged("new").unwrap();
    let launcher = FakeLauncher::default();
    let refused = |launches: usize| {
        for result in [
            install_target(&linux, "App").map(drop),
            apply(&update, dir.path(), None, PID, &launcher),
        ] {
            assert!(result.unwrap_err().to_string().contains("not an AppImage"));
        }
        assert_eq!(launcher.count(), launches);
    };
    fs::remove_file(&installed).unwrap();
    refused(0);
    fs::create_dir(&installed).unwrap();
    refused(0);
    #[cfg(unix)]
    {
        fs::remove_dir(&installed).unwrap();
        std::os::unix::fs::symlink("New.AppImage", &installed).unwrap();
        refused(0);
    }
}

#[test]
fn unsupported_installs_say_what_to_do() {
    let mac = |exe: &str| host(UpdatePlatform::Darwin, exe);
    let missing = "/no-such-folder/App.app/Contents/MacOS/App";
    let translocated = "/private/var/x/AppTranslocation/y/App.app/Contents/MacOS/App";
    let cases = [
        (mac(translocated), "Applications folder"),
        (mac("/usr/bin/app"), "app bundle"),
        (mac(missing), "can't write to /no-such-folder"),
        (
            host(UpdatePlatform::Linux, "/usr/bin/app"),
            "AppImage build",
        ),
        (
            Host {
                platform: None,
                ..mac("/app")
            },
            "not supported",
        ),
    ];
    for (host, expected) in cases {
        let error = install_target(&host, "App").unwrap_err().to_string();
        assert!(error.contains(expected), "{error}");
    }
}

/// Fails the first start with an OS code and records every launch.
#[derive(Default)]
struct FakeLauncher {
    fail_start: Option<i32>,
    launches: Mutex<Vec<(bool, PathBuf, Vec<OsString>)>>,
    stdin: Mutex<Option<File>>,
}

impl FakeLauncher {
    fn record(&self, elevated: bool, program: &Path, args: &[OsString]) {
        let launch = (elevated, program.into(), args.into());
        self.launches.lock().unwrap().push(launch);
    }
    fn count(&self) -> usize {
        self.launches.lock().unwrap().len()
    }
}

fn result(code: Option<i32>) -> io::Result<()> {
    code.map_or(Ok(()), |code| Err(io::Error::from_raw_os_error(code)))
}

impl Launcher for FakeLauncher {
    fn start(&self, program: &Path, args: &[OsString], stdin: Option<File>) -> io::Result<()> {
        self.record(false, program, args);
        *self.stdin.lock().unwrap() = stdin;
        result(self.fail_start)
    }
    fn start_elevated(&self, program: &Path, args: &[OsString]) -> io::Result<()> {
        self.record(true, program, args);
        Ok(())
    }
}

const PID: u32 = 42;

fn installer(bytes: &[u8]) -> (TempDir, StagedUpdate) {
    let dir = tempfile::tempdir().unwrap();
    let installed_exe = dir.path().join("installed").join("App.exe");
    fs::create_dir_all(installed_exe.parent().unwrap()).unwrap();
    fs::write(&installed_exe, b"installed-1.0.0").unwrap();
    let path = dir.path().join("App-Setup.exe");
    fs::write(&path, bytes).unwrap();
    let entries = vec![IndexEntry::File {
        path: "App-Setup.exe".into(),
        mode: EXECUTABLE_MODE,
        size: bytes.len() as u64,
        sha512: hash::sha512(bytes),
        chunks: Vec::new(),
    }];
    let rebuilt = RebuiltUpdate { path, entries };
    let target = InstallTarget::Installer(WindowsInstall::open(installed_exe).unwrap().into());
    (dir, StagedUpdate { rebuilt, target })
}

fn os(args: &[&str]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}

#[test]
fn installers_run_silently_and_forward_flags_only_when_relaunching() {
    let (dir, update) = installer(b"installer");
    let launcher = FakeLauncher::default();
    let flags = os(&["--user-data-dir=C:\\User profile"]);
    apply(&update, dir.path(), Some(&flags), PID, &launcher).unwrap();
    apply(&update, dir.path(), None, PID, &launcher).unwrap();
    let launches = launcher.launches.lock().unwrap();
    assert_eq!(launches.len(), 2);
    assert_eq!(launches[0].1, powershell_path());
    let first = crate::windows_guard::decode_guard_payload(&launches[0].2);
    let second = crate::windows_guard::decode_guard_payload(&launches[1].2);
    assert_eq!(first["pid"], PID);
    assert_eq!(first["staged"], update.rebuilt.path.to_str().unwrap());
    assert_eq!(
        first["installer_args"],
        "--updated /S --force-run \"--user-data-dir=C:\\User profile\""
    );
    assert_eq!(second["installer_args"], "--updated /S");
}

#[test]
fn failed_guard_launch_is_reported() {
    const NOT_FOUND: i32 = 2;
    let (dir, update) = installer(b"installer");
    let launcher = FakeLauncher {
        fail_start: Some(NOT_FOUND),
        ..Default::default()
    };
    let Err(Error::Io(error)) = apply(&update, dir.path(), None, PID, &launcher) else {
        panic!("the launch must fail");
    };
    assert_eq!(error.raw_os_error(), Some(NOT_FOUND));
    assert_eq!(launcher.count(), 1);
}

#[test]
fn windows_install_changed_before_shutdown_never_starts_queued_installer() {
    // 1. Installed exe replaced with a newer version before shutdown.
    let (dir, update) = installer(b"older-installer");
    let installed_exe = dir.path().join("installed").join("App.exe");
    let launcher = FakeLauncher::default();
    fs::write(&installed_exe, b"manual-2.0.0").unwrap();
    let error = apply(&update, dir.path(), None, PID, &launcher).unwrap_err();
    assert!(error.to_string().contains("changed while"), "{error}");
    assert_eq!(launcher.count(), 0);

    // 2. Installed exe deleted or replaced with a directory before shutdown.
    let (dir, update) = installer(b"older-installer");
    let installed_exe = dir.path().join("installed").join("App.exe");
    fs::remove_file(&installed_exe).unwrap();
    assert!(apply(&update, dir.path(), None, PID, &launcher).is_err());
    fs::create_dir(&installed_exe).unwrap();
    assert!(apply(&update, dir.path(), None, PID, &launcher).is_err());
    assert_eq!(launcher.count(), 0);

    // 3. update-seed.bin appears, changes, or is removed before shutdown.
    let (dir, update) = installer(b"older-installer");
    let seed = dir.path().join("installed").join(WINDOWS_SEED_NAME);
    fs::write(&seed, b"manual-2.0.0-seed").unwrap();
    let error = apply(&update, dir.path(), None, PID, &launcher).unwrap_err();
    assert!(error.to_string().contains("changed while"), "{error}");
    assert_eq!(launcher.count(), 0);

    // 4. Snapshot taken with seed present refuses modified or removed seed.
    let dir = tempfile::tempdir().unwrap();
    let installed_dir = dir.path().join("installed");
    fs::create_dir_all(&installed_dir).unwrap();
    let exe = installed_dir.join("App.exe");
    let seed = installed_dir.join(WINDOWS_SEED_NAME);
    fs::write(&exe, b"installed-1.0.0").unwrap();
    fs::write(&seed, b"seed-1.0.0").unwrap();
    let target = InstallTarget::Installer(WindowsInstall::open(exe).unwrap().into());
    let path = dir.path().join("App-Setup.exe");
    fs::write(&path, b"older-installer").unwrap();
    let entries = vec![IndexEntry::File {
        path: "App-Setup.exe".into(),
        mode: EXECUTABLE_MODE,
        size: b"older-installer".len() as u64,
        sha512: hash::sha512(b"older-installer"),
        chunks: Vec::new(),
    }];
    let update = StagedUpdate {
        rebuilt: RebuiltUpdate { path, entries },
        target,
    };
    fs::write(&seed, b"seed-2.0.0").unwrap();
    assert!(apply(&update, dir.path(), None, PID, &launcher).is_err());
    fs::remove_file(&seed).unwrap();
    assert!(apply(&update, dir.path(), None, PID, &launcher).is_err());
    assert_eq!(launcher.count(), 0);
}

#[test]
fn changed_truncated_missing_and_replaced_installers_never_start() {
    const BEYOND_ONE_BUFFER: usize = 2 * hash::READ_BUFFER_BYTES;
    let changes: [fn(&Path); 4] = [
        |path| {
            let mut bytes = fs::read(path).unwrap();
            *bytes.last_mut().unwrap() = 1;
            fs::write(path, bytes).unwrap();
        },
        |path| fs::write(path, "short").unwrap(),
        |path| fs::remove_file(path).unwrap(),
        |path| {
            fs::remove_file(path).unwrap();
            fs::create_dir(path).unwrap();
        },
    ];
    for change in changes {
        let (dir, update) = installer(&vec![0; BEYOND_ONE_BUFFER]);
        change(&update.rebuilt.path);
        let launcher = FakeLauncher::default();
        apply(&update, dir.path(), None, PID, &launcher).unwrap_err();
        assert_eq!(launcher.count(), 0);
    }
}

fn write_bundle(path: &Path, info: &str) {
    let contents = path.join("Contents");
    fs::create_dir_all(contents.join("MacOS")).unwrap();
    fs::write(contents.join("MacOS").join("App"), "#!/bin/sh\n").unwrap();
    set_mode(&contents.join("MacOS").join("App"), EXECUTABLE_MODE).unwrap();
    fs::write(contents.join("Info.plist"), info).unwrap();
}

/// A staged macOS bundle with the version in its plist.
fn bundle(version: &str) -> (TempDir, RebuiltUpdate) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("App.app");
    write_bundle(&path, &plist(version));
    #[cfg(unix)]
    std::os::unix::fs::symlink("MacOS/App", path.join("Contents/current")).unwrap();
    let index = build_index(&path, UpdatePlatform::Darwin, "arm64", dir.path())
        .unwrap()
        .index;
    let entries = index.entries;
    (dir, RebuiltUpdate { path, entries })
}

fn mac_target(path: impl Into<PathBuf>) -> InstallTarget {
    let executable = "Contents/MacOS/App".into();
    let app = InstalledApp::open(UpdatePlatform::Darwin, path.into(), executable);
    InstallTarget::Swap(app.unwrap().into())
}

#[test]
fn bundles_must_match_the_installed_name_executable_and_version() {
    let (_dir, rebuilt) = bundle("1.2.3");
    let dir = tempfile::tempdir().unwrap();
    let app = |name: &str| dir.path().join(name);
    for name in ["App.app", "Other.app"] {
        write_bundle(&app(name), &plist("1.0.0"));
    }
    let check = |target: &str, exe: &str, version: &str| {
        let target = mac_target(app(target));
        let result = stage(&target, rebuilt.clone(), version, Path::new(exe));
        result.map_err(|error| error.to_string())
    };
    check("App.app", "/x/App", "1.2.3").unwrap();
    for (target, exe, version, expected) in [
        ("Other.app", "/x/App", "1.2.3", "isn't this app's"),
        ("App.app", "/x/Other", "1.2.3", "executable"),
        ("App.app", "/x/App", "1.2.4", "isn't version 1.2.4"),
    ] {
        let error = check(target, exe, version).unwrap_err();
        assert!(error.contains(expected), "{error}");
    }
}

/// A plist with optional identifier text. The version and executable are always valid.
fn identified(version: &str, identifier: Option<&str>) -> String {
    let id = identifier.map(|id| format!("<key>CFBundleIdentifier</key><string>{id}</string>"));
    plist(version).replace("</dict>", &(id.unwrap_or_default() + "</dict>"))
}

#[test]
fn an_app_with_an_identifier_accepts_only_that_identifier() {
    let dir = tempfile::tempdir().unwrap();
    let installed = dir.path().join("App.app");
    let info = |bundle: &Path| bundle.join("Contents/Info.plist");
    let stage_with = |target: &InstallTarget, text: &str| {
        let (_dir, rebuilt) = bundle("1.2.3");
        fs::write(info(&rebuilt.path), text).unwrap();
        stage(target, rebuilt, "1.2.3", Path::new("/x/App")).map(drop)
    };
    write_bundle(&installed, &identified("1.0.0", Some("me.app")));
    let target = mac_target(&installed);
    stage_with(&target, &identified("1.2.3", Some("me.app"))).unwrap();
    for wrong in [Some("me.other"), Some(""), None] {
        let error = stage_with(&target, &identified("1.2.3", wrong)).unwrap_err();
        assert!(error.to_string().contains("another bundle identifier"));
    }
    stage_with(&target, "unreadable").unwrap_err();

    // A bundle that never had one still updates.
    for legacy in [None, Some("")] {
        write_bundle(&installed, &identified("1.0.0", legacy));
        let target = mac_target(&installed);
        stage_with(&target, &identified("1.2.3", None)).unwrap();
        stage_with(&target, &identified("1.2.3", Some("me.app"))).unwrap();
    }
    fs::write(info(&installed), "unreadable").unwrap();
    let host = host(
        UpdatePlatform::Darwin,
        format!("{}/Contents/MacOS/App", installed.display()),
    );
    let error = install_target(&host, "App").unwrap_err().to_string();
    assert!(error.contains("unreadable"), "{error}");
}

/// Longer than the clock step some file systems use for change times.
#[cfg(unix)]
const CHANGE_TIME_STEP: std::time::Duration = std::time::Duration::from_millis(50);

/// The running app is 1.0.0 and the staged update is 1.2.3 in every case.
#[test]
fn an_app_changed_since_launch_is_never_replaced() {
    let id = Some("me.app");
    let plists = [
        identified("1.5.0", id),
        identified("1.0.0", Some("me.other")),
        identified("1.0.0", Some("")),
        identified("1.0.0", None),
        "unreadable".into(),
    ];
    for text in plists {
        for in_place in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let installed = dir.path().join("App.app");
            write_bundle(&installed, &identified("1.0.0", id));
            let target = mac_target(&installed);
            let (_dir, rebuilt) = bundle("1.2.3");
            let update = StagedUpdate { rebuilt, target };
            let launcher = FakeLauncher::default();
            apply(&update, dir.path(), None, PID, &launcher).unwrap();
            if !in_place {
                fs::remove_dir_all(&installed).unwrap();
            }
            write_bundle(&installed, &text);
            let error = apply(&update, dir.path(), None, PID, &launcher).unwrap_err();
            assert!(error.to_string().contains("changed while"), "{error}");
            assert_eq!(launcher.count(), 1);
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let installed = dir.path().join("App.AppImage");
    fs::write(&installed, "1.0.0").unwrap();
    let app = InstalledApp::open(UpdatePlatform::Linux, installed.clone(), PathBuf::new());
    let app = app.unwrap();
    app.verified_contents().unwrap();
    fs::write(&installed, "1.5.0 is newer").unwrap();
    app.verified_contents().unwrap_err();

    // `cp -p` can keep the size and modification time.
    #[cfg(unix)]
    {
        fs::write(&installed, "1.0.0").unwrap();
        let app = InstalledApp::open(UpdatePlatform::Linux, installed.clone(), PathBuf::new());
        let modified = fs::metadata(&installed).unwrap().modified().unwrap();
        std::thread::sleep(CHANGE_TIME_STEP);
        fs::write(&installed, "1.5.0").unwrap();
        let file = File::options().write(true).open(&installed).unwrap();
        file.set_modified(modified).unwrap();
        assert_eq!(file.metadata().unwrap().modified().unwrap(), modified);
        app.unwrap().verified_contents().unwrap_err();
    }
}

#[test]
fn a_bundle_that_cannot_start_or_replace_the_app_is_refused() {
    let (_dir, rebuilt) = bundle("1.2.3");
    let (installed_dir, installed) = bundle("1.0.0");
    let target = mac_target(&installed.path);
    let exe = installed.path.join("Contents/MacOS/App");
    let staged = || stage(&target, rebuilt.clone(), "1.2.3", &exe);
    let update = staged().unwrap();
    let launcher = FakeLauncher::default();
    fs::remove_file(&exe).unwrap();
    let error = apply(&update, installed_dir.path(), None, PID, &launcher).unwrap_err();
    assert!(
        error.to_string().contains("not this app's bundle"),
        "{error}"
    );
    fs::remove_dir_all(&installed.path).unwrap();
    fs::create_dir(installed_dir.path().join("App.app")).unwrap();
    apply(&update, installed_dir.path(), None, PID, &launcher).unwrap_err();
    assert_eq!(launcher.count(), 0);

    let executable = rebuilt.path.join("Contents/MacOS/App");
    #[cfg(unix)]
    {
        set_mode(&executable, 0o644).unwrap();
        assert!(staged().unwrap_err().to_string().contains("executable"));
        set_mode(&executable, EXECUTABLE_MODE).unwrap();
    }
    fs::write(&executable, "").unwrap();
    assert!(staged().unwrap_err().to_string().contains("executable"));
}

/// Expected answers match macOS plutil and NSBundle, including the last duplicate winning.
#[test]
fn only_the_top_level_bundle_version_names_the_version() {
    let dir = tempfile::tempdir().unwrap();
    let names = |bytes: &[u8]| {
        fs::write(dir.path().join("Info.plist"), bytes).unwrap();
        plist_names_version(dir.path(), "1.2")
    };
    let (new, old) = (version_entry("1.2"), version_entry("1.1"));
    let commented = new.replace("</key>", "</key><!-- marketing version -->");
    let nested = |entry: &str| format!("<key>ProductMetadata</key><dict>{entry}</dict>");
    let minimum = "<key>LSMinimumSystemVersion</key><string>1.2</string>";
    for (body, expected) in [
        (new.clone(), true),
        (commented, true),
        (new.clone() + &nested(&old), true),
        (old.clone() + &new, true),
        (new.clone() + &old, false),
        (old.clone() + minimum, false),
        (nested(&new), false),
        (format!("<!-- {new} -->"), false),
        (new.replace("string", "date"), false),
        (
            new.replace("<string>1.2</string>", "<real>1.2</real>"),
            false,
        ),
    ] {
        assert_eq!(names(plist_with(&body).as_bytes()), expected, "{body}");
    }
    let document = plist("1.2");
    let truncated = document.replace("</dict>", "");
    for text in [
        "",
        "<string>1.2</string>",
        &new,
        &truncated,
        &(document + "x"),
    ] {
        assert!(!names(text.as_bytes()), "{text}");
    }
    let binary = |version: &str| {
        let mut info = plist::Dictionary::new();
        info.insert("CFBundleShortVersionString".into(), version.into());
        let mut bytes = Vec::new();
        let info = plist::Value::Dictionary(info);
        info.to_writer_binary(&mut bytes).unwrap();
        bytes
    };
    let matching = binary("1.2");
    assert!(names(&matching));
    assert!(!names(&matching[..matching.len() - 1]));
    assert!(!names(&binary("1.1")));
}

#[cfg(unix)]
#[test]
fn an_app_image_that_lost_its_permission_never_replaces_the_app() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("New.AppImage");
    fs::write(&path, "image").unwrap();
    fs::write(dir.path().join("App.AppImage"), "installed").unwrap();
    set_mode(&path, 0o644).unwrap();
    let index = build_index(&path, UpdatePlatform::Linux, "x64", dir.path())
        .unwrap()
        .index;
    let entries = index.entries;
    let installed = dir.path().join("App.AppImage");
    let app = InstalledApp::open(UpdatePlatform::Linux, installed, PathBuf::new());
    let target = InstallTarget::Swap(app.unwrap().into());
    let rebuilt = RebuiltUpdate { path, entries };
    let update = stage(&target, rebuilt, "1.2.3", Path::new("/app")).unwrap();
    let launcher = FakeLauncher::default();
    apply(&update, dir.path(), None, PID, &launcher).unwrap();
    set_mode(&update.rebuilt.path, 0o644).unwrap();
    apply(&update, dir.path(), None, PID, &launcher).unwrap_err();
    assert_eq!(launcher.count(), 1);
}

#[test]
fn changed_bundle_entries_prevent_the_swap() {
    let changes: &[fn(&Path)] = &[
        |c| fs::write(c.join("MacOS").join("App"), "#!/bin/no\n").unwrap(),
        |c| fs::remove_file(c.join("MacOS").join("App")).unwrap(),
        |c| fs::write(c.join("injected.dylib"), "unlisted").unwrap(),
        |c| {
            fs::remove_file(c.join("Info.plist")).unwrap();
            fs::create_dir(c.join("Info.plist")).unwrap();
        },
        #[cfg(unix)]
        |c| set_mode(&c.join("Info.plist"), 0o755).unwrap(),
        #[cfg(unix)]
        |c| set_mode(c, 0o700).unwrap(),
        #[cfg(unix)]
        |c| {
            fs::remove_file(c.join("current")).unwrap();
            std::os::unix::fs::symlink("Info.plist", c.join("current")).unwrap();
        },
    ];
    for change in changes {
        let (_dir, rebuilt) = bundle("1.2.3");
        let (installed_dir, installed) = bundle("1.0.0");
        let update = StagedUpdate {
            rebuilt,
            target: mac_target(installed.path),
        };
        let launcher = FakeLauncher::default();
        apply(&update, installed_dir.path(), None, PID, &launcher).unwrap();
        change(&update.rebuilt.path.join("Contents"));
        let error = apply(&update, installed_dir.path(), None, PID, &launcher).unwrap_err();
        assert!(!error.to_string().is_empty());
        assert_eq!(launcher.count(), 1, "only the unchanged bundle starts");
    }
}

#[test]
fn swaps_pass_paths_as_arguments_not_shell_text() {
    let (_dir, rebuilt) = bundle("1.2.3");
    let (installed_dir, installed) = bundle("1.0.0");
    let target = installed_dir.path().join("It's.app");
    fs::rename(installed.path, &target).unwrap();
    let update = StagedUpdate {
        rebuilt,
        target: mac_target(&target),
    };
    let launcher = FakeLauncher::default();
    let flags = os(&["--user-data-dir=/tmp/Owner's profile"]);
    let record_dir = tempfile::tempdir().unwrap();
    apply(&update, record_dir.path(), Some(&flags), PID, &launcher).unwrap();
    let launches = launcher.launches.lock().unwrap();
    let (_, program, args) = &launches[0];
    assert_eq!(program, Path::new("/bin/sh"));
    let staged = update.rebuilt.path.to_str().unwrap();
    let target = target.to_str().unwrap();
    let InstallTarget::Swap(app) = &update.target else {
        unreachable!();
    };
    let inode = app.inode().to_string();
    let contents = app.verified_contents().unwrap();
    let executable = "Contents/MacOS/App";
    let expected = [
        "/bin/sh", "42", target, staged, "darwin", executable, &inode, &contents,
    ];
    assert_eq!(args[2..10], os(&expected));
    let aside = args[10].to_string_lossy();
    assert!(aside.starts_with(&format!("{target}.old.")), "{aside}");
    let record = record_dir.path().join(SWAP_RECORD_NAME);
    assert_eq!(args[11], OsString::from(&record));
    assert!(record.is_file());
    let swap_id = args[12].to_string_lossy();
    assert!(!swap_id.is_empty() && swap_id.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(args[13], OsString::from("relaunch"));
    assert_eq!(args[14..], flags);
    #[cfg(unix)]
    {
        let stdin = launcher.stdin.lock().unwrap();
        let held = stdin.as_ref().unwrap().metadata().unwrap();
        assert_eq!(std::os::unix::fs::MetadataExt::ino(&held), app.inode());
    }
}

#[cfg(unix)]
#[path = "swap_tests.rs"]
mod swap;
