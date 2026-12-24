//! One entry point per operation, dispatching on the detected format, so callers (Tauri commands, batch, tests)
//! never branch on formats themselves.
use super::exif_write::{norm_tags, write_jpeg_exif};
use super::image_meta::update_jpeg_comment_or_strip;
use super::{audio_meta, detect_magic, doc_meta, inspect_file, isobmff, png, tiff, video_meta, webp, xmp};
use serde::Serialize;
use std::fs::File;
use std::io::Read;
use std::path::Path;

pub fn detect_format(path: &Path) -> Result<String, String> {
    let mut f = File::open(path).map_err(|e| format!("Could not open file: {e}"))?;
    let mut h = [0u8; 64];
    let n = f.read(&mut h).map_err(|e| format!("Could not read header: {e}"))?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let fmt = detect_magic(&h[..n], ext).0;
    if fmt == "ZIP Archive" {
        if let Some((doc, _)) = doc_meta::sniff_zip(path) { return Ok(doc.to_string()); }
    }
    Ok(fmt.to_string())
}

pub fn is_tiff_family(fmt: &str) -> bool {
    fmt == "TIFF / RAW Image" || (fmt.starts_with("RAW (") && !fmt.contains("CR3") && !fmt.contains("RAF"))
}
/// Audio formats whose tags can be written (lofty).
pub fn is_audio_fmt(fmt: &str) -> bool {
    matches!(fmt, "MP3 Audio" | "M4A Audio" | "FLAC Audio" | "Ogg Vorbis Audio" | "Opus Audio" | "WAV Audio" | "AIFF Audio" | "AAC Audio")
}
/// MP4 family video: tags, dates and GPS can be written.
pub fn is_mp4_video(fmt: &str) -> bool { matches!(fmt, "MP4 Video" | "M4V Video" | "QuickTime Video" | "3GP Video") }
/// Read-only legacy media.
pub fn is_legacy_media(fmt: &str) -> bool { matches!(fmt, "WMA Audio" | "WMV Video" | "ASF Media" | "AVI Video") }

/// `image`, `audio`, `video`, `document` or `other`. Presets are grouped by this (`document`: PDF and office files).
pub fn media_kind(fmt: &str) -> &'static str {
    if fmt == "WMA Audio" || is_audio_fmt(fmt) || fmt == "OGG Container" { "audio" }
    else if is_mp4_video(fmt) || is_legacy_media(fmt) || fmt == "MKV / WebM Video" { "video" }
    else if fmt.ends_with("Image") || fmt.starts_with("RAW (") { "image" }
    else if doc_meta::is_document(fmt) { "document" }
    else { "other" }
}

pub fn can_write(fmt: &str) -> bool { matches!(fmt, "JPEG Image" | "PNG Image" | "WebP Image" | "HEIC Image") || is_tiff_family(fmt) || is_audio_fmt(fmt) || is_mp4_video(fmt) || doc_meta::is_document(fmt) }
pub fn can_clear(fmt: &str) -> bool { matches!(fmt, "JPEG Image" | "PNG Image" | "WebP Image" | "HEIC Image") || is_audio_fmt(fmt) || is_mp4_video(fmt) || doc_meta::is_document(fmt) }
/// "Remove location" works for images and MP4 video; audio has no location.
pub fn can_strip_gps(fmt: &str) -> bool { can_write(fmt) && !is_audio_fmt(fmt) && !doc_meta::is_document(fmt) }

/// Applies `(field, value)` edits (empty value = remove). Unknown or invalid values are rejected before anything is written.
pub fn save_metadata(path: &Path, edits: &[(String, String)], make_backup: bool) -> Result<(), String> {
    let fmt = detect_format(path)?;
    match fmt.as_str() {
        "JPEG Image" => {
            let mut backup = make_backup;
            if !edits.is_empty() { write_jpeg_exif(path, edits, backup)?; backup = false; }
            if let Some((_, c)) = edits.iter().find(|(k, _)| k == "Comments") {
                update_jpeg_comment_or_strip(path, Some(c), false, backup)?;
            }
            Ok(())
        }
        "PNG Image" => png::write_png_edits(path, edits, make_backup),
        "WebP Image" => webp::write_webp_edits(path, edits, make_backup),
        "HEIC Image" => isobmff::write_heif(path, Some(edits), make_backup),
        f if is_tiff_family(f) => tiff::write_tiff_edits(path, edits, make_backup),
        f if is_audio_fmt(f) => audio_meta::write_audio_tags(path, edits, None, false, make_backup),
        f if is_mp4_video(f) => video_meta::write_video(path, edits, make_backup),
        f if doc_meta::is_document(f) => doc_meta::write(path, f, edits, make_backup),
        f => Err(format!("Metadata of {f} is read-only in this version")),
    }
}

/// Removes location data only (EXIF GPS IFD and XMP `exif:GPS*`); everything else is kept.
pub fn strip_gps(path: &Path, make_backup: bool) -> Result<(), String> {
    save_metadata(path, &[("GPS".to_string(), String::new())], make_backup)
}

pub fn clear_all(path: &Path, make_backup: bool) -> Result<(), String> {
    match detect_format(path)?.as_str() {
        "JPEG Image" => update_jpeg_comment_or_strip(path, Some(""), true, make_backup),
        "PNG Image" => png::strip_png_all(path, make_backup),
        "WebP Image" => webp::strip_webp_all(path, make_backup),
        "HEIC Image" => isobmff::write_heif(path, None, make_backup),
        f if is_audio_fmt(f) => audio_meta::strip_audio_tags(path, make_backup),
        f if is_mp4_video(f) => video_meta::clear_video(path, make_backup),
        f if doc_meta::is_document(f) => doc_meta::strip(path, f, make_backup),
        f => Err(format!("Removing all metadata is not supported for {f}")),
    }
}

#[derive(Debug, Serialize)]
pub struct BatchResult { pub path: String, pub name: String, pub format: String, pub ok: bool, pub message: String }

/// Applies common fields to one file. Empty values are skipped (a batch never blanks a field),
/// and Tags are merged with the file's existing tags instead of replacing them.
pub fn batch_apply_one(path: &Path, edits: &[(String, String)]) -> Result<String, String> {
    let info = inspect_file(&path.to_string_lossy())?;
    let fmt = info.properties.detected_format.clone();
    let edits: Vec<(String, String)> = edits.iter().filter(|(_, v)| !v.trim().is_empty()).cloned().collect();
    if edits.is_empty() { return Err("Nothing to apply".into()); }
    if is_audio_fmt(&fmt) {
        let mut mapped = Vec::new();
        let mut skipped = Vec::new();
        for (k, v) in &edits {
            match k.as_str() {
                "Authors" => mapped.push(("Artist".to_string(), v.clone())),
                "Title" | "Copyright" => mapped.push((k.clone(), v.clone())),
                "Comments" => mapped.push(("Comment".to_string(), v.clone())),
                "Program name" => mapped.push(("Encoded by".to_string(), v.clone())),
                "Tags" => {
                    let old = info.fields.iter().find(|f| f.key == "Tags").map(|f| f.value.clone()).unwrap_or_default();
                    mapped.push((k.clone(), norm_tags(&format!("{old};{v}"))));
                }
                other => skipped.push(other.to_string()),
            }
        }
        if mapped.is_empty() { return Err("This audio format can't store these fields".into()); }
        audio_meta::write_audio_tags(path, &mapped, None, false, false)?;
        return Ok(if skipped.is_empty() { String::new() } else { format!("Skipped: {}", skipped.join(", ")) });
    }
    if is_mp4_video(&fmt) {
        let (ok, skipped): (Vec<_>, Vec<_>) = edits.into_iter().partition(|(k, _)| matches!(k.as_str(), "Title" | "Subject" | "Comments" | "Authors" | "Copyright" | "Genre" | "Year" | "Program name"));
        if ok.is_empty() { return Err("This video format can't store these fields".into()); }
        video_meta::write_video(path, &ok, false)?;
        return Ok(if skipped.is_empty() { String::new() } else { format!("Skipped: {}", skipped.into_iter().map(|s| s.0).collect::<Vec<_>>().join(", ")) });
    }
    if doc_meta::is_document(&fmt) {
        let ok: Vec<(String, String)> = edits.iter()
            .filter(|(k, _)| info.fields.iter().any(|f| f.editable && &f.key == k))
            .map(|(k, v)| {
                if k != "Tags" { return (k.clone(), v.clone()); }
                let old = info.fields.iter().find(|f| f.key == "Tags").map(|f| f.value.clone()).unwrap_or_default();
                (k.clone(), norm_tags(&format!("{old};{v}")))
            })
            .collect();
        if ok.is_empty() { return Err("This document can't store these fields".into()); }
        doc_meta::write(path, &fmt, &ok, false)?;
        let skipped: Vec<&str> = edits.iter().filter(|(k, _)| !ok.iter().any(|o| &o.0 == k)).map(|e| e.0.as_str()).collect();
        return Ok(if skipped.is_empty() { String::new() } else { format!("Skipped: {}", skipped.join(", ")) });
    }
    if !can_write(&fmt) { return Err(format!("{fmt} is read-only")); }
    let mut out = Vec::new();
    for (k, v) in edits {
        if k == "Tags" {
            let old = info.fields.iter().find(|f| f.key == "Tags").map(|f| f.value.clone()).unwrap_or_default();
            out.push((k, norm_tags(&format!("{old};{v}"))));
        } else {
            out.push((k, v));
        }
    }
    save_metadata(path, &out, false)?;
    Ok(String::new())
}

/// 0.6.0 "Keep when cleaning": field keys protected by each keep group (GPS is handled through `info.gps`).
pub fn keep_keys(groups: &[String]) -> Vec<&'static str> {
    let mut v: Vec<&'static str> = Vec::new();
    for g in groups {
        let k: &[&'static str] = match g.as_str() {
            "gps" => &["Latitude", "Longitude", "Altitude"],
            "serial" => &["Camera serial number"],
            "date" => &["Date taken", "Date acquired", "Media created", "Year", "Date created", "Date modified"],
            "camera" => &["Camera maker", "Camera model", "Lens maker", "Lens model", "F-stop", "Exposure time", "ISO speed", "Exposure bias", "Focal length", "35mm focal length", "Max aperture"],
            "copyright" => &["Copyright", "Authors", "Artist"],
            "rating" => &["Rating", "RatingPercent", "Tags"],
            _ => &[],
        };
        v.extend_from_slice(k);
    }
    v
}

/// Removes all metadata except the kept groups: the kept values are read first, everything is stripped, then the
/// kept values are written back. Returns a note (empty when everything kept survived) naming what could not be restored.
pub fn clear_keep(path: &Path, keep: &[String]) -> Result<String, String> {
    let wanted = keep_keys(keep);
    if wanted.is_empty() { clear_all(path, false)?; return Ok(String::new()); }
    let fmt = detect_format(path)?;
    if !can_clear(&fmt) { return Err(format!("Removing all metadata is not supported for {fmt}")); }
    let info = inspect_file(&path.to_string_lossy())?;
    let is_gps = |k: &str| matches!(k, "Latitude" | "Longitude" | "Altitude");
    let mut saved: Vec<(String, String)> = info.fields.iter()
        .filter(|f| f.editable && !f.value.trim().is_empty() && wanted.contains(&f.key.as_str()) && !is_gps(&f.key))
        .map(|f| (f.key.clone(), f.value.clone()))
        .collect();
    if wanted.contains(&"Latitude") {
        if let Some(g) = &info.gps {
            saved.push(("Latitude".into(), format!("{:.6}", g.lat)));
            saved.push(("Longitude".into(), format!("{:.6}", g.lon)));
            if let Some(a) = g.altitude { saved.push(("Altitude".into(), format!("{a:.2}"))); }
        }
    }
    clear_all(path, false)?;
    if saved.is_empty() || save_metadata(path, &saved, false).is_ok() { return Ok(String::new()); }
    // One bad value must not drop the rest: retry field by field and report what was lost.
    let lost: Vec<String> = saved.iter()
        .filter(|kv| save_metadata(path, std::slice::from_ref(kv), false).is_err())
        .map(|kv| kv.0.clone())
        .collect();
    Ok(if lost.is_empty() { String::new() } else { format!("Could not keep: {}", lost.join(", ")) })
}

/// Device-identifying fields that "Safe to Share" never writes back.
const UNSAFE_TO_SHARE: [&str; 10] = ["Latitude", "Longitude", "Altitude", "Camera maker", "Camera model", "Lens maker", "Lens model", "Camera serial number", "Program name", "Date acquired"];

pub fn can_safe_share(fmt: &str) -> bool { matches!(fmt, "JPEG Image" | "PNG Image" | "WebP Image" | "HEIC Image") }

/// "Safe to Share": drop every metadata block (so MakerNote, lens serial and XMP copies go too), then write back
/// the ordinary fields. `Date taken` must survive; the file is left unchanged if anything fails.
pub fn safe_share(path: &Path) -> Result<(), String> {
    let fmt = detect_format(path)?;
    if !can_safe_share(&fmt) { return Err(format!("Safe to Share is not supported for {fmt}")); }
    let original = std::fs::read(path).map_err(|e| format!("Could not read file: {e}"))?;
    let info = inspect_file(&path.to_string_lossy())?;
    let keep: Vec<(String, String)> = info.fields.iter()
        .filter(|f| f.editable && !f.custom && !f.value.trim().is_empty() && !UNSAFE_TO_SHARE.contains(&f.key.as_str()))
        .map(|f| (f.key.clone(), f.value.clone()))
        .collect();
    let run = || -> Result<(), String> {
        clear_all(path, false)?;
        if !keep.is_empty() && save_metadata(path, &keep, false).is_err() {
            // one odd value must not cost the others; only the date is mandatory
            for kv in &keep {
                let r = save_metadata(path, std::slice::from_ref(kv), false);
                if kv.0 == "Date taken" { r?; }
            }
        }
        if fmt == "JPEG Image" { finish_jpeg(path, &original)?; }
        Ok(())
    };
    let r = run();
    if r.is_err() { let _ = crate::metadata::write_atomic(path, &original); }
    r
}

/// Keeps the ICC colour profile (wide-gamut photos look wrong without it) and drops anything appended after
/// the image, such as a motion-photo video that carries its own location.
fn finish_jpeg(path: &Path, original: &[u8]) -> Result<(), String> {
    let data = std::fs::read(path).map_err(|e| format!("Could not read JPEG: {e}"))?;
    let mut icc = Vec::new();
    let mut i = 2;
    while i + 4 <= original.len() && original[i] == 0xFF && original[i + 1] != 0xDA {
        let end = i + 2 + u16::from_be_bytes([original[i + 2], original[i + 3]]) as usize;
        if end > original.len() || end < i + 4 { break; }
        if original[i + 1] == 0xE2 && original[i + 4..end].starts_with(b"ICC_PROFILE\0") { icc.extend_from_slice(&original[i..end]); }
        i = end;
    }
    let mut out = data[..jpeg_end(&data)].to_vec();
    if !icc.is_empty() && out.len() > 2 { out.splice(2..2, icc); }
    crate::metadata::write_atomic(path, out).map_err(|e| format!("Could not save JPEG: {e}"))
}

/// Offset just past the main image's EOI marker (the whole length when the structure is unusual).
fn jpeg_end(d: &[u8]) -> usize {
    let mut i = 2;
    while i + 1 < d.len() {
        if d[i] != 0xFF { i += 1; continue; }
        match d[i + 1] {
            0xD9 => return i + 2,
            0xFF => i += 1,
            0x00 | 0x01 | 0xD0..=0xD8 => i += 2,
            _ => {
                if i + 4 > d.len() { break; }
                i += 2 + u16::from_be_bytes([d[i + 2], d[i + 3]]) as usize;
            }
        }
    }
    d.len()
}

/// One batch step: optional "clear except keep", then the typed / preset fields. Without `clear` this is `batch_apply_one`.
pub fn batch_process_one(path: &Path, edits: &[(String, String)], clear: bool, keep: &[String]) -> Result<String, String> {
    if !clear { return batch_apply_one(path, edits); }
    let mut note = clear_keep(path, keep)?;
    if edits.iter().any(|(_, v)| !v.trim().is_empty()) {
        let m = batch_apply_one(path, edits)?;
        if !m.is_empty() { if !note.is_empty() { note.push_str("; "); } note.push_str(&m); }
    }
    Ok(note)
}

/// XMP sidecar text (`name.xmp`) built from the file's current values: the safe companion for RAW files.
pub fn xmp_sidecar(path: &Path) -> Result<String, String> {
    let info = inspect_file(&path.to_string_lossy())?;
    let fields: Vec<(String, String)> = info.fields.iter()
        .filter(|f| xmp::supports(&f.key) && !f.value.is_empty())
        .map(|f| (f.key.clone(), f.value.clone()))
        .collect();
    Ok(xmp::sidecar(&fields))
}

/// Replaces the custom tags of a file (Raw Tag Editor): TXXX, Vorbis comments, freeform MP4 atoms or PNG text chunks.
pub fn save_raw_tags(path: &Path, tags: &[(String, String)], make_backup: bool) -> Result<(), String> {
    let fmt = detect_format(path)?;
    if is_audio_fmt(&fmt) { return audio_meta::write_raw(path, tags, false, make_backup); }
    if is_mp4_video(&fmt) { return audio_meta::write_raw(path, tags, true, make_backup); }
    if fmt == "PNG Image" {
        let (fields, _, _) = png::read_png(path)?;
        let mut edits: Vec<(String, String)> = tags.to_vec();
        for f in fields.iter().filter(|f| f.custom) {
            if !tags.iter().any(|(k, _)| k.eq_ignore_ascii_case(&f.key)) { edits.push((f.key.clone(), String::new())); }
        }
        let mut seen = Vec::new();
        for (k, _) in tags {
            if seen.iter().any(|s: &String| s.eq_ignore_ascii_case(k)) { return Err(format!("\"{k}\" appears twice")); }
            seen.push(k.clone());
        }
        return png::write_png_edits(path, &edits, make_backup);
    }
    Err(format!("{fmt} has no raw tags"))
}
