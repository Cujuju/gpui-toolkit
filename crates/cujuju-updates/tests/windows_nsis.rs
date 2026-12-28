//! Real Windows NSIS per-user installer verification in disposable temp directories.
//! Exercises `makensis.exe`, `cujuju_updates::release`, `SystemLauncher`, and the PowerShell guard
//! with zero registry writes, zero elevation, and zero system modifications.

#![cfg(target_os = "windows")]
mod windows_support;

use cujuju_updates::WINDOWS_SEED_NAME;
use std::{
    fs,
    path::{Path, PathBuf},
    thread::sleep,
};
use tempfile::TempDir;
use windows_support::{
    CHILD_CONFIG_ENV, ChildAction, ChildConfig, ChildReport, ProcessWaiter, RUNNING_GRACE,
    build_nsis_installer, find_makensis, installed_app_version,
    release::{generate_throwaway_keys, package_win32_release},
    run_nsis_silent, spawn_child, wait_for_file, wait_for_ready,
};

#[test]
#[ignore = "entry point for the disposable fixture child process"]
fn fixture_entry() {
    if let Some(config_path) = std::env::var_os(CHILD_CONFIG_ENV) {
        windows_support::run_child(Path::new(&config_path));
    }
}

struct NsisCase {
    root: PathBuf,
    install_dir: PathBuf,
    updates_dir: PathBuf,
    dist_11: PathBuf,
    v10: PathBuf,
    v11: PathBuf,
    exe: PathBuf,
    seed: PathBuf,
    nsis_run: PathBuf,
    public_pem: String,
}

struct CycleOptions<'a> {
    tag: &'a str,
    current_version: &'a str,
    dist_dir: &'a Path,
    relaunch: bool,
    relaunch_args: Vec<String>,
    action: ChildAction,
}

impl NsisCase {
    fn run_cycle(&self, opts: CycleOptions<'_>, on_before_quit: impl FnOnce()) -> ChildReport {
        let ready_file = self.root.join(format!("{}-ready.txt", opts.tag));
        let go_quit_file = self.root.join(format!("{}-go-quit.txt", opts.tag));
        let report_file = self.root.join(format!("{}-report.json", opts.tag));
        let config_file = self.root.join(format!("{}-config.json", opts.tag));
        let cfg = ChildConfig {
            current_version: opts.current_version.into(),
            exe: self.exe.clone(),
            updates_dir: self.updates_dir.clone(),
            dist_dir: opts.dist_dir.into(),
            public_pem: self.public_pem.clone(),
            relaunch: opts.relaunch,
            relaunch_args: opts.relaunch_args,
            ready_file: ready_file.clone(),
            go_quit_file: go_quit_file.clone(),
            report_file: report_file.clone(),
            action: opts.action,
        };
        fs::write(&config_file, serde_json::to_vec(&cfg).unwrap()).unwrap();
        let mut child = spawn_child(&config_file);
        wait_for_ready(&mut child, &ready_file);
        on_before_quit();
        fs::write(&go_quit_file, "quit").unwrap();
        let status = child.wait().unwrap();
        assert!(status.success(), "fixture child failed: {status}");
        serde_json::from_slice(&fs::read(&report_file).unwrap()).unwrap()
    }
}

fn setup_v10_and_v11(
    makensis: &Path,
    build_dir: &Path,
    case_root: &Path,
    key_file: &Path,
    pub_file: &Path,
    public_pem: &str,
) -> NsisCase {
    let install_dir = case_root.join("LocalAppData").join("App");
    let updates_dir = case_root.join("updates");
    let v10 = case_root.join("dist-1.0.0").join("App-1.0.0-setup.exe");
    build_nsis_installer(makensis, build_dir, "1.0.0", &install_dir, &v10);
    run_nsis_silent(&v10);

    let dist_11 = case_root.join("dist-1.1.0");
    let v11_name = "App-1.1.0-setup.exe";
    let v11 = dist_11.join(v11_name);
    build_nsis_installer(makensis, build_dir, "1.1.0", &install_dir, &v11);
    package_win32_release(&dist_11, key_file, pub_file, "1.1.0", v11_name);

    let exe = install_dir.join("App.exe");
    let seed = install_dir.join(WINDOWS_SEED_NAME);
    let nsis_run = install_dir.join("nsis-run.txt");
    NsisCase {
        root: case_root.into(),
        install_dir,
        updates_dir,
        dist_11,
        v10,
        v11,
        exe,
        seed,
        nsis_run,
        public_pem: public_pem.into(),
    }
}

#[test]
#[ignore = "requires makensis.exe on PATH or MAKENSIS env var"]
fn real_nsis_per_user_update_writes_seed_reuses_chunks_and_relaunches() {
    let makensis = find_makensis();
    let root = TempDir::new().unwrap();
    let keys_dir = root.path().join("keys");
    let build_dir = root.path().join("nsis-build");
    fs::create_dir_all(&keys_dir).unwrap();
    let (key_file, pub_file, public_pem) = generate_throwaway_keys(&keys_dir);

    let case = setup_v10_and_v11(
        &makensis,
        &build_dir,
        root.path(),
        &key_file,
        &pub_file,
        &public_pem,
    );
    let relaunched = case.install_dir.join("relaunched.txt");
    assert_eq!(installed_app_version(&case.exe), "1.0.0");
    assert_eq!(fs::read(&case.seed).unwrap(), fs::read(&case.v10).unwrap());

    let dist_12 = root.path().join("dist-1.2.0");
    let v12_name = "App-1.2.0-setup.exe";
    let v12 = dist_12.join(v12_name);
    build_nsis_installer(&makensis, &build_dir, "1.2.0", &case.install_dir, &v12);
    package_win32_release(&dist_12, &key_file, &pub_file, "1.2.0", v12_name);
    let v11_len = fs::metadata(&case.v11).unwrap().len();
    let v12_len = fs::metadata(&v12).unwrap().len();

    // Cycle 1: 1.0.0 -> 1.1.0 with relaunch flags, differential download using v1.0.0 seed.
    fs::remove_file(&case.nsis_run).unwrap();
    let report1 = case.run_cycle(
        CycleOptions {
            tag: "cycle1",
            current_version: "1.0.0",
            dist_dir: &case.dist_11,
            relaunch: true,
            relaunch_args: vec!["--user-data-dir=C:\\User profile".into()],
            action: ChildAction::Normal,
        },
        || {
            sleep(RUNNING_GRACE);
            assert!(
                !case.nsis_run.exists(),
                "guard must wait for app exit before launching NSIS"
            );
        },
    );
    assert!(
        !report1.status_after_quit.starts_with("Error"),
        "unexpected error on cycle 1 handle_quit: {}",
        report1.status_after_quit
    );
    assert!(
        report1.range_bytes_fetched > 0 && report1.range_bytes_fetched < v11_len / 2,
        "expected differential sync on v1.1.0 NSIS: fetched {}/{v11_len} bytes",
        report1.range_bytes_fetched
    );
    let run1 = wait_for_file(&case.nsis_run);
    let relaunch1 = wait_for_file(&relaunched);
    assert_eq!(installed_app_version(&case.exe), "1.1.0");
    assert_eq!(fs::read(&case.seed).unwrap(), fs::read(&case.v11).unwrap());
    assert!(run1.starts_with("1.1.0\r\n") || run1.starts_with("1.1.0\n"));
    assert!(run1.contains("--updated") && run1.contains("/S") && run1.contains("--force-run"));
    assert_eq!(
        relaunch1.trim(),
        "1.1.0\n--updated|/S|--force-run|--user-data-dir=C:\\User profile"
    );

    // Cycle 2: 1.1.0 -> 1.2.0 plain install_on_quit (no --force-run), differential using v1.1.0 seed.
    fs::remove_file(&case.nsis_run).unwrap();
    fs::remove_file(&relaunched).unwrap();
    let report2 = case.run_cycle(
        CycleOptions {
            tag: "cycle2",
            current_version: "1.1.0",
            dist_dir: &dist_12,
            relaunch: false,
            relaunch_args: Vec::new(),
            action: ChildAction::Normal,
        },
        || {
            sleep(RUNNING_GRACE);
            assert!(
                !case.nsis_run.exists(),
                "guard must wait for app exit before launching NSIS"
            );
        },
    );
    assert!(
        !report2.status_after_quit.starts_with("Error"),
        "unexpected error on cycle 2 handle_quit: {}",
        report2.status_after_quit
    );
    assert!(
        report2.range_bytes_fetched > 0 && report2.range_bytes_fetched < v12_len / 2,
        "expected differential sync on v1.2.0 NSIS: fetched {}/{v12_len} bytes",
        report2.range_bytes_fetched
    );
    let run2 = wait_for_file(&case.nsis_run);
    assert_eq!(installed_app_version(&case.exe), "1.2.0");
    assert_eq!(fs::read(&case.seed).unwrap(), fs::read(&v12).unwrap());
    assert!(run2.contains("--updated") && run2.contains("/S") && !run2.contains("--force-run"));
    sleep(RUNNING_GRACE);
    assert!(
        !relaunched.exists(),
        "plain install_on_quit must not relaunch App.exe"
    );
    println!(
        "  [ok] real NSIS per-user updates: 1.0.0->1.1.0 delta {}/{v11_len} B (relaunched), 1.1.0->1.2.0 delta {}/{v12_len} B (no relaunch)",
        report1.range_bytes_fetched, report2.range_bytes_fetched
    );
}

#[test]
#[ignore = "requires makensis.exe on PATH or MAKENSIS env var"]
fn real_nsis_competing_manual_install_does_not_downgrade() {
    let makensis = find_makensis();
    let root = TempDir::new().unwrap();
    let keys_dir = root.path().join("keys");
    let build_dir = root.path().join("nsis-build");
    fs::create_dir_all(&keys_dir).unwrap();
    let (key_file, pub_file, public_pem) = generate_throwaway_keys(&keys_dir);

    // 1. Manual v2.0.0 NSIS install while app runs (before handle_quit) -> refused before spawn.
    let pre = setup_v10_and_v11(
        &makensis,
        &build_dir,
        &root.path().join("before-quit"),
        &key_file,
        &pub_file,
        &public_pem,
    );
    let v20_pre = pre.root.join("manual-2.0.0").join("App-2.0.0-setup.exe");
    build_nsis_installer(&makensis, &build_dir, "2.0.0", &pre.install_dir, &v20_pre);
    let report = pre.run_cycle(
        CycleOptions {
            tag: "stale-before-quit",
            current_version: "1.0.0",
            dist_dir: &pre.dist_11,
            relaunch: false,
            relaunch_args: Vec::new(),
            action: ChildAction::ManualInstallBeforeQuit(v20_pre.clone()),
        },
        || {},
    );
    assert!(
        report.status_after_quit.contains("changed while"),
        "expected pre-quit refusal, got: {}",
        report.status_after_quit
    );
    sleep(RUNNING_GRACE);
    assert_eq!(installed_app_version(&pre.exe), "2.0.0");
    assert_eq!(fs::read(&pre.seed).unwrap(), fs::read(&v20_pre).unwrap());

    // 2. Manual v2.0.0 NSIS install during handoff (after handle_quit, before exit) -> refused by guard.
    let during = setup_v10_and_v11(
        &makensis,
        &build_dir,
        &root.path().join("during-handoff"),
        &key_file,
        &pub_file,
        &public_pem,
    );
    let v20_during = during.root.join("manual-2.0.0").join("App-2.0.0-setup.exe");
    build_nsis_installer(
        &makensis,
        &build_dir,
        "2.0.0",
        &during.install_dir,
        &v20_during,
    );
    fs::remove_file(&during.nsis_run).unwrap();
    let guard_pid_file = during.root.join("guard-pid.txt");
    let guard_waiting_file = during.root.join("guard-waiting.txt");
    let mut guard_waiter: Option<ProcessWaiter> = None;
    let during_report = during.run_cycle(
        CycleOptions {
            tag: "stale-handoff",
            current_version: "1.0.0",
            dist_dir: &during.dist_11,
            relaunch: false,
            relaunch_args: Vec::new(),
            action: ChildAction::RecordGuard {
                pid_file: guard_pid_file.clone(),
                waiting_file: guard_waiting_file.clone(),
            },
        },
        || {
            let pid: u32 = wait_for_file(&guard_pid_file).trim().parse().unwrap();
            let waiter = ProcessWaiter::open(pid);
            // Wait until the guard passes its initial check and enters the PID wait loop.
            wait_for_file(&guard_waiting_file);
            waiter.assert_running();
            guard_waiter = Some(waiter);
            run_nsis_silent(&v20_during);
            assert_eq!(installed_app_version(&during.exe), "2.0.0");
            fs::remove_file(&during.nsis_run).unwrap();
        },
    );
    assert!(
        !during_report.status_after_quit.starts_with("Error"),
        "expected handoff guard to launch cleanly, got: {}",
        during_report.status_after_quit
    );
    let guard_exit = guard_waiter.expect("guard handle opened").wait_exit_code();
    assert_eq!(
        guard_exit, 1,
        "handoff guard must exit 1 after detecting manual v2.0.0 install"
    );
    assert!(
        !during.nsis_run.exists(),
        "stale queued v1.1.0 NSIS installer must not run after manual v2.0.0 install"
    );
    assert_eq!(installed_app_version(&during.exe), "2.0.0");
    assert_eq!(
        fs::read(&during.seed).unwrap(),
        fs::read(&v20_during).unwrap()
    );
    println!(
        "  [ok] real NSIS manual v2.0.0 install (pre-quit and during handoff) preserved; stale v1.1.0 NSIS installer refused"
    );
}

#[test]
#[ignore = "requires makensis.exe on PATH or MAKENSIS env var"]
fn real_nsis_tampered_staged_installer_refused_before_launch() {
    let makensis = find_makensis();
    let root = TempDir::new().unwrap();
    let keys_dir = root.path().join("keys");
    let build_dir = root.path().join("nsis-build");
    fs::create_dir_all(&keys_dir).unwrap();
    let (key_file, pub_file, public_pem) = generate_throwaway_keys(&keys_dir);

    let case = setup_v10_and_v11(
        &makensis,
        &build_dir,
        root.path(),
        &key_file,
        &pub_file,
        &public_pem,
    );
    fs::remove_file(&case.nsis_run).unwrap();

    let report = case.run_cycle(
        CycleOptions {
            tag: "tamper",
            current_version: "1.0.0",
            dist_dir: &case.dist_11,
            relaunch: false,
            relaunch_args: Vec::new(),
            action: ChildAction::TamperStaged,
        },
        || {},
    );
    assert!(
        report.status_after_quit.contains("signed index"),
        "expected signed index refusal, got: {}",
        report.status_after_quit
    );
    sleep(RUNNING_GRACE);
    assert!(!case.nsis_run.exists());
    assert_eq!(installed_app_version(&case.exe), "1.0.0");
    println!("  [ok] tampered staged NSIS installer refused by signed index check before launch");
}
