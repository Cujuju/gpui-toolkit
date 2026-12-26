//! The POSIX `cksum` answer, so the swap script can compare a file with what the app saw.
use crate::{Result, hash::READ_BUFFER_BYTES};
use std::io::Read;

/// Fixed by POSIX.
const POLYNOMIAL: u32 = 0x04C1_1DB7;
const TOP_BIT: u32 = 1 << 31;
const BYTE_VALUES: usize = 256;
const TABLE: [u32; BYTE_VALUES] = table();

const fn table() -> [u32; BYTE_VALUES] {
    let mut table = [0; BYTE_VALUES];
    let mut byte = 0;
    while byte < BYTE_VALUES {
        let mut value = (byte as u32) << 24;
        let mut bit = 0;
        while bit < u8::BITS {
            let carry = value & TOP_BIT != 0;
            value <<= 1;
            if carry {
                value ^= POLYNOMIAL;
            }
            bit += 1;
        }
        table[byte] = value;
        byte += 1;
    }
    table
}

fn add(sum: u32, byte: u8) -> u32 {
    (sum << 8) ^ TABLE[usize::from((sum >> 24) as u8 ^ byte)]
}

/// What `cksum` prints for standard input: the checksum and the size.
pub(crate) fn cksum(mut reader: impl Read) -> Result<String> {
    let mut buffer = vec![0; READ_BUFFER_BYTES];
    let (mut sum, mut size) = (0, 0_u64);
    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        sum = buffer[..count].iter().fold(sum, |sum, &b| add(sum, b));
        size += count as u64;
    }
    // The size follows the contents, lowest byte first, without leading zeros.
    let mut rest = size;
    while rest > 0 {
        sum = add(sum, rest as u8);
        rest >>= u8::BITS;
    }
    Ok(format!("{} {size}", !sum))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Answers from GNU cksum.
    #[test]
    fn matches_the_posix_command() {
        let long = vec![b'a'; READ_BUFFER_BYTES + 1];
        for (bytes, expected) in [
            (&b""[..], "4294967295 0"),
            (b"123456789", "930766865 9"),
            (&long, "127237801 1048577"),
        ] {
            assert_eq!(cksum(bytes).unwrap(), expected);
        }
    }
}
