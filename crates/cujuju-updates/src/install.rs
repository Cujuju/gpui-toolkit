//! The one OS-specific step: applying a verified update once the app has quit.
use crate::{
    Error, Result,
    bundle::{identifier, plist_names_version, runnable_executable},
    error::bail,
    index::IndexEntry,
    installed::{FileDigest, InstalledApp, WindowsInstall},
    launch::Launcher,
    manifest::UpdatePlatform,
    options::Host,
    recovery::{
        SWAP_RECORD_NAME, SwapRecord, aside_path, lock_held, remove_record, unlock_held,
        write_record,
    },
    swap::{RELAUNCH, SWAP_SCRIPT},
    sync::{RebuiltUpdate, set_mode},
    verify::verify_staged,
    windows_guard::{guard_args, powershell_path},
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
/// `--updated` keeps the install folder.
const NSIS_SILENT: [&str; 2] = ["--updated", "/S"];
/// Starts the app after a silent install.
const NSIS_RELAUNCH: &str = "--force-run";
/// Owner rwx, others rx: an AppImage must be executable.
const EXECUTABLE_MODE: u32 = 0o755;
const SHELL: &str = "/bin/sh";

/// How this install is replaced.
#[derive(Clone, Debug)]
pub(crate) enum InstallTarget {
    /// A silent NSIS installer, guarded against replacing a newer install.
    Installer(Box<WindowsInstall>),
    Swap(Box<InstalledApp>),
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
    let mut executable = PathBuf::new();
    let (path, item) = match host.platform {
        None => bail!("Updates are not supported on {}.", std::env::consts::OS),
        Some(UpdatePlatform::Win32) => {
            return Ok(InstallTarget::Installer(
                WindowsInstall::open(host.exe.clone())?.into(),
            ));
        }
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
            let mut inside = OsString::from("Contents/MacOS/");
            inside.push(host.exe.file_name().unwrap_or_default());
            executable = inside.into();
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
    let app = InstalledApp::open(platform, path, executable)?;
    Ok(InstallTarget::Swap(app.into()))
}

/// Local files that likely share chunks with the update.
pub(crate) fn seeds(target: &InstallTarget, _host: &Host) -> Vec<PathBuf> {
    match target {
        InstallTarget::Installer(installed) => vec![installed.seed.clone()],
        InstallTarget::Swap(installed) => vec![installed.path.clone()],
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
    // A bundle's executable is checked below.
    if is_empty_file(&rebuilt.path) {
        bail!("the download is empty");
    }
    if let InstallTarget::Swap(installed) = target {
        if installed.platform == UpdatePlatform::Linux {
            set_mode(&rebuilt.path, EXECUTABLE_MODE)?;
            // The recheck before launch expects the mode set here.
            for entry in &mut rebuilt.entries {
                if let IndexEntry::File { mode, .. } = entry {
                    *mode = EXECUTABLE_MODE;
                }
            }
        } else {
            check_bundle(&rebuilt.path, installed, version, exe)?;
        }
    }
    Ok(StagedUpdate {
        rebuilt,
        target: target.clone(),
    })
}

fn is_empty_file(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|metadata| metadata.is_file() && metadata.len() == 0)
}

fn check_bundle(bundle: &Path, installed: &InstalledApp, version: &str, exe: &Path) -> Result<()> {
    if bundle.file_name() != installed.path.file_name() {
        bail!("the download isn't this app's bundle");
    }
    let contents = bundle.join("Contents");
    let executable = runnable_executable(&contents);
    if executable.is_none() || executable.as_deref() != exe.file_name().and_then(|n| n.to_str()) {
        bail!("the download lacks this app's executable");
    }
    if installed.identifier.is_some() && identifier(bundle)? != installed.identifier {
        bail!("the download has another bundle identifier");
    }
    if !plist_names_version(&contents, version) {
        bail!("the download isn't version {version} of this app");
    }
    Ok(())
}

fn staged_installer_digest(staged: &Path, entries: &[IndexEntry]) -> Result<FileDigest> {
    let name = staged.file_name().unwrap_or_default().to_string_lossy();
    for entry in entries {
        if let IndexEntry::File {
            path, size, sha512, ..
        } = entry
            && path == name.as_ref()
        {
            return Ok(FileDigest {
                size: *size,
                sha512: sha512.clone(),
            });
        }
    }
    bail!("staged update no longer matches the signed index: {name}")
}

/// Starts applying `update` while the app identified by `pid` is quitting.
pub(crate) fn apply(
    update: &StagedUpdate,
    record_dir: &Path,
    relaunch: Option<&[OsString]>,
    pid: u32,
    launcher: &dyn Launcher,
) -> Result<()> {
    let staged = &update.rebuilt.path;
    // Installers run through the OS loader. Swapped apps must keep their permissions.
    let check_modes = matches!(update.target, InstallTarget::Swap(_));
    verify_staged(staged, &update.rebuilt.entries, check_modes)?;
    match &update.target {
        InstallTarget::Installer(installed) => {
            installed.check_unchanged()?;
            let digest = staged_installer_digest(staged, &update.rebuilt.entries)?;
            let mut installer_args: Vec<OsString> = NSIS_SILENT.map(Into::into).into();
            if let Some(flags) = relaunch {
                installer_args.push(NSIS_RELAUNCH.into());
                installer_args.extend_from_slice(flags);
            }
            let args = guard_args(pid, installed, staged, &digest, &installer_args)?;
            launcher.start(&powershell_path(), &args, None)
        }
        InstallTarget::Swap(installed) => {
            let contents = installed.verified_contents()?;
            let path = &installed.path;
            let aside = aside_path(path)?;
            let record_path = record_dir.join(SWAP_RECORD_NAME);
            let record = SwapRecord::for_install(
                pid,
                installed,
                aside.clone(),
                staged.clone(),
                contents.clone(),
            )?;
            let held = installed.hold()?;
            if let Some(file) = held.as_ref() {
                lock_held(file).map_err(Error::Io)?;
            }
            if let Err(error) = write_record(&record_path, &record) {
                if let Some(file) = held.as_ref() {
                    unlock_held(file);
                }
                return Err(error);
            }
            let mut args: Vec<OsString> = vec!["-c".into(), SWAP_SCRIPT.into(), SHELL.into()];
            args.extend([pid.to_string().into(), path.into(), staged.into()]);
            args.push(installed.platform.as_str().into());
            args.push((&installed.executable).into());
            args.extend([
                installed.inode().to_string().into(),
                contents.into(),
                aside.into(),
                record_path.clone().into(),
                record.swap_id.into(),
            ]);
            args.push(relaunch.map_or("", |_| RELAUNCH).into());
            args.extend_from_slice(relaunch.unwrap_or_default());
            let started = launcher.start(Path::new(SHELL), &args, held);
            if started.is_err() {
                if let Ok(Some(file)) = installed.hold() {
                    unlock_held(&file);
                }
                remove_record(&record_path);
            }
            started
        }
    }
    .map_err(Error::Io)
}

#[cfg(test)]
#[path = "install_tests.rs"]
mod tests;
