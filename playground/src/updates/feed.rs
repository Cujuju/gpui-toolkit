//! Real signed releases built in a temporary folder and served from it. Nothing leaves the machine.
use cujuju_updates::{
    Error, Request, Response, UpdateChannel, UpdatePlatform, WINDOWS_SEED_NAME,
    release::{ReleaseConfig, build_manifest, keygen},
};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Cursor},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
};

pub const APP: &str = "Demo";
pub const REPO: &str = "example/demo-updates";
pub const CONTEXT: &str = "cujuju-playground-update-v1";
pub const ARCH: &str = "x64";
pub const INSTALLED: &str = "1.0.0";
pub const STABLE: &str = "1.1.0";
pub const NIGHTLY: &str = "1.2.0";
/// Every OS shows the Windows flow, which ends in one readable installer command.
pub const PLATFORM: UpdatePlatform = UpdatePlatform::Win32;

const DOWNLOADS: &str = "https://updates.invalid";
const PUBLIC_KEY: &str = "public.pem";
/// Several chunks, yet quick to package in a debug build.
pub const APP_BYTES: usize = 1024 * 1024;
/// Each release changes this much, so most chunks come from the installed copy.
const CHANGED_BYTES: usize = 4 * 1024;
const RANDOM_SEED: u32 = 123_456_789;
const HTTP_OK: u16 = 200;
const HTTP_PARTIAL: u16 = 206;
const HTTP_NOT_FOUND: u16 = 404;

/// A deterministic stand-in for an installer. Releases differ only near the start.
fn installer(version: &str) -> Vec<u8> {
    let mut state = RANDOM_SEED;
    let mut bytes: Vec<u8> = std::iter::repeat_with(|| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as u8
    })
    .take(APP_BYTES)
    .collect();
    let stamp = version.bytes().cycle();
    bytes[..CHANGED_BYTES]
        .iter_mut()
        .zip(stamp)
        .for_each(|(byte, stamp)| *byte ^= stamp);
    bytes
}

/// A folder of this process, removed with the demo.
struct TempFolder(PathBuf);

impl TempFolder {
    fn new() -> io::Result<Self> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let (process, n) = (std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(format!("cujuju-playground-updates-{process}-{n}"));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}
impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The releases, the installed app and the network between them.
pub struct Fixture {
    folder: TempFolder,
    pub public_key: String,
    channel: Mutex<UpdateChannel>,
    /// Flips a byte in every downloaded range.
    pub damage: Arc<AtomicBool>,
    pub downloaded: AtomicU64,
}

impl Fixture {
    pub fn new() -> Result<Self, Error> {
        let folder = TempFolder::new()?;
        let root = &folder.0;
        fs::create_dir(root.join("app"))?;
        fs::write(root.join("app").join(format!("{APP}.exe")), INSTALLED)?;
        // Installers leave a copy of themselves here for the next update to reuse.
        let seed = root.join("app").join(WINDOWS_SEED_NAME);
        fs::write(seed, installer(INSTALLED))?;
        let mut config = ReleaseConfig {
            app_name: APP.into(),
            repo: REPO.into(),
            signature_context: CONTEXT.into(),
            dist: PathBuf::new(),
            public_key_file: root.join(PUBLIC_KEY),
            key_file: root.join("private.pem"),
            version: String::new(),
            archs: vec![(PLATFORM, vec![ARCH.into()])],
            update_source: Box::new(|_, _, version| format!("{APP}-{version}.exe").into()),
            extra_files: Box::new(|_, _| Vec::new()),
            tag_source_commit: false,
        };
        keygen(&config)?;
        for version in [STABLE, NIGHTLY] {
            config.version = version.into();
            config.dist = root.join(version);
            fs::create_dir(&config.dist)?;
            let source = (config.update_source)(PLATFORM, ARCH, version);
            fs::write(config.dist.join(source), installer(version))?;
            let manifest = build_manifest(&config, PLATFORM)?;
            let json = serde_json::to_vec(&manifest).map_err(io::Error::from)?;
            let name = format!("update-{}.json", PLATFORM.as_str());
            fs::write(config.dist.join(name), json)?;
        }
        // The releases are signed. The throwaway key has no further use.
        fs::remove_file(&config.key_file)?;
        Ok(Self {
            public_key: fs::read_to_string(&config.public_key_file)?,
            folder,
            channel: Mutex::new(UpdateChannel::Stable),
            damage: Arc::default(),
            downloaded: AtomicU64::new(0),
        })
    }

    pub fn app_exe(&self) -> PathBuf {
        self.folder.0.join("app").join(format!("{APP}.exe"))
    }
    pub fn update_dir(&self) -> PathBuf {
        self.folder.0.join("updates")
    }
    pub fn channel(&self) -> UpdateChannel {
        *self.channel.lock().unwrap()
    }
    pub fn set_channel(&self, channel: UpdateChannel) {
        *self.channel.lock().unwrap() = channel;
    }

    fn release(&self, version: &str) -> io::Result<Value> {
        let mut assets = Vec::new();
        for file in fs::read_dir(self.folder.0.join(version))? {
            let name = file?.file_name().to_string_lossy().into_owned();
            let url = format!("{DOWNLOADS}/{version}/{name}");
            assets.push(json!({"name": name, "browser_download_url": url}));
        }
        Ok(json!({
            "tag_name": format!("v{version}"),
            "draft": false,
            "prerelease": version == NIGHTLY,
            "assets": assets,
        }))
    }

    /// Answers like GitHub's releases API and downloads.
    pub fn get(&self, request: &Request<'_>) -> io::Result<Response> {
        let Some(asset) = request.url.strip_prefix(DOWNLOADS) else {
            let body = if request.url.ends_with("/latest") {
                self.release(STABLE)?
            } else {
                json!([self.release(NIGHTLY)?, self.release(STABLE)?])
            };
            return Ok(respond(HTTP_OK, None, serde_json::to_vec(&body)?));
        };
        let Ok(body) = fs::read(self.folder.0.join(Path::new(asset.trim_start_matches('/'))))
        else {
            return Ok(respond(HTTP_NOT_FOUND, None, Vec::new()));
        };
        let range = request.headers.iter().find(|(name, _)| *name == "range");
        let Some((start, end)) = range.and_then(|(_, range)| parse_range(range)) else {
            return Ok(respond(HTTP_OK, None, body));
        };
        let total = body.len();
        let Some(part) = body.get(start..=end) else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        let mut part = part.to_vec();
        self.downloaded
            .fetch_add(part.len() as u64, Ordering::Relaxed);
        if self.damage.load(Ordering::Relaxed) {
            part[0] ^= u8::MAX;
        }
        let range = format!("bytes {start}-{end}/{total}");
        Ok(respond(HTTP_PARTIAL, Some(range), part))
    }
}

fn parse_range(range: &str) -> Option<(usize, usize)> {
    let (start, end) = range.strip_prefix("bytes=")?.split_once('-')?;
    Some((start.parse().ok()?, end.parse().ok()?))
}

fn respond(status: u16, content_range: Option<String>, body: Vec<u8>) -> Response {
    Response {
        status,
        content_range,
        body: Box::new(Cursor::new(body)),
    }
}
