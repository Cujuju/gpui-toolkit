//! Disposable releases served from memory. Keys are generated per test process.
use crate::{
    Request, Response, UpdateChannel, UpdatePlatform,
    chunker::chunk_reader,
    hash,
    index::{IndexChunk, IndexEntry, UpdateIndex, compress},
    manifest::{UpdateFile, UpdateManifest},
    signing::{SignedFields, generate_key_pair, parse_private_key},
};
use serde_json::json;
use std::{
    collections::HashMap,
    io::{self, Cursor},
    sync::{LazyLock, Mutex},
};

pub const CONTEXT: &str = "test-app-update-v1";
pub const REPO: &str = "me/app-updates";
const BASE: &str = "https://example.test";
const API: &str = "https://api.github.com/repos/me/app-updates/releases";
static KEYS: LazyLock<(String, String)> = LazyLock::new(|| generate_key_pair().unwrap());

pub fn public_pem() -> &'static str {
    &KEYS.1
}

/// The xorshift stream the upstream sync tests use: 4 MiB without repeats.
pub fn pseudo_random_bytes() -> Vec<u8> {
    const BYTES: usize = 4 * 1024 * 1024;
    const SEED: u32 = 123_456_789;
    let mut state = SEED;
    std::iter::repeat_with(|| {
        state ^= state << 13;
        // JavaScript's `state << 13` and `>>> 17` act on the same 32 bits.
        state ^= state >> 17;
        state ^= state << 5;
        state as u8
    })
    .take(BYTES)
    .collect()
}

#[derive(Clone)]
pub struct FakeRelease {
    pub version: &'static str,
    pub prerelease: bool,
    pub draft: bool,
    pub context: &'static str,
    pub builds: Vec<(UpdatePlatform, &'static str, Vec<u8>)>,
}

impl FakeRelease {
    pub fn stable(version: &'static str, bytes: &str) -> Self {
        Self {
            version,
            prerelease: false,
            draft: false,
            context: CONTEXT,
            builds: vec![(UpdatePlatform::Win32, "x64", bytes.into())],
        }
    }
    pub fn nightly(version: &'static str, bytes: &str) -> Self {
        Self {
            prerelease: true,
            ..Self::stable(version, bytes)
        }
    }
}

/// An XML plist with `body` in its top-level dictionary.
pub fn plist_with(body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>{body}</dict></plist>
"#
    )
}

pub fn version_entry(version: &str) -> String {
    format!("<key>CFBundleShortVersionString</key>\n<string>{version}</string>")
}

/// A bundle's Info.plist.
pub fn plist(version: &str) -> String {
    let executable = "<key>CFBundleExecutable</key><string>App</string>";
    plist_with(&(version_entry(version) + executable))
}

pub fn pack_name(version: &str) -> String {
    format!("App-{version}-win32-x64.exe")
}

/// The releases API, manifests, indexes and packs of `releases`, oldest first.
pub struct FakeGitHub {
    bodies: HashMap<String, Vec<u8>>,
    pub urls: Mutex<Vec<String>>,
}

fn single_file_index(name: &str, bytes: &[u8]) -> UpdateIndex {
    let mut index = UpdateIndex::new(name.into());
    chunk_reader(bytes, |chunk, _| {
        index.chunks.push(IndexChunk {
            hash: chunk.hash,
            offset: chunk.offset,
            size: chunk.length,
            length: chunk.length,
            compressed: false,
        });
        Ok(())
    })
    .unwrap();
    index.entries.push(IndexEntry::File {
        path: name.into(),
        mode: 0o755,
        size: bytes.len() as u64,
        sha512: hash::sha512(bytes),
        chunks: (0..index.chunks.len()).collect(),
    });
    index
}

impl FakeGitHub {
    pub fn new(releases: &[FakeRelease]) -> Self {
        let key = parse_private_key(&KEYS.0).unwrap();
        let mut bodies = HashMap::new();
        let mut api = Vec::new();
        for release in releases.iter().rev() {
            let version = release.version;
            let mut assets = Vec::new();
            let mut manifests: HashMap<UpdatePlatform, UpdateManifest> = HashMap::new();
            let mut serve = |name: &str, body: Vec<u8>| {
                let url = format!("{BASE}/{version}/{name}");
                assets.push(json!({"name": name, "browser_download_url": url}));
                bodies.insert(url, body);
            };
            for (platform, arch, bytes) in &release.builds {
                let pack = format!("App-{version}-{}-{arch}.exe", platform.as_str());
                let index = single_file_index(&pack, bytes);
                let index = compress(&serde_json::to_vec(&index).unwrap()).unwrap();
                let name = platform.index_name(arch);
                let (sha512, size) = (hash::sha512(&index), index.len() as u64);
                let fields = SignedFields {
                    context: release.context,
                    version,
                    platform: *platform,
                    arch,
                    name: &name,
                    sha512: &sha512,
                    size,
                };
                let file = UpdateFile {
                    arch: (*arch).into(),
                    signature: fields.sign(&key),
                    name: name.clone(),
                    sha512,
                    size,
                };
                let manifest = manifests.entry(*platform).or_insert(UpdateManifest {
                    version: version.into(),
                    platform: *platform,
                    files: Vec::new(),
                });
                manifest.files.push(file);
                serve(&pack, bytes.clone());
                serve(&name, index);
            }
            for (platform, manifest) in manifests {
                let json = serde_json::to_vec(&manifest).unwrap();
                serve(&platform.manifest_name(), json);
            }
            api.push(json!({
                "tag_name": format!("v{version}"),
                "draft": release.draft,
                "prerelease": release.prerelease,
                "assets": assets,
            }));
        }
        let latest = api
            .iter()
            .find(|r| r["prerelease"] == false && r["draft"] == false);
        if let Some(latest) = latest {
            let latest = serde_json::to_vec(latest).unwrap();
            bodies.insert(format!("{API}/latest"), latest);
        }
        let list = serde_json::to_vec(&api).unwrap();
        bodies.insert(format!("{API}?per_page=30"), list);
        Self {
            bodies,
            urls: Mutex::default(),
        }
    }

    pub fn get(&self, request: &Request<'_>) -> io::Result<Response> {
        self.urls.lock().unwrap().push(request.url.into());
        Ok(match self.bodies.get(request.url) {
            Some(body) => respond(body, request),
            None => response(404, None, Vec::new()),
        })
    }
}

pub fn response(status: u16, content_range: Option<String>, body: Vec<u8>) -> Response {
    Response {
        status,
        content_range,
        body: Box::new(Cursor::new(body)),
    }
}

/// Serves `body`, honoring a single range.
pub fn respond(body: &[u8], request: &Request<'_>) -> Response {
    let range = request.headers.iter().find(|(name, _)| *name == "range");
    let Some((_, range)) = range else {
        return response(200, None, body.into());
    };
    let (start, end) = range
        .strip_prefix("bytes=")
        .and_then(|range| range.split_once('-'))
        .unwrap();
    let (start, end): (usize, usize) = (start.parse().unwrap(), end.parse().unwrap());
    let content_range = format!("bytes {start}-{end}/{}", body.len());
    response(206, Some(content_range), body[start..=end].into())
}

pub const STABLE: UpdateChannel = UpdateChannel::Stable;
pub const NIGHTLY: UpdateChannel = UpdateChannel::Nightly;
