//! The app being updated, as it was when the updater was created.
use crate::{
    Result,
    bundle::{INFO_PLIST, identifier},
    cksum::cksum,
    error::bail,
    hash::sha512_reader,
    install::WINDOWS_SEED_NAME,
    manifest::UpdatePlatform,
};
use std::{
    fs::{self, File, Metadata},
    io,
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

/// Changes when a file is replaced or rewritten. Folders keep only their identity.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Stamp {
    inode: u64,
    written: Option<Written>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Written {
    size: u64,
    modified: Option<SystemTime>,
    /// Unix change time. Copying tools can restore the modification time but not this.
    #[cfg(unix)]
    changed: (i64, i64),
}

impl Stamp {
    fn new(metadata: &Metadata) -> Self {
        #[cfg(unix)]
        let inode = std::os::unix::fs::MetadataExt::ino(metadata);
        // Swaps run on Unix only. Elsewhere the size and time are enough for tests.
        #[cfg(not(unix))]
        let inode = 0;
        let written = metadata.is_file().then(|| Written {
            size: metadata.len(),
            modified: metadata.modified().ok(),
            #[cfg(unix)]
            changed: {
                use std::os::unix::fs::MetadataExt;
                (metadata.ctime(), metadata.ctime_nsec())
            },
        });
        Self { inode, written }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Seen {
    path: Stamp,
    /// Where the path points, when it is a link to a bundle.
    link: Option<PathBuf>,
    executable: Option<Stamp>,
    plist: Vec<u8>,
}

/// A macOS bundle or Linux AppImage. A manual reinstall makes it differ from the running app.
#[derive(Clone, Debug)]
pub(crate) struct InstalledApp {
    pub platform: UpdatePlatform,
    pub path: PathBuf,
    /// The app's executable inside a bundle. Empty for an AppImage.
    pub executable: PathBuf,
    /// Updates must carry the same one. None in bundles that never had one.
    pub identifier: Option<String>,
    seen: Seen,
    /// Kept open so the file system can't give a replacement the same inode.
    #[cfg(unix)]
    held: Arc<File>,
    #[cfg(not(unix))]
    held: Option<Arc<File>>,
}

fn look(platform: UpdatePlatform, path: &Path, executable: &Path) -> Result<Seen> {
    let metadata = fs::symlink_metadata(path);
    let bundle = platform == UpdatePlatform::Darwin;
    if !bundle && !metadata.as_ref().is_ok_and(Metadata::is_file) {
        bail!("{} is not an AppImage file", path.display());
    }
    let program = path.join(executable);
    if bundle && (!path.join(INFO_PLIST).is_file() || !program.is_file()) {
        bail!("{} is not this app's bundle", path.display());
    }
    let mut seen = Seen {
        path: Stamp::new(&metadata?),
        link: fs::read_link(path).ok(),
        executable: None,
        plist: Vec::new(),
    };
    if bundle {
        seen.executable = Some(Stamp::new(&fs::metadata(program)?));
        seen.plist = fs::read(path.join(INFO_PLIST))?;
    }
    Ok(seen)
}

/// Checksums in the form the swap script prints: an AppImage, or a bundle's plist and executable.
pub(crate) fn contents(platform: UpdatePlatform, path: &Path, executable: &Path) -> Result<String> {
    let sum = |file: &Path| cksum(File::open(file)?);
    if platform != UpdatePlatform::Darwin {
        return sum(path);
    }
    let plist = sum(&path.join(INFO_PLIST))?;
    Ok(format!("{plist}\n{}", sum(&path.join(executable))?))
}

impl InstalledApp {
    pub fn open(platform: UpdatePlatform, path: PathBuf, executable: PathBuf) -> Result<Self> {
        let seen = look(platform, &path, &executable)?;
        let identifier = match platform {
            UpdatePlatform::Darwin => identifier(&path)?,
            _ => None,
        };
        Ok(Self {
            #[cfg(unix)]
            held: Arc::new(File::open(&path)?),
            #[cfg(not(unix))]
            held: None,
            platform,
            path,
            executable,
            identifier,
            seen,
        })
    }

    /// The running app's checksums. Refuses anything else at its path.
    pub fn verified_contents(&self) -> Result<String> {
        self.check_unchanged()?;
        let contents = contents(self.platform, &self.path, &self.executable)?;
        // Again, so a change while reading can't pass as the app.
        self.check_unchanged()?;
        Ok(contents)
    }

    fn check_unchanged(&self) -> Result<()> {
        if look(self.platform, &self.path, &self.executable)? != self.seen {
            let path = self.path.display();
            bail!("{path} changed while the app was running; open it again to update");
        }
        Ok(())
    }

    pub fn inode(&self) -> u64 {
        self.seen.path.inode
    }

    pub fn link(&self) -> Option<&Path> {
        self.seen.link.as_deref()
    }

    /// For the helper to keep open after this process ends.
    pub fn hold(&self) -> Result<Option<File>> {
        #[cfg(unix)]
        let held = Some(&self.held);
        #[cfg(not(unix))]
        let held = self.held.as_ref();
        Ok(held.map(|file| file.try_clone()).transpose()?)
    }
}

/// Exact size and base64 SHA-512 of a regular file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileDigest {
    pub size: u64,
    pub sha512: String,
}

/// Observed state of `update-seed.bin` beside the installed Windows executable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SeedState {
    Missing,
    File(FileDigest),
    Other,
}

fn file_digest(path: &Path) -> Result<FileDigest> {
    let opened = File::open(path)?;
    let metadata = opened.metadata()?;
    if !metadata.is_file() {
        bail!("{} is not a regular file", path.display());
    }
    let (size, sha512) = sha512_reader(opened)?;
    Ok(FileDigest { size, sha512 })
}

fn matches_digest(path: &Path, expected: &FileDigest) -> Result<bool> {
    let metadata = match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        result => result?,
    };
    if !metadata.is_file() || metadata.len() != expected.size {
        return Ok(false);
    }
    Ok(file_digest(path)? == *expected)
}

fn look_seed(path: &Path) -> Result<SeedState> {
    let metadata = match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(SeedState::Missing),
        result => result?,
    };
    if !metadata.is_file() {
        return Ok(SeedState::Other);
    }
    Ok(SeedState::File(file_digest(path)?))
}

/// A Windows install recorded at updater creation. A manual install changes `exe` or `seed`.
#[derive(Clone, Debug)]
pub(crate) struct WindowsInstall {
    pub exe: PathBuf,
    pub seed: PathBuf,
    exe_digest: FileDigest,
    seed_state: SeedState,
}

impl WindowsInstall {
    pub fn open(exe: PathBuf) -> Result<Self> {
        let metadata = fs::symlink_metadata(&exe);
        if !metadata.as_ref().is_ok_and(Metadata::is_file) {
            bail!("{} is not an installed executable", exe.display());
        }
        let exe_digest = file_digest(&exe)?;
        let seed = exe
            .parent()
            .unwrap_or(Path::new(""))
            .join(WINDOWS_SEED_NAME);
        let seed_state = look_seed(&seed)?;
        Ok(Self {
            exe,
            seed,
            exe_digest,
            seed_state,
        })
    }

    pub fn exe_digest(&self) -> &FileDigest {
        &self.exe_digest
    }

    pub fn seed_state(&self) -> &SeedState {
        &self.seed_state
    }

    /// Refuses to launch a queued installer if the installed app or seed already changed.
    pub fn check_unchanged(&self) -> Result<()> {
        let exe_ok = matches_digest(&self.exe, &self.exe_digest)?;
        let seed_ok = match &self.seed_state {
            SeedState::Missing => matches!(look_seed(&self.seed)?, SeedState::Missing),
            SeedState::Other => matches!(look_seed(&self.seed)?, SeedState::Other),
            SeedState::File(expected) => matches_digest(&self.seed, expected)?,
        };
        if !exe_ok || !seed_ok {
            let path = self.exe.display();
            bail!("{path} changed while the app was running; open it again to update");
        }
        Ok(())
    }
}
