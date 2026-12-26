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

/// The size and base64 SHA-512 of everything `reader` yields.
pub(crate) fn sha512_reader(mut reader: impl Read) -> Result<(u64, String)> {
    let mut hash = Sha512::new();
    let mut buffer = vec![0; READ_BUFFER_BYTES];
    let mut size = 0;
    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            return Ok((size, base64(hash.finalize())));
        }
        hash.update(&buffer[..count]);
        size += count as u64;
    }
}

pub(crate) fn sha512_file(path: &Path) -> Result<(u64, String)> {
    sha512_reader(File::open(path)?)
}
