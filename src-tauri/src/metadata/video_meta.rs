//! MP4 / M4V / MOV / 3GP: common tags (`ilst`, through lofty), movie dates (`mvhd`) and GPS (`©xyz`).
//!
//! `mvhd` dates are patched in place (same size). `©xyz` changes the size of `moov`, so the file is rewritten
//! through a temp file and, when `moov` comes before `mdat`, every `stco` / `co64` chunk offset is shifted.
use super::{audio_meta, create_backup, GpsCoordinates, MetadataField};
use chrono::{DateTime, NaiveDateTime, Utc};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

const MAC_EPOCH: i64 = 2_082_844_800; // seconds between 1904-01-01 and 1970-01-01
const MAX_MOOV: u64 = 128 * 1024 * 1024;
const XYZ: [u8; 4] = [0xA9, b'x', b'y', b'z'];

type BoxInfo = (usize, usize, [u8; 4], usize); // start, end, type, header length

/// Child boxes of `buf[from..to]`.
fn boxes(buf: &[u8], from: usize, to: usize) -> Vec<BoxInfo> {
    let (mut out, mut pos) = (Vec::new(), from);
    while pos + 8 <= to {
        let size = u32::from_be_bytes(buf[pos..pos + 4].try_into().unwrap()) as u64;
        let ty: [u8; 4] = buf[pos + 4..pos + 8].try_into().unwrap();
        let (hdr, total) = match size {
            0 => (8, (to - pos) as u64),
            1 if pos + 16 <= to => (16, u64::from_be_bytes(buf[pos + 8..pos + 16].try_into().unwrap())),
            1 => break,
            n => (8, n),
        };
        if total < hdr as u64 || pos as u64 + total > to as u64 { break; }
        out.push((pos, pos + total as usize, ty, hdr));
        pos += total as usize;
    }
    out
}

fn child(buf: &[u8], parent: &BoxInfo, ty: &[u8; 4]) -> Option<BoxInfo> {
    boxes(buf, parent.0 + parent.3, parent.1).into_iter().find(|b| &b.2 == ty)
}

struct Moov { start: u64, end: u64, bytes: Vec<u8> }

/// Top-level boxes of the file as (start, end, type); stops at the first malformed header.
fn top_level(f: &mut File, len: u64) -> Vec<(u64, u64, [u8; 4])> {
    let (mut out, mut pos) = (Vec::new(), 0u64);
    while pos + 8 <= len {
        let mut h = [0u8; 16];
        if f.seek(SeekFrom::Start(pos)).is_err() || f.read_exact(&mut h[..8]).is_err() { break; }
        let size = u32::from_be_bytes(h[0..4].try_into().unwrap()) as u64;
        let ty: [u8; 4] = h[4..8].try_into().unwrap();
        let total = match size {
            0 => len - pos,
            1 => { if f.read_exact(&mut h[8..16]).is_err() { break; } u64::from_be_bytes(h[8..16].try_into().unwrap()) }
            n => n,
        };
        if total < 8 || pos + total > len { break; }
        out.push((pos, pos + total, ty));
        pos += total;
    }
    out
}

fn read_moov(path: &Path) -> Result<Moov, String> {
    let mut f = File::open(path).map_err(|e| format!("Could not open file: {e}"))?;
    let len = f.metadata().map_err(|e| e.to_string())?.len();
    let (start, end, _) = top_level(&mut f, len).into_iter().find(|b| &b.2 == b"moov").ok_or("No moov atom: not a valid MP4 / MOV file")?;
    if end - start > MAX_MOOV { return Err("moov atom is too large".into()); }
    let mut bytes = vec![0u8; (end - start) as usize];
    f.seek(SeekFrom::Start(start)).and_then(|_| f.read_exact(&mut bytes)).map_err(|e| format!("Could not read moov atom: {e}"))?;
    Ok(Moov { start, end, bytes })
}

fn moov_root(m: &[u8]) -> BoxInfo { (0, m.len(), *b"moov", 8) }

// ---------- dates (mvhd) ----------

/// (offset of the creation time inside `moov`, is 64-bit)
fn mvhd_times(m: &[u8]) -> Option<(usize, bool)> {
    let mv = child(m, &moov_root(m), b"mvhd")?;
    let p = mv.0 + mv.3;
    let wide = *m.get(p)? == 1;
    if p + if wide { 28 } else { 16 } > mv.1 { return None; }
    Some((p + 4, wide))
}

fn fmt_mac(secs: u64) -> String {
    let unix = secs as i64 - MAC_EPOCH;
    if secs == 0 || unix < 0 { return String::new(); }
    DateTime::<Utc>::from_timestamp(unix, 0).map(|d| d.format("%Y:%m:%d %H:%M:%S").to_string()).unwrap_or_default()
}

fn parse_mac(v: &str) -> Result<u64, String> {
    let v = v.trim().replace('T', " ").replace('-', ":");
    let v = if v.len() == 16 { format!("{v}:00") } else { v };
    let dt = NaiveDateTime::parse_from_str(&v, "%Y:%m:%d %H:%M:%S").map_err(|_| "Date must look like 2026:12:31 23:59:59".to_string())?;
    let mac = dt.and_utc().timestamp() + MAC_EPOCH;
    if mac < 0 { return Err("Date is before 1904".into()); }
    Ok(mac as u64)
}

fn read_dates(m: &[u8]) -> (String, String) {
    let Some((o, wide)) = mvhd_times(m) else { return Default::default() };
    if wide {
        let g = |p: usize| u64::from_be_bytes(m[p..p + 8].try_into().unwrap());
        (fmt_mac(g(o)), fmt_mac(g(o + 8)))
    } else {
        let g = |p: usize| u32::from_be_bytes(m[p..p + 4].try_into().unwrap()) as u64;
        (fmt_mac(g(o)), fmt_mac(g(o + 4)))
    }
}

/// Patches creation and / or modification time in place. `None` keeps a value; an empty string is rejected.
fn patch_dates(path: &Path, created: Option<u64>, modified: Option<u64>) -> Result<(), String> {
    let moov = read_moov(path)?;
    let (o, wide) = mvhd_times(&moov.bytes).ok_or("No mvhd atom found")?;
    let base = moov.start + o as u64;
    let mut f = OpenOptions::new().write(true).open(path).map_err(|e| format!("Could not open file for writing: {e}"))?;
    let put = |f: &mut File, at: u64, v: u64| -> Result<(), String> {
        f.seek(SeekFrom::Start(at)).map_err(|e| e.to_string())?;
        if wide { f.write_all(&v.to_be_bytes()) } else { f.write_all(&(v.min(u32::MAX as u64) as u32).to_be_bytes()) }.map_err(|e| format!("Could not write date: {e}"))
    };
    let step = if wide { 8 } else { 4 };
    if let Some(v) = created { put(&mut f, base, v)?; }
    if let Some(v) = modified { put(&mut f, base + step, v)?; }
    Ok(())
}

// ---------- location (©xyz, ISO 6709) ----------

fn parse_iso6709(s: &str) -> Option<(f64, f64, Option<f64>)> {
    let s = s.trim().trim_end_matches('/');
    let starts: Vec<usize> = s.char_indices().filter(|(_, c)| *c == '+' || *c == '-').map(|(i, _)| i).collect();
    if starts.len() < 2 { return None; }
    let num = |i: usize| -> Option<f64> {
        let end = starts.get(i + 1).copied().unwrap_or(s.len());
        s[starts[i]..end].parse().ok()
    };
    let (lat, lon) = (num(0)?, num(1)?);
    if lat.abs() > 90.0 || lon.abs() > 180.0 { return None; }
    Some((lat, lon, if starts.len() > 2 { num(2) } else { None }))
}

fn read_location(m: &[u8]) -> Option<(f64, f64, Option<f64>)> {
    let udta = child(m, &moov_root(m), b"udta")?;
    let xyz = child(m, &udta, &XYZ)?;
    let p = xyz.0 + xyz.3;
    if p + 4 > xyz.1 { return None; }
    let n = u16::from_be_bytes([m[p], m[p + 1]]) as usize;
    let text = m.get(p + 4..(p + 4 + n).min(xyz.1))?;
    parse_iso6709(&String::from_utf8_lossy(text))
}

fn xyz_box(lat: f64, lon: f64, alt: Option<f64>) -> Vec<u8> {
    let mut s = format!("{lat:+08.4}{lon:+09.4}");
    if let Some(a) = alt { s.push_str(&format!("{a:+.3}")); }
    s.push('/');
    let mut b = Vec::new();
    b.extend(((12 + s.len()) as u32).to_be_bytes());
    b.extend(XYZ);
    b.extend((s.len() as u16).to_be_bytes());
    b.extend(0x15C7u16.to_be_bytes()); // packed ISO-639-2 language "und"
    b.extend(s.as_bytes());
    b
}

/// Replaces (or removes, with `None`) the `©xyz` atom inside `moov/udta`, keeping every other udta child.
fn set_xyz(moov: &mut Vec<u8>, new: Option<Vec<u8>>) -> Result<(), String> {
    let root = moov_root(moov);
    if root.3 != 8 { return Err("64-bit moov atoms are not supported".into()); }
    let mut payload = Vec::new();
    let (cut_start, cut_end);
    match child(moov, &root, b"udta") {
        Some(u) => {
            if u.3 != 8 { return Err("Unsupported udta atom".into()); }
            for b in boxes(moov, u.0 + u.3, u.1) { if b.2 != XYZ { payload.extend(&moov[b.0..b.1]); } }
            (cut_start, cut_end) = (u.0, u.1);
        }
        None => (cut_start, cut_end) = (moov.len(), moov.len()),
    }
    if let Some(n) = new { payload.extend(n); }
    let mut udta = Vec::new();
    if !payload.is_empty() {
        udta.extend(((8 + payload.len()) as u32).to_be_bytes());
        udta.extend(b"udta");
        udta.extend(payload);
    }
    moov.splice(cut_start..cut_end, udta);
    let n = moov.len() as u32;
    moov[0..4].copy_from_slice(&n.to_be_bytes());
    Ok(())
}

/// Adds `delta` to every chunk offset that points past the old end of `moov`.
fn shift_offsets(buf: &mut [u8], from: usize, to: usize, old_moov_end: u64, delta: i64) {
    for (start, end, ty, hdr) in boxes(buf, from, to) {
        match &ty {
            b"trak" | b"mdia" | b"minf" | b"stbl" => shift_offsets(buf, start + hdr, end, old_moov_end, delta),
            b"stco" | b"co64" => {
                let wide = &ty == b"co64";
                let p = start + hdr;
                if p + 8 > end { continue; }
                let count = u32::from_be_bytes(buf[p + 4..p + 8].try_into().unwrap()) as usize;
                let w = if wide { 8 } else { 4 };
                for i in 0..count {
                    let at = p + 8 + i * w;
                    if at + w > end { break; }
                    let v = if wide { u64::from_be_bytes(buf[at..at + 8].try_into().unwrap()) } else { u32::from_be_bytes(buf[at..at + 4].try_into().unwrap()) as u64 };
                    if v >= old_moov_end {
                        let nv = (v as i64 + delta).max(0) as u64;
                        if wide { buf[at..at + 8].copy_from_slice(&nv.to_be_bytes()); } else { buf[at..at + 4].copy_from_slice(&(nv as u32).to_be_bytes()); }
                    }
                }
            }
            _ => {}
        }
    }
}

fn rewrite_file(path: &Path, old: &Moov, new_moov: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("metra-tmp");
    let res = (|| -> Result<(), String> {
        let e = |e: std::io::Error| format!("Could not write file: {e}");
        let mut src = File::open(path).map_err(e)?;
        let mut dst = File::create(&tmp).map_err(e)?;
        std::io::copy(&mut (&mut src).take(old.start), &mut dst).map_err(e)?;
        dst.write_all(new_moov).map_err(e)?;
        src.seek(SeekFrom::Start(old.end)).map_err(e)?;
        std::io::copy(&mut src, &mut dst).map_err(e)?;
        dst.flush().map_err(e)?;
        if let Ok(m) = fs::metadata(path) { let _ = fs::set_permissions(&tmp, m.permissions()); }
        Ok(())
    })();
    if let Err(e) = res { let _ = fs::remove_file(&tmp); return Err(e); }
    fs::rename(&tmp, path).map_err(|e| { let _ = fs::remove_file(&tmp); format!("Could not replace file: {e}") })
}

/// Sets or removes the location atom.
pub fn set_location(path: &Path, loc: Option<(f64, f64, Option<f64>)>, make_backup: bool) -> Result<(), String> {
    let old = read_moov(path)?;
    let mut m = old.bytes.clone();
    let had = read_location(&m).is_some() || child(&m, &moov_root(&m), b"udta").and_then(|u| child(&m, &u, &XYZ)).is_some();
    if loc.is_none() && !had { return Ok(()); }
    set_xyz(&mut m, loc.map(|(la, lo, al)| xyz_box(la, lo, al)))?;
    let delta = m.len() as i64 - old.bytes.len() as i64;
    let len = m.len();
    if delta != 0 { shift_offsets(&mut m, 8, len, old.end, delta); }
    if make_backup { create_backup(path)?; }
    rewrite_file(path, &old, &m)
}

// ---------- reading / writing ----------

fn tkhd_size(m: &[u8]) -> Option<(u32, u32)> {
    let root = moov_root(m);
    for t in boxes(m, root.0 + root.3, root.1).into_iter().filter(|b| &b.2 == b"trak") {
        let Some(k) = child(m, &t, b"tkhd") else { continue };
        if k.1 < k.0 + 8 + 8 { continue; }
        let r = |p: usize| u32::from_be_bytes(m[p..p + 4].try_into().unwrap()) >> 16;
        let (w, h) = (r(k.1 - 8), r(k.1 - 4));
        if w > 0 && h > 0 { return Some((w, h)); }
    }
    None
}

fn duration(m: &[u8]) -> Option<u64> {
    let mv = child(m, &moov_root(m), b"mvhd")?;
    let p = mv.0 + mv.3;
    let (scale, dur) = if *m.get(p)? == 1 {
        (u32::from_be_bytes(m.get(p + 20..p + 24)?.try_into().ok()?) as u64, u64::from_be_bytes(m.get(p + 24..p + 32)?.try_into().ok()?))
    } else {
        (u32::from_be_bytes(m.get(p + 12..p + 16)?.try_into().ok()?) as u64, u32::from_be_bytes(m.get(p + 16..p + 20)?.try_into().ok()?) as u64)
    };
    if scale == 0 { None } else { Some(dur / scale) }
}

pub fn read_video(path: &Path) -> Result<(Vec<MetadataField>, Option<GpsCoordinates>, Vec<String>), String> {
    let moov = read_moov(path)?;
    let m = &moov.bytes;
    let mut notes = Vec::new();
    let mut fields = match audio_meta::read_video_tags(path) {
        Ok(f) => f,
        Err(e) => { notes.push(format!("Tag parser note: {e}")); Vec::new() }
    };
    let (created, modified) = read_dates(m);
    let ed = |key: &str, value: String, cat: &str| MetadataField { key: key.into(), value, category: cat.into(), editable: true, ..Default::default() };
    fields.push(ed("Media created", created, "Origin"));
    fields.push(ed("Media modified", modified, "Origin"));
    let loc = read_location(m);
    let g = |v: Option<f64>, d: usize| v.map(|x| format!("{x:.d$}")).unwrap_or_default();
    fields.push(ed("Latitude", g(loc.map(|l| l.0), 6), "GPS"));
    fields.push(ed("Longitude", g(loc.map(|l| l.1), 6), "GPS"));
    fields.push(ed("Altitude", g(loc.and_then(|l| l.2), 1), "GPS"));
    let ro = |k: &str, v: String| MetadataField { key: k.into(), value: v, category: "Video".into(), ..Default::default() };
    if let Some(s) = duration(m).filter(|s| *s > 0) { fields.push(ro("Duration", format!("{}:{:02}", s / 60, s % 60))); }
    if let Some((w, h)) = tkhd_size(m) { fields.push(ro("Dimensions", format!("{w} × {h}"))); }
    let gps = loc.map(|(lat, lon, altitude)| GpsCoordinates { lat, lon, altitude, label: format!("{lat:.6}, {lon:.6}") });
    Ok((fields, gps, notes))
}

fn num(v: &str, what: &str, max: f64) -> Result<Option<f64>, String> {
    let v = v.trim();
    if v.is_empty() { return Ok(None); }
    v.replace(',', ".").parse::<f64>().ok().filter(|x| x.is_finite() && x.abs() <= max).map(Some).ok_or(format!("{what} must be a number from -{max} to {max}"))
}

/// Applies `(field, value)` edits. Tags go to `ilst`, dates to `mvhd`, coordinates to `©xyz`.
/// Everything is validated first; `("GPS", "")` removes the location.
pub fn write_video(path: &Path, edits: &[(String, String)], make_backup: bool) -> Result<(), String> {
    let (mut tags, mut created, mut modified) = (Vec::new(), None, None);
    let (mut strip, mut lat, mut lon, mut alt) = (false, None, None, None);
    for (k, v) in edits {
        match k.as_str() {
            "Media created" if !v.trim().is_empty() => created = Some(parse_mac(v)?),
            "Media modified" if !v.trim().is_empty() => modified = Some(parse_mac(v)?),
            "Media created" | "Media modified" => return Err(format!("{k} can't be empty")),
            "GPS" => strip = true,
            "Latitude" => lat = Some(num(v, "Latitude", 90.0)?),
            "Longitude" => lon = Some(num(v, "Longitude", 180.0)?),
            "Altitude" => alt = Some(num(v, "Altitude", 100000.0)?),
            _ => tags.push((k.clone(), v.clone())),
        }
    }
    let m = read_moov(path)?;
    let cur = read_location(&m.bytes);
    let loc_change = if strip { Some(None) } else if lat.is_some() || lon.is_some() || alt.is_some() {
        let la = lat.unwrap_or(cur.map(|c| c.0));
        let lo = lon.unwrap_or(cur.map(|c| c.1));
        let al = alt.unwrap_or(cur.and_then(|c| c.2));
        match (la, lo) {
            (Some(a), Some(b)) => Some(Some((a, b, al))),
            (None, None) => Some(None),
            _ => return Err("Latitude and Longitude must be set together".into()),
        }
    } else { None };
    if !tags.is_empty() {
        // validates tag names / values before anything is written
        audio_meta::write_video_tags(path, &tags, make_backup)?;
    } else if make_backup { create_backup(path)?; }
    if let Some(l) = loc_change { set_location(path, l, false)?; }
    if created.is_some() || modified.is_some() { patch_dates(path, created, modified)?; }
    Ok(())
}

/// Removes tags and location, keeps the dates ("Remove all" for video).
pub fn clear_video(path: &Path, make_backup: bool) -> Result<(), String> {
    audio_meta::strip_video_tags(path, make_backup)?;
    set_location(path, None, false)
}

pub fn strip_gps(path: &Path, make_backup: bool) -> Result<(), String> { set_location(path, None, make_backup) }
