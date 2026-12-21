//! TIFF / DNG / RAW (NEF, ARW, CR2, ORF, RW2) metadata with **copy-on-write IFDs**.
//!
//! Nothing that already exists in the file is moved or rewritten: new IFD0 / Exif / GPS IFDs and their data are
//! appended at the end, and the 4-byte IFD0 pointer in the header is flipped last. Image data, MakerNotes, SubIFDs
//! and thumbnails keep their offsets. Cost is proportional to the edit, not to the file size.
use super::exif_write::{apply_gps, plan_edits, serialize, E};
use super::{create_backup, GpsCoordinates, MetadataField};
use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

pub(super) struct Rd { f: File, pub(super) len: u64 }
impl Rd {
    pub(super) fn open(path: &Path) -> Result<Rd, String> {
        let mut f = File::open(path).map_err(|e| format!("Could not open file: {e}"))?;
        let len = f.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
        Ok(Rd { f, len })
    }
    pub(super) fn at(&mut self, off: u64, n: usize) -> Option<Vec<u8>> {
        if off.checked_add(n as u64)? > self.len { return None; }
        self.f.seek(SeekFrom::Start(off)).ok()?;
        let mut b = vec![0u8; n];
        self.f.read_exact(&mut b).ok()?;
        Some(b)
    }
}

fn r16(b: &[u8], le: bool) -> u16 { if le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) } }
fn r32(b: &[u8], le: bool) -> u32 { if le { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } else { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) } }
fn w16(le: bool, v: u16) -> [u8; 2] { if le { v.to_le_bytes() } else { v.to_be_bytes() } }
fn w32(le: bool, v: u32) -> [u8; 4] { if le { v.to_le_bytes() } else { v.to_be_bytes() } }
fn unit(ty: u16) -> u64 { match ty { 3 | 8 => 2, 4 | 9 | 11 | 13 => 4, 5 | 10 | 12 => 8, _ => 1 } }

/// (little endian, offset of IFD0). Accepts classic TIFF and the RAW variants (ORF "IIRO", RW2 "IIU").
fn header(rd: &mut Rd) -> Result<(bool, u32), String> {
    let h = rd.at(0, 8).ok_or("File is too short for a TIFF header")?;
    let le = match &h[0..2] { b"II" => true, b"MM" => false, _ => return Err("Not a TIFF-based file".into()) };
    match r16(&h[2..4], le) {
        42 | 0x4F52 | 0x5352 | 0x55 => Ok((le, r32(&h[4..8], le))),
        43 => Err("BigTIFF is not supported".into()),
        _ => Err("Not a TIFF-based file".into()),
    }
}

struct RawIfd { entries: Vec<[u8; 12]>, next: u32 }

fn read_ifd(rd: &mut Rd, off: u32, le: bool) -> Option<RawIfd> {
    let n = r16(&rd.at(off as u64, 2)?, le) as usize;
    if n == 0 || n > 4000 { return None; }
    let b = rd.at(off as u64 + 2, n * 12 + 4)?;
    let entries = b[..n * 12].chunks_exact(12).map(|c| { let mut a = [0u8; 12]; a.copy_from_slice(c); a }).collect();
    Some(RawIfd { entries, next: r32(&b[n * 12..], le) })
}

fn tag_of(e: &[u8; 12], le: bool) -> u16 { r16(&e[0..2], le) }
fn ptr_of(ifd: &RawIfd, tag: u16, le: bool) -> Option<u32> {
    let e = ifd.entries.iter().find(|e| tag_of(e, le) == tag)?;
    Some(r32(&e[8..12], le))
}

fn decode(rd: &mut Rd, e: &[u8; 12], le: bool, cap: u64) -> Option<E> {
    let (ty, count) = (r16(&e[2..4], le), r32(&e[4..8], le));
    let total = count as u64 * unit(ty);
    if total > cap { return None; }
    let data = if total <= 4 { e[8..8 + total as usize].to_vec() } else { rd.at(r32(&e[8..12], le) as u64, total as usize)? };
    Some(E { tag: tag_of(e, le), ty, count, data })
}

fn decode_all(rd: &mut Rd, ifd: &RawIfd, le: bool, skip: &[u16], cap: u64) -> Vec<E> {
    ifd.entries.iter().filter(|e| !skip.contains(&tag_of(e, le))).filter_map(|e| decode(rd, e, le, cap)).collect()
}

/// Reads IFD0 / Exif / GPS into a small standalone EXIF block (big blobs such as MakerNotes and strip tables are
/// left out) so the normal EXIF parser can display it.
pub fn read_compact_exif(path: &Path) -> Result<Vec<u8>, String> {
    let mut rd = Rd::open(path)?;
    let (le, off) = header(&mut rd)?;
    let ifd0 = read_ifd(&mut rd, off, le).ok_or("Could not read the main IFD")?;
    let l0 = decode_all(&mut rd, &ifd0, le, &[0x8769, 0x8825], 8192);
    let l1 = ptr_of(&ifd0, 0x8769, le).and_then(|o| read_ifd(&mut rd, o, le)).map(|i| decode_all(&mut rd, &i, le, &[0x927C, 0xA005], 8192)).unwrap_or_default();
    let l2 = ptr_of(&ifd0, 0x8825, le).and_then(|o| read_ifd(&mut rd, o, le)).map(|i| decode_all(&mut rd, &i, le, &[], 8192)).unwrap_or_default();
    Ok(serialize(le, [l0, l1, l2]))
}

pub fn read_tiff_metadata(path: &Path) -> Result<(Vec<MetadataField>, Option<GpsCoordinates>), String> {
    let block = read_compact_exif(path)?;
    Ok(super::image_meta::exif_xmp_fields(Some(&block), None))
}

/// Largest preview we are willing to hand to the UI.
pub(super) const MAX_PREVIEW_BYTES: u64 = 40 * 1024 * 1024;
/// How much of the file head the fallback scan looks at (previews sit before the sensor data).
pub(super) const SCAN_BYTES: u64 = 8 * 1024 * 1024;

/// True for a JPEG a browser can show (baseline / extended / progressive). Lossless JPEG (SOF3), which DNG and some
/// RAW formats use for the *raw sensor data*, is rejected, as is anything that does not start with SOI.
pub(super) fn is_displayable_jpeg(b: &[u8]) -> bool {
    if b.len() < 4 || b[0] != 0xFF || b[1] != 0xD8 { return false; }
    let mut i = 2usize;
    while i + 4 <= b.len() {
        if b[i] != 0xFF { return false; }
        while i < b.len() && b[i] == 0xFF { i += 1; } // fill bytes
        if i >= b.len() { return false; }
        let m = b[i];
        i += 1;
        match m {
            0xC0..=0xC2 => return true,
            0xD8 | 0x01 | 0xD0..=0xD7 => continue,
            // lossless / arithmetic / hierarchical frame types: not displayable
            0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => return false,
            0xD9 | 0xDA => return false, // EOI / SOS before any frame header
            _ => {}
        }
        if i + 2 > b.len() { return false; }
        let seg = u16::from_be_bytes([b[i], b[i + 1]]) as usize;
        if seg < 2 { return false; }
        i += seg;
    }
    false
}

/// Exact length (through EOI) of the JPEG at the start of `b`, or None when it is not a complete, displayable JPEG.
/// Skips marker segments by their length (so a thumbnail inside APP1 never ends the walk early) and scans entropy data
/// for the first real marker.
pub(super) fn jpeg_len(b: &[u8]) -> Option<usize> {
    if !is_displayable_jpeg(b) { return None; }
    let mut i = 2usize;
    while i + 1 < b.len() {
        if b[i] != 0xFF { i += 1; continue; }
        match b[i + 1] {
            0xFF => i += 1,
            0x00 | 0x01 | 0xD0..=0xD8 => i += 2,
            0xD9 => return Some(i + 2),
            _ => {
                if i + 4 > b.len() { return None; }
                let seg = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
                if seg < 2 { return None; }
                i += 2 + seg;
            }
        }
    }
    None
}

/// Largest complete, displayable JPEG found anywhere in `buf` (scan for SOI, then verify with `jpeg_len`).
pub(super) fn largest_jpeg_in(buf: &[u8]) -> Option<Vec<u8>> {
    let (mut best, mut i): (Option<&[u8]>, usize) = (None, 0);
    while i + 3 <= buf.len() {
        if buf[i..i + 3] != [0xFF, 0xD8, 0xFF] { i += 1; continue; }
        match jpeg_len(&buf[i..]) {
            Some(n) => {
                if best.map_or(true, |b| n > b.len()) { best = Some(&buf[i..i + n]); }
                i += n;
            }
            None => i += 3,
        }
    }
    best.map(<[u8]>::to_vec)
}

/// Candidate bytes -> a displayable JPEG cut at its EOI marker (zero padding after it is dropped), or None.
pub(super) fn finish_jpeg(mut buf: Vec<u8>) -> Option<Vec<u8>> {
    if !is_displayable_jpeg(&buf) { return None; }
    let tail = buf.len().saturating_sub(64 * 1024);
    let p = buf[tail..].windows(2).rposition(|w| w == [0xFF, 0xD9])?;
    buf.truncate(tail + p + 2);
    Some(buf)
}

/// Single SHORT/LONG value of an entry (None for arrays or other types).
fn val1(e: &[u8; 12], le: bool) -> Option<u32> {
    if r32(&e[4..8], le) != 1 { return None; }
    match r16(&e[2..4], le) { 3 => Some(r16(&e[8..10], le) as u32), 4 => Some(r32(&e[8..12], le)), _ => None }
}

/// Collects `(offset, length)` JPEG candidates of one IFD and queues its SubIFDs and next IFD.
fn collect_previews(rd: &mut Rd, ifd: &RawIfd, le: bool, depth: u8, queue: &mut Vec<(u32, u8)>, out: &mut Vec<(u64, u64)>) {
    let find = |tag: u16| ifd.entries.iter().find(|e| tag_of(e, le) == tag);
    // JPEGInterchangeFormat / ...Length (thumbnails, IFD1 previews)
    if let (Some(o), Some(l)) = (find(0x0201).and_then(|e| val1(e, le)), find(0x0202).and_then(|e| val1(e, le))) { out.push((o as u64, l as u64)); }
    // Single-strip JPEG (previews in IFD0 / SubIFDs of DNG, NEF, ARW, CR2 ...)
    if let (Some(o), Some(l)) = (find(0x0111).and_then(|e| val1(e, le)), find(0x0117).and_then(|e| val1(e, le))) { out.push((o as u64, l as u64)); }
    // Panasonic RW2 "JpgFromRaw": UNDEFINED bytes, the value offset points at the JPEG
    if let Some(e) = find(0x002E) { if r16(&e[2..4], le) == 7 { out.push((r32(&e[8..12], le) as u64, r32(&e[4..8], le) as u64)); } }
    if depth < 3 {
        if let Some(e) = find(0x014A) {
            if let Some(d) = decode(rd, e, le, 256) {
                if matches!(r16(&e[2..4], le), 4 | 13) { for c in d.data.chunks_exact(4).take(32) { queue.push((r32(c, le), depth + 1)); } }
            }
        }
    }
}

/// An uncompressed 8-bit RGB image stored in (multiple) strips.
struct RgbImage { w: u32, h: u32, strips: Vec<(u64, u64)> }

const MAX_RGB_BYTES: u64 = 32 * 1024 * 1024; // raw pixel bytes we are willing to read for a thumbnail
const MAX_BMP_SIDE: u32 = 1600; // larger images are subsampled to keep the preview light

fn nums(rd: &mut Rd, ifd: &RawIfd, le: bool, tag: u16) -> Vec<u32> {
    let Some(e) = ifd.entries.iter().find(|e| tag_of(e, le) == tag) else { return Vec::new() };
    let Some(d) = decode(rd, e, le, 64 * 1024) else { return Vec::new() };
    match d.ty {
        3 => d.data.chunks_exact(2).map(|c| r16(c, le) as u32).collect(),
        4 => d.data.chunks_exact(4).map(|c| r32(c, le)).collect(),
        _ => Vec::new(),
    }
}

/// The IFD as an `RgbImage` when it is `Compression = 1`, `Photometric = 2`, 8-bit, 3 samples, chunky (one or many strips).
fn rgb_of(rd: &mut Rd, ifd: &RawIfd, le: bool) -> Option<RgbImage> {
    let one = |rd: &mut Rd, t: u16, d: Option<u32>| nums(rd, ifd, le, t).first().copied().or(d);
    if one(rd, 0x0103, Some(1))? != 1 || one(rd, 0x0106, None)? != 2 || one(rd, 0x0115, Some(1))? != 3 { return None; }
    if one(rd, 0x011C, Some(1))? != 1 { return None; }
    let bps = nums(rd, ifd, le, 0x0102);
    if bps.len() != 3 || bps.iter().any(|&b| b != 8) { return None; }
    let (w, h) = (one(rd, 0x0100, None)?, one(rd, 0x0101, None)?);
    if w == 0 || h == 0 || (w as u64) * (h as u64) * 3 > MAX_RGB_BYTES { return None; }
    let offs = nums(rd, ifd, le, 0x0111);
    let mut lens = nums(rd, ifd, le, 0x0117);
    if offs.is_empty() || offs.len() > 4096 { return None; }
    if lens.is_empty() && offs.len() == 1 { lens = vec![w * h * 3]; }
    if lens.len() != offs.len() { return None; }
    let total: u64 = lens.iter().map(|&l| l as u64).sum();
    if total < (w as u64) * (h as u64) * 3 || total > MAX_RGB_BYTES + 4096 { return None; }
    if offs.iter().zip(&lens).any(|(&o, &l)| (o as u64) + (l as u64) > rd.len) { return None; }
    Some(RgbImage { w, h, strips: offs.into_iter().zip(lens).map(|(o, l)| (o as u64, l as u64)).collect() })
}

/// 24-bit BMP (bottom-up, BGR) of the strips' RGB bytes, subsampled when larger than `MAX_BMP_SIDE`. Any `<img>` renders it.
fn rgb_to_bmp(img: &RgbImage, rd: &mut Rd) -> Option<Vec<u8>> {
    let mut px: Vec<u8> = Vec::with_capacity(img.w as usize * img.h as usize * 3);
    for &(o, l) in &img.strips { px.extend(rd.at(o, l as usize)?); }
    let need = img.w as usize * img.h as usize * 3;
    if px.len() < need { return None; }
    let step = (img.w.max(img.h) + MAX_BMP_SIDE - 1) / MAX_BMP_SIDE;
    let (ow, oh) = ((img.w + step - 1) / step, (img.h + step - 1) / step);
    let row = (ow as usize * 3 + 3) & !3;
    let size = 54 + row * oh as usize;
    let mut b = Vec::with_capacity(size);
    b.extend(b"BM");
    b.extend((size as u32).to_le_bytes());
    b.extend([0u8; 4]);
    b.extend(54u32.to_le_bytes());
    b.extend(40u32.to_le_bytes());
    b.extend(ow.to_le_bytes());
    b.extend(oh.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(24u16.to_le_bytes());
    b.extend([0u8; 4]);
    b.extend(((row * oh as usize) as u32).to_le_bytes());
    b.extend(2835u32.to_le_bytes());
    b.extend(2835u32.to_le_bytes());
    b.extend([0u8; 8]);
    for y in (0..oh).rev() {
        let sy = (y * step) as usize;
        let start = b.len();
        for x in 0..ow {
            let i = (sy * img.w as usize + (x * step) as usize) * 3;
            b.extend([px[i + 2], px[i + 1], px[i]]);
        }
        b.resize(start + row, 0);
    }
    Some(b)
}

/// Largest valid RGB image over IFD0, its chain and SubIFDs, converted to BMP.
fn read_rgb_bmp(rd: &mut Rd, le: bool, ifd0: u32) -> Option<Vec<u8>> {
    let mut queue: Vec<(u32, u8)> = vec![(ifd0, 0)];
    let mut seen: HashSet<u32> = HashSet::new();
    let mut best: Option<RgbImage> = None;
    while let Some((off, depth)) = queue.pop() {
        if seen.len() >= 32 || off < 8 || !seen.insert(off) { continue; }
        let Some(ifd) = read_ifd(rd, off, le) else { continue };
        if let Some(img) = rgb_of(rd, &ifd, le) {
            if best.as_ref().map_or(true, |b| (img.w as u64 * img.h as u64) > (b.w as u64 * b.h as u64)) { best = Some(img); }
        }
        if depth < 3 { for o in nums(rd, &ifd, le, 0x014A).into_iter().take(32) { queue.push((o, depth + 1)); } }
        if ifd.next != 0 { queue.push((ifd.next, depth)); }
    }
    let img = best?;
    rgb_to_bmp(&img, rd)
}

/// Largest embedded JPEG preview of a TIFF / DNG / RAW file, or `None` when it has none.
/// Looks at IFD0, its chain (IFD1 thumbnails) and SubIFDs for `JPEGInterchangeFormat`, single JPEG strips and
/// RW2 `JpgFromRaw`; every candidate must be a real, complete, displayable JPEG (SOI ... EOI).
pub fn read_embedded_preview(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let mut rd = Rd::open(path)?;
    let (le, ifd0) = header(&mut rd)?;
    let mut queue: Vec<(u32, u8)> = vec![(ifd0, 0)];
    let mut seen: HashSet<u32> = HashSet::new();
    let mut cands: Vec<(u64, u64)> = Vec::new();
    while let Some((off, depth)) = queue.pop() {
        if seen.len() >= 32 || off < 8 || !seen.insert(off) { continue; }
        let Some(ifd) = read_ifd(&mut rd, off, le) else { continue };
        collect_previews(&mut rd, &ifd, le, depth, &mut queue, &mut cands);
        if ifd.next != 0 { queue.push((ifd.next, depth)); }
    }
    cands.retain(|&(o, l)| l >= 4 && l <= MAX_PREVIEW_BYTES && o.checked_add(l).map_or(false, |end| end <= rd.len));
    cands.sort_by(|a, b| b.1.cmp(&a.1));
    cands.dedup();
    for (o, l) in cands {
        // cheap SOI check first: raw sensor strips are huge and must not be read just to be rejected
        if rd.at(o, 2).as_deref() != Some(&[0xFF, 0xD8][..]) { continue; }
        let Some(buf) = rd.at(o, l as usize) else { continue };
        if let Some(j) = finish_jpeg(buf) { return Ok(Some(j)); }
    }
    // No JPEG, but maybe an uncompressed 8-bit RGB thumbnail (Android DNG, e.g. Motorola): convert it to a BMP.
    if let Some(bmp) = read_rgb_bmp(&mut rd, le, ifd0) { return Ok(Some(bmp)); }
    // Nothing reachable through the IFDs (MakerNote previews of ARW / ORF / PEF ...): look for a whole JPEG near the file head.
    let head = rd.at(0, rd.len.min(SCAN_BYTES) as usize).unwrap_or_default();
    Ok(largest_jpeg_in(&head))
}

fn new_entry(le: bool, e: &E, buf: &mut Vec<u8>, base: u64) -> [u8; 12] {
    let mut r = [0u8; 12];
    r[0..2].copy_from_slice(&w16(le, e.tag));
    r[2..4].copy_from_slice(&w16(le, e.ty));
    r[4..8].copy_from_slice(&w32(le, e.count));
    if e.data.len() <= 4 {
        r[8..8 + e.data.len()].copy_from_slice(&e.data);
    } else {
        r[8..12].copy_from_slice(&w32(le, (base + buf.len() as u64) as u32));
        buf.extend(&e.data);
        if buf.len() % 2 == 1 { buf.push(0); }
    }
    r
}

fn write_ifd(le: bool, mut ents: Vec<[u8; 12]>, next: u32, buf: &mut Vec<u8>, base: u64) -> u32 {
    ents.sort_by_key(|e| tag_of(e, le));
    if buf.len() % 2 == 1 { buf.push(0); }
    let off = base + buf.len() as u64;
    buf.extend(w16(le, ents.len() as u16));
    for e in &ents { buf.extend(e); }
    buf.extend(w32(le, next));
    off as u32
}

/// Applies `(field, value)` edits (same keys as JPEG; `GPS` with an empty value removes all location data).
pub fn write_tiff_edits(path: &Path, edits: &[(String, String)], make_backup: bool) -> Result<(), String> {
    let mut rd = Rd::open(path)?;
    let (le, ifd0_off) = header(&mut rd)?;
    if rd.len > (u32::MAX as u64) - (16 << 20) { return Err("File is too large for a classic TIFF to grow safely".into()); }
    let ifd0 = read_ifd(&mut rd, ifd0_off, le).ok_or("Could not read the main IFD")?;
    let exif_old = ptr_of(&ifd0, 0x8769, le).and_then(|o| read_ifd(&mut rd, o, le));
    let mut gps_list = ptr_of(&ifd0, 0x8825, le).and_then(|o| read_ifd(&mut rd, o, le))
        .map(|i| decode_all(&mut rd, &i, le, &[], 1 << 16)).unwrap_or_default();

    let plan = plan_edits(le, edits)?;
    if plan.strip_gps { gps_list.clear(); } else { apply_gps(le, &mut gps_list, &plan.gps)?; }

    let base = rd.len + (rd.len & 1);
    let mut buf: Vec<u8> = Vec::new();

    let touched = |i: usize| -> HashSet<u16> { plan.set[i].iter().map(|e| e.tag).chain(plan.del[i].iter().copied()).collect() };
    let (t0, t1) = (touched(0), touched(1));

    let gps_off = if gps_list.is_empty() { None } else {
        let ents = gps_list.iter().map(|e| new_entry(le, e, &mut buf, base)).collect();
        Some(write_ifd(le, ents, 0, &mut buf, base))
    };

    let (ex_next, mut ex_raw) = match exif_old {
        Some(i) => (i.next, i.entries.into_iter().filter(|e| !t1.contains(&tag_of(e, le))).collect::<Vec<_>>()),
        None => (0, vec![]),
    };
    let mut ex_new: Vec<E> = plan.set[1].iter().map(|e| E { tag: e.tag, ty: e.ty, count: e.count, data: e.data.clone() }).collect();
    let has_ver = ex_raw.iter().any(|e| tag_of(e, le) == 0x9000) || ex_new.iter().any(|e| e.tag == 0x9000);
    if !has_ver && (!ex_raw.is_empty() || !ex_new.is_empty()) {
        ex_new.push(E { tag: 0x9000, ty: 7, count: 4, data: b"0232".to_vec() });
    }
    let exif_off = if ex_raw.is_empty() && ex_new.is_empty() { None } else {
        ex_raw.extend(ex_new.iter().map(|e| new_entry(le, e, &mut buf, base)));
        Some(write_ifd(le, ex_raw, ex_next, &mut buf, base))
    };

    let mut ents: Vec<[u8; 12]> = ifd0.entries.iter()
        .filter(|e| { let t = tag_of(e, le); t != 0x8769 && t != 0x8825 && !t0.contains(&t) })
        .copied().collect();
    ents.extend(plan.set[0].iter().map(|e| new_entry(le, e, &mut buf, base)));
    for (tag, off) in [(0x8769u16, exif_off), (0x8825, gps_off)] {
        if let Some(o) = off {
            ents.push(new_entry(le, &E { tag, ty: 4, count: 1, data: w32(le, o).to_vec() }, &mut buf, base));
        }
    }
    let new_ifd0 = write_ifd(le, ents, ifd0.next, &mut buf, base);
    if base + buf.len() as u64 > u32::MAX as u64 { return Err("File is too large for a classic TIFF to grow safely".into()); }
    drop(rd);

    if make_backup { create_backup(path)?; }
    let mut f = OpenOptions::new().read(true).write(true).open(path).map_err(|e| format!("Could not open file for writing: {e}"))?;
    if base > f.metadata().map_err(|e| e.to_string())?.len() { f.seek(SeekFrom::End(0)).and_then(|_| f.write_all(&[0])).map_err(|e| e.to_string())?; }
    f.seek(SeekFrom::Start(base)).and_then(|_| f.write_all(&buf)).map_err(|e| format!("Could not save file: {e}"))?;
    f.sync_all().map_err(|e| e.to_string())?;
    // Commit: flip the IFD0 pointer last, so a crash before this point leaves the file exactly as it was.
    f.seek(SeekFrom::Start(4)).and_then(|_| f.write_all(&w32(le, new_ifd0))).map_err(|e| format!("Could not save file: {e}"))?;
    f.sync_all().map_err(|e| e.to_string())
}
