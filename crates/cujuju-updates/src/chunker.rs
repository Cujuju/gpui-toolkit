//! Gear content-defined chunking. Boundaries must match published indexes byte for byte.
use crate::{Result, hash};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{fs::File, io::Read, path::Path, sync::LazyLock};

/// Small chunks preserve reuse around changed bytes.
const MIN_CHUNK: usize = 16 * 1024;
/// The average balances index size and download reuse.
const AVG_CHUNK: usize = 64 * 1024;
/// Caps memory and the cost of a changed chunk.
const MAX_CHUNK: usize = 256 * 1024;
/// Normalization favors cuts near the average.
const STRICT_MASK: u32 = (AVG_CHUNK * 2 - 1) as u32;
/// After the average, cuts become more likely.
const LOOSE_MASK: u32 = (AVG_CHUNK / 2 - 1) as u32;
/// One gear value for every possible byte.
const BYTE_VALUES: usize = 256;

/// Recorded in each index. A reader with other parameters can't reuse its chunks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Chunking {
    algorithm: &'static str,
    min: usize,
    avg: usize,
    max: usize,
}

pub(crate) const CHUNKING: Chunking = Chunking {
    algorithm: "gear-cdc-v1",
    min: MIN_CHUNK,
    avg: AVG_CHUNK,
    max: MAX_CHUNK,
};

static GEAR: LazyLock<[u32; BYTE_VALUES]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        let digest = Sha256::digest(format!("{}:{i}", CHUNKING.algorithm));
        u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]])
    })
});

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Chunk {
    pub offset: u64,
    pub length: u64,
    pub hash: String,
}

/// Splits everything `reader` yields and passes each chunk with its bytes to `visit`.
pub(crate) fn chunk_reader(
    mut reader: impl Read,
    mut visit: impl FnMut(Chunk, &[u8]) -> Result<()>,
) -> Result<()> {
    let gear_values = &*GEAR;
    let mut input = vec![0; MAX_CHUNK];
    let mut chunk = Vec::with_capacity(MAX_CHUNK);
    let mut offset = 0;
    let mut gear = 0_u32;
    let mut cut = |chunk: &mut Vec<u8>| {
        let length = chunk.len() as u64;
        let found = Chunk {
            offset,
            length,
            hash: hash::sha256(chunk),
        };
        offset += length;
        let result = visit(found, chunk);
        chunk.clear();
        result
    };
    loop {
        let count = reader.read(&mut input)?;
        if count == 0 {
            break;
        }
        for &byte in &input[..count] {
            chunk.push(byte);
            if chunk.len() < MIN_CHUNK {
                continue;
            }
            gear = (gear << 1).wrapping_add(gear_values[usize::from(byte)]);
            let mask = if chunk.len() < AVG_CHUNK {
                STRICT_MASK
            } else {
                LOOSE_MASK
            };
            if gear & mask == 0 || chunk.len() == MAX_CHUNK {
                cut(&mut chunk)?;
                gear = 0;
            }
        }
    }
    if chunk.is_empty() {
        return Ok(());
    }
    cut(&mut chunk)
}

pub(crate) fn chunk_file(path: &Path, visit: impl FnMut(Chunk, &[u8]) -> Result<()>) -> Result<()> {
    chunk_reader(File::open(path)?, visit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::pseudo_random_bytes;
    use std::collections::HashSet;

    fn chunks(data: &[u8]) -> Vec<Chunk> {
        let mut found = Vec::new();
        chunk_reader(data, |chunk, bytes| {
            assert_eq!(
                bytes,
                &data[chunk.offset as usize..][..chunk.length as usize]
            );
            found.push(chunk);
            Ok(())
        })
        .unwrap();
        found
    }

    #[test]
    fn chunks_stay_in_bounds_and_resynchronize_after_an_insertion() {
        let data = pseudo_random_bytes();
        let before = chunks(&data);
        assert_eq!(before, chunks(&data));
        for chunk in &before[..before.len() - 1] {
            assert!((MIN_CHUNK as u64..=MAX_CHUNK as u64).contains(&chunk.length));
        }
        assert_eq!(
            before.iter().map(|c| c.length).sum::<u64>(),
            data.len() as u64
        );
        let mut changed = data.clone();
        changed.splice(100..100, *b"inserted bytes");
        let hashes: HashSet<_> = chunks(&changed).into_iter().map(|c| c.hash).collect();
        let kept = before.iter().filter(|c| hashes.contains(&c.hash)).count();
        assert!(kept * 10 > before.len() * 9, "{kept} of {}", before.len());
        assert!(chunks(b"").is_empty());
    }
}
