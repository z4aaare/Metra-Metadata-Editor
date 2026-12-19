//! Read-only EXIF/XMP for HEIC, AVIF (ISO-BMFF) and JPEG XL.
//! Decision for 0.4.0: **no writing**. HEIC/AVIF keep Exif in an item whose offset and length are recorded in
//! `iloc`; changing its size shifts `mdat` and breaks every item table. That needs a full box rewriter (or a
//! dependency such as `little_exif`, which would also eat into the APK size budget), so it is deferred.
use super::image_meta::exif_xmp_fields;
use super::{GpsCoordinates, MetadataField};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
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

/// item id -> (offset, length) for items with a single extent in the file (construction method 0).
fn parse_iloc(d: &[u8]) -> Vec<(u32, u64, u64)> {
    let mut out = Vec::new();
    if d.len() < 8 { return out; }
    let ver = d[0];
    let (osz, lsz) = ((d[4] >> 4) as usize, (d[4] & 15) as usize);
    let (bsz, isz) = ((d[5] >> 4) as usize, if ver == 1 || ver == 2 { (d[5] & 15) as usize } else { 0 });
    let (count, mut p) = if ver < 2 { (u16::from_be_bytes([d[6], d[7]]) as u32, 8) } else { (be32(&d[6..]), 10) };
    let rd = |p: &mut usize, n: usize| -> Option<u64> {
        let s = d.get(*p..*p + n)?; *p += n;
        Some(s.iter().fold(0u64, |a, &b| a << 8 | b as u64))
    };
    for _ in 0..count.min(5000) {
        let id = if ver < 2 { rd(&mut p, 2) } else { rd(&mut p, 4) };
        let Some(id) = id else { break };
        let mut method = 0;
        if ver == 1 || ver == 2 { match rd(&mut p, 2) { Some(v) => method = v & 15, None => break } }
        let (_dref, base) = (rd(&mut p, 2), rd(&mut p, bsz));
        let (Some(_), Some(base), Some(ext)) = (_dref, base, rd(&mut p, 2)) else { break };
        let mut first = None;
        for _ in 0..ext {
            if isz > 0 { rd(&mut p, isz); }
            let (Some(o), Some(l)) = (rd(&mut p, osz), rd(&mut p, lsz)) else { return out };
            if first.is_none() { first = Some((base + o, l)); }
        }
        if method == 0 && ext == 1 { if let Some((o, l)) = first { out.push((id as u32, o, l)); } }
    }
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

fn finish(dims: Option<(u32, u32)>, exif: Option<Vec<u8>>, xmp: Option<String>) -> (Vec<MetadataField>, Option<GpsCoordinates>) {
    let mut fields = dims.map(|(w, h)| dim_fields(w, h)).unwrap_or_default();
    let (f2, gps) = exif_xmp_fields(exif.as_deref(), xmp.as_deref());
    fields.extend(f2);
    for f in fields.iter_mut() { f.editable = false; } // read-only for now
    fields.retain(|f| !f.value.is_empty());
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
            let (mut iinf, mut iloc) = (vec![], vec![]);
            let mut p = 0;
            while p + 8 <= kids.len() {
                let sz = be32(&kids[p..]) as usize;
                if sz < 8 || p + sz > kids.len() { break; }
                match &kids[p + 4..p + 8] {
                    b"iinf" => iinf = parse_iinf(&kids[p + 8..p + sz]),
                    b"iloc" => iloc = parse_iloc(&kids[p + 8..p + sz]),
                    _ => {}
                }
                p += sz;
            }
            let item = |pred: &dyn Fn(&Item) -> bool, f: &mut File| -> Option<Vec<u8>> {
                let it = iinf.iter().find(|i| pred(i))?;
                let &(_, o, l) = iloc.iter().find(|x| x.0 == it.id)?;
                if l > 16 << 20 { return None; }
                read_at(f, o, l as usize)
            };
            let exif = item(&|i| &i.ty == b"Exif", &mut f).and_then(|p| tiff_of(&p));
            let xmp = item(&|i| &i.ty == b"mime" && i.mime.contains("xmp"), &mut f).map(|p| String::from_utf8_lossy(&p).into_owned());
            return Ok(finish(find_ispe(kids), exif, xmp));
        }
        off = e;
    }
    Ok((vec![], None))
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
    Ok(finish(None, exif, xmp))
}
