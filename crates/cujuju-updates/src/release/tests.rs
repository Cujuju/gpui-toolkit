use super::*;
use crate::{
    fixtures::{CONTEXT, plist, plist_with, pseudo_random_bytes, version_entry},
    hash,
    index::{decompress_chunk, parse_index},
    manifest::{MAX_METADATA_BYTES, UPDATE_PLATFORMS as PLATFORMS},
    sync::set_mode,
};
use cujuju_core::process::{CommandError, CommandRunner};
use serde_json::json;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
};
use tempfile::TempDir;

const VERSION: &str = "1.2.3";
const EXTRA: &str = "first-install.zip";

fn archs(platform: UpdatePlatform) -> &'static [&'static str] {
    match platform {
        UpdatePlatform::Darwin => &["arm64", "x64"],
        _ => &["x64"],
    }
}

fn source(platform: UpdatePlatform, arch: &str) -> PathBuf {
    match platform {
        UpdatePlatform::Darwin => Path::new(arch).join("App.app"),
        UpdatePlatform::Win32 => format!("App-{arch}.exe").into(),
        UpdatePlatform::Linux => format!("App-{arch}.AppImage").into(),
    }
}

fn config(dir: &Path, platform: UpdatePlatform) -> ReleaseConfig {
    ReleaseConfig {
        app_name: "App".into(),
        repo: "me/app".into(),
        signature_context: CONTEXT.into(),
        dist: dir.into(),
        public_key_file: dir.join("public.pem"),
        key_file: dir.join("key").join("private.pem"),
        version: VERSION.into(),
        archs: vec![(
            platform,
            archs(platform).iter().map(|&a| a.into()).collect(),
        )],
        update_source: Box::new(|platform, arch, _| source(platform, arch)),
        extra_files: Box::new(|_, _| vec![EXTRA.into(), "absent.zip".into()]),
        tag_source_commit: true,
    }
}

fn write_sources(config: &ReleaseConfig, platform: UpdatePlatform, bytes: &[u8]) {
    for arch in archs(platform) {
        let source = config.dist.join(source(platform, arch));
        if platform == UpdatePlatform::Darwin {
            let contents = source.join("Contents");
            fs::create_dir_all(&contents).unwrap();
            fs::write(contents.join("Info.plist"), plist(VERSION)).unwrap();
            fs::create_dir_all(contents.join("MacOS")).unwrap();
            let executable = contents.join("MacOS").join("App");
            fs::write(&executable, bytes).unwrap();
            set_mode(&executable, 0o755).unwrap();
        } else {
            fs::write(source, bytes).unwrap();
        }
    }
    fs::write(config.dist.join(EXTRA), bytes).unwrap();
}

type Rival = Box<dyn FnOnce(&FakeGitHubCli)>;

/// git and gh against an in-memory release. Checks every manifest when it is uploaded.
struct FakeGitHubCli {
    public_key: String,
    exists: Cell<bool>,
    draft: Cell<bool>,
    prerelease: Cell<bool>,
    dirty: Cell<bool>,
    pushed: Cell<bool>,
    offline: Cell<bool>,
    stable: Cell<Option<&'static str>>,
    assets: RefCell<BTreeMap<String, Vec<u8>>>,
    /// The next upload of this asset fails once.
    fail: RefCell<Option<String>>,
    /// Stored with other contents than the ones sent.
    garble: RefCell<Option<String>>,
    writes: RefCell<Vec<Vec<String>>>,
    /// Runs once, right after the next look at the release.
    rival: RefCell<Option<Rival>>,
}

impl FakeGitHubCli {
    fn new(public_key: String, exists: bool) -> Self {
        Self {
            public_key,
            exists: Cell::new(exists),
            draft: Cell::new(false),
            prerelease: Cell::new(true),
            dirty: Cell::new(false),
            pushed: Cell::new(true),
            offline: Cell::new(false),
            stable: Cell::new(None),
            assets: RefCell::default(),
            fail: RefCell::default(),
            garble: RefCell::default(),
            writes: RefCell::default(),
            rival: RefCell::default(),
        }
    }

    /// Everything a manifest names must already be uploaded, signed and complete.
    fn check_manifest(&self, platform: UpdatePlatform, json: &[u8]) {
        let assets = self.assets.borrow();
        let manifest: UpdateManifest = serde_json::from_slice(json).unwrap();
        assert_eq!(manifest.platform, platform);
        for file in &manifest.files {
            let index = &assets[&file.name];
            assert_eq!(hash::sha512(index), file.sha512);
            let fields = SignedFields {
                context: CONTEXT,
                version: &manifest.version,
                platform,
                arch: &file.arch,
                name: &file.name,
                sha512: &file.sha512,
                size: file.size,
            };
            fields.verify(&self.public_key, &file.signature).unwrap();
            let index = parse_index(index).unwrap();
            let pack = &assets[&index.pack];
            for chunk in &index.chunks {
                let bytes = &pack[chunk.offset as usize..][..chunk.size as usize];
                let raw = if chunk.compressed {
                    decompress_chunk(bytes, chunk.length).unwrap()
                } else {
                    bytes.into()
                };
                assert_eq!(hash::sha256(&raw), chunk.hash);
            }
        }
        assert!(assets.contains_key(EXTRA));
    }

    fn upload(&self, files: &[&str]) -> std::result::Result<(), String> {
        let name = |file: &str| {
            let name = Path::new(file).file_name().unwrap();
            name.to_str().unwrap().to_owned()
        };
        let names = files.iter().map(|file| name(file)).collect();
        self.writes.borrow_mut().push(names);
        for file in files {
            let name = name(file);
            if self.fail.borrow_mut().take_if(|f| *f == name).is_some() {
                // GitHub can keep an empty asset after a failed upload.
                self.assets.borrow_mut().insert(name, Vec::new());
                return Err("upload failed".into());
            }
            if self.assets.borrow().contains_key(&name) {
                return Err(format!("asset already exists: {name}"));
            }
            let mut bytes = fs::read(file).unwrap();
            for platform in PLATFORMS {
                if name == platform.manifest_name() {
                    self.check_manifest(platform, &bytes);
                }
            }
            if self.garble.borrow().as_ref() == Some(&name) {
                bytes.push(0);
            }
            self.assets.borrow_mut().insert(name, bytes);
        }
        Ok(())
    }

    fn view(&self, tag: Option<&str>) -> std::result::Result<String, String> {
        if self.offline.get() {
            return Err("could not resolve host".into());
        }
        let missing = || "release not found".to_owned();
        let tag = match tag {
            Some(tag) if self.exists.get() => tag,
            Some(_) => return Err(missing()),
            None => self.stable.get().ok_or_else(missing)?,
        };
        let assets = self.assets.borrow();
        let assets: Vec<_> = assets
            .iter()
            .map(|(name, bytes)| {
                let state = if bytes.is_empty() {
                    "starter"
                } else {
                    "uploaded"
                };
                let digest = (!bytes.is_empty()).then(|| {
                    let hash = hash::decode_base64(&hash::sha256(bytes)).unwrap();
                    let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
                    format!("sha256:{hex}")
                });
                json!({"name": name, "state": state, "size": bytes.len(), "digest": digest})
            })
            .collect();
        let prerelease = self.prerelease.get();
        let view = json!({
            "isDraft": self.draft.get(),
            "isPrerelease": prerelease,
            "tagName": tag,
            "assets": assets,
        });
        Ok(view.to_string())
    }
}

impl CommandRunner for FakeGitHubCli {
    fn run(&self, program: &str, args: &[&str]) -> std::result::Result<String, CommandError> {
        let files = |from: usize| {
            let end = args.iter().position(|arg| *arg == "--repo").unwrap();
            &args[from..end]
        };
        let result = match (program, args) {
            ("git", ["status", ..]) if self.dirty.get() => Ok(" M file".into()),
            ("git", ["status", ..]) => Ok(String::new()),
            ("git", ["branch", ..]) if !self.pushed.get() => Ok(String::new()),
            ("git", ["branch", ..]) => Ok("origin/main".into()),
            ("git", ["rev-parse", "HEAD"]) => Ok("abc123".into()),
            ("gh", ["release", "view", "--repo", ..]) => self.view(None),
            ("gh", ["release", "view", tag, ..]) => {
                let seen = self.view(Some(tag));
                let rival = self.rival.borrow_mut().take();
                if let Some(rival) = rival {
                    rival(self);
                }
                seen
            }
            ("gh", ["release", "create", ..]) if self.exists.get() => {
                Err("a release with the same tag name already exists".into())
            }
            ("gh", ["release", "create", _, ..]) => {
                assert!(args.contains(&"--prerelease") && args.ends_with(&["--target", "abc123"]));
                assert!(files(3).is_empty(), "gh would make a draft first");
                self.exists.set(true);
                Ok(String::new())
            }
            ("gh", ["release", "upload", _, ..]) => {
                assert!(!args.contains(&"--clobber"), "uploads never replace files");
                self.upload(files(3)).map(|()| String::new())
            }
            ("gh", ["release", "download", _, _, _, "--dir", dir, patterns @ ..]) => {
                let assets = self.assets.borrow();
                for name in patterns.iter().filter(|arg| **arg != "--pattern") {
                    if let Some(bytes) = assets.get(*name) {
                        fs::write(Path::new(dir).join(name), bytes).unwrap();
                    }
                }
                Ok(String::new())
            }
            ("gh", ["release", "edit", tag, ..]) => {
                assert!(args.contains(&"--prerelease=false") && args.contains(&"--latest"));
                self.writes.borrow_mut().push(vec![(*tag).into()]);
                self.prerelease.set(false);
                Ok(String::new())
            }
            other => panic!("unexpected command: {other:?}"),
        };
        result.map_err(|message| CommandError {
            command: program.into(),
            message,
        })
    }
}

fn fixture(platform: UpdatePlatform, exists: bool) -> (TempDir, ReleaseConfig, FakeGitHubCli) {
    let dir = tempfile::tempdir().unwrap();
    let config = config(dir.path(), platform);
    keygen(&config).unwrap();
    write_sources(&config, platform, b"initial build");
    let public_key = fs::read_to_string(&config.public_key_file).unwrap();
    (dir, config, FakeGitHubCli::new(public_key, exists))
}

fn message<T>(result: Result<T>) -> String {
    result.err().expect("an error").to_string()
}

#[test]
fn the_manifest_goes_last_and_other_platforms_stay_untouched() {
    for platform in PLATFORMS {
        for exists in [false, true] {
            let (_dir, config, gh) = fixture(platform, exists);
            let completed = ("other-platform.json".to_owned(), b"completed".to_vec());
            gh.assets.borrow_mut().extend([completed.clone()]);
            nightly(&config, platform, &gh, false).unwrap();
            let writes = gh.writes.borrow();
            assert_eq!(writes.len(), 2);
            assert!(!writes[0].contains(&platform.manifest_name()));
            assert_eq!(writes[1], [platform.manifest_name()]);
            assert_eq!(gh.assets.borrow()[&completed.0], completed.1);
        }
    }
}

#[test]
fn unfinished_uploads_can_be_retried_but_not_promoted() {
    for platform in PLATFORMS {
        let pack = match platform {
            UpdatePlatform::Darwin => "update-darwin-arm64.pack".into(),
            _ => source(platform, "x64").to_str().unwrap().to_owned(),
        };
        for failure in [pack, EXTRA.into(), platform.manifest_name()] {
            let (_dir, config, gh) = fixture(platform, false);
            *gh.fail.borrow_mut() = Some(failure);
            let error = message(nightly(&config, platform, &gh, false));
            assert!(error.contains("upload failed"), "{error}");
            let error = message(promote(&config, VERSION, &gh, false));
            assert!(error.contains("has no update for"), "{error}");
            // An empty leftover could also be another publisher's upload in progress.
            gh.writes.borrow_mut().clear();
            let error = message(nightly(&config, platform, &gh, false));
            assert!(error.contains("delete-asset"), "{error}");
            assert!(gh.writes.borrow().is_empty());
            gh.assets.borrow_mut().retain(|_, bytes| !bytes.is_empty());
            let kept = gh.assets.borrow().clone();
            nightly(&config, platform, &gh, false).unwrap();
            let writes = gh.writes.borrow().concat();
            assert_eq!(writes.last(), Some(&platform.manifest_name()));
            assert!(kept.keys().all(|name| !writes.contains(name)));
        }
    }
}

#[test]
fn published_updates_and_stable_releases_never_change() {
    let platform = UpdatePlatform::Win32;
    let (_dir, config, gh) = fixture(platform, false);
    nightly(&config, platform, &gh, false).unwrap();
    let published = gh.assets.borrow().clone();
    write_sources(&config, platform, b"rebuilt");
    assert!(message(nightly(&config, platform, &gh, false)).contains("already has"));
    gh.prerelease.set(false);
    assert!(message(nightly(&config, platform, &gh, false)).contains("already stable"));
    assert_eq!(*gh.assets.borrow(), published);
}

#[test]
fn assets_that_would_replace_each_other_are_never_uploaded() {
    let platform = UpdatePlatform::Win32;
    let (_dir, mut config, gh) = fixture(platform, false);
    let refusal = |config: &ReleaseConfig| message(nightly(config, platform, &gh, false));
    for name in [
        "update-win32.json",
        "update-darwin.json",
        "update-darwin-x64.pack",
    ] {
        fs::write(config.dist.join(name), "extra").unwrap();
        config.extra_files = Box::new(move |_, _| vec![name.into()]);
        assert!(refusal(&config).contains("reserved"), "{name}");
    }
    config.extra_files = Box::new(|_, _| Vec::new());
    config.archs[0].1 = vec!["arm64".into(), "x64".into()];
    config.update_source = Box::new(|_, arch, _| Path::new(arch).join("setup.exe"));
    for arch in ["arm64", "x64"] {
        fs::create_dir(config.dist.join(arch)).unwrap();
        fs::write(config.dist.join(arch).join("setup.exe"), arch).unwrap();
    }
    assert!(refusal(&config).contains("both be uploaded as setup.exe"));
    assert!(gh.writes.borrow().is_empty());
}

#[test]
fn uploaded_files_are_shared_or_refused_but_never_replaced() {
    let (windows, linux) = (UpdatePlatform::Win32, UpdatePlatform::Linux);
    let (_dir, mut config, gh) = fixture(windows, false);
    config.archs.push((linux, vec!["x64".into()]));
    write_sources(&config, linux, b"image");
    nightly(&config, windows, &gh, false).unwrap();
    let published = gh.assets.borrow().clone();
    fs::write(config.dist.join(EXTRA), "linux's own").unwrap();
    let error = message(nightly(&config, linux, &gh, false));
    assert!(error.contains(EXTRA), "{error}");
    assert_eq!(*gh.assets.borrow(), published);
    fs::write(config.dist.join(EXTRA), &published[EXTRA]).unwrap();
    nightly(&config, linux, &gh, false).unwrap();
    promote(&config, VERSION, &gh, false).unwrap();
}

/// The rival's update is checked against its manifest when that is uploaded.
#[test]
fn publishers_that_overlap_never_change_a_finished_update() {
    let (windows, linux) = (UpdatePlatform::Win32, UpdatePlatform::Linux);
    for (exists, rival_platform) in [(true, windows), (false, windows), (true, linux)] {
        let (_dir, config, gh) = fixture(windows, exists);
        let (_rival_dir, mut rival, _) = fixture(rival_platform, false);
        for (ours, theirs) in [
            (&config.key_file, &rival.key_file),
            (&config.public_key_file, &rival.public_key_file),
        ] {
            fs::copy(ours, theirs).unwrap();
        }
        rival.tag_source_commit = true;
        write_sources(&rival, rival_platform, b"built by someone else");
        *gh.rival.borrow_mut() = Some(Box::new(move |gh| {
            nightly(&rival, rival_platform, gh, false).unwrap();
        }));
        let error = message(nightly(&config, windows, &gh, false));
        assert!(error.contains("already exists"), "{error}");
        let assets = gh.assets.borrow().clone();
        gh.check_manifest(rival_platform, &assets[&rival_platform.manifest_name()]);
        assert_eq!(assets[EXTRA], b"built by someone else");
        assert_eq!(
            assets.contains_key(&windows.manifest_name()),
            rival_platform == windows
        );
    }
}

#[test]
fn one_release_command_at_a_time_uses_the_output_folder() {
    let platform = UpdatePlatform::Win32;
    let (dir, publisher, gh) = fixture(platform, true);
    let mut other = config(dir.path(), platform);
    other.version = "2.0.0".into();
    *gh.rival.borrow_mut() = Some(Box::new(move |gh| {
        let error = message(nightly(&other, platform, gh, true));
        assert!(error.contains("another release command"), "{error}");
        let error = message(build_manifest(&other, platform));
        assert!(error.contains("another release command"), "{error}");
    }));
    // The upload checks that the manifest matches what it names.
    nightly(&publisher, platform, &gh, false).unwrap();
    assert!(gh.rival.borrow().is_none());
    // A process that another thread starts can briefly share the lock file.
    let lock = lock_dist(dir.path()).unwrap();
    let _shared = lock.0.try_clone().unwrap();
    drop(lock);
    build_manifest(&publisher, platform).unwrap();
}

#[test]
fn a_file_that_changes_before_its_upload_withholds_the_manifest() {
    let platform = UpdatePlatform::Win32;
    let (dir, config, gh) = fixture(platform, true);
    let installer = dir.path().join(source(platform, "x64"));
    *gh.rival.borrow_mut() = Some(Box::new(move |_| {
        fs::write(installer, "repackaged").unwrap()
    }));
    assert!(message(nightly(&config, platform, &gh, false)).contains("withheld"));
    assert!(!gh.assets.borrow().contains_key(&platform.manifest_name()));
}

#[test]
fn files_repackaged_after_signing_are_never_uploaded() {
    for platform in PLATFORMS {
        let archs = config(Path::new(""), platform).archs[0].1.clone();
        let index = platform.index_name(&archs[0]);
        let pack = match platform {
            UpdatePlatform::Darwin => format!("update-darwin-{}.pack", archs[0]).into(),
            _ => source(platform, &archs[0]),
        };
        for name in [pack, index.into()] {
            let (dir, mut config, gh) = fixture(platform, true);
            let signed = dir.path().join(name);
            // Runs between signing and the first upload.
            config.extra_files = Box::new(move |_, _| {
                let mut bytes = fs::read(&signed).unwrap();
                bytes.push(0);
                fs::write(&signed, bytes).unwrap();
                Vec::new()
            });
            let error = message(nightly(&config, platform, &gh, false));
            assert!(error.contains("changed after it was signed"), "{error}");
            assert!(gh.writes.borrow().is_empty());
        }
    }
}

#[test]
fn only_the_manifest_that_was_generated_is_published() {
    let platform = UpdatePlatform::Win32;
    let manifest = platform.manifest_name();
    let (dir, config, gh) = fixture(platform, true);
    let rewritten = dir.path().join(&manifest);
    *gh.rival.borrow_mut() = Some(Box::new(move |_| fs::write(rewritten, "{}").unwrap()));
    // The upload checks the manifest.
    nightly(&config, platform, &gh, false).unwrap();
    assert_eq!(fs::read(dir.path().join(&manifest)).unwrap(), b"{}");

    let (_dir, config, gh) = fixture(platform, true);
    *gh.garble.borrow_mut() = Some(manifest.clone());
    let error = message(nightly(&config, platform, &gh, false));
    assert!(error.contains("isn't the one just signed"), "{error}");
    let error = message(promote(&config, VERSION, &gh, false));
    assert!(error.contains("malformed"), "{error}");
    assert!(gh.prerelease.get());
}

#[test]
fn uploads_are_the_files_resolved_while_signing() {
    let platform = UpdatePlatform::Win32;
    let (dir, mut config, gh) = fixture(platform, true);
    for name in ["A.exe", "B.exe"] {
        fs::write(dir.path().join(name), name).unwrap();
    }
    let calls = Cell::new(0);
    config.update_source = Box::new(move |_, _, _| {
        let first = calls.replace(calls.get() + 1) == 0;
        if first { "A.exe" } else { "B.exe" }.into()
    });
    nightly(&config, platform, &gh, false).unwrap();
    assert!(gh.assets.borrow().contains_key("A.exe"));

    let (dir, mut config, gh) = fixture(platform, true);
    config.archs = vec![(platform, vec!["x64".into(), "arm64".into()])];
    let shared = dir.path().join("A.exe");
    config.update_source = Box::new(move |_, arch, _| {
        fs::write(&shared, arch).unwrap();
        "A.exe".into()
    });
    let error = message(nightly(&config, platform, &gh, false));
    assert!(error.contains("changed after it was signed"), "{error}");
    assert!(gh.writes.borrow().is_empty());
}

#[test]
fn paths_that_gh_would_misread_are_never_uploaded() {
    let platform = UpdatePlatform::Win32;
    let (dir, mut config, gh) = fixture(platform, false);
    // GitHub and gh turn repeated dots into one, which would replace the shorter name.
    let aliases = ["App-x64..exe", "update-linux..json"];
    let syntax = ["update-linux.json#notes", "update-[l]inux.json", "-extra"];
    for name in aliases.into_iter().chain(syntax) {
        fs::write(config.dist.join(name), "extra").unwrap();
        config.extra_files = Box::new(move |_, _| vec![name.into()]);
        let error = message(nightly(&config, platform, &gh, false));
        assert!(error.contains("GitHub renames assets"), "{error}");
    }
    config.extra_files = Box::new(|_, _| Vec::new());
    config.dist = dir.path().join("build#1");
    fs::create_dir(&config.dist).unwrap();
    fs::write(config.dist.join("App-x64.exe"), "app").unwrap();
    let error = message(nightly(&config, platform, &gh, false));
    assert!(error.contains("gh would misread"), "{error}");
    assert!(gh.writes.borrow().is_empty());
}

#[test]
fn a_nightly_names_one_pushed_commit() {
    let platform = UpdatePlatform::Win32;
    let (_dir, config, gh) = fixture(platform, false);
    gh.dirty.set(true);
    assert!(message(nightly(&config, platform, &gh, false)).contains("uncommitted"));
    gh.dirty.set(false);
    gh.pushed.set(false);
    assert!(message(nightly(&config, platform, &gh, false)).contains("not pushed"));
    assert!(gh.writes.borrow().is_empty());
}

#[test]
fn promotion_needs_a_complete_newer_nightly() {
    let platform = UpdatePlatform::Win32;
    let (_dir, config, gh) = fixture(platform, false);
    let attempt = |version: &str| promote(&config, version, &gh, false);
    assert!(message(attempt("v1.2.3")).contains("does not exist"));
    nightly(&config, platform, &gh, false).unwrap();
    gh.writes.borrow_mut().clear();
    for stable in ["v1.2.3", "v1.10.0"] {
        gh.stable.set(Some(stable));
        assert!(message(attempt(VERSION)).contains("is not newer"));
    }
    gh.stable.set(Some("v1.2.2"));
    gh.draft.set(true);
    assert!(message(attempt(VERSION)).contains("unpublished draft"));
    assert!(message(nightly(&config, platform, &gh, false)).contains("unpublished draft"));
    gh.draft.set(false);
    // A failed lookup must not read as "no stable release".
    gh.offline.set(true);
    assert!(message(attempt(VERSION)).contains("could not resolve host"));
    gh.offline.set(false);
    assert!(gh.writes.borrow().is_empty());
    attempt("v1.2.3").unwrap();
    assert_eq!(*gh.writes.borrow(), [["v1.2.3"]]);
    assert!(message(attempt(VERSION)).contains("already stable"));
}

#[test]
fn builds_missing_from_the_config_are_checked_before_promotion() {
    let (mac, windows) = (UpdatePlatform::Darwin, UpdatePlatform::Win32);
    for archs in [
        vec![(mac, vec!["arm64".into()])],
        vec![(windows, vec!["x64".into()])],
    ] {
        for damaged in [true, false] {
            let (_dir, mut config, gh) = fixture(mac, false);
            nightly(&config, mac, &gh, false).unwrap();
            config.archs = vec![(windows, vec!["x64".into()])];
            write_sources(&config, windows, b"initial build");
            nightly(&config, windows, &gh, false).unwrap();
            config.archs = archs.clone();
            if damaged {
                gh.assets.borrow_mut().remove("update-darwin-x64.index");
                let error = message(promote(&config, VERSION, &gh, false));
                assert!(
                    error.contains("lacks a complete update-darwin-x64.index"),
                    "{error}"
                );
            } else {
                promote(&config, VERSION, &gh, false).unwrap();
            }
        }
    }
}

/// Runs `rival` right after the `looks`th look at the release.
fn after_looks(gh: &FakeGitHubCli, looks: usize, rival: Rival) {
    *gh.rival.borrow_mut() = Some(match looks {
        1 => rival,
        _ => Box::new(move |gh| after_looks(gh, looks - 1, rival)),
    });
}

#[test]
fn a_nightly_that_overlaps_a_promotion_is_refused_or_reported() {
    let platform = UpdatePlatform::Win32;
    let manifest = platform.manifest_name();
    // Before the manifest goes up, then too late to refuse.
    for (looks, expected) in [(1, "already stable"), (2, "became stable during")] {
        let (_dir, config, gh) = fixture(platform, true);
        after_looks(&gh, looks, Box::new(|gh| gh.prerelease.set(false)));
        let error = message(nightly(&config, platform, &gh, false));
        assert!(error.contains(expected), "{error}");
        assert_eq!(gh.assets.borrow().contains_key(&manifest), looks == 2);
    }
    for (looks, expected) in [
        (1, "while it was being checked"),
        (2, "while it became stable"),
    ] {
        let (_dir, config, gh) = fixture(platform, true);
        nightly(&config, platform, &gh, false).unwrap();
        after_looks(
            &gh,
            looks,
            Box::new(|gh| {
                let name = UpdatePlatform::Linux.manifest_name();
                gh.assets.borrow_mut().insert(name, b"unchecked".to_vec());
            }),
        );
        let error = message(promote(&config, VERSION, &gh, false));
        assert!(error.contains(expected), "{error}");
        assert_eq!(gh.prerelease.get(), looks == 1);
    }
}

#[test]
fn an_index_is_required_under_its_exact_name() {
    let platform = UpdatePlatform::Win32;
    let (_dir, config, gh) = fixture(platform, true);
    nightly(&config, platform, &gh, false).unwrap();
    let mut assets = gh.assets.borrow_mut();
    let index = assets.remove("update-win32-x64.index").unwrap();
    assets.insert("update-win32-X64.index".into(), index);
    drop(assets);
    let error = message(promote(&config, VERSION, &gh, false));
    assert!(
        error.contains("lacks a complete update-win32-x64.index"),
        "{error}"
    );
}

/// Changes one asset of a finished nightly.
type Damage = fn(&mut BTreeMap<String, Vec<u8>>);

#[test]
fn only_a_release_that_installed_apps_accept_is_promoted() {
    fn edit(assets: &mut BTreeMap<String, Vec<u8>>, change: fn(&mut UpdateManifest)) {
        let json = assets.get_mut("update-darwin.json").unwrap();
        let mut manifest = serde_json::from_slice(json).unwrap();
        change(&mut manifest);
        *json = serde_json::to_vec(&manifest).unwrap();
    }
    /// Trailing spaces keep JSON valid.
    fn pad(assets: &mut BTreeMap<String, Vec<u8>>, name: &str) {
        let size = MAX_METADATA_BYTES as usize + 1;
        assets.get_mut(name).unwrap().resize(size, b' ');
    }
    let platform = UpdatePlatform::Darwin;
    let damages: [(Damage, &str); 11] = [
        (
            |a| edit(a, |m| m.version = "1.2.2".into()),
            "carries a manifest for",
        ),
        (
            |a| edit(a, |m| m.platform = UpdatePlatform::Linux),
            "carries a manifest for",
        ),
        (|a| edit(a, |m| drop(m.files.pop())), "doesn't list"),
        (
            |a| edit(a, |m| m.files[1].size += 1),
            "signature is not valid",
        ),
        (
            |a| a.get_mut("update-darwin-x64.index").unwrap().push(0),
            "does not match the signed",
        ),
        (
            |a| drop(a.remove("update-darwin-x64.index")),
            "lacks a complete",
        ),
        (
            |a| a.get_mut("update-darwin-x64.pack").unwrap().truncate(1),
            "wrong size",
        ),
        (
            |a| drop(a.remove("update-darwin-x64.pack")),
            "lacks a complete",
        ),
        (
            |a| a.get_mut("update-darwin-x64.pack").unwrap().push(0),
            "wrong size",
        ),
        (|a| pad(a, "update-darwin.json"), "oversized"),
        (|a| pad(a, "update-darwin-x64.index"), "oversized"),
    ];
    for (damage, expected) in damages {
        let (_dir, config, gh) = fixture(platform, false);
        nightly(&config, platform, &gh, false).unwrap();
        damage(&mut gh.assets.borrow_mut());
        for dry_run in [true, false] {
            let error = message(promote(&config, VERSION, &gh, dry_run));
            assert!(error.contains(expected), "{error}");
        }
        assert!(gh.prerelease.get());
    }
}

#[test]
fn dry_runs_write_local_files_only() {
    let platform = UpdatePlatform::Darwin;
    let (_dir, config, gh) = fixture(platform, false);
    nightly(&config, platform, &gh, true).unwrap();
    assert!(config.dist.join(platform.manifest_name()).exists());
    assert!(config.dist.join("update-darwin-x64.pack").exists());
    assert!(gh.writes.borrow().is_empty() && !gh.exists.get());
    nightly(&config, platform, &gh, false).unwrap();
    gh.writes.borrow_mut().clear();
    promote(&config, VERSION, &gh, true).unwrap();
    assert!(gh.writes.borrow().is_empty() && gh.prerelease.get());
}

#[test]
fn keys_are_created_once_and_must_match() {
    let platform = UpdatePlatform::Win32;
    let (_dir, config, _) = fixture(platform, false);
    let original = fs::read_to_string(&config.key_file).unwrap();
    assert!(message(keygen(&config)).contains("already exists"));
    assert_eq!(fs::read_to_string(&config.key_file).unwrap(), original);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&config.key_file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    // Git may check the committed key out with CRLF line endings.
    let public = fs::read_to_string(&config.public_key_file).unwrap();
    fs::write(&config.public_key_file, public.replace('\n', "\r\n")).unwrap();
    build_manifest(&config, platform).unwrap();
    let (_other_dir, other, _) = fixture(platform, false);
    fs::copy(&other.public_key_file, &config.public_key_file).unwrap();
    assert!(message(build_manifest(&config, platform)).contains("not the public half"));
}

#[test]
fn unusable_sources_are_refused() {
    let (_dir, mut config, _) = fixture(UpdatePlatform::Darwin, false);
    let build = |config: &ReleaseConfig, platform| message(build_manifest(config, platform));
    let darwin = UpdatePlatform::Darwin;
    assert!(build(&config, UpdatePlatform::Linux).contains("builds nothing for linux"));
    let info = config.dist.join("x64/App.app/Contents/Info.plist");
    let nested = format!("<key>Product</key><dict>{}</dict>", version_entry(VERSION));
    for text in [plist("1.2.2"), plist_with(&nested)] {
        fs::write(&info, text).unwrap();
        assert!(build(&config, darwin).contains("is not version 1.2.3"));
    }
    let executable = config.dist.join("x64/App.app/Contents/MacOS/App");
    fs::write(&info, plist(VERSION)).unwrap();
    #[cfg(unix)]
    {
        set_mode(&executable, 0o644).unwrap();
        assert!(build(&config, darwin).contains("no runnable CFBundleExecutable"));
    }
    fs::write(&executable, "").unwrap();
    assert!(build(&config, darwin).contains("no runnable CFBundleExecutable"));
    fs::write(&executable, "app").unwrap();
    set_mode(&executable, 0o755).unwrap();
    // This one exists on the packaging machine only.
    fs::copy(&executable, config.dist.join("outside")).unwrap();
    for name in ["Missing", "", ".", "../../../../outside", "../MacOS/App"] {
        let entry = format!("<key>CFBundleExecutable</key><string>{name}</string>");
        fs::write(&info, plist_with(&(version_entry(VERSION) + &entry))).unwrap();
        let error = build(&config, darwin);
        assert!(error.contains("no runnable"), "{name}: {error}");
    }
    fs::remove_dir_all(config.dist.join("x64")).unwrap();
    #[cfg(unix)]
    {
        let link = config.dist.join("x64/App.app");
        fs::create_dir(config.dist.join("x64")).unwrap();
        std::os::unix::fs::symlink("../arm64/App.app", &link).unwrap();
        assert!(build(&config, darwin).contains("not a link"));
        fs::remove_dir_all(config.dist.join("x64")).unwrap();
    }
    assert!(build(&config, darwin).contains("is missing; package darwin x64"));
    config.update_source = Box::new(|_, _, _| EXTRA.into());
    assert!(build(&config, darwin).contains("updates require .app"));
    config.archs[0].0 = UpdatePlatform::Win32;
    fs::write(config.dist.join("My App.exe"), "x").unwrap();
    config.update_source = Box::new(|_, _, _| "My App.exe".into());
    assert!(build(&config, UpdatePlatform::Win32).contains("GitHub renames assets"));
    config.archs[0].1.clear();
    assert!(build(&config, UpdatePlatform::Win32).contains("lists no architectures"));
    for archs in [&["x64", ""][..], &["x64", "x64"], &["x64", "X64"]] {
        config.archs[0].1 = archs.iter().map(|&arch| arch.into()).collect();
        let error = build(&config, UpdatePlatform::Win32);
        assert!(error.contains("empty or repeated architecture"), "{error}");
    }
    config.archs[0].1 = vec!["x64/../arm".into()];
    assert!(build(&config, UpdatePlatform::Win32).contains("GitHub renames assets"));
    config.archs[0].1 = vec!["x64".into()];
    config.archs.push(config.archs[0].clone());
    assert!(build(&config, UpdatePlatform::Win32).contains("lists win32 twice"));
    let gh = FakeGitHubCli::new(String::new(), true);
    let error = message(promote(&config, VERSION, &gh, false));
    assert!(error.contains("lists win32 twice"));
    config.archs.pop();
    fs::write(config.dist.join("App.exe"), "").unwrap();
    config.update_source = Box::new(|_, _, _| "App.exe".into());
    assert!(build(&config, UpdatePlatform::Win32).contains("is empty"));
    config.version = "1.2.3-beta".into();
    assert!(build(&config, UpdatePlatform::Win32).contains("dotted number"));
}

#[test]
fn the_command_line_rejects_unknown_words_and_flags() {
    use std::process::ExitCode;
    let (_dir, config, gh) = fixture(UpdatePlatform::Win32, false);
    let run = |args: &[&str]| {
        let args: Vec<String> = args.iter().map(|&arg| arg.into()).collect();
        run_release_cli(&config, &args, &gh)
    };
    let failure = format!("{:?}", ExitCode::FAILURE);
    for args in [
        &[][..],
        &["publish"],
        &["promote"],
        &["promote", VERSION, "--dryrun"],
        &["keygen", "--dry-run"],
        &["keygen"],
    ] {
        assert_eq!(format!("{:?}", run(args)), failure, "{args:?}");
    }
    assert!(gh.writes.borrow().is_empty());
}

/// Files written by the unmodified upstream packager at the pinned baseline.
mod upstream {
    use super::*;
    use crate::manifest::parse_manifest;

    const MANIFEST: &[u8] = include_bytes!("../../tests/fixtures/upstream/update-darwin.json");
    const PUBLIC_KEY: &str = include_str!("../../tests/fixtures/upstream/public.pem");
    const INDEX: &[u8] = include_bytes!("../../tests/fixtures/upstream/update-darwin-arm64.index");
    const PACK: &[u8] = include_bytes!("../../tests/fixtures/upstream/update-darwin-arm64.pack");
    const CHUNKS: &str = include_str!("../../tests/fixtures/upstream/chunks.sha256");

    #[test]
    fn signatures_indexes_and_packs_are_readable() {
        let manifest = parse_manifest(MANIFEST).unwrap();
        let file = &manifest.files[0];
        let mut fields = SignedFields {
            context: CONTEXT,
            version: &manifest.version,
            platform: manifest.platform,
            arch: &file.arch,
            name: &file.name,
            sha512: &file.sha512,
            size: file.size,
        };
        fields.verify(PUBLIC_KEY, &file.signature).unwrap();
        fields.version = "1.2.4";
        fields.verify(PUBLIC_KEY, &file.signature).unwrap_err();
        assert_eq!(hash::sha512(INDEX), file.sha512);
        let index = parse_index(INDEX).unwrap();
        assert_eq!(index.pack, "update-darwin-arm64.pack");
        for chunk in &index.chunks {
            let bytes = &PACK[chunk.offset as usize..][..chunk.size as usize];
            let raw = if chunk.compressed {
                decompress_chunk(bytes, chunk.length).unwrap()
            } else {
                bytes.into()
            };
            assert_eq!(hash::sha256(&raw), chunk.hash);
        }
    }

    #[test]
    fn chunk_boundaries_are_identical() {
        let mut list = String::new();
        crate::chunker::chunk_reader(&pseudo_random_bytes()[..], |chunk, _| {
            list += &format!("{}:{}:{}\n", chunk.offset, chunk.length, chunk.hash);
            Ok(())
        })
        .unwrap();
        assert_eq!(hash::sha256(list.as_bytes()), CHUNKS.trim());
    }
}
