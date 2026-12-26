use super::{ReleaseConfig, UpdateManifest, build_manifest, check_asset_name};
use crate::{
    Error, Result, UpdatePlatform, error::bail, index::parse_index, manifest::UPDATE_PLATFORMS,
    version::Version,
};
use cujuju_core::process::{CommandError, CommandRunner, display_command};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

/// What gh prints when a release does not exist. Any other failure is a real one.
const RELEASE_NOT_FOUND: &str = "release not found";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReleaseView {
    is_prerelease: bool,
    tag_name: String,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
}

impl ReleaseView {
    fn has(&self, name: &str) -> bool {
        self.assets.iter().any(|asset| asset.name == name)
    }
}

fn failed(error: CommandError) -> Error {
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
    args.extend(["--repo", repo, "--json", "isPrerelease,tagName,assets"]);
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

/// Release assets by name. A release holds one file per name, whatever folder it came from.
#[derive(Default)]
struct Payloads(BTreeMap<String, PathBuf>);

impl Payloads {
    fn add(&mut self, path: PathBuf) -> Result<()> {
        let name = asset_name(&path);
        check_asset_name(&name)?;
        // Its presence marks a complete upload, so only `nightly` may add one, last.
        if UPDATE_PLATFORMS.iter().any(|p| p.manifest_name() == name) {
            bail!("{name} is reserved for the signed manifest");
        }
        if let Some(other) = self.0.get(&name).filter(|other| **other != path) {
            let (other, path) = (other.display(), path.display());
            bail!("{other} and {path} would both be uploaded as {name}; rename one");
        }
        self.0.insert(name, path);
        Ok(())
    }
}

fn asset_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// Everything the manifest needs, plus the app's extra files.
fn payloads(
    config: &ReleaseConfig,
    manifest: &UpdateManifest,
) -> Result<BTreeMap<String, PathBuf>> {
    let (dist, platform) = (&config.dist, manifest.platform);
    let mut payloads = Payloads::default();
    for file in &manifest.files {
        let index = dist.join(&file.name);
        // An installer or AppImage is its own pack and may sit in a subfolder of dist.
        payloads.add(dist.join(match platform {
            UpdatePlatform::Darwin => parse_index(&fs::read(&index)?)?.pack.into(),
            _ => (config.update_source)(platform, &file.arch, &config.version),
        }))?;
        payloads.add(index)?;
    }
    for extra in (config.extra_files)(platform, &config.version) {
        let extra = dist.join(extra);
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
        payloads.add(extra)?;
    }
    Ok(payloads.0)
}

/// Signs this platform's update and uploads it to the prerelease, creating that if needed.
pub fn nightly(
    config: &ReleaseConfig,
    platform: UpdatePlatform,
    commands: &dyn CommandRunner,
    dry_run: bool,
) -> Result<()> {
    assert_publishable(commands)?;
    let manifest = build_manifest(config, platform)?;
    let dist = &config.dist;
    let manifest_name = platform.manifest_name();
    let manifest_file = dist.join(&manifest_name);
    let json = serde_json::to_string_pretty(&manifest).map_err(|e| Error::new(e.to_string()))?;
    fs::write(&manifest_file, format!("{json}\n"))?;

    let assets = payloads(config, &manifest)?;
    let mut paths = Vec::new();
    for asset in assets.values() {
        let Some(path) = asset.to_str() else {
            bail!("{} is not UTF-8", asset.display());
        };
        paths.push(path);
    }

    let version = &config.version;
    let tag = format!("v{version}");
    let repo = config.repo.as_str();
    let existing = view(commands, repo, Some(&tag))?;
    if let Some(release) = &existing {
        if !release.is_prerelease {
            bail!("{tag} is already stable; nightlies never change a stable release");
        }
        if release.has(&manifest_name) {
            bail!(
                "{tag} already has {}'s update; commit and push to make a new version",
                platform.as_str()
            );
        }
        let mut args = vec!["release", "upload", &tag];
        args.extend(paths);
        args.extend(["--repo", repo, "--clobber"]);
        write(commands, &args, dry_run)?;
    } else {
        let title = format!("{} {version}", config.app_name);
        let notes = format!("{title} nightly");
        let head;
        let mut args = vec!["release", "create", &tag];
        args.extend(paths);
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
    // The manifest marks completion, so it goes last, after every payload.
    let Some(manifest_file) = manifest_file.to_str() else {
        bail!("{} is not UTF-8", manifest_file.display());
    };
    let args = ["release", "upload", &tag, manifest_file, "--repo", repo];
    write(commands, &args, dry_run)
}

/// Makes a complete nightly the stable release, keeping its files and signatures.
pub fn promote(
    config: &ReleaseConfig,
    version: &str,
    commands: &dyn CommandRunner,
    dry_run: bool,
) -> Result<()> {
    let version = version.strip_prefix('v').unwrap_or(version);
    let Some(version) = Version::parse(version) else {
        bail!("{version} is not a dotted number version");
    };
    let tag = version.tag();
    let repo = config.repo.as_str();
    let Some(release) = view(commands, repo, Some(&tag))? else {
        bail!("{tag} does not exist in {repo}");
    };
    if !release.is_prerelease {
        bail!("{tag} is already stable");
    }
    let missing: Vec<_> = config
        .archs
        .iter()
        .map(|(platform, _)| platform)
        .filter(|platform| !release.has(&platform.manifest_name()))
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
    let notes = format!("{} {}", config.app_name, version.as_str());
    let mut args = vec!["release", "edit", &tag, "--repo", repo];
    args.extend(["--prerelease=false", "--latest", "--notes", &notes]);
    write(commands, &args, dry_run)
}
