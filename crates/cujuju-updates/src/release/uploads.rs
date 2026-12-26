//! The files one command uploads, each tied to the contents that were signed or first seen.
use crate::{Result, error::bail, hash::github_file_digest, manifest::UPDATE_PLATFORMS};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

/// Punctuation that GitHub keeps in asset names. It renames others, which breaks signed names.
const ASSET_NAME_PUNCTUATION: [char; 4] = ['.', '-', '_', '+'];
/// gh reads labels and patterns from these characters in upload paths, not file names.
const GH_PATH_SYNTAX: [char; 4] = ['#', '*', '?', '['];

pub(super) fn check_asset_name(name: &str) -> Result<()> {
    let kept = |c: char| c.is_ascii_alphanumeric() || ASSET_NAME_PUNCTUATION.contains(&c);
    // Repeated dots become one, so such a name could replace another asset.
    let dots = name.contains("..") || name.ends_with('.');
    if !name.chars().all(kept) || name.starts_with(['.', '-']) || dots {
        bail!(
            "{name}: GitHub renames assets like this; use letters, digits, single dots, '-', '_' or '+'"
        );
    }
    Ok(())
}

pub(super) fn asset_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

pub(super) struct Upload {
    path: PathBuf,
    /// GitHub's digest of the contents to publish.
    pub digest: String,
}

impl Upload {
    /// The path as a gh argument.
    pub fn argument(&self) -> Result<&str> {
        let Some(text) = self.path.to_str() else {
            bail!("{} is not UTF-8", self.path.display());
        };
        // A backslash escapes patterns except on Windows, where it separates folders.
        if text.contains(GH_PATH_SYNTAX) || (!cfg!(windows) && text.contains('\\')) {
            bail!("{text}: gh would misread this path; rename the file or folder");
        }
        Ok(text)
    }
}

/// Uploads by asset name. A release holds one file per name, whatever folder it came from.
#[derive(Default)]
pub(super) struct Uploads(BTreeMap<String, Upload>);

impl Uploads {
    /// The signed manifest, which marks a complete platform and so goes up alone, last.
    pub fn manifest(path: PathBuf, digest: String) -> Self {
        Self(BTreeMap::from([(
            asset_name(&path),
            Upload { path, digest },
        )]))
    }

    pub fn add(&mut self, path: PathBuf, digest: String) -> Result<()> {
        let name = asset_name(&path);
        check_asset_name(&name)?;
        if UPDATE_PLATFORMS.iter().any(|p| p.manifest_name() == name) {
            bail!("{name} is reserved for the signed manifest");
        }
        if let Some(other) = self.0.get(&name) {
            if other.path != path {
                let (other, path) = (other.path.display(), path.display());
                bail!("{other} and {path} would both be uploaded as {name}; rename one");
            }
            if other.digest != digest {
                bail!("{name} changed after it was signed; finish packaging and run this again");
            }
        }
        self.0.insert(name, Upload { path, digest });
        Ok(())
    }

    /// Refuses files that no longer hold the contents to publish.
    pub fn check_files(&self) -> Result<()> {
        for (name, upload) in &self.0 {
            if github_file_digest(&upload.path)? != upload.digest {
                bail!("{name} changed after it was signed; finish packaging and run this again");
            }
        }
        Ok(())
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &Upload)> {
        self.0.iter()
    }
}
