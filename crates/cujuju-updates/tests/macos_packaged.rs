//! Packaged macOS verification: signed Mach-O `.app` bundles, LaunchServices relaunch,
//! rollback, running application identity, translocation refusal and Gatekeeper policy.

#![cfg(target_os = "macos")]
mod macos_support;

use macos_support::CHILD_ARGS;

#[test]
#[ignore = "entry point for the disposable executable"]
fn fixture_entry() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() <= CHILD_ARGS.len() || !args.starts_with(&CHILD_ARGS.map(String::from)) {
        return;
    }
    let args = &args[CHILD_ARGS.len()..];
    match args[0].as_str() {
        "--child-report" => macos_support::child::run_report(&args[1..], false),
        "--child-probe-status" => macos_support::child::run_report(&args[1..], true),
        "--child-run-update" => macos_support::child::run_update(&args[1]),
        other => panic!("unknown fixture mode {other}"),
    }
}

use cujuju_updates::{
    Host, UpdatePlatform, UpdateStatus,
    release::{ReleaseConfig, build_manifest},
};
use macos_support::{
    APP_NAME, ARCH, CONTEXT, LocalReleaseTransport, PackagedFixture, assert_no_old_dirs,
    build_signed_bundle, child::make_updater, generate_throwaway_keys,
    inspect_signing_and_gatekeeper, package_release, read_bundle_plist_field, release_config,
    wait_for_report,
};
use std::{fs, os::unix::fs::PermissionsExt, process::Command, sync::Arc};

#[test]
#[ignore = "requires a macOS desktop and Gatekeeper assessment"]
fn test_signed_bundle_update_relaunch_and_gatekeeper_policy() {
    let fixture = PackagedFixture::new("update", "Owner's Applications");
    for bundle in [&fixture.installed, &fixture.packaged] {
        let policy = inspect_signing_and_gatekeeper(bundle);
        assert!(
            policy.codesign_verify_ok,
            "{}",
            policy.codesign_verify_stderr
        );
        assert!(policy.codesign_details.contains("Signature=adhoc"));
        assert!(!policy.spctl_ok, "ad-hoc bundle must not pass Gatekeeper");
        assert_eq!(policy.spctl_code, Some(3), "spctl: {}", policy.spctl_output);
    }

    let config = fixture.launch_scenario("update", "--user-data-dir=owner's profile", None);
    let pre_quit = wait_for_report(&config.status_marker);
    assert_eq!(pre_quit.version, "1.0.0");
    assert_eq!(pre_quit.identifier.as_deref(), Some(fixture.id.as_str()));
    assert_eq!(pre_quit.staged_codesign_ok, Some(true));
    assert!(
        (1..pre_quit.pack_size).contains(&pre_quit.range_bytes_fetched),
        "delta sync should reuse v1.0.0 chunks: fetched {} of {}",
        pre_quit.range_bytes_fetched,
        pre_quit.pack_size
    );

    let relaunched = wait_for_report(&config.relaunch_marker);
    assert_eq!(relaunched.version, "1.0.1");
    assert_eq!(relaunched.identifier.as_deref(), Some(fixture.id.as_str()));
    assert_eq!(
        relaunched.exe,
        fixture.installed.join("Contents/MacOS").join(APP_NAME)
    );
    assert_eq!(relaunched.status, "Idle");
    assert_eq!(
        relaunched.extra_args,
        vec!["--user-data-dir=owner's profile"]
    );
    assert_no_old_dirs(&fixture.apps);

    let swapped = inspect_signing_and_gatekeeper(&fixture.installed);
    assert!(
        swapped.codesign_verify_ok,
        "{}",
        swapped.codesign_verify_stderr
    );
    assert!(
        swapped
            .codesign_details
            .contains(&format!("Identifier={}", fixture.id))
    );
    assert!(swapped.codesign_details.contains("Signature=adhoc"));
    assert!(
        !swapped.spctl_ok,
        "ad-hoc swapped bundle must be rejected by Gatekeeper"
    );
    assert_eq!(swapped.spctl_code, Some(3));
    println!(
        "  [ok] signed update 1.0.0 -> 1.0.1 (delta {}/{} bytes), LaunchServices relaunch, codesign valid, spctl exit=3 (ad-hoc rejected by Gatekeeper)",
        pre_quit.range_bytes_fetched, pre_quit.pack_size
    );
}

#[test]
#[ignore = "requires a macOS desktop and Gatekeeper assessment"]
fn test_signed_bundle_rollback_and_relaunch() {
    for scenario in ["missing", "rollback"] {
        let fixture = PackagedFixture::new(scenario, "Applications");
        let config = fixture.launch_scenario(scenario, "--after-rollback", None);
        assert_eq!(
            wait_for_report(&config.status_marker).staged_codesign_ok,
            Some(true)
        );
        let relaunched = wait_for_report(&config.relaunch_marker);
        assert_eq!(relaunched.version, "1.0.0");
        assert_eq!(relaunched.identifier.as_deref(), Some(fixture.id.as_str()));
        assert_eq!(relaunched.extra_args, vec!["--after-rollback"]);
        assert_no_old_dirs(&fixture.apps);
        assert!(inspect_signing_and_gatekeeper(&fixture.installed).codesign_verify_ok);
        assert_eq!(
            fixture.root.join("failed-move").exists(),
            scenario == "rollback"
        );
        println!("{scenario} relaunched original signed 1.0.0");
    }
}

#[test]
#[ignore = "requires a macOS desktop and Gatekeeper assessment"]
fn test_tampered_staged_bundle_refused() {
    let fixture = PackagedFixture::new("tamper", "Applications");
    let config = fixture.launch_scenario("tamper_staged", "--never", None);
    let report = wait_for_report(&config.status_marker);
    assert_eq!(report.tampered_codesign_ok, Some(false));
    assert!(
        report.status.contains("signed index"),
        "got: {}",
        report.status
    );
    assert!(!config.relaunch_marker.exists());
    assert_eq!(
        read_bundle_plist_field(&fixture.installed, "CFBundleShortVersionString").as_deref(),
        Some("1.0.0")
    );
    println!("  [ok] tampered staged bundle fails codesign and signed-index recheck before swap");
}

#[test]
#[ignore = "requires a macOS desktop and Gatekeeper assessment"]
fn test_running_app_replaced_on_disk_refused() {
    let fixture = PackagedFixture::new("replaced", "Applications");
    let manual = fixture.root.join("manual");
    fs::create_dir_all(&manual).unwrap();
    let replacement = build_signed_bundle(&manual, "1.5.0", &fixture.id);
    let config = fixture.launch_scenario("replace_running", "--never", Some(replacement));
    let report = wait_for_report(&config.status_marker);
    assert!(
        report.status.contains("changed while"),
        "got: {}",
        report.status
    );
    assert!(!config.relaunch_marker.exists());
    assert_eq!(
        read_bundle_plist_field(&fixture.installed, "CFBundleShortVersionString").as_deref(),
        Some("1.5.0")
    );
    assert!(inspect_signing_and_gatekeeper(&fixture.installed).codesign_verify_ok);
    println!(
        "  [ok] manual reinstall while running is preserved; swap refused by running-app identity check"
    );
}

#[test]
#[ignore = "requires a macOS desktop and Gatekeeper assessment"]
fn test_rejected_manifest_signature_version_and_identity() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let id = format!("test.cujuju-updates.reject.{}", std::process::id());
    let apps = root.join("Applications");
    let keys = root.join("keys");
    for d in [&apps, &keys] {
        fs::create_dir_all(d).unwrap();
    }
    let (key_file, pub_file, pub_pem) = generate_throwaway_keys(&keys);
    let installed = build_signed_bundle(&apps, "1.0.0", &id);
    let host = Host {
        platform: Some(UpdatePlatform::Darwin),
        arch: ARCH.into(),
        exe: installed.join("Contents/MacOS").join(APP_NAME),
        appimage: None,
    };

    // 1. Release packaging refuses a signed bundle whose plist version mismatches config.version.
    let mismatch_dist = root.join("dist-mismatch");
    fs::create_dir_all(&mismatch_dist).unwrap();
    build_signed_bundle(&mismatch_dist, "1.0.1", &id);
    let err = build_manifest(
        &ReleaseConfig {
            public_key_file: pub_file.clone(),
            key_file: key_file.clone(),
            version: "1.0.2".into(),
            ..release_config(&mismatch_dist)
        },
        UpdatePlatform::Darwin,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("is not version 1.0.2"), "{err}");

    // 2. Wrong signature context rejected at check.
    let bad_sig_dist = root.join("dist-bad-sig");
    fs::create_dir_all(&bad_sig_dist).unwrap();
    build_signed_bundle(&bad_sig_dist, "1.0.1", &id);
    package_release(
        &bad_sig_dist,
        &key_file,
        &pub_file,
        "1.0.1",
        "other-context",
        None,
    );
    let updater = make_updater(
        host.clone(),
        "1.0.0",
        &pub_pem,
        CONTEXT,
        root.join("up-bad-sig"),
        Vec::new(),
        Arc::new(LocalReleaseTransport::from_dist(&bad_sig_dist)),
    );
    updater.check();
    assert!(
        matches!(updater.status(), UpdateStatus::Error { ref message } if message.contains("signature is not valid")),
        "{:?}",
        updater.status()
    );

    // 3. Mismatched CFBundleIdentifier rejected at stage.
    let bad_id_dist = root.join("dist-bad-id");
    fs::create_dir_all(&bad_id_dist).unwrap();
    build_signed_bundle(&bad_id_dist, "1.0.1", "test.cujuju-updates.different");
    package_release(&bad_id_dist, &key_file, &pub_file, "1.0.1", CONTEXT, None);
    let updater = make_updater(
        host.clone(),
        "1.0.0",
        &pub_pem,
        CONTEXT,
        root.join("up-bad-id"),
        Vec::new(),
        Arc::new(LocalReleaseTransport::from_dist(&bad_id_dist)),
    );
    updater.check();
    updater.download();
    assert!(
        matches!(updater.status(), UpdateStatus::Error { ref message } if message.contains("another bundle identifier")),
        "{:?}",
        updater.status()
    );

    // 4. Tampered manifest version rejected at check by Ed25519 signature verification.
    let bad_ver_dist = root.join("dist-bad-ver");
    fs::create_dir_all(&bad_ver_dist).unwrap();
    build_signed_bundle(&bad_ver_dist, "1.0.1", &id);
    package_release(
        &bad_ver_dist,
        &key_file,
        &pub_file,
        "1.0.1",
        CONTEXT,
        Some(|m| {
            m.version = "1.0.2".into();
        }),
    );
    let updater = make_updater(
        host,
        "1.0.0",
        &pub_pem,
        CONTEXT,
        root.join("up-bad-ver"),
        Vec::new(),
        Arc::new(LocalReleaseTransport::from_dist(&bad_ver_dist)),
    );
    updater.check();
    assert!(
        matches!(updater.status(), UpdateStatus::Error { ref message } if message.contains("signature is not valid")),
        "{:?}",
        updater.status()
    );
    println!(
        "  [ok] rejected bundle version mismatch, wrong signature context, wrong CFBundleIdentifier, and manifest tamper"
    );
}

#[test]
#[ignore = "requires a macOS desktop and Gatekeeper assessment"]
fn test_translocation_unwritable_and_unbundled_refusals() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let id = format!("test.cujuju-updates.refuse.{}", std::process::id());

    let translocated_dir = root.join("AppTranslocation/UUID-TEST/d");
    fs::create_dir_all(&translocated_dir).unwrap();
    let translocated_app = build_signed_bundle(&translocated_dir, "1.0.0", &id);
    let marker = root.join("translocated.json");
    let out = Command::new(translocated_app.join("Contents/MacOS").join(APP_NAME))
        .args(CHILD_ARGS)
        .args(["--child-probe-status", marker.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report = wait_for_report(&marker);
    assert!(report.exe.to_string_lossy().contains("/AppTranslocation/"));
    assert!(
        report.status.contains("Applications folder") && report.status.contains("read-only copy"),
        "got: {}",
        report.status
    );

    let ro_dir = root.join("ReadOnlyApps");
    fs::create_dir_all(&ro_dir).unwrap();
    let ro_app = build_signed_bundle(&ro_dir, "1.0.0", &id);
    fs::set_permissions(&ro_dir, fs::Permissions::from_mode(0o555)).unwrap();
    let ro_marker = root.join("readonly.json");
    let out = Command::new(ro_app.join("Contents/MacOS").join(APP_NAME))
        .args(CHILD_ARGS)
        .args(["--child-probe-status", ro_marker.to_str().unwrap()])
        .output();
    fs::set_permissions(&ro_dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(out.unwrap().status.success());
    let report = wait_for_report(&ro_marker);
    assert!(
        report.status.contains("can't write to"),
        "got: {}",
        report.status
    );

    let loose_marker = root.join("unbundled.json");
    let out = Command::new(std::env::current_exe().unwrap())
        .args(CHILD_ARGS)
        .args(["--child-probe-status", loose_marker.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(out.status.success());
    let report = wait_for_report(&loose_marker);
    assert!(
        report.status.contains("app bundle"),
        "got: {}",
        report.status
    );
    println!(
        "  [ok] simulated translocation path, read-only parent, and unbundled refusals verified from live Host::current()"
    );
}
