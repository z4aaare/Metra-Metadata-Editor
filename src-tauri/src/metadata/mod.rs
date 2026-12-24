pub mod asf_avi;
pub mod audio_meta;
pub mod batch_zip;
pub mod doc_meta;
pub mod exif_write;
pub mod fs_attrs;
pub mod image_meta;
pub mod isobmff;
pub mod png;
pub mod raw_preview;
pub mod registry;
pub mod tiff;
pub mod video_meta;
pub mod webp;
pub mod write;
pub mod xmp;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_040;
#[cfg(test)]
mod tests_041;
#[cfg(test)]
mod tests_042;
#[cfg(test)]
mod tests_050;
#[cfg(test)]
mod tests_060;
#[cfg(test)]
mod tests_070;
#[cfg(test)]
mod tests_100;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileProperties {
    pub path: String,
    pub file_name: String,
    pub extension: String,
    pub size_bytes: u64,
    pub detected_format: String,
    pub mime_type: String,
    pub magic_hex: String,
    pub header_hex: String,
    pub sha256: String,
    pub readonly: bool,
    pub created_iso: Option<String>,
    pub modified_iso: Option<String>,
    pub accessed_iso: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MetadataField {
    pub key: String,
    pub value: String,
    pub category: String,
    pub editable: bool,
    /// Canonical Windows-style property id (e.g. `System.Photo.CameraModel`), empty for custom fields.
    #[serde(default)]
    pub id: String,
    /// How the UI renders it.
    #[serde(default)]
    pub kind: registry::Kind,
    /// Allowed values for `Kind::Enum`.
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub multiline: bool,
    /// Free-form key (PNG text chunk) rather than a registry field.
    #[serde(default)]
    pub custom: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawTag {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpsCoordinates {
    pub lat: f64,
    pub lon: f64,
    pub altitude: Option<f64>,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileInspection {
    pub properties: FileProperties,
    pub metadata_format: String,
    pub fields: Vec<MetadataField>,
    pub gps: Option<GpsCoordinates>,
    pub notes: Vec<String>,
    /// Metadata of this format can be written back.
    #[serde(default)]
    pub writable: bool,
    /// "Remove location" works for this format.
    #[serde(default)]
    pub can_strip_gps: bool,
    /// "Remove all" works for this format.
    #[serde(default)]
    pub can_clear: bool,
    /// `image`, `audio`, `video`, `document` or `other`: drives preset categories and which panels the UI shows.
    #[serde(default)]
    pub media: String,
    /// Raw Tag Editor family (`TXXX`, `Vorbis comment`, `Freeform atom`, `PNG text`); empty when the format has none.
    #[serde(default)]
    pub raw_kind: String,
    /// Custom tags the Raw Tag Editor shows and edits.
    #[serde(default)]
    pub raw_tags: Vec<RawTag>,
}

pub fn detect_magic(header: &[u8], ext: &str) -> (&'static str, &'static str) {
    let ext_lower = ext.to_ascii_lowercase();
    if header.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
        return ("PNG Image", "image/png");
    }
    if header.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return ("JPEG Image", "image/jpeg");
    }
    // Camera RAW & TIFF-based formats
    if header.starts_with(b"FUJIFILMCCD-RAW") {
        return ("RAW (Fujifilm RAF)", "image/x-fuji-raf");
    }
    if header.starts_with(&[0, 0, 0, 0x0C, b'J', b'X', b'L', b' ', 0x0D, 0x0A, 0x87, 0x0A]) || header.starts_with(&[0xFF, 0x0A]) {
        return ("JPEG XL Image", "image/jxl");
    }
    if header.len() >= 12 && &header[4..8] == b"ftyp" {
        match &header[8..12] {
            b"heic" | b"heix" | b"hevc" | b"hevx" | b"heim" | b"heis" | b"mif1" | b"msf1" => return ("HEIC Image", "image/heic"),
            b"avif" | b"avis" => return ("AVIF Image", "image/avif"),
            _ => {}
        }
    }
    if header.starts_with(b"IIRO") || header.starts_with(b"IIRS") || header.starts_with(b"MMOR") {
        return ("RAW (Olympus ORF)", "image/x-olympus-orf");
    }
    if header.len() >= 12 && &header[4..12] == b"ftypcrx " {
        return ("RAW (Canon CR3)", "image/x-canon-cr3");
    }
    if header.starts_with(&[0x49, 0x49, 0x2A, 0x00]) || header.starts_with(&[0x4D, 0x4D, 0x00, 0x2A]) {
        return match ext_lower.as_str() {
            "dng" => ("RAW (Adobe/Mobile DNG)", "image/x-adobe-dng"),
            "cr2" => ("RAW (Canon CR2)", "image/x-canon-cr2"),
            "nef" => ("RAW (Nikon NEF)", "image/x-nikon-nef"),
            "arw" => ("RAW (Sony ARW)", "image/x-sony-arw"),
            "orf" => ("RAW (Olympus ORF)", "image/x-olympus-orf"),
            "rw2" => ("RAW (Panasonic RW2)", "image/x-panasonic-rw2"),
            "pef" => ("RAW (Pentax PEF)", "image/x-pentax-pef"),
            "srw" => ("RAW (Samsung SRW)", "image/x-samsung-srw"),
            _ => ("TIFF / RAW Image", "image/tiff"),
        };
    }
    if header.starts_with(&[0x49, 0x49, 0x55, 0x00]) {
        return ("RAW (Panasonic RW2)", "image/x-panasonic-rw2");
    }
    if header.starts_with(b"GIF87a") || header.starts_with(b"GIF89a") {
        return ("GIF Image", "image/gif");
    }
    if header.len() >= 12 && &header[0..4] == b"RIFF" && &header[8..12] == b"WEBP" {
        return ("WebP Image", "image/webp");
    }
    if header.len() >= 12 && &header[0..4] == b"RIFF" && &header[8..12] == b"WAVE" {
        return ("WAV Audio", "audio/wav");
    }
    if header.len() >= 12 && &header[0..4] == b"RIFF" && &header[8..12] == b"AVI " {
        return ("AVI Video", "video/x-msvideo");
    }
    if header.len() >= 12 && &header[0..4] == b"FORM" && (&header[8..12] == b"AIFF" || &header[8..12] == b"AIFC") {
        return ("AIFF Audio", "audio/aiff");
    }
    if header.starts_with(&asf_avi::ASF_HEADER) {
        return match ext_lower.as_str() {
            "wma" => ("WMA Audio", "audio/x-ms-wma"),
            "wmv" => ("WMV Video", "video/x-ms-wmv"),
            _ => ("ASF Media", "video/x-ms-asf"),
        };
    }
    if header.starts_with(b"ID3") {
        return if ext_lower == "aac" { ("AAC Audio", "audio/aac") } else { ("MP3 Audio", "audio/mpeg") };
    }
    if header.len() >= 2 && header[0] == 0xFF && (header[1] & 0xE0) == 0xE0 {
        // ADTS (AAC) frames carry layer bits 00, MPEG audio layers I-III never do
        return if (header[1] >> 1) & 3 == 0 { ("AAC Audio", "audio/aac") } else { ("MP3 Audio", "audio/mpeg") };
    }
    if header.starts_with(b"fLaC") {
        return ("FLAC Audio", "audio/flac");
    }
    if header.starts_with(b"OggS") {
        if header.len() >= 36 && &header[28..36] == b"OpusHead" { return ("Opus Audio", "audio/opus"); }
        if header.len() >= 35 && &header[28..35] == b"\x01vorbis" { return ("Ogg Vorbis Audio", "audio/ogg"); }
        return ("OGG Container", "audio/ogg");
    }
    if header.len() >= 12 && &header[4..8] == b"ftyp" {
        let brand = &header[8..12];
        if matches!(ext_lower.as_str(), "m4a" | "m4b" | "m4p") || brand == b"M4A " || brand == b"M4B " || brand == b"M4P " {
            return ("M4A Audio", "audio/mp4");
        }
        if brand == b"qt  " { return ("QuickTime Video", "video/quicktime"); }
        if brand.starts_with(b"3g") { return ("3GP Video", "video/3gpp"); }
        if brand.starts_with(b"M4V") || ext_lower == "m4v" { return ("M4V Video", "video/x-m4v"); }
        if ext_lower == "mov" { return ("QuickTime Video", "video/quicktime"); }
        return ("MP4 Video", "video/mp4");
    }
    if header.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return ("MKV / WebM Video", "video/x-matroska");
    }
    if header.starts_with(b"%PDF-") {
        return ("PDF Document", "application/pdf");
    }
    if header.starts_with(&[0x50, 0x4B, 0x03, 0x04]) {
        if ext_lower == "apk" {
            return ("Android APK Archive", "application/vnd.android.package-archive");
        }
        return ("ZIP Archive", "application/zip");
    }
    if header.starts_with(&[0x7F, 0x45, 0x4C, 0x46]) {
        return ("ELF Binary", "application/x-elf");
    }
    if header.starts_with(b"SQLite format 3\0") {
        return ("SQLite 3 Database", "application/vnd.sqlite3");
    }
    if header.iter().all(|&b| b == 0x09 || b == 0x0A || b == 0x0D || (0x20..=0x7E).contains(&b)) && !header.is_empty() {
        return ("Plain Text / UTF-8", "text/plain");
    }
    ("Binary / Unknown", "application/octet-stream")
}

pub fn compute_sha256(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| format!("Could not open file: {e}"))?;
    let size = file.metadata().map(|m| m.len()).unwrap_or(0);
    // Optimization for mobile: stream up to 64MB chunks, or hash first+last 4MB for massive >64MB RAW/Video files
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    if size > 64 * 1024 * 1024 {
        let mut read_total = 0usize;
        while read_total < 4 * 1024 * 1024 {
            let n = file.read(&mut buf).map_err(|e| format!("Could not read file: {e}"))?;
            if n == 0 { break; }
            hasher.update(&buf[..n]);
            read_total += n;
        }
        return Ok(format!("fast-4mb:{}", hex::encode(hasher.finalize())));
    }
    loop {
        let n = file.read(&mut buf).map_err(|e| format!("Could not read file: {e}"))?;
        if n == 0 { break; }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub fn create_backup(path: &Path) -> Result<String, String> {
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "Invalid file name".to_string())?;
    let backup_path = path.with_file_name(format!("{file_name}.bak"));
    fs::copy(path, &backup_path).map_err(|e| format!("Could not create backup: {e}"))?;
    Ok(backup_path.to_string_lossy().into_owned())
}

pub fn resolve_save_target(path: &Path, save_mode: &str) -> Result<PathBuf, String> {
    if save_mode == "duplicate" {
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        let new_name = if ext.is_empty() {
            format!("{stem}_edited")
        } else {
            format!("{stem}_edited.{ext}")
        };
        let target = path.with_file_name(new_name);
        fs::copy(path, &target).map_err(|e| format!("Could not create copy: {e}"))?;
        Ok(target)
    } else {
        Ok(path.to_path_buf())
    }
}

pub fn inspect_file(path_str: &str) -> Result<FileInspection, String> {
    let path = Path::new(path_str);
    if !path.exists() {
        return Err(format!("File not found: {path_str}"));
    }
    let properties = fs_attrs::read_properties(path)?;
    let mut notes = Vec::new();
    let mut fields = Vec::new();
    let mut gps = None;
    let mut metadata_format = "Windows-Style File Properties".to_string();
    let (mut raw_kind, mut raw_tags) = (String::new(), Vec::new());

    let fmt = properties.detected_format.as_str();
    let mut read_only_doc = false;
    if fmt == "PNG Image" {
        metadata_format = "PNG eXIf / XMP / tEXt".to_string();
        match png::read_png(path) {
            Ok((f, g, n)) => {
                raw_kind = "PNG text".to_string();
                raw_tags = f.iter().filter(|x| x.custom).map(|x| RawTag { key: x.key.clone(), value: x.value.clone() }).collect();
                fields = f; gps = g; notes.extend(n);
            }
            Err(e) => notes.push(format!("PNG parser note: {e}")),
        }
    } else if fmt == "WebP Image" {
        metadata_format = "WebP EXIF / XMP chunks".to_string();
        match webp::read_webp(path) {
            Ok((f, g)) => { fields = f; gps = g; }
            Err(e) => notes.push(format!("WebP parser note: {e}")),
        }
    } else if fmt == "JPEG Image" {
        metadata_format = "JPEG EXIF / Camera / GPS / COM".to_string();
        match image_meta::read_jpeg_metadata(path) {
            Ok((f, jpeg_gps, jpeg_notes)) => {
                fields = f;
                gps = jpeg_gps;
                notes.extend(jpeg_notes);
            }
            Err(e) => notes.push(format!("JPEG parser note: {e}")),
        }
    } else if write::is_tiff_family(fmt) {
        metadata_format = format!("{fmt} EXIF / IFD");
        match tiff::read_tiff_metadata(path) {
            Ok((f, raw_gps)) => { fields = f; gps = raw_gps; }
            Err(e) => notes.push(format!("RAW parser note: {e}")),
        }
    } else if fmt == "HEIC Image" || fmt == "AVIF Image" || fmt == "JPEG XL Image" {
        metadata_format = format!("{fmt} EXIF / XMP");
        if fmt != "HEIC Image" { metadata_format.push_str(" (read-only)"); }
        let r = if fmt == "JPEG XL Image" { isobmff::read_jxl(path) } else { isobmff::read_heif(path) };
        match r {
            Ok((f, g)) => {
                fields = f; gps = g;
                if fmt != "HEIC Image" || !isobmff::heif_support(path).edit { notes.push("Read-only: writing this format is not supported yet.".to_string()); }
            }
            Err(e) => notes.push(format!("Parser note: {e}")),
        }
    } else if write::is_audio_fmt(fmt) {
        metadata_format = match fmt {
            "MP3 Audio" => "MP3 ID3v2 / ID3v1 Tags",
            "M4A Audio" => "MP4 audio atoms (ilst)",
            "FLAC Audio" | "Ogg Vorbis Audio" | "Opus Audio" => "Vorbis comments",
            _ => "ID3v2 tags",
        }.to_string();
        match audio_meta::read_audio_metadata(path) {
            Ok((f, audio_notes)) => {
                fields = f;
                notes.extend(audio_notes);
            }
            Err(e) => notes.push(format!("Audio parser note: {e}")),
        }
        match audio_meta::read_raw(path) {
            Ok((kind, tags)) => { raw_kind = kind.to_string(); raw_tags = tags.into_iter().map(|(key, value)| RawTag { key, value }).collect(); }
            Err(_) => {}
        }
    } else if write::is_mp4_video(fmt) {
        metadata_format = "MP4 atoms (ilst / mvhd / ©xyz)".to_string();
        match video_meta::read_video(path) {
            Ok((f, g, n)) => { fields = f; gps = g; notes.extend(n); }
            Err(e) => notes.push(format!("Video parser note: {e}")),
        }
        if let Ok((kind, tags)) = audio_meta::read_raw_video(path) { raw_kind = kind.to_string(); raw_tags = tags.into_iter().map(|(key, value)| RawTag { key, value }).collect(); }
    } else if matches!(fmt, "WMA Audio" | "WMV Video" | "ASF Media" | "AVI Video") {
        let is_asf = fmt != "AVI Video";
        metadata_format = format!("{} (read-only)", if is_asf { "ASF content description" } else { "AVI RIFF INFO" });
        let r = if is_asf { asf_avi::read_asf(path, fmt != "WMA Audio") } else { asf_avi::read_avi(path) };
        match r {
            Ok((f, n)) => { fields = f; notes.extend(n); }
            Err(e) => notes.push(format!("Parser note: {e}")),
        }
        notes.push("Read-only: writing this format is not supported yet.".to_string());
    } else if doc_meta::is_document(fmt) {
        metadata_format = match fmt {
            "PDF Document" => "PDF Info Dictionary",
            f if f.starts_with("OpenDocument") => "OpenDocument meta.xml",
            _ => "Office document properties",
        }.to_string();
        match doc_meta::read(path, fmt) {
            Ok((f, n, writable)) => { fields = f; notes.extend(n); read_only_doc = !writable; }
            Err(e) => { notes.push(e); read_only_doc = true; }
        }
    } else {
        notes.push("No format-specific metadata for this file type. Use Info to see file details and change timestamps.".to_string());
    }
    if gps.is_some() { notes.push("GPS coordinates found.".to_string()); }
    registry::annotate(&mut fields);
    let (mut writable, mut can_clear) = (write::can_write(fmt) && !read_only_doc, write::can_clear(fmt) && !read_only_doc);
    let mut can_strip_gps = write::can_strip_gps(fmt);
    if fmt == "HEIC Image" {
        // Depends on the file's box layout, not just its type.
        let h = isobmff::heif_support(path);
        (writable, can_clear, can_strip_gps) = (writable && h.edit, can_clear && h.clear, can_strip_gps && h.clear);
    }
    let media = write::media_kind(fmt).to_string();

    Ok(FileInspection {
        properties,
        metadata_format,
        fields,
        gps,
        notes,
        writable,
        can_strip_gps,
        can_clear,
        media,
        raw_kind,
        raw_tags,
    })
}

/// `<name>.<ext>.metra-tmp` beside the target.
pub(crate) fn tmp_path(path: &std::path::Path) -> std::path::PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".metra-tmp");
    s.into()
}

/// Write to a temp file, flush, then rename over the target; the temp is removed on failure.
pub(crate) fn write_atomic(path: &std::path::Path, data: impl AsRef<[u8]>) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = tmp_path(path);
    let r = std::fs::File::create(&tmp)
        .and_then(|mut f| f.write_all(data.as_ref()).and_then(|_| f.sync_all()))
        .and_then(|_| std::fs::rename(&tmp, path));
    if r.is_err() { let _ = std::fs::remove_file(&tmp); }
    r
}
