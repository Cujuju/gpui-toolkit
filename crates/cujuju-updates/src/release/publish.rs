use super::{
    ReleaseConfig, SignedUpdates, check_platforms, lock_dist,
    published::Published,
    read_key, sign_updates,
    uploads::{Uploads, asset_name},
};
use crate::{
    Error, Result, UpdatePlatform,
    error::bail,
    hash::{github_digest, github_file_digest},
    manifest::{ASSET_UPLOADED, UPDATE_PLATFORMS},
    version::Version,
};
use cujuju_core::process::{CommandError, CommandRunner, display_command};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs;

/// What gh prints when a release does not exist. Any other failure is a real one.
const RELEASE_NOT_FOUND: &str = "release not found";
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ReleaseView {
    is_draft: bool,
    is_prerelease: bool,
    pub tag_name: String,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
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
    fn holds(&self, digest: &str) -> bool {
        self.finished() && self.digest.as_deref() == Some(digest)
    }
}

impl ReleaseView {
    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|asset| asset.name == name)
    }
    /// The manifest goes last, so a finished one means a finished platform.
    fn completed(&self, platform: UpdatePlatform) -> bool {
        let manifest = self.asset(&platform.manifest_name());
        manifest.is_some_and(Asset::finished)
    }
}

/// Uploads to a draft reach nobody, and whoever is making it may still delete it.
fn refuse_draft(release: &ReleaseView, tag: &str) -> Result<()> {
    if release.is_draft {
        bail!("{tag} is an unpublished draft; publish or delete it on GitHub first");
    }
    Ok(())
}

pub(super) fn failed(error: CommandError) -> Error {
    Error::new(error.to_string())
}

/// The release at `tag`, or the latest stable one. None when it does not exist.
fn view(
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

/// Prints every write, and skips it on a dry run.
fn write(commands: &dyn CommandRunner, args: &[&str], dry_run: bool) -> Result<()> {
    println!("{}", display_command("gh", args));
    if !dry_run {
        commands.run("gh", args).map_err(failed)?;
    }
    Ok(())
}

/// A nightly must name one pushed commit.
fn assert_publishable(commands: &dyn CommandRunner) -> Result<()> {
    let git = |args: &[&str]| commands.run("git", args).map_err(failed);
    if !git(&["status", "--porcelain", "--untracked-files=no"])?.is_empty() {
        bail!(
            "the checkout has uncommitted changes; commit them so the version names what was built"
        );
    }
    if git(&["branch", "-r", "--contains", "HEAD"])?.is_empty() {
        bail!("HEAD is not pushed; push it first");
    }
    Ok(())
}

/// The paths not yet in the release. An uploaded file is never replaced, so publishers that run at
/// the same time can't change each other's files. GitHub refuses a second upload of a name.
fn missing_paths<'a>(
    uploads: &'a Uploads,
    release: Option<&ReleaseView>,
    tag: &str,
) -> Result<Vec<&'a str>> {
    let (mut missing, mut conflicts) = (Vec::new(), Vec::new());
    for (name, upload) in uploads.iter() {
        let text = upload.argument()?;
        match release.and_then(|release| release.asset(name)) {
            None => missing.push(text),
            Some(asset) if asset.holds(&upload.digest) => {}
            Some(_) => conflicts.push(name.as_str()),
        }
    }
    if !conflicts.is_empty() {
        bail!(
            "{tag} already has other or unfinished uploads named {}; make a new version, or if they are left from an interrupted upload, delete them with `gh release delete-asset` and retry",
            conflicts.join(", ")
        );
    }
    Ok(missing)
}

/// Adds the app's extra files to the signed ones.
fn add_extra_files(
    uploads: &mut Uploads,
    config: &ReleaseConfig,
    platform: UpdatePlatform,
) -> Result<()> {
    for extra in (config.extra_files)(platform, &config.version) {
        let extra = config.dist.join(extra);
        if !extra.exists() {
            continue;
        }
        let name = asset_name(&extra);
        // One of these could replace another platform's signed files.
        if UPDATE_PLATFORMS
            .iter()
            .any(|p| name.starts_with(&p.asset_prefix()))
        {
            bail!("{name} is reserved for signed update files");
        }
        let digest = github_file_digest(&extra)?;
        uploads.add(extra, digest)?;
    }
    Ok(())
}

/// Whether the release holds exactly these contents.
fn holds(release: Option<&ReleaseView>, uploads: &Uploads) -> bool {
    uploads.iter().all(|(name, upload)| {
        let asset = release.and_then(|release| release.asset(name));
        asset.is_some_and(|asset| asset.holds(&upload.digest))
    })
}

/// Signs this platform's update and uploads it to the prerelease, creating that if needed.
pub fn nightly(
    config: &ReleaseConfig,
    platform: UpdatePlatform,
    commands: &dyn CommandRunner,
    dry_run: bool,
) -> Result<()> {
    assert_publishable(commands)?;
    let _lock = lock_dist(&config.dist)?;
    let SignedUpdates {
        manifest,
        mut uploads,
    } = sign_updates(config, platform)?;
    let manifest_name = platform.manifest_name();
    let json = serde_json::to_string_pretty(&manifest).map_err(|e| Error::new(e.to_string()))?;
    let json = format!("{json}\n");
    fs::write(config.dist.join(&manifest_name), &json)?;
    // Uploaded from a private copy, so a packager rewriting `dist` can't change it.
    let private = tempfile::tempdir()?;
    let manifest_file = private.path().join(&manifest_name);
    fs::write(&manifest_file, &json)?;
    let digest = github_digest(&Sha256::digest(&json));
    let manifest_upload = Uploads::manifest(manifest_file, digest);
    add_extra_files(&mut uploads, config, platform)?;
    uploads.check_files()?;

    let version = &config.version;
    let tag = format!("v{version}");
    let repo = config.repo.as_str();
    let existing = view(commands, repo, Some(&tag))?;
    if let Some(release) = &existing {
        refuse_draft(release, &tag)?;
        if !release.is_prerelease {
            bail!("{tag} is already stable; nightlies never change a stable release");
        }
        if release.completed(platform) {
            bail!(
                "{tag} already has {}'s update; commit and push to make a new version",
                platform.as_str()
            );
        }
    }
    let paths = missing_paths(&uploads, existing.as_ref(), &tag)?;
    let manifest_path = missing_paths(&manifest_upload, existing.as_ref(), &tag)?;
    if existing.is_none() {
        let title = format!("{} {version}", config.app_name);
        let notes = format!("{title} nightly");
        let head;
        // Given files, gh makes a draft first, and an interruption would leave it behind.
        let mut args = vec!["release", "create", &tag];
        args.extend(["--repo", repo, "--prerelease", "--title", &title]);
        args.extend(["--notes", &notes]);
        if config.tag_source_commit {
            head = commands
                .run("git", &["rev-parse", "HEAD"])
                .map_err(failed)?;
            args.extend(["--target", &head]);
        }
        write(commands, &args, dry_run)?;
    }
    let upload = |paths: &[&str]| {
        if paths.is_empty() {
            return Ok(());
        }
        let args = [&["release", "upload", &tag], paths, &["--repo", repo]].concat();
        write(commands, &args, dry_run)
    };
    upload(&paths)?;
    if !dry_run && !holds(view(commands, repo, Some(&tag))?.as_ref(), &uploads) {
        bail!("the files in {tag} aren't the ones just signed, so its manifest is withheld");
    }
    // The manifest marks completion, so it goes last.
    upload(&manifest_path)?;
    if !dry_run && !holds(view(commands, repo, Some(&tag))?.as_ref(), &manifest_upload) {
        bail!(
            "{manifest_name} in {tag} isn't the one just signed; delete it with `gh release delete-asset` and retry"
        );
    }
    Ok(())
}

/// Checks a complete nightly and makes it the stable release, keeping its files and signatures.
/// Run one at a time: GitHub can't compare versions while marking the latest release.
pub fn promote(
    config: &ReleaseConfig,
    version: &str,
    commands: &dyn CommandRunner,
    dry_run: bool,
) -> Result<()> {
    check_platforms(config)?;
    let version = version.strip_prefix('v').unwrap_or(version);
    let Some(version) = Version::parse(version) else {
        bail!("{version} is not a dotted number version");
    };
    let tag = version.tag();
    let repo = config.repo.as_str();
    let Some(release) = view(commands, repo, Some(&tag))? else {
        bail!("{tag} does not exist in {repo}");
    };
    refuse_draft(&release, &tag)?;
    if !release.is_prerelease {
        bail!("{tag} is already stable");
    }
    let missing: Vec<_> = config
        .archs
        .iter()
        .map(|(platform, _)| platform)
        .filter(|platform| !release.completed(**platform))
        .map(|platform| platform.as_str())
        .collect();
    if !missing.is_empty() {
        bail!(
            "{tag} has no update for {}; publish the nightly there first",
            missing.join(", ")
        );
    }
    let latest = view(commands, repo, None)?;
    let stable = latest.and_then(|release| Version::from_tag(&release.tag_name));
    if let Some(stable) = stable.filter(|stable| version <= *stable) {
        bail!("{tag} is not newer than the stable {}", stable.as_str());
    }
    let published = Published {
        commands,
        repo,
        release: &release,
        version: version.as_str(),
        context: &config.signature_context,
        public_key: &read_key(&config.public_key_file)?,
    };
    // Installed apps also use builds that this config no longer lists.
    for platform in UPDATE_PLATFORMS {
        let configured = config.archs.iter().find(|(p, _)| *p == platform);
        if configured.is_some() || release.completed(platform) {
            let required = configured.map_or(&[][..], |(_, archs)| archs);
            published.check(platform, required)?;
        }
    }
    let notes = format!("{} {}", config.app_name, version.as_str());
    let mut args = vec!["release", "edit", &tag, "--repo", repo];
    args.extend(["--prerelease=false", "--latest", "--notes", &notes]);
    write(commands, &args, dry_run)
}
