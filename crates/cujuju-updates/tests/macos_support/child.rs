//! Child-process entrypoints run inside disposable macOS `.app` bundles.
#![cfg(target_os = "macos")]

use super::{
    APP_NAME, ARCH, CONTEXT, ChildConfig, ChildStatusReport, LocalReleaseTransport, REPO,
    current_bundle_from_host, generate_throwaway_keys, inspect_signing_and_gatekeeper,
    read_bundle_plist_field, write_report_atomic,
};
use cujuju_updates::{Host, SystemLauncher, UpdateChannel, UpdateStatus, Updater, UpdaterOptions};
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering},
};

pub fn format_status(status: &UpdateStatus) -> String {
    match status {
        UpdateStatus::Idle => "Idle".into(),
        UpdateStatus::Unavailable { reason } => format!("Unavailable:{reason}"),
        UpdateStatus::Ready { version, .. } => format!("Ready:{version}"),
        UpdateStatus::Error { message } => format!("Error:{message}"),
        other => format!("{other:?}"),
    }
}

pub fn make_updater(
    host: Host,
    version: &str,
    public_key: &str,
    signature_context: &str,
    dir: PathBuf,
    relaunch_args: Vec<OsString>,
    transport: Arc<LocalReleaseTransport>,
) -> Updater {
    Updater::new(UpdaterOptions {
        app_name: APP_NAME.into(),
        version: version.into(),
        packaged: true,
        repo: REPO.into(),
        public_key: public_key.into(),
        signature_context: signature_context.into(),
        dir,
        channel: Box::new(|| UpdateChannel::Stable),
        auto_download: Box::new(|| false),
        install_on_quit: Box::new(|| false),
        relaunch_args,
        quit: Box::new(|| {}),
        transport,
        launcher: Arc::new(SystemLauncher),
        host,
    })
}

/// Runs inside the relaunched `.app` bundle: verifies its own running identity and reports it.
pub fn run_report(args: &[String]) {
    let marker = Path::new(&args[0]);
    let extra_args = args[1..].to_vec();
    let host = Host::current().unwrap();
    let bundle = current_bundle_from_host(&host).unwrap();
    let version = read_bundle_plist_field(&bundle, "CFBundleShortVersionString")
        .unwrap_or_else(|| "unknown".into());
    let identifier = read_bundle_plist_field(&bundle, "CFBundleIdentifier");

    let tmp = tempfile::tempdir().unwrap();
    let (_, _, pub_pem) = generate_throwaway_keys(tmp.path());
    let dist = tmp.path().join("dist");
    fs::create_dir_all(&dist).unwrap();
    fs::write(dist.join("latest-release.json"), br#"{"assets":[]}"#).unwrap();
    let updater = make_updater(
        host.clone(),
        &version,
        &pub_pem,
        CONTEXT,
        tmp.path().join("updater"),
        Vec::new(),
        Arc::new(LocalReleaseTransport::from_dist(&dist)),
    );
    write_report_atomic(
        marker,
        &ChildStatusReport {
            exe: host.exe,
            version,
            identifier,
            status: format_status(&updater.status()),
            pack_size: 0,
            range_bytes_fetched: 0,
            staged_codesign_ok: None,
            tampered_codesign_ok: None,
            extra_args,
        },
    );
}

/// Runs inside a probe binary to verify `Host::current()` + `Updater::new` refusal paths.
pub fn run_probe_status(args: &[String]) {
    let marker = Path::new(&args[0]);
    let host = Host::current().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let (_, _, pub_pem) = generate_throwaway_keys(tmp.path());
    let dist = tmp.path().join("dist");
    fs::create_dir_all(&dist).unwrap();
    fs::write(dist.join("latest-release.json"), br#"{"assets":[]}"#).unwrap();
    let updater = make_updater(
        host.clone(),
        "1.0.0",
        &pub_pem,
        CONTEXT,
        tmp.path().join("updater"),
        Vec::new(),
        Arc::new(LocalReleaseTransport::from_dist(&dist)),
    );
    write_report_atomic(
        marker,
        &ChildStatusReport {
            exe: host.exe,
            version: "1.0.0".into(),
            identifier: None,
            status: format_status(&updater.status()),
            pack_size: 0,
            range_bytes_fetched: 0,
            staged_codesign_ok: None,
            tampered_codesign_ok: None,
            extra_args: Vec::new(),
        },
    );
}

/// Runs inside the installed v1.0.0 `.app` bundle: checks, downloads, verifies and applies.
pub fn run_update(config_path: &str) {
    let config: ChildConfig = serde_json::from_slice(&fs::read(config_path).unwrap()).unwrap();
    let host = Host::current().unwrap();
    let bundle = current_bundle_from_host(&host).unwrap();
    let version = read_bundle_plist_field(&bundle, "CFBundleShortVersionString").unwrap();
    let identifier = read_bundle_plist_field(&bundle, "CFBundleIdentifier");
    let pack_name = format!("update-darwin-{ARCH}.pack");
    let pack_size = fs::metadata(config.dist_dir.join(pack_name)).unwrap().len();
    let transport = Arc::new(LocalReleaseTransport::from_dist(&config.dist_dir));
    let relaunch_args: Vec<OsString> = vec![
        "--child-report".into(),
        config.relaunch_marker.clone().into(),
        config.relaunch_flag.clone().into(),
    ];
    let updater = make_updater(
        host.clone(),
        &version,
        &config.public_key,
        &config.signature_context,
        config.updater_dir.clone(),
        relaunch_args,
        transport.clone(),
    );
    assert_eq!(updater.status(), UpdateStatus::Idle);
    updater.check();
    assert!(matches!(updater.status(), UpdateStatus::Available { .. }));
    updater.download();
    assert_eq!(
        updater.status(),
        UpdateStatus::Ready {
            version: "1.0.1".into(),
            nightly: false,
        }
    );
    let staged_bundle = config
        .updater_dir
        .join("staged")
        .join(format!("{APP_NAME}.app"));
    let staged_policy = inspect_signing_and_gatekeeper(&staged_bundle);
    let mut tampered_codesign_ok = None;

    match config.scenario.as_str() {
        "update" => {
            updater.install_on_quit(true);
            updater.handle_quit();
        }
        "rollback_missing_staged" => {
            updater.install_on_quit(true);
            updater.handle_quit();
            fs::remove_dir_all(&staged_bundle).unwrap();
        }
        "tamper_staged" => {
            let plist = staged_bundle.join("Contents/Info.plist");
            let text = fs::read_to_string(&plist).unwrap();
            fs::write(&plist, text.replace("1.0.1", "1.0.9")).unwrap();
            tampered_codesign_ok =
                Some(inspect_signing_and_gatekeeper(&staged_bundle).codesign_verify_ok);
            updater.install_on_quit(true);
            updater.handle_quit();
        }
        "replace_running" => {
            let replacement = config.replacement_bundle.as_ref().unwrap();
            fs::remove_dir_all(&bundle).unwrap();
            fs::rename(replacement, &bundle).unwrap();
            updater.install_on_quit(true);
            updater.handle_quit();
        }
        other => panic!("unknown scenario: {other}"),
    }

    write_report_atomic(
        &config.status_marker,
        &ChildStatusReport {
            exe: host.exe,
            version,
            identifier,
            status: format_status(&updater.status()),
            pack_size,
            range_bytes_fetched: transport.range_bytes_fetched.load(Ordering::Relaxed),
            staged_codesign_ok: Some(staged_policy.codesign_verify_ok),
            tampered_codesign_ok,
            extra_args: Vec::new(),
        },
    );
}
