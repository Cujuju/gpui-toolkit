//! Runs the real Windows handoff guard on disposable Windows fixtures and compiled `.exe` stubs.
use super::*;
use crate::{
    Host, Launcher, Request, Response, SystemLauncher, UpdatePlatform, UpdateStatus, Updater,
    UpdaterOptions,
    fixtures::{CONTEXT, FakeGitHub, FakeRelease, NIGHTLY, REPO, STABLE, public_pem},
    hash,
    index::IndexEntry,
    install::{InstallTarget, StagedUpdate, WINDOWS_SEED_NAME},
    installed::WindowsInstall,
    sync::RebuiltUpdate,
};
use std::{
    fs, io,
    process::{Child, Command, ExitStatus, Stdio},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::sleep,
    time::{Duration, Instant},
};
use tempfile::TempDir;

const TIMEOUT: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(50);
const RUNNING_GRACE: Duration = Duration::from_millis(600);
const PAYLOAD_BYTES: usize = 512 * 1024;
const FOOTER_MARKER: &[u8] = b"\nCUJUJU_TEST_FOOTER:";

/// Tiny disposable native `.exe` acting as a silent NSIS installer in temp dirs only.
const STUB_INSTALLER_SOURCE: &str = r#"
use std::{env, fs, path::PathBuf};

const MARKER: &[u8] = b"\nCUJUJU_TEST_FOOTER:";

fn main() {
    let exe = env::current_exe().expect("current_exe");
    let bytes = fs::read(&exe).expect("read self");
    let pos = bytes
        .windows(MARKER.len())
        .rposition(|window| window == MARKER)
        .expect("missing footer marker");
    let footer = std::str::from_utf8(&bytes[pos + MARKER.len()..]).expect("utf8 footer");
    let mut lines = footer.lines();
    let version = lines.next().expect("version");
    let install_dir = PathBuf::from(lines.next().expect("install_dir"));
    fs::write(install_dir.join("App.exe"), format!("installed-{version}")).expect("write exe");
    fs::copy(&exe, install_dir.join("update-seed.bin")).expect("copy seed");
    let args: Vec<String> = env::args().skip(1).collect();
    fs::write(install_dir.join("ran.txt"), format!("{version}\n{}\n", args.join("|")))
        .expect("write marker");
}
"#;

/// Compiles the disposable stub `.exe` once per test process.
fn stub_exe_bytes() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    BYTES.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("stub.rs");
        let out = dir.path().join("stub.exe");
        fs::write(&src, STUB_INSTALLER_SOURCE).unwrap();
        let status = Command::new("rustc")
            .args(["--edition=2024", "-O", "-o"])
            .arg(&out)
            .arg(&src)
            .status()
            .expect("rustc must be available for cargo test");
        assert!(status.success(), "failed to compile stub installer");
        fs::read(&out).unwrap()
    })
}

/// Deterministic 512 KiB shared block so differential updates reuse chunks from `update-seed.bin`.
fn shared_payload() -> &'static [u8] {
    static PAYLOAD: OnceLock<Vec<u8>> = OnceLock::new();
    PAYLOAD.get_or_init(|| {
        let mut state: u32 = 987_654_321;
        std::iter::repeat_with(|| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as u8
        })
        .take(PAYLOAD_BYTES)
        .collect()
    })
}

/// Builds a runnable PE `.exe` whose overlay carries the shared payload and install footer.
fn build_installer_exe(version: &str, install_dir: &Path) -> Vec<u8> {
    let mut bytes = stub_exe_bytes().to_vec();
    bytes.extend_from_slice(shared_payload());
    bytes.extend_from_slice(FOOTER_MARKER);
    bytes.extend_from_slice(version.as_bytes());
    bytes.push(b'\n');
    bytes.extend_from_slice(install_dir.to_str().unwrap().as_bytes());
    bytes.push(b'\n');
    bytes
}

/// Forwards `Updater::handle_quit()` to `SystemLauncher` while swapping `std::process::id()`
/// for a disposable dummy PID so the guard can wait for a real process exit inside `cargo test`.
struct TestPidLauncher(Mutex<u32>);

impl Launcher for TestPidLauncher {
    fn start(&self, program: &Path, args: &[OsString], stdin: Option<fs::File>) -> io::Result<()> {
        assert_eq!(program, powershell_path());
        let mut payload = decode_guard_payload(args);
        assert_eq!(payload["pid"], std::process::id());
        payload["pid"] = serde_json::json!(*self.0.lock().unwrap());
        let json = serde_json::to_vec(&payload).unwrap();
        let script = WINDOWS_GUARD_SCRIPT.replace(PAYLOAD_PLACEHOLDER, &base64(json));
        let encoded = encode_powershell_command(&script);
        let rewritten: Vec<OsString> = [
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-EncodedCommand",
            &encoded,
        ]
        .into_iter()
        .map(OsString::from)
        .collect();
        SystemLauncher.start(program, &rewritten, stdin)
    }
    fn start_elevated(&self, program: &Path, args: &[OsString]) -> io::Result<()> {
        SystemLauncher.start_elevated(program, args)
    }
}

fn spawn_dummy_app() -> Child {
    Command::new(powershell_path())
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Start-Sleep 60",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

fn quit_dummy(mut app: Child) {
    let _ = app.kill();
    let _ = app.wait();
}

fn wait_for_file(path: &Path) -> String {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let Ok(text) = fs::read_to_string(path)
            && !text.is_empty()
        {
            return text;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {path:?}");
        sleep(POLL);
    }
}

fn run_guard_with_preamble(preamble: &str, script: &str) -> ExitStatus {
    let combined = format!("{preamble}\n{script}");
    let encoded = encode_powershell_command(&combined);
    Command::new(powershell_path())
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-EncodedCommand",
            &encoded,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap()
}

fn make_staged(
    install_dir: &Path,
    staged_dir: &Path,
    version: &str,
) -> (WindowsInstall, StagedUpdate) {
    let exe = install_dir.join("App.exe");
    let installed = WindowsInstall::open(exe).unwrap();
    let bytes = build_installer_exe(version, install_dir);
    let staged_path = staged_dir.join(format!("App-{version}.exe"));
    fs::write(&staged_path, &bytes).unwrap();
    let entries = vec![IndexEntry::File {
        path: format!("App-{version}.exe"),
        mode: 0o755,
        size: bytes.len() as u64,
        sha512: hash::sha512(&bytes),
        chunks: Vec::new(),
    }];
    let update = StagedUpdate {
        rebuilt: RebuiltUpdate {
            path: staged_path,
            entries,
        },
        target: InstallTarget::Installer(installed.clone().into()),
    };
    (installed, update)
}

#[test]
fn per_user_regular_success_writes_seed_and_next_update_is_differential() {
    let root = TempDir::new().unwrap();
    let install_dir = root.path().join("LocalAppData").join("App");
    let updates_dir = root.path().join("updates");
    fs::create_dir_all(&install_dir).unwrap();
    let exe = install_dir.join("App.exe");
    let seed = install_dir.join(WINDOWS_SEED_NAME);
    let marker = install_dir.join("ran.txt");

    // Seed v1.0.0 install with its own update-seed.bin.
    fs::write(&exe, "installed-1.0.0").unwrap();
    fs::write(&seed, build_installer_exe("1.0.0", &install_dir)).unwrap();

    let v11_bytes = build_installer_exe("1.1.0", &install_dir);
    let v12_bytes = build_installer_exe("1.2.0", &install_dir);
    let pack_len = v11_bytes.len() as u64;

    let run_cycle = |current_ver: &str,
                     next_ver: &'static str,
                     next_bytes: Vec<u8>,
                     relaunch: bool,
                     relaunch_args: Vec<OsString>|
     -> u64 {
        let release = FakeRelease {
            version: next_ver,
            prerelease: false,
            draft: false,
            context: CONTEXT,
            builds: vec![(UpdatePlatform::Win32, "x64", next_bytes)],
        };
        let github = Arc::new(FakeGitHub::new(&[release]));
        let downloaded = Arc::new(AtomicU64::new(0));
        let (gh, dl) = (github.clone(), downloaded.clone());
        let transport = move |request: &Request<'_>| -> io::Result<Response> {
            let response = gh.get(request)?;
            if let Some(range) = &response.content_range
                && let Some((start, end)) = range
                    .strip_prefix("bytes ")
                    .and_then(|rest| rest.split_once('/'))
                    .and_then(|(span, _)| span.split_once('-'))
            {
                let start: u64 = start.parse().unwrap();
                let end: u64 = end.parse().unwrap();
                dl.fetch_add(end - start + 1, Ordering::Relaxed);
            }
            Ok(response)
        };
        let launcher = Arc::new(TestPidLauncher(Mutex::new(0)));
        let updater = Updater::new(UpdaterOptions {
            app_name: "App".into(),
            version: current_ver.into(),
            packaged: true,
            repo: REPO.into(),
            public_key: public_pem().into(),
            signature_context: CONTEXT.into(),
            dir: updates_dir.clone(),
            channel: Box::new(|| STABLE),
            auto_download: Box::new(|| true),
            install_on_quit: Box::new(move || !relaunch),
            relaunch_args,
            quit: Box::new(|| {}),
            transport: Arc::new(transport),
            launcher: launcher.clone(),
            host: Host {
                platform: Some(UpdatePlatform::Win32),
                arch: "x64".into(),
                exe: exe.clone(),
                appimage: None,
            },
        });
        updater.check();
        assert_eq!(
            updater.status(),
            UpdateStatus::Ready {
                version: next_ver.into(),
                nightly: false,
            }
        );
        if marker.exists() {
            fs::remove_file(&marker).unwrap();
        }
        // Launch the real Windows handoff guard waiting on a dummy quitting app process.
        let dummy = spawn_dummy_app();
        *launcher.0.lock().unwrap() = dummy.id();
        if relaunch {
            updater.install_on_quit(true);
        }
        updater.handle_quit();
        sleep(RUNNING_GRACE);
        assert!(!marker.exists(), "guard must wait until app exits");
        quit_dummy(dummy);
        wait_for_file(&marker);
        downloaded.load(Ordering::Relaxed)
    };

    // Cycle 1: 1.0.0 -> 1.1.0 with relaunch flags, differential download using v1.0.0 seed.
    let dl1 = run_cycle(
        "1.0.0",
        "1.1.0",
        v11_bytes.clone(),
        true,
        vec!["--user-data-dir=C:\\User profile".into()],
    );
    assert!(
        dl1 > 0 && dl1 < pack_len / 2,
        "expected differential: {dl1}/{pack_len}"
    );
    assert_eq!(fs::read_to_string(&exe).unwrap(), "installed-1.1.0");
    assert_eq!(fs::read(&seed).unwrap(), v11_bytes);
    assert_eq!(
        fs::read_to_string(&marker).unwrap().trim(),
        "1.1.0\n--updated|/S|--force-run|--user-data-dir=C:\\User profile"
    );

    // Cycle 2: 1.1.0 -> 1.2.0 plain install_on_quit (no --force-run), differential using v1.1.0 seed.
    let dl2 = run_cycle("1.1.0", "1.2.0", v12_bytes.clone(), false, Vec::new());
    assert!(
        dl2 > 0 && dl2 < pack_len / 2,
        "expected differential: {dl2}/{pack_len}"
    );
    assert_eq!(fs::read_to_string(&exe).unwrap(), "installed-1.2.0");
    assert_eq!(fs::read(&seed).unwrap(), v12_bytes);
    assert_eq!(
        fs::read_to_string(&marker).unwrap().trim(),
        "1.2.0\n--updated|/S"
    );
}

#[test]
fn competing_install_during_handoff_prevents_stale_installer_from_downgrading() {
    #[derive(Clone, Copy)]
    enum Mutation {
        ReplaceExe,
        ReplaceSeed,
        TamperStaged,
    }

    for mutation in [
        Mutation::ReplaceExe,
        Mutation::ReplaceSeed,
        Mutation::TamperStaged,
    ] {
        let root = TempDir::new().unwrap();
        let install_dir = root.path().join("install");
        let staged_dir = root.path().join("staged");
        fs::create_dir_all(&install_dir).unwrap();
        fs::create_dir_all(&staged_dir).unwrap();
        let exe = install_dir.join("App.exe");
        let seed = install_dir.join(WINDOWS_SEED_NAME);
        let marker = install_dir.join("ran.txt");
        fs::write(&exe, "installed-1.0.0").unwrap();
        fs::write(&seed, "seed-1.0.0").unwrap();

        let (installed, update) = make_staged(&install_dir, &staged_dir, "1.1.0");
        let dummy = spawn_dummy_app();
        let installer_args = ["--updated", "/S"].map(OsString::from);
        let staged_bytes = fs::read(&update.rebuilt.path).unwrap();
        let staged_digest = FileDigest {
            size: staged_bytes.len() as u64,
            sha512: hash::sha512(&staged_bytes),
        };
        let script = render_guard_script(
            dummy.id(),
            &installed,
            &update.rebuilt.path,
            &staged_digest,
            &installer_args,
        )
        .unwrap();
        let encoded = encode_powershell_command(&script);
        let mut guard = Command::new(powershell_path())
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-EncodedCommand",
                &encoded,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();

        // Let the guard start and enter its wait loop for `dummy`.
        sleep(RUNNING_GRACE);

        // Simulate a competing manual v2.0.0 install (or staged tampering) during handoff.
        match mutation {
            Mutation::ReplaceExe => fs::write(&exe, "manual-2.0.0").unwrap(),
            Mutation::ReplaceSeed => fs::write(&seed, "manual-2.0.0-seed").unwrap(),
            Mutation::TamperStaged => fs::write(&update.rebuilt.path, "tampered").unwrap(),
        }

        quit_dummy(dummy);
        let status = guard.wait().unwrap();
        assert!(
            !status.success(),
            "guard must refuse to run stale installer"
        );
        sleep(RUNNING_GRACE);
        assert!(!marker.exists(), "queued older installer must never run");
        match mutation {
            Mutation::ReplaceExe => assert_eq!(fs::read_to_string(&exe).unwrap(), "manual-2.0.0"),
            Mutation::ReplaceSeed => {
                assert_eq!(fs::read_to_string(&seed).unwrap(), "manual-2.0.0-seed");
                assert_eq!(fs::read_to_string(&exe).unwrap(), "installed-1.0.0");
            }
            Mutation::TamperStaged => {
                assert_eq!(fs::read_to_string(&exe).unwrap(), "installed-1.0.0");
            }
        }
    }
}

#[test]
fn per_machine_elevated_retry_rechecks_and_handles_uac_cancellation() {
    let setup = || {
        let root = TempDir::new().unwrap();
        let install_dir = root.path().join("Program Files").join("App");
        let staged_dir = root.path().join("staged");
        fs::create_dir_all(&install_dir).unwrap();
        fs::create_dir_all(&staged_dir).unwrap();
        fs::write(install_dir.join("App.exe"), "installed-1.0.0").unwrap();
        fs::write(install_dir.join(WINDOWS_SEED_NAME), "seed-1.0.0").unwrap();
        let (installed, update) = make_staged(&install_dir, &staged_dir, "1.1.0");
        let staged_bytes = fs::read(&update.rebuilt.path).unwrap();
        let digest = FileDigest {
            size: staged_bytes.len() as u64,
            sha512: hash::sha512(&staged_bytes),
        };
        let args = ["--updated", "/S", "--force-run"].map(OsString::from);
        let script =
            render_guard_script(0, &installed, &update.rebuilt.path, &digest, &args).unwrap();
        (root, install_dir, update, script)
    };

    // 1. Per-machine install: unelevated returns 740, recheck passes, elevated retry succeeds.
    let (root, _install_dir, _update, script) = setup();
    let log = root.path().join("calls.txt");
    let preamble = format!(
        r#"
$log = '{log}'
function Start-Installer([bool]$Elevated) {{
    Add-Content -Path $log -Value "elevated=$Elevated args=$($cfg.installer_args)"
    if (-not $Elevated) {{ throw [ComponentModel.Win32Exception]::new(740) }}
}}
"#,
        log = log.display()
    );
    let status = run_guard_with_preamble(&preamble, &script);
    assert!(status.success(), "elevated retry should succeed: {status}");
    let lines: Vec<String> = fs::read_to_string(&log)
        .unwrap()
        .lines()
        .map(String::from)
        .collect();
    assert_eq!(
        lines,
        [
            "elevated=False args=--updated /S --force-run",
            "elevated=True args=--updated /S --force-run",
        ]
    );

    // 2. Competing install replaces App.exe between 740 failure and elevated retry -> refused!
    let (root, install_dir, _update, script) = setup();
    let log = root.path().join("calls.txt");
    let preamble = format!(
        r#"
$log = '{log}'
function Start-Installer([bool]$Elevated) {{
    Add-Content -Path $log -Value "elevated=$Elevated"
    if (-not $Elevated) {{
        [IO.File]::WriteAllText('{exe}', 'manual-2.0.0')
        throw [ComponentModel.Win32Exception]::new(740)
    }}
}}
"#,
        log = log.display(),
        exe = install_dir.join("App.exe").display()
    );
    let status = run_guard_with_preamble(&preamble, &script);
    assert!(!status.success());
    assert_eq!(fs::read_to_string(&log).unwrap().trim(), "elevated=False");
    assert_eq!(
        fs::read_to_string(install_dir.join("App.exe")).unwrap(),
        "manual-2.0.0"
    );

    // 3. Staged installer tampered between 740 failure and elevated retry -> refused!
    let (root, _install_dir, update, script) = setup();
    let log = root.path().join("calls.txt");
    let preamble = format!(
        r#"
$log = '{log}'
function Start-Installer([bool]$Elevated) {{
    Add-Content -Path $log -Value "elevated=$Elevated"
    if (-not $Elevated) {{
        [IO.File]::WriteAllText('{staged}', 'tampered')
        throw [ComponentModel.Win32Exception]::new(740)
    }}
}}
"#,
        log = log.display(),
        staged = update.rebuilt.path.display()
    );
    let status = run_guard_with_preamble(&preamble, &script);
    assert!(!status.success());
    assert_eq!(fs::read_to_string(&log).unwrap().trim(), "elevated=False");

    // 4. UAC declined (ERROR_CANCELLED = 1223) -> exits 1223, installed app untouched.
    let (root, install_dir, _update, script) = setup();
    let log = root.path().join("calls.txt");
    let preamble = format!(
        r#"
$log = '{log}'
function Start-Installer([bool]$Elevated) {{
    Add-Content -Path $log -Value "elevated=$Elevated"
    if (-not $Elevated) {{ throw [ComponentModel.Win32Exception]::new(740) }}
    throw [ComponentModel.Win32Exception]::new(1223)
}}
"#,
        log = log.display()
    );
    let status = run_guard_with_preamble(&preamble, &script);
    assert_eq!(status.code(), Some(1223));
    assert_eq!(
        fs::read_to_string(&log)
            .unwrap()
            .lines()
            .collect::<Vec<_>>(),
        ["elevated=False", "elevated=True"]
    );
    assert_eq!(
        fs::read_to_string(install_dir.join("App.exe")).unwrap(),
        "installed-1.0.0"
    );

    // 5. Non-740 launch error (ERROR_FILE_NOT_FOUND = 2) -> exits 2 without elevation.
    let (root, _install_dir, _update, script) = setup();
    let log = root.path().join("calls.txt");
    let preamble = format!(
        r#"
$log = '{log}'
function Start-Installer([bool]$Elevated) {{
    Add-Content -Path $log -Value "elevated=$Elevated"
    throw [ComponentModel.Win32Exception]::new(2)
}}
"#,
        log = log.display()
    );
    let status = run_guard_with_preamble(&preamble, &script);
    assert_eq!(status.code(), Some(2));
    assert_eq!(fs::read_to_string(&log).unwrap().trim(), "elevated=False");

    // 6. Replacement during staged-installer hashing is caught on both regular and elevated paths.
    for (replace_on_call, expected_calls) in [(4_u32, ""), (7_u32, "elevated=False")] {
        let (root, install_dir, _update, script) = setup();
        let log = root.path().join("calls.txt");
        let preamble = format!(
            r#"
$log = '{log}'
$script:digestCalls = 0
function Get-StreamDigest([IO.FileStream]$Stream) {{
    $script:digestCalls++
    $sha = [Security.Cryptography.SHA512]::Create()
    try {{
        $hash = [Convert]::ToBase64String($sha.ComputeHash($Stream))
        $result = @{{ size = $Stream.Length; sha512 = $hash }}
    }} finally {{ $sha.Dispose() }}
    if ($script:digestCalls -eq {replace_on_call}) {{
        [IO.File]::WriteAllText('{exe}', 'manual-2.0.0')
        [IO.File]::WriteAllText('{seed}', 'manual-2.0.0-seed')
    }}
    return $result
}}
function Start-Installer([bool]$Elevated) {{
    Add-Content -Path $log -Value "elevated=$Elevated"
    if (-not $Elevated) {{ throw [ComponentModel.Win32Exception]::new(740) }}
}}
"#,
            log = log.display(),
            exe = install_dir.join("App.exe").display(),
            seed = install_dir.join(WINDOWS_SEED_NAME).display(),
        );
        let status = run_guard_with_preamble(&preamble, &script);
        assert!(
            !status.success(),
            "must abort when replaced during staged hash"
        );
        let recorded = fs::read_to_string(&log).unwrap_or_default();
        assert_eq!(recorded.trim(), expected_calls);
        assert_eq!(
            fs::read_to_string(install_dir.join("App.exe")).unwrap(),
            "manual-2.0.0"
        );
    }

    // 7. Staged installer remains read-locked during exe (calls 5, 8) and seed (calls 6, 9)
    //    hashing on both the regular and elevated verification passes.
    let (root, _install_dir, update, script) = setup();
    let probes = root.path().join("probes.txt");
    let preamble = format!(
        r#"
$probes = '{probes}'
$script:digestCalls = 0
function Get-StreamDigest([IO.FileStream]$Stream) {{
    $script:digestCalls++
    $sha = [Security.Cryptography.SHA512]::Create()
    try {{
        $hash = [Convert]::ToBase64String($sha.ComputeHash($Stream))
        $result = @{{ size = $Stream.Length; sha512 = $hash }}
    }} finally {{ $sha.Dispose() }}
    if ($script:digestCalls -in @(5, 6, 8, 9)) {{
        $writeBlocked = $false
        try {{
            $w = [IO.File]::OpenWrite('{staged}')
            $w.Dispose()
        }} catch {{
            $writeBlocked = $true
        }}
        Add-Content -Path $probes -Value "$($script:digestCalls):$writeBlocked"
    }}
    return $result
}}
function Start-Installer([bool]$Elevated) {{
    if (-not $Elevated) {{ throw [ComponentModel.Win32Exception]::new(740) }}
}}
"#,
        probes = probes.display(),
        staged = update.rebuilt.path.display(),
    );
    let status = run_guard_with_preamble(&preamble, &script);
    assert!(status.success(), "lock probe run should succeed: {status}");
    assert_eq!(
        fs::read_to_string(&probes)
            .unwrap()
            .lines()
            .collect::<Vec<_>>(),
        ["5:True", "6:True", "8:True", "9:True"]
    );
}

#[test]
fn channel_switch_preserves_stable_and_drops_staged_nightly_on_windows_fixture() {
    let root = TempDir::new().unwrap();
    let install_dir = root.path().join("app");
    let updates_dir = root.path().join("updates");
    fs::create_dir_all(&install_dir).unwrap();
    let exe = install_dir.join("App.exe");
    let seed = install_dir.join(WINDOWS_SEED_NAME);
    fs::write(&exe, "installed-1.0.0").unwrap();
    fs::write(&seed, build_installer_exe("1.0.0", &install_dir)).unwrap();

    let stable_bytes = build_installer_exe("1.1.0", &install_dir);
    let nightly_bytes = build_installer_exe("1.2.0", &install_dir);
    let github = Arc::new(FakeGitHub::new(&[
        FakeRelease {
            version: "1.1.0",
            prerelease: false,
            draft: false,
            context: CONTEXT,
            builds: vec![(UpdatePlatform::Win32, "x64", stable_bytes)],
        },
        FakeRelease {
            version: "1.2.0",
            prerelease: true,
            draft: false,
            context: CONTEXT,
            builds: vec![(UpdatePlatform::Win32, "x64", nightly_bytes)],
        },
    ]));
    let channel = Arc::new(Mutex::new(NIGHTLY));
    let ch = channel.clone();
    let quit_called = Arc::new(AtomicBool::new(false));
    let qc = quit_called.clone();
    let launcher = Arc::new(TestPidLauncher(Mutex::new(0)));
    let updater = Updater::new(UpdaterOptions {
        app_name: "App".into(),
        version: "1.0.0".into(),
        packaged: true,
        repo: REPO.into(),
        public_key: public_pem().into(),
        signature_context: CONTEXT.into(),
        dir: updates_dir,
        channel: Box::new(move || *ch.lock().unwrap()),
        auto_download: Box::new(|| true),
        install_on_quit: Box::new(|| true),
        relaunch_args: Vec::new(),
        quit: Box::new(move || qc.store(true, Ordering::Relaxed)),
        transport: Arc::new(move |request: &Request<'_>| github.get(request)),
        launcher: launcher.clone(),
        host: Host {
            platform: Some(UpdatePlatform::Win32),
            arch: "x64".into(),
            exe: exe.clone(),
            appimage: None,
        },
    });
    updater.check();
    assert_eq!(
        updater.status(),
        UpdateStatus::Ready {
            version: "1.2.0".into(),
            nightly: true,
        }
    );
    // Switch explicitly to stable: staged nightly must be refused and dropped.
    *channel.lock().unwrap() = STABLE;
    updater.quit_and_install();
    assert!(!quit_called.load(Ordering::Relaxed));
    updater.check();
    assert_eq!(
        updater.status(),
        UpdateStatus::Ready {
            version: "1.1.0".into(),
            nightly: false,
        }
    );
    // Installing now runs the stable 1.1.0 installer, never the dropped nightly.
    let dummy = spawn_dummy_app();
    *launcher.0.lock().unwrap() = dummy.id();
    updater.handle_quit();
    quit_dummy(dummy);
    wait_for_file(&install_dir.join("ran.txt"));
    assert_eq!(fs::read_to_string(&exe).unwrap(), "installed-1.1.0");
}
