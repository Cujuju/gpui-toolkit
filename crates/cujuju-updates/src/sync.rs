//! Rebuilds an update from local chunks plus the ranges only the server has.
use crate::{
    Result,
    chunker::chunk_file,
    error::bail,
    feed::{HTTP_OK, HTTP_PARTIAL_CONTENT, Request, Response, Transport},
    hash,
    index::{IndexChunk, IndexEntry, UpdateIndex, decompress_chunk, parse_index},
    manifest::UpdateFile,
};
use sha2::{Digest, Sha512};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

/// A small gap costs less than another redirect round trip.
const RANGE_GAP: u64 = 256 * 1024;
const PERCENT: u64 = 100;
/// Fetched chunks wait here until the update is assembled.
pub(crate) const PARTIAL_NAME: &str = "fetched.partial";

/// Contents authenticated by the signed index, retained in memory until installation.
#[derive(Clone, Debug)]
pub(crate) struct RebuiltUpdate {
    pub path: PathBuf,
    pub entries: Vec<IndexEntry>,
}

#[derive(Clone)]
struct Location {
    file: PathBuf,
    offset: u64,
}
type Locations = HashMap<String, Location>;

struct Range<'a> {
    start: u64,
    /// Exclusive.
    end: u64,
    chunks: Vec<&'a IndexChunk>,
}

pub(crate) struct FetchOptions<'a> {
    pub transport: &'a dyn Transport,
    pub listing: &'a UpdateFile,
    pub index_url: &'a str,
    pub assets: &'a HashMap<String, String>,
    pub seeds: &'a [PathBuf],
    pub dir: &'a Path,
    /// The directory under `dir` that receives the rebuilt update.
    pub slot: &'a str,
    pub on_progress: &'a mut dyn FnMut(u8),
}

/// Missing or unreadable seeds do not prevent an update.
fn scan_seed(path: &Path, wanted: &HashSet<&str>, found: &mut Locations) -> Result<()> {
    let kind = fs::symlink_metadata(path)?.file_type();
    if kind.is_dir() {
        for child in fs::read_dir(path)? {
            let _ = scan_seed(&child?.path(), wanted, found);
        }
    } else if kind.is_file() {
        chunk_file(path, |chunk, _| {
            if wanted.contains(chunk.hash.as_str()) {
                let location = Location {
                    file: path.into(),
                    offset: chunk.offset,
                };
                found.insert(chunk.hash, location);
            }
            Ok(())
        })?;
    }
    Ok(())
}

fn ranges<'a>(mut chunks: Vec<&'a IndexChunk>) -> Vec<Range<'a>> {
    chunks.sort_by_key(|chunk| chunk.offset);
    let mut ranges: Vec<Range<'a>> = Vec::new();
    for chunk in chunks {
        let end = chunk.offset + chunk.size;
        match ranges.last_mut() {
            Some(last) if chunk.offset <= last.end + RANGE_GAP => {
                last.end = last.end.max(end);
                last.chunks.push(chunk);
            }
            _ => ranges.push(Range {
                start: chunk.offset,
                end,
                chunks: vec![chunk],
            }),
        }
    }
    ranges
}

/// Accepts the exact range, or a whole pack when the range covers it.
fn honors_range(response: &Response, range: &Range<'_>, pack_size: u64) -> bool {
    let expected = format!("bytes {}-{}/{pack_size}", range.start, range.end - 1);
    match response.status {
        HTTP_PARTIAL_CONTENT => response.content_range.as_deref() == Some(&expected),
        HTTP_OK => range.start == 0 && range.end == pack_size,
        _ => false,
    }
}

/// Counts body bytes so progress covers coalesced gaps too.
struct Progress<'a> {
    total: u64,
    received: u64,
    shown: Option<u8>,
    report: &'a mut dyn FnMut(u8),
}

impl Progress<'_> {
    fn add(&mut self, bytes: u64) {
        self.received += bytes;
        let percent = (self.received * PERCENT)
            .checked_div(self.total)
            .unwrap_or(PERCENT) as u8;
        if self.shown != Some(percent) {
            self.shown = Some(percent);
            (self.report)(percent);
        }
    }
}

fn read_exact(body: &mut dyn Read, data: &mut [u8]) -> Result<()> {
    match body.read_exact(data) {
        Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => {
            bail!("pack range size mismatch")
        }
        result => Ok(result?),
    }
}

fn fetch_missing(
    options: &mut FetchOptions<'_>,
    index: &UpdateIndex,
    locations: &mut Locations,
    partial: &Path,
) -> Result<()> {
    let Some(url) = options.assets.get(&index.pack) else {
        bail!("release does not carry {}", index.pack);
    };
    let missing = index.chunks.iter();
    let ranges = ranges(
        missing
            .filter(|chunk| !locations.contains_key(&chunk.hash))
            .collect(),
    );
    let pack_size = index.chunks.iter().map(|c| c.offset + c.size).max();
    let pack_size = pack_size.unwrap_or(0);
    let mut progress = Progress {
        total: ranges.iter().map(|r| r.end - r.start).sum(),
        received: 0,
        shown: None,
        report: &mut *options.on_progress,
    };
    if ranges.is_empty() {
        progress.add(0);
    }
    let mut output = File::create(partial)?;
    let mut written = 0;
    for range in &ranges {
        let value = format!("bytes={}-{}", range.start, range.end - 1);
        let mut response = options.transport.get(&Request {
            url,
            headers: &[("range", &value)],
        })?;
        if !honors_range(&response, range, pack_size) {
            bail!("pack server did not honor the requested range");
        }
        let body = &mut *response.body;
        let mut position = range.start;
        for chunk in &range.chunks {
            // Two chunks of one pack may overlap only if the index is wrong.
            let Some(gap) = chunk.offset.checked_sub(position) else {
                bail!("pack chunks overlap");
            };
            read_exact(body, &mut vec![0; gap as usize])?;
            let mut data = vec![0; chunk.size as usize];
            read_exact(body, &mut data)?;
            let raw = if chunk.compressed {
                decompress_chunk(&data, chunk.length)?
            } else {
                data
            };
            if raw.len() as u64 != chunk.length || hash::sha256(&raw) != chunk.hash {
                bail!("pack chunk hash mismatch");
            }
            output.write_all(&raw)?;
            let location = Location {
                file: partial.into(),
                offset: written,
            };
            locations.insert(chunk.hash.clone(), location);
            written += chunk.length;
            position = chunk.offset + chunk.size;
            progress.add(gap + chunk.size);
        }
        if body.read(&mut [0])? != 0 {
            bail!("pack range size mismatch");
        }
    }
    Ok(())
}

#[cfg(unix)]
pub(crate) fn set_mode(path: &Path, mode: u32) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    Ok(fs::set_permissions(path, fs::Permissions::from_mode(mode))?)
}
/// Windows has no POSIX modes. Installers there run by extension.
#[cfg(not(unix))]
pub(crate) fn set_mode(_: &Path, _: u32) -> Result<()> {
    Ok(())
}

#[cfg(unix)]
fn symlink(target: &str, path: &Path) -> Result<()> {
    Ok(std::os::unix::fs::symlink(target, path)?)
}
#[cfg(not(unix))]
fn symlink(_: &str, path: &Path) -> Result<()> {
    bail!("{} is a symlink, which only bundles use", path.display())
}

/// Opens each source file once per run of chunks taken from it.
struct Sources<'a> {
    locations: &'a Locations,
    open: Option<(PathBuf, File)>,
}

impl Sources<'_> {
    fn read(&mut self, chunk: &IndexChunk) -> Result<Vec<u8>> {
        let Some(location) = self.locations.get(&chunk.hash) else {
            bail!("a chunk is missing");
        };
        let file = match &mut self.open {
            Some((path, file)) if *path == location.file => file,
            open => {
                let file = File::open(&location.file)?;
                &mut open.insert((location.file.clone(), file)).1
            }
        };
        let mut data = vec![0; chunk.length as usize];
        file.seek(SeekFrom::Start(location.offset))?;
        // A running app may rewrite its own files after the scan.
        if file.read_exact(&mut data).is_err() || hash::sha256(&data) != chunk.hash {
            bail!("seed or fetched chunk hash mismatch");
        }
        Ok(data)
    }
}

fn assemble(index: &UpdateIndex, staged: &Path, locations: &Locations) -> Result<PathBuf> {
    fs::create_dir_all(staged)?;
    let mut sources = Sources {
        locations,
        open: None,
    };
    let mut dirs = Vec::new();
    for entry in &index.entries {
        if let IndexEntry::Dir { path, mode } = entry {
            dirs.push((staged.join(path), *mode));
        }
    }
    dirs.sort_by_key(|(path, _)| path.components().count());
    for (path, _) in &dirs {
        fs::create_dir(path)?;
    }
    for entry in &index.entries {
        let IndexEntry::File {
            path,
            mode,
            size,
            sha512,
            chunks,
        } = entry
        else {
            continue;
        };
        let path = staged.join(path);
        let mut output = File::create_new(&path)?;
        let mut digest = Sha512::new();
        let mut written = 0;
        for &i in chunks {
            let data = sources.read(&index.chunks[i])?;
            output.write_all(&data)?;
            digest.update(&data);
            written += data.len() as u64;
        }
        if written != *size || hash::base64(digest.finalize()) != *sha512 {
            bail!("rebuilt file hash mismatch");
        }
        drop(output);
        set_mode(&path, *mode)?;
    }
    for entry in &index.entries {
        if let IndexEntry::Symlink { path, target } = entry {
            symlink(target, &staged.join(path))?;
        }
    }
    // Deepest first: a read-only parent would block changes below it.
    for (path, mode) in dirs.iter().rev() {
        set_mode(path, *mode)?;
    }
    Ok(staged.join(index.root()))
}

/// Removes a file or tree this updater wrote. A missing one is fine.
pub(crate) fn remove_owned(path: &Path) -> Result<()> {
    let metadata = match fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        result => result?,
    };
    if !metadata.is_dir() {
        return Ok(fs::remove_file(path)?);
    }
    #[cfg(unix)]
    unlock_dirs(path)?;
    Ok(fs::remove_dir_all(path)?)
}

/// Signed bundles may contain read-only directories, which block removal of their children.
#[cfg(unix)]
fn unlock_dirs(dir: &Path) -> Result<()> {
    const OWNER_ACCESS: u32 = 0o700;
    set_mode(dir, OWNER_ACCESS)?;
    for child in fs::read_dir(dir)? {
        let child = child?;
        if child.file_type()?.is_dir() {
            unlock_dirs(&child.path())?;
        }
    }
    Ok(())
}

pub(crate) fn fetch_update(mut options: FetchOptions<'_>) -> Result<RebuiltUpdate> {
    let staged = options.dir.join(options.slot);
    let partial = options.dir.join(PARTIAL_NAME);
    let result = rebuild(&mut options, &staged, &partial);
    let _ = remove_owned(&partial);
    if result.is_err() {
        let _ = remove_owned(&staged);
    }
    result
}

fn rebuild(options: &mut FetchOptions<'_>, staged: &Path, partial: &Path) -> Result<RebuiltUpdate> {
    let response = options.transport.get(&Request {
        url: options.index_url,
        headers: &[],
    })?;
    if response.status != HTTP_OK {
        bail!("index download failed: {}", response.status);
    }
    let data = response.bytes()?;
    if data.len() as u64 != options.listing.size || hash::sha512(&data) != options.listing.sha512 {
        bail!("the download does not match the signed release listing");
    }
    let index = parse_index(&data)?;
    let wanted = index.chunks.iter().map(|c| c.hash.as_str()).collect();
    let mut locations = Locations::new();
    for seed in options.seeds {
        let _ = scan_seed(seed, &wanted, &mut locations);
    }
    fetch_missing(options, &index, &mut locations, partial)?;
    Ok(RebuiltUpdate {
        path: assemble(&index, staged, &locations)?,
        entries: index.entries,
    })
}

#[cfg(test)]
#[path = "sync_tests.rs"]
mod tests;
