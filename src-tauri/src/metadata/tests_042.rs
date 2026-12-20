//! 0.4.2 tests: preview extraction for RAF, CR3, MakerNote-style fallback and SubIFD type 13.
use super::raw_preview::read_preview;
use std::fs;
use std::path::PathBuf;

fn tmp(name: &str, content: &[u8]) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!("metra042_{}_{}", std::process::id(), name));
    fs::write(&p, content).unwrap();
    p
}

/// Baseline JPEG with entropy data that contains a stuffed FF 00 and a nested thumbnail inside APP1.
fn jpeg(entropy: usize) -> Vec<u8> {
    let thumb = [0xFF, 0xD8, 0xFF, 0xD9];
    let mut j = vec![0xFF, 0xD8, 0xFF, 0xE1];
    j.extend(((thumb.len() + 2) as u16).to_be_bytes());
    j.extend(thumb);
    j.extend([0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0x01, 0x00, 0x01, 0x01, 0x01, 0x11, 0x00]);
    j.extend([0xFF, 0xDA, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3F, 0x00]);
    j.extend(std::iter::repeat(0x55).take(entropy));
    j.extend([0xFF, 0x00, 0xFF, 0xD9]);
    j
}

#[test]
fn raf_preview_from_header_pointers() {
    let j = jpeg(300);
    let mut f = b"FUJIFILMCCD-RAW 0201FF129502X-T20".to_vec();
    f.resize(84, 0);
    f.extend(100u32.to_be_bytes());
    f.extend((j.len() as u32).to_be_bytes());
    f.resize(100, 0);
    f.extend(&j);
    f.extend([0u8; 64]); // raw data stand-in
    let p = tmp("a.raf", &f);
    assert_eq!(read_preview(&p, "RAW (Fujifilm RAF)").unwrap().expect("preview"), j);
    let _ = fs::remove_file(p);
}

#[test]
fn raf_without_preview_is_none() {
    let mut f = b"FUJIFILMCCD-RAW 0201FF129502X-T20".to_vec();
    f.resize(200, 0);
    let p = tmp("b.raf", &f);
    assert!(read_preview(&p, "RAW (Fujifilm RAF)").unwrap().is_none());
    let _ = fs::remove_file(p);
}

fn bmff(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut b = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    b.extend(kind);
    b.extend(body);
    b
}

#[test]
fn cr3_largest_uuid_jpeg_wins_and_mdat_is_not_scanned() {
    let (small, big, decoy) = (jpeg(10), jpeg(2000), jpeg(9000));
    let mut f = bmff(b"ftyp", b"crx \0\0\0\x01crx isom");
    f.extend(bmff(b"moov", &bmff(b"uuid", &[&[7u8; 16][..], &small].concat())));
    f.extend(bmff(b"uuid", &[&[9u8; 16][..], &[0u8; 8], &big].concat()));
    f.extend(bmff(b"mdat", &decoy));
    let p = tmp("c.cr3", &f);
    assert_eq!(read_preview(&p, "RAW (Canon CR3)").unwrap().expect("preview"), big);
    let _ = fs::remove_file(p);
}

#[test]
fn cr3_without_jpeg_is_none() {
    let mut f = bmff(b"ftyp", b"crx \0\0\0\x01crx isom");
    f.extend(bmff(b"moov", &[1u8; 64]));
    f.extend(bmff(b"mdat", &[2u8; 64]));
    let p = tmp("d.cr3", &f);
    assert!(read_preview(&p, "RAW (Canon CR3)").unwrap().is_none());
    let _ = fs::remove_file(p);
}

fn le_header(ifd0: u32) -> Vec<u8> {
    let mut h = b"II".to_vec();
    h.extend(42u16.to_le_bytes());
    h.extend(ifd0.to_le_bytes());
    h
}

#[test]
fn tiff_fallback_finds_makernote_style_preview() {
    // IFD0 has no preview tags; the JPEG just sits after it (ARW / ORF / PEF MakerNote previews)
    let j = jpeg(500);
    let mut f = le_header(8);
    f.extend(1u16.to_le_bytes());
    for v in [0x0100u16, 4, 0] { f.extend(v.to_le_bytes()); } // tag, type, count(lo)
    f.extend([0u8; 2]); // count(hi)
    f.extend(64u32.to_le_bytes());
    f.extend(0u32.to_le_bytes());
    f.extend([0xABu8; 17]);
    f.extend(&j);
    f.extend([0u8; 100]);
    let p = tmp("e.arw", &f);
    assert_eq!(read_preview(&p, "RAW (Sony ARW)").unwrap().expect("preview"), j);
    let _ = fs::remove_file(p);
}

#[test]
fn subifd_of_type_ifd_13_is_followed() {
    let j = jpeg(200);
    // IFD0 -> SubIFD (type 13) -> strip. Header 8 | IFD0 (18) | SubIFD (2+3*12+4) | jpeg
    let sub_off = 8 + 18u32;
    let jpg_off = sub_off + 2 + 36 + 4;
    let mut f = le_header(8);
    f.extend(1u16.to_le_bytes());
    f.extend(0x014Au16.to_le_bytes()); f.extend(13u16.to_le_bytes()); f.extend(1u32.to_le_bytes()); f.extend(sub_off.to_le_bytes());
    f.extend(0u32.to_le_bytes());
    f.extend(3u16.to_le_bytes());
    for (t, v) in [(0x0103u16, 7u32), (0x0111, jpg_off), (0x0117, j.len() as u32)] {
        f.extend(t.to_le_bytes()); f.extend(4u16.to_le_bytes()); f.extend(1u32.to_le_bytes()); f.extend(v.to_le_bytes());
    }
    f.extend(0u32.to_le_bytes());
    f.extend(&j);
    let p = tmp("f.dng", &f);
    assert_eq!(read_preview(&p, "TIFF / RAW Image").unwrap().expect("preview"), j);
    let _ = fs::remove_file(p);
}

#[test]
fn trailing_padding_beyond_4k_is_trimmed() {
    let j = jpeg(100);
    let mut padded = j.clone();
    padded.extend(vec![0u8; 20_000]);
    let mut f = le_header(8);
    f.extend(2u16.to_le_bytes());
    let off = 8 + 2 + 24 + 4;
    for (t, v) in [(0x0201u16, off as u32), (0x0202, padded.len() as u32)] {
        f.extend(t.to_le_bytes()); f.extend(4u16.to_le_bytes()); f.extend(1u32.to_le_bytes()); f.extend(v.to_le_bytes());
    }
    f.extend(0u32.to_le_bytes());
    f.extend(&padded);
    let p = tmp("g.tif", &f);
    assert_eq!(read_preview(&p, "TIFF / RAW Image").unwrap().expect("preview"), j);
    let _ = fs::remove_file(p);
}
