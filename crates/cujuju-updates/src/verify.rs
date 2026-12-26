//! Rechecks staged contents right before launch. A writer can still race the launch itself.
use crate::{Result, error::bail, hash::sha512_reader, index::IndexEntry};
use std::{
    collections::HashMap,
    fs::{self, File, Metadata},
    path::Path,
};

/// Includes setuid, setgid and sticky, which a signed bundle never gains.
#[cfg(unix)]
const POSIX_PERMISSION_BITS: u32 = 0o7777;

#[cfg(unix)]
fn mode_matches(metadata: &Metadata, mode: u32) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode() & POSIX_PERMISSION_BITS == mode
}
#[cfg(not(unix))]
fn mode_matches(_: &Metadata, _: u32) -> bool {
    true
}

struct Verifier<'a> {
    expected: HashMap<&'a str, &'a IndexEntry>,
    checked: usize,
    check_modes: bool,
}

impl Verifier<'_> {
    /// False when the entry on disk differs from the index.
    fn matches(&mut self, file: &Path, path: &str) -> Result<bool> {
        let Some(&entry) = self.expected.get(path) else {
            return Ok(false);
        };
        let metadata = fs::symlink_metadata(file)?;
        self.checked += 1;
        let mode_ok = |metadata: &Metadata, mode| !self.check_modes || mode_matches(metadata, mode);
        match entry {
            IndexEntry::Dir { mode, .. } => {
                if !metadata.is_dir() || !mode_ok(&metadata, *mode) {
                    return Ok(false);
                }
                for child in fs::read_dir(file)? {
                    let child = child?;
                    let name = child.file_name();
                    self.visit(&child.path(), &format!("{path}/{}", name.to_string_lossy()))?;
                }
                Ok(true)
            }
            IndexEntry::Symlink { target, .. } => {
                Ok(metadata.is_symlink() && fs::read_link(file)?.as_os_str() == target.as_str())
            }
            IndexEntry::File {
                mode, size, sha512, ..
            } => {
                if !metadata.is_file() || metadata.len() != *size {
                    return Ok(false);
                }
                let opened = File::open(file)?;
                let metadata = opened.metadata()?;
                Ok(metadata.is_file()
                    && mode_ok(&metadata, *mode)
                    && sha512_reader(opened)? == (*size, sha512.clone()))
            }
        }
    }

    fn visit(&mut self, file: &Path, path: &str) -> Result<()> {
        if self.matches(file, path)? {
            return Ok(());
        }
        bail!("staged update no longer matches the signed index: {path}")
    }
}

pub(crate) fn verify_staged(root: &Path, entries: &[IndexEntry], check_modes: bool) -> Result<()> {
    let mut verifier = Verifier {
        expected: entries.iter().map(|entry| (entry.path(), entry)).collect(),
        checked: 0,
        check_modes,
    };
    let name = root.file_name().unwrap_or_default().to_string_lossy();
    verifier.visit(root, &name)?;
    if verifier.checked != entries.len() {
        bail!("staged update no longer matches the signed index: {name}");
    }
    Ok(())
}
