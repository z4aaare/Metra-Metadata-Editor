//! PNG metadata: `eXIf` (EXIF), `iTXt` XMP and `tEXt` so Windows Explorer and other readers agree.
//! Registry fields go to eXIf + XMP (+ the matching standard tEXt keyword); free-form keys stay tEXt.
use super::exif_write::{build_exif, is_exif_key};
use super::image_meta::{crc32, exif_xmp_fields};
use super::{create_backup, xmp, GpsCoordinates, MetadataField};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const SIG: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
const XMP_KEY: &str = "XML:com.adobe.xmp";
const MAX_CHUNK: u32 = 32 * 1024 * 1024;

/// PNG keyword -> field key (reading).
const ALIAS: &[(&str, &str)] = &[
    ("Title", "Title"), ("Author", "Authors"), ("Description", "Comments"), ("Comment", "Comments"),
    ("Copyright", "Copyright"), ("Software", "Program name"),
];
/// Field key -> PNG keyword mirrored on write.
const MIRROR: &[(&str, &str)] = &[
    ("Title", "Title"), ("Authors", "Author"), ("Comments", "Description"), ("Copyright", "Copyright"),
    ("Program name", "Software"),
];

struct Chunk { ty: [u8; 4], data: Vec<u8> }

fn read_chunks(path: &Path) -> Result<Vec<Chunk>, String> {
    let mut f = File::open(path).map_err(|e| format!("Could not open file: {e}"))?;
    let mut sig = [0u8; 8];
    f.read_exact(&mut sig).map_err(|_| "Not a valid PNG file".to_string())?;
    if sig != SIG { return Err("Not a valid PNG file".into()); }
    let mut out = Vec::new();
    while out.len() < 100_000 {
        let mut h = [0u8; 8];
        if f.read_exact(&mut h).is_err() { break; }
        let len = u32::from_be_bytes([h[0], h[1], h[2], h[3]]);
        let ty = [h[4], h[5], h[6], h[7]];
        if &ty == b"IDAT" || len > MAX_CHUNK {
            f.seek(SeekFrom::Current(len as i64 + 4)).map_err(|e| e.to_string())?;
            out.push(Chunk { ty, data: vec![] });
        } else {
            let mut data = vec![0u8; len as usize];
            if f.read_exact(&mut data).is_err() { break; }
            f.seek(SeekFrom::Current(4)).map_err(|e| e.to_string())?;
            out.push(Chunk { ty, data });
        }
        if &ty == b"IEND" { break; }
    }
    Ok(out)
}

fn latin1(b: &[u8]) -> String { b.iter().map(|&c| c as char).collect() }

/// (keyword, text, compressed?) of a text chunk.
fn parse_text(c: &Chunk) -> Option<(String, String, bool)> {
    let d = &c.data;
    let nul = d.iter().position(|&b| b == 0)?;
    let key = latin1(&d[..nul]);
    match &c.ty {
        b"tEXt" => Some((key, latin1(&d[nul + 1..]), false)),
        b"zTXt" => Some((key, String::new(), true)),
        b"iTXt" => {
            let flag = *d.get(nul + 1)?;
            let rest = d.get(nul + 3..)?;
            let l = rest.iter().position(|&b| b == 0)?;
            let rest = &rest[l + 1..];
            let t = rest.iter().position(|&b| b == 0)?;
            let text = &rest[t + 1..];
            Some((key, if flag == 0 { String::from_utf8_lossy(text).into_owned() } else { String::new() }, flag != 0))
        }
        _ => None,
    }
}

pub fn read_png(path: &Path) -> Result<(Vec<MetadataField>, Option<GpsCoordinates>, Vec<String>), String> {
    let chunks = read_chunks(path)?;
    let mut fields = Vec::new();
    let mut notes = Vec::new();
    let (mut exif, mut xmp_text, mut texts) = (None, None, Vec::new());
    for c in &chunks {
        match &c.ty {
            b"IHDR" if c.data.len() >= 13 => {
                let w = u32::from_be_bytes([c.data[0], c.data[1], c.data[2], c.data[3]]);
                let h = u32::from_be_bytes([c.data[4], c.data[5], c.data[6], c.data[7]]);
                let ro = |k: &str, v: String| MetadataField { key: k.into(), value: v, category: "Image".into(), ..Default::default() };
                fields.push(ro("Dimensions", format!("{w} x {h}")));
                fields.push(ro("Width", format!("{w} pixels")));
                fields.push(ro("Height", format!("{h} pixels")));
                fields.push(ro("Bit depth", c.data[8].to_string()));
            }
            b"eXIf" => exif = Some(c.data.clone()),
            b"tEXt" | b"iTXt" | b"zTXt" => match parse_text(c) {
                Some((k, v, comp)) if k == XMP_KEY => { if !comp { xmp_text = Some(v); } }
                Some((k, v, comp)) => {
                    if comp { notes.push(format!("Compressed text chunk \"{k}\" is not shown.")); } else { texts.push((k, v)); }
                }
                None => {}
            },
            _ => {}
        }
    }
    let (efields, gps) = exif_xmp_fields(exif.as_deref(), xmp_text.as_deref());
    fields.extend(efields);
    for (k, v) in texts {
        if let Some((_, fk)) = ALIAS.iter().find(|(a, _)| a.eq_ignore_ascii_case(&k)) {
            if let Some(f) = fields.iter_mut().find(|f| f.key == *fk) {
                if f.value.is_empty() { f.value = v; }
                continue;
            }
        }
        fields.push(MetadataField { key: k, value: v, category: "Text chunks".into(), editable: true, custom: true, ..Default::default() });
    }
    Ok((fields, gps, notes))
}

fn chunk(ty: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut crc_in = ty.to_vec();
    crc_in.extend(payload);
    let mut out = (payload.len() as u32).to_be_bytes().to_vec();
    out.extend(&crc_in);
    out.extend(crc32(&crc_in).to_be_bytes());
    out
}

fn text_chunk(key: &str, val: &str) -> Vec<u8> {
    let mut p = key.chars().map(|c| c as u8).collect::<Vec<u8>>();
    p.push(0);
    if val.chars().all(|c| (c as u32) <= 0xFF && c != '\0') {
        p.extend(val.chars().map(|c| c as u8));
        chunk(b"tEXt", &p)
    } else {
        p.extend([0, 0, 0, 0]);
        p.extend(val.as_bytes());
        chunk(b"iTXt", &p)
    }
}

fn xmp_chunk(x: &str) -> Vec<u8> {
    let mut p = XMP_KEY.as_bytes().to_vec();
    p.extend([0, 0, 0, 0, 0]);
    p.extend(x.as_bytes());
    chunk(b"iTXt", &p)
}

fn valid_keyword(k: &str) -> Result<(), String> {
    let ok = !k.is_empty() && k.chars().count() <= 79 && k == k.trim()
        && k.chars().all(|c| matches!(c as u32, 0x20..=0x7E | 0xA1..=0xFF));
    if ok { Ok(()) } else { Err(format!("\"{k}\" is not a valid PNG text key (1-79 Latin-1 characters, no leading or trailing space)")) }
}

fn raw_chunks(data: &[u8]) -> Result<Vec<(usize, usize, [u8; 4])>, String> {
    let mut v = Vec::new();
    let mut pos = 8;
    while pos + 12 <= data.len() {
        let len = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        let end = pos.checked_add(12 + len).filter(|e| *e <= data.len()).ok_or("PNG chunk structure is truncated")?;
        v.push((pos, end, [data[pos + 4], data[pos + 5], data[pos + 6], data[pos + 7]]));
        pos = end;
        if v.last().map_or(false, |c| c.2 == *b"IEND") { break; }
    }
    Ok(v)
}

/// Applies edits `(key, value)`. Registry keys go to eXIf/XMP (+tEXt mirror); other keys are tEXt chunks.
/// An empty value removes the field. The special key `GPS` (empty) removes all location data.
pub fn write_png_edits(path: &Path, edits: &[(String, String)], make_backup: bool) -> Result<(), String> {
    let data = fs::read(path).map_err(|e| format!("Could not read PNG: {e}"))?;
    if !data.starts_with(&SIG) { return Err("Not a valid PNG file".into()); }
    let raws = raw_chunks(&data)?;
    let as_chunk = |(s, e, ty): &(usize, usize, [u8; 4])| Chunk { ty: *ty, data: data[s + 8..e - 4].to_vec() };

    let (reg, custom): (Vec<_>, Vec<_>) = edits.iter().cloned().partition(|(k, _)| is_exif_key(k));
    for (k, _) in &custom { valid_keyword(k)?; }

    let mut old_exif = None;
    let mut old_xmp = None;
    for r in &raws {
        if &r.2 == b"eXIf" { old_exif = Some(as_chunk(r).data); }
        if matches!(&r.2, b"iTXt") {
            let c = as_chunk(r);
            if let Some((k, v, false)) = parse_text(&c) { if k == XMP_KEY { old_xmp = Some(v); } }
        }
    }

    let mut new_chunks: Vec<Vec<u8>> = Vec::new();
    let mut drop_exif = false;
    let mut drop_xmp = false;
    let mut touched: Vec<String> = Vec::new();
    if !reg.is_empty() {
        let old = old_exif.as_deref().map(|e| e.strip_prefix(b"Exif\0\0").unwrap_or(e));
        let tiff = build_exif(old, &reg)?;
        drop_exif = true;
        if tiff.len() > 8 { new_chunks.push(chunk(b"eXIf", &tiff)); }
        let strip = reg.iter().any(|(k, _)| k == "GPS");
        let new_xmp = xmp::apply(old_xmp.as_deref(), &reg, strip);
        if new_xmp != old_xmp {
            drop_xmp = true;
            if let Some(x) = &new_xmp { new_chunks.push(xmp_chunk(x)); }
        }
        for (k, v) in &reg {
            if let Some((_, kw)) = MIRROR.iter().find(|(f, _)| f == k) {
                touched.push((*kw).to_string());
                if !v.trim().is_empty() { new_chunks.push(text_chunk(kw, v.trim())); }
            }
        }
    }
    for (k, v) in &custom {
        touched.push(k.clone());
        if !v.is_empty() { new_chunks.push(text_chunk(k, v)); }
    }

    let mut out = SIG.to_vec();
    let mut inserted = false;
    let flush = |out: &mut Vec<u8>, ins: &mut bool| { if !*ins { for c in &new_chunks { out.extend(c); } *ins = true; } };
    for r in &raws {
        let ty = &r.2;
        if (ty == b"IDAT" || ty == b"IEND") && !inserted { flush(&mut out, &mut inserted); }
        if ty == b"eXIf" && drop_exif { continue; }
        if matches!(ty, b"tEXt" | b"zTXt" | b"iTXt") {
            let c = as_chunk(r);
            if let Some((k, _, _)) = parse_text(&c) {
                if (k == XMP_KEY && drop_xmp) || (k != XMP_KEY && touched.iter().any(|t| t.eq_ignore_ascii_case(&k))) { continue; }
            }
        }
        out.extend(&data[r.0..r.1]);
    }
    flush(&mut out, &mut inserted);
    if make_backup { create_backup(path)?; }
    crate::metadata::write_atomic(path, out).map_err(|e| format!("Could not save PNG: {e}"))
}

/// Removes every metadata chunk (text, XMP, EXIF, time) and keeps what is needed to draw the image.
pub fn strip_png_all(path: &Path, make_backup: bool) -> Result<(), String> {
    let data = fs::read(path).map_err(|e| format!("Could not read PNG: {e}"))?;
    if !data.starts_with(&SIG) { return Err("Not a valid PNG file".into()); }
    let mut out = SIG.to_vec();
    for (s, e, ty) in raw_chunks(&data)? {
        if matches!(&ty, b"tEXt" | b"zTXt" | b"iTXt" | b"eXIf" | b"tIME") { continue; }
        out.extend(&data[s..e]);
    }
    if make_backup { create_backup(path)?; }
    crate::metadata::write_atomic(path, out).map_err(|e| format!("Could not save PNG: {e}"))
}

pub fn read_xmp_and_exif(path: &Path) -> Result<(Option<Vec<u8>>, Option<String>), String> {
    let chunks = read_chunks(path)?;
    let mut exif = None;
    let mut x = None;
    for c in &chunks {
        if &c.ty == b"eXIf" { exif = Some(c.data.clone()); }
        if &c.ty == b"iTXt" { if let Some((k, v, false)) = parse_text(c) { if k == XMP_KEY { x = Some(v); } } }
    }
    Ok((exif, x))
}
