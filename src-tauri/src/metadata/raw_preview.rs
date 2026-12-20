//! Embedded JPEG preview of RAW files: one entry point for TIFF-based RAW (see `tiff`), Fujifilm RAF and Canon CR3.
use super::tiff::{self, finish_jpeg, largest_jpeg_in, Rd, MAX_PREVIEW_BYTES, SCAN_BYTES};
use std::path::Path;

/// Largest embedded JPEG preview for the detected format name, `Ok(None)` when the file has none or the format has no preview.
pub fn read_preview(path: &Path, fmt: &str) -> Result<Option<Vec<u8>>, String> {
    if fmt.contains("RAF") { read_raf(path) }
    else if fmt.contains("CR3") { read_cr3(path) }
    else if super::write::is_tiff_family(fmt) { tiff::read_embedded_preview(path) }
    else { Ok(None) }
}

/// RAF: the header stores the JPEG's offset and length (big endian) at bytes 84 and 88.
fn read_raf(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let mut rd = Rd::open(path)?;
    let Some(h) = rd.at(0, 92) else { return Ok(None) };
    if !h.starts_with(b"FUJIFILMCCD-RAW") { return Ok(None); }
    let off = u32::from_be_bytes([h[84], h[85], h[86], h[87]]) as u64;
    let len = u32::from_be_bytes([h[88], h[89], h[90], h[91]]) as u64;
    if len >= 4 && len <= MAX_PREVIEW_BYTES && off.checked_add(len).map_or(false, |e| e <= rd.len) {
        if let Some(j) = rd.at(off, len as usize).and_then(finish_jpeg) { return Ok(Some(j)); }
    }
    // unusual header: look for a whole JPEG near the file head
    Ok(rd.at(0, rd.len.min(SCAN_BYTES) as usize).and_then(|b| largest_jpeg_in(&b)))
}

/// CR3 (ISO BMFF): the previews live in `uuid` boxes (PRVW, THMB inside `moov`) before `mdat`. Scans the payload of each
/// top-level `moov` / `uuid` box (capped) and keeps the largest JPEG.
fn read_cr3(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let mut rd = Rd::open(path)?;
    let (mut pos, mut best): (u64, Option<Vec<u8>>) = (0, None);
    while let Some(h) = rd.at(pos, 16).or_else(|| rd.at(pos, 8)) {
        let mut size = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as u64;
        let mut hdr = 8u64;
        if size == 1 {
            if h.len() < 16 { break; }
            size = u64::from_be_bytes(h[8..16].try_into().unwrap());
            hdr = 16;
        } else if size == 0 { size = rd.len - pos; }
        if size < hdr { break; }
        match &h[4..8] {
            b"mdat" => break,
            b"moov" | b"uuid" => {
                let n = (size - hdr).min(rd.len.saturating_sub(pos + hdr)).min(SCAN_BYTES) as usize;
                if let Some(j) = rd.at(pos + hdr, n).and_then(|b| largest_jpeg_in(&b)) {
                    if best.as_ref().map_or(true, |b| j.len() > b.len()) { best = Some(j); }
                }
            }
            _ => {}
        }
        pos = match pos.checked_add(size) { Some(p) => p, None => break };
    }
    Ok(best.filter(|j| j.len() as u64 <= MAX_PREVIEW_BYTES))
}
