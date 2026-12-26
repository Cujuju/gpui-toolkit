use crate::Result;
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256, Sha512};
use std::{fs::File, io::Read, path::Path};

/// Bounds hashing memory independently of file size.
pub(crate) const READ_BUFFER_BYTES: usize = 1024 * 1024;

pub(crate) fn base64(bytes: impl AsRef<[u8]>) -> String {
    STANDARD.encode(bytes)
}

pub(crate) fn decode_base64(text: &str) -> Option<Vec<u8>> {
    STANDARD.decode(text).ok()
}

pub(crate) fn sha256(bytes: &[u8]) -> String {
    base64(Sha256::digest(bytes))
}

pub(crate) fn sha512(bytes: &[u8]) -> String {
    base64(Sha512::digest(bytes))
}

fn digest<D: Digest>(mut reader: impl Read) -> Result<(u64, Vec<u8>)> {
    let mut hash = D::new();
    let mut buffer = vec![0; READ_BUFFER_BYTES];
    let mut size = 0;
    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            return Ok((size, hash.finalize().to_vec()));
        }
        hash.update(&buffer[..count]);
        size += count as u64;
    }
}

/// The size and base64 SHA-512 of everything `reader` yields.
pub(crate) fn sha512_reader(reader: impl Read) -> Result<(u64, String)> {
    let (size, hash) = digest::<Sha512>(reader)?;
    Ok((size, base64(hash)))
}

/// The digest GitHub reports for a release asset with this file's contents.
pub(crate) fn github_digest(path: &Path) -> Result<String> {
    let (_, hash) = digest::<Sha256>(File::open(path)?)?;
    let hex: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!("sha256:{hex}"))
}

pub(crate) fn sha512_file(path: &Path) -> Result<(u64, String)> {
    sha512_reader(File::open(path)?)
}
