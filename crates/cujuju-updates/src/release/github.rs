//! Releases as `gh` reports them.
use crate::{Error, Result, UpdatePlatform, error::bail, manifest::ASSET_UPLOADED};
use cujuju_core::process::{CommandError, CommandRunner};
use serde::Deserialize;

/// What gh prints when a release does not exist. Any other failure is a real one.
const RELEASE_NOT_FOUND: &str = "release not found";
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ReleaseView {
    pub is_draft: bool,
    pub is_prerelease: bool,
    pub tag_name: String,
    assets: Vec<Asset>,
}
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub(super) struct Asset {
    name: String,
    state: String,
    pub size: u64,
    digest: Option<String>,
}

impl Asset {
    pub fn finished(&self) -> bool {
        self.state == ASSET_UPLOADED && self.size > 0
    }
    pub fn holds(&self, digest: &str) -> bool {
        self.finished() && self.digest.as_deref() == Some(digest)
    }
}

impl ReleaseView {
    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|asset| asset.name == name)
    }
    /// The manifest goes last, so a finished one means a finished platform.
    pub fn completed(&self, platform: UpdatePlatform) -> bool {
        let manifest = self.asset(&platform.manifest_name());
        manifest.is_some_and(Asset::finished)
    }
    /// Whether both hold the same files, whatever order GitHub lists them in.
    pub fn same_assets(&self, other: &Self) -> bool {
        let sorted = |release: &Self| {
            let mut assets = release.assets.clone();
            assets.sort();
            assets
        };
        sorted(self) == sorted(other)
    }
    /// Nightlies change only a published prerelease.
    pub fn check_nightly(&self) -> Result<()> {
        let tag = &self.tag_name;
        // Uploads to a draft reach nobody, and whoever is making it may still delete it.
        if self.is_draft {
            bail!("{tag} is an unpublished draft; publish or delete it on GitHub first");
        }
        if !self.is_prerelease {
            bail!("{tag} is already stable");
        }
        Ok(())
    }
}

pub(super) fn failed(error: CommandError) -> Error {
    Error::new(error.to_string())
}

/// The release at `tag`, or the latest stable one. None when it does not exist.
pub(super) fn view(
    commands: &dyn CommandRunner,
    repo: &str,
    tag: Option<&str>,
) -> Result<Option<ReleaseView>> {
    let mut args = vec!["release", "view"];
    args.extend(tag);
    args.extend([
        "--repo",
        repo,
        "--json",
        "isDraft,isPrerelease,tagName,assets",
    ]);
    match commands.run("gh", &args) {
        Ok(json) => serde_json::from_str(&json)
            .map(Some)
            .map_err(|error| Error::new(format!("gh sent an invalid answer: {error}"))),
        Err(error) if error.message.contains(RELEASE_NOT_FOUND) => Ok(None),
        Err(error) => Err(failed(error)),
    }
}

/// The release at `tag`, which an earlier step found or made.
pub(super) fn view_again(
    commands: &dyn CommandRunner,
    repo: &str,
    tag: &str,
) -> Result<ReleaseView> {
    match view(commands, repo, Some(tag))? {
        Some(release) => Ok(release),
        None => bail!("{tag} was deleted while it was in use"),
    }
}
