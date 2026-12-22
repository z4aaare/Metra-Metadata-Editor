pub mod metadata;

use filetime::FileTime;
use metadata::{audio_meta, batch_zip, exif_write, fs_attrs, image_meta, inspect_file, resolve_save_target, write, FileInspection};
use serde::{Deserialize, Serialize};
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

/// Copies a picked file (path or content URI) to `dest`, keeping its timestamps.
fn copy_source(app: &AppHandle, source: &str, dest: &Path) -> Result<(), String> {
    let mut src = open_source(app, source, false)?;
    let meta = src.metadata().ok();
    if let Some(m) = &meta {
        if m.len() > MAX_FILE_BYTES {
            return Err("File is larger than 512 MB".to_string());
        }
    }
    let mut out = fs::File::create(dest).map_err(|e| format!("Could not create working copy: {e}"))?;
    std::io::copy(&mut src, &mut out).map_err(|e| format!("Could not copy file: {e}"))?;
    out.flush().map_err(|e| e.to_string())?;
    drop(out);

    // Keep the original timestamps on the working copy.
    if let Some(m) = meta {
        let _ = filetime::set_file_times(
            dest,
            FileTime::from_last_access_time(&m),
            FileTime::from_last_modification_time(&m),
        );
    }
    Ok(())
}

/// Copies the picked file (path or content URI) into the app cache and returns the working copy.
#[tauri::command]
fn cmd_import_file(app: AppHandle, source: String) -> Result<Imported, String> {
    let name = name_from_source(&source);
    let dest = work_dir(&app)?.join(&name);
    copy_source(&app, &source, &dest)?;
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

/// Embedded cover art of an audio file (empty response when there is none).
#[tauri::command]
fn cmd_read_cover(app: AppHandle, path: String) -> Result<Response, String> {
    let path = ensure_in_work_dir(&app, &path)?;
    Ok(Response::new(audio_meta::read_cover(&path)?.unwrap_or_default()))
}

/// Largest embedded JPEG preview of a TIFF / DNG / RAW / CR3 / RAF working copy (empty response when there is none).
#[tauri::command]
fn cmd_read_preview(app: AppHandle, path: String) -> Result<Response, String> {
    let path = ensure_in_work_dir(&app, &path)?;
    let fmt = write::detect_format(&path)?;
    Ok(Response::new(metadata::raw_preview::read_preview(&path, &fmt)?.unwrap_or_default()))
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
    audio_meta::strip_audio_tags(&target, make_backup)?;
    inspect_file(&target.to_string_lossy())
}

// ---------- 0.4.0: unified save, location removal, sidecar, session, batch ----------

/// Saves `(field, value)` edits for any writable format (JPEG, PNG, WebP, TIFF/DNG/RAW).
#[tauri::command]
fn cmd_save_metadata(
    app: AppHandle,
    path: String,
    edits: Vec<(String, String)>,
    make_backup: bool,
    save_mode: Option<String>,
) -> Result<FileInspection, String> {
    let path = ensure_in_work_dir(&app, &path)?;
    let target = resolve_save_target(&path, save_mode.as_deref().unwrap_or("replace"))?;
    write::save_metadata(&target, &edits, make_backup)?;
    inspect_file(&target.to_string_lossy())
}

/// Raw Tag Editor: replaces the custom tags (TXXX, Vorbis comments, freeform MP4 atoms, PNG text chunks) with `tags`.
#[tauri::command]
fn cmd_save_raw_tags(
    app: AppHandle,
    path: String,
    tags: Vec<(String, String)>,
    make_backup: bool,
    save_mode: Option<String>,
) -> Result<FileInspection, String> {
    let path = ensure_in_work_dir(&app, &path)?;
    let target = resolve_save_target(&path, save_mode.as_deref().unwrap_or("replace"))?;
    write::save_raw_tags(&target, &tags, make_backup)?;
    inspect_file(&target.to_string_lossy())
}

/// "Remove location": strips GPS only (EXIF GPS IFD + XMP exif:GPS*), keeps everything else.
#[tauri::command]
fn cmd_strip_gps(app: AppHandle, path: String, make_backup: bool) -> Result<FileInspection, String> {
    let path = ensure_in_work_dir(&app, &path)?;
    write::strip_gps(&path, make_backup)?;
    inspect_file(&path.to_string_lossy())
}

#[tauri::command]
fn cmd_clear_metadata(app: AppHandle, path: String, make_backup: bool, save_mode: Option<String>) -> Result<FileInspection, String> {
    let path = ensure_in_work_dir(&app, &path)?;
    let target = resolve_save_target(&path, save_mode.as_deref().unwrap_or("replace"))?;
    write::clear_all(&target, make_backup)?;
    inspect_file(&target.to_string_lossy())
}

/// "Safe to Share": removes location and device identity, keeps the date taken.
#[tauri::command]
fn cmd_safe_share(app: AppHandle, path: String) -> Result<FileInspection, String> {
    let path = ensure_in_work_dir(&app, &path)?;
    write::safe_share(&path)?;
    inspect_file(&path.to_string_lossy())
}

/// Writes an XMP sidecar (`photo.xmp`) built from the working copy's fields to `dest`.
#[tauri::command]
fn cmd_export_sidecar(app: AppHandle, work_path: String, dest: String) -> Result<(), String> {
    let work_path = ensure_in_work_dir(&app, &work_path)?;
    let text = write::xmp_sidecar(&work_path)?;
    if is_content_uri(&dest) {
        let mut out = open_source(&app, &dest, true)?;
        out.write_all(text.as_bytes()).map_err(|e| format!("Could not write file: {e}"))?;
        out.flush().map_err(|e| e.to_string())
    } else {
        fs::write(&dest, text).map_err(|e| format!("Could not write file: {e}"))
    }
}

const MAX_SESSION_BYTES: usize = 512 * 1024;

fn session_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_cache_dir().map_err(|e| e.to_string())?.join("session.json"))
}

/// Persists the unfinished edit (working-copy path, source, unsaved field changes) so it survives Android killing the app.
#[tauri::command]
fn cmd_session_save(app: AppHandle, json: String) -> Result<(), String> {
    if json.len() > MAX_SESSION_BYTES { return Err("Session too large".into()); }
    serde_json::from_str::<serde_json::Value>(&json).map_err(|_| "Invalid session data".to_string())?;
    let p = session_file(&app)?;
    if let Some(d) = p.parent() { let _ = fs::create_dir_all(d); }
    let tmp = p.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| format!("Could not save session: {e}"))?;
    fs::rename(&tmp, &p).map_err(|e| format!("Could not save session: {e}"))
}

/// Returns the saved session only if its working copy still exists inside the working folder.
#[tauri::command]
fn cmd_session_load(app: AppHandle) -> Result<Option<String>, String> {
    let p = session_file(&app)?;
    let Ok(text) = fs::read_to_string(&p) else { return Ok(None) };
    let valid = serde_json::from_str::<serde_json::Value>(&text).ok()
        .and_then(|v| v.get("path").and_then(|x| x.as_str()).map(str::to_string))
        .map_or(false, |wp| ensure_in_work_dir(&app, &wp).map_or(false, |f| f.is_file()));
    if valid { Ok(Some(text)) } else { let _ = fs::remove_file(&p); Ok(None) }
}

#[tauri::command]
fn cmd_session_clear(app: AppHandle) -> Result<(), String> {
    let _ = fs::remove_file(session_file(&app)?);
    Ok(())
}

/// Copies several picked files into per-file folders of the working directory (replaces the current work).
#[tauri::command]
fn cmd_batch_import(app: AppHandle, sources: Vec<String>) -> Result<Vec<Imported>, String> {
    if sources.is_empty() || sources.len() > 500 { return Err("Pick between 1 and 500 files".into()); }
    let base = work_dir(&app)?;
    let _ = fs::remove_file(session_file(&app)?);
    let mut out = Vec::new();
    for (i, source) in sources.iter().enumerate() {
        let name = name_from_source(source);
        let dir = base.join(format!("b{i}"));
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let dest = dir.join(&name);
        let mut src = open_source(&app, source, false)?;
        if src.metadata().map_or(false, |m| m.len() > MAX_FILE_BYTES) { return Err(format!("{name} is larger than 512 MB")); }
        let mut f = fs::File::create(&dest).map_err(|e| format!("Could not create working copy: {e}"))?;
        std::io::copy(&mut src, &mut f).map_err(|e| format!("Could not copy {name}: {e}"))?;
        out.push(Imported { path: dest.to_string_lossy().into_owned(), name });
    }
    Ok(out)
}

/// Applies common fields to every working copy; one bad file never stops the others.
/// With `clear`, each file is stripped first (except the `keep` groups) and the fields are applied on top.
#[tauri::command]
fn cmd_batch_apply(app: AppHandle, paths: Vec<String>, edits: Vec<(String, String)>, clear: Option<bool>, keep: Option<Vec<String>>) -> Result<Vec<write::BatchResult>, String> {
    let (clear, keep) = (clear.unwrap_or(false), keep.unwrap_or_default());
    let mut out = Vec::new();
    for p in paths {
        let path = ensure_in_work_dir(&app, &p)?;
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file").to_string();
        let format = write::detect_format(&path).unwrap_or_default();
        let r = write::batch_process_one(&path, &edits, clear, &keep);
        out.push(write::BatchResult { path: p, name, format, ok: r.is_ok(), message: r.unwrap_or_else(|e| e) });
    }
    Ok(out)
}

/// Working folder root; unlike `work_dir` it does not wipe anything.
fn work_base(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("work");
    fs::create_dir_all(&dir).map_err(|e| format!("Could not prepare working folder: {e}"))?;
    Ok(dir)
}

/// Batch preview: copies ONE queued file into `work/pv` (replacing the previous preview copy) so the normal
/// read commands can serve it. The batch's own working copies are untouched.
#[tauri::command]
fn cmd_peek_import(app: AppHandle, source: String) -> Result<Imported, String> {
    let name = name_from_source(&source);
    let dir = work_base(&app)?.join("pv");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(&name);
    copy_source(&app, &source, &dest)?;
    Ok(Imported { path: dest.to_string_lossy().into_owned(), name })
}

#[tauri::command]
fn cmd_peek_clear(app: AppHandle) -> Result<(), String> {
    let _ = fs::remove_dir_all(work_base(&app)?.join("pv"));
    Ok(())
}

#[derive(Deserialize)]
struct ZipItem {
    path: String,
    /// Wanted entry name (already carries the right extension); sanitised and de-duplicated in Rust.
    name: String,
}

/// Streams the edited working copies into a flat `.zip` inside the working folder and returns its path.
#[tauri::command]
fn cmd_batch_zip(app: AppHandle, items: Vec<ZipItem>, zip_name: String) -> Result<String, String> {
    if items.is_empty() { return Err("Nothing to zip".into()); }
    let mut srcs = Vec::with_capacity(items.len());
    for it in &items { srcs.push(ensure_in_work_dir(&app, &it.path)?); }
    let names = batch_zip::unique_names(&items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>());
    let dir = work_base(&app)?.join("_zip");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let out = dir.join(batch_zip::zip_file_name(&zip_name));
    batch_zip::write_zip(&srcs.into_iter().zip(names).collect::<Vec<_>>(), &out)?;
    Ok(ensure_in_work_dir(&app, &out.to_string_lossy())?.to_string_lossy().into_owned())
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
            cmd_read_preview,
            cmd_read_source,
            cmd_strip_mp3_tags,
            cmd_create_sample_file,
            cmd_save_metadata,
            cmd_save_raw_tags,
            cmd_strip_gps,
            cmd_clear_metadata,
            cmd_safe_share,
            cmd_export_sidecar,
            cmd_session_save,
            cmd_session_load,
            cmd_session_clear,
            cmd_batch_import,
            cmd_batch_apply,
            cmd_peek_import,
            cmd_peek_clear,
            cmd_batch_zip,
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

    #[test]
    fn jpeg_strip_gps_keeps_everything_else() {
        let mut p = std::env::temp_dir();
        p.push(format!("metra_strip_test_{}.jpg", std::process::id()));
        write_sample_jpeg(&p).unwrap();
        let e = |k: &str, v: &str| (k.to_string(), v.to_string());
        write::save_metadata(&p, &[e("Title", "Keep me"), e("Tags", "x;y"), e("Orientation", "Rotate 90 CW"), e("Rating", "5"), e("Comments", "hello")], false).unwrap();
        let before = inspect_file(&p.to_string_lossy()).unwrap();
        assert!(before.gps.is_some() && before.can_strip_gps);
        write::strip_gps(&p, false).unwrap();
        let after = inspect_file(&p.to_string_lossy()).unwrap();
        let _ = fs::remove_file(&p);
        assert!(after.gps.is_none());
        for k in ["Title", "Tags", "Orientation", "Rating", "RatingPercent", "Camera model", "Comments"] {
            let g = |i: &FileInspection| i.fields.iter().find(|f| f.key == k).map(|f| f.value.clone()).unwrap_or_default();
            assert_eq!(g(&before), g(&after), "{k} must survive location removal");
        }
        assert_eq!(after.fields.iter().find(|f| f.key == "Tags").unwrap().value, "x;y");
    }

    #[test]
    fn batch_merges_tags_and_skips_empty() {
        let mut p = std::env::temp_dir();
        p.push(format!("metra_batch_test_{}.jpg", std::process::id()));
        write_sample_jpeg(&p).unwrap();
        let e = |k: &str, v: &str| (k.to_string(), v.to_string());
        write::batch_apply_one(&p, &[e("Tags", "a;b"), e("Authors", "Ann")]).unwrap();
        write::batch_apply_one(&p, &[e("Tags", "b; c"), e("Authors", ""), e("Copyright", "(c) me")]).unwrap();
        assert!(write::batch_apply_one(&p, &[e("Authors", " ")]).is_err());
        let i = inspect_file(&p.to_string_lossy()).unwrap();
        let _ = fs::remove_file(&p);
        let g = |k: &str| i.fields.iter().find(|f| f.key == k).unwrap().value.clone();
        assert_eq!(g("Tags"), "a;b;c");
        assert_eq!(g("Authors"), "Ann"); // blank field never erases
        assert_eq!(g("Copyright"), "(c) me");
    }
}
