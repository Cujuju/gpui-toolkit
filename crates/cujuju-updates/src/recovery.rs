//! Recorded Unix swap journal and safe recovery after an interrupted two-rename swap.
use crate::{Result, error::bail, manifest::UpdatePlatform};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
};

/// File inside the updater's owned directory that records an in-flight Unix swap.
pub const SWAP_RECORD_NAME: &str = "pending-swap.json";
const SWAP_RECORD_VERSION: u32 = 1;
/// 48 bits of randomness for `<target>.old.<12-hex>` backup directories.
const ASIDE_RANDOM_BYTES: usize = 6;
/// 64 bits of randomness for unique ASCII hex swap journal IDs.
const SWAP_ID_BYTES: usize = 8;
const MAX_ASIDE_ATTEMPTS: usize = 16;

/// Result of inspecting and recovering an interrupted Unix app swap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SwapRecovery {
    /// No pending swap record exists in the updater directory.
    NothingPending,
    /// The quitting app or swap helper still appears to be running.
    InProgress,
    /// The missing target was restored from the verified backup recorded for that swap.
    Restored { target: PathBuf },
    /// The target already exists (completed swap, newer install, or user file); left untouched.
    TargetExists { target: PathBuf },
    /// The recorded backup is missing, ambiguous, or fails identity checks; left untouched.
    Refused { target: PathBuf, reason: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SwapRecord {
    pub version: u32,
    pub swap_id: String,
    pub app_pid: u32,
    pub target: PathBuf,
    pub aside: PathBuf,
    pub staged: PathBuf,
    pub platform: UpdatePlatform,
    pub executable: PathBuf,
    pub inode: u64,
    pub link: Option<PathBuf>,
    pub contents: String,
}

impl SwapRecord {
    pub(crate) fn for_install(
        app_pid: u32,
        installed: &crate::installed::InstalledApp,
        aside: PathBuf,
        staged: PathBuf,
        contents: String,
    ) -> Result<Self> {
        Ok(Self {
            version: SWAP_RECORD_VERSION,
            swap_id: random_hex::<SWAP_ID_BYTES>()?,
            app_pid,
            target: installed.path.clone(),
            aside,
            staged,
            platform: installed.platform,
            executable: installed.executable.clone(),
            inode: installed.inode(),
            link: installed.link().map(Path::to_path_buf),
            contents,
        })
    }
}

fn random_hex<const N: usize>() -> Result<String> {
    let mut bytes = [0_u8; N];
    getrandom::fill(&mut bytes).map_err(|error| crate::Error::new(error.to_string()))?;
    let mut out = String::with_capacity(N * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    Ok(out)
}

/// Chooses an unused `<target>.old.<hex>` path beside `target` without creating it yet.
pub(crate) fn aside_path(target: &Path) -> Result<PathBuf> {
    let Some(name) = target.file_name() else {
        bail!("{} has no file name", target.display());
    };
    let parent = target.parent().unwrap_or(Path::new("/"));
    for _ in 0..MAX_ASIDE_ATTEMPTS {
        let mut candidate = name.to_os_string();
        candidate.push(".old.");
        candidate.push(random_hex::<ASIDE_RANDOM_BYTES>()?);
        let path = parent.join(candidate);
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(path),
            Ok(_) => continue,
            Err(error) => return Err(error.into()),
        }
    }
    bail!(
        "could not choose a backup folder beside {}",
        target.display()
    )
}

/// Atomically claims and writes the swap journal into the updater's owned directory.
/// Refuses to overwrite an existing journal so another swap's recovery state is never lost.
pub(crate) fn write_record(record_path: &Path, record: &SwapRecord) -> Result<()> {
    if let Some(parent) = record_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(record)
        .map_err(|error| crate::Error::new(format!("could not encode swap record: {error}")))?;
    let tmp_name = format!(
        ".{SWAP_RECORD_NAME}.{}.{}",
        std::process::id(),
        random_hex::<ASIDE_RANDOM_BYTES>()?
    );
    let tmp = record_path
        .parent()
        .unwrap_or(Path::new("."))
        .join(tmp_name);
    let mut options = File::options();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        const OWNER_ONLY: u32 = 0o600;
        options.mode(OWNER_ONLY);
    }
    let write_result = (|| -> io::Result<()> {
        let mut file = options.open(&tmp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        fs::hard_link(&tmp, record_path)
    })();
    let _ = fs::remove_file(&tmp);
    match write_result {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => bail!(
            "another update swap is pending or interrupted at {}; recover it before retrying",
            record_path.display()
        ),
        Err(error) => Err(error.into()),
    }
}

#[cfg(unix)]
pub(crate) fn lock_held(file: &File) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    // SAFETY: `file` is an open file descriptor owned by the caller.
    let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(unix)]
pub(crate) fn unlock_held(file: &File) {
    use std::os::fd::AsRawFd;
    // SAFETY: `file` is an open file descriptor owned by the caller.
    unsafe {
        let _ = libc::flock(file.as_raw_fd(), libc::LOCK_UN);
    }
}

#[cfg(not(unix))]
pub(crate) fn lock_held(_file: &File) -> io::Result<()> {
    Ok(())
}

#[cfg(not(unix))]
pub(crate) fn unlock_held(_file: &File) {}

pub(crate) fn remove_record(record_path: &Path) {
    let _ = fs::remove_file(record_path);
}

fn validate_record(record: &SwapRecord) -> std::result::Result<(), String> {
    if record.version != SWAP_RECORD_VERSION {
        return Err(format!(
            "unsupported swap record version {}",
            record.version
        ));
    }
    if record.swap_id.is_empty() || !record.swap_id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("swap record has an invalid swap_id".into());
    }
    if !matches!(
        record.platform,
        UpdatePlatform::Linux | UpdatePlatform::Darwin
    ) {
        return Err("swap record is not for a Unix swap".into());
    }
    if !record.target.is_absolute() || !record.aside.is_absolute() {
        return Err("swap record paths must be absolute".into());
    }
    if record.aside == record.target || record.aside.parent() != record.target.parent() {
        return Err("swap backup path is not a sibling of the target".into());
    }
    let Some(target_name) = record.target.file_name().and_then(|n| n.to_str()) else {
        return Err("swap target has no valid file name".into());
    };
    let Some(aside_name) = record.aside.file_name().and_then(|n| n.to_str()) else {
        return Err("swap backup has no valid file name".into());
    };
    let prefix = format!("{target_name}.old.");
    if !aside_name.starts_with(&prefix) || aside_name.len() == prefix.len() {
        return Err("swap backup name does not match the target".into());
    }
    Ok(())
}

/// Checks for a recorded interrupted Unix swap in `update_dir` and restores only the verified
/// previous app when the target is missing. Never scans for arbitrary `.old.*` backups and never
/// overwrites an existing target or unrelated user files.
pub fn recover_interrupted_swap(update_dir: &Path) -> Result<SwapRecovery> {
    let record_path = update_dir.join(SWAP_RECORD_NAME);
    let bytes = match fs::read(&record_path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Ok(SwapRecovery::NothingPending);
        }
        Err(error) => return Err(error.into()),
    };
    let record: SwapRecord = serde_json::from_slice(&bytes)
        .map_err(|error| crate::Error::new(format!("invalid swap record: {error}")))?;
    if let Err(reason) = validate_record(&record) {
        return Ok(SwapRecovery::Refused {
            target: record.target,
            reason,
        });
    }
    #[cfg(not(unix))]
    {
        Ok(SwapRecovery::Refused {
            target: record.target,
            reason: "Unix swap recovery is not supported on this OS".into(),
        })
    }
    #[cfg(unix)]
    {
        unix::recover(&record_path, record)
    }
}

#[cfg(unix)]
mod unix {
    use super::*;
    use crate::{bundle::INFO_PLIST, installed};
    use std::{ffi::CString, os::unix::fs::MetadataExt};

    /// True when `pid` is alive and owned by the current user (`kill(pid, 0) == 0`).
    fn pid_alive_owned(pid: u32) -> bool {
        let Ok(pid) = i32::try_from(pid) else {
            return false;
        };
        if pid <= 0 {
            return false;
        }
        // SAFETY: `kill(pid, 0)` sends no signal; it only checks process existence and ownership.
        unsafe { libc::kill(pid, 0) == 0 }
    }

    fn helper_alive(aside: &Path) -> bool {
        let pid_path = aside.join("pid");
        let Ok(meta) = fs::symlink_metadata(&pid_path) else {
            return false;
        };
        if !meta.is_file() {
            return false;
        }
        let Ok(text) = fs::read_to_string(&pid_path) else {
            return false;
        };
        let Ok(pid) = text.trim().parse::<u32>() else {
            return false;
        };
        pid != 0 && pid != std::process::id() && pid_alive_owned(pid)
    }

    fn verify_backup(old: &Path, record: &SwapRecord) -> std::result::Result<(), String> {
        let meta = fs::symlink_metadata(old)
            .map_err(|error| format!("recorded backup is missing ({error})"))?;
        if meta.ino() != record.inode {
            return Err("recorded backup inode does not match the running app".into());
        }
        if let Some(expected_link) = &record.link {
            if !meta.is_symlink() {
                return Err("recorded backup is no longer a symlink".into());
            }
            let actual = fs::read_link(old)
                .map_err(|error| format!("could not read backup symlink ({error})"))?;
            if actual != *expected_link {
                return Err("recorded backup symlink target changed".into());
            }
            let referent = if expected_link.is_absolute() {
                expected_link.clone()
            } else {
                record
                    .target
                    .parent()
                    .unwrap_or(Path::new("/"))
                    .join(expected_link)
            };
            if !referent.join(INFO_PLIST).is_file() || !referent.join(&record.executable).is_file()
            {
                return Err("recorded linked bundle referent is missing or invalid".into());
            }
            let actual_contents =
                installed::contents(record.platform, &referent, &record.executable).map_err(
                    |error| format!("could not verify linked bundle contents ({error})"),
                )?;
            if actual_contents != record.contents {
                return Err("recorded linked bundle referent changed".into());
            }
            return Ok(());
        }
        if meta.is_symlink() {
            return Err("recorded backup became a symlink".into());
        }
        match record.platform {
            UpdatePlatform::Linux => {
                if !meta.is_file() {
                    return Err("recorded Linux backup is not a regular file".into());
                }
            }
            UpdatePlatform::Darwin => {
                if !meta.is_dir()
                    || !old.join(INFO_PLIST).is_file()
                    || !old.join(&record.executable).is_file()
                {
                    return Err("recorded macOS backup is not this app's bundle".into());
                }
            }
            UpdatePlatform::Win32 => return Err("not a Unix swap".into()),
        }
        let actual = installed::contents(record.platform, old, &record.executable)
            .map_err(|error| format!("could not verify backup contents ({error})"))?;
        if actual != record.contents {
            return Err("recorded backup contents do not match the running app".into());
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn rename_noreplace(from: &Path, to: &Path) -> io::Result<()> {
        use std::os::unix::ffi::OsStrExt;
        let src = CString::new(from.as_os_str().as_bytes())
            .map_err(|_| io::Error::from(ErrorKind::InvalidInput))?;
        let dst = CString::new(to.as_os_str().as_bytes())
            .map_err(|_| io::Error::from(ErrorKind::InvalidInput))?;
        // SAFETY: `src` and `dst` are valid NUL-terminated paths.
        let rc = unsafe {
            libc::syscall(
                libc::SYS_renameat2,
                libc::AT_FDCWD,
                src.as_ptr(),
                libc::AT_FDCWD,
                dst.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        };
        if rc == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if matches!(
            error.raw_os_error(),
            Some(libc::ENOSYS | libc::EINVAL | libc::EOPNOTSUPP)
        ) {
            return Err(io::Error::new(
                ErrorKind::Unsupported,
                "filesystem does not support atomic no-overwrite rename",
            ));
        }
        Err(error)
    }

    #[cfg(target_os = "macos")]
    fn rename_noreplace(from: &Path, to: &Path) -> io::Result<()> {
        use std::os::unix::ffi::OsStrExt;
        let src = CString::new(from.as_os_str().as_bytes())
            .map_err(|_| io::Error::from(ErrorKind::InvalidInput))?;
        let dst = CString::new(to.as_os_str().as_bytes())
            .map_err(|_| io::Error::from(ErrorKind::InvalidInput))?;
        // SAFETY: `src` and `dst` are valid NUL-terminated paths.
        let rc = unsafe { libc::renamex_np(src.as_ptr(), dst.as_ptr(), libc::RENAME_EXCL) };
        if rc == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if matches!(
            error.raw_os_error(),
            Some(libc::ENOSYS | libc::EINVAL | libc::ENOTSUP)
        ) {
            return Err(io::Error::new(
                ErrorKind::Unsupported,
                "filesystem does not support atomic no-overwrite rename",
            ));
        }
        Err(error)
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    fn rename_noreplace(_from: &Path, _to: &Path) -> io::Result<()> {
        Err(io::Error::new(
            ErrorKind::Unsupported,
            "atomic no-overwrite rename is not supported on this OS",
        ))
    }

    fn is_flock_held(path: &Path) -> bool {
        use std::os::{fd::AsRawFd, unix::fs::OpenOptionsExt};
        let Ok(meta) = fs::symlink_metadata(path) else {
            return false;
        };
        if !meta.is_file() && !meta.is_dir() {
            return false;
        }
        let Ok(file) = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(path)
        else {
            return false;
        };
        // SAFETY: `file` is a valid open descriptor; non-blocking flock probes without waiting.
        let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if rc == 0 {
            unsafe {
                let _ = libc::flock(file.as_raw_fd(), libc::LOCK_UN);
            }
            false
        } else {
            io::Error::last_os_error().kind() == ErrorKind::WouldBlock
        }
    }

    /// True if the swap helper still holds the target open via its inherited `stdin` flock.
    fn held_lock_active(record: &SwapRecord) -> bool {
        if is_flock_held(&record.target)
            || is_flock_held(&record.aside.join("app"))
            || is_flock_held(&record.aside.join("new"))
        {
            return true;
        }
        if let Some(link) = &record.link {
            let referent = if link.is_absolute() {
                link.clone()
            } else {
                record.target.parent().unwrap_or(Path::new("/")).join(link)
            };
            if is_flock_held(&referent) {
                return true;
            }
        }
        false
    }

    /// Removes `record_path` only if it still holds the same `swap_id`.
    fn retire_owned_record(record_path: &Path, expected_swap_id: &str) {
        let Ok(bytes) = fs::read(record_path) else {
            return;
        };
        let Ok(current) = serde_json::from_slice::<SwapRecord>(&bytes) else {
            return;
        };
        if current.swap_id == expected_swap_id {
            remove_record(record_path);
        }
    }

    pub(super) fn recover(record_path: &Path, record: SwapRecord) -> Result<SwapRecovery> {
        // Hold an exclusive lock on the journal file for the entire recovery decision so
        // concurrent recovery calls serialize and verify identity before retiring the record.
        let journal = match File::open(record_path) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Ok(SwapRecovery::NothingPending);
            }
            Err(error) => return Err(error.into()),
        };
        if let Err(error) = lock_held(&journal) {
            if error.kind() == ErrorKind::WouldBlock {
                return Ok(SwapRecovery::InProgress);
            }
            return Err(error.into());
        }

        let me = std::process::id();
        if (record.app_pid != 0 && record.app_pid != me && pid_alive_owned(record.app_pid))
            || helper_alive(&record.aside)
            || held_lock_active(&record)
            || helper_alive(&record.aside)
        {
            return Ok(SwapRecovery::InProgress);
        }
        match fs::symlink_metadata(&record.target) {
            Ok(_) => {
                // Swap is no longer running and the target already exists; retire the inactive
                // journal so future updates are not blocked while preserving both target and aside.
                retire_owned_record(record_path, &record.swap_id);
                return Ok(SwapRecovery::TargetExists {
                    target: record.target,
                });
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        match fs::symlink_metadata(&record.aside) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => {
                return Ok(SwapRecovery::Refused {
                    target: record.target,
                    reason: "recorded backup folder is not a directory".into(),
                });
            }
            Err(error) => {
                return Ok(SwapRecovery::Refused {
                    target: record.target,
                    reason: format!("recorded backup folder is missing ({error})"),
                });
            }
        }
        let old = record.aside.join("app");
        if let Err(reason) = verify_backup(&old, &record) {
            return Ok(SwapRecovery::Refused {
                target: record.target,
                reason,
            });
        }
        match rename_noreplace(&old, &record.target) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                retire_owned_record(record_path, &record.swap_id);
                return Ok(SwapRecovery::TargetExists {
                    target: record.target,
                });
            }
            Err(error) => return Err(error.into()),
        }
        // Clean only known swap artifacts; `remove_dir` preserves any unexpected files in `aside`.
        let pid_path = record.aside.join("pid");
        if fs::symlink_metadata(&pid_path).is_ok_and(|meta| meta.is_file()) {
            let _ = fs::remove_file(&pid_path);
        }
        let new_path = record.aside.join("new");
        if fs::symlink_metadata(&new_path).is_ok()
            && fs::symlink_metadata(&record.staged)
                .is_err_and(|error| error.kind() == ErrorKind::NotFound)
            && record.staged.parent().is_some_and(Path::is_dir)
        {
            let _ = rename_noreplace(&new_path, &record.staged);
        }
        let _ = fs::remove_dir(&record.aside);
        retire_owned_record(record_path, &record.swap_id);
        Ok(SwapRecovery::Restored {
            target: record.target,
        })
    }
}

#[cfg(all(test, unix))]
#[path = "recovery_tests.rs"]
mod tests;
