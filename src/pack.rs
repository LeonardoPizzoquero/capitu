//! The file as bytes: name, checksum and compressed contents.
use std::io::{Read, Write};

use ppmd_rust::{Ppmd7Decoder, Ppmd7Encoder};
use sha2::{Digest, Sha256};

use crate::error::Error;

const ORDER: u32 = 8;
const MEMORY: u32 = 64 << 20;
const STORED: u8 = 0;
const SQUEEZED: u8 = 1;
const NAME_LIMIT: usize = 200;

/// A file: its name and what is in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    /// Name without folders. May be empty.
    pub name: String,
    /// The bytes of the file.
    pub data: Vec<u8>,
}

fn squeeze(data: &[u8]) -> Option<Vec<u8>> {
    let mut encoder = Ppmd7Encoder::new(Vec::new(), ORDER, MEMORY).ok()?;
    encoder.write_all(data).ok()?;
    encoder.finish(false).ok()
}

pub fn pack(file: &File) -> Vec<u8> {
    let mut name = file.name.rsplit(['/', '\\']).next().unwrap_or_default();
    while name.len() > NAME_LIMIT {
        let mut end = name.len() - 1;
        while !name.is_char_boundary(end) {
            end -= 1;
        }
        name = &name[..end];
    }
    let (method, body) = match squeeze(&file.data) {
        Some(small) if small.len() < file.data.len() => (SQUEEZED, small),
        _ => (STORED, file.data.clone()),
    };
    let mut out = vec![method, name.len() as u8];
    out.extend(name.as_bytes());
    out.extend((file.data.len() as u64).to_le_bytes());
    out.extend(Sha256::digest(&file.data));
    out.extend(body);
    out
}

pub fn unpack(bytes: &[u8]) -> Result<File, Error> {
    parse(bytes).ok_or(Error::BadChecksum)
}

fn parse(bytes: &[u8]) -> Option<File> {
    let (&method, rest) = bytes.split_first()?;
    let (&length, rest) = rest.split_first()?;
    let (name, rest) = rest.split_at_checked(length as usize)?;
    let name = std::str::from_utf8(name).ok()?;
    let (size, rest) = rest.split_first_chunk::<8>()?;
    let (sum, body) = rest.split_first_chunk::<32>()?;
    let size = u64::from_le_bytes(*size);
    let data = match method {
        STORED => body.to_vec(),
        SQUEEZED => {
            let mut data = Vec::new();
            Ppmd7Decoder::new(body, ORDER, MEMORY).ok()?.take(size).read_to_end(&mut data).ok()?;
            data
        }
        _ => return None,
    };
    let safe = !name.contains(['/', '\\', '\0']) && name != "..";
    (safe && data.len() as u64 == size && Sha256::digest(&data)[..] == sum[..])
        .then(|| File { name: name.into(), data })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(name: &str, data: &[u8]) -> File {
        unpack(&pack(&File { name: name.into(), data: data.into() })).unwrap()
    }

    #[test]
    fn keeps_name_and_bytes() {
        let text = "Uma noite destas, vindo da cidade. ".repeat(50);
        assert_eq!(
            round("a/b/livro.txt", text.as_bytes()),
            File { name: "livro.txt".into(), data: text.clone().into() }
        );
        assert!(pack(&File { name: String::new(), data: text.clone().into() }).len() < text.len() / 4);
        assert_eq!(round("", b"").data, b"");
        assert_eq!(round("", &[7]).data, [7]);
        assert_eq!(round(&"é".repeat(300), b"x").name, "é".repeat(100));
    }

    #[test]
    fn refuses_damage() {
        let mut bytes = pack(&File { name: "x".into(), data: b"some text some text some text".into() });
        assert_eq!(unpack(&[]), Err(Error::BadChecksum));
        bytes[20] ^= 1;
        assert_eq!(unpack(&bytes), Err(Error::BadChecksum));
    }
}
