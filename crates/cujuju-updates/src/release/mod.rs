//! Release tooling, run on each OS after packaging.
//! `nightly` signs this OS's update and uploads it to a prerelease. `promote` makes a nightly stable.
mod cli;
mod pack;
mod publish;

pub use crate::manifest::{UpdateFile, UpdateManifest};
pub use cli::run_release_cli;
pub use publish::{nightly, promote};

use crate::{
    Result, UpdatePlatform,
    bundle::{plist_names_version, runnable_executable},
    error::bail,
    hash::{github_digest, sha512},
    index::parse_index,
    signing::{SignedFields, generate_key_pair, parse_private_key, parse_public_key},
    version::Version,
};
pub(crate) use pack::build_index;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File, TryLockError},
    io::Write,
    path::{Path, PathBuf},
};

/// Platform, arch and version in, a path under `dist` out.
pub type UpdateSource = Box<dyn Fn(UpdatePlatform, &str, &str) -> PathBuf>;
/// Platform and version in, paths under `dist` out.
pub type ExtraFiles = Box<dyn Fn(UpdatePlatform, &str) -> Vec<PathBuf>>;

pub struct ReleaseConfig {
    pub app_name: String,
    /// `owner/name` of the public repo whose releases are the updates.
    pub repo: String,
    /// Must match the app's updater option.
    pub signature_context: String,
    /// The packager's output folder.
    pub dist: PathBuf,
    /// Committed. Builds embed it.
    pub public_key_file: PathBuf,
    /// Kept outside the repo.
    pub key_file: PathBuf,
    /// The version being released. It must equal the packaged app's.
    pub version: String,
    /// Architectures per platform. Every platform listed must be published before promotion.
    pub archs: Vec<(UpdatePlatform, Vec<String>)>,
    /// The NSIS installer, AppImage or unpacked .app bundle.
    pub update_source: UpdateSource,
    /// First-install images and other files to upload when present.
    pub extra_files: ExtraFiles,
    /// Tags the release at HEAD, for a releases repo that is also the source repo.
    pub tag_source_commit: bool,
}

const DIST_LOCK: &str = ".update-release.lock";
/// Punctuation that GitHub keeps in asset names. It renames others, which breaks signed names.
const ASSET_NAME_PUNCTUATION: [char; 4] = ['.', '-', '_', '+'];

fn check_asset_name(name: &str) -> Result<()> {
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

fn read_key(path: &Path) -> Result<String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(error) => bail!("can't read {} ({error}); run keygen first", path.display()),
    }
}

/// Creates the key pair once. Installed apps trust it, so an existing key is never replaced.
pub fn keygen(config: &ReleaseConfig) -> Result<()> {
    let key_file = &config.key_file;
    if key_file.exists() {
        bail!(
            "{} already exists; installed apps trust it, so it is never replaced here",
            key_file.display()
        );
    }
    let (private, public) = generate_key_pair()?;
    if let Some(dir) = key_file.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut options = File::options();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        const OWNER_ONLY: u32 = 0o600;
        options.mode(OWNER_ONLY);
    }
    options.open(key_file)?.write_all(private.as_bytes())?;
    fs::write(&config.public_key_file, public)?;
    Ok(())
}

/// Checks every platform, so all of them publish and promote from one valid config.
fn check_platforms(config: &ReleaseConfig) -> Result<()> {
    if config.archs.is_empty() {
        bail!("the release config lists no platforms");
    }
    for (i, (platform, archs)) in config.archs.iter().enumerate() {
        let name = platform.as_str();
        if config.archs[..i].iter().any(|(other, _)| other == platform) {
            bail!("the release config lists {name} twice");
        }
        if archs.is_empty() {
            bail!("the release config lists no architectures for {name}");
        }
        for (j, arch) in archs.iter().enumerate() {
            // Their files would share a name on Windows and macOS disks.
            let repeated = archs[..j].iter().any(|a| a.eq_ignore_ascii_case(arch));
            if arch.is_empty() || repeated {
                bail!("the release config lists an empty or repeated architecture: {arch:?}");
            }
            check_asset_name(&platform.index_name(arch))?;
        }
    }
    Ok(())
}

/// Holds `dist` for one command. The system also releases it when the process ends.
struct DistLock(File);

impl Drop for DistLock {
    fn drop(&mut self) {
        // Closing isn't enough: a process another thread is starting may briefly share the file.
        let _ = self.0.unlock();
    }
}

/// Generated files have fixed names, so one command at a time may use `dist`.
fn lock_dist(dist: &Path) -> Result<DistLock> {
    let mut options = File::options();
    options.create(true).truncate(false).write(true);
    let file = options.open(dist.join(DIST_LOCK))?;
    match file.try_lock() {
        Ok(()) => Ok(DistLock(file)),
        Err(TryLockError::WouldBlock) => {
            bail!("another release command is using {}", dist.display())
        }
        Err(TryLockError::Error(error)) => Err(error.into()),
    }
}

/// Signs one platform's updates and writes their indexes and packs to `dist`.
pub fn build_manifest(config: &ReleaseConfig, platform: UpdatePlatform) -> Result<UpdateManifest> {
    let _lock = lock_dist(&config.dist)?;
    Ok(sign_updates(config, platform)?.manifest)
}

struct SignedUpdates {
    manifest: UpdateManifest,
    /// GitHub's digest of each index and pack by asset name, taken from the signed bytes.
    digests: BTreeMap<String, String>,
}

/// `build_manifest` for a caller that holds the lock.
fn sign_updates(config: &ReleaseConfig, platform: UpdatePlatform) -> Result<SignedUpdates> {
    check_platforms(config)?;
    let Some((_, archs)) = config.archs.iter().find(|(p, _)| *p == platform) else {
        bail!(
            "the release config builds nothing for {}",
            platform.as_str()
        );
    };
    let version = &config.version;
    if Version::parse(version).is_none() {
        bail!("{version} is not a dotted number version");
    }
    let key = parse_private_key(&read_key(&config.key_file)?)?;
    let public_pem = read_key(&config.public_key_file)?;
    if parse_public_key(&public_pem)? != key.verifying_key() {
        bail!(
            "{} is not the public half of {}",
            config.public_key_file.display(),
            config.key_file.display()
        );
    }
    let (mut files, mut digests) = (Vec::new(), BTreeMap::new());
    for arch in archs {
        let source = config
            .dist
            .join((config.update_source)(platform, arch, version));
        check_source(&source, platform, arch, version)?;
        let built = build_index(&source, platform, arch, &config.dist)?;
        check_asset_name(&built.index.pack)?;
        let name = platform.index_name(arch);
        // Installed apps read the index the same way.
        parse_index(&built.bytes)?;
        let (size, sha512) = (built.bytes.len() as u64, sha512(&built.bytes));
        digests.insert(built.index.pack, built.pack_digest);
        digests.insert(name.clone(), github_digest(&Sha256::digest(&built.bytes)));
        let fields = SignedFields {
            context: &config.signature_context,
            version,
            platform,
            arch,
            name: &name,
            sha512: &sha512,
            size,
        };
        let signature = fields.sign(&key);
        // Checked with the committed key: what is uploaded is what installed apps accept.
        fields.verify(&public_pem, &signature)?;
        files.push(UpdateFile {
            arch: arch.clone(),
            name,
            sha512,
            size,
            signature,
        });
    }
    Ok(SignedUpdates {
        manifest: UpdateManifest {
            version: version.clone(),
            platform,
            files,
        },
        digests,
    })
}

fn check_source(source: &Path, platform: UpdatePlatform, arch: &str, version: &str) -> Result<()> {
    let shown = source.display();
    let platform_name = platform.as_str();
    let Ok(metadata) = fs::symlink_metadata(source) else {
        bail!("{shown} is missing; package {platform_name} {arch} first");
    };
    let (extension, right_kind) = match platform {
        UpdatePlatform::Win32 => ("exe", metadata.is_file()),
        UpdatePlatform::Linux => ("AppImage", metadata.is_file()),
        UpdatePlatform::Darwin => ("app", metadata.is_dir()),
    };
    if !right_kind || source.extension().is_none_or(|e| e != extension) {
        bail!("{shown}: {platform_name} updates require .{extension}, not a link");
    }
    if metadata.is_file() && metadata.len() == 0 {
        bail!("{shown} is empty");
    }
    if platform == UpdatePlatform::Darwin && !plist_names_version(&source.join("Contents"), version)
    {
        bail!("{shown} is not version {version}");
    }
    if platform == UpdatePlatform::Darwin && runnable_executable(&source.join("Contents")).is_none()
    {
        bail!("{shown} has no runnable CFBundleExecutable");
    }
    Ok(())
}

#[cfg(test)]
mod tests;
