//! Helpers for macOS packaged `.app` bundle verification using disposable fixtures.
#![cfg(target_os = "macos")]

pub mod child;

use cujuju_updates::{
    Host, Request, Response, Transport, UpdatePlatform,
    release::{ReleaseConfig, UpdateManifest, build_manifest, keygen},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::HashMap,
    fs,
    io::{self, Cursor},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
    thread::sleep,
    time::{Duration, Instant},
};
use tempfile::TempDir;

pub const APP_NAME: &str = "App";
pub const CONTEXT: &str = "cujuju-macos-packaged-test-v1";
pub const REPO: &str = "test/macos-packaged";
pub const ARCH: &str = if cfg!(target_arch = "aarch64") {
    "arm64"
} else {
    "x64"
};
const BASE_URL: &str = "https://updates.example.test";
const API_URL: &str = "https://api.github.com/repos/test/macos-packaged/releases";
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
        let installed = build_signed_bundle(&apps, "1.0.0", Some(&id), true);
        let packaged = build_signed_bundle(&dist, "1.0.1", Some(&id), true);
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
        open_bundle(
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
pub fn build_signed_bundle(
    parent: &Path,
    version: &str,
    identifier: Option<&str>,
    ad_hoc_sign: bool,
) -> PathBuf {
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

    let id_entry = identifier
        .map(|id| format!("<key>CFBundleIdentifier</key><string>{id}</string>\n"))
        .unwrap_or_default();
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
{id_entry}<key>CFBundleExecutable</key><string>{APP_NAME}</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>{version}</string>
<key>CFBundleVersion</key><string>{version}</string>
<key>LSBackgroundOnly</key><true/>
</dict></plist>
"#
    );
    fs::write(contents.join("Info.plist"), plist).unwrap();

    if ad_hoc_sign {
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

pub fn generate_throwaway_keys(dir: &Path) -> (PathBuf, PathBuf, String) {
    let key_file = dir.join("throwaway-private.pem");
    let pub_file = dir.join("throwaway-public.pem");
    let config = ReleaseConfig {
        app_name: APP_NAME.into(),
        repo: REPO.into(),
        signature_context: CONTEXT.into(),
        dist: dir.into(),
        public_key_file: pub_file.clone(),
        key_file: key_file.clone(),
        version: "1.0.0".into(),
        archs: vec![(UpdatePlatform::Darwin, vec![ARCH.into()])],
        update_source: Box::new(|_, _, _| PathBuf::from(format!("{APP_NAME}.app"))),
        extra_files: Box::new(|_, _| Vec::new()),
        tag_source_commit: false,
    };
    keygen(&config).unwrap();
    let public_pem = fs::read_to_string(&pub_file).unwrap();
    (key_file, pub_file, public_pem)
}

pub fn package_release(
    dist: &Path,
    key_file: &Path,
    pub_file: &Path,
    version: &str,
    signature_context: &str,
    manifest_override: Option<fn(&mut UpdateManifest)>,
) -> u64 {
    let config = ReleaseConfig {
        app_name: APP_NAME.into(),
        repo: REPO.into(),
        signature_context: signature_context.into(),
        dist: dist.into(),
        public_key_file: pub_file.into(),
        key_file: key_file.into(),
        version: version.into(),
        archs: vec![(UpdatePlatform::Darwin, vec![ARCH.into()])],
        update_source: Box::new(|_, _, _| PathBuf::from(format!("{APP_NAME}.app"))),
        extra_files: Box::new(|_, _| Vec::new()),
        tag_source_commit: false,
    };
    let mut manifest = build_manifest(&config, UpdatePlatform::Darwin).unwrap();
    if let Some(mutate) = manifest_override {
        mutate(&mut manifest);
    }
    let manifest_name = "update-darwin.json";
    let index_name = manifest.files[0].name.clone();
    let pack_name = format!("update-darwin-{ARCH}.pack");
    fs::write(
        dist.join(manifest_name),
        serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();
    let release = json!({
        "tag_name": format!("v{version}"),
        "draft": false,
        "prerelease": false,
        "assets": [
            { "name": manifest_name, "browser_download_url": format!("{BASE_URL}/{version}/{manifest_name}") },
            { "name": index_name, "browser_download_url": format!("{BASE_URL}/{version}/{index_name}") },
            { "name": pack_name, "browser_download_url": format!("{BASE_URL}/{version}/{pack_name}") },
        ],
    });
    fs::write(
        dist.join("latest-release.json"),
        serde_json::to_vec(&release).unwrap(),
    )
    .unwrap();
    fs::metadata(dist.join(&pack_name)).unwrap().len()
}

pub struct LocalReleaseTransport {
    routes: HashMap<String, PathBuf>,
    pub range_bytes_fetched: AtomicU64,
}

impl LocalReleaseTransport {
    pub fn from_dist(dist: &Path) -> Self {
        let release: serde_json::Value =
            serde_json::from_slice(&fs::read(dist.join("latest-release.json")).unwrap()).unwrap();
        let mut routes = HashMap::new();
        routes.insert(
            format!("{API_URL}/latest"),
            dist.join("latest-release.json"),
        );
        for asset in release["assets"].as_array().unwrap() {
            let name = asset["name"].as_str().unwrap();
            let url = asset["browser_download_url"].as_str().unwrap();
            routes.insert(url.into(), dist.join(name));
        }
        Self {
            routes,
            range_bytes_fetched: AtomicU64::new(0),
        }
    }
}

impl Transport for LocalReleaseTransport {
    fn get(&self, request: &Request<'_>) -> io::Result<Response> {
        let Some(path) = self.routes.get(request.url) else {
            return Ok(Response {
                status: 404,
                content_range: None,
                body: Box::new(Cursor::new(Vec::new())),
            });
        };
        let bytes = fs::read(path)?;
        if let Some((_, value)) = request.headers.iter().find(|(k, _)| *k == "range") {
            let (start, end) = value
                .strip_prefix("bytes=")
                .and_then(|s| s.split_once('-'))
                .unwrap();
            let (start, end): (usize, usize) = (start.parse().unwrap(), end.parse().unwrap());
            let slice = bytes[start..=end].to_vec();
            self.range_bytes_fetched
                .fetch_add(slice.len() as u64, Ordering::Relaxed);
            return Ok(Response {
                status: 206,
                content_range: Some(format!("bytes {start}-{end}/{}", bytes.len())),
                body: Box::new(Cursor::new(slice)),
            });
        }
        Ok(Response {
            status: 200,
            content_range: None,
            body: Box::new(Cursor::new(bytes)),
        })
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

pub fn open_bundle(bundle: &Path, args: &[&str]) {
    let out = Command::new("open")
        .arg("-n")
        .arg(bundle)
        .arg("--args")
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
