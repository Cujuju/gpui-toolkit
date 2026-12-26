use crate::{
    Error, Result, UpdatePlatform,
    chunker::chunk_file,
    error::bail,
    hash::sha512_file,
    index::{IndexChunk, IndexEntry, UpdateIndex, compress},
};
use std::{
    collections::HashMap,
    fs::{self, File, Metadata},
    io::Write,
    path::{Path, PathBuf},
};

/// Permission bits without file-type bits.
#[cfg(unix)]
fn mode_of(metadata: &Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    const MODE_MASK: u32 = 0o777;
    metadata.permissions().mode() & MODE_MASK
}
/// Windows files carry no POSIX mode, and installers don't need one.
#[cfg(not(unix))]
fn mode_of(_: &Metadata) -> u32 {
    const DEFAULT_MODE: u32 = 0o755;
    DEFAULT_MODE
}

fn utf8(path: &Path) -> Result<String> {
    let text = path.to_str().map(str::to_owned);
    text.ok_or_else(|| Error::new(format!("{} is not UTF-8", path.display())))
}

fn collect(file: PathBuf, path: String, found: &mut Vec<(String, PathBuf)>) -> Result<()> {
    if fs::symlink_metadata(&file)?.is_dir() {
        for child in fs::read_dir(&file)? {
            let child = child?;
            let name = utf8(Path::new(&child.file_name()))?;
            collect(child.path(), format!("{path}/{name}"), found)?;
        }
    }
    found.push((path, file));
    Ok(())
}

/// A bundle's chunks, deduplicated and compressed. Installers and AppImages are their own packs.
struct Pack {
    file: File,
    offset: u64,
    known: HashMap<String, usize>,
}

impl Pack {
    fn add(&mut self, hash: String, data: &[u8], chunks: &mut Vec<IndexChunk>) -> Result<usize> {
        if let Some(&known) = self.known.get(&hash) {
            return Ok(known);
        }
        let packed = compress(data)?;
        let compressed = packed.len() < data.len();
        let stored = if compressed { &packed } else { data };
        self.file.write_all(stored)?;
        self.known.insert(hash.clone(), chunks.len());
        chunks.push(IndexChunk {
            hash,
            offset: self.offset,
            size: stored.len() as u64,
            length: data.len() as u64,
            compressed,
        });
        self.offset += stored.len() as u64;
        Ok(chunks.len() - 1)
    }
}

/// Writes the index, and a pack for bundles, to `dist`.
pub(crate) fn build_index(
    source: &Path,
    platform: UpdatePlatform,
    arch: &str,
    dist: &Path,
) -> Result<UpdateIndex> {
    let name = utf8(Path::new(source.file_name().unwrap_or_default()))?;
    let mut index = UpdateIndex::new(name.clone());
    let mut pack = None;
    if fs::symlink_metadata(source)?.is_dir() {
        index.pack = format!("update-{}-{arch}.pack", platform.as_str());
        pack = Some(Pack {
            file: File::create(dist.join(&index.pack))?,
            offset: 0,
            known: HashMap::new(),
        });
    }
    let mut paths = Vec::new();
    collect(source.into(), name, &mut paths)?;
    paths.sort();
    for (path, file) in paths {
        let metadata = fs::symlink_metadata(&file)?;
        let mode = mode_of(&metadata);
        let entry = if metadata.is_symlink() {
            let target = utf8(&fs::read_link(&file)?)?;
            IndexEntry::Symlink { path, target }
        } else if metadata.is_dir() {
            IndexEntry::Dir { path, mode }
        } else if metadata.is_file() {
            let mut chunks = Vec::new();
            chunk_file(&file, |chunk, data| {
                chunks.push(match &mut pack {
                    Some(pack) => pack.add(chunk.hash, data, &mut index.chunks)?,
                    None => {
                        index.chunks.push(IndexChunk {
                            hash: chunk.hash,
                            offset: chunk.offset,
                            size: chunk.length,
                            length: chunk.length,
                            compressed: false,
                        });
                        index.chunks.len() - 1
                    }
                });
                Ok(())
            })?;
            let (size, sha512) = sha512_file(&file)?;
            IndexEntry::File {
                path,
                mode,
                size,
                sha512,
                chunks,
            }
        } else {
            bail!("unsupported update source: {}", file.display());
        };
        index.entries.push(entry);
    }
    let json = serde_json::to_vec(&index).map_err(|error| Error::new(error.to_string()))?;
    fs::write(dist.join(platform.index_name(arch)), compress(&json)?)?;
    Ok(index)
}
