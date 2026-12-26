//! Tests for atomic Unix swap, real interruption between renames, and safe recovery.
use super::*;
use crate::{
    installed::{InstalledApp, contents},
    manifest::UpdatePlatform,
    swap::{RELAUNCH, SWAP_SCRIPT},
    sync::set_mode,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[cfg(unix)]
mod unix_tests {
    use super::*;
    use std::{
        os::unix::fs::MetadataExt,
        process::Child,
        thread::sleep,
        time::{Duration, Instant},
    };

    const EXECUTABLE_MODE: u32 = 0o755;
    const SHELL: &str = "/bin/sh";
    const WAIT_TIMEOUT: Duration = Duration::from_secs(15);
    const POLL: Duration = Duration::from_millis(25);

    fn write_exec(path: &Path, body: &str) {
        fs::write(path, body).unwrap();
        set_mode(path, EXECUTABLE_MODE).unwrap();
    }

    fn write_linux_app(path: &Path, version: &str) {
        write_exec(
            path,
            &format!("#!/bin/sh\nprintf '%s %s\\n' '{version}' \"$2\" > \"$1\"\n"),
        );
    }

    fn write_mac_bundle(path: &Path, version: &str) {
        fs::create_dir_all(path.join("Contents/MacOS")).unwrap();
        fs::write(
            path.join("Contents/Info.plist"),
            crate::fixtures::plist(version),
        )
        .unwrap();
        write_exec(
            &path.join("Contents/MacOS/App"),
            &format!("#!/bin/sh\necho {version}\n"),
        );
    }

    fn wait_for(marker: &Path) -> String {
        let deadline = Instant::now() + WAIT_TIMEOUT;
        loop {
            let text = fs::read_to_string(marker).unwrap_or_default();
            if text.ends_with('\n') {
                return text;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for {marker:?}"
            );
            sleep(POLL);
        }
    }

    fn exited_pid() -> u32 {
        let mut child = Command::new("true").spawn().unwrap();
        child.wait().unwrap();
        child.id()
    }

    fn real_mv() -> String {
        let out = Command::new(SHELL)
            .args(["-c", "command -v mv"])
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    /// Runs `SWAP_SCRIPT` with a custom `tools/mv` wrapper that rejects `--exchange` and can
    /// SIGKILL the swap helper at a chosen rename boundary.
    fn run_swap_with_mv(
        dir: &Path,
        update_dir: &Path,
        target: &Path,
        staged: &Path,
        platform: UpdatePlatform,
        executable: &Path,
        mv_script: &str,
    ) -> (std::process::ExitStatus, SwapRecord) {
        let tools = dir.join("tools");
        fs::create_dir_all(&tools).unwrap();
        write_exec(
            &tools.join("open"),
            "#!/bin/sh\necho \"opened $1\" > \"$(dirname \"$0\")/launched\"\n",
        );
        write_exec(&tools.join("mv"), mv_script);

        let installed =
            InstalledApp::open(platform, target.to_path_buf(), executable.to_path_buf()).unwrap();
        let seen = installed.verified_contents().unwrap();
        let aside = aside_path(target).unwrap();
        let record_path = update_dir.join(SWAP_RECORD_NAME);
        let pid = exited_pid();
        let record = SwapRecord::for_install(
            pid,
            &installed,
            aside.clone(),
            staged.to_path_buf(),
            seen.clone(),
        )
        .unwrap();
        write_record(&record_path, &record).unwrap();

        let path_env = format!("{}:{}", tools.display(), std::env::var("PATH").unwrap());
        let status = Command::new(SHELL)
            .args(["-c", SWAP_SCRIPT, SHELL, &pid.to_string()])
            .args([target, staged])
            .args([platform.as_str()])
            .args([executable])
            .args([
                &installed.inode().to_string(),
                &seen,
                aside.to_str().unwrap(),
                record_path.to_str().unwrap(),
                &record.swap_id,
                RELAUNCH,
            ])
            .stdin(
                installed
                    .hold()
                    .unwrap()
                    .map_or_else(Stdio::null, Stdio::from),
            )
            .env("PATH", path_env)
            .status()
            .unwrap();
        (status, record)
    }

    /// Wrapper that disables `--exchange` and SIGKILLs the swap shell right after `mv $target $old`.
    fn kill_between_renames_mv(real_mv: &str) -> String {
        format!(
            r#"#!/bin/sh
for arg in "$@"; do
    case "$arg" in --exchange) exit 1 ;; esac
done
"{real_mv}" "$@" || exit $?
case "$2" in
    */app) kill -9 "$PPID" ;;
esac
"#
        )
    }

    /// Wrapper that disables `--exchange` and SIGKILLs the swap shell right after `mv $new $target`.
    fn kill_after_second_rename_mv(real_mv: &str) -> String {
        format!(
            r#"#!/bin/sh
for arg in "$@"; do
    case "$arg" in --exchange) exit 1 ;; esac
done
"{real_mv}" "$@" || exit $?
case "$1" in
    */new) kill -9 "$PPID" ;;
esac
"#
        )
    }

    #[test]
    fn no_pending_record_never_scans_or_touches_arbitrary_old_backups() {
        let dir = tempfile::tempdir().unwrap();
        let update_dir = dir.path().join("updates");
        fs::create_dir_all(&update_dir).unwrap();
        let manual = dir.path().join("App.AppImage.old.manual");
        fs::create_dir(&manual).unwrap();
        write_linux_app(&manual.join("app"), "1.0.0");

        assert_eq!(
            recover_interrupted_swap(&update_dir).unwrap(),
            SwapRecovery::NothingPending
        );
        assert!(!dir.path().join("App.AppImage").exists());
        assert!(manual.join("app").is_file());
    }

    #[test]
    fn interrupted_two_rename_swap_recovers_for_linux_and_macos_layouts() {
        let mv = real_mv();
        let mv_script = kill_between_renames_mv(&mv);

        // 1. Linux AppImage file
        {
            let dir = tempfile::tempdir().unwrap();
            let update_dir = dir.path().join("updates");
            let staged_dir = update_dir.join("staged");
            fs::create_dir_all(&staged_dir).unwrap();
            let target = dir.path().join("App.AppImage");
            let staged = staged_dir.join("App.AppImage");
            write_linux_app(&target, "1.0.0");
            write_linux_app(&staged, "1.0.1");

            let (status, record) = run_swap_with_mv(
                dir.path(),
                &update_dir,
                &target,
                &staged,
                UpdatePlatform::Linux,
                Path::new(""),
                &mv_script,
            );
            assert!(!status.success(), "helper must be killed between renames");
            assert!(
                fs::symlink_metadata(&target).is_err(),
                "target missing at failure boundary"
            );
            assert!(record.aside.join("app").is_file());
            assert!(record.aside.join("new").is_file());
            assert!(update_dir.join(SWAP_RECORD_NAME).is_file());

            assert_eq!(
                recover_interrupted_swap(&update_dir).unwrap(),
                SwapRecovery::Restored {
                    target: target.clone()
                }
            );
            assert!(target.is_file());
            assert!(!record.aside.exists());
            assert!(!update_dir.join(SWAP_RECORD_NAME).exists());
            assert!(staged.is_file(), "staged update returned to staged slot");

            // Relaunch the restored original AppImage and verify it runs 1.0.0.
            let marker = dir.path().join("ran");
            let status = Command::new(&target)
                .args([marker.as_os_str(), "--recovered".as_ref()])
                .status()
                .unwrap();
            assert!(status.success());
            assert_eq!(wait_for(&marker), "1.0.0 --recovered\n");
        }

        // 2. macOS .app bundle (real directory and symlink to bundle)
        for linked in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let update_dir = dir.path().join("updates");
            let staged_dir = update_dir.join("staged");
            fs::create_dir_all(&staged_dir).unwrap();
            let target = dir.path().join("App.app");
            let staged = staged_dir.join("App.app");
            if linked {
                write_mac_bundle(&dir.path().join("Real.app"), "1.0.0");
                std::os::unix::fs::symlink("Real.app", &target).unwrap();
            } else {
                write_mac_bundle(&target, "1.0.0");
            }
            write_mac_bundle(&staged, "1.0.1");

            let (status, record) = run_swap_with_mv(
                dir.path(),
                &update_dir,
                &target,
                &staged,
                UpdatePlatform::Darwin,
                Path::new("Contents/MacOS/App"),
                &mv_script,
            );
            assert!(!status.success());
            assert!(fs::symlink_metadata(&target).is_err());
            assert!(fs::symlink_metadata(record.aside.join("app")).is_ok());

            assert_eq!(
                recover_interrupted_swap(&update_dir).unwrap(),
                SwapRecovery::Restored {
                    target: target.clone()
                }
            );
            assert_eq!(target.is_symlink(), linked);
            assert!(
                fs::read_to_string(target.join("Contents/Info.plist"))
                    .unwrap()
                    .contains("1.0.0")
            );
            assert!(!record.aside.exists());
            assert!(!update_dir.join(SWAP_RECORD_NAME).exists());
        }
    }

    #[test]
    fn recovery_preserves_newer_install_and_user_files_at_target() {
        let mv = real_mv();
        let mv_script = kill_between_renames_mv(&mv);
        let cases: [&str; 4] = ["newer_app", "user_file", "user_dir", "dangling_link"];

        for case in cases {
            let dir = tempfile::tempdir().unwrap();
            let update_dir = dir.path().join("updates");
            let staged_dir = update_dir.join("staged");
            fs::create_dir_all(&staged_dir).unwrap();
            let target = dir.path().join("App.AppImage");
            let staged = staged_dir.join("App.AppImage");
            write_linux_app(&target, "1.0.0");
            write_linux_app(&staged, "1.0.1");

            let (status, record) = run_swap_with_mv(
                dir.path(),
                &update_dir,
                &target,
                &staged,
                UpdatePlatform::Linux,
                Path::new(""),
                &mv_script,
            );
            assert!(!status.success());
            assert!(fs::symlink_metadata(&target).is_err());

            match case {
                "newer_app" => write_linux_app(&target, "1.0.2"),
                "user_file" => fs::write(&target, "important user data").unwrap(),
                "user_dir" => {
                    fs::create_dir(&target).unwrap();
                    fs::write(target.join("keep.txt"), "keep").unwrap();
                }
                "dangling_link" => std::os::unix::fs::symlink("nowhere", &target).unwrap(),
                _ => unreachable!(),
            }

            assert_eq!(
                recover_interrupted_swap(&update_dir).unwrap(),
                SwapRecovery::TargetExists {
                    target: target.clone()
                },
                "case {case}"
            );
            match case {
                "newer_app" => {
                    assert!(fs::read_to_string(&target).unwrap().contains("1.0.2"));
                }
                "user_file" => {
                    assert_eq!(fs::read_to_string(&target).unwrap(), "important user data");
                }
                "user_dir" => {
                    assert_eq!(fs::read_to_string(target.join("keep.txt")).unwrap(), "keep");
                }
                "dangling_link" => {
                    assert_eq!(fs::read_link(&target).unwrap(), Path::new("nowhere"));
                }
                _ => unreachable!(),
            }
            assert!(record.aside.join("app").is_file(), "backup untouched");
        }
    }

    #[test]
    fn recovery_preserves_new_app_when_killed_after_second_rename() {
        let mv = real_mv();
        let mv_script = kill_after_second_rename_mv(&mv);
        let dir = tempfile::tempdir().unwrap();
        let update_dir = dir.path().join("updates");
        let staged_dir = update_dir.join("staged");
        fs::create_dir_all(&staged_dir).unwrap();
        let target = dir.path().join("App.AppImage");
        let staged = staged_dir.join("App.AppImage");
        write_linux_app(&target, "1.0.0");
        write_linux_app(&staged, "1.0.1");

        let (status, record) = run_swap_with_mv(
            dir.path(),
            &update_dir,
            &target,
            &staged,
            UpdatePlatform::Linux,
            Path::new(""),
            &mv_script,
        );
        assert!(!status.success());
        assert!(fs::read_to_string(&target).unwrap().contains("1.0.1"));
        assert!(record.aside.join("app").is_file());

        assert_eq!(
            recover_interrupted_swap(&update_dir).unwrap(),
            SwapRecovery::TargetExists {
                target: target.clone()
            }
        );
        assert!(fs::read_to_string(&target).unwrap().contains("1.0.1"));
        assert!(record.aside.join("app").is_file(), "backup preserved");
        assert!(
            !update_dir.join(SWAP_RECORD_NAME).exists(),
            "inactive journal retired so subsequent swaps are not blocked"
        );
        // A subsequent swap can now claim the journal cleanly.
        let next = SwapRecord {
            swap_id: "0123456789abcdef".into(),
            aside: aside_path(&target).unwrap(),
            ..record
        };
        write_record(&update_dir.join(SWAP_RECORD_NAME), &next).unwrap();
    }

    #[test]
    fn recovery_preserves_unexpected_user_file_inside_aside() {
        let mv = real_mv();
        let mv_script = kill_between_renames_mv(&mv);
        let dir = tempfile::tempdir().unwrap();
        let update_dir = dir.path().join("updates");
        let staged_dir = update_dir.join("staged");
        fs::create_dir_all(&staged_dir).unwrap();
        let target = dir.path().join("App.AppImage");
        let staged = staged_dir.join("App.AppImage");
        write_linux_app(&target, "1.0.0");
        write_linux_app(&staged, "1.0.1");

        let (status, record) = run_swap_with_mv(
            dir.path(),
            &update_dir,
            &target,
            &staged,
            UpdatePlatform::Linux,
            Path::new(""),
            &mv_script,
        );
        assert!(!status.success());
        let user_note = record.aside.join("user-note.txt");
        fs::write(&user_note, "do not delete").unwrap();

        assert_eq!(
            recover_interrupted_swap(&update_dir).unwrap(),
            SwapRecovery::Restored {
                target: target.clone()
            }
        );
        assert!(fs::read_to_string(&target).unwrap().contains("1.0.0"));
        assert_eq!(fs::read_to_string(&user_note).unwrap(), "do not delete");
    }

    #[test]
    fn recovery_refuses_tampered_backup_and_invalid_records() {
        let mv = real_mv();
        let mv_script = kill_between_renames_mv(&mv);

        // Tampered backup: modified in-place (same inode, wrong checksum) and replaced (new inode).
        for replace_inode in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let update_dir = dir.path().join("updates");
            let staged_dir = update_dir.join("staged");
            fs::create_dir_all(&staged_dir).unwrap();
            let target = dir.path().join("App.AppImage");
            let staged = staged_dir.join("App.AppImage");
            write_linux_app(&target, "1.0.0");
            write_linux_app(&staged, "1.0.1");

            let (status, record) = run_swap_with_mv(
                dir.path(),
                &update_dir,
                &target,
                &staged,
                UpdatePlatform::Linux,
                Path::new(""),
                &mv_script,
            );
            assert!(!status.success());
            let old = record.aside.join("app");
            if replace_inode {
                // Create the replacement before replacing `old` so the filesystem cannot reuse
                // `old`'s inode.
                let replacement = record.aside.join("replacement");
                write_linux_app(&replacement, "1.0.0");
                fs::rename(&replacement, &old).unwrap();
            } else {
                write_linux_app(&old, "tampered");
            }
            let outcome = recover_interrupted_swap(&update_dir).unwrap();
            assert!(
                matches!(outcome, SwapRecovery::Refused { .. }),
                "{outcome:?}"
            );
            assert!(fs::symlink_metadata(&target).is_err());
            assert!(update_dir.join(SWAP_RECORD_NAME).is_file());
        }

        // Tampered macOS symlink backup: retargeted symlink must be refused.
        {
            let dir = tempfile::tempdir().unwrap();
            let update_dir = dir.path().join("updates");
            let staged_dir = update_dir.join("staged");
            fs::create_dir_all(&staged_dir).unwrap();
            let target = dir.path().join("App.app");
            let staged = staged_dir.join("App.app");
            write_mac_bundle(&dir.path().join("Real.app"), "1.0.0");
            write_mac_bundle(&dir.path().join("Other.app"), "1.0.0");
            std::os::unix::fs::symlink("Real.app", &target).unwrap();
            write_mac_bundle(&staged, "1.0.1");

            let (status, record) = run_swap_with_mv(
                dir.path(),
                &update_dir,
                &target,
                &staged,
                UpdatePlatform::Darwin,
                Path::new("Contents/MacOS/App"),
                &mv_script,
            );
            assert!(!status.success());
            let old = record.aside.join("app");
            fs::remove_file(&old).unwrap();
            std::os::unix::fs::symlink("Other.app", &old).unwrap();
            let outcome = recover_interrupted_swap(&update_dir).unwrap();
            assert!(
                matches!(outcome, SwapRecovery::Refused { .. }),
                "{outcome:?}"
            );
            assert!(fs::symlink_metadata(&target).is_err());
        }

        // Tampered macOS symlink referent: rewriting or deleting Real.app must be refused
        // by recovery.
        for delete_referent in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let update_dir = dir.path().join("updates");
            let staged_dir = update_dir.join("staged");
            fs::create_dir_all(&staged_dir).unwrap();
            let real = dir.path().join("Real.app");
            let target = dir.path().join("App.app");
            let staged = staged_dir.join("App.app");
            write_mac_bundle(&real, "1.0.0");
            std::os::unix::fs::symlink("Real.app", &target).unwrap();
            write_mac_bundle(&staged, "1.0.1");

            let (status, _record) = run_swap_with_mv(
                dir.path(),
                &update_dir,
                &target,
                &staged,
                UpdatePlatform::Darwin,
                Path::new("Contents/MacOS/App"),
                &mv_script,
            );
            assert!(!status.success());
            if delete_referent {
                fs::remove_dir_all(&real).unwrap();
            } else {
                write_mac_bundle(&real, "2.0.0");
            }
            let outcome = recover_interrupted_swap(&update_dir).unwrap();
            assert!(
                matches!(outcome, SwapRecovery::Refused { .. }),
                "{outcome:?}"
            );
            assert!(fs::symlink_metadata(&target).is_err());
        }

        // Exclusive journal claim: a second swap never overwrites an existing pending-swap.json.
        {
            let dir = tempfile::tempdir().unwrap();
            let record_path = dir.path().join(SWAP_RECORD_NAME);
            let target = dir.path().join("App.AppImage");
            let first = SwapRecord {
                version: SWAP_RECORD_VERSION,
                swap_id: "1111111111111111".into(),
                app_pid: exited_pid(),
                target: target.clone(),
                aside: dir.path().join("App.AppImage.old.111111"),
                staged: dir.path().join("staged"),
                platform: UpdatePlatform::Linux,
                executable: PathBuf::new(),
                inode: 1,
                link: None,
                contents: "0 0".into(),
            };
            let second = SwapRecord {
                swap_id: "2222222222222222".into(),
                aside: dir.path().join("App.AppImage.old.222222"),
                ..first.clone()
            };
            write_record(&record_path, &first).unwrap();
            let err = write_record(&record_path, &second).unwrap_err().to_string();
            assert!(err.contains("pending or interrupted"), "{err}");
            let kept: SwapRecord =
                serde_json::from_slice(&fs::read(&record_path).unwrap()).unwrap();
            assert_eq!(kept.aside, first.aside);
        }

        // Journal cleanup matches by ASCII hex swap_id: works with quotes/backslashes in paths
        // and never removes another swap's journal.
        {
            let dir = tempfile::tempdir().unwrap();
            let update_dir = dir.path().join("updates");
            let staged_dir = update_dir.join("staged");
            fs::create_dir_all(&staged_dir).unwrap();
            let target = dir.path().join(r#"App "quoted"\name.AppImage"#);
            let staged = staged_dir.join("New.AppImage");
            write_linux_app(&target, "1.0.0");
            write_linux_app(&staged, "1.0.1");
            let mv = real_mv();
            let passthrough = format!("#!/bin/sh\nexec \"{mv}\" \"$@\"\n");
            let (status, _record) = run_swap_with_mv(
                dir.path(),
                &update_dir,
                &target,
                &staged,
                UpdatePlatform::Linux,
                Path::new(""),
                &passthrough,
            );
            assert!(status.success());
            assert!(
                !update_dir.join(SWAP_RECORD_NAME).exists(),
                "own journal cleared even with JSON-escaped characters in path"
            );

            // Foreign journal must not be cleared by a helper with a different swap_id.
            let foreign_record = update_dir.join(SWAP_RECORD_NAME);
            let foreign = SwapRecord {
                version: SWAP_RECORD_VERSION,
                swap_id: "aaaaaaaaaaaaaaaa".into(),
                app_pid: exited_pid(),
                target: target.clone(),
                aside: dir.path().join("foreign.old.111111"),
                staged: staged.clone(),
                platform: UpdatePlatform::Linux,
                executable: PathBuf::new(),
                inode: 1,
                link: None,
                contents: "0 0".into(),
            };
            write_record(&foreign_record, &foreign).unwrap();
            let status = Command::new(SHELL)
                .args(["-c", SWAP_SCRIPT, SHELL, &exited_pid().to_string()])
                .args([dir.path().join("missing"), staged])
                .args(["linux", "", "0", "", "unused-aside"])
                .args([foreign_record.to_str().unwrap(), "bbbbbbbbbbbbbbbb", ""])
                .status()
                .unwrap();
            assert!(!status.success());
            assert!(
                foreign_record.is_file(),
                "helper must not remove a journal belonging to another swap_id"
            );
        }

        // Swap helper refuses to replace a linked bundle whose referent was rewritten while waiting.
        {
            let dir = tempfile::tempdir().unwrap();
            let update_dir = dir.path().join("updates");
            let staged_dir = update_dir.join("staged");
            fs::create_dir_all(&staged_dir).unwrap();
            let real = dir.path().join("Real.app");
            let target = dir.path().join("App.app");
            let staged = staged_dir.join("App.app");
            write_mac_bundle(&real, "1.0.0");
            std::os::unix::fs::symlink("Real.app", &target).unwrap();
            write_mac_bundle(&staged, "1.0.1");

            let installed = InstalledApp::open(
                UpdatePlatform::Darwin,
                target.clone(),
                PathBuf::from("Contents/MacOS/App"),
            )
            .unwrap();
            let seen = installed.verified_contents().unwrap();
            let aside = aside_path(&target).unwrap();
            let record_path = update_dir.join(SWAP_RECORD_NAME);
            let mut app = Command::new("sleep").arg("60").spawn().unwrap();
            let record = SwapRecord::for_install(
                app.id(),
                &installed,
                aside.clone(),
                staged.clone(),
                seen.clone(),
            )
            .unwrap();
            write_record(&record_path, &record).unwrap();

            let mut helper = Command::new(SHELL)
                .args(["-c", SWAP_SCRIPT, SHELL, &app.id().to_string()])
                .args([&target, &staged])
                .args(["darwin", "Contents/MacOS/App"])
                .args([
                    &installed.inode().to_string(),
                    &seen,
                    aside.to_str().unwrap(),
                    record_path.to_str().unwrap(),
                    &record.swap_id,
                    "",
                ])
                .stdin(
                    installed
                        .hold()
                        .unwrap()
                        .map_or_else(Stdio::null, Stdio::from),
                )
                .spawn()
                .unwrap();
            sleep(Duration::from_millis(300));
            write_mac_bundle(&real, "2.0.0");
            app.kill().unwrap();
            app.wait().unwrap();
            assert!(!helper.wait().unwrap().success());
            assert!(target.is_symlink(), "link to newer bundle must stay intact");
            assert!(
                fs::read_to_string(real.join("Contents/Info.plist"))
                    .unwrap()
                    .contains("2.0.0")
            );
            assert!(!record_path.exists());
        }

        // Tampered record pointing at an unrelated folder outside target's parent.
        let dir = tempfile::tempdir().unwrap();
        let update_dir = dir.path().join("updates");
        let target = dir.path().join("App.AppImage");
        let other_dir = dir.path().join("other");
        fs::create_dir_all(&other_dir).unwrap();
        let bad = SwapRecord {
            version: SWAP_RECORD_VERSION,
            swap_id: "0123456789abcdef".into(),
            app_pid: exited_pid(),
            target: target.clone(),
            aside: other_dir.join("App.AppImage.old.123456"),
            staged: dir.path().join("staged"),
            platform: UpdatePlatform::Linux,
            executable: PathBuf::new(),
            inode: 1,
            link: None,
            contents: "0 0".into(),
        };
        write_record(&update_dir.join(SWAP_RECORD_NAME), &bad).unwrap();
        let outcome = recover_interrupted_swap(&update_dir).unwrap();
        assert!(
            matches!(outcome, SwapRecovery::Refused { .. }),
            "{outcome:?}"
        );
    }

    #[test]
    fn recovery_reports_in_progress_while_process_is_alive() {
        let dir = tempfile::tempdir().unwrap();
        let update_dir = dir.path().join("updates");
        let target = dir.path().join("App.AppImage");
        write_linux_app(&target, "1.0.0");
        let inode = fs::symlink_metadata(&target).unwrap().ino();
        let seen = contents(UpdatePlatform::Linux, &target, Path::new("")).unwrap();
        let aside = aside_path(&target).unwrap();
        fs::create_dir(&aside).unwrap();

        let mut sleeper: Child = Command::new("sleep").arg("60").spawn().unwrap();
        let record = SwapRecord {
            version: SWAP_RECORD_VERSION,
            swap_id: "fedcba9876543210".into(),
            app_pid: sleeper.id(),
            target: target.clone(),
            aside: aside.clone(),
            staged: dir.path().join("staged"),
            platform: UpdatePlatform::Linux,
            executable: PathBuf::new(),
            inode,
            link: None,
            contents: seen,
        };
        write_record(&update_dir.join(SWAP_RECORD_NAME), &record).unwrap();
        assert_eq!(
            recover_interrupted_swap(&update_dir).unwrap(),
            SwapRecovery::InProgress
        );
        sleeper.kill().unwrap();
        sleeper.wait().unwrap();

        // Even after app_pid exits and before the helper writes `$aside/pid`, the inherited
        // `stdin` flock on the target keeps recovery reporting `InProgress` and preserves the
        // active journal.
        let held = File::open(&target).unwrap();
        lock_held(&held).unwrap();
        let mut helper: Child = Command::new("sleep")
            .arg("60")
            .stdin(Stdio::from(held))
            .spawn()
            .unwrap();
        let record_path = update_dir.join(SWAP_RECORD_NAME);
        remove_record(&record_path);
        let after_app_exit = SwapRecord {
            app_pid: exited_pid(),
            ..record
        };
        write_record(&record_path, &after_app_exit).unwrap();
        assert_eq!(
            recover_interrupted_swap(&update_dir).unwrap(),
            SwapRecovery::InProgress
        );
        assert!(record_path.is_file(), "active journal must not be retired");
        // After atomic exchange, the locked old inode sits at `$aside/new` while `$target` holds
        // the new app; recovery must still report `InProgress` and preserve the journal.
        let new_in_aside = after_app_exit.aside.join("new");
        fs::rename(&target, &new_in_aside).unwrap();
        write_linux_app(&target, "1.0.1");
        assert_eq!(
            recover_interrupted_swap(&update_dir).unwrap(),
            SwapRecovery::InProgress
        );
        assert!(
            record_path.is_file(),
            "post-exchange active journal must not be retired"
        );
        helper.kill().unwrap();
        helper.wait().unwrap();
        assert_eq!(
            recover_interrupted_swap(&update_dir).unwrap(),
            SwapRecovery::TargetExists { target }
        );
        assert!(!record_path.exists());

        // A FIFO at target or backup must never block recovery's non-blocking flock probe.
        {
            let fifo_dir = tempfile::tempdir().unwrap();
            let fifo_updates = fifo_dir.path().join("updates");
            let fifo_target = fifo_dir.path().join("App.AppImage");
            let fifo_aside = aside_path(&fifo_target).unwrap();
            fs::create_dir_all(&fifo_aside).unwrap();
            let status = Command::new("mkfifo").arg(&fifo_target).status().unwrap();
            assert!(status.success());
            let fifo_record = SwapRecord {
                version: SWAP_RECORD_VERSION,
                swap_id: "1234567890abcdef".into(),
                app_pid: exited_pid(),
                target: fifo_target.clone(),
                aside: fifo_aside,
                staged: fifo_dir.path().join("staged"),
                platform: UpdatePlatform::Linux,
                executable: PathBuf::new(),
                inode: 1,
                link: None,
                contents: "0 0".into(),
            };
            write_record(&fifo_updates.join(SWAP_RECORD_NAME), &fifo_record).unwrap();
            assert_eq!(
                recover_interrupted_swap(&fifo_updates).unwrap(),
                SwapRecovery::TargetExists {
                    target: fifo_target
                }
            );
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn atomic_exchange_on_linux_replaces_app_without_two_rename_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let update_dir = dir.path().join("updates");
        let staged_dir = update_dir.join("staged");
        fs::create_dir_all(&staged_dir).unwrap();
        let target = dir.path().join("App.AppImage");
        let staged = staged_dir.join("App.AppImage");
        let mv_log = dir.path().join("mv.log");
        write_linux_app(&target, "1.0.0");
        write_linux_app(&staged, "1.0.1");

        let mv = real_mv();
        let wrapper = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexec \"{mv}\" \"$@\"\n",
            mv_log.display()
        );
        let (status, record) = run_swap_with_mv(
            dir.path(),
            &update_dir,
            &target,
            &staged,
            UpdatePlatform::Linux,
            Path::new(""),
            &wrapper,
        );
        assert!(status.success());
        assert!(fs::read_to_string(&target).unwrap().contains("1.0.1"));
        assert!(!record.aside.exists());
        assert!(!update_dir.join(SWAP_RECORD_NAME).exists());

        // On GNU coreutils >= 9.5 (such as Debian 13), `--exchange` succeeds on the first try
        // and the script never falls back to moving `$target` to `$aside/app`.
        let log = fs::read_to_string(&mv_log).unwrap();
        assert!(
            log.contains("--exchange"),
            "expected exchange attempt: {log}"
        );
        if Command::new(&mv)
            .arg("--help")
            .output()
            .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).contains("--exchange"))
        {
            assert!(
                !log.contains("/app"),
                "atomic exchange should avoid two-rename fallback: {log}"
            );
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn end_to_end_linux_updater_replaces_and_relaunches_appimage() {
        use crate::{
            Host, Launcher, SystemLauncher, UpdateChannel, UpdateStatus, Updater, UpdaterOptions,
            fixtures::{CONTEXT, FakeGitHub, FakeRelease, REPO, public_pem},
            manifest::current_arch,
        };
        use std::{
            ffi::OsString,
            fs::File,
            io,
            sync::{Arc, Mutex},
        };

        /// Forwards to `SystemLauncher`, substituting a disposable child's PID for the test runner's.
        struct ChildPidLauncher(u32);
        impl Launcher for ChildPidLauncher {
            fn start(
                &self,
                program: &Path,
                args: &[OsString],
                stdin: Option<File>,
            ) -> io::Result<()> {
                let mut forwarded = args.to_vec();
                forwarded[3] = self.0.to_string().into();
                SystemLauncher.start(program, &forwarded, stdin)
            }
            fn start_elevated(&self, program: &Path, args: &[OsString]) -> io::Result<()> {
                SystemLauncher.start_elevated(program, args)
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let installed = dir.path().join("Demo.AppImage");
        let marker = dir.path().join("relaunched");
        let v1 = "#!/bin/sh\nprintf '1.0.0 %s\\n' \"$2\" > \"$1\"\n";
        let v2 = "#!/bin/sh\nprintf '1.0.1 %s\\n' \"$2\" > \"$1\"\n";
        write_exec(&installed, v1);

        let release = FakeRelease {
            version: "1.0.1",
            prerelease: false,
            draft: false,
            context: CONTEXT,
            builds: vec![(
                UpdatePlatform::Linux,
                current_arch(),
                v2.as_bytes().to_vec(),
            )],
        };
        let github = Arc::new(FakeGitHub::new(&[release]));
        let updater_slot: Arc<Mutex<Option<Updater>>> = Arc::new(Mutex::new(None));
        let quit_slot = updater_slot.clone();
        let app = Command::new("sleep").arg("60").spawn().unwrap();
        let app_pid = app.id();
        let running = Arc::new(Mutex::new(Some(app)));
        let quit_running = running.clone();

        let update_dir = dir.path().join("updates");
        let updater = Updater::new(UpdaterOptions {
            app_name: "Demo".into(),
            version: "1.0.0".into(),
            packaged: true,
            repo: REPO.into(),
            public_key: public_pem().into(),
            signature_context: CONTEXT.into(),
            dir: update_dir.clone(),
            channel: Box::new(|| UpdateChannel::Stable),
            auto_download: Box::new(|| false),
            install_on_quit: Box::new(|| false),
            relaunch_args: vec![marker.clone().into(), "--after-update".into()],
            quit: Box::new(move || {
                let u = quit_slot.lock().unwrap().clone().unwrap();
                u.handle_quit();
                if let Some(mut app) = quit_running.lock().unwrap().take() {
                    app.kill().unwrap();
                    app.wait().unwrap();
                }
            }),
            transport: Arc::new(move |req: &crate::Request<'_>| github.get(req)),
            launcher: Arc::new(ChildPidLauncher(app_pid)),
            host: Host {
                platform: Some(UpdatePlatform::Linux),
                arch: current_arch().into(),
                exe: PathBuf::from("/tmp/mount/usr/bin/demo"),
                appimage: Some(installed.clone()),
            },
        });
        *updater_slot.lock().unwrap() = Some(updater.clone());

        updater.check();
        assert_eq!(
            updater.status(),
            UpdateStatus::Available {
                version: "1.0.1".into(),
                nightly: false,
            }
        );
        updater.download();
        assert_eq!(
            updater.status(),
            UpdateStatus::Ready {
                version: "1.0.1".into(),
                nightly: false,
            }
        );
        updater.quit_and_install();

        assert_eq!(wait_for(&marker), "1.0.1 --after-update\n");
        assert_eq!(fs::read_to_string(&installed).unwrap(), v2);
        assert_eq!(
            recover_interrupted_swap(&update_dir).unwrap(),
            SwapRecovery::NothingPending
        );
    }
}
