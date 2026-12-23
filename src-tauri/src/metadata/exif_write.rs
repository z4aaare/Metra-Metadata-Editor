//! EXIF model + writer. Used by JPEG, PNG (eXIf), WebP (EXIF chunk) and, through `plan_edits`, TIFF/RAW copy-on-write.
//! Existing tags are kept; only edited ones change.
//! shortcut: IFD1 (thumbnail) and the Interop pointer are dropped and MakerNote is copied as-is;
//! upgrade to a full EXIF crate if exact vendor-note fidelity matters.
use super::image_meta::{extract_raw, read_u16, read_u32};
use super::{create_backup, MetadataField};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

type Names = &'static [(u16, &'static str)];
#[derive(Clone, Copy)]
pub(super) enum K { Ascii, Short, Rat, SRat, Enum(Names) }
pub(super) struct Spec { pub key: &'static str, pub cat: &'static str, ifd: usize, tags: &'static [u16], pub kind: K }

const METER: Names = &[(1, "Average"), (2, "Center Weighted Average"), (3, "Spot"), (5, "Pattern")];
const PROG: Names = &[(0, "Unknown"), (1, "Manual"), (2, "Normal"), (3, "Aperture priority"), (4, "Shutter priority")];
const WB: Names = &[(0, "Auto"), (1, "Manual")];
const CONTRAST: Names = &[(0, "Normal"), (1, "Soft"), (2, "Hard")];
const SAT: Names = &[(0, "Normal"), (1, "Low"), (2, "High")];
const FLASH: Names = &[(0, "No flash, compulsory"), (1, "Flash fired")];
const COLOR: Names = &[(1, "sRGB"), (65535, "Uncalibrated")];
const RATING: Names = &[(1, "1"), (2, "2"), (3, "3"), (4, "4"), (5, "5")];
pub const ORIENT: Names = &[
    (1, "Normal"), (2, "Mirror horizontal"), (3, "Rotate 180"), (4, "Mirror vertical"),
    (5, "Mirror horizontal and rotate 270 CW"), (6, "Rotate 90 CW"),
    (7, "Mirror horizontal and rotate 90 CW"), (8, "Rotate 270 CW"),
];

macro_rules! s {
    ($k:expr, $c:expr, $i:expr, [$($t:expr),+], $kind:expr) => { Spec { key: $k, cat: $c, ifd: $i, tags: &[$($t),+], kind: $kind } };
}
// ifd: 0 = main, 1 = Exif sub-IFD. Windows XP* tags (0x9C9B..0x9C9F) are written as UTF-16.
pub(super) const SPECS: &[Spec] = &[
    s!("Title", "Description", 0, [0x010E, 0x9C9B], K::Ascii),
    s!("Subject", "Description", 0, [0x9C9F], K::Ascii),
    s!("Rating", "Description", 0, [0x4746], K::Enum(RATING)),
    s!("RatingPercent", "Description", 0, [0x4749], K::Short),
    s!("Tags", "Description", 0, [0x9C9E], K::Ascii),
    s!("Comments", "Description", 0, [0x9C9C], K::Ascii),
    s!("Authors", "Origin", 0, [0x013B, 0x9C9D], K::Ascii),
    s!("Copyright", "Origin", 0, [0x8298], K::Ascii),
    s!("Date taken", "Origin", 1, [0x9003], K::Ascii),
    s!("Date acquired", "Origin", 1, [0x9004], K::Ascii),
    s!("Program name", "Origin", 0, [0x0131], K::Ascii),
    s!("Camera maker", "Camera", 0, [0x010F], K::Ascii),
    s!("Camera model", "Camera", 0, [0x0110], K::Ascii),
    s!("F-stop", "Camera", 1, [0x829D], K::Rat),
    s!("Exposure time", "Camera", 1, [0x829A], K::Rat),
    s!("ISO speed", "Camera", 1, [0x8827], K::Short),
    s!("Exposure bias", "Camera", 1, [0x9204], K::SRat),
    s!("Focal length", "Camera", 1, [0x920A], K::Rat),
    s!("Max aperture", "Camera", 1, [0x9205], K::Rat),
    s!("Subject distance", "Camera", 1, [0x9206], K::Rat),
    s!("35mm focal length", "Camera", 1, [0xA405], K::Short),
    s!("Flash energy", "Camera", 1, [0xA20B], K::Rat),
    s!("Metering mode", "Camera", 1, [0x9207], K::Enum(METER)),
    s!("Flash mode", "Camera", 1, [0x9209], K::Enum(FLASH)),
    s!("Horizontal resolution", "Image", 0, [0x011A], K::Rat),
    s!("Vertical resolution", "Image", 0, [0x011B], K::Rat),
    s!("Resolution unit", "Image", 0, [0x0128], K::Short),
    s!("Orientation", "Image", 0, [0x0112], K::Enum(ORIENT)),
    s!("Color representation", "Image", 1, [0xA001], K::Enum(COLOR)),
    s!("Exposure program", "Advanced photo", 1, [0x8822], K::Enum(PROG)),
    s!("White balance", "Advanced photo", 1, [0xA403], K::Enum(WB)),
    s!("Contrast", "Advanced photo", 1, [0xA408], K::Enum(CONTRAST)),
    s!("Saturation", "Advanced photo", 1, [0xA409], K::Enum(SAT)),
    s!("Sharpness", "Advanced photo", 1, [0xA40A], K::Enum(CONTRAST)),
    s!("Brightness", "Advanced photo", 1, [0x9203], K::SRat),
    s!("Digital zoom", "Advanced photo", 1, [0xA404], K::Rat),
    s!("Light source", "Advanced photo", 1, [0x9208], K::Short),
    s!("Camera serial number", "Advanced photo", 1, [0xA431], K::Ascii),
    s!("Lens maker", "Advanced photo", 1, [0xA433], K::Ascii),
    s!("Lens model", "Advanced photo", 1, [0xA434], K::Ascii),
];
pub(super) const GPS_KEYS: [&str; 3] = ["Latitude", "Longitude", "Altitude"];

/// Drop-down choices for enum-like fields (key -> allowed values), so the UI never guesses.
pub fn field_options() -> HashMap<String, Vec<String>> {
    SPECS.iter().filter_map(|s| match s.kind {
        K::Enum(n) => Some((s.key.to_string(), n.iter().map(|(_, t)| t.to_string()).collect())),
        _ => None,
    }).collect()
}

/// Marks every writable EXIF field editable, removes duplicates and adds the empty ones so they can be filled in.
pub fn finalize_fields(fields: &mut Vec<MetadataField>) {
    let mut seen = HashSet::new();
    fields.retain_mut(|f| {
        if SPECS.iter().any(|s| s.key == f.key) || GPS_KEYS.contains(&f.key.as_str()) {
            f.editable = true;
            return seen.insert(f.key.clone());
        }
        true
    });
    let missing = SPECS.iter().map(|s| (s.key, s.cat)).chain(GPS_KEYS.iter().map(|k| (*k, "GPS")));
    for (key, cat) in missing {
        if !seen.contains(key) {
            fields.push(MetadataField { key: key.into(), value: String::new(), category: cat.into(), editable: true, ..Default::default() });
        }
    }
}

pub(super) struct E { pub tag: u16, pub ty: u16, pub count: u32, pub data: Vec<u8> }

pub(super) fn parse_ifd(t: &[u8], off: usize, le: bool) -> Vec<E> {
    let mut v = Vec::new();
    let Some(n) = read_u16(t, off, le) else { return v };
    for i in 0..n as usize {
        let e = off + 2 + i * 12;
        let (Some(tag), Some(ty), Some(count)) = (read_u16(t, e, le), read_u16(t, e + 2, le), read_u32(t, e + 4, le)) else { break };
        if let Some(d) = extract_raw(t, ty, count, e + 8, le) {
            v.push(E { tag, ty, count, data: d.to_vec() });
        }
    }
    v
}

fn parse_tiff(t: &[u8]) -> Option<(bool, [Vec<E>; 3])> {
    let le = match t.get(0..2)? { b"II" => true, b"MM" => false, _ => return None };
    if read_u16(t, 2, le)? != 42 { return None; }
    let mut ifd0 = parse_ifd(t, read_u32(t, 4, le)? as usize, le);
    let mut take = |tag: u16| -> Vec<E> {
        let Some(i) = ifd0.iter().position(|e| e.tag == tag) else { return vec![] };
        let e = ifd0.remove(i);
        let off = u32::from_ne_bytes(e.data.get(0..4).map(|b| [b[0], b[1], b[2], b[3]]).unwrap_or([0; 4]));
        let off = if le { u32::from_le(off) } else { u32::from_be(off) } as usize;
        parse_ifd(t, off, le)
    };
    let mut exif = take(0x8769);
    let gps = take(0x8825);
    exif.retain(|e| e.tag != 0xA005);
    Some((le, [ifd0, exif, gps]))
}

fn num(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    let i = b.iter().position(|c| c.is_ascii_digit())?;
    let (mut j, mut dot) = (i, false);
    while j < b.len() && (b[j].is_ascii_digit() || (b[j] == b'.' && !dot)) {
        dot |= b[j] == b'.';
        j += 1;
    }
    let v: f64 = s[i..j].parse().ok()?;
    let neg = i > 0 && b[i - 1] == b'-' && (i < 2 || !b[i - 2].is_ascii_alphabetic());
    Some(if neg { -v } else { v })
}

fn fraction(s: &str) -> Option<(u32, u32)> {
    let i = s.find('/')?;
    let l: String = s[..i].chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
    let r: String = s[i + 1..].chars().take_while(|c| c.is_ascii_digit()).collect();
    Some((l.parse().ok()?, r.parse().ok().filter(|d| *d > 0)?))
}

fn gcd(a: u32, b: u32) -> u32 { if b == 0 { a } else { gcd(b, a % b) } }
fn rat(v: f64) -> (u32, u32) {
    let n = (v * 10000.0).round();
    let (n, d) = if n > u32::MAX as f64 { (v.round() as u32, 1) } else { (n as u32, 10000) };
    let g = gcd(n, d).max(1);
    (n / g, d / g)
}

fn w16(le: bool, v: u16) -> [u8; 2] { if le { v.to_le_bytes() } else { v.to_be_bytes() } }
fn w32(le: bool, v: u32) -> [u8; 4] { if le { v.to_le_bytes() } else { v.to_be_bytes() } }
fn rat_bytes(le: bool, (n, d): (u32, u32)) -> Vec<u8> { [w32(le, n), w32(le, d)].concat() }
fn ascii_e(tag: u16, s: &str) -> E {
    let mut d = s.as_bytes().to_vec();
    d.push(0);
    E { tag, ty: 2, count: d.len() as u32, data: d }
}

pub(super) fn encode(le: bool, kind: K, tag: u16, v: &str, key: &str) -> Result<E, String> {
    let bad = || format!("\"{v}\" is not a valid value for {key}");
    Ok(match kind {
        K::Ascii if (0x9C9B..=0x9C9F).contains(&tag) => {
            let mut d: Vec<u8> = v.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
            d.extend([0, 0]);
            E { tag, ty: 1, count: d.len() as u32, data: d }
        }
        K::Ascii => ascii_e(tag, v),
        K::Short => {
            let n = num(v).filter(|n| (0.0..=65535.0).contains(n)).ok_or_else(bad)?;
            E { tag, ty: 3, count: 1, data: w16(le, n as u16).to_vec() }
        }
        K::Enum(names) => {
            let n = names.iter().find(|(_, t)| t.eq_ignore_ascii_case(v)).map(|(n, _)| *n).ok_or_else(|| {
                format!("{key} must be one of: {}", names.iter().map(|(_, t)| *t).collect::<Vec<_>>().join(", "))
            })?;
            E { tag, ty: 3, count: 1, data: w16(le, n).to_vec() }
        }
        K::Rat => {
            let r = fraction(v).or_else(|| num(v).filter(|x| *x >= 0.0).map(rat)).ok_or_else(bad)?;
            E { tag, ty: 5, count: 1, data: rat_bytes(le, r) }
        }
        K::SRat => {
            let x = num(v).ok_or_else(bad)?;
            let n = (x * 10000.0).round() as i32;
            E { tag, ty: 10, count: 1, data: [w32(le, n as u32), w32(le, 10000)].concat() }
        }
    })
}

pub(super) fn norm_date(v: &str) -> Result<String, String> {
    let v = v.trim().replace('T', " ");
    if v.is_empty() { return Ok(v); }
    let (d, t) = v.split_once(' ').ok_or("Date must look like 2026:12:31 23:59:59")?;
    let t = if t.len() == 5 { format!("{t}:00") } else { t.to_string() };
    let s = format!("{} {t}", d.replace('-', ":"));
    if s.len() != 19 { return Err("Date must look like 2026:12:31 23:59:59".into()); }
    Ok(s)
}

fn dms(le: bool, deg: f64) -> Vec<u8> {
    let a = deg.abs();
    let (d, m) = (a.floor(), ((a - a.floor()) * 60.0).floor());
    let s = (a - d) * 3600.0 - m * 60.0;
    [rat_bytes(le, (d as u32, 1)), rat_bytes(le, (m as u32, 1)), rat_bytes(le, ((s * 10000.0).round() as u32, 10000))].concat()
}

pub(super) fn apply_gps(le: bool, g: &mut Vec<E>, inp: &HashMap<String, String>) -> Result<(), String> {
    if inp.contains_key("Latitude") || inp.contains_key("Longitude") {
        let get = |k: &str| inp.get(k).map(|s| s.trim()).unwrap_or("");
        g.retain(|e| !(1..=4).contains(&e.tag));
        if !(get("Latitude").is_empty() && get("Longitude").is_empty()) {
            let la = num(get("Latitude")).filter(|v| v.abs() <= 90.0).ok_or("Latitude must be a number from -90 to 90")?;
            let lo = num(get("Longitude")).filter(|v| v.abs() <= 180.0).ok_or("Longitude must be a number from -180 to 180")?;
            g.push(ascii_e(1, if la < 0.0 { "S" } else { "N" }));
            g.push(E { tag: 2, ty: 5, count: 3, data: dms(le, la) });
            g.push(ascii_e(3, if lo < 0.0 { "W" } else { "E" }));
            g.push(E { tag: 4, ty: 5, count: 3, data: dms(le, lo) });
        }
    }
    if let Some(a) = inp.get("Altitude") {
        g.retain(|e| e.tag != 5 && e.tag != 6);
        if !a.trim().is_empty() {
            let v = num(a).ok_or("Altitude must be a number")?;
            g.push(E { tag: 5, ty: 1, count: 1, data: vec![(v < 0.0) as u8] });
            g.push(E { tag: 6, ty: 5, count: 1, data: rat_bytes(le, rat(v.abs())) });
        }
    }
    if g.iter().all(|e| e.tag == 0) {
        g.clear(); // only the version tag is left: no location data, drop the whole GPS IFD
    } else if !g.iter().any(|e| e.tag == 0) {
        g.push(E { tag: 0, ty: 1, count: 4, data: vec![2, 3, 0, 0] });
    }
    Ok(())
}

pub(super) fn serialize(le: bool, [mut ifd0, mut exif, mut gps]: [Vec<E>; 3]) -> Vec<u8> {
    let size = |n: usize| if n == 0 { 0 } else { 2 + 12 * n + 4 };
    let extra = (!exif.is_empty()) as usize + (!gps.is_empty()) as usize;
    let o1 = 8 + size(ifd0.len() + extra);
    let o2 = o1 + size(exif.len());
    let ds = o2 + size(gps.len());
    if !exif.is_empty() { ifd0.push(E { tag: 0x8769, ty: 4, count: 1, data: w32(le, o1 as u32).to_vec() }); }
    if !gps.is_empty() { ifd0.push(E { tag: 0x8825, ty: 4, count: 1, data: w32(le, o2 as u32).to_vec() }); }
    let mut out = vec![if le { b'I' } else { b'M' }; 2];
    out.extend(w16(le, 42));
    out.extend(w32(le, 8));
    let mut data: Vec<u8> = Vec::new();
    for list in [&mut ifd0, &mut exif, &mut gps] {
        if list.is_empty() { continue; }
        list.sort_by_key(|e| e.tag);
        out.extend(w16(le, list.len() as u16));
        for e in list.iter() {
            out.extend(w16(le, e.tag));
            out.extend(w16(le, e.ty));
            out.extend(w32(le, e.count));
            if e.data.len() <= 4 {
                out.extend(&e.data);
                out.extend(vec![0; 4 - e.data.len()]);
            } else {
                out.extend(w32(le, (ds + data.len()) as u32));
                data.extend(&e.data);
                if data.len() % 2 == 1 { data.push(0); }
            }
        }
        out.extend(w32(le, 0));
    }
    out.extend(data);
    out
}

/// Normalises a Tags value: `;`-separated, trimmed, no empties, no duplicates (first spelling wins).
pub fn norm_tags(s: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for t in s.split(';').map(str::trim).filter(|t| !t.is_empty()) {
        if !out.iter().any(|o| o.eq_ignore_ascii_case(t)) { out.push(t); }
    }
    out.join(";")
}

/// True for keys that live in EXIF (registry fields, GPS parts, and the whole-GPS clear key).
pub fn is_exif_key(k: &str) -> bool { SPECS.iter().any(|s| s.key == k) || GPS_KEYS.contains(&k) || k == "GPS" }

const PCT_OF_STARS: [&str; 6] = ["", "1", "25", "50", "75", "99"];
fn stars_of_pct(p: u32) -> &'static str {
    match p { 0 => "", 1..=12 => "1", 13..=37 => "2", 38..=62 => "3", 63..=87 => "4", _ => "5" }
}

/// What an edit list means in EXIF terms, independent of where the EXIF lives (JPEG, PNG, WebP, TIFF).
/// `set`/`del` are indexed by IFD (0 = main, 1 = Exif sub-IFD).
pub(super) struct Plan { pub set: [Vec<E>; 2], pub del: [Vec<u16>; 2], pub gps: HashMap<String, String>, pub strip_gps: bool }

fn put(le: bool, p: &mut Plan, key: &str, val: &str) -> Result<(), String> {
    let sp = SPECS.iter().find(|s| s.key == key).ok_or_else(|| format!("{key} can't be edited"))?;
    for &t in sp.tags {
        p.set[sp.ifd].retain(|e| e.tag != t);
        p.del[sp.ifd].retain(|x| *x != t);
        if val.is_empty() { p.del[sp.ifd].push(t); } else { p.set[sp.ifd].push(encode(le, sp.kind, t, val, key)?); }
    }
    Ok(())
}

pub(super) fn plan_edits(le: bool, edits: &[(String, String)]) -> Result<Plan, String> {
    let mut p = Plan { set: [vec![], vec![]], del: [vec![], vec![]], gps: HashMap::new(), strip_gps: false };
    let (mut rating, mut pct): (Option<String>, Option<String>) = (None, None);
    for (k, v) in edits {
        if k == "GPS" {
            if !v.trim().is_empty() { return Err("GPS can only be cleared, not set".into()); }
            p.strip_gps = true;
            continue;
        }
        if GPS_KEYS.contains(&k.as_str()) { p.gps.insert(k.clone(), v.clone()); continue; }
        if !SPECS.iter().any(|s| s.key == k) { return Err(format!("{k} can't be edited")); }
        let val = match k.as_str() {
            "Date taken" | "Date acquired" => norm_date(v)?,
            "Tags" => norm_tags(v),
            _ => v.trim().to_string(),
        };
        if k == "RatingPercent" && !val.is_empty() && (!val.bytes().all(|b| b.is_ascii_digit()) || val.parse::<u32>().map_or(true, |n| n > 100)) {
            return Err("RatingPercent must be a whole number from 0 to 100".into());
        }
        if k == "Rating" { rating = Some(val.clone()); }
        if k == "RatingPercent" { pct = Some(val.clone()); }
        put(le, &mut p, k, &val)?;
    }
    // Windows keeps Rating (1-5) and RatingPercent in step; do the same when only one of them is edited.
    match (rating, pct) {
        (Some(r), None) => {
            let n: usize = r.parse().unwrap_or(0);
            put(le, &mut p, "RatingPercent", PCT_OF_STARS.get(n).copied().unwrap_or(""))?;
        }
        (None, Some(x)) => {
            let n: u32 = x.parse().unwrap_or(0);
            put(le, &mut p, "Rating", stars_of_pct(n))?;
        }
        _ => {}
    }
    Ok(p)
}

/// Applies `(field, value)` edits on top of the existing TIFF/EXIF block. An empty value removes the tag.
/// The special key `GPS` with an empty value drops the whole GPS IFD.
pub fn build_exif(old: Option<&[u8]>, edits: &[(String, String)]) -> Result<Vec<u8>, String> {
    let (le, mut l) = old.and_then(parse_tiff).unwrap_or((true, [vec![], vec![], vec![]]));
    let Plan { set, del, gps, strip_gps } = plan_edits(le, edits)?;
    for (i, set_i) in set.into_iter().enumerate() {
        let touched: HashSet<u16> = set_i.iter().map(|e| e.tag).chain(del[i].iter().copied()).collect();
        l[i].retain(|e| !touched.contains(&e.tag));
        l[i].extend(set_i);
    }
    if strip_gps { l[2].clear(); } else { apply_gps(le, &mut l[2], &gps)?; }
    if !l[1].is_empty() && !l[1].iter().any(|e| e.tag == 0x9000) {
        l[1].push(E { tag: 0x9000, ty: 7, count: 4, data: b"0232".to_vec() });
    }
    Ok(serialize(le, l))
}

pub fn write_jpeg_exif(path: &Path, edits: &[(String, String)], make_backup: bool) -> Result<(), String> {
    let data = fs::read(path).map_err(|e| format!("Could not read JPEG: {e}"))?;
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return Err("Not a valid JPEG file".to_string());
    }
    let (mut pos, mut old, mut app0_end) = (2usize, None, None);
    while pos + 4 <= data.len() && data[pos] == 0xFF {
        let m = data[pos + 1];
        if m == 0xDA || m == 0xD9 { break; }
        let end = pos + 2 + u16::from_be_bytes([data[pos + 2], data[pos + 3]]) as usize;
        if end < pos + 4 || end > data.len() { break; }
        if m == 0xE0 && pos == 2 { app0_end = Some(end); }
        if m == 0xE1 && old.is_none() && data[pos + 4..end].starts_with(b"Exif\0\0") { old = Some((pos, end)); }
        pos = end;
    }
    let tiff = build_exif(old.map(|(s, e)| &data[s + 10..e]), edits)?;
    let len = tiff.len() + 8;
    if len > 0xFFFF { return Err("EXIF block is too large for a JPEG".to_string()); }
    let mut seg = vec![0xFF, 0xE1];
    seg.extend((len as u16).to_be_bytes());
    seg.extend(b"Exif\0\0");
    seg.extend(tiff);

    let ins = app0_end.unwrap_or(2);
    let mut out = Vec::with_capacity(data.len() + seg.len());
    out.extend(&data[..ins]);
    out.extend(&seg);
    match old {
        Some((s, e)) if s >= ins => { out.extend(&data[ins..s]); out.extend(&data[e..]); }
        _ => out.extend(&data[ins..]),
    }
    if edits.iter().any(|(k, _)| matches!(k.as_str(), "GPS" | "Latitude" | "Longitude")) { super::xmp::sanitize_jpeg_xmp_gps(&mut out); }
    if make_backup { create_backup(path)?; }
    crate::metadata::write_atomic(path, out).map_err(|e| format!("Could not save JPEG: {e}"))
}
