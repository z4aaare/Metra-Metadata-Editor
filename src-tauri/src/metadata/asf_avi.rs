//! Read-only metadata for WMA / WMV / ASF and AVI. Writing these safely is out of scope for 0.5.0, so the UI marks them read-only.
use super::MetadataField;
use chrono::DateTime;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

pub const ASF_HEADER: [u8; 16] = [0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11, 0xA6, 0xD9, 0x00, 0xAA, 0x00, 0x62, 0xCE, 0x6C];
const G_CONTENT: [u8; 16] = [0x33, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11, 0xA6, 0xD9, 0x00, 0xAA, 0x00, 0x62, 0xCE, 0x6C];
const G_EXT: [u8; 16] = [0x40, 0xA4, 0xD0, 0xD2, 0x07, 0xE3, 0xD2, 0x11, 0x97, 0xF0, 0x00, 0xA0, 0xC9, 0x5E, 0xA8, 0x50];
const G_FILEPROPS: [u8; 16] = [0xA1, 0xDC, 0xAB, 0x8C, 0x47, 0xA9, 0xCF, 0x11, 0x8E, 0xE4, 0x00, 0xC0, 0x0C, 0x20, 0x53, 0x65];
const MAX_HEADER: u64 = 8 * 1024 * 1024;

fn field(key: &str, value: String, cat: &str) -> MetadataField {
    MetadataField { key: key.into(), value, category: cat.into(), editable: false, ..Default::default() }
}

fn u16le(b: &[u8], p: usize) -> Option<usize> { Some(u16::from_le_bytes(b.get(p..p + 2)?.try_into().ok()?) as usize) }
fn u64le(b: &[u8], p: usize) -> Option<u64> { Some(u64::from_le_bytes(b.get(p..p + 8)?.try_into().ok()?)) }

fn utf16(b: &[u8]) -> String {
    let u: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&u).trim_end_matches('\0').trim().to_string()
}

fn asf_key(k: &str, video: bool) -> (&'static str, &'static str) {
    match k {
        "WM/AlbumTitle" => ("Album", "Song"), "WM/AlbumArtist" => ("Album artist", "Song"), "WM/Genre" => ("Genre", "Song"),
        "WM/Year" => ("Year", "Song"), "WM/TrackNumber" => ("Track", "Song"), "WM/PartOfSet" => ("Disc", "Song"),
        "WM/Composer" => ("Composer", "More"), "WM/Conductor" => ("Conductor", "More"), "WM/Mood" => ("Mood", "More"),
        "WM/Lyrics" => ("Lyrics", "More"), "WM/Publisher" => ("Publisher", "More"), "WM/BeatsPerMinute" => ("BPM", "More"),
        "WM/ISRC" => ("ISRC", "More"), "WM/EncodedBy" => ("Encoded by", "More"), "WM/SubTitle" => ("Subtitle", "More"),
        "WM/ContentGroupDescription" => ("Grouping", "More"), "WM/OriginalArtist" => ("Original artist", "More"),
        "WM/ToolName" => (if video { "Program name" } else { "Encoded by" }, "More"),
        _ => ("", ""),
    }
}

/// Fields of a WMA / WMV / ASF file (content description, extended attributes, duration, creation date).
pub fn read_asf(path: &Path, video: bool) -> Result<(Vec<MetadataField>, Vec<String>), String> {
    let mut f = File::open(path).map_err(|e| format!("Could not open file: {e}"))?;
    let mut h = [0u8; 30];
    f.read_exact(&mut h).map_err(|e| format!("Could not read ASF header: {e}"))?;
    if h[..16] != ASF_HEADER { return Err("Not an ASF file".into()); }
    let size = u64le(&h, 16).ok_or("Bad header")?.min(MAX_HEADER);
    let mut body = vec![0u8; size.saturating_sub(30) as usize];
    let n = f.read(&mut body).map_err(|e| format!("Could not read ASF header: {e}"))?;
    body.truncate(n);
    let (mut fields, mut pos) = (Vec::new(), 0usize);
    let mut notes = Vec::new();
    while pos + 24 <= body.len() {
        let guid = &body[pos..pos + 16];
        let osz = u64le(&body, pos + 16).unwrap_or(0) as usize;
        if osz < 24 || pos + osz > body.len() { break; }
        let p = &body[pos + 24..pos + osz];
        if guid == G_CONTENT && p.len() >= 10 {
            let lens: Vec<usize> = (0..5).filter_map(|i| u16le(p, i * 2)).collect();
            let (mut at, names) = (10usize, [(if video { "Authors" } else { "Artist" }, 1), ("Title", 0), ("Copyright", 2), (if video { "Comments" } else { "Comment" }, 3), ("Rating", 4)]);
            let mut vals = Vec::new();
            for l in &lens { vals.push(p.get(at..at + l).map(utf16).unwrap_or_default()); at += l; }
            for (key, i) in [("Title", 0), (names[0].0, 1), ("Copyright", 2), (names[3].0, 3)] {
                if let Some(v) = vals.get(i).filter(|v| !v.is_empty()) { fields.push(field(key, v.clone(), if i == 0 || i == 3 { "Description" } else { "Origin" })); }
            }
        } else if guid == G_EXT && p.len() >= 2 {
            let count = u16le(p, 0).unwrap_or(0);
            let mut at = 2usize;
            for _ in 0..count {
                let Some(nl) = u16le(p, at) else { break };
                let Some(name) = p.get(at + 2..at + 2 + nl).map(utf16) else { break };
                at += 2 + nl;
                let (Some(ty), Some(vl)) = (u16le(p, at), u16le(p, at + 2)) else { break };
                let Some(raw) = p.get(at + 4..at + 4 + vl) else { break };
                at += 4 + vl;
                let value = match ty {
                    0 => utf16(raw),
                    2 | 3 | 5 => { let mut b = [0u8; 8]; b[..raw.len().min(8)].copy_from_slice(&raw[..raw.len().min(8)]); u64::from_le_bytes(b).to_string() }
                    4 => u64le(raw, 0).map(|v| v.to_string()).unwrap_or_default(),
                    _ => format!("(binary, {} bytes)", raw.len()),
                };
                if value.is_empty() { continue; }
                let (key, cat) = asf_key(&name, video);
                if key.is_empty() { fields.push(field(&name, value, "Other attributes")); } else { fields.push(field(key, value, cat)); }
            }
        } else if guid == G_FILEPROPS && p.len() >= 64 {
            let created = u64le(p, 24).unwrap_or(0);
            let play = u64le(p, 40).unwrap_or(0);
            let preroll = u64le(p, 56).unwrap_or(0);
            let secs = (play / 10_000_000).saturating_sub(preroll / 1000);
            if secs > 0 { fields.push(field("Duration", format!("{}:{:02}", secs / 60, secs % 60), "Video")); }
            let unix = (created / 10_000_000) as i64 - 11_644_473_600;
            if created > 0 && unix > 0 {
                if let Some(d) = DateTime::from_timestamp(unix, 0) { fields.push(field("Media created", d.format("%Y:%m:%d %H:%M:%S").to_string(), "Origin")); }
            }
        }
        pos += osz;
    }
    if fields.is_empty() { notes.push("No metadata found in this ASF file.".to_string()); }
    Ok((fields, notes))
}

fn info_key(id: &[u8]) -> Option<&'static str> {
    Some(match id {
        b"INAM" => "Title", b"IART" => "Authors", b"ICMT" => "Comments", b"ICOP" => "Copyright", b"ICRD" => "Media created",
        b"IGNR" => "Genre", b"ISFT" => "Program name", b"ISBJ" => "Subject", b"IKEY" => "Tags", b"IENG" => "Engineer",
        b"ITCH" => "Technician", b"ISRC" => "Source", b"IPRD" => "Product", b"ILNG" => "Language",
        _ => return None,
    })
}

/// Fields of an AVI file (RIFF INFO list and main header).
pub fn read_avi(path: &Path) -> Result<(Vec<MetadataField>, Vec<String>), String> {
    let mut f = File::open(path).map_err(|e| format!("Could not open file: {e}"))?;
    let len = f.metadata().map_err(|e| e.to_string())?.len();
    let mut h = [0u8; 12];
    f.read_exact(&mut h).map_err(|e| format!("Could not read AVI header: {e}"))?;
    if &h[..4] != b"RIFF" || &h[8..12] != b"AVI " { return Err("Not an AVI file".into()); }
    let (mut fields, mut pos) = (Vec::new(), 12u64);
    while pos + 8 <= len {
        let mut ch = [0u8; 12];
        f.seek(SeekFrom::Start(pos)).map_err(|e| e.to_string())?;
        if f.read(&mut ch).map_err(|e| e.to_string())? < 8 { break; }
        let size = u32::from_le_bytes(ch[4..8].try_into().unwrap()) as u64;
        let is_list = &ch[..4] == b"LIST";
        if is_list && (&ch[8..12] == b"INFO" || &ch[8..12] == b"hdrl") && size <= MAX_HEADER && size >= 4 {
            let mut data = vec![0u8; (size - 4) as usize];
            f.read_exact(&mut data).map_err(|e| format!("Could not read AVI list: {e}"))?;
            if &ch[8..12] == b"INFO" { parse_info(&data, &mut fields); } else { parse_hdrl(&data, &mut fields); }
        }
        pos += 8 + size + (size & 1);
    }
    let notes = if fields.is_empty() { vec!["No metadata found in this AVI file.".to_string()] } else { Vec::new() };
    Ok((fields, notes))
}

fn parse_info(d: &[u8], out: &mut Vec<MetadataField>) {
    let mut p = 0usize;
    while p + 8 <= d.len() {
        let sz = u32::from_le_bytes(d[p + 4..p + 8].try_into().unwrap()) as usize;
        let Some(v) = d.get(p + 8..p + 8 + sz) else { break };
        if let Some(k) = info_key(&d[p..p + 4]) {
            let s = String::from_utf8_lossy(v).trim_end_matches('\0').trim().to_string();
            if !s.is_empty() { out.push(field(k, s, if matches!(k, "Title" | "Comments" | "Subject") { "Description" } else { "Origin" })); }
        }
        p += 8 + sz + (sz & 1);
    }
}

fn parse_hdrl(d: &[u8], out: &mut Vec<MetadataField>) {
    let mut p = 0usize;
    while p + 8 <= d.len() {
        let sz = u32::from_le_bytes(d[p + 4..p + 8].try_into().unwrap()) as usize;
        if &d[p..p + 4] == b"avih" && sz >= 40 {
            if let Some(a) = d.get(p + 8..p + 8 + sz) {
                let g = |o: usize| u32::from_le_bytes(a[o..o + 4].try_into().unwrap()) as u64;
                let (us, frames, w, h) = (g(0), g(16), g(32), g(36));
                if us > 0 && frames > 0 { let s = frames * us / 1_000_000; out.push(field("Duration", format!("{}:{:02}", s / 60, s % 60), "Video")); }
                if w > 0 && h > 0 { out.push(field("Dimensions", format!("{w} × {h}"), "Video")); }
            }
            return;
        }
        p += 8 + sz + (sz & 1);
    }
}
