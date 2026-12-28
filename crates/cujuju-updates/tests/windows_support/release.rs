//! Local release signing and byte-range transport for Windows NSIS verification.
use super::{APP_NAME, ARCH, CONTEXT, REPO};
use cujuju_updates::{
    Request, Response, Transport, UpdatePlatform,
    release::{ReleaseConfig, build_manifest, keygen},
};
use serde_json::json;
use std::{
    collections::HashMap,
    fs,
    io::{self, Cursor},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const BASE_URL: &str = "https://updates.example.test";
const API_URL: &str = "https://api.github.com/repos/test/windows-nsis/releases";

pub fn generate_throwaway_keys(dir: &Path) -> (PathBuf, PathBuf, String) {
    let key_file = dir.join("throwaway-private.pem");
    let pub_file = dir.join("throwaway-public.pem");
    let config = release_config(dir, &key_file, &pub_file, "1.0.0", "placeholder.exe");
    keygen(&config).unwrap();
    let public_pem = fs::read_to_string(&pub_file).unwrap();
    (key_file, pub_file, public_pem)
}

fn release_config(
    dist: &Path,
    key_file: &Path,
    pub_file: &Path,
    version: &str,
    installer_name: &str,
) -> ReleaseConfig {
    let name = installer_name.to_owned();
    ReleaseConfig {
        app_name: APP_NAME.into(),
        repo: REPO.into(),
        signature_context: CONTEXT.into(),
        dist: dist.into(),
        public_key_file: pub_file.into(),
        key_file: key_file.into(),
        version: version.into(),
        archs: vec![(UpdatePlatform::Win32, vec![ARCH.into()])],
        update_source: Box::new(move |_, _, _| PathBuf::from(&name)),
        extra_files: Box::new(|_, _| Vec::new()),
        tag_source_commit: false,
    }
}

/// Signs and indexes a real Windows NSIS `.exe` in `dist` using `cujuju_updates::release`.
pub fn package_win32_release(
    dist: &Path,
    key_file: &Path,
    pub_file: &Path,
    version: &str,
    installer_name: &str,
) {
    let config = release_config(dist, key_file, pub_file, version, installer_name);
    let manifest = build_manifest(&config, UpdatePlatform::Win32).unwrap();
    let manifest_name = "update-win32.json";
    let index_name = manifest.files[0].name.clone();
    fs::write(
        dist.join(manifest_name),
        serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();
    let release = json!({
        "tag_name": format!("v{}", manifest.version),
        "draft": false,
        "prerelease": false,
        "assets": [
            { "name": manifest_name, "browser_download_url": format!("{BASE_URL}/{version}/{manifest_name}") },
            { "name": index_name, "browser_download_url": format!("{BASE_URL}/{version}/{index_name}") },
            { "name": installer_name, "browser_download_url": format!("{BASE_URL}/{version}/{installer_name}") },
        ],
    });
    fs::write(
        dist.join("latest-release.json"),
        serde_json::to_vec(&release).unwrap(),
    )
    .unwrap();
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
