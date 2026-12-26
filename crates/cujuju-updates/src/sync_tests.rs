use super::*;
use crate::{
    UpdatePlatform,
    fixtures::{pseudo_random_bytes, respond, response},
    index::parse_index,
    release::build_index,
};
use std::sync::{
    Mutex,
    atomic::{AtomicU64, Ordering},
};
use tempfile::TempDir;

const COMPLETE: u8 = 100;

/// One published update and an older local copy to seed from.
struct Fixture {
    dir: TempDir,
    source: PathBuf,
    seed: PathBuf,
    index: Vec<u8>,
    pack_name: String,
    pack: Vec<u8>,
}

#[derive(Default)]
struct Outcome {
    fetched: u64,
    progress: Vec<u8>,
}

impl Fixture {
    fn new(platform: UpdatePlatform, build: impl Fn(&Path, &[u8])) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let original = pseudo_random_bytes();
        let mut changed = original.clone();
        changed[100..2100].fill(42);
        let name = match platform {
            UpdatePlatform::Darwin => "App.app",
            _ => "App.exe",
        };
        let [source, seed] = ["new", "old"].map(|side| {
            fs::create_dir(dir.path().join(side)).unwrap();
            dir.path().join(side).join(name)
        });
        build(&source, &changed);
        build(&seed, &original);
        let dist = dir.path();
        let index = build_index(&source, platform, "x64", dist).unwrap().index;
        let pack = match platform {
            UpdatePlatform::Darwin => dist.join(&index.pack),
            _ => source.clone(),
        };
        Self {
            index: fs::read(dist.join(platform.index_name("x64"))).unwrap(),
            pack: fs::read(pack).unwrap(),
            pack_name: index.pack,
            source,
            seed,
            dir,
        }
    }
    fn installer() -> Self {
        Self::new(UpdatePlatform::Win32, |path, bytes| {
            fs::write(path, bytes).unwrap()
        })
    }
    fn output(&self) -> PathBuf {
        self.dir.path().join("output")
    }
    fn run(
        &self,
        seeds: &[PathBuf],
        change: impl Fn(Response) -> Response + Send + Sync,
    ) -> (Result<RebuiltUpdate>, Outcome) {
        fs::create_dir_all(self.output()).unwrap();
        let fetched = AtomicU64::new(0);
        let transport = |request: &Request<'_>| {
            if request.url == "index" {
                return Ok(respond(&self.index, request));
            }
            assert_eq!(request.url, "pack");
            let response = respond(&self.pack, request);
            let range = response.content_range.as_deref().unwrap();
            let (start, end) = range[6..]
                .split_once('/')
                .unwrap()
                .0
                .split_once('-')
                .unwrap();
            let bytes = end.parse::<u64>().unwrap() - start.parse::<u64>().unwrap() + 1;
            fetched.fetch_add(bytes, Ordering::Relaxed);
            Ok(change(response))
        };
        let progress = Mutex::new(Vec::new());
        let result = fetch_update(FetchOptions {
            transport: &transport,
            listing: &UpdateFile {
                arch: "x64".into(),
                name: "index".into(),
                sha512: hash::sha512(&self.index),
                size: self.index.len() as u64,
                signature: String::new(),
            },
            index_url: "index",
            assets: &HashMap::from([(self.pack_name.clone(), "pack".into())]),
            seeds,
            dir: &self.output(),
            slot: "staged",
            on_progress: &mut |percent| progress.lock().unwrap().push(percent),
        });
        let outcome = Outcome {
            fetched: fetched.into_inner(),
            progress: progress.into_inner().unwrap(),
        };
        (result, outcome)
    }
}

#[test]
fn an_older_seed_saves_most_of_the_download() {
    let fixture = Fixture::installer();
    let (rebuilt, outcome) = fixture.run(std::slice::from_ref(&fixture.seed), |r| r);
    let rebuilt = fs::read(rebuilt.unwrap().path).unwrap();
    assert!(rebuilt == fs::read(&fixture.source).unwrap());
    assert!(outcome.fetched > 0 && outcome.fetched < fixture.pack.len() as u64 / 2);
    assert_eq!(outcome.progress.last(), Some(&COMPLETE));
    assert!(outcome.progress.is_sorted_by(|a, b| a < b));
    assert!(!fixture.output().join(PARTIAL_NAME).exists());
}

#[test]
fn missing_and_complete_seeds_use_the_same_path() {
    let fixture = Fixture::installer();
    let missing = fixture.dir.path().join("missing");
    let (rebuilt, outcome) = fixture.run(&[missing], |r| r);
    assert!(fs::read(rebuilt.unwrap().path).unwrap() == fixture.pack);
    assert_eq!(outcome.fetched, fixture.pack.len() as u64);

    remove_owned(&fixture.output()).unwrap();
    let (rebuilt, outcome) = fixture.run(std::slice::from_ref(&fixture.source), |r| r);
    assert!(fs::read(rebuilt.unwrap().path).unwrap() == fixture.pack);
    assert_eq!(outcome.fetched, 0);
    assert_eq!(outcome.progress, [COMPLETE]);
}

fn body(mut response: Response) -> Vec<u8> {
    let mut body = Vec::new();
    response.body.read_to_end(&mut body).unwrap();
    body
}

#[test]
fn bad_responses_leave_nothing_staged() {
    type Change = fn(Response) -> Response;
    let fixture = Fixture::installer();
    let seeds = std::slice::from_ref(&fixture.seed);
    let cases: [(&str, Change); 5] = [
        ("hash mismatch", |r| {
            let range = r.content_range.clone();
            let mut body = body(r);
            body[0] ^= 0xff;
            response(HTTP_PARTIAL_CONTENT, range, body)
        }),
        ("range", |r| response(HTTP_OK, None, body(r))),
        ("range", |r| {
            response(HTTP_PARTIAL_CONTENT, Some("bytes 0-1/2".into()), body(r))
        }),
        ("size mismatch", |r| {
            let range = r.content_range.clone();
            let mut body = body(r);
            body.pop();
            response(HTTP_PARTIAL_CONTENT, range, body)
        }),
        ("size mismatch", |r| {
            let range = r.content_range.clone();
            let mut body = body(r);
            body.push(0);
            response(HTTP_PARTIAL_CONTENT, range, body)
        }),
    ];
    for (expected, change) in cases {
        let error = fixture.run(seeds, change).0.unwrap_err().to_string();
        assert!(error.contains(expected), "{expected}: {error}");
        assert_eq!(fs::read_dir(fixture.output()).unwrap().count(), 0);
    }
}

fn bundle(root: &Path, bytes: &[u8]) {
    let contents = root.join("Contents");
    fs::create_dir_all(contents.join("MacOS")).unwrap();
    fs::create_dir_all(contents.join("Resources").join("unpacked")).unwrap();
    fs::write(contents.join("Info.plist"), "<string>1.2.3</string>").unwrap();
    // Compressible and repeated, so the pack deduplicates and shrinks it.
    for name in ["a", "b"] {
        fs::write(contents.join(name), "shared bytes ".repeat(10_000)).unwrap();
    }
    fs::write(contents.join("Resources").join("app.asar"), bytes).unwrap();
    let native = contents.join("Resources").join("unpacked").join("native");
    fs::write(native, "native module").unwrap();
    let executable = contents.join("MacOS").join("App");
    fs::write(&executable, bytes).unwrap();
    set_mode(&executable, 0o755).unwrap();
    #[cfg(unix)]
    {
        symlink("MacOS/App", &contents.join("current")).unwrap();
        set_mode(&contents.join("Resources"), 0o555).unwrap();
    }
}

#[test]
fn bundles_rebuild_with_deduplicated_chunks_modes_and_links() {
    let fixture = Fixture::new(UpdatePlatform::Darwin, bundle);
    let index = parse_index(&fixture.index).unwrap();
    assert!(index.chunks.iter().any(|chunk| chunk.compressed));
    let chunks_of = |name: &str| {
        index.entries.iter().find_map(|entry| match entry {
            IndexEntry::File { path, chunks, .. } if path.ends_with(name) => Some(chunks.clone()),
            _ => None,
        })
    };
    assert_eq!(chunks_of("Contents/a"), chunks_of("Contents/b"));
    let (rebuilt, outcome) = fixture.run(std::slice::from_ref(&fixture.seed), |r| r);
    let rebuilt = rebuilt.unwrap();
    assert!(outcome.fetched < fixture.pack.len() as u64 / 2);
    // Compares every entry, mode and link target with the signed index.
    crate::verify::verify_staged(&rebuilt.path, &index.entries, true).unwrap();
    crate::verify::verify_staged(&fixture.source, &index.entries, true).unwrap();
    // Read-only directories from the bundle must not block cleanup.
    remove_owned(&fixture.output()).unwrap();
    #[cfg(unix)]
    for root in [&fixture.source, &fixture.seed] {
        remove_owned(root).unwrap();
    }
}
