//! Finds a channel's update in a GitHub repo's releases.
use crate::{
    Error, Result,
    error::bail,
    manifest::{ASSET_UPLOADED, UpdateFile, UpdatePlatform, parse_manifest},
    signing::SignedFields,
    version::Version,
};
use serde::{Deserialize, de::DeserializeOwned};
use std::{
    collections::HashMap,
    io::{self, Read},
};

/// Releases a nightly check reads (GitHub's default page).
const NIGHTLY_LOOKBACK: usize = 30;
const GITHUB_API: &str = "https://api.github.com";
const GITHUB_HEADERS: [(&str, &str); 2] = [
    ("accept", "application/vnd.github+json"),
    ("cache-control", "no-cache"),
];
pub(crate) const HTTP_OK: u16 = 200;
pub(crate) const HTTP_PARTIAL_CONTENT: u16 = 206;
const HTTP_NOT_FOUND: u16 = 404;
/// Metadata is small. The cap bounds memory for a misbehaving server.
const MAX_METADATA_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateChannel {
    /// The repo's latest full release.
    Stable,
    /// The newest release, prereleases included.
    Nightly,
}

pub struct Request<'a> {
    pub url: &'a str,
    pub headers: &'a [(&'a str, &'a str)],
}

pub struct Response {
    pub status: u16,
    /// The Content-Range header, which proves a server honored a range.
    pub content_range: Option<String>,
    pub body: Box<dyn Read + Send>,
}

/// The app's HTTPS client. It must follow redirects and should use the system's proxy and certificates.
pub trait Transport: Send + Sync {
    fn get(&self, request: &Request<'_>) -> io::Result<Response>;
}

impl<F: Fn(&Request<'_>) -> io::Result<Response> + Send + Sync> Transport for F {
    fn get(&self, request: &Request<'_>) -> io::Result<Response> {
        self(request)
    }
}

impl Response {
    pub(crate) fn bytes(self) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.body
            .take(MAX_METADATA_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_METADATA_BYTES {
            bail!("the update server sent an oversized response");
        }
        Ok(bytes)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Release {
    pub version: Version,
    pub prerelease: bool,
    /// Asset name to download URL.
    pub assets: HashMap<String, String>,
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    state: Option<String>,
    size: Option<u64>,
}

impl GitHubAsset {
    /// False only when GitHub says so.
    fn finished(&self) -> bool {
        self.state.as_deref().is_none_or(|s| s == ASSET_UPLOADED) && self.size != Some(0)
    }
}

impl GitHubRelease {
    /// None for drafts and for tags that name no version.
    fn published(self) -> Option<Release> {
        let version = Version::from_tag(&self.tag_name).filter(|_| !self.draft)?;
        Some(Release {
            version,
            prerelease: self.prerelease,
            assets: self
                .assets
                .into_iter()
                .filter(GitHubAsset::finished)
                .map(|asset| (asset.name, asset.browser_download_url))
                .collect(),
        })
    }
}

#[derive(Clone, Debug)]
pub(crate) struct FoundUpdate {
    pub release: Release,
    pub file: UpdateFile,
    pub url: String,
}

pub(crate) struct Feed<'a> {
    pub transport: &'a dyn Transport,
    pub repo: &'a str,
    pub channel: UpdateChannel,
    pub platform: UpdatePlatform,
    pub arch: &'a str,
    pub public_key: &'a str,
    pub context: &'a str,
}

impl Feed<'_> {
    /// None when the resource does not exist: a repo without releases has no latest one.
    fn json<T: DeserializeOwned>(&self, url: &str) -> Result<Option<T>> {
        let headers = &GITHUB_HEADERS;
        let response = self.transport.get(&Request { url, headers })?;
        match response.status {
            HTTP_NOT_FOUND => Ok(None),
            HTTP_OK => serde_json::from_slice(&response.bytes()?)
                .map(Some)
                .map_err(|error| Error::new(format!("GitHub sent an invalid answer: {error}"))),
            status => bail!("GitHub answered {status} for {url}"),
        }
    }

    fn releases(&self) -> Result<Vec<Release>> {
        let base = format!("{GITHUB_API}/repos/{}/releases", self.repo);
        if self.channel == UpdateChannel::Stable {
            let latest: Option<GitHubRelease> = self.json(&format!("{base}/latest"))?;
            let release = latest.and_then(GitHubRelease::published);
            return Ok(release.into_iter().filter(|r| !r.prerelease).collect());
        }
        let all: Option<Vec<GitHubRelease>> =
            self.json(&format!("{base}?per_page={NIGHTLY_LOOKBACK}"))?;
        Ok(all
            .unwrap_or_default()
            .into_iter()
            .filter_map(GitHubRelease::published)
            .collect())
    }

    /// The newest signed update after `current`, or None when up to date. A bad listing is an error.
    pub fn find(&self, current: &Version) -> Result<Option<FoundUpdate>> {
        let manifest_name = self.platform.manifest_name();
        let mut releases = self.releases()?;
        releases.retain(|r| r.version > *current && r.assets.contains_key(&manifest_name));
        releases.sort_by(|a, b| b.version.cmp(&a.version));
        for release in releases {
            let response = self.transport.get(&Request {
                url: &release.assets[&manifest_name],
                headers: &[],
            })?;
            if response.status != HTTP_OK {
                bail!("GitHub answered {} for {manifest_name}", response.status);
            }
            let manifest = parse_manifest(&response.bytes()?)?;
            let version = release.version.as_str();
            if manifest.version != version || manifest.platform != self.platform {
                bail!(
                    "release {version} carries a manifest for {} {}",
                    manifest.platform.as_str(),
                    manifest.version
                );
            }
            // This release has no build for this arch. An older one may.
            let Some(file) = manifest.files.into_iter().find(|f| f.arch == self.arch) else {
                continue;
            };
            let fields = SignedFields {
                context: self.context,
                version,
                platform: self.platform,
                arch: &file.arch,
                name: &file.name,
                sha512: &file.sha512,
                size: file.size,
            };
            if let Err(problem) = fields.verify(self.public_key, &file.signature) {
                bail!("update {version} was rejected: {problem}");
            }
            let Some(url) = release.assets.get(&file.name).cloned() else {
                bail!(
                    "release {version} lists {} but does not carry it",
                    file.name
                );
            };
            return Ok(Some(FoundUpdate { release, file, url }));
        }
        Ok(None)
    }
}

#[cfg(test)]
#[path = "feed_tests.rs"]
mod tests;
