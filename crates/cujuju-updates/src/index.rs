//! The Brotli-compressed index that lists every chunk and entry of one update.
use crate::{
    Error, Result,
    chunker::{CHUNKING, Chunking},
    error::bail,
    manifest::{MAX_SAFE_INTEGER, UpdateFile},
};
use brotli::{CompressorReader, Decompressor};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    io::{Cursor, Read},
};

const FORMAT: u32 = 1;
/// Quality 4 favors release speed over the last few percent of size.
const BROTLI_QUALITY: u32 = 4;
/// Brotli's default window, which every decoder accepts.
const BROTLI_WINDOW_BITS: u32 = 22;
const BROTLI_BUFFER_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexChunk {
    pub hash: String,
    pub offset: u64,
    /// Bytes in the pack.
    pub size: u64,
    /// Bytes after decompression.
    pub length: u64,
    pub compressed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum IndexEntry {
    Dir {
        path: String,
        mode: u32,
    },
    File {
        path: String,
        mode: u32,
        size: u64,
        sha512: String,
        chunks: Vec<usize>,
    },
    Symlink {
        path: String,
        target: String,
    },
}

impl IndexEntry {
    pub fn path(&self) -> &str {
        match self {
            Self::Dir { path, .. } | Self::File { path, .. } | Self::Symlink { path, .. } => path,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct UpdateIndex {
    pub(crate) format: u32,
    pub(crate) chunking: Chunking,
    pub pack: String,
    pub chunks: Vec<IndexChunk>,
    pub entries: Vec<IndexEntry>,
}

impl UpdateIndex {
    pub(crate) fn new(pack: String) -> Self {
        Self {
            format: FORMAT,
            chunking: CHUNKING,
            pack,
            chunks: Vec::new(),
            entries: Vec::new(),
        }
    }
    /// The exact size of the pack, which a server must confirm for every range.
    pub(crate) fn pack_size(&self) -> u64 {
        let ends = self.chunks.iter().map(|chunk| chunk.offset + chunk.size);
        ends.max().unwrap_or(0)
    }
    /// The name of the installer, AppImage or bundle that the index rebuilds.
    pub(crate) fn root(&self) -> &str {
        root_of(self.entries[0].path())
    }
}

pub(crate) fn compress(data: &[u8]) -> Result<Vec<u8>> {
    let mut packed = Vec::new();
    CompressorReader::new(
        Cursor::new(data),
        BROTLI_BUFFER_BYTES,
        BROTLI_QUALITY,
        BROTLI_WINDOW_BITS,
    )
    .read_to_end(&mut packed)?;
    Ok(packed)
}

/// Decompresses at most `length` bytes, then one more to expose an oversized chunk.
pub(crate) fn decompress_chunk(data: &[u8], length: u64) -> Result<Vec<u8>> {
    let mut raw = Vec::new();
    Decompressor::new(Cursor::new(data), BROTLI_BUFFER_BYTES)
        .take(length + 1)
        .read_to_end(&mut raw)?;
    Ok(raw)
}

fn root_of(path: &str) -> &str {
    path.split('/').next().unwrap_or_default()
}

fn has_drive(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() > 1 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn is_relative(path: &str) -> bool {
    !path.contains('\\')
        && !has_drive(path)
        && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

/// Whether a link at `path` resolves inside `root`.
fn link_stays_inside(root: &str, path: &str, target: &str) -> bool {
    if target.is_empty() || target.contains('\\') || target.starts_with('/') || has_drive(target) {
        return false;
    }
    let mut resolved: Vec<&str> = path.split('/').collect();
    resolved.pop();
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if resolved.pop().is_none() {
                    return false;
                }
            }
            part => resolved.push(part),
        }
    }
    resolved.first() == Some(&root)
}

/// The index a signed listing names.
pub(crate) fn listed_index(data: &[u8], listing: &UpdateFile) -> Result<UpdateIndex> {
    if !listing.describes(data) {
        bail!("the download does not match the signed release listing");
    }
    parse_index(data)
}

pub(crate) fn parse_index(data: &[u8]) -> Result<UpdateIndex> {
    #[derive(Deserialize)]
    struct Wire {
        format: serde_json::Value,
        chunking: serde_json::Value,
        #[serde(flatten)]
        rest: serde_json::Value,
    }
    #[derive(Deserialize)]
    struct Contents {
        pack: String,
        chunks: Vec<IndexChunk>,
        entries: Vec<IndexEntry>,
    }
    let malformed =
        |error: serde_json::Error| Error::new(format!("the update index is malformed: {error}"));
    let mut text = Vec::new();
    Decompressor::new(Cursor::new(data), BROTLI_BUFFER_BYTES).read_to_end(&mut text)?;
    let wire: Wire = serde_json::from_slice(&text).map_err(malformed)?;
    let known = serde_json::to_value(CHUNKING).map_err(malformed)?;
    if wire.format != FORMAT || wire.chunking != known {
        bail!("the release was made by a different updater version");
    }
    let contents: Contents = serde_json::from_value(wire.rest).map_err(malformed)?;
    let index = UpdateIndex {
        pack: contents.pack,
        chunks: contents.chunks,
        entries: contents.entries,
        ..UpdateIndex::new(String::new())
    };
    match problem(&index) {
        Some(problem) => bail!("the update index is malformed: {problem}"),
        None => Ok(index),
    }
}

fn problem(index: &UpdateIndex) -> Option<String> {
    if !is_relative(&index.pack) || index.pack.contains('/') {
        return Some(format!("pack name {:?}", index.pack));
    }
    let Some(first) = index.entries.first() else {
        return Some("no entries".into());
    };
    for (i, chunk) in index.chunks.iter().enumerate() {
        let end = chunk.offset.checked_add(chunk.size);
        let bounded =
            end.is_some_and(|end| end <= MAX_SAFE_INTEGER) && chunk.length <= MAX_SAFE_INTEGER;
        let empty = chunk.hash.is_empty() || chunk.size == 0 || chunk.length == 0;
        if !bounded || empty || (!chunk.compressed && chunk.size != chunk.length) {
            return Some(format!("chunk {i}"));
        }
    }
    let mut spans: Vec<_> = index.chunks.iter().map(|c| (c.offset, c.size)).collect();
    spans.sort_unstable();
    if spans
        .windows(2)
        .any(|pair| pair[1].0 < pair[0].0 + pair[0].1)
    {
        return Some("pack chunks overlap".into());
    }
    let root = root_of(first.path());
    let mut paths = HashMap::new();
    for entry in &index.entries {
        let path = entry.path();
        let valid = is_relative(path)
            && root_of(path) == root
            && paths.insert(path, entry).is_none()
            && match entry {
                IndexEntry::Dir { .. } => true,
                IndexEntry::File {
                    size,
                    sha512,
                    chunks,
                    ..
                } => {
                    let total = chunks.iter().try_fold(0_u64, |sum, &i| {
                        sum.checked_add(index.chunks.get(i)?.length)
                    });
                    !sha512.is_empty() && total == Some(*size)
                }
                IndexEntry::Symlink { target, .. } => link_stays_inside(root, path, target),
            };
        if !valid {
            return Some(format!("entry {path:?}"));
        }
    }
    for entry in &index.entries {
        let mut path = entry.path();
        while let Some((parent, _)) = path.rsplit_once('/') {
            if !matches!(paths.get(parent), Some(IndexEntry::Dir { .. })) {
                return Some(format!("{parent:?} is not a directory entry"));
            }
            path = parent;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index() -> UpdateIndex {
        let mut index = UpdateIndex::new("App.pack".into());
        index.chunks.push(IndexChunk {
            hash: "h".into(),
            offset: 0,
            size: 4,
            length: 4,
            compressed: false,
        });
        index.entries = vec![
            IndexEntry::Dir {
                path: "App".into(),
                mode: 0o755,
            },
            IndexEntry::File {
                path: "App/a".into(),
                mode: 0o644,
                size: 4,
                sha512: "s".into(),
                chunks: vec![0],
            },
        ];
        index
    }
    fn parse(index: &UpdateIndex) -> Result<UpdateIndex> {
        parse_index(&compress(&serde_json::to_vec(index).unwrap())?)
    }
    fn link(path: &str, target: &str) -> IndexEntry {
        IndexEntry::Symlink {
            path: path.into(),
            target: target.into(),
        }
    }

    #[test]
    fn valid_indexes_round_trip() {
        let mut valid = index();
        valid.entries.push(link("App/link", "a"));
        valid.entries.push(link("App/up", "../App/a"));
        assert_eq!(parse(&valid).unwrap(), valid);
    }

    #[test]
    fn traversal_escaping_links_and_bad_references_are_rejected() {
        type Change = fn(&mut UpdateIndex);
        fn file(index: &mut UpdateIndex) -> (&mut u64, &mut Vec<usize>) {
            match &mut index.entries[1] {
                IndexEntry::File { size, chunks, .. } => (size, chunks),
                other => panic!("expected a file, got {other:?}"),
            }
        }
        let changes: [(&str, Change); 16] = [
            ("reference", |i| *file(i).1 = vec![9]),
            ("size", |i| *file(i).0 = 5),
            ("traversal", |i| i.entries.push(link("App/../x", "a"))),
            ("backslash", |i| i.entries.push(link("App\\x", "a"))),
            ("drive", |i| i.entries.push(link("C:/x", "a"))),
            ("second root", |i| i.entries.push(link("Other", "a"))),
            ("duplicate", |i| i.entries.push(link("App/a", "b"))),
            ("orphan", |i| i.entries.push(link("App/no/x", "../a"))),
            ("under a file", |i| i.entries.push(link("App/a/x", "../a"))),
            ("escape", |i| i.entries.push(link("App/x", "../escape"))),
            ("above root", |i| i.entries.push(link("App/x", "../../App"))),
            ("absolute", |i| i.entries.push(link("App/x", "/etc"))),
            ("pack path", |i| i.pack = "a/b".into()),
            ("raw size", |i| i.chunks[0].size = 3),
            ("overlap", |i| i.chunks.push(i.chunks[0].clone())),
            ("no entries", |i| i.entries.clear()),
        ];
        for (name, change) in changes {
            let mut bad = index();
            change(&mut bad);
            let error = parse(&bad).expect_err(name).to_string();
            assert!(error.contains("malformed"), "{name}: {error}");
        }
    }

    #[test]
    fn foreign_chunking_names_the_version_mismatch() {
        for (key, value) in [("algorithm", "foreign".into()), ("extra", 1.into())] {
            let mut foreign = serde_json::to_value(index()).unwrap();
            let value: serde_json::Value = value;
            foreign["chunking"][key] = value;
            let data = compress(&serde_json::to_vec(&foreign).unwrap()).unwrap();
            let error = parse_index(&data).unwrap_err().to_string();
            assert!(error.contains("different updater version"), "{error}");
        }
    }
}
