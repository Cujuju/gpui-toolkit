use super::{ReleaseConfig, build_manifest, check_asset_name};
use crate::{Error, Result, UpdatePlatform, error::bail, index::parse_index, version::Version};
use cujuju_core::process::{CommandError, CommandRunner, display_command};
use serde::Deserialize;
use std::{collections::BTreeSet, fs, path::PathBuf};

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

    let mut assets = BTreeSet::new();
    for file in &manifest.files {
        let index = dist.join(&file.name);
        assets.insert(dist.join(parse_index(&fs::read(&index)?)?.pack));
        assets.insert(index);
    }
    // An installer's pack is the installer itself, which may sit in a subfolder of dist.
    if platform != UpdatePlatform::Darwin {
        for file in &manifest.files {
            let source = (config.update_source)(platform, &file.arch, &config.version);
            let source = dist.join(source);
            assets.retain(|asset: &PathBuf| asset.file_name() != source.file_name());
            assets.insert(source);
        }
    }
    let extras = (config.extra_files)(platform, &config.version).into_iter();
    assets.extend(extras.map(|file| dist.join(file)).filter(|f| f.exists()));
    let mut paths = Vec::new();
    for asset in &assets {
        let Some(path) = asset.to_str() else {
            bail!("{} is not UTF-8", asset.display());
        };
        check_asset_name(&asset.file_name().unwrap_or_default().to_string_lossy())?;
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
