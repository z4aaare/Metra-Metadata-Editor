//! WebP metadata through the RIFF `EXIF` and `XMP ` chunks. Image data chunks are copied byte for byte.
use super::exif_write::{build_exif, is_exif_key};
use super::image_meta::exif_xmp_fields;
use super::{create_backup, xmp, GpsCoordinates, MetadataField};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

struct Ck { fourcc: [u8; 4], off: usize, size: usize } // off = start of payload

fn list_chunks(d: &[u8]) -> Result<Vec<Ck>, String> {
    if d.len() < 12 || &d[0..4] != b"RIFF" || &d[8..12] != b"WEBP" { return Err("Not a valid WebP file".into()); }
    let mut v = Vec::new();
    let mut pos = 12;
    while pos + 8 <= d.len() {
        let size = u32::from_le_bytes([d[pos + 4], d[pos + 5], d[pos + 6], d[pos + 7]]) as usize;
        let off = pos + 8;
        if off + size > d.len() { return Err("WebP chunk structure is truncated".into()); }
        v.push(Ck { fourcc: [d[pos], d[pos + 1], d[pos + 2], d[pos + 3]], off, size });
        pos = off + size + (size & 1);
    }
    Ok(v)
}

/// (width, height, has_alpha) from the image chunk of a simple file or a VP8X canvas.
fn dims(d: &[u8], cks: &[Ck]) -> Option<(u32, u32, bool)> {
    for c in cks {
        let p = &d[c.off..c.off + c.size];
        match &c.fourcc {
            b"VP8X" if p.len() >= 10 => {
                let w = 1 + (p[4] as u32 | (p[5] as u32) << 8 | (p[6] as u32) << 16);
                let h = 1 + (p[7] as u32 | (p[8] as u32) << 8 | (p[9] as u32) << 16);
                return Some((w, h, p[0] & 0x10 != 0));
            }
            b"VP8 " if p.len() >= 10 && p[3..6] == [0x9D, 0x01, 0x2A] => {
                return Some(((u16::from_le_bytes([p[6], p[7]]) & 0x3FFF) as u32, (u16::from_le_bytes([p[8], p[9]]) & 0x3FFF) as u32, false));
            }
            b"VP8L" if p.len() >= 5 && p[0] == 0x2F => {
                let b = u32::from_le_bytes([p[1], p[2], p[3], p[4]]);
                return Some(((b & 0x3FFF) + 1, ((b >> 14) & 0x3FFF) + 1, (b >> 28) & 1 == 1));
            }
            _ => {}
        }
    }
    None
}

fn payload<'a>(d: &'a [u8], cks: &[Ck], id: &[u8; 4]) -> Option<&'a [u8]> {
    cks.iter().find(|c| &c.fourcc == id).map(|c| &d[c.off..c.off + c.size])
}

/// Reads at most the first `cap` bytes (WebP metadata sits before or after the image; animated files can be large).
fn load(path: &Path) -> Result<Vec<u8>, String> {
    let mut f = File::open(path).map_err(|e| format!("Could not open file: {e}"))?;
    let len = f.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
    if len > 256 * 1024 * 1024 { return Err("WebP file is too large to edit safely".into()); }
    f.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    let mut d = Vec::with_capacity(len as usize);
    f.read_to_end(&mut d).map_err(|e| format!("Could not read WebP: {e}"))?;
    Ok(d)
}

pub fn read_webp(path: &Path) -> Result<(Vec<MetadataField>, Option<GpsCoordinates>), String> {
    let d = load(path)?;
    let cks = list_chunks(&d)?;
    let mut fields = Vec::new();
    if let Some((w, h, _)) = dims(&d, &cks) {
        let ro = |k: &str, v: String| MetadataField { key: k.into(), value: v, category: "Image".into(), ..Default::default() };
        fields.push(ro("Dimensions", format!("{w} x {h}")));
        fields.push(ro("Width", format!("{w} pixels")));
        fields.push(ro("Height", format!("{h} pixels")));
    }
    let exif = payload(&d, &cks, b"EXIF");
    let xmp_s = payload(&d, &cks, b"XMP ").map(|p| String::from_utf8_lossy(p).into_owned());
    let (f2, gps) = exif_xmp_fields(exif, xmp_s.as_deref());
    fields.extend(f2);
    Ok((fields, gps))
}

fn ck(id: &[u8; 4], p: &[u8]) -> Vec<u8> {
    let mut v = id.to_vec();
    v.extend((p.len() as u32).to_le_bytes());
    v.extend(p);
    if p.len() & 1 == 1 { v.push(0); }
    v
}

fn assemble(d: &[u8], cks: &[Ck], exif: Option<Vec<u8>>, xmp_s: Option<String>) -> Result<Vec<u8>, String> {
    let (w, h, alpha) = dims(d, cks).ok_or("Could not read the WebP size")?;
    let mut flags = cks.iter().find(|c| &c.fourcc == b"VP8X").map_or(if alpha { 0x10 } else { 0 }, |c| d[c.off]);
    flags &= !0x0C;
    if exif.is_some() { flags |= 0x08; }
    if xmp_s.is_some() { flags |= 0x04; }
    let mut vp8x = match cks.iter().find(|c| &c.fourcc == b"VP8X") {
        Some(c) if c.size >= 10 => d[c.off..c.off + c.size].to_vec(),
        _ => {
            let (cw, ch) = (w - 1, h - 1);
            vec![0, 0, 0, 0, cw as u8, (cw >> 8) as u8, (cw >> 16) as u8, ch as u8, (ch >> 8) as u8, (ch >> 16) as u8]
        }
    };
    vp8x[0] = flags;
    let mut body = b"WEBP".to_vec();
    body.extend(ck(b"VP8X", &vp8x));
    for c in cks {
        if matches!(&c.fourcc, b"VP8X" | b"EXIF" | b"XMP ") { continue; }
        body.extend(ck(&c.fourcc, &d[c.off..c.off + c.size]));
    }
    if let Some(e) = exif { body.extend(ck(b"EXIF", &e)); }
    if let Some(x) = xmp_s { body.extend(ck(b"XMP ", x.as_bytes())); }
    let mut out = b"RIFF".to_vec();
    out.extend((body.len() as u32).to_le_bytes());
    out.extend(body);
    Ok(out)
}

/// Registry edits only (EXIF + XMP). Free-form keys are not a WebP concept.
pub fn write_webp_edits(path: &Path, edits: &[(String, String)], make_backup: bool) -> Result<(), String> {
    if let Some((k, _)) = edits.iter().find(|(k, _)| !is_exif_key(k)) { return Err(format!("{k} can't be edited")); }
    let d = load(path)?;
    let cks = list_chunks(&d)?;
    let old_exif = payload(&d, &cks, b"EXIF").map(|e| e.strip_prefix(b"Exif\0\0").unwrap_or(e).to_vec());
    let old_xmp = payload(&d, &cks, b"XMP ").map(|p| String::from_utf8_lossy(p).into_owned());
    let tiff = build_exif(old_exif.as_deref(), edits)?;
    let exif = if tiff.len() > 8 { Some(tiff) } else { None };
    let strip = edits.iter().any(|(k, _)| k == "GPS");
    let new_xmp = xmp::apply(old_xmp.as_deref(), edits, strip);
    let out = assemble(&d, &cks, exif, new_xmp)?;
    if make_backup { create_backup(path)?; }
    crate::metadata::write_atomic(path, out).map_err(|e| format!("Could not save WebP: {e}"))
}

pub fn strip_webp_all(path: &Path, make_backup: bool) -> Result<(), String> {
    let d = load(path)?;
    let cks = list_chunks(&d)?;
    let out = assemble(&d, &cks, None, None)?;
    if make_backup { create_backup(path)?; }
    crate::metadata::write_atomic(path, out).map_err(|e| format!("Could not save WebP: {e}"))
}

pub fn read_xmp_and_exif(path: &Path) -> Result<(Option<Vec<u8>>, Option<String>), String> {
    let d = load(path)?;
    let cks = list_chunks(&d)?;
    Ok((payload(&d, &cks, b"EXIF").map(|e| e.to_vec()), payload(&d, &cks, b"XMP ").map(|p| String::from_utf8_lossy(p).into_owned())))
}
