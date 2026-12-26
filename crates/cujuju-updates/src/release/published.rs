//! Reads a release back from GitHub and checks it as an installed app would.
use super::publish::{ReleaseView, failed};
use crate::{
    Result, UpdatePlatform,
    error::bail,
    index::parse_index,
    manifest::{UpdateManifest, parse_manifest},
};
use cujuju_core::process::CommandRunner;
use std::fs;

pub(super) struct Published<'a> {
    pub commands: &'a dyn CommandRunner,
    pub repo: &'a str,
    pub release: &'a ReleaseView,
    pub version: &'a str,
    pub context: &'a str,
    pub public_key: &'a str,
}

impl Published<'_> {
    /// Requires a signed, complete update for every architecture. Packs are checked by size only,
    /// because `nightly` compared their contents before it added the manifest.
    pub fn check(&self, platform: UpdatePlatform, archs: &[String]) -> Result<()> {
        let tag = &self.release.tag_name;
        let manifest_name = platform.manifest_name();
        let mut names = vec![manifest_name.clone()];
        names.extend(archs.iter().map(|arch| platform.index_name(arch)));
        let dir = tempfile::tempdir()?;
        let Some(folder) = dir.path().to_str() else {
            bail!("{} is not UTF-8", dir.path().display());
        };
        let mut args = vec!["release", "download", tag, "--repo", self.repo];
        args.extend(["--dir", folder]);
        for name in &names {
            args.extend(["--pattern", name]);
        }
        self.commands.run("gh", &args).map_err(failed)?;
        let read = |name: &str| match fs::read(dir.path().join(name)) {
            Ok(bytes) => Ok(bytes),
            Err(error) => bail!("{tag} has no readable {name}: {error}"),
        };

        let manifest = parse_manifest(&read(&manifest_name)?)?;
        if manifest.version != self.version || manifest.platform != platform {
            bail!("{manifest_name} in {tag} belongs to another release");
        }
        for (arch, name) in archs.iter().zip(&names[1..]) {
            self.check_arch(&manifest, arch, name, &read(name)?)?;
        }
        Ok(())
    }

    fn check_arch(
        &self,
        manifest: &UpdateManifest,
        arch: &str,
        name: &str,
        index: &[u8],
    ) -> Result<()> {
        let tag = &self.release.tag_name;
        let listed = manifest.files.iter().find(|file| file.arch == arch);
        let Some(file) = listed.filter(|file| file.name == name) else {
            bail!("the manifest in {tag} doesn't list {name}");
        };
        file.verify(manifest, self.context, self.public_key)?;
        if !file.describes(index) {
            bail!("{name} in {tag} isn't the one that was signed");
        }
        let index = parse_index(index)?;
        let needed = index.chunks.iter().map(|c| c.offset + c.size).max();
        let pack = self.release.asset(&index.pack);
        if !pack.is_some_and(|pack| pack.finished() && Some(pack.size) >= needed) {
            bail!("{tag} lacks a complete {}", index.pack);
        }
        Ok(())
    }
}
