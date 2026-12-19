use crate::metadata::{create_backup, MetadataField};
use std::fs;
use std::path::Path;

fn read_padded_str(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).trim().to_string()
}

fn write_padded_str(target: &mut [u8], val: &str) {
    target.fill(0);
    let bytes = val.as_bytes();
    let n = bytes.len().min(target.len());
    target[..n].copy_from_slice(&bytes[..n]);
}

use id3::frame::{Comment, Content, Lyrics, Picture, PictureType};
use id3::{ErrorKind, Tag, TagLike, Version};

/// (field name, frame id, group). Everything here is editable in the UI.
const MP3_FIELDS: &[(&str, &str, &str)] = &[
    ("Title", "TIT2", "Song"), ("Artist", "TPE1", "Song"), ("Album", "TALB", "Song"),
    ("Album artist", "TPE2", "Song"), ("Year", "TYER", "Song"), ("Track", "TRCK", "Song"),
    ("Disc", "TPOS", "Song"), ("Genre", "TCON", "Song"),
    ("Composer", "TCOM", "More"), ("Comment", "COMM", "More"), ("Lyrics", "USLT", "More"),
    ("Copyright", "TCOP", "More"), ("Publisher", "TPUB", "More"), ("BPM", "TBPM", "More"),
    ("Key", "TKEY", "More"), ("ISRC", "TSRC", "More"), ("Encoded by", "TENC", "More"),
    ("Subtitle", "TIT3", "More"), ("Grouping", "TIT1", "More"), ("Original artist", "TOPE", "More"),
];

fn load_tag(path: &Path) -> Result<Option<Tag>, String> {
    match Tag::read_from_path(path) {
        Ok(t) => Ok(Some(t)),
        Err(e) if matches!(e.kind, ErrorKind::NoTag) => Ok(None),
        Err(e) => e.partial_tag.clone().map(Some).ok_or_else(|| format!("Could not read ID3 tag: {e}")),
    }
}

fn mp3_value(tag: &Tag, id: &str) -> String {
    match id {
        "COMM" => tag.comments().next().map(|c| c.text.clone()).unwrap_or_default(),
        "USLT" => tag.lyrics().next().map(|l| l.text.clone()).unwrap_or_default(),
        "TYER" => tag.get("TYER").or_else(|| tag.get("TDRC")).and_then(|f| f.content().text())
            .map(|t| t.chars().take(4).collect()).unwrap_or_default(),
        "TCON" => tag.genre_parsed().map(|g| g.to_string()).unwrap_or_default(),
        _ => tag.get(id).and_then(|f| f.content().text()).map(|t| t.replace('\0', " / ")).unwrap_or_default(),
    }
}

fn picture_of(tag: &Tag) -> Option<&Picture> {
    tag.pictures().find(|p| p.picture_type == PictureType::CoverFront).or_else(|| tag.pictures().next())
}

pub fn read_cover(path: &Path) -> Result<Option<Vec<u8>>, String> {
    Ok(load_tag(path)?.and_then(|t| picture_of(&t).map(|p| p.data.clone())))
}

pub fn read_mp3_metadata(path: &Path) -> Result<(Vec<MetadataField>, Vec<String>), String> {
    let mut fields = Vec::new();
    let mut notes = Vec::new();
    let tag = load_tag(path)?;
    let known: Vec<&str> = MP3_FIELDS.iter().map(|f| f.1).chain(["APIC", "TDRC"]).collect();

    let empty = Tag::new();
    let t = tag.as_ref().unwrap_or(&empty);
    if let Some(tg) = &tag {
        let v = match tg.version() { Version::Id3v22 => "2.2", Version::Id3v23 => "2.3", Version::Id3v24 => "2.4" };
        notes.push(format!("ID3v{v} tag found."));
    }
    for (key, id, group) in MP3_FIELDS {
        fields.push(MetadataField { key: (*key).into(), value: mp3_value(t, id), category: (*group).into(), editable: true, ..Default::default() });
    }
    for f in t.frames().filter(|f| !known.contains(&f.id())).take(30) {
        let v = match f.content() {
            Content::Text(x) => x.clone(),
            Content::ExtendedText(x) => format!("{}: {}", x.description, x.value),
            _ => "(binary or complex data)".to_string(),
        };
        fields.push(MetadataField { key: f.id().into(), value: v, category: "Other frames".into(), editable: false, ..Default::default() });
    }

    // Legacy ID3v1 block (last 128 bytes), shown read-only.
    let data = fs::read(path).map_err(|e| format!("Could not read MP3: {e}"))?;
    if data.len() >= 128 && &data[data.len() - 128..data.len() - 125] == b"TAG" {
        let tg = &data[data.len() - 128..];
        for (k, v) in [
            ("Title", read_padded_str(&tg[3..33])), ("Artist", read_padded_str(&tg[33..63])),
            ("Album", read_padded_str(&tg[63..93])), ("Year", read_padded_str(&tg[93..97])),
            ("Comment", read_padded_str(&tg[97..127])), ("Genre code", tg[127].to_string()),
        ] {
            fields.push(MetadataField { key: format!("{k} (ID3v1)"), value: v, category: "Legacy ID3v1".into(), editable: false, ..Default::default() });
        }
    }
    Ok((fields, notes))
}

fn image_mime(b: &[u8]) -> Result<&'static str, String> {
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) { Ok("image/jpeg") }
    else if b.starts_with(&[0x89, b'P', b'N', b'G']) { Ok("image/png") }
    else { Err("Cover must be a JPEG or PNG image".to_string()) }
}

/// Edits ID3v2 text/comment/lyrics frames and the front cover. Unknown frames are kept.
pub fn write_mp3_tags(
    path: &Path,
    edits: &[(String, String)],
    cover: Option<Vec<u8>>,
    remove_cover: bool,
    make_backup: bool,
) -> Result<(), String> {
    let existing = load_tag(path)?;
    let version = match existing.as_ref().map(|t| t.version()) { Some(Version::Id3v24) => Version::Id3v24, _ => Version::Id3v23 };
    let mut tag = existing.unwrap_or_else(Tag::new);
    for (key, val) in edits {
        let (_, id, _) = MP3_FIELDS.iter().find(|f| f.0 == key).ok_or_else(|| format!("{key} can't be edited"))?;
        let v = val.trim();
        let digits = |s: &str| s.chars().all(|c| c.is_ascii_digit() || c == '/');
        match *id {
            "COMM" => { tag.remove("COMM"); if !v.is_empty() { tag.add_frame(Comment { lang: "eng".into(), description: String::new(), text: v.into() }); } }
            "USLT" => { tag.remove("USLT"); if !v.is_empty() { tag.add_frame(Lyrics { lang: "eng".into(), description: String::new(), text: v.into() }); } }
            "TYER" => {
                tag.remove("TYER"); tag.remove("TDRC");
                if !v.is_empty() {
                    if v.len() != 4 || !v.chars().all(|c| c.is_ascii_digit()) { return Err("Year must be 4 digits".into()); }
                    tag.set_text(if version == Version::Id3v24 { "TDRC" } else { "TYER" }, v);
                }
            }
            "TRCK" | "TPOS" | "TBPM" if !digits(v) => return Err(format!("{key} must be a number like 3 or 3/12")),
            _ => { if v.is_empty() { tag.remove(id); } else { tag.set_text(*id, v); } }
        }
    }
    if remove_cover || cover.is_some() { tag.remove_all_pictures(); }
    if let Some(data) = cover {
        let mime = image_mime(&data)?;
        tag.add_frame(Picture { mime_type: mime.into(), picture_type: PictureType::CoverFront, description: String::new(), data });
    }
    if make_backup { create_backup(path)?; }
    tag.write_to_path(path, version).map_err(|e| format!("Could not save MP3 tags: {e}"))
}

pub fn write_mp3_id3v1(
    path: &Path,
    title: &str,
    artist: &str,
    album: &str,
    year: &str,
    comment: &str,
    genre_code: u8,
    make_backup: bool,
) -> Result<(), String> {
    let mut data = fs::read(path).map_err(|e| format!("Could not read MP3: {e}"))?;
    if make_backup {
        create_backup(path)?;
    }

    let has_tag = data.len() >= 128 && &data[data.len() - 128..data.len() - 125] == b"TAG";
    if !has_tag {
        data.resize(data.len() + 128, 0);
    }

    let start = data.len() - 128;
    let tag = &mut data[start..];
    tag[0..3].copy_from_slice(b"TAG");
    write_padded_str(&mut tag[3..33], title);
    write_padded_str(&mut tag[33..63], artist);
    write_padded_str(&mut tag[63..93], album);
    write_padded_str(&mut tag[93..97], year);
    write_padded_str(&mut tag[97..127], comment);
    tag[127] = genre_code;

    fs::write(path, data).map_err(|e| format!("Could not save MP3 tags: {e}"))
}

pub fn strip_mp3_tags(path: &Path, make_backup: bool) -> Result<(), String> {
    let mut data = fs::read(path).map_err(|e| format!("Could not read MP3: {e}"))?;
    if make_backup {
        create_backup(path)?;
    }

    if data.starts_with(b"ID3") && data.len() >= 10 {
        let size = ((data[6] as usize & 0x7F) << 21)
            | ((data[7] as usize & 0x7F) << 14)
            | ((data[8] as usize & 0x7F) << 7)
            | (data[9] as usize & 0x7F);
        let total_header = 10 + size;
        if total_header < data.len() {
            data.drain(0..total_header);
        }
    }

    if data.len() >= 128 && &data[data.len() - 128..data.len() - 125] == b"TAG" {
        let new_len = data.len() - 128;
        data.truncate(new_len);
    }

    fs::write(path, data).map_err(|e| format!("Could not remove MP3 tags: {e}"))
}
