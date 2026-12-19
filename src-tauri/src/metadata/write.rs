//! One entry point per operation, dispatching on the detected format, so callers (Tauri commands, batch, tests)
//! never branch on formats themselves.
use super::exif_write::{norm_tags, write_jpeg_exif};
use super::image_meta::update_jpeg_comment_or_strip;
use super::{audio_meta, detect_magic, inspect_file, png, tiff, webp, xmp};
use serde::Serialize;
use std::fs::File;
use std::io::Read;
use std::path::Path;

pub fn detect_format(path: &Path) -> Result<String, String> {
    let mut f = File::open(path).map_err(|e| format!("Could not open file: {e}"))?;
    let mut h = [0u8; 32];
    let n = f.read(&mut h).map_err(|e| format!("Could not read header: {e}"))?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    Ok(detect_magic(&h[..n], ext).0.to_string())
}

pub fn is_tiff_family(fmt: &str) -> bool {
    fmt == "TIFF / RAW Image" || (fmt.starts_with("RAW (") && !fmt.contains("CR3") && !fmt.contains("RAF"))
}
pub fn can_write(fmt: &str) -> bool { matches!(fmt, "JPEG Image" | "PNG Image" | "WebP Image") || is_tiff_family(fmt) }
pub fn can_clear(fmt: &str) -> bool { matches!(fmt, "JPEG Image" | "PNG Image" | "WebP Image" | "MP3 Audio") }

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
        f if is_tiff_family(f) => tiff::write_tiff_edits(path, edits, make_backup),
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
        "MP3 Audio" => audio_meta::strip_mp3_tags(path, make_backup),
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
    if fmt == "MP3 Audio" {
        let mut mapped = Vec::new();
        let mut skipped = Vec::new();
        for (k, v) in &edits {
            match k.as_str() {
                "Authors" => mapped.push(("Artist".to_string(), v.clone())),
                "Title" | "Copyright" => mapped.push((k.clone(), v.clone())),
                "Comments" => mapped.push(("Comment".to_string(), v.clone())),
                other => skipped.push(other.to_string()),
            }
        }
        if mapped.is_empty() { return Err("MP3 files can't store these fields".into()); }
        audio_meta::write_mp3_tags(path, &mapped, None, false, false)?;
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

/// XMP sidecar text (`name.xmp`) built from the file's current values: the safe companion for RAW files.
pub fn xmp_sidecar(path: &Path) -> Result<String, String> {
    let info = inspect_file(&path.to_string_lossy())?;
    let fields: Vec<(String, String)> = info.fields.iter()
        .filter(|f| xmp::supports(&f.key) && !f.value.is_empty())
        .map(|f| (f.key.clone(), f.value.clone()))
        .collect();
    Ok(xmp::sidecar(&fields))
}
