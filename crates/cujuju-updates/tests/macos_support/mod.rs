//! Helpers for macOS packaged `.app` bundle verification using disposable fixtures.
#![cfg(target_os = "macos")]

pub mod child;

mod release;
use cujuju_updates::Host;
pub use release::{
    LocalReleaseTransport, generate_throwaway_keys, package_release, release_config,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};
use tempfile::TempDir;

// Pass child arguments after libtest's option terminator, selecting only the fixture.
pub const CHILD_ARGS: [&str; 4] = ["--ignored", "--exact", "--", "fixture_entry"];
pub const APP_NAME: &str = "App";
pub const CONTEXT: &str = "cujuju-macos-packaged-test-v1";
pub const REPO: &str = "test/macos-packaged";
pub const ARCH: &str = if cfg!(target_arch = "aarch64") {
    "arm64"
} else {
    "x64"
};
const EXECUTABLE_MODE: u32 = 0o755;
/// 256 KiB payload so content-defined chunking exercises delta reuse across versions.
const PAYLOAD_BYTES: usize = 256 * 1024;
const WAIT_TIMEOUT: Duration = Duration::from_secs(30);
const POLL_INTERVAL: Duration = Duration::from_millis(50);

#[derive(Debug, Serialize, Deserialize)]
pub struct ChildConfig {
    pub dist_dir: PathBuf,
    pub public_key: String,
    pub signature_context: String,
    pub updater_dir: PathBuf,
    pub relaunch_marker: PathBuf,
    pub relaunch_flag: String,
    pub status_marker: PathBuf,
    pub scenario: String,
    pub replacement_bundle: Option<PathBuf>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ChildStatusReport {
    pub exe: PathBuf,
    pub version: String,
    pub identifier: Option<String>,
    pub status: String,
    pub pack_size: u64,
    pub range_bytes_fetched: u64,
    pub staged_codesign_ok: Option<bool>,
    pub tampered_codesign_ok: Option<bool>,
    pub extra_args: Vec<String>,
}

#[derive(Debug)]
pub struct SigningPolicy {
    pub codesign_verify_ok: bool,
    pub codesign_verify_stderr: String,
    pub codesign_details: String,
    pub spctl_ok: bool,
    pub spctl_code: Option<i32>,
    pub spctl_output: String,
}

/// Disposable signed v1.0.0 -> v1.0.1 fixture for LaunchServices scenarios.
pub struct PackagedFixture {
    _dir: TempDir,
    pub root: PathBuf,
    pub id: String,
    pub apps: PathBuf,
    pub installed: PathBuf,
    pub packaged: PathBuf,
    pub dist: PathBuf,
    pub pub_pem: String,
}

impl PackagedFixture {
    pub fn new(tag: &str, apps_folder: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let id = format!("test.cujuju-updates.{tag}.{}", std::process::id());
        let apps = root.join(apps_folder);
        let dist = root.join("dist");
        let keys = root.join("keys");
        for d in [&apps, &dist, &keys] {
            fs::create_dir_all(d).unwrap();
        }
        let (key_file, pub_file, pub_pem) = generate_throwaway_keys(&keys);
        let installed = build_signed_bundle(&apps, "1.0.0", &id);
        let packaged = build_signed_bundle(&dist, "1.0.1", &id);
        package_release(&dist, &key_file, &pub_file, "1.0.1", CONTEXT, None);
        Self {
            _dir: dir,
            root,
            id,
            apps,
            installed,
            packaged,
            dist,
            pub_pem,
        }
    }

    pub fn launch_scenario(
        &self,
        scenario: &str,
        relaunch_flag: &str,
        replacement_bundle: Option<PathBuf>,
    ) -> ChildConfig {
        let config = ChildConfig {
            dist_dir: self.dist.clone(),
            public_key: self.pub_pem.clone(),
            signature_context: CONTEXT.into(),
            updater_dir: self.root.join("updater"),
            relaunch_marker: self.root.join("relaunched.json"),
            relaunch_flag: relaunch_flag.into(),
            status_marker: self.root.join("status.json"),
            scenario: scenario.into(),
            replacement_bundle,
        };
        let config_path = self.root.join("config.json");
        fs::write(&config_path, serde_json::to_vec(&config).unwrap()).unwrap();
        let mut open = Command::new("/usr/bin/open");
        if scenario == "rollback" {
            let mv = self.root.join("mv");
            fs::write(
                &mv,
                r#"#!/bin/sh
case "$1" in
    *.old.*/new)
        if [ -d "${1%/*}/app" ] && [ ! -e "$2" ]; then
            touch "${0%/*}/failed-move"
            exit 1
        fi ;;
esac
exec /bin/mv "$@"
"#,
            )
            .unwrap();
            fs::set_permissions(&mv, fs::Permissions::from_mode(EXECUTABLE_MODE)).unwrap();
            open.arg("--env").arg(format!(
                "PATH={}:/usr/bin:/bin:/usr/sbin:/sbin",
                self.root.display()
            ));
        }
        open_bundle(
            open,
            &self.installed,
            &["--child-run-update", config_path.to_str().unwrap()],
        );
        config
    }
}

fn payload_bytes(version: &str) -> Vec<u8> {
    let mut state: u32 = 0x51a7_2026;
    let mut bytes: Vec<u8> = std::iter::repeat_with(|| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as u8
    })
    .take(PAYLOAD_BYTES)
    .collect();
    let tail = format!("version:{version}\n");
    let start = bytes.len() - tail.len();
    bytes[start..].copy_from_slice(tail.as_bytes());
    bytes
}

/// Builds a disposable Mach-O `.app` bundle by copying the test binary and ad-hoc signing it.
pub fn build_signed_bundle(parent: &Path, version: &str, identifier: &str) -> PathBuf {
    let bundle = parent.join(format!("{APP_NAME}.app"));
    let contents = bundle.join("Contents");
    let macos = contents.join("MacOS");
    let resources = contents.join("Resources");
    fs::create_dir_all(&macos).unwrap();
    fs::create_dir_all(&resources).unwrap();

    let exe_dst = macos.join(APP_NAME);
    fs::copy(std::env::current_exe().unwrap(), &exe_dst).unwrap();
    fs::set_permissions(&exe_dst, fs::Permissions::from_mode(EXECUTABLE_MODE)).unwrap();

    fs::write(resources.join("payload.bin"), payload_bytes(version)).unwrap();
    std::os::unix::fs::symlink("payload.bin", resources.join("current")).unwrap();

    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>{identifier}</string>
<key>CFBundleExecutable</key><string>{APP_NAME}</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>{version}</string>
<key>CFBundleVersion</key><string>{version}</string>
<key>LSBackgroundOnly</key><true/>
</dict></plist>
"#
    );
    fs::write(contents.join("Info.plist"), plist).unwrap();

    {
        let out = Command::new("codesign")
            .args(["--force", "--deep", "--sign", "-"])
            .arg(&bundle)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "codesign failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    bundle
}

pub fn inspect_signing_and_gatekeeper(bundle: &Path) -> SigningPolicy {
    let verify = Command::new("codesign")
        .args(["--verify", "--deep", "--strict", "--verbose=2"])
        .arg(bundle)
        .output()
        .unwrap();
    let details = Command::new("codesign")
        .args(["-dv", "--verbose=2"])
        .arg(bundle)
        .output()
        .unwrap();
    let spctl = Command::new("spctl")
        .args(["--assess", "--type", "exec", "--verbose=4"])
        .arg(bundle)
        .output()
        .unwrap();
    let spctl_output = format!(
        "{}{}",
        String::from_utf8_lossy(&spctl.stdout),
        String::from_utf8_lossy(&spctl.stderr)
    );
    SigningPolicy {
        codesign_verify_ok: verify.status.success(),
        codesign_verify_stderr: String::from_utf8_lossy(&verify.stderr).into_owned(),
        codesign_details: String::from_utf8_lossy(&details.stderr).into_owned(),
        spctl_ok: spctl.status.success(),
        spctl_code: spctl.status.code(),
        spctl_output,
    }
}

pub fn read_bundle_plist_field(bundle: &Path, key: &str) -> Option<String> {
    let value = plist::Value::from_file(bundle.join("Contents/Info.plist")).ok()?;
    value
        .as_dictionary()?
        .get(key)?
        .as_string()
        .map(str::to_owned)
}

pub fn write_report_atomic(path: &Path, report: &ChildStatusReport) {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec(report).unwrap()).unwrap();
    fs::rename(&tmp, path).unwrap();
}

pub fn wait_for_report(path: &Path) -> ChildStatusReport {
    let deadline = Instant::now() + WAIT_TIMEOUT;
    loop {
        if let Ok(bytes) = fs::read(path)
            && let Ok(report) = serde_json::from_slice(&bytes)
        {
            return report;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {}",
            path.display()
        );
        sleep(POLL_INTERVAL);
    }
}

fn open_bundle(mut open: Command, bundle: &Path, args: &[&str]) {
    let out = open
        .arg("-n")
        .arg(bundle)
        .arg("--args")
        .args(CHILD_ARGS)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "open failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

pub fn assert_no_old_dirs(dir: &Path) {
    let leftover: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".old"))
        .collect();
    assert!(leftover.is_empty(), "leftover .old dirs: {leftover:?}");
}

pub fn current_bundle_from_host(host: &Host) -> Option<PathBuf> {
    host.exe.parent()?.parent()?.parent().map(Path::to_path_buf)
}
