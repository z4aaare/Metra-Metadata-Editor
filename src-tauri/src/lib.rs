pub mod metadata;

use filetime::FileTime;
use metadata::{audio_meta, exif_write, fs_attrs, image_meta, inspect_file, resolve_save_target, FileInspection};
use serde::Serialize;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use tauri::{ipc::Response, AppHandle, Manager};
use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};

/// Largest file the app will copy into its working area.
const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;

fn write_sample_jpeg(p: &Path) -> Result<(), String> {
    // Minimal JPEG (SOI + SOF0 9000x12000 + EOI) tanpa metadata bawaan
    const MIN_JPEG: &[u8] = &[
        0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x2E, 0xE0, 0x23, 0x28,
        0x03, 0x01, 0x22, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01, 0xFF, 0xD9,
    ];
    fs::write(p, MIN_JPEG).map_err(|e| e.to_string())?;
    let e = |k: &str, v: &str| (k.to_string(), v.to_string());
    exif_write::write_jpeg_exif(
        p,
        &[
            e("Camera maker", "Metra"),
            e("Camera model", "Sample Camera"),
            e("Program name", "Metra Sample Generator"),
            e("Date taken", "2026-01-01T00:00:00"),
            e("F-stop", "f/2.0"),
            e("ISO speed", "100"),
            e("Latitude", "48.858400"),
            e("Longitude", "2.294500"),
        ],
        false,
    )
}

#[derive(Serialize)]
struct Imported {
    /// Working copy inside the app cache. All edits happen here.
    path: String,
    /// Best-effort display name of the source file.
    name: String,
}

fn is_content_uri(s: &str) -> bool {
    s.starts_with("content://")
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            if let Some(Ok(v)) = s.get(i + 1..i + 3).map(|h| u8::from_str_radix(h, 16)) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn name_from_source(src: &str) -> String {
    let raw = if is_content_uri(src) {
        let last = src.rsplit('/').next().unwrap_or("file");
        let dec = percent_decode(last);
        dec.rsplit(|c| c == '/' || c == ':').next().unwrap_or("file").to_string()
    } else {
        Path::new(src)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file")
            .to_string()
    };
    let clean: String = raw
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, '.' | '_' | '-') { c } else { '_' })
        .collect();
    if clean.is_empty() { "file".into() } else { clean }
}

/// Opens a plain path or an Android `content://` URI.
fn open_source(app: &AppHandle, src: &str, write: bool) -> Result<fs::File, String> {
    let path: FilePath = src.parse().map_err(|_| "Invalid file location".to_string())?;
    let mut opts = OpenOptions::new();
    if write {
        opts.write(true).truncate(true);
    } else {
        opts.read(true);
    }
    app.fs()
        .open(path, opts)
        .map_err(|e| format!("Could not open file: {e}"))
}

fn work_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?
        .join("work");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| format!("Could not prepare working folder: {e}"))?;
    Ok(dir)
}

/// Resolves a path only when it points inside the app's working directory.
fn ensure_in_work_dir(app: &AppHandle, path_str: &str) -> Result<PathBuf, String> {
    let base = app
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?
        .join("work");
    let base_canon = base.canonicalize().map_err(|_| "Working folder not ready".to_string())?;
    let target_canon = Path::new(path_str)
        .canonicalize()
        .map_err(|_| "Invalid working file path".to_string())?;
    if !target_canon.starts_with(&base_canon) {
        return Err("Access outside working directory is denied".to_string());
    }
    Ok(target_canon)
}

/// Copies the picked file (path or content URI) into the app cache and returns the working copy.
#[tauri::command]
fn cmd_import_file(app: AppHandle, source: String) -> Result<Imported, String> {
    let name = name_from_source(&source);
    let dest = work_dir(&app)?.join(&name);

    let mut src = open_source(&app, &source, false)?;
    let meta = src.metadata().ok();
    if let Some(m) = &meta {
        if m.len() > MAX_FILE_BYTES {
            return Err("File is larger than 512 MB".to_string());
        }
    }
    let mut out = fs::File::create(&dest).map_err(|e| format!("Could not create working copy: {e}"))?;
    std::io::copy(&mut src, &mut out).map_err(|e| format!("Could not copy file: {e}"))?;
    out.flush().map_err(|e| e.to_string())?;
    drop(out);

    // Keep the original timestamps on the working copy.
    if let Some(m) = meta {
        let _ = filetime::set_file_times(
            &dest,
            FileTime::from_last_access_time(&m),
            FileTime::from_last_modification_time(&m),
        );
    }
    Ok(Imported { path: dest.to_string_lossy().into_owned(), name })
}

/// Writes the working copy to `dest` (a path or an Android content URI).
#[tauri::command]
fn cmd_export_file(app: AppHandle, work_path: String, dest: String, make_backup: bool) -> Result<(), String> {
    let work_path = ensure_in_work_dir(&app, &work_path)?;
    let mut src = fs::File::open(&work_path).map_err(|e| format!("Could not open working copy: {e}"))?;
    let meta = src.metadata().ok();
    let times = meta.as_ref().map(|m| {
        (FileTime::from_last_access_time(m), FileTime::from_last_modification_time(m))
    });

    if is_content_uri(&dest) {
        let mut out = open_source(&app, &dest, true)?;
        std::io::copy(&mut src, &mut out).map_err(|e| format!("Could not write file: {e}"))?;
        out.flush().map_err(|e| e.to_string())?;
        if let Some((a, m)) = times {
            // Best effort: Android may refuse timestamp changes on provider files.
            let _ = filetime::set_file_handle_times(&out, Some(a), Some(m));
        }
    } else {
        let dest_path = Path::new(&dest);
        if make_backup && dest_path.exists() {
            metadata::create_backup(dest_path)?;
        }
        drop(src);
        fs::copy(&work_path, dest_path).map_err(|e| format!("Could not write file: {e}"))?;
        if let Some((a, m)) = times {
            let _ = filetime::set_file_times(dest_path, a, m);
        }
    }
    Ok(())
}

/// Raw bytes for image previews, returned as a binary IPC response (no JSON overhead).
#[tauri::command]
fn cmd_read_bytes(app: AppHandle, path: String, max_bytes: u64) -> Result<Response, String> {
    let path = ensure_in_work_dir(&app, &path)?;
    let mut f = fs::File::open(&path).map_err(|e| format!("Could not open file: {e}"))?;
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    if len > max_bytes {
        return Err("File too large for preview".to_string());
    }
    let mut data = Vec::with_capacity(len as usize);
    f.read_to_end(&mut data).map_err(|e| format!("Could not read file: {e}"))?;
    Ok(Response::new(data))
}

#[tauri::command]
fn cmd_inspect_file(app: AppHandle, path: String) -> Result<FileInspection, String> {
    let path = ensure_in_work_dir(&app, &path)?;
    inspect_file(&path.to_string_lossy())
}

#[tauri::command]
fn cmd_update_properties(
    app: AppHandle,
    path: String,
    modified_iso: Option<String>,
    accessed_iso: Option<String>,
    readonly: Option<bool>,
    save_mode: Option<String>,
) -> Result<FileInspection, String> {
    let path = ensure_in_work_dir(&app, &path)?;
    let target = resolve_save_target(&path, save_mode.as_deref().unwrap_or("replace"))?;
    fs_attrs::update_properties(
        &target,
        modified_iso.as_deref(),
        accessed_iso.as_deref(),
        readonly,
    )?;
    inspect_file(&target.to_string_lossy())
}

#[tauri::command]
fn cmd_save_png_metadata(
    app: AppHandle,
    path: String,
    entries: Vec<(String, String)>,
    make_backup: bool,
    save_mode: Option<String>,
) -> Result<FileInspection, String> {
    let path = ensure_in_work_dir(&app, &path)?;
    let target = resolve_save_target(&path, save_mode.as_deref().unwrap_or("replace"))?;
    image_meta::write_png_text_metadata(&target, &entries, make_backup)?;
    inspect_file(&target.to_string_lossy())
}

#[tauri::command]
fn cmd_save_jpeg_metadata(
    app: AppHandle,
    path: String,
    comment: Option<String>,
    edits: Option<Vec<(String, String)>>,
    strip_app_metadata: bool,
    make_backup: bool,
    save_mode: Option<String>,
) -> Result<FileInspection, String> {
    let path = ensure_in_work_dir(&app, &path)?;
    let target = resolve_save_target(&path, save_mode.as_deref().unwrap_or("replace"))?;
    let edits = edits.unwrap_or_default();
    let mut backup = make_backup;
    if !strip_app_metadata && !edits.is_empty() {
        exif_write::write_jpeg_exif(&target, &edits, backup)?;
        backup = false;
    }
    if strip_app_metadata || comment.is_some() {
        image_meta::update_jpeg_comment_or_strip(&target, comment.as_deref(), strip_app_metadata, backup)?;
    }
    inspect_file(&target.to_string_lossy())
}

#[tauri::command]
fn cmd_field_options() -> std::collections::HashMap<String, Vec<String>> {
    exif_write::field_options()
}

#[tauri::command]
fn cmd_save_mp3_tags(
    app: AppHandle,
    path: String,
    edits: Vec<(String, String)>,
    cover: Option<String>,
    remove_cover: bool,
    make_backup: bool,
    save_mode: Option<String>,
) -> Result<FileInspection, String> {
    let path = ensure_in_work_dir(&app, &path)?;
    let target = resolve_save_target(&path, save_mode.as_deref().unwrap_or("replace"))?;
    let cover_bytes = match cover {
        Some(src) => Some(read_source_limited(&app, &src, 15 * 1024 * 1024)?),
        None => None,
    };
    audio_meta::write_mp3_tags(&target, &edits, cover_bytes, remove_cover, make_backup)?;
    inspect_file(&target.to_string_lossy())
}

/// Embedded cover art of an MP3 (empty response when there is none).
#[tauri::command]
fn cmd_read_cover(app: AppHandle, path: String) -> Result<Response, String> {
    let path = ensure_in_work_dir(&app, &path)?;
    Ok(Response::new(audio_meta::read_cover(&path)?.unwrap_or_default()))
}

/// Reads a picked file (path or content URI) for in-memory use, e.g. a new cover image.
#[tauri::command]
fn cmd_read_source(app: AppHandle, source: String, max_bytes: u64) -> Result<Response, String> {
    Ok(Response::new(read_source_limited(&app, &source, max_bytes)?))
}

fn read_source_limited(app: &AppHandle, src: &str, max: u64) -> Result<Vec<u8>, String> {
    let f = open_source(app, src, false)?;
    let mut data = Vec::new();
    f.take(max + 1).read_to_end(&mut data).map_err(|e| format!("Could not read file: {e}"))?;
    if data.len() as u64 > max { return Err("Image is too large (max 15 MB)".to_string()); }
    Ok(data)
}

#[tauri::command]
fn cmd_strip_mp3_tags(
    app: AppHandle,
    path: String,
    make_backup: bool,
    save_mode: Option<String>,
) -> Result<FileInspection, String> {
    let path = ensure_in_work_dir(&app, &path)?;
    let target = resolve_save_target(&path, save_mode.as_deref().unwrap_or("replace"))?;
    audio_meta::strip_mp3_tags(&target, make_backup)?;
    inspect_file(&target.to_string_lossy())
}

#[tauri::command]
fn cmd_create_sample_file(kind: String) -> Result<String, String> {
    let mut p = std::env::temp_dir();
    match kind.as_str() {
        "jpg" => {
            p.push("metra_sample.jpg");
            write_sample_jpeg(&p)?;
        }
        "png" => {
            p.push("metra_sample.png");
            let mut png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
            png.extend_from_slice(&13u32.to_be_bytes());
            png.extend_from_slice(b"IHDR");
            png.extend_from_slice(&[0, 0, 0, 128, 0, 0, 0, 128, 8, 2, 0, 0, 0]);
            png.extend_from_slice(&[0x4D, 0x56, 0x7A, 0x2B]);
            png.extend_from_slice(&0u32.to_be_bytes());
            png.extend_from_slice(b"IEND");
            png.extend_from_slice(&[0xAE, 0x42, 0x60, 0x82]);
            fs::write(&p, png).map_err(|e| e.to_string())?;
            image_meta::write_png_text_metadata(
                &p,
                &[
                    ("Title".into(), "Sample PNG".into()),
                    ("Author".into(), "Metra".into()),
                ],
                false,
            )?;
        }
        "mp3" => {
            p.push("metra_sample.mp3");
            fs::write(&p, [0xFF, 0xFB, 0x90, 0x00, 0x11, 0x22, 0x33, 0x44]).map_err(|e| e.to_string())?;
            let e = |k: &str, v: &str| (k.to_string(), v.to_string());
            audio_meta::write_mp3_tags(&p, &[e("Title", "Demo Track"), e("Artist", "Metra"), e("Album", "Test Suite"), e("Year", "2026"), e("Track", "1/10"), e("Genre", "Electronic")], None, false, false)?;
        }
        _ => {
            p.push("metra_sample.bin");
            fs::write(&p, b"METRA_UNIVERSAL_BINARY_SAMPLE_2026\0\x01\x02\x03").map_err(|e| e.to_string())?;
        }
    }
    Ok(p.to_string_lossy().into_owned())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            cmd_import_file,
            cmd_export_file,
            cmd_read_bytes,
            cmd_inspect_file,
            cmd_update_properties,
            cmd_save_png_metadata,
            cmd_save_jpeg_metadata,
            cmd_field_options,
            cmd_save_mp3_tags,
            cmd_read_cover,
            cmd_read_source,
            cmd_strip_mp3_tags,
            cmd_create_sample_file,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_sources() {
        assert_eq!(
            name_from_source("content://com.android.externalstorage.documents/document/primary%3ADCIM%2FCamera%2FIMG_1.jpg"),
            "IMG_1.jpg"
        );
        assert_eq!(name_from_source("/home/u/photo one.png"), "photo_one.png");
        assert_eq!(name_from_source("content://media/picker/0/x/image%3A1000012345"), "1000012345");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz%é"), "%zz%é");
    }

    #[test]
    fn sample_jpeg_has_gps() {
        let mut p = std::env::temp_dir();
        p.push(format!("metra_sample_test_{}.jpg", std::process::id()));
        write_sample_jpeg(&p).unwrap();
        let info = inspect_file(&p.to_string_lossy()).unwrap();
        let _ = fs::remove_file(&p);
        assert_eq!(info.properties.detected_format, "JPEG Image");
        let gps = info.gps.expect("sample has GPS");
        assert!((gps.lat - 48.8584).abs() < 0.01);
        assert!((gps.lon - 2.2945).abs() < 0.01);
    }

    #[test]
    fn exif_edit_roundtrip_keeps_other_tags() {
        let mut p = std::env::temp_dir();
        p.push(format!("metra_exif_test_{}.jpg", std::process::id()));
        write_sample_jpeg(&p).unwrap();
        let before = inspect_file(&p.to_string_lossy()).unwrap();
        let model = before.fields.iter().find(|f| f.key == "Camera model").unwrap().value.clone();
        let e = |k: &str, v: &str| (k.to_string(), v.to_string());
        let edits = vec![
            e("Authors", "Jane Doe"), e("Copyright", "© 2026 Jane"), e("Camera maker", "Acme"),
            e("F-stop", "f/2.8"), e("Metering mode", "Spot"), e("Latitude", "10.5"), e("Longitude", "-20.25"),
            e("Title", "Hi"), e("Date taken", "2026-01-02T03:04:05"),
        ];
        exif_write::write_jpeg_exif(&p, &edits, false).unwrap();
        let after = inspect_file(&p.to_string_lossy()).unwrap();
        let _ = fs::remove_file(&p);
        let get = |k: &str| after.fields.iter().find(|f| f.key == k).unwrap().value.clone();
        assert_eq!(get("Authors"), "Jane Doe");
        assert_eq!(get("Copyright"), "© 2026 Jane");
        assert_eq!(get("Camera maker"), "Acme");
        assert_eq!(get("F-stop"), "f/2.8");
        assert_eq!(get("Metering mode"), "Spot");
        assert_eq!(get("Title"), "Hi");
        assert_eq!(get("Date taken"), "2026:01:02 03:04:05");
        assert_eq!(get("Camera model"), model); // untouched tag survives
        let g = after.gps.unwrap();
        assert!((g.lat - 10.5).abs() < 1e-4 && (g.lon + 20.25).abs() < 1e-4);
        assert!(after.fields.iter().any(|f| f.key == "Lens model" && f.editable && f.value.is_empty()));
    }

    #[test]
    fn exif_rejects_bad_values() {
        let bad = |k: &str, v: &str| exif_write::build_exif(None, &[(k.to_string(), v.to_string())]).is_err();
        assert!(bad("Latitude", "95"));
        assert!(bad("Metering mode", "Bogus"));
        assert!(bad("Width", "1"));
    }
}
