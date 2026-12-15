use sigmaos_rpm2cpio::*;
use std::io::Write;

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(data).unwrap();
    e.finish().unwrap()
}

/// Build a minimal RPM container: lead + sig header + main header + payload.
fn build_rpm(payload: &[u8]) -> Vec<u8> {
    let mut rpm = vec![0u8; 96];
    rpm[0..4].copy_from_slice(b"\xed\xab\xee\xdb"); // lead magic
    rpm[4] = 4; // major
    rpm[5] = 15; // minor
                 // signature header: magic + nindex=0 + hsize=0
    let mut hdr = Vec::new();
    hdr.extend_from_slice(b"\x8e\xad\xe8");
    hdr.push(1); // version
    hdr.extend_from_slice(&[0, 0, 0, 0]); // reserved
    hdr.extend_from_slice(&[0, 0, 0, 0]); // nindex = 0
    hdr.extend_from_slice(&[0, 0, 0, 0]); // hsize = 0
    rpm.extend_from_slice(&hdr);
    rpm.extend_from_slice(&hdr); // main header (empty too)
    rpm.extend_from_slice(payload);
    rpm
}

#[test]
fn extracts_uncompressed_cpio() {
    let cpio = b"070701".to_vec();
    let rpm = build_rpm(&cpio);
    assert_eq!(extract(&rpm).unwrap(), cpio);
}

#[test]
fn extracts_gzip_payload() {
    let inner = b"070701fakecpio".to_vec();
    let rpm = build_rpm(&gzip(&inner));
    assert_eq!(extract(&rpm).unwrap(), inner);
}

#[test]
fn detects_compression() {
    assert_eq!(detect_compression(b"070701xxx").unwrap(), Compression::None);
    assert_eq!(detect_compression(&gzip(b"x")).unwrap(), Compression::Gzip);
    let xz = [0xfd, b'7', b'z', b'X', b'Z', 0x00];
    assert_eq!(detect_compression(&xz).unwrap(), Compression::Xz);
}

#[test]
fn rejects_non_rpm() {
    assert!(matches!(
        payload_offset(b"not an rpm"),
        Err(ComponentError::Malformed(_))
    ));
}

#[test]
fn rejects_truncated_header() {
    let mut rpm = vec![0u8; 96];
    rpm[0..4].copy_from_slice(b"\xed\xab\xee\xdb");
    rpm.extend_from_slice(&[0u8; 4]); // truncated header
    assert!(extract(&rpm).is_err());
}
