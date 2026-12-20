//! 0.4.1 tests: embedded JPEG preview extraction from TIFF / DNG / RAW.
use super::tiff::read_embedded_preview;
use std::fs;
use std::path::PathBuf;

fn tmp(name: &str, content: &[u8]) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!("metra041_{}_{}", std::process::id(), name));
    fs::write(&p, content).unwrap();
    p
}

/// Minimal JPEG: SOI, optional COM padding, SOF<marker> frame header, EOI.
fn jpeg(sof: u8, pad: usize) -> Vec<u8> {
    let mut j = vec![0xFF, 0xD8];
    if pad > 0 {
        j.extend([0xFF, 0xFE]);
        j.extend(((pad + 2) as u16).to_be_bytes());
        j.extend(vec![b'x'; pad]);
    }
    j.extend([0xFF, sof, 0x00, 0x0B, 0x08, 0x00, 0x01, 0x00, 0x01, 0x01, 0x01, 0x11, 0x00]);
    j.extend([0xFF, 0xD9]);
    j
}

/// Little-endian IFD with inline (type, value) entries `(tag, type, count, value)`.
fn ifd(entries: &[(u16, u16, u32, u32)], next: u32) -> Vec<u8> {
    let mut b = (entries.len() as u16).to_le_bytes().to_vec();
    for &(tag, ty, count, val) in entries {
        b.extend(tag.to_le_bytes());
        b.extend(ty.to_le_bytes());
        b.extend(count.to_le_bytes());
        b.extend(val.to_le_bytes());
    }
    b.extend(next.to_le_bytes());
    b
}
fn header(ifd0: u32) -> Vec<u8> {
    let mut h = b"II".to_vec();
    h.extend(42u16.to_le_bytes());
    h.extend(ifd0.to_le_bytes());
    h
}

#[test]
fn preview_from_jpeg_interchange_tags() {
    let thumb = jpeg(0xC0, 10);
    let mut f = header(8);
    let ifd_len = 2 + 2 * 12 + 4;
    let data_off = (8 + ifd_len) as u32;
    f.extend(ifd(&[(0x0201, 4, 1, data_off), (0x0202, 4, 1, thumb.len() as u32)], 0));
    f.extend(&thumb);
    let p = tmp("thumb.tif", &f);
    let got = read_embedded_preview(&p).unwrap().expect("preview");
    assert_eq!(got, thumb);
    let _ = fs::remove_file(p);
}

#[test]
fn largest_preview_wins_across_subifd_and_ifd1() {
    let small = jpeg(0xC0, 5);
    let big = jpeg(0xC2, 400); // progressive is fine
    // layout: header | IFD0 (SubIFD ptr, next->IFD1) | IFD1 (thumb) | SubIFD (strip) | small | big
    let ifd0_len = 2 + 12 + 4;
    let ifd1_len = 2 + 2 * 12 + 4;
    let sub_len = 2 + 3 * 12 + 4;
    let ifd1_off = 8 + ifd0_len;
    let sub_off = ifd1_off + ifd1_len;
    let small_off = (sub_off + sub_len) as u32;
    let big_off = small_off + small.len() as u32;
    let mut f = header(8);
    f.extend(ifd(&[(0x014A, 4, 1, sub_off as u32)], ifd1_off as u32));
    f.extend(ifd(&[(0x0201, 4, 1, small_off), (0x0202, 4, 1, small.len() as u32)], 0));
    f.extend(ifd(&[(0x0103, 3, 1, 7), (0x0111, 4, 1, big_off), (0x0117, 4, 1, big.len() as u32)], 0));
    f.extend(&small);
    f.extend(&big);
    let p = tmp("dng.dng", &f);
    let got = read_embedded_preview(&p).unwrap().expect("preview");
    assert_eq!(got, big);
    let _ = fs::remove_file(p);
}

#[test]
fn lossless_raw_strip_is_not_a_preview() {
    let raw = jpeg(0xC3, 20); // SOF3 = lossless JPEG sensor data
    let mut f = header(8);
    let data_off = (8 + 2 + 2 * 12 + 4) as u32;
    f.extend(ifd(&[(0x0111, 4, 1, data_off), (0x0117, 4, 1, raw.len() as u32)], 0));
    f.extend(&raw);
    let p = tmp("lossless.dng", &f);
    assert!(read_embedded_preview(&p).unwrap().is_none());
    let _ = fs::remove_file(p);
}

#[test]
fn no_preview_and_bad_ranges_give_none() {
    let mut f = header(8);
    f.extend(ifd(&[(0x0100, 4, 1, 64)], 0));
    let p = tmp("plain.tif", &f);
    assert!(read_embedded_preview(&p).unwrap().is_none());
    let _ = fs::remove_file(p);

    // length points past the end of the file
    let mut f = header(8);
    f.extend(ifd(&[(0x0201, 4, 1, 100), (0x0202, 4, 1, 9999)], 0));
    let p = tmp("badrange.tif", &f);
    assert!(read_embedded_preview(&p).unwrap().is_none());
    let _ = fs::remove_file(p);

    // not a TIFF at all
    let p = tmp("junk.bin", b"hello world, definitely not a tiff");
    assert!(read_embedded_preview(&p).is_err());
    let _ = fs::remove_file(p);
}

#[test]
fn ifd_loop_does_not_hang() {
    let mut f = header(8);
    f.extend(ifd(&[(0x0100, 4, 1, 1)], 8)); // next IFD points back to itself
    let p = tmp("loop.tif", &f);
    assert!(read_embedded_preview(&p).unwrap().is_none());
    let _ = fs::remove_file(p);
}
