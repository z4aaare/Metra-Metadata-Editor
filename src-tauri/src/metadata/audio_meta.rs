//! Audio metadata for MP3, M4A / M4B / MP4 audio, AAC, FLAC, OGG Vorbis, Opus, WAV and AIFF, all through `lofty`.
//!
//! Round trips are lossless: the file's *native* tag (ID3v2, Vorbis comments or MP4 `ilst`) is split into a generic
//! `Tag` for the fields Metra edits and merged back, so frames / atoms Metra does not know (PRIV, GEOB, ...) survive.
//! Custom tags (TXXX, Vorbis comments, freeform `----` atoms) live in the Raw Tag Editor, see [`raw_list`] / [`raw_set`].
use crate::metadata::{create_backup, MetadataField};
use lofty::aac::AacFile;
use lofty::config::{ParseOptions, ParsingMode, WriteOptions};
use lofty::file::{AudioFile, FileType};
use lofty::flac::FlacFile;
use lofty::id3::v2::{Frame, FrameId, Id3v2Tag, PopularimeterFrame};
use lofty::iff::aiff::AiffFile;
use lofty::iff::wav::WavFile;
use lofty::mp4::{Atom, AtomData, AtomIdent, Ilst, Mp4File};
use lofty::mpeg::MpegFile;
use lofty::ogg::tag::VorbisComments;
use lofty::ogg::{OggPictureStorage, OpusFile, VorbisFile};
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::probe::Probe;
use lofty::tag::{ItemKey, MergeTag, SplitTag, Tag, TagExt, TagType};
use std::borrow::Cow;
use std::fs::{self, File, OpenOptions};
use std::io::Read;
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

/// Hidden custom tag that backs the "Tags" field (semicolon separated keywords).
pub const KEYWORDS: &str = "KEYWORDS";

/// (field name, item keys tried in order, group). Everything here is editable in the UI.
type Row = (&'static str, &'static [ItemKey], &'static str);
const COMMON: &[Row] = &[
    ("Title", &[ItemKey::TrackTitle], "Song"), ("Artist", &[ItemKey::TrackArtist], "Song"),
    ("Album", &[ItemKey::AlbumTitle], "Song"), ("Album artist", &[ItemKey::AlbumArtist], "Song"),
    ("Year", &[ItemKey::Year, ItemKey::RecordingDate], "Song"), ("Track", &[ItemKey::TrackNumber], "Song"),
    ("Disc", &[ItemKey::DiscNumber], "Song"), ("Genre", &[ItemKey::Genre], "Song"),
    ("Composer", &[ItemKey::Composer], "More"), ("Conductor", &[ItemKey::Conductor], "More"),
    ("Mood", &[ItemKey::Mood], "More"), ("Comment", &[ItemKey::Comment], "More"),
    ("Lyrics", &[ItemKey::UnsyncLyrics, ItemKey::Lyrics], "More"), ("Copyright", &[ItemKey::CopyrightMessage], "More"),
    ("Publisher", &[ItemKey::Label, ItemKey::Publisher], "More"), ("BPM", &[ItemKey::IntegerBpm], "More"),
    ("Key", &[ItemKey::InitialKey], "More"), ("ISRC", &[ItemKey::Isrc], "More"),
    ("Encoded by", &[ItemKey::EncodedBy], "More"), ("Subtitle", &[ItemKey::TrackSubtitle], "More"),
    ("Grouping", &[ItemKey::ContentGroup], "More"), ("Original artist", &[ItemKey::OriginalArtist], "More"),
];
/// Same keys as photos, so presets and batch edits work on video as well.
const VIDEO: &[Row] = &[
    ("Title", &[ItemKey::TrackTitle], "Description"), ("Subject", &[ItemKey::Description], "Description"),
    ("Comments", &[ItemKey::Comment], "Description"), ("Authors", &[ItemKey::TrackArtist], "Origin"),
    ("Copyright", &[ItemKey::CopyrightMessage], "Origin"), ("Genre", &[ItemKey::Genre], "Origin"),
    ("Year", &[ItemKey::Year, ItemKey::RecordingDate], "Origin"), ("Program name", &[ItemKey::EncoderSoftware], "Origin"),
];

/// Native tag of a file, kept intact so unknown items survive a save.
pub enum Nat { Id3(Id3v2Tag), Vorbis(VorbisComments), Mp4(Ilst) }

/// Frames appended in memory so lofty can open tag-only / truncated MP3 files (see `AFile::Padded`).
const PAD: [u8; 834] = { let mut b = [0u8; 834]; b[0] = 0xFF; b[1] = 0xFB; b[2] = 0x90; b[417] = 0xFF; b[418] = 0xFB; b[419] = 0x90; b };

enum AFile { Padded(MpegFile, Vec<u8>), Mpeg(MpegFile), Aac(AacFile), Flac(FlacFile), Vorbis(VorbisFile), Opus(OpusFile), Mp4(Mp4File), Wav(WavFile), Aiff(AiffFile) }

fn opts(props: bool) -> ParseOptions {
    ParseOptions::new().read_properties(props).parsing_mode(ParsingMode::Relaxed)
}

fn guess(path: &Path) -> Result<FileType, String> {
    Probe::open(path).map_err(|e| format!("Could not open file: {e}"))?
        .guess_file_type().map_err(|e| format!("Could not read file: {e}"))?
        .file_type().ok_or_else(|| "Unsupported audio format".to_string())
}

fn load(path: &Path, props: bool) -> Result<AFile, String> {
    load_as(path, props, None)
}

/// `force` skips format sniffing (MP4 videos, whose `ftyp` brand lofty may not recognise as audio).
fn load_as(path: &Path, props: bool, force: Option<FileType>) -> Result<AFile, String> {
    let ft = match force { Some(f) => f, None => guess(path)? };
    let mut f = File::open(path).map_err(|e| format!("Could not open file: {e}"))?;
    let o = opts(props);
    fn err<E: std::fmt::Display>(e: E) -> String { format!("Could not read tags: {e}") }
    Ok(match ft {
        FileType::Mpeg => match MpegFile::read_from(&mut f, o) {
            Ok(m) => AFile::Mpeg(m),
            Err(first) => {
                // No complete audio frame (sample files, truncated downloads): still allow tag editing by
                // opening the bytes with a synthetic frame appended, which is dropped again on save.
                let mut bytes = Vec::new();
                File::open(path).and_then(|mut f| (&mut f).take(64 * 1024 * 1024).read_to_end(&mut bytes)).map_err(|e| format!("Could not read file: {e}"))?;
                let orig = bytes.clone();
                bytes.extend(PAD);
                match MpegFile::read_from(&mut std::io::Cursor::new(bytes), o) { Ok(m) => AFile::Padded(m, orig), Err(_) => return Err(err(first)) }
            }
        },
        FileType::Aac => AFile::Aac(AacFile::read_from(&mut f, o).map_err(err)?),
        FileType::Flac => AFile::Flac(FlacFile::read_from(&mut f, o).map_err(err)?),
        FileType::Vorbis => AFile::Vorbis(VorbisFile::read_from(&mut f, o).map_err(err)?),
        FileType::Opus => AFile::Opus(OpusFile::read_from(&mut f, o).map_err(err)?),
        FileType::Mp4 => AFile::Mp4(Mp4File::read_from(&mut f, o).map_err(err)?),
        FileType::Wav => AFile::Wav(WavFile::read_from(&mut f, o).map_err(err)?),
        FileType::Aiff => AFile::Aiff(AiffFile::read_from(&mut f, o).map_err(err)?),
        other => return Err(format!("{other:?} files are not supported yet")),
    })
}

impl AFile {
    /// The file's native tag (empty when it has none).
    fn nat(&self) -> Nat {
        match self {
            AFile::Mpeg(f) | AFile::Padded(f, _) => Nat::Id3(f.id3v2().cloned().unwrap_or_default()),
            AFile::Aac(f) => Nat::Id3(f.id3v2().cloned().unwrap_or_default()),
            AFile::Wav(f) => Nat::Id3(f.id3v2().cloned().unwrap_or_default()),
            AFile::Aiff(f) => Nat::Id3(f.id3v2().cloned().unwrap_or_default()),
            AFile::Flac(f) => Nat::Vorbis(f.vorbis_comments().cloned().unwrap_or_default()),
            AFile::Vorbis(f) => Nat::Vorbis(f.vorbis_comments().clone()),
            AFile::Opus(f) => Nat::Vorbis(f.vorbis_comments().clone()),
            AFile::Mp4(f) => Nat::Mp4(f.ilst().cloned().unwrap_or_default()),
        }
    }
    fn set_nat(&mut self, n: Nat) -> Result<(), String> {
        match (self, n) {
            (AFile::Mpeg(f) | AFile::Padded(f, _), Nat::Id3(t)) => { f.set_id3v2(t); }
            (AFile::Aac(f), Nat::Id3(t)) => { f.set_id3v2(t); }
            (AFile::Wav(f), Nat::Id3(t)) => { f.set_id3v2(t); }
            (AFile::Aiff(f), Nat::Id3(t)) => { f.set_id3v2(t); }
            (AFile::Flac(f), Nat::Vorbis(t)) => { f.set_vorbis_comments(t); }
            (AFile::Vorbis(f), Nat::Vorbis(t)) => { *f.vorbis_comments_mut() = t; }
            (AFile::Opus(f), Nat::Vorbis(t)) => { *f.vorbis_comments_mut() = t; }
            (AFile::Mp4(f), Nat::Mp4(t)) => { f.set_ilst(t); }
            _ => return Err("Tag type mismatch".into()),
        }
        Ok(())
    }
    fn save(&self, path: &Path) -> Result<(), String> {
        let w = WriteOptions::default();
        if let AFile::Padded(m, orig) = self {
            let mut c = std::io::Cursor::new([orig.as_slice(), PAD.as_slice()].concat());
            m.save_to(&mut c, w).map_err(|e| format!("Could not save tags: {e}"))?;
            let mut out = c.into_inner();
            out.truncate(out.len() - PAD.len());
            return crate::metadata::write_atomic(path, out).map_err(|e| format!("Could not save tags: {e}"));
        }
        let tmp = crate::metadata::tmp_path(path);
        std::fs::copy(path, &tmp).map_err(|e| format!("Could not open file for writing: {e}"))?;
        let mut f = OpenOptions::new().read(true).write(true).open(&tmp).map_err(|e| format!("Could not open file for writing: {e}"))?;
        let r = match self {
            AFile::Mpeg(x) | AFile::Padded(x, _) => x.save_to(&mut f, w), AFile::Aac(x) => x.save_to(&mut f, w), AFile::Flac(x) => x.save_to(&mut f, w),
            AFile::Vorbis(x) => x.save_to(&mut f, w), AFile::Opus(x) => x.save_to(&mut f, w), AFile::Mp4(x) => x.save_to(&mut f, w),
            AFile::Wav(x) => x.save_to(&mut f, w), AFile::Aiff(x) => x.save_to(&mut f, w),
        };
        let r = r.map_err(|e| format!("Could not save tags: {e}"))
            .and_then(|_| f.sync_all().and_then(|_| std::fs::rename(&tmp, path)).map_err(|e| format!("Could not save tags: {e}")));
        if r.is_err() { let _ = std::fs::remove_file(&tmp); }
        r
    }
    fn is_mpeg(&self) -> bool { matches!(self, AFile::Mpeg(_) | AFile::Padded(..)) }
    /// FLAC keeps pictures in their own blocks, not inside the Vorbis comments.
    fn flac_pictures(&self) -> Option<Vec<Picture>> {
        if let AFile::Flac(f) = self { Some(f.pictures().iter().map(|(p, _)| p.clone()).collect()) } else { None }
    }
}

/// Runs `f` on the generic view of a native tag and merges the result back (nothing else in the tag is touched).
fn with_tag<F: FnOnce(&mut Tag) -> Result<(), String>>(n: Nat, f: F) -> Result<Nat, String> {
    Ok(match n {
        Nat::Id3(t) => { let (r, mut g) = t.split_tag(); f(&mut g)?; Nat::Id3(r.merge_tag(g)) }
        Nat::Vorbis(t) => { let (r, mut g) = t.split_tag(); f(&mut g)?; Nat::Vorbis(r.merge_tag(g)) }
        Nat::Mp4(t) => { let (r, mut g) = t.split_tag(); f(&mut g)?; Nat::Mp4(r.merge_tag(g)) }
    })
}

fn generic(n: &Nat) -> Tag {
    match n {
        Nat::Id3(t) => t.clone().split_tag().1,
        Nat::Vorbis(t) => t.clone().split_tag().1,
        Nat::Mp4(t) => t.clone().split_tag().1,
    }
}

fn get_first(t: &Tag, keys: &[ItemKey]) -> String {
    keys.iter().find_map(|k| t.get_string(k.clone()).map(|s| s.replace('\0', " / "))).unwrap_or_default()
}

fn set_text(t: &mut Tag, keys: &[ItemKey], v: &str) -> bool {
    for k in keys { t.remove_key(k.clone()); }
    if v.is_empty() { return true; }
    keys.iter().any(|k| t.insert_text(k.clone(), v.to_string()))
}

fn pair_text(t: &Tag, num: ItemKey, tot: ItemKey) -> String {
    match (t.get_string(num), t.get_string(tot)) {
        (Some(n), Some(m)) if !m.is_empty() => format!("{n}/{m}"),
        (Some(n), _) => n.to_string(),
        _ => String::new(),
    }
}

fn set_pair(t: &mut Tag, num: ItemKey, tot: ItemKey, v: &str) -> bool {
    t.remove_key(num.clone());
    t.remove_key(tot.clone());
    if v.is_empty() { return true; }
    let (n, m) = v.split_once('/').map_or((v, ""), |(a, b)| (a.trim(), b.trim()));
    let ok = if n.is_empty() { true } else { t.insert_text(num, n.to_string()) };
    if !m.is_empty() { t.insert_text(tot, m.to_string()); }
    ok
}

fn field_value(t: &Tag, key: &str, keys: &[ItemKey]) -> String {
    match key {
        "Track" => pair_text(t, ItemKey::TrackNumber, ItemKey::TrackTotal),
        "Disc" => pair_text(t, ItemKey::DiscNumber, ItemKey::DiscTotal),
        "Year" => get_first(t, keys).chars().take(4).collect(),
        _ => get_first(t, keys),
    }
}

// ---------- custom tags (TXXX / Vorbis comments / freeform atoms) ----------

const ITUNES: &str = "com.apple.iTunes";
const POPM: FrameId<'static> = FrameId::Valid(Cow::Borrowed("POPM"));

fn ident_of(key: &str) -> AtomIdent<'static> {
    match key.split_once(':') {
        Some((mean, name)) => AtomIdent::Freeform { mean: Cow::Owned(mean.to_string()), name: Cow::Owned(name.to_string()) },
        None => AtomIdent::Freeform { mean: Cow::Borrowed(ITUNES), name: Cow::Owned(key.to_string()) },
    }
}

fn ident_str(key: &str) -> String { key.split_once(':').map_or(format!("{ITUNES}:{key}"), |(m, nme)| format!("{m}:{nme}")) }

fn mp4_text(a: &Atom<'_>) -> Option<String> {
    a.data().find_map(|d| match d { AtomData::UTF8(s) | AtomData::UTF16(s) => Some(s.clone()), _ => None })
}

/// True when this custom key is owned by the Details editor (a standard field of the format).
fn is_managed(n: &Nat, key: &str) -> bool {
    match n {
        Nat::Id3(_) => false,
        Nat::Vorbis(_) => ItemKey::from_key(TagType::VorbisComments, key).is_some(),
        Nat::Mp4(_) => ItemKey::from_key(TagType::Mp4Ilst, &format!("----:{}", ident_str(key))).is_some(),
    }
}

pub fn custom_get(n: &Nat, key: &str) -> Option<String> {
    match n {
        Nat::Id3(t) => t.get_user_text(key).map(str::to_string),
        Nat::Vorbis(t) => t.get(key).map(str::to_string),
        Nat::Mp4(t) => t.get(&ident_of(key)).and_then(mp4_text),
    }
}

pub fn custom_set(n: &mut Nat, key: &str, val: Option<&str>) {
    match n {
        Nat::Id3(t) => { t.remove_user_text(key); if let Some(v) = val { t.insert_user_text(key.to_string(), v.to_string()); } }
        Nat::Vorbis(t) => { for _ in t.remove(key) {} if let Some(v) = val { t.insert(key.to_string(), v.to_string()); } }
        Nat::Mp4(t) => {
            let id = ident_of(key);
            let _ = t.remove(&id);
            if let Some(v) = val { t.insert(Atom::new(id, AtomData::UTF8(v.to_string()))); }
        }
    }
}

/// Human name of the raw-tag family, shown as the editor's subtitle.
pub fn raw_kind_name(n: &Nat) -> &'static str {
    match n { Nat::Id3(_) => "TXXX", Nat::Vorbis(_) => "Vorbis comment", Nat::Mp4(_) => "Freeform atom" }
}

/// Custom tags the Raw Tag Editor shows: everything except the hidden Tags backing item and standard fields.
pub fn raw_list(n: &Nat) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = match n {
        Nat::Id3(t) => t.iter().filter_map(|f| if let Frame::UserText(x) = f { Some((x.description.to_string(), x.content.to_string())) } else { None }).collect(),
        Nat::Vorbis(t) => t.items().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        Nat::Mp4(t) => t.into_iter().filter_map(|a| match a.ident() {
            AtomIdent::Freeform { mean, name } => {
                let key = if mean == ITUNES { name.to_string() } else { format!("{mean}:{name}") };
                mp4_text(a).map(|v| (key, v))
            }
            _ => None,
        }).collect(),
    };
    out.retain(|(k, _)| !k.eq_ignore_ascii_case(KEYWORDS) && !is_managed(n, k));
    out
}

fn check_raw_key(n: &Nat, k: &str) -> Result<(), String> {
    if k.is_empty() || k.chars().count() > 120 || k.chars().any(|c| c.is_control()) { return Err(format!("\"{k}\" is not a valid tag name")); }
    if k.eq_ignore_ascii_case(KEYWORDS) || is_managed(n, k) { return Err(format!("\"{k}\" is a standard field: edit it in Details")); }
    if matches!(n, Nat::Vorbis(_)) && !k.chars().all(|c| matches!(c as u32, 0x20..=0x7D) && c != '=') {
        return Err(format!("\"{k}\" is not a valid Vorbis comment name (ASCII, no \"=\")"));
    }
    Ok(())
}

/// Replaces the whole set of custom tags with `tags` (validated first; nothing changes on error).
pub fn raw_set(n: &mut Nat, tags: &[(String, String)]) -> Result<(), String> {
    let mut seen: Vec<String> = Vec::new();
    for (k, v) in tags {
        check_raw_key(n, k)?;
        if v.contains('\0') { return Err("Tag values cannot contain NUL characters".into()); }
        let lk = k.to_lowercase();
        if seen.contains(&lk) { return Err(format!("\"{k}\" appears twice")); }
        seen.push(lk);
    }
    for (k, _) in raw_list(n) { custom_set(n, &k, None); }
    for (k, v) in tags { custom_set(n, k, Some(v)); }
    Ok(())
}

// ---------- ratings (ID3 POPM) ----------

fn stars_of(n: &Nat) -> u8 {
    let Nat::Id3(t) = n else { return 0 };
    match t.get(&POPM) {
        Some(Frame::Popularimeter(p)) => match p.rating { 0 => 0, 1..=31 => 1, 32..=95 => 2, 96..=159 => 3, 160..=223 => 4, _ => 5 },
        _ => 0,
    }
}

fn set_stars(n: &mut Nat, stars: u8) {
    if let Nat::Id3(t) = n {
        let _ = t.remove(&POPM).count();
        if stars > 0 {
            let r = [0u8, 1, 64, 128, 196, 255][stars.min(5) as usize];
            t.insert(Frame::Popularimeter(PopularimeterFrame::new("", r, 0)));
        }
    }
}

// ---------- reading ----------

fn audio_properties(path: &Path) -> Vec<MetadataField> {
    let mut v = Vec::new();
    let Ok(f) = lofty::read_from_path(path) else { return v };
    use lofty::properties::FileProperties;
    let p: &FileProperties = f.properties();
    let ro = |k: &str, val: String| MetadataField { key: k.into(), value: val, category: "Audio".into(), ..Default::default() };
    let secs = p.duration().as_secs();
    if secs > 0 { v.push(ro("Duration", format!("{}:{:02}", secs / 60, secs % 60))); }
    if let Some(b) = p.audio_bitrate() { v.push(ro("Bitrate", format!("{b} kbps"))); }
    if let Some(s) = p.sample_rate() { v.push(ro("Sample rate", format!("{s} Hz"))); }
    if let Some(c) = p.channels() { v.push(ro("Channels", c.to_string())); }
    if let Some(b) = p.bit_depth() { v.push(ro("Bit depth", b.to_string())); }
    v
}

const KNOWN_FRAMES: &[&str] = &[
    "TIT2", "TPE1", "TALB", "TPE2", "TYER", "TDRC", "TRCK", "TPOS", "TCON", "TCOM", "TPE3", "TMOO", "COMM", "USLT", "TCOP",
    "TPUB", "TBPM", "TKEY", "TSRC", "TENC", "TIT3", "TIT1", "TOPE", "APIC", "POPM", "TXXX", "TDAT", "TIME", "TRDA", "TORY", "TDOR",
];

/// Fields + notes for any supported audio file.
pub fn read_audio_metadata(path: &Path) -> Result<(Vec<MetadataField>, Vec<String>), String> {
    let file = load(path, false)?;
    let nat = file.nat();
    let tag = generic(&nat);
    let mut fields = Vec::new();
    let mut notes = Vec::new();
    if let AFile::Mpeg(f) | AFile::Padded(f, _) = &file {
        if let Some(t) = f.id3v2() {
            use lofty::id3::v2::Id3v2Version as V;
            let v = match t.original_version() { V::V2 => "2.2", V::V3 => "2.3", V::V4 => "2.4", _ => "2" };
            notes.push(format!("ID3v{v} tag found."));
        }
    }
    for (key, keys, group) in COMMON {
        fields.push(MetadataField { key: (*key).into(), value: field_value(&tag, key, keys), category: (*group).into(), editable: true, ..Default::default() });
    }
    fields.push(MetadataField { key: "Tags".into(), value: custom_get(&nat, KEYWORDS).unwrap_or_default(), category: "More".into(), editable: true, ..Default::default() });
    if matches!(nat, Nat::Id3(_)) {
        let s = stars_of(&nat);
        fields.push(MetadataField { key: "Rating".into(), value: if s > 0 { s.to_string() } else { String::new() }, category: "More".into(), editable: true, ..Default::default() });
    }
    if let Nat::Id3(t) = &nat {
        for f in t.iter().filter(|f| !KNOWN_FRAMES.contains(&f.id_str())).take(30) {
            let v = match f { Frame::Text(x) => x.value.to_string(), _ => "(binary or complex data)".to_string() };
            fields.push(MetadataField { key: f.id_str().into(), value: v, category: "Other frames".into(), editable: false, ..Default::default() });
        }
    }
    fields.extend(audio_properties(path));

    if file.is_mpeg() {
        // Legacy ID3v1 block (last 128 bytes), shown read-only.
        use std::io::{Seek, SeekFrom};
        let mut f = File::open(path).map_err(|e| format!("Could not read MP3: {e}"))?;
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        let mut tg = [0u8; 128];
        if len >= 128 && f.seek(SeekFrom::Start(len - 128)).is_ok() && f.read_exact(&mut tg).is_ok() && &tg[..3] == b"TAG" {
            for (k, v) in [
                ("Title", read_padded_str(&tg[3..33])), ("Artist", read_padded_str(&tg[33..63])),
                ("Album", read_padded_str(&tg[63..93])), ("Year", read_padded_str(&tg[93..97])),
                ("Comment", read_padded_str(&tg[97..127])), ("Genre code", tg[127].to_string()),
            ] {
                fields.push(MetadataField { key: format!("{k} (ID3v1)"), value: v, category: "Legacy ID3v1".into(), editable: false, ..Default::default() });
            }
        }
    }
    Ok((fields, notes))
}
pub use read_audio_metadata as read_mp3_metadata;

/// Custom tags of an audio file for the Raw Tag Editor: `(family name, tags)`.
pub fn read_raw(path: &Path) -> Result<(&'static str, Vec<(String, String)>), String> {
    let nat = load(path, false)?.nat();
    Ok((raw_kind_name(&nat), raw_list(&nat)))
}

/// Same for MP4 / MOV videos (freeform `----` atoms).
pub fn read_raw_video(path: &Path) -> Result<(&'static str, Vec<(String, String)>), String> {
    let nat = load_as(path, false, Some(FileType::Mp4))?.nat();
    Ok((raw_kind_name(&nat), raw_list(&nat)))
}

/// Common tags of an MP4 / MOV video (`ilst`), with the same field names as photos.
pub fn read_video_tags(path: &Path) -> Result<Vec<MetadataField>, String> {
    let file = load_as(path, false, Some(FileType::Mp4))?;
    let tag = generic(&file.nat());
    Ok(VIDEO.iter().map(|(key, keys, group)| MetadataField { key: (*key).into(), value: field_value(&tag, key, keys), category: (*group).into(), editable: true, ..Default::default() }).collect())
}

fn pick_cover(pics: &[Picture]) -> Option<Vec<u8>> {
    pics.iter().find(|p| p.pic_type() == PictureType::CoverFront).or_else(|| pics.first()).map(|p| p.data().to_vec())
}

pub fn read_cover(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let file = load(path, false)?;
    if let Some(p) = file.flac_pictures() { return Ok(pick_cover(&p)); }
    Ok(pick_cover(generic(&file.nat()).pictures()))
}

fn image_mime(b: &[u8]) -> Result<MimeType, String> {
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) { Ok(MimeType::Jpeg) }
    else if b.starts_with(&[0x89, b'P', b'N', b'G']) { Ok(MimeType::Png) }
    else { Err("Cover must be a JPEG or PNG image".to_string()) }
}

// ---------- writing ----------

fn apply_rows(t: &mut Tag, rows: &[Row], key: &str, v: &str) -> Result<bool, String> {
    let Some((_, keys, _)) = rows.iter().find(|r| r.0 == key) else { return Ok(false) };
    let digits = |s: &str| s.chars().all(|c| c.is_ascii_digit() || c == '/');
    let ok = match key {
        "Year" => {
            if !v.is_empty() && (v.len() != 4 || !v.chars().all(|c| c.is_ascii_digit())) { return Err("Year must be 4 digits".into()); }
            set_text(t, keys, v)
        }
        "Track" | "Disc" | "BPM" if !digits(v) => return Err(format!("{key} must be a number like 3 or 3/12")),
        "Track" => set_pair(t, ItemKey::TrackNumber, ItemKey::TrackTotal, v),
        "Disc" => set_pair(t, ItemKey::DiscNumber, ItemKey::DiscTotal, v),
        _ => set_text(t, keys, v),
    };
    if !ok { return Err(format!("This format can't store \"{key}\"")); }
    Ok(true)
}

/// Applies `(field, value)` edits plus cover changes and saves. Everything is validated before the file is touched.
fn write_with(path: &Path, rows: &[Row], edits: &[(String, String)], cover: Option<Vec<u8>>, remove_cover: bool, make_backup: bool) -> Result<(), String> {
    let video = std::ptr::eq(rows, VIDEO);
    let mut file = load_as(path, false, if video { Some(FileType::Mp4) } else { None })?;
    let nat = file.nat();
    let audio = std::ptr::eq(rows, COMMON);
    let has_rating = audio && matches!(nat, Nat::Id3(_));
    for (k, v) in edits {
        let v = v.trim();
        match k.as_str() {
            "Tags" if audio => {}
            "Rating" if has_rating => if !v.is_empty() && !matches!(v, "1" | "2" | "3" | "4" | "5") { return Err("Rating must be 1 to 5".into()); },
            _ => if !apply_rows(&mut generic(&nat), rows, k, v)? { return Err(format!("{k} can't be edited")); },
        }
    }
    let mime = match &cover { Some(d) => Some(image_mime(d)?), None => None };
    let pics = remove_cover || cover.is_some();
    let mut nat = with_tag(nat, |t| {
        for (k, v) in edits { if !(k == "Tags" && audio) && !(k == "Rating" && has_rating) { apply_rows(t, rows, k, v.trim())?; } }
        if pics {
            while t.picture_count() > 0 { t.remove_picture(0); }
            if let (Some(d), Some(m)) = (cover.clone(), mime.clone()) { t.push_picture(Picture::unchecked(d).pic_type(PictureType::CoverFront).mime_type(m).build()); }
        }
        Ok(())
    })?;
    for (k, v) in edits {
        let v = v.trim();
        if k == "Tags" && audio { custom_set(&mut nat, KEYWORDS, if v.is_empty() { None } else { Some(v) }); }
        else if k == "Rating" && has_rating { set_stars(&mut nat, v.parse().unwrap_or(0)); }
    }
    file.set_nat(nat)?;
    if let (AFile::Flac(f), true) = (&mut file, pics) {
        let all: Vec<PictureType> = f.pictures().iter().map(|(p, _)| p.pic_type()).collect();
        for t in all { f.remove_picture_type(t); }
        if let (Some(d), Some(m)) = (cover, mime) {
            f.insert_picture(Picture::unchecked(d).pic_type(PictureType::CoverFront).mime_type(m).build(), None).map_err(|e| format!("Could not add cover: {e}"))?;
        }
    }
    if make_backup { create_backup(path)?; }
    file.save(path)
}

/// Edits audio tags (any supported audio format). Unknown frames, atoms and tags are kept.
pub fn write_audio_tags(path: &Path, edits: &[(String, String)], cover: Option<Vec<u8>>, remove_cover: bool, make_backup: bool) -> Result<(), String> {
    write_with(path, COMMON, edits, cover, remove_cover, make_backup)
}
pub use write_audio_tags as write_mp3_tags;

/// Edits the common tags of an MP4 / MOV video (`ilst`) with the photo field names (Title, Authors, ...).
pub fn write_video_tags(path: &Path, edits: &[(String, String)], make_backup: bool) -> Result<(), String> {
    write_with(path, VIDEO, edits, None, false, make_backup)
}

/// Removes the `ilst` tags of an MP4 / MOV video (location and dates are handled by `video_meta`).
pub fn strip_video_tags(path: &Path, make_backup: bool) -> Result<(), String> {
    let mut file = load_as(path, false, Some(FileType::Mp4))?;
    file.set_nat(Nat::Mp4(Ilst::new()))?;
    if make_backup { create_backup(path)?; }
    file.save(path)
}

/// Replaces the custom tags (Raw Tag Editor) of an audio file.
pub fn write_raw(path: &Path, tags: &[(String, String)], video: bool, make_backup: bool) -> Result<(), String> {
    let mut file = load_as(path, false, if video { Some(FileType::Mp4) } else { None })?;
    let mut nat = file.nat();
    raw_set(&mut nat, tags)?;
    file.set_nat(nat)?;
    if make_backup { create_backup(path)?; }
    file.save(path)
}

pub fn write_mp3_id3v1(
    path: &Path, title: &str, artist: &str, album: &str, year: &str, comment: &str, genre_code: u8, make_backup: bool,
) -> Result<(), String> {
    let mut data = fs::read(path).map_err(|e| format!("Could not read MP3: {e}"))?;
    if make_backup { create_backup(path)?; }
    let has_tag = data.len() >= 128 && &data[data.len() - 128..data.len() - 125] == b"TAG";
    if !has_tag { data.resize(data.len() + 128, 0); }
    let start = data.len() - 128;
    let tag = &mut data[start..];
    tag[0..3].copy_from_slice(b"TAG");
    write_padded_str(&mut tag[3..33], title);
    write_padded_str(&mut tag[33..63], artist);
    write_padded_str(&mut tag[63..93], album);
    write_padded_str(&mut tag[93..97], year);
    write_padded_str(&mut tag[97..127], comment);
    tag[127] = genre_code;
    crate::metadata::write_atomic(path, data).map_err(|e| format!("Could not save MP3 tags: {e}"))
}

/// Removes all tags. MP3 drops ID3v2 + ID3v1 byte-wise (audio untouched); other formats use lofty's tag removal.
pub fn strip_audio_tags(path: &Path, make_backup: bool) -> Result<(), String> {
    if matches!(guess(path).ok(), Some(FileType::Mpeg) | None) { return strip_mp3_tags(path, make_backup); }
    let file = load(path, false)?;
    if make_backup { create_backup(path)?; }
    let w = WriteOptions::default();
    fn e<E: std::fmt::Display>(r: Result<(), E>) -> Result<(), String> { r.map_err(|e| format!("Could not remove tags: {e}")) }
    match file.nat() {
        Nat::Id3(_) => e(Id3v2Tag::new().remove_from_path(path, w)),
        Nat::Vorbis(_) => e(VorbisComments::new().remove_from_path(path, w)),
        Nat::Mp4(_) => e(Ilst::new().remove_from_path(path, w)),
    }
}

pub fn strip_mp3_tags(path: &Path, make_backup: bool) -> Result<(), String> {
    let mut data = fs::read(path).map_err(|e| format!("Could not read MP3: {e}"))?;
    if make_backup { create_backup(path)?; }
    if data.starts_with(b"ID3") && data.len() >= 10 {
        let size = ((data[6] as usize & 0x7F) << 21) | ((data[7] as usize & 0x7F) << 14) | ((data[8] as usize & 0x7F) << 7) | (data[9] as usize & 0x7F);
        let total_header = 10 + size;
        if total_header < data.len() { data.drain(0..total_header); }
    }
    if data.len() >= 128 && &data[data.len() - 128..data.len() - 125] == b"TAG" {
        let new_len = data.len() - 128;
        data.truncate(new_len);
    }
    crate::metadata::write_atomic(path, data).map_err(|e| format!("Could not remove MP3 tags: {e}"))
}
