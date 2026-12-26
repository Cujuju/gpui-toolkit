//! What a macOS bundle's Info.plist says about it.
use crate::{Error, Result};
use std::{
    fs,
    path::{Component, Path},
};

pub(crate) const INFO_PLIST: &str = "Contents/Info.plist";
const VERSION_KEY: &str = "CFBundleShortVersionString";
const EXECUTABLE_KEY: &str = "CFBundleExecutable";
const IDENTIFIER_KEY: &str = "CFBundleIdentifier";
#[cfg(unix)]
const OWNER_EXECUTE: u32 = 0o100;

/// Reads a top-level string as macOS does, from an XML or binary plist.
fn text(info: &plist::Value, key: &str) -> Option<String> {
    let value = info.as_dictionary()?.get(key)?;
    value.as_string().map(str::to_owned)
}

fn read(contents: &Path) -> Option<plist::Value> {
    plist::Value::from_file(contents.join("Info.plist")).ok()
}

pub(crate) fn plist_names_version(contents: &Path, version: &str) -> bool {
    read(contents)
        .and_then(|info| text(&info, VERSION_KEY))
        .as_deref()
        == Some(version)
}

/// The bundle's nonempty identifier. None in a valid plist without one, and an error in any other.
pub(crate) fn identifier(bundle: &Path) -> Result<Option<String>> {
    let info = read(&bundle.join("Contents")).filter(|info| info.as_dictionary().is_some());
    let info = info.ok_or_else(|| {
        let path = bundle.join(INFO_PLIST);
        Error::new(format!("{} is unreadable", path.display()))
    })?;
    Ok(text(&info, IDENTIFIER_KEY).filter(|identifier| !identifier.is_empty()))
}

/// The file in Contents/MacOS that macOS starts. None unless it can run.
pub(crate) fn runnable_executable(contents: &Path) -> Option<String> {
    let name = text(&read(contents)?, EXECUTABLE_KEY)?;
    let mut parts = Path::new(&name).components();
    let single = matches!(parts.next(), Some(Component::Normal(part)) if part == name.as_str());
    let inside = single && parts.next().is_none() && !name.contains('\\');
    (inside && is_runnable(&contents.join("MacOS").join(&name))).then_some(name)
}

fn is_runnable(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|metadata| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if metadata.permissions().mode() & OWNER_EXECUTE == 0 {
                return false;
            }
        }
        metadata.is_file() && metadata.len() > 0
    })
}
