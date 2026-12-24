//! EXIF/XMP for HEIC, AVIF (ISO-BMFF) and JPEG XL. Only HEIC can be written (see `write_heif`); AVIF and
//! JPEG XL stay read-only. Writing never rebuilds boxes: it rewrites the item bytes in place, or appends a
//! larger Exif item to a trailing `mdat` and repoints that one `iloc` entry. Any other layout is refused.
use super::image_meta::exif_xmp_fields;
use super::exif_write::{build_exif, is_exif_key, GPS_KEYS};
use super::{create_backup, tmp_path, xmp, GpsCoordinates, MetadataField};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

fn be32(b: &[u8]) -> u32 { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) }

fn read_at(f: &mut File, off: u64, n: usize) -> Option<Vec<u8>> {
    f.seek(SeekFrom::Start(off)).ok()?;
    let mut b = vec![0u8; n];
    f.read_exact(&mut b).ok()?;
    Some(b)
}

/// Header of the box at `off`: (type, payload start, payload end).
fn box_at(f: &mut File, off: u64, file_len: u64) -> Option<([u8; 4], u64, u64)> {
    let h = read_at(f, off, 8)?;
    let (size, mut start) = (be32(&h[0..4]) as u64, off + 8);
    let end = match size {
        0 => file_len,
        1 => { let x = read_at(f, off + 8, 8)?; start += 8; u64::from_be_bytes(x.try_into().ok()?).checked_add(off)? }
        s => off + s,
    };
    if end < start || end > file_len { return None; }
    Some(([h[4], h[5], h[6], h[7]], start, end))
}

fn tiff_of(payload: &[u8]) -> Option<Vec<u8>> {
    if payload.len() < 12 { return None; }
    let skip = be32(payload) as usize;
    payload.get(4usize.checked_add(skip)?..).map(<[u8]>::to_vec)
}

struct Item { id: u32, ty: [u8; 4], mime: String }

fn parse_iinf(d: &[u8]) -> Vec<Item> {
    let mut items = Vec::new();
    if d.len() < 6 { return items; }
    let mut p = if d[0] == 0 { 6 } else { 8 };
    while p + 8 <= d.len() {
        let size = be32(&d[p..]) as usize;
        if size < 20 || p + size > d.len() || &d[p + 4..p + 8] != b"infe" { break; }
        let b = &d[p + 8..p + size];
        let ver = b[0];
        if ver >= 2 {
            let (id, q) = if ver == 2 { (u16::from_be_bytes([b[4], b[5]]) as u32, 6) } else { (be32(&b[4..]), 8) };
            if b.len() >= q + 6 {
                let ty = [b[q + 2], b[q + 3], b[q + 4], b[q + 5]];
                let rest = &b[q + 6..];
                let name_end = rest.iter().position(|&c| c == 0).unwrap_or(rest.len());
                let after = rest.get(name_end + 1..).unwrap_or(&[]);
                let ct_end = after.iter().position(|&c| c == 0).unwrap_or(after.len());
                items.push(Item { id, ty, mime: String::from_utf8_lossy(&after[..ct_end]).into_owned() });
            }
        }
        p += size;
    }
    items
}

/// One `iloc` extent. `off` is absolute (base included); `off_at`/`len_at` locate the fields in the `iloc` payload.
struct Extent { off: u64, len: u64, off_at: usize, len_at: usize }
struct Loc { id: u32, method: u64, dref: u64, base: u64, ext: Vec<Extent> }
/// `complete` is false when the table is truncated or uses values that overflow.
struct Iloc { locs: Vec<Loc>, off_w: usize, len_w: usize, complete: bool }

fn parse_iloc(d: &[u8]) -> Iloc {
    let mut out = Iloc { locs: Vec::new(), off_w: 0, len_w: 0, complete: false };
    if d.len() < 8 { return out; }
    let ver = d[0];
    let (osz, lsz) = ((d[4] >> 4) as usize, (d[4] & 15) as usize);
    let (bsz, isz) = ((d[5] >> 4) as usize, if ver == 1 || ver == 2 { (d[5] & 15) as usize } else { 0 });
    if ver > 2 || [osz, lsz, bsz, isz].iter().any(|n| !matches!(n, 0 | 4 | 8)) || (ver == 2 && d.len() < 10) { return out; }
    (out.off_w, out.len_w) = (osz, lsz);
    let (count, mut p) = if ver < 2 { (u16::from_be_bytes([d[6], d[7]]) as u32, 8) } else { (be32(&d[6..]), 10) };
    let rd = |p: &mut usize, n: usize| -> Option<u64> {
        let s = d.get(*p..*p + n)?; *p += n;
        Some(s.iter().fold(0u64, |a, &b| a << 8 | b as u64))
    };
    if count > 5000 { return out; }
    for _ in 0..count {
        let Some(id) = rd(&mut p, if ver < 2 { 2 } else { 4 }) else { return out };
        let mut method = 0;
        if ver == 1 || ver == 2 { match rd(&mut p, 2) { Some(v) => method = v & 15, None => return out } }
        let (Some(dref), Some(base), Some(n)) = (rd(&mut p, 2), rd(&mut p, bsz), rd(&mut p, 2)) else { return out };
        let mut ext = Vec::new();
        for _ in 0..n {
            if rd(&mut p, isz).is_none() { return out; }
            let off_at = p;
            let Some(o) = rd(&mut p, osz) else { return out };
            let len_at = p;
            let (Some(len), Some(off)) = (rd(&mut p, lsz), base.checked_add(o)) else { return out };
            ext.push(Extent { off, len, off_at, len_at });
        }
        out.locs.push(Loc { id: id as u32, method, dref, base, ext });
    }
    out.complete = true;
    out
}

fn find_ispe(d: &[u8]) -> Option<(u32, u32)> {
    let i = d.windows(4).position(|w| w == b"ispe")?;
    let b = d.get(i + 8..i + 16)?;
    Some((be32(b), be32(&b[4..])))
}

fn dim_fields(w: u32, h: u32) -> Vec<MetadataField> {
    let ro = |k: &str, v: String| MetadataField { key: k.into(), value: v, category: "Image".into(), ..Default::default() };
    vec![ro("Dimensions", format!("{w} x {h}")), ro("Width", format!("{w} pixels")), ro("Height", format!("{h} pixels"))]
}

fn finish(dims: Option<(u32, u32)>, exif: Option<Vec<u8>>, xmp: Option<String>, editable: bool) -> (Vec<MetadataField>, Option<GpsCoordinates>) {
    let mut fields = dims.map(|(w, h)| dim_fields(w, h)).unwrap_or_default();
    let (f2, gps) = exif_xmp_fields(exif.as_deref(), xmp.as_deref());
    fields.extend(f2);
    if !editable { for f in fields.iter_mut() { f.editable = false; } }
    fields.retain(|f| f.editable || !f.value.is_empty());
    (fields, gps)
}

pub fn read_heif(path: &Path) -> Result<(Vec<MetadataField>, Option<GpsCoordinates>), String> {
    let mut f = File::open(path).map_err(|e| format!("Could not open file: {e}"))?;
    let len = f.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
    let mut off = 0;
    let mut guard = 0;
    while off < len && guard < 64 {
        guard += 1;
        let Some((ty, s, e)) = box_at(&mut f, off, len) else { break };
        if &ty == b"meta" {
            let n = (e - s).min(8 << 20) as usize;
            let m = read_at(&mut f, s, n).ok_or("Could not read the meta box")?;
            let kids = m.get(4..).unwrap_or(&[]);
            let (mut iinf, mut iloc) = (vec![], Vec::new());
            let mut p = 0;
            while p + 8 <= kids.len() {
                let sz = be32(&kids[p..]) as usize;
                if sz < 8 || p + sz > kids.len() { break; }
                match &kids[p + 4..p + 8] {
                    b"iinf" => iinf = parse_iinf(&kids[p + 8..p + sz]),
                    b"iloc" => iloc = parse_iloc(&kids[p + 8..p + sz]).locs,
                    _ => {}
                }
                p += sz;
            }
            let item = |pred: &dyn Fn(&Item) -> bool, f: &mut File| -> Option<Vec<u8>> {
                let it = iinf.iter().find(|i| pred(i))?;
                let x = iloc.iter().find(|x| x.id == it.id && x.method == 0 && x.ext.len() == 1)?;
                if x.ext[0].len > 16 << 20 { return None; }
                read_at(f, x.ext[0].off, x.ext[0].len as usize)
            };
            let exif = item(&|i| &i.ty == b"Exif", &mut f).and_then(|p| tiff_of(&p));
            let xmp = item(&|i| &i.ty == b"mime" && i.mime.contains("xmp"), &mut f).map(|p| String::from_utf8_lossy(&p).into_owned());
            return Ok(finish(find_ispe(kids), exif, xmp, heif_support(path).edit));
        }
        off = e;
    }
    Ok((vec![], None))
}

// ---------- HEIC writing ----------

/// Prefix of every "won't write this file" error; the UI translates on it.
const UNSUPPORTED: &str = "HEIC layout not supported";
fn no(why: &str) -> String { format!("{UNSUPPORTED} ({why}). The file was not changed.") }

/// XMP packets stored as a top-level `uuid` box; stripping would not reach them.
const XMP_UUID: [u8; 16] = [0xBE, 0x7A, 0xCF, 0xCB, 0x97, 0xA9, 0x42, 0xE8, 0x9C, 0x71, 0x99, 0x94, 0x91, 0xE3, 0xAF, 0xAC];
const MAX_WRITE_BYTES: u64 = 256 * 1024 * 1024;

/// A metadata item inside `mdat`, checked to be safe to overwrite.
#[derive(Clone, Copy)]
struct Target { off: usize, len: usize, off_at: usize, len_at: usize, base: u64 }

struct Layout {
    exif: Vec<Target>,
    xmp: Vec<Target>,
    off_w: usize,
    len_w: usize,
    /// Start of the `mdat` header when `mdat` is the very last box.
    tail_mdat: Option<usize>,
}

fn layout(path: &Path) -> Result<Layout, String> {
    let mut f = File::open(path).map_err(|e| format!("Could not open file: {e}"))?;
    let len = f.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
    if len > MAX_WRITE_BYTES { return Err(no("file is too large")); }
    let (mut off, mut boxes) = (0u64, Vec::new());
    while off < len {
        let Some((ty, s, e)) = box_at(&mut f, off, len).filter(|b| b.2 > off && boxes.len() < 64) else { return Err(no("unreadable data between or after boxes")) };
        match &ty {
            b"moov" | b"mpvd" => return Err(no("contains a video or image sequence")),
            b"uuid" if read_at(&mut f, s, 16).as_deref() == Some(&XMP_UUID[..]) => return Err(no("XMP stored outside the item table")),
            b"ftyp" => {
                let b = read_at(&mut f, s, (e - s).min(256) as usize).ok_or_else(|| no("bad ftyp"))?;
                if b.chunks_exact(4).any(|c| c == b"avif" || c == b"avis") { return Err(no("AVIF is read-only")); }
            }
            _ => {}
        }
        boxes.push((ty, off, s, e));
        off = e;
    }
    let mut metas = boxes.iter().filter(|b| &b.0 == b"meta");
    let (Some(meta), None) = (metas.next(), metas.next()) else { return Err(no("needs exactly one meta box")) };
    if meta.3 - meta.2 > 8 << 20 { return Err(no("meta box is too large")); }
    let m = read_at(&mut f, meta.2, (meta.3 - meta.2) as usize).ok_or_else(|| no("bad meta box"))?;
    let (mut items, mut declared, mut iloc, mut iloc_at) = (Vec::new(), 0usize, None, 0u64);
    let mut p = 4;
    while p + 8 <= m.len() {
        let sz = be32(&m[p..]) as usize;
        if sz < 8 || p + sz > m.len() { return Err(no("bad box inside meta")); }
        let body = &m[p + 8..p + sz];
        match &m[p + 4..p + 8] {
            b"iinf" if body.len() >= 6 => {
                declared = if body[0] == 0 { u16::from_be_bytes([body[4], body[5]]) as usize } else if body.len() >= 8 { be32(&body[4..]) as usize } else { 0 };
                items = parse_iinf(body);
            }
            b"iloc" => { iloc = Some(parse_iloc(body)); iloc_at = meta.2 + (p + 8) as u64; }
            _ => {}
        }
        p += sz;
    }
    let iloc = iloc.filter(|i| i.complete).ok_or_else(|| no("unreadable item location table"))?;
    if items.len() != declared { return Err(no("unreadable item list")); }

    let target = |it: &Item| -> Result<Target, String> {
        let mut found = iloc.locs.iter().filter(|l| l.id == it.id);
        let (Some(l), None) = (found.next(), found.next()) else { return Err(no("metadata item has no single location")) };
        if l.method != 0 { return Err(no("construction_method is not 0")); }
        if l.dref != 0 || l.ext.len() != 1 { return Err(no("metadata item is external or split")); }
        let x = &l.ext[0];
        let end = x.off.checked_add(x.len).ok_or_else(|| no("offset overflow"))?;
        if x.len == 0 || !boxes.iter().any(|b| &b.0 == b"mdat" && x.off >= b.2 && end <= b.3) { return Err(no("metadata item is outside mdat")); }
        let shared = iloc.locs.iter().filter(|o| o.id != it.id && o.method == 0)
            .flat_map(|o| &o.ext).any(|o| o.off < end && o.off.saturating_add(o.len) > x.off);
        if shared { return Err(no("metadata bytes are shared with another item")); }
        Ok(Target { off: x.off as usize, len: x.len as usize, off_at: (iloc_at as usize) + x.off_at, len_at: (iloc_at as usize) + x.len_at, base: l.base })
    };
    let exif = items.iter().filter(|i| &i.ty == b"Exif").map(target).collect::<Result<Vec<_>, _>>()?;
    let xmp = items.iter().filter(|i| &i.ty == b"mime" && (i.mime.contains("xmp") || i.mime == "application/rdf+xml")).map(target).collect::<Result<Vec<_>, _>>()?;
    let tail_mdat = boxes.last().filter(|b| &b.0 == b"mdat" && b.3 == len).map(|b| b.1 as usize);
    Ok(Layout { exif, xmp, off_w: iloc.off_w, len_w: iloc.len_w, tail_mdat })
}

/// What the UI may offer for this HEIC file: `edit` fields, and `clear` / remove location.
pub struct HeifSupport { pub edit: bool, pub clear: bool }

pub fn heif_support(path: &Path) -> HeifSupport {
    let l = layout(path).ok();
    HeifSupport {
        edit: l.as_ref().is_some_and(|l| l.exif.len() == 1),
        clear: l.as_ref().is_some_and(|l| !l.exif.is_empty() || !l.xmp.is_empty()),
    }
}

/// Valid TIFF with no entries, behind a zero `exif_tiff_header_offset`.
const EMPTY_EXIF: [u8; 18] = [0, 0, 0, 0, b'I', b'I', 42, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0];

/// What a removed XMP packet becomes: still valid XML, nothing in it.
const EMPTY_XMP: &str = "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"/>";

fn overwrite(d: &mut [u8], t: &Target, with: &[u8], pad: u8) {
    let region = &mut d[t.off..t.off + t.len];
    region.fill(pad);
    let n = with.len().min(region.len());
    region[..n].copy_from_slice(&with[..n]);
}

fn put_be(d: &mut [u8], at: usize, width: usize, v: u64) -> Result<(), String> {
    if width == 0 || (width < 8 && v >> (8 * width) != 0) { return Err(no("new position does not fit in iloc")); }
    d[at..at + width].copy_from_slice(&v.to_be_bytes()[8 - width..]);
    Ok(())
}

/// Puts a larger Exif item at the end of the trailing `mdat`, repoints its `iloc` entry and wipes the old bytes.
fn append_exif(d: &mut Vec<u8>, l: &Layout, t: &Target, item: &[u8]) -> Result<(), String> {
    let mdat = l.tail_mdat.ok_or_else(|| no("the new data is larger and mdat is not the last box"))?;
    let new_off = d.len() as u64;
    let stored = new_off.checked_sub(t.base).ok_or_else(|| no("offset overflow"))?;
    put_be(d, t.off_at, l.off_w, stored)?;
    put_be(d, t.len_at, l.len_w, item.len() as u64)?;
    match be32(&d[mdat..]) {
        0 => {} // runs to the end of the file already
        1 => {
            let size = u64::from_be_bytes(d[mdat + 8..mdat + 16].try_into().map_err(|_| no("bad mdat"))?);
            d[mdat + 8..mdat + 16].copy_from_slice(&(size + item.len() as u64).to_be_bytes());
        }
        size => {
            let size = u32::try_from(size as u64 + item.len() as u64).map_err(|_| no("mdat would overflow"))?;
            d[mdat..mdat + 4].copy_from_slice(&size.to_be_bytes());
        }
    }
    overwrite(d, t, &[], 0); // the old EXIF (and its GPS) must not linger in the file
    d.extend_from_slice(item);
    Ok(())
}

/// Drops the writable padding XMP packets carry before `<?xpacket end`.
fn squeeze_xmp(s: &str) -> String {
    match s.rfind("<?xpacket end") {
        Some(i) => format!("{}\n{}", s[..i].trim_end(), &s[i..]),
        None => s.trim_end().to_string(),
    }
}

/// `Some(edits)` applies field edits (empty value = remove, key `GPS` = remove location); `None` removes all metadata.
pub fn write_heif(path: &Path, edits: Option<&[(String, String)]>, make_backup: bool) -> Result<(), String> {
    if let Some((k, _)) = edits.unwrap_or_default().iter().find(|(k, _)| !is_exif_key(k)) { return Err(format!("{k} can't be edited")); }
    let l = layout(path)?;
    let data = std::fs::read(path).map_err(|e| format!("Could not read HEIC: {e}"))?;
    let mut out = data.clone();
    let touches_gps = edits.is_none_or(|e| e.iter().any(|(k, _)| k == "GPS" || GPS_KEYS.contains(&k.as_str())));
    let removes_gps = edits.is_none_or(|e| e.iter().any(|(k, _)| k == "GPS"));

    match edits {
        None => {
            if l.exif.is_empty() && l.xmp.is_empty() { return Ok(()); }
            for t in &l.exif { overwrite(&mut out, t, &EMPTY_EXIF, 0); }
            for t in &l.xmp { overwrite(&mut out, t, if t.len >= EMPTY_XMP.len() { EMPTY_XMP.as_bytes() } else { b"" }, b' '); }
        }
        Some(edits) => {
            // XMP first: it only ever rewrites in place, and `append_exif` must see the final length.
            for t in &l.xmp {
                let raw = &data[t.off..t.off + t.len];
                if raw.iter().all(|b| b.is_ascii_whitespace() || *b == 0) { continue; }
                let old = std::str::from_utf8(raw).map_err(|_| no("XMP is not UTF-8"))?.trim_end_matches('\0');
                if old.trim() == EMPTY_XMP { continue; }
                let fit = |removing: bool| {
                    let e: Vec<(String, String)> = edits.iter().map(|(k, v)| (k.clone(), if removing { String::new() } else { v.clone() })).collect();
                    let new = xmp::apply(Some(old), &e, touches_gps)?;
                    let new = if new.len() > t.len { squeeze_xmp(&new) } else { new };
                    (new.len() <= t.len).then_some(new)
                };
                // No room for the new values: drop those properties instead, so EXIF stays the only (and current) copy.
                let new = fit(false).or_else(|| fit(true)).ok_or_else(|| no("no room in the XMP block"))?;
                if new == old { continue; }
                overwrite(&mut out, t, new.as_bytes(), b' ');
            }
            match l.exif.as_slice() {
                [] if edits.iter().all(|(k, _)| k == "GPS") => {}
                [t] => {
                    let item = &data[t.off..t.off + t.len];
                    let skip = item.get(..4).map(|b| be32(b) as usize).and_then(|n| n.checked_add(4));
                    let skip = skip.filter(|n| *n <= item.len()).ok_or_else(|| no("bad Exif item header"))?;
                    let (prefix, tiff) = item.split_at(skip);
                    let known = tiff.starts_with(b"II*\0") || tiff.starts_with(b"MM\0*");
                    if !known && tiff.iter().any(|b| *b != 0) { return Err(no("unrecognised Exif data")); }
                    let had_gps = super::image_meta::exif_xmp_fields(Some(tiff), None).1.is_some();
                    // Nothing to remove: leave the EXIF bytes exactly as they are.
                    if !(edits.iter().all(|(k, _)| k == "GPS") && !had_gps) {
                        let mut new = prefix.to_vec();
                        new.extend(build_exif(known.then_some(tiff), edits)?);
                        if new.len() <= t.len { overwrite(&mut out, t, &new, 0); } else { append_exif(&mut out, &l, t, &new)?; }
                    }
                }
                [] => return Err(no("there is no EXIF item to edit")),
                _ => return Err(no("more than one EXIF item")),
            }
        }
    }
    if out == data { return Ok(()); }

    // Atomic: write beside the target, read it back with the normal reader, only then replace.
    let tmp = tmp_path(path);
    let run = || -> Result<(), String> {
        let io = |e: std::io::Error| format!("Could not save HEIC: {e}");
        let mut f = File::create(&tmp).map_err(io)?;
        f.write_all(&out).and_then(|_| f.sync_all()).map_err(io)?;
        let (_, gps) = read_heif(&tmp)?;
        let back = layout(&tmp)?;
        if (removes_gps && gps.is_some()) || back.exif.len() != l.exif.len() || back.xmp.len() != l.xmp.len() {
            return Err("HEIC check after writing failed. The file was not changed.".into());
        }
        if make_backup { create_backup(path)?; }
        std::fs::rename(&tmp, path).map_err(io)
    };
    let r = run();
    if r.is_err() { let _ = std::fs::remove_file(&tmp); }
    r
}

pub fn read_jxl(path: &Path) -> Result<(Vec<MetadataField>, Option<GpsCoordinates>), String> {
    let mut f = File::open(path).map_err(|e| format!("Could not open file: {e}"))?;
    let len = f.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
    let (mut off, mut exif, mut xmp, mut guard) = (0u64, None, None, 0);
    while off < len && guard < 10_000 {
        guard += 1;
        let Some((ty, s, e)) = box_at(&mut f, off, len) else { break };
        let n = ((e - s).min(16 << 20)) as usize;
        match &ty {
            b"Exif" => exif = read_at(&mut f, s, n).and_then(|p| tiff_of(&p)),
            b"xml " => xmp = read_at(&mut f, s, n).map(|p| String::from_utf8_lossy(&p).into_owned()),
            _ => {}
        }
        off = e;
    }
    Ok(finish(None, exif, xmp, false))
}
