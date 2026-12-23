use crate::metadata::{create_backup, GpsCoordinates, MetadataField};
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

const PNG_SIG: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];

pub(super) fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// Read only up to `max_bytes` from a file so 100MB+ photos/RAWs never lag mobile RAM.
fn read_head(path: &Path, max_bytes: usize) -> Result<Vec<u8>, String> {
    let mut f = File::open(path).map_err(|e| format!("Could not open file: {e}"))?;
    let mut buf = vec![0u8; max_bytes];
    let n = f.read(&mut buf).map_err(|e| format!("Could not read header: {e}"))?;
    buf.truncate(n);
    Ok(buf)
}

pub fn read_png_metadata(path: &Path) -> Result<Vec<MetadataField>, String> {
    let data = read_head(path, 512 * 1024)?;
    if !data.starts_with(&PNG_SIG) {
        return Err("Not a valid PNG file".to_string());
    }

    let mut fields = Vec::new();
    let mut pos = 8usize;
    while pos + 12 <= data.len() {
        let len = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        let chunk_type = &data[pos + 4..pos + 8];
        let payload_start = pos + 8;
        let payload_end = payload_start.saturating_add(len);
        if payload_end + 4 > data.len() {
            break;
        }
        let payload = &data[payload_start..payload_end];

        if chunk_type == b"IHDR" && payload.len() >= 13 {
            let w = u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]);
            let h = u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]]);
            fields.push(MetadataField { key: "Dimensions".into(), value: format!("{w} x {h}"), category: "Image".into(), editable: false, ..Default::default() });
            fields.push(MetadataField { key: "Width".into(), value: format!("{w} pixels"), category: "Image".into(), editable: false, ..Default::default() });
            fields.push(MetadataField { key: "Height".into(), value: format!("{h} pixels"), category: "Image".into(), editable: false, ..Default::default() });
            fields.push(MetadataField { key: "Bit depth".into(), value: format!("{}", payload[8]), category: "Image".into(), editable: false, ..Default::default() });
        } else if chunk_type == b"tEXt" {
            if let Some(nul_idx) = payload.iter().position(|&b| b == 0) {
                let key = String::from_utf8_lossy(&payload[..nul_idx]).to_string();
                let val = String::from_utf8_lossy(&payload[nul_idx + 1..]).to_string();
                fields.push(MetadataField { key, value: val, category: "Description".into(), editable: true, ..Default::default() });
            }
        }

        if chunk_type == b"IEND" || chunk_type == b"IDAT" {
            break;
        }
        pos = payload_end + 4;
    }

    Ok(fields)
}

pub fn write_png_text_metadata(
    path: &Path,
    entries: &[(String, String)],
    make_backup: bool,
) -> Result<(), String> {
    let data = fs::read(path).map_err(|e| format!("Could not read PNG: {e}"))?;
    if !data.starts_with(&PNG_SIG) {
        return Err("Not a valid PNG file".to_string());
    }
    if make_backup {
        create_backup(path)?;
    }

    let mut out = Vec::with_capacity(data.len() + 512);
    out.extend_from_slice(&PNG_SIG);

    let mut pos = 8usize;
    let mut inserted = false;

    while pos + 12 <= data.len() {
        let len = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        let chunk_type = &data[pos + 4..pos + 8];
        let payload_start = pos + 8;
        let payload_end = payload_start.saturating_add(len);
        if payload_end + 4 > data.len() {
            return Err("PNG chunk structure is truncated".to_string());
        }

        if chunk_type != b"tEXt" {
            if chunk_type == b"IEND" && !inserted {
                for (k, v) in entries {
                    let key_clean = k.trim();
                    if key_clean.is_empty() { continue; }
                    let mut payload = Vec::new();
                    payload.extend_from_slice(key_clean.as_bytes());
                    payload.push(0);
                    payload.extend_from_slice(v.as_bytes());

                    let mut crc_input = Vec::with_capacity(4 + payload.len());
                    crc_input.extend_from_slice(b"tEXt");
                    crc_input.extend_from_slice(&payload);
                    let checksum = crc32(&crc_input);

                    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
                    out.extend_from_slice(&crc_input);
                    out.extend_from_slice(&checksum.to_be_bytes());
                }
                inserted = true;
            }
            out.extend_from_slice(&data[pos..payload_end + 4]);
        }

        if chunk_type == b"IEND" { break; }
        pos = payload_end + 4;
    }

    crate::metadata::write_atomic(path, out).map_err(|e| format!("Could not save PNG: {e}"))
}

// ---------- Full Windows-Properties EXIF / TIFF-RAW Parser ----------
pub(super) fn read_u16(buf: &[u8], off: usize, le: bool) -> Option<u16> {
    let b = buf.get(off..off + 2)?;
    Some(if le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) })
}

pub(super) fn read_u32(buf: &[u8], off: usize, le: bool) -> Option<u32> {
    let b = buf.get(off..off + 4)?;
    Some(if le { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } else { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) })
}

fn read_dim(b: &[u8], ty: u16, off: usize, le: bool) -> Option<u32> {
    if ty == 3 { read_u16(b, off, le).map(u32::from) } else { read_u32(b, off, le) }
}

fn read_rational(buf: &[u8], off: usize, le: bool) -> Option<(u32, u32)> {
    Some((read_u32(buf, off, le)?, read_u32(buf, off + 4, le)?))
}

fn read_srational(buf: &[u8], off: usize, le: bool) -> Option<(i32, i32)> {
    Some((read_u32(buf, off, le)? as i32, read_u32(buf, off + 4, le)? as i32))
}

fn type_unit_size(ty: u16) -> usize {
    match ty { 1 | 2 | 6 | 7 => 1, 3 | 8 => 2, 4 | 9 | 11 => 4, 5 | 10 | 12 => 8, _ => 1 }
}

pub(super) fn extract_raw<'a>(tiff: &'a [u8], ty: u16, count: u32, val_off: usize, le: bool) -> Option<&'a [u8]> {
    let total = (count as usize).saturating_mul(type_unit_size(ty));
    if total <= 4 {
        tiff.get(val_off..val_off + total)
    } else {
        let ptr = read_u32(tiff, val_off, le)? as usize;
        tiff.get(ptr..ptr + total)
    }
}

fn extract_ascii(tiff: &[u8], ty: u16, count: u32, val_off: usize, le: bool) -> Option<String> {
    let slice = extract_raw(tiff, ty, count, val_off, le)?;
    let s = String::from_utf8_lossy(slice).trim_end_matches('\0').trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

fn extract_xp_utf16(tiff: &[u8], ty: u16, count: u32, val_off: usize, le: bool) -> Option<String> {
    let slice = extract_raw(tiff, ty, count, val_off, le)?;
    let u16s: Vec<u16> = slice.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let s = String::from_utf16_lossy(&u16s).trim_end_matches('\0').trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

fn extract_rational_val(tiff: &[u8], val_off: usize, le: bool, signed: bool) -> Option<f64> {
    let ptr = read_u32(tiff, val_off, le)? as usize;
    if signed {
        let (n, d) = read_srational(tiff, ptr, le)?;
        if d == 0 { None } else { Some(n as f64 / d as f64) }
    } else {
        let (n, d) = read_rational(tiff, ptr, le)?;
        if d == 0 { None } else { Some(n as f64 / d as f64) }
    }
}

pub fn parse_exif_block(tiff: &[u8], fields: &mut Vec<MetadataField>) -> Option<GpsCoordinates> {
    if tiff.len() < 8 { return None; }
    let le = match &tiff[0..2] { b"II" => true, b"MM" => false, _ => return None };
    if read_u16(tiff, 2, le) != Some(42) { return None; }
    let ifd0_off = read_u32(tiff, 4, le)? as usize;
    let mut exif_ifd_off: Option<usize> = None;
    let mut gps_ifd_off: Option<usize> = None;

    let mut push = |key: &str, value: String, cat: &str| {
        fields.push(MetadataField { key: key.into(), value, category: cat.into(), editable: false, ..Default::default() });
    };

    if let Some(cnt) = read_u16(tiff, ifd0_off, le) {
        for i in 0..cnt as usize {
            let e = ifd0_off + 2 + i * 12;
            let (Some(tag), Some(ty), Some(count)) = (read_u16(tiff, e, le), read_u16(tiff, e + 2, le), read_u32(tiff, e + 4, le)) else { break };
            let vo = e + 8;
            match tag {
                0x0100 => if let Some(v) = read_dim(tiff, ty, vo, le) { push("Width", format!("{v} pixels"), "Image"); },
                0x0101 => if let Some(v) = read_dim(tiff, ty, vo, le) { push("Height", format!("{v} pixels"), "Image"); },
                0x0103 => if let Some(v) = read_u16(tiff, vo, le) { push("Compression", format!("{v}"), "Image"); },
                0x0106 => if let Some(v) = read_u16(tiff, vo, le) { push("Photometric interpretation", format!("{v}"), "Advanced photo"); },
                0x010E => if let Some(v) = extract_ascii(tiff, ty, count, vo, le) { push("Title", v, "Description"); },
                0x010F => if let Some(v) = extract_ascii(tiff, ty, count, vo, le) { push("Camera maker", v, "Camera"); },
                0x0110 => if let Some(v) = extract_ascii(tiff, ty, count, vo, le) { push("Camera model", v, "Camera"); },
                0x011A => if let Some(v) = extract_rational_val(tiff, vo, le, false) { push("Horizontal resolution", format!("{v:.0} dpi"), "Image"); },
                0x011B => if let Some(v) = extract_rational_val(tiff, vo, le, false) { push("Vertical resolution", format!("{v:.0} dpi"), "Image"); },
                0x0128 => if let Some(v) = read_u16(tiff, vo, le) { push("Resolution unit", format!("{v}"), "Image"); },
                0x0112 => if let Some(v) = read_u16(tiff, vo, le) {
                    let n = super::exif_write::ORIENT.iter().find(|(k, _)| *k == v).map(|(_, n)| n.to_string()).unwrap_or_else(|| format!("Unknown ({v})"));
                    push("Orientation", n, "Image");
                },
                0x4749 => if let Some(v) = read_u16(tiff, vo, le) { push("RatingPercent", format!("{v}"), "Description"); },
                0x0131 => if let Some(v) = extract_ascii(tiff, ty, count, vo, le) { push("Program name", v, "Origin"); },
                0x013B => if let Some(v) = extract_ascii(tiff, ty, count, vo, le) { push("Authors", v, "Origin"); },
                0x4746 => if let Some(v) = read_u16(tiff, vo, le) { push("Rating", format!("{v}"), "Description"); },
                0x8298 => if let Some(v) = extract_ascii(tiff, ty, count, vo, le) { push("Copyright", v, "Origin"); },
                0x9C9B => if let Some(v) = extract_xp_utf16(tiff, ty, count, vo, le) { push("Title", v, "Description"); },
                0x9C9C => if let Some(v) = extract_xp_utf16(tiff, ty, count, vo, le) { push("Comments", v, "Description"); },
                0x9C9D => if let Some(v) = extract_xp_utf16(tiff, ty, count, vo, le) { push("Authors", v, "Origin"); },
                0x9C9E => if let Some(v) = extract_xp_utf16(tiff, ty, count, vo, le) { push("Tags", v, "Description"); },
                0x9C9F => if let Some(v) = extract_xp_utf16(tiff, ty, count, vo, le) { push("Subject", v, "Description"); },
                0x8769 => exif_ifd_off = read_u32(tiff, vo, le).map(|x| x as usize),
                0x8825 => gps_ifd_off = read_u32(tiff, vo, le).map(|x| x as usize),
                _ => {}
            }
        }
    }

    if let Some(off) = exif_ifd_off {
        if let Some(cnt) = read_u16(tiff, off, le) {
            for i in 0..cnt as usize {
                let e = off + 2 + i * 12;
                let (Some(tag), Some(ty), Some(count)) = (read_u16(tiff, e, le), read_u16(tiff, e + 2, le), read_u32(tiff, e + 4, le)) else { break };
                let vo = e + 8;
                match tag {
                    0x829A => if let Some(ptr) = read_u32(tiff, vo, le) {
                        if let Some((n, d)) = read_rational(tiff, ptr as usize, le) {
                            let val = fmt_exposure(n, d);
                            push("Exposure time", val, "Camera");
                        }
                    },
                    0x829D => if let Some(v) = extract_rational_val(tiff, vo, le, false) { push("F-stop", format!("f/{v:.1}"), "Camera"); },
                    0x8822 => if let Some(v) = read_u16(tiff, vo, le) {
                        let s = match v { 1 => "Manual", 2 => "Normal", 3 => "Aperture priority", 4 => "Shutter priority", _ => "Unknown" };
                        push("Exposure program", s.into(), "Advanced photo");
                    },
                    0x8827 => if let Some(v) = read_u16(tiff, vo, le) { push("ISO speed", format!("ISO-{v}"), "Camera"); },
                    0x9000 => if let Some(slice) = extract_raw(tiff, ty, count, vo, le) { push("EXIF version", String::from_utf8_lossy(slice).to_string(), "Advanced photo"); },
                    0x9003 => if let Some(v) = extract_ascii(tiff, ty, count, vo, le) { push("Date taken", v, "Origin"); },
                    0x9004 => if let Some(v) = extract_ascii(tiff, ty, count, vo, le) { push("Date acquired", v, "Origin"); },
                    0x9102 => if let Some(v) = extract_rational_val(tiff, vo, le, false) { push("Compressed bits/pixel", format!("{v:.2}"), "Image"); },
                    0x9203 => if let Some(v) = extract_rational_val(tiff, vo, le, true) { push("Brightness", format!("{v:.1}"), "Advanced photo"); },
                    0x9204 => if let Some(v) = extract_rational_val(tiff, vo, le, true) { push("Exposure bias", format!("{v:+.1} step"), "Camera"); },
                    0x9205 => if let Some(v) = extract_rational_val(tiff, vo, le, false) { push("Max aperture", format!("{v:.1}"), "Camera"); },
                    0x9206 => if let Some(v) = extract_rational_val(tiff, vo, le, false) { push("Subject distance", format!("{v:.2} m"), "Camera"); },
                    0x9207 => if let Some(v) = read_u16(tiff, vo, le) {
                        let m = match v { 1 => "Average", 2 => "Center Weighted Average", 3 => "Spot", 5 => "Pattern", _ => "Other" };
                        push("Metering mode", m.into(), "Camera");
                    },
                    0x9208 => if let Some(v) = read_u16(tiff, vo, le) { push("Light source", format!("{v}"), "Advanced photo"); },
                    0x9209 => if let Some(v) = read_u16(tiff, vo, le) { push("Flash mode", (if (v & 1) != 0 { "Flash fired" } else { "No flash, compulsory" }).into(), "Camera"); },
                    0x920A => if let Some(v) = extract_rational_val(tiff, vo, le, false) { push("Focal length", format!("{v:.0} mm"), "Camera"); },
                    0xA001 => if let Some(v) = read_u16(tiff, vo, le) { push("Color representation", (if v == 1 { "sRGB" } else { "Uncalibrated" }).into(), "Image"); },
                    0xA20B => if let Some(v) = extract_rational_val(tiff, vo, le, false) { push("Flash energy", format!("{v:.1}"), "Camera"); },
                    0xA403 => if let Some(v) = read_u16(tiff, vo, le) { push("White balance", (if v == 0 { "Auto" } else { "Manual" }).into(), "Advanced photo"); },
                    0xA404 => if let Some(v) = extract_rational_val(tiff, vo, le, false) { push("Digital zoom", format!("{v:.1}"), "Advanced photo"); },
                    0xA405 => if let Some(v) = read_u16(tiff, vo, le) { push("35mm focal length", format!("{v}"), "Camera"); },
                    0xA408 => if let Some(v) = read_u16(tiff, vo, le) { push("Contrast", (match v { 0 => "Normal", 1 => "Soft", 2 => "Hard", _ => "Other" }).into(), "Advanced photo"); },
                    0xA409 => if let Some(v) = read_u16(tiff, vo, le) { push("Saturation", (match v { 0 => "Normal", 1 => "Low", 2 => "High", _ => "Other" }).into(), "Advanced photo"); },
                    0xA40A => if let Some(v) = read_u16(tiff, vo, le) { push("Sharpness", (match v { 0 => "Normal", 1 => "Soft", 2 => "Hard", _ => "Other" }).into(), "Advanced photo"); },
                    0xA431 => if let Some(v) = extract_ascii(tiff, ty, count, vo, le) { push("Camera serial number", v, "Advanced photo"); },
                    0xA433 => if let Some(v) = extract_ascii(tiff, ty, count, vo, le) { push("Lens maker", v, "Advanced photo"); },
                    0xA434 => if let Some(v) = extract_ascii(tiff, ty, count, vo, le) { push("Lens model", v, "Advanced photo"); },
                    _ => {}
                }
            }
        }
    }

    let (mut lat_ref, mut lon_ref) = ("N".to_string(), "E".to_string());
    let (mut lat_dms, mut lon_dms) = (None, None);
    let (mut alt, mut alt_ref) = (None, 0u8);

    if let Some(off) = gps_ifd_off {
        if let Some(cnt) = read_u16(tiff, off, le) {
            for i in 0..cnt as usize {
                let e = off + 2 + i * 12;
                let (Some(tag), Some(ty), Some(count)) = (read_u16(tiff, e, le), read_u16(tiff, e + 2, le), read_u32(tiff, e + 4, le)) else { break };
                let vo = e + 8;
                match tag {
                    1 => if let Some(v) = extract_ascii(tiff, ty, count, vo, le) { lat_ref = v; },
                    2 if count >= 3 => if let Some(ptr) = read_u32(tiff, vo, le) {
                        let p = ptr as usize;
                        if let (Some((d1, d2)), Some((m1, m2)), Some((s1, s2))) = (read_rational(tiff, p, le), read_rational(tiff, p + 8, le), read_rational(tiff, p + 16, le)) {
                            if d2 > 0 && m2 > 0 && s2 > 0 { lat_dms = Some([d1 as f64 / d2 as f64, m1 as f64 / m2 as f64, s1 as f64 / s2 as f64]); }
                        }
                    },
                    3 => if let Some(v) = extract_ascii(tiff, ty, count, vo, le) { lon_ref = v; },
                    4 if count >= 3 => if let Some(ptr) = read_u32(tiff, vo, le) {
                        let p = ptr as usize;
                        if let (Some((d1, d2)), Some((m1, m2)), Some((s1, s2))) = (read_rational(tiff, p, le), read_rational(tiff, p + 8, le), read_rational(tiff, p + 16, le)) {
                            if d2 > 0 && m2 > 0 && s2 > 0 { lon_dms = Some([d1 as f64 / d2 as f64, m1 as f64 / m2 as f64, s1 as f64 / s2 as f64]); }
                        }
                    },
                    5 => alt_ref = tiff.get(vo).copied().unwrap_or(0),
                    6 => alt = extract_rational_val(tiff, vo, le, false),
                    _ => {}
                }
            }
        }
    }

    if let (Some(ld), Some(lnd)) = (lat_dms, lon_dms) {
        let mut lat = ld[0] + ld[1] / 60.0 + ld[2] / 3600.0;
        let mut lon = lnd[0] + lnd[1] / 60.0 + lnd[2] / 3600.0;
        if lat_ref.eq_ignore_ascii_case("S") { lat = -lat; }
        if lon_ref.eq_ignore_ascii_case("W") { lon = -lon; }
        let signed_alt = alt.map(|a| if alt_ref == 1 { -a } else { a });
        push("Latitude", format!("{lat:.6}"), "GPS");
        push("Longitude", format!("{lon:.6}"), "GPS");
        if let Some(a) = signed_alt { push("Altitude", format!("{a:.1} m"), "GPS"); }
        return Some(GpsCoordinates { lat, lon, altitude: signed_alt, label: format!("{lat:.6}, {lon:.6}") });
    }
    None
}

pub fn read_tiff_raw_metadata(path: &Path) -> Result<(Vec<MetadataField>, Option<GpsCoordinates>), String> {
    // Only read first 512KB of RAW/TIFF header so 50-100MB RAW files are instant on Android
    let data = read_head(path, 512 * 1024)?;
    let mut fields = Vec::new();
    let gps = parse_exif_block(&data, &mut fields);
    Ok((fields, gps))
}

pub fn read_jpeg_metadata(path: &Path) -> Result<(Vec<MetadataField>, Option<GpsCoordinates>, Vec<String>), String> {
    // Only read first 512KB for EXIF/SOF0/COM segments (avoid loading 108MP image scan data into RAM)
    let data = read_head(path, 512 * 1024)?;
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return Err("Not a valid JPEG file".to_string());
    }

    let mut fields = Vec::new();
    let mut notes = Vec::new();
    let mut gps = None;
    let mut pos = 2usize;

    while pos + 2 <= data.len() {
        if data[pos] != 0xFF { break; }
        let marker = data[pos + 1];
        pos += 2;
        if marker == 0xD9 || marker == 0xDA { break; }
        if marker == 0x00 || (0xD0..=0xD7).contains(&marker) { continue; }
        if pos + 2 > data.len() { break; }
        let seg_len = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
        if seg_len < 2 || pos + seg_len > data.len() { break; }
        let payload = &data[pos + 2..pos + seg_len];

        if marker == 0xFE {
            let comment = String::from_utf8_lossy(payload).to_string();
            fields.push(MetadataField { key: "Comments".into(), value: comment, category: "Description".into(), editable: true, ..Default::default() });
        } else if marker == 0xE1 && payload.starts_with(b"Exif\0\0") {
            if let Some(parsed_gps) = parse_exif_block(&payload[6..], &mut fields) {
                gps = Some(parsed_gps);
            }
        } else if marker == 0xC0 || marker == 0xC2 {
            if payload.len() >= 5 {
                let h = u16::from_be_bytes([payload[1], payload[2]]);
                let w = u16::from_be_bytes([payload[3], payload[4]]);
                fields.push(MetadataField { key: "Dimensions".into(), value: format!("{w} x {h}"), category: "Image".into(), editable: false, ..Default::default() });
                fields.push(MetadataField { key: "Width".into(), value: format!("{w} pixels"), category: "Image".into(), editable: false, ..Default::default() });
                fields.push(MetadataField { key: "Height".into(), value: format!("{h} pixels"), category: "Image".into(), editable: false, ..Default::default() });
                fields.push(MetadataField { key: "Bit depth".into(), value: format!("{}", payload[0] as u16 * payload[5] as u16), category: "Image".into(), editable: false, ..Default::default() });
            }
        }
        pos += seg_len;
    }

    if !fields.iter().any(|f| f.key == "Comments") {
        fields.push(MetadataField { key: "Comments".into(), value: String::new(), category: "Description".into(), editable: true, ..Default::default() });
    }
    super::exif_write::finalize_fields(&mut fields);
    if gps.is_some() {
        notes.push("GPS coordinates found.".to_string());
    }

    Ok((fields, gps, notes))
}

pub fn update_jpeg_comment_or_strip(
    path: &Path,
    new_comment: Option<&str>,
    strip_app_metadata: bool,
    make_backup: bool,
) -> Result<(), String> {
    let data = fs::read(path).map_err(|e| format!("Could not read JPEG: {e}"))?;
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return Err("Not a valid JPEG file".to_string());
    }
    if make_backup { create_backup(path)?; }

    let mut out = Vec::with_capacity(data.len());
    out.extend_from_slice(&[0xFF, 0xD8]);
    let mut pos = 2usize;
    let mut comment_written = false;

    while pos + 2 <= data.len() {
        if data[pos] != 0xFF { out.extend_from_slice(&data[pos..]); break; }
        let marker = data[pos + 1];
        if marker == 0xDA || marker == 0xD9 {
            if !comment_written {
                if let Some(c) = new_comment {
                    if !c.is_empty() {
                        let bytes = c.as_bytes();
                        let len = (bytes.len() + 2) as u16;
                        out.extend_from_slice(&[0xFF, 0xFE]);
                        out.extend_from_slice(&len.to_be_bytes());
                        out.extend_from_slice(bytes);
                    }
                }
                comment_written = true;
            }
            out.extend_from_slice(&data[pos..]);
            break;
        }
        if pos + 4 > data.len() { out.extend_from_slice(&data[pos..]); break; }
        let seg_len = u16::from_be_bytes([data[pos + 2], data[pos + 3]]) as usize;
        let seg_end = (pos + 2).saturating_add(seg_len);
        if seg_len < 2 || seg_end > data.len() { out.extend_from_slice(&data[pos..]); break; }

        let is_app_meta = (0xE1..=0xEF).contains(&marker);
        let is_comment = marker == 0xFE;
        if !((strip_app_metadata && is_app_meta) || (new_comment.is_some() && is_comment)) {
            out.extend_from_slice(&data[pos..seg_end]);
        }
        pos = seg_end;
    }

    crate::metadata::write_atomic(path, out).map_err(|e| format!("Could not save JPEG: {e}"))
}

/// Human-friendly shutter speed: 400/100000 -> "1/250 sec.", 5/10 -> "1/2 sec.", 3/2 -> "1.5 sec.".
fn fmt_exposure(n: u32, d: u32) -> String {
    if n == 0 || d == 0 { return "0 sec.".into(); }
    let (mut a, mut b) = (n, d);
    while b != 0 { (a, b) = (b, a % b); }
    let (rn, rd) = (n / a, d / a);
    if rn == 1 { return format!("1/{rd} sec."); }
    let v = n as f64 / d as f64;
    let inv = 1.0 / v;
    if v < 1.0 && inv >= 2.0 && (inv - inv.round()).abs() / inv < 0.02 { return format!("1/{} sec.", inv.round() as u32); }
    let s = format!("{v:.2}");
    format!("{} sec.", s.trim_end_matches('0').trim_end_matches('.'))
}

#[cfg(test)]
pub fn fmt_exposure_for_test(n: u32, d: u32) -> String { fmt_exposure(n, d) }

/// Fields for formats that carry a standalone EXIF block and/or an XMP packet (PNG, WebP, HEIF, JXL).
/// XMP only fills values EXIF left empty.
pub(super) fn exif_xmp_fields(exif: Option<&[u8]>, xmp: Option<&str>) -> (Vec<MetadataField>, Option<GpsCoordinates>) {
    let mut fields = Vec::new();
    let exif = exif.map(|e| e.strip_prefix(b"Exif\0\0").unwrap_or(e));
    let gps = exif.and_then(|e| parse_exif_block(e, &mut fields));
    super::exif_write::finalize_fields(&mut fields);
    if let Some(x) = xmp {
        for (k, v) in super::xmp::read(x) {
            if let Some(f) = fields.iter_mut().find(|f| f.key == k && f.value.is_empty()) { f.value = v; }
        }
    }
    (fields, gps)
}
