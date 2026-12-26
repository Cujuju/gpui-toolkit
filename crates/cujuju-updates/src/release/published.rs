//! Reads a release back from GitHub and checks it as an installed app would.
use super::{
    github::{Asset, ReleaseView, failed},
    uploads::check_asset_name,
};
use crate::{
    Result, UpdatePlatform,
    error::bail,
    index::listed_index,
    manifest::{manifest_for, read_metadata},
};
use cujuju_core::process::CommandRunner;
use std::{fs::File, path::Path};

pub(super) struct Published<'a> {
    pub commands: &'a dyn CommandRunner,
    pub repo: &'a str,
    pub release: &'a ReleaseView,
    pub version: &'a str,
    pub context: &'a str,
    pub public_key: &'a str,
}

impl Published<'_> {
    /// Requires a complete update for every `required` architecture and any other the manifest
    /// lists. Packs are checked by size, as `nightly` compared their contents earlier.
    pub fn check(&self, platform: UpdatePlatform, required: &[String]) -> Result<()> {
        let tag = &self.release.tag_name;
        let dir = tempfile::tempdir()?;
        let name = platform.manifest_name();
        self.download(&[&name], dir.path())?;
        let manifest = manifest_for(&self.read(dir.path(), &name)?, self.version, platform)?;
        for arch in required {
            if !manifest.files.iter().any(|file| file.arch == *arch) {
                bail!("{name} in {tag} doesn't list {arch}");
            }
        }
        let mut indexes = Vec::new();
        for file in &manifest.files {
            file.verify(&manifest, self.context, self.public_key)?;
            check_asset_name(&file.name)?;
            // Local disks may ignore case, but apps look for this exact name.
            self.finished(&file.name)?;
            indexes.push(file.name.as_str());
        }
        self.download(&indexes, dir.path())?;
        for file in &manifest.files {
            let index = listed_index(&self.read(dir.path(), &file.name)?, file)?;
            if self.finished(&index.pack)?.size != index.pack_size() {
                bail!("{} in {tag} has the wrong size", index.pack);
            }
        }
        Ok(())
    }

    fn finished(&self, name: &str) -> Result<&Asset> {
        match self.release.asset(name).filter(|asset| asset.finished()) {
            Some(asset) => Ok(asset),
            None => bail!("{} lacks a complete {name}", self.release.tag_name),
        }
    }

    fn download(&self, names: &[&str], dir: &Path) -> Result<()> {
        // Without a pattern, gh downloads the whole release.
        if names.is_empty() {
            return Ok(());
        }
        let Some(folder) = dir.to_str() else {
            bail!("{} is not UTF-8", dir.display());
        };
        let mut args = vec!["release", "download", &self.release.tag_name];
        args.extend(["--repo", self.repo, "--dir", folder]);
        for name in names {
            args.extend(["--pattern", name]);
        }
        self.commands.run("gh", &args).map_err(failed)?;
        Ok(())
    }

    fn read(&self, dir: &Path, name: &str) -> Result<Vec<u8>> {
        match File::open(dir.join(name)) {
            Ok(file) => read_metadata(file),
            Err(error) => bail!("{} has no readable {name}: {error}", self.release.tag_name),
        }
    }
}
