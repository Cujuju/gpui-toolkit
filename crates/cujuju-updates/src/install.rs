//! The one OS-specific step: applying a verified update once the app has quit.
use crate::{
    Error, Result,
    error::bail,
    index::IndexEntry,
    launch::Launcher,
    manifest::UpdatePlatform,
    options::Host,
    sync::{RebuiltUpdate, set_mode},
    verify::verify_staged,
};
use std::{
    ffi::OsString,
    fs::{self, File},
    path::{Path, PathBuf},
};

/// The installer copies itself here so the next update can reuse its chunks.
/// NSIS: `CopyFiles /SILENT "$EXEPATH" "$INSTDIR\update-seed.bin"` in customInstall.
pub const WINDOWS_SEED_NAME: &str = "update-seed.bin";
/// macOS runs a downloaded app it hasn't moved from here: a read-only copy that can't be replaced.
const TRANSLOCATED: &str = "/AppTranslocation/";
const BUNDLE_EXECUTABLES: &str = ".app/Contents/MacOS/";
const BUNDLE_VERSION_KEY: &str = "<key>CFBundleShortVersionString</key>";
/// `--updated` keeps the install folder.
const NSIS_SILENT: [&str; 2] = ["--updated", "/S"];
/// Starts the app after a silent install.
const NSIS_RELAUNCH: &str = "--force-run";
/// ERROR_ELEVATION_REQUIRED: a per-machine installer was started without administrator rights.
const ELEVATION_REQUIRED: i32 = 740;
/// Owner rwx, others rx: an AppImage must be executable.
const EXECUTABLE_MODE: u32 = 0o755;
const SHELL: &str = "/bin/sh";
/// Waits for the app to exit, then swaps. The old app is set aside in a new folder next to it,
/// which can't collide with the user's files, and restored on failure.
/// Arguments: pid, target, staged, relaunch platform or empty, then relaunch flags.
const SWAP_SCRIPT: &str = r#"pid=$1 target=$2 staged=$3 relaunch=$4
shift 4
while kill -0 "$pid" 2>/dev/null; do sleep 0.2; done
aside=$(mktemp -d "$target.old.XXXXXX") || exit 1
if ! mv "$target" "$aside/app"; then rmdir "$aside"; exit 1; fi
if mv "$staged" "$target"; then rm -rf "$aside"; else mv "$aside/app" "$target" && rmdir "$aside"; fi
case $relaunch in
darwin) if [ $# -gt 0 ]; then open "$target" --args "$@"; else open "$target"; fi ;;
linux) nohup "$target" "$@" >/dev/null 2>&1 & ;;
esac
"#;

/// How this install is replaced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum InstallTarget {
    /// A silent NSIS installer.
    Installer,
    /// The macOS bundle or Linux AppImage at `path`.
    Swap {
        platform: UpdatePlatform,
        path: PathBuf,
    },
}

/// The .app bundle `exe` is in.
fn app_bundle(exe: &str) -> Option<&str> {
    let at = exe.find(BUNDLE_EXECUTABLES)?;
    Some(&exe[..at + ".app".len()])
}

/// Creates and removes a probe file: mode bits alone miss ACLs and read-only mounts.
fn is_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".update-probe-{}", std::process::id()));
    File::create_new(&probe).is_ok_and(|file| {
        drop(file);
        fs::remove_file(&probe).is_ok()
    })
}

/// How this install updates. The error is a message for the user.
pub(crate) fn install_target(host: &Host, app: &str) -> Result<InstallTarget> {
    let (path, item) = match host.platform {
        None => bail!("Updates are not supported on {}.", std::env::consts::OS),
        Some(UpdatePlatform::Win32) => return Ok(InstallTarget::Installer),
        Some(UpdatePlatform::Darwin) => {
            let exe = host.exe.to_string_lossy();
            let Some(bundle) = app_bundle(&exe) else {
                bail!("{app} isn't running from an app bundle.");
            };
            if bundle.contains(TRANSLOCATED) {
                bail!(
                    "Move {app} to the Applications folder and open it from there: macOS runs it from a read-only copy until then."
                );
            }
            (PathBuf::from(bundle), "it")
        }
        Some(UpdatePlatform::Linux) => match &host.appimage {
            Some(image) => (image.clone(), "the AppImage"),
            None => bail!("Updates need the AppImage build of {app}."),
        },
    };
    let dir = path.parent().unwrap_or(Path::new("/"));
    if !is_writable(dir) {
        bail!(
            "{app} can't write to {}; move {item} to a folder you can change.",
            dir.display()
        );
    }
    let platform = host.platform.expect("matched above");
    Ok(InstallTarget::Swap { platform, path })
}

/// Local files that likely share chunks with the update.
pub(crate) fn seeds(target: &InstallTarget, host: &Host) -> Vec<PathBuf> {
    match target {
        InstallTarget::Installer => {
            let dir = host.exe.parent().unwrap_or(Path::new(""));
            vec![dir.join(WINDOWS_SEED_NAME)]
        }
        InstallTarget::Swap { path, .. } => vec![path.clone()],
    }
}

/// A verified update, ready to apply at quit.
#[derive(Clone, Debug)]
pub(crate) struct StagedUpdate {
    pub rebuilt: RebuiltUpdate,
    pub target: InstallTarget,
}

/// Checks a rebuilt bundle, or prepares an executable update file.
pub(crate) fn stage(
    target: &InstallTarget,
    mut rebuilt: RebuiltUpdate,
    version: &str,
    exe: &Path,
) -> Result<StagedUpdate> {
    if let InstallTarget::Swap { platform, path } = target {
        if *platform == UpdatePlatform::Linux {
            set_mode(&rebuilt.path, EXECUTABLE_MODE)?;
            // The recheck before launch expects the mode set here.
            for entry in &mut rebuilt.entries {
                if let IndexEntry::File { mode, .. } = entry {
                    *mode = EXECUTABLE_MODE;
                }
            }
        } else {
            check_bundle(&rebuilt.path, path, version, exe)?;
        }
    }
    Ok(StagedUpdate {
        rebuilt,
        target: target.clone(),
    })
}

fn check_bundle(bundle: &Path, installed: &Path, version: &str, exe: &Path) -> Result<()> {
    if bundle.file_name() != installed.file_name() {
        bail!("the download isn't this app's bundle");
    }
    let contents = bundle.join("Contents");
    let executable = contents
        .join("MacOS")
        .join(exe.file_name().unwrap_or_default());
    if !executable.is_file() {
        bail!("the download lacks this app's executable");
    }
    if !plist_names_version(&contents, version) {
        bail!("the download isn't version {version} of this app");
    }
    Ok(())
}

/// Reads XML plists, which packagers write. Every mention of the key must agree, so a nested or
/// commented one can't vouch for another version.
pub(crate) fn plist_names_version(contents: &Path, version: &str) -> bool {
    let value = format!("<string>{version}</string>");
    fs::read_to_string(contents.join("Info.plist")).is_ok_and(|plist| {
        let mut values = plist.split(BUNDLE_VERSION_KEY).skip(1).peekable();
        values.peek().is_some() && values.all(|rest| rest.trim_start().starts_with(&value))
    })
}

/// Starts applying `update` while the app identified by `pid` is quitting.
pub(crate) fn apply(
    update: &StagedUpdate,
    relaunch: Option<&[OsString]>,
    pid: u32,
    launcher: &dyn Launcher,
) -> Result<()> {
    let staged = &update.rebuilt.path;
    // Installers run through the OS loader. Swapped apps must keep their permissions.
    let check_modes = matches!(update.target, InstallTarget::Swap { .. });
    // Every launch rechecks, including the elevated retry after a prompt-sized delay.
    let verify = || verify_staged(staged, &update.rebuilt.entries, check_modes);
    verify()?;
    match &update.target {
        InstallTarget::Installer => {
            let mut args: Vec<OsString> = NSIS_SILENT.map(Into::into).into();
            if let Some(flags) = relaunch {
                args.push(NSIS_RELAUNCH.into());
                args.extend_from_slice(flags);
            }
            match launcher.start(staged, &args) {
                Err(error) if error.raw_os_error() == Some(ELEVATION_REQUIRED) => {
                    verify()?;
                    launcher.start_elevated(staged, &args)
                }
                result => result,
            }
        }
        InstallTarget::Swap { platform, path } => {
            let mut args: Vec<OsString> = vec!["-c".into(), SWAP_SCRIPT.into(), SHELL.into()];
            args.extend([pid.to_string().into(), path.into(), staged.into()]);
            args.push(relaunch.map_or("", |_| platform.as_str()).into());
            args.extend_from_slice(relaunch.unwrap_or_default());
            launcher.start(Path::new(SHELL), &args)
        }
    }
    .map_err(Error::Io)
}

#[cfg(test)]
#[path = "install_tests.rs"]
mod tests;
