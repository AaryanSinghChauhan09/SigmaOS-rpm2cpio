//! SigmaOS-rpm2cpio — rpm2cpio(1)-compatible RPM payload extractor.
//!
//! Parses the RPM container format (96-byte lead, signature header,
//! main header) and emits the (decompressed) cpio archive payload to
//! stdout, exactly like upstream `rpm2cpio`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::io::{self, Read, Write};

/// Errors raised by this component.
#[derive(Debug, thiserror::Error)]
pub enum ComponentError {
    /// I/O failure.
    #[error("{0}")]
    Io(#[from] io::Error),
    /// Not an RPM file.
    #[error("{0}: not an RPM file (bad magic)")]
    BadMagic(String),
    /// Truncated or malformed RPM structure.
    #[error("{0}: malformed RPM structure")]
    Malformed(&'static str),
    /// Unsupported payload compression.
    #[error("unsupported payload compression")]
    UnsupportedCompression,
}

/// Result alias.
pub type ComponentResult<T> = Result<T, ComponentError>;

const LEAD_SIZE: usize = 96;
const LEAD_MAGIC: &[u8; 4] = b"\xed\xab\xee\xdb";
const HEADER_MAGIC: &[u8; 3] = b"\x8e\xad\xe8";
const HEADER_PREFIX: usize = 16; // magic(4) + nindex(4) + hsize(4) + reserved(4)

fn be32(b: &[u8]) -> u32 {
    u32::from_be_bytes(b[..4].try_into().unwrap_or([0; 4]))
}

/// Locate the payload offset within an RPM image.
///
/// Layout: lead(96) → signature header → main header → payload.
/// Each header is `16 + 16*nindex + hsize` bytes.
pub fn payload_offset(data: &[u8]) -> ComponentResult<usize> {
    if data.len() < LEAD_SIZE || &data[0..4] != LEAD_MAGIC {
        return Err(ComponentError::Malformed("lead"));
    }
    let mut off = LEAD_SIZE;
    for _ in 0..2 {
        // signature header then main header
        if off + HEADER_PREFIX > data.len() || &data[off..off + 3] != HEADER_MAGIC {
            return Err(ComponentError::Malformed("header magic"));
        }
        let nindex = be32(&data[off + 8..off + 12]) as usize;
        let hsize = be32(&data[off + 12..off + 16]) as usize;
        let total = HEADER_PREFIX + 16 * nindex + hsize;
        if off + total > data.len() {
            return Err(ComponentError::Malformed("header size"));
        }
        off += total;
    }
    Ok(off)
}

/// Compression detected from payload magic bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compression {
    /// Uncompressed cpio.
    None,
    /// gzip.
    Gzip,
    /// xz.
    Xz,
    /// bzip2.
    Bzip2,
    /// zstd.
    Zstd,
}

/// Detect payload compression from leading magic bytes.
pub fn detect_compression(payload: &[u8]) -> ComponentResult<Compression> {
    if payload.starts_with(&[0x1f, 0x8b]) {
        Ok(Compression::Gzip)
    } else if payload.starts_with(&[0xfd, b'7', b'z', b'X', b'Z', 0x00]) {
        Ok(Compression::Xz)
    } else if payload.starts_with(b"BZh") {
        Ok(Compression::Bzip2)
    } else if payload.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        Ok(Compression::Zstd)
    } else if payload.starts_with(b"070701")
        || payload.starts_with(b"070702")
        || payload.starts_with(b"070707")
        || payload.starts_with(b"newc")
        || payload.starts_with(b"bin")
    {
        Ok(Compression::None)
    } else {
        // Some RPMs store a cpio archive without a recognizable magic
        // in the first bytes we checked; treat unknown as uncompressed.
        Ok(Compression::None)
    }
}

/// Decompress a payload buffer according to its detected format.
pub fn decompress(payload: &[u8]) -> ComponentResult<Vec<u8>> {
    match detect_compression(payload)? {
        Compression::None => Ok(payload.to_vec()),
        Compression::Gzip => {
            let mut out = Vec::new();
            flate2::read::GzDecoder::new(payload).read_to_end(&mut out)?;
            Ok(out)
        }
        Compression::Xz => {
            let mut out = Vec::new();
            xz2::read::XzDecoder::new(payload).read_to_end(&mut out)?;
            Ok(out)
        }
        Compression::Bzip2 => {
            let mut out = Vec::new();
            bzip2::read::BzDecoder::new(payload).read_to_end(&mut out)?;
            Ok(out)
        }
        Compression::Zstd => {
            let mut out = Vec::new();
            zstd::stream::read::Decoder::new(payload)?.read_to_end(&mut out)?;
            Ok(out)
        }
    }
}

/// Extract the cpio payload from an RPM image.
pub fn extract(data: &[u8]) -> ComponentResult<Vec<u8>> {
    let off = payload_offset(data)?;
    decompress(&data[off..])
}

/// Stream-extract: read RPM from `reader`, write cpio to `writer`.
pub fn extract_stream<R: Read, W: Write>(mut r: R, mut w: W) -> ComponentResult<()> {
    let mut data = Vec::new();
    r.read_to_end(&mut data)?;
    w.write_all(&extract(&data)?)?;
    Ok(())
}
