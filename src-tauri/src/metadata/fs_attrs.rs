use crate::metadata::{compute_sha256, detect_magic, FileProperties};
use chrono::{DateTime, NaiveDateTime, Utc};
use filetime::FileTime;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::time::SystemTime;

fn system_time_to_iso(st: std::io::Result<SystemTime>) -> Option<String> {
    st.ok().map(|t| {
        let dt: DateTime<Utc> = t.into();
        dt.format("%Y-%m-%dT%H:%M:%S").to_string()
    })
}

fn parse_iso_to_filetime(iso: &str) -> Result<FileTime, String> {
    let trimmed = iso.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Ok(FileTime::from_unix_time(dt.timestamp(), dt.timestamp_subsec_nanos()));
    }
    if let Ok(naive) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M:%S") {
        let dt = naive.and_utc();
        return Ok(FileTime::from_unix_time(dt.timestamp(), 0));
    }
    if let Ok(naive) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M") {
        let dt = naive.and_utc();
        return Ok(FileTime::from_unix_time(dt.timestamp(), 0));
    }
    Err(format!("Invalid time format (use YYYY-MM-DDTHH:MM:SS): {trimmed}"))
}

pub fn read_properties(path: &Path) -> Result<FileProperties, String> {
    let meta = fs::metadata(path).map_err(|e| format!("Could not read file metadata: {e}"))?;
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown")
        .to_string();
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_string();

    let mut header = [0u8; 64];
    let mut f = File::open(path).map_err(|e| format!("Could not open file: {e}"))?;
    let n = f.read(&mut header).map_err(|e| format!("Could not read header: {e}"))?;
    let slice = &header[..n];

    let (mut detected_format, mut mime_type) = detect_magic(slice, &extension);
    if detected_format == "ZIP Archive" {
        if let Some(doc) = crate::metadata::doc_meta::sniff_zip(path) { (detected_format, mime_type) = doc; }
    }
    let magic_hex = hex::encode_upper(&slice[..n.min(16)]);
    let header_hex = hex::encode_upper(&slice[..n.min(64)]);
    let sha256 = compute_sha256(path)?;

    Ok(FileProperties {
        path: path.to_string_lossy().into_owned(),
        file_name,
        extension,
        size_bytes: meta.len(),
        detected_format: detected_format.to_string(),
        mime_type: mime_type.to_string(),
        magic_hex,
        header_hex,
        sha256,
        readonly: meta.permissions().readonly(),
        created_iso: system_time_to_iso(meta.created()),
        modified_iso: system_time_to_iso(meta.modified()),
        accessed_iso: system_time_to_iso(meta.accessed()),
    })
}

pub fn update_properties(
    path: &Path,
    modified_iso: Option<&str>,
    accessed_iso: Option<&str>,
    readonly: Option<bool>,
) -> Result<(), String> {
    if let Some(ro) = readonly {
        let mut perms = fs::metadata(path)
            .map_err(|e| format!("Could not read file permissions: {e}"))?
            .permissions();
        perms.set_readonly(ro);
        fs::set_permissions(path, perms).map_err(|e| format!("Could not change the read-only flag: {e}"))?;
    }

    let current_meta = fs::metadata(path).map_err(|e| format!("Could not read file metadata: {e}"))?;
    let current_mtime = FileTime::from_last_modification_time(&current_meta);
    let current_atime = FileTime::from_last_access_time(&current_meta);

    let new_mtime = match modified_iso {
        Some(s) if !s.trim().is_empty() => parse_iso_to_filetime(s)?,
        _ => current_mtime,
    };
    let new_atime = match accessed_iso {
        Some(s) if !s.trim().is_empty() => parse_iso_to_filetime(s)?,
        _ => current_atime,
    };

    if modified_iso.is_some() || accessed_iso.is_some() {
        filetime::set_file_times(path, new_atime, new_mtime)
            .map_err(|e| format!("Could not change file timestamps: {e}"))?;
    }

    Ok(())
}
